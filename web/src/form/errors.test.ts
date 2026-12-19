import { expect, test } from "vitest";
import type { Error as ApiError, ErrorDetail, Field, Pre, RuleError, TextField } from "../api";
import type { Fail } from "../client/http";
import { type Seg, segsText } from "../text/labels";
import { ruleText } from "../text/rules";
import { countText, errorCount, savedText, toErrors } from "./errors";
import type { FieldKey } from "./state";

const plain = (x: Seg[] | string | null | undefined) => (Array.isArray(x) ? segsText(x) : x);
const plainDeps = (d: Record<string, Seg[]> | undefined) =>
  d && Object.fromEntries(Object.entries(d).map(([k, v]) => [k, segsText(v)]));

const api = (detail: ErrorDetail, status = 422, message = "refused"): Fail => ({
  type: "api",
  status,
  error: { kind: "rule", detail, message } as ApiError,
});
const rule = (e: RuleError) => api({ rule: e });
const pre = (failed: Pre[]) =>
  rule({ preconditions: { row: "T1", checked: failed, failed, primary: "title-invalid" } });

const t12 = [
  ["title-valid", "title", "A title is required. Up to 120 characters."],
  ["description-set", "description", "A description is required."],
  ["agent-set", "agent", "Choose an agent."],
  ["model-set", "model", "Choose a model."],
] as const satisfies readonly (readonly [Pre, FieldKey, string])[];

test("every T1/T2 Pre maps to its field with one fixed sentence", () => {
  for (const [p, k, text] of t12) {
    const e = toErrors(pre([p]), null);
    expect(e.fields).toEqual({ [k]: text });
    expect(plain(e.banner)).toBeNull();
  }
  const all = toErrors(pre(t12.map(([p]) => p)), null);
  expect(errorCount(all)).toBe(4);
});

test("empty and whitespace-only titles get the same text: the refusal carries no value", () => {
  const empty = toErrors(pre(["title-valid"]), null);
  const blank = toErrors(pre(["title-valid"]), null);
  expect(blank.fields.title).toBe(empty.fields.title);
});

test("a failed Pre outside T1/T2 goes to the banner", () => {
  const e = toErrors(pre(["title-valid", "capacity"]), null);
  expect(e.fields.title).toBeDefined();
  expect(plain(e.banner)).toBe("Not met: A free slot under the in-progress item limit.");
});

const texts = [
  ["title", "title"],
  ["reason", "reason"],
  ["agent-name", "agent"],
  ["model-name", "model"],
] as const satisfies readonly (readonly [TextField, FieldKey])[];

test("every form TextField maps to its field with numbers from the response", () => {
  for (const [f, k] of texts) {
    const e: RuleError = { text: { "too-long": { field: f, max: 77 } } };
    const out = toErrors(rule(e), null);
    expect(out.fields).toEqual({ [k]: ruleText(e) });
    expect(out.fields[k]).toContain("77");
  }
  const short = toErrors(rule({ text: { "too-short": { field: "title", min: 3 } } }), null);
  expect(short.fields.title).toBe("Title needs at least 3 characters.");
  expect(toErrors(rule({ text: { shape: { field: "agent-name" } } }), "agent").fields.agent).toBe(
    "Agent name is not valid.",
  );
});

test("a TextField with no form field goes to the banner", () => {
  const e = toErrors(rule({ text: { "too-long": { field: "branch", max: 9 } } }), null);
  expect(e.fields).toEqual({});
  expect(plain(e.banner)).toBe("Branch allows at most 9 characters.");
});

test("bad-request maps a form key, prefers reason, falls back to message", () => {
  const bad = (field: string, reason?: string) =>
    api(
      { "bad-request": reason === undefined ? { field } : { field, reason } },
      400,
      "bad request",
    );
  expect(toErrors(bad("title", "expected string"), null).fields).toEqual({
    title: "expected string",
  });
  expect(toErrors(bad("agent"), null).fields).toEqual({ agent: "bad request" });
  const other = toErrors(bad("body", "trailing comma"), null);
  expect(other.fields).toEqual({});
  expect(plain(other.banner)).toBe("trailing comma");
  expect(plain(toErrors(bad("via"), null).banner)).toBe("bad request");
});

const locks = [
  ["type", "type"],
  ["project", "project"],
  ["repo", "repo"],
  ["agent", "agent"],
  ["model", "model"],
  ["effort", "effort"],
  ["title", "title"],
  ["description", "description"],
  ["dependency", "deps"],
  [{ skip: "qa" }, "skips"],
  [{ "auto-approve": "design" }, "autoApprove"],
  ["auto-merge", "autoMerge"],
  ["needs-qa", "needsQa"],
  ["priority", "priority"],
  ["size", "size"],
  ["category", "category"],
  ["assignee", null],
] as const satisfies readonly (readonly [Field, FieldKey | null])[];

type Tag<T> = T extends string ? T : keyof T;
true satisfies [Exclude<Tag<Field>, Tag<(typeof locks)[number][0]>>] extends [never] ? true : false;

test("size-not-allowed goes to the Size field, not the banner", () => {
  const r: RuleError = { "size-not-allowed": { ty: "spec" } };
  const e = toErrors(rule(r), "type");
  expect(e.fields).toEqual({ size: ruleText(r) });
  expect(e.banner).toBeNull();
});

test("field-locked maps each Field to its key and its learned lock", () => {
  for (const [field, k] of locks) {
    const e = toErrors(rule({ "field-locked": { field, status: "in-progress" } }), k);
    if (k === null) {
      expect(e.fields).toEqual({});
      expect(e.locked).toBeNull();
      expect(plain(e.banner)).toBe("Assignee is locked in In Progress.");
    } else {
      expect(e.fields).toEqual({ [k]: "Locked in In Progress." });
      expect(e.locked).toBe(k);
    }
  }
});

test("dependency-cycle and unknown targets go to the dependency row", () => {
  const cyc = toErrors(
    rule({ "dependency-cycle": { path: ["it_self", "it_3f9a01c2d4", "it_self"] } }),
    "deps",
  );
  expect(plainDeps(cyc.deps)).toEqual({
    it_3f9a01c2d4: "it_3f9a01c2d4 already waits on this item. That would be a cycle.",
  });
  expect(plainDeps(toErrors(rule({ "unknown-dependency": "it_x" }), "deps").deps)).toEqual({
    it_x: "No item it_x on this board.",
  });
});

test("not-found: dependency row on a deps edit, plain banner otherwise", () => {
  const dep = toErrors(api({ "not-found": { id: "it_y" } }, 404, "unknown item it_y"), "deps");
  expect(plainDeps(dep.deps)).toEqual({ it_y: "No item it_y on this board." });
  expect(plain(dep.banner)).toBeNull();
  const from = toErrors(api({ "not-found": { id: "it_y" } }, 404, "unknown item it_y"), null);
  expect(plain(from.banner)).toBe("No item it_y on this board.");
  expect(errorCount(from)).toBe(0);
});

test("not-found on create: a dependency target goes to its row, other ids to the banner", () => {
  const nf = api({ "not-found": { id: "it_y" } }, 404, "unknown item it_y");
  const row = toErrors(nf, null, ["it_x", "it_y"]);
  expect(plainDeps(row.deps)).toEqual({ it_y: "No item it_y on this board." });
  expect(plain(row.banner)).toBeNull();
  expect(errorCount(row)).toBe(1);
  expect(plain(toErrors(nf, null, ["it_x"]).banner)).toBe("No item it_y on this board.");
});

test("other rule refusals go to the banner with rules text", () => {
  const others = [
    "item-terminal",
    { "spec-only": { action: "set-auto-approve" } },
    { "human-only": { action: "set-auto-merge" } },
    "idempotency-conflict",
  ] as const satisfies readonly RuleError[];
  for (const r of others) {
    const e = toErrors(rule(r), "title");
    expect(plain(e.banner)).toBe(ruleText(r));
    expect(errorCount(e)).toBe(0);
  }
});

test("network, offline and 5xx give the create or save banner; 401 gives nothing", () => {
  const fails: Fail[] = [
    { type: "network" },
    { type: "offline" },
    { type: "http", status: 502 },
    api({ unavailable: { reason: "x" } }, 503),
  ];
  for (const f of fails) {
    expect(plain(toErrors(f, null).banner)).toBe("Couldn't create the item. Nothing was created.");
    expect(plain(toErrors(f, "title").banner)).toBe("Couldn't save.");
  }
  expect(toErrors(api({ auth: "session-ended" }, 401), null)).toEqual({
    fields: {},
    deps: {},
    banner: null,
    locked: null,
  });
});

test("count wording", () => {
  expect(countText(1)).toBe("1 field needs a fix");
  expect(countText(3)).toBe("3 fields need a fix");
});

test("saved and unsaved sentence", () => {
  expect(savedText(["title", "description"], ["agent"])).toBe(
    "Saved: Title, Description. Not saved: Agent and model.",
  );
  expect(savedText(["title"], ["agent", "model", "effort"])).toBe(
    "Saved: Title. Not saved: Agent and model, Effort.",
  );
  expect(savedText(["title"], [])).toBe("Saved: Title.");
  expect(savedText([], ["title"])).toBe("Nothing was saved.");
  expect(savedText(["deps"], ["deps"])).toBe(
    "Saved: Dependencies (partly). Not saved: Dependencies.",
  );
});

const ids = (x: unknown): string[] =>
  Array.isArray(x) ? x.flatMap((s) => (typeof s === "object" && s !== null ? [s.id] : [])) : [];
test("G1: the ids a form error names are copyable segments", () => {
  const A = "it_0123456789";
  const B = "it_1234567890";
  expect(ids(toErrors(rule({ "dependency-cycle": { path: [A, B, A] } }), null).deps[B])).toEqual([
    B,
  ]);
  const nf = { "not-found": { id: B } } as unknown as ErrorDetail;
  expect(ids(toErrors(api(nf, 404), "deps").deps[B])).toEqual([B]);
  expect(ids(toErrors(api(nf, 404), "title").banner)).toEqual([B]);
});
