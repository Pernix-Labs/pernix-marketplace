import { expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { Ci, ItemView, PrState } from "../api";
import { prView } from "./pr";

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
  ["green", "PASS"],
  ["pending", "Running"],
  [{ red: "own" }, "FAIL"],
] as [Ci, string][])("ci %j -> %s", (ci, result) =>
  expect(prView(view(pr(ci)))).toEqual({
    checks: [{ name: "CI", result, age: 1234 }],
    prUrl: null,
    runUrl: null,
  }),
);
