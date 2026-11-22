import type { ItemView, Millis } from "../api";

export type PrView = {
  checks: { name: string; result: "PASS" | "FAIL" | "Running"; age: Millis | null }[];
  prUrl: string | null;
  runUrl: string | null;
};

// DV11: the API has one CI state, not per-job checks, and no PR or run URL.
export function prView(v: ItemView): PrView | null {
  if (!v.pr) return null;
  const { ci, ciAt } = v.pr;
  const result = ci === "green" ? "PASS" : ci === "pending" ? "Running" : "FAIL";
  return { checks: [{ name: "CI", result, age: ciAt }], prUrl: null, runUrl: null };
}
