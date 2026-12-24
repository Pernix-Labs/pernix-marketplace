import { type ComponentChildren, toChildArray, type VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { expect, test, vi } from "vitest";
import type { BoardEntry, Status, SystemStatus } from "../api";
import { FilterBar, type FilterBarProps } from "./FilterBar";
import { chipValue, FilterMenu, listText, rows, summary, withDim } from "./FilterMenu";
import { type SheetView, sheet } from "./FilterSheet";
import { active, EMPTY, type Filters } from "./filters";
import { STATUSES } from "./order";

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
const flag = (kind: BoardEntry["flags"][number]["kind"]) =>
  ({ kind, reason: "capacity", raisedAt: 0 }) as BoardEntry["flags"][number];

const es = [
  entry("A-1", { project: "p1", repo: "r1", type: "spec" }),
  entry("A-2", { project: "p1", repo: "r2", flags: [flag("blocked")] }),
  entry("B-1", { project: "p2", repo: "r3", flags: [flag("blocked"), flag("waiting-human")] }),
];
const system = {
  repos: [{ repo: "r1", name: "Org/one" }],
  projects: [
    { key: "k1", name: "p1" },
    { key: "k2", name: "p2" },
    { key: "k3", name: "p3" },
  ],
} as unknown as SystemStatus;

const props = (f: Partial<Filters> = {}, o: Partial<FilterBarProps> = {}): FilterBarProps => ({
  filters: { ...EMPTY, ...f },
  onChange: () => {},
  entries: es,
  system,
  total: 3,
  shown: 3,
  mobile: false,
  cols: [],
  onCols: () => {},
  counts: new Map<Status, number>([
    ["draft", 2],
    ["qa", 1],
  ]),
  ...o,
});
const desk = (f?: Partial<Filters>, o?: Partial<FilterBarProps>) =>
  renderToString(<FilterBar {...props(f, o)} />);

test("chip summaries: All, one value, first +n, labels via labels.ts", () => {
  expect(summary([])).toBe("All");
  expect(summary(["a"])).toBe("a");
  expect(summary(["a", "b", "c"])).toBe("a +2");
  const f = { ...EMPTY, repos: ["r1", "r2"], flags: ["waiting-human" as const] };
  expect(chipValue(f, "repo", system)).toBe("Org/one +1");
  expect(chipValue(f, "flag", system)).toBe("Waiting on you");
  expect(chipValue(f, "project", system)).toBe("All");
  expect(desk({ projects: ["k2"] })).toContain(
    '<span class="px-fb-chip__label">Project</span> <span class="px-fb-chip__value">p2</span>',
  );
  expect(desk({ projects: ["nope"] })).toContain(
    '<span class="px-fb-chip__label">Project</span> <span class="px-fb-chip__value">nope</span>',
  );
});

test("count prop replaces the item count, e.g. Loading items", () => {
  const h = desk({}, { count: "Loading items" });
  expect(h).toContain('<span class="px-fb-count">Loading items</span>');
  expect(h).not.toContain("3 items");
});

test("count text and Clear filters visibility", () => {
  const none = desk();
  expect(none).toContain(">3 items<");
  expect(none).not.toContain("Clear filters");
  expect(none).toContain('<kbd class="px-fb-kbd">/</kbd>');
  const some = desk({ mine: true }, { shown: 1 });
  expect(some).toContain(">1 of 3 items<");
  expect(some).toContain("Clear filters");
  const typed = desk({ text: "x" });
  expect(typed).toContain("Clear filters");
  expect(typed).toContain('aria-label="Clear search"');
  expect(typed).not.toContain("px-fb-kbd");
  const hidden = desk({}, { cols: ["draft", "pr"] });
  expect(hidden).toContain(">2 of 3 items · 1 in hidden columns<");
  expect(hidden).not.toContain("Clear filters");
  expect(desk({}, { cols: [...STATUSES] })).toContain(">3 items<");
});

test("search input accepts at most 200 characters (R2.5)", () => {
  expect(desk()).toMatch(/<input[^>]*aria-label="Search items"[^>]*maxLength="200"/i);
});

test("menu rows: projects by key from system.projects, counts, repos of chosen projects, zero-count flags disabled", () => {
  const more = [
    ...es,
    entry("B-2", { project: "p2", repo: "r3" }),
    entry("B-3", { project: "p2" }),
  ];
  expect(rows("project", more, EMPTY, system)).toEqual([
    { key: "k2", label: "p2", count: 3 },
    { key: "k1", label: "p1", count: 2 },
  ]);
  expect(rows("project", more, { ...EMPTY, projects: ["k3"] }, system).at(-1)).toEqual({
    key: "k3",
    label: "p3",
    count: 0,
  });
  expect(rows("repo", more, EMPTY, system).map((r) => [r.label, r.count])).toEqual([
    ["Org/one", 2],
    ["r3", 2],
    ["r2", 1],
  ]);
  expect(rows("repo", es, { ...EMPTY, projects: ["k1"] }, system)).toEqual([
    { key: "r1", label: "Org/one", count: 1 },
    { key: "r2", label: "r2", count: 1 },
  ]);
  const flags = rows("flag", es, EMPTY, system);
  expect(flags.map((r) => r.label)).toEqual([
    "Blocked",
    "Waiting on you",
    "Waiting on foreman",
    "Needs attention",
    "Paused",
    "Tampered",
  ]);
  expect(flags[0].count).toBe(2);
  const html = renderToString(
    <FilterMenu
      dim="flag"
      rows={flags}
      selected={["blocked"]}
      empty=""
      onChange={() => {}}
      onClose={() => {}}
      opener={{ current: null }}
    />,
  );
  expect(html).not.toContain("Filter");
  expect(html.match(/disabled/g)?.length).toBe(4);
  expect(html).toContain("Clear");
  expect(html).toContain("Done");
  const proj = renderToString(
    <FilterMenu
      dim="project"
      rows={rows("project", es, EMPTY, system)}
      selected={[]}
      empty=""
      onChange={() => {}}
      onClose={() => {}}
      opener={{ current: null }}
    />,
  );
  expect(proj).toContain('placeholder="Filter projects"');
  expect(proj).toContain('<span class="px-fb-row__count">2</span>');
});

test("unchoosing a project drops its repos", () => {
  const f = { ...EMPTY, projects: ["k1", "k2"], repos: ["r1", "r3"] };
  expect(withDim(f, "project", ["k1"], es, system)).toEqual({
    ...f,
    projects: ["k1"],
    repos: ["r1"],
  });
  expect(withDim(f, "flag", ["paused"], es, system).repos).toEqual(["r1", "r3"]);
  expect(withDim(f, "project", ["nope"], es, system).projects).toEqual(["nope"]);
});

type Node = VNode<{
  children?: ComponentChildren;
  footer?: ComponentChildren;
  onClick?: () => void;
  "aria-label"?: string;
}>;
function find(v: ComponentChildren, text: string, clickable = true): Node | undefined {
  for (const c of toChildArray(v)) {
    if (typeof c !== "object") continue;
    const n = c as Node;
    const kids = toChildArray(n.props.children);
    const named = kids.includes(text) || n.props["aria-label"] === text;
    if (named && (!clickable || typeof n.props.onClick === "function")) return n;
    const hit = find(n.props.children, text, clickable) ?? find(n.props.footer, text, clickable);
    if (hit) return hit;
  }
}

test("mobile sheet swap: one sheet at a time, Done returns to Filters", () => {
  const set = vi.fn<(v: SheetView) => void>();
  const onChange = vi.fn();
  const p = props({ projects: ["k1", "k2"] }, { onChange, shown: 2, mobile: true });

  const filters = sheet("filters", set, p);
  expect(filters.props.title).toBe("Filters");
  expect(find(filters, "+1", false)).toBeDefined();
  find(filters, "Remove p1")?.props.onClick?.();
  expect(onChange).toHaveBeenLastCalledWith({ ...p.filters, projects: ["k2"] });
  find(filters, "Project")?.props.onClick?.();
  expect(set).toHaveBeenLastCalledWith("project");
  find(filters, "Flag")?.props.onClick?.();
  expect(set).toHaveBeenLastCalledWith("flag");
  find(filters, "Show 2 items")?.props.onClick?.();
  expect(set).toHaveBeenLastCalledWith(null);

  const repo = sheet("repo", set, p);
  expect(repo.props.title).toBe("Repo");
  expect(find(repo, "Repos of p1 and p2.", false)).toBeDefined();
  find(repo, "Done")?.props.onClick?.();
  expect(set).toHaveBeenLastCalledWith("filters");
  find(repo, "Clear")?.props.onClick?.();
  expect(onChange).toHaveBeenLastCalledWith({ ...p.filters, repos: [] });

  const none = { ...p, filters: EMPTY, entries: [] };
  expect(renderToString(sheet("repo", set, none))).toContain("No repos with items");
  expect(renderToString(sheet("repo", set, { ...none, system: null }))).toContain("Not loaded yet");

  const html = renderToString(<FilterBar {...p} filters={{ ...p.filters, mine: true }} />);
  expect(html).toContain('<span class="px-badge px-badge--accent">2</span>');
  expect(html).toContain("Clear Project");
  expect(html).not.toContain("px-sheet");
  expect(listText(["a", "b", "c"])).toBe("a, b and c");
});

test("badge counts sheet dimensions, not search text; active() still counts text", () => {
  const f = {
    ...EMPTY,
    text: "watch",
    projects: ["k1"],
    flags: ["waiting-human" as const],
    mine: true,
  };
  expect(active(f)).toBe(4);
  const html = renderToString(<FilterBar {...props(f, { mobile: true })} />);
  expect(html).toContain('<span class="px-badge px-badge--accent">3</span>');
});
