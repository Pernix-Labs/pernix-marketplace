import { describe, expect, test } from "vitest";
import { entry, item, system } from "../../e2e/fake/fixtures";
import type { ItemView, RepoRow, SystemStatus } from "../api";
import { agentChange } from "../assign/matrix";
import { EMPTY } from "../board/filters";
import {
  createPlan,
  defaults,
  diff,
  equal,
  type FormValues,
  fromView,
  merge,
  projectOptions,
  repoOptions,
  retype,
} from "./state";

const row = (repo: string, project: string | null): RepoRow => ({
  ...system.repos[0],
  repo,
  project,
});
const sys = (...repos: RepoRow[]): SystemStatus => ({ ...system, repos });
const mixed = sys(row("r1", "alpha"), row("r2", "alpha"), row("r3", "beta"), row("r9", null));
const f = (projects: string[], repos: string[]) => ({ ...EMPTY, projects, repos });

describe("options (DS19)", () => {
  test("non-null projects sorted, then null-project repos disabled", () => {
    expect(projectOptions(mixed)).toEqual([
      { value: "alpha", disabled: false },
      { value: "beta", disabled: false },
      { value: "r9", disabled: true },
    ]);
    expect(repoOptions(mixed, "alpha")).toEqual([
      { value: "r1", disabled: false },
      { value: "r2", disabled: false },
      { value: "r9", disabled: true },
    ]);
  });
  test("every repo null: only disabled rows", () => {
    const s = sys(row("r8", null), row("r9", null));
    expect(projectOptions(s).every((o) => o.disabled)).toBe(true);
    expect(repoOptions(s, "").map((o) => o.value)).toEqual(["r8", "r9"]);
    expect(repoOptions(s, "").every((o) => o.disabled)).toBe(true);
  });
  test("no system: no rows", () => {
    expect(projectOptions(null)).toEqual([]);
    expect(repoOptions(null, "alpha")).toEqual([]);
  });
});

describe("defaults", () => {
  test("Task, empty text, all three auto approve, auto merge Use default", () => {
    const v = defaults(EMPTY, null, null, mixed);
    expect(v).toMatchObject({
      type: "task",
      title: "",
      description: "",
      agent: "",
      model: "",
      effort: "",
      deps: [],
      skips: [],
      reason: "",
      autoApprove: null,
      autoMerge: null,
      relatesTo: [],
    });
  });
  test.each([
    [[], [], "", ""],
    [["alpha"], [], "alpha", ""],
    [["alpha"], ["r1"], "alpha", "r1"],
    [["alpha"], ["r1", "r2"], "alpha", ""],
    [["alpha"], ["r1", "r3"], "alpha", "r1"],
    [["alpha", "beta"], ["r1"], "", ""],
  ])("filters projects %j repos %j -> %s / %s", (ps, rs, project, repo) => {
    const v = defaults(f(ps, rs), null, null, mixed);
    expect([v.project, v.repo]).toEqual([project, repo]);
  });
  test("null-project repo never prefilled", () => {
    expect(defaults(f(["alpha"], ["r9"]), null, null, mixed).repo).toBe("");
    expect(defaults(f([], ["r9"]), null, null, mixed).repo).toBe("");
    const all = sys(row("r9", null));
    expect(defaults(f([], ["r9"]), null, null, all)).toMatchObject({ project: "", repo: "" });
  });
  test("follow-up: project, repo and relatesTo from the entry", () => {
    const from = { ...entry(3), project: "beta", repo: "r3" };
    const v = defaults(f(["alpha"], ["r1"]), from, "item-3", mixed);
    expect(v).toMatchObject({ project: "beta", repo: "r3", relatesTo: ["item-3"] });
  });
  test("unknown from: relatesTo kept, filters prefill", () => {
    const v = defaults(f(["alpha"], ["r1"]), null, "item-77", mixed);
    expect(v).toMatchObject({ project: "alpha", repo: "r1", relatesTo: ["item-77"] });
  });
});

const values = (o: Partial<FormValues> = {}): FormValues => ({
  ...defaults(EMPTY, null, null, null),
  title: "T",
  description: "D",
  project: "alpha",
  repo: "r1",
  ...o,
});

describe("createPlan", () => {
  test("Spec Auto Merge: Use default omits the field, On and Off send it (R5.3)", () => {
    expect("autoMerge" in createPlan(values({ type: "spec" }))).toBe(false);
    expect(createPlan(values({ type: "spec", autoMerge: false })).autoMerge).toBe(false);
    expect(createPlan(values({ type: "spec", autoMerge: true })).autoMerge).toBe(true);
  });
  test("Task Auto Merge: Use default omits the field, On and Off send it (R9.8)", () => {
    expect("autoMerge" in createPlan(values())).toBe(false);
    expect(createPlan(values({ autoMerge: false })).autoMerge).toBe(false);
    expect(createPlan(values({ autoMerge: true })).autoMerge).toBe(true);
  });
  test("Task body: planned, no quote, empty -> null, no approvals, Auto Merge as set", () => {
    const body = createPlan(values({ autoMerge: false }));
    expect(JSON.stringify(body)).toBe(
      JSON.stringify({
        type: "task",
        status: "planned",
        title: "T",
        description: "D",
        project: "alpha",
        repo: "r1",
        agent: null,
        model: null,
        effort: null,
        autoApprove: null,
        relatesTo: [],
        quote: null,
        autoMerge: false,
      }),
    );
  });
  test("Spec body carries approvals, deps, skips and their reason in one body", () => {
    const body = createPlan(
      values({
        type: "spec",
        agent: "claude",
        model: "opus",
        effort: "high",
        autoApprove: ["design"],
        autoMerge: true,
        deps: [
          { target: "item-1", until: "start" },
          { target: "item-2", until: "merge" },
        ],
        skips: ["qa"],
        reason: "docs only",
      }),
    );
    expect(body).toMatchObject({
      agent: "claude",
      model: "opus",
      effort: "high",
      autoApprove: ["design"],
      autoMerge: true,
    });
    expect(body).toMatchObject({
      deps: [
        { target: "item-1", until: "start" },
        { target: "item-2", until: "merge" },
      ],
      skips: ["qa"],
      skipsReason: "docs only",
    });
  });
  test("project sent exactly as chosen, never derived from the repo (C1)", () => {
    expect(createPlan(values({ project: "", repo: "r9" }))).toMatchObject({
      project: "",
      repo: "r9",
    });
    expect(createPlan(values({ project: "beta", repo: "r1" })).project).toBe("beta");
  });
});

const view = (o: Partial<ItemView> = {}): ItemView => ({
  ...item("it_1"),
  type: "spec",
  title: "T",
  description: "D",
  project: "alpha",
  repo: "r1",
  agent: "claude",
  model: "opus",
  effort: "low",
  deps: [
    { target: "item-1", until: "start", addedAt: 1 },
    { target: "item-2", until: "merge", addedAt: 2 },
  ],
  skips: ["qa"],
  autoApprove: ["requirements", "design"],
  autoMerge: false,
  relatesTo: ["item-0"],
  ...o,
});

describe("Auto Approve tri-state create", () => {
  test("Spec Auto Approve: Use default sends null", () => {
    expect(createPlan(values({ type: "spec" })).autoApprove).toBeNull();
    expect(createPlan(values({ type: "spec", autoApprove: [] })).autoApprove).toEqual([]);
    expect(createPlan(values({ type: "spec", autoApprove: ["tasks"] })).autoApprove).toEqual([
      "tasks",
    ]);
  });
});

describe("Auto Approve tri-state edit", () => {
  const set = (own: ItemView["autoApprove"] | null) =>
    view({
      autoApprove: own ?? ["requirements", "design", "tasks"],
      autoApproveSetting: { own, default: true },
    });
  test("fromView takes the item's own value, not the resolved one", () => {
    expect(fromView(set(null)).autoApprove).toBeNull();
    expect(fromView(set([])).autoApprove).toEqual([]);
    expect(fromView(view()).autoApprove).toEqual(["requirements", "design"]);
  });
  test("unchanged sends nothing; null and [] differ; each change sends its value", () => {
    expect(diff(fromView(set(null)), set(null))).toEqual([]);
    expect(
      diff({ ...fromView(set(["design"])), autoApprove: ["design"] }, set(["design"])),
    ).toEqual([]);
    for (const [from, to] of [
      [null, []],
      [[], null],
      [["design"], null],
      [null, ["requirements", "design", "tasks"]],
    ] as const)
      expect(
        diff(
          { ...fromView(set(from && [...from])), autoApprove: to && [...to] },
          set(from && [...from]),
        ),
      ).toEqual([{ cmd: { kind: "set-auto-approve", set: to }, field: "autoApprove" }]);
  });
});

describe("Auto Approve on a Task holds only test cases (R3.6)", () => {
  test("create keeps only test-cases; a Spike sends none", () => {
    expect(
      createPlan(values({ type: "task", autoApprove: ["design", "test-cases"] })).autoApprove,
    ).toEqual(["test-cases"]);
    expect(createPlan(values({ type: "task", autoApprove: null })).autoApprove).toBeNull();
    expect(createPlan(values({ type: "spike" })).autoApprove).toBeNull();
  });
  test("edit on a Task sends set-auto-approve with its own value", () => {
    const task = view({
      type: "task",
      autoApprove: ["test-cases"],
      autoApproveSetting: { own: null, default: true },
    });
    expect(fromView(task).autoApprove).toBeNull();
    expect(diff({ ...fromView(task), autoApprove: [] }, task)).toEqual([
      { cmd: { kind: "set-auto-approve", set: [] }, field: "autoApprove" },
    ]);
  });
});

describe("Auto Approve on a Task retyped to Spec", () => {
  const oneOff = view({ type: "task", autoApprove: [], autoApproveSetting: undefined });
  test("Task retyped to Spec starts Auto Approve at Use default", () => {
    expect(fromView(oneOff).autoApprove).toBeNull();
    const v = { ...fromView(oneOff), type: "spec" as const };
    expect(diff(v, oneOff).map((d) => d.cmd)).toEqual([{ kind: "edit-type", type: "spec" }]);
    expect(diff({ ...v, autoApprove: ["tasks"] }, oneOff).map((d) => d.cmd)).toEqual([
      { kind: "edit-type", type: "spec" },
      { kind: "set-auto-approve", set: ["tasks"] },
    ]);
  });
});

describe("fromView / equal", () => {
  test("round trip", () => {
    const v = fromView(view());
    expect(v).toEqual({
      type: "spec",
      title: "T",
      description: "D",
      project: "alpha",
      repo: "r1",
      agent: "claude",
      model: "opus",
      effort: "low",
      priority: "",
      size: "",
      category: "",
      deps: [
        { target: "item-1", until: "start" },
        { target: "item-2", until: "merge" },
      ],
      skips: ["qa"],
      reason: "",
      autoApprove: ["requirements", "design"],
      autoMerge: false,
      needsQa: null,
      relatesTo: ["item-0"],
    });
    expect(diff(v, view())).toEqual([]);
    expect(fromView(item("it_1"))).toMatchObject({
      agent: "",
      model: "",
      effort: "",
      priority: "",
      size: "",
      category: "",
    });
  });
  test("sets compare without order; any field change is unequal", () => {
    const v = fromView(view());
    expect(
      equal(v, { ...v, deps: [...v.deps].reverse(), autoApprove: ["design", "requirements"] }),
    ).toBe(true);
    expect(equal(v, { ...v, title: "X" })).toBe(false);
    expect(equal(v, { ...v, reason: "r" })).toBe(false);
    expect(equal(v, { ...v, relatesTo: [] })).toBe(false);
  });
});

describe.each(["spec", "task"] as const)("Auto Merge tri-state edit, %s (R9.8)", (type) => {
  const set = (own: boolean | null) =>
    view({ type, autoMerge: own ?? true, autoMergeSetting: { own, default: true } });
  test("fromView takes the item's own value, not the resolved one", () => {
    expect(fromView(set(null)).autoMerge).toBeNull();
    expect(fromView(set(false)).autoMerge).toBe(false);
    expect(fromView(view({ type, autoMerge: true })).autoMerge).toBe(true);
  });
  test("unchanged sends nothing; each change sends set-auto-merge with its value", () => {
    expect(diff(fromView(set(null)), set(null))).toEqual([]);
    for (const [from, to] of [
      [null, true],
      [true, null],
      [false, null],
      [null, false],
    ] as const)
      expect(diff({ ...fromView(set(from)), autoMerge: to }, set(from))).toEqual([
        { cmd: { kind: "set-auto-merge", on: to }, field: "autoMerge" },
      ]);
  });
});

describe("Auto Merge across a retype keeps the value (R9.5)", () => {
  for (const [from, to] of [
    ["task", "spec"],
    ["spec", "task"],
  ] as const)
    test(`${from} -> ${to}: retype alone sends only edit-type; a change also sends set-auto-merge`, () => {
      const base = view({
        type: from,
        autoMerge: false,
        autoMergeSetting: { own: false, default: true },
      });
      const v = { ...fromView(base), type: to };
      expect(v.autoMerge).toBe(false);
      expect(diff(v, base).map((d) => d.cmd)).toEqual([{ kind: "edit-type", type: to }]);
      expect(diff({ ...v, autoMerge: null }, base).map((d) => d.cmd)).toEqual([
        { kind: "edit-type", type: to },
        { kind: "set-auto-merge", on: null },
      ]);
    });
});

describe("diff (DS5)", () => {
  test("every field changed: DS5 order and contents", () => {
    const v: FormValues = {
      ...fromView(view()),
      title: "T2",
      description: "D2",
      agent: "",
      model: "",
      effort: "",
      deps: [
        { target: "item-1", until: "implement" },
        { target: "item-3", until: "start" },
      ],
      skips: ["qa", "pr"],
      reason: "why",
      autoApprove: ["tasks"],
      autoMerge: true,
    };
    expect(diff(v, view())).toEqual([
      { cmd: { kind: "edit-title", title: "T2" }, field: "title" },
      { cmd: { kind: "edit-description", description: "D2" }, field: "description" },
      { cmd: { kind: "edit-agent-model", agent: null, model: null }, field: "agent" },
      { cmd: { kind: "edit-effort", effort: null }, field: "effort" },
      { cmd: { kind: "remove-dependency", target: "item-1" }, field: "deps" },
      { cmd: { kind: "remove-dependency", target: "item-2" }, field: "deps" },
      { cmd: { kind: "add-dependency", target: "item-1", until: "implement" }, field: "deps" },
      { cmd: { kind: "add-dependency", target: "item-3", until: "start" }, field: "deps" },
      { cmd: { kind: "set-skips", skips: ["qa", "pr"], reason: "why" }, field: "skips" },
      { cmd: { kind: "set-auto-approve", set: ["tasks"] }, field: "autoApprove" },
      { cmd: { kind: "set-auto-merge", on: true }, field: "autoMerge" },
    ]);
  });
  test("type first; Auto Approve omitted on a retype to Task, Auto Merge sent (R9.8, R3.6)", () => {
    const v = {
      ...fromView(view()),
      type: "task" as const,
      title: "T2",
      autoApprove: [],
      autoMerge: true,
    };
    expect(diff(v, view()).map((d) => d.cmd.kind)).toEqual([
      "edit-type",
      "edit-title",
      "set-auto-merge",
    ]);
  });
  test("agent-only agent (DS2) -> edit-agent-model with a null model, then the effort clear (F1)", () => {
    const b = { ...view(), effort: "high" };
    expect(diff({ ...fromView(b), ...agentChange("agy") }, b)).toEqual([
      { cmd: { kind: "edit-agent-model", agent: "agy", model: null }, field: "agent" },
      { cmd: { kind: "edit-effort", effort: null }, field: "effort" },
    ]);
  });
  test("model alone changed -> edit-agent-model on model", () => {
    expect(diff({ ...fromView(view()), model: "haiku" }, view())).toEqual([
      { cmd: { kind: "edit-agent-model", agent: "claude", model: "haiku" }, field: "model" },
    ]);
  });
  test("gate change = remove + add; reason alone sends nothing; reorder sends nothing", () => {
    const b = fromView(view());
    expect(
      diff({ ...b, deps: [{ target: "item-1", until: "merge" }, b.deps[1]] }, view()).map(
        (d) => d.cmd,
      ),
    ).toEqual([
      { kind: "remove-dependency", target: "item-1" },
      { kind: "add-dependency", target: "item-1", until: "merge" },
    ]);
    expect(diff({ ...b, reason: "r", deps: [...b.deps].reverse() }, view())).toEqual([]);
  });
  test("clearing skips sends set-skips with an empty set", () => {
    expect(diff({ ...fromView(view()), skips: [] }, view())).toEqual([
      { cmd: { kind: "set-skips", skips: [], reason: "" }, field: "skips" },
    ]);
  });
});

describe("merge (DS10)", () => {
  test("untouched fields follow the view, touched kept, remote change reported", () => {
    const baseline = fromView(view());
    const values = { ...baseline, title: "mine", description: "mine too", reason: "r" };
    const next = view({ title: "theirs", description: "D", effort: "high", status: "pr" });
    const r = merge(values, baseline, next);
    expect(r.values).toEqual({
      ...fromView(next),
      title: "mine",
      description: "mine too",
      reason: "r",
    });
    expect(r.changed).toEqual(["title"]);
  });
  test("no remote change: values unchanged, nothing reported", () => {
    const baseline = fromView(view());
    const values = { ...baseline, agent: "codex" };
    expect(merge(values, baseline, view())).toEqual({ values, changed: [] });
  });
});

describe("Task QA declaration (R4.6)", () => {
  test("create: Task sends needsQa only when declared; Spec and Spike never", () => {
    expect("needsQa" in createPlan(values())).toBe(false);
    expect(createPlan(values({ needsQa: true })).needsQa).toBe(true);
    expect(createPlan(values({ needsQa: false })).needsQa).toBe(false);
    expect("needsQa" in createPlan(values({ type: "spec", needsQa: true }))).toBe(false);
    expect("needsQa" in createPlan(values({ type: "spike", needsQa: true }))).toBe(false);
  });
  test("create: a Spike sends no skips or Auto Merge, a Task no QA skip", () => {
    const sp = createPlan(values({ type: "spike", skips: ["pr"], reason: "r", autoMerge: true }));
    expect("skips" in sp || "autoMerge" in sp).toBe(false);
    expect(createPlan(values({ skips: ["qa", "pr"], reason: "r" })).skips).toEqual(["pr"]);
  });
  test("edit: a declaration change sends declare-qa; retyping to Task declares again", () => {
    const task = view({ type: "task", needsQa: false, autoApprove: [] });
    expect(diff({ ...fromView(task), needsQa: true }, task).map((d) => d.cmd)).toEqual([
      { kind: "declare-qa", needs: true },
    ]);
    expect(diff(fromView(task), task)).toEqual([]);
    const spec = view();
    expect(
      diff({ ...fromView(spec), type: "task", needsQa: false, autoApprove: null }, spec).map(
        (d) => d.cmd,
      ),
    ).toEqual([
      { kind: "edit-type", type: "task" },
      { kind: "declare-qa", needs: false },
    ]);
  });
});

describe("priority, size and category (R3.1, R4.1, R8.8)", () => {
  test("untouched create sends none of the three", () => {
    const body = createPlan(values());
    expect(body).not.toHaveProperty("priority");
    expect(body).not.toHaveProperty("size");
    expect(body).not.toHaveProperty("category");
  });
  test("retype Task -> Spec with a size sends one command with it", () => {
    const base = view({ type: "task", size: "tiny" });
    const v = { ...fromView(base), type: "spec" as const, size: "small" as const };
    expect(diff(v, base).map((d) => d.cmd)).toEqual([
      { kind: "edit-type", type: "spec", size: "small" },
    ]);
  });
  test("saved Medium Spec, Task, Spec again: size is Medium and diff is empty", () => {
    const base = view({ type: "spec", size: "medium" });
    const saved = fromView(base);
    const task = { ...saved, ...retype(saved, "task", true, saved) };
    const again = { ...task, ...retype(task, "spec", true, saved) };
    expect(again.size).toBe("medium");
    expect(diff(again, base)).toEqual([]);
  });
  test("edit of an item without values sends none when another field changes", () => {
    const v = { ...fromView(view()), title: "T2" };
    expect(diff(v, view()).map((d) => d.cmd)).toEqual([{ kind: "edit-title", title: "T2" }]);
  });
});
