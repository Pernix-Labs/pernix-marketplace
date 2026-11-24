import type { ItemView } from "../api";
import { reportOf } from "./cap";

/** D15: review reports, QA case reviews and QA runs. */
export const reportCount = (v: ItemView) => v.attachments.filter(reportOf).length;
