import type { ComponentChildren } from "preact";
import type { RulingView } from "../api";
import { Link } from "../router";
import { Copyable } from "../ui/Copyable";
import { Segs } from "../ui/TermLink";
import { Who } from "../ui/Who";
import { dayTime, sourceText, whoText } from "./text";

export function Rulings({
  rulings,
  add,
  retire,
}: {
  rulings: RulingView[];
  add?: ComponentChildren;
  retire?: (r: RulingView) => ComponentChildren;
}) {
  return (
    <section class="px-proj__card" aria-labelledby="px-proj-rulings">
      <h2 id="px-proj-rulings" class="px-proj__title">
        Standing rulings
      </h2>
      {rulings.length ? (
        <ul class="px-proj__rows">
          {rulings.map((r) => (
            <li key={r.id} class="px-proj__row">
              <blockquote class="px-proj__quote">{r.quote}</blockquote>
              <p class="px-proj__meta">
                <Who a={r.by} text={whoText} />
                {` · ${dayTime(r.given)} · `}
                <Segs segs={sourceText(r)} />
                {r.item && (
                  <>
                    {" · "}
                    <Copyable text={r.item}>
                      <Link href={`/items/${encodeURIComponent(r.item)}`}>{r.item}</Link>
                    </Copyable>
                  </>
                )}
              </p>
              {retire?.(r)}
            </li>
          ))}
        </ul>
      ) : (
        <p class="px-proj__meta">No standing rulings yet.</p>
      )}
      {add}
    </section>
  );
}
