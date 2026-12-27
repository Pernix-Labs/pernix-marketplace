import { describe, expect, test } from "vitest";
import type { AgentMatrixView, MatrixSource } from "../api";
import { EMPTY } from "../board/filters";
import { createPlan, defaults } from "../form/state";
import {
  agentChange,
  lists,
  modelChange,
  modelSends,
  notice,
  RECOMMENDED,
  type Saved,
  UNLISTED,
} from "./matrix";

const m: AgentMatrixView = {
  source: "orca",
  readAt: 1,
  reason: null,
  agents: [
    {
      name: "codex",
      label: "Codex",
      isDefault: false,
      expert: false,
      own: null,
      models: [
        {
          id: "gpt-5",
          label: "GPT-5",
          isDefault: true,
          efforts: ["high", "low"],
          recommended: false,
          saved: false,
        },
        {
          id: "mini",
          label: "Mini",
          isDefault: false,
          efforts: [],
          recommended: true,
          saved: false,
        },
      ],
    },
    { name: "agy", label: "Antigravity", isDefault: true, expert: false, own: null, models: [] },
    {
      name: "claude",
      label: "Claude",
      isDefault: false,
      expert: true,
      own: null,
      models: [
        {
          id: "sonnet",
          label: "Sonnet",
          isDefault: false,
          efforts: ["medium"],
          recommended: false,
          saved: false,
        },
        {
          id: "opus",
          label: "Opus",
          isDefault: true,
          efforts: ["max", "low"],
          recommended: true,
          saved: false,
        },
      ],
    },
  ],
};
const none: Saved = { agent: "", model: "", effort: "" };
const values = (os: { value: string }[]) => os.map((o) => o.value);

describe("lists", () => {
  test("agents and models in Orca order, labels from the names", () => {
    const l = lists(m, "claude", "", none);
    expect(l.agents).toEqual([
      { value: "codex", label: "Codex", avatar: "codex" },
      { value: "agy", label: "Antigravity", avatar: "antigravity" },
      { value: "claude", label: "Claude", avatar: "claude" },
    ]);
    expect(values(l.models)).toEqual(["sonnet", "opus"]);
    expect(values(lists(m, "codex", "", none).models)).toEqual(["gpt-5", "mini"]);
  });

  test("efforts are the chosen model's list exactly, after the no-effort option", () => {
    expect(values(lists(m, "claude", "opus", none).efforts)).toEqual(["", "max", "low"]);
    expect(values(lists(m, "codex", "gpt-5", none).efforts)).toEqual(["", "high", "low"]);
    expect(values(lists(m, "claude", "", none).efforts)).toEqual([""]);
  });

  test("a model without efforts offers none", () => {
    expect(lists(m, "codex", "mini", none).efforts).toEqual([]);
  });

  test("an own-model agent lists Saved then Orca names, its own efforts, and is never agent-only", () => {
    const ownM: AgentMatrixView = {
      ...m,
      agents: [
        {
          name: "antigravity",
          label: "Antigravity",
          isDefault: false,
          expert: false,
          own: {
            placeholder: "model",
            hint: "a-z, 0-9, . and -",
            pattern: "[a-z0-9][a-z0-9.-]*",
            efforts: ["low", "medium", "high", "xhigh"],
          },
          models: [
            {
              id: "gemini-helium",
              label: "gemini-helium",
              isDefault: false,
              efforts: ["low", "medium", "high", "xhigh"],
              recommended: false,
              saved: true,
            },
            {
              id: "gemini-4-hydrogen",
              label: "gemini-4-hydrogen",
              isDefault: false,
              efforts: ["low", "medium", "high", "xhigh"],
              recommended: false,
              saved: true,
            },
            {
              id: "gemini-carbon",
              label: "Gemini Carbon",
              isDefault: false,
              efforts: ["low", "medium"],
              recommended: false,
              saved: false,
            },
          ],
        },
      ],
    };
    expect(lists(ownM, "antigravity", "", none).models).toEqual([
      { value: "gemini-helium", label: "gemini-helium", group: "Saved" },
      { value: "gemini-4-hydrogen", label: "gemini-4-hydrogen", group: "Saved" },
      { value: "gemini-carbon", label: "gemini-carbon", group: "Orca" },
    ]);
    expect(values(lists(ownM, "antigravity", "gemini-helium", none).efforts)).toEqual([
      "",
      "low",
      "medium",
      "high",
      "xhigh",
    ]);
    expect(lists(ownM, "antigravity", "", none).agentOnly).toBe(false);
    const unnamed = { ...ownM, agents: [{ ...ownM.agents[0], models: [] }] };
    expect(lists(unnamed, "antigravity", "", none).agentOnly).toBe(false);
  });

  test("recommended adds the helper only: order, default and selection unchanged", () => {
    const l = lists(m, "claude", "", none);
    expect(l.models).toEqual([
      { value: "sonnet", label: "Sonnet" },
      { value: "opus", label: "Opus", helper: RECOMMENDED },
    ]);
    expect(defaults(EMPTY, null, null, null).model).toBe("");
  });

  test("an agent without models is agent-only and the create body sends null model and effort", () => {
    const l = lists(m, "agy", "", none);
    expect(l.agentOnly).toBe(true);
    expect(l.models).toEqual([]);
    expect(l.efforts).toEqual([]);
    const v = { ...defaults(EMPTY, null, null, null), ...agentChange("agy") };
    expect(createPlan(v)).toMatchObject({ agent: "agy", model: null, effort: null });
    expect(lists(m, "claude", "", none).agentOnly).toBe(false);
  });

  test("a saved value Orca no longer lists is prepended with the CL4 helper", () => {
    const saved = { agent: "gone", model: "old", effort: "xhigh" };
    const l = lists(m, "gone", "old", saved);
    expect(l.agents[0]).toEqual({ value: "gone", label: "gone", helper: UNLISTED });
    expect(values(l.agents)).toEqual(["gone", "codex", "agy", "claude"]);
    expect(l.models).toEqual([{ value: "old", label: "old", helper: UNLISTED }]);
    expect(values(l.efforts)).toEqual(["xhigh", ""]);
    const e = lists(m, "claude", "opus", { agent: "claude", model: "opus", effort: "high" });
    expect(values(e.efforts)).toEqual(["high", "", "max", "low"]);
    expect(values(e.models)).toEqual(["sonnet", "opus"]);
  });

  test("a saved value of another agent is not offered", () => {
    const l = lists(m, "codex", "", { agent: "gone", model: "old", effort: "xhigh" });
    expect(values(l.agents)).toEqual(["codex", "agy", "claude"]);
    expect(values(l.models)).toEqual(["gpt-5", "mini"]);
  });
});

describe("changes", () => {
  test("agent change resets model and effort", () => {
    expect(agentChange("codex")).toEqual({ agent: "codex", model: "", effort: "" });
  });

  test("model change keeps the effort only when the new model lists it", () => {
    expect(modelChange(m, "claude", "opus", "low")).toEqual({ model: "opus", effort: "low" });
    expect(modelChange(m, "claude", "sonnet", "low")).toEqual({ model: "sonnet", effort: "" });
    expect(modelChange(m, "codex", "mini", "high")).toEqual({ model: "mini", effort: "" });
  });
});

describe("notice", () => {
  const degraded: MatrixSource[] = ["agents-only", "stale", "unavailable"];

  test("nothing when read from Orca normally", () => {
    expect(notice("orca", null)).toBeNull();
    expect(notice("orca", "ignored")).toBeNull();
    expect(lists(m, "", "", none).notice).toBeNull();
  });

  test("each degraded source says what still works, with the daemon reason verbatim", () => {
    const reason = "orca agents: socket closed (ECONNRESET)";
    expect(notice("agents-only", reason)).toEqual({
      tone: "info",
      title: "Orca did not list models for every agent",
      body: `Those agents start without a model or effort choice. Details: ${reason}`,
    });
    expect(notice("stale", reason)).toEqual({
      tone: "warning",
      title: "Showing the agent list from the last Orca read",
      body: `Orca is not answering. Start requests wait until it answers. Details: ${reason}`,
    });
    expect(notice("unavailable", reason)).toEqual({
      tone: "warning",
      title: "No agent list from Orca yet",
      body: `You can save the item without an agent and pick one once Orca answers. Details: ${reason}`,
    });
    expect(lists({ ...m, source: "stale", reason }, "", "", none).notice).toEqual(
      notice("stale", reason),
    );
  });

  test("no output names the source mode", () => {
    for (const s of degraded) {
      const text = JSON.stringify([
        notice(s, null),
        lists({ ...m, source: s, reason: null }, "agy", "", none),
      ]);
      expect(text).not.toMatch(/agents-only|\bstale\b|\bunavailable\b|\borca\b/);
    }
  });
});

describe("modelSends (F1: the daemon checks every edit against the stored values)", () => {
  const was: Saved = { agent: "codex", model: "gpt-5", effort: "low" };
  const clear = { kind: "edit-effort", effort: null };
  const am = (agent: string, model: string | null) => ({ kind: "edit-agent-model", agent, model });
  test("model change under a listed agent and model: clear first, then the model", () => {
    expect(modelSends({ ...was, model: "mini", effort: "" }, was, m)).toEqual([
      clear,
      am("codex", "mini"),
    ]);
  });
  test("agent change: agent with no model first, then the clear", () => {
    expect(modelSends({ agent: "claude", model: "", effort: "" }, was, m)).toEqual([
      am("claude", null),
      clear,
    ]);
    expect(modelSends({ agent: "claude", model: "opus", effort: "max" }, was, m)).toEqual([
      am("claude", null),
      clear,
      am("claude", "opus"),
      { kind: "edit-effort", effort: "max" },
    ]);
  });
  test("unlisted saved agent or model: never clear first (the daemon refuses it)", () => {
    const gone: Saved = { agent: "gemini", model: "flash", effort: "high" };
    expect(modelSends({ agent: "claude", model: "", effort: "" }, gone, m)).toEqual([
      am("claude", null),
      clear,
    ]);
    const stale: Saved = { agent: "claude", model: "haiku", effort: "medium" };
    expect(modelSends({ ...stale, model: "opus", effort: "" }, stale, m)).toEqual([
      am("claude", null),
      clear,
      am("claude", "opus"),
    ]);
    expect(modelSends({ ...stale, model: "opus", effort: "" }, stale, null)[0]).toEqual(
      am("claude", null),
    );
  });
  test("no stored effort: model then effort; effort alone; nothing changed", () => {
    const bare = { ...was, effort: "" };
    expect(modelSends({ ...bare, model: "mini", effort: "low" }, bare, m)).toEqual([
      am("codex", "mini"),
      { kind: "edit-effort", effort: "low" },
    ]);
    expect(modelSends({ ...was, effort: "" }, was, m)).toEqual([clear]);
    expect(modelSends(was, was, m)).toEqual([]);
  });
});

test("a role entry keeps an alias Orca does not list as a plain choice, with the agent's efforts", () => {
  const was = { agent: "claude", model: "alias", effort: "medium" };
  const l = lists(m, "claude", "alias", was, true);
  expect(l.models.slice(0, 2)).toEqual([
    { value: "", label: "Agent's own default" },
    { value: "alias", label: "alias", helper: "" },
  ]);
  expect(JSON.stringify(l)).not.toContain(UNLISTED);
  expect(values(l.efforts)).toEqual(expect.arrayContaining(["", "medium", "low", "max"]));
  expect(values(lists(m, "claude", "opus", was, true).models)).toContain("alias");
  expect(values(lists(m, "codex", "", was, true).models)).not.toContain("alias");
});

test("a role entry keeps its effort on a model Orca does not list and on the agent's own default", () => {
  const was = { agent: "claude", model: "alias", effort: "medium" };
  const to = (model: string, effort = "medium") =>
    modelChange(m, "claude", model, effort, was).effort;
  expect(to("sonnet")).toBe("medium");
  expect(to("alias")).toBe("medium");
  expect(to("")).toBe("medium");
  expect(to("opus")).toBe("");
  expect(modelChange(m, "claude", "alias", "medium").effort).toBe("");
});

test("a role entry shows what is set while Orca lists no agents or no models", () => {
  const unavailable = { ...m, source: "unavailable" as const, agents: [] };
  const ownDefault = { value: "", label: "Agent's own default" };
  const bare = { agent: "codex", model: "", effort: "" };
  expect(lists(unavailable, "codex", "", bare, true).models).toEqual([ownDefault]);
  expect(JSON.stringify(lists(unavailable, "codex", "", bare, true))).not.toContain(UNLISTED);
  expect(lists(unavailable, "", "", none, true).models).toEqual([]);
  expect(lists(unavailable, "codex", "", bare).models).toEqual([]);

  const was = { agent: "claude", model: "opus", effort: "medium" };
  expect(modelChange(unavailable, "claude", "", "medium", was).effort).toBe("medium");
  const agy = { agent: "agy", model: "", effort: "high" };
  expect(lists(m, "agy", "", agy, true)).toMatchObject({ agentOnly: false, models: [ownDefault] });
  expect(values(lists(m, "agy", "", agy, true).efforts)).toEqual(["high", ""]);
  expect(lists(m, "agy", "", agy).agentOnly).toBe(true);
  expect(lists(m, "agy", "", was, true).agentOnly).toBe(true);
});
