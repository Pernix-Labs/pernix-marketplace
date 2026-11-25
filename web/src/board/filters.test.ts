import { afterEach, expect, test, vi } from "vitest";
import type { BoardEntry } from "../api/BoardEntry";
import type { SearchHits } from "../api/SearchHits";
import type { Result } from "../client/http";
import {
  active,
  applyFilters,
  EMPTY,
  searchText as entrySearch,
  type Filters,
  hits,
  load,
  matchesText,
  projectsOf,
  prune,
  reposOf,
  save,
} from "./filters";
import { SEARCH_DEBOUNCE_MS, searchText } from "./search";

const q = vi.hoisted(() => ({
  sent: [] as Array<{ text: string; res: (r: Result<SearchHits>) => void }>,
}));
vi.mock("../client/search", () => ({
  boardSearch: (text: string) => new Promise((res) => q.sent.push({ text, res })),
}));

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

const found = (...ids: string[]): Result<SearchHits> => ({
  ok: true,
  value: { ids, at: 0 },
  status: 200,
});
const searched = (text: string) =>
  applyFilters(es, { ...EMPTY, text }, hits.get()).map((e) => e.id);
async function settle(i: number, r: Result<SearchHits>) {
  q.sent[i].res(r);
  await vi.advanceTimersByTimeAsync(0);
}
function fresh() {
  vi.useFakeTimers();
  searchText("");
  q.sent.length = 0;
}
afterEach(() => vi.useRealTimers());

test("text filter uses daemon search hits", async () => {
  fresh();
  searchText(" about ");
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  expect(q.sent.map((s) => s.text)).toEqual(["about"]);
  await settle(0, found("A-2", "B-2"));
  expect(hits.get()).toEqual({ text: "about", ids: new Set(["A-2", "B-2"]), pending: false });
  expect(searched("about")).toEqual(["A-2", "B-2"]);
  expect(applyFilters(es, { ...EMPTY, text: "about", types: ["spec"] }, hits.get())).toEqual([
    es[3],
  ]);
});

test("one request per debounce window, latest text", async () => {
  fresh();
  searchText("a");
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS - 1);
  searchText("ab");
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS - 1);
  searchText("abc");
  expect(q.sent).toHaveLength(0);
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  expect(q.sent.map((s) => s.text)).toEqual(["abc"]);
});

test("answer after a newer text is dropped", async () => {
  fresh();
  searchText("old");
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  searchText("new");
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settle(1, found("B-1"));
  await settle(0, found("A-1"));
  expect(hits.get()).toEqual({ text: "new", ids: new Set(["B-1"]), pending: false });
});

test("answer after clear is dropped; empty text sends nothing (R2.2, R2.3)", async () => {
  fresh();
  searchText("x");
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  searchText("  ");
  await settle(0, found("A-1"));
  expect(hits.get()).toEqual({ text: "", ids: null, pending: false });
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS * 2);
  expect(q.sent).toHaveLength(1);
  expect(searched("")).toEqual(["A-1", "A-2", "B-1", "B-2"]);
});

test("failure falls back to local id/title match (R2.6)", async () => {
  const fails: Result<SearchHits>[] = [
    { ok: false, fail: { type: "network" } },
    { ok: false, fail: { type: "http", status: 503 } },
    { ok: false, fail: { type: "api", status: 422, error: {} as never } },
  ];
  for (const r of fails) {
    fresh();
    searchText("login");
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    await settle(0, r);
    expect(hits.get()).toEqual({ text: "login", ids: null, pending: false });
    expect(searched("login")).toEqual(["B-1"]);
  }
});

test("pending keeps the previous result set (R2.7)", async () => {
  fresh();
  searchText("one");
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settle(0, found("A-1"));
  searchText("two");
  expect(hits.get()).toEqual({ text: "one", ids: new Set(["A-1"]), pending: true });
  expect(searched("two")).toEqual(["A-1"]);
});

test("board change re-runs the same text (R2.4)", async () => {
  fresh();
  searchText("x");
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settle(0, found("A-1"));
  searchText("x");
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  expect(q.sent.map((s) => s.text)).toEqual(["x", "x"]);
  await settle(1, found("A-1", "B-1"));
  expect(searched("x")).toEqual(["A-1", "B-1"]);
});

test("same-text re-run keeps pending false so No match does not flicker; new text still pends", async () => {
  fresh();
  searchText("zzz");
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settle(0, found());
  searchText(" zzz ");
  expect(hits.get()).toEqual({ text: "zzz", ids: new Set(), pending: false });
  searchText("zz");
  expect(hits.get().pending).toBe(true);
  searchText("zzz");
  expect(hits.get().pending).toBe(true);
});

test("entry loads search on the first non-empty text, local match until then", async () => {
  fresh();
  entrySearch("login");
  expect(hits.get()).toMatchObject({ text: "login", ids: null });
  expect(searched("login")).toEqual(["B-1"]);
  entrySearch("");
  await vi.dynamicImportSettled();
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  expect(q.sent).toHaveLength(0);
  expect(hits.get()).toEqual({ text: "", ids: null, pending: false });
  q.sent.length = 0;
  entrySearch("x");
  await vi.dynamicImportSettled();
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  expect(q.sent.map((s) => s.text)).toEqual(["x"]);
});

test("the first entry search pends while its request is in flight (R2.7)", async () => {
  fresh();
  vi.resetModules();
  const f = await import("./filters");
  f.searchText("about");
  expect(f.hits.get()).toEqual({ text: "about", ids: null, pending: true });
  await vi.dynamicImportSettled();
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  expect(q.sent.map((s) => s.text)).toEqual(["about"]);
  expect(f.hits.get().pending).toBe(true);
  await settle(0, found("A-2"));
  expect(f.hits.get()).toEqual({ text: "about", ids: new Set(["A-2"]), pending: false });
});

test("a failed search chunk load clears pending, local match stays (R2.6)", async () => {
  fresh();
  vi.resetModules();
  vi.doMock("./search", () => {
    throw new Error("chunk");
  });
  const f = await import("./filters");
  f.searchText("login");
  await vi.dynamicImportSettled();
  expect(f.hits.get()).toEqual({ text: "login", ids: null, pending: false });
  vi.doUnmock("./search");
});
