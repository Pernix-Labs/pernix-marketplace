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

/** Board item dialog params (design "board/query.ts"); never part of the stored board query. */
export const DIALOG_KEYS = ["item", "tab", "doc", "thread", "report"];
// Inlined, not imported from routes.ts: routes.ts imports BoardPage, which imports this module.
const ID = /^it_[0-9a-f]{10}$/;
const TAB = /^(docs|threads|reports|history|assignments)$/;
const ITEM_PATH = /^\/items\/(it_[0-9a-f]{10})(?:\/(docs|threads|reports|history|assignments))?$/;

export function splitDialog(search: string): {
  board: string;
  item: string | null;
  tab: string | null;
  dialog: string;
} {
  const board = new URLSearchParams();
  const dialog = new URLSearchParams();
  for (const [k, v] of new URLSearchParams(search))
    (DIALOG_KEYS.includes(k) ? dialog : board).append(k, v);
  const item = dialog.get("item");
  const tab = dialog.get("tab");
  return {
    board: board.toString(),
    item: item !== null && ID.test(item) ? item : null,
    tab: tab !== null && TAB.test(tab) ? tab : null,
    dialog: dialog.toString(),
  };
}

/** Maps an item path to the board dialog address while on `/board`: open, also at a tab such as the "Waiting on you" chip's thread (push), or same-item tab (replace); else null (D1, D2, D4). */
export function dialogHref(to: string, search: string): { href: string; replace: boolean } | null {
  const u = new URL(to, "http://h");
  const m = ITEM_PATH.exec(u.pathname);
  if (!m) return null;
  const [, id, tab] = m;
  const s = splitDialog(search);
  const open = s.item !== null;
  if (open && s.item !== id) return null;
  const q = new URLSearchParams(s.board);
  q.set("item", id);
  if (tab) q.set("tab", tab);
  for (const k of ["doc", "thread", "report"]) {
    const v = u.searchParams.get(k);
    if (v !== null) q.set(k, v);
  }
  return { href: `/board?${q}`, replace: open };
}
