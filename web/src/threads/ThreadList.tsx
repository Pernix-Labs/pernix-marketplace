import type { ItemView } from "../api";
import { Link } from "../router";
import { useStore } from "../store";
import { actorText } from "../text/history";
import { age } from "../time";
import { FlagChip } from "../ui/FlagChip";
import { Who } from "../ui/Who";
import { excerpt, sortThreads, turnOf } from "./model";
import { ThreadName } from "./ThreadName";
import { postsText } from "./text";
import { marks, unreadThread } from "./unread";

export function ThreadList({ view, open, now }: { view: ItemView; open?: string; now: number }) {
  useStore(marks);
  return (
    <ul class="px-tlist">
      {sortThreads(view.threads).map((t) => {
        const turn = turnOf(t, view.flags);
        const ex = excerpt(t);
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
            <div class="px-tlist__row">
              <Link
                class="px-tlist__link"
                href={`/items/${view.id}/threads?thread=${t.id}`}
                aria-current={t.id === open ? "true" : undefined}
              >
                <span class="px-tlist__title">
                  <ThreadName t={t} />
                </span>
                {unreadThread(view.id, t) && <span class="px-sr-only">Unread</span>}
              </Link>
              {ex && (
                <span class="px-tlist__excerpt">
                  <span class="px-tlist__by">
                    <Who a={ex.by} text={actorText} />
                  </span>
                  <span class="px-tlist__text">{ex.text}</span>
                </span>
              )}
              {unreadThread(view.id, t) && <span class="px-tlist__unread" aria-hidden="true" />}
              <span class="px-tlist__meta">
                {postsText(t.posts.length)}
                {t.state !== "open" && <span class="px-tlist__resolved">Resolved</span>}
                {flag && (
                  <FlagChip kind={flag.kind} label="Waiting on you" age={age(flag.raisedAt, now)} />
                )}
              </span>
            </div>
          </li>
        );
      })}
    </ul>
  );
}
