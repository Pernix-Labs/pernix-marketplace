import { toChildArray, type VNode } from "preact";
import { beforeEach, expect, test, vi } from "vitest";
import { AgentDialog } from "../assign/RoleRows";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Select } from "../ui/Select";
import { toastStore } from "../ui/toasts";
import { Group, Line } from "./Row";

const H = vi.hoisted(() => ({
  slots: [] as unknown[],
  i: 0,
  deps: null as string | null,
  reply: null as unknown,
}));

vi.mock("preact/hooks", async (orig) => {
  const slot = (init: unknown) => {
    const i = H.i++;
    if (!(i in H.slots)) H.slots[i] = init;
    return i;
  };
  return {
    ...(await orig<typeof import("preact/hooks")>()),
    useState: (init: unknown) => {
      const i = slot(init);
      return [
        H.slots[i],
        (x: unknown) => {
          H.slots[i] = typeof x === "function" ? x(H.slots[i]) : x;
        },
      ];
    },
    useRef: (init: unknown) => H.slots[slot({ current: init })],
    useEffect: (fn: () => void, deps: unknown[]) => {
      const d = JSON.stringify(deps);
      if (d === H.deps) return;
      H.deps = d;
      fn();
    },
  };
});
vi.mock("../live", async (orig) => ({
  ...(await orig<typeof import("../live")>()),
  useLive: () => ({
    writable: true,
    system: { projects: [{ name: "pernix" }, { name: "other" }] },
  }),
  onResync: () => () => {},
}));
const entry = { agent: "claude", model: "opus", effort: "medium" };
const ok = (value: unknown) => ({ ok: true, status: 200, value });
vi.mock("../client/settings", () => ({
  roleAgents: async () => ok({ roleAgents: [], builtIn: entry }),
  projectRoleAgents: async () => ok({ repos: 2, roleAgents: [] }),
  setRoleAgent: async () => ok({ roleAgents: [], builtIn: entry }),
  setProjectRoleAgent: async () => H.reply,
  aiHelp: async () => ok({ entry: null, builtIn: entry, agents: [], history: [] }),
  aiHelpState: async () => ok({ agent: "claude", state: "ok" }),
  setAiHelp: async () => H.reply,
}));

const { RoleDefaults } = await import("./RoleDefaults");

const render = () => {
  H.i = 0;
  return RoleDefaults({ mobile: false, Group, Line, grey: null, focusHead: false }) as VNode;
};
const flush = () => new Promise((r) => setTimeout(r, 0));
// biome-ignore lint/suspicious/noExplicitAny: props of whichever component is asked for
function find(n: unknown, type: unknown, test: (p: any) => boolean = () => true): any {
  if (!n || typeof n !== "object") return null;
  const node = n as VNode<Record<string, unknown>>;
  if (node.type === type && test(node.props)) return node.props;
  for (const v of Object.values(node.props ?? {})) {
    for (const c of toChildArray(v as never)) {
      const hit = find(c, type, test);
      if (hit) return hit;
    }
  }
  return null;
}
const pick = async (scope: string) => {
  find(render(), Select).onChange(scope);
  render();
  await flush();
};
const save = (next: typeof entry | null) => {
  find(render(), Button, (p) => p["aria-label"] === "Change QA agent").onClick();
  return find(render(), AgentDialog).save("qa", next);
};
const saved = (held: number, summary: string) => {
  H.reply = ok({ id: "pe_0000000001", held, repos: 2, summary });
};

beforeEach(async () => {
  vi.stubGlobal("addEventListener", () => {});
  H.slots = [];
  H.deps = null;
  toastStore.set(null);
  render();
  await flush();
});

test("a project default or its clear that reached some repos only says so until the next full save", async () => {
  const partial = "Saved in 1 of 2 repos; the rest get it at the next sync.";
  const full = "Saved in both repos of the project.";
  await pick("pernix");
  for (const next of [entry, null]) {
    saved(1, partial);
    expect(await save(next)).toBe(true);
    expect(toastStore.get()).toEqual({ tone: "success", text: partial });
    expect(find(render(), Banner)?.title).toBe(partial);
    saved(2, full);
    await save(next);
    expect(toastStore.get()).toEqual({ tone: "success", text: full });
    expect(find(render(), Banner)).toBeNull();
  }
  saved(1, partial);
  await save(entry);
  await pick("");
  expect(find(render(), Banner)).toBeNull();
  await save(entry);
  expect(toastStore.get()).toEqual({ tone: "success", text: "Agent saved." });
});

test("each project keeps its own banner when another project is saved", async () => {
  const partial = "Saved in 1 of 2 repos; the rest get it at the next sync.";
  for (const [held, summary] of [
    [2, "Saved in both repos of the project."],
    [1, "Saved in 1 of 2 repos."],
  ] as const) {
    await pick("pernix");
    saved(1, partial);
    await save(entry);
    await pick("other");
    expect(find(render(), Banner)).toBeNull();
    saved(held, summary);
    await save(entry);
    await pick("pernix");
    expect(find(render(), Banner)?.title).toBe(partial);
  }
});
