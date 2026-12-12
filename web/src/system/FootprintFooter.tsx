import type { Footprint as Fp } from "../api";
import { footprintRows } from "./footprint";

export function Footprint({ f }: { f: Fp | undefined }) {
  if (!f) return null;
  return (
    <section class="px-sys__fp" aria-label="Footprint">
      <p class="px-sys__eyebrow">Footprint</p>
      <dl class="px-sys__fprows">
        {footprintRows(f).map((r) => (
          <div key={r.k} class="px-sys__fprow">
            <dt>{r.k}</dt>
            <dd>{r.v}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}
