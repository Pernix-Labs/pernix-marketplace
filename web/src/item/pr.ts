import type { Ci, ItemView, Millis } from "../api";
import { assertNever } from "../text/never";

export type PrView = {
  checks: { name: string; result: "PASS" | "FAIL" | "Running"; age: Millis | null }[];
  prUrl: string | null;
  runUrl: string | null;
};

// DV11: the API has one CI state, not per-job checks, and no PR or run URL.
export function prView(v: ItemView): PrView | null {
  if (!v.pr) return null;
  const { ci, ciAt } = v.pr;
  return { checks: [{ name: "CI", result: ciResult(ci), age: ciAt }], prUrl: null, runUrl: null };
}

function ciResult(ci: Ci): "PASS" | "FAIL" | "Running" {
  if (typeof ci === "object") {
    if ("red" in ci) return "FAIL";
    assertNever(ci, "");
    return "Running";
  }
  switch (ci) {
    case "green":
      return "PASS";
    case "pending":
      return "Running";
    default:
      assertNever(ci, "");
      return "Running";
  }
}
