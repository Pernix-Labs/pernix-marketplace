import type { RefObject } from "preact";
import { useLayoutEffect, useRef } from "preact/hooks";
import { open } from "./Dialog";

const EDGE = 8;

type Box = Pick<DOMRect, "left" | "right" | "top" | "bottom" | "height">;

export function inside(
  r: Box,
  o: Pick<DOMRect, "top" | "bottom">,
  w: number,
  h: number,
  keep?: boolean,
) {
  const gap = r.top - o.bottom;
  const below = h - EDGE - r.top;
  const above = o.top - gap - EDGE;
  const up = keep ?? (r.height > below && above > below);
  const room = up ? above : below;
  return {
    x: Math.max(EDGE - r.left, Math.min(0, w - EDGE - r.right)),
    y: up ? o.top - gap - Math.min(r.height, room) - r.top : 0,
    max: r.height > room ? room : null,
    up,
  };
}

/** Keeps the absolutely placed popup `ref` on screen. Call it before any effect that moves focus into the popup. */
export function useOnScreen(
  ref: RefObject<HTMLElement | null>,
  opener: RefObject<HTMLElement | null>,
): void {
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || getComputedStyle(el).position !== "absolute") return;
    // A dialog's body clips an absolute popup, so there it is fixed, held at its CSS place beside its box.
    const body = el.closest(".px-dialog__body");
    const box = body && el.offsetParent;
    const panel = body?.closest(".px-dialog");
    const from = el.getBoundingClientRect();
    const was = box?.getBoundingClientRect();
    if (box) el.style.position = "fixed";
    // A popup that grows keeps its side and its content's place by its opener: options never move under the pointer.
    let up: boolean | undefined;
    const rel = () =>
      (el.firstElementChild?.getBoundingClientRect().top ?? 0) -
      (opener.current?.getBoundingClientRect().top ?? 0);
    let last: number | null = null;
    const keep = () => {
      last = rel();
    };
    const place = () => {
      const at = el.scrollTop;
      el.style.margin = el.style.maxHeight = "";
      const b = box?.getBoundingClientRect();
      if (b && was)
        for (const k of ["left", "top", "width"] as const)
          el.style[k] = `${b[k] + from[k] - was[k]}px`;
      const r = el.getBoundingClientRect();
      const o = opener.current?.getBoundingClientRect() ?? { top: r.top, bottom: r.top };
      // In a dialog it stays within the panel's sides, not only the window's.
      const d = panel?.getBoundingClientRect() ?? {
        left: 0,
        width: document.documentElement.clientWidth,
      };
      const p = inside(
        { ...r.toJSON(), left: r.left - d.left, right: r.right - d.left },
        o,
        d.width,
        innerHeight,
        up,
      );
      up = p.up;
      el.toggleAttribute("data-up", up);
      // Margins, not a transform: a transformed popup still widens the page's scroll area.
      el.style.margin = `${p.y}px ${-p.x}px 0 ${p.x}px`;
      if (p.max !== null) el.style.maxHeight = `${p.max}px`;
      el.scrollTop = at;
      if (last !== null) el.scrollTop += rel() - last;
      keep();
    };
    place();
    const size = new ResizeObserver(place);
    size.observe(el);
    if (opener.current) size.observe(opener.current);
    if (body) size.observe(body);
    body?.addEventListener("scroll", place);
    el.addEventListener("scroll", keep);
    addEventListener("resize", place);
    return () => {
      el.removeEventListener("scroll", keep);
      size.disconnect();
      body?.removeEventListener("scroll", place);
      removeEventListener("resize", place);
    };
  }, []);
}

/** Focuses `start(root)`, or the popup itself (give it `tabIndex={-1}`), closes on a press outside and, while it is the layer opened last, on an Escape wherever the focus is, and gives focus back on unmount. */
export function usePopup(
  ref: RefObject<HTMLElement | null>,
  onClose: () => void,
  start: (root: HTMLElement) => HTMLElement | null,
  opener?: RefObject<HTMLElement | null>,
): void {
  const close = useRef(onClose);
  close.current = onClose;

  // Layout, not passive: after paint, a key may have missed the popup and a newer one may have focus.
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    // Not the active element first: Safari focuses `main`, not the clicked button in it.
    const back = opener?.current ?? (document.activeElement as HTMLElement | null);
    let pressed = false;
    // No page scroll: the popup is on screen, and during a dialog's open animation a focus scroll moved the dialog body.
    const first = start(root) ?? root;
    first.focus({ preventScroll: true });
    const below = first.getBoundingClientRect().bottom - root.getBoundingClientRect().bottom;
    if (below > 0) root.scrollTop += below;
    const outside = (e: PointerEvent) => {
      const t = e.target as Node;
      if (root.contains(t) || opener?.current?.contains(t)) return;
      pressed = true;
      close.current();
    };
    // On the document: the focus may be outside the popup or nowhere.
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || open.at(-1) !== root) return;
      e.preventDefault();
      close.current();
    };
    open.push(root);
    document.addEventListener("pointerdown", outside);
    document.addEventListener("keydown", onKey);
    return () => {
      open.splice(open.indexOf(root), 1);
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("pointerdown", outside);
      const now = document.activeElement;
      if (now && now !== document.body && !root.contains(now)) return;
      // A scroll during the press would move the pressed control away before its click.
      if (back?.isConnected) back.focus({ preventScroll: pressed });
    };
  }, []);
}
