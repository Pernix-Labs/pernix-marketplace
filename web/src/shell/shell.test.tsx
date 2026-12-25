import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { options } from "preact";
import { renderToString } from "preact-render-to-string";
import { afterEach, describe, expect, test, vi } from "vitest";
import type { Board } from "../api";
import { type LiveState, live } from "../live";
import { match } from "../router";
import { PREFETCH } from "../routes";
import { hhmm } from "../time";
import { arm, Discard } from "../ui/guard";
import { NavItem } from "../ui/NavItem";
import { toast, toastStore } from "../ui/toasts";
import { read, shortcuts, useShortcuts } from "./keys";
import { ShellView } from "./Shell";

// Collects effects while on, so one hook's listener can run without a DOM renderer.
const E = vi.hoisted(() => ({ on: false, run: [] as (() => unknown)[] }));
vi.mock("preact/hooks", async (orig) => {
  const real = await orig<typeof import("preact/hooks")>();
  return {
    ...real,
    useEffect: (fn: () => unknown, deps?: unknown[]) =>
      E.on ? E.run.push(fn) : real.useEffect(fn as () => undefined, deps),
  };
});
vi.mock("../form/lazy", async (orig) => ({
  ...(await orig<typeof import("../form/lazy")>()),
  prefetchForm: vi.fn(),
}));
const { prefetchForm } = await import("../form/lazy");
// AvatarMenu reads the route itself; without a window the router's URL is fixed at /board.
const R = vi.hoisted(() => ({ path: null as string | null }));
vi.mock("../router", async (orig) => {
  const real = await orig<typeof import("../router")>();
  return {
    ...real,
    useRoute: () => (R.path ? { ...real.match(R.path), url: R.path } : real.useRoute()),
  };
});

const board = { entries: [] } as unknown as Board;
const base: LiveState = {
  conn: "ready",
  writable: true,
  lastDataAt: null,
  board,
  needsYou: 7,
  login: "avery",
  system: null,
  boardSeq: 1,
  sessionDialog: false,
  retryAt: null,
};

function render(p: Partial<LiveState>, path = "/board", mobile = false) {
  live.state.set({ ...base, ...p });
  if (mobile)
    vi.stubGlobal("matchMedia", () => ({
      matches: true,
      addEventListener() {},
      removeEventListener() {},
    }));
  return renderToString(
    <ShellView m={match(path)}>
      <p>PAGE</p>
    </ShellView>,
  );
}
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ");
const INTERNAL =
  /\b(starting|ready|no-data|session-ended|waiting-human|needs-you|item-new|item-tab|item-edit|not-found|annotate|root)\b/;

afterEach(() => {
  vi.unstubAllGlobals();
  R.path = null;
});

const CASES: [string, Partial<LiveState>, string][] = [
  ["starting", { conn: "starting", board: null, needsYou: 0 }, "/board"],
  ["ready", {}, "/board"],
  ["reconnecting", { conn: "reconnecting" }, "/board"],
  ["offline", { conn: "offline", lastDataAt: new Date(2026, 0, 1, 14, 2).getTime() }, "/board"],
  ["no-data", { conn: "no-data", board: null, needsYou: 0, retryAt: Date.now() + 5000 }, "/board"],
  ["session-ended", { conn: "session-ended", sessionDialog: true }, "/board"],
  ["session-ended, no data", { conn: "session-ended", board: null, needsYou: 0 }, "/board"],
  ["open", { conn: "starting", board: null }, "/open"],
  ["item", {}, "/items/it_0123456789"],
  ["item-new", {}, "/items/new"],
  ["not-found", {}, "/nope"],
];

describe.each([false, true])("mobile=%s", (mobile) => {
  test.each(CASES)("%s: no internal names, landmarks present", (_, p, path) => {
    const html = render(p, path, mobile);
    expect(text(html)).not.toMatch(INTERNAL);
    expect(html).toContain('<main id="main" tabindex="-1"');
    expect(html).toContain("<header");
    expect(html.indexOf("Skip to content")).toBeLessThan(html.indexOf("<header"));
  });
});

describe("desktop", () => {
  test("ready: destinations, badge folded into link name, New item enabled, avatar", () => {
    const html = render({});
    expect(html).toContain('aria-label="Main"');
    for (const w of ["Pernix", "Mission Control", "Board", "Needs you", "Projects", "System"])
      expect(html).toContain(w);
    expect(html).toContain('aria-label="Needs you, 7 waiting"');
    expect(html).toContain('aria-current="page"');
    expect(html).toMatch(
      /<button type="button" class="px-btn px-btn--secondary px-btn--md"[^>]*>New item/,
    );
    expect(html).toContain(">pernixd<");
    expect(html).toContain('aria-label="A"');
    expect(html).toContain("PAGE");
  });

  test("avatar is never current; the Settings nav item is on /settings (R5.2, R6.3)", () => {
    const btn = /<button[^>]*aria-label="Account menu"[^>]*>/;
    R.path = "/settings";
    const html = render({}, "/settings");
    expect(html.match(btn)?.[0]).not.toContain("aria-current");
    expect(html.match(/aria-current="page"/g)).toHaveLength(1);
    expect(html).toMatch(/href="\/settings"[^>]*aria-current="page"/);
  });

  test("mobile root header has the account menu; the tab bar marks Settings on /settings (R6.3)", () => {
    R.path = "/settings";
    const html = render({}, "/settings", true);
    expect(html).toMatch(/<button[^>]*aria-label="Account menu"[^>]*>/);
    expect(html).not.toMatch(/<button[^>]*aria-label="Account menu"[^>]*aria-current/);
    expect(html).toMatch(/href="\/settings"[^>]*aria-current="page"/);
  });

  test("badge hidden at 0, avatar falls back to Y", () => {
    const html = render({ needsYou: 0, login: null });
    expect(html).not.toContain("waiting");
    expect(html).toContain('aria-label="Y"');
  });

  test("starting: logo only, busy empty main on routes without loading", () => {
    const html = render({ conn: "starting", board: null }, "/needs-you");
    expect(html).toContain("Mission Control");
    expect(html).not.toContain('aria-label="Main"');
    expect(html).toContain('aria-busy="true"');
    expect(html).not.toContain("PAGE");
  });

  test.each(["/board", "/items/it_0123456789", "/items/it_0123456789/history"])(
    "starting: %s renders its page under the bare top bar",
    (path) => {
      const html = render({ conn: "starting", board: null }, path);
      expect(html).toContain("Mission Control");
      expect(html).not.toContain('aria-label="Main"');
      expect(html).not.toContain("aria-busy");
      expect(html).toContain("PAGE");
    },
  );

  test("toast: latest shown beside shell toasts, dismissed after its time", () => {
    vi.useFakeTimers();
    try {
      toast("error", "first");
      toast("error", "Couldn't move it_0123456789. Nothing changed.", 1000);
      const html = render({ conn: "reconnecting" });
      expect(html).toContain("Connection dropped. Reconnecting to pernixd…");
      expect(html).toContain("px-toast--error");
      expect(html).toContain("Couldn't move it_0123456789. Nothing changed.");
      expect(html).not.toContain("first");
      vi.advanceTimersByTime(999);
      expect(toastStore.get()).not.toBeNull();
      vi.advanceTimersByTime(1);
      expect(toastStore.get()).toBeNull();
      expect(render({})).not.toContain("px-toast--error");
      toast("info", "x");
      vi.advanceTimersByTime(5999);
      expect(toastStore.get()).not.toBeNull();
      vi.advanceTimersByTime(1);
      expect(toastStore.get()).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  test("reconnecting: connection word, toast, New item disabled", () => {
    const html = render({ conn: "reconnecting" });
    expect(html).toContain("Reconnecting…");
    expect(html).toContain("Connection dropped. Reconnecting to pernixd…");
    expect(html).toMatch(/disabled[^>]*>New item/);
    expect(html).toContain("PAGE");
  });

  test("offline: banner with data time and Retry", () => {
    const at = new Date(2026, 0, 1, 14, 2).getTime();
    const html = render({ conn: "offline", lastDataAt: at });
    expect(hhmm(at)).toBe("14:02");
    expect(html).toContain("pernixd offline");
    expect(html).toContain('role="alert"');
    expect(html).toContain("Can't reach pernixd");
    expect(html).toContain("Showing data from 14:02. Changes are off until it reconnects.");
    expect(html).toContain(">Retry<");
    expect(html).toMatch(/disabled[^>]*>New item/);
  });

  test("no-data: error page with countdown, destinations, no page", () => {
    const html = render({ conn: "no-data", board: null, needsYou: 0, retryAt: Date.now() + 5000 });
    expect(html).toContain('aria-label="Main"');
    expect(html).toContain("The Pernix daemon is not answering on this machine.");
    expect(html).toContain("pernix daemon status");
    expect(html).toContain("Retry now");
    expect(html).toContain("Retrying in 5 s");
    expect(html).not.toContain("PAGE");
  });

  test("session ended with data: dialog over stale page", () => {
    const html = render({ conn: "session-ended", sessionDialog: true });
    expect(html).toContain('role="dialog"');
    expect(html).toContain("Your session ended");
    expect(html).toContain(
      "This browser session has ended. Your items are safe. Run <code>pernix open</code> in a terminal to continue.",
    );
    expect(html).toContain("$ pernix open");
    expect(html).toContain("Copy pernix open");
    expect(html).toContain('aria-label="Close"');
    expect(html).toContain("PAGE");
  });

  test("session ended, dialog dismissed: no dialog", () => {
    expect(render({ conn: "session-ended", sessionDialog: false })).not.toContain('role="dialog"');
  });

  test("session ended without data: card under logo-only top bar", () => {
    const html = render({ conn: "session-ended", board: null });
    expect(html).not.toContain('role="dialog"');
    expect(html).not.toContain('aria-label="Main"');
    expect(html).toContain("Your session ended");
    expect(html).toContain("Copy pernix open");
    expect(html).not.toContain('aria-label="Close"');
    expect(html).not.toContain("PAGE");
  });
});

describe("mobile", () => {
  test("ready root: header with New icon button, tab bar with badge", () => {
    const html = render({}, "/needs-you", true);
    expect(html).not.toContain("Mission Control");
    expect(html).toContain('aria-label="New item"');
    expect(html).toContain('class="px-tabbar" aria-label="Main"');
    expect(html).toContain('aria-label="Needs you, 7 waiting"');
    expect(html).toContain("Account menu"); // R6.3: Settings is reachable on mobile
  });

  test("reconnecting: short toast", () => {
    const html = render({ conn: "reconnecting" }, "/board", true);
    expect(html).toContain("Reconnecting to pernixd…");
    expect(html).not.toContain("Connection dropped");
    expect(html).toMatch(/aria-label="New item"[^>]*disabled/);
  });

  test("offline: banner without Retry button", () => {
    const html = render({ conn: "offline", lastDataAt: Date.now() }, "/board", true);
    expect(html).toContain("Can't reach pernixd");
    expect(html).not.toContain(">Retry<");
  });

  test("item: detail header with back and id, no tab bar", () => {
    const html = render({}, "/items/it_0123456789", true);
    expect(html).toContain('aria-label="Back"');
    expect(html).toContain("it_0123456789");
    expect(html).toContain('id="px-header-slot"');
    expect(html).not.toContain("px-tabbar");
  });

  test("create: form header with title", () => {
    const html = render({}, "/items/new", true);
    expect(html).toContain('aria-label="Back"');
    expect(html).toContain("New item");
    expect(html).not.toContain("px-tabbar");
  });

  test("session ended with data: bottom sheet", () => {
    const html = render({ conn: "session-ended", sessionDialog: true }, "/board", true);
    expect(html).toContain("px-sheet");
    expect(html).toContain("Your session ended");
    expect(html).toMatch(/class="px-btn px-btn--primary px-btn--touch px-ended__copy"/);
  });

  test("session ended sheet: Copy keeps intrinsic width, generic sheet buttons stay full width", () => {
    const css = (f: string) => readFileSync(fileURLToPath(new URL(f, import.meta.url)), "utf8");
    expect(css("./shell.css")).toMatch(
      /\.px-sheet__foot \.px-btn\.px-ended__copy \{\s*width: auto;\s*align-self: flex-start;\s*\}/,
    );
    expect(css("../ui/ui.css")).toMatch(/\.px-sheet__foot \.px-btn \{\s*width: 100%;\s*\}/);
  });

  test("no-data: root header, tab bar, error page", () => {
    const html = render({ conn: "no-data", board: null, needsYou: 0 }, "/items/new", true);
    expect(html).toContain("px-tabbar");
    expect(html).toContain("Retry now");
  });
});

describe("New item prefetch (DS1)", () => {
  test.each([false, true])(
    "mobile=%s: pointerenter and focus prefetch the form; render does not",
    (mobile) => {
      const seen: Record<string, unknown>[] = [];
      const prev = options.vnode;
      options.vnode = (n) => {
        if (typeof n.type === "function") seen.push(n.props);
        prev?.(n);
      };
      try {
        render({}, "/board", mobile);
      } finally {
        options.vnode = prev;
      }
      const btn = seen.find((p) => p.children === "New item" || p.label === "New item");
      expect(btn?.onPointerEnter).toBe(prefetchForm);
      expect(btn?.onFocus).toBe(prefetchForm);
      expect(prefetchForm).not.toHaveBeenCalled();
    },
  );
});

describe("Nav prefetch on intent (R1.4)", () => {
  test.each([false, true])("mobile=%s: each destination link prefetches its page", (mobile) => {
    const seen: Record<string, unknown>[] = [];
    const prev = options.vnode;
    options.vnode = (n) => {
      if (typeof n.type === "function") seen.push(n.props);
      prev?.(n);
    };
    try {
      render({}, "/board", mobile);
    } finally {
      options.vnode = prev;
    }
    for (const nav of ["board", "needs-you", "projects", "system"] as const) {
      const link = seen.find((p) => p.href === `/${nav}`);
      if (mobile) {
        expect(link?.onPointerEnter).toBe(PREFETCH[nav]);
        expect(link?.onFocus).toBe(PREFETCH[nav]);
      } else expect(link?.onIntent).toBe(PREFETCH[nav]);
    }
  });

  test("NavItem wires onIntent to pointerenter and focus", () => {
    const seen: Record<string, unknown>[] = [];
    const prev = options.vnode;
    options.vnode = (n) => {
      if (n.type === "a") seen.push(n.props);
      prev?.(n);
    };
    const go = vi.fn();
    try {
      renderToString(<NavItem href="/system" icon="pulse" label="System" onIntent={go} />);
    } finally {
      options.vnode = prev;
    }
    expect(seen[0].onPointerEnter).toBe(go);
    expect(seen[0].onFocus).toBe(go);
  });
});

describe("active nav (R5.2-R5.4)", () => {
  const current = (html: string) => html.match(/aria-current="page"/g)?.length ?? 0;
  test.each([false, true])(
    "mobile=%s: exactly one destination is current on each root",
    (mobile) => {
      for (const [path, label] of [
        ["/board", "Board"],
        ["/needs-you", "Needs you"],
        ["/projects/orca-1", "Projects"],
        ["/system", "System"],
      ]) {
        const html = render({ needsYou: 0 }, path, mobile);
        expect(current(html)).toBe(1);
        expect(html).toMatch(new RegExp(`aria-current="page"[^>]*>(<[^>]+>)*${label}<`));
      }
    },
  );

  test("a deep-loaded item or form route has no current destination", () => {
    for (const path of ["/items/it_0123456789", "/items/new"])
      expect(current(render({}, path))).toBe(0);
  });

  test("mobile item Back opens the item's project board, else /board", () => {
    const backTo = (p: Partial<LiveState>) => {
      const seen: { to?: string }[] = [];
      const prev = options.vnode;
      options.vnode = (n) => {
        if (typeof n.type === "function") seen.push(n.props as { to?: string });
        prev?.(n);
      };
      try {
        render(p, "/items/it_0123456789", true);
      } finally {
        options.vnode = prev;
      }
      return seen.find((x) => x.to !== undefined)?.to;
    };
    const entries = [{ id: "it_0123456789", project: "sandbox" }];
    const system = { projects: [{ key: "orca 1", name: "sandbox" }] };
    expect(
      backTo({ board: { entries } as unknown as Board, system: system as LiveState["system"] }),
    ).toBe("/board?project=orca%201");
    expect(backTo({})).toBe("/board");
  });
});

describe("keyboard shortcuts", () => {
  test.each([false, true])(
    "mobile=%s: aria-keyshortcuts on the 5 nav entries and New item (R3.5)",
    (mobile) => {
      vi.stubGlobal("navigator", { platform: "MacIntel" });
      shortcuts.set(read());
      const html = render({}, "/board", mobile);
      expect(html.match(/aria-keyshortcuts="[^"]+"/g)).toEqual([
        ...(mobile ? ['aria-keyshortcuts="Meta+Shift+Enter"'] : []),
        ...[1, 2, 3, 4, 5].map((n) => `aria-keyshortcuts="Meta+Alt+${n}"`),
        ...(mobile ? [] : ['aria-keyshortcuts="Meta+Shift+Enter"']),
      ]);
    },
  );

  test("a nav shortcut with an armed leave guard opens Discard changes? and keeps the route (R2.7)", () => {
    const doc = Object.assign(new EventTarget(), {
      documentElement: { dataset: {} },
      querySelector: () => null,
    });
    const history = { state: null, pushState: vi.fn(), replaceState: vi.fn() };
    vi.stubGlobal("navigator", { platform: "MacIntel" });
    vi.stubGlobal("document", doc);
    vi.stubGlobal("location", new URL("http://localhost/board"));
    vi.stubGlobal("history", history);
    vi.stubGlobal("addEventListener", () => {});
    vi.stubGlobal("removeEventListener", () => {});
    vi.spyOn(PREFETCH, "needs-you").mockImplementation(() => {});
    shortcuts.set(read());
    function Keys() {
      useShortcuts(true, true);
      return null;
    }
    E.on = true;
    renderToString(<Keys />);
    E.on = false;
    const off = E.run.splice(0).map((f) => f() as () => void);
    let dialog = "";
    const disarm = arm(() => {
      dialog = renderToString(<Discard onKeep={() => {}} onDiscard={() => {}} />);
    });
    try {
      const e = Object.assign(new Event("keydown", { cancelable: true }), {
        key: "2",
        code: "Digit2",
        metaKey: true,
        altKey: true,
        getModifierState: () => false,
      });
      doc.dispatchEvent(e);
      expect(e.defaultPrevented).toBe(true);
      expect(dialog).toContain("Discard changes?");
      expect(history.pushState).not.toHaveBeenCalled();
      expect(history.replaceState).not.toHaveBeenCalled();
    } finally {
      disarm();
      for (const f of off) f();
    }
  });
});
