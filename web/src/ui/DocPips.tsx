import type { DocGate } from "../api";

/** R, D, C (test cases) and T pips for a Spec's docs, always in that order (03.1); `label` is the spoken summary. */
export function DocPips({ gates, label }: { gates: readonly DocGate[]; label: string }) {
  return (
    <span class="px-pips" role="img" aria-label={label}>
      {gates.map((g, i) => (
        <span key={"RDCT"[i]} class={`px-pip px-pip--${g}`} data-i={"RDCT"[i]} aria-hidden="true" />
      ))}
    </span>
  );
}
