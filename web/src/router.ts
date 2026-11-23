import { type AnchorHTMLAttributes, h } from "preact";
import { useEffect } from "preact/hooks";
import { notFound, PARAM, type Params, type Route, routes } from "./routes";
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

function sync(): void {
  const path = canon(location.pathname);
  if (path !== location.pathname) {
    history.replaceState(history.state, "", path + location.search + location.hash);
  }
  url.set(path + location.search);
}

let guard: ((to: string) => boolean) | null = null;
/** DS8: while set, `navigate` and back/forward ask it first; false keeps the page. */
export function setLeaveGuard(g: ((to: string) => boolean) | null): void {
  guard = g;
}

export function navigate(to: string, opts: { replace?: boolean; force?: boolean } = {}): void {
  if (!opts.force && guard && !guard(to)) return;
  const u = new URL(to, location.href);
  const next = canon(u.pathname) + u.search;
  history[opts.replace ? "replaceState" : "pushState"]({ px: true }, "", next + u.hash);
  focusNext = true;
  url.set(next);
  scrollTo(0, 0);
}

if (hasWindow) {
  sync();
  addEventListener("popstate", () => {
    // The browser already moved: put the current url back; the guard opens its dialog with the target.
    if (guard && !guard(location.pathname + location.search + location.hash)) {
      history.pushState({ px: true }, "", url.get());
      return;
    }
    focusNext = true;
    sync();
  });
}

export function useRoute(): Match & { url: string } {
  const u = useStore(url);
  return { ...match(u.split("?")[0]), url: u };
}

/** Title and focus on every route change; the shell runs it so it works whatever the page shows. */
export function useRouteEffects({ route, params, url: u }: Match & { url: string }): void {
  useEffect(() => {
    document.title = route.title(params);
    if (!focusNext) return;
    focusNext = false;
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
