import { type ComponentChildren, options, type VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { afterEach, describe, expect, test, vi } from "vitest";
import {
  ASSIGN,
  assignment,
  attachment,
  dagCapped,
  item,
  movesFor,
  system,
  tamperedItem,
} from "../../e2e/fake/fixtures";
import type { Board, Flag, FlagReason, HistoryView, ItemView, Op, PrState } from "../api";
import type { Fail } from "../client/http";

const board = {
  at: 0,
  entries: [
    { id: "it_aaaaaaaaaa", title: "Store bootstrap", status: "done" },
    { id: "it_bbbbbbbbbb", title: "Engine API", status: "qa" },
    {
      id: "it_dddddddddd",
      title: "Replacing item",
      status: "abandoned",
      outcome: { superseded: "it_ffffffffff" },
    },
    { id: "it_eeeeeeeeee", title: "Dropped item", status: "abandoned", outcome: "dropped" },
  ],
};
const live: { board?: Board } = {};
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useBoard: () => live.board ?? board,
  useLive: () => ({ writable: true, system: null, board: live.board }),
  subscribe: () => () => {},
  onResync: () => () => {},
}));
const state: { view: ItemView | null; fail: Fail | null } = { view: null, fail: null };
const fresh = vi.fn(async () => null);
vi.mock("./useItem", () => ({
  useItem: () => ({ ...state, loading: !state.view && !state.fail, retry() {}, set() {}, fresh }),
}));
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  command: async () => ({
    ok: true,
    status: 200,
    value: { item: ID, replayed: false, events: [], itemView: null },
  }),
}));

const { Notice, noticeFor } = await import("./Notice");
const { actionsFor, Header } = await import("./Header");
const { HistoryList, dayText } = await import("./HistoryList");
const { dayTimeText } = await import("../assign/model");
const { Dependencies } = await import("./Dependencies");
const { Details } = await import("./Details");
const { StageCard, nextStageText } = await import("./StageCard");
const { ItemPage } = await import("./ItemPage");
const { ItemRoute } = await import("./lazy");
const { prefetch } = await import("../board/drag");
const { prefetchForm } = await import("../form/lazy");

const ID = "it_0123456789";
const html = (v: VNode) => renderToString(v);
const text = (n: unknown) =>
  typeof n === "string" ? n : renderToString(n as VNode).replace(/<[^>]*>/g, "");
const ev = (op: Op, at: number, i: number, actor: HistoryView["actor"] = "human"): HistoryView => ({
  id: { item: ID, key: `k${i}`, group: i },
  at,
  actor,
  channel: "ui",
  op,
});
const v = (o: Partial<ItemView> = {}): ItemView => ({ ...item(ID), ...o });
const textOf = (node: ComponentChildren) =>
  renderToString(<span>{node}</span>).replace(/<[^>]+>/g, "");
const flag = (kind: Flag["kind"], reason: Flag["reason"]): Flag => ({ kind, reason, raisedAt: 0 });
const pr = (o: Partial<PrState> = {}): PrState => ({
  number: 41,
  head: "9d41ac7aaaa",
  ci: "pending",
  ciAt: 0,
  conflict: false,
  verdict: "pending",
  verdictAt: null,
  permission: null,
  merged: null,
  cleanupDone: false,
  ...o,
});
const lww: Op = { lww: { wonAt: 2, lostAt: 1, itemMd: "", state: "" } };
const abandon: Op = {
  status: { from: "planned", to: "abandoned", reason: "Superseded by it_c41d9e2b07.", quote: null },
};

afterEach(() => {
  state.view = null;
  state.fail = null;
  delete live.board;
});

describe("notice precedence", () => {
  const title = (x: ItemView) => noticeFor(x)?.title ?? null;
  test("none for a plain item", () => expect(title(v())).toBeNull());
  test("tampered beats attention, paused, lww and done", () =>
    expect(
      title(
        v({
          seal: "mismatch",
          status: "done",
          flags: [flag("attention", "dispatch-failed"), flag("paused", "paused")],
          history: [ev(lww, 1, 0)],
        }),
      ),
    ).toBe("Tampered after sealing"));
  test("attention beats paused and lww; body from flag reason", () => {
    const n = noticeFor(
      v({
        flags: [flag("paused", "paused"), flag("attention", "no-heartbeat")],
        history: [ev(lww, 1, 0)],
      }),
    );
    expect(n).toMatchObject({ tone: "error", title: "Needs attention" });
    expect(textOf(n?.body)).toBe(
      "The agent has shown no activity since it started. It may need a restart.",
    );
  });
  test("paused beats lww", () =>
    expect(
      noticeFor(v({ flags: [flag("paused", "paused")], history: [ev(lww, 1, 0)] })),
    ).toMatchObject({
      tone: "warning",
      title: "Paused",
    }));
  test("paused body: the open assignment's pause SHA, else the flag text", () => {
    const a = (end: unknown, sha: string | null) =>
      ({ end, pause: { at: 0, sha, note: null } }) as unknown as ItemView["assignments"][number];
    const paused = { flags: [flag("paused", "paused")] };
    expect(
      textOf(noticeFor(v({ ...paused, assignments: [a(null, "4e1b9c0aa11ce5")] }))?.body),
    ).toBe("Last pushed 4e1b9c0. Resume from the foreman.");
    expect(
      textOf(
        noticeFor(v({ ...paused, assignments: [a({ at: 0 }, "4e1b9c0aa11ce5"), a(null, null)] }))
          ?.body,
      ),
    ).toBe(textOf(noticeFor(v(paused))?.body));
    expect(textOf(noticeFor(v(paused))?.body)).not.toContain("Last pushed");
  });
  test("lww beats red CI and links to History", () =>
    expect(
      noticeFor(v({ status: "pr", pr: pr({ ci: { red: "own" } }), history: [ev(lww, 1, 0)] })),
    ).toMatchObject({
      tone: "info",
      title: "Edited on two machines",
      action: { label: "View history", href: `/items/${ID}/history` },
    }));
  test("red CI: warning, no Open run without a run URL", () => {
    const n = noticeFor(v({ status: "pr", pr: pr({ ci: { red: "infra" } }) }));
    expect(n).toMatchObject({
      tone: "warning",
      title: "CI failed",
      body: "CI infrastructure failed.",
    });
    expect(n?.action).toBeUndefined();
  });
  test("red CI with a failing check: title names it, Open run from runUrl", () => {
    const checks = [
      { name: "lint", state: "pass", at: 0 },
      { name: "unit", state: "fail", at: 0 },
      { name: "e2e", state: "fail", at: 0 },
    ] as PrState["checks"];
    const run = "https://ci.example.test/run/1";
    expect(
      noticeFor(v({ status: "pr", pr: pr({ ci: { red: "own" }, checks, runUrl: run }) })),
    ).toMatchObject({
      title: "CI failed on unit",
      action: { label: "Open run", href: run, external: true },
    });
    expect(
      noticeFor(v({ status: "pr", pr: pr({ ci: { red: "own" }, checks: checks?.slice(0, 1) }) }))
        ?.title,
    ).toBe("CI failed");
  });
  test("merged: success", () =>
    expect(noticeFor(v({ status: "pr", pr: pr({ ci: "green", merged: "a91c3e2ff" }) }))).toEqual({
      tone: "success",
      title: "Merged",
      body: "PR #41 merged. Cleanup is running.",
    }));
  test("done without a pull request: closed by whom and when, with the reason", () => {
    const closed: Op = {
      status: {
        from: "in-progress",
        to: "done",
        reason: "Merged before it was on the board.",
        quote: null,
      },
    };
    const n = noticeFor(
      v({ status: "done", outcome: "closed-without-pr", history: [ev(closed, 7, 0)] }),
    );
    expect(n?.tone).toBe("sealed");
    expect(text(n?.title)).toBe(`Closed without a pull request · ${dayText(7)}`);
    expect(text(n?.body)).toBe(
      "Closed by you. Reason: Merged before it was on the board. This item is read-only.",
    );
    expect(n?.action).toEqual({ label: "New follow-up", href: `/items/new?from=${ID}` });
  });
  test("done: sealed with New follow-up", () =>
    expect(noticeFor(v({ status: "done", statusSince: 5 }))).toEqual({
      tone: "sealed",
      title: `Done · sealed ${dayText(5)}`,
      body: "This item is read-only. Start a follow-up item to continue.",
      action: { label: "New follow-up", href: `/items/new?from=${ID}` },
    }));
  test("replaced: Replaced by the replacing item's title, actor, date, quoted reason, Open link", () => {
    const n = noticeFor(
      v({
        status: "abandoned",
        outcome: { superseded: "it_c41d9e2b07" },
        history: [ev(abandon, 7, 0)],
      }),
      "Replacement item",
    );
    expect(n?.tone).toBe("sealed");
    expect(text(n?.title)).toBe(`Replaced by Replacement item · ${dayText(7)}`);
    expect(text(n?.body)).toBe(
      "Closed by you. “Superseded by it_c41d9e2b07.” This item is read-only.",
    );
    expect(n?.action).toEqual({
      label: "Open it_c41d9e2b07",
      href: "/items/it_c41d9e2b07",
      copy: "it_c41d9e2b07",
    });
  });
  test("replaced by an item not on the board: its id, never an empty title", () =>
    expect(
      text(
        noticeFor(
          v({
            status: "abandoned",
            outcome: { superseded: "it_c41d9e2b07" },
            history: [ev(abandon, 7, 0)],
          }),
        )?.title,
      ),
    ).toBe(`Replaced by it_c41d9e2b07 · ${dayText(7)}`));
  test("replaced: the notice reads the replacing item's title from the board", () => {
    const shown = renderToString(
      <Notice
        view={v({
          status: "abandoned",
          outcome: { superseded: "it_dddddddddd" },
          history: [ev(abandon, 7, 0)],
        })}
        mobile={false}
      />,
    ).replace(/<[^>]+>/g, "");
    expect(shown).toContain("Replaced by Replacing item");
  });
  test("F4: the abandoning terminal is a terminal link with a copy button, outside any link", () => {
    const n = noticeFor(
      v({
        status: "abandoned",
        outcome: "dropped",
        history: [
          ev(abandon, 7, 0, {
            agent: { handle: "term_8ca9cf0a", agent: "claude", model: "opus", foreman: false },
          }),
        ],
      }),
    );
    const s = html(n?.title as VNode);
    expect(s).toContain('aria-label="Focus terminal term_8ca9cf0a"');
    expect(s).toContain('aria-label="Copy handle"');
    expect(text(n?.body)).toBe("“Superseded by it_c41d9e2b07.” This item is read-only.");
  });
  test("dropped: Abandoned by, the date and the quoted reason stay", () => {
    const n = noticeFor(
      v({ status: "abandoned", outcome: "dropped", history: [ev(abandon, 7, 0)] }),
    );
    expect(n).toMatchObject({
      tone: "sealed",
      body: "“Superseded by it_c41d9e2b07.” This item is read-only.",
    });
    expect(n?.action).toBeUndefined();
    expect(text(n?.title)).toBe(`Abandoned by you · ${dayText(7)}`);
  });
});

describe("header actions per status", () => {
  test.each<[ItemView["status"], boolean, string[]]>([
    ["draft", true, ["planned", "edit", "move"]],
    ["draft", false, ["edit", "move"]],
    ["planned", false, ["move", "edit"]],
    ["in-progress", false, ["move", "edit"]],
    ["specifying", false, ["move", "edit"]],
    ["code-review", false, ["move", "edit"]],
    ["qa", false, ["move", "edit"]],
    ["pr", false, ["move", "edit"]],
    ["done", true, []],
    ["abandoned", true, []],
  ])("%s (planned allowed %s) -> %j", (status, allowed, want) =>
    expect(actionsFor(v({ status, agent: "claude" }), true, allowed)).toEqual(want),
  );
  test("Draft without an agent: Choose agent, Edit, Move to…", () =>
    expect(actionsFor(v({ status: "draft" }), true, false, ["agent-set"])).toEqual([
      "agent",
      "edit",
      "move",
    ]));
  test("Open PR only for an https prUrl", () => {
    const at = (prUrl?: string) => actionsFor(v({ status: "pr", pr: pr(), prUrl }), false, false);
    expect(at("https://git.example.test/o/r/pull/41")).toEqual(["edit", "pr"]);
    expect(at("http://git.example.test/o/r/pull/41")).toEqual(["edit"]);
    expect(at()).toEqual(["edit"]);
  });
  test("no move control when the item or the shell is not writable", () => {
    expect(actionsFor(v({ status: "in-progress" }), false, true)).toEqual(["edit"]);
  });
  test("no Edit when the item is not writable", () => {
    expect(actionsFor(v({ status: "in-progress", writable: false }), false, true)).toEqual([]);
  });
  test("Edit links to /items/<id>/edit and prefetches the form on pointerenter and focus", () => {
    const seen: Record<string, unknown>[] = [];
    const prev = options.vnode;
    options.vnode = (n) => {
      if (typeof n.type === "function") seen.push(n.props);
      prev?.(n);
    };
    let s: string;
    try {
      s = html(
        <Header
          view={v({ status: "planned" })}
          mobile
          canMove={false}
          system={null}
          now={0}
          set={() => {}}
          fresh={async () => null}
        />,
      );
    } finally {
      options.vnode = prev;
    }
    expect(s).toContain(`href="/items/${ID}/edit"`);
    const edit = seen.find((p) => p.children === "Edit");
    expect(edit?.onPointerEnter).toBe(prefetchForm);
    expect(edit?.onFocus).toBe(prefetchForm);
  });
  test("renders chips, h1 and Move to…; W3/W4 actions absent", () => {
    const s = html(
      <Header
        view={v({ title: "Watch command" })}
        mobile={false}
        canMove
        system={null}
        now={0}
        set={() => {}}
        fresh={async () => null}
      />,
    );
    expect(s).toContain('<h1 class="px-ihead__h1" tabindex="-1">Watch command</h1>');
    expect(s).not.toContain("/projects/"); // F1: no project rows, no key, no project link
    expect(s).toContain("Move to…");
    expect(s).toContain(">Edit<");
    for (const no of ["Start", "Approve merge", "Review", "Open PR", "Restore"])
      expect(s).not.toContain(`>${no}<`);
  });
  test("header chip: Replaced for an item another item replaced, Abandoned for a dropped one", () => {
    const chip = (o: Partial<ItemView>) =>
      html(
        <Header
          view={v({ status: "abandoned", ...o })}
          mobile={false}
          canMove={false}
          system={null}
          now={0}
          set={() => {}}
          fresh={async () => null}
        />,
      );
    expect(chip({ outcome: { superseded: "it_c41d9e2b07" } })).toContain(
      '<span class="px-status px-status--abandoned">Replaced</span>',
    );
    expect(chip({ outcome: "dropped" })).toContain(
      '<span class="px-status px-status--abandoned">Abandoned</span>',
    );
  });
  test("F1: the project link goes by the Orca key of the item's project name", () => {
    const link = (projects: { key: string; name: string }[]) =>
      html(
        <Header
          view={v({ project: "sandbox" })}
          mobile={false}
          canMove
          system={{ ...system, projects }}
          now={0}
          set={() => {}}
          fresh={async () => null}
        />,
      );
    expect(link([{ key: "orca-1", name: "sandbox" }])).toContain('href="/projects/orca-1"');
    expect(link([{ key: "sandbox", name: "other" }])).not.toContain("/projects/");
    const both = link([
      { key: "sandbox", name: "other" },
      { key: "orca-1", name: "sandbox" },
    ]);
    expect(both).toContain('href="/projects/orca-1">sandbox<');
    expect(both).not.toContain(">other<");
  });
  test("P157: one labelled Back, no breadcrumb, the project linked under the title, desktop and mobile", () => {
    const head = (mobile: boolean, projects: { key: string; name: string }[]) =>
      html(
        <Header
          view={v({ project: "sandbox" })}
          mobile={mobile}
          canMove
          system={{ ...system, projects }}
          now={0}
          set={() => {}}
          fresh={async () => null}
        />,
      );
    for (const mobile of [false, true]) {
      const s = head(mobile, [{ key: "orca-1", name: "sandbox" }]);
      expect(s).not.toContain('aria-label="Breadcrumb"');
      // Mobile Back is in MobileHeader.
      expect(s.split('aria-label="Back"')).toHaveLength(mobile ? 1 : 2);
      expect(s).toContain(`<span class="px-ihead__id">${ID}</span>`);
      expect(s).toMatch(/<\/h1><a href="\/projects\/orca-1"[^>]*>sandbox<\/a>/);
      expect(head(mobile, [])).toMatch(/<\/h1><span>sandbox<\/span>/);
    }
  });
  test("Draft: Move to Planned from targetsOf(view) when planned is allowed", () => {
    const draft = (moves: ItemView["moves"]) =>
      html(
        <Header
          view={v({ status: "draft", agent: "claude", moves })}
          mobile={false}
          canMove
          system={null}
          now={0}
          set={() => {}}
          fresh={async () => null}
        />,
      );
    expect(draft(movesFor("draft"))).toContain("Move to Planned");
    expect(draft(movesFor("draft", "preconditions"))).not.toContain("Move to Planned");
  });
  test("move controls prefetch Move to on pointerenter and focus; no load state before a gesture", () => {
    const seen: Record<string, unknown>[] = [];
    const prev = options.vnode;
    options.vnode = (n) => {
      if (n.type !== "button" && typeof n.type === "function") seen.push(n.props);
      prev?.(n);
    };
    let s: string;
    try {
      s = html(
        <Header
          view={v({ status: "in-progress" })}
          mobile={false}
          canMove
          system={null}
          now={0}
          set={() => {}}
          fresh={async () => null}
        />,
      );
    } finally {
      options.vnode = prev;
    }
    const btn = seen.find((p) => p.children === "Move to…");
    expect(btn?.onPointerEnter).toBe(prefetch);
    expect(btn?.onFocus).toBe(prefetch);
    expect(s).not.toContain("Loading Move to");
    expect(s).not.toContain("Can't load Move to");
  });
  test("terminal: no actions", () => {
    const s = html(
      <Header
        view={v({ status: "done" })}
        mobile={false}
        canMove
        system={null}
        now={0}
        set={() => {}}
        fresh={async () => null}
      />,
    );
    expect(s).not.toContain("px-ihead__actions");
  });
});

describe("who has to act (quiet-items R10)", () => {
  const NOW = new Date(2026, 11, 29, 14, 20).getTime();
  const until = new Date(2026, 11, 29, 15, 0).getTime();
  const at = (kind: Flag["kind"], reason: FlagReason, minsAgo: number): Flag => ({
    kind,
    reason,
    raisedAt: NOW - minsAgo * 60_000,
  });
  const stopped = at("attention", { "agent-stopped": { woken: NOW - 20 * 60_000 } }, 35);
  const never = at("attention", { "agent-stopped": {} }, 35);
  const none = at("attention", "no-agent", 480);
  const failed = at("attention", "dispatch-failed", 50);
  const design = at("waiting-foreman", { "doc-approval": "design" }, 42);
  test.each<[string, Partial<ItemView>, string[], string[], string | null]>([
    ["quiet for 4 minutes", { standing: { quietSince: NOW - 4 * 60_000 } }, [], [], null],
    ["quiet for 5", { standing: { quietSince: NOW - 5 * 60_000 } }, ["Inactive for 5m"], [], null],
    [
      "a wait: its reason starts with a capital",
      { standing: { quietSince: NOW, wait: { until, what: "load test" } } },
      ["Waits until 15:00"],
      ["Load test"],
      null,
    ],
    [
      "a late foreman the coordinator waits for",
      { flags: [design], standing: { foremanLate: true, wait: { until, what: "foreman" } } },
      ["Waiting on foreman 42m"],
      [
        "The foreman has to approve the design. The coordinator asked the foreman and waits until 15:00.",
      ],
      null,
    ],
    [
      "the coordinator asked the foreman: only the tooltip says it",
      {
        flags: [at("waiting-foreman", "asked", 10)],
        standing: { wait: { until, what: "foreman" } },
      },
      ["Waiting on foreman 10m"],
      ["The coordinator asked the foreman and waits until 15:00."],
      null,
    ],
    [
      "stopped after a wake-up: no notice repeats it",
      { flags: [stopped], standing: { red: stopped } },
      ["Agent stopped 35m"],
      ["Woken at 14:00, without a result."],
      null,
    ],
    [
      "stopped, never woken",
      { agent: "codex", flags: [never], standing: { red: never } },
      ["Agent stopped 35m"],
      ["Never woken: Pernix can't wake Codex."],
      null,
    ],
    ["no agent", { flags: [none], standing: { red: none } }, ["No agent 8h"], [], null],
    [
      "an older red reason: both chips",
      { flags: [failed], standing: { red: stopped } },
      ["Run failed 50m", "Agent stopped 35m"],
      ["Woken at 14:00, without a result."],
      "Needs attention",
    ],
  ])("%s", (_, o, chips, tips, title) => {
    const view = v({ status: "in-progress", type: "spec", flags: [], deps: [], ...o });
    const h = html(
      <Header
        view={view}
        mobile={false}
        canMove
        system={null}
        now={NOW}
        set={() => {}}
        fresh={async () => null}
      />,
    );
    const shown = h.split('<span class="px-flag px-flag--').slice(1);
    const texts = shown.map((c) =>
      c
        .slice(c.indexOf(">") + 1)
        .split(/<button|<\/span><\/span>/)[0]
        .replace(/<[^>]*>/g, " ")
        .trim()
        .replace(/\s+/g, " "),
    );
    expect(texts).toEqual(chips);
    expect([...h.matchAll(/data-tip="([^"]*)"/g)].map((m) => m[1])).toEqual(tips);
    expect([...h.matchAll(/aria-label="Reason: ([^"]*)"/g)].map((m) => m[1])).toEqual(tips);
    expect(noticeFor(view)?.title ?? null).toBe(title);
    expect(h).not.toContain("The coordinator asked the foreman.");
  });
});

describe("history", () => {
  const view = v({
    history: [
      ev({ push: "aaaaaaa1" }, 5, 0),
      ev({ push: "bbbbbbb2" }, 5, 1),
      ev({ push: "ccccccc3" }, 1, 2),
    ],
  });
  test("API order reversed, never re-sorted (equal and older at)", () => {
    const s = html(<HistoryList view={view} now={0} />);
    const plain = s.replace(/<[^>]*>/g, "");
    const order = ["ccccccc", "bbbbbbb", "aaaaaaa"].map((x) => plain.indexOf(`Pushed ${x}`));
    expect(order.every((x) => x >= 0)).toBe(true);
    expect(order).toEqual([...order].sort((a, b) => a - b));
  });
  test("F5: only the ids the op inserts are copyable; a title or reason stays plain", () => {
    const titled = v({
      history: [ev({ title: { from: "Old", to: "Revert a1b2c3d and redo it_0123456789" } }, 5, 0)],
    });
    const s = html(<HistoryList view={titled} now={0} />);
    expect(s.replace(/<[^>]*>/g, "")).toContain("Title: Revert a1b2c3d and redo it_0123456789");
    expect(s).not.toContain('aria-label="Copy it_0123456789"');
    expect(s).not.toContain('aria-label="Copy a1b2c3d"');
  });
  test("limit keeps the newest; actor line with channel", () => {
    const s = html(<HistoryList view={view} now={0} limit={1} />);
    expect(s.replace(/<[^>]*>/g, "")).toContain("Pushed ccccccc");
    expect(s).not.toContain("Pushed bbbbbbb");
    expect(s).toContain("you · in the UI");
  });
});

describe("dependencies", () => {
  const deps = [
    { target: "it_aaaaaaaaaa", until: "implement", addedAt: 0 },
    { target: "it_bbbbbbbbbb", until: "merge", addedAt: 0 },
    { target: "it_cccccccccc", until: "start", addedAt: 0 },
  ] as const;
  const blocked = flag("blocked", {
    dependency: { target: "it_bbbbbbbbbb", until: "merge", abandoned: false },
  });
  const rows = (s: string) => s.split('<li class="px-dep">').slice(1);
  test("lock on the blocking target, check on Done, id only when absent from board", () => {
    const [a, b, c] = rows(html(<Dependencies deps={[...deps]} flags={[blocked]} />));
    expect(a).toContain("Store bootstrap");
    expect(a).toContain("until implement");
    expect(a).toContain('aria-label="Resolved"');
    expect(b).toContain("Engine API");
    expect(b).toContain('aria-label="Still holds"');
    expect(c).toContain('href="/items/it_cccccccccc"');
    expect(c).not.toContain("px-status");
    expect(c).not.toContain('role="img"');
    expect(c).toContain('aria-label="Copy it_cccccccccc"');
  });
  test("replaced dependency reads Replaced, dropped one reads Abandoned", () => {
    const [r, d] = rows(
      html(
        <Dependencies
          deps={[
            { target: "it_dddddddddd", until: "start", addedAt: 0 },
            { target: "it_eeeeeeeeee", until: "start", addedAt: 0 },
          ]}
          flags={[]}
        />,
      ),
    );
    expect(r).toContain('<span class="px-status px-status--abandoned">Replaced</span>');
    expect(d).toContain('<span class="px-status px-status--abandoned">Abandoned</span>');
  });
  test("no card without deps", () => expect(html(<Dependencies deps={[]} flags={[]} />)).toBe(""));
});

describe("details", () => {
  test("values", () => {
    const s = html(
      <Details
        view={v({
          type: "spec",
          agent: "claude",
          model: "opus-5.5",
          effort: "medium",
          branch: "pernix/watch",
          skips: ["qa", "pr"],
          autoApprove: ["tasks"],
          history: [ev({ created: { status: "draft", quote: null } }, 9, 0)],
        })}
        system={null}
      />,
    );
    for (const want of [
      "Claude, Opus 5.5, effort medium",
      "pernix",
      "repo-1",
      "pernix/watch",
      "QA, PR",
      `by you · <span style="white-space:nowrap;">${dayTimeText(9)}</span>`,
      "Auto Approve",
      "Auto Merge",
    ])
      expect(s).toContain(want);
  });
  test("Type is the first row, above Assignee, on desktop and phone", () => {
    for (const mobile of [false, true])
      for (const [type, label] of [
        ["task", "Task"],
        ["spec", "Spec"],
        ["spike", "Spike"],
      ] as const) {
        const s = html(<Details view={v({ type })} system={null} mobile={mobile} />);
        const value = (k: string, t: string) =>
          `<span class="px-edit"><button type="button" class="px-kv__edit" aria-label="${k}: ${t}" aria-haspopup="${mobile ? "dialog" : "menu"}" aria-expanded="false" aria-busy="false"><span class="px-kv__text">${t}</span><svg class="px-icon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M4 6 L8 10 L12 6" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path></svg></button></span>`;
        const size = type === "task" ? "Not set" : value("Size", "Not set");
        expect(s).toContain(
          `<dl class="px-kvs"><div class="px-kv"><dt class="px-kv__key">Type</dt><dd class="px-kv__val">${value("Type", label)}</dd></div><div class="px-kv"><dt class="px-kv__key">Category</dt><dd class="px-kv__val">${value("Category", "Not set")}</dd></div><div class="px-kv"><dt class="px-kv__key">Priority</dt><dd class="px-kv__val">${value("Priority", "Not set")}</dd></div><div class="px-kv"><dt class="px-kv__key">Size</dt><dd class="px-kv__val">${size}</dd></div><div class="px-kv"><dt class="px-kv__key">Assignee</dt>`,
        );
      }
  });
  test("defaults: None, Created on start, Task Approvals has Auto Merge and Auto Approve", () => {
    const s = html(<Details view={v()} system={null} />);
    expect(s).toContain("No agent");
    expect(s).toContain(">None<");
    expect(s).toContain("Created on start");
    expect(s).toContain("Auto Merge");
    expect(s).toContain("Auto Approve");
  });
  test("F10: the Project value links /projects/<key>, plain text when no key", () => {
    const sys = (projects: { key: string; name: string }[]) => ({ ...system, projects });
    const view = v({ project: "sandbox" });
    expect(
      html(<Details view={view} system={sys([{ key: "orca 1", name: "sandbox" }])} />),
    ).toContain('<a href="/projects/orca%201">sandbox</a>');
    for (const [key, href] of [
      ["a(b)", "/projects/a%28b%29"],
      [".", "/projects/%252E"],
    ])
      expect(html(<Details view={view} system={sys([{ key, name: "sandbox" }])} />)).toContain(
        `<a href="${href}">sandbox</a>`,
      );
    const plain = html(<Details view={view} system={sys([])} />);
    expect(plain).toMatch(/Project<\/dt><dd[^>]*>sandbox<\/dd>/);
    expect(plain).not.toContain("/projects/");
  });
});

describe("start, terminal gone and dag cap notices (DS4)", () => {
  const req = (restart: boolean) => ({ by: "human" as const, at: 0, restart });
  const title = (x: ItemView) => noticeFor(x)?.title ?? null;
  test("start request: Info, agent · model", () => {
    expect(noticeFor(ASSIGN.requested)).toEqual({
      tone: "info",
      title: "Start requested",
      body: "Waiting for the foreman to start Claude · Opus.",
      action: { label: "No foreman running?", href: "/settings#start-a-foreman" },
    });
    expect(title({ ...ASSIGN.requested, startRequest: req(true) })).toBe("Restart requested");
  });
  test("CL7: no model names the agent only", () =>
    expect(noticeFor(ASSIGN.noModel)?.body).toBe("Waiting for the foreman to start OpenCode."));
  test("terminal gone: Error, agent name, heartbeat time, Open History", () => {
    const n = noticeFor(ASSIGN.gone);
    expect(n?.tone).toBe("error");
    expect(n?.title).toBe("Claude's terminal is gone");
    expect(n?.body).toMatch(
      /^No heartbeat since \d\d:\d\d\. The branch and its pushed commits stay\.$/,
    );
    expect(n?.action).toEqual({ label: "Open history", href: `/items/${ASSIGN.gone.id}/history` });
  });
  test("liveness gone without the flag, and the flag without liveness, both raise it", () => {
    expect(title({ ...ASSIGN.gone, flags: [] })).toBe("Claude's terminal is gone");
    expect(title({ ...ASSIGN.gone, assignments: [] })).toBe("Claude's terminal is gone");
  });
  test("dag cap: Warning naming escalated coords (CL19, CL20)", () =>
    expect(noticeFor(dagCapped)).toEqual({
      tone: "warning",
      title: "DAG task 2 hit its rework cap.",
      body: "You or the foreman can override the limit.",
    }));
  test("order: seal > gone > attention > paused > round cap > dag cap > start request > lww", () => {
    const f = (kind: Flag["kind"], reason: Flag["reason"]) => flag(kind, reason);
    const gone = f("attention", "terminal-gone");
    const other = f("attention", "dispatch-lost");
    const paused = f("paused", "paused");
    const cap = f("waiting-foreman", { "round-cap": "code-review" });
    const dag = f("waiting-foreman", "dag-cap");
    const limits = { review: { ...v().review, rejections: 3, heldSince: 0 }, dag: dagCapped.dag };
    const none = { review: v().review, dag: undefined };
    const all = v({
      ...limits,
      type: "spec",
      seal: "mismatch",
      flags: [paused, cap, dag, other, gone],
      startRequest: req(false),
      history: [ev(lww, 1, 0)],
    });
    expect(title(all)).toBe("Tampered after sealing");
    expect(title({ ...all, seal: "match" })).toMatch(/terminal is gone$/);
    const rest = { ...all, seal: "match" as const };
    expect(title({ ...rest, flags: [paused, cap, dag, other] })).toBe("Needs attention");
    expect(title({ ...rest, flags: [cap, dag, paused] })).toBe("Paused");
    expect(title({ ...rest, flags: [dag, cap] })).toMatch(/rejection from Code Review$/);
    expect(title({ ...rest, flags: [dag], review: none.review })).toBe(
      "DAG task 2 hit its rework cap.",
    );
    expect(title({ ...rest, ...none, flags: [] })).toBe("Start requested");
    expect(title({ ...rest, ...none, flags: [], startRequest: undefined })).toBe(
      "Edited on two machines",
    );
  });
});

describe("details liveness", () => {
  test("open assignment: live dot state and liveness line", () => {
    const s = html(<Details view={ASSIGN.blocked} system={null} />);
    expect(s).toContain("px-agent__dot--blocked");
    expect(s).toContain("blocked · ");
    expect(s).not.toContain("term_8ca9cf · ");
  });
  test("no open assignment: no line, no dot", () => {
    const s = html(
      <Details
        view={{
          ...ASSIGN.blocked,
          assignments: [{ ...assignment(), end: { at: 0, reason: "done", cause: null } }],
        }}
        system={null}
      />,
    );
    expect(s).not.toContain("px-agent__dot");
    expect(s).not.toContain("term_8ca9cf · ");
  });
});

describe("stage card", () => {
  test("In Progress: Implementation with last push and next stage", () => {
    const view = v({
      agent: "claude",
      head: "4e1b9c0ffff",
      history: [ev({ push: "4e1b9c0ffff" }, 0, 0)],
    });
    const s = html(<StageCard view={view} now={6 * 60_000} />);
    expect(s).toContain("Implementation");
    expect(s.replace(/<[^>]*>/g, "")).toContain("4e1b9c0 · 6m ago");
    expect(s).toContain('aria-label="Copy 4e1b9c0ffff"');
    expect(s).toContain("Code Review by an agent other than Claude.");
  });
  test("next stage follows skips", () => {
    expect(nextStageText(v({ skips: ["code-review"] }))).toBe("QA");
    expect(nextStageText(v({ skips: ["code-review", "qa", "pr"] }))).toBe("Done");
  });
  test("PR: number, CI row, conflict, merged and cleanup", () => {
    const s = html(
      <StageCard
        view={v({ status: "pr", pr: pr({ ci: "green", conflict: true, merged: "a91c3e2ff" }) })}
        now={0}
      />,
    );
    for (const want of [
      "Pull request #41",
      ">No checks<",
      ">PASS<",
      "Conflict",
      "a91c3e2",
      "Cleanup",
      ">Running<",
    ])
      expect(s).toContain(want);
  });
  test("PR: a merge pernixd tries again waits for GitHub (it_abec27b9b0)", () => {
    const view = v({ status: "pr", pr: pr({ ci: "green" }) });
    expect(html(<StageCard view={view} now={0} />)).toContain("Ready to merge");
    const s = html(<StageCard view={{ ...view, mergeWaiting: 0 }} now={0} />);
    expect(s).toContain("Merge waiting for GitHub");
    expect(s).not.toContain("Ready to merge");
  });
  test("PR: one row per check, name links only when href", () => {
    const s = html(
      <StageCard
        view={v({
          status: "pr",
          pr: pr({
            checks: [
              { name: "lint", state: "pass", at: 0, url: "https://ci.example.test/lint" },
              { name: "unit", state: "fail", at: 0, url: "http://ci.example.test/unit" },
            ],
          }),
        })}
        now={0}
      />,
    );
    expect(s).toContain(
      '<a href="https://ci.example.test/lint" target="_blank" rel="noopener noreferrer">lint</a>',
    );
    expect(s).toContain('<span class="px-check-row__name">unit</span>');
    expect(s).not.toContain("http://ci.example.test/unit");
    expect(s).not.toContain(">CI<");
  });
  test("Specifying, Code Review, QA: the stages part (skeleton until its chunk loads)", () => {
    for (const status of ["specifying", "code-review", "qa"] as const)
      expect(html(<StageCard view={v({ status })} now={0} />)).toContain('aria-busy="true"');
  });
  test("other statuses: none", () => {
    for (const status of ["draft", "planned", "done"] as const)
      expect(html(<StageCard view={v({ status })} now={0} />)).toBe("");
  });
});

describe("page states", () => {
  test("not found", () => {
    state.fail = {
      type: "api",
      status: 404,
      error: { kind: "not-found", message: "", detail: {} } as never,
    };
    const s = html(<ItemPage params={{ id: ID }} />);
    expect(s).toContain("Item not found");
    expect(s).toContain(`There is no item <span class="px-copyable">${ID}`);
    expect(s).toContain("Go to board");
  });
  test("other failure: Can't load this item + Retry", () => {
    state.fail = { type: "network" };
    const s = html(<ItemPage params={{ id: ID }} />);
    expect(s).toContain("Can't load this item</h2>");
    expect(s).toContain("Retry");
  });
  test("ItemRoute: ItemSkeleton before the chunk resolves", () => {
    const s = html(<ItemRoute params={{ id: ID }} />);
    expect(s).toContain('aria-busy="true"');
    expect(s).toContain(`>${ID}</h1>`);
  });
  test("loading: skeleton", () => {
    expect(html(<ItemPage params={{ id: ID }} />)).toContain('aria-busy="true"');
  });
  test("loaded: description HTML as returned, tabs, history tab", () => {
    state.view = v({
      descriptionHtml: "<p>Hi <em>there</em></p>",
      history: [ev({ push: "abcdef12" }, 0, 0)],
    });
    const s = html(<ItemPage params={{ id: ID }} />);
    expect(s).toContain("<p>Hi <em>there</em></p>");
    expect(s).toContain("Recent history");
    expect(s).toContain('aria-current="page"><span class="px-tabs__label">Overview');
    const h = html(<ItemPage params={{ id: ID, tab: "history" }} />);
    expect(h).toContain('aria-current="page"><span class="px-tabs__label">History');
    expect(h).not.toContain("Recent history");
  });
  const labels = (s: string) => [...s.matchAll(/px-tabs__label">([A-Za-z]+)/g)].map((m) => m[1]);
  const active = (s: string) =>
    s.match(/aria-current="page"><span class="px-tabs__label">(\w+)/)?.[1];
  const doc = {
    gate: "draft",
    current: null,
    submittedAt: null,
    approval: null,
    changesOn: null,
  } as const;
  const spec = () => v({ type: "spec", docs: [doc, doc, doc, doc] });
  test("desktop tabs: Overview, Threads, Reports, History, Assignments for Task; Docs for Spec; counts", () => {
    state.view = v({ threads: [] });
    const s = html(<ItemPage params={{ id: ID }} />);
    expect(labels(s)).toEqual(["Overview", "Threads", "Reports", "History", "Assignments"]);
    expect(s).toContain('px-tabs__label">Assignments<span class="px-tabs__count">0</span>');
    expect(s).toContain(`href="/items/${ID}/assignments"`);
    expect(s).toContain('px-tabs__label">Threads<span class="px-tabs__count">0</span>');
    expect(s).toContain('px-tabs__label">Reports<span class="px-tabs__count">0</span>');
    expect(s).toContain(`href="/items/${ID}/threads"`);
    expect(s).toContain(`href="/items/${ID}/reports"`);
    expect(s).toContain('aria-busy="true"');
    const docs = spec().docs;
    state.view = v({ docs, needsQa: false });
    expect(labels(html(<ItemPage params={{ id: ID }} />))).not.toContain("Docs");
    state.view = v({ docs, needsQa: true });
    expect(labels(html(<ItemPage params={{ id: ID }} />))).toContain("Docs");
    state.view = spec();
    expect(labels(html(<ItemPage params={{ id: ID }} />))).toEqual([
      "Overview",
      "Docs",
      "Threads",
      "Reports",
      "History",
      "Assignments",
    ]);
  });
  test("mobile tabs: same list as desktop; History and Assignments show their panel", () => {
    vi.stubGlobal("matchMedia", () => ({
      matches: true,
      addEventListener() {},
      removeEventListener() {},
    }));
    try {
      state.view = v();
      const s = html(<ItemPage params={{ id: ID }} />);
      expect(labels(s)).toEqual(["Overview", "Threads", "Reports", "History", "Assignments"]);
      expect(s).toContain("px-tabs--touch");
      expect(s).toContain('px-panel__title">Details');
      const h = html(<ItemPage params={{ id: ID, tab: "history" }} />);
      expect(active(h)).toBe("History");
      expect(h).toContain("px-hist");
      expect(h).not.toContain('px-panel__title">Details');
      const a = html(<ItemPage params={{ id: ID, tab: "assignments" }} />);
      expect(active(a)).toBe("Assignments");
      expect(a).toContain('aria-busy="true"');
      expect(a).not.toContain('px-panel__title">Details');
      state.view = spec();
      expect(labels(html(<ItemPage params={{ id: ID }} />))).toEqual([
        "Overview",
        "Docs",
        "Threads",
        "Reports",
        "History",
        "Assignments",
      ]);
    } finally {
      vi.unstubAllGlobals();
    }
  });
  test("Reports count is reportCount(view)", () => {
    const attachments = (["qa-run", "qa-case-review", "file"] as const).map((kind, i) =>
      attachment({ id: `at_000000000${i}`, kind }),
    );
    state.view = v({ attachments });
    expect(html(<ItemPage params={{ id: ID }} />)).toContain(
      'px-tabs__label">Reports<span class="px-tabs__count">2</span>',
    );
  });
  test("tab routes: Threads, Docs and Reports show their lazy panel, not Overview", () => {
    state.view = spec();
    for (const tab of ["threads", "docs", "reports"]) {
      const s = html(<ItemPage params={{ id: ID, tab }} />);
      expect(active(s)).toBe(tab[0].toUpperCase() + tab.slice(1));
      expect(s).toContain('aria-busy="true"');
      expect(s).not.toContain("Recent history");
    }
  });
  test("annotation view: lazy main; Docs active for a spec doc, else Overview", () => {
    const doc = attachment({ id: "at_00000000d0", kind: { "spec-doc": "design" } });
    const file = attachment({ id: "at_00000000f0" });
    state.view = { ...spec(), attachments: [doc, file] };
    const d = html(<ItemPage params={{ id: ID, at: doc.id }} />);
    expect(active(d)).toBe("Docs");
    expect(d).toContain('aria-busy="true"');
    expect(active(html(<ItemPage params={{ id: ID, at: file.id }} />))).toBe("Overview");
  });
});

describe("approvals", () => {
  test("ItemPage hands Details useItem's fresh(), the re-read for a 200 with itemView null", async () => {
    state.view = v({ writable: true, status: "planned" });
    let details: { fresh?(): Promise<unknown> } | undefined;
    const prev = options.vnode;
    options.vnode = (n) => {
      if (n.type === Details) details = n.props as unknown as typeof details;
      prev?.(n);
    };
    try {
      html(<ItemPage params={{ id: ID }} />);
    } finally {
      options.vnode = prev;
    }
    await details?.fresh?.();
    expect(fresh).toHaveBeenCalledTimes(1);
  });
});

describe("tampered notice", () => {
  test("body names the files; Show changes prefetches, its chunk loads only on the gesture", async () => {
    const { changes } = await import("./panels");
    const load = vi.spyOn(changes, "load").mockResolvedValue({ ShowChanges: () => <span /> });
    const prefetchSpy = vi.spyOn(changes, "prefetch").mockImplementation(() => {});
    const view = tamperedItem(ID, [
      { path: "item.md", change: "changed" },
      { path: "shot.png", change: "added" },
    ]);
    state.view = view;
    const n = noticeFor(view);
    expect(n?.body).toBe("2 files differ from the seal: item.md, shot.png.");
    expect(n?.action).toEqual({ label: "Show changes", changes: true });
    let btn: { onClick(): void; onPointerEnter(): void; onFocus(): void } | undefined;
    const prev = options.vnode;
    options.vnode = (x) => {
      if ((x.props as { children?: unknown }).children === "Show changes")
        btn = x.props as unknown as typeof btn;
      prev?.(x);
    };
    let s: string;
    try {
      s = html(<ItemPage params={{ id: ID }} />);
    } finally {
      options.vnode = prev;
      state.view = null;
    }
    expect(s).toContain("2 files differ from the seal: item.md, shot.png.");
    expect(s).toMatch(/px-btn--secondary px-btn--sm"[^>]*>Show changes</);
    expect(load).not.toHaveBeenCalled();
    btn?.onPointerEnter();
    btn?.onFocus();
    expect(prefetchSpy).toHaveBeenCalledTimes(2);
    btn?.onClick();
    expect(load).toHaveBeenCalledOnce();
    load.mockRestore();
    prefetchSpy.mockRestore();
  });
  test("no tampered list: no action", () =>
    expect(noticeFor(v({ seal: "mismatch" }))?.action).toBeUndefined());
});

describe("lazy parts", () => {
  test("load is memoised, a rejection clears the memo, prefetch runs once and swallows failure", async () => {
    const { part } = await import("./panels");
    const imp = vi
      .fn()
      .mockRejectedValueOnce(new Error("chunk"))
      .mockResolvedValue({ X: () => null });
    const p = part("X", imp);
    p.prefetch();
    p.prefetch();
    expect(imp).toHaveBeenCalledTimes(1);
    await Promise.resolve();
    await Promise.resolve();
    const mod = await p.load();
    expect(imp).toHaveBeenCalledTimes(2);
    expect(await p.load()).toBe(mod);
    expect(imp).toHaveBeenCalledTimes(2);
  });
});

test("G2: the commit in a paused notice and the target in a dependency notice are copyable", () => {
  const sha = "4e1b9c0aa11ce5f0";
  const a = {
    end: null,
    pause: { at: 0, sha, note: null },
  } as unknown as ItemView["assignments"][number];
  const paused = noticeFor(v({ flags: [flag("paused", "paused")], assignments: [a] }))?.body;
  expect(renderToString(<span>{paused}</span>)).toContain(`aria-label="Copy ${sha}"`);
  const T = "it_e2d94a0c6b";
  const dep = { dependency: { target: T, until: "implement", abandoned: false } } as FlagReason;
  const blocked = noticeFor(v({ flags: [flag("attention", dep)] }))?.body;
  expect(renderToString(<span>{blocked}</span>)).toContain(`aria-label="Copy ${T}"`);
});

describe("project pause notice (R6.4)", () => {
  const pause = {
    project: "pernix",
    name: "Pernix",
    reason: "release",
    by: "human" as const,
    at: 0,
  };
  const paused = () => {
    live.board = { ...board, pauses: [pause], restart: [] } as unknown as Board;
  };
  test("an assignment pause shows the project banner only", () => {
    paused();
    const a = { end: null, pause: { at: 0, sha: "4e1b9c0aa11ce5", note: null } };
    const s = html(
      <Notice
        view={v({
          project: "pernix",
          flags: [flag("paused", "paused")],
          assignments: [a as unknown as ItemView["assignments"][number]],
        })}
        mobile={false}
      />,
    );
    expect(s.match(/class="px-banner /g)).toHaveLength(1);
    expect(s).toContain("Agents paused in Pernix");
    expect(s).toContain("The agent on this item waits until you resume.");
    expect(s).toContain("All agents are waiting. You can restart now.");
    expect(s).toContain('aria-label="Resume agents"');
    expect(s).not.toContain("Last pushed");
  });
  test("the header keeps the chips of the start request and the failure", () => {
    paused();
    const view = {
      ...ASSIGN.requested,
      project: "pernix",
      flags: [flag("attention", "no-heartbeat"), flag("waiting-foreman", "start-requested")],
    };
    expect(noticeFor(view, undefined, live.board)?.title).toBe("Agents paused in Pernix");
    const s = html(
      <Header
        view={view}
        mobile={false}
        canMove
        system={null}
        now={0}
        set={() => {}}
        fresh={async () => null}
      />,
    );
    expect(s).toContain('aria-label="Reason: The foreman has to start the agent."');
    expect(s).toContain("No sign of life");
  });
});
