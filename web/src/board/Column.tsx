import type { Ref } from "preact";
import { useState } from "preact/hooks";
import type { BoardEntry, Status } from "../api";
import { useStore } from "../store";
import { statusLabel } from "../text/labels";
import { Button } from "../ui/Button";
import { Card } from "./Card";
import { columnState, highlight } from "./drag";

export const FIRST_PAGE = 4;

export type ColumnProps = {
  status: Status;
  ids: string[];
  byId: Map<string, { entry: BoardEntry; sig: string }>;
  now: number;
  filtered: boolean;
  mobile?: boolean;
  colRef?: Ref<HTMLElement>;
};

export function Column({ status, ids, byId, now, filtered, mobile, colRef }: ColumnProps) {
  const [all, setAll] = useState(false);
  const label = statusLabel(status);
  const shown = all ? ids : ids.slice(0, FIRST_PAGE);
  const more = ids.length - shown.length;
  const drop = columnState(useStore(highlight), status);
  const cls = !drop ? "px-col" : `px-col px-col--${drop.kind === "allowed" ? "accept" : "reject"}`;
  return (
    <section ref={colRef} class={cls} data-status={status}>
      {!mobile && (
        <h2 class="px-col__head">
          <span class={`px-dot px-dot--${status}`} aria-hidden="true" />
          <span class="px-col__name">{label}</span>
          <span class="px-col__count">{ids.length}</span>
        </h2>
      )}
      {drop && <div class="px-col__drop">{drop.text}</div>}
      <ol class="px-col__cards" aria-label={`${label}, ${ids.length} items`}>
        {shown.map((id) => {
          const c = byId.get(id);
          return (
            c && (
              <li key={id}>
                <Card entry={c.entry} sig={c.sig} now={c.entry.flags.length > 0 ? now : 0} />
              </li>
            )
          );
        })}
      </ol>
      {ids.length === 0 && !filtered && (
        <div class="px-col__empty">
          <span class="px-col__empty-title">No items</span>
          <span class="px-col__empty-body">Nothing in {label}.</span>
        </div>
      )}
      {more > 0 && (
        <Button
          variant="ghost"
          size={mobile ? "touch" : "sm"}
          class="px-col__more"
          onClick={() => setAll(true)}
        >
          Show {more} more
        </Button>
      )}
    </section>
  );
}
