export function Avatar({ name, size = "md" }: { name: string; size?: "sm" | "md" }) {
  return (
    <span class={`px-avatar px-avatar--${size}`} role="img" aria-label={name}>
      {name.charAt(0).toUpperCase()}
    </span>
  );
}
