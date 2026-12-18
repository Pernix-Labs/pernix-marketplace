import type { RefObject } from "preact";
import { useEffect, useLayoutEffect, useState } from "preact/hooks";
import { open } from "../ui/Dialog";
import { IconButton } from "../ui/IconButton";
import type { Doc, Unit } from "./blocks";
import { quoteIn } from "./quote";
import { extend, type Range, rowsOf, snap } from "./range";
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

export function unitsAt(d: Doc, root: Element, n: Node | null): number[] | null {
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
  let a = unitsAt(d, root, sel.anchorNode);
  let f = unitsAt(d, root, sel.focusNode);
  // A triple click on the last line ends outside the text.
  if ((!a || !f) && sel.rangeCount) {
    const q = quoteIn(root, sel.getRangeAt(0));
    a = unitsAt(d, root, q?.first ?? null);
    f = unitsAt(d, root, q?.last ?? null);
  }
  if (!a || !f) return null;
  return snap(d.units, Math.min(...a, ...f), Math.max(...a, ...f));
}

export const onEscape = (set: (r: null) => void) => (e: Partial<KeyboardEvent>) => {
  // A popup or dialog over the text answers the Escape first.
  if (e.key !== "Escape" || e.defaultPrevented || open.length) return;
  set(null);
  getSelection()?.removeAllRanges();
};

// The settled range: the DOM range, null when a pointer or key collapsed it in the doc text, undefined to keep the
// range (gutter buttons and "+" own the range).
export function settleTo(r: Range | null, e: { type: string; target: EventTarget | null }) {
  if (r) return r;
  const t = e.target as Element | null;
  return t?.closest?.("button") ? undefined : null;
}

// Where the DOM selection is: a keyup settles only when this changed since the last settle.
const selAt = () => {
  const s = getSelection();
  return s?.rangeCount ? [s.anchorNode, s.anchorOffset, s.focusNode, s.focusOffset] : [];
};

// selectionchange fires mid-drag; the range settles on pointerup/keyup/touchend (DS11).
export function useSelection(d: Doc, doc: RefObject<HTMLElement | null>, on: boolean) {
  const [range, setRange] = useState<Range | null>(null);
  useEffect(() => {
    const el = doc.current;
    if (!on || !el) return;
    // Compared by value at keyup: selectionchange is async and can arrive after the keyup that follows a change.
    let at = selAt();
    // A touch tap collapses the selection after touchend: the next collapse settles once more.
    let tapped = false;
    const change = () => {
      if (tapped && getSelection()?.isCollapsed !== false) {
        tapped = false;
        setRange(null);
      }
    };
    const settle = (e: Event) => {
      // A key that left the DOM selection where it was keeps the range (gutter keys, Tab, Shift).
      const now = selAt();
      if (e.type === "keyup" && now.length === at.length && now.every((v, i) => v === at[i]))
        return;
      // Keys settle only while the DOM selection is in the doc or empty (typing in an editor never settles).
      const a = getSelection()?.anchorNode;
      if (e.type === "keyup" && a && !el.contains(a)) return;
      at = now;
      // A key that chose lines emptied the DOM selection: the range is the key's.
      if (e.type === "keyup" && !now.length) return;
      const r = settleTo(domRange(d, el, getSelection()), e);
      if (e.type === "touchend") tapped = r !== undefined;
      if (r !== undefined) setRange(r);
    };
    let held = false;
    const down = (e: Event) => {
      held = el.contains(e.target as Node);
    };
    const up = (e: Event) => {
      if (held || el.contains(e.target as Node)) settle(e);
      held = false;
    };
    const esc = onEscape(setRange);
    document.addEventListener("selectionchange", change);
    document.addEventListener("keydown", esc);
    document.addEventListener("keyup", settle);
    document.addEventListener("pointerdown", down);
    document.addEventListener("pointerup", up);
    el.addEventListener("touchend", settle);
    return () => {
      document.removeEventListener("selectionchange", change);
      document.removeEventListener("keydown", esc);
      document.removeEventListener("keyup", settle);
      document.removeEventListener("pointerdown", down);
      document.removeEventListener("pointerup", up);
      el.removeEventListener("touchend", settle);
    };
  }, [d, on]);
  return [on ? range : null, setRange] as const;
}

export function selectedText(d: Doc, root: Element, range: Range): string | undefined {
  const s = getSelection();
  const dr = domRange(d, root, s);
  if (!s || !dr || dr.start !== range.start || dr.end !== range.end) return undefined;
  return quoteIn(root, s.getRangeAt(0))?.quote;
}

// The elements of unit `i`: its line marks, else its whole block.
export function unitEls(d: Doc, root: Element, i: number): Element[] {
  const rows = [...root.querySelectorAll(`:not(button)[data-row="${i}"]`)];
  const k = d.blocks.findIndex((b) => b.whole && b.first === i);
  const b = k < 0 ? null : root.querySelector(`[data-block="${k}"]`);
  return rows.length ? rows : b ? [b] : [];
}

export function unitsText(d: Doc, root: Element, range: Range): string | undefined {
  const els = d.units.flatMap((u, i) =>
    u.from >= range.start && u.to <= range.end ? unitEls(d, root, i) : [],
  );
  if (!els.length) return undefined;
  const last = els.reduce((a, b) => (a.contains(b) ? a : b));
  const r = document.createRange();
  r.setStartBefore(els[0]);
  r.setEndAfter(last);
  return quoteIn(root, r)?.quote;
}

// Last line box of the selection: the DOM selection when it is the range, else the last unit of `range` (gutter path).
function lineBox(root: HTMLElement, d: Doc, range: Range): DOMRect | undefined {
  const s = getSelection();
  const dr = domRange(d, root, s);
  if (s && dr && dr.start === range.start && dr.end === range.end) {
    const rs = s.getRangeAt(0).getClientRects();
    if (rs.length) return rs[rs.length - 1];
  }
  const i = rowsOf(d.units, range)[1];
  const el =
    [...root.querySelectorAll(`:not(button)[data-row="${i}"]`)].at(-1) ??
    root.querySelector(`[data-row="${i}"] + .px-annotate__block`) ??
    root.querySelector(`[data-block="${d.blocks.findIndex((b) => i < b.first + b.count)}"]`);
  const rs = el?.getClientRects();
  return rs?.length ? rs[rs.length - 1] : undefined;
}

export function AddPlus(p: {
  range: Range | null;
  doc: Doc;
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
    const range = p.range;
    if (!range || !root) return;
    const place = () => {
      const b = lineBox(root, p.doc, range);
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
