import { useEffect, useRef, useState } from "preact/hooks";
import type { EventView, ItemView } from "../api";
import type { Fail, Result } from "../client/http";
import * as client from "../client/routes";
import { onResync, subscribe } from "../live";

export const DEBOUNCE_MS = 300;

export type ItemReader = {
  now(): void;
  close(): void;
  applied(keys: string[]): void;
  idle(): Promise<void>;
};

// DS10: 300 ms trailing debounce, one read in flight, requests during it coalesce.
export function itemReader(
  id: string,
  onResult: (r: Result<ItemView>) => void,
  read: (id: string) => Promise<Result<ItemView>> = client.item,
): ItemReader {
  let alive = true;
  let busy = false;
  let pending = false;
  let gen = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let cause: Set<string> | null = new Set();
  const own = new Set<string>();
  let waiters: (() => void)[] = [];
  const settle = () => {
    if (alive && (busy || pending || timer !== undefined)) return;
    const w = waiters;
    waiters = [];
    for (const f of w) f();
  };
  const now = async () => {
    if (busy) {
      pending = true;
      return;
    }
    busy = true;
    const at = gen;
    const r = await read(id).catch(
      (): Result<ItemView> => ({ ok: false, fail: { type: "network" } }),
    );
    busy = false;
    if (!alive) return settle();
    if (at === gen) onResult(r);
    if (pending) {
      pending = false;
      void now();
    }
    settle();
  };
  const later = (key?: string) => {
    if (key === undefined) cause = null;
    else cause?.add(key);
    clearTimeout(timer);
    timer = setTimeout(() => {
      timer = undefined;
      cause = new Set();
      void now();
    }, DEBOUNCE_MS);
  };
  const offEv = subscribe((e: EventView) => {
    if (e.id.item === id && !own.has(e.id.key)) later(e.id.key);
  });
  const offResync = onResync(() => later());
  void now();
  return {
    now,
    close() {
      alive = false;
      clearTimeout(timer);
      offEv();
      offResync();
      settle();
    },
    applied(keys) {
      gen++;
      for (const k of keys) own.add(k);
      // The page's own event may land before the 200; its scheduled read is then redundant.
      if (timer !== undefined && cause && [...cause].every((k) => own.has(k))) {
        clearTimeout(timer);
        timer = undefined;
        settle();
      }
    },
    idle() {
      return new Promise<void>((done) => {
        waiters.push(done);
        settle();
      });
    },
  };
}

type State = { view: ItemView | null; fail: Fail | null; loading: boolean };

export function useItem(id: string): State & {
  retry(): void;
  set(v: ItemView, events?: EventView[]): void;
  fresh(): Promise<ItemView | null>;
} {
  const [s, setS] = useState<State>({ view: null, fail: null, loading: true });
  const reader = useRef<ItemReader | null>(null);
  const latest = useRef<ItemView | null>(null);
  useEffect(() => {
    setS({ view: null, fail: null, loading: true });
    latest.current = null;
    const r = itemReader(id, (res) => {
      if (res.ok) latest.current = res.value;
      setS((p) =>
        res.ok
          ? { view: res.value, fail: null, loading: false }
          : { view: p.view, fail: res.fail, loading: false },
      );
    });
    reader.current = r;
    return r.close;
  }, [id]);
  return {
    ...s,
    retry() {
      setS((p) => ({ ...p, fail: null, loading: true }));
      reader.current?.now();
    },
    set(view, events = []) {
      reader.current?.applied(events.map((e) => e.id.key));
      latest.current = view;
      setS({ view, fail: null, loading: false });
    },
    async fresh() {
      await reader.current?.idle();
      return latest.current;
    },
  };
}
