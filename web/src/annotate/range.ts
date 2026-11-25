import type { Unit } from "./blocks";

export type Range = { start: number; end: number };

export function snap(blocks: readonly Unit[], a: number, b: number): Range {
  const rows = blocks.slice(Math.min(a, b), Math.max(a, b) + 1);
  return {
    start: Math.min(...rows.map((r) => r.from)),
    end: Math.max(...rows.map((r) => r.to)),
  };
}

/** Grows `r` by one unit (line or block) up (-1) or down (1), clamped to the document. */
export function extend(r: Range, blocks: readonly Unit[], dir: -1 | 1): Range {
  if (dir < 0) {
    const prev = blocks.filter((b) => b.to < r.start).at(-1);
    return prev ? { ...r, start: prev.from } : r;
  }
  const next = blocks.find((b) => b.from > r.end);
  return next ? { ...r, end: next.to } : r;
}
