import { store } from "../store";
import type { ToastTone } from "./Toast";

export type ToastAction = { label: string } & ({ href: string } | { run: () => void });

/** Latest app toast (DS12); a new one replaces the old. */
export const toastStore = store<{ tone: ToastTone; text: string; action?: ToastAction } | null>(
  null,
);
let cancel: (() => void) | undefined;

export function toast(tone: ToastTone, text: string, ms = 6000, action?: ToastAction): void {
  cancel?.();
  toastStore.set({ tone, text, action });
  cancel = expire(ms, () => toastStore.set(null));
}

const MENU = ".px-popover, .px-menu, .px-menu__list";

/**
 * Runs `clear` after `ms` of time with no menu open: the host hides under a menu (ui.css), so a message that
 * timed out there would be lost unseen. Returns the cancel of a replaced message.
 */
export function expire(ms: number, clear: () => void): () => void {
  const dom = typeof document !== "undefined";
  let left = ms;
  let at = Date.now();
  let timer: ReturnType<typeof setTimeout> | undefined;
  // No DOM (node tests): no menus, so the plain timer runs.
  const watch = dom ? new MutationObserver(sync) : null;
  function end() {
    watch?.disconnect();
    clear();
  }
  function sync() {
    if (timer !== undefined) left -= Date.now() - at;
    clearTimeout(timer);
    const open = dom && document.querySelector(MENU) !== null;
    at = Date.now();
    timer = open ? undefined : setTimeout(end, left);
  }
  watch?.observe(document.body, { childList: true, subtree: true });
  sync();
  return () => {
    clearTimeout(timer);
    watch?.disconnect();
  };
}
