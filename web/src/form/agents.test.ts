import { expect, test } from "vitest";
import { board, entry } from "../../e2e/fake/fixtures";
import { agentSuggestions, modelSuggestions } from "./agents";

const b = {
  ...board,
  entries: [
    { ...entry(1), agent: "opencode", model: "m2" },
    { ...entry(2), agent: "claude", model: "opus" },
    { ...entry(3), agent: "claude", model: "haiku" },
    { ...entry(4), agent: "claude", model: "opus" },
    { ...entry(5), agent: null, model: null },
  ],
};

test("agent suggestions: distinct, sorted, non-null", () => {
  expect(agentSuggestions(b)).toEqual(["claude", "opencode"]);
  expect(agentSuggestions(null)).toEqual([]);
});

test("model suggestions: models of entries with that agent", () => {
  expect(modelSuggestions(b, "claude")).toEqual(["haiku", "opus"]);
  expect(modelSuggestions(b, "codex")).toEqual([]);
  expect(modelSuggestions(null, "claude")).toEqual([]);
});
