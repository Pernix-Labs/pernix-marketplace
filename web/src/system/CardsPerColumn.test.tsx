import { toChildArray, type VNode } from "preact";
import { beforeEach, expect, test, vi } from "vitest";
import { Button } from "../ui/Button";
import { TextField } from "../ui/TextField";

const H = vi.hoisted(() => ({
  slots: [] as unknown[],
  i: 0,
  layout: [] as (() => void)[],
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
    useLayoutEffect: (fn: () => void) => {
      H.layout.push(fn);
    },
    useId: () => "id",
  };
});

const SETTINGS = vi.hoisted(() => ({ setCardsPerColumn: vi.fn() }));
vi.mock("../client/settings", () => SETTINGS);
const LIVE = vi.hoisted(() => ({
  state: { writable: true, conn: "starting", board: null } as {
    writable: boolean;
    conn: string;
    board: { cardsPerColumn?: number } | null;
  },
}));
vi.mock("../live", () => ({ useLive: () => LIVE.state }));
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
const setLive = (board: { cardsPerColumn?: number } | null, conn: string) => {
  LIVE.state = { writable: conn === "ready", conn, board };
};
const texts = (n: unknown): string[] => {
  if (typeof n === "string") return [n];
  if (!n || typeof n !== "object") return [];
  return toChildArray((n as VNode<{ children?: unknown }>).props?.children as never).flatMap(texts);
};

function render(): VNode {
  H.i = 0;
  H.layout = [];
  return CardsPerColumn({ mobile: false }) as VNode;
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
  const node = find<{ body: string; error: string | null; onConfirm(): void }>(
    render(),
    MOD.Confirm,
  );
  return node.props;
};

beforeEach(() => {
  H.slots = [];
  H.layout = [];
  SETTINGS.setCardsPerColumn.mockReset();
  TOAST.mockReset();
  setLive(null, "starting");
});

test("F1 case 1: a value changed elsewhere reaches the card, and the old value can be saved again", () => {
  setLive({ cardsPerColumn: 7 }, "ready");
  render();
  expect(field().props.value).toBe("7");
  setLive({ cardsPerColumn: 9 }, "ready");
  render();
  expect(field().props.value).toBe("9");
  typeText("7");
  expect(find<{ disabled: boolean }>(render(), Button).props.disabled).toBe(false);
});

test("F1 case 2: a failed board read shows the error, and the board's return brings the value and clears it", () => {
  setLive(null, "no-data");
  render();
  expect(texts(render()).join(" ")).toContain("Couldn't read the cards per column.");
  setLive({ cardsPerColumn: 7 }, "ready");
  render();
  expect(field().props.disabled).toBe(false);
  expect(field().props.value).toBe("7");
  expect(texts(render()).join(" ")).not.toContain("Couldn't read the cards per column.");
});

test("before the board loads the field is disabled and shows no range error", () => {
  render();
  const f = field();
  expect(f.props.disabled).toBe(true);
  expect(f.props.error).toBeUndefined();
  expect(find<{ disabled: boolean }>(render(), Button).props.disabled).toBe(true);
});

test("a successful save moves focus to the heading", async () => {
  setLive({ cardsPerColumn: 7 }, "ready");
  SETTINGS.setCardsPerColumn.mockResolvedValue(ok({ cardsPerColumn: 9 }));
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
  setLive({ cardsPerColumn: 7 }, "ready");
  SETTINGS.setCardsPerColumn.mockResolvedValueOnce(
    apiFail("bad-request", { "bad-request": { field: "cardsPerColumn" } }),
  );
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
  expect(confirmProps().error).toEqual(["Only you may change cards per column."]);
});

test.each([
  ["1", "Each board column shows the first card. Open boards update now."],
  ["9", "Each board column shows the first 9 cards. Open boards update now."],
])("the confirm dialog counts the cards in words that fit %s", async (value, body) => {
  setLive({ cardsPerColumn: 7 }, "ready");
  render();
  typeText(value);
  open();
  await flush();
  expect(confirmProps().body).toBe(body);
});
