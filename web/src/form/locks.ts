import type { Field, ItemView } from "../api";
import type { FieldKey } from "./state";

/** Field -> form key, shared by learned `field-locked` and served `ItemView` locks (DS9). */
export function fieldKey(f: Field): FieldKey | null {
  if (typeof f === "object") return "skip" in f ? "skips" : "autoApprove";
  switch (f) {
    case "dependency":
      return "deps";
    case "auto-merge":
      return "autoMerge";
    case "needs-qa":
      return "needsQa";
    case "assignee":
      return null;
    default:
      return f;
  }
}

/** DS9: fields the daemon reports locked; `assignee` has no control and is ignored. */
export const locksOf = (v: ItemView): Set<FieldKey> =>
  new Set(v.locks?.flatMap((f) => fieldKey(f) ?? []));
