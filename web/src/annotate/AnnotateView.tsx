import "./annotate.css";
import { useState } from "preact/hooks";
import { bytes } from "../attach/text";
import { attachmentUrl } from "../client/routes";
import { DocHead } from "../docs/DocHead";
import { useRendered } from "../docs/rendered";
import { Panel, type PartProps, part } from "../item/panels";
import { Link } from "../router";
import { actorText } from "../text/history";
import { READ_ONLY } from "../threads/title";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { parseBlocks } from "./blocks";
import {
  addedText,
  CLOSE,
  DOWNLOAD,
  gutterLabel,
  LOAD_FAILED,
  NOT_FOUND,
  NOT_MARKDOWN,
  TO_OVERVIEW,
} from "./text";

const editor = part("NoteEditor", () => import("./NoteEditor"));

/** DS10: one grid row per daemon block (DV7), gutter = block line range. */
export function AnnotateView(props: PartProps) {
  const { view, at } = props;
  const mobile = useMobile();
  const [note, setNote] = useState(false);
  const a = view.attachments.find((x) => x.id === at);
  const md = a?.media === "markdown";
  const body = useRendered(view.id, md ? a.id : null);
  const base = `/items/${view.id}`;
  const size = mobile ? "mobile" : "page";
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

  const ro = view.status === "done" || view.status === "abandoned" || !view.writable;
  const doc = typeof a.kind === "object" && "spec-doc" in a.kind ? a.kind["spec-doc"] : null;
  return (
    <section class="px-annotate" aria-label="Annotation">
      {doc ? (
        <DocHead view={view} doc={doc} mobile={mobile} />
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
          <div class="px-annotate__doc">
            {parseBlocks(body.html).map((b, i) => (
              <div key={b.from} class="px-annotate__row" data-row={i}>
                <button
                  type="button"
                  class="px-annotate__gutter"
                  aria-label={gutterLabel(b.from, b.to)}
                  data-row={i}
                  disabled={ro}
                >
                  {b.from}
                </button>
                <MarkdownHtml html={b.html} class="px-annotate__block" />
              </div>
            ))}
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
        {/* Task 12 fills the notes panel (DS12). */}
        <aside class="px-annotate__notes" aria-label="Notes">
          {note ? (
            <Panel of={editor} props={props} failed="Can't load the note editor" />
          ) : (
            !ro && (
              <Button
                variant="secondary"
                size={mobile ? "touch" : "md"}
                onClick={() => setNote(true)}
                onPointerEnter={editor.prefetch}
              >
                Add note
              </Button>
            )
          )}
        </aside>
      </div>
    </section>
  );
}
