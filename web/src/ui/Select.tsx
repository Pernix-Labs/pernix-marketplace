import type { ComponentChildren } from "preact";
import { createContext } from "preact";
import { useId, useRef, useState } from "preact/hooks";
import { Avatar, logoFor } from "./Avatar";
import { BottomSheet } from "./BottomSheet";
import { Icon } from "./Icon";
import { Menu, type MenuGroup } from "./Menu";
import { useMobile } from "./media";
import { FieldShell, type FieldText, helpAttrs } from "./TextField";
import "./controls.css";

export type SelectOption = {
  value: string;
  label: string;
  /** Agent name whose logo shows before the label. */
  avatar?: string;
  group?: string;
  /** Listed but not choosable; `helper` says why (DS19). */
  disabled?: boolean;
  helper?: string;
};

/** Closes the open menu; read by a `head` line that saves and then picks. */
export const MenuClose = createContext<() => void>(() => {});

type Common = FieldText & {
  options: SelectOption[];
  empty?: string;
  /** A line in the open menu, outside its list (`Menu` head). */
  head?: ComponentChildren;
  placeholder?: string;
  size?: "md" | "touch";
  disabled?: boolean;
  readOnly?: boolean;
  avatar?: string;
};

export type SelectProps = Common &
  (
    | { multiple?: false; value: string | null; onChange: (value: string) => void }
    | { multiple: true; value: string[]; onChange: (value: string[]) => void }
  );

export function Select(props: SelectProps) {
  const {
    label,
    helper,
    error,
    mark,
    options,
    placeholder,
    size = "md",
    disabled,
    readOnly,
  } = props;
  const id = useId();
  const mobile = useMobile();
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const close = () => setOpen(false);
  const chosen = props.multiple ? props.value : props.value === null ? [] : [props.value];
  const labelOf = (v: string) => options.find((o) => o.value === v)?.label ?? v;
  const toggle = (v: string) => {
    if (props.multiple)
      props.onChange(chosen.includes(v) ? chosen.filter((c) => c !== v) : [...chosen, v]);
    else props.onChange(v);
  };

  const groups: MenuGroup[] = [];
  for (const o of options) {
    if (groups[groups.length - 1]?.label !== o.group || !groups.length)
      groups.push({ label: o.group, items: [] });
    const g = groups[groups.length - 1];
    g.items.push({
      label: o.label,
      avatar: o.avatar,
      checked: chosen.includes(o.value),
      keepOpen: props.multiple,
      disabled: o.disabled,
      helper: o.helper,
      onSelect: () => toggle(o.value),
    });
  }
  const av = props.avatar !== undefined && (
    <span class="px-select__avatar" aria-hidden="true">
      <Avatar name={props.avatar} agent={logoFor(props.avatar)} size="sm" />
    </span>
  );
  const menu = open && (
    <Menu
      label={label}
      groups={groups}
      empty={props.empty}
      head={props.head}
      onClose={close}
      opener={button}
    />
  );

  return (
    <FieldShell
      id={id}
      label={label}
      helper={helper}
      error={error}
      mark={mark}
      size={size}
      disabled={disabled}
      readOnly={readOnly}
    >
      {props.multiple &&
        chosen.map((v) => (
          <span key={v} class="px-token">
            {labelOf(v)}
            {!readOnly && !disabled && (
              <button
                type="button"
                class="px-token__remove"
                aria-label={`Remove ${labelOf(v)}`}
                onClick={() => toggle(v)}
              >
                <Icon name="close" />
              </button>
            )}
          </span>
        ))}
      {av}
      {readOnly ? (
        <input
          class={`px-select${props.multiple ? " px-sr-only" : ""}`}
          {...helpAttrs(id, { label, helper, error, mark })}
          readOnly
          aria-readonly="true"
          value={chosen.map(labelOf).join(", ")}
        />
      ) : (
        <button
          ref={button}
          type="button"
          class="px-select"
          {...helpAttrs(id, { label, helper, error, mark })}
          disabled={disabled}
          aria-haspopup="menu"
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
        >
          <span class={`px-select__value${chosen.length ? "" : " px-select__value--empty"}`}>
            {props.multiple
              ? chosen.length
                ? ""
                : placeholder
              : (chosen.map(labelOf)[0] ?? placeholder)}
          </span>
          <Icon name="chevron-down" />
        </button>
      )}
      <MenuClose.Provider value={close}>
        {menu &&
          (mobile ? (
            <BottomSheet title={label} onClose={close} closeOnOutside>
              {menu}
            </BottomSheet>
          ) : (
            menu
          ))}
      </MenuClose.Provider>
    </FieldShell>
  );
}
