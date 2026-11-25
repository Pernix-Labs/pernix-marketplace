import "./annotate.css";
import { useMemo, useRef, useState } from "preact/hooks";
import type { NoteView } from "../api";
import { bytes } from "../attach/text";
import { attachmentUrl } from "../client/attachments";
import { DocHead } from "../docs/DocHead";
import { useRendered } from "../docs/rendered";
import { type PartProps, part, useGesture } from "../item/panels";
import { Link } from "../router";
import { actorText } from "../text/history";
import { READ_ONLY } from "../threads/title";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { Toast, ToastHost } from "../ui/Toast";
import { parseBlocks } from "./blocks";
import type { EditorProps } from "./NoteEditor";
import { asks, cardId, editing, Notes, useDeletes } from "./NotesPanel";
import { useNotes } from "./notes";
import { drafts, RequestBar } from "./RequestBar";
import { snap } from "./range";
import { gutterKey, SelectionBar, useSelection } from "./Selection";
import {
  addedText,
  CLOSE,
  DOWNLOAD,
  EDITOR_FAILED,
  gutterLabel,
  LOAD_FAILED,
  NOT_FOUND,
  NOT_MARKDOWN,
  NOTE_DELETED,
  NOTE_SAVED,
  NOTES_FAILED,
  TO_OVERVIEW,
  UNDO,
} from "./text";

const editor = part("NoteEditor", () => import("./NoteEditor"));

type Target = EditorProps["target"];

/** DS10: one grid row per daemon block (DV7), gutter = block line range. */
export function AnnotateView(props: PartProps) {
  const { view, at, set, fresh } = props;
  const mobile = useMobile();
  const [ed, setEd] = useState<Target | null>(null);
  // The move waiting on the Discard answer.
  const [asking, setAsking] = useState<{ run(): void } | null>(null);
  const edDirty = useRef(false);
  const del = useDeletes(view.id, set, fresh);
  const [said, setSaid] = useState("");
  const [mod, load] = useGesture(editor);
  const a = view.attachments.find((x) => x.id === at);
  const md = a?.media === "markdown";
  const body = useRendered(view.id, md ? a.id : null);
  const notes = useNotes(view.id, md ? a.id : null, view);
  const list = notes.state === "ok" ? notes.notes.filter((n) => !del.gone.includes(n.id)) : [];
  const base = `/items/${view.id}`;
  const size = mobile ? "mobile" : "page";
  const ro = view.status === "done" || view.status === "abandoned" || !view.writable;
  const html = body.state === "ok" ? body.html : "";
  const blocks = useMemo(() => (html ? parseBlocks(html) : []), [html]);
  const docRef = useRef<HTMLDivElement>(null);
  const [range, setRange] = useSelection(blocks, docRef, md && !ro);
  const go = (t: Target) => {
    setEd(t);
    setSaid("");
    if (mod === null || mod === "failed") void load();
  };
  const open = (t: Target) =>
    asks(ed, t, edDirty.current) ? setAsking({ run: () => go(t) }) : go(t);
  // Delete of the note in the editor closes it; Undo restores the card only.
  const remove = (n: NoteView) => {
    const mine = editing(ed, n.id);
    const run = () => {
      if (mine) setEd(null);
      del.hide(n.id);
    };
    if (mine && edDirty.current) setAsking({ run });
    else run();
  };
  const add = () => range && open({ lines: { start: range.start, end: range.end } });
  const saved = (v: typeof view | null) => {
    if (v) set(v);
    else void fresh();
    setEd(null);
    setRange(null);
    setSaid(NOTE_SAVED);
  };
  const btn = `px-btn px-btn--secondary px-btn--${mobile ? "touch" : "sm"}`;

  if (!a || !md)
    return (
      <section class="px-annotate" aria-label="Annotation">
        {a ? (
          <EmptyState
            title={NOT_MARKDOWN}
            size={size}
            action={
              <a class={btn} href={attachmentUrl(view.id, a.id)} download={a.name}>
                {DOWNLOAD}
              </a>
            }
          />
        ) : (
          <EmptyState
            title={NOT_FOUND}
            size={size}
            action={
              <Link href={base} class={btn}>
                {TO_OVERVIEW}
              </Link>
            }
          />
        )}
      </section>
    );

  const bar = range && (
    <SelectionBar range={range} mobile={mobile} onAdd={add} prefetch={editor.prefetch} />
  );
  const doc = typeof a.kind === "object" && "spec-doc" in a.kind ? a.kind["spec-doc"] : null;
  return (
    <section class="px-annotate" aria-label="Annotation">
      {doc ? (
        <DocHead view={view} doc={doc} mobile={mobile} at={a.id} set={set} fresh={fresh} />
      ) : (
        <>
          {!view.writable && (
            <Banner tone="info" title={READ_ONLY} size={mobile ? "mobile" : "desktop"} />
          )}
          <header class="px-annotate__file">
            <div class="px-annotate__text">
              <h2 class="px-annotate__name">{a.name}</h2>
              <p class="px-annotate__detail">{addedText(actorText(a.by), bytes(a.size))}</p>
            </div>
            <Link href={base} class={btn}>
              {CLOSE}
            </Link>
          </header>
        </>
      )}
      <div class="px-annotate__main">
        {body.state === "ok" ? (
          <div class="px-annotate__doc" ref={docRef}>
            {blocks.map((b, i) => {
              const on = !!range && b.from >= range.start && b.to <= range.end;
              const hits = list.filter((n) => n.lines.start <= b.to && n.lines.end >= b.from);
              return (
                <div key={b.from} class="px-annotate__row" data-row={i}>
                  <button
                    type="button"
                    class="px-annotate__gutter"
                    aria-label={gutterLabel(b.from, b.to)}
                    data-row={i}
                    disabled={ro}
                    aria-pressed={ro ? undefined : on}
                    aria-describedby={hits.length ? hits.map(cardId).join(" ") : undefined}
                    onClick={() => setRange(snap(blocks, i, i))}
                    onKeyDown={(e) => {
                      const r = gutterKey(range, blocks, i, e);
                      if (!r) return;
                      e.preventDefault();
                      if (r === "add") add();
                      else setRange(r);
                    }}
                  >
                    {b.from}
                    {hits
                      .filter((n) => n.lines.start >= b.from)
                      .map((n) => (
                        <span key={n.id} class="px-note__num" aria-hidden="true">
                          {n.number}
                        </span>
                      ))}
                  </button>
                  <MarkdownHtml
                    html={b.html}
                    class={`px-annotate__block${on ? " px-annotate__block--on" : hits.length ? " px-annotate__block--note" : ""}`}
                  />
                  {!mobile && range?.end === b.to && bar}
                </div>
              );
            })}
          </div>
        ) : body.state === "failed" ? (
          <EmptyState
            title={LOAD_FAILED}
            size={size}
            action={
              <Button size={mobile ? "touch" : "sm"} onClick={body.retry}>
                Retry
              </Button>
            }
          />
        ) : (
          <div class="px-annotate__doc" aria-busy="true">
            <Skeleton />
            <Skeleton />
            <Skeleton />
          </div>
        )}
        {mobile && bar}
        <aside class="px-annotate__notes" aria-label="Notes">
          {ed &&
            (mod && mod !== "failed" ? (
              <mod.NoteEditor
                key={"note" in ed ? ed.note.id : "add"}
                item={view.id}
                at={a.id}
                target={ed}
                mobile={mobile}
                onSaved={saved}
                onCancel={() => setEd(null)}
                onDirty={(d) => {
                  edDirty.current = d;
                }}
                asking={!!asking}
                onKeep={() => setAsking(null)}
                onDiscard={() => {
                  setAsking(null);
                  edDirty.current = false;
                  asking?.run();
                }}
              />
            ) : mod === "failed" ? (
              <p class="px-noteed__err" role="alert">
                {EDITOR_FAILED}{" "}
                <Button variant="secondary" size={mobile ? "touch" : "sm"} onClick={load}>
                  Retry
                </Button>
              </p>
            ) : (
              <Skeleton />
            ))}
          {notes.state === "failed" ? (
            <p class="px-noteed__err" role="alert">
              {NOTES_FAILED}{" "}
              <Button variant="secondary" size={mobile ? "touch" : "sm"} onClick={notes.retry}>
                Retry
              </Button>
            </p>
          ) : notes.state === "loading" ? (
            <div class="px-notes__loading" aria-busy="true">
              <Skeleton />
              <Skeleton />
            </div>
          ) : (
            <Notes
              notes={list}
              ro={ro}
              mobile={mobile}
              onEdit={(n: NoteView) => open({ note: n })}
              onDelete={remove}
            />
          )}
          {!ro && notes.state === "ok" && (
            <RequestBar
              view={view}
              at={a.id}
              file={a.name}
              drafts={drafts(notes.notes, del.gone)}
              mobile={mobile}
              set={set}
              fresh={fresh}
            />
          )}
          <div class="px-sr-only" role="status" aria-live="polite">
            {said}
          </div>
        </aside>
      </div>
      {del.gone.length > 0 && (
        <ToastHost>
          {del.gone.map((id) => (
            <Toast
              key={id}
              tone="info"
              action={
                <Button
                  variant="secondary"
                  size={mobile ? "touch" : "sm"}
                  onClick={() => del.undo(id)}
                >
                  {UNDO}
                </Button>
              }
            >
              {NOTE_DELETED}
            </Toast>
          ))}
        </ToastHost>
      )}
    </section>
  );
}
