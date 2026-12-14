import type { ComponentChildren } from "preact";
import type { AssigneeView, LivenessState } from "../api";
import { Avatar, LOGOS } from "./Avatar";
import { TermLink } from "./TermLink";

/** The assignee's visible text; board cards speak it too. */
export function assigneeName(a: AssigneeView) {
  if (a === "human") return "You";
  if (a === "none") return "Unassigned";
  const { agent, model } = a.agent;
  // A logo already names the agent, so it shows the model only.
  return LOGOS.has(agent) ? model : `${agent} · ${model}`;
}

export function Assignee({
  assignee,
  full,
  live,
  term,
}: {
  assignee: AssigneeView;
  full?: boolean;
  live?: LivenessState;
  term?: (handle: string) => ComponentChildren;
}) {
  const size = full ? "md" : "sm";
  let avatar = <Avatar name="" size={size} empty />;
  const name = assigneeName(assignee);
  let detail: string | undefined;
  if (assignee === "human") {
    avatar = <Avatar name="You" size={size} />;
  } else if (assignee !== "none") {
    const { agent, handle } = assignee.agent;
    avatar = <Avatar name={agent} size={size} agent={agent} />;
    detail = handle;
  }
  const none = assignee === "none" ? " px-assignee--none" : "";
  const dot = live && live !== "unknown";
  return (
    <span class={`px-assignee px-assignee--${full ? "full" : "compact"}${none}`}>
      <span class="px-assignee__avatar" aria-hidden="true">
        {avatar}
        {dot && <span class={`px-assignee__dot px-assignee__dot--${live}`} />}
      </span>
      {full ? (
        <span class="px-assignee__text">
          <span class="px-assignee__name">{name}</span>
          {detail && (
            <span class="px-assignee__detail">
              {term ? term(detail) : <TermLink handle={detail} />}
            </span>
          )}
        </span>
      ) : (
        <span class="px-assignee__name">{name}</span>
      )}
      {dot && <span class="px-sr-only">{live}</span>}
    </span>
  );
}
