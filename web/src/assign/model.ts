import type {
  Applied,
  AssigneeView,
  AssignmentEnd,
  AssignmentView,
  CommandKind,
  ItemView,
} from "../api";
import { action, command } from "../client/routes";
import { assertNever } from "../text/never";
import { type RuleCtx, ruleText } from "../text/rules";
import { age } from "../time";

export const ago = (ms: number, now: number) => {
  const a = age(ms, now);
  return a === "now" ? a : `${a} ago`;
};

// Same format as item/HistoryList dayTimeText; importing that module splits the ItemPage chunk.
export const dayTimeText = (ms: number) => {
  const d = new Date(ms);
  const day = d.toLocaleDateString("en-GB", { day: "numeric", month: "short" });
  return `${day} ${d.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false })}`;
};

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

export type Sent = { ok: true; applied: Applied } | { ok: false; error: string };

/** One key per gesture; a network loss retries once with the same key (DS14). */
export async function sendCommand(
  id: string,
  body: CommandKind,
  failed: string,
  ctx: RuleCtx = {},
): Promise<Sent> {
  const send = action((key: string) => command(id, body, key));
  let r = await send();
  if (!r.ok && r.fail.type === "network") r = await send();
  if (r.ok) return { ok: true, applied: r.value };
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
