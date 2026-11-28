import type { CommandKind, Needs, Stage, Status } from "../api";

export type DialogKind = "none" | "abandon" | "override" | "move-back";
export type MoveInput = { reason?: string; supersededBy?: string; quote?: string; pr?: number };

export function dialogFor(to: Status, n: Needs, hold?: Stage): DialogKind {
  if (to === "abandoned") return "abandon";
  if (hold) return "override";
  if (n.confirmDrop || n.reason || n.quote || n.prRef) return "move-back";
  return "none";
}

export function commandFor(to: Status, n: Needs, input: MoveInput, hold?: Stage): CommandKind {
  if (n.assignee) return { kind: "request-start" };
  if (dialogFor(to, n, hold) === "override")
    return { kind: "override", reason: input.reason ?? "" };
  return {
    kind: "move",
    to,
    reason: input.reason || null,
    quote: input.quote || null,
    supersededBy: input.supersededBy || null,
    pr: input.pr ?? null,
  };
}
