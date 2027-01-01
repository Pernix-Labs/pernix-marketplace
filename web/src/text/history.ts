import type {
  ActorRef,
  ActorView,
  Assignee,
  Channel,
  Ci,
  EndReason,
  ItemPart,
  ItemView,
  Nudge,
  Op,
  PrVerdict,
  RedCause,
  Verdict,
  WaitKind,
} from "../api";
import { WAIT_ROLE_NAMES } from "../board/Card";
import { lwwLine } from "../item/lww";
import { hhmm } from "../time";
import {
  agentLabel,
  agentModel,
  categoryLabel,
  docLabel,
  effortLabel,
  idSeg,
  NOT_SET,
  priorityLabel,
  type Seg,
  segsText,
  sizeLabel,
  stageLabel,
  statusLabel,
  typeLabel,
} from "./labels";
import { assertNever } from "./never";
import { roleAgentText } from "./roles";

export function actorText(a: ActorView): string {
  return typeof a === "object" ? `${actorName(a)} · ${a.agent.handle}` : actorName(a);
}

/** The actor's name without its handle: the Created row shows it beside the time (D19). */
export function actorName(a: ActorView): string {
  if (typeof a === "object") {
    const { agent, model, foreman } = a.agent;
    return foreman ? "Foreman" : agentModel(agent, model);
  }
  switch (a) {
    case "human":
      return "you";
    case "system":
      return "system";
    default:
      return assertNever(a, String(a));
  }
}

export function channelText(c: Channel): string {
  switch (c) {
    case "ui":
      return "in the UI";
    case "cli-human":
    case "cli-terminal":
      return "in the CLI";
    case "system":
    case "unknown":
      return "";
    default:
      return assertNever(c, "");
  }
}

export function endReasonText(r: EndReason): string {
  switch (r) {
    case "done":
      return "finished";
    case "dropped":
      return "was dropped";
    case "failed":
      return "failed";
    case "superseded":
      return "was superseded";
    default:
      return assertNever(r, "ended");
  }
}

/** Inside a sentence: the foreman reads "the foreman" (R4.4). */
function who(a: ActorView | undefined): string {
  if (a === undefined) return "an agent";
  if (typeof a === "object" && a.agent.foreman) return "the foreman";
  return actorName(a);
}

export const refText = (r: ActorRef, item: ItemView) =>
  typeof r === "object" ? who(item.actors[r.agent]) : actorText(r);

function assigneeText(a: Assignee, item: ItemView): string {
  if (a === "none") return "Unassigned";
  return `Assigned ${a === "human" ? "you" : who(item.actors[a.agent])}`;
}

const short = (sha: string) => sha.slice(0, 7);
const list = (xs: string[]) => xs.join(", ") || "None";
const why = (reason: string | null) => (reason ? `: ${reason}` : "");

/** The op lines that show an id or a commit: the code inserts them, so they are the only copyable parts. */
function idLine(op: Op): Seg[] | null {
  if (typeof op === "string") return null;
  if ("outcome" in op && typeof op.outcome === "object")
    return ["Abandoned: superseded by ", idSeg(op.outcome.superseded)];
  if ("dependency-added" in op) {
    const d = op["dependency-added"];
    return ["Depends on ", idSeg(d.target), ` until ${d.until}`];
  }
  if ("dependency-removed" in op)
    return ["Dependency on ", idSeg(op["dependency-removed"].target), " removed"];
  if ("paused" in op) {
    const sha = op.paused.sha;
    return sha ? ["Paused at ", idSeg(sha, short(sha))] : ["Paused"];
  }
  if ("push" in op) return ["Pushed ", idSeg(op.push, short(op.push))];
  if ("merged" in op) return ["Merged ", idSeg(op.merged, short(op.merged))];
  if ("merge-refused" in op) {
    const r = op["merge-refused"];
    return ["Merge of ", idSeg(r.head, short(r.head)), ` refused: ${r.message}`];
  }
  return null;
}

function addedLine(id: string, item: ItemView): Seg[] {
  return ["Added ", item.attachments.find((a) => a.id === id)?.name ?? idSeg(id)];
}

export function opSegs(op: Op, item: ItemView): Seg[] {
  if (typeof op === "object" && "attachment-added" in op)
    return addedLine(op["attachment-added"], item);
  return idLine(op) ?? [opText(op, item)];
}

const NUDGE: Record<Exclude<Nudge["why"], "wait-ended">, string> = {
  quiet: "inactive for 15m",
  "agent-stopped": "agent stopped",
  "cannot-wake": "inactive for 15m, and this agent can't be woken",
  late: "waiting on foreman for 15m",
};

export function opText(op: Op, item: ItemView): string {
  if (typeof op === "string") {
    switch (op) {
      case "merge-granted":
        return "Merge permission granted";
      case "merge-revoked":
        return "Merge permission revoked";
      case "merge-requested":
        return "Merge requested";
      case "cleanup":
        return "Cleanup done";
      default:
        return assertNever(op, "Changed");
    }
  }
  if ("created" in op) return `Created as ${statusLabel(op.created.status)}`;
  if (
    ("outcome" in op && typeof op.outcome === "object") ||
    "dependency-added" in op ||
    "dependency-removed" in op ||
    "paused" in op ||
    "push" in op ||
    "merged" in op ||
    "merge-refused" in op
  )
    return segsText(idLine(op) ?? []);
  if ("status" in op) {
    const { from, to, reason, quote } = op.status;
    const human =
      (to === "abandoned" || to === "done") && quote ? ` · decided by you · quote: “${quote}”` : "";
    const closed =
      to === "done" && item.outcome === "closed-without-pr"
        ? ", closed without a pull request"
        : "";
    return `${statusLabel(from)} → ${statusLabel(to)}${closed}${why(reason)}${human}`;
  }
  if ("outcome" in op) {
    const o = op.outcome;
    // A superseded outcome is an id line above, so an object cannot reach this switch.
    if (typeof o === "object") return segsText(idLine(op) ?? []);
    switch (o) {
      case "dropped":
        return "Abandoned: dropped";
      case "merged":
        return "Done: merged";
      case "report":
        return "Done: report only";
      case "closed-without-pr":
        return "Done: closed without a pull request";
      default:
        return assertNever(o, "Closed");
    }
  }
  if ("assignee" in op) return assigneeText(op.assignee.to, item);
  if ("title" in op) return `Title: ${op.title.to}`;
  if ("description" in op) return "Description edited";
  if ("agent-model" in op) {
    const [agent, model] = op["agent-model"].to;
    return `Agent and model: ${agent ? agentModel(agent, model) : "none"}`;
  }
  if ("effort" in op) {
    const e = op.effort.to;
    return `Effort: ${e ? effortLabel(e) : "none"}`;
  }
  if ("type" in op) return `${typeLabel(op.type.from)} → ${typeLabel(op.type.to)}`;
  if ("skips" in op) return `Skips: ${list(op.skips.to.map(stageLabel))}${why(op.skips.reason)}`;
  if ("auto-approve" in op) {
    const to = op["auto-approve"].to;
    return to === null
      ? "Auto Approve set to Use default"
      : `Auto Approve: ${list(to.map(docLabel))}`;
  }
  if ("auto-merge" in op) {
    const to = op["auto-merge"].to;
    return to === null ? "Auto Merge set to Use default" : `Auto Merge ${to ? "on" : "off"}`;
  }
  if ("attachment-added" in op) {
    return segsText(addedLine(op["attachment-added"], item));
  }
  if ("doc-uploaded" in op) return `${docLabel(op["doc-uploaded"].doc)} uploaded`;
  if ("doc-submitted" in op) return `${docLabel(op["doc-submitted"])} submitted`;
  if ("doc-approved" in op) {
    const { doc, approval } = op["doc-approved"];
    if (approval.by === "system")
      return `${docLabel(doc)} approved (migrated, approver not recorded)`;
    return `${docLabel(doc)} approved by ${approval.by === "human" ? "you" : "the foreman"}`;
  }
  if ("doc-reset" in op) return `${docLabel(op["doc-reset"].doc)} approval reset`;
  if ("doc-outdated" in op) {
    const { doc, by, asked } = op["doc-outdated"];
    return asked
      ? `${docLabel(by)} changed after ${docLabel(doc)} was approved`
      : `${docLabel(doc)} back to draft: ${docLabel(by)} changed`;
  }
  if ("doc-decided" in op) {
    const { doc, fits, reason } = op["doc-decided"];
    return `${docLabel(doc)} decision: ${fits ? "still fits" : "it matters"}${why(reason)}`;
  }
  if ("nudge" in op) {
    const { to, why } = op.nudge;
    if (why === "wait-ended") return "Pernix told the coordinator that its wait ended.";
    return `Pernix ${why === "quiet" || why === "late" ? "woke" : "told"} the ${to}: ${NUDGE[why]}`;
  }
  if ("waits" in op) return `Waits until ${hhmm(op.waits.until)}: ${op.waits.what}`;
  if ("wait-ended" in op)
    return op["wait-ended"].why === "later-turn"
      ? "Wait ended early: the coordinator works again"
      : "Wait ended early: a new coordinator started";
  if ("changes-requested" in op) {
    const d = op["changes-requested"].doc;
    return d ? `Changes requested on ${docLabel(d)}` : "Changes requested";
  }
  if ("note-added" in op) return "Note added";
  if ("note-edited" in op) return "Note edited";
  if ("note-deleted" in op) return "Note deleted";
  if ("thread-opened" in op) return "Thread opened";
  if ("post" in op) return "Posted in a thread";
  if ("thread-resolved" in op) return "Thread resolved";
  if ("thread-reopened" in op) return "Thread reopened";
  if ("assignment-started" in op)
    return `Assigned ${who(item.assignments[op["assignment-started"].index]?.actor)}`;
  if ("assignment-ended" in op) {
    const { index, reason } = op["assignment-ended"];
    const a = item.assignments[index]?.actor;
    return `Assignment of ${typeof a === "object" ? agentLabel(a.agent.agent) : who(a)} ${endReasonText(reason)}`;
  }
  if ("resumed" in op) return "Resumed";
  if ("branch" in op) return `Branch ${op.branch.to}`;
  if ("review-opened" in op) return `Code Review round ${op["review-opened"].round} opened`;
  if ("review-report" in op) {
    const { round, verdict } = op["review-report"];
    return `Code Review round ${round}: ${verdictLabel(verdict)}`;
  }
  if ("qa-cases" in op) return `QA cases recorded: ${op["qa-cases"].paths.length}`;
  if ("qa-case-review" in op) return `QA cases reviewed: ${verdictLabel(op["qa-case-review"])}`;
  if ("qa-run" in op) return "QA run recorded";
  if ("waiver" in op) return "QA case waived";
  if ("pr-opened" in op) return `PR #${op["pr-opened"].number} opened`;
  if ("pr-ci" in op) return `CI ${ciLabel(op["pr-ci"].ci)}`;
  if ("pr-conflict" in op)
    return op["pr-conflict"] ? "PR has a merge conflict" : "PR conflict cleared";
  // The closed fact is internal: HistoryList leaves it out (it_a420aa4cb8).
  if ("pr-closed" in op) return "Pull request state recorded";
  if ("pr-verdict" in op) return `PR verdict: ${prVerdictLabel(op["pr-verdict"])}`;
  if ("override" in op) {
    const { of, reason } = op.override;
    return `Override ${typeof of === "object" ? `${stageLabel(of["round-cap"])} round cap` : "in-progress item limit"}: ${reason}`;
  }
  if ("ruling" in op) return `Ruling: “${op.ruling.quote}”`;
  if ("lww" in op) return lwwLine(op.lww) ?? "Edited on two machines";
  if ("start-requested" in op) {
    const { agent, model, restart } = op["start-requested"];
    return `${restart ? "Restart" : "Start"} requested for ${agentModel(agent, model)}`;
  }
  if ("start-request-cancelled" in op)
    return `Start request cancelled${why(op["start-request-cancelled"].reason)}`;
  if ("dag" in op) return "DAG updated";
  if ("expert-assigned" in op) {
    const { name, part, required } = op["expert-assigned"];
    return `assigned ${name} to ${partLabel(part)}${required ? ", required" : ""}`;
  }
  if ("expert-changed" in op) {
    const { from, fromName, expert, name, part, required, wasRequired } = op["expert-changed"];
    const mark = markText(!!required, !!wasRequired);
    return from === expert
      ? `changed ${name} to ${partLabel(part)}${mark}`
      : `replaced ${fromName} with ${name} on ${partLabel(part)}${mark}`;
  }
  if ("expert-unassigned" in op) return `unassigned ${op["expert-unassigned"].name}`;
  if ("doc-approved-without" in op) {
    const { doc, experts } = op["doc-approved-without"];
    const names = andList(experts.map((e) => e.name));
    return `approved the ${docLabel(doc).toLowerCase()} without an answer from ${names}`;
  }
  if ("start-blocked" in op) {
    const { role, kind, reason, terminal } = op["start-blocked"];
    return `${WAIT_ROLE_NAMES[role]} start failed while waiting for ${waitKindText(kind)}: ${reason} (${terminal})`;
  }
  if ("qa-declared" in op) return `QA declared: ${op["qa-declared"].to ? "Needs QA" : "No QA"}`;
  if ("spike-report" in op) return "Spike report attached";
  if ("spike-accepted" in op) {
    const n = op["spike-accepted"].noFollowUp;
    return `Spike report accepted${n ? `, no follow-up: ${n}` : ""}`;
  }
  if ("priority" in op) {
    const { from, to, quote } = op.priority;
    const q = quote ? `: “${quote}”` : "";
    return `Priority: ${from ? priorityLabel(from) : NOT_SET} → ${priorityLabel(to)}${q}`;
  }
  if ("size" in op) {
    const { from, to } = op.size;
    return `Size: ${from ? sizeLabel(from) : NOT_SET} → ${sizeLabel(to)}`;
  }
  if ("category" in op) {
    const { from, to } = op.category;
    return `Category: ${from ? categoryLabel(from) : NOT_SET} → ${categoryLabel(to)}`;
  }
  if ("role-agent" in op) {
    const { role, to, quote, once } = op["role-agent"];
    const q = quote ? `: “${quote}”` : "";
    return `${once ? "This start's" : "Item"} ${roleAgentText(role, to)}${q}`;
  }
  return assertNever(op, "Changed");
}

/** What an agent waited for, as the History says it (wait-permission D15). */
export function waitKindText(k: WaitKind): string {
  switch (k) {
    case "trust":
      return "trust";
    case "permission":
      return "permission";
    case "sign-in":
      return "sign-in";
    case "other":
      return "an answer";
    default:
      return assertNever(k, "an answer");
  }
}

/** "A", "A and B", "A, B and C". */
export function andList(xs: string[]): string {
  return xs.length < 2 ? xs.join("") : `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}`;
}

/** The mark's change in History (design "Texts"); none when the mark stays. */
function markText(required: boolean, was: boolean): string {
  if (required === was) return "";
  return required ? ", now required" : ", no longer required";
}

/** Part of an expert assignment as the History and lists say it (design "Texts"). */
export function partLabel(p: ItemPart): string {
  switch (p) {
    case "whole":
      return "Whole item";
    case "requirements":
      return "Requirements · Product";
    case "design":
      return "Design · Architect";
    case "test-cases":
      return "Test cases · QA";
    case "tasks":
      return "Tasks · Team lead";
    default:
      return assertNever(p, "Whole item");
  }
}

export function verdictLabel(v: Verdict): string {
  switch (v) {
    case "pass":
      return "Pass";
    case "changes-requested":
      return "Changes requested";
    default:
      return assertNever(v, String(v));
  }
}

export function prVerdictLabel(v: PrVerdict): string {
  switch (v) {
    case "pending":
      return "Pending";
    case "changes":
      return "Changes requested";
    case "approved":
      return "Approved";
    default:
      return assertNever(v, String(v));
  }
}

export function ciLabel(c: Ci): string {
  if (typeof c === "object") return "FAIL";
  switch (c) {
    case "pending":
      return "Running";
    case "green":
      return "PASS";
    default:
      return assertNever(c, String(c));
  }
}

export function redCauseText(r: RedCause): string {
  switch (r) {
    case "own":
      return "The change broke the build.";
    case "infra":
      return "CI infrastructure failed.";
    case "flake":
      return "A flaky test failed.";
    default:
      return assertNever(r, String(r));
  }
}
