import type { VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { Flag, ItemView } from "../api";

const H = vi.hoisted(() => ({
  hooks: false,
  slots: new Map<number, unknown>(),
  slot: 0,
  sent: [] as unknown[],
  pending: [] as ((r: unknown) => void)[],
}));

// Header is called as a plain function, so its state lives in these slots between calls.
vi.mock("preact/hooks", async (orig) => {
  const real = await orig<typeof import("preact/hooks")>();
  const cell = <T,>(init: () => T): T => {
    const k = H.slot++;
    if (!H.slots.has(k)) H.slots.set(k, init());
    return H.slots.get(k) as T;
  };
  const pick =
    <F extends (...a: never[]) => unknown>(r: F, fake: F) =>
    (...a: Parameters<F>) =>
      (H.hooks ? fake : r)(...a);
  return {
    ...real,
    useState: pick(real.useState as (i: unknown) => unknown, (init: unknown) => {
      const c = cell(() => {
        const s: unknown[] = [typeof init === "function" ? (init as () => unknown)() : init];
        s[1] = (x: unknown) => {
          s[0] = typeof x === "function" ? (x as (p: unknown) => unknown)(s[0]) : x;
        };
        return s;
      });
      return [c[0], c[1]];
    }),
    useRef: pick(real.useRef as (i: unknown) => unknown, (init: unknown) =>
      cell(() => ({ current: init })),
    ),
    useEffect: pick(real.useEffect, () => {}),
  };
});
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: true, system: null }),
  useBoard: () => null,
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: (_id: string, body: unknown) => {
    H.sent.push(body);
    return new Promise((r) => H.pending.push(r));
  },
}));

const { Header, humanActions } = await import("./Header");
const { announcement } = await import("../move/flow");
const { toastStore } = await import("../ui/toasts");
const confirm = await import("./confirm");

const ID = "it_0123456789";
const flag = (reason: Flag["reason"]): Flag => ({ kind: "waiting-human", reason, raisedAt: 0 });
const v = (o: Partial<ItemView> = {}): ItemView => ({ ...item(ID), ...o });
const all = v({
  status: "code-review",
  pr: { number: 41 } as ItemView["pr"],
  flags: [
    flag({ "doc-approval": "design" }),
    flag("merge-permission"),
    flag({ "round-cap": "code-review" }),
  ],
});
const props = (view: ItemView, set = vi.fn()) => ({
  view,
  mobile: false,
  canMove: false,
  system: null,
  now: 0,
  set,
  fresh: async () => null,
});
const html = (view: ItemView) => renderToString(<Header {...props(view)} />);

type P = Record<string, unknown> & { children?: unknown };
function find(n: unknown, ok: (n: VNode<P>) => boolean): VNode<P> | undefined {
  if (!n || typeof n !== "object") return;
  if (Array.isArray(n)) {
    for (const c of n) {
      const r = find(c, ok);
      if (r) return r;
    }
    return;
  }
  const x = n as VNode<P>;
  return ok(x) ? x : find(x.props?.children, ok);
}
const tick = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  H.hooks = false;
  H.slots = new Map();
  H.sent = [];
  H.pending = [];
  announcement.set("");
  toastStore.set(null);
});

describe("flags -> header actions", () => {
  test("Review <doc> link, Approve merge, Override", () => {
    expect(humanActions(all)).toEqual({ review: ["design"], merge: true, cap: "code-review" });
    const s = html(all);
    expect(s).toContain(`href="/items/${ID}/docs?doc=design"`);
    expect(s).toContain(">Review Design<");
    expect(s).toMatch(/px-btn--primary[^>]*>Approve merge</);
    expect(s).toMatch(/px-btn--danger[^>]*>Override</);
  });
  test("no flags, no actions", () => {
    const s = html(v());
    for (const no of ["Review", "Approve merge", "Override"]) expect(s).not.toContain(`>${no}<`);
  });
  test("read-only (terminal or other login) hides Approve merge and Override", () => {
    for (const view of [
      { ...all, status: "done" as const },
      { ...all, writable: false },
    ]) {
      const s = html(view);
      expect(s).not.toContain(">Approve merge<");
      expect(s).not.toContain(">Override<");
    }
  });
});

describe("Open PR", () => {
  const url = "https://git.example.test/o/r/pull/41";
  test.each([false, true])("present with prUrl (mobile %s), absent without", (mobile) => {
    const r = (view: ItemView) => renderToString(<Header {...props(view)} mobile={mobile} />);
    expect(r({ ...all, prUrl: url })).toMatch(
      new RegExp(`href="${url}" target="_blank" rel="noopener noreferrer">Open PR<`),
    );
    expect(r(all)).not.toContain(">Open PR<");
  });
});

describe("send owned by Header", () => {
  const set = vi.fn();
  const render = (view = all) => {
    H.hooks = true;
    H.slot = 0;
    try {
      return Header(props(view, set)) as VNode;
    } finally {
      H.hooks = false;
    }
  };
  const open = async () => {
    const btn = find(render(), (n) => n.props?.children === "Approve merge");
    if (!btn) throw new Error("no button");
    expect(btn.props.onPointerEnter).toBeTypeOf("function");
    (btn.props.onClick as () => void)();
    await tick();
    const d = find(render(), (n) => n.type === confirm.ConfirmAction);
    if (!d) throw new Error("no dialog");
    return d.props as unknown as { onConfirm(r?: string): Promise<void>; onClose(): void };
  };

  test("closed while busy: 200 applies, toasts and announces; one request", async () => {
    const d = await open();
    const done = d.onConfirm();
    expect(find(render(), (n) => n.type === confirm.ConfirmAction)?.props.busy).toBe(true);
    d.onClose();
    expect(find(render(), (n) => n.type === confirm.ConfirmAction)).toBeUndefined();
    const after = { ...all, flags: [] };
    H.pending[0]({
      ok: true,
      status: 200,
      value: { item: ID, replayed: false, events: [], itemView: after },
    });
    await done;
    expect(set).toHaveBeenCalledWith(after, []);
    expect(announcement.get()).toBe("Merge approved.");
    expect(toastStore.get()).toEqual({ tone: "success", text: "Merge approved." });
    expect(H.sent).toEqual([{ kind: "grant-merge" }]);
  });

  test("closed while busy: refusal -> Error toast, never resent", async () => {
    const d = await open();
    const done = d.onConfirm();
    d.onClose();
    H.pending[0]({
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "item-terminal" }, message: "x" },
      },
    });
    await done;
    expect(toastStore.get()).toEqual({ tone: "error", text: "This item is read-only." });
    expect(announcement.get()).toBe("");
    expect(H.sent).toHaveLength(1);
  });

  test("Override keeps the stage captured at open when the round-cap flag clears", async () => {
    const qa = { ...all, status: "qa" as const, flags: [flag({ "round-cap": "qa" })] };
    const btn = find(render(qa), (n) => n.props?.children === "Override");
    if (!btn) throw new Error("no button");
    (btn.props.onClick as () => void)();
    await tick();
    const d = find(render({ ...qa, flags: [] }), (n) => n.type === confirm.ConfirmAction);
    expect(d?.props.stage).toBe("qa");
  });

  test("open: refusal shows in the dialog, nothing applied", async () => {
    const d = await open();
    const done = d.onConfirm();
    H.pending[0]({ ok: false, fail: { type: "network" } });
    await done;
    const now = find(render(), (n) => n.type === confirm.ConfirmAction)?.props;
    expect(now?.error).toBe("Couldn't approve the merge. Try again.");
    expect(now?.busy).toBe(false);
    expect(toastStore.get()).toBeNull();
  });
});
