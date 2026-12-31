import { expect, test } from "vitest";
import type { ExpertDraft } from "../api";
import { apply, changedFields, dirty, fresh, pick, written } from "./expertFields";

const draft: ExpertDraft = {
  name: "PostgreSQL DBA",
  description: "Ask it about indexes",
  instructions: "You are a DBA.",
  agent: "claude",
  model: "opus",
  effort: "high",
};
const offered = (_agent: string, model: string) => (model === "opus" ? ["high"] : []);

test("New: the reply goes over a person's own values, every field", () => {
  const f = fresh({ agent: "codex", name: "My DBA", instructions: "Mine" });
  expect(apply(f, draft, offered)).toEqual(draft);
});

test("New: an effort the model does not offer is left empty", () => {
  const f = fresh({ agent: "claude", model: "opus", effort: "high" });
  expect(apply(f, { ...draft, model: "haiku" }, offered)).toEqual({
    ...draft,
    model: "haiku",
    effort: "",
  });
});

test("Edit: only the changed keys are written, also over a person's own value", () => {
  const f = fresh({ agent: "claude", name: "My DBA", description: "Mine" });
  expect(apply(f, draft, offered, ["description"])).toEqual({
    ...f,
    description: draft.description,
  });
});

test("the mark of a written field goes when it is edited", () => {
  const before = fresh({ agent: "claude", name: "DBA" });
  const after = { ...before, name: "PostgreSQL DBA", model: "opus" };
  expect(written(after, before, after)).toEqual(["name", "model"]);
  expect(written({ ...after, name: "Mine" }, before, after)).toEqual(["model"]);
});

test("picking an agent resets model and effort", () => {
  const f = fresh({ agent: "claude", model: "opus", effort: "high" });
  expect(pick(f, { agent: "codex" })).toEqual(fresh({ agent: "codex" }));
});

test("dirty compares against the opened values", () => {
  const base = fresh({ agent: "claude", name: "PostgreSQL DBA" });
  expect(dirty(base, base)).toBe(false);
  expect(dirty({ ...base, name: "Other" }, base)).toBe(true);
});

test("an edit names only the description when only the description changed", () => {
  const base = fresh({ name: "DBA", description: "Old", instructions: "Text", agent: "claude" });
  expect(changedFields({ ...base, description: "New" }, base)).toEqual({ description: "New" });
});

test("a field changed and put back is not sent", () => {
  const base = fresh({ name: "DBA", description: "Old", agent: "claude" });
  expect(changedFields({ ...base, name: "DBA" }, base)).toEqual({});
});

test("the agent goes as one unit when the model differs, with the rest of it", () => {
  const base = fresh({ name: "DBA", agent: "claude", model: "opus", effort: "high" });
  const f = pick(base, { model: "sonnet", effort: "high" });
  expect(changedFields(f, base)).toEqual({
    agent: { agent: "claude", model: "sonnet", effort: "high" },
  });
});

test("an edit of the name alone sends no agent unit", () => {
  const base = fresh({ name: "DBA", agent: "claude", model: "opus" });
  expect(changedFields({ ...base, name: "Other" }, base)).toEqual({ name: "Other" });
});
