import type { DocKind, FlagReason, ItemView, Pre } from "../api";
import { isGone } from "../assign/model";
import { KINDS } from "../board/Card";
import { targetsOf } from "../move/flow";
import { canRestart, docNeeded } from "../text/flags";
import { docLabel, docName } from "../text/labels";
import { asks } from "../threads/model";
import { RECONNECT, titleOf } from "../threads/title";
import { terminalWaits } from "./chips";
import { actionsFor, humanActions, startAction, terminal } from "./Header";

export type Doing = {
  id:
    | "thread"
    | "review"
    | "merge"
    | "restart"
    | "start"
    | "agent"
    | "planned"
    | "system"
    | "move"
    | "edit"
    | "pr"
    | "revoke"
    | "override"
    | "drop"
    | "restore";
  label: string;
  doc?: DocKind;
  thread?: string;
  disabled?: string;
  /** What the action does, on an enabled entry. */
  helper?: string;
};

export type Waiting = {
  what: "thread" | "doc" | "merge" | "terminal";
  since: number;
  text: string;
  action?: Doing;
};

export type MainOpts = {
  canMove: boolean;
  planned: boolean;
  held: string | undefined;
  offline: string | undefined;
};

export type Main = {
  main: Doing | null;
  waiting: Waiting[];
  menu: { steps: Doing[]; item: Doing[]; rare: Doing[] };
};

const DROP_HELP = "To start again from Planned. The branch and any open pull request stay.";
const RESTART: FlagReason[] = ["dispatch-failed", "dispatch-lost", "no-heartbeat"];

const missingFor = (v: ItemView): readonly Pre[] => {
  const t =
    v.status === "draft" && v.writable ? targetsOf(v).find((x) => x.to === "planned") : undefined;
  return t?.kind === "rejected" ? (t.missing ?? []) : [];
};

function waitingOf(v: ItemView, merge: boolean): Waiting[] {
  // An item can be abandoned with open threads and docs: nothing waits on it any more.
  if (terminal(v)) return [];
  const out: Waiting[] = [];
  for (const t of v.threads) {
    const p = asks(t);
    if (p)
      out.push({
        what: "thread",
        since: p.at,
        text: titleOf(t),
        action: { id: "thread", label: "Open thread", thread: t.id },
      });
  }
  KINDS.forEach((d, i) => {
    const s = v.docs?.[i];
    if (s?.gate === "pending-review" && !v.autoApprove.includes(d) && docNeeded(d, v))
      out.push({
        what: "doc",
        since: s.submittedAt ?? 0,
        text: docLabel(d),
        action: { id: "review", label: `Review ${docName(d)}`, doc: d },
      });
  });
  if (merge)
    out.push({
      what: "merge",
      since: v.flags.find((f) => f.reason === "merge-permission")?.raisedAt ?? 0,
      text: "The pull request",
      action: { id: "merge", label: "Approve merge" },
    });
  for (const w of terminalWaits(v)) out.push({ what: "terminal", ...w });
  return out;
}

export function mainAction(v: ItemView, o: MainOpts): Main {
  const start = startAction(v);
  const has = actionsFor(v, o.canMove, o.planned, missingFor(v));
  const h = humanActions(v);
  const waiting = waitingOf(v, h.merge).sort((a, b) => a.since - b.since);
  const ciAuth = v.flags.some((f) => f.reason === "ci-auth");

  const restartDo: Doing | null =
    start === "restart"
      ? { id: "restart", label: "Request restart", disabled: o.held ?? o.offline }
      : null;
  const startDo: Doing | null =
    start === "start" ? { id: "start", label: "Start", disabled: o.held ?? o.offline } : null;
  const agentDo: Doing | null = has.includes("agent")
    ? { id: "agent", label: "Choose agent" }
    : null;
  const plannedDo: Doing | null = has.includes("planned")
    ? { id: "planned", label: "Move to Planned" }
    : null;
  const systemDo: Doing | null = h.openSystem ? { id: "system", label: "Open system" } : null;
  const reviewDos: Doing[] = h.review
    .filter((d) => !waiting.some((w) => w.action?.doc === d))
    .map((d) => ({ id: "review", label: `Review ${docName(d)}`, doc: d }));

  const main: Doing | null =
    waiting.find((w) => w.action)?.action ??
    (start === "restart" && !o.held ? restartDo : null) ??
    (ciAuth ? systemDo : null) ??
    agentDo ??
    plannedDo ??
    (start === "start" && !o.held ? startDo : null);

  const steps = [restartDo, startDo, agentDo, plannedDo, systemDo, ...reviewDos].filter(
    (d): d is Doing => d !== null && d !== main,
  );

  const item: Doing[] = [];
  if (has.includes("move")) item.push({ id: "move", label: "Move to…" });
  if (has.includes("edit")) item.push({ id: "edit", label: "Edit" });
  if (has.includes("pr")) item.push({ id: "pr", label: "Open PR" });

  const rare: Doing[] = [];
  if (h.revoke) rare.push({ id: "revoke", label: "Take back merge approval" });
  if (h.cap || h.dag) rare.push({ id: "override", label: "Override" });
  if (
    !terminal(v) &&
    !v.pr?.merged &&
    (isGone(v) || v.flags.some((f) => RESTART.includes(f.reason)))
  )
    rare.push({
      id: "drop",
      label: "Drop assignment",
      disabled: o.canMove ? undefined : (o.offline ?? RECONNECT),
      helper: canRestart(v.status) ? undefined : DROP_HELP,
    });
  if (h.restore) rare.push({ id: "restore", label: "Restore sealed version", disabled: o.offline });

  return { main, waiting, menu: { steps, item, rare } };
}
