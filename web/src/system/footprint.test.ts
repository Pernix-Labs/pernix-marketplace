import { describe, expect, test } from "vitest";
import { FOOTPRINTS, FP_RESTORED_AT, FP_SLOWED_AT } from "../../e2e/fake/fixtures";
import type { Footprint } from "../api";
import { footprintReport, footprintRows, rateText, slowedText } from "./footprint";

const { normal, slowed, restored } = FOOTPRINTS;
const SLOWED = "Reading Orca less often since 14:31 to stay under target";
const RESTORED = "Reading Orca at the normal rate again since 15:02";
const all = (f: Footprint) => [...shown(f), footprintReport(f)].join("\n");
/** What the page shows: `report` is left out. */
const shown = (f: Footprint) => footprintRows(f).map((r) => `${r.k}: ${r.v}`);

describe("footprintRows", () => {
  test("measurements only, also over target, slowed and restored", () => {
    const rows = (cpu: string) => [
      `CPU: ${cpu} % of a core`,
      "Memory: 21 MB",
      "Idle tick: 0 allocations",
      "In memory: 174 items · cold scan 38 ms",
    ];
    expect(shown(normal)).toEqual(rows("0.04"));
    expect(shown(slowed)).toEqual(rows("0.21"));
    expect(shown(restored)).toEqual(rows("0.04"));
  });

  test("report targets come from the served limits", () => {
    const t = footprintReport({ ...normal, limits: { cpuPpm: 2500, rssBytes: 64 * 2 ** 20 } });
    expect(t).toContain("CPU: 0.04 % of a core · target under 0.25 %\n");
    expect(t).toContain("Memory: 21 MB · target under 64 MB\n");
  });

  test("measuring: no samples yet", () => {
    const { cpuPpm15, cpuSpanMs, cpuPpm1, rssBytes, rssPeakBytes, sampleAgeMs, ...rest } = normal;
    const rows = footprintRows(rest);
    expect(rows[0].v).toBe("Still measuring");
    expect(rows[1].v).toBe("Still measuring");
    expect(footprintReport({ ...rest, cpu: { overSince: FP_SLOWED_AT } })).toContain(
      "CPU: Still measuring. Over target since 14:31\nMemory: Still measuring\n",
    );
  });

  test("memory unavailable when sampled but the source failed", () => {
    const { rssBytes, ...rest } = normal;
    expect(footprintRows(rest)[1].v).toBe("Unavailable");
  });

  test("since start when the CPU span is under 15 min", () => {
    const f = { ...normal, cpuSpanMs: 120_000 };
    expect(footprintRows(f)[0].v).toBe("0.04 % of a core since start");
    expect(footprintReport(f)).toContain("0.04 % of a core since start · target under 0.20 %\n");
  });

  test("report over text: a single over sample has no time", () => {
    expect(footprintReport({ ...normal, rssBytes: 41 * 2 ** 20 })).toContain(
      "Memory: 41 MB · target under 40 MB. Over target\n",
    );
  });

  test("Idle tick row absent without idleTickAllocs; In memory without cold scan", () => {
    const { idleTickAllocs, coldScanMs, ...rest } = normal;
    expect(footprintRows({ ...rest, items: 1 }).map((r) => r.k)).toEqual([
      "CPU",
      "Memory",
      "In memory",
    ]);
    expect(footprintRows({ ...rest, items: 1 })[2].v).toBe("1 item");
  });
});

describe("rate line", () => {
  test("slowed one rung and several rungs read the same", () => {
    for (const rungs of [1, 3, 5]) {
      const f = { ...slowed, slowed: { rungs, since: FP_SLOWED_AT } };
      expect(slowedText(f)).toBe(SLOWED);
      expect(rateText(f)).toBe(SLOWED);
    }
  });

  test("restored: the normal rate line, no slowed line", () => {
    expect(slowedText(restored)).toBeNull();
    expect(rateText(restored)).toBe(RESTORED);
    expect(footprintReport(restored)).not.toContain("less often");
  });

  test("neither field: no rate line", () => {
    expect(rateText(normal)).toBeNull();
    expect(footprintReport(normal)).not.toContain("Reading Orca");
  });

  test("slowed wins if both are ever present", () => {
    expect(rateText({ ...slowed, restoredAt: FP_RESTORED_AT })).toBe(SLOWED);
  });
});

describe("footprintReport", () => {
  test("absent footprint adds nothing", () => {
    expect(footprintReport(undefined)).toBe("");
  });

  test("shown lines including over text and the rate line", () => {
    expect(footprintReport(slowed)).toBe(
      [
        "",
        "Footprint",
        "CPU: 0.21 % of a core · target under 0.20 %. Over target since 14:31",
        "Memory: 21 MB · target under 40 MB",
        "Idle tick: 0 allocations",
        "In memory: 174 items · cold scan 38 ms",
        SLOWED,
        "",
      ].join("\n"),
    );
    expect(footprintReport(restored).trimEnd().split("\n").at(-1)).toBe(RESTORED);
  });

  test("no rung counts, tier names, cadences or field names in any text", () => {
    for (const f of [normal, slowed, restored, { ...slowed, slowed: { rungs: 4, since: 0 } }]) {
      const t = all(f);
      expect(t).not.toMatch(/rung|tier|T0|T1|T2|\d+ s\b|cadence|every|ppm|bytes/i);
      expect(t).not.toMatch(
        /cpuPpm|rssBytes|sampleAge|idleTick|coldScan|overSince|restoredAt|slowed|limits/,
      );
    }
  });
});
