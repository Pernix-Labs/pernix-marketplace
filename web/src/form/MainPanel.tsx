import { useRef, useState } from "preact/hooks";
import type { ItemType } from "../api";
import { type EditorApi, MarkdownEditor } from "../editor/MarkdownEditor";
import { Link } from "../router";
import { typeLabel } from "../text/labels";
import { Copyable } from "../ui/Copyable";
import { Radio } from "../ui/Radio";
import { TextField } from "../ui/TextField";
import { toast } from "../ui/toasts";
import type { FieldKey, FormValues } from "./state";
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

type Mod = typeof import("../attach/upload");

export function MainPanel({
  values: v,
  set,
  field,
  mobile,
  item,
  followUp,
  roHelp,
  onUploading,
}: PanelProps & {
  item: string | null;
  followUp: string | null;
  /** Helper under a read-only description (Done, Abandoned or another login's item). */
  roHelp: string | null;
  onUploading?: (b: boolean) => void;
}) {
  const type = field("type", TYPE_HELPER);
  const title = field("title", TITLE_HELPER);
  const desc = field("description");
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
          onChange={(t) => set({ type: t as ItemType })}
        />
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
