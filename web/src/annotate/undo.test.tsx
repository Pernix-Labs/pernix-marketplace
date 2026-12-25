import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { CommandKind, NoteView } from "../api";
import type { Result } from "../client/http";

// Node env has no DOM: a minimal hook runner so state, effects and unmount cleanups run.
type Cell = { v?: unknown; deps?: unknown[]; cleanup?: unknown };
const H = vi.hoisted(() => ({ slots: new Map<number, Cell>(), i: 0, queue: [] as (() => void)[] }));
vi.mock("preact/hooks", async (orig) => ({
  ...(await orig<typeof import("preact/hooks")>()),
  useState(init: unknown) {
    const k = H.i++;
    if (!H.slots.has(k)) H.slots.set(k, { v: init });
    const c = H.slots.get(k) as Cell;
    const set = (v: unknown) => {
      c.v = typeof v === "function" ? v(c.v) : v;
    };
    return [c.v, set];
  },
  useEffect(fn: () => unknown, deps?: unknown[]) {
    const k = H.i++;
    const prev = H.slots.get(k);
    if (prev && deps?.every((d, j) => d === prev.deps?.[j])) return;
    H.queue.push(() => {
      if (typeof prev?.cleanup === "function") prev.cleanup();
      H.slots.set(k, { deps, cleanup: fn() });
    });
  },
}));
const f = vi.hoisted(() => ({
  sent: [] as CommandKind[],
  reply: null as null | (() => Promise<Result<unknown>>),
  toasts: [] as unknown[],
}));
vi.mock("../client/routes", () => ({
  command: async (_: string, body: CommandKind) => {
    f.sent.push(body);
    return f.reply ? f.reply() : { ok: true, status: 200, value: {} };
  },
}));
vi.mock("../ui/toasts", async (orig) => ({
  ...(await orig<typeof import("../ui/toasts")>()),
  toast: (...a: unknown[]) => f.toasts.push(a),
}));
const on = vi.fn();
const off = vi.fn();
vi.stubGlobal("addEventListener", on);
vi.stubGlobal("removeEventListener", off);

const { asks, editing, useDeletes } = await import("./NotesPanel");
const { WINDOW_MS } = await import("./deletes");

let n = 0;
let item = "";
const fresh = vi.fn();
const set = vi.fn();
function render() {
  H.i = 0;
  const r = useDeletes(item, set, fresh);
  for (const q of H.queue) q();
  H.queue = [];
  return r;
}
function unmount() {
  for (const c of H.slots.values()) if (typeof c.cleanup === "function") c.cleanup();
  H.slots.clear();
}

beforeEach(() => {
  vi.useFakeTimers();
  item = `PX-${++n}`;
  f.sent = [];
  f.reply = null;
  f.toasts = [];
  fresh.mockReset();
  set.mockReset();
  on.mockReset();
  off.mockReset();
});
afterEach(() => {
  unmount();
  vi.useRealTimers();
});

test("undo inside the window: card back, nothing sent", async () => {
  render().hide("n1");
  const r = render();
  expect(r.gone).toEqual(["n1"]);
  r.undo("n1");
  expect(render().gone).toEqual([]);
  await vi.advanceTimersByTimeAsync(WINDOW_MS * 3);
  expect(f.sent).toEqual([]);
});

test("window end sends one delete-note, then notes re-fetch", async () => {
  render().hide("n1");
  await vi.advanceTimersByTimeAsync(WINDOW_MS - 1);
  expect(f.sent).toEqual([]);
  await vi.advanceTimersByTimeAsync(1);
  expect(f.sent).toEqual([{ kind: "delete-note", note: "n1" }]);
  expect(render().gone).toEqual([]);
  expect(fresh).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(WINDOW_MS * 2);
  expect(f.sent).toHaveLength(1);
});

test("window end 200 with item view: set(view, []), no fresh()", async () => {
  const view = { id: item, notes: [] };
  f.reply = async () => ({ ok: true, status: 200, value: { itemView: view, events: [] } });
  render().hide("n1");
  await vi.advanceTimersByTimeAsync(WINDOW_MS);
  expect(set).toHaveBeenCalledWith(view, []);
  expect(fresh).not.toHaveBeenCalled();
});

test("failure: card back + Error toast", async () => {
  f.reply = async () => ({ ok: false, fail: { type: "network" } });
  render().hide("n1");
  await vi.advanceTimersByTimeAsync(WINDOW_MS);
  expect(render().gone).toEqual([]);
  expect(f.toasts).toEqual([["error", "Couldn't delete the note."]]);
});

test("unmount flushes every pending delete at once", () => {
  const r = render();
  r.hide("n1");
  r.hide("n2");
  render();
  unmount();
  expect(f.sent).toEqual([
    { kind: "delete-note", note: "n1" },
    { kind: "delete-note", note: "n2" },
  ]);
});

test("beforeunload guard armed during the window only", async () => {
  render();
  expect(on).not.toHaveBeenCalled();
  render().hide("n1");
  render();
  expect(on).toHaveBeenCalledWith("beforeunload", expect.any(Function));
  const ask = on.mock.calls[0][1];
  await vi.advanceTimersByTimeAsync(WINDOW_MS);
  render();
  expect(off).toHaveBeenCalledWith("beforeunload", ask);
});

test("switching the editor target with unsaved text asks first", () => {
  const a = { note: { id: "nt_a" } as NoteView };
  const b = { note: { id: "nt_b" } as NoteView };
  const lines = { lines: { start: 1, end: 2 } };
  expect(asks(a, b, true)).toBe(true);
  expect(asks(a, lines, true)).toBe(true);
  expect(asks(a, b, false)).toBe(false);
  expect(asks(a, a, true)).toBe(false);
  expect(asks(null, b, true)).toBe(false);
});

test("delete asks only for the note open in the editor", () => {
  const a = { note: { id: "nt_a" } as NoteView };
  expect(editing(a, "nt_a")).toBe(true);
  expect(editing(a, "nt_b")).toBe(false);
  expect(editing({ lines: { start: 1, end: 2 } }, "nt_a")).toBe(false);
  expect(editing(null, "nt_a")).toBe(false);
});
