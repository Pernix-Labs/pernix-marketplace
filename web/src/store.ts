import { useLayoutEffect, useState } from "preact/hooks";

export type Store<T> = { get(): T; set(next: T): void; sub(fn: () => void): () => void };

export function store<T>(init: T): Store<T> {
  let value = init;
  const subs = new Set<() => void>();
  return {
    get: () => value,
    set(next) {
      if (Object.is(next, value)) return;
      value = next;
      for (const fn of [...subs]) fn();
    },
    sub(fn) {
      subs.add(fn);
      return () => subs.delete(fn);
    },
  };
}

let open = 0;
/** Counts a read or a chunk until it is answered or failed: aria-busy marks only some late parts of a page. */
export function track<T>(p: Promise<T>): Promise<T> {
  open++;
  const end = () => void open--;
  p.then(end, end);
  return p;
}
export const pending = (): boolean => open > 0;

export function useStore<T>(s: Store<T>): T {
  const [value, setValue] = useState(() => s.get());
  // In the commit, not a passive effect: those wait up to 35 ms, and a change made meanwhile was not seen.
  useLayoutEffect(() => {
    setValue(() => s.get());
    return s.sub(() => setValue(() => s.get()));
  }, [s]);
  return value;
}
