import type { ActorView, Flag, PostView, ThreadView } from "../api";
import { domText, firstLine, type TextOf } from "./title";

export { titleOf } from "./title";

const latest = (t: ThreadView): PostView | undefined => t.posts.at(-1);
const latestAt = (t: ThreadView): number => latest(t)?.at ?? t.at;

export function excerpt(
  t: ThreadView,
  textOf: TextOf = domText,
): { by: ActorView; text: string } | null {
  const p = latest(t);
  return p ? { by: p.author, text: firstLine(textOf(p.bodyHtml)) } : null;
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

/** The post that waits for the human, or null. Same fold as `turn_at` (pernix-rules threads.rs). */
export function asks(t: ThreadView): PostView | null {
  if (t.state !== "open") return null;
  let turn: "nobody" | "human" | "agents" = "nobody";
  let asked: PostView | null = null;
  for (const p of t.posts) {
    if (p.author === "system") continue;
    if (p.author === "human") {
      turn = p.needsReply ? "agents" : "nobody";
      asked = null;
    } else if (p.needsReply) {
      turn = "human";
      asked = p;
    } else if (turn === "agents") {
      turn = "nobody";
      asked = null;
    }
  }
  return turn === "human" ? asked : null;
}

export function sortThreads(ts: ThreadView[]): ThreadView[] {
  return [...ts].sort(
    (a, b) =>
      Number(a.state !== "open") - Number(b.state !== "open") ||
      latestAt(b) - latestAt(a) ||
      (a.id < b.id ? -1 : a.id > b.id ? 1 : 0),
  );
}
