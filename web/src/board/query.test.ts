import { afterEach, expect, test, vi } from "vitest";
import { EMPTY, type Filters } from "./filters";
import { forgetLegacy, migrate } from "./legacy";
import * as query from "./query";
import { decode, dialogHref, encode, lastQuery, remember, splitDialog } from "./query";

const full: Filters = {
  projects: ["orca-1", "a/b c"],
  repos: ["r1", "r2"],
  mine: true,
  types: ["spec", "task"],
  flags: ["blocked"],
  text: "fix login",
};

test("round trip with multi-values, stable key order, empty values left out", () => {
  const q = encode(full, "qa", ["pr", "draft"]);
  expect(q).toBe(
    "project=orca-1&project=a%2Fb+c&repo=r1&repo=r2&mine=1&type=spec&type=task&flag=blocked&q=fix+login&status=qa&column=pr&column=draft",
  );
  expect(decode(q)).toEqual({ f: full, status: "qa", cols: ["pr", "draft"] });
  expect(encode(EMPTY, null)).toBe("");
  expect(decode("")).toEqual({ f: EMPTY, status: null, cols: [] });
  expect(encode({ ...EMPTY, types: ["spec"] }, "draft")).toBe("type=spec&status=draft");
});

test("unknown values stay; an unknown status reads as null; an unknown column is dropped", () => {
  expect(decode("project=nope&repo=rx&type=epic&flag=odd&status=limbo")).toEqual({
    f: { ...EMPTY, projects: ["nope"], repos: ["rx"], types: ["epic"], flags: ["odd"] },
    status: null,
    cols: [],
  });
  expect(decode("column=limbo&column=qa").cols).toEqual(["qa"]);
  expect(decode("mine=yes").f.mine).toBe(false);
});

const memory = (init: Record<string, string> = {}) => ({
  data: init,
  getItem: (k: string) => init[k] ?? null,
  setItem: (k: string, v: string) => {
    init[k] = v;
  },
  removeItem: (k: string) => {
    delete init[k];
  },
});
afterEach(() => vi.unstubAllGlobals());

test("remember and lastQuery use pernix.board.query; throwing storage reads null", () => {
  const m = memory();
  vi.stubGlobal("localStorage", m);
  expect(lastQuery()).toBeNull();
  remember("mine=1");
  expect(m.data["pernix.board.query"]).toBe("mine=1");
  expect(lastQuery()).toBe("mine=1");
  const boom = () => {
    throw new Error("denied");
  };
  vi.stubGlobal("localStorage", { getItem: boom, setItem: boom });
  expect(lastQuery()).toBeNull();
  expect(() => remember("x")).not.toThrow();
});

const legacy = (projects: string[]) =>
  JSON.stringify({
    v: 1,
    projects,
    repos: ["r1"],
    mine: false,
    types: ["spec"],
    flags: [],
    text: "",
  });
const rows = [
  { key: "orca-1", name: "pernix-e2e-sandbox" },
  { key: "orca-2", name: "twin" },
  { key: "orca-3", name: "twin" },
];

test("the legacy migration is not in query.ts, which is on the entry chunk", () => {
  expect(query).not.toHaveProperty("migrate");
  expect(query).not.toHaveProperty("forgetLegacy");
});

test("migrate maps legacy project names to keys and keeps the value until forgetLegacy", () => {
  const m = memory({ "pernix.board.filters": legacy(["pernix-e2e-sandbox"]) });
  vi.stubGlobal("localStorage", m);
  expect(migrate(rows)).toBe("project=orca-1&repo=r1&type=spec");
  expect(m.data["pernix.board.filters"]).toBeDefined();
  forgetLegacy();
  expect(migrate(rows)).toBeNull();
});

test("migrate drops a name with no match or two matches", () => {
  vi.stubGlobal("localStorage", memory({ "pernix.board.filters": legacy(["gone", "twin"]) }));
  expect(migrate(rows)).toBe("repo=r1&type=spec");
});

test("migrate of a corrupt legacy value yields null", () => {
  for (const raw of ["{", '{"v":2}', '{"v":1,"projects":"p"}', "null"]) {
    const m = memory({ "pernix.board.filters": raw });
    vi.stubGlobal("localStorage", m);
    expect(migrate(rows)).toBeNull();
  }
});

const ID = "it_0123456789";

test("splitDialog strips dialog keys, keeps board key order, nulls an invalid item or tab", () => {
  expect(splitDialog(`project=a&item=${ID}&mine=1&tab=threads&thread=t1&type=spec`)).toEqual({
    board: "project=a&mine=1&type=spec",
    item: ID,
    tab: "threads",
    dialog: `item=${ID}&tab=threads&thread=t1`,
  });
  expect(splitDialog("item=it_nope&tab=edit&q=x")).toEqual({
    board: "q=x",
    item: null,
    tab: null,
    dialog: "item=it_nope&tab=edit",
  });
});

test("dialogHref: card push, same-item tab replace, everything else unmapped", () => {
  expect(dialogHref(`/items/${ID}`, "?mine=1")).toEqual({
    href: `/board?mine=1&item=${ID}`,
    replace: false,
  });
  const open = `?mine=1&item=${ID}&tab=docs&doc=design`;
  expect(dialogHref(`/items/${ID}/threads?thread=t1`, open)).toEqual({
    href: `/board?mine=1&item=${ID}&tab=threads&thread=t1`,
    replace: true,
  });
  expect(dialogHref(`/items/${ID}/docs?doc=tasks`, open)).toEqual({
    href: `/board?mine=1&item=${ID}&tab=docs&doc=tasks`,
    replace: true,
  });
  expect(dialogHref("/items/it_abcdefabcd", open)).toBeNull();
  expect(dialogHref(`/items/${ID}/edit`, open)).toBeNull();
  expect(dialogHref(`/items/${ID}/attachments/at_0123456789`, open)).toBeNull();
});

test("dialogHref: an item tab path with no dialog open opens the dialog at that tab (Waiting on you chip)", () => {
  expect(dialogHref(`/items/${ID}/threads?thread=th_0123456789`, "?mine=1")).toEqual({
    href: `/board?mine=1&item=${ID}&tab=threads&thread=th_0123456789`,
    replace: false,
  });
  expect(dialogHref(`/items/${ID}/threads`, "?mine=1")).toEqual({
    href: `/board?mine=1&item=${ID}&tab=threads`,
    replace: false,
  });
});
