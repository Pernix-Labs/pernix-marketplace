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
// One-shot hook harness: no DOM here, so useItem runs once with its effect applied at once.
vi.mock("preact/hooks", () => ({
  useState: <T>(init: () => T) => [init(), () => {}],
  useRef: <T>(current: T) => ({ current }),
  useEffect: (fn: () => void) => fn(),
}));
const getItem = vi.fn(
  async (id: string): Promise<Result<ItemView>> => ({
    ok: true,
    value: item(id),
    status: 200,
  }),
);
vi.mock("../client/routes", () => ({ item: (id: string) => getItem(id) }));
const { itemReader, seed, useItem, DEBOUNCE_MS } = await import("./useItem");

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

test("a read started before applied() is dropped, so a stale view can't replace Applied.itemView", async () => {
  const { read, release } = reads();
  const got = vi.fn();
  const r = itemReader(ID, got, read);
  await release();
  emit(ID);
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
  expect(read).toHaveBeenCalledTimes(2);
  r.applied([]);
  await release();
  expect(got).toHaveBeenCalledTimes(1);
  r.close();
});

test("events of the page's own command (Applied.events keys) trigger no re-read", async () => {
  const { read, release } = reads();
  const r = itemReader(ID, () => {}, read);
  await release();
  r.applied([`key-${ID}`]);
  emit(ID);
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS * 2);
  expect(read).toHaveBeenCalledTimes(1);
  r.close();
});

test("idle() resolves at once when settled, else after the pending read lands", async () => {
  const { read, release } = reads();
  const r = itemReader(ID, () => {}, read);
  const first = vi.fn();
  void r.idle().then(first);
  await vi.advanceTimersByTimeAsync(0);
  expect(first).not.toHaveBeenCalled(); // first read in flight
  await release();
  expect(first).toHaveBeenCalled();
  const second = vi.fn();
  emit(ID);
  void r.idle().then(second);
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
  expect(second).not.toHaveBeenCalled();
  await release();
  expect(second).toHaveBeenCalled();
  const third = vi.fn();
  void r.idle().then(third);
  await vi.advanceTimersByTimeAsync(0);
  expect(third).toHaveBeenCalled();
  r.close();
});

test("own event arriving before the 200: applied() cancels the re-read it scheduled", async () => {
  const { read, release } = reads();
  const r = itemReader(ID, () => {}, read);
  await release();
  emit(ID);
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS / 2);
  r.applied([`key-${ID}`]);
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS * 2);
  expect(read).toHaveBeenCalledTimes(1);
  resync(); // any other cause still reads
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
  expect(read).toHaveBeenCalledTimes(2);
  r.close();
});

test("a seed paints first, then one background GET; a seed from an older history entry is dropped", async () => {
  const { read, release } = reads();
  const h = { state: {} };
  vi.stubGlobal("history", h);
  const got = vi.fn();
  const v = { ...item(ID), title: "seeded" };
  seed(v);
  const r = itemReader(ID, got, read);
  expect(got).toHaveBeenNthCalledWith(1, { ok: true, value: v, status: 200 });
  expect(read).toHaveBeenCalledTimes(1);
  await release();
  expect(got).toHaveBeenLastCalledWith({ ok: true, value: item(ID), status: 200 });
  r.close();
  seed(v);
  h.state = {};
  const late = vi.fn();
  itemReader(ID, late, read).close();
  expect(late).not.toHaveBeenCalled();
  vi.unstubAllGlobals();
});

test("fresh() only waits; fresh(true) sends exactly one GET and returns its view (R4.7 restore)", async () => {
  const h = useItem(ID);
  await vi.advanceTimersByTimeAsync(0);
  expect(getItem).toHaveBeenCalledTimes(1);
  getItem.mockClear();
  expect(await h.fresh()).toEqual(item(ID));
  expect(getItem).not.toHaveBeenCalled();
  const v = { ...item(ID), title: "restored" };
  getItem.mockResolvedValueOnce({ ok: true, value: v, status: 200 });
  expect(await h.fresh(true)).toEqual(v);
  expect(getItem).toHaveBeenCalledTimes(1);
  expect(getItem).toHaveBeenCalledWith(ID);
});

const at = (pos: number, boot: string): EventView => ({
  ...event(ID),
  id: { item: ID, key: `k-${boot}-${pos}`, group: 0 },
  pos,
  boot,
});
const v = (title: string) => ({ ...item(ID), title });

test("set(): out-of-order 200s keep the newest view; a new boot, a replay or no events apply", async () => {
  const h = useItem(ID);
  await vi.advanceTimersByTimeAsync(0);
  h.set(v("b2"), [at(2, "b")]);
  h.set(v("b1"), [at(1, "b")]); // same boot, older: dropped
  expect((await h.fresh())?.title).toBe("b2");
  h.set(v("b3"), [at(3, "b")]); // same boot, newer
  expect((await h.fresh())?.title).toBe("b3");
  h.set(v("c1"), [at(1, "c")]); // daemon restarted: lower pos, other boot
  expect((await h.fresh())?.title).toBe("c1");
  h.set(v("none"), []);
  expect((await h.fresh())?.title).toBe("none");
  h.set(v("replay"), [at(0, "c")]);
  expect((await h.fresh())?.title).toBe("replay");
  h.set(v("c0.5"), [at(1, "c"), at(0, "c")]); // equal to the newest: not older
  expect((await h.fresh())?.title).toBe("c0.5");
});

test("set(): a dropped stale view marks no key own, so its event still re-reads", async () => {
  const h = useItem(ID);
  await vi.advanceTimersByTimeAsync(0);
  getItem.mockClear();
  h.set(v("b2"), [at(2, "b")]);
  h.set(v("b1"), [at(1, "b")]);
  for (const f of subs.ev) f(at(2, "b"));
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS * 2);
  expect(getItem).not.toHaveBeenCalled();
  for (const f of subs.ev) f(at(1, "b"));
  await vi.advanceTimersByTimeAsync(DEBOUNCE_MS);
  expect(getItem).toHaveBeenCalledTimes(1);
});
