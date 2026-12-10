import type { FlagKind, ItemType, ProjectRow, Status } from "../api";
import type { Filters } from "./filters";
import { STATUSES } from "./order";

const LAST = "pernix.board.query";
const LEGACY = "pernix.board.filters";

export function decode(search: string): { f: Filters; status: Status | null } {
  const q = new URLSearchParams(search);
  const s = q.get("status") as Status;
  return {
    f: {
      projects: q.getAll("project"),
      repos: q.getAll("repo"),
      mine: q.get("mine") === "1",
      types: q.getAll("type") as ItemType[],
      flags: q.getAll("flag") as FlagKind[],
      text: q.get("q") ?? "",
    },
    status: STATUSES.includes(s) ? s : null,
  };
}

export function encode(f: Filters, status: Status | null): string {
  const q = new URLSearchParams();
  for (const v of f.projects) q.append("project", v);
  for (const v of f.repos) q.append("repo", v);
  if (f.mine) q.set("mine", "1");
  for (const v of f.types) q.append("type", v);
  for (const v of f.flags) q.append("flag", v);
  if (f.text !== "") q.set("q", f.text);
  if (status) q.set("status", status);
  return q.toString();
}

export function lastQuery(): string | null {
  try {
    return localStorage.getItem(LAST);
  } catch {
    return null;
  }
}

export function remember(search: string): void {
  try {
    localStorage.setItem(LAST, search);
  } catch {}
}

const strings = (v: unknown): v is string[] =>
  Array.isArray(v) && v.every((x) => typeof x === "string");

/** R3.6: the legacy v1 filters as a query, project names mapped to keys (no or two matches drop). */
export function migrate(rows: ProjectRow[]): string | null {
  try {
    const raw = localStorage.getItem(LEGACY);
    if (raw === null) return null;
    const o = JSON.parse(raw);
    const { projects: names, repos, mine, types, flags, text } = o ?? {};
    if (o?.v !== 1 || ![names, repos, types, flags].every(strings)) return null;
    const projects = names.flatMap((n: string) => {
      const m = rows.filter((r) => r.name === n);
      return m.length === 1 ? [m[0].key] : [];
    });
    return encode(
      { projects, repos, mine: mine === true, types, flags, text: `${text ?? ""}` },
      null,
    );
  } catch {
    return null;
  }
}

export function forgetLegacy(): void {
  try {
    localStorage.removeItem(LEGACY);
  } catch {}
}
