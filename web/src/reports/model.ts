import type { AttachmentView, ItemView, QaView, RoundView, RunView } from "../api";

export { reportCount } from "./count";

const isReport = (a: AttachmentView) =>
  typeof a.kind === "object"
    ? "review-report" in a.kind
    : a.kind === "qa-case-review" || a.kind === "qa-run";

const latest = (xs: AttachmentView[]) =>
  xs.reduce<AttachmentView | null>((l, a) => (l && l.at > a.at ? l : a), null);

const byId = (v: ItemView, id: string | null) =>
  (id && v.attachments.find((a) => a.id === id)) || null;

/** api-gaps-2 seam: finding counts land here (DV1). */
export type RoundRow = RoundView & { file: AttachmentView | null };
export const roundRow = (v: ItemView, r: RoundView): RoundRow => ({
  ...r,
  file: byId(v, r.report),
});

export type CasesRow = Pick<QaView, "caseAuthor" | "caseReviewer" | "caseVerdict"> & {
  cases: AttachmentView | null;
  review: AttachmentView | null;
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
          }
        : null,
    runs: q.runs.map((run, i) => ({ n: i + 1, run, file: byId(v, run.attachment) })),
  };
}

export const defaultReport = (v: ItemView): string | null =>
  latest(v.attachments.filter(isReport))?.id ?? null;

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
