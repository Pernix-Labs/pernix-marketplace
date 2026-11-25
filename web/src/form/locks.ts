import type { ItemView } from "../api";
import { fieldKey } from "./errors";
import type { FieldKey } from "./state";

/** DS9: fields the daemon reports locked; `assignee` has no control and is ignored. */
export const locksOf = (v: ItemView): Set<FieldKey> =>
  new Set(v.locks?.flatMap((f) => fieldKey(f) ?? []));
