export function CountBadge({
  count,
  tone = "neutral",
}: {
  count: number;
  tone?: "neutral" | "accent" | "alert";
}) {
  return <span class={`px-badge px-badge--${tone}`}>{count}</span>;
}
