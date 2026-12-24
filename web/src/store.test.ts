import { expect, test, vi } from "vitest";
import { type Store, store, useStore } from "./store";

// Preact's order: layout effects run in the commit, passive effects after the next frame (up to 35 ms).
const H = vi.hoisted(() => ({ cells: [] as unknown[], i: 0, passive: [] as (() => void)[] }));
vi.mock("preact/hooks", () => ({
  useState(init: () => unknown) {
    const k = H.i++;
    if (!(k in H.cells)) H.cells[k] = init();
    return [H.cells[k], (f: (v: unknown) => unknown) => (H.cells[k] = f(H.cells[k]))];
  },
  useEffect: (fn: () => void) => H.passive.push(fn),
  useLayoutEffect: (fn: () => void) => void fn(),
}));
const render = <T>(s: Store<T>) => {
  H.i = 0;
  return useStore(s);
};

test("get, set notifies on change only, unsubscribe", () => {
  const s = store(1);
  let n = 0;
  const off = s.sub(() => n++);
  s.set(1);
  expect(n).toBe(0);
  s.set(2);
  expect([s.get(), n]).toEqual([2, 1]);
  s.set(Number.NaN);
  s.set(Number.NaN);
  expect(n).toBe(2);
  off();
  s.set(3);
  expect(n).toBe(2);
});

test("subscriber removing itself during notify does not skip others", () => {
  const s = store(0);
  const seen: string[] = [];
  const offA = s.sub(() => {
    seen.push("a");
    offA();
  });
  s.sub(() => seen.push("b"));
  s.set(1);
  s.set(2);
  expect(seen).toEqual(["a", "b", "b"]);
});

test("useStore sees a change made after the commit, before passive effects run", () => {
  const s = store("");
  render(s);
  s.set("Ship it");
  expect(render(s)).toBe("Ship it");
});
