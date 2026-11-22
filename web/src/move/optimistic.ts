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

export function sending(id: string, to: Status): Pending {
  const p: Pending = { to, after: null, prev: overlay.get().get(id) };
  edit((m) => m.set(id, p));
  return p;
}
export const rollback = (id: string, p: Pending) =>
  edit((m) => {
    const top = m.get(id);
    if (top !== p) {
      for (let q = top; q; q = q.prev) if (q.prev === p) q.prev = p.prev;
    } else if (p.prev && !confirmed(p.prev)) m.set(id, p.prev);
    else m.delete(id);
  });
export const sent = (p: Pending) => {
  p.after = live.boardReads();
};

// Snapshot wins once a read started after the daemon applied the move. Client sequence only, never Board.at.
live.state.sub(() => {
  const m = overlay.get();
  if ([...m.values()].some(confirmed))
    edit((n) => {
      for (const [id, p] of n) if (confirmed(p)) n.delete(id);
    });
});
