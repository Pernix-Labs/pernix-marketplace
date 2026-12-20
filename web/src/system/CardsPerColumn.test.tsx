import type { VNode } from "preact";
import { beforeEach, expect, test, vi } from "vitest";
import { Button } from "../ui/Button";

const H = vi.hoisted(() => ({
  slots: [] as unknown[],
  i: 0,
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
    useEffect: () => {},
  };
});

const SETTINGS = vi.hoisted(() => ({ setCardsPerColumn: vi.fn(), cardsPerColumn: vi.fn() }));
vi.mock("../client/settings", () => SETTINGS);
const LIVE = vi.hoisted(() => ({
  state: { writable: true, conn: "starting", board: null, boardSeq: 0 } as {
    writable: boolean;
    conn: string;
    board: { cardsPerColumn?: number } | null;
    boardSeq: number;
  },
  reads: 0,
}));
vi.mock("../live", () => ({
  useLive: () => LIVE.state,
  live: { boardReads: () => LIVE.reads },
}));

const { CardsPerColumn } = await import("./CardsPerColumn");

const ok = <T,>(value: T) => ({ ok: true as const, value, status: 200 });
const apiFail = (kind: string, detail: unknown) => ({
  ok: false as const,
  fail: { type: "api" as const, status: 400, error: { kind, detail, message: "m" } },
});
const flush = () => new Promise((r) => setTimeout(r, 0));
const setLive = (board: { cardsPerColumn?: number } | null, conn: string, seq = 1) => {
  LIVE.state = { writable: conn === "ready", conn, board, boardSeq: seq };
  LIVE.reads = Math.max(LIVE.reads, seq);
};

function render(): VNode {
  H.i = 0;
  return CardsPerColumn({ mobile: false }) as VNode;
}
function nodes(n: unknown): (VNode<Record<string, unknown>> | string)[] {
  if (typeof n === "string") return [n];
  if (Array.isArray(n)) return n.flatMap(nodes);
  if (!n || typeof n !== "object" || !("props" in n)) return [];
  const node = n as VNode<Record<string, unknown>>;
  return [node, ...Object.values(node.props).flatMap(nodes)];
}
const all = <P,>(type: unknown) =>
  nodes(render()).filter((x) => typeof x === "object" && x.type === type) as unknown as VNode<P>[];
const shown = () =>
  nodes(render())
    .filter((x) => typeof x === "string")
    .join(" ");
type Field = { disabled: boolean; value: string; onInput(e: unknown): void };
const field = () => all<Field>("input")[0].props;
const typeText = (value: string) => field().onInput({ currentTarget: { value } });
const button = (text: string) =>
  all<{ children: string; onClick(): void; disabled: boolean }>(Button).find(
    (b) => b.props.children === text,
  )?.props;
const ERROR = "Enter a whole number from 1 to 99.";

beforeEach(() => {
  H.slots = [];
  SETTINGS.setCardsPerColumn.mockReset();
  LIVE.reads = 0;
  setLive(null, "starting");
});

test("F1 case 1: a value changed elsewhere reaches the card, and the old value can be saved again", async () => {
  setLive({ cardsPerColumn: 7 }, "ready");
  render();
  expect(field().value).toBe("7");
  setLive({ cardsPerColumn: 9 }, "ready");
  render();
  expect(field().value).toBe("9");
  typeText("7");
  expect(button("Save")?.disabled).toBe(false);

  SETTINGS.setCardsPerColumn.mockResolvedValue(ok({ cardsPerColumn: 7 }));
  LIVE.reads = 2;
  button("Save")?.onClick();
  await flush();
  expect(SETTINGS.setCardsPerColumn).toHaveBeenCalledWith(7, expect.any(String));
  expect(shown()).toContain("Cards per column: Saved");
  setLive({ cardsPerColumn: 9 }, "ready", 2);
  render();
  expect(field().value).toBe("7");
  setLive({ cardsPerColumn: 8 }, "ready", 3);
  render();
  expect(field().value).toBe("8");
});

test("F1 case 2: a failed board read shows the error, and the board's return brings the value and clears it", () => {
  setLive(null, "no-data");
  render();
  expect(shown()).toContain("Can't load cards per column.");
  setLive({ cardsPerColumn: 7 }, "ready");
  render();
  expect(field().disabled).toBe(false);
  expect(field().value).toBe("7");
  expect(shown()).not.toContain("Can't load cards per column.");
});

test("before the board loads the field is disabled and shows no range error", () => {
  render();
  expect(field().disabled).toBe(true);
  expect(shown()).not.toContain(ERROR);
  expect(button("Save")).toBeUndefined();
});

test("a daemon refusal shows the range error on the field; a rule shows its text", async () => {
  setLive({ cardsPerColumn: 7 }, "ready");
  SETTINGS.setCardsPerColumn.mockResolvedValueOnce(
    apiFail("bad-request", { "bad-request": { field: "cardsPerColumn" } }),
  );
  render();
  typeText("9");
  button("Save")?.onClick();
  await flush();
  expect(shown()).toContain(ERROR);
  expect(button("Save")?.disabled).toBe(true);

  SETTINGS.setCardsPerColumn.mockResolvedValueOnce(
    apiFail("rule", { rule: { "human-only": { action: "set-cards-per-column" } } }),
  );
  typeText("8");
  button("Save")?.onClick();
  await flush();
  const segs = nodes(render()).flatMap((x) =>
    typeof x === "object" && Array.isArray(x.props.segs) ? x.props.segs : [],
  );
  expect(segs.join("")).toBe("Only you may change cards per column. Cards per column is still 7.");
  expect(field().value).toBe("8");
  expect(button("Try again")?.disabled).toBe(false);
});
