import type { ComponentChildren } from "preact";
import type { ItemView } from "../api";
import { actorText, channelText, opSegs } from "../text/history";
import { hhmm } from "../time";
import { Segs } from "../ui/TermLink";
import { Who } from "../ui/Who";
import { Panel } from "./kv";

export { Panel };

const DAY = { day: "numeric", month: "short" } as const;

export const dayText = (ms: number) => new Date(ms).toLocaleDateString("en-GB", DAY);
export function whenText(ms: number, now: number): string {
  const d = new Date(ms);
  return d.toDateString() === new Date(now).toDateString() ? hhmm(ms) : dayText(ms);
}

/** D4: API order reversed, never re-sorted by `at`. */
export function HistoryList({
  view,
  now,
  limit,
  title = "History",
  meta,
}: {
  view: ItemView;
  now: number;
  limit?: number;
  title?: string;
  meta?: ComponentChildren;
}) {
  // The closed fact and the outcome row are internal: the status row says it (it_a420aa4cb8).
  const shown = view.history.filter(
    (h) =>
      !(
        typeof h.op === "object" &&
        ("pr-closed" in h.op || ("outcome" in h.op && h.op.outcome === "closed-without-pr"))
      ),
  );
  const rows = shown.slice().reverse().slice(0, limit);
  return (
    <Panel title={title} meta={meta}>
      <ol class="px-hist">
        {rows.map((h, i) => {
          const ch = channelText(h.channel);
          return (
            <li key={`${h.id.key}:${h.id.group}:${i}`} class="px-hist__row">
              <span class="px-hist__time">{whenText(h.at, now)}</span>
              <span class="px-hist__text">
                <span class="px-hist__op">
                  <Segs segs={opSegs(h.op, view)} />
                </span>
                <span class="px-hist__who">
                  <Who a={h.actor} text={actorText} />
                  {ch && ` · ${ch}`}
                </span>
              </span>
            </li>
          );
        })}
      </ol>
    </Panel>
  );
}
