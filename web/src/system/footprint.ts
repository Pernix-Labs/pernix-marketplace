import type { Footprint } from "../api";
import { hhmm } from "../time";
import { plural } from "./model";

/** One DS12 footer row; `over` is the text that says the value is over its target (R2.3). */
export type FpRow = { k: string; v: string; over: string | null };

const MB = 2 ** 20;
const QUARTER_HOUR = 900_000;
const pct = (ppm: number) => (ppm / 10_000).toFixed(2);

const overText = (since: number | undefined, value: number | undefined, limit: number) =>
  since !== undefined
    ? `Over target since ${hhmm(since)}`
    : value !== undefined && value > limit
      ? "Over target"
      : null;

export function footprintRows(f: Footprint): FpRow[] {
  const { limits, cpuPpm15: cpu, rssBytes: rss } = f;
  const measuring = f.sampleAgeMs === undefined ? "Still measuring" : "Unavailable";
  const since = (f.cpuSpanMs ?? 0) < QUARTER_HOUR ? " since start" : "";
  const rows: FpRow[] = [
    {
      k: "CPU",
      v:
        cpu === undefined
          ? "Still measuring"
          : `${pct(cpu)} % of a core${since} · target under ${pct(limits.cpuPpm)} %`,
      over: overText(f.cpu.overSince, cpu, limits.cpuPpm),
    },
    {
      k: "Memory",
      v:
        rss === undefined
          ? measuring
          : `${Math.round(rss / MB)} MB · target under ${Math.round(limits.rssBytes / MB)} MB`,
      over: overText(f.rss.overSince, rss, limits.rssBytes),
    },
  ];
  if (f.idleTickAllocs !== undefined)
    rows.push({ k: "Idle tick", v: plural(f.idleTickAllocs, "allocation"), over: null });
  const scan = f.coldScanMs === undefined ? "" : ` · cold scan ${f.coldScanMs} ms`;
  rows.push({ k: "In memory", v: `${plural(f.items, "item")}${scan}`, over: null });
  return rows;
}

export const slowedText = (f: Footprint) =>
  f.slowed ? `Reading Orca less often since ${hhmm(f.slowed.since)} to stay under target` : null;

/** DQ1 ruling: at most one rate line, from wire data only; never rung counts or cadences. */
export const rateText = (f: Footprint) =>
  slowedText(f) ??
  (f.restoredAt === undefined
    ? null
    : `Reading Orca at the normal rate again since ${hhmm(f.restoredAt)}`);

/** Copy report lines for the footer (R2.6); empty without a footprint. */
export function footprintReport(f: Footprint | undefined): string {
  if (!f) return "";
  const out = ["", "Footprint"];
  for (const r of footprintRows(f)) out.push(`${r.k}: ${r.v}${r.over ? `. ${r.over}` : ""}`);
  const rate = rateText(f);
  if (rate) out.push(rate);
  return `${out.join("\n")}\n`;
}
