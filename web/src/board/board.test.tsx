import { renderToString } from "preact-render-to-string";
import { afterEach, describe, expect, test, vi } from "vitest";
import { system } from "../../e2e/fake/fixtures";
import type { BoardEntry, Flag, Needs, SystemStatus } from "../api";
import type { Result } from "../client/http";
import { type Conn, live } from "../live";
import { beginMove, type Target } from "../move/flow";
import { needItem } from "../move/MoveTo";
import { replaceQuery } from "../router";
import { BoardPage, initialStatus, noMatchText } from "./BoardPage";
import { Card, cardName } from "./Card";
import { Column } from "./Column";
import { highlight } from "./drag";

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

describe("Card", () => {
  test("link, id, type chip, title, no drag", () => {
    const h = card(entry("it_0000000001", { title: "Fix it" }));
    expect(h).toContain('href="/items/it_0000000001"');
    expect(h).toContain('draggable="false"');
    expect(h).toContain('class="px-card__id">it_0000000001<');
    expect(h).toContain("Task");
    expect(h).toContain(">Fix it<");
    expect(h).toContain('aria-label="it_0000000001, Task, Fix it, Unassigned, Draft"');
  });

  test("flags most severe first with ages, in the accessible name", () => {
    const e = entry("it_0000000002", {
      status: "planned",
      flags: [flag("blocked", 1440), flag("waiting-human", 40), flag("attention", 0)],
    });
    const h = card(e);
    const at = (s: string) => h.indexOf(s);
    expect(at("Needs attention")).toBeLessThan(at("Waiting on you"));
    expect(at("Waiting on you")).toBeLessThan(at("Blocked"));
    expect(h).toContain('class="px-flag__age">1d <');
    expect(h).toContain('class="px-flag__age">40m <');
    expect(h).toContain('class="px-flag__age">now <');
    expect(cardName(e, NOW)).toBe(
      "it_0000000002, Task, Title it_0000000002, Needs attention now, Waiting on you 40m, Blocked 1d, Unassigned, Planned",
    );
  });

  test("liveness dot per state on the card assignee; none when unknown or absent (R4.1)", () => {
    const agent = { agent: { agent: "claude", model: "opus-5.5", handle: "term_8ca9cf" } } as const;
    for (const live of ["working", "idle", "blocked", "gone"] as const) {
      const h = card(entry("it_0000000003", { assignee: agent, liveness: live }));
      expect(h).toContain(`px-assignee__dot--${live}`);
      expect(cardName(entry("it_0000000003", { assignee: agent, liveness: live }), NOW)).toMatch(
        new RegExp(`, ${live}$`),
      );
    }
    for (const live of ["unknown", undefined] as const) {
      const e = entry("it_0000000003", { assignee: agent, liveness: live });
      expect(card(e)).not.toContain("px-assignee__dot");
      expect(cardName(e, NOW)).not.toMatch(/unknown$/);
      expect(cardName(e, NOW)).toBe(cardName(entry("it_0000000003", { assignee: agent }), NOW));
    }
  });

  test("cardName order contains visible text", () => {
    const e = entry("it_0000000004", {
      type: "spec",
      gates: ["approved", "pending-review", "missing", "missing"],
      status: "specifying",
      flags: [flag("waiting-human", 40), flag("attention", 0)],
      assignee: { agent: { agent: "codex", model: "opus-5.5", handle: "h" } },
      liveness: "working",
      category: "bug",
      priority: "high",
      size: "small",
    });
    const name = cardName(e, NOW);
    expect(name).toContain("Category Bug, Priority High, Size Small");
    const h = card(e);
    // Visible text: DOM text outside aria-hidden parts, in order, with the pips' role=img label.
    const visible = h
      .replace(/<[^>]*aria-hidden="true"[^>]*>.*?<\/span>/g, "")
      .replace(/<span class="px-sr-only">.*?<\/span>/g, "")
      .replace(
        /<span class="px-pips"[^>]*aria-label="([^"]*)">(<span[^>]*><\/span>)*<\/span>/,
        "<b>$1</b>",
      )
      .split(/<[^>]*>/)
      .map((t) => t.trim())
      .filter(Boolean);
    expect(visible).toEqual([
      "it_0000000004",
      "Spec",
      "Title it_0000000004",
      "Bug",
      "Priority High",
      "Size Small",
      "Needs attention",
      "now",
      "Waiting on you",
      "40m",
      "codex · opus-5.5",
      "Requirements Approved, Design Pending review, Test cases Missing, Tasks Missing",
    ]);
    let at = 0;
    for (const t of visible) {
      const i = name.indexOf(t, at);
      expect(i, t).toBeGreaterThanOrEqual(at);
      at = i + t.length;
    }
    expect(name.slice(at)).toBe(", Specifying, working");
  });

  test("assignee variants", () => {
    expect(card(entry("a", { assignee: "human" }))).toContain(">You<");
    expect(card(entry("b"))).toContain(">Unassigned<");
    const agent = (agent: string) =>
      card(entry("c", { assignee: { agent: { handle: "h", agent, model: "opus-5.5" } } }));
    expect(agent("claude")).toContain('src="/agents/claude.png"');
    expect(agent("claude")).toContain(">opus-5.5<");
    expect(agent("codex")).toContain(">codex · opus-5.5<");
  });

  test("Spec shows R D C T pips; Task none", () => {
    const h = card(
      entry("s", { type: "spec", gates: ["approved", "pending-review", "missing", "draft"] }),
    );
    expect(h).toContain("px-pip--approved");
    expect(h).toContain("px-pip--pending-review");
    expect(h).toContain("px-pip--missing");
    expect(h).toContain(
      'aria-label="Requirements Approved, Design Pending review, Test cases Missing, Tasks Draft"',
    );
    expect(card(entry("o"))).not.toContain("px-pips");
  });

  test("seal icon only on Done/Abandoned with a matching seal", () => {
    const seal = (o: Partial<BoardEntry>) => card(entry("d", o)).includes("px-icon");
    expect(seal({ status: "done", seal: "match" })).toBe(true);
    expect(seal({ status: "abandoned", seal: "match" })).toBe(true);
    expect(seal({ status: "done", seal: "mismatch" })).toBe(false);
    expect(seal({ status: "pr", seal: "match" })).toBe(false);
    expect(card(entry("d", { status: "done" }))).toContain("px-card--readonly");
  });

  test("the copy button is not inside the card link and is named Copy <id>", () => {
    const h = card(entry("it_0000000001", { status: "pr" }));
    const links = h.match(/<a\b[\s\S]*?<\/a>/g) ?? [];
    expect(links).toHaveLength(1);
    expect(links[0]).not.toContain("<button");
    expect(h).toContain('aria-label="Copy it_0000000001"');
  });

  test("a replaced item reads Replaced on the card and in its name; a dropped one keeps Abandoned", () => {
    const r = entry("it_0000000006", {
      status: "abandoned",
      outcome: { superseded: "it_0000000007" },
    });
    expect(card(r)).toContain(">Replaced<");
    expect(cardName(r, NOW)).toBe("it_0000000006, Task, Title it_0000000006, Unassigned, Replaced");
    const d = entry("it_0000000008", { status: "abandoned", outcome: "dropped" });
    expect(cardName(d, NOW)).toMatch(/, Abandoned$/);
    expect(card(d)).not.toContain("Replaced");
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
  });

  test("unreadable entry", () => {
    const h = card(entry("it_0000000003", { error: "bad frontmatter" }));
    expect(h).toContain("Can't read this item");
    expect(h).toContain(">bad frontmatter<");
    expect(h).toContain('draggable="false"');
    expect(h).not.toContain("px-type");
  });

  test("memo: re-renders only on signature or minute change", () => {
    const e = entry("m");
    const c = new Card({ entry: e, sig: "a", now: 1 });
    expect(c.shouldComponentUpdate({ entry: e, sig: "a", now: 1 })).toBe(false);
    expect(c.shouldComponentUpdate({ entry: e, sig: "b", now: 1 })).toBe(true);
    expect(c.shouldComponentUpdate({ entry: e, sig: "a", now: 2 })).toBe(true);
  });
});

describe("Column", () => {
  const hex = (i: number) => i.toString(16).padStart(10, "0");
  const es = Array.from({ length: 30 }, (_, i) => entry(`it_${hex(i)}`, { status: "qa" }));
  const byId = new Map(es.map((e) => [e.id, { entry: e, sig: JSON.stringify(e) }]));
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
    expect(h).toContain('<span id="px-move-hint" hidden>Press M to move</span>');
    expect(h).toContain('role="status" aria-live="polite"');
  });

  test("Loading: skeleton columns and Loading items", () => {
    const h = page(null);
    expect(h).toContain("Loading items");
    expect(h).toContain("px-skelcard");
    expect(h).not.toContain("px-card ");
  });

  test("Empty: New item to /items/new", () => {
    const h = page([]);
    expect(h).toContain("No items yet");
    expect(h).toContain('href="/items/new"');
    expect(h).toContain(">New item<");
  });

  test("Normal: nine columns, rail, counts and total", () => {
    const h = page([entry("it_0000000001"), entry("it_0000000002", { status: "pr" })]);
    expect(h.match(/<ol class="px-col__cards"/g)).toHaveLength(9);
    expect(h).toContain("Shift + scroll moves sideways");
    expect(h).toContain('aria-label="PR, 1 items"');
    expect(h).toContain("2 items");
    expect(h).not.toContain("px-board--dim");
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
    const h = page(es);
    expect(h).toContain('class="px-switch__name">QA<');
    expect(h.match(/<ol class="px-col__cards"/g)).toHaveLength(1);
    expect(h).not.toContain("Shift + scroll");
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
