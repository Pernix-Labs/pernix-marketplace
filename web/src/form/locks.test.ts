import { describe, expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { Field } from "../api";
import { locksOf } from "./locks";

describe("locks from ItemView.locks", () => {
  test("every Field maps to its form key; assignee is ignored", () => {
    const locks: Field[] = [
      "type",
      "project",
      "repo",
      "agent",
      "model",
      "effort",
      "title",
      "description",
      "dependency",
      { skip: "qa" },
      { "auto-approve": "design" },
      "auto-merge",
      "assignee",
    ];
    expect([...locksOf({ ...item("it_1"), locks })].sort()).toEqual(
      [
        "type",
        "project",
        "repo",
        "agent",
        "model",
        "effort",
        "title",
        "description",
        "deps",
        "skips",
        "autoApprove",
        "autoMerge",
      ].sort(),
    );
  });
  test("absent or only assignee -> empty set", () => {
    expect(locksOf({ ...item("it_1"), locks: undefined }).size).toBe(0);
    expect(locksOf({ ...item("it_1"), locks: ["assignee"] }).size).toBe(0);
  });
});
