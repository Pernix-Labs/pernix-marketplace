import type { ThreadView } from "../api";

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

/** api-gaps seam: swap for the daemon's thread title when it exists. */
export function titleOf(t: ThreadView, textOf: TextOf = domText): string {
  const first = t.posts[0];
  return (first && firstLine(textOf(first.bodyHtml))) || threadFallback(t.id);
}
