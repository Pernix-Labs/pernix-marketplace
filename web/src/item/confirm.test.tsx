import type { VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { item, restoreRefusal, tamperedItem } from "../../e2e/fake/fixtures";
import type { ItemView } from "../api";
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
  useState: (init: unknown) => [typeof init === "string" ? H.reason : init, () => {}],
  useRef: (init: unknown) => ({ current: init }),
  useLayoutEffect: () => {},
  useId: () => "id",
}));
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: H.writable }),
}));
vi.mock("../ui/media", () => ({ useMobile: () => false }));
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
const { ConfirmAction, opening } = await import("./confirm");

const ID = "it_0123456789";
const v = (o: Partial<ItemView> = {}): ItemView => ({ ...item(ID), title: "Watch", ...o });
const noop = () => {};
const io = { files: [] as string[], busy: false, error: null, onConfirm: noop, onClose: noop };
const text = (n: VNode) =>
  renderToString(n)
    .replace(/<[^>]*>/g, " ")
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
    expect(s).toContain(
      `${ID} “Watch”: the foreman may merge pull request #41 once its checks pass.`,
    );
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
    expect(await a("  why  ")).toEqual({ ok: false, error: "Couldn't override. Try again." });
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
    expect(await opening("merge", ID)()).toEqual({ ok: false, error: "This item is read-only." });
    H.reply = { ok: false, fail: { type: "http", status: 503 } };
    expect(await opening("merge", ID)()).toEqual({
      ok: false,
      error: "Couldn't approve the merge. Try again.",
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
      error: "Only the human may restore a sealed item.",
    });
    H.reply = refused({ unclean: ["item.md"] });
    expect(await opening("restore", ID)()).toEqual({
      ok: false,
      error:
        "1 local edit(s) in this item: item.md. Commit or discard the local edit, or delete it if git ignores it, then restore.",
    });
    H.reply = refused("not-tampered");
    expect((await opening("restore", ID)()).ok).toBe(false);
    H.reply = { ok: false, fail: { type: "network" } };
    expect(await opening("restore", ID)()).toEqual({
      ok: false,
      error: "Couldn't restore. Try again.",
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
