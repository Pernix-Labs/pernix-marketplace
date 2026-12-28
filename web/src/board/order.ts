import type { BoardEntry } from "../api/BoardEntry";
import type { Priority } from "../api/Priority";
import type { Size } from "../api/Size";
import type { Status } from "../api/Status";
import { store } from "../store";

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

const PRIORITY = { urgent: 0, high: 1, medium: 2, low: 3 } satisfies Record<Priority, number>;
const SIZE = { tiny: 0, small: 1, medium: 2, large: 3 } satisfies Record<Size, number>;
/** Draft and Planned only; 0 elsewhere keeps today's order. Missing: medium, after large. */
const rank = (e: BoardEntry) =>
  e.status === "draft" || e.status === "planned"
    ? PRIORITY[e.priority ?? "medium"] * 5 + (e.size ? SIZE[e.size] : 4)
    : 0;

// R6.1, R6.2: rank, then statusSince (dir 1 ascending, -1 descending), then id.
const byKey = (dir: number) => (a: BoardEntry, b: BoardEntry) =>
  rank(a) - rank(b) ||
  dir * (a.statusSince - b.statusSince) ||
  (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);

/** Columns the newest-first choice reverses: all but Draft and Planned (it_6e089dff77). */
export const TIMED: readonly Status[] = STATUSES.filter((s) => s !== "draft" && s !== "planned");

const NEWEST = "pernix.board.newest";
// Newest first is the default (it_1a97a48159): only a saved "0" means oldest first.
const savedNewest = () => {
  try {
    return localStorage.getItem(NEWEST) !== "0";
  } catch {
    return true;
  }
};
export const newest = store(savedNewest());
export function setNewest(on: boolean): void {
  try {
    localStorage.setItem(NEWEST, on ? "1" : "0");
  } catch {}
  newest.set(on);
}

// DS4: no prev (mount, filter change) = full sort. Else keep slots unless an id enters or leaves
// the column or a card's rank changed since `before` (the last render, R6.4). Category is not ranked.
export function columns(
  entries: BoardEntry[],
  prev?: Map<Status, string[]>,
  before = entries,
  newestFirst = false,
): Map<Status, string[]> {
  const ranks = new Map(before.map((e) => [e.id, rank(e)]));
  const out = new Map<Status, string[]>();
  for (const s of STATUSES) {
    const col = entries.filter((e) => e.status === s);
    const ids = new Set(col.map((e) => e.id));
    const was = prev?.get(s);
    const same =
      was?.length === ids.size &&
      was.every((id) => ids.has(id)) &&
      col.every((e) => ranks.get(e.id) === rank(e));
    out.set(
      s,
      same && was
        ? was
        : col.sort(byKey(newestFirst && TIMED.includes(s) ? -1 : 1)).map((e) => e.id),
    );
  }
  return out;
}
