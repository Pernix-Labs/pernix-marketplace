import type { ItemView } from "../api";
import type { FieldKey } from "./state";

// api-gaps seam: ItemView carries no lock state yet, so no field is known locked before Save (Q2).
export function locksOf(_v: ItemView): Set<FieldKey> {
  return new Set();
}
