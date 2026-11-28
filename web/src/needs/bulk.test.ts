import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import type { Result } from "../client/http";
import { ruleText } from "../text/rules";

const H = vi.hoisted(() => ({
  sent: [] as { id: string; kind: string; key: string }[],
  reply: (_id: string, _n: number): unknown => ({ ok: true, value: {}, status: 200 }),
}));

vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: async (id: string, b: { kind: string }, key: string) => {
    H.sent.push({ id, kind: b.kind, key });
    return H.reply(id, H.sent.filter((s) => s.id === id).length) as Result<unknown>;
  },
}));

const { sendAll, undoable, UNDO_MS } = await import("./bulk");

const refused: Result<unknown> = {
  ok: false,
  fail: {
    type: "api",
    status: 409,
    error: { kind: "rule", detail: { rule: "nothing-held" }, message: "rule" } as never,
  },
};

beforeEach(() => {
  H.sent = [];
  H.reply = () => ({ ok: true, value: {}, status: 200 });
});
afterEach(() => vi.useRealTimers());

describe("sendAll", () => {
  test("one grant per id, each with its own key", async () => {
    const out = await sendAll(["a", "b", "c"], "grant-merge");
    expect(out.every((o) => o.ok)).toBe(true);
    expect(H.sent.map((s) => [s.id, s.kind])).toEqual([
      ["a", "grant-merge"],
      ["b", "grant-merge"],
      ["c", "grant-merge"],
    ]);
    expect(new Set(H.sent.map((s) => s.key)).size).toBe(3);
  });
  test("network loss retries once with the same key", async () => {
    H.reply = (_id, n) =>
      n === 1 ? { ok: false, fail: { type: "network" } } : { ok: true, value: {}, status: 200 };
    const out = await sendAll(["a"], "grant-merge");
    expect(out).toEqual([{ id: "a", ok: true }]);
    expect(H.sent).toHaveLength(2);
    expect(H.sent[0].key).toBe(H.sent[1].key);
  });
  test("per-id outcome with the refusal text", async () => {
    H.reply = (id) => (id === "b" ? refused : { ok: true, value: {}, status: 200 });
    const out = await sendAll(["a", "b"], "grant-merge");
    expect(out[0]).toEqual({ id: "a", ok: true });
    expect(out[1].ok).toBe(false);
    expect(out[1]).toEqual({ id: "b", ok: false, error: ruleText("nothing-held", {}, "rule") });
  });
  test("network loss twice reports a retry text", async () => {
    H.reply = () => ({ ok: false, fail: { type: "network" } });
    expect(await sendAll(["a"], "grant-merge")).toEqual([
      { id: "a", ok: false, error: "Couldn't approve the merge. Try again." },
    ]);
  });
});

describe("sendAll keys (DS14, R13.2)", () => {
  test("a failed id keeps its key for the next send; a new key only after success", async () => {
    H.reply = () => ({ ok: false, fail: { type: "network" } });
    await sendAll(["k"], "revoke-merge");
    H.reply = () => ({ ok: true, value: {}, status: 200 });
    await sendAll(["k"], "revoke-merge");
    await sendAll(["k"], "revoke-merge");
    const keys = H.sent.map((s) => s.key);
    expect(new Set(keys.slice(0, 3)).size).toBe(1);
    expect(keys[3]).not.toBe(keys[0]);
  });
  test("replayed with no itemView counts as applied, so Undo covers it (F12)", async () => {
    H.reply = () => ({
      ok: true,
      status: 200,
      value: { item: "a", replayed: true, events: [], itemView: null },
    });
    expect(await sendAll(["a"], "grant-merge")).toEqual([{ id: "a", ok: true }]);
  });
});

describe("undoable", () => {
  test("Undo revokes the applied ids only", async () => {
    vi.useFakeTimers();
    const u = undoable(["a", "c"], () => {});
    const out = await u.undo();
    expect(out?.map((o) => o.id)).toEqual(["a", "c"]);
    expect(H.sent.map((s) => [s.id, s.kind])).toEqual([
      ["a", "revoke-merge"],
      ["c", "revoke-merge"],
    ]);
    expect(u.undo()).toBeNull();
  });
  test("expires after 5 s", () => {
    vi.useFakeTimers();
    const end = vi.fn();
    const u = undoable(["a"], end);
    vi.advanceTimersByTime(UNDO_MS - 1);
    expect(end).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(end).toHaveBeenCalledOnce();
    expect(u.undo()).toBeNull();
    expect(H.sent).toEqual([]);
  });
  test("close ends Undo without the expiry callback", () => {
    vi.useFakeTimers();
    const end = vi.fn();
    const u = undoable(["a"], end);
    u.close();
    vi.advanceTimersByTime(UNDO_MS);
    expect(end).not.toHaveBeenCalled();
    expect(u.undo()).toBeNull();
  });
});
