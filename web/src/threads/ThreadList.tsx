import type { ItemView } from "../api";
import { Link } from "../router";
import { useStore } from "../store";
import { age } from "../time";
import { FlagChip } from "../ui/FlagChip";
import { excerpt, sortThreads, titleOf, turnOf } from "./model";
import { postsText } from "./text";
import { marks, unreadThread } from "./unread";

export function ThreadList({ view, open, now }: { view: ItemView; open?: string; now: number }) {
  useStore(marks);
  return (
    <ul class="px-tlist">
      {sortThreads(view.threads).map((t) => {
        const turn = turnOf(t, view.flags);
        const flag =
          turn === "you" &&
          view.flags.find(
            (f) =>
              typeof f.reason === "object" &&
              "thread-turn" in f.reason &&
              f.reason["thread-turn"] === t.id,
          );
        return (
          <li key={t.id}>
            <Link
              class="px-tlist__row"
              href={`/items/${view.id}/threads?thread=${t.id}`}
              aria-current={t.id === open ? "true" : undefined}
            >
              <span class="px-tlist__title">{titleOf(t)}</span>
              <span class="px-tlist__excerpt">{excerpt(t)}</span>
              <span class="px-tlist__meta">
                {unreadThread(view.id, t) && (
                  <span class="px-tlist__unread">
                    <span class="px-sr-only">Unread</span>
                  </span>
                )}
                {postsText(t.posts.length)}
                {t.state !== "open" && <span class="px-tlist__resolved">Resolved</span>}
                {flag && (
                  <FlagChip kind={flag.kind} label="Waiting on you" age={age(flag.raisedAt, now)} />
                )}
              </span>
            </Link>
          </li>
        );
      })}
    </ul>
  );
}
