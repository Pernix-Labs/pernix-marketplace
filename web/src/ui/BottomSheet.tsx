import { type ComponentChildren, toChildArray } from "preact";
import { useId, useRef } from "preact/hooks";
import { type ModalProps, useModal } from "./Dialog";
import { IconButton } from "./IconButton";

// Text-entry fields keep their own moves (cursor, selection); range sliders stay with input.
const FIELD =
  "textarea, [contenteditable]:not([contenteditable=false]), input:not([type=checkbox], [type=radio], [type=button], [type=submit], [type=reset])";

// A move the page keeps: an editable field, or a box on its way to the scrim that can scroll that way.
function takes(target: Element, scrim: Element, vertical: boolean): boolean {
  for (let el: Element | null = target; el && el !== scrim; el = el.parentElement) {
    const st = getComputedStyle(el);
    if (el.matches(FIELD)) return true;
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
  const from = useRef<{ x: number; y: number } | null>(null);
  // true: vertical, false: sideways, null: not decided yet.
  const axis = useRef<boolean | null>(null);
  return (
    // A press on the scrim stops there: a popup inside would close the sheet before the click, and the tap would land on the page below.
    // biome-ignore lint/a11y/useKeyWithClickEvents lint/a11y/noStaticElementInteractions: pointer dismiss of the scrim; Escape already closes through useModal.
    <div
      class="px-scrim px-scrim--bottom"
      onPointerDown={(e) => e.target === e.currentTarget && e.stopPropagation()}
      onTouchStart={(e) => {
        const t = e.touches[0];
        from.current = e.touches.length === 1 && t ? { x: t.clientX, y: t.clientY } : null;
        axis.current = null;
      }}
      // Keeps the page behind still: the browser would scroll it under a touch that no box in the sheet takes.
      onTouchMove={(e) => {
        const t = e.touches[0];
        if (!t || e.touches.length !== 1) return;
        // A finger left after a pinch has no start yet: its position now becomes the start.
        if (!from.current) from.current = { x: t.clientX, y: t.clientY };
        const dx = t.clientX - from.current.x;
        const dy = t.clientY - from.current.y;
        // The first moves are 1 to 3 px and may lean either way: the axis waits for 10 px, then holds for the touch.
        if (axis.current === null && Math.hypot(dx, dy) >= 10)
          axis.current = Math.abs(dy) >= Math.abs(dx);
        if (!e.cancelable) return;
        const el = e.target as Element;
        const keep =
          axis.current === null
            ? takes(el, e.currentTarget, true) || takes(el, e.currentTarget, false)
            : takes(el, e.currentTarget, axis.current);
        if (!keep) e.preventDefault();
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
