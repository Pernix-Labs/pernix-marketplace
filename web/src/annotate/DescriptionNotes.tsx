import "./annotate.css";
import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import type { NoteView } from "../api";
import { descriptionRendered } from "../client/attachments";
import { type PartProps, part, useGesture } from "../item/panels";
import { BottomSheet } from "../ui/BottomSheet";
import { Button } from "../ui/Button";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { type Doc, parseDoc } from "./blocks";
import type { EditorProps } from "./NoteEditor";
import { asks, NoteCard, UndoToasts, useDeletes } from "./NotesPanel";
import { findQuote, quoteIn } from "./quote";
import { drafts, RequestControls, RequestStatus, useRequest } from "./RequestBar";
import { type Range as Lines, rowsOf, snap } from "./range";
import {
  AddPlus,
  domRange,
  gutterKey,
  selectedText,
  unitEls,
  unitsAt,
  unitsText,
  useSelection,
} from "./Selection";
import { SentNotes } from "./SentNotes";
import {
  DESCRIPTION,
  EDITOR_FAILED,
  LINES_HINT,
  linesText,
  NOTE_SAVED,
  ON_CHANGED,
  openNote,
  RETRY,
} from "./text";

const editor = part("NoteEditor", () => import("./NoteEditor"));
type Target = EditorProps["target"];
const NONE: Doc = { blocks: [], units: [] };
const HL = "px-note";
const HL_ON = "px-note-on";

type Spot = { n: NoteView; r: Range | null; top: number | null };

export type Kept = { focus: boolean; sel: ReturnType<typeof quoteIn> };
export function keep(root: Element | null): Kept {
  const s = getSelection();
  const r = root && s?.rangeCount && !s.isCollapsed ? s.getRangeAt(0) : null;
  return {
    focus: !!root && root === document.activeElement,
    sel: root && r ? quoteIn(root, r) : null,
  };
}

/** Notes on the item description (it_e40e0d153c): markers at the right edge, a card over the text. */
export function DescriptionNotes({
  view,
  set,
  fresh,
  was,
  held,
}: PartProps & { was: Kept; held: boolean }) {
  const mobile = useMobile();
  const ro = view.status === "done" || view.status === "abandoned" || !view.writable;
  const [got, setHtml] = useState<string | null>(null);
  const now = useRef<string | null>(null);
  if (!held) now.current = got;
  const html = now.current;
  useEffect(() => {
    let live = true;
    descriptionRendered(view.id).then((r) => live && r.ok && setHtml(r.value.html));
    return () => {
      live = false;
    };
  }, [view.id, view.description]);
  const doc = useMemo(() => (html ? parseDoc(html) : NONE), [html]);
  const body = useMemo(
    () =>
      doc.blocks
        .map((b, i) => `<div data-l="${b.from}-${b.to}" data-block="${i}">${b.html}</div>`)
        .join(""),
    [doc],
  );
  const text = useRef<HTMLDivElement>(null);
  // Read during render, while the old text is still in the page.
  const kept = useMemo(() => (html === null ? was : keep(text.current)), [html]);
  const [range, setRange] = useSelection(doc, text, !ro && !!html);
  const del = useDeletes(view.id, set, fresh);
  const all = view.notes.filter(
    (n) => !n.target && n.file === "description" && !del.gone.includes(n.id),
  );
  const [shown, setShown] = useState(true);
  const list = shown ? all.filter((n) => n.state === "draft") : [];
  const req = useRequest(view, null, set, fresh);
  const [spots, setSpots] = useState<Spot[]>([]);
  const [open, setOpen] = useState<{ id: string; pin: boolean } | null>(null);
  const [ed, setEd] = useState<{ t: Target; top: number } | null>(null);
  const dirty = useRef(false);
  const [asking, setAsking] = useState<{ run(): void } | null>(null);
  const [mod, load] = useGesture(editor);
  const [said, setSaid] = useState("");
  const hint = useId();

  useLayoutEffect(() => {
    const root = text.current;
    if (!root) return;
    if (kept.focus) root.focus({ preventScroll: true });
    const { sel } = kept;
    const r = sel && findQuote(root, sel.quote, (_, k) => k === sel.k);
    if (!r) return;
    getSelection()?.removeAllRanges();
    getSelection()?.addRange(r);
    setRange(domRange(doc, root, getSelection()));
  }, [html]);

  const near = (root: Element, n: NoteView) => {
    const [a, b] = rowsOf(doc.units, n.lines);
    return (node: Node) => (unitsAt(doc, root, node) ?? []).some((i) => i >= a && i <= b);
  };
  // A quote that is the note's source lines unchanged (the daemon's default) places by line: markdown syntax never renders.
  const byLine = (root: Element, n: NoteView) => {
    if (n.quote != null && n.quote !== n.excerpt) return null;
    const el = unitEls(doc, root, rowsOf(doc.units, n.lines)[0])[0];
    if (!el) return null;
    const r = document.createRange();
    r.selectNodeContents(el);
    return r;
  };
  const place = () => {
    const root = text.current;
    if (!root || html === null) return;
    const top0 = root.getBoundingClientRect().top;
    const next = list.map((n) => {
      const r = findQuote(root, n.quote ?? n.excerpt, near(root, n)) ?? byLine(root, n);
      const box = r?.getClientRects()[0];
      return { n, r, top: box ? box.top - top0 + box.height / 2 : null };
    });
    setSpots((s) =>
      s.length === next.length && s.every((x, i) => x.n === next[i].n && x.top === next[i].top)
        ? s
        : next,
    );
    if (typeof Highlight === "undefined") return;
    const on = next.find((x) => x.n.id === open?.id)?.r;
    CSS.highlights.set(HL, new Highlight(...next.flatMap((x) => (x.r ? [x.r] : []))));
    CSS.highlights.set(HL_ON, new Highlight(...(on ? [on] : [])));
  };
  useLayoutEffect(place, [body, view, shown, open, del.gone]);
  useEffect(() => {
    const root = text.current;
    if (!root) return;
    const ro = new ResizeObserver(place);
    ro.observe(root);
    return () => {
      ro.disconnect();
      if (typeof Highlight !== "undefined") for (const h of [HL, HL_ON]) CSS.highlights.delete(h);
    };
  }, [html]);
  useLayoutEffect(() => {
    for (const e of text.current?.querySelectorAll("[data-row]") ?? []) {
      const u = doc.units[Number(e.getAttribute("data-row"))];
      e.toggleAttribute("data-on", !!range && !!u && u.from >= range.start && u.to <= range.end);
    }
  }, [range, body]);
  useEffect(() => {
    if (!open) return;
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(null);
    const away = (e: PointerEvent) =>
      !(e.target as Element).closest?.(".px-dnote, .px-dnote__mark, .px-sheet") && setOpen(null);
    addEventListener("keydown", esc);
    addEventListener("pointerdown", away);
    return () => {
      removeEventListener("keydown", esc);
      removeEventListener("pointerdown", away);
    };
  }, [open]);

  const go = (t: Target, top: number) => {
    const run = () => {
      setEd({ t, top });
      setOpen(null);
      setSaid("");
      if (mod === null || mod === "failed") void load();
    };
    if (asks(ed?.t ?? null, t, dirty.current)) setAsking({ run });
    else run();
  };
  const lineTop = (r: Lines) => {
    const root = text.current;
    const el = root && unitEls(doc, root, rowsOf(doc.units, r)[1]).at(-1);
    const b = el?.getBoundingClientRect();
    return b && root ? b.bottom - root.getBoundingClientRect().top + 4 : 0;
  };
  const add = () => {
    const root = text.current;
    if (!range || !root) return;
    go(
      {
        lines: { start: range.start, end: range.end },
        quote: selectedText(doc, root, range) ?? unitsText(doc, root, range),
      },
      lineTop(range),
    );
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.target !== text.current || !doc.units.length) return;
    const { units } = doc;
    const [first, row] = range ? rowsOf(units, range) : [0, 0];
    const down = e.key === "ArrowDown";
    let r = gutterKey(range, units, row, e);
    if (!r && !e.shiftKey && (down || e.key === "ArrowUp")) {
      const i = !range ? 0 : down ? row + 1 : first - 1;
      r = units[i] ? snap(units, i, i) : range;
    }
    if (!r) return;
    e.preventDefault();
    if (r === "add") return add();
    getSelection()?.removeAllRanges();
    setRange(r);
    setSaid(linesText(r.start, r.end));
  };
  const onMove = (e: PointerEvent) => {
    if (open?.pin || mobile || ed) return;
    if ((e.target as Element).closest?.(".px-dnote")) return;
    const hit = spots.find((s) =>
      [...(s.r?.getClientRects() ?? [])].some(
        (b) =>
          e.clientX >= b.left &&
          e.clientX <= b.right &&
          e.clientY >= b.top &&
          e.clientY <= b.bottom,
      ),
    );
    if (hit?.n.id !== open?.id) setOpen(hit ? { id: hit.n.id, pin: false } : null);
  };
  const saved = (v: typeof view | null) => {
    if (v) set(v);
    else void fresh();
    setEd(null);
    setRange(null);
    setSaid(NOTE_SAVED);
  };
  const acts = (n: NoteView) =>
    ro || n.author !== "human"
      ? null
      : {
          onSend: () => req.send(n.id),
          onEdit: () => {
            const s = spots.find((x) => x.n.id === n.id);
            go({ note: n }, (s?.top ?? 0) + 12);
          },
          onDelete: () => {
            setOpen(null);
            del.hide(n.id);
          },
        };
  const shut = (id: string) => () =>
    setOpen(open?.id === id && open.pin ? null : { id, pin: true });
  const mark = (s: Spot) => (
    <button
      key={s.n.id}
      type="button"
      class="px-dnote__mark"
      style={s.top == null ? undefined : { top: `${s.top}px` }}
      aria-label={openNote(s.n.number)}
      aria-expanded={open?.id === s.n.id}
      onClick={shut(s.n.id)}
    >
      {s.n.number}
    </button>
  );
  const changed = spots.filter((s) => s.top == null);
  const cur = spots.find((s) => s.n.id === open?.id);
  const card = cur && (
    <NoteCard
      n={cur.n}
      changed={cur.top == null}
      acts={acts(cur.n)}
      busy={req.busy}
      class={mobile ? "px-dnote--sheet" : "px-dnote"}
    />
  );
  const editorBox =
    ed &&
    (mod && mod !== "failed" ? (
      <mod.NoteEditor
        key={"note" in ed.t ? ed.t.note.id : "add"}
        item={view.id}
        at={null}
        target={ed.t}
        mobile={mobile}
        onSaved={saved}
        onCancel={() => setEd(null)}
        onDirty={(d) => {
          dirty.current = d;
        }}
        asking={!!asking}
        onKeep={() => setAsking(null)}
        onDiscard={() => {
          setAsking(null);
          dirty.current = false;
          asking?.run();
        }}
      />
    ) : mod === "failed" ? (
      <p class="px-noteed__err" role="alert">
        {EDITOR_FAILED}{" "}
        <Button variant="secondary" size={mobile ? "touch" : "sm"} onClick={load}>
          {RETRY}
        </Button>
      </p>
    ) : (
      <Skeleton />
    ));
  const count = drafts(all, []);
  return (
    <section class="px-panel px-dnotes" onPointerMove={onMove}>
      <header class="px-dnotes__head">
        <h2 class="px-panel__title">{DESCRIPTION}</h2>
        {changed.length > 0 && (
          <span class="px-dnotes__changed">
            {ON_CHANGED} {changed.map(mark)}
          </span>
        )}
        {!ro && (
          <RequestControls
            req={req}
            drafts={count}
            shown={shown}
            onShown={setShown}
            mobile={mobile}
          />
        )}
      </header>
      <RequestStatus req={req} id={view.id} file={null} mobile={mobile} />
      <div class="px-dnotes__body">
        {/* biome-ignore lint/a11y/useSemanticElements: a focusable text region whose arrow keys choose lines, not a form group */}
        <div
          ref={text}
          class="px-dnotes__text"
          role="group"
          tabIndex={ro || html === "" ? undefined : 0}
          aria-label={ro || html === "" ? undefined : DESCRIPTION}
          aria-describedby={ro || !html ? undefined : hint}
          onKeyDown={onKey}
        >
          <MarkdownHtml html={html ? body : view.descriptionHtml} />
        </div>
        {spots.filter((s) => s.top != null).map(mark)}
        {!ro && !ed && (
          <AddPlus
            range={range}
            doc={doc}
            docRef={text}
            mobile={mobile}
            onAdd={add}
            prefetch={editor.prefetch}
          />
        )}
        {!mobile && card && !ed && (
          <div class="px-dnote__at" style={{ top: `${(cur.top ?? -12) + 12}px` }}>
            {card}
          </div>
        )}
        {!mobile && editorBox && (
          <div class="px-dnote px-dnote__at" style={{ top: `${ed?.top ?? 0}px` }}>
            {editorBox}
          </div>
        )}
      </div>
      {mobile && card && !ed && (
        <BottomSheet title={DESCRIPTION} onClose={() => setOpen(null)} closeOnOutside>
          {card}
        </BottomSheet>
      )}
      {mobile && editorBox && (
        <BottomSheet title={DESCRIPTION} onClose={() => setEd(null)}>
          {editorBox}
        </BottomSheet>
      )}
      <SentNotes notes={all} />
      <p id={hint} class="px-sr-only">
        {LINES_HINT}
      </p>
      <div class="px-sr-only" role="status" aria-live="polite">
        {said}
      </div>
      <UndoToasts del={del} mobile={mobile} />
    </section>
  );
}
