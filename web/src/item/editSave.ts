import type { ItemView } from "../api";
import type { Keys } from "../client/assign";
import { savedText } from "../form/errors";
import { locksOf } from "../form/locks";
import { noteFor } from "../form/note";
import { equal, type FieldKey, type FormValues, fromView } from "../form/state";
import { save } from "../form/submit";
import { lockedIn, SAVE_FAILED } from "../form/text";
import { segsText } from "../text/labels";

export type Key = "type" | "category" | "priority" | "size" | "agent" | "skips";
export type Msg = { tone: "error" | "note"; text: string } | null;

const GROUP: Record<Key | "needsQa", FieldKey[]> = {
  type: ["type", "size"],
  category: ["category"],
  priority: ["priority"],
  size: ["size"],
  agent: ["agent", "model", "effort"],
  skips: ["skips"],
  needsQa: ["needsQa"],
};

const take = (to: FormValues, from: FormValues, ks: FieldKey[]): FormValues => ({
  ...to,
  ...Object.fromEntries(ks.map((k) => [k, from[k]])),
});
const differs = (a: FormValues, b: FormValues, ks: FieldKey[]) => !equal(take(b, a, ks), b);

const err = (text: string): Msg => ({ tone: "error", text });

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
  const group = GROUP[a.field];
  if (!differs(a.draft, a.base, group)) return { view: null, msg: null, locked: null };

  const latest = await a.fresh(true);
  if (!latest) return { view: null, msg: err(SAVE_FAILED), locked: null };

  const locks = locksOf(latest);
  if (group.some((k) => locks.has(k)))
    return { view: latest, msg: null, locked: lockedIn(latest.status, latest.outcome) };

  const now = fromView(latest);
  if (!a.noted && differs(now, a.base, group) && differs(now, a.draft, group)) {
    const k = group.find((k) => differs(now, a.base, [k])) ?? group[0];
    return { view: latest, msg: { tone: "note", text: noteFor(k, now) }, locked: null };
  }

  const r = await save(a.view.id, a.draft, latest, a.keys, a.base);
  const o = r.outcome;
  const partial = o.saved.length > 0 && o.unsaved.length > 0;
  const tail = (t: string) => (partial ? `${t} ${savedText(o.saved, o.unsaved)}` : t);

  if (o.failure === "network") return { view: r.view, msg: err(tail(SAVE_FAILED)), locked: null };
  const e = o.errors;
  if (!e)
    return { view: r.view, msg: o.unsaved.length ? err(tail(SAVE_FAILED)) : null, locked: null };

  if (e.locked && group.includes(e.locked))
    return {
      view: r.view,
      msg: partial ? err(savedText(o.saved, o.unsaved)) : null,
      locked: e.fields[e.locked] ?? null,
    };
  const field = group.map((k) => e.fields[k]).find((t) => t !== undefined);
  const banner = e.banner ? segsText(e.banner) : null;
  return { view: r.view, msg: err(tail(field ?? banner ?? SAVE_FAILED)), locked: null };
}
