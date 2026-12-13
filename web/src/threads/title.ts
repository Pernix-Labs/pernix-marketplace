import type { ItemView, SystemStatus, ThreadView } from "../api";

export type TextOf = (html: string) => string;

/** Text content of daemon HTML via an inert document that is never inserted, so no script runs. */
export const domText: TextOf = (html) =>
  new DOMParser().parseFromString(html, "text/html").body.textContent ?? "";

export function firstLine(text: string): string {
  return (
    text
      .split("\n")
      .map((l) => l.trim())
      .find((l) => l !== "") ?? ""
  );
}

export function threadFallback(id: string): string {
  return `Thread ${id}`;
}

export const READ_ONLY = "This item is on another login's board. It can't be changed here.";
export const RECONNECT = "Reconnect to send.";

/** Banner text for an item this page cannot change; a closed item of this login gets none. */
export function readOnlyText(
  v: Pick<ItemView, "status" | "login" | "writable">,
  system: SystemStatus | null,
): string | null {
  if (v.writable) return null;
  if (v.status !== "done" && v.status !== "abandoned") return READ_ONLY;
  return system !== null && !system.sync.ownLogins.includes(v.login) ? READ_ONLY : null;
}

/** The served title; an older daemon or an untitled thread falls back to the first post's first line. */
export function titleOf(t: ThreadView, textOf: TextOf = domText): string {
  const first = t.posts[0];
  return t.title || (first && firstLine(textOf(first.bodyHtml))) || threadFallback(t.id);
}
