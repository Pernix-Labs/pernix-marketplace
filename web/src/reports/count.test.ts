import { expect, test } from "vitest";
import { attachment, item } from "../../e2e/fake/fixtures";
import { reportCount } from "./count";

test("counts review reports, QA case reviews and QA runs only (D15)", () => {
  const kinds = [
    "file",
    "image",
    { "spec-doc": "design" },
    { "review-report": 2 },
    "qa-cases",
    "qa-case-review",
    "qa-run",
  ] as const;
  const attachments = kinds.map((kind, i) => attachment({ id: `at_000000000${i}`, kind }));
  expect(reportCount({ ...item("it_0123456789"), attachments })).toBe(3);
  expect(reportCount(item("it_0123456789"))).toBe(0);
});
