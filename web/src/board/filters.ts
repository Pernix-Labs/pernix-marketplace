import type { BoardEntry } from "../api/BoardEntry";
import type { FlagKind } from "../api/FlagKind";
import type { ItemType } from "../api/ItemType";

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

const KEY = "pernix.board.filters";
/** Every ItemType, in menu order; `satisfies` fails `tsc` on a new type. */
export const TYPES = Object.keys({ spec: 0, "one-off": 1 } satisfies Record<
  ItemType,
  number
>) as ItemType[];
const FLAGS = Object.keys({
  tampered: 0,
  attention: 1,
  "waiting-human": 2,
  "waiting-foreman": 3,
  blocked: 4,
  paused: 5,
} satisfies Record<FlagKind, number>);

const isMine = (e: BoardEntry) =>
  e.assignee === "human" || e.flags.some((f) => f.kind === "waiting-human");

/** DV3 seam: the only place board text matching lives (BoardEntry has no description). */
export function matchesText(e: BoardEntry, text: string): boolean {
  const t = text.trim().toLowerCase();
  return t === "" || e.id.toLowerCase().includes(t) || e.title.toLowerCase().includes(t);
}

export function applyFilters(es: BoardEntry[], f: Filters): BoardEntry[] {
  return es.filter(
    (e) =>
      (f.projects.length === 0 || f.projects.includes(e.project)) &&
      (f.repos.length === 0 || f.repos.includes(e.repo)) &&
      (!f.mine || isMine(e)) &&
      (f.types.length === 0 || f.types.includes(e.type)) &&
      (f.flags.length === 0 || e.flags.some((x) => f.flags.includes(x.kind))) &&
      matchesText(e, f.text),
  );
}

export function projectsOf(es: BoardEntry[]): { key: string; count: number }[] {
  const n = new Map<string, number>();
  for (const e of es) n.set(e.project, (n.get(e.project) ?? 0) + 1);
  return [...n].sort(([a], [b]) => (a < b ? -1 : 1)).map(([key, count]) => ({ key, count }));
}

export function reposOf(es: BoardEntry[], projects: string[]): string[] {
  const s = new Set<string>();
  for (const e of es) if (projects.length === 0 || projects.includes(e.project)) s.add(e.repo);
  return [...s].sort();
}

export function prune(f: Filters, es: BoardEntry[]): Filters {
  const present = new Set(es.map((e) => e.project));
  const projects = f.projects.filter((p) => present.has(p));
  const repos = reposOf(es, projects);
  return {
    ...f,
    projects,
    repos: f.repos.filter((r) => repos.includes(r)),
    types: f.types.filter((t) => TYPES.includes(t)),
    flags: f.flags.filter((x) => FLAGS.includes(x)),
  };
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

const strings = (v: unknown): v is string[] =>
  Array.isArray(v) && v.every((x) => typeof x === "string");

export function load(): Filters {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw === null) return EMPTY;
    const o = JSON.parse(raw);
    if (
      o?.v === 1 &&
      strings(o.projects) &&
      strings(o.repos) &&
      typeof o.mine === "boolean" &&
      strings(o.types) &&
      strings(o.flags) &&
      typeof o.text === "string"
    ) {
      const { projects, repos, mine, types, flags, text } = o;
      return {
        projects,
        repos,
        mine,
        types: types.filter((t: ItemType) => TYPES.includes(t)),
        flags: flags.filter((x: FlagKind) => FLAGS.includes(x)),
        text,
      };
    }
  } catch {}
  return EMPTY;
}

export function save(f: Filters): void {
  try {
    localStorage.setItem(KEY, JSON.stringify({ v: 1, ...f }));
  } catch {}
}
