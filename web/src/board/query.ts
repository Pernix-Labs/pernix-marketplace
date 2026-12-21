import type { FlagKind, ItemType, Status } from "../api";
import type { Filters } from "./filters";
import { STATUSES } from "./order";

const LAST = "pernix.board.query";

export function decode(search: string): { f: Filters; status: Status | null; cols: Status[] } {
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
    cols: (q.getAll("column") as Status[]).filter((c) => STATUSES.includes(c)),
  };
}

export function encode(f: Filters, status: Status | null, cols: Status[] = []): string {
  const q = new URLSearchParams();
  for (const v of f.projects) q.append("project", v);
  for (const v of f.repos) q.append("repo", v);
  if (f.mine) q.set("mine", "1");
  for (const v of f.types) q.append("type", v);
  for (const v of f.flags) q.append("flag", v);
  if (f.text !== "") q.set("q", f.text);
  if (status) q.set("status", status);
  for (const c of cols) q.append("column", c);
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
