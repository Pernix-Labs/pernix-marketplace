import type { ComponentChildren, VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { AttachmentView, DocState, ItemView } from "../api";

const H = vi.hoisted(() => ({
  hooks: false,
  slots: new Map<number, unknown>(),
  slot: 0,
  writable: true,
  sent: [] as { body: unknown; key: string }[],
  pending: [] as ((r: unknown) => void)[],
  gets: [] as string[],
  got: null as unknown,
  getFails: false,
}));

// DocHead is called as a plain function, so its state lives in these slots between calls.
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
        const s: unknown[] = [init];
        s[1] = (x: unknown) => {
          s[0] = x;
        };
        return s;
      });
      return [c[0], c[1]];
    }),
    useRef: pick(real.useRef as (i: unknown) => unknown, (init: unknown) =>
      cell(() => ({ current: init })),
    ),
  };
});
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: H.writable }),
}));
vi.mock("../time", async (orig) => ({
  ...(await orig<typeof import("../time")>()),
  useNow: () => 0,
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: (_id: string, body: unknown, key: string) => {
    H.sent.push({ body, key });
    return new Promise((r) => H.pending.push(r));
  },
  item: async (id: string) => {
    H.gets.push(id);
    if (H.getFails) return { ok: false, fail: { type: "network" } };
    return { ok: true, status: 200, value: H.got };
  },
}));

const { DocHead } = await import("./DocHead");
const { Confirm } = await import("../item/ConfirmDialog");
const { announcement } = await import("../move/flow");
const { toastStore } = await import("../ui/toasts");

const ID = "it_0123456789";
const HASH = `sha256:8c03d1e${"0".repeat(57)}`;
const ds = (o: Partial<DocState> = {}): DocState => ({
  gate: "pending-review",
  current: "at_req1",
  submittedAt: null,
  approval: null,
  changesOn: null,
  ...o,
});
const missing = ds({ gate: "missing", current: null });
const att = { id: "at_req1", hash: HASH } as AttachmentView;
const view = (o: Partial<ItemView> = {}): ItemView => ({
  ...item(ID),
  type: "spec",
  status: "specifying",
  docs: [ds(), missing, missing, missing],
  attachments: [att],
  ...o,
});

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
const text = (n: VNode) => renderToString(n).replace(/<[^>]*>/g, " ");

let set = vi.fn();
let fresh = vi.fn(async () => null);
const render = (v = view(), at?: string) => {
  H.hooks = true;
  H.slot = 0;
  try {
    return DocHead({ view: v, doc: "requirements", mobile: false, at, set, fresh }) as VNode;
  } finally {
    H.hooks = false;
  }
};
const approveBtn = (n: VNode) => find(n, (x) => x.props?.children === "Approve");
const dialog = (v?: ItemView) => find(render(v), (n) => n.type === Confirm)?.props;
const tick = () => new Promise((r) => setTimeout(r, 0));
const open = async (v?: ItemView) => {
  const b = approveBtn(render(v));
  if (!b) throw new Error("no Approve");
  expect(b.props.onPointerEnter).toBeTypeOf("function");
  (b.props.onClick as () => void)();
  await tick();
  const d = dialog(v);
  if (!d) throw new Error("no dialog");
  return d as unknown as { onConfirm(): Promise<void>; onClose(): void } & P;
};
const ok = (itemView: ItemView | null, replayed = false) => ({
  ok: true,
  status: 200,
  value: { item: ID, replayed, events: [], itemView },
});
const refuse = (rule: unknown) => ({
  ok: false,
  fail: { type: "api", status: 409, error: { kind: "rule", detail: { rule }, message: "x" } },
});

beforeEach(() => {
  H.slots = new Map();
  H.writable = true;
  H.getFails = false;
  H.sent = [];
  H.pending = [];
  H.gets = [];
  H.got = null;
  set = vi.fn();
  fresh = vi.fn(async () => null);
  announcement.set("");
  toastStore.set(null);
});

describe("Approve", () => {
  test("confirm copy names the doc and the shown hash; nothing sent before confirm", async () => {
    const d = await open();
    expect(d.title).toBe("Approve Requirements?");
    expect(
      renderToString(<span>{d.body as ComponentChildren}</span>).replace(/<[^>]+>/g, ""),
    ).toContain("version 8c03d1e, the version shown");
    expect(d.confirm).toBe("Approve Requirements");
    expect(d.busyLabel).toBe("Approving…");
    expect(H.sent).toEqual([]);
  });

  test("body carries AttachmentView.hash, via ui, quote null; state unchanged until 200", async () => {
    const d = await open();
    const done = d.onConfirm();
    expect(H.sent.map((s) => s.body)).toEqual([
      { kind: "approve-doc", doc: "requirements", hash: HASH, via: "ui", quote: null },
    ]);
    expect(dialog()?.busy).toBe(true);
    expect(set).not.toHaveBeenCalled();
    expect(text(render())).toContain("Pending review");
    const after = view({ docs: [ds({ gate: "approved" }), missing, missing, missing] });
    H.pending[0](ok(after));
    await done;
    expect(set).toHaveBeenCalledWith(after, []);
    expect(announcement.get()).toBe("Requirements approved.");
    expect(dialog()).toBeUndefined();
  });

  test("replayed counts as success; closed while busy still applies", async () => {
    const d = await open();
    const done = d.onConfirm();
    d.onClose();
    const after = view({ docs: [ds({ gate: "approved" }), missing, missing, missing] });
    H.pending[0](ok(after, true));
    await done;
    expect(set).toHaveBeenCalledWith(after, []);
    expect(announcement.get()).toBe("Requirements approved.");
    expect(toastStore.get()).toBeNull();
  });

  test("doc-hash-mismatch: one request, item GET applied with set, banner, dialog closed", async () => {
    const d = await open();
    const done = d.onConfirm();
    H.got = view({ attachments: [att, { id: "at_req2", hash: "sha256:new" } as AttachmentView] });
    H.pending[0](refuse({ "doc-hash-mismatch": { doc: "requirements" } }));
    await done;
    expect(H.sent).toHaveLength(1);
    expect(H.gets).toEqual([ID]);
    expect(set).toHaveBeenCalledWith(H.got, []);
    expect(dialog()).toBeUndefined();
    expect(text(render())).toContain(
      "Requirements changed since you read it. A newer version is shown. Review it before approving.",
    );
  });

  test("doc-hash-mismatch + failing item GET: load-failed copy, no newer-version claim, one request", async () => {
    H.getFails = true;
    const d = await open();
    const done = d.onConfirm();
    H.pending[0](refuse({ "doc-hash-mismatch": { doc: "requirements" } }));
    await done;
    expect(H.sent).toHaveLength(1);
    expect(H.gets).toEqual([ID]);
    expect(set).not.toHaveBeenCalled();
    expect(dialog()).toBeUndefined();
    const t = text(render());
    expect(t).toContain("Requirements changed since you read it. Couldn't load this doc.");
    expect(t).not.toContain("A newer version is shown.");
  });

  test("refusal after close -> Error toast", async () => {
    const d = await open();
    const done = d.onConfirm();
    d.onClose();
    H.pending[0](refuse("item-terminal"));
    await done;
    expect(toastStore.get()).toEqual({ tone: "error", text: "This item is read-only." });
    expect(text(render())).not.toContain("This item is read-only.");
    expect(H.sent).toHaveLength(1);
  });

  test("doc-hash-mismatch after close: Error toast and re-fetch, no banner", async () => {
    const d = await open();
    const done = d.onConfirm();
    d.onClose();
    H.got = view();
    H.pending[0](refuse({ "doc-hash-mismatch": { doc: "requirements" } }));
    await done;
    expect(H.gets).toEqual([ID]);
    expect(set).toHaveBeenCalledWith(H.got, []);
    expect(toastStore.get()?.tone).toBe("error");
    expect(text(render())).not.toContain("A newer version is shown.");
    expect(H.sent).toHaveLength(1);
  });

  test("network failure keeps the dialog; Retry reuses the key", async () => {
    const d = await open();
    const first = d.onConfirm();
    H.pending[0]({ ok: false, fail: { type: "network" } });
    await first;
    const again = dialog() as unknown as {
      error: { id?: string }[] | string | null;
      busy: boolean;
    };
    expect(again.error).toEqual(["Couldn't approve. Try again."]);
    expect(again?.busy).toBe(false);
    const second = (again as unknown as { onConfirm(): Promise<void> }).onConfirm();
    H.pending[1](ok(view()));
    await second;
    expect(H.sent).toHaveLength(2);
    expect(H.sent[1].key).toBe(H.sent[0].key);
    // A new opening gets a new key.
    void (await open()).onConfirm();
    expect(H.sent[2].key).not.toBe(H.sent[0].key);
  });

  test("read-only: terminal, other login, no set/fresh, or older version on screen -> no Approve", () => {
    expect(approveBtn(render(view({ status: "done" })))).toBeUndefined();
    expect(approveBtn(render(view({ writable: false })))).toBeUndefined();
    expect(approveBtn(render(view(), "at_old"))).toBeUndefined();
    expect(approveBtn(render(view(), "at_req1"))).toBeDefined();
    H.hooks = true;
    H.slot = 0;
    const bare = DocHead({ view: view(), doc: "requirements", mobile: false }) as VNode;
    H.hooks = false;
    expect(approveBtn(bare)).toBeUndefined();
  });

  test("changed after approval and resubmitted: Approve and Request changes show (R10.4)", () => {
    const prev = { by: "human", via: "ui", quote: null, at: 1, hash: HASH } as const;
    const n = render(
      view({
        history: [
          {
            id: { item: ID, key: "k1", group: 0 },
            at: 2,
            actor: "human",
            channel: "ui",
            op: { "doc-reset": { doc: "requirements", previous: prev } },
          },
        ],
      }),
    );
    expect(text(n)).toContain("Changed after approval");
    expect(approveBtn(n)).toBeDefined();
    expect(text(n)).toContain("Request changes");
  });

  test("offline: Approve disabled with the reconnect hint", () => {
    H.writable = false;
    const b = approveBtn(render());
    expect(b?.props.disabled).toBe(true);
    expect(b?.props.title).toBe("Reconnect to send.");
  });
});
