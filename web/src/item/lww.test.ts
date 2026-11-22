import { expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { HistoryView, Op } from "../api";
import { lwwNotice } from "./lww";

const status: Op = { status: { from: "planned", to: "in-progress", reason: null, quote: null } };
const lww: Op = { lww: { wonAt: 2, lostAt: 1, itemMd: "", state: "" } };
const title: Op = { title: { from: "a", to: "b" } };
const ev = (op: Op, at: number, i: number): HistoryView => ({
  id: { item: "it_1", key: `k${i}`, group: i },
  at,
  actor: "human",
  channel: "ui",
  op,
});
const notice = (...ops: [Op, number][]) =>
  lwwNotice({ ...item("it_1"), history: ops.map(([op, at], i) => ev(op, at, i)) });
const shown = {
  title: "Edited on two machines",
  body: "The newer change won. The other value is in History.",
};

test("no history -> null", () => expect(notice()).toBeNull());
test("status only -> null", () => expect(notice([status, 1])).toBeNull());
test("lww with no status -> shown", () => expect(notice([lww, 1])).toEqual(shown));
test("lww after status -> shown", () =>
  expect(notice([status, 1], [lww, 2], [title, 3])).toEqual(shown));
test("status after lww -> null", () => expect(notice([lww, 1], [status, 2])).toBeNull());
test("equal at: API order decides, lww last -> shown", () =>
  expect(notice([status, 5], [lww, 5])).toEqual(shown));
test("equal at: API order decides, status last -> null", () =>
  expect(notice([lww, 5], [status, 5])).toBeNull());
test("older at but later in API order -> shown", () =>
  expect(notice([status, 9], [lww, 1])).toEqual(shown));
test("string op is ignored", () => expect(notice([lww, 1], ["cleanup", 2])).toEqual(shown));
