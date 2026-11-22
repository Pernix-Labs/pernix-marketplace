import type { BoardEntry } from "../api/BoardEntry";
import type { Status } from "../api/Status";

const LIFECYCLE = {
  draft: 0,
  planned: 1,
  specifying: 2,
  "in-progress": 3,
  "code-review": 4,
  qa: 5,
  pr: 6,
  done: 7,
  abandoned: 8,
} satisfies Record<Status, number>;
export const STATUSES = Object.keys(LIFECYCLE) as readonly Status[];

// DV16: statusSince ascending, then id.
const byKey = (a: BoardEntry, b: BoardEntry) =>
  a.statusSince - b.statusSince || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);

// DS4: no prev (mount, filter change) = full sort, else keep slots unless an id enters or leaves the column.
export function columns(
  entries: BoardEntry[],
  prev?: Map<Status, string[]>,
): Map<Status, string[]> {
  const out = new Map<Status, string[]>();
  for (const s of STATUSES) {
    const col = entries.filter((e) => e.status === s);
    const ids = new Set(col.map((e) => e.id));
    const was = prev?.get(s);
    const same = was?.length === ids.size && was.every((id) => ids.has(id));
    out.set(s, same && was ? was : col.sort(byKey).map((e) => e.id));
  }
  return out;
}
