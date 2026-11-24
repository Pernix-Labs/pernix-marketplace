import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CommandKind } from "../api";
import type { Result } from "../client/http";

type Sent = { item: string; body: CommandKind; key: string };
const f = vi.hoisted(() => ({
  sent: [] as Sent[],
  reply: null as null | (() => Promise<Result<unknown>>),
}));

vi.mock("../client/routes", () => ({
  command: async (item: string, body: CommandKind, key: string) => {
    f.sent.push({ item, body, key });
    return f.reply ? f.reply() : { ok: true, status: 200, value: {} };
  },
}));

const { flush, hidden, hide, pending, undo, WINDOW_MS } = await import("./deletes");

let n = 0;
const fresh = () => `PX-${++n}`;

beforeEach(() => {
  vi.useFakeTimers();
  f.sent = [];
  f.reply = null;
});
afterEach(() => vi.useRealTimers());

describe("delete with Undo", () => {
  it("sends nothing before the window ends, then exactly one delete-note with its key", async () => {
    const item = fresh();
    const done = vi.fn();
    hide(item, "n1", done);
    expect(hidden(item)).toEqual(["n1"]);
    expect(pending(item)).toBe(true);
    await vi.advanceTimersByTimeAsync(WINDOW_MS - 1);
    expect(f.sent).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(f.sent).toHaveLength(1);
    expect(f.sent[0].body).toEqual({ kind: "delete-note", note: "n1" });
    expect(f.sent[0].key).toMatch(/[0-9a-f-]{36}/);
    expect(pending(item)).toBe(false);
    expect(hidden(item)).toEqual([]);
    expect(done).toHaveBeenCalledWith({ ok: true, view: null });
    await vi.advanceTimersByTimeAsync(WINDOW_MS * 2);
    expect(f.sent).toHaveLength(1);
  });

  it("a 200 hands its item view to the caller, so the card stays gone with no event", async () => {
    const item = fresh();
    const done = vi.fn();
    const view = { id: item, notes: [] };
    f.reply = async () => ({ ok: true, status: 200, value: { itemView: view, events: [] } });
    hide(item, "n1", done);
    await vi.advanceTimersByTimeAsync(WINDOW_MS);
    expect(done).toHaveBeenCalledWith({ ok: true, view });
  });

  it("undo inside the window never sends", async () => {
    const item = fresh();
    const done = vi.fn();
    hide(item, "n1", done);
    undo(item, "n1");
    expect(hidden(item)).toEqual([]);
    expect(pending(item)).toBe(false);
    await vi.advanceTimersByTimeAsync(WINDOW_MS * 3);
    expect(f.sent).toEqual([]);
    expect(done).not.toHaveBeenCalled();
  });

  it("flush sends at once, awaits every send, and the timer sends nothing more", async () => {
    const item = fresh();
    const release: (() => void)[] = [];
    f.reply = () =>
      new Promise((r) => {
        release.push(() => r({ ok: true, status: 200, value: {} }));
      });
    hide(item, "n1", () => {});
    hide(item, "n2", () => {});
    let settled = false;
    const p = flush(item).then(() => {
      settled = true;
    });
    expect(f.sent.map((s) => s.body)).toEqual([
      { kind: "delete-note", note: "n1" },
      { kind: "delete-note", note: "n2" },
    ]);
    expect(new Set(f.sent.map((s) => s.key)).size).toBe(2);
    expect(pending(item)).toBe(false);
    expect(hidden(item)).toEqual(["n1", "n2"]);
    await Promise.resolve();
    expect(settled).toBe(false);
    for (const r of release) r();
    await vi.advanceTimersByTimeAsync(WINDOW_MS * 2);
    await p;
    expect(settled).toBe(true);
    expect(f.sent).toHaveLength(2);
    expect(hidden(item)).toEqual([]);
  });

  it("flush of named notes leaves the others in their window", async () => {
    const item = fresh();
    hide(item, "n1", () => {});
    hide(item, "n2", () => {});
    await flush(item, ["n1"]);
    expect(f.sent.map((s) => s.body)).toEqual([{ kind: "delete-note", note: "n1" }]);
    expect(pending(item)).toBe(true);
    expect(hidden(item)).toEqual(["n2"]);
  });

  it("a refusal restores the note with its rule text", async () => {
    const item = fresh();
    const done = vi.fn();
    f.reply = async () => ({
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "item-terminal" }, message: "terminal" },
      },
    });
    hide(item, "n1", done);
    await flush(item);
    expect(hidden(item)).toEqual([]);
    expect(done).toHaveBeenCalledWith({ ok: false, text: "This item is read-only." });
  });

  it("hide of a note whose flush is in flight hands the result to the new subscriber", async () => {
    const item = fresh();
    let release = () => {};
    f.reply = () =>
      new Promise((r) => {
        release = () => r({ ok: true, status: 200, value: {} });
      });
    const old = vi.fn();
    const now = vi.fn();
    hide(item, "n1", old);
    const p = flush(item);
    hide(item, "n1", now);
    release();
    await p;
    expect(f.sent).toHaveLength(1);
    expect(old).not.toHaveBeenCalled();
    expect(now).toHaveBeenCalledWith({ ok: true, view: null });
  });

  it("a network failure restores the note with the fallback line", async () => {
    const item = fresh();
    const done = vi.fn();
    f.reply = async () => ({ ok: false, fail: { type: "network" } });
    hide(item, "n1", done);
    await vi.advanceTimersByTimeAsync(WINDOW_MS);
    expect(hidden(item)).toEqual([]);
    expect(done).toHaveBeenCalledWith({ ok: false, text: "Couldn't delete the note." });
  });
});
