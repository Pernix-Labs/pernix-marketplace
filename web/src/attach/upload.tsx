import "./upload.css";
import type { Applied, EventView, NewAttachment, Staged } from "../api";
import type { Fail, Result } from "../client/http";
import { command, upload } from "../client/routes";
import type { EditorApi, Spot } from "../editor/MarkdownEditor";
import { ruleText } from "../text/rules";
import { Button } from "../ui/Button";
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
export { ImageView } from "./ImageView";

/** DS7: one staged upload. `id` doubles as the Idempotency-Key, so Retry reuses it. */
export type Upload = {
  id: string;
  file: File;
  state: "uploading" | "done" | "failed";
  staged?: Staged;
  error?: string;
};

/** Every limit comes from the daemon's refusal (R6.6). */
export function uploadError(f: Fail, size: number): string {
  if (f.type !== "api") return COULDNT_UPLOAD;
  const d = f.error.detail;
  if ("too-large" in d) return limitText(size, d["too-large"].limit);
  if ("rule" in d) return ruleText(d.rule, {}, f.error.message);
  return f.error.message;
}

/** Pass `id` (the failed upload's) to retry with the same key. */
export async function start(
  item: string,
  file: File,
  on: (u: Upload) => void,
  id: string = crypto.randomUUID(),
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

/** No local thumbnail: pasted images show name + size only (DV2). */
export function UploadRow({
  u,
  onRetry,
  onRemove,
}: {
  u: Upload;
  onRetry: () => void;
  onRemove: () => void;
}) {
  const size = u.file.size;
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
          {u.state === "failed" && (
            <Button size="sm" onClick={onRetry}>
              {RETRY}
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={onRemove}>
            {REMOVE}
          </Button>
          {u.state === "failed" && (
            <p class="px-upload__err" role="alert">
              {u.error}
            </p>
          )}
        </>
      )}
    </div>
  );
}

export type Rows = Record<string, Upload & { spot: Spot }>;
type SetRows = (f: (r: Rows) => Rows) => void;

/** DS10/D5: upload, add to the item (its itemView stays out of the form), insert at the gesture's spot. */
export async function addImage(
  item: string,
  file: File,
  spot: Spot,
  api: EditorApi | undefined,
  rows: SetRows,
  id?: string,
) {
  const put = (u: Upload) => rows((r) => ({ ...r, [u.id]: { ...u, spot } }));
  const u = await start(item, file, put, id);
  if (u.state !== "done") return;
  // Own key: the upload's id keys a different route.
  const { r, id: at } = await addFile(item, u, crypto.randomUUID());
  if (at) api?.insertAt(`![${toNew(u).name}](${at})`, spot);
  else put({ ...u, state: "failed", error: r.ok ? "" : uploadError(r.fail, file.size) });
}

/** Description image rows (form edit page); a removed row's attachment stays on the item. */
export function ImageRows({
  item,
  rows,
  set,
  api,
}: {
  item: string;
  rows: Rows;
  set: SetRows;
  api: { current?: EditorApi };
}) {
  const list = Object.values(rows);
  return (
    <>
      {list.map((u) => (
        <UploadRow
          key={u.id}
          u={u}
          onRetry={() => addImage(item, u.file, u.spot, api.current, set, u.id)}
          onRemove={() => set(({ [u.id]: _, ...r }) => r)}
        />
      ))}
      {list.length > 0 && <p class="px-field__helper">{IMAGES_ADDED}</p>}
    </>
  );
}
