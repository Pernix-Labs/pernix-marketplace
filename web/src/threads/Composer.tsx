import { useId, useLayoutEffect, useRef } from "preact/hooks";
import { COULDNT_UPLOAD } from "../attach/text";
import type { Upload } from "../attach/upload";
import { newKey } from "../client/key";
import { MarkdownEditor } from "../editor/MarkdownEditor";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Checkbox } from "../ui/Checkbox";
import { Segs } from "../ui/TermLink";
import {
  type ComposerProps,
  type Draft,
  draftKey,
  draftOf,
  drafts,
  EMPTY,
  edit,
  sentRows,
  settle,
  settleReply,
} from "./ComposerStub";
import { type Io, type Pending, queue, type Sent, send } from "./send";
import { NO_REPLY, RECONNECT, REPLY_PLACEHOLDER, titleLong } from "./text";

type UploadMod = typeof import("../attach/upload");
let up: UploadMod | null = null;
const loadUpload = async () => {
  up ??= await import("../attach/upload");
  return up;
};

/** `start`'s callback: only updates a row `files` added, so a removed or cleared row stays gone. */
export function putUpload(k: string, u: Upload): void {
  const ups = draftOf(k).uploads;
  if (ups.some((x) => x.id === u.id)) edit(k, { uploads: ups.map((x) => (x.id === u.id ? u : x)) });
}

/** Uploads `fs` into draft `k`; also takes files the stub caught before the editor loaded (F4). */
export const files = (item: string, k: string, fs: File[]) => {
  // Rows at once: Reply waits while the upload code loads too (B1).
  const us: Upload[] = fs.map((file) => ({ id: newKey(), file, state: "uploading" }));
  edit(k, { uploads: [...draftOf(k).uploads, ...us] });
  return loadUpload().then(
    (m) => {
      for (const u of us) void m.start(item, u.file, (x) => putUpload(k, x), u.id);
    },
    () =>
      edit(k, {
        error: [COULDNT_UPLOAD],
        uploads: draftOf(k).uploads.filter((u) => !us.includes(u)),
      }),
  );
};

/** R3.3/R4.2: one key per action. A reply clears its draft at once; a new thread keeps it until the 200. */
export async function submit(item: string, thread: string, io: Io): Promise<Sent> {
  const k = draftKey(item, thread);
  const d: Draft = draftOf(k);
  const isNew = thread === "new";
  const images = up ? d.uploads.filter((u) => u.state === "done").map(up.toNew) : [];
  edit(k, isNew ? { error: undefined, titleError: undefined } : { ...EMPTY, error: undefined });
  const p: Pending = {
    key: newKey(),
    thread,
    body: d.body,
    needsReply: d.needsReply,
    images,
    state: "sending",
    at: Date.now(),
    title: (isNew && d.title.trim()) || undefined,
  };
  if (!isNew) sentRows.set(p.key, d.uploads);
  const r = await send(item, p, io);
  if (isNew) settle(k, r, null);
  else settleReply(item, p, r);
  return r;
}

export function Composer({ io, thread, ro, online, mobile, sel, onSent }: ComposerProps) {
  const item = io.view.id;
  const k = draftKey(item, thread);
  const d = useStore(drafts)[k] ?? EMPTY;
  const isNew = thread === "new";
  const pend = useStore(queue(item)).find((p) => isNew && p.thread === "new");
  const posting = !!pend;
  const box = useRef<HTMLDivElement>(null);
  const go = useRef<HTMLButtonElement>(null);
  const hint = useId();
  useLayoutEffect(() => {
    const el = box.current?.querySelector("textarea");
    if (!sel || !el) return;
    if (sel.focus) el.focus();
    el.setSelectionRange(sel.start, sel.end);
  }, []);
  const off =
    !d.body.trim() ||
    d.uploads.some((u) => u.state !== "done") ||
    ro ||
    !online ||
    posting ||
    (isNew && titleLong(d.title));
  return (
    <div class="px-composer" ref={box}>
      {d.error && (
        <p class="px-composer__err" role="alert">
          <Segs segs={d.error} />
        </p>
      )}
      <MarkdownEditor
        submit={go}
        value={d.body}
        onInput={(body) => edit(k, { body })}
        item={item}
        label={isNew ? "Message" : "Reply"}
        placeholder={isNew ? undefined : REPLY_PLACEHOLDER}
        readOnly={ro}
        onFiles={ro ? undefined : (fs) => void files(item, k, fs)}
      />
      {up &&
        d.uploads.map((u) => {
          const m = up as UploadMod;
          return (
            <m.UploadRow
              key={u.id}
              u={u}
              ro={ro}
              off={online ? undefined : hint}
              onRetry={() => void m.start(item, u.file, (x) => putUpload(k, x), u.id)}
              onRemove={() => edit(k, { uploads: draftOf(k).uploads.filter((x) => x.id !== u.id) })}
            />
          );
        })}
      <div class="px-composer__foot">
        <Checkbox
          label={NO_REPLY}
          checked={!d.needsReply}
          disabled={ro}
          onChange={(c) => edit(k, { needsReply: !c })}
        />
        <Button
          ref={go}
          variant="primary"
          size={mobile ? "touch" : "md"}
          disabled={off}
          aria-busy={pend?.state === "sending"}
          aria-describedby={online ? undefined : hint}
          onClick={() => void submit(item, thread, io).then((r) => onSent?.(r))}
        >
          {isNew ? "Post" : "Reply"}
        </Button>
      </div>
      {!online && (
        <p id={hint} class="px-composer__hint">
          {RECONNECT}
        </p>
      )}
    </div>
  );
}
