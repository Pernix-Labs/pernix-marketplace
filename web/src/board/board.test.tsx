import { renderToString } from "preact-render-to-string";
import { afterEach, describe, expect, test, vi } from "vitest";
import { ASSIGN, system } from "../../e2e/fake/fixtures";
import type { BoardEntry, Flag, Needs, SystemStatus } from "../api";
import type { Result } from "../client/http";
import { noticesFor } from "../item/Notice";
import { type Conn, live } from "../live";
import { beginMove, type Target } from "../move/flow";
import { needItem } from "../move/MoveTo";
import { replaceQuery } from "../router";
import { BoardPage, initialStatus, noMatchText } from "./BoardPage";
import { Card, cardName } from "./Card";
import { Column } from "./Column";
import { highlight } from "./drag";
import { applyFilters, EMPTY } from "./filters";

// The board reads its query from the router's url store; routes.ts imports BoardPage, so it can't be mocked.
function go(search: string) {
  vi.stubGlobal("location", { pathname: "/board", hash: "" });
  vi.stubGlobal("history", { state: null, replaceState() {} });
  replaceQuery(search);
}

const reads = vi.hoisted(() => [] as Array<(r: Result<unknown>) => void>);
vi.mock("../client/routes", async (orig) => ({
  ...(await orig<typeof import("../client/routes")>()),
  item: () => new Promise((res) => reads.push(res)),
}));

const NOW = 10 * 86_400_000;
const entry = (id: string, o: Partial<BoardEntry> = {}): BoardEntry => ({
  id,
  type: "task",
  title: `Title ${id}`,
  status: "draft",
  statusSince: 0,
  assignee: "none",
  agent: null,
  model: null,
  repo: "r1",
  project: "p1",
  login: "l",
  gates: null,
  seal: "unchecked",
  flags: [],
  writable: true,
  error: null,
  ...o,
});
const flag = (kind: Flag["kind"], minsAgo: number): Flag => ({
  kind,
  reason: "capacity",
  raisedAt: NOW - minsAgo * 60_000,
});
const card = (e: BoardEntry) =>
  renderToString(<Card entry={e} sig={JSON.stringify(e)} now={NOW} />);
const chipsOf = (h: string) =>
  h
    .split('<span class="px-flag px-flag--')
    .slice(1)
    .map((c) => {
      const [, look, body] = /^(\S+)">(.*?)(?:<button|<\/span><\/span>)/.exec(c) ?? [];
      const tip = /class="px-info" data-tip="([^"]*)"/.exec(c)?.[1];
      const text = body
        .replace(/<[^>]*>/g, " ")
        .trim()
        .replace(/\s+/g, " ");
      return `${look}: ${text}${tip ? ` (${tip})` : ""}`;
    });
const agentOf = (agent: string, model: string) =>
  ({ agent: { handle: "h", agent, model } }) as const;

describe("Waiting on you chip", () => {
  const ID = "it_0000000009";
  const wait = (reason: Flag["reason"], minsAgo: number): Flag => ({
    kind: "waiting-human",
    reason,
    raisedAt: NOW - minsAgo * 60_000,
  });
  const thread = (t: string) => `href="/items/${ID}/threads?thread=${t}"`;

  test("on a thread wait it is its own link to that thread, outside the card link", () => {
    const h = card(entry(ID, { flags: [wait({ "thread-turn": "th_0000000001" }, 5)] }));
    const at = h.indexOf(thread("th_0000000001"));
    expect(at).toBeGreaterThan(0);
    expect(h.lastIndexOf("<a ", at)).toBeGreaterThan(h.indexOf("</a>"));
    expect(h).toContain(
      'aria-label="Waiting on you 5m, open the thread that waits for your reply"',
    );
    expect(h).toContain('href="/items/it_0000000009"');
  });

  test("the oldest wait decides: thread opens the longest-waiting thread, doc keeps the plain chip", () => {
    const threads = card(
      entry(ID, {
        flags: [
          wait({ "thread-turn": "th_0000000002" }, 5),
          wait({ "thread-turn": "th_0000000001" }, 50),
        ],
      }),
    );
    expect(threads).toContain(thread("th_0000000001"));
    expect(threads).not.toContain(thread("th_0000000002"));
    const doc = card(
      entry(ID, {
        type: "spec",
        flags: [
          wait({ "doc-approval": "design" }, 50),
          wait({ "thread-turn": "th_0000000001" }, 5),
        ],
      }),
    );
    expect(doc).not.toContain("/threads?thread=");
    expect(doc).not.toContain("px-flag--link");
  });
});

describe("Card", () => {
  test("link, id, type icon, title, no drag", () => {
    const h = card(entry("it_0000000001", { title: "Fix it" }));
    expect(h).toContain('href="/items/it_0000000001"');
    expect(h).toContain('draggable="false"');
    expect(h).toContain('class="px-card__id">it_0000000001<');
    expect(h).toContain('data-tip="Task"');
    expect(h).toContain(">Fix it<");
    expect(h).toContain('aria-label="it_0000000001, Task, Fix it, Draft"');
  });

  test("details sit in their fixed places, in order", () => {
    const h = card(
      entry("it_0000000001", {
        type: "spec",
        priority: "high",
        size: "small",
        category: "bug",
        status: "planned",
        gates: ["approved", "missing", "missing", "missing"],
        startAgent: { state: "planned", agent: "claude", model: "opus", effort: "medium" },
        flags: [flag("attention", 0)],
      }),
    );
    const at = (s: string) => h.indexOf(s);
    expect(at("px-glyph--type")).toBeLessThan(at("px-card__id"));
    expect(at("px-card__id")).toBeLessThan(at("px-glyph--high"));
    expect(at("px-glyph--high")).toBeLessThan(at("px-glyph--size"));
    expect(at("px-glyph--size")).toBeLessThan(at("px-glyph--category"));
    expect(at("px-glyph--category")).toBeLessThan(at("px-card__title"));
    expect(at("px-card__title")).toBeLessThan(at("px-card__flags"));
    expect(at("px-card__flags")).toBeLessThan(at("px-card__foot"));
    expect(at("px-agent--planned")).toBeLessThan(at("px-pips"));
  });

  test("Medium priority and Tiny size on a Task are shown; a missing priority is not", () => {
    const shown = card(entry("a", { priority: "medium", size: "tiny" }));
    expect(shown).toContain('class="px-glyph px-glyph--medium"');
    expect(shown).toContain('data-tip="Tiny"');
    expect(card(entry("b", { priority: undefined }))).not.toContain("px-glyph--medium");
    expect(card(entry("c", { type: "spec", size: undefined }))).not.toContain("px-glyph--size");
  });

  test("doc marks: Spec R D C T, Task C only, Spike none, QA skipped drops C, all missing shows none", () => {
    const gates = ["approved", "pending-review", "missing", "draft"] as const;
    const spec = card(entry("s", { type: "spec", gates: [...gates] }));
    for (const l of ["R", "D", "C", "T"]) expect(spec).toContain(`data-i="${l}"`);
    expect(spec).toContain('data-tip="Design: Waiting for approval"');
    expect(spec).toContain('data-tip="Tasks: Draft"');
    expect(card(entry("s", { type: "spec", gates: [...gates], skips: ["qa"] }))).not.toContain(
      'data-i="C"',
    );
    const approved = ["approved", "approved", "approved", "approved"] as const;
    const task = card(entry("t", { type: "task", gates: [...approved] }));
    expect(task).toContain('data-i="C"');
    expect(task).not.toContain('data-i="R"');
    expect(card(entry("k", { type: "spike", gates: [...approved] }))).not.toContain("px-pips");
    expect(
      card(entry("m", { type: "spec", gates: ["missing", "missing", "missing", "missing"] })),
    ).not.toContain("px-pips");
    expect(card(entry("q", { type: "task", gates: [...approved], skips: ["qa"] }))).not.toContain(
      "px-pips",
    );
  });

  test.each(["started", "planned"] as const)(
    "the agent of a card with No agent is faded, in no word planned (%s)",
    (state) => {
      const red: Flag = { kind: "attention", reason: "no-agent", raisedAt: NOW - 8 * 3_600_000 };
      const startAgent = { state, agent: "claude", model: "opus", effort: "medium" } as const;
      const o: Partial<BoardEntry> = { status: "in-progress", startAgent };
      const gone = entry("g", { ...o, flags: [red], standing: { red } });
      expect(card(gone)).toContain("px-agent--planned");
      expect(card(gone)).toContain('data-tip="Claude, Opus, effort medium"');
      expect(card(gone)).not.toContain("px-agent__dot");
      expect(cardName(gone, NOW)).toContain("No agent 8h, Opus, Claude, Effort medium");
      const back = entry("g", { ...o, startAgent: { ...startAgent, state: "started" } });
      expect(card(back)).not.toContain("px-agent--planned");
    },
  );

  test("agent part: planned, started, finished, missing, human, and no field", () => {
    const planned = entry("p", {
      status: "planned",
      startAgent: { state: "planned", agent: "claude", model: "opus", effort: "medium" },
    });
    const hp = card(planned);
    expect(hp).toContain("px-agent--planned");
    expect(hp).toContain('data-tip="Claude, Opus, effort medium, planned"');
    expect(hp).not.toContain("px-who__plan");
    expect(hp).toContain('src="/agents/claude.png"');
    expect(hp).toContain('data-tip="Effort medium"');
    expect(cardName(planned, NOW)).toBe(
      "p, Task, Title p, Opus, not started yet, Claude, Effort medium, Planned",
    );

    const working = entry("w", {
      status: "in-progress",
      liveness: "working",
      assignee: agentOf("claude", "claude-opus-5-5"),
      startAgent: { state: "started", agent: "claude", model: "claude-opus-5-5", effort: "high" },
    });
    expect(card(working)).toContain("px-agent__dot px-agent__dot--working");
    expect(card(working)).toContain('data-tip="Claude, Opus 5.5, effort high, working"');
    expect(cardName(working, NOW)).toMatch(
      /, Opus 5\.5, Claude, Effort high, working, In Progress$/,
    );

    const finished = entry("f", {
      status: "done",
      liveness: "working",
      startAgent: { state: "started", agent: "claude", model: "claude-opus-5-5", effort: "high" },
    });
    expect(card(finished)).not.toContain("px-agent__dot");
    expect(cardName(finished, NOW)).toMatch(/, Opus 5\.5, Claude, Effort high, Done$/);

    const none = entry("n", {
      startAgent: { state: "missing", agent: null, model: null, effort: null },
    });
    expect(card(none)).toContain("px-who--missing");
    expect(card(none)).toContain(">No agent<");
    expect(card(none)).toContain(
      'data-tip="No agent chosen for the next start. Choose one on the item page."',
    );
    const unlisted = entry("u", {
      startAgent: { state: "missing", agent: "ghost", model: null, effort: null },
    });
    expect(card(unlisted)).toContain(
      'data-tip="Orca does not list ghost. Choose another agent on the item page."',
    );
    expect(cardName(none, NOW)).toMatch(/, No agent, Draft$/);

    const human = card(entry("h", { assignee: "human", status: "in-progress" }));
    expect(human).toContain('data-tip="You"');
    expect(human).not.toContain("px-glyph--effort");
    expect(card(entry("x", { status: "in-progress" }))).not.toContain("px-who");
  });

  test("an effort outside the five levels is written in place of the icon", () => {
    const h = card(
      entry("e", {
        status: "planned",
        startAgent: { state: "planned", agent: "codex", model: "gpt-5.6-luna", effort: "turbo" },
      }),
    );
    expect(h).not.toContain("px-glyph--effort");
    expect(h).toContain('class="px-agent__word">turbo<');
  });

  test("spoken name of a Spec with every detail", () => {
    const e = entry("it_0000000004", {
      type: "spec",
      title: "Title it_0000000004",
      status: "specifying",
      priority: "high",
      size: "small",
      category: "bug",
      flags: [flag("waiting-human", 40), flag("attention", 0)],
      assignee: agentOf("codex", "gpt-5.6-luna"),
      liveness: "working",
      startAgent: { state: "started", agent: "codex", model: "gpt-5.6-luna", effort: "high" },
      gates: ["approved", "pending-review", "missing", "missing"],
    });
    expect(cardName(e, NOW)).toBe(
      "it_0000000004, Spec, Priority High, Size Small, Category Bug, Title it_0000000004, Needs attention now, Waiting on you 40m, GPT-5.6 Luna, Codex, Effort high, working, Requirements: Approved, Design: Waiting for approval, Test cases: Missing, Tasks: Missing, Specifying",
    );
  });

  test("the card edge takes the most serious of the three", () => {
    expect(card(entry("e", { flags: [flag("waiting-human", 1), flag("tampered", 1)] }))).toContain(
      "px-card--tampered",
    );
    expect(card(entry("e", { flags: [flag("blocked", 1)] }))).not.toMatch(
      /px-card--(attention|waiting-human|tampered)/,
    );
  });

  test("red only when the human is needed: a conflict the agent resolves is quiet", () => {
    const at = (reason: Flag["reason"]): Flag => ({ kind: "attention", reason, raisedAt: NOW });
    const conflict = entry("q", { flags: [at("pr-conflict")], liveness: "working" });
    const h = card(conflict);
    expect(h).toContain("px-flag--quiet");
    expect(h).not.toMatch(/px-card--attention|px-flag--attention/);
    expect(cardName(conflict, NOW)).toContain("Merge conflict now");
    const gone = entry("g", { flags: [at("terminal-gone")], liveness: "gone" });
    const nobody = entry("n", { flags: [at("pr-conflict")] });
    for (const e of [gone, nobody]) expect(card(e)).toContain("px-card--attention");
    const red = applyFilters([conflict, gone, nobody], { ...EMPTY, flags: ["attention"] });
    expect(red.map((e) => e.id)).toEqual(["g", "n"]);
    const page = { ...ASSIGN.working, flags: [at("pr-conflict")] };
    expect(noticesFor(page)).toEqual([]);
    const both = { ...page, flags: [at("pr-conflict"), at("ci-auth")] };
    expect(noticesFor(both)).toEqual([]);
  });

  test("Replaced comes after the flags", () => {
    const r = entry("it_0000000006", {
      status: "abandoned",
      outcome: { superseded: "it_0000000007" },
      flags: [flag("paused", 5)],
    });
    const h = card(r);
    expect(h.indexOf("Paused")).toBeLessThan(h.indexOf(">Replaced<"));
    expect(cardName(r, NOW)).toBe("it_0000000006, Task, Title it_0000000006, Paused 5m, Replaced");
    const d = entry("it_0000000008", { status: "abandoned", outcome: "dropped" });
    expect(cardName(d, NOW)).toMatch(/, Abandoned$/);
    expect(card(d)).not.toContain("Replaced");
  });

  test("no seal icon on a finished card, which is flat and light", () => {
    const h = card(entry("d", { status: "done", seal: "match" }));
    expect(h).not.toContain('class="px-icon"');
    expect(h).toContain("px-card--readonly");
    expect(h).toContain("px-card--ended");
  });

  test("the copy button is not inside the card link and is named Copy <id>", () => {
    const h = card(entry("it_0000000001", { status: "pr" }));
    const links = h.match(/<a\b[\s\S]*?<\/a>/g) ?? [];
    expect(links).toHaveLength(1);
    expect(links[0]).not.toContain("<button");
    expect(h).toContain('aria-label="Copy it_0000000001"');
  });

  test("writable, non-terminal cards are movable and announce Press M to move", () => {
    const movable = (o: Partial<BoardEntry>) => {
      const h = card(entry("m", o));
      return h.includes("px-card--movable") && h.includes('aria-describedby="px-move-hint"');
    };
    expect(movable({})).toBe(true);
    expect(card(entry("m"))).toContain('data-status="draft"');
    expect(movable({ writable: false })).toBe(false);
    expect(movable({ status: "done" })).toBe(false);
    expect(movable({ status: "abandoned" })).toBe(false);
    expect(movable({ error: "bad" })).toBe(false);
    expect(card(entry("m", { writable: false }))).toContain('aria-describedby="px-icons-hint"');
    expect(card(entry("m", { status: "done" }))).toContain('aria-describedby="px-icons-hint"');
    expect(card(entry("m", { error: "bad" }))).not.toContain("aria-describedby");
  });

  test("unreadable entry", () => {
    const h = card(entry("it_0000000003", { error: "bad frontmatter" }));
    expect(h).toContain("Can't read this item");
    expect(h).toContain(">bad frontmatter<");
    expect(h).toContain('draggable="false"');
    expect(h).not.toContain("px-glyph");
  });

  test("memo: re-renders only on signature or minute change", () => {
    const e = entry("m");
    const c = new Card({ entry: e, sig: "a", now: 1 });
    expect(c.shouldComponentUpdate({ entry: e, sig: "a", now: 1 })).toBe(false);
    expect(c.shouldComponentUpdate({ entry: e, sig: "b", now: 1 })).toBe(true);
    expect(c.shouldComponentUpdate({ entry: e, sig: "a", now: 2 })).toBe(true);
  });
});

describe("who has to act (quiet-items R10)", () => {
  const at = (minsAgo: number) => NOW - minsAgo * 60_000;
  const UNTIL = new Date(2026, 11, 29, 15, 0).getTime();
  const WOKEN = new Date(2026, 11, 29, 14, 0).getTime();
  const red = (reason: Flag["reason"], minsAgo: number): Flag => ({
    kind: "attention",
    reason,
    raisedAt: at(minsAgo),
  });
  const stopped = red({ "agent-stopped": { woken: WOKEN } }, 35);
  const never = red({ "agent-stopped": {} }, 35);
  const none = red("no-agent", 480);
  const failed = red("dispatch-failed", 12);
  const conflict = red("pr-conflict", 60);
  const step = flag("waiting-foreman", 42);
  type Row = [string, Partial<BoardEntry>, string[], string];
  test.each<Row>([
    ["quiet for 4 minutes", { standing: { quietSince: at(4) } }, [], "Title"],
    ["quiet for 5", { standing: { quietSince: at(5) } }, ["quiet: Inactive for 5m"], "for 5m"],
    [
      "blocked, but work can go on",
      { flags: [flag("blocked", 180)], standing: { quietSince: at(20) } },
      ["blocked: Blocked 3h", "quiet: Inactive for 20m"],
      "Blocked 3h, Inactive for 20m",
    ],
    [
      "a wait: its reason starts with a capital",
      { standing: { quietSince: at(20), wait: { until: UNTIL, what: "load test <b>" } } },
      ["quiet: Waits until 15:00 (Load test &lt;b>)"],
      "Waits until 15:00, Load test <b>",
    ],
    [
      "a wait for the foreman has no chip of its own",
      { flags: [step], standing: { wait: { until: UNTIL, what: "foreman" } } },
      ["waiting-foreman: Waiting on foreman 42m"],
      "Waiting on foreman 42m",
    ],
    [
      "a late foreman beside another red reason",
      { flags: [step, flag("attention", 50)], standing: { foremanLate: true } },
      ["attention: Needs attention 50m", "attention: Waiting on foreman 42m"],
      "Needs attention 50m, Waiting on foreman 42m",
    ],
    [
      "stopped after a wake-up",
      { flags: [stopped], standing: { red: stopped } },
      ["attention: Agent stopped 35m (Woken at 14:00, without a result.)"],
      "Agent stopped 35m, Woken at 14:00, without a result.",
    ],
    [
      "stopped, never woken",
      { agent: "codex", flags: [never], standing: { red: never } },
      ["attention: Agent stopped 35m (Never woken: Pernix can't wake Codex.)"],
      "Agent stopped 35m, Never woken: Pernix can't wake Codex.",
    ],
    [
      "no agent",
      { flags: [none], standing: { red: none } },
      ["attention: No agent 8h"],
      "No agent 8h",
    ],
    [
      "an older red reason keeps the one place",
      { flags: [flag("attention", 50)], standing: { red: stopped } },
      ["attention: Needs attention 50m"],
      "Needs attention 50m",
    ],
    [
      "a failed run names its fault",
      { flags: [failed], standing: { red: failed } },
      ["attention: Run failed 12m"],
      "Run failed 12m",
    ],
    [
      "a grey reason gives way to the red one",
      { liveness: "idle", flags: [conflict], standing: { red: stopped } },
      ["attention: Agent stopped 35m (Woken at 14:00, without a result.)"],
      "Agent stopped 35m",
    ],
  ])("%s", (_, o, chips, spoken) => {
    const e = entry("it_0000000001", o);
    expect(chipsOf(card(e))).toEqual(chips);
    expect(cardName(e, NOW)).toContain(spoken);
  });
});

describe("Column", () => {
  const hex = (i: number) => i.toString(16).padStart(10, "0");
  const es = Array.from({ length: 30 }, (_, i) => entry(`it_${hex(i)}`, { status: "qa" }));
  const byId = new Map(es.map((e) => [e.id, { entry: e, sig: JSON.stringify(e), depTitles: {} }]));
  const col = (ids: string[], filtered = false, perColumn = 7) =>
    renderToString(
      <Column
        status="qa"
        ids={ids}
        byId={byId}
        now={NOW}
        filtered={filtered}
        perColumn={perColumn}
      />,
    );
  const cards = (h: string) => h.match(/class="px-card[ "]/g)?.length ?? 0;

  test("header, labelled list, first 7 cards and Show n more", () => {
    const h = col(es.map((e) => e.id));
    expect(h).toContain('class="px-col__name">QA<');
    expect(h).toContain('class="px-col__count">30<');
    expect(h).toContain('aria-label="QA, 30 items"');
    expect(cards(h)).toBe(7);
    expect(h).toContain("Show 23 more");
    const all = renderToString(
      <Column
        status="qa"
        ids={es.map((e) => e.id)}
        byId={byId}
        now={NOW}
        filtered={false}
        perColumn={7}
        all
      />,
    );
    expect(cards(all)).toBe(30);
    expect(all).not.toContain("Show");
  });

  test.each([
    [6, 6, null],
    [7, 7, null],
    [8, 7, "Show 1 more"],
    [30, 7, "Show 23 more"],
  ])("%i items: %i cards, then %s", (n, shown, more) => {
    const h = col(es.slice(0, n).map((e) => e.id));
    expect(cards(h)).toBe(shown);
    if (more) expect(h).toContain(more);
    else expect(h).not.toContain("Show");
  });

  test("the count follows the stored value, Show n more counts what is hidden", () => {
    const ids = es.map((e) => e.id);
    expect(cards(col(ids, false, 4))).toBe(4);
    expect(col(ids, false, 4)).toContain("Show 26 more");
    expect(cards(col(ids, false, 30))).toBe(30);
    expect(col(ids, false, 30)).not.toContain("Show");
  });

  test("no value from an older daemon shows 7", () => {
    const h = renderToString(
      <Column status="qa" ids={es.map((e) => e.id)} byId={byId} now={NOW} filtered={false} />,
    );
    expect(cards(h)).toBe(7);
  });

  test("empty with no filter shows No items; filtered stays blank", () => {
    const h = col([]);
    expect(h).toContain("No items");
    expect(h).toContain("Nothing in QA.");
    const f = col([], true);
    expect(f).not.toContain("No items");
    expect(f).toContain('aria-label="QA, 0 items"');
  });

  test("drag highlight: accent hint, rejected rule, neutral otherwise", () => {
    const targets: Target[] = [
      { to: "qa", kind: "rejected", text: "Only after Code Review" },
      { to: "pr", kind: "allowed", needs: {} as Needs, hint: "" },
    ];
    highlight.set({ from: "code-review", targets, over: null });
    expect(col([])).not.toContain("px-col__drop");
    highlight.set({ from: "code-review", targets, over: "qa" });
    expect(col([])).toContain('class="px-col px-col--reject"');
    expect(col([])).toContain('class="px-col__drop">Only after Code Review<');
    highlight.set({ from: "pr", targets, over: null });
    expect(col([])).not.toContain("px-col__drop");
    highlight.set(null);
  });
});

describe("BoardPage", () => {
  const base = live.state.get();
  afterEach(() => {
    live.state.set(base);
    go("");
    vi.unstubAllGlobals();
  });
  const rows = [
    { key: "k1", name: "p1" },
    { key: "k3", name: "empty" },
  ];
  const sys = { ...system, projects: rows };
  const page = (
    entries: BoardEntry[] | null,
    conn: Conn = "ready",
    s: SystemStatus | null = sys,
  ) => {
    live.state.set({ ...base, conn, system: s, board: entries && { entries, at: 0 } });
    return renderToString(<BoardPage />);
  };

  test("h1 Board, visually hidden and focusable by the shell", () => {
    expect(page([])).toContain('<h1 class="px-sr-only" tabindex="-1">Board</h1>');
  });

  test("Press M to move description and a polite live region", () => {
    const h = page([entry("it_0000000001")]);
    expect(h).toContain(
      '<span id="px-move-hint" hidden>Press M to move, Left or Right arrow for the icons</span>',
    );
    expect(h).toContain(
      '<span id="px-icons-hint" hidden>Press Left or Right arrow for the icons</span>',
    );
    expect(h).toContain('role="status" aria-live="polite"');
  });

  test("Loading: skeleton columns and Loading items", () => {
    const h = page(null);
    expect(h).toContain("Loading items");
    expect(h).toContain("px-skelcard");
    expect(h).not.toContain("data-id=");
  });

  test("Empty: New item is a button, not a link to the form", () => {
    const h = page([]);
    expect(h).toContain("No items yet");
    expect(h).not.toContain('href="/items/new"');
    expect(h).toMatch(/<button[^>]*>New item</);
  });

  test("Normal: nine columns, Columns chip, counts and total", () => {
    const h = page([entry("it_0000000001"), entry("it_0000000002", { status: "pr" })]);
    expect(h.match(/<ol class="px-col__cards"/g)).toHaveLength(9);
    expect(h).toContain(
      '<span class="px-fb-chip__label">Columns</span> <span class="px-fb-chip__value">All</span>',
    );
    expect(h).toContain('aria-label="PR, 1 items"');
    expect(h).toContain("2 items");
    expect(h).not.toContain("px-board--dim");
  });

  test("ticked columns alone render, in board order whatever the tick order", () => {
    go("column=pr&column=draft");
    const h = page([entry("it_0000000001"), entry("it_0000000002", { status: "qa" })]);
    expect([...h.matchAll(/class="px-col" data-status="([^"]+)"/g)].map((m) => m[1])).toEqual([
      "draft",
      "pr",
    ]);
    expect(h).toContain(
      '<span class="px-fb-chip__label">Columns</span> <span class="px-fb-chip__value">PR +1</span>',
    );
    expect(h).toContain("1 of 2 items · 1 in hidden columns");
  });

  test("No match names filters and hidden items; filters come from the URL, not storage (R3.2)", () => {
    vi.stubGlobal("localStorage", { getItem: () => "type=spike", setItem() {} });
    go("mine=1&q=zz");
    const h = page([entry("it_0000000001"), entry("it_0000000002")]);
    expect(h).toContain("No items match");
    expect(h).toContain("2 filters hide all 2 items.");
    expect(h).toContain("Clear filters");
    expect(noMatchText(1, 3, 5)).toBe("1 filter hides 3 of 5 items.");
  });

  test("bare /board renders the stored query (R3.3)", () => {
    vi.stubGlobal("localStorage", { getItem: () => "mine=1", setItem() {} });
    const h = page([entry("it_0000000001")]);
    expect(h).toContain("1 filter hides all 1 items.");
    expect(h).toContain('aria-pressed="true"');
  });

  test("an unknown project key stays applied and is named, with Clear filters (R3.4)", () => {
    go("project=nope");
    const h = page([entry("it_0000000001")]);
    expect(h).toContain("No items match");
    expect(h).toContain("No items match: unknown project nope. ");
    expect(h).toContain("Clear filters");
    go("type=epic");
    expect(page([entry("it_0000000001")])).toContain("unknown type epic");
  });

  test("a known project with no items says so, with Clear filter (R3.5)", () => {
    go("project=k3");
    const h = page([entry("it_0000000001")]);
    expect(h).toContain("No items in empty");
    expect(h).toContain(">Clear filter<");
    expect(h).not.toContain("unknown");
  });

  test("a project key filters by its name", () => {
    go("project=k1");
    const h = page([entry("it_0000000001"), entry("it_0000000002", { project: "p2" })]);
    expect(h).toContain("1 of 2 items");
    expect(h).toContain("it_0000000001");
    expect(h).not.toContain("it_0000000002");
  });

  test("loading while system is null and a project filter is set, no flash of no-match", () => {
    go("project=k1");
    const h = page([entry("it_0000000001")], "ready", null);
    expect(h).toContain("px-skelcard");
    expect(h).not.toContain("No items match");
  });

  test("item in the address opens the item dialog with a new-tab id link (R3.1, R3.2)", () => {
    go("item=it_0000000001");
    const h = page([entry("it_0000000001", { title: "Fix it" })]);
    expect(h).toContain('role="dialog"');
    expect(h).toContain('aria-label="it_0000000001 Fix it"');
    expect(h).toContain(
      '<a class="px-ihead__id" href="/items/it_0000000001" target="_blank" rel="noopener" aria-label="it_0000000001, open item page in a new tab">',
    );
  });

  test("offline with data dims the board", () => {
    expect(page([entry("it_0000000001")], "offline")).toContain("px-board--dim");
  });

  test("mobile: switcher opens on the entry with greatest statusSince, one column", () => {
    vi.stubGlobal("matchMedia", () => ({
      matches: true,
      addEventListener() {},
      removeEventListener() {},
    }));
    const es = [
      entry("it_0000000001", { statusSince: 5 }),
      entry("it_0000000002", { status: "qa", statusSince: 9 }),
    ];
    expect(initialStatus(es)).toBe("qa");
    go("column=pr");
    const h = page(es);
    expect(h).toContain('class="px-switch__name">QA<');
    expect(h.match(/<ol class="px-col__cards"/g)).toHaveLength(1);
    expect(h).not.toContain(">Columns<");
    go("status=draft");
    expect(page(es)).toContain('class="px-switch__name">Draft<');
    go("status=limbo");
    expect(page(es)).toContain('class="px-switch__name">QA<');
  });
});

describe("move dialog item (DS8)", () => {
  const base = live.state.get();
  afterEach(() => live.state.set(base));
  const open = () => {
    reads.length = 0;
    const moves = [
      { to: "planned", verdict: { allowed: { needs: {} } } },
    ] as unknown as BoardEntry["moves"];
    live.state.set({ ...base, board: { entries: [entry("it_1", { moves })], at: 0 } });
    const g = beginMove("it_1", "draft");
    return { g, p: needItem(g) };
  };

  test("dialog item is null (Skeleton) until the one read lands", async () => {
    const { g, p } = open();
    expect(g.item).toBeNull();
    expect(needItem(g)).toBe(p);
    await new Promise((r) => setTimeout(r, 0));
    expect(reads).toHaveLength(1);
    reads[0]({ ok: true, value: { id: "it_1" }, status: 200 });
    expect(await p).toEqual({ id: "it_1" });
    expect(g.item).toEqual({ id: "it_1" });
    expect(g.failed).toBe(false);
    g.close();
  });

  test("a failed item read fails the gesture, so the dialog closes", async () => {
    const { g, p } = open();
    await new Promise((r) => setTimeout(r, 0));
    reads[0]({ ok: false, fail: { type: "network" } });
    expect(await p).toBeNull();
    expect(g.failed).toBe(true);
  });
});

describe("Blocked by chip", () => {
  const dep: Flag = {
    kind: "blocked",
    reason: { dependency: { target: "it_0000000002", until: "start", abandoned: false } },
    raisedAt: NOW - 180 * 60_000,
  };

  test("names the item it waits for, with its title in the tooltip", () => {
    const e = entry("it_0000000001", { flags: [dep] });
    const titles = { it_0000000002: "Write the docs" };
    const html = renderToString(
      <Card entry={e} sig={JSON.stringify(e)} now={NOW} depTitles={titles} />,
    );
    expect(html).toContain("Blocked by");
    expect(html).toContain(
      'aria-label="Reason: it_0000000002: Write the docs. Start waits until it is Done."',
    );
    expect(cardName(e, NOW, titles)).toContain("Blocked by 3h, it_0000000002, Write the docs");
  });

  test("without a title the tooltip keeps the link and the id", () => {
    const e = entry("it_0000000001", { flags: [dep] });
    expect(card(e)).toContain('aria-label="Reason: it_0000000002: Start waits until it is Done."');
  });

  test("the item limit still says Blocked", () => {
    const e = entry("it_0000000001", { flags: [flag("blocked", 180)] });
    expect(card(e)).toContain("Blocked<");
    expect(card(e)).not.toContain("Blocked by");
  });
});
