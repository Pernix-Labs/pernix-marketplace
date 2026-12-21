import type { VNode } from "preact";
import { renderToString } from "preact-render-to-string";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { LISTEN_REFUSALS, listenView, notTailscaleEntry } from "../../e2e/fake/fixtures";
import type { ListenView } from "../api";
import { Confirm } from "../item/ConfirmDialog";
import { Button } from "../ui/Button";
import { Checkbox } from "../ui/Checkbox";
import { Select } from "../ui/Select";
import { TextField } from "../ui/TextField";

const H = vi.hoisted(() => ({
  slots: [] as unknown[],
  i: 0,
  mounted: false,
  get: null as unknown,
  sent: [] as unknown[],
  reply: null as unknown,
  cleanups: [] as (() => void)[],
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
      const i = H.i++;
      if (!(i in H.slots)) H.slots[i] = { current: init };
      return H.slots[i];
    },
    // Every effect runs on a mount render, the first or one after H.mounted is reset.
    useEffect: (fn: () => unknown) => {
      if (!H.mounted) {
        const c = fn();
        if (typeof c === "function") H.cleanups.push(c as () => void);
      }
    },
    useId: () => "id",
  };
});
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({ writable: true }),
}));
vi.mock("../client/listen", () => ({
  listen: async () => H.get,
  addListen: async (addr: string, allowUnencrypted: boolean) => {
    H.sent.push({ addr, allowUnencrypted });
    return H.reply;
  },
  removeListen: async (addr: string) => {
    H.sent.push({ remove: addr });
    return H.reply;
  },
  pair: async () => H.reply,
}));

const { Network, ALLOW, FAILED, FROM_DESK, NEED_ADDR, NEED_TICK, OLD_DAEMON, WARNING } =
  await import("./Network");

const ok = (body: unknown) => ({ ok: true, status: 200, value: body });
const render = () => {
  H.i = 0;
  const v = Network({ mobile: false, tick: 0 }) as VNode;
  H.mounted = true;
  return v;
};
const unmount = () => {
  for (const c of H.cleanups.splice(0)) c();
};
const html = () => renderToString(render());
const flush = () => new Promise((r) => setTimeout(r, 0));

type Props = {
  children?: unknown;
  disabled?: boolean;
  checked?: boolean;
  "aria-label"?: string;
  onChange(v: unknown): void;
  onInput(e: unknown): void;
  onClick(): Promise<void> | void;
  onConfirm(): void;
  error?: unknown;
};
// Walks every prop that holds elements: rows keep their parts in `control`, `help` and `children`.
function all(n: unknown, type: unknown, out: VNode<Props>[] = []): VNode<Props>[] {
  if (Array.isArray(n)) {
    for (const c of n) all(c, type, out);
    return out;
  }
  if (!n || typeof n !== "object" || !("props" in n)) return out;
  const node = n as VNode<Props>;
  if (node.type === type) out.push(node);
  for (const v of Object.values(node.props ?? {})) all(v, type, out);
  return out;
}
const one = (type: unknown) => all(render(), type)[0];
const button = (text: string) =>
  all(render(), Button).find((b) => b.props.children === text || b.props["aria-label"] === text);
const openAdd = () => button("Add an address")?.props.onClick();
const select = async (v: string) => {
  one(Select).props.onChange(v);
  await flush();
};
const type = async (v: string) => {
  one(TextField).props.onInput({ currentTarget: { value: v } });
  await flush();
};
const reason = () => {
  const add = button("Add");
  return { disabled: add?.props.disabled, s: html() };
};

const mount = async (v: ListenView) => {
  H.slots = [];
  H.mounted = false;
  H.sent = [];
  H.reply = null;
  H.cleanups = [];
  H.get = ok(v);
  render();
  await flush();
};

const serving = {
  addr: "100.101.102.103",
  url: "http://100.101.102.103:4417",
  iface: "utun4",
  tailscale: true,
  allowUnencrypted: false,
  state: "serving" as const,
};

beforeEach(() => mount(listenView()));

describe("Network access card", () => {
  test("loopback row is always on, add needs an address", () => {
    openAdd();
    const { disabled, s } = reason();
    expect(s).toContain("127.0.0.1:4417");
    expect(s).toContain("Always on");
    expect(disabled).toBe(true);
    expect(s).toContain(NEED_ADDR);
  });
  test("Tailscale candidate: no warning, Add enabled", async () => {
    openAdd();
    await select("100.101.102.103");
    const { disabled, s } = reason();
    expect(disabled).toBe(false);
    expect(s).not.toContain(WARNING);
    expect(s).not.toContain(ALLOW);
  });
  test("LAN address: warning, Add disabled until ticked, sends the permission", async () => {
    openAdd();
    await select("192.168.1.20");
    let r = reason();
    expect(r.s).toContain(WARNING);
    expect(r.disabled).toBe(true);
    expect(r.s).toContain(NEED_TICK);
    one(Checkbox).props.onChange(true);
    r = reason();
    expect(r.disabled).toBe(false);
    expect(r.s).not.toContain(NEED_TICK);
    H.reply = ok(listenView());
    await button("Add")?.props.onClick();
    expect(H.sent).toEqual([{ addr: "192.168.1.20", allowUnencrypted: true }]);
  });
  test("CGNAT candidate and a typed range address that is not a candidate warn (RL15)", async () => {
    openAdd();
    await select("100.100.1.2");
    let r = reason();
    expect(r.s).toContain(WARNING);
    expect(r.disabled).toBe(true);
    one(Checkbox).props.onChange(true);
    expect(reason().disabled).toBe(false);
    await select("custom");
    await type("100.101.102.104");
    r = reason();
    expect(r.s).toContain(WARNING);
    expect(r.disabled).toBe(true);
    await type("100.101.102.103");
    expect(html()).not.toContain(WARNING);
  });
  test("changing the address resets the checkbox", async () => {
    openAdd();
    await select("custom");
    await type("192.168.1.30");
    one(Checkbox).props.onChange(true);
    expect(one(Checkbox).props.checked).toBe(true);
    await type("192.168.1.31");
    expect(one(Checkbox).props.checked).toBe(false);
    expect(reason().disabled).toBe(true);
    await select("192.168.1.20");
    expect(one(Checkbox).props.checked).toBe(false);
  });
  test("unparseable custom text warns too; refusal shows inline as an alert", async () => {
    openAdd();
    await select("custom");
    await type("my-laptop");
    expect(html()).toContain(WARNING);
    one(Checkbox).props.onChange(true);
    const [status, message] = LISTEN_REFUSALS["invalid-address"];
    H.reply = {
      ok: false,
      fail: {
        type: "api",
        status,
        error: { kind: "rule", detail: { rule: { listen: { code: "invalid-address" } } }, message },
      },
    };
    await button("Add")?.props.onClick();
    expect(html()).toMatch(new RegExp(`role="alert">${message}`));
  });
  test("rows: state text, unencrypted note, pair only when serving, remove", async () => {
    const v = listenView();
    await mount({
      ...v,
      addrs: [
        {
          addr: "100.101.102.103",
          url: "http://100.101.102.103:4417",
          iface: "utun4",
          tailscale: true,
          allowUnencrypted: false,
          state: "serving",
        },
        {
          addr: "192.168.1.40",
          url: "http://192.168.1.40:4417",
          iface: null,
          tailscale: false,
          allowUnencrypted: true,
          state: "absent",
        },
      ],
    });
    const s = html();
    expect(s).toContain("utun4");
    expect(s).toContain("100.101.102.103:4417");
    expect(s).toContain("No network on this computer has this address now");
    expect(s.match(/Not encrypted/g)).toHaveLength(1);
    expect(all(render(), Button).filter((b) => b.props.children === "Pair a device")).toHaveLength(
      1,
    );
    await button("Remove 192.168.1.40")?.props.onClick();
    await flush();
    H.reply = ok(v);
    one(Confirm).props.onConfirm();
    await flush();
    expect(H.sent).toEqual([{ remove: "192.168.1.40" }]);
  });
  test("not-tailscale row: state text, no unencrypted note, no pair (RL15)", async () => {
    await mount({ ...listenView(), addrs: [notTailscaleEntry] });
    const s = html();
    expect(s).toContain(
      "Not on Tailscale now. To use it on this network, remove it and add it again with unencrypted connections allowed.",
    );
    expect(s).not.toContain("Not encrypted");
    expect(all(render(), Button).filter((b) => b.props.children === "Pair a device")).toHaveLength(
      0,
    );
  });
  test("a failed read then a good one clears the alert", async () => {
    H.slots = [];
    H.mounted = false;
    H.get = { ok: false, status: 0, fail: { type: "http" } };
    render();
    await flush();
    expect(html()).toContain(OLD_DAEMON);
    H.mounted = false;
    H.get = ok(listenView());
    render();
    await flush();
    expect(html()).not.toContain(OLD_DAEMON);
    expect(html()).not.toContain('role="alert"');
  });
  test("pair link turns into Link expired at expiresAt, New link stays", async () => {
    await mount({ ...listenView(), addrs: [serving] });
    vi.useFakeTimers();
    try {
      const url = "http://100.101.102.103:4417/open#t";
      H.reply = ok({ url, expiresAt: Date.now() + 60_000, qr: ["#"] });
      button("Pair a device")?.props.onClick();
      await vi.advanceTimersByTimeAsync(59_999);
      expect(html()).toContain(url);
      expect(html()).not.toContain("Link expired");
      await vi.advanceTimersByTimeAsync(1);
      const s = html();
      expect(s).toContain("Link expired");
      expect(s).not.toContain(url);
      expect(button("Copy link")).toBeUndefined();
      expect(button("New link")).toBeDefined();
    } finally {
      vi.useRealTimers();
    }
  });
  test("the expiry timer is cleared on unmount and when a new link is minted", async () => {
    await mount({ ...listenView(), addrs: [serving] });
    vi.useFakeTimers();
    try {
      H.reply = ok({ url: "http://x/open#t", expiresAt: Date.now() + 60_000, qr: [] });
      button("Pair a device")?.props.onClick();
      await vi.advanceTimersByTimeAsync(0);
      expect(vi.getTimerCount()).toBe(1);
      button("New link")?.props.onClick();
      await vi.advanceTimersByTimeAsync(0);
      expect(vi.getTimerCount()).toBe(1);
      unmount();
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });
  test("a stale pair reply does not replace the newer link or its expiry (#140 review F1)", async () => {
    await mount({ ...listenView(), addrs: [serving] });
    vi.useFakeTimers();
    try {
      const answers: ((v: unknown) => void)[] = [];
      const next = () => {
        H.reply = new Promise((r) => answers.push(r));
      };
      next();
      button("Pair a device")?.props.onClick();
      next();
      button("New link")?.props.onClick();
      answers[1](ok({ url: "http://x/open#new", expiresAt: Date.now() + 60_000, qr: [] }));
      await vi.advanceTimersByTimeAsync(0);
      answers[0](ok({ url: "http://x/open#old", expiresAt: Date.now() + 5_000, qr: [] }));
      await vi.advanceTimersByTimeAsync(0);
      expect(html()).toContain("open#new");
      expect(html()).not.toContain("open#old");
      await vi.advanceTimersByTimeAsync(5_000);
      expect(html()).not.toContain("Link expired");
      expect(vi.getTimerCount()).toBe(1);
    } finally {
      vi.useRealTimers();
    }
  });
  test("a pair reply after its row left serving does not reopen the panel", async () => {
    await mount({ ...listenView(), addrs: [serving] });
    let answer = (_: unknown) => {};
    H.reply = new Promise((r) => {
      answer = r;
    });
    button("Pair a device")?.props.onClick();
    H.mounted = false;
    H.get = ok({ ...listenView(), addrs: [{ ...serving, state: "absent" }] });
    render();
    await flush();
    answer(ok({ url: "http://x/open#t", expiresAt: Date.now() + 60_000, qr: [] }));
    await flush();
    expect(button("New link")).toBeUndefined();
  });
  test("pair panel closes when its row leaves serving", async () => {
    await mount({ ...listenView(), addrs: [serving] });
    H.reply = ok({
      url: "http://100.101.102.103:4417/open#t",
      expiresAt: Date.now() + 60_000,
      qr: [],
    });
    button("Pair a device")?.props.onClick();
    await flush();
    expect(button("New link")).toBeDefined();
    const reread = async (state: "serving" | "absent") => {
      H.mounted = false;
      H.get = ok({ ...listenView(), addrs: [{ ...serving, state }] });
      render();
      await flush();
    };
    await reread("absent");
    expect(button("New link")).toBeUndefined();
    await reread("serving");
    expect(button("New link")).toBeUndefined();
  });
  test("a refused Remove shows in the confirmation and keeps the row", async () => {
    await mount({ ...listenView(), addrs: [serving] });
    await button(`Remove ${serving.addr}`)?.props.onClick();
    await flush();
    H.reply = { ok: false, fail: { type: "http" } };
    one(Confirm).props.onConfirm();
    await flush();
    expect(one(Confirm).props.error).toEqual([FAILED]);
    expect(button(`Remove ${serving.addr}`)).toBeDefined();
  });
  test("desk false: read-only, no add, remove or pair", async () => {
    await mount({
      ...listenView(),
      desk: false,
      addrs: [
        {
          addr: "100.101.102.103",
          url: "http://100.101.102.103:4417",
          iface: "utun4",
          tailscale: true,
          allowUnencrypted: false,
          state: "serving",
        },
      ],
    });
    expect(html()).toContain(FROM_DESK);
    expect(all(render(), Button)).toHaveLength(0);
    expect(all(render(), Select)).toHaveLength(0);
  });
});
