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

test("tampered files, actions", () => {
  const tampered = [
    { path: "item.md", change: "changed" as const },
    { path: "notes/extra.md", change: "added" as const },
  ];
  expect(sealView({ ...item("it_1"), seal: "mismatch", tampered })).toEqual({
    title: "Tampered after sealing",
    body: "2 files differ from the seal: item.md, notes/extra.md.",
    files: ["item.md", "notes/extra.md"],
    showChanges: "Show changes",
    restore: true,
  });
  expect(sealView({ ...item("it_1"), seal: "mismatch", tampered: tampered.slice(1) })?.body).toBe(
    "1 file differs from the seal: notes/extra.md.",
  );
  expect(sealView({ ...item("it_1"), seal: "mismatch", tampered: [] })?.restore).toBe(false);
});
