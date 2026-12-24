import { useEffect, useState } from "preact/hooks";
import {
  ACTIONS,
  combo,
  defaults,
  KEY,
  label,
  recording,
  refused,
  type ShortcutAction,
  shortcuts,
  valid,
} from "../shell/keys";
import { DESTS } from "../shell/TabBar";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { isMac, useMobile } from "../ui/media";
import { Group, Line, Row } from "./Row";

const name = (a: ShortcutAction): string =>
  a === "new-item" ? "New item" : (DESTS.find((d) => d.nav === a)?.label ?? a);

const MODIFIERS = ["Shift", "Alt", "AltGraph", "Control", "Meta"];

const bad = (): string =>
  isMac()
    ? "Use Cmd and Shift or Option with a letter, number or Return."
    : "Use Ctrl and Shift or Alt with a letter, number or Enter.";

function setShortcut(a: ShortcutAction, c: string): void {
  const next = { ...shortcuts.get(), [a]: c };
  shortcuts.set(next);
  const d = defaults();
  const own = Object.fromEntries(ACTIONS.filter((x) => next[x] !== d[x]).map((x) => [x, next[x]]));
  try {
    localStorage.setItem(KEY, JSON.stringify(own));
  } catch {}
}

export function Shortcuts() {
  const s = useStore(shortcuts);
  const mobile = useMobile();
  // One row records at a time; msg is the refusal shown on that row.
  const [rec, setRec] = useState<{ a: ShortcutAction; msg?: string } | null>(null);
  const d = defaults();
  useEffect(() => () => recording.set(false), []);

  const stop = () => {
    recording.set(false);
    setRec(null);
  };
  const start = (a: ShortcutAction, el: HTMLElement) => {
    el.focus();
    recording.set(true);
    setRec({ a });
  };
  const press = (a: ShortcutAction) => (e: KeyboardEvent) => {
    if (rec?.a !== a) return;
    if (e.key === "Tab") return stop();
    e.preventDefault();
    if (e.key === "Escape") return stop();
    if (MODIFIERS.includes(e.key)) return;
    const c = combo(e);
    if (c === null || !valid(c)) return setRec({ a, msg: bad() });
    if (refused().includes(c)) return setRec({ a, msg: "The browser keeps this shortcut." });
    const other = ACTIONS.find((b) => b !== a && shortcuts.get()[b] === c);
    if (other) return setRec({ a, msg: `Taken by ${name(other)}.` });
    setShortcut(a, c);
    stop();
  };

  return (
    <Group id="px-set-keys" title="Keyboard shortcuts">
      <ul class="px-set__list">
        {ACTIONS.map((a) => (
          <Row
            key={a}
            name={name(a)}
            say={rec?.a === a ? "Press the new shortcut" : ""}
            control={
              <>
                <kbd class="px-fb-kbd">{label(s[a])}</kbd>
                <Button
                  size={mobile ? "touch" : "sm"}
                  onClick={(e) => start(a, e.currentTarget)}
                  onKeyDown={press(a)}
                  onBlur={stop}
                >
                  Change
                </Button>
                <Button
                  size={mobile ? "touch" : "sm"}
                  disabled={s[a] === d[a]}
                  onClick={() => setShortcut(a, d[a])}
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
