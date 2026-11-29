import type { DocGate } from "../api";

/** R, D and T pips for a Spec's docs, always in that order (03.1); `label` is the spoken summary. */
export function DocPips({
  gates,
  label,
}: {
  gates: readonly [DocGate, DocGate, DocGate];
  label: string;
}) {
  return (
    <span class="px-pips" role="img" aria-label={label}>
      {gates.map((g, i) => (
        <span key={"RDT"[i]} class={`px-pip px-pip--${g}`} data-i={"RDT"[i]} aria-hidden="true" />
      ))}
    </span>
  );
}
