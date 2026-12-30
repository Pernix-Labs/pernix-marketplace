import { expect, test } from "vitest";
import type { ExpertDraft } from "../api";
import { apply, changedFields, dirty, fresh, pick, typed } from "./expertFields";

const draft: ExpertDraft = {
  name: "PostgreSQL DBA",
  description: "Ask it about indexes",
  instructions: "You are a DBA.",
  agent: "claude",
  model: "opus",
  effort: "high",
};
const offered = (_agent: string, model: string) => (model === "opus" ? ["high"] : []);

test("an untouched preset is written and reports a change", () => {
  const f = fresh({ agent: "claude" });
  const r = apply(f, draft, offered);
  expect(r.changed).toBe(true);
  expect(r.fields.name).toEqual({ value: "PostgreSQL DBA", mine: false });
  expect(r.fields.model).toEqual({ value: "opus", mine: false });
  expect(r.fields.effort).toEqual({ value: "high", mine: false });
});

test("a typed field is kept, the rest is written", () => {
  const f = typed(fresh({ agent: "claude" }), "name", "My DBA");
  const r = apply(f, draft, offered);
  expect(r.fields.name).toEqual({ value: "My DBA", mine: true });
  expect(r.fields.description.value).toBe("Ask it about indexes");
});

test("a second fill-in writes the fields the first one left unchanged", () => {
  const first = apply(fresh({ agent: "claude" }), draft, offered).fields;
  const second = apply(first, { ...draft, description: "Ask it about plans" }, offered);
  expect(second.changed).toBe(true);
  expect(second.fields.description.value).toBe("Ask it about plans");
});

test("nothing to write leaves every field and reports no change", () => {
  let f = typed(fresh({ agent: "claude" }), "description", "Mine");
  f = typed(f, "instructions", "Mine too");
  f = typed(f, "name", "Mine name");
  f = typed(f, "model", "opus");
  f = typed(f, "effort", "high");
  const r = apply(f, draft, offered);
  expect(r.changed).toBe(false);
  expect(r.fields).toEqual(f);
});

test("the same value written again is no change", () => {
  const f = fresh({ agent: "claude" });
  const r = apply(f, { ...draft, name: "", description: "", instructions: "", model: "" }, offered);
  expect(r.changed).toBe(false);
});

test("a picked model gets no effort it does not offer", () => {
  const f = pick(fresh({ agent: "claude" }), { model: "haiku", effort: "" });
  const r = apply(f, draft, offered);
  expect(r.fields.model).toEqual({ value: "haiku", mine: true });
  expect(r.fields.effort).toEqual({ value: "", mine: false });
});

test("a model written by fill-in takes the effort it offers", () => {
  const r = apply(fresh({ agent: "claude" }), draft, offered);
  expect(r.fields.effort.value).toBe("high");
});

test("picking an agent resets model and effort, not mine", () => {
  const f = pick(fresh({ agent: "claude" }), { model: "opus", effort: "high" });
  const g = pick(f, { agent: "claude", model: "", effort: "" });
  expect(g.model).toEqual({ value: "", mine: false });
  expect(g.effort).toEqual({ value: "", mine: false });
});

test("dirty compares against the opened values", () => {
  const base = fresh({ agent: "claude", name: "PostgreSQL DBA" });
  expect(dirty(base, base)).toBe(false);
  expect(dirty(typed(base, "name", "Other"), base)).toBe(true);
});

test("an edit names only the description when only the description changed", () => {
  const base = fresh({ name: "DBA", description: "Old", instructions: "Text", agent: "claude" });
  expect(changedFields(typed(base, "description", "New"), base)).toEqual({ description: "New" });
});

test("a field changed and put back is not sent", () => {
  const base = fresh({ name: "DBA", description: "Old", agent: "claude" });
  expect(changedFields(typed(typed(base, "name", "Other"), "name", "DBA"), base)).toEqual({});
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
  expect(changedFields(typed(base, "name", "Other"), base)).toEqual({ name: "Other" });
});
