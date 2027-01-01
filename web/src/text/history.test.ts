import { expect, test } from "vitest";
import { item } from "../../e2e/fake/fixtures";
import type {
  ActorView,
  AgentRole,
  Approval,
  Channel,
  EndReason,
  ItemView,
  LwwLoss,
  Op,
} from "../api";
import { eventText } from "../project/text";
import { actorText, channelText, endReasonText, opSegs, opText } from "./history";

type Tag<T> = T extends string ? T : keyof T;
type Covers<T, A extends readonly unknown[]> = [Exclude<Tag<T>, Tag<A[number]>>] extends [never]
  ? true
  : false;
// Covers fails tsc on a missing variant; the tuple keeps object variants typed (satisfies widens them).
const variants =
  <T>() =>
  <A extends T[]>(...a: A) =>
    a;

const opencode: ActorView = {
  agent: { handle: "term_0b7a11", agent: "opencode", model: "gpt-5.5", foreman: false },
};
const view: ItemView = {
  ...item("it_92fd3a6b18"),
  actors: ["human", opencode],
  assignments: [
    {
      dispatch: "ctx_1",
      task: "task_1",
      worktree: "wt",
      actor: opencode,
      started: 0,
      end: null,
      lastPushed: null,
      pause: null,
      worktreeFate: null,
    },
  ],
};
const approval: Approval = { by: "human", via: "ui", quote: null, at: 0, hash: "h" };
const dep = { target: "it_e2d94a0c6b", until: "implement", addedAt: 0 } as const;

const ops = variants<Op>()(
  { created: { status: "draft", quote: null } },
  { status: { from: "draft", to: "planned", reason: null, quote: null } },
  { outcome: { superseded: "it_c41d9e2b07" } },
  { assignee: { from: "none", to: { agent: 1 } } },
  { title: { from: "a", to: "b" } },
  { description: { from: "a", to: "b" } },
  { "agent-model": { from: [null, null], to: ["claude", "opus-5.5"] } },
  { effort: { from: null, to: "high" } },
  { type: { from: "task", to: "spec", docs: null } },
  { "dependency-added": dep },
  { "dependency-removed": dep },
  { skips: { from: [], to: ["qa"], reason: "docs only" } },
  { "auto-approve": { from: [], to: ["design"] } },
  { "auto-merge": { from: false, to: true } },
  "merge-granted",
  "merge-revoked",
  "merge-requested",
  { "merge-refused": { at: 1, head: "a91c3e2ff", message: "Base branch was modified" } },
  { "attachment-added": "at_1" },
  { "doc-uploaded": { doc: "design", attachment: "at_1" } },
  { "doc-submitted": "design" },
  { "doc-approved": { doc: "requirements", approval } },
  { "doc-reset": { doc: "design", previous: approval } },
  { "doc-outdated": { doc: "design", by: "requirements", asked: true } },
  { "doc-decided": { doc: "design", fits: false, reason: "changed" } },
  { nudge: { to: "coordinator", why: "quiet", step: { "write-doc": "design" } } },
  { waits: { what: "load test", until: 0, again: false } },
  { "wait-ended": { why: "later-turn" } },
  { "changes-requested": { submission: "s1", doc: null } },
  { "note-added": "nt_1" },
  { "note-edited": { note: "nt_1", from: "a", to: "b" } },
  {
    "note-deleted": {
      id: "nt_1",
      target: "v1",
      number: 1,
      lines: { start: 1, end: 1 },
      body: "b",
      author: "human",
      at: 0,
      sent: null,
    },
  },
  { "thread-opened": { thread: "th_1", post: "p1" } },
  { post: { thread: "th_1", post: "p2" } },
  { "thread-resolved": { thread: "th_1", note: null } },
  { "thread-reopened": "th_1" },
  { "assignment-started": { index: 0 } },
  { "assignment-ended": { index: 0, reason: "dropped" } },
  { paused: { index: 0, sha: "4e1b9c0aa", note: null } },
  { resumed: { index: 0 } },
  { branch: { from: null, to: "feat/x" } },
  { push: "4e1b9c0aa" },
  { "review-opened": { round: 1 } },
  { "review-report": { round: 1, verdict: "pass" } },
  { "qa-cases": { attachment: "at_1", paths: ["a.md"] } },
  { "qa-case-review": "pass" },
  { "qa-run": { index: 0 } },
  { waiver: { run: 0, case: 0, previous: null } },
  { "pr-opened": { number: 7, head: "abc" } },
  { "pr-ci": { head: "abc", ci: "green" } },
  { "pr-conflict": true },
  { "pr-verdict": "approved" },
  { merged: "a91c3e2ff" },
  "cleanup",
  { override: { of: { "round-cap": "code-review" }, reason: "r" } },
  { ruling: { quote: "go" } },
  { lww: { wonAt: 1, lostAt: 0, itemMd: "", state: "" } },
  { "start-requested": { agent: "claude", model: "opus-5.5", restart: false } },
  { "start-request-cancelled": { reason: "Wrong model" } },
  { dag: { escalated: { coord: "2.1", rejects: 3 } } },
  { "qa-declared": { from: null, to: true } },
  { "spike-report": "at_1" },
  { "spike-accepted": { by: "human", at: 0, noFollowUp: "covered" } },
  {
    "role-agent": {
      role: "qa",
      from: null,
      to: { agent: "opencode", model: null, effort: "low" },
      quote: "use opencode",
      once: false,
    },
  },
  { "pr-closed": true },
  { "expert-assigned": { expert: "pe_1", name: "PostgreSQL DBA", part: "design", required: true } },
  {
    "expert-changed": {
      from: "pe_1",
      fromName: "PostgreSQL DBA",
      expert: "pe_2",
      name: "Mongo DBA",
      part: "whole",
      required: false,
      wasRequired: true,
    },
  },
  { "expert-unassigned": { expert: "pe_1", name: "PostgreSQL DBA" } },
  {
    "doc-approved-without": {
      doc: "design",
      experts: [{ expert: "pe_1", name: "PostgreSQL DBA" }],
    },
  },
  {
    "start-blocked": {
      role: "architect",
      agent: "claude",
      reason: "trust prompt",
      kind: "trust",
      terminal: "term_0b7a11",
    },
  },
  { priority: { from: "medium", to: "high", quote: "customer ask" } },
  { size: { from: "small", to: "large" } },
  { category: { from: "bug", to: "chore" } },
);
true satisfies Covers<Op, typeof ops>;

const actors = variants<ActorView>()("human", "system", {
  agent: { handle: "term_0b7a11", agent: "claude", model: "opus-5.5", foreman: true },
});
true satisfies Covers<ActorView, typeof actors>;

const channels = variants<Channel>()("ui", "cli-human", "cli-terminal", "system", "unknown");
true satisfies Covers<Channel, typeof channels>;

test("a wait-ended nudge says the wait ended, with no step (R3.1)", () => {
  const op: Op = {
    nudge: { to: "coordinator", why: "wait-ended", step: { "write-doc": "design" } },
  };
  expect(opText(op, view)).toBe("Pernix told the coordinator that its wait ended.");
});

test("every op and actor maps to non-empty text", () => {
  for (const op of ops) expect(opText(op, view)).not.toBe("");
  for (const a of actors) expect(actorText(a)).not.toBe("");
});

test("priority, size and category: from, to, quote; a missing from reads Not set", () => {
  expect(ops.slice(-3).map((op) => opText(op, view))).toEqual([
    "Priority: Medium → High: “customer ask”",
    "Size: Small → Large",
    "Category: Bug → Chore",
  ]);
  expect(opText({ priority: { from: null, to: "low", quote: null } }, view)).toBe(
    "Priority: Not set → Low",
  );
  expect(opText({ size: { from: null, to: "tiny" } }, view)).toBe("Size: Not set → Tiny");
  expect(opText({ category: { from: null, to: "feature" } }, view)).toBe(
    "Category: Not set → Feature",
  );
});

test("closed without a pull request: the Done row says it, with the reason", () => {
  const closed: ItemView = { ...view, outcome: "closed-without-pr" };
  expect(
    opText({ status: { from: "in-progress", to: "done", reason: "Merged.", quote: null } }, closed),
  ).toBe("In Progress → Done, closed without a pull request: Merged.");
});

test("capacity override names the in-progress item limit (D5, F10)", () => {
  expect(opText({ override: { of: "capacity", reason: "urgent fix" } }, view)).toBe(
    "Override in-progress item limit: urgent fix",
  );
});

test("design strings (03 History)", () => {
  expect(opText(ops[0], view)).toBe("Created as Draft");
  expect(opText(ops[1], view)).toBe("Draft → Planned");
  expect(
    opText({ status: { from: "qa", to: "in-progress", reason: "code FAIL", quote: null } }, view),
  ).toBe("QA → In Progress: code FAIL");
  expect(opText(ops[2], view)).toBe("Abandoned: superseded by it_c41d9e2b07");
  expect(opText(ops[3], view)).toBe("Assigned OpenCode · GPT-5.5");
  expect(opText({ "assignment-ended": { index: 0, reason: "dropped" } }, view)).toBe(
    "Assignment of OpenCode was dropped",
  );
  expect(
    opText({ "start-requested": { agent: "claude", model: "opus-5.5", restart: false } }, view),
  ).toBe("Start requested for Claude · Opus 5.5");
  expect(
    opText({ "start-requested": { agent: "claude", model: "opus-5.5", restart: true } }, view),
  ).toBe("Restart requested for Claude · Opus 5.5");
  expect(opText({ "start-request-cancelled": { reason: "Wrong model" } }, view)).toBe(
    "Start request cancelled: Wrong model",
  );
  expect(opText({ "start-request-cancelled": { reason: null } }, view)).toBe(
    "Start request cancelled",
  );
  expect(actorText("human")).toBe("you");
  expect(actorText("system")).toBe("system");
  expect(actorText(actors[2])).toBe("Foreman · term_0b7a11");
  expect(actorText(opencode)).toBe("OpenCode · GPT-5.5 · term_0b7a11");
  expect(channels.map(channelText)).toEqual(["in the UI", "in the CLI", "in the CLI", "", ""]);
});

const ends = variants<EndReason>()("done", "dropped", "failed", "superseded");
true satisfies Covers<EndReason, typeof ends>;
test("auto-merge: on, off and Use default (R5.6)", () => {
  expect(opText({ "auto-merge": { from: null, to: true } }, view)).toBe("Auto Merge on");
  expect(opText({ "auto-merge": { from: true, to: false } }, view)).toBe("Auto Merge off");
  expect(opText({ "auto-merge": { from: false, to: null } }, view)).toBe(
    "Auto Merge set to Use default",
  );
});

test("auto-approve: docs, none and Use default (R6.6)", () => {
  expect(opText({ "auto-approve": { from: null, to: ["design"] } }, view)).toBe(
    "Auto Approve: Design",
  );
  expect(opText({ "auto-approve": { from: ["design"], to: [] } }, view)).toBe("Auto Approve: None");
  expect(opText({ "auto-approve": { from: [], to: null } }, view)).toBe(
    "Auto Approve set to Use default",
  );
});

test("migrated approval names no approver", () => {
  const migrated: Approval = { ...approval, by: "system", via: "migrated" };
  expect(opText({ "doc-approved": { doc: "requirements", approval: migrated } }, view)).toBe(
    "Requirements approved (migrated, approver not recorded)",
  );
});

test("role agents: the panel's role names and a clear in words, on an item, for one start and for a project", () => {
  const to = { agent: "claude", model: "opus", effort: "high" } as const;
  const names: [AgentRole, string][] = [
    ["coordinator", "Coordinator"],
    ["product", "Product"],
    ["architect", "Architect"],
    ["teamlead", "Team lead"],
    ["qa", "QA"],
  ];
  for (const [role, name] of names) {
    const op = (o: object) =>
      opText({ "role-agent": { role, from: null, to, quote: null, once: false, ...o } }, view);
    const project = (entry: typeof to | null) =>
      eventText({
        kind: "role-agent-set",
        roleAgent: { role, entry, at: 0, by: "human", quote: null },
      });
    expect(op({})).toBe(`Item ${name} agent: Claude · Opus · high`);
    expect(op({ to: null, quote: "go" })).toBe(`Item ${name} agent cleared: “go”`);
    expect(op({ once: true })).toBe(`This start's ${name} agent: Claude · Opus · high`);
    expect(project(to)).toBe(`${name} agent: Claude · Opus · high`);
    expect(project(null)).toBe(`${name} agent cleared`);
  }
});

test("end reasons read as words", () => {
  expect(ends.map(endReasonText)).toEqual(["finished", "was dropped", "failed", "was superseded"]);
});

test("lww row: design text, today's text when fields or machine is missing", () => {
  const lww = (o: Partial<LwwLoss>): Op => ({
    lww: { wonAt: 1, lostAt: 0, itemMd: "", state: "", ...o },
  });
  expect(opText(lww({ fields: ["title"], wonOn: "mac-7f3a" }), view)).toBe(
    "Title kept from mac-7f3a",
  );
  expect(opText(lww({ fields: ["title", "effort"], wonOn: "mac-7f3a" }), view)).toBe(
    "Title and effort kept from mac-7f3a",
  );
  expect(opText(lww({ wonOn: "mac-7f3a" }), view)).toBe("Edited on two machines");
  expect(opText(lww({ fields: [], wonOn: "mac-7f3a" }), view)).toBe("Edited on two machines");
  expect(opText(lww({ fields: ["title"] }), view)).toBe("Edited on two machines");
});

test("G6: the attachment id a history line falls back to is a copyable segment", () => {
  const A = "at_0123456789";
  const segs = opSegs({ "attachment-added": A } as unknown as Op, view);
  expect(segs.flatMap((s) => (typeof s === "object" ? [s.id] : []))).toEqual([A]);
});

test("expert marks and the approval without an answer read as History says them", () => {
  const expert = { expert: "pe_1", name: "PostgreSQL DBA", part: "design" } as const;
  expect(opText({ "expert-assigned": { ...expert, required: true } }, view)).toBe(
    "assigned PostgreSQL DBA to Design · Architect, required",
  );
  const changed = { from: "pe_1", fromName: "PostgreSQL DBA", expert: "pe_1" } as const;
  expect(
    opText(
      { "expert-changed": { ...changed, name: "PostgreSQL DBA", part: "design", required: true } },
      view,
    ),
  ).toBe("changed PostgreSQL DBA to Design · Architect, now required");
  expect(
    opText(
      {
        "expert-changed": {
          ...changed,
          name: "PostgreSQL DBA",
          part: "design",
          wasRequired: true,
        },
      },
      view,
    ),
  ).toBe("changed PostgreSQL DBA to Design · Architect, no longer required");
  expect(
    opText(
      {
        "doc-approved-without": {
          doc: "design",
          experts: [
            { expert: "pe_1", name: "PostgreSQL DBA" },
            { expert: "pe_2", name: "Mongo DBA" },
          ],
        },
      },
      view,
    ),
  ).toBe("approved the design without an answer from PostgreSQL DBA and Mongo DBA");
});
