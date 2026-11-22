import type { CommandKind, Needs, Status } from "../api";

export type DialogKind = "none" | "abandon" | "override" | "move-back";
export type MoveInput = { reason?: string; supersededBy?: string; quote?: string; pr?: number };

export function dialogFor(to: Status, n: Needs): DialogKind {
  if (to === "abandoned") return "abandon";
  if (n.override) return "override";
  if (n.confirmDrop || n.reason || n.quote || n.prRef) return "move-back";
  return "none";
}

export function commandFor(to: Status, n: Needs, input: MoveInput): CommandKind {
  if (dialogFor(to, n) === "override") return { kind: "override", reason: input.reason ?? "" };
  return {
    kind: "move",
    to,
    reason: input.reason || null,
    quote: input.quote || null,
    supersededBy: input.supersededBy || null,
    pr: input.pr ?? null,
  };
}
