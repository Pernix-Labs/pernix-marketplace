import { type ComponentChildren, toChildArray } from "preact";
import { useId, useRef } from "preact/hooks";
import { type ModalProps, useModal } from "./Dialog";
import { IconButton } from "./IconButton";

// A move the page keeps: an editable field, or a box on its way to the scrim that can scroll that way.
function takes(target: Element, scrim: Element, vertical: boolean): boolean {
  for (let el: Element | null = target; el && el !== scrim; el = el.parentElement) {
    const st = getComputedStyle(el);
    if (el.matches("input, textarea, [contenteditable]")) return true;
    if (
      vertical
        ? /auto|scroll/.test(st.overflowY) && el.scrollHeight > el.clientHeight
        : /auto|scroll/.test(st.overflowX) && el.scrollWidth > el.clientWidth
    )
      return true;
  }
  return false;
}

export function BottomSheet({
  full,
  title,
  summary,
  children,
  footer,
  onClose,
  closeOnOutside,
  opener,
  heading,
  contentHeight,
  initialFocus,
}: ModalProps & { full?: boolean; opener?: HTMLElement | null; heading?: ComponentChildren }) {
  const ref = useRef<HTMLDivElement>(null);
  const id = useId();
  useModal(ref, onClose, opener, initialFocus);
  const from = useRef<Touch | null>(null);
  return (
    // A press on the scrim stops there: a popup inside would close the sheet before the click, and the tap would land on the page below.
    // biome-ignore lint/a11y/useKeyWithClickEvents lint/a11y/noStaticElementInteractions: pointer dismiss of the scrim; Escape already closes through useModal.
    <div
      class="px-scrim px-scrim--bottom"
      onPointerDown={(e) => e.target === e.currentTarget && e.stopPropagation()}
      onTouchStart={(e) => {
        from.current = e.touches.length === 1 ? e.touches[0] : null;
      }}
      // Keeps the page behind still: the browser would scroll it under a touch that no box in the sheet takes.
      onTouchMove={(e) => {
        const t = e.touches[0];
        const f = from.current;
        if (!f || !t || !e.cancelable) return;
        const vertical = Math.abs(t.clientY - f.clientY) >= Math.abs(t.clientX - f.clientX);
        if (!takes(e.target as Element, e.currentTarget, vertical)) e.preventDefault();
      }}
      onClick={(e) => closeOnOutside && e.target === e.currentTarget && onClose()}
    >
      <div
        ref={ref}
        class={`px-sheet${full ? " px-sheet--full" : ""}${contentHeight ? " px-sheet--content" : ""}`}
        role="dialog"
        aria-modal="true"
        {...(heading ? { "aria-label": title } : { "aria-labelledby": id })}
      >
        <div class="px-sheet__grip" aria-hidden="true" />
        <div class="px-sheet__head">
          <div class="px-dialog__text">
            <h2 id={id} class="px-dialog__title">
              {heading ?? title}
            </h2>
            {summary && <p class="px-dialog__summary">{summary}</p>}
          </div>
          <IconButton icon="close" label="Close" size="touch" onClick={onClose} />
        </div>
        {children && <div class="px-sheet__body">{children}</div>}
        {footer && (
          // footers pass Cancel then Primary for Dialog; the sheet stacks Primary on top in DOM order
          <div class="px-sheet__foot">{toChildArray(footer).reverse()}</div>
        )}
      </div>
    </div>
  );
}
