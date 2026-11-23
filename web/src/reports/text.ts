import type { Stage } from "../api";
import { stageLabel } from "../text/labels";
import { ordinal } from "./model";

export const CODE_REVIEW = "Code Review";
export const QA = "QA";
export const RUNNING = "Running";
export const roundText = (n: number) => `Round ${n}`;
export const runText = (n: number) => `Phase 2 · run ${n}`;
export const reviewedBy = (who: string) => `Reviewed by ${who}`;
export const headText = (sha: string) => `Head ${sha.slice(0, 7)}`;

export const runTitle = (n: number, head: string) => `QA run ${n} · head ${head.slice(0, 7)}`;
export const summaryText = (s: { pass: number; fail: number; blocked: number; waived: number }) =>
  `${s.pass} pass · ${s.fail} fail · ${s.blocked} blocked · ${s.waived} waived`;
export const COLUMNS = ["Case", "Result", "Fail class", "Note"] as const;
export const WAIVED = "WAIVED";
export const followUp = (id: string) => `Follow-up ${id}`;
export const FAIL_ROUTES =
  "A code FAIL sends the item back to In Progress. A case FAIL returns to phase 1. An environment FAIL keeps the item in QA with a flag.";

export const EMPTY_TITLE = "No reports yet";
export const EMPTY_BODY = "Code Review and QA reports show here once agents attach them.";
export const LOAD_FAILED = "Couldn't load this report.";
export const BACK = "Reports";

export const capTitle = (n: number, s: Stage) => `${ordinal(n)} rejection from ${stageLabel(s)}`;
export const CAP_BODY =
  "The foreman decides: override with a reason, or move the item back to Planned.";
export const openReport = (name: string) => `Open ${name}`;
