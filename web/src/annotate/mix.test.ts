import { readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import { BREAKS, FRAGMENTS, MIX_LINES, MIX_TODAY, unmarked } from "../../e2e/fake/mix";

const RS = readFileSync(
  new URL("../../../crates/pernix-api/src/markdown.rs", import.meta.url),
  "utf8",
);
const lit = (s: string) =>
  `"${s.replaceAll("\\", "\\\\").replaceAll('"', '\\"').replaceAll("\n", "\\n")}"`;

describe("MIX fixtures match daemon markdown.rs (drift guard)", () => {
  test("MIX_TODAY, every per_line_marks fragment and paragraph case appear verbatim", () => {
    expect(RS).toContain(`const MIX_TODAY: &str = ${lit(MIX_TODAY)};`);
    expect(FRAGMENTS).toHaveLength(13);
    for (const f of FRAGMENTS) {
      expect(RS).toContain(lit(f));
      expect(MIX_LINES).toContain(f);
    }
    const paras = Object.values(BREAKS).map((r) => /<p[ >][\s\S]*<\/p>/.exec(r.html)?.[0] ?? "");
    expect(paras).toHaveLength(6);
    for (const p of paras) expect(RS).toContain(lit(p));
  });

  test("unmarked(MIX_LINES) is MIX_TODAY; 26 data-sl marks", () => {
    expect(unmarked(MIX_LINES)).toBe(MIX_TODAY);
    expect(MIX_LINES.split("data-sl=")).toHaveLength(27);
  });
});
