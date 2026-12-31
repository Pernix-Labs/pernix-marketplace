import { type AnchorHTMLAttributes, h } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { dialogHref, lastQuery } from "./board/query";
import { type Nav, notFound, PARAM, type Params, type Route, routes } from "./routes";
import { pending, store, useStore } from "./store";

export type Match = { route: Route; params: Params };

export function match(path: string): Match {
  const segs = path.split("/").slice(1);
  for (const route of routes) {
    const pat = route.path.split("/").slice(1);
    if (pat.length !== segs.length) continue;
    const params: Params = {};
    const ok = pat.every((p, i) => {
      if (!p.startsWith(":")) return p === segs[i];
      params[p.slice(1)] = segs[i];
      return PARAM[p.slice(1)].test(segs[i]);
    });
    if (ok) return { route, params };
  }
  return { route: notFound, params: {} };
}

export function canon(path: string): string {
  // A leading "//" would make replaceState read it as a protocol-relative (cross-origin) URL.
  const p = path.replace(/^\/+/, "/").replace(/\/+$/, "");
  return p === "" ? "/board" : p;
}

const hasWindow = typeof window !== "undefined";
// Holds pathname + search so a query change (e.g. `/board?project=`) re-renders.
const url = store(hasWindow ? location.pathname + location.search : "/board");
let focusNext = false;
let last = url.get().split("?")[0];
// The current entry's state, so a guard re-push keeps its `from` (C11).
let here: object | null = hasWindow ? history.state : null;

function sync(): void {
  const path = canon(location.pathname);
  if (path !== location.pathname) {
    history.replaceState(history.state, "", path + location.search + location.hash);
  }
  url.set(path + location.search);
}

const views = new Map<string, () => unknown>();
type Saved = { scroll?: [number, number]; view?: Record<string, unknown> };
// Entries left by popstate can no longer be written, so their state lives here, by entry key (R4.1).
const saved = new Map<string, Saved>();
const newKey = () => Math.random().toString(36).slice(2);
// By popstate the browser has already moved the window, so popstate saves the last scroll seen.
let seen: [number, number] = [0, 0];
const snapshot = (scroll: [number, number] = [scrollX, scrollY]): Saved => ({
  scroll,
  view: Object.fromEntries([...views].map(([k, get]) => [k, get()])),
});
let back: Saved | null = null;
let restore: [number, number] | null = null;
let seq = 0;

export type NavOpts = { replace?: boolean; inPlace?: boolean };
let guard: ((to: string, opts?: NavOpts) => boolean) | null = null;
// The target of a Back the guard refused, so its Discard can finish it in history.
let undone: string | null = null;
/** DS8: while set, `navigate` and back/forward ask it first; false keeps the page. */
export function setLeaveGuard(g: ((to: string, opts?: NavOpts) => boolean) | null): void {
  guard = g;
}

/** True while a leave guard is armed: a close then may be refused, so it must not animate first. */
export const guarded = (): boolean => guard !== null;

export function navigate(to: string, opts: NavOpts & { force?: boolean } = {}): void {
  // The guard gets opts only when set, so its Discard can finish the same way (design Q1).
  if (!opts.force && guard && !(opts.replace || opts.inPlace ? guard(to, opts) : guard(to))) return;
  undone = null;
  const u = new URL(to, location.href);
  let next = canon(u.pathname) + u.search;
  let { replace, inPlace } = opts;
  // On the board, item paths open or switch the item dialog in place (D1, D2); others leave (D4).
  const d = location.pathname === "/board" ? dialogHref(to, location.search) : null;
  if (d) {
    next = d.href;
    replace = d.replace;
    inPlace = true;
  }
  // Bare /board resolves to the stored query (D6), so Board while on that board adds no entry.
  if (next === "/board" && lastQuery()) next += `?${lastQuery()}`;
  if (replace || next === location.pathname + location.search) {
    // A replace keeps the entry's px: a deep-loaded entry stays deep-loaded, so Back falls back (R5.6).
    const st = { ...history.state };
    // Another page on this entry: its saved scroll and view are not this page's (R4.2).
    if (next.split("?")[0] !== location.pathname) {
      delete st.scroll;
      delete st.view;
    }
    history.replaceState(st, "", next + u.hash);
  } else {
    const s = snapshot();
    const k = history.state?.key ?? newKey();
    saved.set(k, s);
    history.replaceState({ ...history.state, ...s, key: k }, "");
    const from = location.pathname + location.search;
    const nav = useNav(match(url.get().split("?")[0]).route);
    history.pushState({ px: true, from, nav, key: newKey() }, "", next + u.hash);
  }
  here = history.state;
  seq++;
  back = null;
  restore = null;
  if (!inPlace) focusNext = true;
  url.set(next);
  if (inPlace) return;
  // Same page with a hash: the page is already rendered, so its element is there now.
  const el = u.hash && canon(u.pathname) === last ? document.getElementById(u.hash.slice(1)) : null;
  if (el) el.scrollIntoView();
  else scrollTo(0, 0);
}

if (hasWindow) {
  sync();
  addEventListener("scroll", () => (seen = [scrollX, scrollY]), { passive: true });
  // User input ends a pending scroll restore, so it never pulls them back (R4.2).
  for (const t of ["wheel", "touchstart", "keydown", "pointerdown"])
    addEventListener(t, () => seq++, { passive: true });
  addEventListener("popstate", () => {
    // The browser already moved: put the current url back; the guard opens its dialog with the target.
    const to = location.pathname + location.search + location.hash;
    if (guard && !guard(to)) {
      const from = (here as { from?: string } | null)?.from;
      undone = from === location.pathname + location.search ? to : null;
      history.pushState({ ...here, px: true }, "", url.get());
      return;
    }
    const left = (here as { key?: string } | null)?.key;
    if (left) saved.set(left, snapshot(seen));
    focusNext = true;
    seq++;
    back = saved.get(history.state?.key) ?? history.state ?? {};
    restore = back?.scroll ?? null;
    sync();
    here = history.state;
  });
}

/** C1: an "origin" route shows the nav of the entry it was pushed from; a deep load shows none (R5.3, R5.4). */
export function useNav(route: Route): Nav | null {
  return route.nav === "origin" ? ((here as { nav?: Nav } | null)?.nav ?? null) : route.nav;
}

/** In-app entry goes back in history; a direct load has nothing to go back to (R5.6). */
export function goBack(fallback: string): void {
  if (history.state?.px) history.back();
  else navigate(fallback);
}

/** Discard on a guarded page: a refused Back goes back in history (keeping that entry's scroll and view), else `to` is pushed. */
export function leave(to: string, opts?: NavOpts): void {
  if (to === undone) history.back();
  else navigate(to, { ...opts, force: true });
}

export function replaceQuery(search: string): void {
  const next = location.pathname + (search ? `?${search}` : "");
  history.replaceState(history.state, "", next + location.hash);
  url.set(next);
}

export function useRemembered<T>(name: string, get: () => T): T | undefined {
  const ref = useRef(get);
  ref.current = get;
  useEffect(() => {
    views.set(name, () => ref.current());
    return () => views.delete(name);
  }, [name]);
  const [v] = useState(() => back?.view?.[name] as T | undefined);
  return v;
}

export function useRoute(): Match & { url: string } {
  const u = useStore(url);
  return { ...match(u.split("?")[0]), url: u };
}

// A page's own title, by path: the shell's route effect and the page's effect may run in either order.
let own: { path: string; title: string } | null = null;

/** A page names its own tab title (R2.6); it wins over the route title on that path, whichever effect runs last. */
export function usePageTitle(title: string): void {
  const path = url.get().split("?")[0];
  useEffect(() => {
    if (!title) return;
    own = { path, title };
    document.title = title;
    return () => {
      own = null;
    };
  }, [title, path]);
}

/** Title and focus on every route change; the shell runs it so it works whatever the page shows. */
export function useRouteEffects({ route, params, url: u }: Match & { url: string }): void {
  useEffect(() => {
    const p = u.split("?")[0];
    document.title = own?.path === p ? own.title : route.title(params);
    const was = last;
    last = p;
    if (restore) {
      const [x, y] = restore;
      restore = null;
      const gen = seq;
      const end = Date.now() + 5000;
      const root = document.documentElement;
      let [at, was, quiet] = [0, -1, 0];
      const stop = () => {
        size.disconnect();
        removeEventListener("scroll", go);
        root.classList.remove("px-held");
      };
      const over = () => gen !== seq || Date.now() > end;
      // After the page's effects (R4.2). Late data still grows the page, also above the target; the browser stops at the end of a shorter page.
      const go = () => {
        // Not `clientHeight`: on a phone it does not change when the address bar hides.
        const max = root.scrollHeight - innerHeight;
        // Without scroll anchoring only a page that gets shorter moves itself, even if it has grown again since.
        // At an unchanged height it is the reader, also without input events, as a drag of the scrollbar.
        if (!over() && max === was && Math.abs(scrollY - at) > 1) seq++;
        if (over()) return stop();
        was = max;
        scrollTo(x, y);
        at = scrollY;
      };
      const settle = () => {
        // An answer renders, and what it renders starts its own reads, within a few frames.
        quiet = pending() ? 0 : quiet + 1;
        if (over() || quiet > 6) stop();
        else requestAnimationFrame(settle);
      };
      const size = new ResizeObserver(go);
      requestAnimationFrame(() => {
        root.classList.add("px-held");
        addEventListener("scroll", go);
        size.observe(document.body);
        go();
        settle();
      });
    }
    if (!focusNext) return;
    focusNext = false;
    // Dialog Back/Forward on the board: the dialog code moves focus.
    if (was === p && p === "/board") return;
    // A doc switch keeps focus on the control that was used, while that control is still in the page.
    if (was === p && /\/docs$/.test(p) && document.activeElement !== document.body) return;
    document.querySelector<HTMLElement>('main h1[tabindex="-1"]')?.focus();
  }, [u]);
}

export function RouteView() {
  const { route, params } = useRoute();
  return h(route.page, { params });
}

type LinkProps = Omit<AnchorHTMLAttributes<HTMLAnchorElement>, "href"> & { href: string };

export function Link(props: LinkProps) {
  const { onClick } = props;
  return h("a", {
    ...props,
    onClick(e: MouseEvent & { currentTarget: HTMLAnchorElement }) {
      onClick?.(e as never);
      if (e.defaultPrevented || e.button !== 0) return;
      if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || props.target) return;
      const u = new URL(props.href, location.href);
      if (u.origin !== location.origin) return;
      e.preventDefault();
      navigate(u.pathname + u.search + u.hash);
    },
  });
}
