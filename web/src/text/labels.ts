import type {
  Ci,
  DocGate,
  DocKind,
  Effort,
  FlagKind,
  ItemType,
  PrVerdict,
  RedCause,
  Stage,
  Status,
  SystemStatus,
  Until,
  Verdict,
} from "../api";
import { assertNever } from "./never";

export function statusLabel(s: Status): string {
  switch (s) {
    case "draft":
      return "Draft";
    case "planned":
      return "Planned";
    case "specifying":
      return "Specifying";
    case "in-progress":
      return "In Progress";
    case "code-review":
      return "Code Review";
    case "qa":
      return "QA";
    case "pr":
      return "PR";
    case "done":
      return "Done";
    case "abandoned":
      return "Abandoned";
    default:
      return assertNever(s, String(s));
  }
}

export function flagLabel(k: FlagKind): string {
  switch (k) {
    case "tampered":
      return "Tampered";
    case "attention":
      return "Needs attention";
    case "waiting-human":
      return "Waiting on you";
    case "waiting-foreman":
      return "Waiting on foreman";
    case "blocked":
      return "Blocked";
    case "paused":
      return "Paused";
    default:
      return assertNever(k, String(k));
  }
}

export function typeLabel(t: ItemType): string {
  switch (t) {
    case "one-off":
      return "One-Off";
    case "spec":
      return "Spec";
    default:
      return assertNever(t, String(t));
  }
}

export function docLabel(d: DocKind): string {
  switch (d) {
    case "requirements":
      return "Requirements";
    case "design":
      return "Design";
    case "tasks":
      return "Tasks";
    default:
      return assertNever(d, String(d));
  }
}

export function gateLabel(g: DocGate): string {
  switch (g) {
    case "missing":
      return "Missing";
    case "draft":
      return "Draft";
    case "pending-review":
      return "Pending review";
    case "approved":
      return "Approved";
    case "changes-requested":
      return "Changes requested";
    default:
      return assertNever(g, String(g));
  }
}

export function stageLabel(s: Stage): string {
  switch (s) {
    case "code-review":
      return "Code Review";
    case "qa":
      return "QA";
    case "pr":
      return "PR";
    default:
      return assertNever(s, String(s));
  }
}

export function effortLabel(e: Effort): string {
  switch (e) {
    case "low":
    case "medium":
    case "high":
      return e;
    default:
      return assertNever(e, String(e));
  }
}

export function untilLabel(u: Until): string {
  switch (u) {
    case "start":
      return "started";
    case "implement":
      return "implemented";
    case "merge":
      return "merged";
    default:
      return assertNever(u, String(u));
  }
}

export function verdictLabel(v: Verdict): string {
  switch (v) {
    case "pass":
      return "Pass";
    case "changes-requested":
      return "Changes requested";
    default:
      return assertNever(v, String(v));
  }
}

export function prVerdictLabel(v: PrVerdict): string {
  switch (v) {
    case "pending":
      return "Pending";
    case "changes":
      return "Changes requested";
    case "approved":
      return "Approved";
    default:
      return assertNever(v, String(v));
  }
}

export function ciLabel(c: Ci): string {
  if (typeof c === "object") return "FAIL";
  switch (c) {
    case "pending":
      return "Running";
    case "green":
      return "PASS";
    default:
      return assertNever(c, String(c));
  }
}

export function redCauseText(r: RedCause): string {
  switch (r) {
    case "own":
      return "The change broke the build.";
    case "infra":
      return "CI infrastructure failed.";
    case "flake":
      return "A flaky test failed.";
    default:
      return assertNever(r, String(r));
  }
}

/** DV2 seam: the only place a project label is derived. The API carries no project display name yet. */
export function projectLabel(key: string, _system: SystemStatus | null): string {
  return key;
}

export function repoLabel(id: string, system: SystemStatus | null): string {
  return system?.repos.find((r) => r.repo === id)?.name ?? id;
}
