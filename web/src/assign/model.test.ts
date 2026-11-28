import { describe, expect, test } from "vitest";
import { assignment, item } from "../../e2e/fake/fixtures";
import type { EndReason, LivenessState } from "../api";
import { attempts, endText, livenessLine } from "./model";

const NOW = 1_795_000_000_000;
const MIN = 60_000;

describe("livenessLine", () => {
  test.each<[LivenessState, string]>([
    ["working", "term_8ca9cf · working · 12m"],
    ["idle", "term_8ca9cf · idle · 12m"],
    ["blocked", "term_8ca9cf · blocked · 12m"],
    ["gone", "term_8ca9cf · gone · 12m"],
  ])("%s: short handle, state word, age since", (state, line) => {
    const a = assignment({
      liveness: { state, since: NOW - 12 * MIN, heartbeat: null, observedAgeMs: null },
    });
    expect(livenessLine(a, NOW)).toBe(line);
  });
  test("Orca not answering: last value plus CL12 suffix", () => {
    const a = assignment({
      liveness: {
        state: "working",
        since: NOW - 12 * MIN,
        heartbeat: null,
        observedAgeMs: 4 * MIN,
      },
    });
    expect(livenessLine(a, NOW)).toBe("term_8ca9cf · working · 12m · as of 4m ago");
  });
  test("unknown or absent: CL11, no state word", () => {
    const unknown = assignment({
      liveness: { state: "unknown", since: NOW, heartbeat: null, observedAgeMs: null },
    });
    expect(livenessLine(unknown, NOW)).toBe("term_8ca9cf · no recent status");
    expect(livenessLine(assignment({ liveness: undefined }), NOW)).toBe(
      "term_8ca9cf · no recent status",
    );
  });
});

describe("endText", () => {
  const end = (reason: EndReason, cause: string | null = null) => ({ at: NOW, reason, cause });
  test("CL45 per end reason", () => {
    expect(endText(null)).toBe("Running");
    expect(endText(end("done"))).toBe("Done");
    expect(endText(end("dropped"))).toBe("Dropped");
    expect(endText(end("superseded"))).toBe("Superseded");
    expect(endText(end("failed"))).toBe("Failed");
    expect(endText(end("failed", "dispatch lost on restart"))).toBe(
      "Failed: dispatch lost on restart",
    );
  });
});

describe("attempts", () => {
  test("numbered oldest = 1, listed newest first", () => {
    const first = assignment({ dispatch: "ctx_1" });
    const second = assignment({ dispatch: "ctx_2" });
    const list = attempts({ ...item("it_1"), assignments: [first, second] });
    expect(list.map((x) => [x.n, x.a.dispatch])).toEqual([
      [2, "ctx_2"],
      [1, "ctx_1"],
    ]);
  });
});
