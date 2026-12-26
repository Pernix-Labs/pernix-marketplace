import { expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { Check, Ci, ItemView, PrState } from "../api";
import { https, prView } from "./pr";

const pr = (ci: Ci): PrState => ({
  number: 7,
  head: "abc",
  ci,
  ciAt: 1234,
  conflict: false,
  verdict: "pending",
  verdictAt: null,
  permission: null,
  merged: null,
  cleanupDone: false,
});
const view = (p: PrState | null): ItemView => ({ ...item("it_1"), pr: p });

test("no PR -> null", () => expect(prView(view(null))).toBeNull());

test.each([
  ["green", false, "No checks", "PASS"],
  ["pending", false, "No check has started", "Running"],
  ["pending", true, "Checks do not run while the PR conflicts", "Running"],
  [{ red: "own" }, false, "CI", "FAIL"],
] as [Ci, boolean, string, string][])("ci %j conflict %s -> %s %s", (ci, conflict, name, result) =>
  expect(prView(view({ ...pr(ci), conflict }))).toEqual({
    rows: [{ name, result, age: 1234, href: null }],
    prHref: null,
    runHref: null,
    failing: null,
  }),
);

const check = (name: string, state: Check["state"], url?: string): Check => ({
  name,
  state,
  at: 50,
  ...(url === undefined ? {} : { url }),
});

test("per-job checks and URLs", () => {
  const p: PrState = {
    ...pr({ red: "own" }),
    checks: [
      check("lint", "pass", "https://ci.example.test/run/1/lint"),
      check("unit", "fail", "http://ci.example.test/run/1/unit"),
      check("e2e", "running", "https://user:pass@ci.example.test/run/1/e2e"),
      check("unit", "fail", "not a url"),
      check("docs", "pass"),
    ],
    runUrl: "https://ci.example.test/run/1",
  };
  expect(prView({ ...view(p), prUrl: "https://git.example.test/o/r/pull/7" })).toEqual({
    rows: [
      { name: "lint", result: "PASS", age: 50, href: "https://ci.example.test/run/1/lint" },
      { name: "unit", result: "FAIL", age: 50, href: null },
      { name: "e2e", result: "Running", age: 50, href: null },
      { name: "unit", result: "FAIL", age: 50, href: null },
      { name: "docs", result: "PASS", age: 50, href: null },
    ],
    prHref: "https://git.example.test/o/r/pull/7",
    runHref: "https://ci.example.test/run/1",
    failing: "unit",
  });
  for (const bad of [
    "http://ci.example.test/x",
    "https://",
    "https://user@ci.example.test/x",
    "https://:pass@ci.example.test/x",
    "javascript:alert(1)",
    "::",
    "",
  ])
    expect(https(bad)).toBeNull();
  expect(https(undefined)).toBeNull();
  expect(prView({ ...view({ ...p, runUrl: "http://ci.example.test/run/1" }) })?.runHref).toBeNull();
});

test.each([[undefined], [[]]] as [Check[] | undefined][])(
  "no checks: single CI row, no Open run (checks %j)",
  (checks) =>
    expect(
      prView({
        ...view({ ...pr({ red: "own" }), checks, runUrl: "https://ci.example.test/run/1" }),
        prUrl: "https://git.example.test/o/r/pull/7",
      }),
    ).toEqual({
      rows: [{ name: "CI", result: "FAIL", age: 1234, href: null }],
      prHref: "https://git.example.test/o/r/pull/7",
      runHref: null,
      failing: null,
    }),
);
