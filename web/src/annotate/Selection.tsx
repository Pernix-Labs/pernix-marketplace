import type { RefObject } from "preact";
import { useEffect, useLayoutEffect, useState } from "preact/hooks";
import { Button } from "../ui/Button";
import type { Block } from "./blocks";
import { extend, type Range, snap } from "./range";
import { ADD_NOTE, linesText } from "./text";

type Key = { key: string; shiftKey: boolean };

export function gutterKey(
  r: Range | null,
  blocks: readonly Block[],
  row: number,
  e: Key,
): Range | "add" | null {
  const b = blocks[row];
  if (!b) return null;
  if (e.shiftKey && (e.key === "ArrowUp" || e.key === "ArrowDown"))
    return extend(r ?? snap(blocks, row, row), blocks, e.key === "ArrowUp" ? -1 : 1);
  if (e.key === "Enter" && r && b.from >= r.start && b.to <= r.end) return "add";
  if (e.key === "Enter" || e.key === " ") return snap(blocks, row, row);
  return null;
}

const rowOf = (n: Node | null) =>
  (n instanceof Element ? n : n?.parentElement)?.closest("[data-row]") ?? null;

export function domRange(blocks: readonly Block[], doc: Element, sel: Selection | null) {
  if (!sel || sel.isCollapsed) return null;
  const a = rowOf(sel.anchorNode);
  const f = rowOf(sel.focusNode);
  if (!a || !f || !doc.contains(a) || !doc.contains(f)) return null;
  return snap(blocks, Number(a.getAttribute("data-row")), Number(f.getAttribute("data-row")));
}

export const onEscape = (set: (r: null) => void) => (e: { key: string }) => {
  if (e.key !== "Escape") return;
  set(null);
  getSelection()?.removeAllRanges();
};

// selectionchange fires mid-drag; the range settles on pointerup/keyup/touchend (DS11).
export function useSelection(
  blocks: readonly Block[],
  doc: RefObject<HTMLElement | null>,
  on: boolean,
) {
  const [range, setRange] = useState<Range | null>(null);
  useEffect(() => {
    const el = doc.current;
    if (!on || !el) return;
    let moved = false;
    const change = () => {
      moved = true;
    };
    const settle = () => {
      if (!moved) return;
      moved = false;
      const r = domRange(blocks, el, getSelection());
      if (r) setRange(r);
    };
    const esc = onEscape(setRange);
    document.addEventListener("selectionchange", change);
    document.addEventListener("keydown", esc);
    for (const t of ["pointerup", "keyup", "touchend"]) el.addEventListener(t, settle);
    return () => {
      document.removeEventListener("selectionchange", change);
      document.removeEventListener("keydown", esc);
      for (const t of ["pointerup", "keyup", "touchend"]) el.removeEventListener(t, settle);
    };
  }, [blocks, on]);
  return [on ? range : null, setRange] as const;
}

export function SelectionBar(p: {
  range: Range;
  mobile: boolean;
  onAdd: () => void;
  prefetch: () => void;
}) {
  useEffect(p.prefetch, []);
  useLayoutEffect(() => {
    requestAnimationFrame(() => setTimeout(() => performance.mark("pernix:selection-bar"), 0));
  }, []);
  const text = linesText(p.range.start, p.range.end);
  return (
    <div class={`px-selbar${p.mobile ? " px-selbar--dock" : ""}`}>
      <span class="px-selbar__text">{text}</span>
      <Button variant="primary" size={p.mobile ? "touch" : "sm"} onClick={p.onAdd}>
        {ADD_NOTE}
      </Button>
    </div>
  );
}
