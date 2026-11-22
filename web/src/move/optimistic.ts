import type { BoardEntry, Status } from "../api";
import { live } from "../live";
import { store } from "../store";

export type Pending = { to: Status; after: number | null };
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

export const sending = (id: string, to: Status) => edit((m) => m.set(id, { to, after: null }));
export const rollback = (id: string) => edit((m) => m.delete(id));
export function sent(id: string): void {
  const p = overlay.get().get(id);
  if (p) edit((m) => m.set(id, { ...p, after: live.boardReads() }));
}

// Snapshot wins once a read started after the daemon applied the move. Client sequence only, never Board.at.
live.state.sub(() => {
  const seq = live.state.get().boardSeq;
  const m = overlay.get();
  if ([...m.values()].some((p) => p.after !== null && seq > p.after))
    edit((n) => {
      for (const [id, p] of n) if (p.after !== null && seq > p.after) n.delete(id);
    });
});
