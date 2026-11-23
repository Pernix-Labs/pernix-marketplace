import type { NoteView } from "../api";
import { timeText } from "../docs/text";
import { actorText } from "../text/history";
import { Button } from "../ui/Button";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { countsText, EDIT, metaText, SENT } from "./text";

export const cardId = (n: NoteView) => `px-note-${n.id}`;

/** DS12 cards: Edit only on an own draft while writable; sent notes show "Sent". */
export function Notes(p: {
  notes: NoteView[];
  ro: boolean;
  mobile: boolean;
  onEdit(n: NoteView): void;
}) {
  const drafts = p.notes.filter((n) => n.state === "draft").length;
  const now = Date.now();
  return (
    <>
      <header class="px-notes__head">
        <h2 class="px-notes__title">Notes</h2>
        <span class="px-notes__count">{countsText(drafts, p.notes.length - drafts)}</span>
      </header>
      {p.notes.map((n) => (
        <article key={n.id} id={cardId(n)} class="px-note">
          <span class="px-note__num">{n.number}</span>
          <div class="px-note__main">
            <MarkdownHtml html={n.bodyHtml} class="px-note__body" />
            <p class="px-note__meta">{metaText(actorText(n.author), timeText(n.at, now))}</p>
          </div>
          {n.state === "sent" ? (
            <span class="px-note__sent">{SENT}</span>
          ) : (
            n.author === "human" &&
            !p.ro && (
              <Button
                variant="secondary"
                size={p.mobile ? "touch" : "sm"}
                onClick={() => p.onEdit(n)}
              >
                {EDIT}
              </Button>
            )
          )}
        </article>
      ))}
    </>
  );
}
