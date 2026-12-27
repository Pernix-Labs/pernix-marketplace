import type { ActorView, ThreadStateView } from "../api";
import { agentLabel, agentModel } from "../text/labels";
import { assertNever } from "../text/never";
import { ruleText } from "../text/rules";

export { READ_ONLY, RECONNECT, threadFallback } from "./title";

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
  if (typeof a === "object")
    return a.agent.foreman ? "Foreman" : agentModel(a.agent.agent, a.agent.model);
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
  t === "you" ? "Your turn" : `${t.agent === null ? "Agent" : agentLabel(t.agent)}'s turn`;
// R4.4: the foreman reads "the foreman" inside a sentence.
export const newPostText = (a: ActorView) =>
  typeof a === "object" && a.agent.foreman
    ? "New post from the foreman"
    : `New post from ${authorText(a)}`;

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
const TITLE_MAX = 120;
/** R1.5: the daemon counts Unicode scalar values, so count code points, not UTF-16 units. */
export const titleLong = (s: string) => [...s.trim()].length > TITLE_MAX;
export const TITLE_LONG = ruleText({ text: { "too-long": { field: "title", max: TITLE_MAX } } });
export const EDITOR_FAILED = "Can't load the editor";
export const EDITOR_OFFLINE = "Can't load the editor. The connection is down.";
export const EDITOR_UPDATED = "Pernix was updated. Copy your reply, then reload the page.";
export const NO_REPLY = "No reply needed";
export const RESOLVE_FAILED = "Couldn't resolve. Try again.";
export const REOPEN_FAILED = "Couldn't reopen. Try again.";
