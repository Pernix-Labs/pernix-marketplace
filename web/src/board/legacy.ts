import type { ProjectRow } from "../api";
import { encode } from "./query";

// Loaded only by a bare /board's first visit, so it stays off the entry chunk.
const LEGACY = "pernix.board.filters";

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
