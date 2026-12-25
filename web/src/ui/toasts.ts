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
 * Runs `clear` after `ms`, counting only while no menu is open: the host hides under a menu (ui.css), so a
 * message that times out there would be lost before it is seen. Returns the cancel of a replaced message.
 */
export function expire(ms: number, clear: () => void): () => void {
  let left = ms;
  let since = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const done = () => {
    watch?.disconnect();
    clear();
  };
  const sync = () => {
    const open = typeof document !== "undefined" && document.querySelector(MENU) !== null;
    if (open && timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
      left -= Date.now() - since;
    } else if (!open && timer === undefined) {
      since = Date.now();
      timer = setTimeout(done, left);
    }
  };
  // No DOM (node tests): plain timer.
  const watch = typeof document === "undefined" ? null : new MutationObserver(sync);
  watch?.observe(document.body, { childList: true, subtree: true });
  sync();
  return () => {
    clearTimeout(timer);
    watch?.disconnect();
  };
}
