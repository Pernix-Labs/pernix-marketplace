import { renderToString } from "preact-render-to-string";
import { afterEach, describe, expect, test, vi } from "vitest";
import { assignment, item, merging, movesFor, tamperedItem } from "../../e2e/fake/fixtures";
import type {
  AgentWait,
  DagCoordView,
  Flag,
  FlagReason,
  ItemType,
  ItemView,
  PrState,
  Stage,
  Status,
} from "../api";
import { itemAssigned } from "../assign/model";
import { sortedFlags, standingChip } from "../board/Card";
import { hhmm } from "../time";

const live = vi.hoisted(() => ({ board: null as unknown }));
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: true, system: null, board: live.board }),
  useBoard: () => null,
}));
const { doingsOf, Header } = await import("./Header");
const { Notice } = await import("./Notice");
const { Details } = await import("./Details");
const { chipInfo, draftInfo, foremanSteps, topLabel } = await import("./chips");

/** `merged` stays on an item moved back; `skipped`: the stage the reason is about is skipped. */
type Cond = "" | "merged" | "skipped";
type Tag<T> = T extends string ? T : keyof T;
type Name =
  | Exclude<Tag<FlagReason>, "dependency" | "doc-approval" | "round-cap">
  | `dependency ${"start" | "implement" | "merge"}${"" | " abandoned"}`
  | `doc-approval ${"design" | "test-cases"}`
  | `round-cap ${"code-review" | "qa"}`;

const ST: ItemType[] = ["spec", "task"];
const ALL: ItemType[] = ["spec", "task", "spike"];
const IDLE: Status[] = ["draft", "planned"];
const WORK: Status[] = ["in-progress", "code-review", "qa", "pr"];
const OPEN: Status[] = [...IDLE, "specifying", ...WORK];
const ACTIVE: Status[] = ["specifying", ...WORK];
const PR: Status[] = ["pr"];

const has = (t: ItemType, s: Status) =>
  t === "spec" || (s !== "specifying" && (t === "task" || IDLE.includes(s) || s === "in-progress"));

/** Where flags.rs or the engine raises each reason. `live`: only while the linked pull request is unmerged. */
type Raise = { kind: Flag["kind"]; on: Status[]; types: ItemType[]; live?: true; skip?: true };
const dep = (on: (t: ItemType) => Status[], skip?: true): Raise[] =>
  ALL.map((t) => ({ kind: "blocked", on: on(t), types: [t], skip }));
const startDep = dep(() => IDLE);
const implementDep = dep((t) => (t === "spec" ? ["specifying"] : IDLE));
const mergeDep = dep(() => WORK, true);
const one = (kind: Flag["kind"], on: Status[], types: ItemType[], o: Partial<Raise> = {}) => [
  { kind, on, types, ...o },
];
const RAISED: Record<Name, Raise[]> = {
  "dependency start": startDep,
  "dependency start abandoned": startDep,
  "dependency implement": implementDep,
  "dependency implement abandoned": implementDep,
  "dependency merge": mergeDep,
  "dependency merge abandoned": mergeDep,
  capacity: one("blocked", ["planned"], ALL),
  "doc-approval design": one("waiting-human", OPEN, ["spec"]),
  "doc-approval test-cases": [
    ...one("waiting-human", OPEN, ST, { skip: true }),
    // In Auto Approve the foreman approves; flags.rs raises it without a look at skips.
    ...one("waiting-foreman", OPEN, ST, { skip: true }),
  ],
  "thread-turn": one("waiting-human", OPEN, ALL),
  "merge-permission": one("waiting-human", PR, ST),
  proposal: one("waiting-human", ["draft"], ALL),
  "agent-blocked": one("waiting-human", ACTIVE, ALL),
  "pr-verdict": one("waiting-foreman", PR, ST),
  "round-cap code-review": one("waiting-foreman", OPEN, ALL, { skip: true }),
  "round-cap qa": one("waiting-foreman", OPEN, ALL, { skip: true }),
  "qa-env": one("waiting-foreman", ["qa"], ST),
  "dispatch-failed": one("attention", ACTIVE, ALL),
  "dispatch-lost": one("attention", ACTIVE, ALL),
  "terminal-gone": one("attention", ACTIVE, ALL),
  "no-heartbeat": one("attention", ACTIVE, ALL),
  paused: one("paused", ACTIVE, ALL),
  "seal-mismatch": one("tampered", ["done", "abandoned"], ALL),
  "start-requested": one("waiting-foreman", ["planned", "specifying", "in-progress"], ALL),
  "dag-cap": [
    ...one("waiting-foreman", [...IDLE, "specifying", "in-progress"], ["spec"]),
    ...one("waiting-foreman", OPEN, ["task", "spike"]),
  ],
  "pr-conflict": one("attention", WORK, ALL, { live: true }),
  "merge-refused": one("attention", PR, ST, { live: true }),
  "spike-review": one("waiting-foreman", [...IDLE, "in-progress"], ["spike"]),
  "ci-auth": one("attention", WORK, ALL, { live: true }),
  "ci-stalled": one("attention", WORK, ALL, { live: true }),
  "agent-unreachable": one("attention", ACTIVE, ALL),
  "expert-waiting": one("waiting-human", OPEN, ALL),
  "agent-stopped": one("attention", ACTIVE, ALL),
  "no-agent": one("attention", ACTIVE, ALL),
  asked: one("waiting-foreman", ACTIVE, ALL),
  // On a Spec or Task the item header says it: "pr-verdict" has that row.
  close: one("waiting-foreman", ["in-progress"], ["spike"]),
};

type Cell = { name: Name; kind: Flag["kind"]; type: ItemType; status: Status; cond: Cond };
const cells = (Object.keys(RAISED) as Name[]).flatMap((name) =>
  RAISED[name].flatMap((r) =>
    r.types.flatMap((type) =>
      r.on
        .filter((s) => s === "done" || s === "abandoned" || has(type, s))
        .flatMap((status) => {
          const closed = status === "done" || status === "abandoned";
          const conds: Cond[] = type === "spike" ? [r.skip ? "skipped" : ""] : [""];
          if (type !== "spike" && !r.live && !closed) conds.push("merged");
          if (type !== "spike" && r.skip && !(name.startsWith("dependency") && status === "pr"))
            conds.push("skipped");
          return conds.map((cond): Cell => ({ name, kind: r.kind, type, status, cond }));
        }),
    ),
  ),
);

type Act =
  | "Start"
  | "Request restart"
  | "Drop assignment"
  | "Approve merge"
  | "Override"
  | "Cancel request"
  | "Accept report"
  | "Move to Planned"
  | "Restore sealed version"
  | "Review design"
  | "Review test cases"
  | "Open thread"
  | "Open assignments"
  | "Open system";
const ACCEPTS: Record<Act, (c: Cell) => boolean> = {
  Start: (c) =>
    c.status === "planned" && !c.name.startsWith("dependency") && c.name !== "start-requested",
  "Request restart": (c) =>
    (c.status === "specifying" || c.status === "in-progress") && c.name !== "start-requested",
  // T16 also accepts it after a merge, where it sends merged work back: never offered there.
  "Drop assignment": (c) => ACTIVE.includes(c.status) && c.cond !== "merged",
  "Approve merge": (c) => c.status === "pr" && c.cond !== "merged",
  Override: (c) =>
    c.name === "dag-cap"
      ? c.type === "spec" && c.status === "in-progress"
      : c.name.startsWith("round-cap") &&
        c.cond !== "skipped" &&
        !(c.status === "pr" && c.cond === "merged"),
  "Cancel request": (c) => c.name === "start-requested",
  "Accept report": (c) => c.name === "spike-review" && c.status === "in-progress",
  "Move to Planned": (c) => c.status === "draft",
  "Restore sealed version": (c) => c.name === "seal-mismatch",
  "Review design": () => true,
  "Review test cases": (c) => c.cond !== "skipped",
  "Open thread": () => true,
  "Open assignments": () => true,
  "Open system": () => true,
};

const X = "it_1111111111";
const NO_HOLD = "This limit no longer holds the item.";
const canRestart = (c: Cell) => ACCEPTS["Request restart"](c);
const closed = (c: Cell) => c.status === "pr" && c.cond === "merged";
/** `text`: what the notice says; without it only the chip and its tooltip (`CHIP`) say the reason. */
type Say = { text?: string; acts?: Act[] };
// A run failure's sentence is its chip's tooltip (CHIP), so only its buttons are checked here.
const run = (c: Cell): Say => {
  const acts: Act[] = canRestart(c) ? ["Request restart"] : [];
  if (c.cond !== "merged") acts.push("Drop assignment");
  return { acts };
};
const idleMerge = (c: Cell) => c.cond === "skipped" || closed(c);
const round = (title: string) => (c: Cell) =>
  ACCEPTS.Override(c)
    ? {
        text: `${title}|You or the foreman can override it with a reason.`,
        acts: ["Override" as const],
      }
    : { text: `${title}|${NO_HOLD}` };

const SAYS: Record<Name, (c: Cell) => Say> = {
  "dependency start": () => ({}),
  "dependency start abandoned": () => ({}),
  "dependency implement": () => ({}),
  "dependency implement abandoned": () => ({}),
  "dependency merge": () => ({}),
  "dependency merge abandoned": () => ({}),
  capacity: () => ({ acts: ["Start"] }),
  "doc-approval design": () => ({ acts: ["Review design"] }),
  "doc-approval test-cases": (c) => (c.cond === "skipped" ? {} : { acts: ["Review test cases"] }),
  "thread-turn": () => ({ acts: ["Open thread"] }),
  "merge-permission": (c) => (closed(c) ? {} : { acts: ["Approve merge"] }),
  proposal: () => ({ acts: ["Move to Planned"] }),
  // D19: the terminal links are in the notice's wait rows, no header button.
  "agent-blocked": () => ({}),
  "pr-verdict": () => ({}),
  "round-cap code-review": round("Third rejection from Code Review"),
  "round-cap qa": round("Third rejection from QA"),
  "qa-env": () => ({}),
  "dispatch-failed": run,
  "dispatch-lost": run,
  "no-heartbeat": run,
  "terminal-gone": (c) => ({
    text: "Claude's terminal is gone|No heartbeat since 00:00.",
    acts: run(c).acts,
  }),
  paused: () => ({}),
  "seal-mismatch": () => ({ text: "Tampered after sealing", acts: ["Restore sealed version"] }),
  "start-requested": () => ({
    text: "Waiting for the foreman to start Claude · Opus.",
    acts: ["Cancel request"],
  }),
  "dag-cap": (c) => ({
    text: `DAG task 2 hit its rework cap.|${
      c.type !== "spec"
        ? NO_HOLD
        : c.status === "in-progress"
          ? "You or the foreman can override the limit."
          : "You or the foreman can override the limit once the item is In Progress again."
    }`,
    acts: ACCEPTS.Override(c) ? ["Override"] : [],
  }),
  "pr-conflict": () => ({}),
  "merge-refused": () => ({}),
  "spike-review": (c) => (c.status === "in-progress" ? { acts: ["Accept report"] } : {}),
  "ci-auth": () => ({ acts: ["Open system"] }),
  "ci-stalled": () => ({ acts: ["Open system"] }),
  "agent-unreachable": () => ({}),
  "expert-waiting": () => ({}),
  // The label says it all (quiet-items R10.10).
  "agent-stopped": () => ({}),
  "no-agent": () => ({}),
  asked: () => ({}),
  close: () => ({}),
};

const reasonOf = (name: Name): FlagReason => {
  const [tag, arg, abandoned] = name.split(" ");
  if (tag === "dependency")
    return { dependency: { target: X, until: arg as "start", abandoned: !!abandoned } };
  if (tag === "doc-approval") return { "doc-approval": arg as "design" };
  if (tag === "round-cap") return { "round-cap": arg as Stage };
  if (tag === "thread-turn") return { "thread-turn": "th_0123456789" };
  if (tag === "expert-waiting") return { "expert-waiting": "cs_0123456789" };
  if (tag === "agent-stopped") return { "agent-stopped": { woken: 0 } };
  return tag as FlagReason;
};
const coord = (c: string, removed: boolean): DagCoordView => ({
  coord: c,
  title: c,
  state: "escalated",
  round: 3,
  verdict: null,
  rework: 3,
  task: `task_${c}`,
  reworkTask: null,
  removed,
  escalatedAt: 5,
});
const docs = (...waiting: string[]) =>
  ["requirements", "design", "test-cases", "tasks"].map((k) => ({
    gate: waiting.includes(k) ? "pending-review" : "draft",
    current: null,
    submittedAt: null,
    approval: null,
    changesOn: null,
  })) as ItemView["docs"];
const asking = {
  id: "th_0123456789",
  title: "Which one?",
  state: "open",
  at: 0,
  posts: [{ author: { agent: { handle: "term_1" } }, at: 1, needsReply: true, bodyHtml: "Which?" }],
} as unknown as ItemView["threads"][number];
const edges = (type: ItemType): ItemView["moves"] =>
  movesFor("planned").map((m) =>
    m.to === (type === "spec" ? "specifying" : "in-progress")
      ? {
          ...m,
          verdict: {
            rejected: {
              error: {
                preconditions: {
                  row: "T5",
                  checked: ["start-edges"],
                  failed: ["start-edges"],
                  primary: { "dependency-unresolved": { target: X, until: "start" } },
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
  ) as ItemView["moves"];

function viewOf(c: Cell, o: Partial<ItemView> = {}): ItemView {
  const base = item("it_0123456789");
  const skip: Stage = c.name.startsWith("dependency")
    ? "pr"
    : c.name === "round-cap code-review"
      ? "code-review"
      : "qa";
  const active = ACTIVE.includes(c.status);
  const pr = { ...(merging.pr as PrState), merged: c.cond === "merged" ? "fedcba98" : null };
  const held = (s: Stage) => ({ rejections: 3, heldSince: c.name === `round-cap ${s}` ? 0 : null });
  return {
    ...base,
    ...(c.name === "seal-mismatch" ? tamperedItem(base.id) : {}),
    type: c.type,
    status: c.status,
    agent: "claude",
    model: "opus",
    assignee: "none",
    skips: c.type === "spike" ? ["code-review", "qa", "pr"] : c.cond === "skipped" ? [skip] : [],
    review: { ...base.review, ...held("code-review") },
    qa: { ...base.qa, ...held("qa") },
    pr: c.cond === "merged" || (c.status === "pr" && c.type !== "spike") ? pr : null,
    moves:
      c.status === "planned" && c.name.startsWith("dependency")
        ? edges(c.type)
        : movesFor(c.status),
    assignments: active
      ? [
          {
            ...assignment(),
            liveness: {
              state: c.name === "terminal-gone" ? "gone" : "working",
              since: 0,
              heartbeat: new Date(2026, 0, 1).getTime(),
              observedAgeMs: null,
            },
          },
        ]
      : [],
    spike:
      c.type === "spike"
        ? { report: c.name === "spike-review" ? "at_0000000001" : null, accepted: null }
        : undefined,
    startRequest:
      c.name === "start-requested" ? { by: "human", at: 0, restart: active } : undefined,
    dag:
      c.name === "dag-cap"
        ? {
            from: null,
            at: null,
            approved: 0,
            total: 1,
            coords: [coord("1", true), coord("2", false)],
            lost: [],
          }
        : undefined,
    flags: [{ kind: c.kind, reason: reasonOf(c.name), raisedAt: 0 }],
    // What waits is read from the item itself, not from its flag.
    threads: c.name === "thread-turn" ? [asking] : [],
    autoApprove:
      c.name === "doc-approval test-cases" && c.kind === "waiting-foreman" ? ["test-cases"] : [],
    docs: c.name.startsWith("doc-approval ") ? docs(c.name.split(" ")[1]) : base.docs,
    ...o,
  };
}

/** The "⋯" menu, which the server render leaves closed. */
const menuOf = (v: ItemView) => {
  const { steps, item, rare } = doingsOf(v, v.writable, true, null).menu;
  return [...steps, ...item, ...rare];
};
const plain = (s: string) =>
  s
    .replace(/<[^>]+>/g, "")
    .replace(/&#39;|&apos;/g, "'")
    .replace(/&amp;/g, "&")
    .trim();
type Chip = { look: string; text: string; tip?: string };
const chipsIn = (header: string): Chip[] =>
  header
    .split(/<(?:span|a)[^>]* ?class="px-flag px-flag--/)
    .slice(1)
    .map((h) => {
      const tip = h.match(/aria-label="Reason: ([^"]*)"/)?.[1];
      return {
        look: h.match(/^[a-z-]+/)?.[0] ?? "",
        text: plain(h.match(/<\/span>([^<]*)/)?.[1] ?? ""),
        ...(tip !== undefined && { tip: plain(tip) }),
      };
    });
function page(view: ItemView, mobile = false) {
  const notice = renderToString(<Notice view={view} mobile={mobile} />);
  const header = renderToString(
    <Header
      view={view}
      mobile={mobile}
      canMove={view.writable}
      system={null}
      now={0}
      set={() => {}}
      fresh={async () => null}
    />,
  );
  const s = header + notice + renderToString(<Details view={view} system={null} />);
  const offered = [...s.matchAll(/<(button|a)\b([^>]*)>(.*?)<\/\1>/gs)]
    .filter((m) => !/\sdisabled(?=[\s=>]|$)/.test(m[2]))
    .map((m) => plain(m[3]))
    .concat(menuOf(view).flatMap((d) => (d.disabled ? [] : [d.label])));
  return {
    text: plain(s),
    primary: s.match(/px-btn--primary(?![^"]*px-ihead__caret)/g)?.length ?? 0,
    notice: plain(notice),
    header,
    chips: chipsIn(header),
    acts: offered.filter((a): a is Act => a in ACCEPTS),
    offered,
  };
}
const count = (s: string, t: string) => s.split(t).length - 1;
const label = (c: Cell) =>
  `${c.name} · ${c.type} · ${c.status}${c.cond && ` · ${c.cond}`}` as const;

describe("flag matrix: every reason in every status and type the rules raise it in", () => {
  test.each(cells.map((c) => [label(c), c] as const))("%s", (_, c) => {
    const want = SAYS[c.name](c);
    const got = page(viewOf(c));
    for (const part of want.text?.split("|") ?? []) expect(count(got.text, part)).toBe(1);
    expect(got.header, "a sentence in the header").not.toMatch(/<p[ >]/);
    expect(got.primary, "primary buttons, notice included").toBeLessThanOrEqual(1);
    const always: Act[] = ACCEPTS.Start(c)
      ? ["Start"]
      : c.status === "draft"
        ? ["Move to Planned"]
        : [];
    expect([...got.acts].sort()).toEqual([...new Set([...(want.acts ?? []), ...always])].sort());
    for (const a of got.acts) expect(ACCEPTS[a](c), a).toBe(true);
    if (c.cond === "merged") expect(got.text).not.toMatch(/Drop (the )?assignment/);
    if (CHIP[c.name](c).tip?.endsWith("Remove or replace this dependency."))
      expect(got.offered).toContain("Edit");
  });

  test.each(cells.filter((c) => c.name !== "seal-mismatch").map((c) => [label(c), c] as const))(
    "read-only: %s: nothing to do here, and no sentence asks for it",
    (_, c) => {
      const got = page(viewOf(c, { writable: false }));
      const links: Act[] = [
        "Review design",
        "Review test cases",
        "Open thread",
        "Open assignments",
      ];
      expect(got.acts.filter((a) => !links.includes(a) && a !== "Open system")).toEqual([]);
      const tips = got.chips.flatMap((x) =>
        x.tip && !x.tip.endsWith("waits for your answer.") ? [x.tip] : [],
      );
      expect([...tips, got.notice].join(" ")).not.toMatch(
        /\b[Yy]ou(r)?\b|Remove or replace|Drop the assignment|Accept report|Ask the foreman/,
      );
    },
  );

  // Any status change ends a request (`enter` in pernix-rules transition.rs), so it is pending only here.
  const PENDING: Status[] = ["planned", "specifying", "in-progress"];
  test.each(cells.filter((c) => PENDING.includes(c.status)).map((c) => [label(c), c] as const))(
    "with a pending request: %s: one Cancel request, next to the reason's own action",
    (_, c) => {
      const startRequest = { by: "human" as const, at: 0, restart: c.status !== "planned" };
      const requested: Flag = { kind: "waiting-foreman", reason: "start-requested", raisedAt: 1 };
      const v = viewOf(c);
      const flags = v.flags.some((f) => f.kind === "waiting-foreman")
        ? v.flags
        : [...v.flags, requested];
      const links = (x: ItemView) => page(x).offered.filter((a) => a.startsWith("Open "));
      for (const mobile of [false, true]) {
        const got = page({ ...v, startRequest, flags }, mobile);
        expect([got.text, ...got.chips.map((x) => x.tip)].join(" ")).toMatch(
          /for the foreman to start|The foreman has to start the agent/,
        );
        const others = SAYS[c.name](c).acts ?? [];
        const want = others.filter(
          (a) => a !== "Start" && a !== "Request restart" && a !== "Cancel request",
        );
        expect([...got.acts].sort()).toEqual([...want, "Cancel request"].sort());
        const other = page({ ...v, startRequest, flags, writable: false }, mobile);
        expect(other.acts).not.toContain("Cancel request");
      }
      expect(links({ ...v, startRequest, flags })).toEqual(links(v));
    },
  );

  test("a sealed item of another login: the daemon refuses its restore", () => {
    const c: Cell = {
      name: "seal-mismatch",
      kind: "tampered",
      type: "spec",
      status: "done",
      cond: "",
    };
    const system = { sync: { ownLogins: ["octo"] } } as Parameters<typeof Header>[0]["system"];
    const off = (login: string) => {
      const v = viewOf(c, { login, writable: false });
      return !!doingsOf(v, false, true, system).menu.rare.find((d) => d.id === "restore")?.disabled;
    };
    expect([off("octo"), off("other")]).toEqual([false, true]);
  });

  const SKIPS: Stage[][] = [[], ["code-review"], ["qa"], ["code-review", "qa"]];
  const twoLimits = ST.flatMap((type) =>
    OPEN.filter((s) => has(type, s)).flatMap((status) =>
      (["", "merged"] as const).flatMap((cond) =>
        SKIPS.flatMap((skips) =>
          (["code-review", "qa"] as const).map((older) => ({ type, status, cond, skips, older })),
        ),
      ),
    ),
  );
  test.each(twoLimits)(
    "both round limits held: $type · $status · $cond · skips $skips · older $older",
    ({ type, status, cond, skips, older }) => {
      const c: Cell = { name: `round-cap ${older}`, kind: "waiting-foreman", type, status, cond };
      const one = viewOf(c);
      const at = (s: Stage) => ({ rejections: 3, heldSince: s === older ? 0 : 1 });
      const v: ItemView = {
        ...one,
        skips,
        review: { ...one.review, ...at("code-review") },
        qa: { ...one.qa, ...at("qa") },
      };
      // `check_override`: the current stage's hold in QA, else Code Review first.
      const [acts, other] =
        status === "qa" ? (["QA", "Code Review"] as const) : (["Code Review", "QA"] as const);
      const holds = (s: string) => !closed(c) && !skips.includes(s === "QA" ? "qa" : "code-review");
      const held = holds(acts) || holds(other);

      // One banner per holding limit, each with its own stage's text (R1.6).
      const banner = (name: "Code Review" | "QA") =>
        `Third rejection from ${name}${holds(name) ? "You or the foreman can override it with a reason." : NO_HOLD}`;
      const got = page(v);
      expect(got.notice).toBe(banner(acts) + banner(other));
      expect(got.acts.filter((a) => a === "Override")).toEqual(held ? ["Override"] : []);

      if (!ACTIVE.includes(status)) return;
      const paused = page({
        ...v,
        flags: [...v.flags, { kind: "paused", reason: "paused", raisedAt: 0 }],
      });
      expect(paused.acts.filter((a) => a === "Override")).toEqual(held ? ["Override"] : []);
    },
  );

  test("a skipped stage's older limit does not hide the task graph limit, and a round limit goes first", () => {
    const c: Cell = {
      name: "dag-cap",
      kind: "waiting-foreman",
      type: "spec",
      status: "in-progress",
      cond: "",
    };
    const v = viewOf(c);
    const both = (skips: Stage[], raised: FlagReason) =>
      page({
        ...v,
        skips,
        review: { ...v.review, rejections: 3, heldSince: 0 },
        flags: [{ kind: "waiting-foreman", reason: raised, raisedAt: 0 }],
      });
    for (const raised of ["dag-cap", { "round-cap": "code-review" }] as FlagReason[]) {
      const dag = both(["code-review"], raised);
      expect(dag.notice).toContain("DAG task 2 hit its rework cap.You or the foreman can override");
      const round = both([], raised);
      expect(round.notice).toContain("Third rejection from Code Review");
      for (const p of [dag, round]) expect(count(p.acts.join(), "Override")).toBe(1);
    }
  });

  test("Start waits on a dependency behind an older item limit: the reason in the menu is the daemon's refusal", () => {
    const c: Cell = {
      name: "dependency start",
      kind: "blocked",
      type: "task",
      status: "planned",
      cond: "",
    };
    const flags: Flag[] = [{ kind: "blocked", reason: "capacity", raisedAt: 0 }];
    const start = (v: ItemView) => doingsOf(v, true, true, null).menu.steps[0];
    expect(start(viewOf(c, { flags }))).toEqual({
      id: "start",
      label: "Start",
      disabled: `Waits until ${X} is Done.`,
    });
    expect(start(viewOf({ ...c, name: "start-requested" }))?.disabled).toBe(
      "Waits for the foreman to start the agent.",
    );
  });
});

describe("notice: only the reasons no chip says (calm top R1.1)", () => {
  // Limits, waits, the terminal and the start request keep a notice; every other reason has its chip.
  const KEPT: Name[] = [
    "seal-mismatch",
    "start-requested",
    "terminal-gone",
    "agent-blocked",
    "round-cap code-review",
    "round-cap qa",
    "dag-cap",
  ];
  test.each(cells.filter((c) => !KEPT.includes(c.name)).map((c) => [label(c), c] as const))(
    "%s: no notice",
    (_, c) => {
      expect(page(viewOf(c)).notice).toBe("");
    },
  );
});

describe("agent waits: the notice rows (wait-permission D19)", () => {
  const at = (h: number, m: number) => new Date(2026, 0, 1, h, m).getTime();
  const architect: AgentWait = {
    role: "architect",
    agent: "claude",
    model: "claude-opus-5-5",
    kind: "permission",
    since: at(11, 54),
    terminal: "term_3f1c9a2e-0000-4000-8000-000000000001",
  };
  const dba: AgentWait = {
    role: "expert",
    name: "PostgreSQL DBA",
    agent: "agy",
    kind: "trust",
    since: at(12, 2),
    terminal: "term_b82e6f14-0000-4000-8000-000000000002",
  };
  const c: Cell = {
    name: "agent-blocked",
    kind: "waiting-human",
    type: "spec",
    status: "specifying",
    cond: "",
  };
  const END = "Answer in its terminal. Pernix never answers for you.";

  test("one wait: one row with its agent and terminal, no Open assignments, no header sentence", () => {
    const v = viewOf(c, { waits: [architect] });
    const got = page(v);
    expect(got.notice.startsWith("An agent waits for you")).toBe(true);
    expect(got.notice).toContain("Architect waits for your permission since 11:54 · ");
    expect(got.notice).toContain(END);
    expect(got.notice).not.toContain("Not shown");
    expect(got.offered).not.toContain("Open assignments");
    expect(got.text).not.toContain("The agent waits for your input in its terminal.");
    const html = renderToString(<Notice view={v} mobile={false} />);
    expect(html).toContain('role="status"');
    expect(html).toContain(`aria-label="Focus terminal ${architect.terminal}"`);
    expect(html).toContain("px-agent--blocked");
  });

  test("two waits: oldest first, whatever order they come in; the expert said once", () => {
    const v = viewOf(c, { waits: [dba, architect] });
    const expert: Flag = {
      kind: "waiting-human",
      reason: { "expert-waiting": "cs_0123456789" },
      raisedAt: 0,
    };
    const got = page({ ...v, flags: [...v.flags, expert] });
    expect(got.text).not.toContain("expert waits for you in its terminal");
    expect(got.notice.startsWith("2 agents wait for you")).toBe(true);
    const a = got.notice.indexOf("Architect waits for your permission since 11:54");
    const b = got.notice.indexOf("PostgreSQL DBA waits for you to trust the folder since 12:02");
    expect(a).toBeGreaterThan(-1);
    expect(b).toBeGreaterThan(a);
    expect(count(got.notice, END)).toBe(1);
    expect(got.offered).not.toContain("Open assignments");
  });
});

const TIP_DONE = "The foreman has to move the item to Done.";
const TIP_RESOLVE = "The agent has to resolve it.";
const SPIKE_NOW = "You or the foreman can accept the report on the Overview tab.";
const SPIKE_LATER = "The Spike report can be accepted once the Spike is In Progress.";
const FOREMAN = "Waiting on foreman";
const HUMAN = "Waiting on you";
const CHIP: Record<Name, (c: Cell) => { chip: string; tip?: string }> = {
  "dependency start": () => ({ chip: "Blocked by", tip: `${X}: Start waits until it is Done.` }),
  "dependency start abandoned": () => ({
    chip: "Blocked by",
    tip: `${X} was abandoned. Remove or replace this dependency.`,
  }),
  "dependency implement": () => ({
    chip: "Blocked by",
    tip: `${X}: In Progress waits until it is Done.`,
  }),
  "dependency implement abandoned": () => ({
    chip: "Blocked by",
    tip: `${X} was abandoned. Remove or replace this dependency.`,
  }),
  "dependency merge": (c) => ({
    chip: "Blocked by",
    tip: idleMerge(c) ? `${X} is not Done.` : `${X}: Merge waits until it is Done.`,
  }),
  "dependency merge abandoned": (c) => ({
    chip: "Blocked by",
    tip:
      c.cond === "merged"
        ? `${X} was abandoned.`
        : `${X} was abandoned. Remove or replace this dependency.`,
  }),
  capacity: () => ({ chip: "Item limit reached", tip: "3 of 3 items are in progress." }),
  "doc-approval design": () => ({ chip: HUMAN }),
  "doc-approval test-cases": (c) => {
    if (c.kind === "waiting-human") return { chip: HUMAN };
    if (closed(c))
      return { chip: FOREMAN, tip: `The foreman has to approve the test cases. ${TIP_DONE}` };
    // Skipped: no step is left, so no "i"; the doc head says that they need no approval.
    if (c.cond === "skipped") return { chip: FOREMAN };
    return { chip: FOREMAN, tip: "The foreman has to approve the test cases." };
  },
  "thread-turn": () => ({ chip: HUMAN }),
  "merge-permission": (c) => ({ chip: closed(c) ? "Merged" : HUMAN }),
  proposal: () => ({ chip: HUMAN }),
  "agent-blocked": () => ({ chip: HUMAN, tip: "The agent waits for your answer." }),
  "pr-verdict": (c) => ({
    chip: FOREMAN,
    tip: closed(c) ? TIP_DONE : "The foreman has to review the pull request.",
  }),
  "round-cap code-review": (c) => ({
    chip: "Review limit reached",
    tip:
      closed(c) || c.cond === "skipped" ? undefined : "The foreman has to decide how it continues.",
  }),
  "round-cap qa": (c) => ({
    chip: "QA limit reached",
    tip:
      closed(c) || c.cond === "skipped" ? undefined : "The foreman has to decide how it continues.",
  }),
  "qa-env": () => ({
    chip: FOREMAN,
    tip: "The QA environment is not ready. The foreman has to fix it.",
  }),
  "dispatch-failed": () => ({ chip: "Run failed" }),
  "dispatch-lost": () => ({ chip: "Run lost" }),
  "terminal-gone": (c) => ({
    chip: "Terminal gone",
    tip: c.type === "spike" ? undefined : "The branch and its pushed commits stay.",
  }),
  "no-heartbeat": () => ({ chip: "No sign of life" }),
  paused: (c) => ({
    chip: "Paused",
    tip: closed(c) ? undefined : "Ask the foreman to resume it. Last pushed: 4e1b9c0.",
  }),
  "seal-mismatch": () => ({
    chip: "Tampered",
    tip: "The files no longer match the sealed version.",
  }),
  "start-requested": () => ({ chip: FOREMAN, tip: "The foreman has to start the agent." }),
  "dag-cap": (c) => ({
    chip: "Task limit reached",
    tip:
      c.type === "spec"
        ? "Task 2 was reworked too often. The foreman has to decide how it continues."
        : undefined,
  }),
  "pr-conflict": () => ({ chip: "Merge conflict", tip: TIP_RESOLVE }),
  "merge-refused": () => ({ chip: "Merge refused" }),
  "spike-review": (c) => ({
    chip: FOREMAN,
    tip: c.status === "in-progress" ? SPIKE_NOW : SPIKE_LATER,
  }),
  "ci-auth": () => ({
    chip: "GitHub sign-in fails",
    tip: "Test results of the pull request are not read.",
  }),
  "ci-stalled": () => ({
    chip: "CI not read",
    tip: "GitHub did not answer in time. Pernix tries again by itself.",
  }),
  "agent-unreachable": () => ({
    chip: "Agent not reachable",
    tip: "Messages do not arrive. Check the agent's terminal.",
  }),
  "expert-waiting": () => ({ chip: HUMAN, tip: "An expert waits for your answer." }),
  "agent-stopped": () => ({ chip: "Agent stopped", tip: `Woken at ${hhmm(0)}, without a result.` }),
  "no-agent": () => ({ chip: "No agent" }),
  asked: (c) => ({
    chip: FOREMAN,
    tip: closed(c)
      ? `The coordinator asked the foreman. ${TIP_DONE}`
      : "The coordinator asked the foreman.",
  }),
  close: () => ({ chip: FOREMAN, tip: TIP_DONE }),
};

const LOOK: Partial<Record<Name, string>> = {
  "seal-mismatch": "tampered",
  "pr-conflict": "quiet",
  "ci-stalled": "quiet",
  "merge-refused": "quiet",
};
afterEach(() => {
  live.board = null;
});

describe("chip list: the chip of every reason and state, with its tooltip, on the item page", () => {
  test.each(cells.map((c) => [label(c), c] as const))("%s", (_, c) => {
    live.board = { entries: [], inProgress: { count: 3, limit: 3 } };
    const want = CHIP[c.name](c);
    const merged = { look: "quiet", text: "Merged" };
    const own = {
      look: LOOK[c.name] ?? c.kind,
      text: want.chip,
      ...(want.tip !== undefined && { tip: want.tip }),
    };
    expect(page(viewOf(c)).chips).toEqual([
      ...(want.chip === "Merged" ? [] : [own]),
      ...(closed(c) ? [merged] : []),
    ]);
  });
});

describe("chip list: several chips and the parts around them", () => {
  const c: Cell = {
    name: "dependency merge",
    kind: "blocked",
    type: "spec",
    status: "pr",
    cond: "merged",
  };
  const flag = (kind: Flag["kind"], reason: FlagReason): Flag => ({ kind, reason, raisedAt: 0 });

  test("a thread and a design wait: one primary button, the older one", () => {
    const wait = [
      flag("waiting-human", { "doc-approval": "design" }),
      flag("waiting-human", { "thread-turn": "th_0123456789" }),
    ];
    const v = viewOf(
      { ...c, status: "specifying", cond: "" },
      { flags: wait, threads: [asking], docs: docs("design") },
    );
    const got = page(v);
    expect(got.primary).toBe(1);
    expect(got.header).toMatch(/px-btn--primary[^>]*>Review design</);
    expect(got.header).toContain('aria-label="2 things wait for you"');
  });

  test("the order: red, second red, you, foreman, blocked, paused, Merged, Inactive for", () => {
    const flags = [
      flag("paused", "paused"),
      flag("blocked", reasonOf("dependency merge")),
      flag("waiting-foreman", "pr-verdict"),
      flag("waiting-human", "agent-blocked"),
      flag("attention", "agent-unreachable"),
    ];
    const standing = { red: flag("attention", "no-agent"), quietSince: -600_000 };
    const v = viewOf(c, { flags, standing });
    expect(page(v).chips.map((x) => x.text)).toEqual([
      "Agent not reachable",
      "No agent",
      HUMAN,
      FOREMAN,
      "Blocked by",
      "Paused",
      "Merged",
      "Inactive for",
    ]);
  });

  test("Blocked by is no link, its tooltip starts with the id and the title", () => {
    live.board = { entries: [{ id: X, title: "It shares columns" }] };
    const got = page(viewOf({ ...c, status: "in-progress", cond: "" }));
    expect(got.chips).toEqual([
      {
        look: "blocked",
        text: "Blocked by",
        tip: `${X}: It shares columns. Merge waits until it is Done.`,
      },
    ]);
    expect(got.header).not.toContain("px-flag--link");
  });
});

describe("chip list: states beside the one flag", () => {
  const cell = (name: Name, o: Partial<Cell> = {}): Cell => ({
    name,
    kind: RAISED[name][0]?.kind ?? "attention",
    type: "spec",
    status: "in-progress",
    cond: "",
    ...o,
  });
  type Ctx = Parameters<typeof chipInfo>[2];
  const tip = (c: Cell, o: Partial<ItemView> = {}, ctx: Ctx = {}) => {
    const v = viewOf(c, o);
    return chipInfo(v.flags[0] as Flag, v, ctx);
  };
  const until = new Date(2026, 0, 1, 15, 0).getTime();
  const asked = { wait: { what: "foreman", at: 0, until } } as ItemView["standing"];
  const ASKED = "The coordinator asked the foreman and waits until 15:00.";
  const ENV = "The QA environment is not ready. The foreman has to fix it.";
  const envRun = (waived: boolean): Partial<ItemView> => {
    const qa = item("it_0123456789").qa;
    const waiver = waived ? { reason: "Staging is down", followUp: "it_0000000002" } : null;
    const cases = [{ case: "cases/env.md", outcome: { fail: "env" }, waiver }];
    const run = { attachment: "at_1", by: "human", head: "bbbbbbb2cccc", at: 0, cases };
    return { qa: { ...qa, runs: [run] } as ItemView["qa"] };
  };

  test.each([
    ["dispatch-failed", "The agent needs a restart."],
    ["dispatch-lost", "The agent needs a restart."],
    ["no-heartbeat", "The agent may need a restart."],
  ] as [Name, string][])("%s: the restart is said unless its button is main", (name, text) => {
    expect(tip(cell(name), {}, { main: "thread" })).toBe(text);
    expect(tip(cell(name), {}, { main: "restart" })).toBeUndefined();
    expect(tip(cell(name, { status: "code-review" }), {}, { main: "thread" })).toBeUndefined();
  });

  test("a task limit that no longer holds has no tooltip, one that waits for In Progress has", () => {
    const text = "Task 2 was reworked too often. The foreman has to decide how it continues.";
    expect(tip(cell("dag-cap", { type: "task" }))).toBeUndefined();
    expect(tip(cell("dag-cap", { type: "spike" }))).toBeUndefined();
    expect(tip(cell("dag-cap", { status: "planned" }))).toBe(text);
    const review = { ...item("it_0123456789").review, rejections: 3, heldSince: 0 };
    expect(tip(cell("dag-cap"), { review })).toBe(text);
  });

  test("a dependency says the other item's title", () => {
    const entries = [{ id: X, title: "Shared column picker" }];
    const say = (c: Cell) => tip(c, {}, { entries });
    expect(say(cell("dependency implement"))).toBe(
      "Shared column picker. In Progress waits until it is Done.",
    );
    expect(say(cell("dependency implement abandoned"))).toBe(
      "Shared column picker was abandoned. Remove or replace this dependency.",
    );
    expect(say(cell("dependency merge", { status: "pr", cond: "merged" }))).toBe(
      "Shared column picker is not Done.",
    );
  });

  test("a doc of the foreman, then his other steps, each once", () => {
    const c = cell("doc-approval design", { kind: "waiting-foreman" });
    const o: Partial<ItemView> = {
      autoApprove: ["design", "tasks"],
      docs: docs("design", "tasks"),
      standing: asked,
    };
    expect(tip(c, { autoApprove: ["design"], docs: docs("design") })).toBe(
      "The foreman has to approve the design.",
    );
    expect(tip(c, o)).toBe(
      `The foreman has to approve the design. The foreman has to approve the tasks. ${ASKED}`,
    );
  });

  test("test cases with QA skipped are no step of the foreman: his other steps stay, none leaves no text", () => {
    const c = cell("doc-approval test-cases", { kind: "waiting-foreman", cond: "skipped" });
    expect(tip(c)).toBeUndefined();
    expect(tip(c, { standing: asked })).toBe(ASKED);
    expect(tip({ ...c, cond: "" })).toBe("The foreman has to approve the test cases.");
  });

  test("an open QA environment failure is a step behind another flag, a waived or old one is not", () => {
    const c = cell("asked", { status: "qa" });
    expect(tip(c, { ...envRun(false), standing: asked })).toBe(`${ASKED} ${ENV}`);
    expect(tip(c, { ...envRun(true), standing: asked })).toBe(ASKED);
    expect(foremanSteps(viewOf(c, { ...envRun(false), status: "in-progress" }))).toEqual([]);
    expect(tip(cell("qa-env", { status: "qa" }), envRun(false))).toBe(ENV);
  });

  test("an agent in its terminal is named, the oldest wait of the flag's kind", () => {
    const wait = (o: Partial<AgentWait>): AgentWait => ({
      role: "architect",
      agent: "claude",
      kind: "permission",
      since: 2,
      terminal: "term_3f1c9a2e-0000-4000-8000-000000000001",
      ...o,
    });
    const dba = wait({ role: "expert", name: "PostgreSQL DBA", kind: "sign-in", since: 1 });
    const waits = [wait({}), dba];
    expect(tip(cell("agent-blocked"), { waits })).toBe("Architect waits for your permission.");
    expect(tip(cell("expert-waiting"), { waits })).toBe("PostgreSQL DBA waits for you to sign in.");
    expect(tip(cell("agent-blocked"), { waits: [dba] })).toBe("The agent waits for your answer.");
  });

  test("Agent stopped names the agent of the open assignment, not the one of the item", () => {
    const flags: Flag[] = [{ kind: "attention", reason: { "agent-stopped": {} }, raisedAt: 0 }];
    const actor = { agent: { handle: "term_1", agent: "opencode", model: "m", foreman: false } };
    const assignments = [{ ...assignment(), actor }] as ItemView["assignments"];
    const c = cell("agent-stopped");
    expect(tip(c, { flags, agent: "claude", assignments })).toBe(
      "Never woken: Pernix can't wake OpenCode.",
    );
    expect(tip(c, { flags, agent: "claude", assignments: [] })).toBe(
      "Never woken: Pernix can't wake Claude.",
    );
  });

  test("Merge conflict without an agent is red and says so", () => {
    const v = viewOf(cell("pr-conflict"), { assignments: [] });
    const f = sortedFlags(v.flags, itemAssigned(v))[0];
    expect([f?.look, f?.label]).toEqual(["attention", "Merge conflict"]);
    expect(chipInfo(v.flags[0] as Flag, v)).toBe("No agent is assigned to resolve it.");
  });

  test("an item of another login gets no advice", () => {
    const other = { writable: false };
    expect(tip(cell("agent-unreachable"), other)).toBe("Messages do not arrive.");
    expect(tip(cell("dependency start abandoned"), other)).toBe("It was abandoned.");
    expect(tip(cell("paused"), other)).toBe("Last pushed: 4e1b9c0.");
    expect(tip(cell("paused"), { ...other, assignments: [] })).toBeUndefined();
    expect(tip(cell("spike-review", { type: "spike" }), other)).toBe(
      "The foreman can accept the report on the Overview tab.",
    );
  });

  test("a late foreman is red with the tooltip of the blue chip", () => {
    const v = viewOf(cell("asked"), { standing: { ...asked, foremanLate: true } });
    const f = sortedFlags(v.flags, itemAssigned(v), v.standing?.foremanLate)[0];
    expect([f?.look, f?.label]).toEqual(["attention", FOREMAN]);
    expect(chipInfo(v.flags[0] as Flag, v)).toBe(ASKED);
  });

  test("the grey states: Inactive for has no tooltip, Waits until says what for", () => {
    expect(standingChip({ quietSince: 0 }, 20 * 60_000)).toEqual({
      label: "Inactive for",
      age: "20m",
    });
    const wait = { what: "load test on the test server", at: 0, until };
    expect(standingChip({ wait } as ItemView["standing"], 0)).toEqual({
      label: "Waits until",
      age: "15:00",
      info: "Load test on the test server",
    });
  });

  test("a Draft says only what it misses", () => {
    expect(draftInfo([])).toBeUndefined();
    expect(draftInfo(["model-set"])).toBe("Missing before Planned: model.");
    expect(draftInfo(["agent-set", "model-set"])).toBe("Missing before Planned: agent and model.");
    expect(draftInfo(["description-set", "agent-set", "model-set"])).toBe(
      "Missing before Planned: description, agent and model.",
    );
  });
});
