import { toChildArray } from "preact";
import { useRef } from "preact/hooks";
import { type ModalProps, useModal } from "./Dialog";
import { IconButton } from "./IconButton";

export function BottomSheet({
  full,
  title,
  heading,
  summary,
  children,
  footer,
  onClose,
}: ModalProps & { full?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  useModal(ref, onClose);
  return (
    <div class="px-scrim px-scrim--bottom">
      <div
        ref={ref}
        class={full ? "px-sheet px-sheet--full" : "px-sheet"}
        role="dialog"
        aria-modal="true"
        aria-label={title}
      >
        <div class="px-sheet__grip" aria-hidden="true" />
        <div class="px-sheet__head">
          <div class="px-dialog__text">
            <h2 class="px-dialog__title">{heading ?? title}</h2>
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
