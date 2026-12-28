import { expect, test, vi } from "vitest";
import type { BoardEntry } from "../api/BoardEntry";
import type { Status } from "../api/Status";
import { columns, STATUSES } from "./order";

const e = (id: string, status: Status, statusSince: number, title = id) =>
  ({ id, status, statusSince, title }) as BoardEntry;
const valued = (id: string, status: Status, statusSince: number, o: Partial<BoardEntry>) =>
  ({ ...e(id, status, statusSince), ...o }) as BoardEntry;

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

test("Draft and Planned: priority, then size, missing priority as Medium, missing size after Large; other columns keep statusSince", () => {
  const m = columns([
    valued("c", "planned", 0, { priority: "medium" }),
    valued("g", "planned", 4, { priority: "low" }),
    valued("b", "planned", 1, { size: "tiny" }),
    valued("m", "planned", 9, { priority: "medium", size: "tiny" }),
    valued("a", "planned", 5, { priority: "high", size: "small" }),
    valued("d", "planned", 6, { priority: "medium", size: "large" }),
    valued("u", "planned", 7, { priority: "urgent", size: "large" }),
    valued("q1", "qa", 3, { priority: "low", size: "large" }),
    valued("q2", "qa", 1, { priority: "urgent", size: "tiny" }),
  ]);
  expect(m.get("planned")).toEqual(["u", "a", "b", "m", "d", "c", "g"]);
  expect(m.get("qa")).toEqual(["q2", "q1"]);
});

test("a priority change re-sorts Planned (R6.4)", () => {
  const before = [
    valued("p1", "planned", 1, { priority: "low", size: "tiny" }),
    valued("p2", "planned", 2, { priority: "high", size: "tiny" }),
  ];
  const prev = columns(before);
  expect(prev.get("planned")).toEqual(["p2", "p1"]);
  const next = [
    valued("p1", "planned", 1, { priority: "urgent", size: "tiny" }),
    valued("p2", "planned", 2, { priority: "high", size: "tiny" }),
  ];
  expect(columns(next, prev, before).get("planned")).toEqual(["p1", "p2"]);
});

test("a statusSince change and a category change keep slots in Planned", () => {
  const before = [
    valued("a", "planned", 1, { priority: "medium", size: "small", category: "bug" }),
    valued("b", "planned", 2, { priority: "medium", size: "small", category: "feature" }),
  ];
  const prev = columns(before);
  const next = [
    valued("a", "planned", 9, { priority: "medium", size: "small", category: "chore" }),
    valued("b", "planned", 2, { priority: "medium", size: "small", category: "nfr" }),
  ];
  expect(columns(next, prev, before).get("planned")).toEqual(["a", "b"]);
});

test("newest first reverses time order in every column but Draft and Planned (it_6e089dff77)", () => {
  const list = [
    e("q1", "qa", 1),
    e("q2", "qa", 2),
    e("d1", "done", 1),
    e("d2", "done", 2),
    valued("p1", "planned", 1, { priority: "high" }),
    valued("p2", "planned", 2, { priority: "high" }),
    valued("p3", "planned", 3, { priority: "urgent" }),
    e("r1", "draft", 1),
    e("r2", "draft", 2),
  ];
  const oldest = columns(list);
  const newest = columns(list, undefined, list, true);
  expect(oldest.get("qa")).toEqual(["q1", "q2"]);
  expect(newest.get("qa")).toEqual(["q2", "q1"]);
  expect(newest.get("done")).toEqual(["d2", "d1"]);
  for (const s of ["draft", "planned"] as const) expect(newest.get(s)).toEqual(oldest.get(s));
  expect(newest.get("planned")).toEqual(["p3", "p1", "p2"]);
});

test("no saved choice shows newest first; a saved oldest choice survives a reload", async () => {
  const saved = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => saved.get(k) ?? null,
    setItem: (k: string, v: string) => void saved.set(k, v),
    removeItem: (k: string) => void saved.delete(k),
  });
  vi.resetModules();
  expect((await import("./order")).newest.get()).toBe(true);
  (await import("./order")).setNewest(false);
  vi.resetModules();
  expect((await import("./order")).newest.get()).toBe(false);
  vi.unstubAllGlobals();
});
