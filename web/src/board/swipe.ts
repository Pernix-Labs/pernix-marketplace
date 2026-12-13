import { EDGE, past, SLOP } from "./drag";

const MIN = 48;

/** One sideways swipe on the phone board presses the switcher's Previous or Next button once. */
export function attachSwipe(root: HTMLElement, signal: AbortSignal): void {
  let from: { x: number; y: number } | null = null;
  let sideways = false;
  const drop = () => {
    from = null;
  };
  root.addEventListener(
    "touchstart",
    (e) => {
      const t = e.touches[0];
      const el = e.target as Element;
      sideways = false;
      const ours =
        e.touches.length === 1 &&
        !el.closest(".px-fb-mobile, .px-scrim") &&
        // The browser's back swipe starts at the edge; a zoomed page pans sideways.
        t.clientX >= EDGE &&
        t.clientX <= innerWidth - EDGE &&
        (visualViewport?.scale ?? 1) < 1.1;
      from = ours ? { x: t.clientX, y: t.clientY } : null;
    },
    { passive: true, signal },
  );
  root.addEventListener(
    "touchmove",
    (e) => {
      if (!from) return;
      const dx = e.touches[0].clientX - from.x;
      const dy = e.touches[0].clientY - from.y;
      if (!sideways) {
        if (!past(dx, dy, SLOP)) return;
        if (Math.abs(dx) <= Math.abs(dy)) return drop();
        sideways = true;
      }
      if (e.cancelable) e.preventDefault();
    },
    { passive: false, signal },
  );
  root.addEventListener(
    "touchend",
    (e) => {
      if (!from || !sideways) return drop();
      const dx = e.changedTouches[0].clientX - from.x;
      const dy = e.changedTouches[0].clientY - from.y;
      drop();
      if (Math.abs(dx) < MIN || Math.abs(dx) <= Math.abs(dy)) return;
      // A long press opened the Move to sheet under this finger.
      if (document.querySelector(".px-scrim")) return;
      const [prev, next] = root.querySelectorAll<HTMLElement>(".px-switch > .px-iconbtn");
      (dx < 0 ? next : prev)?.click();
    },
    { signal },
  );
  root.addEventListener("touchcancel", drop, { signal });
}
