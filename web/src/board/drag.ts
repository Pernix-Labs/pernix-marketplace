import type { Status } from "../api";
import { prefetchItem } from "../item/lazy";
import { live } from "../live";
import { beginMove, type Gesture, type Target } from "../move/flow";
import { store } from "../store";
import { statusLabel } from "../text/labels";
import { STATUSES } from "./order";

export const THRESHOLD = 4;
export const LONG_PRESS = 500;
export const SLOP = 8;
export const EDGE = 24;
const SCROLL_STEP = 12;

// A rejection clears the memo so the next call fetches again.
export function memo<T>(load: () => Promise<T>): () => Promise<T> {
  let p: Promise<T> | null = null;
  return () => {
    if (!p) {
      const q = load();
      p = q;
      q.catch(() => {
        if (p === q) p = null;
      });
    }
    return p;
  };
}

// Move to and its dialogs sit behind import() to keep the entry chunk in budget (B1).
export const loadMoveUi = memo(() =>
  Promise.all([import("../move/MoveTo"), import("../move/dialogs")]).then(([m, d]) => ({
    MoveTo: m.MoveTo,
    InputDialog: d.InputDialog,
    FailedDialog: d.FailedDialog,
  })),
);
export type MoveUi = Awaited<ReturnType<typeof loadMoveUi>>;
const prefetchMoveUi = () => void loadMoveUi().catch(() => {});

let prefetched = false;
export function prefetch() {
  prefetchItem();
  if (prefetched) return;
  prefetched = true;
  prefetchMoveUi();
}

export type Rect = { status: Status; left: number; right: number; top: number; bottom: number };

export const past = (dx: number, dy: number, px: number) => dx * dx + dy * dy > px * px;

export function hitTest(rects: Rect[], x: number, y: number): Status | null {
  for (const r of rects)
    if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) return r.status;
  return null;
}

// Changes on target arrival and column crossings only, so cards never re-render on pointermove.
export type Highlight = { from: Status; targets: Target[] | null; over: Status | null };
export const highlight = store<Highlight | null>(null);

export type ColumnState = { kind: "allowed" | "rejected"; text: string } | null;

export const dropHint = (from: Status, to: Status) =>
  `Drop to move ${STATUSES.indexOf(to) < STATUSES.indexOf(from) ? "back " : ""}to ${statusLabel(to)}`;

export function columnState(h: Highlight | null, s: Status): ColumnState {
  const t = h?.targets?.find((x) => x.to === s);
  if (!h || !t || s === h.from) return null;
  if (t.kind === "allowed") return { kind: "allowed", text: dropHint(h.from, s) };
  return h.over === s ? { kind: "rejected", text: t.text } : null;
}

export const moveRequest = store<{ id: string; from: Status; anchor: HTMLElement } | null>(null);

export type Env = {
  begin(): Gesture;
  lift(): void;
  rects(): Rect[];
  follow(dx: number, dy: number, x: number, y: number): void;
  wait(on: boolean): void;
  end(): void;
  suppressClick(): void;
  drop(g: Gesture, to: Status | null): void | Promise<void>;
};

export type Session = {
  readonly dragging: boolean;
  move(x: number, y: number): void;
  rescan(): void;
  up(): void;
  cancel(): void;
};

export function press(from: Status, x0: number, y0: number, env: Env): Session {
  const g = env.begin();
  let dragging = false;
  let done = false;
  let rects: Rect[] = [];
  let x = x0;
  let y = y0;
  let off = () => {};

  const show = (over: Status | null) => {
    const h = highlight.get();
    if (!h || h.over !== over || h.targets !== g.targets)
      highlight.set({ from, targets: g.targets, over });
  };
  const finish = (keep = false) => {
    done = true;
    off();
    highlight.set(null);
    if (dragging) {
      env.suppressClick();
      if (!keep) env.end();
    }
  };
  const s: Session = {
    get dragging() {
      return dragging;
    },
    move(nx, ny) {
      if (done) return;
      x = nx;
      y = ny;
      if (!dragging) {
        if (!past(x - x0, y - y0, THRESHOLD)) return;
        dragging = true;
        env.lift();
        rects = env.rects();
        env.wait(g.targets === null);
        off = g.sub(() => {
          if (g.failed) return s.cancel();
          env.wait(g.targets === null);
          show(hitTest(rects, x, y));
        });
      }
      env.follow(x - x0, y - y0, x, y);
      show(hitTest(rects, x, y));
    },
    rescan() {
      if (!dragging || done) return;
      rects = env.rects();
      show(hitTest(rects, x, y));
    },
    up() {
      if (done) return;
      const was = dragging;
      const over = hitTest(rects, x, y);
      finish(was);
      if (!was) return g.close();
      env.wait(true);
      void Promise.resolve(env.drop(g, over)).finally(env.end);
    },
    cancel() {
      if (done) return;
      finish();
      g.close();
    },
  };
  return s;
}

const movable = (el: Element | null): HTMLElement | null => {
  if (el?.closest(".px-copy, .px-info")) return null;
  const c = el?.closest<HTMLElement>(".px-card--movable");
  return c && live.writable() ? c : null;
};

const request = (card: HTMLElement) => {
  const { id, status } = card.dataset;
  if (id && status) moveRequest.set({ id, from: status as Status, anchor: card });
};

let keyMenuAt = -Infinity;

// Module-level so the DS14 card memo is untouched.
export function cardKeyDown(e: KeyboardEvent) {
  if ((e.target as Element).closest(".px-copy, .px-info")) return;
  const k = e.key;
  const plainM = (k === "m" || k === "M") && !e.ctrlKey && !e.metaKey && !e.altKey;
  if (!plainM && k !== "ContextMenu" && !(k === "F10" && e.shiftKey)) return;
  const card = movable(e.currentTarget as HTMLElement);
  if (!card) return;
  e.preventDefault();
  keyMenuAt = performance.now();
  prefetchMoveUi();
  request(card);
}

/** Blocks this gesture's click, which may come after an Escape, at a later pointerup; a new press or key lifts it. */
export function blockClick(t: EventTarget) {
  const stop = (e: Event) => {
    e.preventDefault();
    e.stopPropagation();
    lift();
  };
  const cap = { capture: true };
  const lift = () => {
    t.removeEventListener("click", stop, cap);
    t.removeEventListener("pointerdown", lift, cap);
    t.removeEventListener("keydown", lift, cap);
  };
  t.addEventListener("click", stop, cap);
  t.addEventListener("pointerdown", lift, cap);
  t.addEventListener("keydown", lift, cap);
}

export function attach(root: HTMLElement, mobile: boolean, drop: Env["drop"]): () => void {
  let s: Session | null = null;
  let cursor: Env | null = null;
  let stopSession = () => {};

  const suppressClick = () => blockClick(window);

  const onContextMenu = (e: Event) => {
    if (
      (mobile || performance.now() - keyMenuAt < 1000) &&
      (e.target as Element).closest(".px-card")
    )
      e.preventDefault();
  };

  const longPress = (card: HTMLElement, p: PointerEvent) => {
    const timer = setTimeout(() => {
      stop();
      suppressClick();
      request(card);
    }, LONG_PRESS);
    const move = (e: PointerEvent) => {
      if (e.pointerId === p.pointerId && past(e.clientX - p.clientX, e.clientY - p.clientY, SLOP))
        stop();
    };
    const stop = () => {
      clearTimeout(timer);
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerup", stop);
      document.removeEventListener("pointercancel", stop);
    };
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerup", stop);
    document.addEventListener("pointercancel", stop);
  };

  const drag = (card: HTMLElement, p: PointerEvent) => {
    const from = card.dataset.status as Status;
    const scroller = root.querySelector<HTMLElement>(".px-board__cols");
    const html = document.documentElement;
    let ghost: HTMLElement | null = null;
    let band = 0;
    let frame = 0;

    const tick = () => {
      frame = 0;
      if (!band || !scroller) return;
      scroller.scrollBy({ left: band * SCROLL_STEP, behavior: "instant" });
      frame = requestAnimationFrame(tick);
    };
    const env: Env = {
      begin: () => beginMove(card.dataset.id as string, from),
      lift() {
        try {
          card.setPointerCapture(p.pointerId);
        } catch {}
        const r = card.getBoundingClientRect();
        ghost = card.cloneNode(true) as HTMLElement;
        ghost.removeAttribute("id");
        ghost.setAttribute("aria-hidden", "true");
        ghost.classList.add("px-card--ghost");
        ghost.style.left = `${r.left}px`;
        ghost.style.top = `${r.top}px`;
        ghost.style.width = `${r.width}px`;
        document.body.append(ghost);
        card.classList.add("px-card--lifted");
        html.classList.add("px-drag");
        cursor = env;
      },
      rects: () =>
        [...root.querySelectorAll<HTMLElement>(".px-col[data-status]")].map((c) => {
          const r = c.getBoundingClientRect();
          const status = c.dataset.status as Status;
          return { status, left: r.left, right: r.right, top: r.top, bottom: r.bottom };
        }),
      follow(dx, dy, x) {
        if (ghost) ghost.style.transform = `translate(${dx}px, ${dy}px)`;
        const b = scroller?.getBoundingClientRect();
        band = !b ? 0 : x < b.left + EDGE ? -1 : x > b.right - EDGE ? 1 : 0;
        if (band && !frame) frame = requestAnimationFrame(tick);
      },
      wait: (on) => html.classList.toggle("px-drag--wait", on),
      end() {
        band = 0;
        cancelAnimationFrame(frame);
        ghost?.remove();
        card.classList.remove("px-card--lifted");
        // A later drag owns the page classes; a pending drop ending must not strip them.
        if (cursor === env) html.classList.remove("px-drag", "px-drag--wait");
      },
      suppressClick,
      drop,
    };

    const session = press(from, p.clientX, p.clientY, env);
    s = session;
    const move = (e: PointerEvent) => {
      if (e.pointerId === p.pointerId) session.move(e.clientX, e.clientY);
    };
    const up = (e: PointerEvent) => {
      if (e.pointerId !== p.pointerId) return;
      stop();
      session.up();
    };
    const cancel = () => {
      stop();
      session.cancel();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" && session.dragging) {
        e.preventDefault();
        cancel();
      }
    };
    const scroll = () => session.rescan();
    const unwritable = live.state.sub(() => {
      if (!live.writable()) cancel();
    });
    const stop = () => {
      unwritable();
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerup", up);
      document.removeEventListener("pointercancel", cancel);
      document.removeEventListener("keydown", key, true);
      document.removeEventListener("scroll", scroll, true);
      if (s === session) s = null;
    };
    stopSession = cancel;
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerup", up);
    document.addEventListener("pointercancel", cancel);
    document.addEventListener("keydown", key, true);
    document.addEventListener("scroll", scroll, true);
  };

  const onDown = (e: PointerEvent) => {
    if (s || e.button !== 0 || !e.isPrimary) return;
    const card = movable(e.target as Element);
    if (!card) return;
    prefetchMoveUi();
    if (mobile) longPress(card, e);
    else drag(card, e);
  };

  root.addEventListener("pointerdown", onDown);
  root.addEventListener("contextmenu", onContextMenu);
  return () => {
    root.removeEventListener("pointerdown", onDown);
    root.removeEventListener("contextmenu", onContextMenu);
    if (s) stopSession();
  };
}

export type Tips = { refresh(): void; stop(): void };

/** The tooltips of `root`. Their code loads after the page is drawn, so the last click until then is kept for it. */
export function loadTips(root: HTMLElement, host?: string): Tips {
  const ac = new AbortController();
  const { signal } = ac;
  let tips: Tips | undefined;
  let early: Event | undefined;
  const keep = (e: Event) => {
    early = e.type === "click" ? e : undefined;
  };
  for (const type of ["click", "keydown"])
    document.addEventListener(type, keep, { capture: true, signal });
  void import("./tips").then(
    ({ attachTips }) => {
      if (signal.aborted) return;
      ac.abort();
      tips = attachTips(root, host, early);
    },
    () => {},
  );
  return {
    refresh: () => tips?.refresh(),
    stop() {
      ac.abort();
      tips?.stop();
    },
  };
}
