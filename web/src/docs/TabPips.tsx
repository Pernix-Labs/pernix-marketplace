import type { ItemView } from "../api";
import { KINDS } from "../board/Card";
import { Link } from "../router";
import { docLabel, gateLabel } from "../text/labels";
import { kindsOf } from "./kinds";

export function DocTabPips({ view }: { view: ItemView }) {
  if (!view.docs) return null;
  return (
    <>
      {kindsOf(view).map((k) => {
        const i = KINDS.indexOf(k);
        const gate = view.docs?.[i]?.gate ?? "missing";
        return (
          <Link
            key={k}
            href={`/items/${view.id}/docs?doc=${k}`}
            class="px-tabs__pip"
            aria-label={`${docLabel(k)}, ${gateLabel(gate).toLowerCase()}`}
          >
            <span class={`px-pip px-pip--${gate}`} aria-hidden="true">
              {"RDCT"[i]}
            </span>
          </Link>
        );
      })}
    </>
  );
}
