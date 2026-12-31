import type { BoardEntry } from "../api/BoardEntry";
import type { FlagKind } from "../api/FlagKind";
import type { ItemType } from "../api/ItemType";
import type { SystemStatus } from "../api/SystemStatus";
import { store, track } from "../store";
import { quietLabel } from "../text/labels";

export type Filters = {
  projects: string[];
  repos: string[];
  mine: boolean;
  types: ItemType[];
  flags: FlagKind[];
  text: string;
};

export const EMPTY: Filters = {
  projects: [],
  repos: [],
  mine: false,
  types: [],
  flags: [],
  text: "",
};

/** Every ItemType, in menu order; `satisfies` fails `tsc` on a new type. */
export const TYPES = Object.keys({ spec: 0, task: 1, spike: 2 } satisfies Record<
  ItemType,
  number
>) as ItemType[];
export const entryAssigned = (e: BoardEntry) => e.liveness !== undefined && e.liveness !== "gone";

export const loudFlags = (e: BoardEntry) =>
  e.flags.filter((x) => quietLabel(x, entryAssigned(e)) === null);

const isMine = (e: BoardEntry) =>
  e.assignee === "human" || e.flags.some((f) => f.kind === "waiting-human");

/** Local id/title match: the fallback when daemon search is unavailable (R2.6), and the dependency picker. */
export function matchesText(e: BoardEntry, text: string): boolean {
  const t = text.trim().toLowerCase();
  return t === "" || e.id.toLowerCase().includes(t) || e.title.toLowerCase().includes(t);
}

export type Hits = { text: string; ids: Set<string> | null; pending: boolean };
export const hits = store<Hits>({ text: "", ids: null, pending: false });
let search: Promise<typeof import("./search")> | null = null;

export function searchText(text: string): void {
  const t = text.trim();
  if (!search) {
    if (t === "") return;
    // Pending until the first answer (R2.7); search.ts keeps it for the same text.
    hits.set({ text: t, ids: null, pending: true });
    track(new Promise<void>((done) => hits.sub(() => hits.get().pending || done())));
    const p = import("./search");
    search = p;
    p.catch(() => {
      if (search === p) search = null;
      hits.set({ ...hits.get(), pending: false });
    });
  }
  // Chained on one promise, so calls apply in order (a clear drops an earlier text).
  search.then((m) => m.searchText(text)).catch(() => {});
}

/** Names of the projects with these Orca keys; an unknown key adds none, so it matches nothing (R3.4). */
export const projectNames = (keys: string[], system: SystemStatus | null): string[] =>
  (system?.projects ?? []).filter((p) => keys.includes(p.key)).map((p) => p.name);

export function applyFilters(
  es: BoardEntry[],
  f: Filters,
  h: Hits | null = null,
  names: string[] = [],
): BoardEntry[] {
  return es.filter(
    (e) =>
      (f.projects.length === 0 || names.includes(e.project)) &&
      (f.repos.length === 0 || f.repos.includes(e.repo)) &&
      (!f.mine || isMine(e)) &&
      (f.types.length === 0 || f.types.includes(e.type)) &&
      (f.flags.length === 0 || loudFlags(e).some((x) => f.flags.includes(x.kind))) &&
      (f.text.trim() === "" || (h?.ids ? h.ids.has(e.id) : matchesText(e, h ? h.text : f.text))),
  );
}

export function reposOf(es: BoardEntry[], projects: string[]): string[] {
  const s = new Set<string>();
  for (const e of es) if (projects.length === 0 || projects.includes(e.project)) s.add(e.repo);
  return [...s].sort();
}

export function active(f: Filters): number {
  return [
    f.projects.length > 0,
    f.repos.length > 0,
    f.mine,
    f.types.length > 0,
    f.flags.length > 0,
    f.text.trim() !== "",
  ].filter(Boolean).length;
}
