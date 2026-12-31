import type { Flag, FlagReason, InProgressView, ItemView, Pre, Until } from "../api";
import { itemAssigned, openAssignment } from "../assign/model";
import { KINDS, stoppedInfo, waitText } from "../board/Card";
import { canRestart, capHolds, closing, docNeeded } from "../text/flags";
import { docName } from "../text/labels";
import { assertNever } from "../text/never";
import { hhmm } from "../time";
import type { Doing } from "./mainAction";

export type ChipCtx = {
  entries?: readonly { id: string; title: string }[];
  inProgress?: InProgressView;
  main?: Doing["id"] | null;
  /** Name of the expert that waits, once loaded. */
  expert?: string;
};

const GATE: Record<Until, string> = { start: "Start", implement: "In Progress", merge: "Merge" };
const DONE = "The foreman has to move the item to Done.";

export function topLabel(r: FlagReason, v: ItemView): string | null {
  if (typeof r === "object") {
    if ("dependency" in r) return "Blocked by";
    if ("round-cap" in r)
      return r["round-cap"] === "qa" ? "QA limit reached" : "Review limit reached";
    return null;
  }
  switch (r) {
    case "capacity":
      return "Item limit reached";
    case "dag-cap":
      return "Task limit reached";
    case "merge-permission":
      return v.pr?.merged ? "Merged" : null;
    default:
      return null;
  }
}

function depInfo(
  d: { target: string; until: Until; abandoned: boolean },
  v: ItemView,
  ctx: ChipCtx,
): string {
  const own = v.writable !== false;
  const title = ctx.entries?.find((e) => e.id === d.target)?.title;
  const subject = title ?? "It";
  if (d.abandoned)
    return `${subject} was abandoned.${own && !(d.until === "merge" && !!v.pr?.merged) ? " Remove or replace this dependency." : ""}`;
  if (d.until === "merge" && (closing(v) || v.skips.includes("pr")))
    return `${subject} is not Done.`;
  return `${title ? `${title}. ` : ""}${GATE[d.until]} waits until it is Done.`;
}

function askedText(v: ItemView): string {
  const w = v.standing?.wait;
  return w?.what === "foreman"
    ? `The coordinator asked the foreman and waits until ${hhmm(w.until)}.`
    : "The coordinator asked the foreman.";
}

function stepOf(r: FlagReason, v: ItemView): string | undefined {
  if (typeof r === "object")
    return "doc-approval" in r
      ? `The foreman has to approve the ${docName(r["doc-approval"])}.`
      : undefined;
  switch (r) {
    case "start-requested":
      return "The foreman has to start the agent.";
    case "pr-verdict":
      return closing(v) ? DONE : "The foreman has to review the pull request.";
    case "qa-env":
      return "The QA environment is not ready. The foreman has to fix it.";
    case "spike-review":
      return v.status === "in-progress"
        ? `${v.writable === false ? "The foreman" : "You or the foreman"} can accept the report on the Overview tab.`
        : "The Spike report can be accepted once the Spike is In Progress.";
    case "asked":
      return askedText(v);
    case "close":
      return DONE;
    default:
      return undefined;
  }
}

/** Every step of the foreman the view holds; the flag's own step (`first`) comes first. */
export function foremanSteps(v: ItemView, first?: FlagReason): string[] {
  const out: string[] = [];
  const add = (t: string | undefined) => {
    if (t !== undefined && !out.includes(t)) out.push(t);
  };
  // The daemon flags test cases also while QA is skipped, but then nobody has to approve them.
  if (
    first !== undefined &&
    !(typeof first === "object" && "doc-approval" in first && !docNeeded(first["doc-approval"], v))
  )
    add(stepOf(first, v));
  KINDS.forEach((d, i) => {
    if (v.autoApprove.includes(d) && v.docs?.[i]?.gate === "pending-review" && docNeeded(d, v))
      add(stepOf({ "doc-approval": d }, v));
  });
  if (v.startRequest) add(stepOf("start-requested", v));
  // Same condition as the `qa-env` flag (pernix-rules flags.rs).
  if (
    v.status === "qa" &&
    v.qa.runs
      .at(-1)
      ?.cases.some(
        (c) => typeof c.outcome === "object" && c.outcome.fail === "env" && c.waiver === null,
      )
  )
    add(stepOf("qa-env", v));
  if (v.standing?.wait?.what === "foreman") add(askedText(v));
  if (closing(v)) add(DONE);
  return out;
}

type TerminalWait = { since: number; text: string };

/** The waits a terminal flag is about, oldest first; without an entry in `v.waits`, the flag itself. */
function waitsOf(f: Flag, v: ItemView, expert = "An expert"): TerminalWait[] {
  const r = f.reason;
  const ofExpert = typeof r === "object" && "expert-waiting" in r;
  if (!ofExpert && r !== "agent-blocked") return [];
  const own = (v.waits ?? [])
    .filter((w) => (w.role === "expert") === ofExpert)
    .map((w) => ({ since: w.since, text: waitText(w) }))
    .sort((a, b) => a.since - b.since);
  if (own.length > 0) return own;
  return [{ since: f.raisedAt, text: `${ofExpert ? expert : "The agent"} waits for your answer` }];
}

/** Everything that waits in a terminal: `v.waits`, and a flag that has no entry there. */
export function terminalWaits(v: ItemView, expert?: string): TerminalWait[] {
  const all = (v.waits ?? []).map((w) => ({ since: w.since, text: waitText(w) }));
  const missing = v.flags
    .flatMap((f) => waitsOf(f, v, expert))
    .filter((w) => !all.some((a) => a.text === w.text && a.since === w.since));
  return [...all, ...missing];
}

function waitInfo(f: Flag, v: ItemView, ctx: ChipCtx): string | undefined {
  const w = waitsOf(f, v, ctx.expert)[0];
  return w ? `${w.text}.` : undefined;
}

/** As the header: the open assignment's agent, else the item's. */
function agentOf(v: ItemView): string | null {
  const holder = openAssignment(v)?.actor;
  return typeof holder === "object" ? holder.agent.agent : v.agent;
}

function taskInfo(v: ItemView): string | undefined {
  // Only a Spec is held by its tasks; elsewhere the notice says that the limit no longer holds.
  if (v.type !== "spec") return undefined;
  const tasks = (v.dag?.coords ?? [])
    .filter((d) => d.escalatedAt !== null && !d.removed)
    .map((d) => d.coord);
  if (tasks.length === 0) return undefined;
  const named = tasks.length === 1 ? `Task ${tasks[0]} was` : `Tasks ${tasks.join(", ")} were`;
  return `${named} reworked too often. The foreman has to decide how it continues.`;
}

export function chipInfo(f: Flag, v: ItemView, ctx: ChipCtx = {}): string | undefined {
  const r = f.reason;
  const restart = canRestart(v.status) && ctx.main !== "restart";
  if (typeof r === "object") {
    if ("dependency" in r) return depInfo(r.dependency, v, ctx);
    if ("doc-approval" in r)
      return (f.kind === "waiting-foreman" && foremanSteps(v, r).join(" ")) || undefined;
    if ("thread-turn" in r) return undefined;
    if ("expert-waiting" in r) return waitInfo(f, v, ctx);
    if ("agent-stopped" in r) return stoppedInfo(f, agentOf(v));
    if ("round-cap" in r)
      return capHolds(r["round-cap"], v)
        ? "The foreman has to decide how it continues."
        : undefined;
    return assertNever(r, "") || undefined;
  }
  switch (r) {
    case "capacity":
      return ctx.inProgress
        ? `${ctx.inProgress.count} of ${ctx.inProgress.limit} items are in progress.`
        : undefined;
    case "merge-permission":
    case "proposal":
    case "merge-refused":
    case "no-agent":
      return undefined;
    case "agent-blocked":
      return waitInfo(f, v, ctx);
    case "pr-verdict":
    case "qa-env":
    case "start-requested":
    case "spike-review":
    case "asked":
    case "close":
      return foremanSteps(v, r).join(" ");
    case "dispatch-failed":
    case "dispatch-lost":
      return restart ? "The agent needs a restart." : undefined;
    case "no-heartbeat":
      return restart ? "The agent may need a restart." : undefined;
    case "terminal-gone":
      return v.type === "spike" ? undefined : "The branch and its pushed commits stay.";
    case "paused": {
      if (closing(v)) return undefined;
      const sha = openAssignment(v)?.lastPushed;
      const parts = [
        v.writable !== false ? "Ask the foreman to resume it." : undefined,
        sha ? `Last pushed: ${sha.slice(0, 7)}.` : undefined,
      ].filter((p): p is string => p !== undefined);
      return parts.length > 0 ? parts.join(" ") : undefined;
    }
    case "seal-mismatch":
      return "The files no longer match the sealed version.";
    case "dag-cap":
      return taskInfo(v);
    case "pr-conflict":
      return itemAssigned(v)
        ? "The agent has to resolve it."
        : "No agent is assigned to resolve it.";
    case "agent-unreachable":
      return `Messages do not arrive.${v.writable !== false ? " Check the agent's terminal." : ""}`;
    case "ci-auth":
      return "Test results of the pull request are not read.";
    case "ci-stalled":
      return "GitHub did not answer in time. Pernix tries again by itself.";
    default:
      return assertNever(r, "") || undefined;
  }
}

export function draftInfo(failed: readonly Pre[]): string | undefined {
  const parts = [
    failed.includes("description-set") && "description",
    failed.includes("agent-set") && "agent",
    failed.includes("model-set") && "model",
  ].filter((p): p is string => typeof p === "string");
  if (parts.length === 0) return undefined;
  const list =
    parts.length === 1 ? parts[0] : `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}`;
  return `Missing before Planned: ${list}.`;
}
