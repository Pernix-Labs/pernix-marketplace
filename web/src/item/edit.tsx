import "./edit.css";
import type { ComponentChildren, RefObject } from "preact";
import { useRef, useState } from "preact/hooks";
import type { ItemType, ItemView } from "../api";
import { MatrixPickers } from "../assign/Pickers";
import { CATEGORY_OPTIONS, PRIORITY_OPTIONS, sizeOptions, TYPES } from "../form/options";
import { Skips } from "../form/Skips";
import { type FormValues, fromView, retype } from "../form/state";
import {
  AGENT_HELPER,
  CANCEL,
  CHOOSE_SIZE,
  EFFORT_HELPER,
  fieldKeyLabel,
  modelHelper,
  RECONNECT,
} from "../form/text";
import { useLive } from "../live";
import { typeLabel } from "../text/labels";
import { BottomSheet } from "../ui/BottomSheet";
import { Button } from "../ui/Button";
import { Menu, type MenuGroup } from "../ui/Menu";
import { Popover } from "../ui/Popover";
import type { Msg } from "./editSave";
import type { Key } from "./rows";

export { Keys } from "../client/assign";
export { noteFor } from "../form/note";
export { fromView } from "../form/state";
export { remote, rowBase, submit } from "./editSave";

/** One Details field's editor: a Menu for a choice row, a Popover with Cancel and Save for Skips and Agent and model; a sheet on phone. */
export function Editor({
  field,
  name,
  view,
  base,
  note,
  noteId,
  busy,
  mobile,
  opener,
  onClose,
}: {
  field: Key;
  name: string;
  view: ItemView;
  base: FormValues;
  note: Msg;
  noteId: string;
  busy: boolean;
  mobile: boolean;
  opener: RefObject<HTMLElement | null>;
  onClose(draft: FormValues | null): void;
}) {
  const { writable } = useLive();
  const [draft, setDraft] = useState(base);
  const set = (p: Partial<FormValues>) => setDraft((d) => ({ ...d, ...p }));
  const [typed, setTyped] = useState<FormValues | null>(null);
  const picked = useRef<FormValues | null>(null);
  // A type pick that still needs a size keeps the menu: Menu closes after every pick, and that one close is ignored.
  const hold = useRef(false);

  const shown: Msg = note ?? (writable ? null : { tone: "note", text: RECONNECT });
  const msg = shown && (
    <p
      id={noteId}
      class={shown.tone === "error" ? "px-edit__msg px-edit__msg--error" : "px-edit__msg"}
      role={shown.tone === "error" ? "alert" : "status"}
    >
      {shown.text}
    </p>
  );

  if (field !== "agent" && field !== "skips") {
    // A pick applies to the row's base, the value the row shows now (design "Submit"); a type pick waiting for its size is `typed`.
    const from = typed ?? base;
    const now = fromView(view);
    const pick = (p: Partial<FormValues>) => {
      picked.current = { ...from, ...p };
    };
    const one = (os: { value: string; label: string }[], cur: string, p: (v: string) => void) =>
      os.map((o) => ({
        label: o.label,
        checked: o.value === cur,
        disabled: !writable,
        onSelect: () => p(o.value),
      }));
    const groups: MenuGroup[] =
      field === "type"
        ? [
            {
              items: one(
                TYPES.map((t) => ({ value: t, label: typeLabel(t) })),
                typed ? typed.type : now.type,
                (t) => {
                  const next = { ...from, ...retype(from, t as ItemType, true, base) };
                  if (next.size === "" && next.type !== "task") {
                    hold.current = true;
                    setTyped(next);
                  } else picked.current = next;
                },
              ),
            },
            ...(from.size === "" && from.type !== "task"
              ? [
                  {
                    label: CHOOSE_SIZE,
                    items: one(sizeOptions(from.type), "", (s) =>
                      pick({ size: s as FormValues["size"] }),
                    ),
                  },
                ]
              : []),
          ]
        : [
            {
              items:
                field === "priority"
                  ? one(PRIORITY_OPTIONS, now.priority, (p) =>
                      pick({ priority: p as FormValues["priority"] }),
                    )
                  : field === "category"
                    ? one(CATEGORY_OPTIONS, now.category, (c) =>
                        pick({ category: c as FormValues["category"] }),
                      )
                    : one(sizeOptions(from.type), now.size, (s) =>
                        pick({ size: s as FormValues["size"] }),
                      ),
            },
          ];
    const close = () => {
      if (hold.current) {
        hold.current = false;
        return;
      }
      onClose(picked.current);
    };
    const menu = (head?: ComponentChildren) => (
      <Menu
        label={fieldKeyLabel(field)}
        groups={groups}
        head={head}
        onClose={close}
        opener={opener}
      />
    );
    // The sheet grows upward, so a message above its menu leaves the items in place; on desktop it is the panel's line away from the value.
    return mobile ? (
      <BottomSheet title={fieldKeyLabel(field)} onClose={() => onClose(null)}>
        {msg}
        {menu()}
      </BottomSheet>
    ) : (
      menu(msg)
    );
  }

  const size = mobile ? "touch" : "md";
  const body =
    field === "skips" ? (
      <Skips
        values={draft}
        set={set}
        field={(_k, helper) => ({ readOnly: false, helper })}
        mobile={mobile}
        baseSkips={base.skips}
      />
    ) : (
      <MatrixPickers
        values={draft}
        saved={{ agent: view.agent ?? "", model: view.model ?? "", effort: view.effort ?? "" }}
        state={{
          agent: { readOnly: false, helper: AGENT_HELPER },
          model: { readOnly: false, helper: draft.agent ? modelHelper(draft.agent) : undefined },
          effort: { readOnly: false, helper: EFFORT_HELPER },
        }}
        size={size}
        onChange={(p) => set(p as Partial<FormValues>)}
        // The read-only Agent field the popup focused first is replaced when the list arrives.
        aim="focus"
      />
    );
  const btn = mobile ? "touch" : "sm";
  const footer = [
    <Button key="c" variant="secondary" size={btn} onClick={() => onClose(null)}>
      {CANCEL}
    </Button>,
    <Button
      key="s"
      variant="primary"
      size={btn}
      disabled={!writable}
      title={writable ? undefined : RECONNECT}
      aria-busy={busy}
      aria-disabled={busy || undefined}
      onClick={() => {
        if (!busy) onClose(draft);
      }}
    >
      {busy && <span class="px-edit__spin" aria-hidden="true" />}
      Save
    </Button>,
  ];
  if (mobile)
    return (
      <BottomSheet title={name} onClose={() => onClose(null)} footer={footer}>
        <div class="px-edit__body">
          {body}
          {msg}
        </div>
      </BottomSheet>
    );
  return (
    <Popover label={name} onClose={() => onClose(null)} opener={opener}>
      <div class="px-edit__body">
        {body}
        {msg}
      </div>
      <div class="px-edit__foot">{footer}</div>
    </Popover>
  );
}
