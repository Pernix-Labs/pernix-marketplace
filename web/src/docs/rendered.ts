import { useEffect, useState } from "preact/hooks";
import type { Rendered } from "../api";
import { rendered } from "../client/attachments";
import type { Result } from "../client/http";

export type RenderedState =
  | { state: "loading" }
  | { state: "ok"; html: string; lines: number }
  | { state: "failed"; retry(): void };

const cache = new Map<string, Promise<Result<Rendered>>>();

/** D18: one `.../rendered` per attachment id for the page session (content-addressed); a failure is not kept. */
export function load(item: string, at: string): Promise<Result<Rendered>> {
  let p = cache.get(at);
  if (!p) {
    p = rendered(item, at).then((r) => {
      if (!r.ok) cache.delete(at);
      return r;
    });
    cache.set(at, p);
  }
  return p;
}

export const stateOf = (r: Result<Rendered>, retry: () => void): RenderedState =>
  r.ok
    ? { state: "ok", html: r.value.html, lines: r.value.lines ?? 0 }
    : { state: "failed", retry };

const LOADING: RenderedState = { state: "loading" };

export function useRendered(item: string, at: string | null): RenderedState {
  const [got, setGot] = useState<{ at: string; s: RenderedState } | null>(null);
  const [tries, setTries] = useState(0);
  useEffect(() => {
    if (!at) return;
    let live = true;
    setGot(null);
    load(item, at).then((r) => {
      if (live) setGot({ at, s: stateOf(r, () => setTries((n) => n + 1)) });
    });
    return () => {
      live = false;
    };
  }, [item, at, tries]);
  return got && got.at === at ? got.s : LOADING;
}
