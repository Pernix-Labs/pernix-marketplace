import { useEffect, useRef } from "preact/hooks";
import { Icon } from "./Icon";

export type MenuItem = {
  label: string;
  onSelect: () => void;
  checked?: boolean;
};

export type MenuGroup = { label?: string; items: MenuItem[] };

/** The caller positions it (`.px-menu` is absolute) and unmounts it in `onClose`. */
export function Menu({
  label,
  groups,
  onClose,
}: {
  label: string;
  groups: MenuGroup[];
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    const opener = document.activeElement as HTMLElement | null;
    const start =
      root.querySelector<HTMLElement>('[aria-checked="true"]') ??
      root.querySelector<HTMLElement>('[role^="menuitem"]');
    start?.focus();
    const outside = (e: PointerEvent) => {
      if (!root.contains(e.target as Node)) onClose();
    };
    document.addEventListener("pointerdown", outside);
    return () => {
      document.removeEventListener("pointerdown", outside);
      if (opener?.isConnected) opener.focus();
    };
  }, [onClose]);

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
    item.onSelect();
    onClose();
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
          {g.items.map((item) => {
            const content = (
              <>
                <span class="px-menu__text">{item.label}</span>
                {item.checked && <Icon name="check" />}
              </>
            );
            return item.checked === undefined ? (
              <button
                key={item.label}
                type="button"
                tabIndex={-1}
                class="px-menu__item"
                role="menuitem"
                onClick={() => select(item)}
              >
                {content}
              </button>
            ) : (
              <button
                key={item.label}
                type="button"
                tabIndex={-1}
                class="px-menu__item"
                role="menuitemradio"
                aria-checked={item.checked}
                onClick={() => select(item)}
              >
                {content}
              </button>
            );
          })}
        </div>
      ))}
    </div>
  );
}
