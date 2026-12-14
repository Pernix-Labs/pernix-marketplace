import type { RefObject } from "preact";
import { useLayoutEffect, useRef } from "preact/hooks";
import { open } from "./Dialog";

const EDGE = 8;

type Box = Pick<DOMRect, "left" | "right" | "top" | "bottom" | "height">;

export function inside(r: Box, o: Pick<DOMRect, "top" | "bottom">, w: number, h: number) {
  const gap = r.top - o.bottom;
  const below = h - EDGE - r.top;
  const above = o.top - gap - EDGE;
  const up = r.height > below && above > below;
  const room = up ? above : below;
  return {
    x: Math.max(EDGE - r.left, Math.min(0, w - EDGE - r.right)),
    y: up ? o.top - gap - Math.min(r.height, room) - r.top : 0,
    max: r.height > room ? room : null,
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
    const place = () => {
      const at = el.scrollTop;
      el.style.margin = el.style.maxHeight = "";
      const r = el.getBoundingClientRect();
      const o = opener.current?.getBoundingClientRect() ?? { top: r.top, bottom: r.top };
      const p = inside(r, o, document.documentElement.clientWidth, innerHeight);
      // Margins, not a transform: a transformed popup still widens the page's scroll area.
      el.style.margin = `${p.y}px ${-p.x}px 0 ${p.x}px`;
      if (p.max !== null) el.style.maxHeight = `${p.max}px`;
      el.scrollTop = at;
    };
    place();
    const size = new ResizeObserver(place);
    size.observe(el);
    addEventListener("resize", place);
    return () => {
      size.disconnect();
      removeEventListener("resize", place);
    };
  }, []);
}

/** Focuses `start(root)`, or the popup itself (give it `tabIndex={-1}`), closes on a press outside and on an Escape while nothing has focus, and gives focus back on unmount. */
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
    (start(root) ?? root).focus();
    const outside = (e: PointerEvent) => {
      const t = e.target as Node;
      if (root.contains(t) || opener?.current?.contains(t)) return;
      pressed = true;
      close.current();
    };
    // The popup's own handler misses Escape once its focused row is disabled or gone.
    const onKey = (e: KeyboardEvent) => {
      const at = document.activeElement;
      if (e.key !== "Escape" || e.defaultPrevented || open.at(-1) !== root) return;
      if (at && at !== document.body) return;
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
