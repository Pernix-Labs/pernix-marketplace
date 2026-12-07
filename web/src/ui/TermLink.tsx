import { focusTerminal } from "../client/terminal";
import { copyWithTip } from "./copy";
import "./link.css";

/** Mirror of `parse_handle` (pernix-model text.rs). */
export const TERM_RE = /^term_[0-9a-f-]{1,43}$/;

export const label = (h: string) => `Focus terminal ${h}`;

/** R1.3-R1.5: focus the terminal; when that fails, copy the handle with the tooltip. */
async function focusOrCopy(el: HTMLElement, h: string): Promise<void> {
  if (!(await focusTerminal(h))) await copyWithTip(el, h);
}

export function TermLink({ handle }: { handle: string }) {
  return (
    <button
      type="button"
      class="px-link px-link--mono"
      aria-label={label(handle)}
      onClick={(e) => focusOrCopy(e.currentTarget, handle)}
    >
      {handle}
    </button>
  );
}

/** C9: one delegated click listener for upgraded handles under `root`; returns its remover. */
export function onTermClick(root: HTMLElement): () => void {
  const click = (e: MouseEvent) => {
    const b = (e.target as Element).closest<HTMLElement>("button[data-term]");
    if (b?.dataset.term) focusOrCopy(b, b.dataset.term);
  };
  root.addEventListener("click", click);
  return () => root.removeEventListener("click", click);
}
