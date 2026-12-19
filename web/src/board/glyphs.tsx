import type { Category, ItemType, Priority, Size } from "../api";

const LINE: Record<ItemType | Category | Priority, string> = {
  spec: "M4 2 L9.5 2 L12.5 5 L12.5 14 L4 14 Z M6.5 7.5 L10 7.5 M6.5 10.5 L10 10.5",
  task: "M3 3 L13 3 L13 13 L3 13 Z M5.6 8.2 L7.4 10 L10.6 6.4",
  spike:
    "M6.3 2.2 L6.3 6 L2.9 12.4 A1.1 1.1 0 0 0 3.9 14 L12.1 14 A1.1 1.1 0 0 0 13.1 12.4 L9.7 6 L9.7 2.2 M5 2.2 L11 2.2 M4.7 10 L11.3 10",
  feature: "M14 8 A6 6 0 1 1 2 8 A6 6 0 1 1 14 8 Z M8 5.2 L8 10.8 M5.2 8 L10.8 8",
  bug: "M8 5 C10 5 11 6.4 11 8.8 C11 11.8 9.8 13.6 8 13.6 C6.2 13.6 5 11.8 5 8.8 C5 6.4 6 5 8 5 Z M8 8 L8 13.4 M6.6 5 L5.2 2.6 M9.4 5 L10.8 2.6 M5 9 L2 9 M11 9 L14 9 M5.4 11.6 L3 13.6 M10.6 11.6 L13 13.6 M5.4 6.8 L3 5.2 M10.6 6.8 L13 5.2",
  nfr: "M3.2 12.8 A6.2 6.2 0 1 1 12.8 12.8 M8 9 L10.8 5.8 M7.9 9 L8.1 9",
  chore:
    "M9.9 4.2 A.7 .7 0 0 0 9.9 5.1 L10.9 6.1 A.7 .7 0 0 0 11.8 6.1 L13.9 4 A3.7 3.7 0 0 1 9 8.9 L4.7 13.2 A1.3 1.3 0 0 1 2.8 11.3 L7.1 7 A3.7 3.7 0 0 1 12 2.1 Z",
  low: "M4 6 L8 10 L12 6",
  medium: "M3.5 6 L12.5 6 M3.5 10 L12.5 10",
  high: "M4 10 L8 6 L12 10",
  urgent: "M5 7.8 L8 4.8 L11 7.8 M5 11.4 L8 8.4 L11 11.4",
};

export function LineIcon({ name }: { name: ItemType | Category | Priority }) {
  const urgent = name === "urgent";
  return (
    <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
      {urgent && <rect x="1.5" y="1.5" width="13" height="13" rx="3" fill="currentColor" />}
      <path
        class={urgent ? "px-glyph__knock" : undefined}
        d={LINE[name]}
        fill="none"
        stroke={urgent ? undefined : "currentColor"}
        stroke-width={urgent ? 1.6 : 1.5}
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  );
}

const FILLED = { tiny: 1, small: 2, medium: 3, large: 4 } satisfies Record<Size, number>;
/** Bottom left, bottom right, top left, top right: filled in this order. */
const CELLS = [
  [2, 9],
  [9, 9],
  [2, 2],
  [9, 2],
] as const;

export function SizeIcon({ size }: { size: Size }) {
  const n = FILLED[size];
  return (
    <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
      {CELLS.map(([x, y], i) =>
        i < n ? (
          <rect key={i} x={x} y={y} width="5" height="5" rx="1" fill="currentColor" />
        ) : (
          <rect
            key={i}
            x={x + 0.5}
            y={y + 0.5}
            width="4"
            height="4"
            rx=".6"
            fill="none"
            stroke="currentColor"
          />
        ),
      )}
    </svg>
  );
}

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
