import { toChildArray, type VNode } from "preact";
import { beforeEach, expect, test, vi } from "vitest";
import { Button } from "../ui/Button";
import { TextField } from "../ui/TextField";

// Mount effects run only on flush(), as Preact defers them to after paint.
const H = vi.hoisted(() => ({
  slots: [] as unknown[],
  i: 0,
  first: true,
  queue: [] as (() => void)[],
}));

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
    useEffect: (fn: () => void) => {
      if (H.first) H.queue.push(fn);
    },
    useLayoutEffect: () => {},
    useRef: (v: unknown) => ({ current: v }),
    useId: () => "id",
  };
});
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: true }),
}));

const { Limit } = await import("./Limit");

let limit = 5;
const render = () => {
  H.i = 0;
  const v = Limit({ view: { count: 3, limit }, mobile: false, onSet: () => {} }) as VNode;
  H.first = false;
  return v;
};
const flush = () => {
  for (const fn of H.queue.splice(0)) fn();
};

function find<P>(n: unknown, type: unknown): VNode<P> {
  const walk = (x: unknown): VNode<P> | null => {
    if (!x || typeof x !== "object") return null;
    const node = x as VNode<{ children?: unknown }>;
    if (node.type === type) return node as unknown as VNode<P>;
    for (const c of toChildArray(node.props?.children as never)) {
      const hit = walk(c);
      if (hit) return hit;
    }
    return null;
  };
  const hit = walk(n);
  if (!hit) throw new Error("not found");
  return hit;
}
const type = (value: string) =>
  find<{ onInput(e: unknown): void }>(render(), TextField).props.onInput({
    currentTarget: { value },
  });
const setDisabled = () => find<{ disabled: boolean }>(render(), Button).props.disabled;
const fieldValue = () => find<{ value: string }>(render(), TextField).props.value;

beforeEach(() => {
  H.slots = [];
  H.first = true;
  H.queue = [];
  limit = 5;
});

test("text typed before mount effects flush is kept and enables Set limit", () => {
  render();
  type("7");
  flush();
  expect(fieldValue()).toBe("7");
  expect(setDisabled()).toBe(false);
});

test("a new view.limit resets the field", () => {
  render();
  type("7");
  limit = 9;
  render();
  expect(fieldValue()).toBe("9");
  expect(setDisabled()).toBe(true);
});

test("an unchanged value says why Set limit is disabled (R7.3)", () => {
  const hint = "Change the value to save";
  const has = () => JSON.stringify(render()).includes(hint);
  expect(has()).toBe(true);
  type("7");
  expect(has()).toBe(false);
  type("5");
  expect(has()).toBe(true);
});
