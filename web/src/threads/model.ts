import type { Flag, PostView, ThreadView } from "../api";
import { actorText } from "../text/history";
import { threadFallback } from "./text";

export type TextOf = (html: string) => string;

/** Text content of daemon HTML via an inert document that is never inserted, so no script runs. */
export const domText: TextOf = (html) =>
  new DOMParser().parseFromString(html, "text/html").body.textContent ?? "";

function firstLine(text: string): string {
  return (
    text
      .split("\n")
      .map((l) => l.trim())
      .find((l) => l !== "") ?? ""
  );
}

const latest = (t: ThreadView): PostView | undefined => t.posts.at(-1);
const latestAt = (t: ThreadView): number => latest(t)?.at ?? t.at;

/** api-gaps seam: swap for the daemon's thread title when it exists. */
export function titleOf(t: ThreadView, textOf: TextOf = domText): string {
  const first = t.posts[0];
  return (first && firstLine(textOf(first.bodyHtml))) || threadFallback(t.id);
}

export function excerpt(t: ThreadView, textOf: TextOf = domText): string {
  const p = latest(t);
  return p ? `${actorText(p.author)}: ${firstLine(textOf(p.bodyHtml))}` : "";
}

export function turnOf(t: ThreadView, flags: Flag[]): "you" | { agent: string | null } | null {
  if (t.state !== "open") return null;
  if (
    flags.some(
      (f) =>
        typeof f.reason === "object" &&
        "thread-turn" in f.reason &&
        f.reason["thread-turn"] === t.id,
    )
  )
    return "you";
  const p = [...t.posts].reverse().find((x) => x.author !== "system");
  if (p?.author !== "human" || !p.needsReply) return null;
  const a = [...t.posts].reverse().find((x) => typeof x.author === "object")?.author;
  return { agent: typeof a === "object" ? a.agent.agent : null };
}

export function sortThreads(ts: ThreadView[]): ThreadView[] {
  return [...ts].sort(
    (a, b) =>
      Number(a.state !== "open") - Number(b.state !== "open") ||
      latestAt(b) - latestAt(a) ||
      (a.id < b.id ? -1 : a.id > b.id ? 1 : 0),
  );
}
