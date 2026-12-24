import type { FieldKey } from "../form/state";

export type Key = "type" | "category" | "priority" | "size" | "agent" | "skips";
export type Row = Key | "needsQa";

/** Each Details row that edits in place: its name, the form fields it holds and, for a save editor (a popover with Cancel and Save, not a menu), `save`. */
export const ROWS: Record<Row, { name: string; keys: FieldKey[]; save?: true }> = {
  type: { name: "Type", keys: ["type"] },
  category: { name: "Category", keys: ["category"] },
  priority: { name: "Priority", keys: ["priority"] },
  size: { name: "Size", keys: ["size"] },
  agent: { name: "Agent and model", keys: ["agent", "model", "effort"], save: true },
  skips: { name: "Skips", keys: ["skips"], save: true },
  needsQa: { name: "QA", keys: ["needsQa"] },
};
