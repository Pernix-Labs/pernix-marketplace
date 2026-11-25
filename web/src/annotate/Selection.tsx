import type { RefObject } from "preact";
import { useEffect, useLayoutEffect, useState } from "preact/hooks";
import { Button } from "../ui/Button";
import type { Block, Doc, Unit } from "./blocks";
import { extend, type Range, snap } from "./range";
import { ADD_NOTE, linesText } from "./text";

type Key = { key: string; shiftKey: boolean };

// range.ts reads only from/to of its Block[] argument.
export const pick = (units: readonly Unit[], a: number, b: number) =>
  snap(units as readonly Block[], a, b);

export function gutterKey(
  r: Range | null,
  units: readonly Unit[],
  row: number,
  e: Key,
): Range | "add" | null {
  const u = units[row];
  if (!u) return null;
  if (e.shiftKey && (e.key === "ArrowUp" || e.key === "ArrowDown"))
    return extend(
      r ?? pick(units, row, row),
      units as readonly Block[],
      e.key === "ArrowUp" ? -1 : 1,
    );
  if (e.key === "Enter" && r && u.from >= r.start && u.to <= r.end) return "add";
  if (e.key === "Enter" || e.key === " ") return pick(units, row, row);
  return null;
}

function unitsAt(d: Doc, root: Element, n: Node | null): number[] | null {
  const e = n instanceof Element ? n : n?.parentElement;
  const u = e?.closest("[data-row]");
  const hit = u ?? e?.closest("[data-block]");
  if (!hit || !root.contains(hit)) return null;
  if (u) return [Number(u.getAttribute("data-row"))];
  const b = d.blocks[Number(hit.getAttribute("data-block"))];
  return b ? [b.first, b.first + b.count - 1] : null;
}

export function domRange(d: Doc, root: Element, sel: Selection | null) {
  if (!sel || sel.isCollapsed) return null;
  const a = unitsAt(d, root, sel.anchorNode);
  const f = unitsAt(d, root, sel.focusNode);
  if (!a || !f) return null;
  return pick(d.units, Math.min(...a, ...f), Math.max(...a, ...f));
}

export const onEscape = (set: (r: null) => void) => (e: { key: string }) => {
  if (e.key !== "Escape") return;
  set(null);
  getSelection()?.removeAllRanges();
};

// selectionchange fires mid-drag; the range settles on pointerup/keyup/touchend (DS11).
export function useSelection(d: Doc, doc: RefObject<HTMLElement | null>, on: boolean) {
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
      const r = domRange(d, el, getSelection());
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
  }, [d, on]);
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
