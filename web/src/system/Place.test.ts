import { expect, test } from "vitest";
import type { ProjectSaved } from "../api";
import { changes, type Own, prune, savedText } from "./Place";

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

test("a git off or removal that is done with a reason is what the others wait for", () => {
  const p = (project: string, did: ProjectSaved["did"], code?: "place-first" | "write-failed") => ({
    project,
    did,
    code: code === "place-first" ? ("failed" as const) : ("done" as const),
    reason: code ? { code, repo: null, text: "server words" } : null,
    git: false,
    textInRepo: true,
    held: 1,
    repos: 2,
    computer: null,
  });
  const text = (...projects: ProjectSaved[]) =>
    savedText({ expert: "pe_0000000001", complete: false, editSaved: false, projects }, []).text;
  const alpha = p("alpha", "edited", "place-first");
  const part = "Saved only in part. The edit was not saved. alpha waits until";
  expect(text(alpha, p("beta", "git-off"), p("gamma", "git-off", "write-failed"))).toBe(
    `${part} git is off in gamma.`,
  );
  expect(text(alpha, p("gamma", "removed", "write-failed"))).toBe(
    `${part} the expert is removed from gamma.`,
  );
});
