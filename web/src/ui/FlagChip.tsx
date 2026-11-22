import type { FlagKind } from "../api";

export function FlagChip({ kind, label, age }: { kind: FlagKind; label: string; age: string }) {
  return (
    <span class={`px-flag px-flag--${kind}`}>
      <span class="px-flag__dot" aria-hidden="true" />
      {label}
      <span class="px-flag__age">{age}</span>
    </span>
  );
}
