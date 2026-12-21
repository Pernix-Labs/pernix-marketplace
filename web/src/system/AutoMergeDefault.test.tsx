import { toChildArray, type VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { autoApproveHumanOnly, autoMergeHumanOnly } from "../../e2e/fake/fixtures";
import { Switch } from "../ui/Toggle";
import type { Got } from "./poll";

const H = vi.hoisted(() => ({
  slots: [] as unknown[],
  i: 0,
  refs: [] as { current: unknown }[],
  r: 0,
  mounted: false,
  get: null as unknown,
  readFn: null as unknown as () => Promise<unknown>,
  put: [] as unknown[],
  reply: null as unknown,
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
    useRef: (init: unknown) => {
      const i = H.r++;
      if (!(i in H.refs)) H.refs[i] = { current: init };
      return H.refs[i];
    },
    useEffect: (fn: () => void) => {
      if (!H.mounted) {
        H.mounted = true;
        fn();
      }
    },
  };
});
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: true }),
}));
vi.mock("../client/settings", () => ({
  autoMergeDefault: () => H.readFn(),
  setAutoMergeDefault: async (on: boolean) => {
    H.put.push({ card: "merge", on });
    return H.reply;
  },
  autoApproveDefault: () => H.readFn(),
  setAutoApproveDefault: async (on: boolean) => {
    H.put.push({ card: "approve", on });
    return H.reply;
  },
}));

const { AutoApproveDefault, AutoMergeDefault, APPROVE_OLD_DAEMON, OLD_DAEMON } = await import(
  "./AutoMergeDefault"
);

const TICK = { at: 0 } as unknown as Got;
const ok = (body: unknown) => ({ ok: true, status: 200, value: body });
const refused = { ok: false, fail: { type: "api", status: 403, error: autoMergeHumanOnly.body } };
const net = { ok: false, fail: { type: "network" } };
// Lets the promise chains of a save or a read run to their end, without a timer.
const settle = async () => {
  for (let i = 0; i < 50; i++) await Promise.resolve();
};

const CARDS = [
  { name: "Auto Merge", card: AutoMergeDefault, key: "merge", old: OLD_DAEMON, fail: refused },
  {
    name: "Auto Approve",
    card: AutoApproveDefault,
    key: "approve",
    old: APPROVE_OLD_DAEMON,
    fail: { ok: false, fail: { type: "api", status: 403, error: autoApproveHumanOnly.body } },
  },
] as const;

beforeEach(() => {
  H.slots = [];
  H.refs = [];
  H.mounted = false;
  H.put = [];
  H.get = ok({ on: false });
  H.readFn = async () => H.get as never;
  H.reply = null;
});

describe.each(CARDS)("$name switch", ({ name, card, key, old, fail }) => {
  const render = (tick: Got | null = TICK) => {
    H.i = 0;
    H.r = 0;
    return card({ mobile: false, tick }) as VNode;
  };
  const html = () => renderToString(render());
  const choose = async (on: boolean) => {
    (find(render(), Switch) as unknown as VNode<{ onChange(v: boolean): void }>).props.onChange(on);
    await settle();
  };
  const open = async () => {
    render();
    await settle();
  };

  test("set On: one PUT, the new value and Saved", async () => {
    await open();
    H.reply = ok({ on: true });
    H.readFn = async () => ok({ on: true });
    await choose(true);
    expect(H.put).toEqual([{ card: key, on: true }]);
    expect(html()).toMatch(/aria-checked="true"/);
    expect(html()).toContain(`${name}: Saved`);
  });

  test("refusal: the rule text under the row and the old value kept", async () => {
    await open();
    H.reply = fail;
    await choose(true);
    expect(html()).toContain(`is still off.`);
    expect(html()).toMatch(/aria-checked="false"/);
  });

  test("older daemon: 404 on read shows its text and no switch", async () => {
    H.readFn = async () => ({ ok: false, fail: { type: "api", status: 404, error: {} } });
    await open();
    expect(html()).toContain(old);
    expect(html()).not.toContain('role="switch"');
  });

  test("lost reply, new value stored: Saved", async () => {
    await open();
    H.reply = net;
    H.readFn = async () => ok({ on: true });
    await choose(true);
    expect(H.put).toHaveLength(2);
    expect(html()).toContain(`${name}: Saved`);
  });

  test("lost reply, old value stored: Couldn't save. and the old value", async () => {
    await open();
    H.reply = net;
    await choose(true);
    expect(html()).toContain("Couldn't save.");
    expect(html()).toContain(`${name} is still off.`);
  });

  test("lost reply, read fails too: the change may have been saved, Try again", async () => {
    await open();
    H.reply = net;
    H.readFn = async () => net;
    await choose(true);
    expect(html()).toContain("Can't reach pernixd. The change may have been saved.");
    expect(html()).toContain("Try again");
  });

  test("a read that began before the save answers after it and changes nothing; the next tick's read does", async () => {
    await open();
    let answer: (r: unknown) => void = () => {};
    H.readFn = () => new Promise((go) => (answer = go));
    H.mounted = false;
    render(TICK);
    H.readFn = async () => ok({ on: true });
    H.reply = ok({ on: true });
    await choose(true);
    answer(ok({ on: false }));
    await settle();
    expect(html()).toMatch(/aria-checked="true"/);
    expect(html()).toContain(`${name}: Saved`);

    H.readFn = async () => ok({ on: false });
    H.mounted = false;
    render({ at: 1 } as unknown as Got);
    await settle();
    expect(html()).toMatch(/aria-checked="false"/);
  });
});

function find(n: unknown, type: unknown): VNode<Record<string, never>> | null {
  if (!n || typeof n !== "object") return null;
  const node = n as VNode<{ children?: unknown; control?: unknown; actions?: unknown }>;
  if (node.type === type) return node as VNode<Record<string, never>>;
  const parts = [node.props?.children, node.props?.control, node.props?.actions];
  for (const part of parts.flatMap((p) => toChildArray(p as never))) {
    const hit = find(part, type);
    if (hit) return hit;
  }
  return null;
}
