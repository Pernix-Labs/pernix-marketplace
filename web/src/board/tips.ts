import { announce } from "../ui/copy";
import type { Tips } from "./drag";

const GAP = 6;
const EDGE = 8;

const sameRect = (a: DOMRect, b: DOMRect | null) =>
  !!b && a.left === b.left && a.top === b.top && a.width === b.width && a.height === b.height;

/** `early`: the last click before this code was loaded; on an "i" it opens its tooltip now. */
export function attachTips(root: HTMLElement, host = ".px-card", early?: Event): Tips {
  const ac = new AbortController();
  const { signal } = ac;
  let tip: HTMLDivElement | null = null;
  let anchor: HTMLElement | null = null;
  let rect: DOMRect | null = null;
  // Opened by an arrow key and no wheel or key since: a scroll is the one Tab started, not the person's.
  let follow = false;

  const node = () => {
    if (!tip) {
      tip = document.createElement("div");
      tip.className = "px-cardtip";
      tip.setAttribute("role", "tooltip");
      tip.hidden = true;
      document.body.append(tip);
    }
    return tip;
  };

  const close = () => {
    anchor = null;
    rect = null;
    if (tip) tip.hidden = true;
  };

  const place = (t: HTMLDivElement, icon: HTMLElement) => {
    const r = icon.getBoundingClientRect();
    const above = r.top - t.offsetHeight - GAP;
    // In a popup of chips, above would cover the chip before it.
    const below = above < 0 || icon.closest(".px-popover");
    t.style.top = `${below ? r.bottom + GAP : above}px`;
    const left = r.left + r.width / 2 - t.offsetWidth / 2;
    t.style.left = `${Math.min(Math.max(left, EDGE), innerWidth - t.offsetWidth - EDGE)}px`;
  };

  const show = (icon: HTMLElement) => {
    const t = node();
    anchor = icon;
    follow = false;
    rect = icon.getBoundingClientRect();
    t.textContent = icon.dataset.tip ?? "";
    t.hidden = false;
    place(t, icon);
  };

  // The open tooltip box and the strip between it and its icon, where they overlap sideways.
  const near = (x: number, y: number) => {
    if (!anchor || !tip || tip.hidden) return false;
    const b = tip.getBoundingClientRect();
    const r = anchor.getBoundingClientRect();
    const inside = (l: number, t: number, rt: number, bt: number) =>
      x >= l && x <= rt && y >= t && y <= bt;
    return (
      inside(b.left, b.top, b.right, b.bottom) ||
      inside(
        Math.max(b.left, r.left),
        Math.min(b.bottom, r.bottom),
        Math.min(b.right, r.right),
        Math.max(b.top, r.top),
      )
    );
  };

  document.addEventListener(
    "pointermove",
    (e) => {
      if (e.pointerType === "touch" || e.buttons) return;
      if (near(e.clientX, e.clientY)) return;
      const hits = document.elementsFromPoint(e.clientX, e.clientY);
      // Only the top layer counts: a menu or toast may lie over the card.
      const card = hits[0]?.closest(host);
      const icon =
        card &&
        root.contains(card) &&
        hits.find(
          (h): h is HTMLElement =>
            h instanceof HTMLElement && h.hasAttribute("data-tip") && card.contains(h),
        );
      if (!icon || hits[0]?.closest(".px-copy")) return close();
      if (icon !== anchor) show(icon);
    },
    { signal },
  );
  document.addEventListener("pointerdown", close, { capture: true, signal });
  document.documentElement.addEventListener("pointerleave", close, { signal });
  // Every popup takes the focus when it opens, also one opened by a key.
  document.addEventListener(
    "focusin",
    (e) => {
      if (anchor && !anchor.closest(host)?.contains(e.target as Node)) close();
    },
    { signal },
  );
  document.addEventListener(
    "scroll",
    () => {
      if (follow && tip && anchor?.isConnected) {
        rect = anchor.getBoundingClientRect();
        place(tip, anchor);
      } else if (anchor && (!anchor.isConnected || !sameRect(anchor.getBoundingClientRect(), rect)))
        close();
    },
    { capture: true, passive: true, signal },
  );
  // Capture: runs before the arrow key below sets `follow` again.
  for (const type of ["wheel", "keydown"])
    document.addEventListener(
      type,
      () => {
        follow = false;
      },
      { capture: true, passive: true, signal },
    );
  addEventListener(
    "resize",
    () => {
      if (anchor && (!anchor.isConnected || !sameRect(anchor.getBoundingClientRect(), rect)))
        close();
    },
    { signal },
  );

  document.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "Escape") return;
      // Its own layer: this Escape does not also close a dialog around the "i".
      if (anchor?.matches(".px-info")) e.preventDefault();
      close();
    },
    { capture: true, signal },
  );
  root.addEventListener(
    "keydown",
    (e) => {
      const t = e.target;
      if (!(t instanceof Element) || !t.matches(".px-card__link")) return;
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
      const card = t.closest(".px-card");
      const icons = card ? [...card.querySelectorAll<HTMLElement>("[data-tip]")] : [];
      if (!card || icons.length === 0) return;
      e.preventDefault();
      const at = anchor && card.contains(anchor) ? icons.indexOf(anchor) : -1;
      const right = e.key === "ArrowRight";
      const next =
        at < 0
          ? right
            ? 0
            : icons.length - 1
          : right
            ? Math.min(at + 1, icons.length - 1)
            : Math.max(at - 1, 0);
      // Instant: the board scrolls smoothly by CSS, and a scroll after a wheel or key closes the tooltip.
      // The card first: an instant scroll to the icon can stop the one Tab started and leave the card cut.
      for (const el of [card, icons[next]])
        el.scrollIntoView({ behavior: "instant", block: "nearest", inline: "nearest" });
      show(icons[next]);
      follow = true;
      announce(icons[next].dataset.tip ?? "");
    },
    { signal },
  );
  const infoOf = (e: Event) =>
    (e.target as Element).closest<HTMLElement>(`:is(${host}) .px-info[data-tip]`);
  const onClick = (e: Event) => {
    const i = infoOf(e);
    if (i) show(i);
  };
  root.addEventListener("click", onClick, { signal });
  if (early && root.contains(early.target as Node)) onClick(early);
  root.addEventListener(
    "focusin",
    (e) => {
      const i = infoOf(e);
      if (!i?.matches(":focus-visible")) return;
      show(i);
      follow = true;
    },
    { signal },
  );
  root.addEventListener(
    "focusout",
    (e) => {
      if (anchor && e.target === anchor) return close();
      const card = anchor?.closest(host);
      if (card && !card.contains(e.relatedTarget as Node | null)) close();
    },
    { signal },
  );

  return {
    refresh() {
      if (!anchor) return;
      if (!anchor.isConnected || !anchor.hasAttribute("data-tip")) return close();
      // `rect` stays the opening rect: a re-render must not hide a later scroll.
      const t = node();
      t.textContent = anchor.dataset.tip ?? "";
      place(t, anchor);
    },
    stop() {
      ac.abort();
      close();
      tip?.remove();
      tip = null;
    },
  };
}
