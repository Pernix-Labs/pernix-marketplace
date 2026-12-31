import { expect, test } from "vitest";
import type { DagCoordView, DagView } from "../api";
import { flagReasonText } from "./flags";

test("the two sentences a notice keeps", () => {
  expect(flagReasonText("start-requested")).toBe("Waits for the foreman to start the agent.");
  expect(flagReasonText("merge-refused")).toBe("GitHub refused the merge.");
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
