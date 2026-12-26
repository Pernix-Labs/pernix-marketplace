import type { CheckState, Ci, ItemView, Millis } from "../api";
import { assertNever } from "../text/never";

type Result = "PASS" | "FAIL" | "Running" | "Waiting";

export type PrView = {
  rows: { name: string; result: Result; age: Millis | null; href: string | null }[];
  prHref: string | null;
  runHref: string | null;
  failing: string | null;
};

export function prView(v: ItemView): PrView | null {
  if (!v.pr) return null;
  const { ci, ciAt, checks, runUrl, conflict } = v.pr;
  const prHref = https(v.prUrl);
  if (!checks?.length)
    return {
      rows: [
        {
          name: noChecksName(ci, conflict),
          result: ci === "pending" ? "Waiting" : ciResult(ci),
          age: ciAt,
          href: null,
        },
      ],
      prHref,
      runHref: null,
      failing: null,
    };
  return {
    rows: checks.map((c) => ({
      name: c.name,
      result: stateResult(c.state),
      age: c.at,
      href: https(c.url),
    })),
    prHref,
    runHref: https(runUrl),
    failing: checks.find((c) => c.state === "fail")?.name ?? null,
  };
}

/** CI is pending and no check is recorded yet: the PR waits for its first check (it_80e0f27af1). */
export function ciWaiting(v: ItemView): boolean {
  return v.pr?.ci === "pending" && !v.pr.checks?.length;
}

// External links only to plain https URLs with a host and no credentials.
export function https(u: string | undefined): string | null {
  if (u === undefined) return null;
  try {
    const p = new URL(u);
    return p.protocol === "https:" && p.hostname !== "" && p.username === "" && p.password === ""
      ? u
      : null;
  } catch {
    return null;
  }
}

function stateResult(s: CheckState): Result {
  switch (s) {
    case "pass":
      return "PASS";
    case "fail":
      return "FAIL";
    case "running":
      return "Running";
    default:
      assertNever(s, "");
      return "Running";
  }
}

// No checks recorded: say why, so "no checks" never reads as "checks passed" (it_80e0f27af1).
function noChecksName(ci: Ci, conflict: boolean): string {
  if (ci === "green") return "No checks";
  if (ci !== "pending") return "CI";
  return conflict ? "Checks do not run while the PR conflicts" : "No check has started";
}

function ciResult(ci: Ci): Result {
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
