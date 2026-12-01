import { useEffect, useRef, useState } from "preact/hooks";
import type { EventView, ItemView } from "../api";
import type { Fail, Result } from "../client/http";
import * as client from "../client/routes";
import { onResync, subscribe } from "../live";

export const DEBOUNCE_MS = 300;

const seeds = new Map<string, { view: ItemView; at: unknown }>();
/** R6.3: call right after navigating; the reader paints `v` first, then reads, on this history entry only. */
export const seed = (v: ItemView) => seeds.set(v.id, { view: v, at: history.state });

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
  const first = seeds.get(id);
  seeds.delete(id);
  if (first && first.at === history.state) onResult({ ok: true, value: first.view, status: 200 });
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

type State = { view: ItemView | null; fail: Fail | null; loading: boolean; id: string };
const blank = (id: string): State => ({ view: null, fail: null, loading: true, id });

export function useItem(id: string): State & {
  retry(): void;
  set(v: ItemView, events?: EventView[]): void;
  /** Waits for the settled view; `read` first forces one GET (a 200 with no itemView and no history event, R4.7). */
  fresh(read?: boolean): Promise<ItemView | null>;
} {
  const [raw, setS] = useState<State>(() => blank(id));
  // Another id renders its Skeleton at once (focus stays on an h1, R8.3), never the last item's view.
  const s = raw.id === id ? raw : blank(id);
  const reader = useRef<ItemReader | null>(null);
  const latest = useRef<ItemView | null>(null);
  const newest = useRef<{ pos: number; boot: string } | null>(null);
  const shown = useRef(id);
  shown.current = id;
  useEffect(() => {
    setS(blank(id));
    latest.current = null;
    newest.current = null;
    const r = itemReader(id, (res) => {
      if (res.ok) latest.current = res.value;
      setS((p) =>
        res.ok
          ? { view: res.value, fail: null, loading: false, id }
          : { ...p, fail: res.fail, loading: false },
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
      if (view.id !== shown.current) return;
      // Concurrent 200s land out of order: a lower pos of this boot is older (replays carry pos 0).
      const top = events.reduce((a, e) => (e.pos > a.pos ? e : a), { pos: 0, boot: "" });
      if (top.pos) {
        if (newest.current?.boot === top.boot && top.pos < newest.current.pos) return;
        newest.current = { pos: top.pos, boot: top.boot };
      }
      reader.current?.applied(events.map((e) => e.id.key));
      latest.current = view;
      setS({ view, fail: null, loading: false, id: view.id });
    },
    async fresh(read) {
      if (read) reader.current?.now();
      await reader.current?.idle();
      return latest.current?.id === id ? latest.current : null;
    },
  };
}
