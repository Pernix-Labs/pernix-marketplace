import type { ItemView } from "../api";
import { newKey } from "../client/key";
import { command } from "../client/routes";
import { ruleText } from "../text/rules";
import { expire } from "../ui/toasts";
import { DELETE_FAILED } from "./text";

export type Deleted = { ok: true; view: ItemView | null } | { ok: false; text: string };

type Entry = {
  key: string;
  // Stops the Undo window; null once it ended or was cancelled.
  stop: (() => void) | null;
  sending: Promise<void> | null;
  done: (o: Deleted) => void;
};

export const WINDOW_MS = 6000;

// Page-session memory only: nothing persisted, so a reload leaves the note a draft (DS13).
const items = new Map<string, Map<string, Entry>>();

const of = (item: string) => {
  let m = items.get(item);
  if (!m) {
    m = new Map();
    items.set(item, m);
  }
  return m;
};

export function hide(item: string, note: string, done: (o: Deleted) => void): void {
  const cur = of(item).get(note);
  // Already hidden (e.g. flush in flight from an unmounted view): the result goes to the latest caller.
  if (cur) {
    cur.done = done;
    return;
  }
  const e: Entry = { key: newKey(), stop: null, sending: null, done };
  e.stop = expire(WINDOW_MS, () => void flush(item, [note]));
  of(item).set(note, e);
}

export function undo(item: string, note: string): void {
  const e = of(item).get(note);
  if (!e?.stop) return;
  e.stop();
  of(item).delete(note);
}

/** Sends now (every hidden note, or `notes`) and resolves once every send settled. */
export function flush(item: string, notes?: readonly string[]): Promise<void> {
  const m = of(item);
  const all = [...m.entries()].filter(([n]) => !notes || notes.includes(n));
  return Promise.all(all.map(([note, e]) => send(item, note, e, m))).then(() => {});
}

function send(item: string, note: string, e: Entry, m: Map<string, Entry>): Promise<void> {
  e.stop?.();
  e.stop = null;
  e.sending ??= command(item, { kind: "delete-note", note }, e.key).then((r) => {
    m.delete(note);
    if (r.ok) return e.done({ ok: true, view: r.value.itemView ?? null });
    const f = r.fail;
    const d = f.type === "api" ? f.error.detail : null;
    const text = d && "rule" in d ? ruleText(d.rule, {}, DELETE_FAILED) : DELETE_FAILED;
    e.done({ ok: false, text });
  });
  return e.sending;
}

export const hidden = (item: string): string[] => [...of(item).keys()];

/** True while some note of `item` is inside its Undo window. */
export const pending = (item: string): boolean =>
  [...of(item).values()].some((e) => e.stop !== null);
