import "./annotate.css";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import type { NoteView } from "../api";
import { bytes } from "../attach/text";
import { attachmentUrl } from "../client/attachments";
import { DocHead } from "../docs/DocHead";
import { doc as docSlot } from "../docs/model";
import { useRendered } from "../docs/rendered";
import { type PartProps, part, useGesture } from "../item/panels";
import { useLive } from "../live";
import { Link } from "../router";
import { actorText } from "../text/history";
import { readOnlyText } from "../threads/title";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { Toast, ToastHost } from "../ui/Toast";
import { Who } from "../ui/Who";
import { type Doc, parseDoc, type Unit } from "./blocks";
import type { EditorProps } from "./NoteEditor";
import { asks, cardId, editing, Notes, useDeletes } from "./NotesPanel";
import { useNotes } from "./notes";
import { drafts, RequestControls, RequestStatus, useRequest } from "./RequestBar";
import { snap } from "./range";
import { AddPlus, gutterKey, selectedText, useSelection } from "./Selection";
import { SentNotes } from "./SentNotes";
import {
  ADDED_BY,
  APPROVED_WARN,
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
  PENDING_WARN,
  TO_OVERVIEW,
  UNDO,
  unitLabel,
} from "./text";

const editor = part("NoteEditor", () => import("./NoteEditor"));

type Target = EditorProps["target"];

function place(root: Element) {
  const cells = [...root.querySelectorAll<HTMLElement>(".px-annotate__lines:not(:empty)")];
  const tops = cells.map((c) => {
    const first = new Map<string, Element>();
    for (const e of c.nextElementSibling?.querySelectorAll("[data-row]") ?? []) {
      const k = e.getAttribute("data-row") ?? "";
      if (!first.has(k)) first.set(k, e);
    }
    const t = c.getBoundingClientRect().top;
    const h = (c.firstElementChild as HTMLElement).offsetHeight;
    let low = 0;
    // A unit closer than one button below the last (a rule, say) is pushed down, never overlapped.
    return [...c.children].map((b) => {
      const e = first.get(b.getAttribute("data-row") ?? "");
      const top = Math.max(e ? e.getBoundingClientRect().top - t : 0, low);
      low = top + h;
      return top;
    });
  });
  cells.forEach((c, i) => {
    [...c.children].forEach((b, k) => {
      (b as HTMLElement).style.top = `${tops[i][k]}px`;
    });
  });
  return cells.length > 0;
}

const NONE: Doc = { blocks: [], units: [] };
const meets = (n: NoteView, u: Unit) => n.lines.start <= u.to && n.lines.end >= u.from;

/** DS10-DS12: one grid row per daemon block; gutter = one button per line unit, else the block. */
export function AnnotateView(props: PartProps) {
  const { view, at, set, fresh } = props;
  const mobile = useMobile();
  const { system } = useLive();
  const roText = readOnlyText(view, system);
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
  const all = notes.state === "ok" ? notes.notes.filter((n) => !del.gone.includes(n.id)) : [];
  const [shown, setShown] = useState(true);
  // Sent notes are archived: no card, mark or gutter number on the page.
  const list = shown ? all.filter((n) => n.state === "draft") : [];
  const req = useRequest(view, md ? a.id : null, set, fresh);
  const base = `/items/${view.id}`;
  const size = mobile ? "mobile" : "page";
  const ro = view.status === "done" || view.status === "abandoned" || !view.writable;
  const html = body.state === "ok" ? body.html : "";
  const doc = useMemo(() => {
    if (!html) return NONE;
    performance.mark("pernix:parse-doc");
    return parseDoc(html);
  }, [html]);
  const { blocks, units } = doc;
  const docRef = useRef<HTMLDivElement>(null);
  const [range, setRange] = useSelection(doc, docRef, md && !ro);
  const inRange = (u: Unit) => !!range && u.from >= range.start && u.to <= range.end;
  const [near, setNear] = useState<ReadonlySet<number>>(new Set());
  const [focused, setFocused] = useState(-1);
  // B14 marks: gutter-layout follows doc-paint, so its sample is never negative.
  const m = useRef({ painted: false, laid: false, marked: false }).current;
  const gutterMark = () => {
    if (!m.painted || !m.laid || m.marked) return;
    m.marked = true;
    performance.mark("pernix:gutter-layout");
  };
  useLayoutEffect(() => {
    Object.assign(m, { painted: false, laid: false, marked: false });
    if (blocks.length)
      requestAnimationFrame(() =>
        setTimeout(() => {
          performance.mark("pernix:doc-paint");
          m.painted = true;
          gutterMark();
        }, 0),
      );
  }, [blocks]);
  useEffect(() => {
    const root = docRef.current;
    if (!root) return;
    const now = new Set<number>();
    const io = new IntersectionObserver(
      (es) => {
        for (const e of es) {
          const i = Number(e.target.parentElement?.getAttribute("data-block"));
          if (e.isIntersecting) now.add(i);
          else now.delete(i);
        }
        setNear(new Set(now));
      },
      { rootMargin: "100% 0px" },
    );
    for (const e of root.querySelectorAll(".px-annotate__lines + .px-annotate__block"))
      io.observe(e);
    const resize = new ResizeObserver(() => place(root));
    resize.observe(root);
    return () => {
      io.disconnect();
      resize.disconnect();
    };
  }, [doc, body.state]);
  // Preact never rewrites the block HTML (same string), so these attributes stay.
  useLayoutEffect(() => {
    const root = docRef.current;
    if (!root) return;
    for (const c of root.querySelectorAll(".px-annotate__lines:not(:empty)"))
      for (const e of c.nextElementSibling?.querySelectorAll("[data-row]") ?? []) {
        const u = units[Number(e.getAttribute("data-row"))];
        e.toggleAttribute("data-on", inRange(u));
        e.toggleAttribute(
          "data-note",
          list.some((n) => meets(n, u)),
        );
      }
    if (place(root)) {
      m.laid = true;
      gutterMark();
    }
    // Width changes re-place through the ResizeObserver; these are everything else that moves a unit or button.
  }, [doc, body.state, range, notes, del.gone, near, focused, shown]);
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
  const add = () =>
    range &&
    open({
      lines: { start: range.start, end: range.end },
      quote: docRef.current ? selectedText(doc, docRef.current, range) : undefined,
    });
  const saved = (v: typeof view | null) => {
    if (v) set(v);
    else void fresh();
    setEd(null);
    setRange(null);
    setSaid(NOTE_SAVED);
  };
  const btn = `px-btn px-btn--secondary px-btn--${mobile ? "touch" : "sm"}`;
  const firstOf = new Map(list.map((n) => [n.id, units.findIndex((u) => meets(n, u))]));
  const blockOf = (u: number) => blocks.findIndex((b) => u < b.first + b.count);
  const gutter = (i: number, label: string, cls: string) => {
    const u = units[i];
    const hits = list.filter((n) => meets(n, u));
    return (
      <button
        key={i}
        type="button"
        class={cls}
        aria-label={label}
        data-row={i}
        disabled={ro}
        aria-pressed={ro ? undefined : inRange(u)}
        aria-describedby={hits.length ? hits.map(cardId).join(" ") : undefined}
        onFocus={() => setFocused(blockOf(i))}
        onClick={() => setRange(snap(units, i, i))}
        onKeyDown={(e) => {
          const r = gutterKey(range, units, i, e);
          if (!r) return;
          e.preventDefault();
          if (r === "add") return add();
          setRange(r);
          const line = e.key === "ArrowUp" ? r.start : r.end;
          const k = blocks.findIndex((b) => b.from <= line && line <= b.to);
          docRef.current
            ?.querySelector(`[data-block="${k}"] > .px-annotate__block`)
            ?.scrollIntoView({ block: "nearest" });
        }}
      >
        {u.from}
        {hits
          .filter((n) => firstOf.get(n.id) === i)
          .map((n) => (
            <span key={n.id} class="px-note__num" aria-hidden="true">
              {n.number}
            </span>
          ))}
      </button>
    );
  };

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

  const spec = typeof a.kind === "object" && "spec-doc" in a.kind ? a.kind["spec-doc"] : null;
  const slot = spec ? docSlot(view, spec) : null;
  const gate = slot?.current === a.id ? slot.gate : null;
  const count = drafts(all, []);
  const warn =
    count > 0
      ? gate === "pending-review"
        ? PENDING_WARN
        : gate === "approved"
          ? APPROVED_WARN
          : ""
      : "";
  const controls = !ro && notes.state === "ok" && (
    <RequestControls
      req={req}
      drafts={count}
      shown={shown}
      onShown={setShown}
      mobile={mobile}
      dock={mobile}
    />
  );
  return (
    <section class="px-annotate" aria-label="Annotation">
      {spec ? (
        <DocHead view={view} doc={spec} mobile={mobile} at={a.id} set={set} fresh={fresh} />
      ) : (
        <>
          {roText && <Banner tone="info" title={roText} size={mobile ? "mobile" : "desktop"} />}
          <header class="px-annotate__file">
            <div class="px-annotate__text">
              <h2 class="px-annotate__name">{a.name}</h2>
              <p class="px-annotate__detail">
                {ADDED_BY} <Who a={a.by} text={actorText} />
                {` · ${bytes(a.size)}`}
              </p>
            </div>
            <Link href={base} class={btn}>
              {CLOSE}
            </Link>
          </header>
        </>
      )}
      <div class="px-annotate__main">
        {body.state === "ok" ? (
          <div
            class="px-annotate__doc"
            ref={docRef}
            style={{ "--px-gutter-ch": String(blocks.at(-1)?.to ?? 0).length }}
          >
            {blocks.map((b, i) => {
              const hits = b.whole ? list.filter((n) => meets(n, b)) : [];
              return (
                <div key={b.from} class="px-annotate__row" data-block={i}>
                  {b.whole ? (
                    gutter(b.first, gutterLabel(b.from, b.to), "px-annotate__gutter")
                  ) : (
                    <div class="px-annotate__lines">
                      {/* Keyboard reach: the focused block and its neighbours are placed whatever the observer saw. */}
                      {(near.has(i) || Math.abs(focused - i) <= 1) &&
                        units
                          .slice(b.first, b.first + b.count)
                          .map((u, k) =>
                            gutter(
                              b.first + k,
                              unitLabel(u.from, u.to),
                              "px-annotate__gutter px-annotate__unit",
                            ),
                          )}
                    </div>
                  )}
                  <MarkdownHtml
                    html={b.html}
                    class={`px-annotate__block${b.whole && inRange(b) ? " px-annotate__block--on" : hits.length ? " px-annotate__block--note" : ""}`}
                  />
                </div>
              );
            })}
            {!ro && (
              <AddPlus
                range={range}
                doc={doc}
                docRef={docRef}
                mobile={mobile}
                onAdd={add}
                prefetch={editor.prefetch}
              />
            )}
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
        <aside class="px-annotate__notes" aria-label="Notes">
          <header class="px-notes__head">
            <h2 class="px-notes__title">Notes</h2>
            {!mobile && controls}
          </header>
          {warn && <p class="px-reqbar__warn">{warn}</p>}
          <RequestStatus req={req} id={view.id} file={a.name} mobile={mobile} />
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
            <>
              <Notes
                notes={list}
                ro={ro}
                busy={req.busy}
                onSend={(n: NoteView) => req.send(n.id)}
                onEdit={(n: NoteView) => open({ note: n })}
                onDelete={remove}
              />
              <SentNotes notes={all} />
            </>
          )}
          {mobile && controls}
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
