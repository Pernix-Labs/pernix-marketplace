import type { RefObject } from "preact";
import { useRef, useState } from "preact/hooks";
import type { Category, ItemType, Priority } from "../api";
import { type EditorApi, MarkdownEditor } from "../editor/MarkdownEditor";
import { Link } from "../router";
import { categoryLabel, NOT_SET, priorityLabel, sizeLabel, typeLabel } from "../text/labels";
import { Copyable } from "../ui/Copyable";
import { Radio } from "../ui/Radio";
import { Select } from "../ui/Select";
import { TextField } from "../ui/TextField";
import { toast } from "../ui/toasts";
import { type FieldKey, type FormValues, retype, SIZES } from "./state";
import {
  DESCRIPTION_HELPER,
  DESCRIPTION_PLACEHOLDER,
  fieldKeyLabel,
  followUpOf,
  IMAGES_AFTER_CREATE,
  IMAGES_HELPER,
  TITLE_HELPER,
  TYPE_HELPER,
  UPLOAD_LOAD_FAILED,
} from "./text";

/** Read-only flag, helper (lock, live note or default) and error of one field, decided by the page. */
export type FieldState = { readOnly: boolean; helper?: string; error?: string };
export type PanelProps = {
  values: FormValues;
  set: (patch: Partial<FormValues>) => void;
  field: (k: FieldKey, helper?: string) => FieldState;
  mobile: boolean;
};

const TYPES: ItemType[] = ["task", "spec", "spike"];
const PRIORITY_OPTIONS = (["low", "medium", "high", "urgent"] as Priority[]).map((p) => ({
  value: p,
  label: priorityLabel(p),
}));
const CATEGORY_OPTIONS = (["feature", "bug", "nfr", "chore"] as Category[]).map((c) => ({
  value: c,
  label: categoryLabel(c),
}));

type Mod = typeof import("../attach/upload");

export function MainPanel({
  values: v,
  set,
  field,
  mobile,
  item,
  saved = null,
  followUp,
  sizeHelp,
  roHelp,
  onUploading,
  submit,
}: PanelProps & {
  item: string | null;
  /** The item's saved type and size as a form; absent or null on create. */
  saved?: Pick<FormValues, "type" | "size"> | null;
  followUp: string | null;
  sizeHelp?: string | null;
  /** Helper under a read-only description (Done, Abandoned or another login's item). */
  roHelp: string | null;
  onUploading?: (b: boolean) => void;
  submit?: RefObject<HTMLButtonElement | null>;
}) {
  const type = field("type", TYPE_HELPER);
  const title = field("title", TITLE_HELPER);
  const desc = field("description");
  const pri = field("priority");
  const sz = field("size", sizeHelp ?? undefined);
  const cat = field("category");
  const [m, setM] = useState<Mod | null>(null);
  const api = useRef<EditorApi>(undefined);
  return (
    <section class="px-panel px-form__panel">
      <div data-field="type">
        <Radio
          label={fieldKeyLabel("type")}
          helper={type.error ?? type.helper}
          options={TYPES.map((t) => ({ value: t, label: typeLabel(t) }))}
          value={v.type}
          invalid={!!type.error}
          readOnly={type.readOnly}
          onChange={(t) => set(retype(v, t as ItemType, item !== null, saved))}
        />
      </div>
      <div class="px-form__pair">
        <div data-field="priority">
          <Select
            label={fieldKeyLabel("priority")}
            options={PRIORITY_OPTIONS}
            value={v.priority || (item === null ? "medium" : null)}
            placeholder={NOT_SET}
            size={mobile ? "touch" : "md"}
            {...pri}
            onChange={(p) => set({ priority: p as Priority })}
          />
        </div>
        <div data-field="size">
          <Select
            label={fieldKeyLabel("size")}
            options={SIZES[v.type].map((s) => ({ value: s, label: sizeLabel(s) }))}
            value={v.type === "task" ? "tiny" : v.size || null}
            placeholder={NOT_SET}
            size={mobile ? "touch" : "md"}
            {...sz}
            readOnly={sz.readOnly || v.type === "task"}
            onChange={(s) => set({ size: s as FormValues["size"] })}
          />
        </div>
        <div data-field="category">
          <Select
            label={fieldKeyLabel("category")}
            options={CATEGORY_OPTIONS}
            value={v.category || null}
            placeholder={NOT_SET}
            size={mobile ? "touch" : "md"}
            {...cat}
            onChange={(c) => set({ category: c as Category })}
          />
        </div>
      </div>
      <div data-field="title">
        <TextField
          label={fieldKeyLabel("title")}
          size={mobile ? "touch" : "md"}
          value={v.title}
          {...title}
          onInput={(e) => set({ title: e.currentTarget.value })}
        />
        {followUp && (
          <p class="px-form__caption">
            <Copyable text={followUp}>
              <Link href={`/items/${followUp}`}>{followUpOf(followUp)}</Link>
            </Copyable>
          </p>
        )}
      </div>
      <div data-field="description" class={roHelp ? "px-form__ro" : undefined}>
        <MarkdownEditor
          submit={submit}
          value={v.description}
          item={item}
          label={fieldKeyLabel("description")}
          placeholder={DESCRIPTION_PLACEHOLDER}
          error={desc.error}
          helper={roHelp ?? desc.helper ?? (item ? IMAGES_HELPER : DESCRIPTION_HELPER)}
          readOnly={desc.readOnly}
          onInput={(description) => set({ description })}
          imageOff={item ? undefined : IMAGES_AFTER_CREATE}
          onReady={(a) => {
            api.current = a;
          }}
          onFiles={
            item
              ? (files, spot) =>
                  import("../attach/upload").then(
                    (x) => {
                      setM(x);
                      x.addImages(item, files, spot, api);
                    },
                    () => toast("error", UPLOAD_LOAD_FAILED),
                  )
              : undefined
          }
        />
        {m && <m.ImageRows item={item as string} onBusy={onUploading} />}
      </div>
    </section>
  );
}
