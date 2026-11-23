import type { ThreadStateView } from "../api";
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
