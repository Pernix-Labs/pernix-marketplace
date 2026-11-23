import { expect, test } from "vitest";
import type { BoardEntry } from "../api/BoardEntry";
import type { Status } from "../api/Status";
import { columns, STATUSES } from "./order";

const e = (id: string, status: Status, statusSince: number, title = id) =>
  ({ id, status, statusSince, title }) as BoardEntry;

test("nine columns in lifecycle order, sorted by statusSince then id", () => {
  const m = columns([e("c", "qa", 5), e("b", "qa", 1), e("a", "qa", 5), e("d", "done", 0)]);
  expect([...m.keys()]).toEqual(STATUSES);
  expect(m.get("qa")).toEqual(["b", "a", "c"]);
  expect(m.get("done")).toEqual(["d"]);
  expect(m.get("draft")).toEqual([]);
});

test("a card whose fields change keeps its slot", () => {
  const prev = columns([e("a", "qa", 1), e("b", "qa", 2)]);
  const next = columns([e("a", "qa", 9, "renamed"), e("b", "qa", 2)], prev);
  expect(next.get("qa")).toEqual(["a", "b"]);
});

test("a card leaving or entering re-sorts the column (R1.8)", () => {
  const prev = columns([e("a", "qa", 1), e("b", "qa", 2), e("c", "qa", 3)]);
  const kept = columns([e("a", "qa", 9), e("b", "qa", 2), e("c", "qa", 3)], prev);
  expect(kept.get("qa")).toEqual(["a", "b", "c"]);
  const left = columns([e("a", "qa", 9), e("c", "qa", 3), e("b", "pr", 4)], kept);
  expect(left.get("qa")).toEqual(["c", "a"]);
  expect(left.get("pr")).toEqual(["b"]);
  const entered = columns([e("a", "qa", 9), e("c", "qa", 3), e("d", "qa", 5)], left);
  expect(entered.get("qa")).toEqual(["c", "d", "a"]);
  const untouched = columns([e("a", "qa", 1), e("c", "qa", 3), e("d", "qa", 5)], entered);
  expect(untouched.get("qa")).toEqual(["c", "d", "a"]); // field change only: slots kept
});

test("filter change resets to sort order", () => {
  const prev = columns([e("a", "qa", 1), e("b", "qa", 2)]);
  const changed = [e("a", "qa", 9), e("b", "qa", 2)];
  expect(columns(changed, prev).get("qa")).toEqual(["a", "b"]);
  expect(columns(changed).get("qa")).toEqual(["b", "a"]);
});
