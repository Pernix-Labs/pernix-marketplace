import { useEffect, useState } from "preact/hooks";
import type { ItemView, NoteView } from "../api";
import { timeText } from "../docs/text";
import { actorText } from "../text/history";
import { noteStateText } from "../text/review";
import { useNow } from "../time";
import { Button } from "../ui/Button";
import { copyWithTip } from "../ui/copy";
import { IconButton } from "../ui/IconButton";
import type { IconName } from "../ui/icons";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { Toast, ToastHost } from "../ui/Toast";
import { toast } from "../ui/toasts";
import { Who } from "../ui/Who";
import * as deletes from "./deletes";
import type { EditorProps } from "./NoteEditor";
import {
  CHANGED,
  COPY_NOTE,
  DELETE_NOTE,
  EDIT_NOTE,
  NOTE,
  NOTE_DELETED,
  SEND_NOTE,
  UNDO,
} from "./text";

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

export const quoteOf = (n: NoteView) => (n.quote ?? n.excerpt).replace(/\s+/g, " ").trim();

export type CardActions = { onSend(): void; onEdit(): void; onDelete(): void };

export function NoteCard(p: {
  n: NoteView;
  acts?: CardActions | null;
  changed?: boolean;
  busy?: boolean;
  class?: string;
}) {
  const { n } = p;
  const now = useNow();
  const q = quoteOf(n);
  const btn = (icon: IconName, label: string, on: (e: MouseEvent) => void, off = false) => (
    <IconButton icon={icon} label={label} size="sm" disabled={off} onClick={on} />
  );
  return (
    <article id={cardId(n)} class={`px-note${p.class ? ` ${p.class}` : ""}`}>
      <header class="px-note__head">
        <h3 class="px-note__title">
          {NOTE} <span class="px-note__num">{n.number}</span>
        </h3>
        <span class="px-note__acts">
          {btn("copy", COPY_NOTE, (e) =>
            copyWithTip(e.currentTarget as HTMLElement, `> ${q}\n\n${n.body}`),
          )}
          {p.acts && (
            <>
              {btn("send", SEND_NOTE, p.acts.onSend, p.busy)}
              <i aria-hidden="true" />
              {btn("edit", EDIT_NOTE, p.acts.onEdit)}
              <i aria-hidden="true" />
              {btn("trash", DELETE_NOTE, p.acts.onDelete)}
            </>
          )}
        </span>
      </header>
      {q && (
        <blockquote class="px-note__quote" title={q}>
          {q}
        </blockquote>
      )}
      {p.changed && <p class="px-note__changed">{CHANGED}</p>}
      <MarkdownHtml html={n.bodyHtml} class="px-note__body" />
      <p class="px-note__meta">
        <Who a={n.author} text={actorText} />
        {` · ${timeText(n.at, now)} · ${noteStateText(n.state)}`}
      </p>
    </article>
  );
}

export function Notes(p: {
  notes: NoteView[];
  ro: boolean;
  busy: boolean;
  changed?: (n: NoteView) => boolean;
  onSend(n: NoteView): void;
  onEdit(n: NoteView): void;
  onDelete(n: NoteView): void;
}) {
  return (
    <div class="px-notes__list">
      {p.notes.map((n) => (
        <NoteCard
          key={n.id}
          n={n}
          busy={p.busy}
          changed={p.changed?.(n)}
          acts={
            n.author === "human" && !p.ro && n.state === "draft"
              ? {
                  onSend: () => p.onSend(n),
                  onEdit: () => p.onEdit(n),
                  onDelete: () => p.onDelete(n),
                }
              : null
          }
        />
      ))}
    </div>
  );
}

export function UndoToasts({
  del,
  mobile,
}: {
  del: ReturnType<typeof useDeletes>;
  mobile: boolean;
}) {
  if (del.gone.length === 0) return null;
  return (
    <ToastHost>
      {del.gone.map((id) => (
        <Toast
          key={id}
          tone="info"
          action={
            <Button variant="secondary" size={mobile ? "touch" : "sm"} onClick={() => del.undo(id)}>
              {UNDO}
            </Button>
          }
        >
          {NOTE_DELETED}
        </Toast>
      ))}
    </ToastHost>
  );
}
