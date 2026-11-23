import { store } from "../store";
import type { ToastTone } from "./Toast";

/** Latest app toast (DS12); a new one replaces the old. */
export const toastStore = store<{ tone: ToastTone; text: string } | null>(null);
let timer: ReturnType<typeof setTimeout> | undefined;

export function toast(tone: ToastTone, text: string, ms = 6000): void {
  clearTimeout(timer);
  toastStore.set({ tone, text });
  timer = setTimeout(() => toastStore.set(null), ms);
}
