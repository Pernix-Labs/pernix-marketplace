import type { FlagReason } from "../api";
import { docLabel, stageLabel, untilLabel } from "./labels";
import { assertNever } from "./never";

export function flagReasonText(r: FlagReason): string {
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
      return "The running cap for this repo is full.";
    case "merge-permission":
      return "Waits for your merge permission.";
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
    case "dag-cap":
      return "A DAG task hit its rework cap.";
    default:
      return assertNever(r, "Flagged.");
  }
}
