import { beforeEach, expect, test, vi } from "vitest";
import type { Result } from "../client/http";

const f = vi.hoisted(() => ({
  sent: [] as { json: unknown; key: string }[],
  reply: null as unknown,
}));

vi.mock("../client/http", async (orig) => ({
  ...(await orig<typeof import("../client/http")>()),
  call: async (_m: string, _p: string, o: { json: unknown; key: string }) => {
    f.sent.push({ json: o.json, key: o.key });
    return f.reply;
  },
}));
vi.stubGlobal("addEventListener", () => {});
vi.stubGlobal("removeEventListener", () => {});

const { draftOf, edit, send } = await import("./draft");
const { messageDialog } = await import("../form/lazy");
const { toastStore } = await import("../ui/toasts");

const KIND = "new-item";
const View = () => null;
const open = () => messageDialog.set({ kind: KIND, View });
const close = () => messageDialog.set(null);
const ok: Result<unknown> = { ok: true, status: 200, value: {} };
const lost: Result<unknown> = { ok: false, fail: { type: "network" } };
const api = (status: number, error: unknown) => ({
  ok: false,
  fail: { type: "api", status, error },
});

beforeEach(() => {
  f.sent = [];
  edit(KIND, { body: "hello", uploads: [], sent: undefined, error: undefined, state: "edit" });
  toastStore.set(null);
  open();
});

test("lost answer, dialog closed and opened again: Retry repeats key and body", async () => {
  f.reply = lost;
  const first = send(KIND, [], "pernix");
  close();
  await first;
  expect(toastStore.get()).toMatchObject({ tone: "error", action: { label: "Open" } });
  expect(draftOf(KIND)).toMatchObject({ body: "hello", state: "failed" });
  open();
  f.reply = ok;
  await send(KIND, [{ name: "x", media: "png", size: 1, hash: "h", lines: null }], "other");
  expect(f.sent).toHaveLength(2);
  expect(f.sent[1]).toEqual(f.sent[0]);
  expect(f.sent[0].json).toEqual({ kind: KIND, text: "hello", project: "pernix", images: [] });
  expect(draftOf(KIND)).toMatchObject({ body: "", sent: undefined, state: "edit" });
  expect(messageDialog.get()).toBeNull();
});

test("a refusal makes the text editable and the next Submit has a new key", async () => {
  f.reply = api(422, { kind: "rule", detail: { rule: "quote-required" }, message: "no" });
  await send(KIND, []);
  expect(draftOf(KIND)).toMatchObject({ body: "hello", sent: undefined, state: "edit" });
  expect(draftOf(KIND).error).toBeDefined();
  expect(messageDialog.get()).not.toBeNull();
  await send(KIND, []);
  expect(f.sent[1].key).not.toBe(f.sent[0].key);
});

test("a 401 keeps the key", async () => {
  f.reply = api(401, { kind: "auth", detail: { auth: "session-ended" }, message: "ended" });
  await send(KIND, []);
  expect(draftOf(KIND).state).toBe("failed");
  await send(KIND, []);
  expect(f.sent[1]).toEqual(f.sent[0]);
});
