import type { BoardEntry } from "../api/BoardEntry";
import type { Status } from "../api/Status";

export const STATUSES: readonly Status[] = [
  "draft",
  "planned",
  "specifying",
  "in-progress",
  "code-review",
  "qa",
  "pr",
  "done",
  "abandoned",
];

// DV16: statusSince ascending, then id.
const byKey = (a: BoardEntry, b: BoardEntry) =>
  a.statusSince - b.statusSince || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);

// DS4: no prev (mount, filter change) = full sort, else keep slots unless an id enters the column.
export function columns(
  entries: BoardEntry[],
  prev?: Map<Status, string[]>,
): Map<Status, string[]> {
  const out = new Map<Status, string[]>();
  for (const s of STATUSES) {
    const col = entries.filter((e) => e.status === s);
    const ids = new Set(col.map((e) => e.id));
    const kept = prev?.get(s)?.filter((id) => ids.has(id));
    out.set(s, kept && kept.length === ids.size ? kept : col.sort(byKey).map((e) => e.id));
  }
  return out;
}
