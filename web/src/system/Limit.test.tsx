import type { VNode } from "preact";
import { beforeEach, expect, test, vi } from "vitest";
import { Button } from "../ui/Button";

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
    useRef: (v: unknown) => {
      const i = H.i++;
      if (!(i in H.slots)) H.slots[i] = { current: v };
      return H.slots[i];
    },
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

function all<P>(n: unknown, type: unknown): VNode<P>[] {
  if (Array.isArray(n)) return n.flatMap((x) => all<P>(x, type));
  if (!n || typeof n !== "object" || !("props" in n)) return [];
  const node = n as VNode<P>;
  return [
    ...(node.type === type ? [node] : []),
    ...Object.values(node.props as object).flatMap((x) => all<P>(x, type)),
  ];
}
type Field = { value: string; onInput(e: unknown): void };
const field = () => all<Field>(render(), "input")[0].props;
const type = (value: string) => field().onInput({ currentTarget: { value } });
const save = () =>
  all<{ children: string; disabled: boolean }>(render(), Button).find(
    (b) => b.props.children === "Save",
  )?.props;

beforeEach(() => {
  H.slots = [];
  H.first = true;
  H.queue = [];
  limit = 5;
});

test("text typed before mount effects flush is kept and enables Save", () => {
  render();
  type("7");
  flush();
  expect(field().value).toBe("7");
  expect(save()?.disabled).toBe(false);
});

test("a new view.limit resets the field", () => {
  render();
  type("7");
  limit = 9;
  render();
  expect(field().value).toBe("9");
  expect(save()).toBeUndefined();
});
