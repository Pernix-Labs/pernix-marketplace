import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { event, item } from "../../e2e/fake/fixtures";
import type { EventView, ItemView } from "../api";
import type { Result } from "../client/http";

const subs = { ev: new Set<(e: EventView) => void>(), resync: new Set<() => void>() };
vi.mock("../live", () => ({
  subscribe(fn: (e: EventView) => void) {
    subs.ev.add(fn);
    return () => subs.ev.delete(fn);
  },
  onResync(fn: () => void) {
    subs.resync.add(fn);
    return () => subs.resync.delete(fn);
  },
}));
const { itemReader, DEBOUNCE_MS } = await import("./useItem");

const ID = "it_0123456789";
const emit = (id: string) => {
  for (const f of subs.ev) f(event(id));
};
const resync = () => {
  for (const f of subs.resync) f();
};

function reads() {
  const calls: ((r: Result<ItemView>) => void)[] = [];
  const read = vi.fn(
    (_id: string) =>
      new Promise<Result<ItemView>>((res) => {
        calls.push(res);
      }),
  );
  const release = async () => {
    calls.shift()?.({ ok: true, value: item(ID), status: 200 });
    await vi.advanceTimersByTimeAsync(0);
  };
  return { read, release };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  subs.ev.clear();
  subs.resync.clear();
});

test("reads on start, then 300 ms after the last event for this id (trailing debounce)", async () => {
  const { read, release } = reads();
  const got = vi.fn();
  const r = itemReader(ID, got, read);
  expect(read).toHaveBeenCalledTimes(1);
  await release();
  expect(got).toHaveBeenCalledTimes(1);
  emit(ID);
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS - 1);
  emit(ID);
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS - 1);
  expect(read).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(read).toHaveBeenCalledTimes(2);
  r.close();
});

test("ignores events for other items; resync re-reads", async () => {
  const { read, release } = reads();
  itemReader(ID, () => {}, read);
  await release();
  emit("it_aaaaaaaaaa");
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS * 2);
  expect(read).toHaveBeenCalledTimes(1);
  resync();
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
  expect(read).toHaveBeenCalledTimes(2);
});

test("single flight: requests during a read coalesce into one more read", async () => {
  const { read, release } = reads();
  const got = vi.fn();
  const r = itemReader(ID, got, read);
  emit(ID);
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
  r.now();
  r.now();
  expect(read).toHaveBeenCalledTimes(1);
  await release();
  expect(read).toHaveBeenCalledTimes(2);
  await release();
  expect(read).toHaveBeenCalledTimes(2);
  expect(got).toHaveBeenCalledTimes(2);
});

test("never throws: a rejected read becomes a network failure; close stops results", async () => {
  const got = vi.fn();
  const r = itemReader(ID, got, () => Promise.reject(new Error("boom")));
  await vi.advanceTimersByTimeAsync(0);
  expect(got).toHaveBeenCalledWith({ ok: false, fail: { type: "network" } });
  r.close();
  emit(ID);
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
  expect(got).toHaveBeenCalledTimes(1);
  expect(subs.ev.size + subs.resync.size).toBe(0);
});
