import { useEffect, useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import * as client from "../client/routes";
import { Button } from "../ui/Button";
import { ICONS, type IconName } from "../ui/icons";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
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

/** Inserts `ins` at `at` (clamped), shifting a selection at or after it; `at` moves past the insert. */
export function insert(text: string, at: number, ins: string, start: number, end: number) {
  const p = Math.min(at, text.length);
  const shift = (n: number) => (n >= p ? n + ins.length : n);
  return {
    text: text.slice(0, p) + ins + text.slice(p),
    at: p + ins.length,
    start: shift(start),
    end: shift(end),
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

export type EditorApi = { insertAt(text: string): void };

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
}: {
  value: string;
  onInput: (v: string) => void;
  item: string | null;
  label: string;
  placeholder?: string;
  error?: string;
  helper?: string;
  readOnly?: boolean;
  onFiles?: (f: File[]) => void;
  imageOff?: string;
  onReady?: (api: EditorApi) => void;
}) {
  const id = useId();
  const mobile = useMobile();
  const ta = useRef<HTMLTextAreaElement>(null);
  const file = useRef<HTMLInputElement>(null);
  const sel = useRef<{ start: number; end: number; focus: boolean } | null>(null);
  // Insert point saved when an image gesture (button, paste, drop) began.
  const at = useRef(0);
  const input = useRef(onInput);
  input.current = onInput;
  const [preview, setPreview] = useState(false);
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

  const mark = () => {
    at.current = ta.current?.selectionEnd ?? latest.current.length;
  };

  useEffect(() => {
    onReady?.({
      insertAt(ins) {
        const el = ta.current;
        const r = insert(
          latest.current,
          at.current,
          ins,
          el?.selectionStart ?? 0,
          el?.selectionEnd ?? 0,
        );
        at.current = r.at;
        latest.current = r.text;
        if (el) sel.current = { start: r.start, end: r.end, focus: false };
        input.current(r.text);
      },
    });
  }, []);

  const onKeyDown = (e: KeyboardEvent) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
    const k = e.key.toLowerCase();
    if (k !== "b" && k !== "i") return;
    e.preventDefault();
    apply(TOOLS[k === "b" ? "bold" : "italic"]);
  };
  // Files never reach the text; text paste stays native.
  const onFileEvent = (e: ClipboardEvent | DragEvent) => {
    mark();
    takeFiles(e, readOnly, onFiles);
  };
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
              onClick={() => setPreview(true)}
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
                  mark();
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
                    if (f?.length) onFiles([...f]);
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
            onInput={(e) => onInput(e.currentTarget.value)}
            onKeyDown={onKeyDown}
            onPaste={onFileEvent}
            onDrop={onFileEvent}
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
