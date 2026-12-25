import { useEffect, useRef } from "preact/hooks";
import { openMessage } from "../form/lazy";
import { navigate } from "../router";
import { type Nav, PREFETCH } from "../routes";
import { store, useStore } from "../store";
import { isMac } from "../ui/media";
import { DESTS } from "./TabBar";

export type ShortcutAction = "new-item" | Nav;
export const ACTIONS: ShortcutAction[] = ["new-item", ...DESTS.map((d) => d.nav)];
export const KEY = "pernix.shortcuts";

export function defaults(): Record<ShortcutAction, string> {
  const d = { "new-item": "Shift+Enter" } as Record<ShortcutAction, string>;
  DESTS.forEach((x, i) => {
    d[x.nav] = `${isMac() ? "Alt" : "Shift"}+Digit${i + 1}`;
  });
  return d;
}

export const refused = (): string[] => [
  ..."NTWPQ".split("").map((k) => `Shift+Key${k}`),
  ...(isMac() ? ["Shift+Digit3", "Shift+Digit4", "Shift+Digit5", "Alt+Digit8"] : []),
];

export const valid = (c: string): boolean =>
  c.includes("+") && /^(Alt\+)?(Shift\+)?(Key[A-Z]|Digit\d|Enter)$/.test(c);

/** Why a may not take c in s, else null (R5.3-R5.5): Change, Reset, read() and the storage event all go through it. */
export function why(
  s: Record<ShortcutAction, string>,
  a: ShortcutAction,
  c: string,
): "bad" | "browser" | ShortcutAction | null {
  if (!valid(c)) return "bad";
  if (refused().includes(c)) return "browser";
  return ACTIONS.find((b) => b !== a && s[b] === c) ?? null;
}

export function read(): Record<ShortcutAction, string> {
  const d = defaults();
  let out = { ...d };
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    if (raw && typeof raw === "object")
      for (const a of ACTIONS) {
        const c = (raw as Record<string, unknown>)[a];
        if (typeof c === "string") out[a] = c;
      }
  } catch {}
  // Every refused or duplicate choice falls back at once, so both sides of a duplicate do (R6.2).
  for (let drop: ShortcutAction[] = []; ; drop = []) {
    for (const a of ACTIONS) if (out[a] !== d[a] && why(out, a, out[a])) drop.push(a);
    if (!drop.length) return out;
    out = { ...out, ...Object.fromEntries(drop.map((a) => [a, d[a]])) };
  }
}

export const shortcuts = store(read());
export const recording = store(false);

// Node tests have no window.
globalThis.addEventListener?.("storage", (e) => {
  if (e.key === KEY) shortcuts.set(read());
});

export function combo(e: KeyboardEvent): string | null {
  const mac = isMac();
  if (e.isComposing || e.keyCode === 229) return null;
  if (!(mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey)) return null;
  // AltGr reports Ctrl+Alt on Windows and Linux; it types characters, never a shortcut (R2.6).
  if (!mac && e.getModifierState("AltGraph")) return null;
  const code = e.code === "NumpadEnter" ? "Enter" : e.code;
  return `${e.altKey ? "Alt+" : ""}${e.shiftKey ? "Shift+" : ""}${code}`;
}

export function label(c: string): string {
  if (!isMac()) return `Ctrl+${c.replace(/Key|Digit/, "")}`;
  const k = c.replace(/^(Alt\+)?(Shift\+)?(Key|Digit)?/, "");
  return `${c.includes("Alt+") ? "⌥" : ""}${c.includes("Shift+") ? "⇧" : ""}⌘${k === "Enter" ? "↩" : k}`;
}

export function useKeys(): (a: ShortcutAction) => {
  "aria-keyshortcuts": string;
  "data-key": string;
} {
  const s = useStore(shortcuts);
  return (a) => ({
    "aria-keyshortcuts": `${isMac() ? "Meta" : "Control"}+${s[a].replace(/Key|Digit/, "")}`,
    "data-key": label(s[a]),
  });
}

/** A modal inerts the tree around it, header included (D2); popups do not. */
const blocked = () => recording.get() || !!document.querySelector(".px-header")?.closest("[inert]");

export function useShortcuts(on: boolean, ready: boolean): void {
  // A ref, so a ready flip keeps the listener and a held Mod's hint (R4.1).
  const live = useRef(ready);
  live.current = ready;
  useEffect(() => {
    if (!on) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const hide = () => {
      clearTimeout(timer);
      delete document.documentElement.dataset.keys;
    };
    const mod = () => (isMac() ? "Meta" : "Control");
    const down = (e: KeyboardEvent) => {
      if (e.key === mod()) {
        if (!e.shiftKey && !e.altKey && !e.repeat && !blocked()) {
          clearTimeout(timer);
          timer = setTimeout(() => {
            document.documentElement.dataset.keys = "";
          }, 500);
        }
        return;
      }
      if (!(e.key === "Shift" || (e.key === "Alt" && (isMac() || !e.getModifierState("AltGraph")))))
        hide();
      if (e.defaultPrevented || blocked()) return;
      const c = combo(e);
      const s = shortcuts.get();
      const a = c === null ? undefined : ACTIONS.find((x) => s[x] === c);
      if (!a) return;
      e.preventDefault();
      if (e.repeat) return;
      if (a === "new-item") {
        if (live.current) openMessage("new-item");
        return;
      }
      PREFETCH[a]();
      navigate(DESTS.find((d) => d.nav === a)?.href ?? "/board");
    };
    const up = (e: KeyboardEvent) => {
      if (e.key === mod()) hide();
    };
    const vis = () => {
      if (document.visibilityState === "hidden") hide();
    };
    document.addEventListener("keydown", down);
    document.addEventListener("keyup", up);
    document.addEventListener("visibilitychange", vis);
    addEventListener("blur", hide);
    return () => {
      hide();
      document.removeEventListener("keydown", down);
      document.removeEventListener("keyup", up);
      document.removeEventListener("visibilitychange", vis);
      removeEventListener("blur", hide);
    };
  }, [on]);
}
