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
      models: [
        {
          id: "gpt-5",
          label: "GPT-5",
          isDefault: true,
          efforts: ["high", "low"],
          recommended: false,
        },
        { id: "mini", label: "Mini", isDefault: false, efforts: [], recommended: true },
      ],
    },
    { name: "agy", label: "Antigravity", isDefault: true, models: [] },
    {
      name: "claude",
      label: "Claude",
      isDefault: false,
      models: [
        {
          id: "sonnet",
          label: "Sonnet",
          isDefault: false,
          efforts: ["medium"],
          recommended: false,
        },
        { id: "opus", label: "Opus", isDefault: true, efforts: ["max", "low"], recommended: true },
      ],
    },
  ],
};
const none: Saved = { agent: "", model: "", effort: "" };
const values = (os: { value: string }[]) => os.map((o) => o.value);

describe("lists", () => {
  test("agents and models in Orca order, labels from Orca", () => {
    const l = lists(m, "claude", "", none);
    expect(l.agents).toEqual([
      { value: "codex", label: "Codex" },
      { value: "agy", label: "Antigravity" },
      { value: "claude", label: "Claude" },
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

describe("modelSends (F1: the daemon checks a new model against the stored effort)", () => {
  const was: Saved = { agent: "codex", model: "gpt-5", effort: "minimal" };
  test("model change that drops the effort: clear the effort first, then the model", () => {
    expect(modelSends({ ...was, model: "gpt-5-mini", effort: "" }, was)).toEqual([
      { kind: "edit-effort", effort: null },
      { kind: "edit-agent-model", agent: "codex", model: "gpt-5-mini" },
    ]);
  });
  test("model and effort both change: clear, model, then the new effort", () => {
    expect(modelSends({ ...was, model: "gpt-5", agent: "claude", effort: "high" }, was)).toEqual([
      { kind: "edit-effort", effort: null },
      { kind: "edit-agent-model", agent: "claude", model: "gpt-5" },
      { kind: "edit-effort", effort: "high" },
    ]);
  });
  test("no stored effort: model then effort; effort alone; nothing changed", () => {
    const bare = { ...was, effort: "" };
    expect(modelSends({ ...bare, model: "opus", effort: "low" }, bare)).toEqual([
      { kind: "edit-agent-model", agent: "codex", model: "opus" },
      { kind: "edit-effort", effort: "low" },
    ]);
    expect(modelSends({ ...was, effort: "" }, was)).toEqual([
      { kind: "edit-effort", effort: null },
    ]);
    expect(modelSends(was, was)).toEqual([]);
  });
});
