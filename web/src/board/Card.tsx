import { Component } from "preact";
import type {
  AgentWait,
  BoardEntry,
  DocGate,
  DocKind,
  Flag,
  FlagKind,
  LivenessState,
  Standing,
  StartAgent,
  Until,
  WaitKind,
  WaitRole,
} from "../api";
import { LinkTip } from "../item/LinkTip";
import { Link } from "../router";
import {
  agentLabel,
  cap,
  categoryLabel,
  docLabel,
  flagLabel,
  gateLabel,
  isReplaced,
  modelLabel,
  priorityLabel,
  quietLabel,
  reasonLabel,
  sizeLabel,
  statusText,
  typeLabel,
} from "../text/labels";
import { ROLE_NAMES } from "../text/roles";
import { age, hhmm } from "../time";
import { type AgentState, AgentTag, type Who as AgentWho } from "../ui/Assignee";
import { Copyable } from "../ui/Copyable";
import { FlagChip, waitHref } from "../ui/FlagChip";
import { StatusChip } from "../ui/StatusChip";
import { cardKeyDown, prefetch } from "./drag";
import { entryAssigned } from "./filters";
import { EffortIcon, LEVELS, LineIcon, SizeIcon } from "./glyphs";

export const MOVE_HINT_ID = "px-move-hint";
export const ICONS_HINT_ID = "px-icons-hint";

// FlagKind declaration order is severity order (R2.2).
const SEVERITY = Object.keys({
  tampered: 0,
  attention: 1,
  "waiting-human": 2,
  "waiting-foreman": 3,
  blocked: 4,
  paused: 5,
} satisfies Record<FlagKind, number>) as readonly FlagKind[];
/** The one doc order; `ItemView.docs` is indexed by it. */
export const KINDS = [
  "requirements",
  "design",
  "test-cases",
  "tasks",
] as const satisfies readonly DocKind[];
const EDGE: readonly FlagKind[] = ["tampered", "attention", "waiting-human"];

export type CardProps = {
  entry: BoardEntry;
  sig: string;
  now: number;
  depTitles?: Record<string, string>;
};

const GATE: Record<Until, string> = { start: "Start", implement: "In Progress", merge: "Merge" };

export type DepFacts = { own: boolean; merged: boolean; notDone: boolean };

export function depInfo(
  d: { target: string; until: Until; abandoned: boolean },
  f: DepFacts,
  title?: string,
): string {
  const subject = title ?? "It";
  if (d.abandoned)
    return `${subject} was abandoned.${f.own && !(d.until === "merge" && f.merged) ? " Remove or replace this dependency." : ""}`;
  if (d.until === "merge" && f.notDone) return `${subject} is not Done.`;
  return `${title ? `${title}. ` : ""}${GATE[d.until]} waits until it is Done.`;
}

export function depTip(info: string, titled: boolean): string {
  return !titled && info.startsWith("It ") ? info.slice(2) : `: ${info}`;
}

const depOf = (f: Flag) =>
  typeof f.reason === "object" && "dependency" in f.reason ? f.reason.dependency : null;

export function depTitles(
  e: BoardEntry,
  titles: ReadonlyMap<string, string>,
): Record<string, string> {
  const out: Record<string, string> = {};
  for (const f of e.flags) {
    const t = depOf(f)?.target;
    const title = t && titles.get(t);
    if (t && title !== undefined) out[t] = title;
  }
  return out;
}

/** A flag as shown: `look` is its chip class: `quiet` when no red is due (`quietLabel`), `attention` for a late foreman. */
export type ShownFlag = Flag & { look: FlagKind | "quiet"; label: string };
// A quiet `attention` flag ranks after the human's waits, a late foreman before them: the loud ones come first.
const rank = (f: ShownFlag) =>
  f.look === "quiet"
    ? SEVERITY.indexOf("waiting-human") + 0.5
    : SEVERITY.indexOf(f.look) + (f.look === f.kind ? 0 : 0.5);

export const sortedFlags = (
  flags: readonly Flag[],
  assigned: boolean,
  late?: boolean,
): ShownFlag[] =>
  flags
    .map((f): ShownFlag => {
      const quiet = quietLabel(f, assigned);
      const look = late && f.kind === "waiting-foreman" ? "attention" : f.kind;
      return {
        ...f,
        look: quiet === null ? look : "quiet",
        label: quiet ?? reasonLabel(f.reason) ?? flagLabel(f.kind),
      };
    })
    .sort((a, b) => rank(a) - rank(b));

const QUIET_SHOWN = 5 * 60_000;
/** The grey chip of an item nobody works on: since when, or until when its agent waits. */
export function standingChip(s: Standing | undefined, now: number) {
  const w = s?.wait;
  if (w)
    return w.what === "foreman"
      ? null
      : { label: "Waits until", age: hhmm(w.until), info: cap(w.what) };
  return s?.quietSince !== undefined && now - s.quietSince >= QUIET_SHOWN
    ? { label: "Inactive for", age: age(s.quietSince, now) }
    : null;
}

export function stoppedInfo({ reason: r }: Flag, agent?: string | null): string | undefined {
  if (typeof r !== "object" || !("agent-stopped" in r)) return undefined;
  const { woken } = r["agent-stopped"];
  return woken === undefined
    ? `Never woken: Pernix can't wake ${agent ? agentLabel(agent) : "this agent"}.`
    : `Woken at ${hhmm(woken)}, without a result.`;
}

type Tip = { text: string; tip: string };
// The spoken name keeps the word ("Size Large"); the tooltip shows only the value.
const valueTip = (word: string, value: string): Tip => ({ text: `${word} ${value}`, tip: value });

type Mark = { letter: string; gate: DocGate; kind: DocKind; tip: string };
type Who = {
  cls: "planned" | "started" | "missing" | "human";
  tag: AgentWho;
  state: AgentState | undefined;
  faded?: boolean;
  short: string;
  agentSpoken: string | null;
  tip: string | null;
  dot: LivenessState | null;
};

const WAITS_FOR: Record<WaitKind, string> = {
  trust: "you to trust the folder",
  permission: "your permission",
  "sign-in": "you to sign in",
  other: "your answer",
};
/** Role names of waits and start lines: the same words, plus the roles that have no settings row. */
export const WAIT_ROLE_NAMES: Record<WaitRole, string> = {
  ...ROLE_NAMES,
  expert: "Expert",
  worker: "Worker",
};
/** D19, D22: "Architect waits for your permission"; an expert by its name. */
export const waitText = (w: AgentWait) =>
  `${(w.role === "expert" && w.name) || WAIT_ROLE_NAMES[w.role]} waits for ${WAITS_FOR[w.kind]}`;

const open = (e: BoardEntry) => e.status !== "done" && e.status !== "abandoned";
const gateWord = (g: DocGate) => (g === "pending-review" ? "Waiting for approval" : gateLabel(g));

function whoOf(e: BoardEntry): Who | null {
  const sa: StartAgent | undefined = e.startAgent;
  if (!sa) {
    return e.assignee === "human"
      ? {
          cls: "human",
          tag: "human",
          state: undefined,
          short: "You",
          agentSpoken: null,
          tip: null,
          dot: null,
        }
      : null;
  }
  if (sa.state === "missing") {
    const hint =
      sa.agent === null
        ? "No agent chosen for the next start. Choose one on the item page."
        : `Orca does not list ${agentLabel(sa.agent)}. Choose another agent on the item page.`;
    return {
      cls: "missing",
      tag: null,
      state: undefined,
      short: "No agent",
      agentSpoken: null,
      tip: hint,
      dot: null,
    };
  }
  const agent = sa.agent ?? "";
  const model = sa.model && sa.model !== "default" ? sa.model : null;
  const gone = e.standing?.red?.reason === "no-agent";
  const planned = sa.state === "planned" && !gone;
  const live =
    !planned && !gone && open(e) && e.liveness && e.liveness !== "unknown" ? e.liveness : null;
  return {
    cls: planned ? "planned" : "started",
    tag: { agent, model },
    state: planned ? "planned" : (live ?? undefined),
    faded: gone,
    short: model ? modelLabel(agent, model) : agentLabel(agent),
    agentSpoken: model ? agentLabel(agent) : null,
    tip: null,
    dot: live,
  };
}

function marksOf(e: BoardEntry): Mark[] {
  if (!e.gates) return [];
  const all = e.gates.map((gate, i) => ({
    letter: "RDCT"[i],
    gate,
    kind: KINDS[i],
  }));
  const skipQa = e.skips?.includes("qa") ?? false;
  const shown =
    e.type === "spec" ? all : e.type === "task" ? all.filter((m) => m.letter === "C") : [];
  const list = shown
    .filter((m) => !(skipQa && m.letter === "C"))
    .map((m) => ({ ...m, tip: `${docLabel(m.kind)}: ${gateWord(m.gate)}` }));
  return list.every((m) => m.gate === "missing") ? [] : list;
}

function view(e: BoardEntry, now: number, titles: Record<string, string>) {
  const terminal = !open(e);
  const replaced = isReplaced(e.status, e.outcome);
  const assigned = entryAssigned(e);
  const red = e.standing?.red;
  // The card has one place for `attention`: a grey reason gives way to the red one.
  const raised = red ? e.flags.map((f) => (quietLabel(f, assigned) === null ? f : red)) : e.flags;
  const flags = sortedFlags(raised, assigned, e.standing?.foremanLate);
  const priority = e.priority ? valueTip("Priority", priorityLabel(e.priority)) : null;
  const size = e.size ? valueTip("Size", sizeLabel(e.size)) : null;
  const category = e.category ? valueTip("Category", categoryLabel(e.category)) : null;
  const effort = e.startAgent?.effort ?? null;
  const who = whoOf(e);
  const marks = marksOf(e);
  const edge = flags.find((f) => EDGE.includes(f.look as FlagKind));
  const movable = e.writable && !terminal;
  return {
    terminal,
    replaced,
    movable,
    edge: edge?.look ?? null,
    flags: flags.map((f) => {
      const d = depOf(f);
      const title = d && titles[d.target];
      return {
        kind: f.look,
        label: d ? "Blocked by" : f.label,
        age: age(f.raisedAt, now),
        href: f.kind === "waiting-human" ? waitHref(e.id, e.flags) : null,
        tip: f.kind === "waiting-human" && e.wait ? waitText(e.wait) : undefined,
        info: stoppedInfo(f, e.startAgent?.agent ?? e.agent),
        dep: d && {
          id: d.target,
          // shortcut: BoardEntry has no PR state, so the card cannot see closing(v) (status "pr" and pr.merged, web/src/text/flags.ts): `merged` is false here, so a merged item reads "Merge waits until it is Done." where the item page reads "X is not Done."; upgrade when the board entry carries `pr`.
          text: depTip(
            depInfo(
              d,
              { own: e.writable, merged: false, notDone: !!e.skips?.includes("pr") },
              title || undefined,
            ),
            !!title,
          ),
          spoken: title ? `${d.target}, ${title}` : d.target,
        },
      };
    }),
    still: standingChip(e.standing, now),
    priority,
    size,
    category,
    effort,
    effortTip: effort ? valueTip("Effort", effort) : null,
    who,
    marks,
  };
}

/** Spoken name. Tooltips show the bare value; this keeps the word, e.g. "Size Large" (R6.7). */
export function cardName(e: BoardEntry, now: number, titles: Record<string, string> = {}): string {
  if (e.error !== null) return `${e.id}, Can't read this item`;
  const v = view(e, now, titles);
  const who = v.who;
  const bare = v.effort && !LEVELS.includes(v.effort) ? v.effort : null;
  return [
    e.id,
    typeLabel(e.type),
    v.priority?.text,
    v.size?.text,
    v.category?.text,
    e.title,
    ...v.flags.flatMap((f) => [`${f.label} ${f.age}`, f.dep ? f.dep.spoken : f.info]),
    v.still && `${v.still.label} ${v.still.age}`,
    v.still?.info,
    v.replaced && "Replaced",
    who?.short,
    bare,
    who?.cls === "planned" && "not started yet",
    who?.agentSpoken,
    v.effortTip?.text,
    who?.dot,
    ...v.marks.map((m) => m.tip),
    !v.replaced && statusText(e.status, e.outcome),
  ]
    .filter(Boolean)
    .join(", ");
}

function CardView({ entry: e, now, depTitles: titles = {} }: CardProps) {
  const href = `/items/${e.id}`;
  if (e.error !== null)
    return (
      <article class="px-card px-card--error">
        <span class="px-card__top">
          <Copyable text={e.id}>
            <span class="px-card__id">{e.id}</span>
          </Copyable>
        </span>
        <Link
          href={href}
          class="px-card__link"
          draggable={false}
          aria-label={cardName(e, now)}
          onPointerEnter={prefetch}
          onFocus={prefetch}
        >
          <span class="px-card__title">Can't read this item</span>
          <span class="px-card__err">{e.error}</span>
        </Link>
      </article>
    );
  const v = view(e, now, titles);
  const cls = [
    "px-card",
    v.terminal || !e.writable ? "px-card--readonly" : "px-card--movable",
    v.terminal && "px-card--ended",
    v.edge && `px-card--${v.edge}`,
  ]
    .filter(Boolean)
    .join(" ");
  const who = v.who;
  return (
    <article
      class={cls}
      data-id={e.id}
      data-status={e.status}
      onKeyDown={v.movable ? cardKeyDown : undefined}
    >
      <span class="px-card__top">
        <span class="px-glyph px-glyph--type" data-tip={typeLabel(e.type)} aria-hidden="true">
          <LineIcon name={e.type} />
        </span>
        <Copyable text={e.id}>
          <span class="px-card__id">{e.id}</span>
        </Copyable>
        {(v.priority || v.size || v.category) && (
          <span class="px-card__icons">
            {v.priority && e.priority && (
              <span
                class={`px-glyph px-glyph--${e.priority}`}
                data-tip={v.priority.tip}
                aria-hidden="true"
              >
                <LineIcon name={e.priority} />
              </span>
            )}
            {v.size && e.size && (
              <span class="px-glyph px-glyph--size" data-tip={v.size.tip} aria-hidden="true">
                <SizeIcon size={e.size} />
              </span>
            )}
            {v.category && e.category && (
              <span
                class="px-glyph px-glyph--category"
                data-tip={v.category.tip}
                aria-hidden="true"
              >
                <LineIcon name={e.category} />
              </span>
            )}
          </span>
        )}
      </span>
      <Link
        href={href}
        class="px-card__link"
        draggable={false}
        aria-label={cardName(e, now, titles)}
        aria-describedby={v.movable ? MOVE_HINT_ID : ICONS_HINT_ID}
        onPointerEnter={prefetch}
        onFocus={prefetch}
      >
        <span class="px-card__title">{e.title}</span>
      </Link>
      {/* Outside the card link so the chip can be a link of its own; the card link's name already says all of this. */}
      {(v.flags.length > 0 || v.still || v.replaced) && (
        <span class="px-card__flags">
          {v.flags.map((f) =>
            f.href ? (
              <span key={f.label} data-tip={f.tip}>
                <FlagChip kind={f.kind} label={f.label} age={f.age} href={f.href} />
              </span>
            ) : f.dep ? (
              <span key={f.dep.id}>
                <FlagChip
                  kind={f.kind}
                  label={f.label}
                  age={f.age}
                  tail={<LinkTip id={f.dep.id} text={f.dep.text} />}
                />
              </span>
            ) : (
              <span key={f.label} aria-hidden={f.info ? undefined : "true"} data-tip={f.tip}>
                <FlagChip kind={f.kind} label={f.label} age={f.age} info={f.info} />
              </span>
            ),
          )}
          {v.still && (
            <span aria-hidden={v.still.info ? undefined : "true"}>
              <FlagChip kind="quiet" {...v.still} />
            </span>
          )}
          {v.replaced && (
            <span aria-hidden="true">
              <StatusChip status={e.status} label="Replaced" />
            </span>
          )}
        </span>
      )}
      {(who || v.marks.length > 0) && (
        <span class="px-card__foot" aria-hidden="true">
          {who && (
            <span class="px-card__agent">
              {who.cls === "missing" ? (
                <>
                  <span class="px-who px-who--missing" data-tip={who.tip}>
                    <span class="px-who__av" aria-hidden="true" />
                    <span class="px-who__name">{who.short}</span>
                  </span>
                  {v.effort &&
                    (LEVELS.includes(v.effort) ? (
                      <span
                        class="px-glyph px-glyph--effort"
                        data-tip={v.effortTip?.tip}
                        aria-hidden="true"
                      >
                        <EffortIcon level={v.effort} />
                      </span>
                    ) : (
                      <span class="px-who__eff" data-tip={v.effortTip?.tip}>
                        {v.effort}
                      </span>
                    ))}
                </>
              ) : (
                <AgentTag
                  who={who.tag}
                  size="sm"
                  effort={v.effort}
                  state={who.state}
                  faded={who.faded}
                />
              )}
            </span>
          )}
          {v.marks.length > 0 && (
            <span class="px-pips">
              {v.marks.map((m) => (
                <span
                  key={m.letter}
                  class={`px-pip px-pip--${m.gate}`}
                  data-i={m.letter}
                  data-tip={m.tip}
                  aria-hidden="true"
                />
              ))}
            </span>
          )}
        </span>
      )}
    </article>
  );
}

// DS14 memo without preact/compat.
export class Card extends Component<CardProps> {
  shouldComponentUpdate(n: CardProps) {
    return n.sig !== this.props.sig || n.now !== this.props.now;
  }
  render() {
    return <CardView {...this.props} />;
  }
}
