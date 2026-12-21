import { useEffect, useId, useRef, useState } from "preact/hooks";
import type { CommandKind, ItemView, LineRange, NoteView } from "../api";
import { newKey } from "../client/key";
import { command } from "../client/routes";
import { MarkdownEditor } from "../editor/MarkdownEditor";
import { RETRY } from "../editor/text";
import { useLive } from "../live";
import type { Seg } from "../text/labels";
import { ruleSegs } from "../text/rules";
import { RECONNECT } from "../threads/title";
import { Button } from "../ui/Button";
import { Discard, useLeaveGuard } from "../ui/guard";
import { Segs } from "../ui/TermLink";

// Kept here, not in ./text: that module sits in the chunk the note pages share, which would load with the editor.
const SAVE = "Save";
const CANCEL = "Cancel";
const SAVE_FAILED = "Couldn't save the note. Try again.";

export type Saved = { ok: true; view: ItemView | null } | { ok: false; text: Seg[] | null };

/** One Save: refusal -> rule text; network, 5xx or 401 -> `text: null` (Retry with the same key). */
export async function save(item: string, cmd: CommandKind, key: string): Promise<Saved> {
  const r = await command(item, cmd, key);
  if (r.ok) return { ok: true, view: r.value.itemView };
  const f = r.fail;
  if (f.type === "api" && f.status < 500 && f.status !== 401) {
    const d = f.error.detail;
    return {
      ok: false,
      text: "rule" in d ? ruleSegs(d.rule, {}, f.error.message) : [f.error.message],
    };
  }
  return { ok: false, text: null };
}

/** One key per body until the daemon replies: the same Save after a lost reply resends it (no duplicate note), a changed body gets a new key (no idempotency-conflict). */
export function sender() {
  let held: { body: string; key: string } | null = null;
  return async (item: string, cmd: CommandKind): Promise<Saved> => {
    const body = JSON.stringify([item, cmd]);
    if (held?.body !== body) held = { body, key: newKey() };
    const r = await save(item, cmd, held.key);
    if (r.ok || r.text) held = null;
    return r;
  };
}

export const cmdOf = (at: string | null, t: EditorProps["target"], body: string): CommandKind =>
  "note" in t
    ? { kind: "edit-note", note: t.note.id, body }
    : {
        kind: "add-note",
        ...(at ? { target: at } : {}),
        lines: t.lines,
        body,
        ...(t.quote ? { quote: t.quote } : {}),
      };

export type EditorProps = {
  item: string;
  at: string | null;
  target: { lines: LineRange; quote?: string } | { note: NoteView };
  mobile: boolean;
  onSaved(view: ItemView | null): void;
  onCancel(): void;
  /** Reports unsaved text, so the view asks before moving the editor elsewhere. */
  onDirty?(dirty: boolean): void;
  /** The view asked to move the editor while dirty: Discard dialog. */
  asking?: boolean;
  onKeep?(): void;
  onDiscard?(): void;
};

export function NoteEditor({
  item,
  at,
  target,
  mobile,
  onSaved,
  onCancel,
  onDirty,
  asking,
  onKeep,
  onDiscard,
}: EditorProps) {
  const first = "note" in target ? target.note.body : "";
  const [text, setText] = useState(first);
  const root = useRef<HTMLElement>(null);
  const go = useRef<HTMLButtonElement>(null);
  // A new note opens from "+" or the gutter: focus its text, not the page body.
  useEffect(() => {
    if (!("note" in target)) root.current?.querySelector("textarea")?.focus();
  }, []);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<Seg[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [post] = useState(sender);
  const { writable: online } = useLive();
  const hint = useId();
  const dirty = text !== first;
  const { dialog } = useLeaveGuard(dirty, busy);
  useEffect(() => {
    onDirty?.(dirty);
    return () => onDirty?.(false);
  }, [dirty]);

  const send = async () => {
    setBusy(true);
    setErr(null);
    setFailed(false);
    const r = await post(item, cmdOf(at, target, text));
    setBusy(false);
    if (r.ok) onSaved(r.view);
    else if (r.text) setErr(r.text);
    else setFailed(true);
  };
  const size = mobile ? "touch" : "sm";
  return (
    <section class="px-noteed" aria-label="Note" ref={root}>
      <MarkdownEditor submit={go} value={text} onInput={setText} item={item} label="Note" />
      {err && (
        <p class="px-noteed__err" role="alert">
          <Segs segs={err} />
        </p>
      )}
      {failed && (
        <p class="px-noteed__err" role="alert">
          {SAVE_FAILED}{" "}
          <Button
            variant="secondary"
            size={size}
            disabled={!online || busy}
            onClick={() => void send()}
          >
            {RETRY}
          </Button>
        </p>
      )}
      <div class="px-noteed__foot">
        <Button variant="secondary" size={size} disabled={busy} onClick={onCancel}>
          {CANCEL}
        </Button>
        <Button
          ref={go}
          variant="primary"
          size={size}
          disabled={!text.trim() || !online || busy}
          aria-busy={busy}
          aria-describedby={online ? undefined : hint}
          onClick={() => void send()}
        >
          {SAVE}
        </Button>
      </div>
      {!online && (
        <p id={hint} class="px-noteed__hint">
          {RECONNECT}
        </p>
      )}
      {dialog}
      {asking && onKeep && onDiscard && <Discard onKeep={onKeep} onDiscard={onDiscard} />}
    </section>
  );
}
