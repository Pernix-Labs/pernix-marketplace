import { renderToString } from "preact-render-to-string";
import { expect, test, vi } from "vitest";
import { AT, oneOff, spec } from "../../e2e/fake/fixtures";
import type { Error as ApiError, CommandKind, ItemView, NoteView } from "../api";
import type { Result } from "../client/http";

// No DOM here: a two-hook harness runs useNotes like a render would.
const H = vi.hoisted(() => ({ slots: [] as unknown[], deps: [] as unknown[][], i: 0, e: 0 }));
vi.mock("preact/hooks", async (orig) => ({
  ...(await orig<typeof import("preact/hooks")>()),
  useState(init: unknown) {
    const k = H.i++;
    if (!(k in H.slots)) H.slots[k] = init;
    const set = (v: unknown) => {
      H.slots[k] = typeof v === "function" ? v(H.slots[k]) : v;
    };
    return [H.slots[k], set];
  },
  useEffect(f: () => void, deps: unknown[]) {
    const k = H.e++;
    const old = H.deps[k];
    if (old && deps.every((d, j) => d === old[j])) return;
    H.deps[k] = deps;
    f();
  },
}));
const io = vi.hoisted(() => ({
  notes: vi.fn(),
  command: vi.fn(),
}));
vi.mock("../client/routes", () => io);
const { useNotes } = await import("./notes");
const { cmdOf, save, sender } = await import("./NoteEditor");
const { Notes } = await import("./NotesPanel");

const draft = oneOff.notes[0] as NoteView;
const sent = spec.notes[0] as NoteView;
const refused = (rule: unknown): Result<never> => ({
  ok: false,
  fail: { type: "api", status: 422, error: { detail: { rule }, message: "no" } as ApiError },
});

test("add and edit send the DS12 bodies with the Save's key", async () => {
  io.command.mockResolvedValue({ ok: true, status: 200, value: { itemView: oneOff } });
  const lines = { start: 3, end: 4 };
  const add = cmdOf(AT.file, { lines }, "hi");
  expect(add).toEqual({ kind: "add-note", target: AT.file, lines, body: "hi" });
  expect(cmdOf(AT.file, { note: draft }, "new")).toEqual({
    kind: "edit-note",
    note: draft.id,
    body: "new",
  } satisfies CommandKind);
  expect(await save(oneOff.id, add, "k1")).toEqual({ ok: true, view: oneOff });
  expect(io.command).toHaveBeenCalledWith(oneOff.id, add, "k1");
});

test("refusal returns rule text; network and 401 return null so the editor offers Retry", async () => {
  const cmd = cmdOf(AT.file, { note: draft }, "body");
  io.command.mockResolvedValueOnce(refused("note-sent"));
  expect(await save(oneOff.id, cmd, "k")).toEqual({
    ok: false,
    text: "That note was already sent.",
  });
  io.command.mockResolvedValueOnce(refused({ "unknown-note": draft.id }));
  expect((await save(oneOff.id, cmd, "k")).ok).toBe(false);
  io.command.mockResolvedValueOnce({ ok: false, fail: { type: "network" } });
  expect(await save(oneOff.id, cmd, "k")).toEqual({ ok: false, text: null });
  io.command.mockResolvedValueOnce({
    ok: false,
    fail: { type: "api", status: 401, error: { detail: {}, message: "" } },
  });
  expect(await save(oneOff.id, cmd, "k")).toEqual({ ok: false, text: null });
});

test("useNotes reads once per view identity", async () => {
  io.notes.mockResolvedValue({ ok: true, status: 200, value: { notes: [draft] } });
  const run = (v: ItemView) => {
    H.i = 0;
    H.e = 0;
    return useNotes(v.id, AT.file, v);
  };
  expect(run(oneOff)).toEqual({ state: "loading" });
  await Promise.resolve();
  expect(run(oneOff)).toEqual({ state: "ok", notes: [draft] });
  expect(io.notes).toHaveBeenCalledTimes(1);
  run({ ...oneOff });
  expect(io.notes).toHaveBeenCalledTimes(2);
});

test("after a network failure the next Save resends the same key until a reply arrives", async () => {
  io.command.mockReset();
  const send = sender();
  io.command.mockResolvedValueOnce({ ok: false, fail: { type: "network" } });
  await send(oneOff.id, cmdOf(AT.file, { lines: { start: 1, end: 1 } }, "a"));
  io.command.mockResolvedValueOnce({ ok: true, status: 200, value: { itemView: oneOff } });
  await send(oneOff.id, cmdOf(AT.file, { lines: { start: 1, end: 1 } }, "a, edited"));
  io.command.mockResolvedValueOnce({ ok: true, status: 200, value: { itemView: oneOff } });
  await send(oneOff.id, cmdOf(AT.file, { lines: { start: 2, end: 2 } }, "b"));
  const keys = io.command.mock.calls.map((c) => c[2]);
  expect(keys[1]).toBe(keys[0]);
  expect(keys[2]).not.toBe(keys[0]);
});

test("useNotes: a new attachment starts loading and a failed read never shows the old cards", async () => {
  H.slots = [];
  H.deps = [];
  const run = (at: string) => {
    H.i = 0;
    H.e = 0;
    return useNotes(oneOff.id, at, oneOff);
  };
  io.notes.mockResolvedValueOnce({ ok: true, status: 200, value: { notes: [draft] } });
  run(AT.file);
  await Promise.resolve();
  expect(run(AT.file)).toEqual({ state: "ok", notes: [draft] });
  io.notes.mockResolvedValueOnce({ ok: false, fail: { type: "network" } });
  expect(run(AT.design)).toEqual({ state: "loading" });
  await Promise.resolve();
  expect(run(AT.design).state).toBe("failed");
});

test("cards: Edit only on own drafts while writable; sent shows Sent", () => {
  const agent = { ...draft, id: "nt_x", author: "system" } as NoteView;
  const notes = [draft, sent, agent];
  const html = (ro: boolean) =>
    renderToString(
      <Notes notes={notes} ro={ro} mobile={false} onEdit={() => {}} onDelete={() => {}} />,
    );
  const w = html(false);
  expect(w.match(/>Edit</g)).toHaveLength(1);
  expect(w).toContain(">Sent<");
  expect(w).toContain("2 drafts · 1 sent");
  expect(w).toContain(`id="px-note-${draft.id}"`);
  const r = html(true);
  expect(r).not.toContain(">Edit<");
  expect(r).toContain("<p>Note 1</p>");
});
