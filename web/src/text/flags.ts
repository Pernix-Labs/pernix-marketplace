import type { DagView, FlagReason, InProgressView, Status } from "../api";
import { docLabel, stageLabel, untilLabel } from "./labels";
import { assertNever } from "./never";

/** The stages where the daemon accepts a restart (`check_target` in pernix-rules restart.rs). */
export const canRestart = (s?: Status) => s === "specifying" || s === "in-progress";

const DROP =
  "Drop the assignment to start again from Planned. The branch and any open pull request stay.";

export function flagReasonText(
  r: FlagReason,
  ctx: { dag?: DagView; inProgress?: InProgressView; status?: Status } = {},
): string {
  const next = (restart: string) => (canRestart(ctx.status) ? restart : DROP);
  if (typeof r === "object") {
    if ("dependency" in r) {
      const d = r.dependency;
      return d.abandoned
        ? `${d.target} was abandoned. Remove or replace this dependency.`
        : `Waits until ${d.target} is ${untilLabel(d.until)}.`;
    }
    if ("doc-approval" in r) return `${docLabel(r["doc-approval"])} waits for approval.`;
    if ("thread-turn" in r) return "Your turn in a thread.";
    if ("round-cap" in r) return `${stageLabel(r["round-cap"])} reached its round cap.`;
    return assertNever(r, "Flagged.");
  }
  switch (r) {
    case "capacity":
      return ctx.inProgress
        ? `In-progress item limit reached (${ctx.inProgress.count}/${ctx.inProgress.limit}).`
        : "In-progress item limit reached.";
    case "merge-permission":
      return "Waits for your merge permission.";
    case "merge-refused":
      return "GitHub refused the merge.";
    case "proposal":
      return "Planned once you say go.";
    case "agent-blocked":
      return "The agent reported it is blocked.";
    case "pr-verdict":
      return "The pull request waits for the foreman's verdict.";
    case "qa-env":
      return "The QA environment is not ready. The foreman has to fix it.";
    case "dispatch-failed":
      return `The agent's run failed. ${next("It needs a restart.")}`;
    case "dispatch-lost":
      return `The agent's run was lost. ${next("It needs a restart.")}`;
    case "terminal-gone":
      return "The terminal is gone.";
    case "no-heartbeat":
      return `The agent has shown no activity since it started. ${next("It may need a restart.")}`;
    case "paused":
      return "The agent is paused. Ask the foreman to resume it.";
    case "seal-mismatch":
      return "This item's files no longer match its seal.";
    case "start-requested":
      return "Waits for the foreman to start the agent.";
    case "pr-conflict":
      return "The pull request conflicts with its base branch. The agent has to resolve it.";
    case "spike-review":
      return "The Spike report waits for the foreman to accept it.";
    case "ci-auth":
      return "GitHub sign-in fails, so CI results are not read.";
    case "dag-cap": {
      const c = ctx.dag?.coords.filter((d) => d.escalatedAt !== null).map((d) => d.coord) ?? [];
      if (c.length === 0) return "A DAG task hit its rework cap.";
      return c.length === 1
        ? `DAG task ${c[0]} hit its rework cap.`
        : `DAG tasks ${c.join(", ")} hit their rework cap.`;
    }
    default:
      return assertNever(r, "Flagged.");
  }
}
