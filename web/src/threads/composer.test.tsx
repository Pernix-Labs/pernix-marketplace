import type { VNode } from "preact";
import { afterEach, describe, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { ItemView } from "../api";
import type { Upload } from "../attach/upload";

const H = vi.hoisted(() => ({
  slots: new Map<number, unknown>(),
  slot: 0,
  effects: [] as (() => void)[],
  reply: null as unknown,
  sent: [] as { body: unknown; key: string }[],
}));

vi.mock("preact/hooks", () => {
  const cell = <T,>(init: () => T): T => {
    const k = H.slot++;
    if (!H.slots.has(k)) H.slots.set(k, init());
    return H.slots.get(k) as T;
  };
  const effect = (fn: () => unknown, deps?: unknown[]) => {
    const prev = cell<{ deps?: unknown[] }>(() => ({ deps: undefined }));
    if (prev.deps && deps?.every((d, j) => d === prev.deps?.[j])) return;
    prev.deps = deps;
    H.effects.push(() => void fn());
  };
  return {
    useState(init: unknown) {
      const c = cell(() => {
        const s: unknown[] = [typeof init === "function" ? init() : init];
        s[1] = (v: unknown) => {
          s[0] = typeof v === "function" ? v(s[0]) : v;
        };
        return s;
      });
      return [c[0], c[1]];
    },
    useRef: (init: unknown) => cell(() => ({ current: init })),
    useEffect: effect,
    useLayoutEffect: effect,
    useId: () => "id",
  };
});
vi.mock("../store", async (orig) => ({
  ...(await orig<typeof import("../store")>()),
  useStore: (s: { get(): unknown }) => s.get(),
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  upload: () => new Promise(() => {}),
  command: async (_id: string, body: unknown, key: string) => {
    H.sent.push({ body, key });
    return H.reply;
  },
}));
vi.mock("../ui/guard", () => ({ useLeaveGuard: vi.fn(() => ({ dialog: null, clear() {} })) }));
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: true }),
}));
vi.mock("../router", async (orig) => ({
  ...(await orig<typeof import("../router")>()),
  useRoute: () => ({ url: "/items/it_0123456789/threads?thread=th_1" }),
}));
vi.mock("../ui/media", () => ({ useMobile: () => false }));

const S = await import("./ComposerStub");
const { Composer, submit } = await import("./Composer");
const { enqueue, queue, send } = await import("./send");
const { ThreadsTab } = await import("./ThreadsTab");
const { NewThread } = await import("./NewThread");
const { useLeaveGuard } = await import("../ui/guard");
const { EDITOR_FAILED, RECONNECT } = await import("./text");

const ID = "it_0123456789";
const K = S.draftKey(ID, "th_1");
const view = (): ItemView => ({ ...item(ID), writable: true });
const io = (v = view()) => ({ view: v, set: vi.fn(), fresh: vi.fn(async () => null) });
const props = (o: Partial<Parameters<typeof Composer>[0]> = {}) => ({
  io: io(),
  thread: "th_1",
  ro: false,
  online: true,
  mobile: false,
  ...o,
});

function mount<P>(C: (p: P) => unknown) {
  const slots = new Map<number, unknown>();
  return (p: P) => {
    H.slots = slots;
    H.slot = 0;
    const out = C(p) as VNode;
    return {
      out,
      flush() {
        const fx = H.effects;
        H.effects = [];
        for (const f of fx) f();
      },
    };
  };
}

function find(v: unknown, ok: (n: VNode) => boolean): VNode | undefined {
  if (!v || typeof v !== "object") return;
  if (Array.isArray(v)) {
    for (const c of v) {
      const r = find(c, ok);
      if (r) return r;
    }
    return;
  }
  const n = v as VNode;
  if (ok(n)) return n;
  return find((n.props as { children?: unknown })?.children, ok);
}
type P = {
  onFocus(): void;
  onClick(): void;
  onInput(e: unknown): void;
  value: string;
  sel: unknown;
  class?: string;
  role?: string;
  variant?: string;
  disabled: boolean;
  children?: unknown;
};
const pr = (n: unknown): P => {
  if (!n) throw new Error("no node");
  return ((n as VNode).props ?? {}) as unknown as P;
};
const tag = (t: string) => (n: VNode) => n.type === t;
const primary = (n: VNode) => pr(n).variant === "primary";
const text = (v: unknown): string =>
  typeof v === "string" || typeof v === "number"
    ? String(v)
    : Array.isArray(v)
      ? v.map(text).join("")
      : v && typeof v === "object"
        ? text((v as VNode<{ children?: unknown }>).props?.children)
        : "";
const upload = (state: Upload["state"]): Upload => ({
  id: `u-${state}`,
  file: { name: "a.png", size: 10 } as File,
  state,
  staged: { media: "png", size: 10, hash: "h", lines: null },
});

afterEach(() => {
  drafts().set({});
  queue(ID).set([]);
  H.sent = [];
  vi.restoreAllMocks();
});
const drafts = () => S.drafts;

describe("ComposerStub", () => {
  test("first input loads the editor; draft, focus and selection carry over", async () => {
    const stub = mount(S.ComposerStub);
    let r = stub(props());
    const ta = find(r.out, tag("textarea")) as VNode<{ onInput(e: unknown): void }>;
    const el = { selectionStart: 2, selectionEnd: 4 };
    (ta.ref as { current: unknown }).current = el;
    vi.stubGlobal("document", { activeElement: el });
    ta.props.onInput({ currentTarget: { value: "hello" } });
    expect(S.draftOf(K).body).toBe("hello");
    await S.composer.load();
    await Promise.resolve();
    r = stub(props());
    expect(r.out.type).toBe(Composer);
    const sel = pr(r.out).sel;
    expect(sel).toEqual({ start: 2, end: 4, focus: true });

    const comp = mount(Composer);
    const c = comp({ ...props(), sel: sel as never });
    expect(pr(find(c.out, (n) => "onFiles" in pr(n))).value).toBe("hello");
    const box = find(c.out, (n) => pr(n).class === "px-composer") as VNode;
    const area = { focus: vi.fn(), setSelectionRange: vi.fn() };
    (box.ref as { current: unknown }).current = { querySelector: () => area };
    c.flush();
    expect(area.focus).toHaveBeenCalled();
    expect(area.setSelectionRange).toHaveBeenCalledWith(2, 4);
    vi.unstubAllGlobals();
  });

  test("load failure keeps the draft, shows the alert and Retry loads again", async () => {
    const stub = mount(S.ComposerStub);
    S.edit(K, { body: "kept" });
    const load = vi.spyOn(S.composer, "load").mockReturnValueOnce(Promise.reject(new Error("x")));
    let r = stub(props());
    pr(find(r.out, tag("textarea"))).onFocus();
    await Promise.resolve();
    await Promise.resolve();
    r = stub(props());
    const alert = find(r.out, (n) => pr(n).role === "alert");
    expect(text(alert)).toContain(EDITOR_FAILED);
    expect(pr(find(r.out, tag("textarea"))).value).toBe("kept");
    expect(find(r.out, primary)).toBeUndefined();
    pr(find(alert, (n) => text(n) === "Retry")).onClick();
    expect(load).toHaveBeenCalledTimes(2);
    await load.mock.results[1].value;
    await Promise.resolve();
    expect(stub(props()).out.type).toBe(Composer);
  });

  const fileEvent = (kind: "clipboardData" | "dataTransfer") => ({
    [kind]: { files: [new File(["x"], "s.png", { type: "image/png" })] },
    preventDefault: vi.fn(),
  });
  test("a file pasted or dropped before the editor loads goes to the upload flow (F4)", async () => {
    for (const [kind, on] of [
      ["clipboardData", "onPaste"],
      ["dataTransfer", "onDrop"],
    ] as const) {
      S.setDraft(K, S.EMPTY);
      const r = mount(S.ComposerStub)(props());
      const e = fileEvent(kind);
      (pr(find(r.out, tag("textarea"))) as unknown as Record<string, (e: unknown) => void>)[on](e);
      expect(e.preventDefault).toHaveBeenCalled();
      await vi.waitFor(() =>
        expect(S.draftOf(K).uploads.map((u) => u.file.name)).toEqual(["s.png"]),
      );
    }
  });

  test("read-only stub: a dropped file never navigates and never uploads (F4)", () => {
    const load = vi.spyOn(S.composer, "load");
    const r = mount(S.ComposerStub)(props({ ro: true }));
    const e = fileEvent("dataTransfer");
    (pr(find(r.out, tag("textarea"))) as unknown as { onDrop(e: unknown): void }).onDrop(e);
    expect(e.preventDefault).toHaveBeenCalled();
    expect(load).not.toHaveBeenCalled();
  });

  test("read-only stub never loads the editor", () => {
    const load = vi.spyOn(S.composer, "load");
    const r = mount(S.ComposerStub)(props({ ro: true }));
    pr(find(r.out, tag("textarea"))).onFocus();
    expect(load).not.toHaveBeenCalled();
  });
});

describe("Composer", () => {
  const button = (o: Parameters<typeof props>[0] = {}) => {
    const out = mount(Composer)(props(o)).out;
    return {
      out,
      b: pr(find(out, primary)),
    };
  };

  test.each([
    ["empty body", "", [], {}],
    ["whitespace body", "  ", [], {}],
    ["an upload in flight", "hi", [upload("uploading")], {}],
    ["a failed upload row", "hi", [upload("done"), upload("failed")], {}],
    ["read-only", "hi", [], { ro: true }],
  ] as const)("Reply disabled with %s", (_, body, uploads, o) => {
    S.setDraft(K, { body, needsReply: true, uploads: [...uploads] });
    expect(button(o).b.disabled).toBe(true);
  });

  test.each([
    ["sending", true],
    ["failed", false],
  ] as const)("Post aria-busy with a %s new-thread post: %s", (state, busy) => {
    enqueue(ID, {
      key: "p",
      thread: "new",
      body: "x",
      needsReply: true,
      images: [],
      state,
      at: 1,
    });
    S.edit(S.draftKey(ID, "new"), { body: "x" });
    const b = button({ thread: "new" }).b as P & { "aria-busy": boolean };
    expect(b["aria-busy"]).toBe(busy);
    expect(b.disabled).toBe(true);
  });

  test("offline: disabled with Reconnect to send.", () => {
    S.edit(K, { body: "hi" });
    const { out, b } = button({ online: false });
    expect(b.disabled).toBe(true);
    expect(text(out)).toContain(RECONNECT);
  });

  test("enabled with text and done uploads; label Reply, Post on a new thread", () => {
    S.setDraft(K, { body: "hi", needsReply: true, uploads: [upload("done")] });
    const { b } = button();
    expect(b.disabled).toBe(false);
    expect(b.children).toBe("Reply");
    S.edit(S.draftKey(ID, "new"), { body: "hi" });
    expect(button({ thread: "new" }).b.children).toBe("Post");
  });

  test("No reply needed sends needsReply false and clears the draft at once", async () => {
    S.setDraft(K, { body: "hi", needsReply: false, uploads: [] });
    H.reply = {
      ok: true,
      status: 200,
      value: { item: ID, replayed: false, events: [], itemView: null },
    };
    const done = submit(ID, "th_1", io());
    expect(S.draftOf(K).body).toBe("");
    expect(queue(ID).get()[0].state).toBe("sending");
    await done;
    expect(H.sent[0].body).toMatchObject({
      kind: "reply",
      post: { body: "hi", needsReply: false },
    });
    expect(S.dirty(ID)).toBe(false);
  });

  test("refusal restores text and uploads with the error above the composer", async () => {
    const ups = [upload("done")];
    S.setDraft(K, { body: "hi", needsReply: true, uploads: ups });
    H.reply = {
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "item-terminal" }, message: "raw" },
      },
    };
    await submit(ID, "th_1", io());
    expect(S.draftOf(K)).toEqual({
      body: "hi",
      needsReply: true,
      uploads: ups,
      error: "This item is read-only.",
    });
    const alert = find(button().out, (n) => pr(n).role === "alert");
    expect(text(alert)).toBe("This item is read-only.");
  });

  test("thread-resolved refusal shows the error and drops the draft (F6)", async () => {
    S.setDraft(K, { body: "hi", needsReply: true, uploads: [upload("done")] });
    H.reply = {
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "thread-resolved" }, message: "raw" },
      },
    };
    await submit(ID, "th_1", io());
    expect(S.draftOf(K)).toMatchObject({
      body: "",
      uploads: [],
      error: "That thread is resolved.",
    });
    expect(S.dirty(ID)).toBe(false);
  });

  test("refusal on Retry of a failed reply restores text and image rows", async () => {
    const ups = [upload("done")];
    S.setDraft(K, { body: "hi", needsReply: true, uploads: ups });
    H.reply = { ok: false, fail: { type: "network" } };
    await submit(ID, "th_1", io());
    const [p] = queue(ID).get();
    expect(p.state).toBe("failed");
    expect(S.draftOf(K).body).toBe("");
    H.reply = {
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "item-terminal" }, message: "raw" },
      },
    };
    S.settleReply(ID, p, await send(ID, p, io()));
    expect(H.sent.map((s) => s.key)).toEqual([p.key, p.key]);
    expect(S.draftOf(K)).toMatchObject({ body: "hi", uploads: ups });
    expect(S.sentRows.has(p.key)).toBe(false);
  });

  test("new thread refusal keeps the card's draft and shows the error", async () => {
    const k = S.draftKey(ID, "new");
    S.edit(k, { body: "first" });
    H.reply = {
      ok: false,
      fail: { type: "api", status: 400, error: { kind: "bad", detail: {}, message: "nope" } },
    };
    await submit(ID, "new", io());
    expect(S.draftOf(k)).toMatchObject({ body: "first", error: "nope" });
  });
});

describe("Retry of a failed new thread (F3)", () => {
  const ok = {
    ok: true,
    status: 200,
    value: { item: ID, replayed: false, events: [], itemView: null },
  };
  const fail = (body: string) =>
    enqueue(ID, {
      key: "k1",
      thread: "new",
      body,
      needsReply: true,
      images: [],
      state: "failed",
      at: 1,
    });
  const retry = async () => {
    const out = mount(NewThread)({ io: io(), online: true, mobile: false }).out;
    pr(find(out, (n) => text(n) === "Retry")).onClick();
    await vi.waitFor(() => expect(H.sent).toHaveLength(1));
    await Promise.resolve();
  };

  test("edited text: sends the card text under a new key, the old post leaves", async () => {
    fail("foo");
    S.edit(S.draftKey(ID, "new"), { body: "food" });
    H.reply = ok;
    await retry();
    expect(H.sent[0].body).toMatchObject({ kind: "open-thread", body: "food" });
    expect(H.sent[0].key).not.toBe("k1");
    await vi.waitFor(() => expect(queue(ID).get()).toEqual([]));
  });

  test("unchanged text: same key", async () => {
    fail("foo");
    S.edit(S.draftKey(ID, "new"), { body: "foo" });
    H.reply = ok;
    await retry();
    expect(H.sent[0]).toMatchObject({ key: "k1", body: { body: "foo" } });
  });
});

describe("dirty and the leave guard", () => {
  const pending = (state: "sending" | "failed") => ({
    key: state,
    thread: "th_1",
    body: "x",
    needsReply: true,
    images: [],
    state,
    at: 1,
  });

  test.each(["sending", "failed"] as const)("a %s post makes the item dirty", (state) => {
    enqueue(ID, pending(state));
    expect(S.dirty(ID)).toBe(true);
  });

  test("draft text or an upload makes it dirty; another item's draft does not", () => {
    expect(S.dirty(ID)).toBe(false);
    S.edit(S.draftKey("it_other00000", "th_1"), { body: "x" });
    expect(S.dirty(ID)).toBe(false);
    S.edit(K, { uploads: [upload("failed")] });
    expect(S.dirty(ID)).toBe(true);
    S.setDraft(K, { ...S.EMPTY, body: "x" });
    expect(S.dirty(ID)).toBe(true);
  });

  test("ThreadsTab arms the guard while dirty and disarms when clean", () => {
    const tab = mount(ThreadsTab);
    const p = io();
    tab(p);
    expect(vi.mocked(useLeaveGuard).mock.calls.at(-1)?.[0]).toBe(false);
    S.edit(K, { body: "draft" });
    tab(p);
    expect(vi.mocked(useLeaveGuard).mock.calls.at(-1)?.[0]).toBe(true);
    S.setDraft(K, S.EMPTY);
    enqueue(ID, pending("failed"));
    tab(p);
    expect(vi.mocked(useLeaveGuard).mock.calls.at(-1)?.[0]).toBe(true);
    queue(ID).set([]);
    tab(p);
    expect(vi.mocked(useLeaveGuard).mock.calls.at(-1)?.[0]).toBe(false);
    const stay = vi.mocked(useLeaveGuard).mock.calls.at(-1)?.[2] as (to: string) => boolean;
    expect(stay(`/items/${ID}/threads?thread=th_2`)).toBe(true);
    expect(stay(`/items/${ID}/threads`)).toBe(true);
    expect(stay(`/items/${ID}`)).toBe(false);
    expect(stay(`/items/${ID}/history`)).toBe(false);
  });
});

// Last: loading the upload module sticks for the rest of the file.
describe("composer upload rows (DS12)", () => {
  test.each([
    [false, "id"],
    [true, undefined],
  ] as const)("upload rows online=%s: off is %s (Reconnect to send. hint)", async (online, off) => {
    S.setDraft(K, { body: "hi", needsReply: true, uploads: [upload("failed")] });
    const c = mount(Composer);
    (
      pr(find(c(props({ online })).out, (n) => "onFiles" in pr(n))) as unknown as {
        onFiles(fs: File[]): void;
      }
    ).onFiles([]);
    await vi.dynamicImportSettled();
    const { out } = c(props({ online }));
    const row = find(out, (n) => "u" in pr(n)) as VNode<{ off?: string }>;
    expect(row.props.off).toBe(off);
    if (off)
      expect(pr(find(out, (n) => (pr(n) as P & { id?: string }).id === off)).children).toBe(
        RECONNECT,
      );
  });
});
