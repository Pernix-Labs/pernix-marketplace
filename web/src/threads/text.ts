import type { ActorView, ThreadStateView } from "../api";
import { assertNever } from "../text/never";

export function threadFallback(id: string): string {
  return `Thread ${id}`;
}

export function threadStateText(s: ThreadStateView): string {
  if (typeof s === "object") return "Resolved";
  switch (s) {
    case "open":
      return "Open";
    default:
      return assertNever(s, String(s));
  }
}

export function authorText(a: ActorView): string {
  if (typeof a === "object") return `${a.agent.agent} · ${a.agent.model}`;
  switch (a) {
    case "human":
      return "You";
    case "system":
      return "System";
    default:
      return assertNever(a, String(a));
  }
}

export const postsText = (n: number) => (n === 1 ? "1 post" : `${n} posts`);
export const turnText = (t: "you" | { agent: string | null }) =>
  t === "you" ? "Your turn" : `${t.agent ?? "Agent"}'s turn`;
export const newPostText = (a: ActorView) => `New post from ${authorText(a)}`;

export const READ_ONLY = "This item is on another login's board. It can't be changed here.";
export const RECONNECT = "Reconnect to send.";
export const EMPTY_TITLE = "No threads yet";
export const EMPTY_BODY =
  "Ask a question or leave a decision here. Each comment starts its own thread and the assignee is notified.";
export const EMPTY_BODY_MOBILE =
  "Ask a question or leave a decision here. Each comment starts its own thread.";
export const PICK_TITLE = "Pick a thread";
export const PICK_BODY =
  "Threads waiting on you are marked. New posts also reach the assignee's watch.";
export const SEND_FAILED = "Couldn't send.";
export const REPLY_PLACEHOLDER = "Reply in thread…";
export const NEW_HELPER = "Every new comment starts its own thread.";
export const EDITOR_FAILED = "Can't load the editor";
export const NO_REPLY = "No reply needed";
export const RESOLVE_FAILED = "Couldn't resolve. Try again.";
export const REOPEN_FAILED = "Couldn't reopen. Try again.";
