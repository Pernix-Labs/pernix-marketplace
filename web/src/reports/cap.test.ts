import { expect, test } from "vitest";
import { attachment } from "../../e2e/fake/fixtures";
import { capTitle, ordinal, reportOf } from "./cap";

test("ordinal: First..Fifth, else <n>th", () => {
  expect([1, 2, 3, 4, 5, 6, 12].map(ordinal)).toEqual([
    "First",
    "Second",
    "Third",
    "Fourth",
    "Fifth",
    "6th",
    "12th",
  ]);
  expect(capTitle(3, "code-review")).toBe("Third rejection from Code Review");
});

test("ordinal: English suffix past Fifth", () => {
  expect([6, 11, 12, 13, 14, 21, 22, 23, 101, 111, 112, 113, 1001].map(ordinal)).toEqual([
    "6th",
    "11th",
    "12th",
    "13th",
    "14th",
    "21st",
    "22nd",
    "23rd",
    "101st",
    "111th",
    "112th",
    "113th",
    "1001st",
  ]);
});

test("reportOf: review reports -> review, QA case reviews and runs -> qa, else null (D15)", () => {
  const kinds = [
    "file",
    "image",
    { "spec-doc": "design" },
    { "review-report": 2 },
    "qa-cases",
    "qa-case-review",
    "qa-run",
  ] as const;
  expect(kinds.map((kind) => reportOf(attachment({ kind })))).toEqual([
    null,
    null,
    null,
    "review",
    null,
    "qa",
    "qa",
  ]);
});
