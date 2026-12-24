import type { ItemView } from "../api";
import type { Keys } from "../client/assign";
import type { FormValues } from "../form/state";
import { save } from "../form/submit";

export type Key = "type" | "category" | "priority" | "size" | "agent" | "skips";
export type Msg = { tone: "error" | "note"; text: string } | null;

export async function submit(a: {
  field: Key | "needsQa";
  draft: FormValues;
  base: FormValues;
  /** The remote-change note for this field was already shown. */
  noted: boolean;
  view: ItemView;
  keys: Keys;
  fresh(read?: boolean): Promise<ItemView | null>;
}): Promise<{ view: ItemView | null; msg: Msg; locked: string | null }> {
  // shortcut: no equal, remote-change, lock or refusal rules yet, task 2 adds them.
  const latest = (await a.fresh(true)) ?? a.view;
  const r = await save(latest.id, a.draft, latest, a.keys, a.base);
  return { view: r.view, msg: null, locked: null };
}
