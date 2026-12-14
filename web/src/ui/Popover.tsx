import type { ComponentChildren, RefObject } from "preact";
import { useRef } from "preact/hooks";
import { useOnScreen, usePopup } from "./onScreen";

const FOCUSABLE =
  'a[href], button:not(:disabled), input:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

/** Anchored desktop popover (07.3): the caller positions `.px-popover` (moved only to stay on screen) and unmounts it in `onClose`. */
export function Popover({
  label,
  onClose,
  opener,
  children,
}: {
  label: string;
  onClose: () => void;
  /** The toggle: its own click closes the popover, so pointerdown there is not "outside". */
  opener: RefObject<HTMLElement | null>;
  children: ComponentChildren;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useOnScreen(ref, opener);
  usePopup(ref, onClose, (root) => root.querySelector<HTMLElement>(FOCUSABLE), opener);

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    } else if (e.key === "Tab") {
      const items = [...(ref.current?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])];
      const edge = e.shiftKey ? items[0] : items[items.length - 1];
      const at = document.activeElement;
      if (!items.length || at === edge || at === ref.current) {
        e.preventDefault();
        (e.shiftKey ? items[items.length - 1] : items[0])?.focus();
      }
    }
  };

  return (
    <div
      ref={ref}
      class="px-popover"
      role="dialog"
      aria-label={label}
      tabIndex={-1}
      onKeyDown={onKeyDown}
    >
      {children}
    </div>
  );
}
