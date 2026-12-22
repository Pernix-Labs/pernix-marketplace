import "./upload.css";
import { useEffect, useId, useRef } from "preact/hooks";
import type { Applied, EventView, ItemView, NewAttachment, Staged } from "../api";
import { upload } from "../client/attachments";
import type { Fail, Result } from "../client/http";
import { newKey } from "../client/key";
import { command } from "../client/routes";
import type { EditorApi, Spot } from "../editor/MarkdownEditor";
import { useLive } from "../live";
import { store, useStore } from "../store";
import type { Seg } from "../text/labels";
import { ruleSegs } from "../text/rules";
import { RECONNECT } from "../threads/title";
import { Button } from "../ui/Button";
import { Segs } from "../ui/TermLink";
import { openImage } from "./ImageView";
import {
  bytes,
  COULDNT_UPLOAD,
  IMAGES_ADDED,
  limitText,
  REMOVE,
  RETRY,
  uploadingText,
} from "./text";

export { display } from "./display";
export { openImage };

/** DS7: one staged upload. `id` doubles as the Idempotency-Key, so Retry reuses it. */
export type Upload = {
  id: string;
  file: File;
  state: "uploading" | "done" | "failed";
  staged?: Staged;
  error?: Seg[];
};

/** Every limit comes from the daemon's refusal (R6.6). */
export function uploadError(f: Fail, size: number): Seg[] {
  if (f.type !== "api") return [COULDNT_UPLOAD];
  const d = f.error.detail;
  if ("too-large" in d) return [limitText(size, d["too-large"].limit)];
  if ("rule" in d) return ruleSegs(d.rule, {}, f.error.message);
  return [f.error.message];
}

/** Pass `id` (the failed upload's) to retry with the same key. */
export async function start(
  item: string | null,
  file: File,
  on: (u: Upload) => void,
  id: string = newKey(),
): Promise<Upload> {
  on({ id, file, state: "uploading" });
  const r = await upload(item, file, file.type, id);
  const u: Upload = r.ok
    ? { id, file, state: "done", staged: r.value }
    : { id, file, state: "failed", error: uploadError(r.fail, file.size) };
  on(u);
  return u;
}

/** Only for a `done` upload. */
export function toNew(u: Upload): NewAttachment {
  const s = u.staged as Staged;
  const ext = typeof s.media === "string" ? (s.media === "markdown" ? "md" : s.media) : "bin";
  return {
    name: u.file.name || `pasted-image.${ext}`,
    media: s.media,
    size: s.size,
    hash: s.hash,
    lines: s.lines,
  };
}

export function addedId(events: EventView[]): string | undefined {
  for (const e of events) {
    const op = "op" in e.detail ? e.detail.op : null;
    if (op && typeof op === "object" && "attachment-added" in op) return op["attachment-added"];
  }
}

export async function addFile(
  item: string,
  u: Upload,
  key: string,
): Promise<{ r: Result<Applied>; id?: string }> {
  const r = await command(item, { kind: "add-attachment", ...toNew(u) }, key);
  return { r, id: r.ok ? addedId(r.value.events) : undefined };
}

/** A file that is not an image shows as name + size. `off`: id of the offline hint (DS12). */
export function UploadRow({
  u,
  onRetry,
  onRemove,
  ro,
  off,
}: {
  u: Upload;
  onRetry: () => void;
  onRemove: () => void;
  ro?: boolean;
  off?: string;
}) {
  const size = u.file.size;
  const dis = { disabled: !!off, "aria-describedby": off };
  return (
    <div class="px-upload">
      <span class="px-upload__name">{u.file.name || "pasted-image"}</span>
      {u.state === "uploading" ? (
        <>
          <span>{uploadingText(size)}</span>
          <span class="px-upload__bar" role="progressbar" aria-label={uploadingText(size)} />
        </>
      ) : (
        <>
          <span>{bytes(size)}</span>
          {!ro && u.state === "failed" && (
            <Button size="sm" onClick={onRetry} {...dis}>
              {RETRY}
            </Button>
          )}
          {!ro && (
            <Button size="sm" variant="ghost" onClick={onRemove} {...dis}>
              {REMOVE}
            </Button>
          )}
          {u.state === "failed" && (
            <p class="px-upload__err" role="alert">
              <Segs segs={u.error ?? []} />
            </p>
          )}
        </>
      )}
    </div>
  );
}

/** Display only: the daemon still decides what it accepts (R6.6). */
const isPic = (f: File) => /^image\/(png|jpeg|gif|webp)$/.test(f.type);
const nameOf = (u: Upload) => u.file.name || "pasted-image";

/** Drawn from the file in the browser on a canvas, as the CSP allows no object URLs; the bitmap is closed at once. */
function Thumb({ file }: { file: File }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let live = true;
    createImageBitmap(file).then(
      (b) => {
        const c = ref.current;
        if (live && c) {
          const k = Math.min(1, 160 / Math.max(b.width, b.height));
          c.width = Math.max(1, Math.round(b.width * k));
          c.height = Math.max(1, Math.round(b.height * k));
          c.getContext("2d")?.drawImage(b, 0, 0, c.width, c.height);
        }
        b.close();
      },
      () => {},
    );
    return () => {
      live = false;
    };
  }, [file]);
  return <canvas ref={ref} class="px-upload__pic" />;
}

/** `at`: the attachment id once the image is on the item; only then it opens in the image view. */
type Shown = Upload & { at?: string };

function ThumbRow({
  u,
  onOpen,
  onRetry,
  onRemove,
  ro,
  off,
}: {
  u: Shown;
  onOpen?: (thumb: HTMLElement) => void;
  onRetry: () => void;
  onRemove: () => void;
  ro?: boolean;
  off?: string;
}) {
  const name = nameOf(u);
  const dis = { disabled: !!off, "aria-describedby": off };
  const label = <span class="px-sr-only">{name}</span>;
  return (
    <div class="px-upload px-upload--thumb" title={name}>
      {onOpen ? (
        <button type="button" class="px-upload__open" onClick={(e) => onOpen(e.currentTarget)}>
          <Thumb file={u.file} />
          {label}
        </button>
      ) : (
        <>
          <Thumb file={u.file} />
          {label}
        </>
      )}
      {u.state === "uploading" ? (
        <span class="px-upload__bar" role="progressbar" aria-label={uploadingText(u.file.size)}>
          <span class="px-sr-only">{uploadingText(u.file.size)}</span>
        </span>
      ) : (
        !ro && (
          <span class="px-upload__acts">
            {u.state === "failed" && (
              <Button size="sm" onClick={onRetry} {...dis}>
                {RETRY}
              </Button>
            )}
            <Button size="sm" variant="ghost" onClick={onRemove} {...dis}>
              {REMOVE}
            </Button>
          </span>
        )
      )}
      {u.state === "failed" && (
        <p class="px-upload__err" role="alert">
          <Segs segs={u.error ?? []} />
        </p>
      )}
    </div>
  );
}

export function Uploads<U extends Shown>({
  list,
  item,
  onRetry,
  onRemove,
  ro,
  off,
}: {
  list: U[];
  item?: string | null;
  onRetry: (u: U) => void;
  onRemove: (u: U) => void;
  ro?: boolean;
  off?: string;
}) {
  const pics = list.filter((u) => isPic(u.file));
  const all = pics.flatMap((u) =>
    u.at && u.staged ? [{ id: u.at, name: nameOf(u), media: u.staged.media }] : [],
  );
  return (
    <>
      {pics.length > 0 && (
        <div class="px-uploads">
          {pics.map((u) => {
            const a = all.find((x) => x.id === u.at);
            return (
              <ThumbRow
                key={u.id}
                u={u}
                ro={ro}
                off={off}
                onOpen={
                  item && a && u.state === "done" ? (t) => openImage(t, item, a, all) : undefined
                }
                onRetry={() => onRetry(u)}
                onRemove={() => onRemove(u)}
              />
            );
          })}
        </div>
      )}
      {list
        .filter((u) => !isPic(u.file))
        .map((u) => (
          <UploadRow
            key={u.id}
            u={u}
            ro={ro}
            off={off}
            onRetry={() => onRetry(u)}
            onRemove={() => onRemove(u)}
          />
        ))}
    </>
  );
}

type SetView = (v: ItemView, e?: EventView[]) => void;
/** A description image row (form edit page, `api` + `spot`: where its markdown goes) or an Attachments card row (`set`). */
type Row = Shown & {
  item: string;
  key: string;
  spot?: Spot;
  api?: { current?: EditorApi };
  set?: SetView;
};
/** Module store so the form group holds only the trigger; rows leave when their editor unmounts. */
const rows = store<Record<string, Row>>({});
const put = (r: Row) => rows.set({ ...rows.get(), [r.id]: r });
/** Later results only update a row still in the store, so Remove and an owner's unmount stick. */
const update = (r: Row) => void (rows.get()[r.id] && put(r));
const drop = (keep: (r: Row) => boolean) =>
  rows.set(Object.fromEntries(Object.entries(rows.get()).filter(([, r]) => keep(r))));

/** DS10/D5: upload, add to the item (its itemView stays out of the form), insert at the gesture's spot. */
export function addImages(item: string, files: File[], spot: Spot, api: Row["api"]) {
  for (const file of files) {
    // The add key is the row's own: the upload's id keys a different route, Retry reuses both.
    const id = newKey();
    addImage({ item, spot, api, file, id, key: newKey(), state: "uploading" });
  }
}

export async function addImage(row: Row) {
  // A staged file stays "uploading" until its add lands: the form's Save waits on it (F2).
  const u = await start(
    row.item,
    row.file,
    (u) =>
      (u.state === "uploading" ? put : u.state === "failed" ? update : () => {})({ ...row, ...u }),
    row.id,
  );
  if (u.state !== "done") return;
  const { r, id: at } = await addFile(row.item, u, row.key);
  if (!at)
    return update({
      ...row,
      ...u,
      state: "failed",
      error: r.ok ? [] : uploadError(r.fail, u.file.size),
    });
  if (row.api) {
    // Removed, or its editor unmounted: never write into an editor that is gone.
    if (!rows.get()[row.id]) return;
    update({ ...row, ...u, at });
    return row.api.current?.insertAt(`![${toNew(u).name}](${at})`, row.spot as Spot);
  }
  drop((x) => x.id !== row.id);
  if (r.ok && r.value.itemView) row.set?.(r.value.itemView, r.value.events);
}

/** DS9: Attachments card "Add file", one add key per file; on success the row leaves and the view is set. */
export function addFiles(item: string, files: File[], set?: SetView) {
  for (const file of files)
    addImage({
      item,
      file,
      id: newKey(),
      key: newKey(),
      state: "uploading",
      set,
    });
}

/** Attachments card rows of `item`; kept in the module store across unmount (R9.3). */
export function FileRows({ item, ro, off }: { item: string; ro?: boolean; off?: string }) {
  const list = Object.values(useStore(rows)).filter((r) => r.item === item && !r.api);
  return (
    <>
      {list.map((u) => (
        <UploadRow
          key={u.id}
          u={u}
          ro={ro}
          off={off}
          onRetry={() => addImage(u)}
          onRemove={() => drop((r) => r.id !== u.id)}
        />
      ))}
    </>
  );
}

/** Description image rows of `item`; a removed row's attachment stays on the item. */
export function ImageRows({ item, onBusy }: { item: string; onBusy?: (b: boolean) => void }) {
  const list = Object.values(useStore(rows)).filter((r) => r.item === item && r.api);
  const hint = useId();
  const off = useLive().writable || !list.length ? undefined : hint;
  const busy = list.some((r) => r.state === "uploading");
  useEffect(() => onBusy?.(busy), [busy]);
  useEffect(() => () => drop((r) => r.item !== item || !r.api), [item]);
  return (
    <>
      <Uploads
        list={list}
        item={item}
        off={off}
        onRetry={addImage}
        onRemove={(u) => drop((r) => r.id !== u.id)}
      />
      {list.length > 0 && <p class="px-field__helper">{IMAGES_ADDED}</p>}
      {off && (
        <p id={off} class="px-field__helper">
          {RECONNECT}
        </p>
      )}
    </>
  );
}
