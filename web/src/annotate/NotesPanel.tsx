import { useEffect, useState } from "preact/hooks";
import type { ItemView, NoteState, NoteView } from "../api";
import { timeText } from "../docs/text";
import { actorText } from "../text/history";
import { noteStateText } from "../text/review";
import { useNow } from "../time";
import { Button } from "../ui/Button";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { toast } from "../ui/toasts";
import { Who } from "../ui/Who";
import * as deletes from "./deletes";
import type { EditorProps } from "./NoteEditor";
import { countsText, DELETE, EDIT } from "./text";

export const cardId = (n: NoteView) => `px-note-${n.id}`;

type Target = EditorProps["target"];
const keyOf = (t: Target) => ("note" in t ? t.note.id : "add");
/** Moving the editor to another note while it holds unsaved text asks first. */
export const asks = (cur: Target | null, next: Target, dirty: boolean) =>
  !!cur && dirty && keyOf(cur) !== keyOf(next);
export const editing = (cur: Target | null, note: string) => !!cur && keyOf(cur) === note;

/** DS13: notes hidden inside their Undo window; `deletes` sends when the window ends. */
export function useDeletes(item: string, set: (v: ItemView, e: []) => void, fresh: () => unknown) {
  const [gone, setGone] = useState<string[]>([]);
  const drop = (id: string) => setGone((g) => g.filter((x) => x !== id));
  // In-app leave (unmount): send every pending delete now, not awaited.
  useEffect(() => () => void deletes.flush(item), [item]);
  const dirty = gone.length > 0 && deletes.pending(item);
  // Not useLeaveGuard: its single router slot would clobber the note editor's guard.
  useEffect(() => {
    if (!dirty) return;
    const ask = (e: Event) => e.preventDefault();
    addEventListener("beforeunload", ask);
    return () => removeEventListener("beforeunload", ask);
  }, [dirty]);
  return {
    gone,
    hide(id: string) {
      setGone((g) => [...g, id]);
      deletes.hide(item, id, (o) => {
        drop(id);
        // R12 / D8: apply the 200 view; fresh() does not re-read, so the card would come back.
        if (o.ok && o.view) set(o.view, []);
        else if (o.ok) void fresh();
        else toast("error", o.text);
      });
    },
    undo(id: string) {
      deletes.undo(item, id);
      if (!deletes.hidden(item).includes(id)) drop(id);
    },
  };
}

/** DS12 cards: Edit only on an own draft while writable; sent notes show "Sent". */
export function Notes(p: {
  notes: NoteView[];
  ro: boolean;
  mobile: boolean;
  onEdit(n: NoteView): void;
  onDelete(n: NoteView): void;
}) {
  const counts: Record<NoteState, number> = { draft: 0, sent: 0 };
  for (const n of p.notes) counts[n.state]++;
  const now = useNow();
  return (
    <>
      <header class="px-notes__head">
        <h2 class="px-notes__title">Notes</h2>
        <span class="px-notes__count">{countsText(counts)}</span>
      </header>
      {p.notes.map((n) => (
        <article key={n.id} id={cardId(n)} class="px-note">
          <span class="px-note__num">{n.number}</span>
          <div class="px-note__main">
            <MarkdownHtml html={n.bodyHtml} class="px-note__body" />
            <p class="px-note__meta">
              <Who a={n.author} text={actorText} />
              {` · ${timeText(n.at, now)}`}
            </p>
          </div>
          {n.state === "sent" ? (
            <span class="px-note__sent">{noteStateText(n.state)}</span>
          ) : (
            n.author === "human" &&
            !p.ro && (
              <span class="px-note__acts">
                <Button
                  variant="secondary"
                  size={p.mobile ? "touch" : "sm"}
                  onClick={() => p.onEdit(n)}
                >
                  {EDIT}
                </Button>
                <Button
                  variant="secondary"
                  size={p.mobile ? "touch" : "sm"}
                  onClick={() => p.onDelete(n)}
                >
                  {DELETE}
                </Button>
              </span>
            )
          )}
        </article>
      ))}
    </>
  );
}
