import type { Unit } from "./blocks";

export type Range = { start: number; end: number };

export function snap(blocks: readonly Unit[], a: number, b: number): Range {
  const rows = blocks.slice(Math.min(a, b), Math.max(a, b) + 1);
  return {
    start: Math.min(...rows.map((r) => r.from)),
    end: Math.max(...rows.map((r) => r.to)),
  };
}

/** First and last unit of `r`. Exact lines first: a list item's lines also cover the items nested in it. */
export function rowsOf(units: readonly Unit[], r: Range): [number, number] {
  for (const hit of [
    (u: Unit) => u.from === r.start && u.to === r.end,
    (u: Unit) => u.from >= r.start && u.to <= r.end,
    (u: Unit) => u.from <= r.end && u.to >= r.start,
  ]) {
    const last = units.reduce((l, u, i) => (hit(u) ? i : l), -1);
    if (last >= 0) return [units.findIndex(hit), last];
  }
  return [-1, -1];
}

/** Grows `r` by one unit (line or block) up (-1) or down (1), clamped to the document. */
export function extend(r: Range, blocks: readonly Unit[], dir: -1 | 1): Range {
  if (dir < 0) {
    const prev = blocks.filter((b) => b.from < r.start).at(-1);
    return prev ? { start: prev.from, end: Math.max(prev.to, r.end) } : r;
  }
  const next = blocks.find((b) => b.from > r.end);
  return next ? { ...r, end: next.to } : r;
}
