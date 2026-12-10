import type { VNode } from "preact";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

// Node env has no DOM: a minimal hook runner stands in for preact/hooks so effects and cleanups run.
type Effect = { deps?: unknown[]; cleanup?: unknown };
const slots = new Map<number, unknown>();
let slot = 0;
let pending: (() => void)[] = [];

vi.mock("preact/hooks", () => ({
  useState(init: unknown) {
    const k = slot++;
    if (!slots.has(k)) {
      const cell = [init, (v: unknown) => (cell[0] = v)];
      slots.set(k, cell);
    }
    return [...(slots.get(k) as unknown[])];
  },
  useRef(init: unknown) {
    const k = slot++;
    if (!slots.has(k)) slots.set(k, { current: init });
    return slots.get(k);
  },
  useEffect(fn: () => unknown, deps?: unknown[]) {
    const k = slot++;
    const prev = slots.get(k) as Effect | undefined;
    if (prev && deps?.every((d, j) => d === prev.deps?.[j])) return;
    pending.push(() => {
      if (typeof prev?.cleanup === "function") prev.cleanup();
      slots.set(k, { deps, cleanup: fn() });
    });
  },
  useId: () => "keep",
}));

vi.mock("../router", () => ({ setLeaveGuard: vi.fn(), leave: vi.fn() }));

const { leave, setLeaveGuard } = await import("../router");
const { Discard, useLeaveGuard } = await import("./guard");

const add = vi.fn();
const remove = vi.fn();

function render(dirty: boolean) {
  slot = 0;
  const r = useLeaveGuard(dirty);
  for (const f of pending) f();
  pending = [];
  return r;
}

function unmount() {
  for (const v of slots.values()) {
    const c = (v as Effect).cleanup;
    if (typeof c === "function") c();
  }
  slots.clear();
}

const guardFn = () => vi.mocked(setLeaveGuard).mock.calls.at(-1)?.[0] as (to: string) => boolean;

beforeEach(() => {
  vi.stubGlobal("addEventListener", add);
  vi.stubGlobal("removeEventListener", remove);
});

afterEach(() => {
  unmount();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

test("guard and beforeunload are registered only while dirty", () => {
  render(false);
  expect(setLeaveGuard).not.toHaveBeenCalled();
  expect(add).not.toHaveBeenCalled();

  render(true);
  expect(guardFn()).toBeTypeOf("function");
  expect(add).toHaveBeenCalledWith("beforeunload", expect.any(Function));
  const unload = add.mock.calls[0][1] as (e: Event) => void;
  const e = { preventDefault: vi.fn() } as unknown as Event;
  unload(e);
  expect(e.preventDefault).toHaveBeenCalled();

  render(false);
  expect(setLeaveGuard).toHaveBeenLastCalledWith(null);
  expect(remove).toHaveBeenCalledWith("beforeunload", unload);
});

test("blocked navigation keeps the target and opens the dialog; Keep editing closes it", () => {
  expect(render(true).dialog).toBeNull();
  expect(guardFn()("/board?p=a")).toBe(false);
  const { dialog } = render(true);
  expect(dialog).not.toBeNull();
  (dialog as VNode<{ onKeep(): void }>).props.onKeep();
  expect(render(true).dialog).toBeNull();
  expect(leave).not.toHaveBeenCalled();
});

test("Discard disarms the guard, then leaves for the kept target", () => {
  render(true);
  guardFn()("/items/it_0123456789");
  vi.mocked(leave).mockImplementation(() => expect(setLeaveGuard).toHaveBeenLastCalledWith(null));
  (render(true).dialog as VNode<{ onDiscard(): void }>).props.onDiscard();
  expect(leave).toHaveBeenCalledWith("/items/it_0123456789");
});

test("clear() removes the guard and the listener once", () => {
  const { clear } = render(true);
  clear();
  expect(setLeaveGuard).toHaveBeenLastCalledWith(null);
  expect(remove).toHaveBeenCalledTimes(1);
  unmount();
  expect(remove).toHaveBeenCalledTimes(1);
});

test("unmount cleans up", () => {
  render(true);
  unmount();
  expect(setLeaveGuard).toHaveBeenLastCalledWith(null);
  expect(remove).toHaveBeenCalledWith("beforeunload", add.mock.calls[0][1]);
});

test("Discard dialog: strings, Keep editing first and Danger Discard", () => {
  slot = 0;
  const onKeep = vi.fn();
  const onDiscard = vi.fn();
  const v = Discard({ onKeep, onDiscard }) as VNode<{
    title: string;
    summary: string;
    onClose(): void;
    footer: VNode<{ id?: string; variant?: string; children: string; onClick(): void }>[];
  }>;
  pending = [];
  expect(v.props.title).toBe("Discard changes?");
  expect(v.props.summary).toBe("Your changes to this item are not saved.");
  const [keep, discard] = v.props.footer;
  expect(keep.props).toMatchObject({ id: "keep", children: "Keep editing" });
  expect(discard.props).toMatchObject({ variant: "danger", children: "Discard" });
  keep.props.onClick();
  v.props.onClose();
  expect(onKeep).toHaveBeenCalledTimes(2);
  discard.props.onClick();
  expect(onDiscard).toHaveBeenCalled();
});

test("stay lets in-page moves pass; other targets still open the dialog", () => {
  slot = 0;
  useLeaveGuard(true, false, (to) => to.startsWith("/items/x/threads"));
  for (const f of pending) f();
  pending = [];
  expect(guardFn()("/items/x/threads?thread=t2")).toBe(true);
  expect(guardFn()("/board")).toBe(false);
  expect(add).toHaveBeenCalledWith("beforeunload", expect.any(Function));
});
