import type {
  AgentWait,
  DocKind,
  FlagKind,
  FlagReason,
  InProgressView,
  ItemView,
  Stage,
  Status,
  Until,
  WaitKind,
} from "../api";
import { docLabel, idSeg, type Seg, segsText, stageLabel } from "./labels";
import { assertNever } from "./never";
import { WAIT_ROLE_NAMES } from "./roles";

const WAITS_FOR: Record<WaitKind, string> = {
  trust: "you to trust the folder",
  permission: "your permission",
  "sign-in": "you to sign in",
  other: "your answer",
};
/** D19, D22: "Architect waits for your permission"; an expert by its name. */
export const waitText = (w: AgentWait) =>
  `${(w.role === "expert" && w.name) || WAIT_ROLE_NAMES[w.role]} waits for ${WAITS_FOR[w.kind]}`;

/** The stages where the daemon accepts a restart (`check_target` in pernix-rules restart.rs). */
export const canRestart = (s?: Status) => s === "specifying" || s === "in-progress";

const DROP =
  "Drop the assignment to start again from Planned. The branch and any open pull request stay.";
const MERGED = "The pull request is merged.";
export const CLOSING = `${MERGED} The foreman cleans up and moves the item to Done.`;

type Ctx = Partial<Pick<ItemView, "dag" | "pr" | "skips" | "status" | "writable">> & {
  inProgress?: InProgressView;
  kind?: FlagKind;
  expert?: string;
};

/** In PR with the merge recorded. An earlier merged pull request also stays on a reworked item. */
export const closing = (v: Ctx) => v.status === "pr" && !!v.pr?.merged;
export const deciders = (v: Ctx) => (v.writable === false ? "The foreman" : "You or the foreman");
export const OVER = "This limit no longer holds the item.";
const capHolds = (s: Stage, v: Ctx) => !closing(v) && !v.skips?.includes(s);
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

const GATE = { start: "Start", implement: "In Progress", merge: "Merge" };

type Dep = { target: string; until: Until; abandoned: boolean };

function depSegs({ target, until, abandoned }: Dep, ctx: Ctx): Seg[] {
  const own = ctx.writable !== false;
  const merge = until === "merge";
  // The daemon locks a merge dependency once a pull request is merged (`gate_passed` in pernix-rules deps.rs).
  if (abandoned)
    return [
      idSeg(target),
      " was abandoned.",
      ...(own && !(merge && !!ctx.pr?.merged) ? [" Remove or replace this dependency."] : []),
    ];
  return merge && (closing(ctx) || ctx.skips?.includes("pr"))
    ? [idSeg(target), " is not Done."]
    : [`${GATE[until]} waits until `, idSeg(target), " is Done."];
}

export function flagReasonSegs(r: FlagReason, ctx: Ctx = {}): Seg[] {
  return typeof r === "object" && "dependency" in r
    ? depSegs(r.dependency, ctx)
    : [flagReasonText(r, ctx)];
}

export function flagReasonText(r: FlagReason, ctx: Ctx = {}): string {
  const own = ctx.writable !== false;
  const your = own ? "your" : "the owner's";
  const done = closing(ctx);
  const merged = !!ctx.pr?.merged;
  const next = (restart: string) =>
    canRestart(ctx.status)
      ? restart
      : done
        ? ""
        : merged || !own
          ? "The foreman has to decide how it continues."
          : DROP;
  if (typeof r === "object") {
    if ("dependency" in r) return segsText(depSegs(r.dependency, ctx));
    if ("doc-approval" in r) {
      const d = r["doc-approval"];
      if (!docNeeded(d, ctx)) return "QA is skipped, so the test cases need no approval.";
      return ctx.kind === "waiting-human"
        ? `The ${docLabel(d)} doc waits for ${your} approval.`
        : `${docLabel(d)} waits for approval.`;
    }
    if ("thread-turn" in r) return `A thread waits for ${your} reply.`;
    if ("expert-waiting" in r)
      return ctx.expert
        ? `${ctx.expert} waits for ${own ? "you" : "the owner"} in its terminal.`
        : `An expert waits for ${own ? "you" : "the owner"} in its terminal.`;
    if ("round-cap" in r) {
      const s = r["round-cap"];
      return `${stageLabel(s)} reached its round cap.${capHolds(s, ctx) ? "" : ` ${OVER}`}`;
    }
    return assertNever(r, "Flagged.");
  }
  switch (r) {
    case "capacity":
      return ctx.inProgress
        ? `In-progress item limit reached (${ctx.inProgress.count}/${ctx.inProgress.limit}).`
        : "In-progress item limit reached.";
    case "merge-permission":
      return merged
        ? done
          ? ""
          : MERGED
        : `The pull request waits for ${your} permission to merge.`;
    case "merge-refused":
      return "GitHub refused the merge.";
    case "proposal":
      return `This Draft waits for ${your} go.`;
    case "agent-blocked":
      return `The agent waits for ${your} input in its terminal.`;
    case "pr-verdict":
      return merged ? (done ? "" : MERGED) : "The pull request waits for the foreman's verdict.";
    case "qa-env":
      return "The QA environment is not ready. The foreman has to fix it.";
    case "dispatch-failed":
      return `The agent's run failed. ${next("It needs a restart.")}`.trim();
    case "dispatch-lost":
      return `The agent's run was lost. ${next("It needs a restart.")}`.trim();
    case "terminal-gone":
      return "The terminal is gone.";
    case "no-heartbeat":
      return `The agent has shown no activity since it started. ${next("It may need a restart.")}`.trim();
    case "paused":
      return `The agent is paused. ${done ? "" : own ? "Ask the foreman to resume it." : ""}`.trim();
    case "seal-mismatch":
      return "This item's files no longer match its seal.";
    case "start-requested":
      return "Waits for the foreman to start the agent.";
    case "pr-conflict":
      return "The pull request conflicts with its base branch. The agent has to resolve it.";
    case "spike-review":
      if (ctx.status !== "in-progress")
        return "The Spike report can be accepted once the Spike is In Progress.";
      return `${deciders(ctx)} can accept the Spike report.${own ? " Accept report is under Details on the Overview tab." : ""}`;
    case "ci-auth":
      return "GitHub sign-in fails, so CI results are not read.";
    case "ci-stalled":
      return "The GitHub CLI did not answer in time, so CI results are not read. Pernix tries again by itself. Open System for the next read.";
    case "agent-unreachable":
      return "Messages from Pernix have not reached the agent for a while. Check the agent's terminal.";
    case "dag-cap": {
      const c = escalated(ctx).map((d) => d.coord);
      if (c.length === 0) return "A DAG task hit its rework cap.";
      return c.length === 1
        ? `DAG task ${c[0]} hit its rework cap.`
        : `DAG tasks ${c.join(", ")} hit their rework cap.`;
    }
    default:
      return assertNever(r, "Flagged.");
  }
}
