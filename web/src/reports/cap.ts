import type { AttachmentView, Stage } from "../api";
import { stageLabel } from "../text/labels";

/** DS7 round-cap banner text; own module so the item page chunk does not carry Reports tab code. */
const ORDINALS = ["First", "Second", "Third", "Fourth", "Fifth"];
const suffix = (n: number) =>
  n % 100 >= 11 && n % 100 <= 13 ? "th" : (["th", "st", "nd", "rd"][n % 10] ?? "th");
export const ordinal = (n: number) => ORDINALS[n - 1] ?? `${n}${suffix(n)}`;

/** D15: the stage an attachment is a report of (review reports, QA case reviews and QA runs), else null. */
export const reportOf = (a: AttachmentView): "review" | "qa" | null =>
  typeof a.kind === "object"
    ? "review-report" in a.kind
      ? "review"
      : null
    : a.kind === "qa-case-review" || a.kind === "qa-run"
      ? "qa"
      : null;

export const capTitle = (n: number, s: Stage) => `${ordinal(n)} rejection from ${stageLabel(s)}`;
export const CAP_BODY =
  "The foreman decides: override with a reason, or move the item back to Planned.";
export const openReport = (name: string) => `Open ${name}`;
