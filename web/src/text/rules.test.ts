import { expect, test } from "vitest";
import { item, merging } from "../../e2e/fake/fixtures";
import type {
  Action,
  DagCoordView,
  DagView,
  DocGate,
  DocState,
  Field,
  ItemView,
  Needs,
  Pre,
  PreconditionReport,
  PreFailure,
  RuleError,
  Status,
  TextField,
} from "../api";
import { segsText } from "./labels";
import { docsApprovedRows, preText } from "./pre";
import {
  actionText,
  fieldLabel,
  preFailureText,
  ruleSegs,
  ruleText,
  targetHint,
  textFieldLabel,
} from "./rules";

type Tag<T> = T extends string ? T : keyof T;
type Covers<T, A extends readonly unknown[]> = [Exclude<Tag<T>, Tag<A[number]>>] extends [never]
  ? true
  : false;
// Covers fails tsc on a missing variant; the tuple keeps object variants typed (satisfies widens them).
const variants =
  <T>() =>
  <A extends T[]>(...a: A) =>
    a;

const report: PreconditionReport = {
  row: "T4",
  checked: ["assignee-resolved"],
  failed: ["assignee-resolved"],
  primary: "assignee-required",
};
const errors = variants<RuleError>()(
  "item-terminal",
  { "invalid-transition": { ty: "task", from: "planned", to: "code-review" } },
  { "actor-not-allowed": { role: "FM", action: { move: "done" } } },
  { "human-only": { action: "grant-merge" } },
  { "field-locked": { field: { skip: "qa" }, status: "pr" } },
  { preconditions: report },
  { "not-independent": { role: "implementer" } },
  { "dependency-cycle": { path: ["it_a", "it_b", "it_a"] } },
  { "doc-hash-mismatch": { doc: "design" } },
  { "doc-order": { doc: "tasks", needs: "design" } },
  { "doc-decision-open": { item: "it_x", doc: "design", by: "requirements" } },
  { "no-doc-decision": { doc: "design" } },
  "wait-for-nothing",
  "wait-time-passed",
  { "wait-too-long": { latest: 0 } },
  { "wait-not-active": { status: "planned" } },
  { "report-exists": { round: 2 } },
  "case-path-invalid",
  "fail-unclassified",
  "waiver-invalid",
  "assignment-open",
  "thread-resolved",
  "note-sent",
  "no-notes",
  "line-range-invalid",
  "not-markdown",
  "nothing-held",
  { "body-too-large": { limit: 1024 } },
  { "image-rejected": { reason: "media-type" } },
  { "attachment-too-large": { limit: 1024 } },
  { text: { "too-long": { field: "title", max: 120 } } },
  { id: "hex" },
  { "unknown-item": "it_x" },
  { "unknown-thread": "th_x" },
  { "unknown-note": "nt_x" },
  { "unknown-attachment": "at_x" },
  "idempotency-conflict",
  "id-collision",
  "entropy-exhausted",
  { "doc-not-approved": { doc: "requirements" } },
  { "wrong-stage": { action: "record-review", status: "qa" } },
  { "no-open-assignment": { action: "pause" } },
  { "stale-head": { head: "4e1b9c0aa" } },
  "cleanup-recorded",
  { "fates-mismatch": { expected: 2, got: 1 } },
  { "unknown-dependency": "it_y" },
  "already-paused",
  "not-paused",
  { "already-merged": { action: "record-ci" } },
  { "doc-gate-invalid": { doc: "design", gate: "missing" } },
  "quote-required",
  "quote-not-allowed",
  "human-word-required",
  "quote-on-agent-start",
  "category-required",
  "experts-who",
  "expert-assign-who",
  { "expert-already-assigned": { name: "PostgreSQL DBA" } },
  { "expert-not-assigned": { name: "PostgreSQL DBA" } },
  "expert-removed",
  "expert-item-closed",
  "part-not-on-item",
  { "size-not-allowed": { ty: "spec" } },
  "line-count-required",
  "head-required",
  "unknown-case",
  "case-passed",
  { "spec-only": { action: "submit-doc" } },
  { "duplicate-dispatch": { dispatch: "ctx_1" } },
  { dag: "not-materialized" },
  { "task-only": { action: "declare-qa" } },
  "qa-by-declaration",
  "no-test-cases",
  { "cases-invalid": { line: 4 } },
  { "case-mismatch": { case: "TC3" } },
  { "doc-not-allowed": { doc: "design" } },
  { listen: { code: "unencrypted-not-allowed" } },
  { message: { code: "done" } },
  { message: { code: "question-open" } },
  { message: { code: "no-question" } },
  { consult: { code: "turn-open" } },
  { "project-paused": { project: "pernix", reason: null } },
  { "project-already-paused": { project: "pernix" } },
  { "project-not-paused": { project: "pernix" } },
  { "ai-help": { code: { agent: { agent: "opencode" } } } },
  { "own-model": { pattern: { agent: "codex" } } },
  { "model-not-known": { token: "px-example" } },
  { chat: { code: "turn-runs" } },
);
true satisfies Covers<RuleError, typeof errors>;

const pres = variants<Pre>()(
  "title-valid",
  "description-set",
  "agent-set",
  "model-set",
  "human-quote",
  "assignee-resolved",
  "start-edges",
  "implement-edges",
  "capacity",
  "docs-approved",
  "branch-recorded",
  "head-recorded",
  "round-cap",
  "report-present",
  "verdict-changes-requested",
  "verdict-pass",
  "code-fail",
  "code-review-not-skipped",
  "head-changed",
  "cases-reviewed-pass",
  "run-on-head",
  "cases-pass-or-waived",
  "reason",
  "merged-recorded",
  "cleanup-done",
  "assignment-ended",
  "assignment-ended-done",
  "superseded-by",
  "pr-ref",
  "ci-green",
  "no-conflict",
  "verdict-approved",
  "merge-permission",
  "merge-edges",
  "dag-complete",
  "verdict-on-head",
  "merge-requested",
  "qa-declared",
  "spike-report",
  "spike-accepted",
  "follow-up",
  "review-on-head",
  "pr-not-linked",
);
true satisfies Covers<Pre, typeof pres>;

const failures = variants<PreFailure>()(
  "title-invalid",
  "description-missing",
  "agent-missing",
  "model-missing",
  "quote-required",
  "assignee-required",
  { "dependency-unresolved": { target: "it_e2d94a0c6b", until: "implement" } },
  { "capacity-full": { running: 2, cap: 2 } },
  { "doc-not-approved": { doc: "design" } },
  "branch-missing",
  "head-missing",
  { "round-cap-reached": { stage: "qa" } },
  "report-missing",
  "verdict-not-changes-requested",
  "verdict-not-pass",
  "no-code-fail",
  "code-review-skipped",
  "head-unchanged",
  "cases-not-reviewed",
  "run-not-on-head",
  "case-not-passed",
  "reason-required",
  "not-merged",
  "cleanup-pending",
  "assignment-not-ended",
  "assignment-not-done",
  "superseded-by-invalid",
  "pr-ref-missing",
  "ci-not-green",
  "conflict",
  "verdict-not-approved",
  "merge-permission-missing",
  { "dag-incomplete": { open: 1, total: 2 } },
  "verdict-stale",
  "merge-not-requested",
  "qa-undeclared",
  "spike-report-missing",
  "spike-not-accepted",
  "follow-up-missing",
  "review-not-on-head",
  "pr-linked",
  { "own-model": { kind: "pattern" } },
);
true satisfies Covers<PreFailure, typeof failures>;

const statuses = variants<Status>()(
  "draft",
  "planned",
  "specifying",
  "in-progress",
  "code-review",
  "qa",
  "pr",
  "done",
  "abandoned",
);
true satisfies Covers<Status, typeof statuses>;

const none: Needs = {
  reason: false,
  quote: false,
  override: false,
  confirmDrop: false,
  supersededBy: false,
  prRef: false,
};

test("every variant maps to non-empty text", () => {
  for (const e of errors) expect(ruleText(e)).not.toBe("");
  for (const p of pres) expect(preText(p)).not.toBe("");
  for (const f of failures) expect(preFailureText(f)).not.toBe("");
});

test("design strings (01 Move to, 09 Failed precondition)", () => {
  expect(ruleText({ preconditions: report })).toBe(
    "Needs an assignee. Assign it first, or ask the foreman to start it.",
  );
  expect(ruleText(errors[1])).toBe("Only after In Progress");
  expect(ruleText({ "invalid-transition": { ty: "spec", from: "draft", to: "in-progress" } })).toBe(
    "Only after Specifying",
  );
  expect(targetHint("draft", { ...none, reason: true })).toBe("Reopens scope");
  expect(targetHint("abandoned", { ...none, reason: true })).toBe("Asks for a reason");
  expect(targetHint("planned", { ...none, confirmDrop: true })).toBe("Asks to confirm");
  expect(targetHint("planned", none)).toBe("");

  const it: ItemView = {
    ...item("it_3f9a01c2d4"),
    assignee: { agent: { handle: "term_1", agent: "claude", model: "opus-5.5" } },
    deps: [{ target: "it_e2d94a0c6b", until: "implement", addedAt: 0 }],
  };
  expect(preText("assignee-resolved", { item: it })).toBe("An assignee: Claude · Opus 5.5");
  expect(preText("implement-edges", { item: it })).toBe(
    "it_e2d94a0c6b implemented (dependency, until implement)",
  );

  const doc = (gate: DocGate): DocState => ({
    gate,
    current: null,
    submittedAt: null,
    approval: null,
    changesOn: null,
  });
  const noQa: ItemView = { ...it, type: "spec", skips: ["qa"] };
  const m = doc("missing");
  const spec: ItemView = {
    ...noQa,
    docs: [doc("pending-review"), doc("draft"), m, doc("draft")],
  };
  expect(docsApprovedRows({ item: spec })).toEqual([
    { text: "Requirements approved. It is pending your review.", pass: false },
    { text: "Design and Tasks approved", pass: false },
  ]);
  expect(preText("docs-approved", { item: spec })).toBe(
    "Requirements approved. It is pending your review. Design and Tasks approved",
  );
  const mixed: ItemView = {
    ...noQa,
    docs: [doc("approved"), doc("changes-requested"), m, doc("changes-requested")],
  };
  expect(docsApprovedRows({ item: mixed })).toEqual([
    { text: "Requirements approved", pass: true },
    { text: "Design and Tasks approved. They are waiting on requested changes.", pass: false },
  ]);
  expect(preText("docs-approved", { item: mixed })).toBe(
    "Requirements approved. Design and Tasks approved. They are waiting on requested changes.",
  );
  const review: ItemView = {
    ...noQa,
    docs: [doc("pending-review"), doc("pending-review"), m, doc("approved")],
  };
  expect(docsApprovedRows({ item: review })).toEqual([
    { text: "Requirements and Design approved. They are pending your review.", pass: false },
    { text: "Tasks approved", pass: true },
  ]);
  expect(docsApprovedRows()).toEqual([
    { text: "Requirements, Design, Test cases and Tasks approved", pass: false },
  ]);
});

test("docs-approved follows rules required_docs: test cases per type, QA and legacy (R3.3, R3.5, Q4)", () => {
  const doc = (gate: DocGate): DocState => ({
    gate,
    current: null,
    submittedAt: null,
    approval: null,
    changesOn: null,
  });
  const [a, p, m] = [doc("approved"), doc("pending-review"), doc("missing")];
  const spec: ItemView = { ...item("it_3f9a01c2d4"), type: "spec", docs: [a, a, p, a] };
  expect(docsApprovedRows({ item: spec })).toEqual([
    { text: "Requirements and Design approved", pass: true },
    { text: "Test cases approved. It is pending your review.", pass: false },
    { text: "Tasks approved", pass: true },
  ]);
  const legacy: ItemView = { ...spec, docs: [a, a, m, a], qa: { ...spec.qa, cases: "at_cases" } };
  expect(docsApprovedRows({ item: legacy })).toEqual([
    { text: "Requirements, Design and Tasks approved", pass: true },
  ]);
  const task: ItemView = { ...spec, type: "task", needsQa: true, docs: [m, m, a, m] };
  expect(docsApprovedRows({ item: task })).toEqual([{ text: "Test cases approved", pass: true }]);
  expect(docsApprovedRows({ item: { ...task, needsQa: false } })).toEqual([]);
  expect(docsApprovedRows({ item: { ...task, needsQa: undefined } })).toEqual([]);
});

test("a start with no open assignment names item dispatched only on an agent's item", () => {
  const e: RuleError = { "no-open-assignment": { action: "start" } };
  const plain = "Can't start it without an open assignment.";
  const it: ItemView = {
    ...item("it_3f9a01c2d4"),
    assignee: { agent: { handle: "term_1", agent: "claude", model: "opus-5.5" } },
  };
  expect(ruleText(e, { item: it })).toBe(`${plain} Link its session with pernix item dispatched.`);
  expect(ruleText(e, { item: { ...it, assignee: "human" } })).toBe(plain);
  expect(ruleText({ "no-open-assignment": { action: "pause" } }, { item: it })).not.toContain(
    "dispatched",
  );
});

test("unknown variant at runtime returns generic text", () => {
  expect(ruleText("later" as RuleError)).toBe("Not allowed");
  expect(ruleText({ later: 1 } as unknown as RuleError)).toBe("Not allowed");
});

test("unknown variant falls back to the refusal's Error.message when given", () => {
  expect(ruleText({ later: 1 } as unknown as RuleError, {}, "From daemon.")).toBe("From daemon.");
  expect(ruleText("later" as RuleError, {}, "From daemon.")).toBe("From daemon.");
});

const actions = variants<Action>()(
  "create",
  { move: "qa" },
  "start",
  "override",
  "edit-title",
  "edit-description",
  "edit-agent-model",
  "edit-effort",
  "edit-type",
  "add-dependency",
  "remove-dependency",
  "set-skips",
  "set-auto-approve",
  "set-auto-merge",
  "grant-merge",
  "revoke-merge",
  "add-attachment",
  "upload-doc",
  "submit-doc",
  "approve-doc",
  "decide-doc",
  "add-note",
  "edit-note",
  "delete-note",
  "request-changes",
  "open-thread",
  "reply",
  "resolve-thread",
  "reopen-thread",
  "record-branch",
  "record-push",
  "record-review",
  "record-run",
  "waive-case",
  "record-ci",
  "record-conflict",
  "record-merged",
  "record-verdict",
  "record-cleanup",
  "end-assignment",
  "pause",
  "resume",
  "record-ruling",
  "mint-session",
  "revoke-session",
  "set-push-policy",
  "bind-login",
  "set-logins",
  "spec-dag",
  "spec-dag-override",
  "edit-charter",
  "add-ruling",
  "retire-ruling",
  "edit-context",
  "record-dispatch",
  "record-pr",
  "record-closed",
  "wait",
  "record-nudge",
  "record-wait-end",
  "request-merge",
  "record-merge-refused",
  "declare-qa",
  "record-spike-report",
  "accept-spike",
  "set-listen-addrs",
  "set-cards-per-column",
  "set-role-agent",
  "edit-priority",
  "edit-size",
  "edit-category",
  "handle-message",
  "pause-agents",
  "chat",
);
true satisfies Covers<Action, typeof actions>;
const textFields = variants<TextField>()(
  "title",
  "reason",
  "quote",
  "body",
  "branch",
  "worktree-path",
  "file-name",
  "handle",
  "agent-name",
  "model-name",
  "dispatch-id",
  "task-id",
  "repo-key",
  "project-key",
  "idem-key",
  "git-sha",
  "content-hash",
  "machine",
);
true satisfies Covers<TextField, typeof textFields>;
const fields = variants<Field>()(
  "type",
  "project",
  "repo",
  "agent",
  "model",
  "effort",
  "assignee",
  "title",
  "description",
  "dependency",
  { skip: "qa" },
  { "auto-approve": "design" },
  "auto-merge",
  "needs-qa",
  "priority",
  "size",
  "category",
);
true satisfies Covers<Field, typeof fields>;

const raw = /\b[a-z]+-[a-z]+\b/;
test("actions, text fields and fields read as words, never raw ids", () => {
  for (const a of actions) expect(actionText(a)).not.toMatch(raw);
  for (const f of textFields) expect(textFieldLabel(f)).not.toMatch(raw);
  for (const f of fields) expect(fieldLabel(f)).not.toMatch(raw);
  expect(actionText("record-ci")).toBe("record CI");
  expect(textFieldLabel("idem-key")).toBe("Request key");
  expect(ruleText({ "actor-not-allowed": { role: "AS", action: "mint-session" } })).toBe(
    "The assignee may not open a UI session.",
  );
  expect(ruleText({ text: { "too-short": { field: "idem-key", min: 8 } } })).toBe(
    "Request key needs at least 8 characters.",
  );
  expect(ruleText({ "field-locked": { field: "auto-merge", status: "pr" } })).toBe(
    "Auto Merge is locked in PR.",
  );
});

test("project store actions read as plain words (project-store DQ1)", () => {
  expect(ruleText({ "human-only": { action: "edit-charter" } })).toBe(
    "Only you may edit the charter.",
  );
  expect(actionText("add-ruling")).toBe("add a ruling");
  expect(actionText("retire-ruling")).toBe("retire a ruling");
  expect(ruleText({ "actor-not-allowed": { role: "AG", action: "edit-context" } })).toBe(
    "An agent may not change context.",
  );
});

test("listen refusals show the daemon's message (listen-addresses DD7)", () => {
  const msg = "This address is already added.";
  expect(ruleText({ listen: { code: "duplicate" } }, {}, msg)).toBe(msg);
  expect(actionText("set-listen-addrs")).toBe("change network access");
  expect(actionText("set-cards-per-column")).toBe("change cards per column");
  expect(ruleText({ "human-only": { action: "set-listen-addrs" } })).toBe(
    "Only you may change network access.",
  );
});

test("invalid-transition names the predecessor after skips", () => {
  const skips = (k: ItemView["skips"]) => ({ item: { ...item("it_3f9a01c2d4"), skips: k } });
  const to = (t: Status) =>
    ({ "invalid-transition": { ty: "task", from: "planned", to: t } }) as RuleError;
  expect(ruleText(to("qa"), skips(["code-review"]))).toBe("Only after In Progress");
  expect(ruleText(to("pr"), skips(["qa"]))).toBe("Only after Code Review");
  expect(ruleText(to("done"), skips(["qa", "pr"]))).toBe("Only after Code Review");
  expect(ruleText(to("done"), skips(["code-review", "qa", "pr"]))).toBe("Only after In Progress");
  expect(ruleText(to("qa"))).toBe("Only after Code Review");
  // item: null and no ctx.skips: skips are unknown, so no predecessor is named.
  expect(ruleText(to("pr"), { item: null })).toBe("Not from Planned");
});

test("ctx.skips", () => {
  const to = (t: Status) =>
    ({ "invalid-transition": { ty: "task", from: "planned", to: t } }) as RuleError;
  expect(ruleText(to("qa"), { item: null, skips: ["code-review"] })).toBe("Only after In Progress");
  expect(ruleText(to("done"), { item: null, skips: ["qa", "pr"] })).toBe("Only after Code Review");
  expect(ruleText(to("qa"), { item: null, skips: [] })).toBe("Only after Code Review");
  expect(ruleText(to("qa"), { item: null })).toBe("Not from Planned");
  // The item's own skips win over ctx.skips.
  expect(ruleText(to("qa"), { item: item("it_3f9a01c2d4"), skips: ["code-review"] })).toBe(
    "Only after Code Review",
  );
});

test("the system actor reads 'system' (F19)", () => {
  expect(ruleText({ "actor-not-allowed": { role: "SYS", action: "mint-session" } })).toBe(
    "System may not open a UI session.",
  );
});

const coord = (c: string, state: DagCoordView["state"], o: Partial<DagCoordView> = {}) =>
  ({
    coord: c,
    title: c,
    state,
    round: 1,
    verdict: null,
    rework: 0,
    task: `task_${c}`,
    reworkTask: null,
    removed: false,
    escalatedAt: null,
    ...o,
  }) satisfies DagCoordView;

test("start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)", () => {
  expect(ruleText("assignment-open")).toBe("Already assigned");
  expect(ruleText("nothing-held", { cancel: true })).toBe("No start request to cancel");
  expect(ruleText("nothing-held")).toBe("Nothing is held.");
  expect(ruleText({ "actor-not-allowed": { role: "H", action: "start" } })).toBe(
    "Only the foreman starts workers",
  );
  for (const role of ["FM", "AS", "AG"] as const)
    expect(ruleText({ "actor-not-allowed": { role, action: "start" } })).toBe(
      "Only you can request a start",
    );
  const override = { "actor-not-allowed": { role: "AG", action: "override" } } as const;
  expect(ruleText(override, { limit: true })).toBe("Only you or the foreman can change the limit");
  expect(ruleText(override)).toBe("An agent may not override a cap.");
  expect(preFailureText({ "capacity-full": { running: 3, cap: 3 } })).toBe(
    "In-progress item limit reached (3/3).",
  );
  expect(preFailureText("agent-missing")).toBe("Choose an agent.");
  expect(preFailureText("model-missing")).toBe("Choose a model.");
  const t19 = (primary: PreFailure) =>
    ruleText({ preconditions: { row: "T19", checked: [], failed: [], primary } });
  expect(t19("assignment-not-ended")).toBe(
    "An agent still works on this item. Move it back to Planned to end that work, or wait.",
  );
  expect(t19("cleanup-pending")).toBe(
    "The work folder of an agent is not cleaned up yet. The foreman removes it, or records it as kept, first.",
  );
  // A refused Done says who may (TC2), and an open linked PR is named (TC5).
  const task: ItemView = { ...item("it_3f9a01c2d4"), type: "task", pr: null };
  const open: ItemView = {
    ...task,
    pr: { ...(merging.pr as NonNullable<ItemView["pr"]>), number: 7 },
  };
  const done = { "actor-not-allowed": { role: "AS", action: { move: "done" } } } as const;
  expect(ruleText(done, { item: task })).toBe(
    "Only the human, or the foreman on the human's word, can close an item without a pull request.",
  );
  expect(ruleText(done, { item: open })).toBe(
    "Only the foreman or the human can move an item to Done.",
  );
  expect(ruleText(done, { item: { ...open, pr: { ...open.pr!, merged: "abc" } } })).toBe(
    "Only the foreman or the human can move an item to Done.",
  );
  expect(ruleText(done, { item: { ...task, type: "spike" } })).toBe(
    "The assignee may not move to Done.",
  );
  expect(ruleText(done)).toBe("The assignee may not move to Done.");
  const t14: RuleError = {
    preconditions: { row: "T14", checked: [], failed: [], primary: "not-merged" },
  };
  expect(ruleText(t14, { item: open })).toBe(
    "Pull request #7 is still open. The item closes after its merge.",
  );
  expect(ruleText(t14, { item: task })).toBe("Not merged yet.");
  expect(preFailureText("pr-linked", { item: open })).toBe(
    "Pull request #7 is still open. The item closes after its merge.",
  );
  expect(targetHint("in-progress", { ...none, assignee: true })).toBe(
    "Asks the foreman to start it",
  );
  expect(targetHint("specifying", { ...none, assignee: true, reason: true })).toBe(
    "Asks the foreman to start it",
  );
  const texts = [
    ...failures.map((f) => preFailureText(f)),
    ...errors.map((e) => ruleText(e)),
    ...pres.map((p) => preText(p)),
  ];
  for (const t of texts) expect(t).not.toMatch(/running cap|--force/);
});

test("dag-incomplete names open coords in document order, approved and removed left out (CL21)", () => {
  const dag: DagView = {
    from: null,
    at: null,
    approved: 1,
    total: 4,
    coords: [
      coord("1", "approved"),
      coord("2", "verifying"),
      coord("2.1", "awaiting-impl", { removed: true }),
      coord("3", "escalated"),
      coord("4", "awaiting-impl"),
    ],
    lost: [],
  };
  const f = { "dag-incomplete": { open: 3, total: 4 } } as const;
  expect(preFailureText(f, { item: { ...item("it_3f9a01c2d4"), dag } })).toBe(
    "DAG tasks not approved: 2, 3, 4 (3 of 4).",
  );
  expect(preFailureText(f, { item: item("it_3f9a01c2d4") })).toBe(
    "3 of 4 DAG tasks are not approved yet.",
  );
  expect(preFailureText(f)).toBe("3 of 4 DAG tasks are not approved yet.");
  const stale = { ...dag, coords: [coord("1", "approved")] };
  expect(preFailureText(f, { item: { ...item("it_3f9a01c2d4"), dag: stale } })).toBe(
    "3 of 4 DAG tasks are not approved yet.",
  );
});

test("test-cases rule texts (R3.4, R3.6, R5.3, R7.1)", () => {
  expect(ruleText("no-test-cases")).toBe(
    "This item has no test cases: its QA is skipped or not declared.",
  );
  expect(ruleText({ "cases-invalid": { line: 4 } })).toBe(
    "Test cases break the case grammar at line 4.",
  );
  expect(ruleText({ "case-mismatch": { case: "TC3" } })).toBe(
    "TC3 is unknown, repeated or missing in this run.",
  );
  expect(ruleText({ "doc-not-allowed": { doc: "design" } })).toBe(
    "Design does not apply to this item type.",
  );
  expect(ruleText({ "size-not-allowed": { ty: "task" } })).toBe("A Task is always Tiny.");
  expect(ruleText({ "size-not-allowed": { ty: "spec" } })).toBe(
    "A Spec is Small, Medium or Large.",
  );
  expect(ruleText({ "size-not-allowed": { ty: "spike" } })).toBe(
    "A Spike is Tiny, Small, Medium or Large.",
  );
  expect(ruleText("category-required")).toBe(
    "The foreman names a category: Feature, Bug, NFR or Chore.",
  );
  expect(ruleText("human-word-required")).toBe(
    "You set this value: an agent changes it only with your words quoted.",
  );
  expect(ruleText("quote-on-agent-start")).toBe("Only a start for you takes a quote.");
});

test("G4: the ids a rule message names are copyable segments", () => {
  const T = "it_1234567890";
  const sha = "4e1b9c0aa11ce5f0";
  const cases: [RuleError, string[], string][] = [
    [{ "unknown-item": T }, [T], `No item ${T}.`],
    [{ "stale-head": { head: sha } }, [sha], "The branch moved past 4e1b9c0."],
  ];
  for (const [e, want, text] of cases) {
    const segs = ruleSegs(e);
    expect(segs.flatMap((s) => (typeof s === "object" ? [s.id] : []))).toEqual(want);
    expect(segsText(segs)).toBe(text);
  }
});
