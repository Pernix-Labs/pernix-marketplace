import { expect, test } from "vitest";
import type { DagCoordView, DagView, FlagReason } from "../api";
import { flagReasonSegs, flagReasonText } from "./flags";

type Tag<T> = T extends string ? T : keyof T;
type Covers<T, A extends readonly unknown[]> = [Exclude<Tag<T>, Tag<A[number]>>] extends [never]
  ? true
  : false;
// Covers fails tsc on a missing variant; the tuple keeps object variants typed (satisfies widens them).
const variants =
  <T>() =>
  <A extends T[]>(...a: A) =>
    a;

const reasons = variants<FlagReason>()(
  { dependency: { target: "it_e2d94a0c6b", until: "implement", abandoned: false } },
  "capacity",
  { "doc-approval": "design" },
  { "thread-turn": "th_1" },
  "merge-permission",
  "proposal",
  "agent-blocked",
  "pr-verdict",
  { "round-cap": "code-review" },
  "qa-env",
  "dispatch-failed",
  "dispatch-lost",
  "terminal-gone",
  "no-heartbeat",
  "paused",
  "seal-mismatch",
  "start-requested",
  "dag-cap",
  "pr-conflict",
  "merge-refused",
  "spike-review",
  "ci-auth",
  "ci-stalled",
  "agent-unreachable",
  { "expert-waiting": "cs_3f9a12bc04" },
  { "agent-stopped": { woken: 0 } },
  "no-agent",
  "asked",
  "close",
);
true satisfies Covers<FlagReason, typeof reasons>;

test("every reason maps to non-empty text, but the two whose label says it all", () => {
  const empty = reasons.filter((r) => flagReasonText(r, { status: "in-progress" }) === "");
  expect(empty).toEqual([{ "agent-stopped": { woken: 0 } }, "no-agent"]);
});

test("design strings", () => {
  expect(flagReasonText("seal-mismatch")).toBe("This item's files no longer match its seal.");
  expect(flagReasonText("proposal")).toBe("This Draft waits for your go.");
  expect(flagReasonText({ "expert-waiting": "cs_3f9a12bc04" })).toBe(
    "An expert waits for you in its terminal.",
  );
  expect(flagReasonText({ "expert-waiting": "cs_3f9a12bc04" }, { expert: "PostgreSQL DBA" })).toBe(
    "PostgreSQL DBA waits for you in its terminal.",
  );
  expect(flagReasonText({ "expert-waiting": "cs_3f9a12bc04" }, { writable: false })).toBe(
    "An expert waits for the owner in its terminal.",
  );
  expect(
    flagReasonText(
      { "expert-waiting": "cs_3f9a12bc04" },
      { expert: "PostgreSQL DBA", writable: false },
    ),
  ).toBe("PostgreSQL DBA waits for the owner in its terminal.");
  expect(flagReasonText(reasons[0])).toBe("In Progress waits until it_e2d94a0c6b is Done.");
});

test("capacity names the in-progress limit, with count/limit when known (D5)", () => {
  expect(flagReasonText("capacity")).toBe("In-progress item limit reached.");
  expect(flagReasonText("capacity", { inProgress: { count: 4, limit: 4 } })).toBe(
    "In-progress item limit reached (4/4).",
  );
  for (const r of reasons) expect(flagReasonText(r)).not.toMatch(/running cap|--force/);
});

test("dag-cap names escalated coords in document order (CL19)", () => {
  const c = (coord: string, escalatedAt: number | null) =>
    ({
      coord,
      title: coord,
      state: escalatedAt === null ? "verifying" : "escalated",
      round: 3,
      verdict: null,
      rework: 3,
      task: `task_${coord}`,
      reworkTask: null,
      removed: false,
      escalatedAt,
    }) satisfies DagCoordView;
  const dag = (...coords: DagCoordView[]): DagView => ({
    from: null,
    at: null,
    approved: 0,
    total: coords.length,
    coords,
    lost: [],
  });
  expect(flagReasonText("dag-cap")).toBe("A DAG task hit its rework cap.");
  expect(flagReasonText("dag-cap", { dag: dag(c("1", null), c("2", 5)) })).toBe(
    "DAG task 2 hit its rework cap.",
  );
  expect(flagReasonText("dag-cap", { dag: dag(c("1", 9), c("2", null), c("3", 5)) })).toBe(
    "DAG tasks 1, 3 hit their rework cap.",
  );
});

test("G3: the target a dependency reason names is a copyable segment", () => {
  const T = "it_e2d94a0c6b";
  const dep = (until: "start" | "implement" | "merge", abandoned = false) =>
    ({ dependency: { target: T, until, abandoned } }) as FlagReason;
  const cases: [FlagReason, Partial<Parameters<typeof flagReasonText>[1]>, string][] = [
    [
      dep("start", true),
      { writable: true },
      `${T} was abandoned. Remove or replace this dependency.`,
    ],
    [dep("merge"), { skips: ["pr"] }, `${T} is not Done.`],
    [dep("implement"), {}, `In Progress waits until ${T} is Done.`],
  ];
  for (const [r, ctx, text] of cases) {
    expect(flagReasonText(r, ctx)).toBe(text);
    const segs = flagReasonSegs(r, ctx);
    expect(segs.flatMap((s) => (typeof s === "object" ? [s.id] : []))).toEqual([T]);
  }
});
