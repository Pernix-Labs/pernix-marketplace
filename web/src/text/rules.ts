import type {
  Action,
  DocGate,
  DocKind,
  Field,
  ItemType,
  ItemView,
  Needs,
  Pre,
  PreFailure,
  Role,
  RuleError,
  Stage,
  Status,
  TextField,
  Until,
} from "../api";
import {
  docLabel,
  gateLabel,
  STAGES,
  stageLabel,
  stagesOf,
  statusLabel,
  untilLabel,
} from "./labels";
import { assertNever } from "./never";

export type RuleCtx = { item?: ItemView | null };

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** Verb phrase after "may not", "Can't" or "can". */
export function actionText(a: Action): string {
  if (typeof a === "object") return `move to ${statusLabel(a.move)}`;
  switch (a) {
    case "create":
      return "create items";
    case "start":
      return "start it";
    case "override":
      return "override a cap";
    case "edit-title":
      return "edit the title";
    case "edit-description":
      return "edit the description";
    case "edit-agent-model":
      return "change the agent and model";
    case "edit-effort":
      return "change the effort";
    case "edit-type":
      return "change the type";
    case "add-dependency":
      return "add a dependency";
    case "remove-dependency":
      return "remove a dependency";
    case "set-skips":
      return "change skipped stages";
    case "set-auto-approve":
      return "change Auto Approve";
    case "set-auto-merge":
      return "change Auto Merge";
    case "grant-merge":
      return "grant merge permission";
    case "revoke-merge":
      return "revoke merge permission";
    case "add-attachment":
      return "add a file";
    case "upload-doc":
      return "upload a doc";
    case "submit-doc":
      return "submit a doc";
    case "approve-doc":
      return "approve a doc";
    case "add-note":
      return "add a note";
    case "edit-note":
      return "edit a note";
    case "delete-note":
      return "delete a note";
    case "request-changes":
      return "request changes";
    case "open-thread":
      return "open a thread";
    case "reply":
      return "reply";
    case "resolve-thread":
      return "resolve a thread";
    case "reopen-thread":
      return "reopen a thread";
    case "record-branch":
      return "record a branch";
    case "record-push":
      return "record a push";
    case "record-review":
      return "record a review";
    case "record-qa-cases":
      return "record QA cases";
    case "record-case-review":
      return "review QA cases";
    case "record-run":
      return "record a QA run";
    case "waive-case":
      return "waive a QA case";
    case "record-ci":
      return "record CI";
    case "record-conflict":
      return "record a conflict";
    case "record-merged":
      return "record the merge";
    case "record-verdict":
      return "record a PR verdict";
    case "record-cleanup":
      return "record cleanup";
    case "end-assignment":
      return "end the assignment";
    case "pause":
      return "pause";
    case "resume":
      return "resume";
    case "record-ruling":
      return "record a ruling";
    case "mint-session":
      return "open a UI session";
    case "revoke-session":
      return "end a UI session";
    case "set-push-policy":
      return "change the push policy";
    case "bind-login":
      return "bind a login";
    case "set-logins":
      return "change logins";
    default:
      return assertNever(a, "do that");
  }
}

export function textFieldLabel(f: TextField): string {
  switch (f) {
    case "title":
      return "Title";
    case "reason":
      return "Reason";
    case "quote":
      return "Quote";
    case "body":
      return "Text";
    case "branch":
      return "Branch";
    case "worktree-path":
      return "Worktree path";
    case "qa-case-path":
      return "QA case path";
    case "file-name":
      return "File name";
    case "handle":
      return "Handle";
    case "agent-name":
      return "Agent name";
    case "model-name":
      return "Model name";
    case "dispatch-id":
      return "Dispatch id";
    case "task-id":
      return "Task id";
    case "repo-key":
      return "Repo key";
    case "project-key":
      return "Project key";
    case "idem-key":
      return "Request key";
    case "git-sha":
      return "Commit SHA";
    case "content-hash":
      return "Content hash";
    default:
      return assertNever(f, "The text");
  }
}

export function fieldLabel(f: Field): string {
  if (typeof f === "object")
    return "skip" in f
      ? `Skip ${stageLabel(f.skip)}`
      : `Auto Approve ${docLabel(f["auto-approve"])}`;
  switch (f) {
    case "type":
      return "Type";
    case "project":
      return "Project";
    case "repo":
      return "Repo";
    case "agent":
      return "Agent";
    case "model":
      return "Model";
    case "effort":
      return "Effort";
    case "assignee":
      return "Assignee";
    case "title":
      return "Title";
    case "description":
      return "Description";
    case "dependency":
      return "Dependencies";
    case "auto-merge":
      return "Auto Merge";
    default:
      return assertNever(f, "This field");
  }
}

function roleText(r: Role): string {
  switch (r) {
    case "H":
      return "you";
    case "FM":
      return "the foreman";
    case "AS":
      return "the assignee";
    case "RV":
      return "the reviewer";
    case "QA":
      return "QA";
    case "AG":
      return "an agent";
    case "SYS":
      return "pernixd";
    default:
      return assertNever(r, "this actor");
  }
}

/** The forward status before `to` ("Only after <previous status>"), past skipped stages. */
function previous(ty: ItemType, to: Status, skips: readonly Stage[]): Status | null {
  switch (to) {
    case "draft":
    case "abandoned":
      return null;
    case "planned":
      return "draft";
    case "specifying":
      return "planned";
    case "in-progress":
      return ty === "spec" ? "specifying" : "planned";
    case "code-review":
      return "in-progress";
    case "qa":
    case "pr":
    case "done": {
      const at = to === "done" ? STAGES.length : STAGES.indexOf(to);
      const before = stagesOf(skips).filter((s) => STAGES.indexOf(s) < at);
      return before[before.length - 1] ?? "in-progress";
    }
    default:
      assertNever(to, "");
      return null;
  }
}

function depsText(u: Until, ctx: RuleCtx): string {
  const deps = ctx.item?.deps.filter((d) => d.until === u) ?? [];
  if (deps.length === 0) return `Dependencies ${untilLabel(u)} (until ${u})`;
  return deps.map((d) => `${d.target} ${untilLabel(u)} (dependency, until ${u})`).join(", ");
}

export function ruleText(e: RuleError, ctx: RuleCtx = {}, fallback = "Not allowed"): string {
  if (typeof e === "string") {
    switch (e) {
      case "item-terminal":
        return "This item is read-only.";
      case "case-path-invalid":
        return "That QA case path is not valid.";
      case "fail-unclassified":
        return "Classify the FAIL first.";
      case "waiver-invalid":
        return "A waiver needs a reason and an existing follow-up item.";
      case "assignment-open":
        return "An assignment is still open.";
      case "thread-resolved":
        return "That thread is resolved.";
      case "note-sent":
        return "That note was already sent.";
      case "no-notes":
        return "There are no notes to send.";
      case "line-range-invalid":
        return "That line range is not valid.";
      case "not-markdown":
        return "Only Markdown files take line notes.";
      case "nothing-held":
        return "Nothing is held.";
      case "idempotency-conflict":
        return "This request was already sent with different content.";
      case "id-collision":
      case "entropy-exhausted":
        return "No free id. Try again.";
      case "cleanup-recorded":
        return "Cleanup is already recorded.";
      case "already-paused":
        return "Already paused.";
      case "not-paused":
        return "Not paused.";
      case "quote-required":
        return "Needs your quote.";
      case "quote-not-allowed":
        return "A quote is not allowed here.";
      case "line-count-required":
        return "Needs the file's line count.";
      case "unknown-case":
        return "That QA case doesn't exist.";
      case "case-passed":
        return "That case already passed.";
      default:
        return assertNever(e, fallback);
    }
  }
  if ("invalid-transition" in e) {
    const { ty, from, to } = e["invalid-transition"];
    const p = previous(ty, to, ctx.item?.skips ?? []);
    return p ? `Only after ${statusLabel(p)}` : `Not from ${statusLabel(from)}`;
  }
  if ("actor-not-allowed" in e) {
    const v = e["actor-not-allowed"];
    return `${cap(roleText(v.role))} may not ${actionText(v.action)}.`;
  }
  if ("human-only" in e) return `Only you may ${actionText(e["human-only"].action)}.`;
  if ("field-locked" in e) {
    const { field, status } = e["field-locked"];
    return `${fieldLabel(field)} is locked in ${statusLabel(status)}.`;
  }
  if ("preconditions" in e) return preFailureText(e.preconditions.primary, ctx);
  if ("not-independent" in e) {
    const r = e["not-independent"].role;
    switch (r) {
      case "implementer":
        return "The reviewer must not be the implementer.";
      case "case-author":
        return "QA must not be run by the case author.";
      default:
        return assertNever(r, fallback);
    }
  }
  if ("dependency-cycle" in e)
    return `That creates a dependency cycle: ${e["dependency-cycle"].path.join(" → ")}.`;
  if ("doc-hash-mismatch" in e)
    return `${docLabel(e["doc-hash-mismatch"].doc)} changed since you read it.`;
  if ("doc-order" in e) {
    const { doc, needs } = e["doc-order"];
    return `${docLabel(doc)} needs ${docLabel(needs)} approved first.`;
  }
  if ("report-exists" in e) return `Round ${e["report-exists"].round} already has a report.`;
  if ("body-too-large" in e) return `The text is over ${e["body-too-large"].limit} bytes.`;
  if ("image-rejected" in e) {
    const r = e["image-rejected"].reason;
    switch (r) {
      case "too-large":
        return "That image is too large.";
      case "media-type":
        return "That image type is not supported.";
      default:
        return assertNever(r, fallback);
    }
  }
  if ("attachment-too-large" in e)
    return `The file is over ${e["attachment-too-large"].limit} bytes.`;
  if ("text" in e) {
    const t = e.text;
    if ("too-short" in t)
      return `${textFieldLabel(t["too-short"].field)} needs at least ${t["too-short"].min} characters.`;
    if ("too-long" in t)
      return `${textFieldLabel(t["too-long"].field)} allows at most ${t["too-long"].max} characters.`;
    if ("shape" in t) return `${textFieldLabel(t.shape.field)} is not valid.`;
    return assertNever(t, "That text is not valid.");
  }
  if ("id" in e) return "That id is not valid.";
  if ("unknown-item" in e) return `No item ${e["unknown-item"]}.`;
  if ("unknown-thread" in e) return "That thread doesn't exist.";
  if ("unknown-note" in e) return "That note doesn't exist.";
  if ("unknown-attachment" in e) return "That file doesn't exist.";
  if ("unknown-dependency" in e) return `No dependency on ${e["unknown-dependency"]}.`;
  if ("doc-not-approved" in e) return `${docLabel(e["doc-not-approved"].doc)} is not approved yet.`;
  if ("wrong-stage" in e) {
    const { action, status } = e["wrong-stage"];
    return `Can't ${actionText(action)} in ${statusLabel(status)}.`;
  }
  if ("no-open-assignment" in e)
    return `Can't ${actionText(e["no-open-assignment"].action)} without an open assignment.`;
  if ("stale-head" in e) return `The branch moved past ${e["stale-head"].head.slice(0, 7)}.`;
  if ("fates-mismatch" in e) {
    const { expected, got } = e["fates-mismatch"];
    return `Expected ${expected} worktree fates, got ${got}.`;
  }
  if ("already-merged" in e)
    return `Already merged. Can't ${actionText(e["already-merged"].action)}.`;
  if ("doc-gate-invalid" in e) {
    const { doc, gate } = e["doc-gate-invalid"];
    return `${docLabel(doc)} is ${gateLabel(gate).toLowerCase()}.`;
  }
  if ("spec-only" in e) return `Only Spec items can ${actionText(e["spec-only"].action)}.`;
  if ("duplicate-dispatch" in e)
    return `Dispatch ${e["duplicate-dispatch"].dispatch} is already recorded.`;
  return assertNever(e, fallback);
}

const listText = (xs: string[]) =>
  xs.length > 1 ? `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}` : (xs[0] ?? "");

/** Rows for `docs-approved`, one per run of consecutive docs sharing a gate; `pass` drives the check or cross. */
export function docsApprovedRows(ctx: RuleCtx = {}): { text: string; pass: boolean }[] {
  const docs = ctx.item?.docs;
  if (!docs) return [{ text: "Requirements, Design and Tasks approved", pass: false }];
  const kinds: DocKind[] = ["requirements", "design", "tasks"];
  const runs: { gate: DocGate; names: string[] }[] = [];
  docs.forEach((d, i) => {
    const last = runs[runs.length - 1];
    if (last?.gate === d.gate) last.names.push(docLabel(kinds[i]));
    else runs.push({ gate: d.gate, names: [docLabel(kinds[i])] });
  });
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
      return "An agent";
    case "model-set":
      return "A model";
    case "human-quote":
      return "Your quote";
    case "assignee-resolved": {
      const a = ctx.item?.assignee;
      if (a === "human") return "An assignee: you";
      return a && typeof a === "object"
        ? `An assignee: ${a.agent.agent} · ${a.agent.model}`
        : "An assignee";
    }
    case "start-edges":
      return depsText("start", ctx);
    case "implement-edges":
      return depsText("implement", ctx);
    case "merge-edges":
      return depsText("merge", ctx);
    case "capacity":
      return "A free slot under the running cap";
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
    case "all-stages-skipped":
      return "Code Review, QA and PR skipped";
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
    default:
      return assertNever(p, String(p));
  }
}

export function preFailureText(f: PreFailure, _ctx: RuleCtx = {}): string {
  if (typeof f === "object") {
    if ("dependency-unresolved" in f) {
      const { target, until } = f["dependency-unresolved"];
      return `Waits until ${target} is ${untilLabel(until)}.`;
    }
    if ("capacity-full" in f) {
      const { running, cap: max } = f["capacity-full"];
      return `The running cap is full (${running} of ${max}).`;
    }
    if ("doc-not-approved" in f)
      return `${docLabel(f["doc-not-approved"].doc)} is not approved yet.`;
    if ("round-cap-reached" in f)
      return `${stageLabel(f["round-cap-reached"].stage)} reached its round cap.`;
    return assertNever(f, "Not allowed");
  }
  switch (f) {
    case "title-invalid":
      return "The title is not valid.";
    case "description-missing":
      return "Needs a description.";
    case "agent-missing":
      return "Needs an agent.";
    case "model-missing":
      return "Needs a model.";
    case "quote-required":
      return "Needs your quote.";
    case "assignee-required":
      return "Needs an assignee. Assign it first, or ask the foreman to start it.";
    case "branch-missing":
      return "No branch recorded yet.";
    case "head-missing":
      return "No push recorded yet.";
    case "report-missing":
      return "No review report yet.";
    case "verdict-not-changes-requested":
      return "The report did not ask for changes.";
    case "verdict-not-pass":
      return "The verdict is not a pass.";
    case "no-code-fail":
      return "No FAIL is a code defect.";
    case "code-review-skipped":
      return "Code Review is skipped.";
    case "head-unchanged":
      return "Nothing pushed since the last round.";
    case "cases-not-reviewed":
      return "QA cases are not reviewed yet.";
    case "run-not-on-head":
      return "The QA run is not on the current head.";
    case "case-not-passed":
      return "A QA case has not passed.";
    case "reason-required":
      return "Needs a reason.";
    case "not-merged":
      return "Not merged yet.";
    case "cleanup-pending":
      return "Cleanup is still running.";
    case "assignment-not-ended":
      return "The assignment is still open.";
    case "assignment-not-done":
      return "The assignment did not end as done.";
    case "stages-not-skipped":
      return "Only when Code Review, QA and PR are skipped.";
    case "superseded-by-invalid":
      return "The superseding item is not valid.";
    case "pr-ref-missing":
      return "Needs a PR reference.";
    case "ci-not-green":
      return "CI is not green.";
    case "conflict":
      return "The PR has a merge conflict.";
    case "verdict-not-approved":
      return "The PR is not approved.";
    case "merge-permission-missing":
      return "Needs your merge permission.";
    default:
      return assertNever(f, "Not allowed");
  }
}

export function targetHint(to: Status, needs: Needs): string {
  switch (to) {
    case "draft":
      return "Reopens scope";
    case "planned":
    case "specifying":
    case "in-progress":
    case "code-review":
    case "qa":
    case "pr":
    case "done":
    case "abandoned":
      if (needs.reason) return "Asks for a reason";
      return needs.confirmDrop || needs.override || needs.quote || needs.supersededBy || needs.prRef
        ? "Asks to confirm"
        : "";
    default:
      return assertNever(to, "");
  }
}
