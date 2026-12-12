import type { ComponentChildren, RefObject } from "preact";
import { useEffect, useRef } from "preact/hooks";
import { useOnScreen } from "./onScreen";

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
  const close = useRef(onClose);
  close.current = onClose;

  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    const back = document.activeElement as HTMLElement | null;
    root.querySelector<HTMLElement>(FOCUSABLE)?.focus();
    const outside = (e: PointerEvent) => {
      const t = e.target as Node;
      if (!root.contains(t) && !opener.current?.contains(t)) close.current();
    };
    document.addEventListener("pointerdown", outside);
    return () => {
      document.removeEventListener("pointerdown", outside);
      if (back?.isConnected) back.focus();
    };
  }, [opener]);

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      close.current();
    } else if (e.key === "Tab") {
      const items = [...(ref.current?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])];
      const edge = e.shiftKey ? items[0] : items[items.length - 1];
      if (!items.length || document.activeElement === edge) {
        e.preventDefault();
        (e.shiftKey ? items[items.length - 1] : items[0])?.focus();
      }
    }
  };

  return (
    <div ref={ref} class="px-popover" role="dialog" aria-label={label} onKeyDown={onKeyDown}>
      {children}
    </div>
  );
}
