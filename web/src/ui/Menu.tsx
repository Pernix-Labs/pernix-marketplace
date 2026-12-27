import type { ComponentChildren, RefObject } from "preact";
import { useRef } from "preact/hooks";
import { Avatar, logoFor } from "./Avatar";
import { Icon } from "./Icon";
import { useOnScreen, usePopup } from "./onScreen";

export type MenuItem = {
  label: string;
  /** Agent name whose logo shows before the label. */
  avatar?: string;
  onSelect: () => void;
  checked?: boolean;
  /** Shown, not choosable (`aria-disabled`); `helper` says why. */
  disabled?: boolean;
  helper?: string;
  /** A checkbox row: choosing toggles it and the menu stays open. */
  keepOpen?: boolean;
};

export type MenuGroup = { label?: string; items: MenuItem[] };

/** The caller positions it (`.px-menu` is absolute, moved only to stay on screen) and unmounts it in `onClose`. */
export function Menu({
  label,
  groups,
  empty = "Nothing to choose from",
  head,
  onClose,
  opener: button,
}: {
  label: string;
  groups: MenuGroup[];
  empty?: string;
  /** A line outside the menu role, on the panel's side away from the opener (`.px-menu__head`). Pass `null` from the first render on, so the items never remount when it appears. */
  head?: ComponentChildren;
  onClose: () => void;
  /** The toggle button: its own click closes the menu, so pointerdown there is not "outside". */
  opener: RefObject<HTMLElement | null>;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useOnScreen(ref, button);

  usePopup(
    ref,
    onClose,
    (root) =>
      root.querySelector<HTMLElement>('[aria-checked="true"]') ??
      root.querySelector<HTMLElement>('[role^="menuitem"]'),
    button,
  );

  const onKeyDown = (e: KeyboardEvent) => {
    const items = [...(ref.current?.querySelectorAll<HTMLElement>('[role^="menuitem"]') ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const move = (i: number) => {
      e.preventDefault();
      items[(i + items.length) % items.length]?.focus();
    };
    if (e.key === "ArrowDown") move(at + 1);
    else if (e.key === "ArrowUp") move(Math.max(at, 0) - 1);
    else if (e.key === "Home") move(0);
    else if (e.key === "End") move(items.length - 1);
    else if (e.key === "Tab") onClose();
  };

  const select = (item: MenuItem) => {
    if (item.disabled) return;
    item.onSelect();
    if (!item.keepOpen) onClose();
  };

  const shown: MenuGroup[] = groups.some((g) => g.items.length)
    ? groups
    : [{ items: [{ label: empty, disabled: true, onSelect: () => {} }] }];

  const list = (
    <div
      ref={head === undefined ? ref : undefined}
      class={head === undefined ? "px-menu" : "px-menu__list"}
      role="menu"
      aria-label={label}
      tabIndex={-1}
      onKeyDown={head === undefined ? onKeyDown : undefined}
    >
      {shown.map((g, gi) => (
        // biome-ignore lint/a11y/useSemanticElements: the ARIA menu pattern groups items with role="group", not fieldset
        <div key={g.label ?? gi} class="px-menu__group" role="group" aria-label={g.label}>
          {g.label && (
            <div class="px-menu__label" aria-hidden="true">
              {g.label}
            </div>
          )}
          {g.items.map((item) => (
            // biome-ignore lint/a11y/useAriaPropsSupportedByRole: role is menuitemradio or menuitemcheckbox whenever aria-checked is set
            <button
              key={item.label}
              type="button"
              tabIndex={-1}
              class="px-menu__item"
              role={
                item.checked === undefined
                  ? "menuitem"
                  : item.keepOpen
                    ? "menuitemcheckbox"
                    : "menuitemradio"
              }
              aria-checked={item.checked}
              aria-disabled={item.disabled}
              onClick={() => select(item)}
            >
              {item.avatar && (
                <span class="px-menu__avatar" aria-hidden="true">
                  <Avatar name={item.avatar} agent={logoFor(item.avatar)} size="sm" />
                </span>
              )}
              <span class="px-menu__text">
                {item.label}
                {item.helper && <span class="px-menu__helper">{item.helper}</span>}
              </span>
              {item.checked && <Icon name="check" />}
            </button>
          ))}
        </div>
      ))}
    </div>
  );
  return head === undefined ? (
    list
  ) : (
    // biome-ignore lint/a11y/noStaticElementInteractions: the panel takes the focus a press on its note or padding gives, so it moves through its menu's items
    <div ref={ref} class="px-menu" tabIndex={-1} onKeyDown={onKeyDown}>
      {list}
      {head && <div class="px-menu__head">{head}</div>}
    </div>
  );
}
