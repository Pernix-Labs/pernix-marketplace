import type { DocKind, ItemView } from "../api";
import { KINDS } from "../board/Card";

/** Docs the item holds, in gate order: a Task test cases only with QA declared, a Spec skipping QA none (R3.1, R3.5). */
export const kindsOf = (v: ItemView): readonly DocKind[] =>
  v.type !== "spec"
    ? v.needsQa
      ? ["test-cases"]
      : []
    : v.skips.includes("qa")
      ? KINDS.filter((k) => k !== "test-cases")
      : KINDS;
