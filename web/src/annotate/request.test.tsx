import type { VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { ItemView, NoteView } from "../api";

const H = vi.hoisted(() => ({
  hooks: false,
  slots: new Map<number, unknown>(),
  slot: 0,
  writable: true,
  log: [] as string[],
  sent: [] as { body: unknown; key: string }[],
  pending: [] as ((r: unknown) => void)[],
  flushed: [] as (() => void)[],
  copies: [] as unknown[][],
}));

// RequestBar is called as a plain function, so its state lives in these slots between calls.
vi.mock("preact/hooks", async (orig) => {
  const real = await orig<typeof import("preact/hooks")>();
  return {
    ...real,
    useState: (init: unknown) => {
      if (!H.hooks) return real.useState(init);
      const k = H.slot++;
      if (!H.slots.has(k)) {
        const s: unknown[] = [init];
        s[1] = (x: unknown) => {
          s[0] = x;
        };
        H.slots.set(k, s);
      }
      const c = H.slots.get(k) as unknown[];
      return [c[0], c[1]];
    },
  };
});
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: H.writable }),
}));
vi.mock("./deletes", () => ({
  flush: (item: string) => {
    H.log.push(`flush ${item}`);
    return new Promise<void>((r) => H.flushed.push(r));
  },
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: (_id: string, body: unknown, key: string) => {
    H.log.push("command");
    H.sent.push({ body, key });
    return new Promise((r) => H.pending.push(r));
  },
}));

vi.mock("../ui/copy", () => ({
  copyWithTip: async (...a: unknown[]) => {
    H.copies.push(a);
  },
}));

const { RequestControls, RequestStatus, useRequest, drafts } = await import("./RequestBar");

function RequestBar(p: {
  view: ItemView;
  at: string;
  file: string;
  drafts: number;
  mobile: boolean;
  set: (v: ItemView, e?: unknown) => void;
  fresh: () => Promise<ItemView | null>;
}) {
  const req = useRequest(p.view, p.at, p.set, p.fresh);
  return (
    <>
      {RequestStatus({ req, id: p.view.id, file: p.file, mobile: p.mobile })}
      {RequestControls({ req, drafts: p.drafts, shown: true, onShown: () => {}, mobile: p.mobile })}
    </>
  );
}

const ID = "it_0123456789";
const AT = "at_design";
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
const text = (n: VNode) =>
  renderToString(n)
    .replace(/<[^>]*>/g, " ")
    .replace(/\s+/g, " ");
const tick = () => new Promise((r) => setTimeout(r, 0));

let set = vi.fn();
let fresh = vi.fn(async () => null);
const render = (n = 2) => {
  H.hooks = true;
  H.slot = 0;
  try {
    const v = { ...item(ID), writable: true } as ItemView;
    return RequestBar({ view: v, at: AT, file: "design.md", drafts: n, mobile: false, set, fresh });
  } finally {
    H.hooks = false;
  }
};
const btn = (label: string) => {
  const b = find(render(), (x) => String(x.props?.children).startsWith(label));
  if (!b) throw new Error(`no ${label}`);
  return b.props as { onClick(): Promise<void>; disabled?: boolean } & P;
};
const ok = (itemView: ItemView | null) => ({
  ok: true,
  status: 200,
  value: { item: ID, replayed: false, events: [], itemView },
});

beforeEach(() => {
  H.slots = new Map();
  H.writable = true;
  H.log = [];
  H.sent = [];
  H.pending = [];
  H.flushed = [];
  set = vi.fn();
  fresh = vi.fn(async () => null);
});

describe("Request changes", () => {
  test("hidden notes are not counted", () => {
    const n = (id: string, state: NoteView["state"]) => ({ id, state }) as NoteView;
    expect(drafts([n("a", "draft"), n("b", "draft"), n("c", "sent")], ["a"])).toBe(1);
    expect(text(render(1))).toContain("Request changes (1)");
    expect(text(render(3))).toContain("Request changes (3)");
    expect(renderToString(render(0))).toBe("");
  });

  test("pending deletes are flushed and awaited before the request", async () => {
    const done = btn("Request changes").onClick();
    expect(H.log).toEqual([`flush ${ID}`]);
    expect(btn("Sending…").disabled).toBe(true);
    expect(renderToString(render())).toContain('aria-busy="true"');
    H.flushed[0]();
    await tick();
    expect(H.log).toEqual([`flush ${ID}`, "command"]);
    expect(H.sent[0].body).toEqual({ kind: "request-changes", target: AT });
    H.pending[0](ok(null));
    await done;
  });

  test("200: set(itemView), Sent copy with the CLI line and Copy", async () => {
    const done = btn("Request changes").onClick();
    H.flushed[0]();
    await tick();
    const after = { ...item(ID), writable: true } as ItemView;
    H.pending[0](ok(after));
    await done;
    expect(set).toHaveBeenCalledWith(after, []);
    const t = text(render(0));
    expect(t).toContain(`Changes requested. Agents watching ${ID} were notified.`);
    expect(t).toContain(`pernix item notes ${ID} design.md`);
    // copyWithTip shows Copied or Copy failed (plain HTTP has no clipboard) (#140 review F2).
    const anchor = {};
    H.copies = [];
    (btn("Copy").onClick as (e: unknown) => void)({ currentTarget: anchor });
    expect(H.copies).toEqual([[anchor, `pernix item notes ${ID} design.md`]]);
  });

  test("refusal: Error banner with rule text, nothing applied", async () => {
    const done = btn("Request changes").onClick();
    H.flushed[0]();
    await tick();
    H.pending[0]({
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "no-notes" }, message: "x" },
      },
    });
    await done;
    expect(set).not.toHaveBeenCalled();
    const h = renderToString(render());
    expect(h).toContain('role="alert"');
    expect(h).toContain("There are no notes to send.");
    expect(h).toContain("Request changes");
  });

  test("network: Couldn't send + Retry with the same key", async () => {
    const done = btn("Request changes").onClick();
    H.flushed[0]();
    await tick();
    H.pending[0]({ ok: false, fail: { type: "network" } });
    await done;
    expect(text(render())).toContain("Couldn't send. Try again.");
    const again = btn("Retry").onClick();
    H.flushed[1]();
    await tick();
    expect(H.sent).toHaveLength(2);
    expect(H.sent[1].key).toBe(H.sent[0].key);
    H.pending[1](ok(null));
    await again;
    expect(fresh).toHaveBeenCalledTimes(1);
  });

  test("offline: disabled with Reconnect to send.", () => {
    H.writable = false;
    expect(btn("Request changes").disabled).toBe(true);
    expect(text(render())).toContain("Reconnect to send.");
  });
});
