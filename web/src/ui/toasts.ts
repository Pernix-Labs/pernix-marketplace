import { store } from "../store";
import type { ToastTone } from "./Toast";

export type ToastAction = { label: string } & ({ href: string } | { run: () => void });

/** Latest app toast (DS12); a new one replaces the old. */
export const toastStore = store<{ tone: ToastTone; text: string; action?: ToastAction } | null>(
  null,
);
let timer: ReturnType<typeof setTimeout> | undefined;

export function toast(tone: ToastTone, text: string, ms = 6000, action?: ToastAction): void {
  clearTimeout(timer);
  toastStore.set({ tone, text, action });
  timer = setTimeout(() => toastStore.set(null), ms);
}
