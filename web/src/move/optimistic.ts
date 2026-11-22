import type { BoardEntry, Status } from "../api";
import { live } from "../live";
import { store } from "../store";

export type Pending = { to: Status; after: number | null; prev?: Pending };
export const overlay = store<Map<string, Pending>>(new Map());

const edit = (f: (m: Map<string, Pending>) => void) => {
  const m = new Map(overlay.get());
  f(m);
  overlay.set(m);
};

export function apply(entries: BoardEntry[]): BoardEntry[] {
  const m = overlay.get();
  if (m.size === 0) return entries;
  return entries.map((e) => {
    const p = m.get(e.id);
    return p ? { ...e, status: p.to } : e;
  });
}

const confirmed = (p: Pending) => p.after !== null && live.state.get().boardSeq > p.after;

export const sending = (id: string, to: Status) =>
  edit((m) => m.set(id, { to, after: null, prev: m.get(id) }));
export const rollback = (id: string) =>
  edit((m) => {
    const prev = m.get(id)?.prev;
    if (prev && !confirmed(prev)) m.set(id, prev);
    else m.delete(id);
  });
export function sent(id: string): void {
  const p = overlay.get().get(id);
  if (p) edit((m) => m.set(id, { ...p, after: live.boardReads() }));
}

// Snapshot wins once a read started after the daemon applied the move. Client sequence only, never Board.at.
live.state.sub(() => {
  const m = overlay.get();
  if ([...m.values()].some(confirmed))
    edit((n) => {
      for (const [id, p] of n) if (confirmed(p)) n.delete(id);
    });
});
