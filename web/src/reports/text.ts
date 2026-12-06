export const CODE_REVIEW = "Code Review";
export const QA = "QA";
export const RUNNING = "Running";
export const roundText = (n: number) => `Round ${n}`;
export const findingsText = (n: number) => (n === 1 ? "1 finding" : `${n} findings`);
export const capMeta = (c: number) => `Round cap ${c}`;
export const roundOfText = (n: number, c: number) => `${CODE_REVIEW} · round ${n} of ${c}`;
export const runText = (n: number, legacy: boolean) => (legacy ? `Phase 2 · run ${n}` : `Run ${n}`);
export const reviewedBy = (who: string) => `Reviewed by ${who}`;
export const headText = (sha: string) => `Head ${sha.slice(0, 7)}`;

export const runTitle = (n: number, head: string) => `QA run ${n} · head ${head.slice(0, 7)}`;
export const summaryText = (s: { pass: number; fail: number; blocked: number; waived: number }) =>
  `${s.pass} pass · ${s.fail} fail · ${s.blocked} blocked · ${s.waived} waived`;
export const COLUMNS = ["Case", "Result", "Fail class", "Note"] as const;
export const CASE_COLUMNS = ["Case", "Folder", "Case review"] as const;
export const casesTitle = (n: number) => `Test cases · ${n}`;
export const caseReviewBy = (who: string) => `Case review by ${who}`;
export const caseNote = (id: string, note: string, who: string | null, time: string) =>
  `${id}: “${note}”${who ? ` ${who}` : ""}, ${time}`;
export const WAIVED = "WAIVED";
export const followUp = (id: string) => `Follow-up ${id}`;
export const FAIL_ROUTES =
  "A code FAIL sends the item back to In Progress. A case FAIL sends the test cases back for changes. An environment FAIL keeps the item in QA with a flag.";

export const EMPTY_TITLE = "No reports yet";
export const EMPTY_BODY = "Code Review and QA reports show here once agents attach them.";
export const LOAD_FAILED = "Couldn't load this report.";
export const BACK = "Reports";
