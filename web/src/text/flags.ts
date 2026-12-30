import type { DocKind, FlagReason, ItemView, Stage, Status } from "../api";
import { assertNever } from "./never";

/** The stages where the daemon accepts a restart (`check_target` in pernix-rules restart.rs). */
export const canRestart = (s?: Status) => s === "specifying" || s === "in-progress";

type Ctx = Partial<Pick<ItemView, "dag" | "pr" | "skips" | "status" | "writable">>;

/** In PR with the merge recorded. An earlier merged pull request also stays on a reworked item. */
export const closing = (v: Ctx) => v.status === "pr" && !!v.pr?.merged;
export const deciders = (v: Ctx) => (v.writable === false ? "The foreman" : "You or the foreman");
export const OVER = "This limit no longer holds the item.";
export const capHolds = (s: Stage, v: Ctx) => !closing(v) && !v.skips?.includes(s);
const escalated = (v: Ctx) =>
  v.dag?.coords.filter((d) => d.escalatedAt !== null && !d.removed) ?? [];

// From the item's own data: the daemon sends one flag per kind, the oldest.
// `round` is the stage an override clears (`check_override` in pernix-rules transition.rs).
export function limitsOf(v: ItemView): {
  round: Stage | null;
  dag: boolean;
  reasons: FlagReason[];
} {
  if (v.status === "done" || v.status === "abandoned")
    return { round: null, dag: false, reasons: [] };
  const order: Stage[] = v.status === "qa" ? ["qa", "code-review"] : ["code-review", "qa"];
  const held = order.filter((s) => (s === "qa" ? v.qa : v.review).heldSince !== null);
  const round = held.some((s) => capHolds(s, v)) ? held[0] : null;
  const reasons: FlagReason[] = held.map((s) => ({ "round-cap": s }));
  const tasks = escalated(v).length > 0;
  if (tasks) reasons[round ? "push" : "unshift"]("dag-cap");
  return {
    round,
    dag: tasks && !round && v.type === "spec" && v.status === "in-progress",
    reasons,
  };
}

/** The daemon refuses to approve test cases while QA is skipped (`allowed` in pernix-rules docs.rs). */
export const docNeeded = (d: DocKind, v: Ctx) => d !== "test-cases" || !v.skips?.includes("qa");

/** The sentences the item page still says in a notice. Chips and tooltips say the other reasons (`chipInfo`). */
export function flagReasonText(
  r: "start-requested" | "merge-refused" | "dag-cap",
  v: Ctx = {},
): string {
  switch (r) {
    case "start-requested":
      return "Waits for the foreman to start the agent.";
    case "merge-refused":
      return "GitHub refused the merge.";
    case "dag-cap": {
      const c = escalated(v).map((d) => d.coord);
      if (c.length === 0) return "A DAG task hit its rework cap.";
      return c.length === 1
        ? `DAG task ${c[0]} hit its rework cap.`
        : `DAG tasks ${c.join(", ")} hit their rework cap.`;
    }
    default:
      return assertNever(r, "Flagged.");
  }
}
