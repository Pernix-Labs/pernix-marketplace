import { toChildArray, type VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { Applied, ItemView } from "../api";
import { Button } from "../ui/Button";
import { Menu } from "../ui/Menu";
import { Toggle } from "../ui/Toggle";
import { toastStore } from "../ui/toasts";

type Busy = { approve: boolean; merge: boolean };
const H = vi.hoisted(() => ({
  writable: true,
  busy: { approve: false, merge: false } as Busy,
  sent: [] as { body: unknown; key: string }[],
  reply: null as unknown,
  /** Values for the next plain `useState` calls, in call order. */
  next: [] as unknown[],
}));

vi.mock("preact/hooks", async (orig) => {
  const real = await orig<typeof import("preact/hooks")>();
  return {
    ...real,
    useState: (init: unknown) => {
      if (init && typeof init === "object" && "merge" in init)
        return [H.busy, (f: (b: Busy) => Busy) => (H.busy = f(H.busy))];
      if (H.next.length) return [H.next.shift(), () => {}];
      return [typeof init === "function" ? init() : init, () => {}];
    },
    useRef: (init: unknown) => ({ current: init }),
    useId: () => "id",
  };
});
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: H.writable }),
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: async (_id: string, body: unknown, key: string) => {
    H.sent.push({ body, key });
    return H.reply;
  },
}));

const { Details } = await import("./Details");
const { AutoApprove, changed, save, FAILED } = await import("./approvals");

const ID = "it_0123456789";
const v = (o: Partial<ItemView> = {}): ItemView => ({
  ...item(ID),
  type: "spec",
  writable: true,
  status: "specifying",
  autoApprove: ["design", "requirements"],
  autoMerge: false,
  ...o,
});
const html = (n: VNode) => renderToString(n);
const ok = (view: ItemView | null): unknown => ({
  ok: true,
  status: 200,
  value: { item: ID, replayed: false, events: [], itemView: view } satisfies Applied,
});

/** Expands the Approvals panel element and finds a child element of `type`. */
function find(n: unknown, type: unknown): VNode<Record<string, never>> | null {
  if (!n || typeof n !== "object") return null;
  const node = n as VNode<{ children?: unknown }>;
  if (node.type === type) return node as VNode<Record<string, never>>;
  for (const c of toChildArray(node.props?.children as never)) {
    const hit = find(c, type);
    if (hit) return hit;
  }
  return null;
}
const panel = (view: ItemView, set = () => {}, fresh = async () => null) => {
  const frag = Details({ view, system: null, set, fresh }) as VNode<{ children: VNode[] }>;
  const a = frag.props.children[1] as VNode<Record<string, unknown>>;
  return (a.type as (p: unknown) => VNode)(a.props);
};

beforeEach(() => {
  H.writable = true;
  H.busy = { approve: false, merge: false };
  H.sent = [];
  H.reply = null;
  H.next = [];
  toastStore.set(null);
});

describe("rows per type and state", () => {
  test("Spec, writable: Auto Approve button in DocKind order and Auto Merge switch", () => {
    const s = html(<Details view={v()} system={null} />);
    expect(s).toContain('aria-haspopup="menu"');
    expect(s).toContain(">Requirements, Design</button>");
    expect(s).toContain('role="switch"');
    expect(s).toContain('aria-checked="false"');
  });
  test("Spec, empty set: None", () => {
    expect(html(<Details view={v({ autoApprove: [] })} system={null} />)).toContain(
      ">None</button>",
    );
  });
  test("mobile opens a dialog", () => {
    expect(html(<Details view={v()} system={null} mobile />)).toContain('aria-haspopup="dialog"');
  });
  test("One-Off: Auto Merge only", () => {
    const s = html(<Details view={v({ type: "one-off" })} system={null} />);
    expect(s).toContain("Approvals");
    expect(s).not.toContain("Auto Approve");
    expect(s).toContain('role="switch"');
  });
  for (const [name, o] of [
    ["Done", { status: "done" }],
    ["Abandoned", { status: "abandoned" }],
    ["another login", { writable: false }],
  ] as const)
    test(`${name}: plain rows`, () => {
      const s = html(<Details view={v({ ...o, autoMerge: true })} system={null} />);
      expect(s).not.toContain("<button");
      expect(s).not.toContain('role="switch"');
      expect(s).toContain("Requirements, Design");
      expect(s).toContain(">On<");
    });
  test("every Approvals row is a dt/dd pair, the Auto Merge switch too", () => {
    for (const view of [v(), v({ type: "one-off" }), v({ status: "done" })]) {
      const s = html(<Details view={view} system={null} />);
      const dl = s.slice(s.lastIndexOf("<dl"), s.lastIndexOf("</dl>"));
      const n = view.type === "spec" ? 2 : 1;
      expect(dl.match(/<div[^>]*><dt[^>]*>[^<]+<\/dt><dd/g)?.length).toBe(n);
      expect(dl.match(/<dt/g)?.length).toBe(n);
      expect(dl).toMatch(/<dt[^>]*>Auto Merge<\/dt>/);
    }
  });
  test("shell offline: disabled with Reconnect hint", () => {
    H.writable = false;
    const s = html(<Details view={v()} system={null} />);
    expect(s.match(/disabled/g)?.length).toBe(2);
    expect(s).toContain('title="Reconnect to send."');
  });
});

describe("Auto Approve set", () => {
  test("sent in DocKind order", () => {
    expect(changed(v(), new Set(["tasks", "requirements"]))).toEqual(["requirements", "tasks"]);
  });
  test("unchanged set sends nothing", () => {
    expect(changed(v(), new Set(["requirements", "design"]))).toBeNull();
  });
  test("menu: three keepOpen checkbox rows", () => {
    const s = html(
      <AutoApprove
        view={v()}
        mobile={false}
        opener={{ current: null }}
        closer={{ current: null }}
        onClose={() => {}}
      />,
    );
    expect(s.match(/role="menuitemcheckbox"/g)?.length).toBe(3);
    expect(s.match(/aria-checked="true"/g)?.length).toBe(2);
  });
  test("sheet: Save with unchanged set closes with nothing to send", () => {
    const got: unknown[] = [];
    const n = AutoApprove({
      view: v(),
      mobile: true,
      opener: { current: null },
      closer: { current: null },
      onClose: (s) => got.push(s),
    }) as VNode<{ footer: VNode<{ onClick(): void; children: string }>[]; title: string }>;
    expect(n.props.title).toBe("Auto Approve");
    const saveBtn = n.props.footer.find((b) => b.props.children === "Save");
    saveBtn?.props.onClick();
    expect(got).toEqual([null]);
  });
});

describe("sends", () => {
  test("Toggle: busy, then the daemon's value from Applied.itemView", async () => {
    const daemon = v({ autoMerge: true });
    H.reply = ok(daemon);
    const set = vi.fn();
    const toggle = find(panel(v(), set), Toggle) as unknown as VNode<{
      onChange(c: boolean): void;
    }>;
    toggle.props.onChange(true);
    await vi.waitFor(() => expect(H.sent).toHaveLength(1));
    expect(H.sent[0].body).toEqual({ kind: "set-auto-merge", on: true });
    await vi.waitFor(() => expect(set).toHaveBeenCalledWith(daemon, []));
    expect(H.busy.merge).toBe(false);
  });
  test("Toggle: a 200 with itemView null re-reads the item with fresh()", async () => {
    H.reply = ok(null);
    const set = vi.fn();
    const fresh = vi.fn(async () => null);
    const toggle = find(panel(v(), set, fresh), Toggle) as unknown as VNode<{
      onChange(c: boolean): void;
    }>;
    toggle.props.onChange(true);
    await vi.waitFor(() => expect(fresh).toHaveBeenCalledTimes(1));
    expect(set).not.toHaveBeenCalled();
  });
  test("while busy the view's value stays and the trigger is aria-busy", () => {
    H.busy = { approve: true, merge: true };
    const s = html(<Details view={v()} system={null} />);
    expect(s.match(/aria-busy="true"/g)?.length).toBe(2);
    expect(s).toContain('aria-checked="false"');
    expect(s).toContain(">Requirements, Design</button>");
    // Focusable while busy so overlay focus restore lands on the trigger (R14.4).
    expect(s).not.toMatch(/ disabled/);
    expect(s).toContain('aria-disabled="true"');
    expect(s).toContain('aria-readonly="true"');
  });
  test("while busy activation is ignored", async () => {
    H.busy = { approve: true, merge: true };
    const p = panel(v());
    (find(p, Button) as unknown as VNode<{ onClick(): void }>).props.onClick();
    const t = find(p, Toggle) as unknown as VNode<Parameters<typeof Toggle>[0]>;
    (find(Toggle(t.props), "button") as unknown as VNode<{ onClick(): void }>).props.onClick();
    await new Promise((r) => setTimeout(r, 10));
    expect(H.sent).toHaveLength(0);
  });
  test("closing the menu via its trigger sends the changed set", async () => {
    H.reply = ok(v());
    H.next = [await import("./approvals"), true];
    const p = panel(v());
    const a = find(p, AutoApprove) as unknown as VNode<Parameters<typeof AutoApprove>[0]>;
    const menu = AutoApprove(a.props) as VNode<{ groups: { items: { onSelect(): void }[] }[] }>;
    expect(menu.type).toBe(Menu);
    menu.props.groups[0].items[2].onSelect();
    (find(p, Button) as unknown as VNode<{ onClick(): void }>).props.onClick();
    await vi.waitFor(() => expect(H.sent).toHaveLength(1));
    expect(H.sent[0].body).toEqual({
      kind: "set-auto-approve",
      set: ["requirements", "design", "tasks"],
    });
  });
  test("refusal: rule text toast, nothing applied", async () => {
    H.reply = {
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "item-terminal" }, message: "x" },
      },
    };
    expect(await save(ID, { kind: "set-auto-approve", set: ["tasks"] })).toBeNull();
    expect(toastStore.get()).toEqual({ tone: "error", text: "This item is read-only." });
  });
  test("network failure: generic toast, retry of the same change reuses the key", async () => {
    H.reply = { ok: false, fail: { type: "network" } };
    const c = { kind: "set-auto-merge", on: true } as const;
    await save(ID, c);
    expect(toastStore.get()).toEqual({ tone: "error", text: FAILED });
    H.reply = ok(null);
    await save(ID, c);
    await save(ID, c);
    expect(H.sent[1].key).toBe(H.sent[0].key);
    expect(H.sent[2].key).not.toBe(H.sent[0].key);
  });
});
