import type { DocGate, ItemView, Pre, Until } from "../api";
import { KINDS } from "../board/Card";
import { agentModel, docLabel, idSeg, type Seg, segsText, untilLabel } from "./labels";
import { assertNever } from "./never";
import type { RuleCtx } from "./rules";

function depsSegs(u: Until, ctx: RuleCtx): Seg[] {
  const deps = ctx.item?.deps.filter((d) => d.until === u) ?? [];
  if (deps.length === 0) return [`Dependencies ${untilLabel(u)} (until ${u})`];
  return deps.flatMap((d, i) => [
    ...(i ? [", "] : []),
    idSeg(d.target),
    ` ${untilLabel(u)} (dependency, until ${u})`,
  ]);
}

export function preSegs(p: Pre, ctx: RuleCtx = {}): Seg[] {
  switch (p) {
    case "start-edges":
      return depsSegs("start", ctx);
    case "implement-edges":
      return depsSegs("implement", ctx);
    case "merge-edges":
      return depsSegs("merge", ctx);
    default:
      return [preText(p, ctx)];
  }
}

const listText = (xs: string[]) =>
  xs.length > 1 ? `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}` : (xs[0] ?? "");

/** Doc indexes `docs-approved` checks, as rules `required_docs`: test cases only where QA runs on them. */
const required = (v: ItemView) => {
  const legacy = v.qa.cases !== null && v.docs?.[2].gate !== "approved";
  const cases = !legacy && (v.type === "spec" ? !v.skips.includes("qa") : v.needsQa === true);
  return KINDS.flatMap((_, i) => ((i === 2 ? cases : v.type === "spec") ? [i] : []));
};

/** Rows for `docs-approved`, one per run of consecutive docs sharing a gate; `pass` drives the check or cross. */
export function docsApprovedRows(ctx: RuleCtx = {}): { text: string; pass: boolean }[] {
  const docs = ctx.item?.docs;
  if (!ctx.item || !docs)
    return [{ text: "Requirements, Design, Test cases and Tasks approved", pass: false }];
  const runs: { gate: DocGate; names: string[] }[] = [];
  for (const i of required(ctx.item)) {
    const d = docs[i];
    const last = runs[runs.length - 1];
    if (last?.gate === d.gate) last.names.push(docLabel(KINDS[i]));
    else runs.push({ gate: d.gate, names: [docLabel(KINDS[i])] });
  }
  return runs.map(({ gate, names }) => {
    const row = `${listText(names)} approved`;
    const it = names.length > 1 ? "They are" : "It is";
    switch (gate) {
      case "missing":
      case "draft":
        return { text: row, pass: false };
      case "pending-review":
        return { text: `${row}. ${it} pending your review.`, pass: false };
      case "changes-requested":
        return { text: `${row}. ${it} waiting on requested changes.`, pass: false };
      case "approved":
        return { text: row, pass: true };
      default:
        return { text: assertNever(gate, row), pass: false };
    }
  });
}

export function preText(p: Pre, ctx: RuleCtx = {}): string {
  switch (p) {
    case "title-valid":
      return "A valid title";
    case "description-set":
      return "A description";
    case "agent-set":
      return "An agent from the Pernix agent matrix";
    case "model-set":
      return "A model from the Pernix agent matrix";
    case "human-quote":
      return "Your quote";
    case "assignee-resolved": {
      const a = ctx.item?.assignee;
      if (a === "human") return "An assignee: you";
      return a && typeof a === "object"
        ? `An assignee: ${agentModel(a.agent.agent, a.agent.model)}`
        : "An assignee";
    }
    case "start-edges":
    case "implement-edges":
    case "merge-edges":
      return segsText(preSegs(p, ctx));
    case "dag-complete":
      return "Every DAG task approved";
    case "capacity":
      return "A free slot under the in-progress item limit";
    case "docs-approved":
      return docsApprovedRows(ctx)
        .map((r) => r.text)
        .reduce((a, b) => `${a}${a.endsWith(".") ? " " : ". "}${b}`);
    case "branch-recorded":
      return "A branch";
    case "head-recorded":
      return "A pushed head";
    case "round-cap":
      return "Under the round cap";
    case "report-present":
      return "A review report";
    case "verdict-changes-requested":
      return "A report asking for changes";
    case "verdict-pass":
      return "A passing verdict";
    case "code-fail":
      return "A FAIL classified as a code defect";
    case "code-review-not-skipped":
      return "Code Review not skipped";
    case "head-changed":
      return "A new push since the last round";
    case "cases-reviewed-pass":
      return "QA cases reviewed and passed";
    case "run-on-head":
      return "A QA run on the current head";
    case "cases-pass-or-waived":
      return "Every case passed or waived";
    case "reason":
      return "A reason";
    case "merged-recorded":
      return "The merge recorded";
    case "cleanup-done":
      return "Cleanup done";
    case "assignment-ended":
      return "The assignment ended";
    case "assignment-ended-done":
      return "The assignment ended as done";
    case "superseded-by":
      return "A valid superseding item";
    case "pr-ref":
      return "A PR reference";
    case "ci-green":
      return "CI green";
    case "no-conflict":
      return "No merge conflict";
    case "verdict-approved":
      return "PR approved";
    case "merge-permission":
      return "Your merge permission";
    case "verdict-on-head":
      return "PR approved on the current head";
    case "merge-requested":
      return "A merge request";
    case "qa-declared":
      return "QA declared";
    case "spike-report":
      return "A Spike report";
    case "spike-accepted":
      return "The Spike report accepted";
    case "follow-up":
      return "A follow-up item or a reason for none";
    case "review-on-head":
      return "A passed review round on the current head";
    case "pr-not-linked":
      return "No pull request linked";
    default:
      return assertNever(p, String(p));
  }
}
