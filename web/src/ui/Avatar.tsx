/** Agents with a logo in /agents/ (03.2); any other agent gets its initial. */
export const LOGOS = new Set(["claude", "opencode", "antigravity"]);

export function Avatar({
  name,
  size = "md",
  agent,
  empty,
}: {
  name: string;
  size?: "sm" | "md";
  agent?: string;
  empty?: boolean;
}) {
  const cls = `px-avatar px-avatar--${size}`;
  if (empty) return <span class={`${cls} px-avatar--empty`} aria-hidden="true" />;
  if (agent === undefined)
    return (
      <span class={cls} role="img" aria-label={name}>
        {name.charAt(0).toUpperCase()}
      </span>
    );
  // opencode is a monochrome mark masked in CSS so it follows ink in both themes.
  if (agent === "opencode")
    return (
      <span class={`${cls} px-avatar--agent px-avatar--opencode`} role="img" aria-label={name} />
    );
  if (LOGOS.has(agent))
    return <img class={`${cls} px-avatar--agent`} src={`/agents/${agent}.png`} alt={name} />;
  return (
    <span
      class={`${cls} px-avatar--agent px-avatar--${agent === "codex" ? "codex" : "other"}`}
      role="img"
      aria-label={name}
    >
      {agent.charAt(0).toUpperCase()}
    </span>
  );
}
