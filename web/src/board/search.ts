import * as client from "../client/routes";
import { hits } from "./filters";

export const SEARCH_DEBOUNCE_MS = 250;
let seq = 0;
let timer: ReturnType<typeof setTimeout> | undefined;

/** DS7 (R2.1-R2.7): debounced daemon search; a newer call or a clear drops any answer in flight. */
export function searchText(text: string): void {
  const t = text.trim();
  const n = ++seq;
  clearTimeout(timer);
  if (t === "") {
    hits.set({ text: "", ids: null, pending: false });
    return;
  }
  hits.set({ ...hits.get(), pending: true });
  timer = setTimeout(async () => {
    const r = await client.boardSearch(t);
    if (n === seq) hits.set({ text: t, ids: r.ok ? new Set(r.value.ids) : null, pending: false });
  }, SEARCH_DEBOUNCE_MS);
}
