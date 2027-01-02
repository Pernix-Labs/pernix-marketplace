import { expect, test } from "vitest";
import type { AiHelpState } from "../api";
import { markText } from "./AiHelp";

const of = (state: AiHelpState["state"]): AiHelpState => ({ agent: "codex", state });

test.each([
  ["signed-out", "Can't run: Codex is signed out on this computer"],
  ["not-installed", "Can't run: Pernix can't find Codex"],
  ["not-offered", "Can't run: Form help no longer works with Codex"],
] as const)("%s shows its mark", (state, text) => {
  expect(markText(of(state))).toBe(text);
});

test("ok, unknown and a failed read show no mark", () => {
  expect(markText(of("ok"))).toBeNull();
  expect(markText(of("unknown"))).toBeNull();
  expect(markText(null)).toBeNull();
});
