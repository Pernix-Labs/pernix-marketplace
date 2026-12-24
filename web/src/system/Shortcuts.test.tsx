import type { VNode } from "preact";
import { beforeEach, expect, test, vi } from "vitest";
import { Button } from "../ui/Button";
import { Line, Row } from "./Row";

const H = vi.hoisted(() => ({ slots: [] as unknown[], i: 0 }));

vi.mock("preact/hooks", async (orig) => {
  const real = await orig<typeof import("preact/hooks")>();
  return {
    ...real,
    useState: (init: unknown) => {
      const i = H.i++;
      if (!(i in H.slots)) H.slots[i] = typeof init === "function" ? init() : init;
      return [
        H.slots[i],
        (x: unknown) => {
          H.slots[i] = typeof x === "function" ? x(H.slots[i]) : x;
        },
      ];
    },
    useEffect: () => {},
  };
});
vi.mock("../store", async (orig) => ({
  ...(await orig<typeof import("../store")>()),
  useStore: (s: { get(): unknown }) => s.get(),
}));
vi.mock("../form/lazy", () => ({ openMessage: vi.fn() }));
vi.mock("../router", () => ({ navigate: vi.fn(), Link: () => null }));
vi.mock("../routes", () => ({
  PREFETCH: {
    board: vi.fn(),
    "needs-you": vi.fn(),
    projects: vi.fn(),
    system: vi.fn(),
    settings: vi.fn(),
  },
}));

const mem = new Map<string, string>();
vi.stubGlobal("navigator", { platform: "MacIntel" });
vi.stubGlobal("localStorage", {
  getItem: (k: string) => mem.get(k) ?? null,
  setItem: (k: string, v: string) => {
    mem.set(k, v);
  },
});

const { Shortcuts } = await import("./Shortcuts");
const { KEY, read, recording, shortcuts } = await import("../shell/keys");

type Props = Record<string, unknown>;
const walk = (n: unknown): (VNode<Props> | string)[] => {
  if (typeof n === "string") return [n];
  if (Array.isArray(n)) return n.flatMap(walk);
  if (!n || typeof n !== "object" || !("props" in n)) return [];
  const node = n as VNode<Props>;
  return [node, ...Object.values(node.props).flatMap(walk)];
};
const render = (): VNode => {
  H.i = 0;
  return Shortcuts() as VNode;
};
const found = (type: unknown) =>
  walk(render()).filter((x): x is VNode<Props> => typeof x === "object" && x.type === type);
const buttons = (text: string) => found(Button).filter((b) => b.props.children === text);
const rows = () => found(Row);
const alerts = () =>
  found(Line)
    .filter((l) => l.props.alert)
    .map((l) => l.props.children);
const call = (h: unknown, arg?: unknown) => (h as (e?: unknown) => void)(arg);

const ev = (
  key: string,
  code = "",
  mods: { meta?: boolean; shift?: boolean; alt?: boolean } = {},
) => ({
  key,
  code,
  metaKey: !!mods.meta,
  ctrlKey: false,
  shiftKey: !!mods.shift,
  altKey: !!mods.alt,
  isComposing: false,
  keyCode: 0,
  repeat: false,
  getModifierState: () => false,
  preventDefault: vi.fn(),
});
const change = (i: number) =>
  call(buttons("Change")[i].props.onClick, { currentTarget: { focus: vi.fn() } });
const press = (i: number, e: unknown) => call(buttons("Change")[i].props.onKeyDown, e);

beforeEach(() => {
  H.slots = [];
  mem.clear();
  recording.set(false);
  shortcuts.set(read());
});

test("a valid press saves at once and stores only the non-default choice", () => {
  render();
  press(0, ev("B", "KeyB", { meta: true, shift: true }));
  expect(shortcuts.get()["new-item"]).toBe("Shift+Enter");
  expect(mem.has(KEY)).toBe(false);
  change(0);
  press(0, ev("B", "KeyB", { meta: true, shift: true }));
  expect(shortcuts.get()["new-item"]).toBe("Shift+KeyB");
  expect(JSON.parse(mem.get(KEY) ?? "{}")).toEqual({ "new-item": "Shift+KeyB" });
  expect(recording.get()).toBe(false);
  expect(found("kbd")[0].props.children).toBe("⇧⌘B");
});

test("a taken shortcut is refused with the owner's name and the old one kept", () => {
  render();
  change(0);
  press(0, ev("¡", "Digit1", { meta: true, alt: true }));
  expect(alerts()).toEqual(["Taken by Board."]);
  expect(shortcuts.get()["new-item"]).toBe("Shift+Enter");
  expect(mem.has(KEY)).toBe(false);
});

test("a browser-reserved shortcut is refused and the row keeps listening", () => {
  render();
  change(0);
  press(0, ev("N", "KeyN", { meta: true, shift: true }));
  expect(alerts()).toEqual(["The browser keeps this shortcut."]);
  expect(recording.get()).toBe(true);
  expect(shortcuts.get()["new-item"]).toBe("Shift+Enter");
});

test("a shortcut without Shift or Option gets the Cmd text and the row keeps listening", () => {
  render();
  change(0);
  press(0, ev("B", "KeyB", { meta: true }));
  expect(alerts()).toEqual(["Use Cmd and Shift or Option with a letter, number or Return."]);
  expect(recording.get()).toBe(true);
});

test("Escape keeps the old shortcut and ends the recording", () => {
  render();
  change(0);
  expect(rows()[0].props.say).toBe("Press the new shortcut");
  expect(found(Line).map((l) => l.props.children)).toContain("Press the new shortcut");
  press(0, ev("Escape", "Escape"));
  expect(recording.get()).toBe(false);
  expect(rows()[0].props.say).toBe("");
  expect(alerts()).toEqual([]);
  expect(shortcuts.get()["new-item"]).toBe("Shift+Enter");
});

test("Reset is disabled at the default and restores it after a change", () => {
  render();
  expect(buttons("Reset")[0].props.disabled).toBe(true);
  change(0);
  press(0, ev("B", "KeyB", { meta: true, shift: true }));
  expect(buttons("Reset")[0].props.disabled).toBe(false);
  call(buttons("Reset")[0].props.onClick);
  expect(shortcuts.get()["new-item"]).toBe("Shift+Enter");
  expect(buttons("Reset")[0].props.disabled).toBe(true);
  expect(mem.get(KEY)).toBe("{}");
});

test("Reset is refused when another action holds the default, and both shortcuts stay", () => {
  render();
  change(0);
  press(0, ev("B", "KeyB", { meta: true, shift: true }));
  change(1);
  press(1, ev("Enter", "Enter", { meta: true, shift: true }));
  call(buttons("Reset")[0].props.onClick);
  expect(alerts()).toEqual(["Taken by Board."]);
  // Focus leaving Reset for another row's button keeps the line, so that row does not move (TC5).
  for (const b of found(Button)) if (b.props.onBlur) call(b.props.onBlur);
  expect(alerts()).toEqual(["Taken by Board."]);
  expect(rows()[0].props.say).toBe("");
  expect(recording.get()).toBe(false);
  expect(shortcuts.get()).toMatchObject({ "new-item": "Shift+KeyB", board: "Shift+Enter" });
  expect(JSON.parse(mem.get(KEY) ?? "{}")).toEqual({
    "new-item": "Shift+KeyB",
    board: "Shift+Enter",
  });
});
