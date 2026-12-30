import type { FlagReason } from "../api";

export type Group = "merge" | "doc" | "proposal" | "thread" | "blocked" | "expert";

/** Each group's sentence and note; the Needs page shows them. The item page has its own sentences (flagReasonText in text/flags.ts). */
export const TITLES: Record<Group, [string, string]> = {
  merge: ["Merge permission", "CI is green and QA passed. The foreman merges once you approve."],
  doc: ["Doc approval", "A Spec doc outside Auto Approve waits for your review."],
  proposal: ["Waiting for your go", "Planned once you say go."],
  thread: ["Your turn in a thread", "The last post asks you."],
  blocked: ["Agent blocked on you", "The agent waits for your input in its terminal."],
  expert: ["An expert waits for you", "It waits for your answer in its terminal."],
};

export function group(r: FlagReason): Group | null {
  if (typeof r === "object") {
    if ("doc-approval" in r) return "doc";
    if ("thread-turn" in r) return "thread";
    if ("expert-waiting" in r) return "expert";
    if ("dependency" in r || "round-cap" in r || "agent-stopped" in r) return null;
    r satisfies never;
    return null;
  }
  switch (r) {
    case "merge-permission":
      return "merge";
    case "proposal":
      return "proposal";
    case "agent-blocked":
      return "blocked";
    case "capacity":
    case "pr-verdict":
    case "qa-env":
    case "dispatch-failed":
    case "dispatch-lost":
    case "terminal-gone":
    case "no-heartbeat":
    case "paused":
    case "seal-mismatch":
    case "start-requested":
    case "dag-cap":
    case "pr-conflict":
    case "merge-refused":
    case "spike-review":
    case "ci-auth":
    case "ci-stalled":
    case "agent-unreachable":
    case "no-agent":
    case "asked":
    case "close":
      return null;
    default:
      r satisfies never;
      return null;
  }
}
