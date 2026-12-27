import { renderToString } from "preact-render-to-string";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import type { AgentEntryView, AgentMatrixView } from "../api";
import {
  CODEX_WHY,
  chosen,
  commandOf,
  follow,
  NONE_CAN,
  options,
  PLUGIN_URL,
  typeOn,
} from "./foreman";

const H = vi.hoisted(() => ({ m: null as unknown, failed: false }));
vi.mock("../ui/media", () => ({ useMobile: () => false, isMac: () => false }));

const { ForemanView } = await import("./ForemanCard");

const agent = (name: string, label: string, isDefault = false): AgentEntryView => ({
  name,
  label,
  isDefault,
  expert: name === "claude",
  own: null,
  models: [],
});
const ALL = [
  agent("claude", "Claude", true),
  agent("opencode", "OpenCode"),
  agent("agy", "Antigravity"),
  agent("codex", "Codex"),
];
const matrix = (agents: AgentEntryView[], source: AgentMatrixView["source"] = "orca") =>
  ({ source, readAt: 1, reason: null, agents }) as AgentMatrixView;

const render = (host: string | null = "build-mac") =>
  renderToString(
    <ForemanView
      cardRef={{ current: null }}
      host={host}
      m={H.m as AgentMatrixView | null}
      failed={H.failed}
      retry={() => {}}
    />,
  );

beforeEach(() => {
  H.m = null;
  H.failed = false;
});
afterEach(() => vi.unstubAllGlobals());

describe("commands", () => {
  test("each agent gets its own command, Codex none", () => {
    expect(commandOf("claude")?.cmd).toBe("claude --agent pernix:pernix-foreman");
    expect(commandOf("opencode")).toEqual({
      cmd: "opencode",
      note: "Then type /agents and pick pernix-foreman.",
    });
    expect(commandOf("agy")?.cmd).toBe("agy --agent pernix-foreman");
    expect(commandOf("codex")).toBeUndefined();
    expect(commandOf(null)).toBeUndefined();
  });

  test("options keep Orca's order, leave out unknown agents and put Codex last and disabled", () => {
    const list = [
      agent("codex", "Codex"),
      agent("zed", "Zed"),
      agent("agy", "Antigravity"),
      agent("claude", "Claude"),
    ];
    expect(options(list)).toEqual([
      { value: "agy", label: "Antigravity", avatar: "agy" },
      { value: "claude", label: "Claude", avatar: "claude" },
      { value: "codex", label: "Codex", avatar: "codex", disabled: true, helper: CODEX_WHY },
    ]);
  });

  test("the default agent wins when it can be a foreman, else the first that can", () => {
    expect(chosen(ALL, null)).toBe("claude");
    expect(chosen([agent("codex", "Codex", true), agent("agy", "Antigravity")], null)).toBe("agy");
    expect(chosen([agent("codex", "Codex", true)], null)).toBeNull();
  });

  test("a kept choice stays while Orca offers it and falls back when it is gone", () => {
    expect(chosen(ALL, "opencode")).toBe("opencode");
    expect(chosen(ALL, "codex")).toBe("claude");
    expect(chosen([agent("agy", "Antigravity")], "claude")).toBe("agy");
  });
});

describe("card states", () => {
  test("loading shows busy placeholders and no picker", () => {
    const html = render();
    expect(html).toContain('aria-busy="true"');
    expect(html).not.toContain("<select");
    expect(html).not.toContain('aria-label="Copy');
  });

  test("a failed read shows the error with Retry", () => {
    H.failed = true;
    const html = render();
    expect(html).toContain("Can't load the agent list");
    expect(html).toContain(">Retry<");
  });

  test("Orca not answering and no list says so", () => {
    H.m = matrix([], "unavailable");
    expect(render()).toContain("Orca is not answering");
    expect(render()).toContain("Open Orca to see which agents are installed.");
  });

  test("no agent that can be a foreman says so and how to fix it", () => {
    H.m = matrix([agent("codex", "Codex")]);
    const html = render();
    expect(html).toContain("No agent here can be a foreman");
    expect(html).toContain("Install Claude, OpenCode or Antigravity, then open this page again.");
  });

  test("an older list shows its list with the last-read note", () => {
    H.m = matrix(ALL, "stale");
    const html = render();
    expect(html).toContain("Showing the agent list from the last Orca read.");
    expect(html).toContain("Claude");
  });

  test("the plugin link opens the install section in a new tab", () => {
    H.m = matrix(ALL);
    const html = render();
    expect(html).toContain(`href="${PLUGIN_URL}" target="_blank" rel="noopener"`);
    expect(html).toContain("Install the Pernix plugin for it.");
    expect(PLUGIN_URL).toBe("https://github.com/Pernix-Labs/pernix-marketplace#install");
  });

  test("the rules and intro are shown", () => {
    const html = render();
    expect(html).toContain("The foreman starts your items and asks you when a decision is yours.");
    expect(html).toContain("Run the command in an Orca terminal.");
    expect(html).toContain("Be in your repo's folder or the one above it.");
    expect(html).toContain("Run one foreman only.");
  });

  test("the default agent's command is shown in the code block", () => {
    H.m = matrix(ALL);
    expect(render()).toContain("claude --agent pernix:pernix-foreman");
  });

  test("Orca's antigravity id offers Antigravity with the agy command", () => {
    H.m = matrix([agent("antigravity", "antigravity", true)]);
    const html = render();
    expect(html).not.toContain(NONE_CAN);
    expect(html).toContain(">Antigravity<");
    expect(html).toContain("agy --agent pernix-foreman");
  });
});

describe("this device or another one", () => {
  test("another device shows the computer name and no copy button", () => {
    H.m = matrix(ALL);
    const html = render("build-mac");
    expect(html).toContain(typeOn("build-mac"));
    expect(html).not.toContain('class="px-copy"');
  });

  test("without a computer name the text names the computer running Pernix", () => {
    H.m = matrix(ALL);
    expect(render(null)).toContain("Type this on the computer running Pernix, not on this device:");
  });

  test("this device copies the command exactly", () => {
    vi.stubGlobal("location", { hostname: "127.0.0.1" });
    H.m = matrix(ALL);
    const html = render();
    expect(html).not.toContain("not on this device");
    expect(html).toContain('aria-label="Copy claude --agent pernix:pernix-foreman"');
  });
});

describe("follow", () => {
  test("the first wheel or touch stops it before the page scrolls, and it never scrolls again", () => {
    for (const input of ["wheel", "touchstart"]) {
      const win = new EventTarget();
      const add = vi.spyOn(win, "addEventListener");
      // Like the browser: an observer delivers nothing once disconnected.
      let resize = () => {};
      let on = false;
      class RO {
        constructor(cb: () => void) {
          resize = () => on && cb();
        }
        observe() {
          on = true;
        }
        disconnect() {
          on = false;
        }
      }
      vi.stubGlobal("ResizeObserver", RO);
      vi.stubGlobal("addEventListener", win.addEventListener.bind(win));
      vi.stubGlobal("removeEventListener", win.removeEventListener.bind(win));
      vi.stubGlobal("scrollY", 0);
      const card = {
        focus: vi.fn(),
        scrollIntoView: vi.fn(),
        getBoundingClientRect: () => ({ top: 0 }),
      };
      follow(card as unknown as HTMLElement, {} as HTMLElement);
      resize();
      expect(card.scrollIntoView).toHaveBeenCalledTimes(2);
      // Passive listeners let the browser scroll before stop runs, and a resize in between pulled the page back.
      expect(add).toHaveBeenCalledWith(input, expect.any(Function), { passive: false });
      win.dispatchEvent(new Event(input));
      resize();
      win.dispatchEvent(new Event(input));
      expect(card.scrollIntoView).toHaveBeenCalledTimes(2);
    }
  });

  test("a scroll by the person stops it, a landing part, scroll anchoring or a clamp does not", () => {
    const win = new EventTarget();
    let resize = () => {};
    let on = false;
    class RO {
      constructor(cb: () => void) {
        resize = () => on && cb();
      }
      observe() {
        on = true;
      }
      disconnect() {
        on = false;
      }
    }
    vi.stubGlobal("ResizeObserver", RO);
    vi.stubGlobal("addEventListener", win.addEventListener.bind(win));
    vi.stubGlobal("removeEventListener", win.removeEventListener.bind(win));
    let pushed = 0;
    vi.stubGlobal("scrollY", 0);
    const card = {
      focus: vi.fn(),
      scrollIntoView: vi.fn(() => vi.stubGlobal("scrollY", pushed)),
      getBoundingClientRect: () => ({ top: pushed - scrollY }),
    };
    follow(card as unknown as HTMLElement, {} as HTMLElement);
    pushed = 65;
    win.dispatchEvent(new Event("scroll"));
    resize();
    expect(card.scrollIntoView).toHaveBeenCalledTimes(2);
    // Scroll anchoring, or a shorter page the browser clamps: the position and the card move.
    pushed = 130;
    vi.stubGlobal("scrollY", 100);
    win.dispatchEvent(new Event("scroll"));
    resize();
    expect(card.scrollIntoView).toHaveBeenCalledTimes(3);
    // The person drags the scrollbar up: the follower lets go and never scrolls again.
    vi.stubGlobal("scrollY", 0);
    win.dispatchEvent(new Event("scroll"));
    pushed = 200;
    resize();
    expect(card.scrollIntoView).toHaveBeenCalledTimes(3);
  });
});
