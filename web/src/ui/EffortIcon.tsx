export const LEVELS: string[] = ["low", "medium", "high", "xhigh", "max"];
const TALL = [6, 8, 11, 13, 16];

export function EffortIcon({ level }: { level: string }) {
  const n = LEVELS.indexOf(level) + 1;
  const d = TALL.map((h, i) => `M${6 * i} 16v-${i < n ? h : 2}h4V16z`).join("");
  return (
    <svg viewBox="0 0 28 16" width="28" height="16" aria-hidden="true" focusable="false">
      <path fill="currentColor" d={d} />
    </svg>
  );
}
