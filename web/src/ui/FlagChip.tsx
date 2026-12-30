import type { ComponentChildren } from "preact";
import type { Flag, FlagKind } from "../api";
import { Link } from "../router";
import { Icon } from "./Icon";

/** Where the "Waiting on you" chip goes: the thread of the oldest `waiting-human` flag, if that flag is a thread turn; else null (chip keeps today's behaviour). */
export function waitHref(id: string, flags: readonly Flag[]): string | null {
  let first: Flag | null = null;
  for (const f of flags)
    if (f.kind === "waiting-human" && (!first || f.raisedAt < first.raisedAt)) first = f;
  const r = first?.reason;
  return typeof r === "object" && "thread-turn" in r
    ? `/items/${id}/threads?thread=${r["thread-turn"]}`
    : null;
}

export const Info = ({ text }: { text: string }) => (
  <button type="button" class="px-info" data-tip={text} aria-label={`Reason: ${text}`}>
    <Icon name="info" />
  </button>
);

export function FlagChip({
  kind,
  label,
  age,
  href,
  info,
  tail,
}: {
  kind: FlagKind | "quiet";
  label: string;
  age: string;
  href?: string | null;
  /** What the chip leaves out, behind an "i" at its end. */
  info?: string;
  tail?: ComponentChildren;
}) {
  const body = [
    <span key="d" class="px-flag__dot" aria-hidden="true" />,
    label,
    age && (
      <span key="a" class="px-flag__age">
        {age}
      </span>
    ),
    tail ?? (info && <Info key="i" text={info} />),
  ];
  if (!href) return <span class={`px-flag px-flag--${kind}`}>{body}</span>;
  return (
    <Link
      class={`px-flag px-flag--${kind} px-flag--link`}
      href={href}
      draggable={false}
      aria-label={`${label.trim()} ${age.trim()}, open the thread that waits for your reply`}
    >
      {body}
    </Link>
  );
}
