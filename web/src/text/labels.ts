import type {
  DocGate,
  DocKind,
  Effort,
  FlagKind,
  ItemType,
  Stage,
  Status,
  SystemStatus,
  Until,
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
    case "spec":
      return "Spec";
    case "task":
      return "Task";
    case "spike":
      return "Spike";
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
    case "test-cases":
      return "Test cases";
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
  return e;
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

// Ordered tables: `satisfies Record` makes a new variant from a P7 regen fail tsc.
const STAGE_ORDER = { "code-review": 0, qa: 1, pr: 2 } satisfies Record<Stage, number>;
export const STAGES = Object.keys(STAGE_ORDER) as Stage[];
/** The stages an item passes through, in order, without its skips. */
export const stagesOf = (skips: readonly Stage[]) => STAGES.filter((s) => !skips.includes(s));

/** DV2 seam: the only place a project label is derived (Orca name, else the key). */
export function projectLabel(key: string, system: SystemStatus | null): string {
  return system?.projects?.find((p) => p.key === key)?.name ?? key;
}

/** F1: the Orca key of the only project named exactly `name`, else null. */
export function projectKey(name: string, system: SystemStatus | null): string | null {
  const ps = system?.projects?.filter((p) => p.name === name) ?? [];
  return ps.length === 1 ? ps[0].key : null;
}

// "." and ".." collapse even as %2E (WHATWG URL), so they are escaped twice and keyOf undoes it.
// shortcut: a literal key "%2E" or "%2E%2E" reads back as a dot key, fine while keys hold no "%".
const DOTS = /^\.\.?$/;

/** R1.1: the path of the project page for Orca key `key`. Every char outside PARAM.key is %-escaped. */
export function projectHref(key: string): string {
  const seg = DOTS.test(key)
    ? key.replaceAll(".", "%252E")
    : encodeURIComponent(key).replace(
        /[!'()*]/g,
        (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`,
      );
  return `/projects/${seg}`;
}

/** The Orca key a `/projects/:key` segment names, or null when it does not decode. */
export function keyOf(seg: string): string | null {
  try {
    const k = decodeURIComponent(seg);
    return k === "%2E" ? "." : k === "%2E%2E" ? ".." : k;
  } catch {
    return null;
  }
}

export function repoLabel(id: string, system: SystemStatus | null): string {
  return system?.repos.find((r) => r.repo === id)?.name ?? id;
}
