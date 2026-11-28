import { expect, test } from "vitest";
import type { Needs, Status } from "../api";
import { commandFor, dialogFor } from "./needs";

const STATUSES: Status[] = [
  "draft",
  "planned",
  "specifying",
  "in-progress",
  "code-review",
  "qa",
  "pr",
  "done",
  "abandoned",
];
const KEYS = ["reason", "quote", "override", "confirmDrop", "supersededBy", "prRef"] as const;
const combos: Needs[] = Array.from(
  { length: 1 << KEYS.length },
  (_, i) => Object.fromEntries(KEYS.map((k, b) => [k, !!(i & (1 << b))])) as Needs,
);
const input = { reason: "why", supersededBy: "it_2", quote: "q", pr: 7 };

test("every Needs combination x target x hold -> dialog and command body", () => {
  for (const to of STATUSES)
    for (const n of combos)
      for (const hold of [undefined, "code-review", "qa"] as const) {
        const d = dialogFor(to, n, hold);
        const want =
          to === "abandoned"
            ? "abandon"
            : hold
              ? "override"
              : n.confirmDrop || n.reason || n.quote || n.prRef
                ? "move-back"
                : "none";
        expect(d, `${to} ${hold} ${JSON.stringify(n)}`).toBe(want);
        expect(commandFor(to, n, input, hold)).toEqual(
          d === "override"
            ? { kind: "override", reason: "why" }
            : { kind: "move", to, reason: "why", quote: "q", supersededBy: "it_2", pr: 7 },
        );
      }
});

test("no input sends nulls; empty text fields send null", () => {
  const none = combos[0];
  const empty = {
    kind: "move",
    to: "planned",
    reason: null,
    quote: null,
    supersededBy: null,
    pr: null,
  };
  expect(commandFor("planned", none, {})).toEqual(empty);
  expect(commandFor("planned", none, { reason: "", supersededBy: "", quote: "" })).toEqual(empty);
  expect(commandFor("abandoned", { ...none, reason: true }, { reason: "dup" })).toEqual({
    ...empty,
    to: "abandoned",
    reason: "dup",
  });
});

test("an assignee need sends request-start and opens no dialog (DS8)", () => {
  const n: Needs = { ...combos[0], assignee: true };
  expect(dialogFor("in-progress", n)).toBe("none");
  expect(commandFor("in-progress", n, input)).toEqual({ kind: "request-start" });
  expect(commandFor("specifying", n, {})).toEqual({ kind: "request-start" });
});
