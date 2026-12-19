import { Component, Fragment } from "preact";
import type { BoardEntry, DocKind, FlagKind } from "../api";
import { Link } from "../router";
import {
  categoryLabel,
  docLabel,
  flagLabel,
  gateLabel,
  isReplaced,
  priorityLabel,
  sizeLabel,
  statusText,
  typeLabel,
} from "../text/labels";
import { age } from "../time";
import { Assignee, assigneeName } from "../ui/Assignee";
import { Copyable } from "../ui/Copyable";
import { DocPips } from "../ui/DocPips";
import { FlagChip } from "../ui/FlagChip";
import { Icon } from "../ui/Icon";
import { StatusChip } from "../ui/StatusChip";
import { TypeChip } from "../ui/TypeChip";
import { cardKeyDown, prefetch } from "./drag";

export const MOVE_HINT_ID = "px-move-hint";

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

export type CardProps = {
  entry: BoardEntry;
  sig: string;
  /** 0 for cards without flags so they skip the minute tick. */
  now: number;
};

export const sortedFlags = (e: Pick<BoardEntry, "flags">) =>
  [...e.flags].sort((a, b) => SEVERITY.indexOf(a.kind) - SEVERITY.indexOf(b.kind));

/** Chips: category word alone, then "Priority X", "Size X"; missing value, no text (R8.3, R8.4). `named` adds "Category" for cardName. */
const valueTexts = (
  e: Pick<BoardEntry, "category" | "priority" | "size">,
  named = false,
): string[] =>
  [
    e.category && (named ? `Category ${categoryLabel(e.category)}` : categoryLabel(e.category)),
    e.priority && `Priority ${priorityLabel(e.priority)}`,
    e.size && `Size ${sizeLabel(e.size)}`,
  ].filter((t): t is string => !!t);

const pips = (e: BoardEntry) =>
  e.type === "spec" && e.gates
    ? e.gates.map((g, i) => `${docLabel(KINDS[i])} ${gateLabel(g)}`).join(", ")
    : "";

/** Visible text in reading order (WCAG 2.5.3), then status and liveness (R14.1). */
export function cardName(e: BoardEntry, now: number): string {
  if (e.error !== null) return `${e.id}, Can't read this item`;
  return [
    e.id,
    typeLabel(e.type),
    e.title,
    ...valueTexts(e, true),
    ...sortedFlags(e).map((f) => `${flagLabel(f.kind)} ${age(f.raisedAt, now)}`),
    assigneeName(e.assignee),
    pips(e),
    statusText(e.status, e.outcome),
    // The Link's aria-label hides the Assignee's sr-only state word (R14.1, DV11).
    e.liveness !== "unknown" && e.liveness,
  ]
    .filter(Boolean)
    .join(", ");
}

function CardView({ entry: e, now }: CardProps) {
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
  const terminal = e.status === "done" || e.status === "abandoned";
  const replaced = isReplaced(e.status, e.outcome);
  const flags = sortedFlags(e);
  const values = valueTexts(e);
  const movable = e.writable && !terminal;
  return (
    <article
      class={
        terminal ? "px-card px-card--readonly" : movable ? "px-card px-card--movable" : "px-card"
      }
      data-id={e.id}
      data-status={e.status}
      onKeyDown={movable ? cardKeyDown : undefined}
    >
      {/* The {" "} text nodes split words for name-vs-text checks; flex layout drops them. */}
      <span class="px-card__top">
        <Copyable text={e.id}>
          <span class="px-card__id">{e.id}</span>
        </Copyable>{" "}
        {terminal && e.seal === "match" && <Icon name="seal" />}
        <TypeChip type={e.type} label={typeLabel(e.type)} />
        {replaced && <StatusChip status={e.status} label="Replaced" />}
      </span>
      <Link
        href={href}
        class="px-card__link"
        draggable={false}
        aria-label={cardName(e, now)}
        aria-describedby={movable ? MOVE_HINT_ID : undefined}
        onPointerEnter={prefetch}
        onFocus={prefetch}
      >
        <span class="px-card__title">{e.title}</span>{" "}
        {(values.length > 0 || flags.length > 0) && (
          <span class="px-card__flags">
            {values.map((t) => (
              <Fragment key={t}>
                <span class="px-type">{t}</span>{" "}
              </Fragment>
            ))}
            {flags.map((f) => (
              <FlagChip
                key={f.kind}
                kind={f.kind}
                label={`${flagLabel(f.kind)} `}
                age={`${age(f.raisedAt, now)} `}
              />
            ))}
          </span>
        )}{" "}
        <span class="px-card__foot">
          <Assignee assignee={e.assignee} live={e.liveness} />
          {e.type === "spec" && e.gates && <DocPips gates={e.gates} label={pips(e)} />}
        </span>
      </Link>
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
