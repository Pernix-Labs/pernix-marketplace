import { expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import { locksOf } from "./locks";

test("no locks known before Save today (Q2)", () => {
  expect(locksOf(item("it_1")).size).toBe(0);
  expect(locksOf({ ...item("it_1"), assignee: "human", status: "pr" }).size).toBe(0);
});
