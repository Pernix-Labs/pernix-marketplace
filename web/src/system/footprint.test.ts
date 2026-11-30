import { describe, expect, test } from "vitest";
import { FOOTPRINTS, FP_RESTORED_AT, FP_SLOWED_AT } from "../../e2e/fake/fixtures";
import type { Footprint } from "../api";
import { footprintReport, footprintRows, rateText, slowedText } from "./footprint";

const { normal, slowed, restored } = FOOTPRINTS;
const SLOWED = "Reading Orca less often since 14:31 to stay under target";
const RESTORED = "Reading Orca at the normal rate again since 15:02";
const text = (f: Footprint) => footprintRows(f).map((r) => `${r.k}: ${r.v} ${r.over ?? ""}`);
const all = (f: Footprint) => [...text(f), footprintReport(f)].join("\n");

describe("footprintRows", () => {
  test("normal: the DS12 rows, no over text", () => {
    expect(footprintRows(normal)).toEqual([
      { k: "CPU", v: "0.04 % of a core · target under 0.20 %", over: null },
      { k: "Memory", v: "21 MB · target under 40 MB", over: null },
      { k: "Idle tick", v: "0 allocations", over: null },
      { k: "In memory", v: "174 items · cold scan 38 ms", over: null },
    ]);
  });

  test("targets come from the served limits", () => {
    const rows = footprintRows({ ...normal, limits: { cpuPpm: 2500, rssBytes: 64 * 2 ** 20 } });
    expect(rows[0].v).toBe("0.04 % of a core · target under 0.25 %");
    expect(rows[1].v).toBe("21 MB · target under 64 MB");
  });

  test("measuring: no samples yet", () => {
    const { cpuPpm15, cpuSpanMs, cpuPpm1, rssBytes, rssPeakBytes, sampleAgeMs, ...rest } = normal;
    const rows = footprintRows(rest);
    expect(rows[0]).toEqual({ k: "CPU", v: "Still measuring", over: null });
    expect(rows[1]).toEqual({ k: "Memory", v: "Still measuring", over: null });
  });

  test("memory unavailable when sampled but the source failed", () => {
    const { rssBytes, ...rest } = normal;
    expect(footprintRows(rest)[1].v).toBe("Unavailable");
  });

  test("since start when the CPU span is under 15 min", () => {
    expect(footprintRows({ ...normal, cpuSpanMs: 120_000 })[0].v).toBe(
      "0.04 % of a core since start · target under 0.20 %",
    );
  });

  test("over: breach gives the time, a single over sample says over target", () => {
    expect(footprintRows(slowed)[0]).toEqual({
      k: "CPU",
      v: "0.21 % of a core · target under 0.20 %",
      over: "Over target since 14:31",
    });
    const rss = footprintRows({ ...normal, rssBytes: 41 * 2 ** 20 })[1];
    expect(rss).toEqual({ k: "Memory", v: "41 MB · target under 40 MB", over: "Over target" });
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
