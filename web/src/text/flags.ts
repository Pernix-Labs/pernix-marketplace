import type {
  DocKind,
  FlagKind,
  FlagReason,
  InProgressView,
  ItemView,
  Stage,
  Status,
} from "../api";
import { docLabel, stageLabel } from "./labels";
import { assertNever } from "./never";

/** The stages where the daemon accepts a restart (`check_target` in pernix-rules restart.rs). */
export const canRestart = (s?: Status) => s === "specifying" || s === "in-progress";

const DROP =
  "Drop the assignment to start again from Planned. The branch and any open pull request stay.";
export const CLOSING =
  "The pull request is merged. The foreman cleans up and moves the item to Done.";

type Ctx = Partial<Pick<ItemView, "dag" | "pr" | "skips" | "status" | "writable">> & {
  inProgress?: InProgressView;
  kind?: FlagKind;
};

/** In PR with the merge recorded. An earlier merged pull request also stays on a reworked item. */
export const closing = (v: Ctx) => v.status === "pr" && !!v.pr?.merged;
export const deciders = (v: Ctx) => (v.writable === false ? "The foreman" : "You or the foreman");
export const capHolds = (s: Stage, v: Ctx) => !closing(v) && !v.skips?.includes(s);
/** The daemon refuses to approve test cases while QA is skipped (`allowed` in pernix-rules docs.rs). */
export const docNeeded = (d: DocKind, v: Ctx) => d !== "test-cases" || !v.skips?.includes("qa");

const GATE = { start: "Start", implement: "In Progress", merge: "Merge" };

export function flagReasonText(r: FlagReason, ctx: Ctx = {}): string {
  const own = ctx.writable !== false;
  const your = own ? "your" : "the owner's";
  const done = closing(ctx);
  const merged = !!ctx.pr?.merged;
  const next = (restart: string) =>
    canRestart(ctx.status)
      ? restart
      : done
        ? CLOSING
        : merged || !own
          ? "The foreman can start a new run."
          : DROP;
  if (typeof r === "object") {
    if ("dependency" in r) {
      const { target, until, abandoned } = r.dependency;
      const gone = `${target} was abandoned`;
      if (until === "merge" && (done || ctx.skips?.includes("pr")))
        return `${abandoned ? gone : `${target} is not Done`}, but it doesn't hold this item.`;
      if (!abandoned) return `${GATE[until]} waits until ${target} is Done.`;
      if (!own) return `${gone}.`;
      return merged && until === "merge"
        ? `${gone}. You can remove or replace this dependency once the item is in PR again.`
        : `${gone}. Remove or replace this dependency.`;
    }
    if ("doc-approval" in r) {
      const d = r["doc-approval"];
      if (!docNeeded(d, ctx)) return "QA is skipped, so the test cases need no approval.";
      return ctx.kind === "waiting-human"
        ? `The ${docLabel(d)} doc waits for ${your} approval.`
        : `${docLabel(d)} waits for approval.`;
    }
    if ("thread-turn" in r) return `A thread waits for ${your} reply.`;
    if ("round-cap" in r) return `${stageLabel(r["round-cap"])} reached its round cap.`;
    return assertNever(r, "Flagged.");
  }
  switch (r) {
    case "capacity":
      return ctx.inProgress
        ? `In-progress item limit reached (${ctx.inProgress.count}/${ctx.inProgress.limit}).`
        : "In-progress item limit reached.";
    case "merge-permission":
      return merged
        ? "The pull request is merged, so it needs no permission."
        : `The pull request waits for ${your} permission to merge.`;
    case "merge-refused":
      return "GitHub refused the merge.";
    case "proposal":
      return `This Draft waits for ${your} go.`;
    case "agent-blocked":
      return `The agent waits for ${your} input in its terminal.`;
    case "pr-verdict":
      return merged
        ? "The pull request is merged, so it needs no verdict."
        : "The pull request waits for the foreman's verdict.";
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
      return `The agent is paused. ${done ? CLOSING : own ? "Ask the foreman to resume it." : ""}`.trim();
    case "seal-mismatch":
      return "This item's files no longer match its seal.";
    case "start-requested":
      return "Waits for the foreman to start the agent.";
    case "pr-conflict":
      return "The pull request conflicts with its base branch. The agent has to resolve it.";
    case "spike-review":
      if (ctx.status !== "in-progress") return "";
      return `${deciders(ctx)} can accept the Spike report.${own ? " Accept report is under Details on the Overview tab." : ""}`;
    case "ci-auth":
      return "GitHub sign-in fails, so CI results are not read.";
    case "dag-cap": {
      const c =
        ctx.dag?.coords.filter((d) => d.escalatedAt !== null && !d.removed).map((d) => d.coord) ??
        [];
      if (c.length === 0) return "A DAG task hit its rework cap.";
      return c.length === 1
        ? `DAG task ${c[0]} hit its rework cap.`
        : `DAG tasks ${c.join(", ")} hit their rework cap.`;
    }
    default:
      return assertNever(r, "Flagged.");
  }
}
