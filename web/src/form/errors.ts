import type { Field, Pre, RuleError, TextField } from "../api";
import type { Fail } from "../client/http";
import { preText } from "../text/pre";
import { ruleText } from "../text/rules";
import type { FieldKey } from "./state";
import { CREATE_FAILED, fieldKeyLabel, lockedIn, noItem, SAVE_FAILED } from "./text";

/** `locked`: the field a `field-locked` refusal named, for the page's learned lock set (DS7). */
export type FormErrors = {
  fields: Partial<Record<FieldKey, string>>;
  deps: Record<string, string>;
  banner: string | null;
  locked: FieldKey | null;
};

const KEYS: readonly string[] = [
  "type",
  "title",
  "description",
  "project",
  "repo",
  "agent",
  "model",
  "effort",
  "deps",
  "skips",
  "reason",
  "autoApprove",
  "autoMerge",
] satisfies readonly FieldKey[];

/** T1/T2 preconditions: one fixed sentence per `Pre`, true for every cause (DV13). */
function preField(p: Pre): [FieldKey, string] | null {
  switch (p) {
    case "title-valid":
      return ["title", "A title is required. Up to 120 characters."];
    case "description-set":
      return ["description", "A description is required."];
    case "agent-set":
      return ["agent", "Choose an agent."];
    case "model-set":
      return ["model", "Choose a model."];
    default:
      return null;
  }
}

function textKey(f: TextField): FieldKey | null {
  switch (f) {
    case "title":
      return "title";
    case "reason":
      return "reason";
    case "agent-name":
      return "agent";
    case "model-name":
      return "model";
    default:
      return null;
  }
}

/** Field -> form key, shared by learned `field-locked` and served `ItemView` locks (DS9). */
export function fieldKey(f: Field): FieldKey | null {
  if (typeof f === "object") return "skip" in f ? "skips" : "autoApprove";
  switch (f) {
    case "dependency":
      return "deps";
    case "auto-merge":
      return "autoMerge";
    case "assignee":
      return null;
    default:
      return f;
  }
}

function fromRule(e: RuleError, out: FormErrors): void {
  if (typeof e === "object") {
    if ("preconditions" in e) {
      const rest: string[] = [];
      for (const p of e.preconditions.failed) {
        const f = preField(p);
        if (f) out.fields[f[0]] = f[1];
        else rest.push(preText(p));
      }
      if (rest.length) out.banner = `Not met: ${rest.join(", ")}.`;
      return;
    }
    if ("text" in e) {
      const t = e.text;
      const k = textKey(
        "too-short" in t
          ? t["too-short"].field
          : "too-long" in t
            ? t["too-long"].field
            : t.shape.field,
      );
      if (k) out.fields[k] = ruleText(e);
      else out.banner = ruleText(e);
      return;
    }
    if ("field-locked" in e) {
      const { field, status } = e["field-locked"];
      const k = fieldKey(field);
      if (k) {
        out.fields[k] = lockedIn(status);
        out.locked = k;
        return;
      }
    }
    if ("dependency-cycle" in e) {
      const id = e["dependency-cycle"].path[1];
      if (id) {
        out.deps[id] = `${id} already waits on this item. That would be a cycle.`;
        return;
      }
    }
    const id =
      "unknown-dependency" in e
        ? e["unknown-dependency"]
        : "unknown-item" in e
          ? e["unknown-item"]
          : null;
    // The daemon sends `unknown-item` as 404 `not-found`; kept because the type still allows it.
    if (id !== null) {
      out.deps[id] = noItem(id);
      return;
    }
  }
  out.banner = ruleText(e);
}

/** Maps a refusal to fields, dependency rows or the banner (DS9). `field` is the edit command's field, null on create; `deps` are the create body's dependency targets (DS10). */
export function toErrors(fail: Fail, field: FieldKey | null, deps: string[] = []): FormErrors {
  const out: FormErrors = { fields: {}, deps: {}, banner: null, locked: null };
  if (fail.type === "network" || fail.type === "offline" || fail.status >= 500) {
    out.banner = field === null ? CREATE_FAILED : SAVE_FAILED;
    return out;
  }
  // 401: the shell runs the session-ended flow.
  if (fail.status === 401) return out;
  if (fail.type === "http") {
    out.banner = field === null ? CREATE_FAILED : SAVE_FAILED;
    return out;
  }
  const { detail, message } = fail.error;
  if ("rule" in detail) fromRule(detail.rule, out);
  else if ("bad-request" in detail) {
    const { field: f, reason } = detail["bad-request"];
    const text = reason ?? message;
    if (KEYS.includes(f)) out.fields[f as FieldKey] = text;
    else out.banner = text;
  } else if ("not-found" in detail) {
    // Unknown dependency target (RuleError::UnknownItem arrives as 404 not-found).
    const { id } = detail["not-found"];
    if (field === "deps" || (field === null && deps.includes(id))) out.deps[id] = noItem(id);
    else out.banner = noItem(id);
  } else out.banner = message;
  return out;
}

export function errorCount(e: FormErrors): number {
  return Object.keys(e.fields).length + Object.keys(e.deps).length;
}

export const countText = (n: number) =>
  n === 1 ? "1 field needs a fix" : `${n} fields need a fix`;

/** One name per command: Agent and Model are saved together by `edit-agent-model`. */
function names(keys: FieldKey[], partly: FieldKey[] = []): string {
  const out = keys.map((k) =>
    k === "agent" || k === "model"
      ? "Agent and model"
      : fieldKeyLabel(k) + (partly.includes(k) ? " (partly)" : ""),
  );
  return [...new Set(out)].join(", ");
}

export function notSavedText(unsaved: FieldKey[]): string {
  return `Not saved: ${names(unsaved)}.`;
}

/** "Saved: Title, Dependencies (partly). Not saved: Dependencies." or "Nothing was saved." (R6.4). */
export function savedText(saved: FieldKey[], unsaved: FieldKey[]): string {
  if (saved.length === 0) return "Nothing was saved.";
  const s = `Saved: ${names(saved, unsaved)}.`;
  return unsaved.length ? `${s} ${notSavedText(unsaved)}` : s;
}
