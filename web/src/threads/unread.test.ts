import { afterEach, describe, expect, test, vi } from "vitest";
import { post, thread } from "../../e2e/fake/fixtures";
import type { ThreadView } from "../api";
import type { Result } from "../client/http";

const H = vi.hoisted(() => ({
  slots: [] as unknown[],
  i: 0,
  effects: [] as (() => void)[],
  cleanups: [] as (() => void)[],
  calls: [] as { th: string; upTo: string; res: (r: Result<unknown>) => void }[],
}));

vi.mock("preact/hooks", () => ({
  useRef(init: unknown) {
    const k = H.i++;
    H.slots[k] ??= { current: init };
    return H.slots[k];
  },
  useEffect(fn: () => (() => void) | undefined, deps: unknown[]) {
    const k = H.i++;
    const prev = H.slots[k] as unknown[] | undefined;
    if (prev?.every((d, j) => d === deps[j])) return;
    H.slots[k] = deps;
    H.effects.push(() => {
      const c = fn();
      if (c) H.cleanups.push(c);
    });
  },
}));
vi.mock("../client/threads", () => ({
  markRead: (_id: string, th: string, upTo: string) =>
    new Promise((res) => H.calls.push({ th, upTo, res })),
}));

const listeners = new Set<() => void>();
const doc = {
  visibilityState: "visible",
  addEventListener: (_: string, f: () => void) => listeners.add(f),
  removeEventListener: (_: string, f: () => void) => listeners.delete(f),
};
vi.stubGlobal("document", doc);
const fire = () => {
  for (const f of [...listeners]) f();
};

const { markTarget, marks, recordMark, unreadPost, unreadThread, useMarkRead } = await import(
  "./unread"
);

let n = 0;
let I = "";
const p = (id: string, unread?: boolean) =>
  post({ id, ...(unread === undefined ? {} : { unread }) });
const th = (posts: ReturnType<typeof p>[], unread?: boolean): ThreadView =>
  thread({ id: "th_1", posts, ...(unread === undefined ? {} : { unread }) });
const T = () => th([p("a", false), p("b", true), p("c", true)], true);
const rows = (t: ThreadView) => t.posts.map((x) => unreadPost(I, t, x));

function mount() {
  H.slots = [];
  H.cleanups = [];
  return {
    render(t: ThreadView, online = true) {
      H.i = 0;
      const held = useMarkRead(I, t, online);
      const fx = H.effects;
      H.effects = [];
      for (const f of fx) f();
      return held;
    },
    unmount() {
      for (const c of H.cleanups) c();
    },
  };
}
const tick = () => new Promise((r) => setTimeout(r, 0));
const ok = (upTo: string) => ({
  ok: true as const,
  status: 200,
  value: { item: I, thread: "th_1", upTo },
});

afterEach(() => {
  n += 1;
  I = `it_${n}`;
  H.calls = [];
  doc.visibilityState = "visible";
  listeners.clear();
});
I = "it_0";

describe("unread seam", () => {
  test("unreadPost and unreadThread from served unread and confirmed mark", () => {
    const t = T();
    expect(rows(t)).toEqual([false, true, true]);
    expect(unreadThread(I, t)).toBe(true);
    const v0 = marks.get();
    recordMark(I, t, "b");
    expect(marks.get()).toBe(v0 + 1);
    expect(rows(t)).toEqual([false, false, true]);
    expect(unreadThread(I, t)).toBe(true);
    recordMark(I, t, "c");
    expect(rows(t)).toEqual([false, false, false]);
    expect(unreadThread(I, t)).toBe(false);
    const agent = th([p("x"), p("y")]);
    expect([...rows(agent), unreadThread(I, agent)]).toEqual([false, false, false]);
    expect(unreadThread(I, th([p("z", true)], false))).toBe(false);
  });

  test("markTarget: newest served post on open, null when absent, offline, in flight or not later", () => {
    const t = T();
    const o = { first: true, visible: false, online: true, inflight: false };
    expect(markTarget(I, t, o)).toBe("c");
    expect(markTarget(I, th([p("x"), p("y")]), o)).toBeNull();
    expect(markTarget(I, t, { ...o, online: false })).toBeNull();
    expect(markTarget(I, t, { ...o, inflight: true })).toBeNull();
    expect(markTarget(I, t, { ...o, first: false })).toBeNull();
    expect(markTarget(I, t, { ...o, first: false, visible: true })).toBe("c");
    recordMark(I, t, "c");
    expect(markTarget(I, t, o)).toBeNull();
  });

  test("open sends once, offline sends nothing", async () => {
    const m = mount();
    m.render(T(), false);
    expect(H.calls).toHaveLength(0);
    const m2 = mount();
    m2.render(T());
    expect(H.calls.map((c) => c.upTo)).toEqual(["c"]);
  });

  test("arrival while hidden waits for visible", () => {
    const m = mount();
    m.render(th([p("a", false)], false));
    expect(H.calls).toHaveLength(0);
    doc.visibilityState = "hidden";
    m.render(th([p("a", false), p("b", true)], true));
    fire();
    expect(H.calls).toHaveLength(0);
    doc.visibilityState = "visible";
    fire();
    expect(H.calls.map((c) => c.upTo)).toEqual(["b"]);
    fire();
    expect(H.calls).toHaveLength(1);
    m.unmount();
    expect(listeners.size).toBe(0);
  });

  test("repeat same upTo and raced older upTo keep the later mark", async () => {
    const t = T();
    const m = mount();
    const held = m.render(t);
    expect([...held]).toEqual(["b", "c"]);
    H.calls[0].res(ok("c"));
    await tick();
    expect(rows(t)).toEqual([false, false, false]);
    m.render({ ...t });
    expect(H.calls).toHaveLength(1);
    recordMark(I, t, "c");
    recordMark(I, t, "a");
    expect(rows(t)).toEqual([false, false, false]);
    expect([...m.render({ ...t })]).toEqual(["b", "c"]);
    expect([...mount().render({ ...t })]).toEqual([]);
  });

  test("failure does not resend until a new view", async () => {
    const t = T();
    const t2 = { ...t };
    const m = mount();
    m.render(t);
    m.render(t2);
    expect(H.calls).toHaveLength(1);
    H.calls[0].res({ ok: false, fail: { type: "network" } });
    await tick();
    m.render(t2);
    doc.visibilityState = "hidden";
    fire();
    doc.visibilityState = "visible";
    fire();
    expect(H.calls).toHaveLength(1);
    expect(rows(t)).toEqual([false, true, true]);
    m.render({ ...t });
    expect(H.calls.map((c) => c.upTo)).toEqual(["c", "c"]);
  });

  test("reopen while in flight sends no second request", async () => {
    const m1 = mount();
    m1.render(T());
    m1.unmount();
    const m2 = mount();
    m2.render(thread({ id: "th_2", posts: [p("x", true)], unread: true }));
    m2.unmount();
    const m3 = mount();
    const t = T();
    m3.render(t);
    expect(H.calls.map((c) => c.th)).toEqual(["th_1", "th_2"]);
    H.calls[0].res(ok("c"));
    await tick();
    expect(H.calls).toHaveLength(2);
    expect(rows(t)).toEqual([false, false, false]);
  });
});
