import { beforeEach, expect, test, vi } from "vitest";
import type { Board, BoardEntry } from "../api";
import type { LiveState } from "../live";

const f = vi.hoisted(() => ({ reads: 0 }));
vi.mock("../live", async () => {
  const { store } = await import("../store");
  return {
    live: {
      state: store({ boardSeq: 0, board: null } as unknown as LiveState),
      boardReads: () => f.reads,
    },
  };
});

const { live } = await import("../live");
const O = await import("./optimistic");

const entry = (id: string) => ({ id, status: "planned" }) as BoardEntry;
const snapshot = (boardSeq: number, at: number) =>
  live.state.set({ ...live.state.get(), boardSeq, board: { entries: [], at } as unknown as Board });
const status = (id: string) => O.apply([entry(id)])[0].status;

beforeEach(() => {
  f.reads = 0;
  O.overlay.set(new Map());
  live.state.set({ boardSeq: 0, board: null } as unknown as LiveState);
});

test("apply overlays status; untouched entries and empty overlay keep identity", () => {
  const es = [entry("a"), entry("b")];
  expect(O.apply(es)).toBe(es);
  O.sending("a", "in-progress");
  const out = O.apply(es);
  expect(out.map((e) => e.status)).toEqual(["in-progress", "planned"]);
  expect(out[1]).toBe(es[1]);
});

test("rollback drops the overlay at once", () => {
  const p = O.sending("a", "qa");
  O.rollback("a", p);
  expect(status("a")).toBe("planned");
});

test("kept while after is null, whatever snapshots arrive", () => {
  O.sending("a", "qa");
  f.reads = 5;
  snapshot(5, 0);
  expect(status("a")).toBe("qa");
});

test("snapshot from a read started before the response keeps it; first later read removes it", () => {
  f.reads = 3;
  const p = O.sending("a", "qa");
  f.reads = 4; // read 4 starts while the command is in flight
  O.sent(p);
  expect(O.overlay.get().get("a")?.after).toBe(4);
  snapshot(4, Date.now());
  expect(status("a")).toBe("qa");
  snapshot(5, Date.now());
  expect(status("a")).toBe("planned");
});

test("skewed daemon Board.at ahead or behind has no effect", () => {
  for (const at of [Date.now() + 3_600_000, Date.now() - 3_600_000, 0]) {
    O.overlay.set(new Map());
    f.reads = 10;
    O.sent(O.sending("a", "pr"));
    snapshot(10, at);
    expect(status("a")).toBe("pr");
    snapshot(11, at);
    expect(status("a")).toBe("planned");
    live.state.set({ boardSeq: 0, board: null } as unknown as LiveState);
  }
});

test("sent after rollback does nothing", () => {
  const p = O.sending("a", "qa");
  O.rollback("a", p);
  O.sent(p);
  expect(O.overlay.get().size).toBe(0);
});

test("rollback of a second move restores the first move's pending status", () => {
  const p = O.sending("a", "in-progress");
  f.reads = 3;
  O.sent(p);
  O.rollback("a", O.sending("a", "code-review"));
  expect(status("a")).toBe("in-progress");
  snapshot(4, 0); // a read started after the first 200: snapshot wins
  expect(status("a")).toBe("planned");
});

test("rollback does not restore a first move that a snapshot already confirmed", () => {
  const p = O.sending("a", "in-progress");
  f.reads = 3;
  O.sent(p);
  const q = O.sending("a", "code-review");
  snapshot(4, 0);
  O.rollback("a", q);
  expect(status("a")).toBe("planned");
});

test("a later move's success, then an earlier move's refusal, keeps the later target", () => {
  const p = O.sending("a", "in-progress");
  const q = O.sending("a", "code-review");
  f.reads = 3;
  O.sent(q);
  O.rollback("a", p);
  expect(status("a")).toBe("code-review");
  snapshot(4, 0);
  expect(status("a")).toBe("planned");
});

test("an earlier move's success stamps that move, not the later pending one", () => {
  const p = O.sending("a", "in-progress");
  const q = O.sending("a", "code-review");
  f.reads = 3;
  O.sent(p);
  snapshot(4, 0);
  expect(status("a")).toBe("code-review");
  O.rollback("a", q);
  expect(status("a")).toBe("planned");
});
