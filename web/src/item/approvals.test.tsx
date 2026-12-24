import { toChildArray, type VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { attachment, item } from "../../e2e/fake/fixtures";
import type { Applied, ItemView } from "../api";
import { Button } from "../ui/Button";
import { Menu } from "../ui/Menu";
import { Radio } from "../ui/Radio";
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

const { Details, approveText, mergeText } = await import("./Details");
const { AutoApprove, AutoMerge, changed, mergeRows, save, useDefaultLabel, FAILED } = await import(
  "./approvals"
);
const { approveOptions, mergeOptions } = await import("../form/text");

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
/** The Approvals panel only: Details values are buttons too. */
const approvalsOf = (s: string) => s.slice(s.indexOf("Approvals</h2>"));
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
function findAll(n: unknown, type: unknown, out: VNode[] = []): VNode[] {
  if (!n || typeof n !== "object") return out;
  const node = n as VNode<{ children?: unknown }>;
  if (node.type === type) out.push(node);
  for (const c of toChildArray(node.props?.children as never)) findAll(c, type, out);
  return out;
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
  test("Spec, writable: Auto Approve and Auto Merge menu buttons", () => {
    const s = approvalsOf(html(<Details view={v()} system={null} />));
    expect(s.match(/aria-haspopup="menu"/g)?.length).toBe(2);
    expect(s).toContain(">Requirements, Design</span></button>");
    expect(s).toContain(">Off</span></button>");
  });
  test("Spec set to Use default: one-line button names what the default resolves to, title has it in full", () => {
    const view = v({ autoMerge: true, autoMergeSetting: { own: null, default: true } });
    expect(html(<Details view={view} system={null} />)).toMatch(
      /title="Use default \(currently On\)"[^>]*><span class="px-kv__btn">Default \(On\)<\/span><\/button>/,
    );
  });
  test("Spec, empty set: None", () => {
    expect(html(<Details view={v({ autoApprove: [] })} system={null} />)).toContain(
      ">None</span></button>",
    );
  });
  test("Task: one QA row, no Undeclared option, no repeated QA heading (R4.6)", () => {
    const qa = (h: string) =>
      h.match(/<dt class="px-kv__key">QA<\/dt><dd[^>]*>(.*?)<\/dd>/)?.[1] ?? "";
    const un = qa(html(<Details view={v({ type: "task" })} system={null} />));
    expect(un).toContain("Not declared yet (required before start)");
    expect(un).toMatch(/value="yes"\/>Needs QA.*value="no"\/>No QA/);
    expect(un).not.toContain("Undeclared");
    expect(un).toContain('<legend class="px-sr-only">QA</legend>');
    const yes = qa(html(<Details view={v({ type: "task", needsQa: true })} system={null} />));
    expect(yes).toMatch(/value="yes" checked/);
    expect(yes).not.toContain("Undeclared");
    expect(yes).not.toContain("Not declared yet");
    // Read-only viewers (a lock, a sealed or another login's item) see plain text.
    const locked = v({ type: "task", needsQa: false, locks: ["needs-qa"] });
    expect(qa(html(<Details view={locked} system={null} />))).toBe(
      'No QA<span class="px-sr-only"> Locked in Specifying.</span>',
    );
    const other = v({ type: "task", writable: false });
    expect(qa(html(<Details view={other} system={null} />))).toBe(
      "Not declared yet (required before start)",
    );
    expect(html(<Details view={v()} system={null} />)).not.toContain("Needs QA");
  });
  test("Skips: a Task's No QA shows only in its QA row; a Spec still lists QA (R4.6)", () => {
    const skips = (o: Partial<ItemView>) =>
      html(<Details view={v(o)} system={null} />).match(
        /<dt class="px-kv__key">Skips<\/dt><dd[^>]*>(.*?)<\/dd>/,
      )?.[1];
    expect(skips({ type: "task", needsQa: false, skips: ["qa"] })).toContain('label="Skips: None"');
    expect(skips({ type: "task", needsQa: false, skips: ["code-review", "qa"] })).toContain(
      'label="Skips: Code Review"',
    );
    expect(skips({ type: "spec", skips: ["qa"] })).toContain('label="Skips: QA"');
  });
  const spike = (o: Partial<ItemView> = {}) =>
    v({ type: "spike", status: "in-progress", autoMerge: false, ...o });
  const at = attachment({ name: "spike.md" });
  test("Spike: report and acceptance rows, no Approvals, Accept only with an unaccepted report (DQ2)", () => {
    const none = html(
      <Details view={spike({ spike: { report: null, accepted: null } })} system={null} />,
    );
    expect(none).toContain(">None yet<");
    expect(none).toContain(">Not yet<");
    expect(none).not.toContain("Approvals");
    expect(none).not.toContain("Accept report");
    const s = spike({ attachments: [at], spike: { report: at.id, accepted: null } });
    const open = html(<Details view={s} system={null} />);
    expect(open).toContain(`/items/${ID}/attachments/${at.id}`);
    expect(open).toContain("Accept report");
    expect(open).toContain("No follow-up (optional)");
    const done = { by: "human", at: 0, noFollowUp: "covered by #9" } as const;
    const acc = html(
      <Details view={{ ...s, spike: { report: at.id, accepted: done } }} system={null} />,
    );
    expect(acc).toContain("by you");
    expect(acc).toContain("No follow-up: covered by #9");
    expect(acc).not.toContain("Accept report");
    expect(html(<Details view={{ ...s, writable: false }} system={null} />)).not.toContain(
      "Accept report",
    );
    // AcceptSpike is refused outside In Progress.
    expect(html(<Details view={{ ...s, status: "planned" }} system={null} />)).not.toContain(
      "Accept report",
    );
  });
  test("Spike: a report that is not on the item shows its id, copyable beside the link", () => {
    const row = (attachments: ItemView["attachments"]) =>
      html(
        <Details
          view={spike({ attachments, spike: { report: at.id, accepted: null } })}
          system={null}
        />,
      );
    expect(row([])).toMatch(new RegExp(`>${at.id}</a><button[^>]*aria-label="Copy ${at.id}"`));
    expect(row([at])).not.toContain(`aria-label="Copy ${at.id}"`);
  });
  test("mobile opens a dialog", () => {
    expect(html(<Details view={v()} system={null} mobile />)).toContain('aria-haspopup="dialog"');
  });
  test("Task, writable: Auto Merge and Auto Approve controls (R9.8, R3.6)", () => {
    const s = html(<Details view={v({ type: "task" })} system={null} />);
    expect(s).toContain("Approvals");
    expect(s).toContain("Auto Approve");
    expect(approvalsOf(s).match(/aria-haspopup="menu"/g)?.length).toBe(2);
    expect(s).toContain(">Off</span></button>");
  });
  for (const [name, o] of [
    ["Done", { status: "done" }],
    ["Abandoned", { status: "abandoned" }],
    ["another login", { writable: false }],
  ] as const)
    test(`${name}: plain rows`, () => {
      const s = html(<Details view={v({ ...o, autoMerge: true })} system={null} />);
      expect(s).not.toContain("<button");
      expect(s).toContain("Requirements, Design");
      expect(s).toContain(">On<");
    });
  test("read-only Use default: plain text with the resolved default (R5.2)", () => {
    const view = v({ writable: false, autoMergeSetting: { own: null, default: false } });
    const s = html(<Details view={view} system={null} />);
    expect(s).not.toContain("<button");
    expect(s).toContain(">Use default (currently Off)<");
  });
  test("every Approvals row is a dt/dd pair, the Auto Merge button too", () => {
    for (const view of [v(), v({ type: "task" }), v({ status: "done" })]) {
      const s = html(<Details view={view} system={null} />);
      const dl = s.slice(s.lastIndexOf("<dl"), s.lastIndexOf("</dl>"));
      const n = view.type === "spike" ? 1 : 2;
      expect(dl.match(/<div[^>]*><dt[^>]*>[^<]+<\/dt><dd/g)?.length).toBe(n);
      expect(dl.match(/<dt/g)?.length).toBe(n);
      expect(dl).toMatch(/<dt[^>]*>Auto Merge<\/dt>/);
    }
  });
  test("shell offline: disabled with Reconnect hint", () => {
    H.writable = false;
    const s = html(<Details view={v()} system={null} />);
    expect(approvalsOf(s).match(/disabled/g)?.length).toBe(2);
    expect(s).toContain('title="Reconnect to send."');
  });
});

describe("mergeText", () => {
  const s = (own: boolean | null, d: boolean) => v({ autoMergeSetting: { own, default: d } });
  test("own On and Off ignore the default", () => {
    expect(mergeText(s(true, false))).toBe("On");
    expect(mergeText(s(false, true))).toBe("Off");
  });
  test("Use default names the resolved default", () => {
    expect(mergeText(s(null, true))).toBe("Use default (currently On)");
    expect(mergeText(s(null, false))).toBe("Use default (currently Off)");
  });
  test("older daemon without autoMergeSetting: resolved autoMerge", () => {
    expect(mergeText(v({ autoMerge: true }))).toBe("On");
    expect(mergeText(v({ autoMerge: false }))).toBe("Off");
  });
});

test("item menu rows and form options cannot drift: default On, Off, older daemon (F8)", () => {
  for (const d of [true, false, undefined])
    expect(
      mergeRows(v(d === undefined ? {} : { autoMergeSetting: { own: null, default: d } })),
    ).toEqual(mergeOptions(d));
});

describe("Auto Merge menu", () => {
  const view = v({ autoMergeSetting: { own: false, default: true } });
  const menu = (onClose: (on?: boolean | null) => void) =>
    AutoMerge({
      view,
      mobile: false,
      opener: { current: null },
      closer: { current: null },
      onClose,
    }) as VNode<{
      onClose(): void;
      groups: { items: { label: string; checked: boolean; onSelect(): void }[] }[];
    }>;
  test("three radio rows, own value checked", () => {
    const s = html(
      <AutoMerge
        view={view}
        mobile={false}
        opener={{ current: null }}
        closer={{ current: null }}
        onClose={() => {}}
      />,
    );
    expect(s.match(/role="menuitemradio"/g)?.length).toBe(3);
    expect(s).toContain("Use default (currently On)");
    const m = menu(() => {});
    expect(m.props.groups[0].items.map((i) => i.checked)).toEqual([false, true, false]);
  });
  test("older daemon without autoMergeSetting: On and Off only, no Use default (F7)", () => {
    const m = AutoMerge({
      view: v({ autoMerge: true }),
      mobile: false,
      opener: { current: null },
      closer: { current: null },
      onClose: () => {},
    }) as VNode<{ groups: { items: { label: string; checked: boolean }[] }[] }>;
    expect(m.props.groups[0].items).toEqual([
      expect.objectContaining({ label: "On", checked: true }),
      expect.objectContaining({ label: "Off", checked: false }),
    ]);
  });
  for (const [row, on] of [
    [0, true],
    [2, null],
  ] as const)
    test(`row ${row} closes with ${on}`, () => {
      const got: unknown[] = [];
      const m = menu((x) => got.push(x));
      m.props.groups[0].items[row].onSelect();
      m.props.onClose();
      expect(got).toEqual([on]);
    });
  test("choosing the current value or Escape sends nothing", () => {
    const got: unknown[] = [];
    menu((x) => got.push(x)).props.onClose();
    const m = menu((x) => got.push(x));
    m.props.groups[0].items[1].onSelect();
    m.props.onClose();
    expect(got).toEqual([undefined, undefined]);
  });
});

describe("approveText", () => {
  const s = (own: ItemView["autoApprove"] | null, d: boolean) =>
    v({ autoApproveSetting: { own, default: d } });
  test("own docs in DocKind order, or None", () => {
    expect(approveText(s(["tasks", "requirements"], false))).toBe("Requirements, Tasks");
    expect(approveText(s([], true))).toBe("None");
  });
  test("Use default names what the default gives", () => {
    expect(approveText(s(null, true))).toBe("Use default (currently On)");
    expect(approveText(s(null, false))).toBe("Use default (currently Off)");
  });
  test("older daemon without autoApproveSetting: the resolved list", () => {
    expect(approveText(v())).toBe("Requirements, Design");
    expect(approveText(v({ autoApprove: [] }))).toBe("None");
  });
  test("read-only Use default: plain text, no button (R6.2)", () => {
    const view = v({ writable: false, autoApproveSetting: { own: null, default: true } });
    const h = html(<Details view={view} system={null} />);
    expect(h).not.toContain("<button");
    expect(h).toContain(">Use default (currently On)<");
  });
  test("item menu row and form option cannot drift", () => {
    for (const d of [true, false]) expect(useDefaultLabel(d)).toBe(approveOptions(d)[0].label);
  });
});

describe("Auto Approve tri-state menu (D15)", () => {
  type Item = { label: string; checked: boolean; keepOpen?: boolean; onSelect(): void };
  const unset = v({
    autoApprove: ["requirements", "design", "tasks"],
    autoApproveSetting: { own: null, default: true },
  });
  const menu = (view: ItemView, onClose: (c: unknown) => void = () => {}) =>
    AutoApprove({
      view,
      mobile: false,
      opener: { current: null },
      closer: { current: null },
      onClose,
    }) as VNode<{ onClose(): void; groups: { items: Item[] }[] }>;
  test("one radio row, then four checkbox rows", () => {
    const s = html(
      <AutoApprove
        view={unset}
        mobile={false}
        opener={{ current: null }}
        closer={{ current: null }}
        onClose={() => {}}
      />,
    );
    expect(s.match(/role="menuitemradio"/g)?.length).toBe(1);
    expect(s.match(/role="menuitemcheckbox"/g)?.length).toBe(4);
    expect(s).toContain("Test cases");
    expect(s.indexOf("menuitemradio")).toBeLessThan(s.indexOf("menuitemcheckbox"));
    expect(s).toContain("Use default (currently On)");
  });
  test("unset: Use default checked, doc rows show what the default gives", () => {
    const m = menu(unset);
    expect(m.props.groups[0].items.map((i) => i.checked)).toEqual([true]);
    expect(m.props.groups[1].items.map((i) => i.checked)).toEqual([true, true, false, true]);
  });
  test("picking a doc while unset starts from the resolved set", () => {
    const got: unknown[] = [];
    const m = menu(unset, (c) => got.push(c));
    m.props.groups[1].items[1].onSelect();
    m.props.onClose();
    expect(got).toEqual([{ set: ["requirements", "tasks"] }]);
  });
  test("choosing Use default on an own set sends null", () => {
    const got: unknown[] = [];
    const m = menu(v({ autoApproveSetting: { own: ["design"], default: false } }), (c) =>
      got.push(c),
    );
    m.props.groups[0].items[0].onSelect();
    m.props.onClose();
    expect(got).toEqual([{ set: null }]);
  });
  test("closing unchanged sends nothing", () => {
    const got: unknown[] = [];
    menu(unset, (c) => got.push(c)).props.onClose();
    expect(got).toEqual([null]);
  });
  test("older daemon without autoApproveSetting: no Use default row (R6.5)", () => {
    const m = menu(v());
    expect(m.props.groups).toHaveLength(1);
    expect(m.props.groups[0].items.every((i) => i.keepOpen)).toBe(true);
  });
  test("sheet offers Use default and Choose documents", () => {
    const s = html(
      <AutoApprove
        view={unset}
        mobile
        opener={{ current: null }}
        closer={{ current: null }}
        onClose={() => {}}
      />,
    );
    expect(s).toMatch(/value="default" checked\/>Use default \(currently On\)</);
    expect(s).toContain(">Choose documents<");
  });
});

describe("Auto Approve set", () => {
  test("sent in DocKind order", () => {
    expect(changed(v(), new Set(["tasks", "requirements"]))).toEqual({
      set: ["requirements", "tasks"],
    });
  });
  test("null and [] are distinct values", () => {
    const s = (own: ItemView["autoApprove"] | null) =>
      v({ autoApproveSetting: { own, default: true } });
    expect(changed(s(null), null)).toBeNull();
    expect(changed(s(null), [])).toEqual({ set: [] });
    expect(changed(s([]), null)).toEqual({ set: null });
    expect(changed(s([]), [])).toBeNull();
  });
  test("unchanged set sends nothing", () => {
    expect(changed(v(), new Set(["requirements", "design"]))).toBeNull();
  });
  test("Task menu: one Test cases row (R3.6)", () => {
    const s = html(
      <AutoApprove
        view={v({ type: "task", autoApprove: ["test-cases"] })}
        mobile={false}
        opener={{ current: null }}
        closer={{ current: null }}
        onClose={() => {}}
      />,
    );
    expect(s.match(/role="menuitemcheckbox"/g)?.length).toBe(1);
    expect(s).toContain("Test cases");
    expect(s).not.toContain("Requirements");
  });
  test("menu: four keepOpen checkbox rows", () => {
    const s = html(
      <AutoApprove
        view={v()}
        mobile={false}
        opener={{ current: null }}
        closer={{ current: null }}
        onClose={() => {}}
      />,
    );
    expect(s.match(/role="menuitemcheckbox"/g)?.length).toBe(4);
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
  const merge = async (on: boolean | null, set = vi.fn(), fresh = vi.fn(async () => null)) => {
    H.next = [await import("./approvals"), "merge"];
    const p = panel(v(), set, fresh);
    const a = find(p, AutoMerge) as unknown as VNode<Parameters<typeof AutoMerge>[0]>;
    a.props.onClose(on);
  };
  for (const on of [true, false, null])
    test(`Auto Merge menu sends set-auto-merge on: ${on}, then the daemon's view`, async () => {
      const daemon = v({ autoMerge: true });
      H.reply = ok(daemon);
      const set = vi.fn();
      await merge(on, set);
      await vi.waitFor(() => expect(H.sent).toHaveLength(1));
      expect(H.sent[0].body).toEqual({ kind: "set-auto-merge", on });
      await vi.waitFor(() => expect(set).toHaveBeenCalledWith(daemon, []));
      expect(H.busy.merge).toBe(false);
    });
  test("Auto Merge: a 200 with itemView null re-reads the item with fresh()", async () => {
    H.reply = ok(null);
    const set = vi.fn();
    const fresh = vi.fn(async () => null);
    await merge(true, set, fresh);
    await vi.waitFor(() => expect(fresh).toHaveBeenCalledTimes(1));
    expect(set).not.toHaveBeenCalled();
  });
  test("Auto Merge: closing with nothing chosen sends nothing", async () => {
    await merge(undefined as never);
    await new Promise((r) => setTimeout(r, 10));
    expect(H.sent).toHaveLength(0);
  });
  test("while busy the view's value stays and the trigger is aria-busy", () => {
    H.busy = { approve: true, merge: true };
    const s = html(<Details view={v()} system={null} />);
    expect(s.match(/aria-busy="true"/g)?.length).toBe(2);
    expect(s).toContain(">Off</span></button>");
    expect(s).toContain(">Requirements, Design</span></button>");
    // Focusable while busy so overlay focus restore lands on the trigger (R14.4).
    expect(s).not.toMatch(/ disabled/);
    expect(s.match(/aria-disabled="true"/g)?.length).toBe(2);
  });
  test("while busy activation is ignored", async () => {
    H.busy = { approve: true, merge: true };
    for (const b of findAll(panel(v()), Button))
      (b as unknown as VNode<{ onClick(): void }>).props.onClick();
    await new Promise((r) => setTimeout(r, 10));
    expect(H.sent).toHaveLength(0);
  });
  test("closing the menu via its trigger sends the changed set", async () => {
    H.reply = ok(v());
    H.next = [await import("./approvals"), "approve"];
    const p = panel(v());
    const a = find(p, AutoApprove) as unknown as VNode<Parameters<typeof AutoApprove>[0]>;
    const menu = AutoApprove(a.props) as VNode<{ groups: { items: { onSelect(): void }[] }[] }>;
    expect(menu.type).toBe(Menu);
    menu.props.groups[0].items[3].onSelect();
    (find(p, Button) as unknown as VNode<{ onClick(): void }>).props.onClick();
    await vi.waitFor(() => expect(H.sent).toHaveLength(1));
    expect(H.sent[0].body).toEqual({
      kind: "set-auto-approve",
      set: ["requirements", "design", "tasks"],
    });
  });
  test("Use default sends set-auto-approve set: null", async () => {
    H.reply = ok(v());
    H.next = [await import("./approvals"), "approve"];
    const view = v({ autoApproveSetting: { own: ["design"], default: true } });
    const a = find(panel(view), AutoApprove) as unknown as VNode<Parameters<typeof AutoApprove>[0]>;
    a.props.onClose({ set: null });
    await vi.waitFor(() => expect(H.sent).toHaveLength(1));
    expect(H.sent[0].body).toEqual({ kind: "set-auto-approve", set: null });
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

/** First element under `n` whose component function is named `name`. */
function byName(n: unknown, name: string): VNode<Record<string, unknown>> | null {
  if (!n || typeof n !== "object") return null;
  const node = n as VNode<{ children?: unknown }>;
  if (typeof node.type === "function" && node.type.name === name)
    return node as VNode<Record<string, unknown>>;
  for (const c of toChildArray(node.props?.children as never)) {
    const hit = byName(c, name);
    if (hit) return hit;
  }
  return null;
}
/** Renders the element `name` found in the Details panel one level down. */
function expand(view: ItemView, name: string) {
  const top = Details({ view, system: null });
  const rows = byName(top, "Rows");
  const el =
    byName(top, name) ?? (rows && byName((rows.type as (p: unknown) => VNode)(rows.props), name));
  if (!el) throw new Error(`${name} not rendered`);
  return (el.type as (p: unknown) => VNode)(el.props);
}

describe("Task QA and Spike acceptance (P119 R4.6, DQ2)", () => {
  const qaRadio = (view: ItemView) => {
    const top = Details({ view, system: null, set: () => {}, fresh: async () => view });
    const rows = byName(top, "Rows");
    const qa = rows && byName((rows.type as (p: unknown) => VNode)(rows.props), "Qa");
    if (!qa) throw new Error("Qa not rendered");
    return find((qa.type as (p: unknown) => VNode)(qa.props), Radio) as unknown as VNode<{
      onChange(k: string): void;
    }>;
  };
  test("Task QA radio: No QA sends declare-qa needs false through the Details save", async () => {
    const view = v({ type: "task", status: "planned", needsQa: true });
    H.reply = ok({ ...view, needsQa: false });
    qaRadio(view).props.onChange("no");
    await vi.waitFor(() => expect(H.sent).toHaveLength(1));
    expect(H.sent[0].body).toEqual({ kind: "declare-qa", needs: false });
  });
  test("Task QA refusal: no toast; its text shows in the Radio helper, marked invalid (R5.1)", async () => {
    const view = v({ type: "task", status: "planned", needsQa: true });
    H.reply = {
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "item-terminal" }, message: "x" },
      },
    };
    qaRadio(view).props.onChange("no");
    await vi.waitFor(() => expect(H.sent).toHaveLength(1));
    expect(toastStore.get()).toBeNull();
    // Rows' state in call order: mod, open, busy, msgs.
    H.next = [
      null,
      null,
      new Set(),
      { needsQa: { tone: "error", text: "This item is read-only." } },
    ];
    const h = html(<Details view={view} system={null} />);
    expect(h).toMatch(/role="radiogroup" aria-invalid="true"/);
    expect(h).toContain('id="id-help"');
    expect(h).toContain("This item is read-only.");
    expect(h).toContain('role="alert"');
  });
  test("Spike Accept button sends accept-spike with the no-follow-up reason", async () => {
    H.reply = ok(null);
    const view = v({
      type: "spike",
      status: "in-progress",
      skips: ["code-review", "qa", "pr"],
      spike: { report: "at_0123456789", accepted: null },
    });
    H.next = [" nothing to build "];
    const div = expand(view, "Accept");
    (find(div, Button) as unknown as VNode<{ onClick(): void }>).props.onClick();
    await vi.waitFor(() => expect(H.sent).toHaveLength(1));
    expect(H.sent[0].body).toEqual({ kind: "accept-spike", noFollowUp: "nothing to build" });
  });
});
