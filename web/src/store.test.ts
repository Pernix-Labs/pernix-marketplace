import { expect, test } from "vitest";
import { store } from "./store";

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
