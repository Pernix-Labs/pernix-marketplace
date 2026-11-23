import type { ItemView } from "../api";

/** D15: review reports, QA case reviews and QA runs. */
export const reportCount = (v: ItemView) =>
  v.attachments.filter((a) =>
    typeof a.kind === "object"
      ? "review-report" in a.kind
      : a.kind === "qa-case-review" || a.kind === "qa-run",
  ).length;
