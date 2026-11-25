import * as client from "../client/search";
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
  const h = hits.get();
  // A same-text re-run (R2.4) must not pend, or No match flickers on each board change.
  hits.set({ ...h, pending: h.pending || h.text !== t });
  timer = setTimeout(async () => {
    const r = await client.boardSearch(t);
    if (n === seq) hits.set({ text: t, ids: r.ok ? new Set(r.value.ids) : null, pending: false });
  }, SEARCH_DEBOUNCE_MS);
}
