import { afterEach, expect, test, vi } from "vitest";
import { age, hhmm, tick } from "./time";

const S = 1000;
const M = 60 * S;
const H = 60 * M;

afterEach(() => vi.useRealTimers());

test.each([
  [0, "now"],
  [59 * S, "now"],
  [60 * S, "1m"],
  [59 * M, "59m"],
  [60 * M, "1h"],
  [24 * H - 1, "23h"],
  [24 * H, "1d"],
  [3 * 24 * H, "3d"],
])("age %i ms -> %s", (d, want) => {
  expect(age(1_000_000_000, 1_000_000_000 + d)).toBe(want);
});

test("one shared 60 s interval, stopped with the last subscriber", () => {
  vi.useFakeTimers();
  const a = vi.fn();
  const b = vi.fn();
  const offA = tick(a);
  const offB = tick(b);
  expect(vi.getTimerCount()).toBe(1);
  vi.advanceTimersByTime(60 * S - 1);
  expect(a).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(a).toHaveBeenCalledWith(Date.now());
  expect(b).toHaveBeenCalledTimes(1);
  offA();
  expect(vi.getTimerCount()).toBe(1);
  offB();
  expect(vi.getTimerCount()).toBe(0);
  vi.advanceTimersByTime(60 * S);
  expect(b).toHaveBeenCalledTimes(1);
  tick(a)();
  expect(vi.getTimerCount()).toBe(0);
});

test("hhmm: 24-hour local HH:MM (F14)", () => {
  expect(hhmm(new Date(2026, 0, 2, 9, 5).getTime())).toBe("09:05");
  expect(hhmm(new Date(2026, 0, 2, 0, 0).getTime())).toBe("00:00");
  expect(hhmm(new Date(2026, 0, 2, 23, 59).getTime())).toBe("23:59");
});
