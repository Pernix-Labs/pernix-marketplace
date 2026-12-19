import type {
  Category,
  DocGate,
  DocKind,
  Effort,
  FlagKind,
  ItemType,
  Outcome,
  Priority,
  Size,
  Stage,
  Status,
  SystemStatus,
  Until,
} from "../api";
import { assertNever } from "./never";

export const isReplaced = (s: Status, o: Outcome | null | undefined) =>
  s === "abandoned" && !!o && typeof o === "object";

export const statusText = (s: Status, o: Outcome | null | undefined) =>
  isReplaced(s, o) ? "Replaced" : statusLabel(s);

export function statusLabel(s: Status): string {
  switch (s) {
    case "draft":
      return "Draft";
    case "planned":
      return "Planned";
    case "specifying":
      return "Specifying";
    case "in-progress":
      return "In Progress";
    case "code-review":
      return "Code Review";
    case "qa":
      return "QA";
    case "pr":
      return "PR";
    case "done":
      return "Done";
    case "abandoned":
      return "Abandoned";
    default:
      return assertNever(s, String(s));
  }
}

export function flagLabel(k: FlagKind): string {
  switch (k) {
    case "tampered":
      return "Tampered";
    case "attention":
      return "Needs attention";
    case "waiting-human":
      return "Waiting on you";
    case "waiting-foreman":
      return "Waiting on foreman";
    case "blocked":
      return "Blocked";
    case "paused":
      return "Paused";
    default:
      return assertNever(k, String(k));
  }
}

export function typeLabel(t: ItemType): string {
  switch (t) {
    case "spec":
      return "Spec";
    case "task":
      return "Task";
    case "spike":
      return "Spike";
    default:
      return assertNever(t, String(t));
  }
}

export function docLabel(d: DocKind): string {
  switch (d) {
    case "requirements":
      return "Requirements";
    case "design":
      return "Design";
    case "test-cases":
      return "Test cases";
    case "tasks":
      return "Tasks";
    default:
      return assertNever(d, String(d));
  }
}

export function gateLabel(g: DocGate): string {
  switch (g) {
    case "missing":
      return "Missing";
    case "draft":
      return "Draft";
    case "pending-review":
      return "Pending review";
    case "approved":
      return "Approved";
    case "changes-requested":
      return "Changes requested";
    default:
      return assertNever(g, String(g));
  }
}

export function stageLabel(s: Stage): string {
  switch (s) {
    case "code-review":
      return "Code Review";
    case "qa":
      return "QA";
    case "pr":
      return "PR";
    default:
      return assertNever(s, String(s));
  }
}

export function effortLabel(e: Effort): string {
  return e;
}

/** Shown for a missing value (priority, size, category, history `from`). */
export const NOT_SET = "Not set";

export function priorityLabel(p: Priority): string {
  switch (p) {
    case "low":
      return "Low";
    case "medium":
      return "Medium";
    case "high":
      return "High";
    case "urgent":
      return "Urgent";
    default:
      return assertNever(p, String(p));
  }
}

export function sizeLabel(s: Size): string {
  switch (s) {
    case "tiny":
      return "Tiny";
    case "small":
      return "Small";
    case "medium":
      return "Medium";
    case "large":
      return "Large";
    default:
      return assertNever(s, String(s));
  }
}

export function categoryLabel(c: Category): string {
  switch (c) {
    case "feature":
      return "Feature";
    case "bug":
      return "Bug";
    case "nfr":
      return "NFR";
    case "chore":
      return "Chore";
    default:
      return assertNever(c, String(c));
  }
}

export function untilLabel(u: Until): string {
  switch (u) {
    case "start":
      return "started";
    case "implement":
      return "implemented";
    case "merge":
      return "merged";
    default:
      return assertNever(u, String(u));
  }
}

// Ordered tables: `satisfies Record` makes a new variant from a P7 regen fail tsc.
const STAGE_ORDER = { "code-review": 0, qa: 1, pr: 2 } satisfies Record<Stage, number>;
export const STAGES = Object.keys(STAGE_ORDER) as Stage[];
/** The stages an item passes through, in order, without its skips. */
export const stagesOf = (skips: readonly Stage[]) => STAGES.filter((s) => !skips.includes(s));

/** DV2 seam: the only place a project label is derived (Orca name, else the key). */
export function projectLabel(key: string, system: SystemStatus | null): string {
  return system?.projects?.find((p) => p.key === key)?.name ?? key;
}

/** F1: the Orca key of the only project named exactly `name`, else null. */
export function projectKey(name: string, system: SystemStatus | null): string | null {
  const ps = system?.projects?.filter((p) => p.name === name) ?? [];
  return ps.length === 1 ? ps[0].key : null;
}

// "." and ".." collapse even as %2E (WHATWG URL), so they are escaped twice and project/text keyOf undoes it.
// shortcut: a literal key "%2E" or "%2E%2E" reads back as a dot key, fine while keys hold no "%".
const DOTS = /^\.\.?$/;

/** R1.1: the path of the project page for Orca key `key`. Every char outside PARAM.key is %-escaped. */
export function projectHref(key: string): string {
  const seg = DOTS.test(key)
    ? key.replaceAll(".", "%252E")
    : encodeURIComponent(key).replace(
        /[!'()*]/g,
        (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`,
      );
  return `/projects/${seg}`;
}

export function repoLabel(id: string, system: SystemStatus | null): string {
  return system?.repos.find((r) => r.repo === id)?.name ?? id;
}

/** Text the code built: a string, or an id or commit the code inserted (shown text defaults to the id). */
export type Seg = string | { id: string; shown?: string };

export const idSeg = (id: string, shown?: string): Seg => ({ id, shown });

export const segsText = (segs: Seg[]): string =>
  segs.map((s) => (typeof s === "string" ? s : (s.shown ?? s.id))).join("");

export const joinSegs = (lists: Seg[][], sep: string): Seg[] =>
  lists.flatMap((l, i) => (i ? [sep, ...l] : l));
