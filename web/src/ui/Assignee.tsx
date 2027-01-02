import type { ComponentChildren } from "preact";
import type { AssigneeView, LivenessState } from "../api";
import { agentLabel, modelLabel } from "../text/labels";
import { Avatar, LOGOS, logoFor } from "./Avatar";
import { EffortIcon, LEVELS } from "./EffortIcon";

/** Who an agent tag shows: an agent (the foreman's agent when `foreman`), the human, or nobody. */
export type Who = { agent: string; model?: string | null; foreman?: boolean } | "human" | null;
export type AgentState = LivenessState | "planned" | "loading";

const LIVE = new Set<AgentState>(["working", "idle", "blocked", "gone"]);

/** The visible name (D3): a logo shows the model only, a letter tile agent and model. */
export function whoVisible(who: Who): string {
  if (who === null) return "No agent";
  if (who === "human") return "You";
  if (who.foreman) return "Foreman";
  const name = agentLabel(who.agent);
  const model = modelLabel(who.agent, who.model);
  if (LOGOS.has(logoFor(who.agent))) return model;
  return model === name ? name : `${name} · ${model}`;
}

/** The name for hover and screen readers (D5), e.g. "Foreman, Claude, Opus 5.5, effort high, working". */
export function whoTip(who: Who, effort?: string | null, state?: AgentState): string {
  const parts: string[] = [];
  if (who === null || who === "human") {
    parts.push(whoVisible(who));
  } else {
    if (who.foreman) parts.push("Foreman");
    const name = agentLabel(who.agent);
    const model = modelLabel(who.agent, who.model);
    parts.push(name);
    if (model !== name) parts.push(model);
  }
  if (effort) parts.push(LEVELS.includes(effort) ? `effort ${effort}` : effort);
  if (state && state !== "unknown") parts.push(state);
  return parts.join(", ");
}

function Effort({ level }: { level: string }) {
  if (!LEVELS.includes(level)) return <span class="px-agent__word">{level}</span>;
  return (
    <span class="px-agent__effort" title={`Effort ${level}`} data-tip={`Effort ${level}`}>
      <EffortIcon level={level} />
    </span>
  );
}

/** E1: an agent, the human, or no agent, as a logo tile with its name, effort and state. */
export function AgentTag({
  who,
  size = "sm",
  effort,
  state,
  faded,
  handle,
}: {
  who: Who;
  size?: "sm" | "md";
  effort?: string | null;
  state?: AgentState;
  /** The look of `planned` without its word: an agent that is gone. */
  faded?: boolean;
  handle?: ComponentChildren;
}) {
  const md = size === "md";
  const loading = state === "loading";
  const tip = loading ? "Loading" : whoTip(who, effort, state);
  const visible = whoVisible(who);
  const name = who && who !== "human" ? agentLabel(who.agent) : null;
  const second = md && name && visible !== name && !visible.startsWith(`${name} · `) ? name : null;
  const live = state && LIVE.has(state) ? state : undefined;
  const tile =
    who === null ? (
      <Avatar name="" size={size} empty />
    ) : who === "human" ? (
      <Avatar name="You" size={size} />
    ) : (
      <Avatar name={name ?? ""} size={size} agent={logoFor(who.agent)} />
    );
  return (
    <span
      class={`px-agent px-agent--${size}${state ? ` px-agent--${state}` : ""}${faded ? " px-agent--planned" : ""}`}
      title={tip}
      data-tip={tip}
    >
      <span class="px-agent__tile" aria-hidden="true">
        {loading ? <span class={`px-avatar px-avatar--${size} px-avatar--loading`} /> : tile}
        {live && <span class={`px-agent__dot px-agent__dot--${live}`} />}
      </span>
      <span class="px-agent__text">
        <span class="px-agent__lines" aria-hidden="true">
          {loading ? (
            Array.from({ length: md ? 2 : 1 }, (_, i) => <span key={i} class="px-agent__bar" />)
          ) : (
            <>
              <span class="px-agent__line">
                <span class="px-agent__name">{visible}</span>
                {effort && <Effort level={effort} />}
              </span>
              {second && <span class="px-agent__agent">{second}</span>}
            </>
          )}
        </span>
        {md && handle && <span class="px-agent__handle">{handle}</span>}
      </span>
      <span class="px-sr-only">{tip}</span>
    </span>
  );
}

/** The assignee view of an item as an agent tag: `none` is no agent, `full` is md. */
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
  const who: Who = assignee === "none" ? null : assignee === "human" ? "human" : assignee.agent;
  const handle = term && typeof assignee === "object" ? term(assignee.agent.handle) : undefined;
  return <AgentTag who={who} size={full ? "md" : "sm"} state={live} handle={handle} />;
}
