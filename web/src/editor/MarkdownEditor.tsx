import type { RefObject } from "preact";
import { useEffect, useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import * as client from "../client/render";
import { Button } from "../ui/Button";
import { ICONS, type IconName } from "../ui/icons";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { submitKey, useGrow, useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import "./editor.css";
import { TOOL_ICONS, type ToolIcon } from "./icons";
import { ATTACH_IMAGE, PREVIEW, PREVIEW_EMPTY, PREVIEW_FAILED, RETRY, WRITE } from "./text";

export type Edit = { text: string; start: number; end: number };

export function wrap(
  text: string,
  start: number,
  end: number,
  before: string,
  after: string,
): Edit {
  return {
    text: text.slice(0, start) + before + text.slice(start, end) + after + text.slice(end),
    start: start + before.length,
    end: end + before.length,
  };
}

export function prefix(text: string, start: number, end: number, mark: string): Edit {
  // lastIndexOf clamps -1 to 0, so cursor 0 would find a leading newline.
  const from = start === 0 ? 0 : text.lastIndexOf("\n", start - 1) + 1;
  const lines = text.slice(from, end).split("\n");
  const body = lines.map((l) => mark + l).join("\n");
  return {
    text: text.slice(0, from) + body + text.slice(end),
    start: start + mark.length,
    end: end + mark.length * lines.length,
  };
}

export type Spot = { at: number };

/** Image insert points, one per file gesture, kept in step with every text change. */
export function spots(text: string) {
  let seen = text;
  // shortcut: spots are never dropped (one tiny object per gesture), fine for an editor's lifetime.
  const live = new Set<Spot>();
  return {
    gesture(at: number): Spot {
      const s = { at: Math.min(at, seen.length) };
      live.add(s);
      return s;
    },
    /** A text change not made by `insert`; `caret` (after the change) pins its end when known. */
    edit(next: string, caret?: number) {
      if (next === seen) return;
      const max = Math.min(seen.length, next.length);
      let s = 0;
      if (caret !== undefined) s = Math.max(0, Math.min(next.length - caret, max));
      else while (s < max && seen[seen.length - 1 - s] === next[next.length - 1 - s]) s++;
      let p = 0;
      while (p < max - s && seen[p] === next[p]) p++;
      const end = seen.length - s;
      for (const x of live) {
        if (x.at >= end && x.at > p) x.at += next.length - seen.length;
        else if (x.at > p) x.at = p;
      }
      seen = next;
    },
    /** Inserts at `spot`; later spots and the selection shift, but a selection ending there never grows. */
    insert(spot: Spot, ins: string, start: number, end: number): Edit {
      const p = Math.min(spot.at, seen.length);
      const move = (n: number, past: boolean) => (n > p || (n === p && past) ? n + ins.length : n);
      for (const x of live) x.at = move(x.at, true);
      seen = seen.slice(0, p) + ins + seen.slice(p);
      return { text: seen, start: move(start, true), end: move(end, start === end) };
    },
  };
}

/** Paste/drop: files go to `onFiles`, never into the text (nor a browser file navigation); read-only drops them. */
export function takeFiles(
  e: Pick<ClipboardEvent, "preventDefault"> & {
    clipboardData?: DataTransfer | null;
    dataTransfer?: DataTransfer | null;
  },
  readOnly: boolean | undefined,
  onFiles: ((f: File[]) => void) | undefined,
): boolean {
  const files = (e.clipboardData ?? e.dataTransfer)?.files;
  if (!files?.length) return false;
  e.preventDefault();
  if (!readOnly) onFiles?.([...files]);
  return true;
}

/** `insertAt` puts `text` where the gesture that produced `spot` (handed to `onFiles`) began. */
export type EditorApi = { insertAt(text: string, spot: Spot): void };

type Tool = {
  label: string;
  icon: ToolIcon | IconName;
  run: (t: string, s: number, e: number) => Edit;
};
const TOOLS: Record<string, Tool> = {
  heading: { label: "Heading", icon: "heading", run: (t, s, e) => prefix(t, s, e, "## ") },
  bold: { label: "Bold", icon: "bold", run: (t, s, e) => wrap(t, s, e, "**", "**") },
  italic: { label: "Italic", icon: "italic", run: (t, s, e) => wrap(t, s, e, "_", "_") },
  link: { label: "Link", icon: "link", run: (t, s, e) => wrap(t, s, e, "[", "](url)") },
  code: { label: "Code", icon: "code", run: (t, s, e) => wrap(t, s, e, "`", "`") },
  bulleted: { label: "Bulleted list", icon: "list", run: (t, s, e) => prefix(t, s, e, "- ") },
  task: { label: "Task list", icon: "task", run: (t, s, e) => prefix(t, s, e, "- [ ] ") },
  // No numbered icon in the design: reuses list (coordinator-recorded deviation).
  numbered: { label: "Numbered list", icon: "list", run: (t, s, e) => prefix(t, s, e, "1. ") },
};
const ICON = { ...ICONS, ...TOOL_ICONS };
const DESKTOP = ["heading", "bold", "italic", "link", "code", "bulleted", "task", "numbered"];
const MOBILE = ["bold", "bulleted", "link"];

function ToolButton({
  tool,
  size,
  disabled,
  describedBy,
  onClick,
}: {
  tool: Pick<Tool, "label" | "icon">;
  size: string;
  disabled: boolean;
  describedBy?: string;
  onClick: () => void;
}) {
  const { d, filled } = ICON[tool.icon];
  return (
    <button
      type="button"
      class={`px-iconbtn px-iconbtn--ghost px-iconbtn--${size}`}
      aria-label={tool.label}
      title={tool.label}
      disabled={disabled}
      aria-describedby={describedBy}
      // Keep the textarea's selection: the click must not steal focus first.
      onMouseDown={(e) => e.preventDefault()}
      onClick={onClick}
    >
      <svg class="px-icon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
        {filled ? (
          <path d={d} fill="currentColor" />
        ) : (
          <path
            d={d}
            fill="none"
            stroke="currentColor"
            stroke-width="1.5"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        )}
      </svg>
    </button>
  );
}

type Shown = { html: string } | "failed" | null;

export function MarkdownEditor({
  value,
  onInput,
  item,
  label,
  placeholder,
  error,
  helper,
  readOnly,
  onFiles,
  imageOff,
  onReady,
  submit,
}: {
  value: string;
  onInput: (v: string) => void;
  item: string | null;
  label: string;
  placeholder?: string;
  error?: string;
  helper?: string;
  readOnly?: boolean;
  onFiles?: (f: File[], spot: Spot) => void;
  imageOff?: string;
  onReady?: (api: EditorApi) => void;
  submit?: RefObject<HTMLButtonElement | null>;
}) {
  const id = useId();
  const mobile = useMobile();
  const ta = useRef<HTMLTextAreaElement>(null);
  const file = useRef<HTMLInputElement>(null);
  const sel = useRef<{ start: number; end: number; focus: boolean } | null>(null);
  const [track] = useState(() => spots(value));
  // Any value change not seen through onInput or insertAt (tools, parent resets).
  track.edit(value);
  // Spot of the open file chooser, saved at the click.
  const pick = useRef<Spot | null>(null);
  const input = useRef(onInput);
  input.current = onInput;
  const [preview, setPreview] = useState(false);
  const [tall, setTall] = useState(0);
  useGrow(ta);
  const [shown, setShown] = useState<Shown>(null);
  const latest = useRef(value);
  latest.current = value;
  const busy = useRef(false);
  const again = useRef(false);

  // Single flight: a send while one is out marks it stale and resends the latest text when it lands.
  const send = async () => {
    if (busy.current) {
      again.current = true;
      return;
    }
    busy.current = true;
    do {
      again.current = false;
      if (!latest.current.trim()) break;
      const r = await client.render({ markdown: latest.current, item });
      if (!again.current) setShown(r.ok ? { html: r.value.html } : "failed");
    } while (again.current);
    busy.current = false;
  };

  useEffect(() => {
    if (!preview) return;
    setShown(null);
    send();
  }, [preview]);
  useEffect(() => {
    if (!preview) return;
    const t = setTimeout(send, 400);
    return () => clearTimeout(t);
  }, [value]);

  useLayoutEffect(() => {
    const s = sel.current;
    if (!s || !ta.current) return;
    sel.current = null;
    if (s.focus) ta.current.focus();
    ta.current.setSelectionRange(s.start, s.end);
  }, [value]);

  const apply = (t: Tool) => {
    const el = ta.current;
    if (!el || readOnly) return;
    const r = t.run(el.value, el.selectionStart, el.selectionEnd);
    sel.current = { ...r, focus: true };
    onInput(r.text);
  };

  const gesture = () => track.gesture(ta.current?.selectionEnd ?? value.length);

  useEffect(() => {
    onReady?.({
      insertAt(ins, spot) {
        const el = ta.current;
        // A pending selection is newer than the DOM's (two inserts before a render).
        const cur = sel.current ?? { start: el?.selectionStart ?? 0, end: el?.selectionEnd ?? 0 };
        const r = track.insert(spot, ins, cur.start, cur.end);
        if (el) sel.current = { start: r.start, end: r.end, focus: sel.current?.focus ?? false };
        input.current(r.text);
      },
    });
  }, []);

  const onKeyDown = (e: KeyboardEvent) => {
    submitKey(e, submit);
    if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
    const k = e.key.toLowerCase();
    if (k !== "b" && k !== "i") return;
    e.preventDefault();
    apply(TOOLS[k === "b" ? "bold" : "italic"]);
  };
  // Files never reach the text; text paste stays native.
  const onFileEvent = (e: ClipboardEvent | DragEvent) => {
    takeFiles(e, readOnly, onFiles && ((f) => onFiles(f, gesture())));
  };
  // A file drag must be cancelled, or drop never fires and the browser opens the file.
  const onDragOver = (e: DragEvent) =>
    e.dataTransfer?.types.includes("Files") && e.preventDefault();
  const image = !readOnly && (onFiles || imageOff);

  const size = mobile ? "touch" : "sm";
  const help = error ?? helper;
  const empty = !value.trim();
  return (
    <div
      class={`px-field px-ed${mobile ? " px-ed--touch" : ""}${error ? " px-field--error" : readOnly ? " px-field--readonly" : ""}`}
    >
      <label class="px-field__label" for={id}>
        {label}
      </label>
      <div class="px-field__box px-ed__box">
        <div class="px-ed__bar">
          <div class="px-seg">
            <button
              type="button"
              class="px-seg__opt"
              aria-pressed={!preview}
              onClick={() => setPreview(false)}
            >
              {WRITE}
            </button>
            <button
              type="button"
              class="px-seg__opt"
              aria-pressed={preview}
              onClick={() => {
                if (!preview) setTall(ta.current?.offsetHeight ?? 0);
                setPreview(true);
              }}
            >
              {PREVIEW}
            </button>
          </div>
          {!mobile && <span class="px-ed__div" />}
          {(mobile ? MOBILE : DESKTOP).map((k) => (
            <ToolButton
              key={k}
              tool={TOOLS[k]}
              size={size}
              disabled={preview || !!readOnly}
              onClick={() => apply(TOOLS[k])}
            />
          ))}
          {image && (
            <>
              <span class="px-ed__fill" />
              <ToolButton
                tool={{ label: ATTACH_IMAGE, icon: "image" }}
                size={size}
                disabled={preview || !onFiles}
                describedBy={onFiles ? undefined : `${id}-img`}
                onClick={() => {
                  pick.current = gesture();
                  file.current?.click();
                }}
              />
              {onFiles && (
                <input
                  ref={file}
                  type="file"
                  multiple
                  hidden
                  onChange={(e) => {
                    const f = e.currentTarget.files;
                    if (f?.length && pick.current) onFiles([...f], pick.current);
                    e.currentTarget.value = "";
                  }}
                />
              )}
            </>
          )}
        </div>
        {preview ? (
          <div
            class="px-ed__body px-ed__preview"
            aria-live="polite"
            aria-busy={!empty && shown === null}
            style={{ minHeight: `${tall}px` }}
          >
            {empty ? (
              <p class="px-ed__note">{PREVIEW_EMPTY}</p>
            ) : shown === null ? (
              <>
                <Skeleton />
                <Skeleton />
              </>
            ) : shown === "failed" ? (
              <div class="px-ed__note">
                <p>{PREVIEW_FAILED}</p>
                <Button
                  size={mobile ? "touch" : "sm"}
                  onClick={() => {
                    setShown(null);
                    send();
                  }}
                >
                  {RETRY}
                </Button>
              </div>
            ) : (
              <MarkdownHtml html={shown.html} />
            )}
          </div>
        ) : (
          <textarea
            ref={ta}
            id={id}
            class="px-field__input px-ed__body"
            value={value}
            placeholder={placeholder}
            readOnly={readOnly}
            aria-invalid={error ? true : undefined}
            aria-describedby={`${id}-help`}
            onInput={(e) => {
              track.edit(e.currentTarget.value, e.currentTarget.selectionEnd);
              onInput(e.currentTarget.value);
            }}
            onKeyDown={onKeyDown}
            onPaste={onFileEvent}
            onDrop={onFileEvent}
            onDragEnter={onDragOver}
            onDragOver={onDragOver}
          />
        )}
      </div>
      <div class="px-field__helper" id={`${id}-help`}>
        {help}
      </div>
      {image && !onFiles && (
        <div class="px-field__helper" id={`${id}-img`}>
          {imageOff}
        </div>
      )}
    </div>
  );
}
