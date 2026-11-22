import { store, useStore } from "./store";

export type Theme = "light" | "dark" | "system";

const KEY = "pernix.theme";

/** Same read path as public/theme-boot.js. */
export function getTheme(): Theme {
  try {
    const t = localStorage.getItem(KEY);
    return t === "light" || t === "dark" ? t : "system";
  } catch {
    return "system";
  }
}

const current = store<Theme>(getTheme());

export function setTheme(t: Theme): void {
  try {
    localStorage.setItem(KEY, t);
  } catch {}
  const d = document.documentElement.dataset;
  if (t === "system") delete d.theme;
  else d.theme = t;
  current.set(t);
}

export const useTheme = (): Theme => useStore(current);
