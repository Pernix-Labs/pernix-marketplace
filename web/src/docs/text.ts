import type { DocKind } from "../api";
import { docLabel } from "../text/labels";
import { gateText } from "../text/review";
import { age } from "../time";
import type { DocView } from "./model";

export function docStateText(s: DocView): string {
  if (s === "approved-verbally") return "Approved verbally";
  if (s === "changed-after-approval") return "Changed after approval";
  return gateText(s);
}

const HM = { hour: "2-digit", minute: "2-digit", hour12: false } as const;
const DAY = { day: "numeric", month: "short" } as const;

/** 04 record time: "14:20" today, else "15 Nov 16:20". Copy of threads/Post `timeText`: importing it pulls Post into this group. */
export function timeText(ms: number, now: number): string {
  const d = new Date(ms);
  const hm = d.toLocaleTimeString("en-GB", HM);
  return d.toDateString() === new Date(now).toDateString()
    ? hm
    : `${d.toLocaleDateString("en-GB", DAY)} ${hm}`;
}

export const hash7 = (h: string) => h.replace(/^sha256:/, "").slice(0, 7);

export function agoText(at: number, now: number): string {
  const a = age(at, now);
  return a === "now" ? "just now" : `${a} ago`;
}

export const notesText = (n: number) => (n === 1 ? "1 note" : `${n} notes`);
export const OPEN_NOTES = "open the notes";

export const afterTitle = (d: DocKind, prev: DocKind) =>
  `${docLabel(d)} comes after ${docLabel(prev)}`;
export const afterBody = (d: DocKind, prev: DocKind, who: string) =>
  `${who} writes ${docLabel(d)} once ${docLabel(prev)} is approved. Approval goes Requirements, then Design, then Tasks.`;
export const openDoc = (d: DocKind) => `Open ${docLabel(d)}`;
export const NO_REQUIREMENTS = "No requirements yet.";
export const NO_DOCS = "This item has no spec docs.";
export const TO_OVERVIEW = "Go to Overview";
export const LOAD_FAILED = "Couldn't load this doc.";

export const APPROVE = "Approve";
export const REQUEST_CHANGES = "Request changes";
export const approvedText = (d: DocKind) => `${docLabel(d)} approved.`;
export const MISMATCH = "A newer version is shown. Review it before approving.";

export const confirmTitle = (d: DocKind) => `Approve ${docLabel(d)}?`;
export const confirmBody = (d: DocKind, hash: string) =>
  `You are approving ${docLabel(d)} version ${hash7(hash)}, the version shown. The daemon records it as approved by you in the UI. If the doc changed since it was shown, nothing is approved.`;
export const confirmButton = (d: DocKind) => `Approve ${docLabel(d)}`;
export const APPROVING = "Approving…";
export const APPROVE_FAILED = "Couldn't approve. Try again.";
export const OPEN_FAILED = "Couldn't open.";
