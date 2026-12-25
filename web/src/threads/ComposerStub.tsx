import "./composer.css";
import type { ComponentType } from "preact";
import { useEffect, useId, useRef, useState } from "preact/hooks";
import type { Upload } from "../attach/upload";
import { part } from "../item/panels";
import { store, useStore } from "../store";
import type { Seg } from "../text/labels";
import { Button } from "../ui/Button";
import { type Io, type Pending, queue, type Sent, dirty as unsent } from "./send";
import { EDITOR_FAILED, EDITOR_OFFLINE, EDITOR_UPDATED, REPLY_PLACEHOLDER } from "./text";

export type Draft = {
  body: string;
  needsReply: boolean;
  uploads: Upload[];
  error?: Seg[];
  title: string;
  titleError?: Seg[];
};
export type Sel = { start: number; end: number; focus: boolean };
export type StubProps = {
  io: Io;
  thread: string;
  ro: boolean;
  online: boolean;
  mobile: boolean;
  eager?: boolean;
  onSent?: (r: Sent) => void;
};
export type ComposerProps = StubProps & { sel?: Sel };

export const EMPTY: Draft = { body: "", needsReply: true, uploads: [], title: "" };
// Page-lifetime memory only: nothing goes to browser storage (C3).
export const drafts = store<Record<string, Draft>>({});
export const draftKey = (item: string, thread: string) => `${item}/${thread}`;
export const draftOf = (k: string) => drafts.get()[k] ?? EMPTY;
export const setDraft = (k: string, d: Draft) => drafts.set({ ...drafts.get(), [k]: d });
export const edit = (k: string, d: Partial<Draft>) => setDraft(k, { ...draftOf(k), ...d });

/** After `send`: a refusal gives the text back (merged ahead of anything typed since, once if equal); a new thread's 200 clears it. */
export function settle(k: string, r: Sent, sent: Draft | null): void {
  const cur = draftOf(k);
  if (r.error && r.field === "title") setDraft(k, { ...cur, titleError: r.error });
  else if (r.error)
    setDraft(
      k,
      sent
        ? {
            body: cur.body && cur.body !== sent.body ? `${sent.body}\n\n${cur.body}` : sent.body,
            needsReply: sent.needsReply,
            uploads: [...sent.uploads, ...cur.uploads],
            title: "",
            error: r.error,
          }
        : { ...cur, error: r.error },
    );
  else if ("thread" in r) setDraft(k, EMPTY);
}

// DS5: upload rows per unsent reply key, so a refusal after Retry gives them back too.
export const sentRows = new Map<string, Upload[]>();

export function settleReply(item: string, p: Pending, r: Sent): void {
  settle(draftKey(item, p.thread), r, {
    ...p,
    title: p.title ?? "",
    uploads: sentRows.get(p.key) ?? [],
  });
  if (
    !queue(item)
      .get()
      .some((q) => q.key === p.key)
  )
    sentRows.delete(p.key);
}

export function dirty(item: string): boolean {
  return (
    unsent(item) ||
    Object.entries(drafts.get()).some(
      ([k, d]) => k.startsWith(`${item}/`) && (d.body !== "" || !!d.title || d.uploads.length > 0),
    )
  );
}

/** The leave guard's Discard: drops the item's drafts and unsent posts, so a later visit starts clean. */
export function discard(item: string): void {
  drafts.set(
    Object.fromEntries(Object.entries(drafts.get()).filter(([k]) => !k.startsWith(`${item}/`))),
  );
  for (const p of queue(item).get()) sentRows.delete(p.key);
  queue(item).set([]);
}

export const composer = part("Composer", () => import("./Composer"));

export function ComposerStub(props: StubProps) {
  const { io, thread, ro, eager } = props;
  const k = draftKey(io.view.id, thread);
  const d = useStore(drafts)[k] ?? EMPTY;
  const id = useId();
  const ta = useRef<HTMLTextAreaElement>(null);
  const got = useRef<ComponentType<ComposerProps> | null>(null);
  const ime = useRef(false);
  const sel = useRef<Sel | undefined>(undefined);
  const [C, setC] = useState<ComponentType<ComposerProps> | null>(null);
  const [s, setS] = useState<"idle" | "busy" | "failed" | "offline" | "stale">("idle");
  const retried = useRef(false);
  const swap = () => {
    const el = ta.current;
    // An IME composition in progress would be cut off: swap on compositionend.
    if (!got.current || ime.current) return;
    if (el)
      sel.current = {
        start: el.selectionStart,
        end: el.selectionEnd,
        focus: document.activeElement === el,
      };
    setC(() => got.current);
  };
  const load = () => {
    if (ro || got.current) return;
    setS("busy");
    composer.load().then(
      (m) => {
        got.current = m.Composer;
        swap();
      },
      () => {
        // A second failure after Retry: most likely the app was updated under this tab and the chunk is gone (404).
        if (!retried.current) return setS("failed");
        // Offline, a reload would land on the browser's offline page: keep Retry.
        if (!navigator.onLine) return setS("offline");
        if (dirty(io.view.id)) setS("stale");
        else location.reload();
      },
    );
  };
  const retry = () => {
    retried.current = true;
    load();
  };
  useEffect(() => {
    if (eager) load();
  }, []);
  // F6: a file drag must be cancelled here, or drop never fires and the browser opens the file.
  const over = (e: DragEvent) => e.dataTransfer?.types.includes("Files") && e.preventDefault();
  // F4: files never become a browser navigation; once the editor loads they go to its upload flow.
  const take = (e: ClipboardEvent | DragEvent) => {
    const fs = ("clipboardData" in e ? e.clipboardData : e.dataTransfer)?.files;
    if (!fs?.length) return;
    e.preventDefault();
    if (ro) return;
    const list = [...fs];
    load();
    composer.load().then(
      (m) => m.files(io.view.id, k, list),
      () => {},
    );
  };

  if (C) return <C {...props} sel={sel.current} />;
  const isNew = thread === "new";
  return (
    <div class={`px-field px-field--area px-composer${ro ? " px-field--readonly" : ""}`}>
      <label class="px-field__label" for={id}>
        {isNew ? "Message" : "Reply"}
      </label>
      <div class="px-field__box" aria-busy={s === "busy"}>
        <textarea
          ref={ta}
          id={id}
          class="px-field__input"
          rows={3}
          value={d.body}
          placeholder={isNew ? undefined : REPLY_PLACEHOLDER}
          readOnly={ro}
          onPointerEnter={() => ro || composer.prefetch()}
          onFocus={load}
          onPaste={take}
          onDrop={take}
          onDragEnter={over}
          onDragOver={over}
          onInput={(e) => {
            edit(k, { body: e.currentTarget.value });
            load();
          }}
          onCompositionStart={() => {
            ime.current = true;
          }}
          onCompositionEnd={() => {
            ime.current = false;
            swap();
          }}
        />
      </div>
      {(s === "failed" || s === "offline") && (
        <p class="px-composer__err" role="alert">
          {s === "offline" ? EDITOR_OFFLINE : EDITOR_FAILED}{" "}
          <Button size="sm" onClick={retry}>
            Retry
          </Button>
        </p>
      )}
      {s === "stale" && (
        <p class="px-composer__err" role="alert">
          {EDITOR_UPDATED}{" "}
          <Button size="sm" onClick={() => location.reload()}>
            Reload
          </Button>
        </p>
      )}
    </div>
  );
}
