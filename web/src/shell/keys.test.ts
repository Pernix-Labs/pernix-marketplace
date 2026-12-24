import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

// Node env has no DOM: effects run at once, events go through plain EventTargets.
const H = vi.hoisted(() => ({ cleanups: [] as (() => void)[] }));
vi.mock("preact/hooks", () => ({
  useState: (i: unknown) => [typeof i === "function" ? (i as () => unknown)() : i, () => {}],
  useRef: (current: unknown) => ({ current }),
  useEffect: (fn: () => (() => void) | undefined) => {
    const c = fn();
    if (c) H.cleanups.push(c);
  },
  useLayoutEffect: (fn: () => (() => void) | undefined) => {
    const c = fn();
    if (c) H.cleanups.push(c);
  },
}));
vi.mock("../form/lazy", () => ({ openMessage: vi.fn() }));
vi.mock("../router", () => ({ navigate: vi.fn() }));
vi.mock("../routes", () => ({
  PREFETCH: {
    board: vi.fn(),
    "needs-you": vi.fn(),
    projects: vi.fn(),
    system: vi.fn(),
    settings: vi.fn(),
  },
}));

const win = new EventTarget();
const mem = new Map<string, string>();
let inert = false;
const doc = Object.assign(new EventTarget(), {
  documentElement: { dataset: {} as Record<string, string> },
  visibilityState: "visible",
  querySelector: () => ({ closest: () => (inert ? {} : null) }),
});
function stub(platform: string) {
  vi.stubGlobal("navigator", { platform });
  vi.stubGlobal("document", doc);
  vi.stubGlobal("addEventListener", win.addEventListener.bind(win));
  vi.stubGlobal("removeEventListener", win.removeEventListener.bind(win));
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => mem.get(k) ?? null,
    setItem: (k: string, v: string) => mem.set(k, v),
  });
}
stub("MacIntel");

const { openMessage } = await import("../form/lazy");
const { navigate } = await import("../router");
const { combo, KEY, label, read, shortcuts, useKeys, useShortcuts } = await import("./keys");

type Init = Partial<Omit<KeyboardEvent, "getModifierState">> & { altGraph?: boolean };
function ev({ altGraph = false, ...init }: Init, type = "keydown") {
  return Object.assign(new Event(type, { cancelable: true }), {
    key: "",
    code: "",
    metaKey: false,
    ctrlKey: false,
    shiftKey: false,
    altKey: false,
    repeat: false,
    isComposing: false,
    keyCode: 0,
    getModifierState: (m: string) => m === "AltGraph" && altGraph,
    ...init,
  }) as unknown as KeyboardEvent;
}
const press = (init: Init, type = "keydown") => {
  const e = ev(init, type);
  doc.dispatchEvent(e);
  return e;
};

beforeEach(() => {
  mem.clear();
  inert = false;
  stub("MacIntel");
  shortcuts.set(read());
});
afterEach(() => {
  for (const c of H.cleanups.splice(0)) c();
  vi.useRealTimers();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

test("combo: physical key with exactly Mod and the extra modifiers (R2.5, R2.6, R3.2, R3.3)", () => {
  const cmd = { metaKey: true, altKey: true };
  expect(combo(ev({ ...cmd, code: "Digit1", key: "¡" }))).toBe("Alt+Digit1");
  expect(combo(ev({ ctrlKey: true, altKey: true, code: "Digit1" }))).toBeNull();
  expect(combo(ev({ ...cmd, ctrlKey: true, code: "Digit1" }))).toBeNull();
  expect(combo(ev({ ...cmd, isComposing: true, code: "Digit1" }))).toBeNull();
  expect(combo(ev({ ...cmd, keyCode: 229, code: "Digit1" }))).toBeNull();
  expect(combo(ev({ metaKey: true, shiftKey: true, code: "NumpadEnter" }))).toBe("Shift+Enter");
  expect(combo(ev({ ...cmd, code: "Numpad1" }))).toBe("Alt+Numpad1");
  stub("Win32");
  expect(combo(ev({ ctrlKey: true, shiftKey: true, code: "Digit1" }))).toBe("Shift+Digit1");
  expect(combo(ev({ metaKey: true, shiftKey: true, code: "Digit1" }))).toBeNull();
  expect(combo(ev({ ctrlKey: true, altKey: true, altGraph: true, code: "Digit7" }))).toBeNull();
  expect(combo(ev({ ctrlKey: true, altKey: true, code: "KeyB" }))).toBe("Alt+KeyB");
});

test("label and aria-keyshortcuts on both systems (R3.4, R3.5)", () => {
  const all = () =>
    ["Shift+Enter", "Alt+Digit1", "Shift+Digit1"].map((c) => {
      shortcuts.set({ ...shortcuts.get(), board: c });
      const k = useKeys()("board");
      expect(k["data-key"]).toBe(label(c));
      return [k["data-key"], k["aria-keyshortcuts"]];
    });
  expect(all()).toEqual([
    ["⇧⌘↩", "Meta+Shift+Enter"],
    ["⌥⌘1", "Meta+Alt+1"],
    ["⇧⌘1", "Meta+Shift+1"],
  ]);
  stub("Linux x86_64");
  expect(all()).toEqual([
    ["Ctrl+Shift+Enter", "Control+Shift+Enter"],
    ["Ctrl+Alt+1", "Control+Alt+1"],
    ["Ctrl+Shift+1", "Control+Shift+1"],
  ]);
});

test("read: bad JSON, refused, duplicate or bad shape falls back to the default (R6.2)", () => {
  const d = read();
  expect(d).toEqual({
    "new-item": "Shift+Enter",
    board: "Alt+Digit1",
    "needs-you": "Alt+Digit2",
    projects: "Alt+Digit3",
    system: "Alt+Digit4",
    settings: "Alt+Digit5",
  });
  mem.set(KEY, "{nope");
  expect(read()).toEqual(d);
  mem.set(
    KEY,
    JSON.stringify({ board: "Shift+KeyN", projects: "KeyB", system: 5, settings: "Alt+Digit2" }),
  );
  expect(read()).toEqual(d);
  mem.set(KEY, JSON.stringify({ board: "Shift+KeyB" }));
  expect(read()).toEqual({ ...d, board: "Shift+KeyB" });
});

describe("listener", () => {
  const nav = { metaKey: true, altKey: true, code: "Digit2" };

  test("runs a nav shortcut wherever focus is, with preventDefault (R1.1, R1.4, R2.1)", () => {
    useShortcuts(true, true);
    // A key typed in a focused input bubbles to document with the input as target.
    const input = { tagName: "INPUT", isContentEditable: false };
    const e = ev(nav);
    Object.defineProperty(e, "target", { value: input });
    doc.dispatchEvent(e);
    expect(e.target).toBe(input);
    expect(e.defaultPrevented).toBe(true);
    expect(navigate).toHaveBeenCalledWith("/needs-you");
  });

  test("modal open: header inert, shortcut ignored (R2.2)", () => {
    useShortcuts(true, true);
    inert = true;
    expect(press(nav).defaultPrevented).toBe(false);
    expect(navigate).not.toHaveBeenCalled();
  });

  test("a repeat does not run the action again (R1.5)", () => {
    useShortcuts(true, true);
    press(nav);
    expect(press({ ...nav, repeat: true }).defaultPrevented).toBe(true);
    expect(navigate).toHaveBeenCalledTimes(1);
  });

  test("New item runs only while ready (R1.2, R1.3)", () => {
    useShortcuts(true, false);
    const ni = { metaKey: true, shiftKey: true, code: "Enter" };
    expect(press(ni).defaultPrevented).toBe(true);
    expect(openMessage).not.toHaveBeenCalled();
    for (const c of H.cleanups.splice(0)) c();
    useShortcuts(true, true);
    press(ni);
    expect(openMessage).toHaveBeenCalledWith("new-item");
  });

  test("holding Mod 500 ms shows hints; release, blur or another key hides them (R4.1, R4.2, R4.4)", () => {
    vi.useFakeTimers();
    useShortcuts(true, true);
    const shown = () => "keys" in doc.documentElement.dataset;
    press({ key: "Meta", metaKey: true });
    vi.advanceTimersByTime(499);
    expect(shown()).toBe(false);
    vi.advanceTimersByTime(1);
    expect(shown()).toBe(true);
    press({ key: "Shift", metaKey: true, shiftKey: true });
    expect(shown()).toBe(true);
    press({ key: "Meta" }, "keyup");
    expect(shown()).toBe(false);
    press({ key: "Meta", metaKey: true });
    vi.advanceTimersByTime(500);
    win.dispatchEvent(new Event("blur"));
    expect(shown()).toBe(false);
    press({ key: "Meta", metaKey: true });
    press({ key: "c", metaKey: true, code: "KeyC" });
    vi.advanceTimersByTime(1000);
    expect(shown()).toBe(false);
  });

  test("a storage event from another tab switches the shortcut (R6.4)", () => {
    useShortcuts(true, true);
    mem.set(KEY, JSON.stringify({ board: "Shift+KeyB" }));
    win.dispatchEvent(Object.assign(new Event("storage"), { key: KEY }));
    press({ metaKey: true, shiftKey: true, code: "KeyB" });
    expect(navigate).toHaveBeenCalledWith("/board");
  });
});
