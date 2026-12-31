import { expect, test } from "vitest";
import { changes, type Own, prune } from "./Place";

const saved = new Map([
  ["alpha", true],
  ["beta", false],
]);
const own = (...c: [string, boolean, boolean][]): Own =>
  new Map(c.map(([p, on, git]) => [p, { on, git }]));

test("only changed rows are sent: tick is add, untick is remove, a git choice alone is git", () => {
  expect(changes(saved, new Map())).toEqual([]);
  expect(
    changes(saved, own(["alpha", false, true], ["beta", true, true], ["new", true, false])),
  ).toEqual([
    { op: "remove", project: "alpha" },
    { op: "git", project: "beta", git: true },
    { op: "add", project: "new", git: false },
  ]);
});

test("a change taken back is not sent, also when the project is removed elsewhere later", () => {
  const back = prune(
    saved,
    own(["alpha", true, true], ["beta", true, false], ["new", false, true]),
  );
  expect(changes(saved, back)).toEqual([]);
  expect(changes(new Map([["beta", false]]), back)).toEqual([]);
});
