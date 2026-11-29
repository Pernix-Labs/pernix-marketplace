import type { ActorView, RulingView } from "../api";
import { hhmm } from "../time";

export const RENAME_LIMIT =
  "Project data follows the Orca project name. After a rename, items and project data stay under the old name.";

export function sourceText(r: Pick<RulingView, "source" | "item">): string {
  switch (r.source) {
    case "ui":
      return "added in the web app";
    case "thread":
      return r.item ? `in a thread on ${r.item}` : "in a thread";
    case "verbal":
      return "told to the foreman";
    case "migrated":
      return "imported from plan.md";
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
    return foreman ? `foreman · ${handle}` : `${agent} · ${model} · ${handle}`;
  }
  return a === "human" ? "you" : "system";
}

export const dayTime = (ms: number) =>
  `${new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "short" })} ${hhmm(ms)}`;
