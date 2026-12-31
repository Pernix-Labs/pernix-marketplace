import { describe, expect, test } from "vitest";
import { assignment, item, merging, movesFor, tamperedItem } from "../../e2e/fake/fixtures";
import type {
  ActorView,
  AgentWait,
  DocKind,
  DocState,
  Flag,
  FlagReason,
  ItemView,
  PostView,
  PrState,
  Status,
  ThreadView,
} from "../api";
import { type MainOpts, mainAction } from "./mainAction";

const ID = "it_0123456789";
const WAIT = "Waits until it_1111111111 is Done.";
const OFFLINE = "Orca is offline.";
const NO_OPTS: MainOpts = { canMove: true, planned: false, held: undefined, offline: undefined };

const KINDS: DocKind[] = ["requirements", "design", "test-cases", "tasks"];
const IDLE: DocState = {
  gate: "draft",
  current: null,
  submittedAt: null,
  approval: null,
  changesOn: null,
};
const pending = (pend: Partial<Record<DocKind, number>>): ItemView["docs"] =>
  KINDS.map(
    (k): DocState =>
      pend[k] === undefined
        ? IDLE
        : { ...IDLE, gate: "pending-review", current: "at_1", submittedAt: pend[k] ?? null },
  ) as ItemView["docs"];

const human: ActorView = "human";
const agent: ActorView = {
  agent: { handle: "term_1", agent: "claude", model: "opus", foreman: false },
};
const post = (author: ActorView, needsReply: boolean, at: number, id: string): PostView => ({
  id,
  author,
  at,
  body: "",
  bodyHtml: "<p>x</p>",
  needsReply,
  images: [],
  cites: [],
});
const asking = (id: string, at: number, title = `Thread ${id}`): ThreadView => ({
  id,
  openedBy: human,
  at: 0,
  state: "open",
  title,
  posts: [post(agent, true, at, `${id}-q`)],
});

const flag = (kind: Flag["kind"], reason: FlagReason, raisedAt = 0): Flag => ({
  kind,
  reason,
  raisedAt,
});

const base = (o: Partial<ItemView> = {}): ItemView => ({
  ...item(ID),
  status: "in-progress" as Status,
  assignee: "none",
  ...o,
});

type Doing = { id: string; label: string; disabled?: string };
const every = (r: ReturnType<typeof mainAction>): string[] => [
  ...(r.main ? [r.main.label] : []),
  ...r.waiting.flatMap((w) => (w.action ? [w.action.label] : [])),
  ...r.menu.steps.map((d: Doing) => d.label),
  ...r.menu.item.map((d: Doing) => d.label),
  ...r.menu.rare.map((d: Doing) => d.label),
];

describe("mainAction: what waits, the main action, the menu", () => {
  test("the oldest waiting thing with an action is main: a thread older than a doc", () => {
    const v = base({ threads: [asking("t1", 3)], docs: pending({ design: 5 }) });
    const r = mainAction(v, NO_OPTS);
    expect(r.main?.id).toBe("thread");
    expect(r.main?.label).toBe("Open thread");
    expect(r.waiting.map((w) => w.what)).toEqual(["thread", "doc"]);
  });

  test("the oldest waiting thing is main: a doc older than a thread", () => {
    const v = base({ threads: [asking("t1", 7)], docs: pending({ design: 2 }) });
    const r = mainAction(v, NO_OPTS);
    expect(r.main?.label).toBe("Review design");
    expect(r.main?.doc).toBe("design");
  });

  test("two threads: the older is main, the list has both, oldest first", () => {
    const v = base({ threads: [asking("t1", 7), asking("t2", 4)] });
    const r = mainAction(v, NO_OPTS);
    expect(r.main?.thread).toBe("t2");
    expect(r.waiting.map((w) => w.action?.thread)).toEqual(["t2", "t1"]);
  });

  test("a resolved thread waits for nothing", () => {
    const v = base({
      threads: [{ ...asking("t1", 3), state: { resolved: { by: human, at: 4, note: null } } }],
    });
    expect(mainAction(v, NO_OPTS)).toMatchObject({ main: null, waiting: [] });
  });

  test("a doc the foreman approves is never main, and its step sits in the menu", () => {
    const v = base({
      autoApprove: ["design"],
      docs: pending({ design: 5 }),
      flags: [flag("waiting-foreman", { "doc-approval": "design" })],
    });
    const r = mainAction(v, NO_OPTS);
    expect(r.main).toBeNull();
    expect(r.waiting).toEqual([]);
    expect(r.menu.steps.map((d: Doing) => d.label)).toContain("Review design");
  });

  test("failure beside a wait: the wait is main, Request restart is first in the menu", () => {
    const v = base({
      threads: [asking("t1", 3)],
      flags: [flag("attention", "dispatch-failed")],
    });
    const r = mainAction(v, NO_OPTS);
    expect(r.main?.label).toBe("Open thread");
    expect(r.menu.steps[0]?.id).toBe("restart");
  });

  test("a restart with no wait is main", () => {
    const v = base({ flags: [flag("attention", "dispatch-failed")] });
    expect(mainAction(v, NO_OPTS).main?.label).toBe("Request restart");
  });

  test("a terminal wait is in the list and never main", () => {
    const wait: AgentWait = {
      role: "architect",
      agent: "claude",
      kind: "permission",
      since: 2,
      terminal: "term_3f1c9a2e-0000-4000-8000-000000000001",
    };
    const r = mainAction(base({ waits: [wait] }), NO_OPTS);
    expect(r.main).toBeNull();
    expect(r.waiting).toHaveLength(1);
    expect(r.waiting[0]?.what).toBe("terminal");
    expect(r.waiting[0]?.action).toBeUndefined();
  });

  test("a terminal wait older than a thread: the thread is main, the terminal stands first", () => {
    const wait: AgentWait = {
      role: "architect",
      agent: "claude",
      kind: "permission",
      since: 1,
      terminal: "term_3f1c9a2e-0000-4000-8000-000000000001",
    };
    const r = mainAction(base({ waits: [wait], threads: [asking("t1", 3)] }), NO_OPTS);
    expect(r.waiting.map((w) => w.what)).toEqual(["terminal", "thread"]);
    expect(r.main?.label).toBe("Open thread");
  });

  test("a held start is not main; the menu has Start with its reason", () => {
    const v = base({ status: "planned", assignee: "none" });
    const r = mainAction(v, { ...NO_OPTS, planned: true, held: WAIT });
    expect(r.main).toBeNull();
    expect(r.menu.steps).toContainEqual({ id: "start", label: "Start", disabled: WAIT });
  });

  test("an offline start stays main, disabled", () => {
    const v = base({ status: "planned", assignee: "none" });
    const r = mainAction(v, { ...NO_OPTS, planned: true, offline: OFFLINE });
    expect(r.main).toEqual({ id: "start", label: "Start", disabled: OFFLINE });
  });

  test("offline disables only what today's buttons disable: links and Approve merge stay on", () => {
    const off = { ...NO_OPTS, canMove: false, offline: OFFLINE };
    const failed = flag("attention", "dispatch-failed");
    const mains: [Partial<ItemView>, string, string | undefined][] = [
      [{ threads: [asking("t1", 3)] }, "Open thread", undefined],
      [{ docs: pending({ design: 5 }) }, "Review design", undefined],
      [{ flags: [flag("attention", "ci-auth")] }, "Open system", undefined],
      [{ flags: [failed] }, "Request restart", OFFLINE],
    ];
    for (const [o, label, disabled] of mains) {
      const { main } = mainAction(base(o), off);
      expect([main?.label, main?.disabled]).toEqual([label, disabled]);
    }
    const rare = mainAction(base({ flags: [failed] }), off).menu.rare;
    expect(rare.find((d) => d.id === "drop")?.disabled).toBe(OFFLINE);
  });

  test("Open system: main for ci-auth, in the menu for ci-stalled", () => {
    const auth = mainAction(base({ flags: [flag("attention", "ci-auth")] }), NO_OPTS);
    expect(auth.main?.id).toBe("system");
    expect(auth.menu.steps).toEqual([]);
    const stalled = mainAction(base({ flags: [flag("attention", "ci-stalled")] }), NO_OPTS);
    expect(stalled.main).toBeNull();
    expect(stalled.menu.steps).toEqual([{ id: "system", label: "Open system" }]);
  });

  test("Drop assignment is enabled, and says what it does only where no restart is possible", () => {
    const dropIn = (status: Status) =>
      mainAction(
        base({ status, flags: [flag("attention", "dispatch-failed")] }),
        NO_OPTS,
      ).menu.rare.find((d) => d.id === "drop");
    expect(dropIn("code-review")).toEqual({
      id: "drop",
      label: "Drop assignment",
      helper: "To start again from Planned. The branch and any open pull request stay.",
    });
    expect(dropIn("in-progress")).toEqual({ id: "drop", label: "Drop assignment" });
  });

  test("a terminal wait known only from its flag is in the list, since the flag", () => {
    const expert = flag("waiting-human", { "expert-waiting": "cs_0123456789" }, 4);
    const blocked = flag("waiting-human", "agent-blocked", 4);
    const wait: AgentWait = {
      role: "expert",
      name: "DBA",
      agent: "claude",
      kind: "permission",
      since: 2,
      terminal: "term_3f1c9a2e-0000-4000-8000-000000000001",
    };
    const list = (o: Partial<ItemView>) => mainAction(base(o), NO_OPTS).waiting;
    const own = { what: "terminal", since: 2, text: "DBA waits for your permission" };
    const agentWaits = { what: "terminal", since: 4, text: "The agent waits for your answer" };
    expect(list({ flags: [blocked] })).toEqual([agentWaits]);
    expect(list({ flags: [expert] })).toEqual([
      { what: "terminal", since: 4, text: "An expert waits for your answer" },
    ]);
    expect(mainAction(base({ flags: [expert] }), { ...NO_OPTS, expert: "Dana" }).waiting).toEqual([
      { what: "terminal", since: 4, text: "Dana waits for your answer" },
    ]);
    expect(list({ flags: [expert], waits: [wait] })).toEqual([own]);
    expect(list({ flags: [blocked], waits: [wait] })).toEqual([own, agentWaits]);
  });

  test("a Draft with planned allowed: Move to Planned is main", () => {
    const v = base({ status: "draft", moves: movesFor("draft") });
    expect(mainAction(v, { ...NO_OPTS, planned: true }).main?.label).toBe("Move to Planned");
    expect(mainAction(v, { ...NO_OPTS, planned: false }).main).toBeNull();
  });

  test("a Done item has no main action", () => {
    const r = mainAction(base({ status: "done", writable: false }), NO_OPTS);
    expect(r.main).toBeNull();
    expect(r.menu).toEqual({ steps: [], item: [], rare: [] });
  });

  test.each(["done", "abandoned"] as const)(
    "nothing waits on a closed item, whatever is left open on it: %s",
    (status) => {
      const wait: AgentWait = {
        role: "architect",
        agent: "claude",
        kind: "permission",
        since: 2,
        terminal: "term_3f1c9a2e-0000-4000-8000-000000000001",
      };
      const none = { main: null, waiting: [], menu: { steps: [], item: [], rare: [] } };
      const left: Partial<ItemView>[] = [
        { docs: pending({ design: 5 }) },
        { threads: [asking("t1", 3)] },
        { docs: pending({ design: 5 }), threads: [asking("t1", 3)], waits: [wait] },
      ];
      for (const o of left) expect(mainAction(base({ status, ...o }), NO_OPTS)).toEqual(none);
    },
  );
});

const F6: [string, () => { v: ItemView; o?: Partial<MainOpts> }][] = [
  ["Review design", () => ({ v: base({ docs: pending({ design: 5 }) }) })],
  [
    "Approve merge",
    () => ({
      v: base({
        status: "pr",
        pr: { ...(merging.pr as PrState), merged: null },
        flags: [flag("waiting-human", "merge-permission")],
      }),
    }),
  ],
  ["Open thread", () => ({ v: base({ threads: [asking("t1", 1)] }) })],
  ["Open system", () => ({ v: base({ flags: [flag("attention", "ci-auth")] }) })],
  ["Open system", () => ({ v: base({ flags: [flag("attention", "ci-stalled")] }) })],
  ["Start", () => ({ v: base({ status: "planned" }), o: { planned: true, held: WAIT } })],
  ["Request restart", () => ({ v: base({ flags: [flag("attention", "dispatch-failed")] }) })],
  [
    "Choose agent",
    () => ({
      v: base({
        status: "draft",
        moves: movesFor("draft").map((m) =>
          m.to === "planned"
            ? {
                ...m,
                verdict: {
                  rejected: {
                    error: {
                      preconditions: {
                        row: "T5",
                        checked: ["agent-set"],
                        failed: ["agent-set"],
                        primary: "agent-missing",
                      },
                    },
                    needs: {
                      reason: false,
                      quote: false,
                      override: false,
                      confirmDrop: false,
                      supersededBy: false,
                      prRef: false,
                    },
                  },
                },
              }
            : m,
        ) as ItemView["moves"],
      }),
    }),
  ],
  [
    "Move to Planned",
    () => ({ v: base({ status: "draft", moves: movesFor("draft") }), o: { planned: true } }),
  ],
  ["Move to…", () => ({ v: base() })],
  ["Edit", () => ({ v: base() })],
  [
    "Open PR",
    () => ({ v: base({ status: "pr", pr: merging.pr, prUrl: "https://github.com/o/r/pull/42" }) }),
  ],
  [
    "Drop assignment",
    () => ({
      v: base({ flags: [flag("attention", "dispatch-failed")], assignments: [assignment()] }),
    }),
  ],
  [
    "Take back merge approval",
    () => ({
      v: base({ status: "pr", pr: { ...(merging.pr as PrState), permission: "human" as never } }),
    }),
  ],
  [
    "Override",
    () => ({
      v: base({
        review: { ...item(ID).review, rejections: 3, heldSince: 0 },
        flags: [flag("waiting-foreman", { "round-cap": "code-review" })],
      }),
    }),
  ],
  ["Restore sealed version", () => ({ v: tamperedItem(ID) })],
];

describe("mainAction: every action of requirements F6 is in main, a waiting entry or the menu", () => {
  test.each(F6)("%s", (label, make) => {
    const { v, o } = make();
    const r = mainAction(v, { ...NO_OPTS, ...o });
    expect(every(r)).toContain(label);
  });
});
