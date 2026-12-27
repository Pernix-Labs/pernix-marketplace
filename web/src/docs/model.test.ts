import { expect, test } from "vitest";
import { attachment, item } from "../../e2e/fake/fixtures";
import type { Approval, DocGate, DocKind, DocState, HistoryView, ItemView, Op } from "../api";
import { segsText } from "../text/labels";
import { before, defaultDoc, docState, kindsOf, recordText, shownHash } from "./model";
import { agoText, confirmBody, hash7 } from "./text";

const NOW = new Date(2026, 10, 16, 12, 0).getTime();
const AT = new Date(2026, 10, 15, 16, 20).getTime();
const HASH = `sha256:8c03d1e${"0".repeat(57)}`;
const CLAUDE = { agent: { handle: "h1", agent: "claude", model: "opus", foreman: false } } as const;

const ds = (gate: DocGate, o: Partial<DocState> = {}): DocState => ({
  gate,
  current: gate === "missing" ? null : "at_design0001",
  submittedAt: null,
  approval: null,
  changesOn: null,
  ...o,
});
const approval = (o: Partial<Approval> = {}): Approval => ({
  by: "human",
  via: "ui",
  quote: null,
  at: AT,
  hash: HASH,
  ...o,
});
let seq = 0;
const h = (op: Op, actor: HistoryView["actor"] = CLAUDE, at = AT): HistoryView =>
  ({ id: `ev_${seq++}`, at, actor, channel: "cli", op }) as unknown as HistoryView;
const spec = (design: DocState, o: Partial<ItemView> = {}): ItemView => ({
  ...item("it_0123456789"),
  type: "spec",
  docs: [ds("approved", { approval: approval() }), design, ds("missing"), ds("missing")],
  ...o,
});
const text = (v: ItemView) => {
  const r = recordText(v, "design", NOW);
  return r && segsText(r.text);
};

test("defaultDoc: first pending-review, else last non-missing, else the first doc (R10.1)", () => {
  const d = (...g: DocState["gate"][]) =>
    defaultDoc(spec(ds("missing"), { docs: g.map((x) => ds(x)) as ItemView["docs"] }));
  expect(d("approved", "pending-review", "missing", "pending-review")).toBe("design");
  expect(d("approved", "approved", "pending-review", "draft")).toBe("test-cases");
  expect(d("approved", "draft", "missing", "missing")).toBe("design");
  expect(d("approved", "approved", "approved", "changes-requested")).toBe("tasks");
  expect(d("missing", "missing", "missing", "missing")).toBe("requirements");
  const task = {
    type: "task" as const,
    needsQa: true,
    docs: ["missing", "missing", "missing", "missing"].map((x) =>
      ds(x as "missing"),
    ) as ItemView["docs"],
  };
  expect(defaultDoc(spec(ds("missing"), task))).toBe("test-cases");
});

test("kindsOf and before: gate order on a Spec, test cases only on a Task (R3.1)", () => {
  const s = spec(ds("draft"));
  expect(kindsOf(s)).toEqual(["requirements", "design", "test-cases", "tasks"]);
  expect(kindsOf({ ...s, skips: ["qa"] })).toEqual(["requirements", "design", "tasks"]);
  expect(kindsOf({ ...s, type: "task", needsQa: true })).toEqual(["test-cases"]);
  expect(kindsOf({ ...s, type: "task", needsQa: false })).toEqual([]);
  expect(kindsOf({ ...s, type: "task" })).toEqual([]);
  expect(
    ["requirements", "design", "test-cases", "tasks"].map((k) => before(s, k as DocKind)),
  ).toEqual([null, "requirements", "design", "design"]);
  expect(before({ ...s, type: "task" }, "test-cases")).toBeNull();
});

test("docState follows the gate (D14)", () => {
  for (const g of ["draft", "pending-review", "approved", "changes-requested", "missing"] as const)
    expect(docState(spec(ds(g)), "design")).toBe(g);
  expect(docState({ ...item("it_0123456789"), docs: null }, "design")).toBe("missing");
});

test("docState: verbal approval reads approved verbally", () => {
  const v = spec(ds("approved", { approval: approval({ by: "foreman", via: "verbal" }) }));
  expect(docState(v, "design")).toBe("approved-verbally");
});

test("docState: changed after approval only when the latest approve/reset op of that doc is a reset", () => {
  const prev = approval();
  const approved = h({ "doc-approved": { doc: "design", approval: prev } });
  const reset = h({ "doc-reset": { doc: "design", previous: prev } });
  const otherReset = h({ "doc-reset": { doc: "requirements", previous: prev } });
  for (const g of ["draft", "pending-review"] as const) {
    expect(docState(spec(ds(g), { history: [approved, reset] }), "design")).toBe(
      "changed-after-approval",
    );
    expect(docState(spec(ds(g), { history: [reset, approved] }), "design")).toBe(g);
    expect(docState(spec(ds(g), { history: [approved, otherReset] }), "design")).toBe(g);
  }
  expect(docState(spec(ds("changes-requested"), { history: [approved, reset] }), "design")).toBe(
    "changes-requested",
  );
});

test("recordText: submitted by the submitter, age, waits for you unless auto approved", () => {
  const sub = h({ "doc-submitted": "design" }, CLAUDE, NOW - 3 * 3_600_000);
  const v = spec(ds("pending-review", { submittedAt: NOW - 3 * 3_600_000 }), { history: [sub] });
  expect(text(v)).toBe("Submitted by Claude · 3h ago · waits for you");
  expect(text({ ...v, autoApprove: ["design"] })).toBe("Submitted by Claude · 3h ago");
});

test("recordText: approved in the UI and in the CLI carry the 7-char hash (DV5)", () => {
  const ui = spec(ds("approved", { approval: approval() }));
  expect(text(ui)).toBe("Approved by you · 15 Nov 16:20 · in the UI · hash 8c03d1e");
  const cli = spec(ds("approved", { approval: approval({ via: "cli" }) }));
  expect(text(cli)).toBe("Approved by you · 15 Nov 16:20 · in the CLI · hash 8c03d1e");
});

test("recordText: verbal approval quotes the human; auto approve names the gate", () => {
  const verbal = spec(
    ds("approved", {
      approval: approval({ by: "foreman", via: "verbal", quote: "design looks good, go" }),
    }),
  );
  expect(text(verbal)).toBe(
    "Approved by the foreman for you · quote: “design looks good, go” · 15 Nov 16:20",
  );
  const auto = spec(ds("approved", { approval: approval({ by: "foreman", via: "auto-approve" }) }));
  expect(text(auto)).toBe("Approved by the foreman · auto approve · 15 Nov 16:20");
});

test("recordText: migrated approval names no approver", () => {
  const v = spec(ds("approved", { approval: approval({ by: "system", via: "migrated" }) }));
  expect(text(v)).toBe("Migrated · approver not recorded · 15 Nov 16:20");
});

test("recordText: changed after approval names the editor and the new gate", () => {
  const prev = approval();
  const history = [
    h({ "doc-approved": { doc: "design", approval: prev } }),
    h({ "doc-reset": { doc: "design", previous: prev } }),
  ];
  expect(text(spec(ds("draft"), { history }))).toBe(
    "Edited by Claude after approval · back to Draft · approval kept in history",
  );
});

test("recordText: changes requested counts the notes and links them", () => {
  const v = spec(ds("changes-requested", { changesOn: "at_design0001" }), {
    submissions: [
      {
        id: "sb_1",
        by: "human",
        at: NOW - 60_000,
        target: "at_design0001",
        notes: ["n1", "n2", "n3"],
      },
    ],
  });
  expect(recordText(v, "design", NOW)).toEqual({
    text: [
      `You requested changes with 3 notes · ${new Date(NOW - 60_000).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false })} · open the notes`,
    ],
    notes: "at_design0001",
  });
});

test("recordText: nothing for missing or plain draft docs", () => {
  expect(recordText(spec(ds("missing")), "design", NOW)).toBeNull();
  expect(recordText(spec(ds("draft")), "design", NOW)).toBeNull();
});

test("shownHash returns the current attachment's hash, never its id (D6)", () => {
  const a = attachment({ id: "at_design0001", hash: HASH, kind: { "spec-doc": "design" } });
  const v = spec(ds("pending-review"), { attachments: [attachment(), a] });
  expect(shownHash(v, "design")).toEqual({ at: "at_design0001", hash: HASH });
  expect(shownHash(v, "tasks")).toBeNull();
  expect(segsText(confirmBody("design", HASH))).toContain(
    "Design version 8c03d1e, the version shown.",
  );
});

test("hash7 and agoText", () => {
  expect(hash7(HASH)).toBe("8c03d1e");
  expect(agoText(NOW, NOW)).toBe("just now");
  expect(agoText(NOW - 5 * 60_000, NOW)).toBe("5m ago");
});
