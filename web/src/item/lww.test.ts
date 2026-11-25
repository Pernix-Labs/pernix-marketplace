import { h } from "preact";
import { renderToString } from "preact-render-to-string";
import { describe, expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type { HistoryView, LwwLoss, Op } from "../api";
import { fieldsText, lwwLine, lwwNotice } from "./lww";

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

describe("notice names fields and machines", () => {
  const loss = (o: Partial<LwwLoss>): Op => ({
    lww: { wonAt: 0, lostAt: 0, itemMd: "", state: "", ...o },
  });
  const hm = new Date(0).toLocaleTimeString("en-GB", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
  const body = (o: Partial<LwwLoss>) => notice([loss(o), 1])?.body;
  test("R5.1 fields and winner", () =>
    expect(body({ fields: ["title"], wonOn: "mac-7f3a" })).toBe(
      `Kept the title from mac-7f3a at ${hm}. The other value is in history.`,
    ));
  test("R5.2 both machines", () =>
    expect(body({ fields: ["title"], wonOn: "mac-7f3a", lostOn: "mac-91bc" })).toBe(
      `Kept the title from mac-7f3a at ${hm}. The other value, from mac-91bc, is in history.`,
    ));
  test("R5.3 no winner machine", () =>
    expect(body({ fields: ["title", "effort"], lostOn: "mac-91bc" })).toBe(
      `Kept the newer title and effort at ${hm}. The other value is in history.`,
    ));
  test("R5.4 no fields: today's text", () => {
    expect(body({ wonOn: "mac-7f3a" })).toBe(shown.body);
    expect(body({ fields: [], wonOn: "mac-7f3a" })).toBe(shown.body);
  });
  test("newest lww op is read", () =>
    expect(notice([loss({ fields: ["title"] }), 1], [loss({}), 2])?.body).toBe(shown.body));
  test("join forms", () => {
    expect(fieldsText([])).toBe("");
    expect(fieldsText(["title"])).toBe("title");
    expect(fieldsText(["title", "description"])).toBe("title and description");
    expect(fieldsText(["title", { skip: "qa" }, "auto-merge"])).toBe(
      "title, skip qa and auto merge",
    );
  });
  test("R5.5 machine markup rendered as text", () => {
    const s = renderToString(h("p", null, body({ fields: ["title"], wonOn: "<b>x</b>" })));
    expect(s).toContain("&lt;b>x&lt;/b>");
    expect(s).not.toContain("<b>");
  });
  test("lwwLine", () => {
    expect(
      lwwLine({ wonAt: 0, lostAt: 0, itemMd: "", state: "", fields: ["title"], wonOn: "mac-7f3a" }),
    ).toBe("Title kept from mac-7f3a");
    expect(lwwLine({ wonAt: 0, lostAt: 0, itemMd: "", state: "", fields: ["title"] })).toBeNull();
    expect(lwwLine({ wonAt: 0, lostAt: 0, itemMd: "", state: "", wonOn: "mac-7f3a" })).toBeNull();
  });
});
