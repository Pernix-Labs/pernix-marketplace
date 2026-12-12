import { toChildArray, type VNode } from "preact";
import { beforeEach, expect, test, vi } from "vitest";
import { Button } from "../ui/Button";
import { TextField } from "../ui/TextField";

const H = vi.hoisted(() => ({
  slots: [] as unknown[],
  i: 0,
  effects: [] as (() => void)[],
  layout: [] as (() => void)[],
  first: true,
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
    useRef: (v: unknown) => {
      const i = H.i++;
      if (!(i in H.slots)) H.slots[i] = { current: v };
      return H.slots[i];
    },
    useEffect: (fn: () => void) => {
      if (H.first) H.effects.push(fn);
    },
    useLayoutEffect: (fn: () => void) => {
      H.layout.push(fn);
    },
    useId: () => "id",
  };
});

const SETTINGS = vi.hoisted(() => ({ cardsPerColumn: vi.fn(), setCardsPerColumn: vi.fn() }));
vi.mock("../client/settings", () => SETTINGS);
vi.mock("../live", () => ({ useLive: () => ({ writable: true }) }));
const TOAST = vi.hoisted(() => vi.fn());
vi.mock("../ui/toasts", () => ({ toast: TOAST }));
const MOD = vi.hoisted(() => ({ Confirm: (_p: unknown) => null }));
vi.mock("../pages/lazy", () => ({
  loader: () => ({ load: () => Promise.resolve(MOD) }),
}));

const { CardsPerColumn } = await import("./CardsPerColumn");

const ok = <T,>(value: T) => ({ ok: true as const, value, status: 200 });
const apiFail = (kind: string, detail: unknown) => ({
  ok: false as const,
  fail: { type: "api" as const, status: 400, error: { kind, detail, message: "m" } },
});
const flush = () => new Promise((r) => setTimeout(r, 0));

function render(): VNode {
  H.i = 0;
  H.layout = [];
  const v = CardsPerColumn({ mobile: false }) as VNode;
  H.first = false;
  return v;
}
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
const field = () =>
  find<{ error?: string; disabled?: boolean; value: string; onInput(e: unknown): void }>(
    render(),
    TextField,
  );
const typeText = (value: string) => field().props.onInput({ currentTarget: { value } });
const open = () => find<{ onClick(): void; disabled: boolean }>(render(), Button).props.onClick();
const confirmProps = () => {
  const node = find<{ error: string | null; onConfirm(): void }>(render(), MOD.Confirm);
  return node.props;
};

beforeEach(() => {
  H.slots = [];
  H.effects = [];
  H.layout = [];
  H.first = true;
  SETTINGS.cardsPerColumn.mockReset();
  SETTINGS.setCardsPerColumn.mockReset();
  TOAST.mockReset();
});

test("before the first read answers the field is disabled and shows no range error", () => {
  SETTINGS.cardsPerColumn.mockReturnValue(new Promise(() => {}));
  render();
  for (const fn of H.effects.splice(0)) fn();
  const f = field();
  expect(f.props.disabled).toBe(true);
  expect(f.props.error).toBeUndefined();
  expect(find<{ disabled: boolean }>(render(), Button).props.disabled).toBe(true);
});

test("a successful save moves focus to the heading", async () => {
  SETTINGS.cardsPerColumn.mockResolvedValue(ok({ cardsPerColumn: 7 }));
  SETTINGS.setCardsPerColumn.mockResolvedValue(ok({ cardsPerColumn: 9 }));
  render();
  for (const fn of H.effects.splice(0)) fn();
  await flush();
  render();
  typeText("9");
  open();
  await flush();
  const focus = vi.fn();
  const head = find<object>(render(), "h2") as unknown as { ref: { current: unknown } };
  head.ref.current = { focus };
  confirmProps().onConfirm();
  await flush();
  render();
  for (const fn of H.layout.splice(0)) fn();
  expect(focus).toHaveBeenCalledTimes(1);
  expect(SETTINGS.setCardsPerColumn).toHaveBeenCalledWith(9, expect.any(String));
});

test("a daemon refusal shows the range error on the field; a rule shows its text", async () => {
  SETTINGS.cardsPerColumn.mockResolvedValue(ok({ cardsPerColumn: 7 }));
  SETTINGS.setCardsPerColumn.mockResolvedValueOnce(
    apiFail("bad-request", { "bad-request": { field: "cardsPerColumn" } }),
  );
  render();
  for (const fn of H.effects.splice(0)) fn();
  await flush();
  render();
  typeText("9");
  open();
  await flush();
  confirmProps().onConfirm();
  await flush();
  expect(field().props.error).toBe("Enter a whole number from 1 to 99.");

  SETTINGS.setCardsPerColumn.mockResolvedValueOnce(
    apiFail("rule", { rule: { "human-only": { action: "set-cards-per-column" } } }),
  );
  typeText("8");
  open();
  await flush();
  confirmProps().onConfirm();
  await flush();
  expect(confirmProps().error).toBe("Only you may change cards per column.");
});
