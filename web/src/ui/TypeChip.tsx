import type { ItemType } from "../api";

export function TypeChip({ type, label }: { type: ItemType; label: string }) {
  return <span class={`px-type px-type--${type}`}>{label}</span>;
}
