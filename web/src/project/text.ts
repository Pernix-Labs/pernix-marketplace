import type { ActorView, CharterView, ProjectEventView, RulingView } from "../api";
import type { Fail } from "../client/http";
import { agentModel, idSeg, type Seg } from "../text/labels";
import { roleAgentText } from "../text/roles";
import { ruleSegs } from "../text/rules";
import { hhmm } from "../time";

/** The Orca key a `/projects/:key` segment names, or null when it does not decode. */
export function keyOf(seg: string): string | null {
  try {
    const k = decodeURIComponent(seg);
    return k === "%2E" ? "." : k === "%2E%2E" ? ".." : k;
  } catch {
    return null;
  }
}

export const TABS = [
  ["charter", "Charter"],
  ["rulings", "Rulings"],
  ["context", "Context"],
  ["history", "History"],
] as const;

export const RENAME_LIMIT =
  "Project data follows the Orca project name. After a rename, items and project data stay under the old name.";

export function sourceText(r: Pick<RulingView, "source" | "item">): Seg[] {
  switch (r.source) {
    case "ui":
      return ["added in the web app"];
    case "thread":
      return r.item ? ["in a thread on ", idSeg(r.item)] : ["in a thread"];
    case "verbal":
      return ["told to the foreman"];
    case "migrated":
      return ["imported from plan.md"];
  }
}

export function webLink(s: string | undefined): string | null {
  if (s === undefined) return null;
  try {
    const u = new URL(s);
    return (u.protocol === "https:" || u.protocol === "http:") &&
      u.hostname !== "" &&
      u.username === "" &&
      u.password === ""
      ? s
      : null;
  } catch {
    return null;
  }
}

// Copies of text/history `actorText` and assign/model `dayTimeText`: importing either adds entry preload paths (E1).
export function whoText(a: ActorView): string {
  if (typeof a === "object") {
    const { handle, agent, model, foreman } = a.agent;
    return foreman ? `Foreman · ${handle}` : `${agentModel(agent, model)} · ${handle}`;
  }
  return a === "human" ? "you" : "system";
}

export const dayTime = (ms: number) =>
  `${new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "short" })} ${hhmm(ms)}`;

/** Ends with the handle, so `Who` can link it. */
export const savedText = (c: CharterView) => `Version ${c.version} · saved by ${whoText(c.by)}`;
export const versionText = (c: CharterView) => `${savedText(c)} · ${dayTime(c.at)}`;

export function eventText(
  e: Pick<ProjectEventView, "kind" | "charter" | "roleAgent" | "expert">,
): string {
  switch (e.kind) {
    case "charter-saved":
      return e.charter ? `Charter saved · version ${e.charter.version}` : "Charter saved";
    case "ruling-added":
      return "Ruling added";
    case "ruling-retired":
      return "Ruling retired";
    case "context-added":
      return "Context added";
    case "context-removed":
      return "Context removed";
    case "migrated":
      return "Imported from plan.md";
    case "role-agent-set":
      return e.roleAgent
        ? roleAgentText(e.roleAgent.role, e.roleAgent.entry)
        : "Role agent changed";
    case "expert-added":
      return named("Added expert", e.expert?.name);
    case "expert-edited":
      return named("Changed expert", e.expert?.name);
    case "expert-removed":
      return named("Removed expert", e.expert?.name);
    case "expert-git-on":
      return `${named("Added expert", e.expert?.name)} to git`;
    case "expert-git-off":
      return `${named("Stopped saving expert", e.expert?.name)} in git`;
  }
}

const named = (verb: string, name: string | undefined) => (name ? `${verb} ${name}` : verb);

export const NO_REPO = "No repo of this project is open on this machine.";
export const STALE = "The charter changed since you opened it.";
export const GONE = "Already gone.";
export const SAVE_FAILED = "Couldn't save. Try again.";
export const NO_REPO_NOW = "No repo of this project can take changes right now.";
export const OPENING = "A repo of this project is still opening. Try again in a moment.";

export type Refusal = { field?: string; text: Seg[]; stale?: true; gone?: true };

export function refusal(f: Fail): Refusal {
  if (f.type !== "api") return { text: [SAVE_FAILED] };
  const d = f.error.detail;
  if ("rule" in d) return { text: ruleSegs(d.rule, {}, f.error.message) };
  if ("store" in d && d.store.code === "stale-charter") return { text: [STALE], stale: true };
  if ("not-found" in d && ["ruling", "context"].includes(d["not-found"].id))
    return { text: [GONE], gone: true };
  // Only a repo still opening says to try again; the daemon's reason names its first fetch.
  if ("unavailable" in d)
    return {
      text: [d.unavailable.reason.includes("first fetch pending") ? OPENING : NO_REPO_NOW],
    };
  if ("bad-request" in d)
    return {
      field: d["bad-request"].field,
      text: ["This can't be saved as written. Check it."],
    };
  return { text: [SAVE_FAILED] };
}
