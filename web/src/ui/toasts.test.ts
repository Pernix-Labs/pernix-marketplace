import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { expire } from "./toasts";

// Node has no DOM: a stub document with one menu flag, and an observer the test calls by hand.
type Stub = { menu: boolean; notify: () => void };
const g = globalThis as unknown as { document?: unknown; MutationObserver?: unknown };
let s: Stub;

beforeEach(() => {
  vi.useFakeTimers();
  s = { menu: false, notify: () => {} };
  g.document = { body: {}, querySelector: () => (s.menu ? {} : null) };
  g.MutationObserver = class {
    constructor(cb: () => void) {
      s.notify = cb;
    }
    observe() {}
    disconnect() {}
  };
});

afterEach(() => {
  vi.useRealTimers();
  delete g.document;
  delete g.MutationObserver;
});

test("a message times out only while no menu is open: it keeps its time left and waits under a menu", () => {
  const clear = vi.fn();
  expire(1000, clear);
  vi.advanceTimersByTime(400);
  s.menu = true;
  s.notify();
  vi.advanceTimersByTime(10_000);
  expect(clear).not.toHaveBeenCalled();
  s.menu = false;
  s.notify();
  vi.advanceTimersByTime(599);
  expect(clear).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(clear).toHaveBeenCalledTimes(1);
});
