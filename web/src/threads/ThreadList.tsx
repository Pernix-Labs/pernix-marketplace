import type { ItemView } from "../api";
import { Link } from "../router";
import { useStore } from "../store";
import { actorText } from "../text/history";
import { age } from "../time";
import { Copyable } from "../ui/Copyable";
import { FlagChip } from "../ui/FlagChip";
import { Who } from "../ui/Who";
import { excerpt, sortThreads, titleOf, turnOf } from "./model";
import { postsText } from "./text";
import { threadFallback } from "./title";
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
        // The copy button sits beside the link, never inside it (a button in a link is invalid).
        const fallback = titleOf(t) === threadFallback(t.id);
        const link = (
          <Link
            class="px-tlist__link"
            href={`/items/${view.id}/threads?thread=${t.id}`}
            aria-current={t.id === open ? "true" : undefined}
          >
            <span class="px-tlist__title">{titleOf(t)}</span>
            {unreadThread(view.id, t) && <span class="px-sr-only">Unread</span>}
          </Link>
        );
        return (
          <li key={t.id}>
            <div class="px-tlist__row">
              {fallback ? <Copyable text={t.id}>{link}</Copyable> : link}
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
