import type { DagView, FlagReason, InProgressView } from "../api";
import { docLabel, stageLabel, untilLabel } from "./labels";
import { assertNever } from "./never";

export function flagReasonText(
  r: FlagReason,
  ctx: { dag?: DagView; inProgress?: InProgressView } = {},
): string {
  if (typeof r === "object") {
    if ("dependency" in r) {
      const d = r.dependency;
      return d.abandoned
        ? `${d.target} was abandoned.`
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
      return "The foreman proposed it. Planned once you say go.";
    case "agent-blocked":
      return "The agent reported it is blocked.";
    case "pr-verdict":
      return "A PR verdict waits to be recorded.";
    case "qa-env":
      return "The QA environment is not ready.";
    case "dispatch-failed":
      return "The dispatch failed.";
    case "dispatch-lost":
      return "The dispatch was lost.";
    case "terminal-gone":
      return "The terminal is gone.";
    case "no-heartbeat":
      return "No heartbeat within 5 min of spawn.";
    case "paused":
      return "Fleet pause. The last pushed SHA is kept.";
    case "seal-mismatch":
      return "This item's files no longer match its seal.";
    case "start-requested":
      return "Start requested";
    case "pr-conflict":
      return "The PR conflicts with its base.";
    case "spike-review":
      return "The Spike report waits for acceptance.";
    case "ci-auth":
      return "gh auth keeps failing: CI is not read. Run gh auth login --hostname github.com.";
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
