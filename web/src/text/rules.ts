import type {
  Action,
  ChatRefusal,
  Field,
  ItemType,
  ItemView,
  Needs,
  PreFailure,
  Role,
  RowId,
  RuleError,
  Stage,
  Status,
  TextField,
} from "../api";
import { hhmm } from "../time";
import {
  docLabel,
  gateLabel,
  idSeg,
  joinSegs,
  type Seg,
  STAGES,
  segsText,
  stageLabel,
  stagesOf,
  statusLabel,
} from "./labels";
import { assertNever } from "./never";

/** `item: null`: the item is unknown (entry-moves path); `skips` then come from the board entry. `limit`: a limit write. `cancel`: a cancel-start-request. `row`: the refused row of a precondition report. */
export type RuleCtx = {
  item?: ItemView | null;
  row?: RowId;
  skips?: readonly Stage[];
  limit?: true;
  cancel?: true;
};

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
    case "edit-priority":
      return "change the priority";
    case "edit-size":
      return "change the size";
    case "edit-category":
      return "change the category";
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
    case "decide-doc":
      return "decide on a doc";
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
    case "spec-dag":
      return "run the spec DAG";
    case "spec-dag-override":
      return "override a DAG cap";
    case "edit-charter":
      return "edit the charter";
    case "add-ruling":
      return "add a ruling";
    case "retire-ruling":
      return "retire a ruling";
    case "edit-context":
      return "change context";
    case "record-dispatch":
      return "record a dispatch";
    case "record-pr":
      return "record the PR";
    case "request-merge":
      return "request the merge";
    case "record-merge-refused":
      return "record a refused merge";
    case "declare-qa":
      return "declare QA";
    case "record-spike-report":
      return "record the Spike report";
    case "accept-spike":
      return "accept the Spike report";
    case "set-listen-addrs":
      return "change network access";
    case "set-cards-per-column":
      return "change cards per column";
    case "set-role-agent":
      return "set the agent of a role";
    case "handle-message":
      return "handle a message";
    case "pause-agents":
      return "pause or resume agents";
    case "record-closed":
      return "record the pull request state";
    case "wait":
      return "record a wait";
    case "record-nudge":
      return "wake an agent";
    case "record-wait-end":
      return "end a wait";
    case "chat":
      return "use Help chats";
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
    case "machine":
      return "Machine";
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
    case "needs-qa":
      return "QA";
    case "priority":
      return "Priority";
    case "size":
      return "Size";
    case "category":
      return "Category";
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
      return "system";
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

export function ruleSegs(e: RuleError, ctx: RuleCtx = {}, fallback = "Not allowed"): Seg[] {
  if (typeof e === "object") {
    if ("unknown-item" in e) return ["No item ", idSeg(e["unknown-item"]), "."];
    if ("unknown-dependency" in e)
      return ["No dependency on ", idSeg(e["unknown-dependency"]), "."];
    if ("dependency-cycle" in e)
      return [
        "That creates a dependency cycle: ",
        ...joinSegs(
          e["dependency-cycle"].path.map((id) => [idSeg(id)]),
          " → ",
        ),
        ".",
      ];
    if ("stale-head" in e) {
      const head = e["stale-head"].head;
      return ["The branch moved past ", idSeg(head, head.slice(0, 7)), "."];
    }
    if ("duplicate-dispatch" in e)
      return ["Dispatch ", idSeg(e["duplicate-dispatch"].dispatch), " is already recorded."];
    if ("preconditions" in e)
      return preFailureSegs(e.preconditions.primary, { ...ctx, row: e.preconditions.row });
  }
  return [ruleText(e, ctx, fallback)];
}

/** Help chat refusals: the same words as the service's text (Help chats 1, section 3). */
function chatRefusalText(c: ChatRefusal, fallback: string): string {
  switch (c.code) {
    case "turn-runs":
      return "An answer is running. You can stop it.";
    case "no-turn":
      return "No answer is running.";
    case "not-repeatable":
      return "Only the newest question can be asked again, and only after it stopped or got no answer.";
    case "late":
      return "This answer is over. Ask a new question.";
    case "not-archived":
      return "Archive the chat before you delete it.";
    case "help-not-ready":
      return "Help isn't ready. Run: pernix chat setup";
    case "agent-unusable":
      return `Help can't run on this agent: ${c.reason}.`;
    case "orca-unreachable":
      return "Pernix can't reach Orca. Open Orca and try again.";
    case "windows":
      return "Help doesn't work on Windows yet.";
    case "bad-source":
      return c.reason;
    case "read-only":
      return "Help can't do this. Only the person can.";
    default:
      return assertNever(c, fallback);
  }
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
        return "Already assigned";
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
        return ctx.cancel ? "No start request to cancel" : "Nothing is held.";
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
      case "human-word-required":
        return "You set this value: an agent changes it only with your words quoted.";
      case "quote-on-agent-start":
        return "Only a start for you takes a quote.";
      case "experts-who":
        return "Only the human or the foreman can change experts. Ask the foreman.";
      case "expert-assign-who":
        return "Only the human or the foreman can assign experts. Ask the foreman.";
      case "expert-removed":
        return "This expert was removed. Pick another one.";
      case "expert-item-closed":
        return "This item is closed. Its experts can't be changed.";
      case "part-not-on-item":
        return "This item has no such part. Pick another one.";
      case "category-required":
        return "The foreman names a category: Feature, Bug, NFR or Chore.";
      case "line-count-required":
        return "Needs the file's line count.";
      case "wait-for-nothing":
        return "Say who or what you wait for.";
      case "wait-time-passed":
        return "The time has passed.";
      case "head-required":
        return "Name the head you reviewed.";
      case "unknown-case":
        return "That QA case doesn't exist.";
      case "case-passed":
        return "That case already passed.";
      case "qa-by-declaration":
        return "A Task's QA follows its declaration, and a Task can't skip every stage. Use a Spike.";
      case "no-test-cases":
        return "This item has no test cases: its QA is skipped or not declared.";
      default:
        return assertNever(e, fallback);
    }
  }
  if ("invalid-transition" in e) {
    const { ty, from, to } = e["invalid-transition"];
    // Without the item's skips, "Only after" could name a stage it skips.
    const s = ctx.item === null ? ctx.skips : (ctx.item?.skips ?? []);
    const p = s ? previous(ty, to, s) : null;
    return p ? `Only after ${statusLabel(p)}` : `Not from ${statusLabel(from)}`;
  }
  if ("actor-not-allowed" in e) {
    const v = e["actor-not-allowed"];
    if (v.action === "start")
      return v.role === "H" ? "Only the foreman starts workers" : "Only you can request a start";
    if (v.action === "override" && ctx.limit) return "Only you or the foreman can change the limit";
    // Spec and Task only: a Spike's Done (T15) also allows its assignee.
    if (
      typeof v.action === "object" &&
      v.action.move === "done" &&
      ctx.item &&
      ctx.item.type !== "spike"
    )
      // A merged PR counts as linked: only a PR closed unmerged gets the no-PR text.
      return ctx.item.pr && ctx.item.pr.closedAt === undefined
        ? "Only the foreman or the human can move an item to Done."
        : "Only the human, or the foreman on the human's word, can close an item without a pull request.";
    return `${cap(roleText(v.role))} may not ${actionText(v.action)}.`;
  }
  if ("expert-already-assigned" in e)
    return `"${e["expert-already-assigned"].name}" is already assigned to this item. Change it instead.`;
  if ("expert-not-assigned" in e)
    return `"${e["expert-not-assigned"].name}" is not assigned to this item any more.`;
  if ("human-only" in e) return `Only you may ${actionText(e["human-only"].action)}.`;
  if ("field-locked" in e) {
    const { field, status } = e["field-locked"];
    return `${fieldLabel(field)} is locked in ${statusLabel(status)}.`;
  }
  if ("preconditions" in e)
    return preFailureText(e.preconditions.primary, { ...ctx, row: e.preconditions.row });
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
  if ("doc-hash-mismatch" in e)
    return `${docLabel(e["doc-hash-mismatch"].doc)} changed since you read it.`;
  if ("doc-order" in e) {
    const { doc, needs } = e["doc-order"];
    return `${docLabel(doc)} needs ${docLabel(needs)} approved first.`;
  }
  if ("doc-decision-open" in e) {
    const { item, doc, by } = e["doc-decision-open"];
    return `${docLabel(doc)} waits for a decision: ${docLabel(by)} changed after it was approved. Decide with: pernix doc decide ${item} ${doc} --fits|--matters --reason <why>`;
  }
  if ("wait-too-long" in e) return `At most 4 hours ahead: ${hhmm(e["wait-too-long"].latest)}.`;
  if ("wait-not-active" in e) return `The item is ${statusLabel(e["wait-not-active"].status)}.`;
  if ("no-doc-decision" in e)
    return `No decision is open on ${docLabel(e["no-doc-decision"].doc)}.`;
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
  if (
    "unknown-item" in e ||
    "unknown-dependency" in e ||
    "dependency-cycle" in e ||
    "stale-head" in e ||
    "duplicate-dispatch" in e
  )
    return segsText(ruleSegs(e, ctx, fallback));
  if ("unknown-thread" in e) return "That thread doesn't exist.";
  if ("unknown-note" in e) return "That note doesn't exist.";
  if ("unknown-attachment" in e) return "That file doesn't exist.";
  if ("doc-not-approved" in e) return `${docLabel(e["doc-not-approved"].doc)} is not approved yet.`;
  if ("wrong-stage" in e) {
    const { action, status } = e["wrong-stage"];
    return `Can't ${actionText(action)} in ${statusLabel(status)}.`;
  }
  if ("no-open-assignment" in e) {
    const { action } = e["no-open-assignment"];
    // A start is refused so only in Specifying and In Progress, where an agent's session can be linked.
    const link =
      action === "start" && ctx.item && ctx.item.assignee !== "human"
        ? " Link its session with pernix item dispatched."
        : "";
    return `Can't ${actionText(action)} without an open assignment.${link}`;
  }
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
  if ("task-only" in e) return `Only Task items can ${actionText(e["task-only"].action)}.`;
  if ("cases-invalid" in e)
    return `Test cases break the case grammar at line ${e["cases-invalid"].line}.`;
  if ("case-mismatch" in e)
    return `${e["case-mismatch"].case} is unknown, repeated or missing in this run.`;
  if ("doc-not-allowed" in e)
    return `${docLabel(e["doc-not-allowed"].doc)} does not apply to this item type.`;
  if ("size-not-allowed" in e) {
    const sizes: Record<ItemType, string> = {
      task: "A Task is always Tiny.",
      spec: "A Spec is Small, Medium or Large.",
      spike: "A Spike is Tiny, Small, Medium or Large.",
    };
    return sizes[e["size-not-allowed"].ty];
  }
  if ("message" in e) {
    const c = e.message.code;
    switch (c) {
      case "done":
        return "This message is already done.";
      case "question-open":
        return "A question is still open: wait for the answer.";
      case "no-question":
        return "There is no open question to answer.";
      default:
        return assertNever(c, fallback);
    }
  }
  if ("model-not-known" in e)
    return `Model name not known on this computer yet: ${e["model-not-known"].token}`;
  if ("chat" in e) return chatRefusalText(e.chat, fallback);
  // A listen, consult or Form help refusal's daemon message is its text (listen-addresses DD7,
  // experts, assist-agent D6).
  if ("dag" in e || "listen" in e || "consult" in e || "ai-help" in e || "own-model" in e)
    return fallback;
  if ("project-paused" in e || "project-already-paused" in e || "project-not-paused" in e)
    return fallback;
  return assertNever(e, fallback);
}

/** The number of the item's linked pull request while it is open, else null. */
function openPr(item: ItemView): number | null {
  const pr = item.pr;
  return pr && pr.merged === null && pr.closedAt === undefined ? pr.number : null;
}

export function preFailureSegs(f: PreFailure, ctx: RuleCtx = {}): Seg[] {
  if (typeof f === "object" && "dependency-unresolved" in f)
    return ["Waits until ", idSeg(f["dependency-unresolved"].target), " is Done."];
  return [preFailureText(f, ctx)];
}

export function preFailureText(f: PreFailure, ctx: RuleCtx = {}): string {
  if (typeof f === "object") {
    if ("dependency-unresolved" in f) return segsText(preFailureSegs(f, ctx));
    if ("capacity-full" in f) {
      const { running, cap: max } = f["capacity-full"];
      return `In-progress item limit reached (${running}/${max}).`;
    }
    if ("doc-not-approved" in f)
      return `${docLabel(f["doc-not-approved"].doc)} is not approved yet.`;
    if ("round-cap-reached" in f)
      return `${stageLabel(f["round-cap-reached"].stage)} reached its round cap.`;
    if ("dag-incomplete" in f) {
      const { open, total } = f["dag-incomplete"];
      const dag = ctx.item?.dag;
      const c = (dag?.coords ?? [])
        .filter((d) => !d.removed && d.state !== "approved")
        .map((d) => d.coord);
      return c.length
        ? `DAG tasks not approved: ${c.join(", ")} (${open} of ${total}).`
        : `${open} of ${total} DAG tasks are not approved yet.`;
    }
    if ("own-model" in f) return "Not allowed";
    return assertNever(f, "Not allowed");
  }
  switch (f) {
    case "title-invalid":
      return "The title is not valid.";
    case "description-missing":
      return "Needs a description.";
    case "agent-missing":
      return "Choose an agent.";
    case "model-missing":
      return "Choose a model.";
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
    case "pr-linked": {
      const n = ctx.item ? openPr(ctx.item) : null;
      return n === null
        ? "Not merged yet."
        : `Pull request #${n} is still open. The item closes after its merge.`;
    }
    // Done without a pull request (T19) says what to do; T14 and T15 keep the short texts.
    case "cleanup-pending":
      return ctx.row === "T19"
        ? "The work folder of an agent is not cleaned up yet. The foreman removes it, or records it as kept, first."
        : "Cleanup is still running.";
    case "assignment-not-ended":
      return ctx.row === "T19"
        ? "An agent still works on this item. Move it back to Planned to end that work, or wait."
        : "The assignment is still open.";
    case "assignment-not-done":
      return "The assignment did not end as done.";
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
    case "verdict-stale":
      return "The PR verdict is for an older head.";
    case "merge-not-requested":
      return "No merge requested yet.";
    case "qa-undeclared":
      return "Declare QA first: Needs QA or No QA.";
    case "spike-report-missing":
      return "No Spike report yet.";
    case "spike-not-accepted":
      return "The Spike report is not accepted yet.";
    case "follow-up-missing":
      return "Needs a follow-up item, or a reason for none.";
    case "review-not-on-head":
      return "The passed review round is not on the current head.";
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
      if (needs.assignee) return "Asks the foreman to start it";
      if (needs.reason) return "Asks for a reason";
      return needs.confirmDrop || needs.override || needs.quote || needs.supersededBy || needs.prRef
        ? "Asks to confirm"
        : "";
    default:
      return assertNever(to, "");
  }
}
