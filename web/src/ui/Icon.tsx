import { ICONS, type IconName } from "./icons";

export function Icon({ name }: { name: IconName }) {
  const { d, filled } = ICONS[name];
  return (
    <svg class="px-icon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      {filled ? (
        <path d={d} fill="currentColor" />
      ) : (
        <path
          d={d}
          fill="none"
          stroke="currentColor"
          stroke-width="1.5"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      )}
    </svg>
  );
}
