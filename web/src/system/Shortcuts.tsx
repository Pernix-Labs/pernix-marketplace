import { useEffect, useState } from "preact/hooks";
import {
  ACTIONS,
  combo,
  defaults,
  KEY,
  label,
  recording,
  type ShortcutAction,
  shortcuts,
  why,
} from "../shell/keys";
import { DESTS } from "../shell/TabBar";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { isMac, useMobile } from "../ui/media";
import { Group, Line, Row } from "./Row";

const name = (a: ShortcutAction): string =>
  a === "new-item" ? "New item" : (DESTS.find((d) => d.nav === a)?.label ?? a);

const MODIFIERS = ["Shift", "Alt", "AltGraph", "Control", "Meta"];

// A blur from a mouse press must not change a row's height before the click lands (TC5).
let held = false;
const hold = (e: MouseEvent) => {
  held = e.type === "mousedown";
};

const bad = (): string =>
  isMac()
    ? "Use Cmd and Shift or Option with a letter, number or Return."
    : "Use Ctrl and Shift or Alt with a letter, number or Enter.";

/** The one write path: refuses through why(), else saves; returns the refusal text or null. */
function setShortcut(a: ShortcutAction, c: string | null): string | null {
  if (c === null) return bad();
  const r = why(shortcuts.get(), a, c);
  if (r === "bad") return bad();
  if (r === "browser") return "The browser keeps this shortcut.";
  if (r) return `Taken by ${name(r)}.`;
  const next = { ...shortcuts.get(), [a]: c };
  shortcuts.set(next);
  const d = defaults();
  const own = Object.fromEntries(ACTIONS.filter((x) => next[x] !== d[x]).map((x) => [x, next[x]]));
  try {
    localStorage.setItem(KEY, JSON.stringify(own));
  } catch {}
  return null;
}

export function Shortcuts() {
  const s = useStore(shortcuts);
  const mobile = useMobile();
  // One row records or shows a refusal at a time; idle: not recording, msg stays until the next Change or Reset.
  const [rec, setRec] = useState<{ a: ShortcutAction; msg?: string; idle?: boolean } | null>(null);
  const d = defaults();
  useEffect(() => {
    // Kept after unmount: adding the same listener again is a no-op.
    for (const t of ["mousedown", "mouseup"]) addEventListener(t, hold as EventListener, true);
    return () => recording.set(false);
  }, []);

  const stop = () => {
    recording.set(false);
    setRec(null);
  };
  // Blur cancels recording now (D6); a refusal stays, the prompt goes once the press ends.
  const cancel = (a: ShortcutAction) => {
    recording.set(false);
    const clear = () =>
      setRec((r) => (r?.a !== a || r.idle ? r : r.msg ? { ...r, idle: true } : null));
    if (!held) return clear();
    addEventListener("mouseup", () => setTimeout(clear), { once: true });
  };
  const start = (a: ShortcutAction, el: HTMLElement) => {
    el.focus();
    recording.set(true);
    setRec({ a });
  };
  const press = (a: ShortcutAction) => (e: KeyboardEvent) => {
    // Tab leaves the button; its blur cancels.
    if (rec?.a !== a || rec.idle || e.key === "Tab") return;
    e.preventDefault();
    if (e.key === "Escape") return stop();
    if (MODIFIERS.includes(e.key)) return;
    const msg = setShortcut(a, combo(e));
    if (msg) return setRec({ a, msg });
    stop();
  };

  return (
    <Group id="px-set-keys" title="Keyboard shortcuts">
      <ul class="px-set__list">
        {ACTIONS.map((a) => (
          <Row
            key={a}
            name={name(a)}
            say={rec?.a === a && !rec.idle ? "Press the new shortcut" : ""}
            control={
              <>
                <kbd class="px-fb-kbd">{label(s[a])}</kbd>
                <Button
                  size={mobile ? "touch" : "sm"}
                  onClick={(e) => start(a, e.currentTarget)}
                  onKeyDown={press(a)}
                  onBlur={() => cancel(a)}
                >
                  Change
                </Button>
                <Button
                  size={mobile ? "touch" : "sm"}
                  disabled={s[a] === d[a]}
                  onClick={() => {
                    const msg = setShortcut(a, d[a]);
                    setRec(msg ? { a, msg, idle: true } : null);
                  }}
                >
                  Reset
                </Button>
              </>
            }
          >
            {rec?.a === a &&
              (rec.msg ? (
                <Line tone="error" alert>
                  {rec.msg}
                </Line>
              ) : (
                <Line>Press the new shortcut</Line>
              ))}
          </Row>
        ))}
      </ul>
    </Group>
  );
}
