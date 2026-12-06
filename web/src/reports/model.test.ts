import { expect, test } from "vitest";
import { attachment, item } from "../../e2e/fake/fixtures";
import type { ItemView, RunView } from "../api";
import {
  defaultReport,
  legacyQa,
  reportCount,
  reportRows,
  reviewCap,
  roundRow,
  runSummary,
  runTone,
} from "./model";
import { summaryText } from "./text";

const CODEX = {
  agent: { handle: "h2", agent: "codex", model: "gpt-5.5", foreman: false },
} as const;
const base = item("it_0123456789");
const r1 = attachment({
  id: "at_review0001",
  name: "review-1.md",
  kind: { "review-report": 1 },
  at: 1,
});
const cr1 = attachment({ id: "at_casesrv01", kind: "qa-case-review", at: 2 });
const cr2 = attachment({ id: "at_casesrv02", kind: "qa-case-review", at: 4 });
const cases = attachment({ id: "at_qacases01", kind: "qa-cases", at: 0 });
const run1 = attachment({ id: "at_qarun0001", name: "qa-run-1.md", kind: "qa-run", at: 3 });

const run: RunView = {
  attachment: "at_qarun0001",
  by: CODEX,
  head: "9d41ac7ffff",
  at: 3,
  cases: [
    { case: "TC-01", outcome: "pass", waiver: null },
    { case: "TC-02", outcome: "pass", waiver: null },
    { case: "TC-03", outcome: { fail: "code" }, waiver: null },
    {
      case: "TC-06",
      outcome: { fail: "env" },
      waiver: { reason: "Windows host", followUp: "it_7e21b9c044" },
    },
    { case: "TC-07", outcome: "blocked", waiver: null },
  ],
};

const full: ItemView = {
  ...base,
  attachments: [cases, r1, cr1, run1, cr2, attachment()],
  review: {
    ...base.review,
    rounds: [
      {
        n: 1,
        from: null,
        to: "a",
        report: "at_review0001",
        reviewer: CODEX,
        verdict: "changes-requested",
      },
      { n: 2, from: "a", to: "b", report: null, reviewer: CODEX, verdict: null },
    ],
  },
  qa: {
    ...base.qa,
    phase: "execution",
    caseAuthor: CODEX,
    cases: "at_qacases01",
    caseVerdict: "pass",
    runs: [run],
  },
};

test("reportRows: rounds with their report, Running when report is null", () => {
  const { rounds } = reportRows(full);
  expect(rounds.map((r) => [r.n, r.file?.name ?? null, r.verdict])).toEqual([
    [1, "review-1.md", "changes-requested"],
    [2, null, null],
  ]);
});

test("reportRows: QA phase 1 has the cases file and the latest case review; phase 2 one row per run", () => {
  const { cases: c, runs } = reportRows(full);
  expect(c?.cases?.id).toBe("at_qacases01");
  expect(c?.review?.id).toBe("at_casesrv02");
  expect(c?.caseVerdict).toBe("pass");
  expect(runs).toHaveLength(1);
  expect(runs[0]).toMatchObject({ n: 1, file: { id: "at_qarun0001" } });
});

test("reportRows: no data -> no rows (R13.3)", () => {
  expect(reportRows(base)).toEqual({ rounds: [], cases: null, runs: [] });
  expect(reportCount(base)).toBe(0);
  expect(defaultReport(base)).toBeNull();
});

test("defaultReport is the latest report attachment by at", () => {
  expect(defaultReport(full)).toBe("at_casesrv02");
  expect(defaultReport({ ...full, attachments: [r1, run1, cases] })).toBe("at_qarun0001");
  expect(reportCount(full)).toBe(4);
});

test("runSummary counts a waived case only as waived (R13.2)", () => {
  const s = runSummary(run);
  expect(s).toEqual({ pass: 2, fail: 1, blocked: 1, waived: 1 });
  expect(summaryText(s)).toBe("2 pass · 1 fail · 1 blocked · 1 waived");
});

test("runTone: any fail is FAIL, else any blocked is BLOCKED, else PASS", () => {
  expect(runTone(run)).toBe("FAIL");
  const only = (outcome: RunView["cases"][number]["outcome"]): RunView => ({
    ...run,
    cases: [
      { case: "TC-01", outcome: "pass", waiver: null },
      { case: "TC-02", outcome, waiver: null },
    ],
  });
  expect(runTone(only("blocked"))).toBe("BLOCKED");
  expect(runTone(only("pass"))).toBe("PASS");
});

test("roundRow finding counts, none when null or running", () => {
  const [done, running] = full.review.rounds;
  const found = (findings: number | null | undefined, r = done) =>
    roundRow(full, { ...r, findings }).found;
  expect([found(3), found(1), found(0)]).toEqual(["3 findings", "1 finding", "0 findings"]);
  expect([found(null), found(undefined), roundRow(full, done).found]).toEqual([null, null, null]);
  expect(found(2, running)).toBeNull();
});

test("reviewCap from review.cap, null when absent", () => {
  expect(reviewCap({ ...full, review: { ...full.review, cap: 3 } })).toBe(3);
  expect(reviewCap(full)).toBeNull();
  expect(reviewCap({ ...full, qa: { ...full.qa, cap: 5 } })).toBeNull();
});

test("case reviews in served order with folder and note", () => {
  const v: ItemView = {
    ...full,
    qa: {
      ...full.qa,
      caseReviews: [
        { case: "docs/test-cases/product/onboarding.md", verdict: "pass" },
        {
          case: "docs/test-cases/feature/offline.md",
          verdict: "changes-requested",
          note: "No step",
        },
        { case: "cases/env.md", verdict: "pass", note: "" },
      ],
    },
  };
  expect(reportRows(v).cases?.reviews).toEqual([
    {
      path: "docs/test-cases/product/onboarding.md",
      id: "onboarding",
      folder: "product",
      verdict: "pass",
      note: null,
    },
    {
      path: "docs/test-cases/feature/offline.md",
      id: "offline",
      folder: "feature",
      verdict: "changes-requested",
      note: "No step",
    },
    { path: "cases/env.md", id: "env", folder: null, verdict: "pass", note: null },
  ]);
  expect(reportRows(full).cases?.reviews).toEqual([]);
});

test("legacyQa mirrors rules legacy_qa: recorded cases and test cases not approved (Q4)", () => {
  const m = {
    gate: "missing",
    current: null,
    submittedAt: null,
    approval: null,
    changesOn: null,
  } as const;
  const docs = (gate: "missing" | "approved"): ItemView["docs"] => [m, m, { ...m, gate }, m];
  const v = (c: string | null, gate: "missing" | "approved"): ItemView => ({
    ...base,
    docs: docs(gate),
    qa: { ...base.qa, cases: c, caseAuthor: null },
  });
  expect(legacyQa(v("at_qacases01", "missing"))).toBe(true);
  expect(legacyQa(v("at_qacases01", "approved"))).toBe(false);
  expect(legacyQa(v(null, "missing"))).toBe(false);
  expect(legacyQa({ ...v("at_qacases01", "missing"), docs: null })).toBe(true);
});
