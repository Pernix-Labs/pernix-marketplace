import type { BoardEntry, Flag, FlagReason } from "../api";

export type Group = "merge" | "doc" | "proposal" | "thread" | "blocked";
export type Row = { entry: BoardEntry; flag: Flag; href: string };
export type NeedsGroup = { group: Group; rows: Row[] };

export function group(r: FlagReason): Group | null {
  if (typeof r === "object") {
    if ("doc-approval" in r) return "doc";
    if ("thread-turn" in r) return "thread";
    if ("dependency" in r || "round-cap" in r) return null;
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
      return null;
    default:
      r satisfies never;
      return null;
  }
}

function href(id: string, r: FlagReason, g: Group): string {
  const base = `/items/${id}`;
  if (typeof r === "object" && "doc-approval" in r) return `${base}/docs?doc=${r["doc-approval"]}`;
  if (typeof r === "object" && "thread-turn" in r)
    return `${base}/threads?thread=${r["thread-turn"]}`;
  return g === "blocked" ? `${base}/assignments` : base;
}

/** D7: every entry with a `waiting-human` flag, once, under its oldest one; groups and rows oldest first. */
export function needsGroups(entries: readonly BoardEntry[]): NeedsGroup[] {
  const by = new Map<Group, Row[]>();
  for (const entry of entries) {
    const waiting = entry.flags.filter((f) => f.kind === "waiting-human" && group(f.reason));
    if (waiting.length === 0) continue;
    const flag = waiting.reduce((a, b) => (b.raisedAt < a.raisedAt ? b : a));
    const g = group(flag.reason) as Group;
    const rows = by.get(g) ?? [];
    rows.push({ entry, flag, href: href(entry.id, flag.reason, g) });
    by.set(g, rows);
  }
  const out = [...by].map(([g, rows]) => ({
    group: g,
    rows: rows.sort((a, b) => a.flag.raisedAt - b.flag.raisedAt),
  }));
  return out.sort((a, b) => a.rows[0].flag.raisedAt - b.rows[0].flag.raisedAt);
}
