import type { VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import {
  assignment,
  item,
  merging,
  movesFor,
  restoreRefusal,
  tamperedItem,
} from "../../e2e/fake/fixtures";
import type { Flag, FlagReason, ItemView } from "../api";

const H = vi.hoisted(() => ({
  hooks: false,
  slots: new Map<number, unknown>(),
  slot: 0,
  sent: [] as unknown[],
  keys: [] as unknown[],
  pending: [] as ((r: unknown) => void)[],
  writable: true,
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
    useContext: pick(real.useContext, (() => false) as typeof real.useContext),
  };
});
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: H.writable, system: null }),
  useBoard: () => null,
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: (_id: string, body: unknown, key?: string) => {
    H.sent.push(body);
    H.keys.push(key);
    return new Promise((r) => H.pending.push(r));
  },
}));
vi.mock("../client/seal", () => ({
  restoreSeal: (id: string) => {
    H.sent.push({ restore: id });
    return new Promise((r) => H.pending.push(r));
  },
}));

const { actionsFor, doingsOf, Header, humanActions, startAction } = await import("./Header");
const { announcement } = await import("../move/flow");
const { toastStore } = await import("../ui/toasts");
const confirm = await import("./confirm");
const { Notice } = await import("./Notice");

const ID = "it_0123456789";
const flag = (reason: Flag["reason"]): Flag => ({ kind: "waiting-human", reason, raisedAt: 0 });
const v = (o: Partial<ItemView> = {}): ItemView => ({ ...item(ID), ...o });
const askingThread = (o: { at?: number } = {}) =>
  ({
    id: "th_0123456789",
    title: "Which one?",
    state: "open",
    at: 0,
    posts: [
      { author: { agent: { handle: "term_1" } }, at: 0, needsReply: true, bodyHtml: "", ...o },
    ],
  }) as unknown as ItemView["threads"][number];
const waitingDesign = ["approved", "pending-review", "draft", "draft"].map((gate) => ({
  gate,
  current: null,
  submittedAt: 0,
  approval: null,
  changesOn: null,
})) as ItemView["docs"];
const held = { ...item(ID).review, rejections: 3, heldSince: 0 };
const dag = {
  from: null,
  at: null,
  approved: 0,
  total: 1,
  lost: [],
  coords: [
    {
      coord: "2",
      title: "T",
      state: "escalated",
      round: 3,
      verdict: null,
      rework: 3,
      task: "task_2",
      reworkTask: null,
      removed: false,
      escalatedAt: 5,
    },
  ],
} satisfies ItemView["dag"];
const all = v({
  status: "code-review",
  review: held,
  pr: { number: 41 } as ItemView["pr"],
  docs: waitingDesign,
  flags: [
    flag({ "doc-approval": "design" }),
    flag("merge-permission"),
    flag({ "round-cap": "code-review" }),
  ],
});
const props = (view: ItemView, set = vi.fn(), fresh = async () => null) => ({
  view,
  mobile: false,
  canMove: false,
  system: null,
  now: 0,
  set,
  fresh,
});
const html = (view: ItemView) => renderToString(<Header {...props(view)} />);

const menuOf = (view: ItemView, canMove = false) => {
  const { steps, item, rare } = doingsOf(view, canMove, H.writable, null).menu;
  return [...steps, ...item, ...rare];
};
const inMenu = (view: ItemView, canMove = false) => menuOf(view, canMove).map((d) => d.label);
const entry = (view: ItemView, label: string, canMove = false) =>
  menuOf(view, canMove).find((d) => d.label === label);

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
type Item = { label: string; disabled?: boolean; helper?: string; onSelect(): void };
function pick(render: () => VNode, label: string) {
  const dots = find(render(), (n) => n.props?.["aria-label"] === "More");
  if (!dots) throw new Error("no menu button");
  const ref = (dots.props.ref ?? dots.ref) as { current: unknown };
  ref.current = {};
  if (!dots.props["aria-expanded"]) (dots.props.onClick as () => void)();
  const menu = find(render(), (n) => n.props?.label === "More" && Array.isArray(n.props.groups));
  const groups = (menu?.props.groups ?? []) as { items: Item[] }[];
  const found = groups.flatMap((g) => g.items).find((i) => i.label === label);
  if (!menu || !found) throw new Error(`no ${label}`);
  found.onSelect();
  (menu.props.onClose as () => void)();
}
const click = { currentTarget: {} };
const tick = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  H.hooks = false;
  H.slots = new Map();
  H.sent = [];
  H.keys = [];
  H.pending = [];
  H.writable = true;
  announcement.set("");
  toastStore.set(null);
});

describe("flags -> header actions", () => {
  test("Review <doc> link, Approve merge, Override", () => {
    expect(humanActions(all)).toEqual({
      review: ["design"],
      merge: true,
      cap: "code-review",
      dag: false,
      revoke: false,
      restore: false,
      threads: [],
      openSystem: false,
    });
    const s = html(all);
    expect(s).toMatch(
      new RegExp(`px-btn--primary[^>]*href="/items/${ID}/docs\\?doc=design"[^>]*>Review design<`),
    );
    expect(s).toContain('aria-label="2 things wait for you"');
    expect(doingsOf(all, false, true, null).waiting.map((w) => w.action?.label)).toEqual([
      "Review design",
      "Approve merge",
    ]);
    expect(inMenu(all)).toContain("Override");
  });
  test("no flags, no actions", () => {
    const s = html(v());
    for (const no of ["Review", "Approve merge", "Override"]) expect(s).not.toContain(`>${no}<`);
    expect(inMenu(v())).not.toContain("Override");
  });
  test("read-only (terminal or other login) hides Approve merge and Override", () => {
    for (const view of [
      { ...all, status: "done" as const },
      { ...all, writable: false },
    ]) {
      const s = html(view);
      expect(s).not.toContain(">Approve merge<");
      expect(inMenu(view)).not.toContain("Approve merge");
      expect(inMenu(view)).not.toContain("Override");
    }
  });
});

describe("DAG Override and Take back merge approval (D9, D10)", () => {
  const dagCap: Flag = { kind: "waiting-foreman", reason: "dag-cap", raisedAt: 0 };
  const capped = v({ type: "spec", status: "in-progress", dag, flags: [dagCap] });
  const pr = (permission: number | null, merged: string | null) =>
    v({ status: "pr", pr: { number: 7, permission, merged } as ItemView["pr"] });
  test("dag truth table", () => {
    expect(humanActions(capped).dag).toBe(true);
    for (const off of [
      { ...capped, status: "done" as const },
      { ...capped, writable: false },
      { ...capped, status: "code-review" as const },
      { ...capped, type: "task" as const },
      { ...capped, dag: undefined },
    ])
      expect(humanActions(off).dag).toBe(false);
  });
  test("revoke truth table: permission set and not merged, on a writable live item", () => {
    expect(humanActions(pr(5, null)).revoke).toBe(true);
    expect(humanActions(pr(null, null)).revoke).toBe(false);
    expect(humanActions(pr(5, "abc")).revoke).toBe(false);
    expect(humanActions({ ...pr(5, null), status: "done" }).revoke).toBe(false);
    expect(humanActions({ ...pr(5, null), status: "abandoned" }).revoke).toBe(false);
    expect(humanActions({ ...pr(5, null), writable: false }).revoke).toBe(false);
    expect(humanActions(v()).revoke).toBe(false);
  });
  test("menu: Override, Take back merge approval", () => {
    expect(inMenu(capped)).toContain("Override");
    expect(inMenu(pr(5, null))).toContain("Take back merge approval");
    expect(inMenu(pr(5, "abc"))).not.toContain("Take back merge approval");
  });
});

describe("Restore sealed version", () => {
  const tampered = tamperedItem(ID);
  const api = (r: Parameters<typeof restoreRefusal>[0]) => {
    const { status, body } = restoreRefusal(r, ID);
    return { ok: false, fail: { type: "api", status, error: body } };
  };
  const refusal = api("human-only");
  const notTampered = api("not-tampered");
  test("on a tampered terminal item, in the menu; ignores writable", () => {
    expect(tampered.status).toBe("done");
    expect(humanActions({ ...tampered, writable: false }).restore).toBe(true);
    expect(entry(tampered, "Restore sealed version")).toMatchObject({ disabled: undefined });
    expect(html(tampered)).toContain('aria-label="More"');
  });
  test("disabled while the shell is not writable", () => {
    H.writable = false;
    expect(entry(tampered, "Restore sealed version")?.disabled).toBe("Reconnect to send.");
  });
  test("absent without tampered", () => {
    const { tampered: _, ...bare } = tampered;
    expect(inMenu(bare)).not.toContain("Restore sealed version");
    expect(inMenu(v())).not.toContain("Restore sealed version");
  });
  const set = vi.fn();
  const fresh = vi.fn(async () => null);
  const render = () => {
    H.hooks = true;
    H.slot = 0;
    try {
      return Header(props(tampered, set, fresh)) as VNode;
    } finally {
      H.hooks = false;
    }
  };
  const dialog = () => find(render(), (n) => n.type === confirm.ConfirmAction);
  const again = () => {
    const d = dialog();
    if (!d) throw new Error("no dialog");
    return (d.props.onConfirm as () => Promise<void>)();
  };
  const open = async () => {
    pick(render, "Restore sealed version");
    await tick();
    return dialog()?.props as unknown as { kind: string; onConfirm(): Promise<void> };
  };
  beforeEach(() => {
    set.mockClear();
    fresh.mockClear();
  });
  test("200 re-reads the item, toasts and announces; nothing changes before it", async () => {
    const d = await open();
    expect(d.kind).toBe("restore");
    const done = d.onConfirm();
    expect(H.sent).toEqual([{ restore: ID }]);
    expect(fresh).not.toHaveBeenCalled();
    expect(toastStore.get()).toBeNull();
    H.pending[0]({ ok: true, status: 200, value: { item: ID, paths: [] } });
    await done;
    expect(set).not.toHaveBeenCalled();
    expect(fresh).toHaveBeenCalledOnce();
    expect(fresh).toHaveBeenCalledWith(true);
    expect(toastStore.get()).toEqual({ tone: "success", text: "Sealed version restored." });
    expect(announcement.get()).toBe("Sealed version restored.");
    expect(dialog()).toBeUndefined();
  });
  test("refusal or failure keeps the dialog and the view; lost then not-tampered reloads", async () => {
    const d = await open();
    let done = d.onConfirm();
    H.pending[0](refusal);
    await done;
    expect(dialog()?.props.error).toEqual(["Only the human may restore a sealed item."]);
    done = again();
    H.pending[1]({ ok: false, fail: { type: "network" } });
    await done;
    expect(dialog()?.props.error).toEqual(["Couldn't restore. Try again."]);
    expect(set).not.toHaveBeenCalled();
    expect(fresh).not.toHaveBeenCalled();
    expect(inMenu(tampered)).toContain("Restore sealed version");
    done = again();
    H.pending[2](notTampered);
    await done;
    expect(fresh).toHaveBeenCalledOnce();
    expect(dialog()).toBeUndefined();
    expect(toastStore.get()).toEqual({ tone: "success", text: "Sealed version restored." });
  });
});

describe("Open PR", () => {
  const url = "https://git.example.test/o/r/pull/41";
  test("in the menu with prUrl, opens a new tab without an opener; absent without", () => {
    expect(inMenu(all)).not.toContain("Open PR");
    const open = vi.fn();
    vi.stubGlobal("window", { open });
    H.hooks = false;
    const view = { ...all, prUrl: url };
    pick(() => {
      H.hooks = true;
      H.slot = 0;
      try {
        return Header(props(view)) as VNode;
      } finally {
        H.hooks = false;
      }
    }, "Open PR");
    vi.unstubAllGlobals();
    expect(open).toHaveBeenCalledWith(url, "_blank", "noopener");
  });
});

describe("send owned by Header", () => {
  const set = vi.fn();
  const waitsForMerge = { ...all, docs: item(ID).docs, flags: [flag("merge-permission")] };
  const render = (view: ItemView = waitsForMerge) => {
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
    (btn.props.onClick as (e: unknown) => void)(click);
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
    const qa = {
      ...all,
      status: "qa" as const,
      qa: { ...item(ID).qa, rejections: 3, heldSince: 0 },
      flags: [flag({ "round-cap": "qa" })],
    };
    pick(() => render(qa), "Override");
    await tick();
    const d = find(
      render({ ...qa, qa: item(ID).qa, flags: [] }),
      (n) => n.type === confirm.ConfirmAction,
    );
    expect(d?.props.stage).toBe("qa");
  });

  test("open: refusal shows in the dialog, nothing applied", async () => {
    const d = await open();
    const done = d.onConfirm();
    H.pending[0]({ ok: false, fail: { type: "network" } });
    await done;
    const now = find(render(), (n) => n.type === confirm.ConfirmAction)?.props;
    expect(now?.error).toEqual(["Couldn't approve the merge. Try again."]);
    expect(now?.busy).toBe(false);
    expect(toastStore.get()).toBeNull();
  });
});

describe("Start controls (DS3)", () => {
  const planned = v({ status: "planned", assignee: "none", agent: "claude", model: "opus" });
  const open = (state: "working" | "gone") => ({
    ...assignment(),
    liveness: { state, since: 0, heartbeat: null, observedAgeMs: null },
  });
  const goneFlag: Flag = { kind: "attention", reason: "terminal-gone", raisedAt: 0 };
  test("startAction cases", () => {
    expect(startAction(planned)).toBe("start");
    expect(startAction({ ...planned, startRequest: { by: "human", at: 0, restart: false } })).toBe(
      "start",
    );
    expect(startAction({ ...planned, writable: false })).toBeNull();
    expect(startAction({ ...planned, assignee: "human" })).toBeNull();
    expect(startAction({ ...planned, status: "draft" })).toBeNull();
    expect(startAction({ ...planned, assignments: [open("working")] })).toBeNull();
    const ip = v({ status: "in-progress", assignments: [open("working")] });
    expect(startAction(ip)).toBeNull();
    expect(startAction({ ...ip, assignments: [open("gone")] })).toBe("restart");
    expect(startAction({ ...ip, flags: [goneFlag] })).toBe("restart");
    expect(startAction({ ...ip, status: "specifying", flags: [goneFlag] })).toBe("restart");
    expect(startAction({ ...ip, status: "code-review", assignments: [open("gone")] })).toBeNull();
    expect(startAction({ ...ip, status: "qa", flags: [goneFlag] })).toBeNull();
    expect(startAction({ ...ip, status: "pr", flags: [goneFlag] })).toBeNull();
  });
  test("Start is the main button; Move to… and Edit are in the menu (DV8)", () => {
    const s = renderToString(<Header {...props(planned)} canMove />);
    expect(s).toMatch(/^.*?<div class="px-ihead__actions"><button[^>]*px-btn--primary[^>]*>Start</);
    expect(inMenu(planned, true)).toEqual(["Move to…", "Edit"]);
  });
  test("while a start request is set: no main button, Start is off in the menu with its reason", () => {
    const asked = { ...planned, startRequest: { by: "human" as const, at: 0, restart: false } };
    expect(html(asked)).not.toContain("px-btn--primary");
    expect(entry(asked, "Start")?.disabled).toBe("Waits for the foreman to start the agent.");
  });
  test("offline: disabled with the reconnect reason", () => {
    H.writable = false;
    expect(html(planned)).toMatch(
      /<button[^>]*disabled[^>]*title="Reconnect to send."[^>]*>Start</,
    );
  });
  test("terminal gone: Request restart (Primary), Drop assignment in the menu", () => {
    const gone = v({ status: "in-progress", flags: [goneFlag] });
    const s = renderToString(<Header {...props(gone)} canMove />);
    expect(s).toMatch(/px-btn--primary[^>]*>Request restart</);
    expect(inMenu(gone, true)).toEqual(["Move to…", "Edit", "Drop assignment"]);
    expect(s).not.toMatch(/>Start</);
  });
  test("review 2 F11: terminal gone and a doc to review: Request restart is first in the menu", () => {
    const both = v({
      status: "specifying",
      docs: waitingDesign,
      flags: [goneFlag, flag({ "doc-approval": "design" })],
    });
    const s = html(both);
    expect(s).toMatch(/px-btn--primary[^>]*>Review design</);
    expect(inMenu(both)[0]).toBe("Request restart");
    expect(s.match(/px-btn--primary/g)).toHaveLength(1);
  });

  const set = vi.fn();
  const fresh = vi.fn(async () => null);
  const render = (view: ItemView) => {
    H.hooks = true;
    H.slot = 0;
    try {
      return Header(props(view, set, fresh)) as VNode;
    } finally {
      H.hooks = false;
    }
  };
  const press = (view: ItemView, label: string) => {
    const btn = find(render(view), (n) => n.props?.children === label);
    if (!btn) throw new Error(`no ${label}`);
    (btn.props.onClick as (e: unknown) => void)(click);
  };
  beforeEach(() => {
    set.mockClear();
    fresh.mockClear();
  });
  test("Start sends request-start; network loss retries once with the same key; 200 sets the view", async () => {
    press(planned, "Start");
    expect(H.sent).toEqual([{ kind: "request-start" }]);
    expect(find(render(planned), (n) => n.props?.children === "Start")?.props.disabled).toBe(true);
    H.pending[0]({ ok: false, fail: { type: "network" } });
    await tick();
    expect(H.sent).toHaveLength(2);
    expect(H.keys[1]).toBe(H.keys[0]);
    const after = { ...planned, startRequest: { by: "human" as const, at: 0, restart: false } };
    H.pending[1]({
      ok: true,
      status: 200,
      value: { item: ID, replayed: true, events: [], itemView: after },
    });
    await tick();
    expect(set).toHaveBeenCalledWith(after, []);
    expect(announcement.get()).toBe("Start requested.");
  });
  test("refusal: toast and announcement with the seam text, view unchanged", async () => {
    press(planned, "Start");
    H.pending[0]({
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "assignment-open" }, message: "x" },
      },
    });
    await tick();
    expect(toastStore.get()).toEqual({ tone: "error", text: "Already assigned" });
    expect(announcement.get()).toBe("Already assigned");
    expect(set).not.toHaveBeenCalled();
    expect(H.sent).toHaveLength(1);
  });
  test("Request restart sends request-start; announces CL8", async () => {
    const gone = v({ status: "in-progress", flags: [goneFlag] });
    press(gone, "Request restart");
    expect(H.sent).toEqual([{ kind: "request-start" }]);
    H.pending[0]({
      ok: true,
      status: 200,
      value: { item: ID, replayed: false, events: [], itemView: gone },
    });
    await tick();
    expect(announcement.get()).toBe("Restart requested.");
  });
  test("a failed press keeps its key for the next press; a new key only after success (DS14)", async () => {
    press(planned, "Start");
    H.pending[0]({
      ok: false,
      fail: { type: "api", status: 500, error: { kind: "internal", detail: {}, message: "x" } },
    });
    await tick();
    expect(toastStore.get()).toEqual({
      tone: "error",
      text: "Couldn't send the start request. Try again.",
    });
    press(planned, "Start");
    expect(H.keys[1]).toBe(H.keys[0]);
    H.pending[1]({
      ok: true,
      status: 200,
      value: { item: ID, replayed: true, events: [], itemView: null },
    });
    await tick();
    press(planned, "Start");
    expect(H.keys[2]).not.toBe(H.keys[0]);
  });
  test("replayed with no itemView re-reads the item and announces (R13.2, F12)", async () => {
    press(planned, "Start");
    H.pending[0]({
      ok: true,
      status: 200,
      value: { item: ID, replayed: true, events: [], itemView: null },
    });
    await tick();
    expect(set).not.toHaveBeenCalled();
    expect(fresh).toHaveBeenCalledTimes(1);
    expect(announcement.get()).toBe("Start requested.");
  });
});

describe("waiting on you: what it waits for, and the action", () => {
  const THREAD = "th_0123456789";
  const waiting = (reason: Flag["reason"]): Flag => ({
    kind: "waiting-human",
    reason,
    raisedAt: 0,
  });
  const shown = (view: ItemView) => renderToString(<Header {...props(view)} canMove />);
  // Shaped as crates/pernix-rules: T3 checks title, description, agent, model; primary is the first failure.
  const PRIMARY: Record<string, string> = {
    "description-set": "description-missing",
    "agent-set": "agent-missing",
    "model-set": "model-missing",
  };
  const refusedAt = (failed: string[]) =>
    movesFor("draft", "preconditions").map((m) => {
      if (m.to !== "planned" || typeof m.verdict !== "object" || !("rejected" in m.verdict))
        return m;
      const { needs } = m.verdict.rejected;
      const checked = ["title-valid", "description-set", "agent-set", "model-set"];
      return {
        ...m,
        verdict: {
          rejected: {
            error: {
              preconditions: {
                row: "T3",
                checked,
                failed,
                primary: PRIMARY[failed[0]],
              },
            },
            needs,
          },
        },
      };
    }) as unknown as ItemView["moves"];

  test("Draft without an agent: Choose agent before Edit, Move to… after Edit", () => {
    const d = v({
      status: "draft",
      moves: refusedAt(["agent-set"]),
      flags: [waiting("proposal")],
    });
    expect(actionsFor(d, true, false, ["agent-set"])).toEqual(["agent", "edit", "move"]);
    const s = shown(d);
    expect(s).toMatch(new RegExp(`<a [^>]*href="/items/${ID}/edit#agent"[^>]*>Choose agent<`));
    expect(s).not.toContain(">Move to Planned<");
    expect(inMenu(d, true).sort()).toEqual(["Edit", "Move to…"]);
    expect(s).toContain("Reason: Missing before Planned: agent.");
  });
  test("Draft without a model: Choose agent, and the tooltip says model", () => {
    const d = v({ status: "draft", agent: "claude", moves: refusedAt(["model-set"]) });
    expect(actionsFor(d, true, false, ["model-set"])).toEqual(["agent", "edit", "move"]);
    const s = shown(d);
    expect(s).toContain(">Choose agent<");
    expect(s).not.toContain(">Move to Planned<");
    expect(s).toContain("Reason: Missing before Planned: model.");
  });
  test("Draft without a description: no Choose agent, Edit is the action", () => {
    const d = v({
      status: "draft",
      agent: "claude",
      model: "m",
      moves: refusedAt(["description-set"]),
    });
    expect(actionsFor(d, true, false, ["description-set"])).toEqual(["edit", "move"]);
    const s = shown(d);
    expect(s).not.toContain(">Choose agent<");
    expect(s).not.toContain(">Move to Planned<");
    expect(inMenu(d, true)).toContain("Edit");
    expect(s).toContain("Reason: Missing before Planned: description.");
  });
  test("Draft missing a description and an agent: Choose agent and both needs in one tooltip", () => {
    const d = v({ status: "draft", moves: refusedAt(["description-set", "agent-set"]) });
    expect(actionsFor(d, true, false, ["description-set", "agent-set"])).toEqual([
      "agent",
      "edit",
      "move",
    ]);
    const s = shown(d);
    expect(s).toContain(">Choose agent<");
    expect(s).toContain("Reason: Missing before Planned: description and agent.");
  });
  test("Draft missing all three: one tooltip lists every need", () => {
    const failed = ["description-set", "agent-set", "model-set"];
    const d = v({ status: "draft", moves: refusedAt(failed) });
    expect(shown(d)).toContain("Reason: Missing before Planned: description, agent and model.");
  });
  test("Draft allowed to Planned: Move to Planned, Edit, Move to…", () => {
    const d = v({ status: "draft", agent: "claude", model: "m", moves: movesFor("draft") });
    expect(actionsFor(d, true, true)).toEqual(["planned", "edit", "move"]);
    const s = shown(d);
    expect(s).toMatch(/px-btn--primary[^>]*>Move to Planned</);
    expect(inMenu(d, true).sort()).toEqual(["Edit", "Move to…"]);
    expect(s).not.toContain(">Choose agent<");
  });
  test("Draft: Move to… closes it from the page, on desktop and phone", () => {
    expect(actionsFor(v({ status: "draft" }), true, false)).toContain("move");
    expect(actionsFor(v({ status: "draft" }), true, false, ["agent-set"])).toContain("move");
  });
  test("no Choose agent outside a refused Draft or without the edit", () => {
    expect(shown(v({ status: "in-progress" }))).not.toContain(">Choose agent<");
    const ro = shown(v({ status: "draft", writable: false, moves: refusedAt(["agent-set"]) }));
    expect(ro).not.toContain(">Choose agent<");
    expect(ro).not.toContain("Missing before Planned");
  });
  test("agent-blocked on a Spec in progress: no Open assignments (D19), never Override", () => {
    const blocked = {
      ...v({ type: "spec", status: "in-progress" }),
      flags: [waiting("agent-blocked")],
    };
    const s = shown(blocked);
    expect(inMenu(blocked, true)).not.toContain("Override");
    expect(s).not.toContain(">Open assignments<");
    expect(humanActions(blocked).dag).toBe(false);
  });
  test("the Waiting on you chip links to the thread; on a doc wait it stays plain", () => {
    const chip = (view: ItemView) => {
      const s = shown(view);
      return s.slice(s.indexOf("px-flag--waiting-human") - 30, s.indexOf("px-flag__age"));
    };
    const t = chip(v({ status: "in-progress", flags: [waiting({ "thread-turn": THREAD })] }));
    expect(t).toMatch(new RegExp(`^.*<a [^>]*href="/items/${ID}/threads\\?thread=${THREAD}"`));
    expect(t).toContain(
      'aria-label="Waiting on you now, open the thread that waits for your reply"',
    );
    const d = chip(
      v({ type: "spec", status: "specifying", flags: [waiting({ "doc-approval": "design" })] }),
    );
    expect(d).toMatch(/<span class="px-flag px-flag--waiting-human">/);
    expect(d).not.toContain("href=");
  });
  test("thread-turn: Open thread links to that thread", () => {
    const s = shown(
      v({
        status: "in-progress",
        threads: [askingThread()],
        flags: [waiting({ "thread-turn": THREAD })],
      }),
    );
    expect(s).toMatch(
      new RegExp(`<a [^>]*href="/items/${ID}/threads\\?thread=${THREAD}"[^>]*>Open thread<`),
    );
  });
});

describe("L3: the action that resolves the wait comes first", () => {
  const top = (view: ItemView) => {
    const s = renderToString(<Header {...props(view)} canMove />);
    return [...s.matchAll(/px-btn--primary[^>]*>([^<]+)</g)].map((m) => m[1]);
  };
  test("Review is main and Approve merge waits behind the number; Override is last in the menu", () => {
    expect(top(all)).toEqual(["Review design", "2"]);
    expect(inMenu(all, true)).toEqual(["Move to…", "Edit", "Override"]);
  });
  test("the older of a thread and a design is main", () => {
    const at = (thread: number) =>
      v({
        status: "specifying",
        docs: waitingDesign,
        threads: [askingThread({ at: thread })],
        flags: [flag({ "thread-turn": "th_0123456789" })],
      });
    expect(top(at(-1))).toEqual(["Open thread", "2"]);
    expect(top(at(1))).toEqual(["Review design", "2"]);
  });
  test("only terminals wait: a secondary button with the number, no main button", () => {
    const wait = (role: "architect" | "qa", since: number) => ({
      role,
      agent: "claude",
      kind: "permission" as const,
      since,
      terminal: `term_${since}`,
    });
    const s = html(v({ status: "specifying", waits: [wait("architect", 1), wait("qa", 2)] }));
    expect(s).toMatch(/px-btn--secondary[^>]*aria-label="2 things wait for you"/);
    expect(s).not.toContain("px-btn--primary");
  });
  test("a Done item: New follow-up, secondary", () => {
    expect(html(v({ status: "done" }))).toMatch(
      new RegExp(`px-btn--secondary[^>]*href="/items/new\\?from=${ID}"[^>]*>New follow-up<`),
    );
    expect(html(v({ status: "abandoned" }))).not.toContain("New follow-up");
  });
});

describe("every flag reason: its sentence, its action, and Override only for a limit", () => {
  const running = {
    ...assignment(),
    liveness: { state: "working" as const, since: 0, heartbeat: null, observedAgeMs: null },
  };
  const spec = (flags: Flag[], o: Partial<ItemView> = {}) =>
    v({ type: "spec", status: "in-progress", assignments: [running], flags, ...o });
  const page = (view: ItemView) =>
    renderToString(
      <>
        <Header {...props(view)} canMove />
        <Notice view={view} mobile={false} />
      </>,
    ) +
    menuOf(view, true)
      .map((d) => `<button title="${d.disabled ?? ""}">${d.label}</button>`)
      .join("");
  const count = (s: string, text: string) => s.split(text).length - 1;
  const textOf = (s: string) =>
    s.replace(/<[^>]+>/g, (t) => t.match(/aria-label="(Reason: [^"]*)"/)?.[1] ?? "");
  type Tag<T> = T extends string ? T : keyof T;
  type Row = {
    kind: Flag["kind"];
    reason?: FlagReason;
    /** Where the daemon raises it, when that is not a Spec in progress. */
    at?: Partial<ItemView>;
    text: string;
    action?: string;
  };
  const abandoned: FlagReason = {
    dependency: { target: "it_1111111111", until: "merge", abandoned: true },
  };
  // A new reason fails typecheck here until it has a row.
  const rows: Record<Tag<FlagReason> & string, Row> = {
    dependency: {
      kind: "blocked",
      reason: abandoned,
      text: "Reason: it_1111111111 was abandoned. Remove or replace this dependency.",
      action: "Edit",
    },
    capacity: {
      kind: "blocked",
      at: { status: "planned", assignee: "none", assignments: [] },
      text: "Item limit reached",
      action: "Start",
    },
    "doc-approval": {
      kind: "waiting-foreman",
      reason: { "doc-approval": "design" },
      at: { status: "specifying", docs: waitingDesign, autoApprove: ["design"] },
      text: "Reason: The foreman has to approve the design.",
      action: "Review design",
    },
    "thread-turn": {
      kind: "waiting-human",
      reason: { "thread-turn": "th_0123456789" },
      at: { threads: [askingThread()] },
      text: "Waiting on you",
      action: "Open thread",
    },
    "merge-permission": {
      kind: "waiting-human",
      at: { status: "pr" },
      text: "Waiting on you",
      action: "Approve merge",
    },
    proposal: {
      kind: "waiting-human",
      at: { status: "draft", assignments: [], moves: movesFor("draft") },
      text: "Waiting on you",
      action: "Move to Planned",
    },
    "agent-blocked": {
      kind: "waiting-human",
      text: "Reason: The agent waits for your answer.",
    },
    "pr-verdict": {
      kind: "waiting-foreman",
      at: { status: "pr" },
      text: "Reason: The foreman has to review the pull request.",
    },
    "round-cap": {
      kind: "waiting-foreman",
      reason: { "round-cap": "code-review" },
      at: { status: "code-review", review: held },
      text: "You or the foreman can override it with a reason.",
      action: "Override",
    },
    "qa-env": {
      kind: "waiting-foreman",
      at: { status: "qa" },
      text: "Reason: The QA environment is not ready. The foreman has to fix it.",
    },
    "dispatch-failed": {
      kind: "attention",
      text: "The agent's run failed. It needs a restart.",
      action: "Request restart",
    },
    "dispatch-lost": {
      kind: "attention",
      text: "The agent's run was lost. It needs a restart.",
      action: "Request restart",
    },
    "terminal-gone": {
      kind: "attention",
      text: "terminal is gone",
      action: "Request restart",
    },
    "no-heartbeat": {
      kind: "attention",
      text: "The agent has shown no activity since it started. It may need a restart.",
      action: "Request restart",
    },
    paused: { kind: "paused", text: "The agent is paused. Ask the foreman to resume it." },
    "seal-mismatch": {
      kind: "tampered",
      at: tamperedItem(ID),
      text: "Tampered after sealing",
      action: "Restore sealed version",
    },
    "start-requested": {
      kind: "waiting-foreman",
      at: { startRequest: { by: "human", at: 0, restart: true } },
      text: "Waiting for the foreman to start",
      action: "Cancel request",
    },
    "dag-cap": {
      kind: "waiting-foreman",
      at: { dag },
      text: "DAG task 2 hit its rework cap.",
      action: "Override",
    },
    "pr-conflict": {
      kind: "attention",
      text: "The pull request conflicts with its base branch. The agent has to resolve it.",
    },
    "merge-refused": {
      kind: "attention",
      at: {
        status: "pr",
        pr: { ...merging.pr, number: 41 } as ItemView["pr"],
        prUrl: "https://git.example.test/o/r/pull/41",
      },
      text: "GitHub refused the merge.",
      action: "Open PR",
    },
    "spike-review": {
      kind: "waiting-foreman",
      at: { type: "spike" },
      text: "Reason: You or the foreman can accept the report on the Overview tab.",
    },
    "ci-auth": {
      kind: "attention",
      text: "GitHub sign-in fails, so CI results are not read.",
      action: "Open system",
    },
    "agent-unreachable": {
      kind: "attention",
      text: "Messages from Pernix have not reached the agent for a while. Check the agent's terminal.",
    },
    "expert-waiting": {
      kind: "waiting-human",
      reason: { "expert-waiting": "cs_0123456789" },
      text: "An expert waits for you in its terminal.",
    },
    // The label says it all (quiet-items R10.10).
    "agent-stopped": { kind: "attention", reason: { "agent-stopped": { woken: 0 } }, text: "" },
    "no-agent": { kind: "attention", text: "" },
    asked: { kind: "waiting-foreman", text: "Reason: The coordinator asked the foreman." },
    close: {
      kind: "waiting-foreman",
      at: { type: "spike" },
      text: "Reason: The foreman has to move the item to Done.",
    },
    "ci-stalled": {
      kind: "attention",
      text: "The GitHub CLI did not answer in time, so CI results are not read. Pernix tries again by itself. Open System for the next read.",
      action: "Open system",
    },
  };
  const all = Object.entries(rows).map(([tag, r]) => ({ ...r, tag }));
  const raised = (r: Row & { tag: string }): Flag => ({
    kind: r.kind,
    reason: r.reason ?? (r.tag as FlagReason),
    raisedAt: 0,
  });

  test.each(all)("$tag on a Spec in progress: Override only for a limit", (r) => {
    const cap = r.tag === "round-cap" || r.tag === "dag-cap";
    const at = r.tag === "round-cap" ? { review: held } : r.tag === "dag-cap" ? { dag } : {};
    expect(count(page(spec([raised(r)], at)), ">Override<")).toBe(cap ? 1 : 0);
  });
  test.each(all)("$tag: said once, and its action", (r) => {
    const s = page(spec([raised(r)], r.at));
    if (r.text) expect(count(textOf(s), r.text)).toBe(1);
    if (r.action) expect(s).toContain(`>${r.action}<`);
  });
  test("several flags: each said once, with its action", () => {
    const tags = ["dispatch-failed", "agent-blocked", "dependency"];
    const on = all.filter((r) => tags.includes(r.tag));
    const s = page(spec(on.map(raised)));
    for (const r of on) {
      expect(count(textOf(s), r.text)).toBe(1);
      if (r.action) expect(s).toContain(`>${r.action}<`);
    }
    expect(s).not.toContain(">Override<");
  });
  test("one and two agent waits: rows in the notice, oldest first, the sentence once, no Open assignments", () => {
    const at = (m: number) => new Date(2026, 0, 1, 12, m).getTime();
    const wait = (role: "architect" | "qa", m: number) => ({
      role,
      agent: "claude",
      model: "claude-opus-5-5",
      kind: "permission" as const,
      since: at(m),
      terminal: `term_0000000${m}-0000-4000-8000-000000000000`,
    });
    const flags = [raised({ ...rows["agent-blocked"], tag: "agent-blocked" })];
    const one = textOf(page(spec(flags, { waits: [wait("architect", 5)] })));
    expect(count(one, "An agent waits for you")).toBe(1);
    expect(count(one, "Architect waits for your permission")).toBe(2);
    expect(count(one, "The agent waits for your input in its terminal.")).toBe(0);
    const two = page(spec(flags, { waits: [wait("qa", 9), wait("architect", 5)] }));
    const t = textOf(two);
    expect(count(t, "2 agents wait for you")).toBe(1);
    expect(t.indexOf("Architect waits")).toBeLessThan(t.indexOf("QA waits"));
    expect(two).not.toContain(">Open assignments<");
  });
  test("a start request behind an attention notice is still said", () => {
    const at = { startRequest: { by: "human" as const, at: 0, restart: true } };
    const on = all.filter((r) => ["dispatch-lost", "start-requested"].includes(r.tag));
    const s = page(spec(on.map(raised), at));
    expect(count(textOf(s), "Reason: The foreman has to start the agent.")).toBe(1);
    expect(s).toMatch(/title="Waits for the foreman[^>]*>Request restart</);
  });
  const restarts = ["dispatch-failed", "dispatch-lost", "no-heartbeat", "terminal-gone"] as const;
  const stages = ["specifying", "in-progress", "code-review", "qa", "pr"] as const;
  test.each(stages.flatMap((status) => restarts.map((reason) => ({ status, reason }))))(
    "$reason in $status: a restart only where the daemon accepts one, a drop everywhere",
    (r) => {
      const s = page(spec([{ kind: "attention", reason: r.reason, raisedAt: 0 }], r));
      const live = r.status === "specifying" || r.status === "in-progress";
      expect(count(s, ">Request restart<")).toBe(live ? 1 : 0);
      expect(count(s, ">Drop assignment<")).toBe(1);
      if (r.reason === "terminal-gone") return expect(s).not.toContain("needs a restart");
      expect(/It (needs|may need) a restart\./.test(s)).toBe(live);
      expect(
        count(
          s,
          "Drop the assignment to start again from Planned. The branch and any open pull request stay.",
        ),
      ).toBe(live ? 0 : 1);
    },
  );
  test("no restart where the daemon refuses one", () => {
    for (const reason of ["dispatch-failed", "dispatch-lost", "no-heartbeat"] as const)
      for (const status of ["code-review", "qa", "pr"] as const)
        expect(
          startAction(spec([{ kind: "attention", reason, raisedAt: 0 }], { status })),
        ).toBeNull();
  });
});
