import type { ComponentChildren } from "preact";
import type { ItemView } from "../api";
import { actorText, channelText, opText } from "../text/history";
import { Panel } from "./kv";

export { Panel };

const DAY = { day: "numeric", month: "short" } as const;
const HM = { hour: "2-digit", minute: "2-digit", hour12: false } as const;

export const dayText = (ms: number) => new Date(ms).toLocaleDateString("en-GB", DAY);
export const dayTimeText = (ms: number) =>
  `${dayText(ms)} ${new Date(ms).toLocaleTimeString("en-GB", HM)}`;
export function whenText(ms: number, now: number): string {
  const d = new Date(ms);
  return d.toDateString() === new Date(now).toDateString()
    ? d.toLocaleTimeString("en-GB", HM)
    : dayText(ms);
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
  const rows = view.history.slice().reverse().slice(0, limit);
  return (
    <Panel title={title} meta={meta}>
      <ol class="px-hist">
        {rows.map((h, i) => {
          const ch = channelText(h.channel);
          return (
            <li key={`${h.id.key}:${h.id.group}:${i}`} class="px-hist__row">
              <span class="px-hist__time">{whenText(h.at, now)}</span>
              <span class="px-hist__text">
                <span class="px-hist__op">{opText(h.op, view)}</span>
                <span class="px-hist__who">
                  {ch ? `${actorText(h.actor)} · ${ch}` : actorText(h.actor)}
                </span>
              </span>
            </li>
          );
        })}
      </ol>
    </Panel>
  );
}
