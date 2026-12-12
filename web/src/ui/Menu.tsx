import type { RefObject } from "preact";
import { useLayoutEffect, useRef } from "preact/hooks";
import { Icon } from "./Icon";
import { useOnScreen } from "./onScreen";

export type MenuItem = {
  label: string;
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
  onClose,
  opener: button,
}: {
  label: string;
  groups: MenuGroup[];
  onClose: () => void;
  /** The toggle button: its own click closes the menu, so pointerdown there is not "outside". */
  opener: RefObject<HTMLElement | null>;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useOnScreen(ref, button);

  // Layout, not passive: Preact defers passive unmount cleanups past paint, so a late focus
  // restore would pull focus back from wherever the user moved after the menu closed.
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    const opener = document.activeElement as HTMLElement | null;
    const start =
      root.querySelector<HTMLElement>('[aria-checked="true"]') ??
      root.querySelector<HTMLElement>('[role^="menuitem"]');
    start?.focus();
    const outside = (e: PointerEvent) => {
      const t = e.target as Node;
      if (!root.contains(t) && !button.current?.contains(t)) onClose();
    };
    document.addEventListener("pointerdown", outside);
    return () => {
      document.removeEventListener("pointerdown", outside);
      if (opener?.isConnected) opener.focus();
    };
  }, [onClose, button]);

  const onKeyDown = (e: KeyboardEvent) => {
    const items = [...(ref.current?.querySelectorAll<HTMLElement>('[role^="menuitem"]') ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const move = (i: number) => {
      e.preventDefault();
      items[(i + items.length) % items.length]?.focus();
    };
    if (e.key === "ArrowDown") move(at + 1);
    else if (e.key === "ArrowUp") move(at - 1);
    else if (e.key === "Home") move(0);
    else if (e.key === "End") move(items.length - 1);
    else if (e.key === "Escape" || e.key === "Tab") {
      if (e.key === "Escape") e.preventDefault();
      onClose();
    }
  };

  const select = (item: MenuItem) => {
    if (item.disabled) return;
    item.onSelect();
    if (!item.keepOpen) onClose();
  };

  return (
    <div ref={ref} class="px-menu" role="menu" aria-label={label} onKeyDown={onKeyDown}>
      {groups.map((g, gi) => (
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
}
