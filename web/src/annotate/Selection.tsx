import type { RefObject } from "preact";
import { useEffect, useLayoutEffect, useState } from "preact/hooks";
import { IconButton } from "../ui/IconButton";
import type { Doc, Unit } from "./blocks";
import { extend, type Range, snap } from "./range";
import { ADD_NOTE, linesText } from "./text";

type Key = { key: string; shiftKey: boolean };

export function gutterKey(
  r: Range | null,
  units: readonly Unit[],
  row: number,
  e: Key,
): Range | "add" | null {
  const u = units[row];
  if (!u) return null;
  if (e.shiftKey && (e.key === "ArrowUp" || e.key === "ArrowDown"))
    return extend(r ?? snap(units, row, row), units, e.key === "ArrowUp" ? -1 : 1);
  if (e.key === "Enter" && r && u.from >= r.start && u.to <= r.end) return "add";
  if (e.key === "Enter" || e.key === " ") return snap(units, row, row);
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
  return snap(d.units, Math.min(...a, ...f), Math.max(...a, ...f));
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

// Last line box of the selection: the DOM selection inside the doc, else the `range.end` unit (gutter keyboard path).
function lineBox(root: HTMLElement, units: readonly Unit[], end: number): DOMRect | undefined {
  const s = getSelection();
  const r = s && !s.isCollapsed && s.rangeCount ? s.getRangeAt(0) : null;
  if (r && root.contains(r.commonAncestorContainer)) {
    const rs = r.getClientRects();
    if (rs.length) return rs[rs.length - 1];
  }
  const i = units.findIndex((u) => u.to >= end);
  const el =
    [...root.querySelectorAll(`.px-annotate__block [data-row="${i}"]`)].at(-1) ??
    root.querySelector(`[data-row="${i}"] + .px-annotate__block`);
  const rs = el?.getClientRects();
  return rs?.length ? rs[rs.length - 1] : undefined;
}

export function AddPlus(p: {
  range: Range | null;
  units: readonly Unit[];
  docRef: RefObject<HTMLElement | null>;
  mobile: boolean;
  onAdd: () => void;
  prefetch: () => void;
}) {
  const [top, setTop] = useState<string>();
  const on = !!p.range;
  useEffect(() => {
    if (on) p.prefetch();
  }, [on]);
  useLayoutEffect(() => {
    const root = p.docRef.current;
    const end = p.range?.end;
    if (end === undefined || !root) return;
    const place = () => {
      const b = lineBox(root, p.units, end);
      if (b) setTop(`${b.top + b.height / 2 - root.getBoundingClientRect().top}px`);
    };
    place();
    requestAnimationFrame(() => setTimeout(() => performance.mark("pernix:selection-bar"), 0));
    const ro = new ResizeObserver(place);
    ro.observe(root);
    return () => ro.disconnect();
  }, [p.range]);
  if (!p.range) return null;
  return (
    <IconButton
      icon="plus"
      variant="ghost"
      size={p.mobile ? "touch" : "sm"}
      label={`${ADD_NOTE} on ${linesText(p.range.start, p.range.end).toLowerCase()}`}
      class="px-addplus"
      style={{ top }}
      onClick={p.onAdd}
    />
  );
}
