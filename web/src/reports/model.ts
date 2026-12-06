import type {
  AttachmentView,
  CaseResult,
  ItemView,
  QaView,
  RoundView,
  RunView,
  Verdict,
} from "../api";

import { reportOf } from "./cap";
import { findingsText } from "./text";

export { reportCount } from "./count";

const latest = (xs: AttachmentView[]) =>
  xs.reduce<AttachmentView | null>((l, a) => (l && l.at > a.at ? l : a), null);

const byId = (v: ItemView, id: string | null) =>
  (id && v.attachments.find((a) => a.id === id)) || null;

/** Seam for finding counts (R3.3); no count while Running (R3.2). */
export type RoundRow = RoundView & { file: AttachmentView | null; found: string | null };
export function roundRow(v: ItemView, r: RoundView): RoundRow {
  const found = r.report === null || r.findings == null ? null : findingsText(r.findings);
  return { ...r, file: byId(v, r.report), found };
}

/** Seam for the served round cap (R4.6); the QA cap is not shown (T17). */
export function reviewCap(v: ItemView): number | null {
  return v.review.cap ?? null;
}

export type CaseRow = {
  path: string;
  id: string;
  folder: string | null;
  verdict: Verdict;
  note: string | null;
};

export type CasesRow = Pick<QaView, "caseAuthor" | "caseReviewer" | "caseVerdict"> & {
  cases: AttachmentView | null;
  review: AttachmentView | null;
  reviews: CaseRow[];
};
export type RunRow = { n: number; run: RunView; file: AttachmentView | null };

export function reportRows(v: ItemView): {
  rounds: RoundRow[];
  cases: CasesRow | null;
  runs: RunRow[];
} {
  const q = v.qa;
  const review = latest(v.attachments.filter((a) => a.kind === "qa-case-review"));
  return {
    rounds: v.review.rounds.map((r) => roundRow(v, r)),
    cases:
      q.caseAuthor || q.cases || review
        ? {
            caseAuthor: q.caseAuthor,
            caseReviewer: q.caseReviewer,
            caseVerdict: q.caseVerdict,
            cases: byId(v, q.cases),
            review,
            reviews: (q.caseReviews ?? []).map((c) => ({
              path: c.case,
              id: c.case.replace(/^.*\//, "").replace(/\.md$/, ""),
              folder: /^docs\/test-cases\/(product|feature)\//.exec(c.case)?.[1] ?? null,
              verdict: c.verdict,
              note: c.note || null,
            })),
          }
        : null,
    runs: q.runs.map((run, i) => ({ n: i + 1, run, file: byId(v, run.attachment) })),
  };
}

/** An item on the old two-phase QA (Q4), as rules `legacy_qa`: recorded cases and test cases not approved. */
export const legacyQa = (v: ItemView) => v.qa.cases !== null && v.docs?.[2].gate !== "approved";

export const byCaseId = (cs: CaseResult[]) =>
  [...cs].sort((a, b) => a.case.localeCompare(b.case, "en", { numeric: true }));

export const defaultReport = (v: ItemView): string | null =>
  latest(v.attachments.filter(reportOf))?.id ?? null;

export function runSummary(run: RunView): {
  pass: number;
  fail: number;
  blocked: number;
  waived: number;
} {
  const s = { pass: 0, fail: 0, blocked: 0, waived: 0 };
  for (const c of run.cases) {
    if (c.waiver) s.waived++;
    else if (typeof c.outcome === "object") s.fail++;
    else s[c.outcome]++;
  }
  return s;
}

/** One run result tone for the stage card and the Reports tab (F7). */
export function runTone(run: RunView): "FAIL" | "BLOCKED" | "PASS" {
  const s = runSummary(run);
  return s.fail ? "FAIL" : s.blocked ? "BLOCKED" : "PASS";
}
