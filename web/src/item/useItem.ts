import { useEffect, useState } from "preact/hooks";
import type { ItemView } from "../api";
import type { Fail, Result } from "../client/http";
import * as client from "../client/routes";
import { onResync, subscribe } from "../live";

export const DEBOUNCE_MS = 300;

// DS10: 300 ms trailing debounce, one read in flight, requests during it coalesce.
export function itemReader(
  id: string,
  onResult: (r: Result<ItemView>) => void,
  read: (id: string) => Promise<Result<ItemView>> = client.item,
): { now(): void; close(): void } {
  let alive = true;
  let busy = false;
  let pending = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const now = async () => {
    if (busy) {
      pending = true;
      return;
    }
    busy = true;
    const r = await read(id).catch(
      (): Result<ItemView> => ({ ok: false, fail: { type: "network" } }),
    );
    busy = false;
    if (!alive) return;
    onResult(r);
    if (pending) {
      pending = false;
      void now();
    }
  };
  const later = () => {
    clearTimeout(timer);
    timer = setTimeout(now, DEBOUNCE_MS);
  };
  const offEv = subscribe((e) => {
    if (e.id.item === id) later();
  });
  const offResync = onResync(later);
  void now();
  return {
    now,
    close() {
      alive = false;
      clearTimeout(timer);
      offEv();
      offResync();
    },
  };
}

type State = { view: ItemView | null; fail: Fail | null; loading: boolean };

export function useItem(id: string): State & { retry(): void; set(v: ItemView): void } {
  const [s, setS] = useState<State>({ view: null, fail: null, loading: true });
  const [reader, setReader] = useState<{ now(): void } | null>(null);
  useEffect(() => {
    setS({ view: null, fail: null, loading: true });
    const r = itemReader(id, (res) =>
      setS((p) =>
        res.ok
          ? { view: res.value, fail: null, loading: false }
          : { view: p.view, fail: res.fail, loading: false },
      ),
    );
    setReader(r);
    return r.close;
  }, [id]);
  return {
    ...s,
    retry() {
      setS((p) => ({ ...p, fail: null, loading: true }));
      reader?.now();
    },
    set: (view) => setS({ view, fail: null, loading: false }),
  };
}
