import type { Stage } from "../api";
import { stageLabel } from "../text/labels";

/** DS7 round-cap banner text; own module so the item page chunk does not carry Reports tab code. */
const ORDINALS = ["First", "Second", "Third", "Fourth", "Fifth"];
export const ordinal = (n: number) => ORDINALS[n - 1] ?? `${n}th`;

export const capTitle = (n: number, s: Stage) => `${ordinal(n)} rejection from ${stageLabel(s)}`;
export const CAP_BODY =
  "The foreman decides: override with a reason, or move the item back to Planned.";
export const openReport = (name: string) => `Open ${name}`;
