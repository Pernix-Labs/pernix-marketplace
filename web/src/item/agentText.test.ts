import { expect, test } from "vitest";
import type { ItemView } from "../api";
import { agentText } from "./Details";

const v = (p: Partial<ItemView>) => ({ agent: null, model: null, effort: null, ...p }) as ItemView;

test("own agent first, else the Coordinator's chosen agent and its level", () => {
  expect(agentText(v({ agent: "claude", model: "opus-5.5", effort: "low" }))).toBe(
    "claude · opus-5.5 · effort low",
  );
  const roleAgents: ItemView["roleAgents"] = [
    {
      role: "coordinator",
      entry: { agent: "claude", model: "opus", effort: "medium" },
      level: "built-in",
    },
  ];
  expect(agentText(v({ roleAgents }))).toBe("claude · opus · effort medium (built-in default)");
  expect(agentText(v({}))).toBe("None");
  expect(agentText(v({ effort: "high", roleAgents }))).toBe("No agent · effort high");
});
