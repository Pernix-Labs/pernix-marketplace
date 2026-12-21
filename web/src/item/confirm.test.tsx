import type { VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { item, restoreRefusal, tamperedItem } from "../../e2e/fake/fixtures";
import type { DagCoordView, ItemView } from "../api";
import type { Result } from "../client/http";
import { sealView } from "./seal";

const H = vi.hoisted(() => ({
  reason: "",
  writable: true,
  sent: [] as { body: unknown; key: string }[],
  reply: null as unknown,
}));

vi.mock("preact/hooks", async (orig) => ({
  ...(await orig<typeof import("preact/hooks")>()),
  // Confirm's reason starts "", so only it reads H.reason; other state keeps its initial value.
  useState: (init: unknown) => [init === "" ? H.reason : init, () => {}],
  useRef: (init: unknown) => ({ current: init }),
  useLayoutEffect: () => {},
  useId: () => "id",
}));
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: H.writable }),
}));
vi.mock("../ui/media", async (orig) => ({
  ...(await orig<typeof import("../ui/media")>()),
  useMobile: () => false,
}));
vi.mock("../threads/title", async (orig) => ({
  ...(await orig<typeof import("../threads/title")>()),
  RECONNECT: "Shared reconnect hint.",
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: async (_id: string, body: unknown, key: string) => {
    H.sent.push({ body, key });
    return H.reply;
  },
}));
vi.mock("../client/seal", () => ({
  restoreSeal: async (id: string, key: string) => {
    H.sent.push({ body: { restore: id }, key });
    return H.reply;
  },
}));

const { Confirm, initialFocus } = await import("./ConfirmDialog");
const { ConfirmAction, dagText, opening } = await import("./confirm");

const ID = "it_0123456789";
const v = (o: Partial<ItemView> = {}): ItemView => ({ ...item(ID), title: "Watch", ...o });
const noop = () => {};
const io = { files: [] as string[], busy: false, error: null, onConfirm: noop, onClose: noop };
const text = (n: VNode) =>
  renderToString(n)
    .replace(/<[^>]*>/g, " ")
    .replace(/\s+/g, " ")
    .replace(/&#39;|&apos;/g, "'")
    .replace(/&quot;/g, '"');
const base = {
  title: "T",
  body: "B",
  confirm: "Override",
  busyLabel: "Overriding…",
  tone: "danger" as const,
  ...io,
};
const reason = { label: "Reason", helper: "Why one more round. Saved in History." };
type Btn = { onClick(): void; disabled: boolean; children: string; class?: string };
const parts = (p: Parameters<typeof Confirm>[0]) => {
  const n = Confirm(p) as VNode<{ onClose(): void; footer: VNode<Btn>[]; children: unknown }>;
  const [cancel, main] = n.props.footer;
  return { overlay: n.props, cancel: cancel.props, main: main.props, html: renderToString(n) };
};

beforeEach(() => {
  H.reason = "";
  H.writable = true;
  H.sent = [];
});

describe("D20 copy", () => {
  test("Approve merge", () => {
    const s = text(
      <ConfirmAction
        kind="merge"
        view={v({ status: "pr", pr: { number: 41 } as ItemView["pr"] })}
        stage={null}
        {...io}
      />,
    );
    expect(s).toContain("Approve merge?");
    expect(s).toContain(`${ID} “Watch”: checks are green. The foreman merges pull request #41.`);
    expect(s).toContain("Cancel");
    expect(s).toContain(" Approve merge ");
  });
  test("Override, item in the held stage", () => {
    const view = v({ status: "code-review", review: { ...item(ID).review, rejections: 3 } });
    const s = text(<ConfirmAction kind="override" view={view} stage="code-review" {...io} />);
    expect(s).toContain("Override the round cap?");
    expect(s).toContain(
      `${ID} “Watch” has 3 rejections from Code Review. Override allows one more round and moves the item back to In Progress. The reason goes to History.`,
    );
    expect(s).toContain("Reason");
    expect(s).toContain("Why one more round. Saved in History.");
  });
  test("Override, item elsewhere", () => {
    const view = v({ status: "in-progress", qa: { ...item(ID).qa, rejections: 2 } });
    const s = text(<ConfirmAction kind="override" view={view} stage="qa" {...io} />);
    expect(s).toContain(
      `${ID} “Watch” has 2 rejections from QA. Override allows one more round. The reason goes to History.`,
    );
  });
  test("busy labels", () => {
    const view = v({ pr: { number: 1 } as ItemView["pr"] });
    expect(text(<ConfirmAction kind="merge" view={view} stage={null} {...io} busy />)).toContain(
      "Approving…",
    );
    expect(text(<ConfirmAction kind="override" view={view} stage="qa" {...io} busy />)).toContain(
      "Overriding…",
    );
  });
});

describe("focus on open", () => {
  const root = (html: string) => {
    const focused: string[] = [];
    const el = (name: string) => ({ focus: () => focused.push(name) });
    const r = {
      querySelector: (sel: string) =>
        sel === "textarea"
          ? html.includes("<textarea")
            ? el("reason")
            : null
          : html.includes("px-confirm__cancel")
            ? el("cancel")
            : null,
    } as unknown as ParentNode;
    initialFocus(r);
    return focused;
  };
  test("Override -> reason field", () =>
    expect(root(parts({ ...base, reason }).html)).toEqual(["reason"]));
  test("Approve merge -> Cancel, never the primary button", () =>
    expect(root(parts({ ...base, confirm: "Approve merge", tone: "primary" }).html)).toEqual([
      "cancel",
    ]));
});

describe("close", () => {
  for (const busy of [false, true])
    test(`Escape and Cancel close when ${busy ? "busy" : "idle"}`, () => {
      const onClose = vi.fn();
      const p = parts({ ...base, busy, onClose });
      expect(p.overlay.onClose).toBe(onClose); // useModal routes Escape here
      expect(p.cancel.disabled).toBeFalsy();
      p.cancel.onClick();
      expect(onClose).toHaveBeenCalledOnce();
    });
});

describe("confirm enabled", () => {
  const disabled = (r: string, o: Partial<Parameters<typeof Confirm>[0]> = {}) => {
    H.reason = r;
    return parts({ ...base, reason, ...o }).main.disabled;
  };
  test("empty and whitespace reason disabled, text enabled", () => {
    expect(disabled("")).toBe(true);
    expect(disabled("   ")).toBe(true);
    expect(disabled("one more")).toBe(false);
  });
  test("busy or shell offline disables; offline shows the hint", () => {
    expect(disabled("x", { busy: true })).toBe(true);
    H.writable = false;
    expect(disabled("x")).toBe(true);
    expect(parts({ ...base }).html).toContain("Shared reconnect hint.");
  });
  test("local-only confirm stays enabled offline, with no reconnect hint (P2)", () => {
    H.writable = false;
    const p = parts({ ...base, local: true });
    expect(p.main.disabled).toBe(false);
    expect(p.html).not.toContain("Shared reconnect hint.");
    expect(parts({ ...base, local: true, busy: true }).main.disabled).toBe(true);
  });
  test("passes the raw reason; no reason for Approve merge", () => {
    const onConfirm = vi.fn();
    H.reason = " why ";
    parts({ ...base, reason, onConfirm }).main.onClick();
    parts({ ...base, onConfirm }).main.onClick();
    expect(onConfirm.mock.calls).toEqual([[" why "], [undefined]]);
  });
});

describe("children", () => {
  test("rendered in the body; absent by default", () => {
    const html = parts({ ...base, children: <p class="kid">Picked rows</p> }).html;
    expect(html).toContain('<p class="kid">Picked rows</p>');
    expect(parts({ ...base }).html).not.toContain("kid");
  });
});

describe("opening", () => {
  const ok = (): Result<unknown> => ({
    ok: true,
    status: 200,
    value: { item: ID, replayed: false, events: [], itemView: null },
  });
  test("one key per opening, reused by retries; override reason trimmed", async () => {
    H.reply = { ok: false, fail: { type: "network" } };
    const a = opening("override", ID);
    expect(await a("  why  ")).toEqual({ ok: false, error: ["Couldn't override. Try again."] });
    H.reply = ok();
    expect((await a("why")).ok).toBe(true);
    await opening("merge", ID)();
    expect(H.sent.map((s) => s.body)).toEqual([
      { kind: "override", reason: "why" },
      { kind: "override", reason: "why" },
      { kind: "grant-merge" },
    ]);
    expect(H.sent[0].key).toBe(H.sent[1].key);
    expect(H.sent[2].key).not.toBe(H.sent[0].key);
  });
  test("refusal -> rule text; 5xx -> network line", async () => {
    H.reply = {
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: { kind: "rule", detail: { rule: "item-terminal" }, message: "x" },
      },
    };
    expect(await opening("merge", ID)()).toEqual({ ok: false, error: ["This item is read-only."] });
    H.reply = { ok: false, fail: { type: "http", status: 503 } };
    expect(await opening("merge", ID)()).toEqual({
      ok: false,
      error: ["Couldn't approve the merge. Try again."],
    });
  });
});

describe("restore", () => {
  const view = {
    ...tamperedItem(ID, [
      { path: "item.md", change: "changed" },
      { path: "shot.png", change: "added" },
    ]),
    title: "Watch",
  };
  const files = sealView(view)?.files ?? [];
  const refused = (r: Parameters<typeof restoreRefusal>[0]): Result<unknown> => {
    const { status, body } = restoreRefusal(r, ID);
    return { ok: false, fail: { type: "api", status, error: body } };
  };
  const ok: Result<unknown> = { ok: true, status: 200, value: { item: ID, paths: [] } };

  test("copy names the item and its files", () => {
    const s = text(<ConfirmAction kind="restore" view={view} stage={null} {...io} files={files} />);
    expect(s).toContain("Restore sealed version?");
    expect(s).toContain(
      `${ID} “Watch”: replaces the current contents of 2 file(s) with the sealed version: item.md, shot.png.`,
    );
    expect(s).toContain(" Restore sealed version ");
    expect(
      text(<ConfirmAction kind="restore" view={view} stage={null} {...io} files={files} busy />),
    ).toContain("Restoring…");
  });
  test("nothing sent before Confirm; one POST per Confirm, one key per opening", async () => {
    const a = opening("restore", ID);
    expect(H.sent).toEqual([]);
    H.reply = ok;
    expect(await a()).toEqual({ ok: true });
    expect(H.sent).toHaveLength(1);
    await a();
    await opening("restore", ID)();
    expect(H.sent.map((s) => s.body)).toEqual([{ restore: ID }, { restore: ID }, { restore: ID }]);
    expect(H.sent[0].key).toBe(H.sent[1].key);
    expect(H.sent[2].key).not.toBe(H.sent[0].key);
  });
  test("human-only -> fixed text; store -> daemon message; network -> retry text", async () => {
    H.reply = refused("human-only");
    expect(await opening("restore", ID)()).toEqual({
      ok: false,
      error: ["Only the human may restore a sealed item."],
    });
    H.reply = refused({ unclean: ["item.md"] });
    expect(await opening("restore", ID)()).toEqual({
      ok: false,
      error: [
        "1 local edit(s) in this item: item.md. Commit or discard the local edit, or delete it if git ignores it, then restore.",
      ],
    });
    H.reply = refused("not-tampered");
    expect((await opening("restore", ID)()).ok).toBe(false);
    H.reply = { ok: false, fail: { type: "network" } };
    expect(await opening("restore", ID)()).toEqual({
      ok: false,
      error: ["Couldn't restore. Try again."],
    });
  });
  test("lost attempt then not-tampered is success", async () => {
    const a = opening("restore", ID);
    H.reply = { ok: false, fail: { type: "network" } };
    expect((await a()).ok).toBe(false);
    H.reply = refused("not-tampered");
    expect(await a()).toEqual({ ok: true });
    expect(H.sent[0].key).toBe(H.sent[1].key);
  });
});

describe("DAG override (D9)", () => {
  const coord = (c: string, o: Partial<DagCoordView> = {}): DagCoordView => ({
    coord: c,
    title: `Task ${c}`,
    state: "escalated",
    round: 3,
    verdict: null,
    rework: 2,
    task: `task_${c}`,
    reworkTask: null,
    removed: false,
    escalatedAt: 1,
    ...o,
  });
  const dagged = (coords: DagCoordView[]) =>
    v({
      type: "spec",
      status: "in-progress",
      dag: { from: null, at: 1, approved: 0, total: coords.length, lost: [], coords },
    });
  const several = dagged([
    coord("1"),
    coord("2", { escalatedAt: null, state: "approved" }),
    coord("3", { removed: true }),
    coord("4"),
  ]);
  const inner = (view: ItemView, onConfirm = vi.fn()) => {
    const n = ConfirmAction({ kind: "dag", view, stage: null, ...io, onConfirm }) as VNode;
    const c = (n.type as (p: unknown) => VNode<Parameters<typeof Confirm>[0]>)(n.props);
    return { c: c.props, ...parts(c.props) };
  };
  test("copy, reason field and one radio per escalated, live coord in document order", () => {
    const s = text(<ConfirmAction kind="dag" view={several} stage={null} {...io} />);
    expect(s).toContain("Override the DAG cap?");
    expect(s).toContain("Reason");
    expect(s.match(/\d · Task \d/g)).toEqual(["1 · Task 1", "4 · Task 4"]);
  });
  test("several coords: none chosen, Confirm disabled even with a reason", () => {
    H.reason = "why";
    const { c, main } = inner(several);
    expect(c.blocked).toBe(true);
    expect(main.disabled).toBe(true);
    expect(
      renderToString(<ConfirmAction kind="dag" view={several} stage={null} {...io} />),
    ).not.toContain("checked");
  });
  test("one coord preselected; blank reason keeps Confirm disabled; sends reason and coord", () => {
    const one = dagged([coord("1", { escalatedAt: null }), coord("2")]);
    H.reason = "  ";
    expect(inner(one).main.disabled).toBe(true);
    H.reason = "why";
    const onConfirm = vi.fn();
    const { main } = inner(one, onConfirm);
    expect(main.disabled).toBe(false);
    main.onClick();
    expect(onConfirm).toHaveBeenCalledWith("why", "2");
  });
  test("opening sends the dag override with the trimmed reason; one key per opening", async () => {
    H.reply = { ok: false, fail: { type: "network" } };
    const a = opening("dag", ID);
    expect(await a(" why ", "5")).toEqual({ ok: false, error: ["Couldn't override. Try again."] });
    await a(" why ", "5");
    expect(H.sent.map((x) => x.body)).toEqual([
      { kind: "dag", override: { coord: "5", reason: "why" } },
      { kind: "dag", override: { coord: "5", reason: "why" } },
    ]);
    expect(H.sent[0].key).toBe(H.sent[1].key);
  });
  test("dagText per refusal; others use the daemon message", () => {
    const at = new Date(2026, 10, 29, 9, 5).getTime();
    expect(dagText({ "not-escalated": { coord: "1" } }, "m")).toBe(
      "This task no longer needs an override.",
    );
    expect(dagText({ busy: { until: at } }, "m")).toBe(
      "Another change is in progress until 09:05. Try again then.",
    );
    expect(dagText({ "coord-removed": { coord: "1" } }, "m")).toBe(
      "This task was removed from the plan.",
    );
    expect(dagText("plan-changed", "daemon says")).toBe("daemon says");
    expect(dagText({ "unknown-coord": { coord: "9" } }, "daemon says")).toBe("daemon says");
  });
  test("opening: dag refusal through dagText, other rules through ruleText", async () => {
    const refuse = (rule: unknown) => ({
      ok: false,
      fail: { type: "api", status: 409, error: { kind: "rule", detail: { rule }, message: "m" } },
    });
    H.reply = refuse({ dag: { "coord-removed": { coord: "1" } } });
    expect(await opening("dag", ID)("why", "1")).toEqual({
      ok: false,
      error: ["This task was removed from the plan."],
    });
    H.reply = refuse("item-terminal");
    expect(await opening("dag", ID)("why", "1")).toEqual({
      ok: false,
      error: ["This item is read-only."],
    });
  });
});

describe("Take back merge approval (D10)", () => {
  test("copy", () => {
    const s = text(<ConfirmAction kind="revoke" view={v()} stage={null} {...io} />);
    expect(s).toContain("Take back merge approval?");
    expect(s).toContain(`${ID} “Watch”: the foreman won't merge until you approve again.`);
  });
  test("sends revoke-merge; refusal through ruleText", async () => {
    H.reply = {
      ok: false,
      fail: {
        type: "api",
        status: 409,
        error: {
          kind: "rule",
          detail: { rule: { "already-merged": { action: "revoke-merge" } } },
          message: "m",
        },
      },
    };
    const r = await opening("revoke", ID)();
    expect(H.sent.map((x) => x.body)).toEqual([{ kind: "revoke-merge" }]);
    expect(r.ok).toBe(false);
    expect(r).not.toEqual({ ok: false, error: "m" });
  });
});
