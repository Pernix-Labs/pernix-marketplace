import { toChildArray, type VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { autoMergeHumanOnly } from "../../e2e/fake/fixtures";
import { Radio } from "../ui/Radio";
import { toastStore } from "../ui/toasts";

const H = vi.hoisted(() => ({
  slots: [] as unknown[],
  i: 0,
  mounted: false,
  get: null as unknown,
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
    useEffect: (fn: () => void) => {
      if (!H.mounted) {
        H.mounted = true;
        fn();
      }
    },
    useId: () => "id",
  };
});
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: true }),
}));
vi.mock("../client/settings", () => ({
  autoMergeDefault: async () => H.get,
  setAutoMergeDefault: async (on: boolean) => {
    H.put.push({ on });
    return H.reply;
  },
}));

const { AutoMergeDefault, OLD_DAEMON, SET_FAILED } = await import("./AutoMergeDefault");

const NOW = Date.UTC(2026, 10, 28, 12);
const ok = (body: unknown) => ({ ok: true, status: 200, value: body });
const render = () => {
  H.i = 0;
  return AutoMergeDefault({ now: NOW }) as VNode;
};
const html = () => renderToString(render());
const flush = () => new Promise((r) => setTimeout(r, 0));

function find(n: unknown, type: unknown): VNode<Record<string, never>> | null {
  if (!n || typeof n !== "object") return null;
  const node = n as VNode<{ children?: unknown }>;
  if (node.type === type) return node as VNode<Record<string, never>>;
  for (const c of toChildArray(node.props?.children as never)) {
    const hit = find(c, type);
    if (hit) return hit;
  }
  return null;
}
const choose = async (k: "on" | "off") => {
  (find(render(), Radio) as unknown as VNode<{ onChange(k: string): void }>).props.onChange(k);
  await flush();
  await flush();
};

beforeEach(async () => {
  H.slots = [];
  H.mounted = false;
  H.put = [];
  H.get = ok({ on: false, changedAt: NOW - 120_000, changedBy: "cli-human" });
  H.reply = null;
  toastStore.set(null);
  render();
  await flush();
});

describe("Auto Merge default card", () => {
  test("shows the default, what it means and who changed it", () => {
    const s = html();
    expect(s).toContain("Auto Merge default");
    expect(s).toContain("Spec items set to Use default wait for your merge grant.");
    expect(s).toContain("Changed 2 min ago from the CLI");
    expect(s).toMatch(/value="off"[^>]*checked/);
  });
  test("set On: PUT, new value and text, success toast", async () => {
    H.reply = ok({ on: true, changedAt: NOW, changedBy: "ui" });
    await choose("on");
    expect(H.put).toEqual([{ on: true }]);
    const s = html();
    expect(s).toContain("Spec items set to Use default merge without waiting for you.");
    expect(s).toContain("in the web app");
    expect(toastStore.get()).toEqual({ tone: "success", text: "Auto Merge default set to On." });
  });
  test("choosing the current value sends nothing", async () => {
    await choose("off");
    expect(H.put).toEqual([]);
  });
  test("refused: rule text, old value kept", async () => {
    H.reply = { ok: false, fail: { type: "api", status: 403, error: autoMergeHumanOnly.body } };
    await choose("on");
    const s = html();
    expect(s).toContain("Only you may change Auto Merge.");
    expect(s).toMatch(/value="off"[^>]*checked/);
  });
  test("network failure: retried once, failure toast, old value kept", async () => {
    H.reply = { ok: false, fail: { type: "network" } };
    await choose("on");
    expect(H.put).toHaveLength(2);
    expect(toastStore.get()).toEqual({ tone: "error", text: SET_FAILED });
    expect(html()).toMatch(/value="off"[^>]*checked/);
  });
  test("older daemon: 404 read says to update pernixd, no control", async () => {
    H.slots = [];
    H.mounted = false;
    H.get = { ok: false, fail: { type: "api", status: 404, error: {} } };
    render();
    await flush();
    const s = html();
    expect(s).toContain(OLD_DAEMON);
    expect(s).not.toContain('type="radio"');
  });
});
