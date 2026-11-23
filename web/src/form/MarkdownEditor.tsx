import { useEffect, useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import * as client from "../client/routes";
import { Button } from "../ui/Button";
import { ICONS, type IconName } from "../ui/icons";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import "./editor.css";
import { TOOL_ICONS, type ToolIcon } from "./icons";
import {
  DESCRIPTION_HELPER,
  DESCRIPTION_PLACEHOLDER,
  fieldKeyLabel,
  PREVIEW,
  PREVIEW_EMPTY,
  PREVIEW_FAILED,
  RETRY,
  WRITE,
} from "./text";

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
  onClick,
}: {
  tool: Tool;
  size: string;
  disabled: boolean;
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
  error,
  helper,
  readOnly,
}: {
  value: string;
  onInput: (v: string) => void;
  item: string | null;
  error?: string;
  helper?: string;
  readOnly?: boolean;
}) {
  const id = useId();
  const mobile = useMobile();
  const ta = useRef<HTMLTextAreaElement>(null);
  const sel = useRef<Edit | null>(null);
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
    ta.current.focus();
    ta.current.setSelectionRange(s.start, s.end);
  }, [value]);

  const apply = (t: Tool) => {
    const el = ta.current;
    if (!el || readOnly) return;
    const r = t.run(el.value, el.selectionStart, el.selectionEnd);
    sel.current = r;
    onInput(r.text);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
    const k = e.key.toLowerCase();
    if (k !== "b" && k !== "i") return;
    e.preventDefault();
    apply(TOOLS[k === "b" ? "bold" : "italic"]);
  };
  // NG1: no images yet. Files are refused, text paste stays native.
  const noFiles = (e: ClipboardEvent | DragEvent) => {
    const dt = "clipboardData" in e ? e.clipboardData : e.dataTransfer;
    if (dt?.files.length) e.preventDefault();
  };

  const size = mobile ? "touch" : "sm";
  const help = error ?? helper ?? DESCRIPTION_HELPER;
  const empty = !value.trim();
  return (
    <div
      class={`px-field px-ed${mobile ? " px-ed--touch" : ""}${error ? " px-field--error" : readOnly ? " px-field--readonly" : ""}`}
    >
      <label class="px-field__label" for={id}>
        {fieldKeyLabel("description")}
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
            placeholder={DESCRIPTION_PLACEHOLDER}
            readOnly={readOnly}
            aria-invalid={error ? true : undefined}
            aria-describedby={`${id}-help`}
            onInput={(e) => onInput(e.currentTarget.value)}
            onKeyDown={onKeyDown}
            onPaste={noFiles}
            onDrop={noFiles}
          />
        )}
      </div>
      <div class="px-field__helper" id={`${id}-help`}>
        {help}
      </div>
    </div>
  );
}
