import { expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { SealView as Seal } from "../api";
import { sealView } from "./seal";

test.each(["unchecked", "match"] as Seal[])("seal %s -> null", (seal) =>
  expect(sealView({ ...item("it_1"), seal })).toBeNull(),
);

test("mismatch -> tampered notice", () =>
  expect(sealView({ ...item("it_1"), seal: "mismatch" })).toEqual({
    title: "Tampered after sealing",
    body: "This item's files no longer match its seal.",
    files: [],
    showChanges: null,
    restore: false,
  }));
