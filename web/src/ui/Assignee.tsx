import type { AssigneeView, LivenessState } from "../api";
import { Avatar, LOGOS } from "./Avatar";

export function Assignee({
  assignee,
  full,
  live,
}: {
  assignee: AssigneeView;
  full?: boolean;
  live?: LivenessState;
}) {
  const size = full ? "md" : "sm";
  let avatar = <Avatar name="" size={size} empty />;
  let name = "Unassigned";
  let detail: string | undefined;
  if (assignee === "human") {
    avatar = <Avatar name="You" size={size} />;
    name = "You";
  } else if (assignee !== "none") {
    const { agent, model, handle } = assignee.agent;
    avatar = <Avatar name={agent} size={size} agent={agent} />;
    // A logo already names the agent, so it shows the model only.
    name = LOGOS.has(agent) ? model : `${agent} · ${model}`;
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
          {detail && <span class="px-assignee__detail">{detail}</span>}
        </span>
      ) : (
        <span class="px-assignee__name">{name}</span>
      )}
      {dot && <span class="px-sr-only">{live}</span>}
    </span>
  );
}
