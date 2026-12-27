import type {
  Approver,
  AttachmentKind,
  CaseOutcome,
  DocGate,
  FailClass,
  NoteState,
  QaPhase,
  Verdict,
  Via,
} from "../api";
import { docLabel } from "./labels";
import { assertNever } from "./never";

/** DS18 (R14): English of review, QA and note values; imported only by lazy groups. */

export function gateText(g: DocGate): string {
  switch (g) {
    case "missing":
      return "Missing";
    case "draft":
      return "Draft";
    case "pending-review":
      return "Pending review";
    case "approved":
      return "Approved";
    case "changes-requested":
      return "Changes requested";
    default:
      return assertNever(g, String(g));
  }
}

export function viaText(v: Via): string {
  switch (v) {
    case "ui":
      return "in the UI";
    case "cli":
      return "in the CLI";
    case "verbal":
      return "verbally";
    case "auto-approve":
      return "auto approve";
    case "migrated":
      return "migrated";
    default:
      return assertNever(v, String(v));
  }
}

export function approverText(a: Approver): string {
  switch (a) {
    case "human":
      return "you";
    case "foreman":
      return "the foreman";
    case "system":
      return "system";
    default:
      return assertNever(a, String(a));
  }
}

export function verdictText(v: Verdict): string {
  switch (v) {
    case "pass":
      return "Approved";
    case "changes-requested":
      return "Changes requested";
    default:
      return assertNever(v, String(v));
  }
}

export function phaseText(p: QaPhase): string {
  switch (p) {
    case "cases":
      return "Phase 1 · cases";
    case "execution":
      return "Phase 2 · execution";
    case "skipped":
      return "Skipped";
    default:
      return assertNever(p, String(p));
  }
}

/** 06 run table result. A waived case shows `WAIVED` from its waiver, not from here. */
export function outcomeText(o: CaseOutcome): string {
  if (typeof o === "object") return "FAIL";
  switch (o) {
    case "pass":
      return "PASS";
    case "blocked":
      return "BLOCKED";
    default:
      return assertNever(o, String(o));
  }
}

export function failText(f: FailClass): string {
  switch (f) {
    case "code":
      return "Code";
    case "case":
      return "Case";
    case "env":
      return "Environment";
    default:
      return assertNever(f, String(f));
  }
}

export function noteStateText(s: NoteState): string {
  switch (s) {
    case "draft":
      return "Draft";
    case "sent":
      return "Sent";
    default:
      return assertNever(s, String(s));
  }
}

export function kindText(k: AttachmentKind): string {
  if (typeof k === "object") {
    if ("spec-doc" in k) return docLabel(k["spec-doc"]);
    if ("review-report" in k) return `Code Review round ${k["review-report"]}`;
    return assertNever(k, "Attachment");
  }
  switch (k) {
    case "file":
      return "Attachment";
    case "image":
      return "Image";
    case "qa-cases":
      return "QA cases";
    case "qa-case-review":
      return "QA case review";
    case "qa-run":
      return "QA run";
    case "spike-report":
      return "Spike report";
    default:
      return assertNever(k, String(k));
  }
}
