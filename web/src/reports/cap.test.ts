import { expect, test } from "vitest";
import { capTitle, ordinal } from "./cap";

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
