import { readFileSync } from "node:fs";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Applied, CommandKind, EventView, ItemView, ThreadView } from "../api";
import type { Result } from "../client/http";
import type { Io, Pending } from "./send";

const f = vi.hoisted(() => ({
  sent: [] as { id: string; body: unknown; key: string; res: (r: unknown) => void }[],
}));

vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: (id: string, body: CommandKind, key: string) =>
    new Promise((res) => f.sent.push({ id, body, key, res })),
}));

const { dirty, enqueue, landed, pendingFor, queue, send, shownPending } = await import("./send");

const thread = (id: string, posts: Partial<ThreadView["posts"][number]>[] = []) =>
  ({ id, posts }) as unknown as ThreadView;
const view = (...ids: string[]) =>
  ({ id: "I-1", threads: ids.map((t) => thread(t)) }) as unknown as ItemView;
const opened = (t: string) =>
  ({ detail: { op: { "thread-opened": { thread: t, post: "p1" } } } }) as unknown as EventView;
const ok = (v: Partial<Applied>): Result<Applied> => ({
  ok: true,
  status: 200,
  value: { item: "I-1", replayed: false, events: [], itemView: null, ...v },
});

let n = 0;
let item = "";
const pending = (over: Partial<Pending> = {}): Pending => ({
  key: `k${n}`,
  thread: "t1",
  body: "hello",
  needsReply: true,
  images: [],
  state: "sending",
  at: 100,
  ...over,
});
const io = (v = view("t1"), next: ItemView | null = null): Io => ({
  view: v,
  set: vi.fn(),
  fresh: vi.fn(async () => next),
});
const settle = async (r: unknown) => {
  await vi.waitFor(() => expect(f.sent.length).toBeGreaterThan(0));
  f.sent.at(-1)?.res(r);
};

beforeEach(() => {
  f.sent = [];
  n += 1;
  item = `I-${n}`;
});

describe("send", () => {
  it("drops the pending post on 200 and hands the view to set", async () => {
    const x = io();
    const next = view("t1");
    const done = send(item, pending(), x);
    await settle(ok({ itemView: next, events: [] }));
    expect(await done).toEqual({});
    expect(x.set).toHaveBeenCalledWith(next, []);
    expect(x.fresh).not.toHaveBeenCalled();
    expect(pendingFor(item, "t1")).toEqual([]);
    expect(f.sent[0]).toMatchObject({
      id: item,
      key: `k${n}`,
      body: {
        kind: "reply",
        thread: "t1",
        post: { body: "hello", needsReply: true, images: [], cites: [] },
      },
    });
  });

  it("calls fresh when the reply carries no itemView", async () => {
    const x = io();
    const done = send(item, pending(), x);
    await settle(ok({ itemView: null }));
    await done;
    expect(x.fresh).toHaveBeenCalledOnce();
    expect(x.set).not.toHaveBeenCalled();
  });

  it("counts replayed as success", async () => {
    const x = io();
    const done = send(item, pending(), x);
    await settle(ok({ replayed: true, itemView: view("t1") }));
    expect(await done).toEqual({});
    expect(dirty(item)).toBe(false);
  });

  it("takes the new thread id from the thread-opened event", async () => {
    const done = send(item, pending({ thread: "new" }), io(view("t1")));
    await settle(ok({ events: [opened("t9")], itemView: view("t1", "t2") }));
    expect(await done).toEqual({ thread: "t9" });
    expect(f.sent[0]?.body).toEqual({
      kind: "open-thread",
      body: "hello",
      needsReply: true,
      images: [],
      cites: [],
    });
  });

  it("reply never carries title", async () => {
    const done = send(item, pending({ title: "Stray" }), io());
    await settle(ok({ itemView: view("t1") }));
    await done;
    const b = f.sent[0]?.body as CommandKind & { kind: "reply" };
    expect(b.post).toEqual({ body: "hello", needsReply: true, images: [], cites: [] });
    expect(JSON.stringify(b)).not.toContain("title");
  });

  it("falls back to the thread missing from the previous view", async () => {
    const done = send(item, pending({ thread: "new" }), io(view("t1"), view("t1", "t2")));
    await settle(ok({ events: [], itemView: null }));
    expect(await done).toEqual({ thread: "t2" });
  });

  it("removes and restores the post on a rule refusal", async () => {
    const p = pending();
    const done = send(item, p, io());
    await settle({
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "item-terminal" }, message: "raw" },
      },
    });
    expect(await done).toEqual({ error: ["This item is read-only."] });
    expect(dirty(item)).toBe(false);
  });

  it("restores a reply refused because the thread is resolved (R3.6, F1)", async () => {
    const p = pending();
    const done = send(item, p, io());
    await settle({
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "thread-resolved" }, message: "raw" },
      },
    });
    expect(await done).toEqual({ error: ["That thread is resolved."] });
  });

  it("uses the error message when the refusal is not a rule", async () => {
    const done = send(item, pending(), io());
    await settle({
      ok: false,
      fail: {
        type: "api",
        status: 404,
        error: { kind: "not-found", detail: { "not-found": { id: "I" } }, message: "no item" },
      },
    });
    expect((await done).error).toEqual(["no item"]);
  });

  it.each([{ type: "network" }, { type: "offline" }, { type: "http", status: 502 }])(
    "marks the post failed on $type, retry reuses key and body",
    async (fail) => {
      const p = pending();
      const x = io();
      const first = send(item, p, x);
      await settle({ ok: false, fail });
      expect(await first).toEqual({});
      const [failed] = pendingFor(item, "t1");
      expect(failed).toMatchObject({ key: p.key, body: p.body, state: "failed" });
      expect(dirty(item)).toBe(true);

      const second = send(item, failed as Pending, x);
      expect(pendingFor(item, "t1")).toEqual([{ ...p, state: "sending" }]);
      await settle(ok({ itemView: view("t1") }));
      await second;
      expect(f.sent.map((s) => [s.key, (s.body as { post: { body: string } }).post.body])).toEqual([
        [p.key, "hello"],
        [p.key, "hello"],
      ]);
      expect(pendingFor(item, "t1")).toEqual([]);
    },
  );
});

describe("queue", () => {
  it("is dirty while any post is sending or failed", () => {
    expect(dirty(item)).toBe(false);
    enqueue(item, pending({ state: "sending" }));
    expect(dirty(item)).toBe(true);
    queue(item).set([pending({ state: "failed" })]);
    expect(dirty(item)).toBe(true);
    queue(item).set([]);
    expect(dirty(item)).toBe(false);
  });

  it("keeps one store per item and filters by thread", () => {
    enqueue(item, pending({ key: "a", thread: "t1" }));
    enqueue(item, pending({ key: "b", thread: "t2" }));
    expect(pendingFor(item, "t2").map((p) => p.key)).toEqual(["b"]);
    expect(pendingFor(`${item}-other`, "t1")).toEqual([]);
  });
});

describe("shownPending", () => {
  const p = pending({ body: "same", at: 100 });
  it("hides a post once the real human post with that body lands", () => {
    expect(shownPending(thread("t1", [{ author: "human", body: "same", at: 100 }]), [p])).toEqual(
      [],
    );
  });
  it.each([
    { author: "human", body: "other", at: 200 },
    { author: "human", body: "same", at: 99 },
    { author: "system", body: "same", at: 200 },
  ])("keeps it for $author/$body/$at", (post) => {
    expect(shownPending(thread("t1", [post as never]), [p])).toEqual([p]);
  });
});

describe("landed (F1)", () => {
  it("drops a failed reply once its real post arrives, so dirty() clears", () => {
    enqueue(item, pending({ key: "a", body: "same", at: 100, state: "failed" }));
    enqueue(item, pending({ key: "b", body: "other", at: 100, state: "failed" }));
    const gone = landed(item, thread("t1", [{ author: "human", body: "same", at: 150 }]));
    expect(gone.map((p) => p.key)).toEqual(["a"]);
    expect(pendingFor(item, "t1").map((p) => p.key)).toEqual(["b"]);
    landed(item, thread("t1", [{ author: "human", body: "other", at: 150 }]));
    expect(dirty(item)).toBe(false);
  });
});

it("never touches browser storage (C3)", () => {
  const src = readFileSync(new URL("./send.ts", import.meta.url), "utf8");
  expect(src).not.toMatch(/localStorage|sessionStorage|indexedDB/i);
});
