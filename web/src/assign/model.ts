import type {
  Applied,
  AssigneeView,
  AssignmentEnd,
  AssignmentView,
  CommandKind,
  ItemView,
} from "../api";
import { command } from "../client/routes";
import { assertNever } from "../text/never";
import { type RuleCtx, ruleText } from "../text/rules";
import { READ_ONLY, RECONNECT } from "../threads/title";
import { age, hhmm } from "../time";

export const ago = (ms: number, now: number) => {
  const a = age(ms, now);
  return a === "now" ? a : `${a} ago`;
};

export const dayTimeText = (ms: number) =>
  `${new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "short" })} ${hhmm(ms)}`;

export const assigneeOf = (a: AssignmentView): AssigneeView =>
  typeof a.actor === "object"
    ? {
        agent: {
          handle: a.actor.agent.handle,
          agent: a.actor.agent.agent,
          model: a.actor.agent.model,
        },
      }
    : "none";

const handleOf = (a: AssignmentView) => (typeof a.actor === "object" ? a.actor.agent.handle : "");

export function livenessLine(a: AssignmentView, now: number): string {
  const h = handleOf(a).slice(0, 11);
  const l = a.liveness;
  if (!l || l.state === "unknown") return `${h} · no recent status`;
  const line = `${h} · ${l.state} · ${age(l.since, now)}`;
  if (l.observedAgeMs === null) return line;
  const seen = ago(now - l.observedAgeMs, now);
  return `${line} · as of ${seen}`;
}

export function endText(end: AssignmentEnd | null): string {
  if (!end) return "Running";
  switch (end.reason) {
    case "done":
      return "Done";
    case "dropped":
      return "Dropped";
    case "failed":
      return end.cause ? `Failed: ${end.cause}` : "Failed";
    case "superseded":
      return "Superseded";
    default:
      return assertNever(end.reason, "Ended");
  }
}

export const attempts = (v: ItemView) => v.assignments.map((a, i) => ({ n: i + 1, a })).reverse();

export const openAssignment = (v: ItemView) => v.assignments.find((a) => a.end === null);

export const isGone = (v: ItemView) =>
  openAssignment(v)?.liveness?.state === "gone" ||
  v.flags.some((f) => f.kind === "attention" && f.reason === "terminal-gone");

export const offReason = (v: ItemView, writable: boolean) =>
  !v.writable ? READ_ONLY : writable ? undefined : RECONNECT;

export type Sent = { ok: true; applied: Applied } | { ok: false; error: string };

const held = new Map<string, string>();

/** DS14: one key per item and body until a 200, so the next press after a failure replays it; a network loss retries once. */
export async function sendCommand(
  id: string,
  body: CommandKind,
  failed: string,
  ctx: RuleCtx = {},
): Promise<Sent> {
  const slot = id + JSON.stringify(body);
  const key = held.get(slot) ?? crypto.randomUUID();
  held.set(slot, key);
  let r = await command(id, body, key);
  if (!r.ok && r.fail.type === "network") r = await command(id, body, key);
  if (r.ok) {
    held.delete(slot);
    return { ok: true, applied: r.value };
  }
  const f = r.fail;
  if (f.type === "api" && f.status < 500 && f.status !== 401) {
    const d = f.error.detail;
    return {
      ok: false,
      error: "rule" in d ? ruleText(d.rule, ctx, f.error.message) : f.error.message,
    };
  }
  return { ok: false, error: failed };
}
