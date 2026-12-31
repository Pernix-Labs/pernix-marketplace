import type {
  Category,
  DocGate,
  DocKind,
  Effort,
  Flag,
  FlagKind,
  FlagReason,
  ItemType,
  Outcome,
  Priority,
  Size,
  Stage,
  Status,
  SystemStatus,
  Until,
} from "../api";
import { assertNever } from "./never";

export const isReplaced = (s: Status, o: Outcome | null | undefined) =>
  s === "abandoned" && !!o && typeof o === "object";

export const statusText = (s: Status, o: Outcome | null | undefined) =>
  isReplaced(s, o) ? "Replaced" : statusLabel(s);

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

export const isStanding = (r: FlagReason): boolean =>
  r === "no-agent" || (typeof r === "object" && "agent-stopped" in r);

// Red failures of the chip list, table 2.
const RED_REASON: Partial<Record<string, string>> = {
  "dispatch-failed": "Run failed",
  "dispatch-lost": "Run lost",
  "terminal-gone": "Terminal gone",
  "no-heartbeat": "No sign of life",
  "agent-unreachable": "Agent not reachable",
  "ci-auth": "GitHub sign-in fails",
  "pr-conflict": "Merge conflict",
};

/** Chip text of a reason that says by itself who has to act (quiet-items R10.10); null: the text of its kind. */
export const reasonLabel = (r: FlagReason): string | null =>
  isStanding(r)
    ? r === "no-agent"
      ? "No agent"
      : "Agent stopped"
    : typeof r === "string"
      ? (RED_REASON[r] ?? null)
      : null;

/** Label of an `attention` flag shown without red (no human needed); null: loud. The one decision. */
export function quietLabel(f: Flag, assigned: boolean): string | null {
  if (f.kind !== "attention") return null;
  const r = f.reason;
  if (typeof r === "object") {
    if (
      "dependency" in r ||
      "doc-approval" in r ||
      "thread-turn" in r ||
      "round-cap" in r ||
      "expert-waiting" in r ||
      "agent-stopped" in r
    )
      return null;
    return assertNever(r, "") || null;
  }
  switch (r) {
    case "pr-conflict":
      return assigned ? "Merge conflict" : null;
    case "ci-stalled":
      return "CI not read";
    case "merge-refused":
      return "Merge refused";
    case "ci-auth":
    case "terminal-gone":
    case "dispatch-failed":
    case "dispatch-lost":
    case "no-heartbeat":
    case "agent-unreachable":
    case "capacity":
    case "merge-permission":
    case "proposal":
    case "agent-blocked":
    case "pr-verdict":
    case "qa-env":
    case "paused":
    case "seal-mismatch":
    case "start-requested":
    case "spike-review":
    case "dag-cap":
    case "no-agent":
    case "asked":
    case "close":
      return null;
    default:
      return assertNever(r, "") || null;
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

export const docName = (d: DocKind): string => docLabel(d).toLowerCase();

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

export function agentLabel(agent: string): string {
  switch (agent) {
    case "claude":
      return "Claude";
    case "codex":
      return "Codex";
    case "opencode":
      return "OpenCode";
    case "agy":
    case "antigravity":
      return "Antigravity";
    default:
      return agent;
  }
}

const CLAUDE_MODEL = /^(?:claude-)?([a-z]+)((?:[-.]\d{1,2})*)(?:-\d{8})?$/;
const GPT_MODEL = /^gpt-(\d[\w.]*)((?:-[a-z]+)*)$/;
export const cap = (w: string) => w.charAt(0).toUpperCase() + w.slice(1);

/** Short model name for a card (R3.10, R3.11): no model shows the agent's name. */
export function modelLabel(agent: string, model: string | null | undefined): string {
  if (!model || model === "default") return agentLabel(agent);
  const m = model.slice(model.lastIndexOf("/") + 1);
  if (m.startsWith("claude-") || agent === "claude") {
    const hit = CLAUDE_MODEL.exec(m);
    if (hit) {
      const nums = hit[2].split(/[-.]/).filter(Boolean).join(".");
      return nums ? `${cap(hit[1])} ${nums}` : cap(hit[1]);
    }
  }
  const gpt = GPT_MODEL.exec(m);
  if (gpt) return [`GPT-${gpt[1]}`, ...gpt[2].split("-").filter(Boolean).map(cap)].join(" ");
  return m;
}

/** D21: agent name, then its model; the model is left out when none or `default`. */
export const agentModel = (agent: string, model: string | null | undefined) =>
  model && model !== "default"
    ? `${agentLabel(agent)} · ${modelLabel(agent, model)}`
    : agentLabel(agent);

/** Shown for a missing value (priority, size, category, history `from`). */
export const NOT_SET = "Not set";

export function priorityLabel(p: Priority): string {
  switch (p) {
    case "low":
      return "Low";
    case "medium":
      return "Medium";
    case "high":
      return "High";
    case "urgent":
      return "Urgent";
    default:
      return assertNever(p, String(p));
  }
}

export function sizeLabel(s: Size): string {
  switch (s) {
    case "tiny":
      return "Tiny";
    case "small":
      return "Small";
    case "medium":
      return "Medium";
    case "large":
      return "Large";
    default:
      return assertNever(s, String(s));
  }
}

export function categoryLabel(c: Category): string {
  switch (c) {
    case "feature":
      return "Feature";
    case "bug":
      return "Bug";
    case "nfr":
      return "NFR";
    case "chore":
      return "Chore";
    default:
      return assertNever(c, String(c));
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

// Ordered tables: `satisfies Record` makes a new variant from a P7 regen fail tsc.
const STAGE_ORDER = { "code-review": 0, qa: 1, pr: 2 } satisfies Record<Stage, number>;
export const STAGES = Object.keys(STAGE_ORDER) as Stage[];
/** The stages an item passes through, in order, without its skips. */
export const stagesOf = (skips: readonly Stage[]) => STAGES.filter((s) => !skips.includes(s));

/** DV2 seam: the only place a project label is derived (Orca name, else the key). */
export function projectLabel(key: string, system: SystemStatus | null): string {
  return system?.projects?.find((p) => p.key === key)?.name ?? key;
}

/** The Orca projects the daemon reports, none before the first system read. */
export const orcaProjects = (system: SystemStatus | null) => system?.projects ?? [];

/** pernix-model `parse_project_key`: pernixd refuses any other project name as a key. */
const PROJECT_KEY = /^[A-Za-z0-9._:/-]{1,64}$/;
/** The Orca projects pernixd can hold, so they can hold experts: the name is a valid project key. */
export const pernixProjects = (system: SystemStatus | null) =>
  orcaProjects(system).filter((p) => PROJECT_KEY.test(p.name));

/** F1: the Orca key of the only project named exactly `name`, else null. */
export function projectKey(name: string, system: SystemStatus | null): string | null {
  const ps = system?.projects?.filter((p) => p.name === name) ?? [];
  return ps.length === 1 ? ps[0].key : null;
}

// "." and ".." collapse even as %2E (WHATWG URL), so they are escaped twice and project/text keyOf undoes it.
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

export function repoLabel(id: string, system: SystemStatus | null): string {
  return system?.repos.find((r) => r.repo === id)?.name ?? id;
}

/** Text the code built: a string, or an id or commit the code inserted (shown text defaults to the id). */
export type Seg = string | { id: string; shown?: string };

export const idSeg = (id: string, shown?: string): Seg => ({ id, shown });

export const segsText = (segs: Seg[]): string =>
  segs.map((s) => (typeof s === "string" ? s : (s.shown ?? s.id))).join("");

export const joinSegs = (lists: Seg[][], sep: string): Seg[] =>
  lists.flatMap((l, i) => (i ? [sep, ...l] : l));
