import { afterEach, expect, test, vi } from "vitest";
import type { BoardEntry } from "../api/BoardEntry";
import {
  active,
  applyFilters,
  EMPTY,
  type Filters,
  load,
  matchesText,
  projectsOf,
  prune,
  reposOf,
  save,
} from "./filters";

const entry = (id: string, o: Partial<BoardEntry> = {}): BoardEntry => ({
  id,
  type: "one-off",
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
  ({ kind, reason: {}, raisedAt: 0 }) as unknown as BoardEntry["flags"][number];

const es = [
  entry("A-1", { project: "p1", repo: "r1", type: "spec", assignee: "human" }),
  entry("A-2", { project: "p1", repo: "r2", flags: [flag("blocked")] }),
  entry("B-1", { project: "p2", repo: "r3", flags: [flag("waiting-human")], title: "Fix Login" }),
  entry("B-2", { project: "p2", repo: "r3", type: "spec" }),
];
const ids = (f: Partial<Filters>) => applyFilters(es, { ...EMPTY, ...f }).map((e) => e.id);

test("AND across dimensions, OR within", () => {
  expect(ids({})).toEqual(["A-1", "A-2", "B-1", "B-2"]);
  expect(ids({ projects: ["p1", "p2"] })).toHaveLength(4);
  expect(ids({ types: ["spec"] })).toEqual(["A-1", "B-2"]);
  expect(ids({ types: ["spec"], projects: ["p2"] })).toEqual(["B-2"]);
  expect(ids({ flags: ["blocked", "waiting-human"] })).toEqual(["A-2", "B-1"]);
  expect(ids({ flags: ["blocked"], repos: ["r3"] })).toEqual([]);
});

test("mine is assignee human or a waiting-human flag", () => {
  expect(ids({ mine: true })).toEqual(["A-1", "B-1"]);
});

test("text matches id and title, case-insensitive", () => {
  expect(ids({ text: "b-1" })).toEqual(["B-1"]);
  expect(ids({ text: " login " })).toEqual(["B-1"]);
  expect(matchesText(es[0], "")).toBe(true);
  expect(matchesText(es[0], "nope")).toBe(false);
});

test("projects with counts, repos narrowed by projects", () => {
  expect(projectsOf(es)).toEqual([
    { key: "p1", count: 2 },
    { key: "p2", count: 2 },
  ]);
  expect(reposOf(es, [])).toEqual(["r1", "r2", "r3"]);
  expect(reposOf(es, ["p1"])).toEqual(["r1", "r2"]);
});

test("prune drops gone values and repos of unchosen projects", () => {
  const f: Filters = { ...EMPTY, projects: ["p1", "gone"], repos: ["r1", "r3", "rx"] };
  expect(prune(f, es)).toEqual({ ...EMPTY, projects: ["p1"], repos: ["r1"] });
  expect(prune({ ...EMPTY, repos: ["r3", "rx"] }, es).repos).toEqual(["r3"]);
});

test("active counts applied dimensions", () => {
  expect(active(EMPTY)).toBe(0);
  expect(active({ ...EMPTY, text: "  " })).toBe(0);
  expect(
    active({
      projects: ["p"],
      repos: ["r"],
      mine: true,
      types: ["spec"],
      flags: ["paused"],
      text: "x",
    }),
  ).toBe(6);
});

const memory = (init: Record<string, string> = {}) => ({
  data: init,
  getItem: (k: string) => init[k] ?? null,
  setItem: (k: string, v: string) => {
    init[k] = v;
  },
});
afterEach(() => vi.unstubAllGlobals());

test("persistence round trip", () => {
  const m = memory();
  vi.stubGlobal("localStorage", m);
  expect(load()).toEqual(EMPTY);
  const f: Filters = {
    projects: ["p1"],
    repos: ["r1"],
    mine: true,
    types: ["spec"],
    flags: ["blocked"],
    text: "x",
  };
  save(f);
  expect(JSON.parse(m.data["pernix.board.filters"])).toEqual({ v: 1, ...f });
  expect(load()).toEqual(f);
});

test("corrupt or throwing storage yields EMPTY", () => {
  for (const raw of ["{", '{"v":2}', '{"v":1,"projects":"p"}', "null"]) {
    vi.stubGlobal("localStorage", memory({ "pernix.board.filters": raw }));
    expect(load()).toEqual(EMPTY);
  }
  const boom = () => {
    throw new Error("denied");
  };
  vi.stubGlobal("localStorage", { getItem: boom, setItem: boom });
  expect(load()).toEqual(EMPTY);
  expect(() => save(EMPTY)).not.toThrow();
});
