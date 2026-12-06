import type { ActorView, DocKind, DocState, HistoryView, ItemView } from "../api";
import { KINDS } from "../board/Card";
import { assertNever } from "../text/never";
import { approverText, gateText, viaText } from "../text/review";
import { agoText, hash7, notesText, OPEN_NOTES, timeText } from "./text";

export type DocView =
  | "missing"
  | "draft"
  | "pending-review"
  | "approved"
  | "approved-verbally"
  | "changed-after-approval"
  | "changes-requested";

const doc = (v: ItemView, d: DocKind): DocState | null => v.docs?.[KINDS.indexOf(d)] ?? null;

/** Docs the item holds, in gate order: a Task test cases only with QA declared, a Spec skipping QA none (R3.1, R3.5). */
export const kindsOf = (v: ItemView): readonly DocKind[] =>
  v.type !== "spec"
    ? v.needsQa
      ? ["test-cases"]
      : []
    : v.skips.includes("qa")
      ? KINDS.filter((k) => k !== "test-cases")
      : KINDS;

/** The doc approved before `d` (rules `before`): test cases and tasks both follow design. */
export const before = (v: ItemView, d: DocKind): DocKind | null =>
  v.type !== "spec" || d === "requirements" ? null : d === "design" ? "requirements" : "design";

export function defaultDoc(v: ItemView): DocKind {
  const ks = kindsOf(v);
  const g = (k: DocKind) => doc(v, k)?.gate ?? "missing";
  return (
    ks.find((k) => g(k) === "pending-review") ??
    ks.filter((k) => g(k) !== "missing").at(-1) ??
    ks[0]
  );
}

function latest(v: ItemView, d: DocKind, ops: string[]): HistoryView | undefined {
  return v.history
    .filter((h) => {
      if (typeof h.op !== "object") return false;
      const [k, x] = Object.entries(h.op)[0];
      return ops.includes(k) && (x === d || (x as { doc?: DocKind }).doc === d);
    })
    .at(-1);
}

function changedAfterApproval(v: ItemView, d: DocKind): boolean {
  const op = latest(v, d, ["doc-approved", "doc-reset"])?.op;
  return typeof op === "object" && "doc-reset" in op;
}

export function docState(v: ItemView, d: DocKind): DocView {
  const s = doc(v, d);
  if (!s) return "missing";
  if (s.gate === "approved" && s.approval?.via === "verbal") return "approved-verbally";
  if ((s.gate === "draft" || s.gate === "pending-review") && changedAfterApproval(v, d))
    return "changed-after-approval";
  return s.gate;
}

const who = (a: ActorView) =>
  typeof a === "object" ? (a.agent.foreman ? "foreman" : a.agent.agent) : a === "human" ? "you" : a;

/** R10.3 record line; `notes` = attachment id the "open the notes" link opens. */
export function recordText(
  v: ItemView,
  d: DocKind,
  now: number,
): { text: string; notes?: string } | null {
  const s = doc(v, d);
  if (!s) return null;
  const state = docState(v, d);
  if (state === "changed-after-approval") {
    const by = latest(v, d, ["doc-reset"])?.actor;
    return {
      text: `Edited${by ? ` by ${who(by)}` : ""} after approval · back to ${gateText(s.gate)} · approval kept in history`,
    };
  }
  if (s.gate === "pending-review") {
    const sub = latest(v, d, ["doc-submitted"]);
    const at = s.submittedAt ?? sub?.at;
    const parts = [sub ? `Submitted by ${who(sub.actor)}` : "Submitted"];
    if (at != null) parts.push(agoText(at, now));
    if (!v.autoApprove.includes(d)) parts.push("waits for you");
    return { text: parts.join(" · ") };
  }
  if (s.gate === "approved" && s.approval) {
    const a = s.approval;
    const by = `Approved by ${approverText(a.by)}`;
    const time = timeText(a.at, now);
    switch (a.via) {
      case "verbal":
        return {
          text: [`${by} for you`, ...(a.quote ? [`quote: “${a.quote}”`] : []), time].join(" · "),
        };
      case "auto-approve":
        return { text: `${by} · ${viaText(a.via)} · ${time}` };
      case "ui":
      case "cli":
        return { text: `${by} · ${time} · ${viaText(a.via)} · hash ${hash7(a.hash)}` };
      case "migrated":
        return { text: `Migrated · approver not recorded · ${time}` };
    }
    return { text: assertNever(a.via, by) };
  }
  if (s.gate === "changes-requested" && s.changesOn) {
    const sub = v.submissions.filter((x) => x.target === s.changesOn).at(-1);
    const parts = [`You requested changes${sub ? ` with ${notesText(sub.notes.length)}` : ""}`];
    if (sub) parts.push(timeText(sub.at, now));
    parts.push(OPEN_NOTES);
    return { text: parts.join(" · "), notes: s.changesOn };
  }
  return null;
}

/** D6/DS5: the hash of the version on screen (`current`), never the attachment id. */
export function shownHash(v: ItemView, d: DocKind): { at: string; hash: string } | null {
  const at = doc(v, d)?.current;
  const a = at ? v.attachments.find((x) => x.id === at) : undefined;
  return a ? { at: a.id, hash: a.hash } : null;
}
