import type {
  Applied,
  AssigneeView,
  AssignmentEnd,
  AssignmentView,
  CommandKind,
  EventView,
  ItemView,
  RoleAgentLevel,
  SystemStatus,
} from "../api";
import type { Fail } from "../client/http";
import { newKey } from "../client/key";
import { command } from "../client/routes";
import { onResync, subscribe } from "../live";
import { assertNever } from "../text/never";
import { type RuleCtx, ruleText } from "../text/rules";
import { RECONNECT, readOnlyText } from "../threads/title";
import { age, hhmm } from "../time";
import { toast } from "../ui/toasts";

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

export function livenessLine(a: AssignmentView, now: number): string {
  const l = a.liveness;
  if (!l || l.state === "unknown") return "no recent status";
  const line = `${l.state} · ${age(l.since, now)}`;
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

export const canStart = (v: ItemView) =>
  v.status === "planned" && v.assignee !== "human" && !openAssignment(v);

export const isGone = (v: ItemView) =>
  openAssignment(v)?.liveness?.state === "gone" ||
  v.flags.some((f) => f.kind === "attention" && f.reason === "terminal-gone");

export const itemAssigned = (v: ItemView) => !!openAssignment(v) && !isGone(v);

export const offReason = (v: ItemView, writable: boolean, system: SystemStatus | null) =>
  readOnlyText(v, system) ?? (writable ? undefined : RECONNECT);

export function agentLine(agent: string | null, model: string | null, effort: string | null) {
  const own = [model, effort && `effort ${effort}`].filter(Boolean);
  return [agent || (own.length ? "No agent" : ""), ...own].filter(Boolean).join(" · ");
}

export const LEVEL: Record<RoleAgentLevel, string> = {
  start: "this start",
  item: "item",
  project: "project default",
  global: "default for all of Pernix",
  "built-in": "built-in default",
};

export type Sent = { ok: true; applied: Applied } | { ok: false; error: string };

// The daemon replays a key from any point in the item's history, so a key lives only while the item is unchanged (review 2 F2).
// An event a key of ours produced is not a change by someone else, so it keeps the keys (fix r2).
// One key per setting: a later command for the same setting replaces it, also when its own reply is lost (review 4 F9).
type Held = Map<string, { cmd: string; key: string }>;
const held = new Map<string, Held>();
// shortcut: `mine` keeps every key this tab sent (one UUID per new command), clear it if a tab ever sends thousands.
const mine = new Set<string>();
subscribe((e) => mine.has(e.id.key) || held.delete(e.id.item));
onResync(() => held.clear());

/** A command and the one that undoes it share a setting. */
const settingOf = (c: CommandKind): string => {
  switch (c.kind) {
    case "set-role-agent":
      return `${c.kind} ${c.role}`;
    case "cancel-start-request":
      return "request-start";
    case "revoke-merge":
      return "grant-merge";
    default:
      return c.kind;
  }
};

/** DS14: one key per item and body until a 200 or another command for the same setting, so the next press after a failure replays it; a network loss retries once. */
export async function sendCommand(
  id: string,
  body: CommandKind,
  failed: string,
  ctx: RuleCtx = {},
): Promise<Sent> {
  const keys: Held = held.get(id) ?? new Map();
  held.set(id, keys);
  const setting = settingOf(body);
  const cmd = JSON.stringify(body);
  const old = keys.get(setting);
  const key = old?.cmd === cmd ? old.key : newKey();
  keys.set(setting, { cmd, key });
  mine.add(key);
  let r = await command(id, body, key);
  if (!r.ok && r.fail.type === "network") r = await command(id, body, key);
  if (r.ok) {
    if (keys.get(setting)?.key === key) keys.delete(setting);
    return { ok: true, applied: r.value };
  }
  return { ok: false, error: refusalText(r.fail, failed, ctx) };
}

export function refusalText(f: Fail, failed: string, ctx: RuleCtx = {}): string {
  if (f.type !== "api" || f.status >= 500 || f.status === 401) return failed;
  const d = f.error.detail;
  return "rule" in d ? ruleText(d.rule, ctx, f.error.message) : f.error.message;
}

export type Apply = {
  set?(v: ItemView, events: EventView[]): void;
  fresh?(): unknown;
  say?(text: string): void;
};

export async function sendApplied(
  id: string,
  body: CommandKind,
  failed: string,
  to: Apply,
  done?: string,
  ctx?: RuleCtx,
): Promise<boolean> {
  const r = await sendCommand(id, body, failed, ctx);
  if (!r.ok) {
    toast("error", r.error);
    to.say?.(r.error);
    return false;
  }
  if (r.applied.itemView) to.set?.(r.applied.itemView, r.applied.events);
  else void to.fresh?.();
  if (done) to.say?.(done);
  return true;
}
