import type { EventView, ItemView } from "../api";
import type { Keys } from "../client/assign";
import { savedText } from "../form/errors";
import { locksOf } from "../form/locks";
import { noteFor } from "../form/note";
import { equal, type FieldKey, type FormValues, fromView } from "../form/state";
import { save } from "../form/submit";
import { lockedIn, SAVE_FAILED } from "../form/text";
import { segsText } from "../text/labels";

export type Msg = { tone: "error" | "note"; text: string } | null;

const take = (to: FormValues, from: FormValues, ks: FieldKey[]): FormValues => ({
  ...to,
  ...Object.fromEntries(ks.map((k) => [k, from[k]])),
});
const differs = (a: FormValues, b: FormValues, ks: FieldKey[]) => !equal(take(b, a, ks), b);

const err = (text: string): Msg => ({ tone: "error", text });

const noteOf = (g: FieldKey[], now: FormValues, base: FormValues): Msg => {
  const k = g.find((k) => differs(now, base, [k])) ?? g[0];
  return { tone: "note", text: noteFor(k, now) };
};

export function remote(g: FieldKey[], view: ItemView, base: FormValues): Msg {
  const now = fromView(view);
  return differs(now, base, g) ? noteOf(g, now, base) : null;
}

/** A row's base once its remote-change note showed: the row's fields as the latest view, the others as at open (R5.5 to R5.7). */
export const rowBase = (g: FieldKey[], base: FormValues, view: ItemView): FormValues =>
  take(base, fromView(view), g);

export async function submit(a: {
  fields: FieldKey[];
  draft: FormValues;
  base: FormValues;
  /** The remote-change note for this row was already shown: its base is then the row as `view` shows it. */
  noted: boolean;
  view: ItemView;
  keys: Keys;
  fresh(read?: boolean): Promise<ItemView | null>;
}): Promise<{ view: ItemView | null; events: EventView[]; msg: Msg; locked: string | null }> {
  const g = a.fields;
  // "Changed" means different from what the row shows now, never from the value at open.
  const base = a.noted ? rowBase(g, a.base, a.view) : a.base;
  if (!differs(a.draft, base, g)) return { view: null, events: [], msg: null, locked: null };

  const latest = await a.fresh(true);
  if (!latest) return { view: null, events: [], msg: err(SAVE_FAILED), locked: null };

  const locks = locksOf(latest);
  if (g.some((k) => locks.has(k)))
    return { view: latest, events: [], msg: null, locked: lockedIn(latest.status, latest.outcome) };

  const now = fromView(latest);
  if (differs(now, base, g) && differs(now, a.draft, g))
    return { view: latest, events: [], msg: noteOf(g, now, base), locked: null };

  const r = await save(a.view.id, a.draft, latest, a.keys, base);
  const o = r.outcome;
  const partial = o.saved.length > 0 && o.unsaved.length > 0;
  const tail = (t: string) => (partial ? `${t} ${savedText(o.saved, o.unsaved)}` : t);
  const done = (msg: Msg, locked: string | null = null) => ({
    view: r.view,
    events: r.events,
    msg,
    locked,
  });

  if (o.failure === "network") return done(err(tail(SAVE_FAILED)));
  const e = o.errors;
  if (!e) return done(o.unsaved.length ? err(tail(SAVE_FAILED)) : null);

  if (e.locked && g.includes(e.locked))
    return done(partial ? err(savedText(o.saved, o.unsaved)) : null, e.fields[e.locked] ?? null);
  // 401: the shell's session-ended flow speaks, as on the Edit page.
  if (!e.banner && !Object.keys(e.fields).length && !Object.keys(e.deps).length) return done(null);
  // A refusal may name a field the group sends along, such as Skips' reason.
  const field =
    g.map((k) => e.fields[k]).find((t) => t !== undefined) ?? Object.values(e.fields)[0];
  const banner = e.banner ? segsText(e.banner) : null;
  return done(err(tail(field ?? banner ?? SAVE_FAILED)));
}
