import type { Category, ItemType, Priority } from "../api";
import { categoryLabel, priorityLabel, sizeLabel } from "../text/labels";
import { SIZES } from "./state";

export const TYPES: ItemType[] = ["task", "spec", "spike"];
export const PRIORITY_OPTIONS = (["low", "medium", "high", "urgent"] as Priority[]).map((p) => ({
  value: p,
  label: priorityLabel(p),
}));
export const CATEGORY_OPTIONS = (["feature", "bug", "nfr", "chore"] as Category[]).map((c) => ({
  value: c,
  label: categoryLabel(c),
}));
export const sizeOptions = (t: ItemType) =>
  SIZES[t].map((s) => ({ value: s, label: sizeLabel(s) }));
