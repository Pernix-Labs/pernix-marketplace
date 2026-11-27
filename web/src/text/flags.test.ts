import { expect, test } from "vitest";
import type { FlagReason } from "../api";
import { flagReasonText } from "./flags";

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
);
true satisfies Covers<FlagReason, typeof reasons>;

test("every reason maps to non-empty text", () => {
  for (const r of reasons) expect(flagReasonText(r)).not.toBe("");
});

test("design strings", () => {
  expect(flagReasonText("seal-mismatch")).toBe("This item's files no longer match its seal.");
  expect(flagReasonText("proposal")).toBe("The foreman proposed it. Planned once you say go.");
  expect(flagReasonText(reasons[0])).toBe("Waits until it_e2d94a0c6b is implemented.");
});
