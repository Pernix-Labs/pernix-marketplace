import { type AnchorHTMLAttributes, h } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { type Nav, notFound, PARAM, type Params, type Route, routes } from "./routes";
import { store, useStore } from "./store";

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
// Holds pathname + search so a query change (e.g. `/project?p=`) re-renders.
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
let popped = false;
let restore: [number, number] | null = null;

let guard: ((to: string) => boolean) | null = null;
/** DS8: while set, `navigate` and back/forward ask it first; false keeps the page. */
export function setLeaveGuard(g: ((to: string) => boolean) | null): void {
  guard = g;
}

export function navigate(to: string, opts: { replace?: boolean; force?: boolean } = {}): void {
  if (!opts.force && guard && !guard(to)) return;
  const u = new URL(to, location.href);
  const next = canon(u.pathname) + u.search;
  // A replace keeps the entry's px: a deep-loaded entry stays deep-loaded, so Back falls back (R5.6).
  if (opts.replace) history.replaceState(history.state, "", next + u.hash);
  else {
    const view = Object.fromEntries([...views].map(([k, get]) => [k, get()]));
    history.replaceState({ ...history.state, scroll: [scrollX, scrollY], view }, "");
    const nav = useNav(match(url.get().split("?")[0]).route);
    history.pushState(
      { px: true, from: location.pathname + location.search, nav },
      "",
      next + u.hash,
    );
  }
  here = history.state;
  popped = false;
  restore = null;
  focusNext = true;
  url.set(next);
  scrollTo(0, 0);
}

if (hasWindow) {
  sync();
  addEventListener("popstate", () => {
    // The browser already moved: put the current url back; the guard opens its dialog with the target.
    if (guard && !guard(location.pathname + location.search + location.hash)) {
      history.pushState({ ...here, px: true }, "", url.get());
      return;
    }
    focusNext = true;
    popped = true;
    restore = history.state?.scroll ?? null;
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
  const [saved] = useState(() => (popped ? (history.state?.view?.[name] as T) : undefined));
  return saved;
}

export function useRoute(): Match & { url: string } {
  const u = useStore(url);
  return { ...match(u.split("?")[0]), url: u };
}

/** Title and focus on every route change; the shell runs it so it works whatever the page shows. */
export function useRouteEffects({ route, params, url: u }: Match & { url: string }): void {
  useEffect(() => {
    document.title = route.title(params);
    const p = u.split("?")[0];
    const was = last;
    last = p;
    if (restore) {
      const [x, y] = restore;
      restore = null;
      // After the page's own effects, so the restored layout is in place (R4.2).
      requestAnimationFrame(() => scrollTo(x, y));
    }
    if (!focusNext) return;
    focusNext = false;
    // Opening, switching or closing the Docs dialog: the dialog moves focus and restores its opener (R4.3).
    const d = (x: string) => x.replace(/\/docs$/, "");
    if ((d(was) !== was || d(p) !== p) && d(was) === d(p)) return;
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
