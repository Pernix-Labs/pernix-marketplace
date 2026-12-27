import type { AgentWait, BoardEntry, Flag, FlagReason } from "../api";
import { type Group, group } from "./waits";

export { type Group, group, TITLES } from "./waits";

export type Row = { entry: BoardEntry; flag: Flag; href: string; wait?: AgentWait };
export type NeedsGroup = { group: Group; rows: Row[] };

function href(id: string, r: FlagReason, g: Group): string {
  const base = `/items/${id}`;
  if (typeof r === "object" && "doc-approval" in r) return `${base}/docs?doc=${r["doc-approval"]}`;
  if (typeof r === "object" && "thread-turn" in r)
    return `${base}/threads?thread=${r["thread-turn"]}`;
  return g === "blocked" ? `${base}/assignments` : base;
}

/** D7: every entry with a `waiting-human` flag, once, under its oldest one; rows oldest first, groups "Your turn in a thread" first, then oldest first. */
export function needsGroups(entries: readonly BoardEntry[]): NeedsGroup[] {
  const by = new Map<Group, Row[]>();
  for (const entry of entries) {
    const waiting = entry.flags.filter((f) => f.kind === "waiting-human" && group(f.reason));
    if (waiting.length === 0) continue;
    const flag = waiting.reduce((a, b) => (b.raisedAt < a.raisedAt ? b : a));
    const g = group(flag.reason) as Group;
    const rows = by.get(g) ?? [];
    rows.push({ entry, flag, href: href(entry.id, flag.reason, g), wait: entry.wait });
    by.set(g, rows);
  }
  const out = [...by].map(([g, rows]) => ({
    group: g,
    rows: rows.sort((a, b) => a.flag.raisedAt - b.flag.raisedAt),
  }));
  const thread = (g: NeedsGroup) => (g.group === "thread" ? 0 : 1);
  return out.sort(
    (a, b) => thread(a) - thread(b) || a.rows[0].flag.raisedAt - b.rows[0].flag.raisedAt,
  );
}
