import type { Footprint as Fp } from "../api";
import { footprintRows, rateText } from "./footprint";

export function Footprint({ f }: { f: Fp | undefined }) {
  if (!f) return null;
  const rate = rateText(f);
  return (
    <section class="px-sys__fp" aria-label="Footprint">
      <p class="px-sys__eyebrow">Footprint</p>
      <dl class="px-sys__fprows">
        {footprintRows(f).map((r) => (
          <div key={r.k} class="px-sys__fprow">
            <dt>{r.k}</dt>
            <dd class={r.over ? "px-sys__v--warn" : undefined}>
              {r.v}
              {r.over && ` · ${r.over}`}
            </dd>
          </div>
        ))}
      </dl>
      {rate && <p class="px-sys__fprate">{rate}</p>}
    </section>
  );
}
