import { expect, test } from "vitest";
import { system } from "../../e2e/fake/fixtures";
import type {
  Category,
  Ci,
  DocGate,
  DocKind,
  Effort,
  FlagKind,
  ItemType,
  Priority,
  PrVerdict,
  RedCause,
  Size,
  Stage,
  Status,
  Until,
  Verdict,
} from "../api";
import { ciLabel, prVerdictLabel, redCauseText, verdictLabel } from "./history";
import {
  agentModel,
  categoryLabel,
  docLabel,
  docName,
  effortLabel,
  flagLabel,
  gateLabel,
  isStanding,
  modelLabel,
  pernixProjects,
  priorityLabel,
  projectKey,
  projectLabel,
  reasonLabel,
  repoLabel,
  sizeLabel,
  stageLabel,
  statusLabel,
  statusText,
  typeLabel,
  untilLabel,
} from "./labels";

type Tag<T> = T extends string ? T : keyof T;
type Covers<T, A extends readonly unknown[]> = [Exclude<Tag<T>, Tag<A[number]>>] extends [never]
  ? true
  : false;
// Covers fails tsc on a missing variant; the tuple keeps object variants typed (satisfies widens them).
const variants =
  <T>() =>
  <A extends T[]>(...a: A) =>
    a;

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
const flags = variants<FlagKind>()(
  "tampered",
  "attention",
  "waiting-human",
  "waiting-foreman",
  "blocked",
  "paused",
);
const types = variants<ItemType>()("task", "spec", "spike");
const docs = variants<DocKind>()("requirements", "design", "test-cases", "tasks");
const gates = variants<DocGate>()(
  "missing",
  "draft",
  "pending-review",
  "approved",
  "changes-requested",
);
const stages = variants<Stage>()("code-review", "qa", "pr");
const efforts = variants<Effort>()("low", "medium", "high");
const untils = variants<Until>()("start", "implement", "merge");
const verdicts = variants<Verdict>()("pass", "changes-requested");
const prVerdicts = variants<PrVerdict>()("pending", "changes", "approved");
const cis = variants<Ci>()("pending", "green", { red: "own" });
const causes = variants<RedCause>()("own", "infra", "flake");
const priorities = variants<Priority>()("low", "medium", "high", "urgent");
const sizes = variants<Size>()("tiny", "small", "medium", "large");
const categories = variants<Category>()("feature", "bug", "nfr", "chore");

true satisfies Covers<Status, typeof statuses>;
true satisfies Covers<FlagKind, typeof flags>;
true satisfies Covers<ItemType, typeof types>;
true satisfies Covers<DocKind, typeof docs>;
true satisfies Covers<DocGate, typeof gates>;
true satisfies Covers<Stage, typeof stages>;
true satisfies string extends Effort ? true : false;
true satisfies Covers<Until, typeof untils>;
true satisfies Covers<Verdict, typeof verdicts>;
true satisfies Covers<PrVerdict, typeof prVerdicts>;
true satisfies Covers<Ci, typeof cis>;
true satisfies Covers<RedCause, typeof causes>;
true satisfies Covers<Priority, typeof priorities>;
true satisfies Covers<Size, typeof sizes>;
true satisfies Covers<Category, typeof categories>;

test("every variant maps to non-empty text", () => {
  const all = [
    ...statuses.map(statusLabel),
    ...flags.map(flagLabel),
    ...types.map(typeLabel),
    ...docs.map(docLabel),
    ...gates.map(gateLabel),
    ...stages.map(stageLabel),
    ...efforts.map(effortLabel),
    ...untils.map(untilLabel),
    ...verdicts.map(verdictLabel),
    ...prVerdicts.map(prVerdictLabel),
    ...cis.map(ciLabel),
    ...causes.map(redCauseText),
    ...priorities.map(priorityLabel),
    ...sizes.map(sizeLabel),
    ...categories.map(categoryLabel),
  ];
  for (const t of all) expect(t).not.toBe("");
});

test("effort label is the raw value (R-3b open set)", () => {
  expect(effortLabel("xhigh")).toBe("xhigh");
});

test("an abandoned item another item replaced reads Replaced; other outcomes keep the status label", () => {
  expect(statusText("abandoned", { superseded: "it_c41d9e2b07" })).toBe("Replaced");
  expect(statusText("abandoned", "dropped")).toBe("Abandoned");
  expect(statusText("abandoned", null)).toBe("Abandoned");
  expect(statusText("done", "merged")).toBe("Done");
});

test("design strings", () => {
  expect(statuses.map(statusLabel)).toEqual([
    "Draft",
    "Planned",
    "Specifying",
    "In Progress",
    "Code Review",
    "QA",
    "PR",
    "Done",
    "Abandoned",
  ]);
  expect(flags.map(flagLabel)).toEqual([
    "Tampered",
    "Needs attention",
    "Waiting on you",
    "Waiting on foreman",
    "Blocked",
    "Paused",
  ]);
  expect(types.map(typeLabel)).toEqual(["Task", "Spec", "Spike"]);
  expect(gates.map(gateLabel)).toEqual([
    "Missing",
    "Draft",
    "Pending review",
    "Approved",
    "Changes requested",
  ]);
  expect(cis.map(ciLabel)).toEqual(["Running", "PASS", "FAIL"]);
  expect(priorities.map(priorityLabel)).toEqual(["Low", "Medium", "High", "Urgent"]);
  expect(sizes.map(sizeLabel)).toEqual(["Tiny", "Small", "Medium", "Large"]);
  expect(categories.map(categoryLabel)).toEqual(["Feature", "Bug", "NFR", "Chore"]);
});

test("unknown variant at runtime returns the raw value", () => {
  expect(statusLabel("later" as Status)).toBe("later");
});

test("projectLabel uses the Orca project name", () => {
  const s = { ...system, projects: [{ key: "proj-a", name: "Project A" }] };
  expect(projectLabel("proj-a", s)).toBe("Project A");
  expect(projectLabel("proj-b", s)).toBe("proj-b");
  expect(projectLabel("proj-a", { ...system, projects: undefined })).toBe("proj-a");
  expect(projectLabel("proj-a", null)).toBe("proj-a");
});

test("projectKey: key of the only project with that exact name, else null", () => {
  const s = {
    ...system,
    projects: [
      { key: "orca-1", name: "sandbox" },
      { key: "orca-2", name: "twin" },
      { key: "orca-3", name: "twin" },
    ],
  };
  expect(projectKey("sandbox", s)).toBe("orca-1");
  expect(projectKey("twin", s)).toBeNull();
  expect(projectKey("Sandbox", s)).toBeNull();
  expect(projectKey("orca-1", s)).toBeNull();
  expect(projectKey("sandbox", { ...system, projects: undefined })).toBeNull();
  expect(projectKey("sandbox", null)).toBeNull();
});

test("pernixProjects leaves out a name pernixd refuses as a project key", () => {
  const ok = { key: "orca-1", name: "core-platform" };
  const s = { ...system, projects: [ok, { key: "orca-2", name: "Core Platform" }] };
  expect(pernixProjects(s)).toEqual([ok]);
  expect(pernixProjects(null)).toEqual([]);
});

test("repoLabel uses the Orca name, else the id", () => {
  const s = { ...system, repos: [{ ...system.repos[0], repo: "r-1", name: "Org/one" }] };
  expect(repoLabel("r-1", s)).toBe("Org/one");
  expect(repoLabel("r-2", s)).toBe("r-2");
  expect(repoLabel("r-1", null)).toBe("r-1");
});

// UT3 (R3.10, R3.11): short model names by the report's five rules.
test.each([
  ["claude", "claude-opus-5-5", "Opus 5.5"],
  ["claude", "claude-haiku-4-5-20251001", "Haiku 4.5"],
  ["claude", "opus", "Opus"],
  ["claude", "anthropic/claude-sonnet-5-5", "Sonnet 5.5"],
  ["codex", "gpt-5.6-luna", "GPT-5.6 Luna"],
  ["opencode", "openrouter/vendor/new-model-v4", "new-model-v4"],
  ["codex", undefined, "Codex"],
  ["claude", null, "Claude"],
  ["claude", "default", "Claude"],
  ["agy", "", "Antigravity"],
  ["mystery", null, "mystery"],
])("modelLabel(%s, %s) is %s", (agent, model, want) => {
  expect(modelLabel(agent, model)).toBe(want);
});

test.each([
  ["codex", "gpt-5", "Codex · GPT-5"],
  ["opencode", null, "OpenCode"],
  ["claude", "default", "Claude"],
])("agentModel(%s, %s) is %s", (agent, model, want) => {
  expect(agentModel(agent, model)).toBe(want);
});

// Chip list, table 2: the red reasons name their fault; the rest of the reasons have no red text here.
test("red reasons name their fault, the others have no red text", () => {
  expect(reasonLabel("dispatch-failed")).toBe("Run failed");
  expect(reasonLabel("dispatch-lost")).toBe("Run lost");
  expect(reasonLabel("terminal-gone")).toBe("Terminal gone");
  expect(reasonLabel("no-heartbeat")).toBe("No sign of life");
  expect(reasonLabel("agent-unreachable")).toBe("Agent not reachable");
  expect(reasonLabel("ci-auth")).toBe("GitHub sign-in fails");
  expect(reasonLabel("pr-conflict")).toBe("Merge conflict");
  expect(reasonLabel("no-agent")).toBe("No agent");
  expect(reasonLabel({ "agent-stopped": {} })).toBe("Agent stopped");
  expect(reasonLabel("capacity")).toBeNull();
});

test("isStanding: only agent stopped and no agent stand at the top of an item", () => {
  expect(isStanding("no-agent")).toBe(true);
  expect(isStanding({ "agent-stopped": {} })).toBe(true);
  expect(isStanding("dispatch-failed")).toBe(false);
  expect(isStanding("pr-conflict")).toBe(false);
  expect(isStanding("capacity")).toBe(false);
});

test("docName is the doc label in lower case, a status keeps its capital", () => {
  expect(docName("requirements")).toBe("requirements");
  expect(docName("test-cases")).toBe("test cases");
  expect(statusLabel("planned")).toBe("Planned");
});
