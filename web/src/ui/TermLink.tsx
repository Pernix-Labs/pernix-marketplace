import { focusTerminal } from "../client/terminal";
import type { Seg } from "../text/labels";
import { Copyable } from "./Copyable";
import { copyFrom, copyWithTip } from "./copy";
import "./link.css";

/** Mirror of `parse_handle` (pernix-model text.rs). */
export const TERM_RE = /^term_[0-9a-f-]{1,43}$/;

export const label = (h: string) => `Focus terminal ${h}`;

/** R10.2: `term_` + 8 chars + "…"; a handle of 13 chars or fewer shows whole. */
export const shortHandle = (h: string) => (h.length <= 13 ? h : `${h.slice(0, 13)}…`);

/** R1.3-R1.5: focus the terminal; when that fails, copy the handle with the tooltip. */
export async function focusOrCopy(el: HTMLElement, h: string): Promise<void> {
  if (!(await focusTerminal(h))) await copyWithTip(el, h);
}

export function TermLink({ handle, area }: { handle: string; area?: boolean }) {
  return (
    <Copyable text={handle} label="Copy handle" shown area={area}>
      <button
        type="button"
        class="px-link px-link--mono"
        aria-label={label(handle)}
        title={handle}
        onClick={(e) => focusOrCopy(e.currentTarget, handle)}
      >
        {shortHandle(handle)}
      </button>
    </Copyable>
  );
}

/** C9: one delegated click listener for upgraded handles under `root`; returns its remover. */
export function onTermClick(root: HTMLElement): () => void {
  const click = (e: MouseEvent) => {
    const t = e.target as Element;
    const c = t.closest<HTMLButtonElement>("button.px-copy[data-copy]");
    if (c?.dataset.copy) return void copyFrom(c, c.dataset.copy);
    const b = t.closest<HTMLElement>("button[data-term]");
    if (b?.dataset.term) focusOrCopy(b, b.dataset.term);
  };
  root.addEventListener("click", click);
  return () => root.removeEventListener("click", click);
}

/** Renders code-built text: each inserted id gets a copy button, a terminal handle is a TermLink. */
export function Segs({ segs }: { segs: Seg[] }) {
  return (
    <>
      {segs.map((s, i) =>
        typeof s === "string" ? (
          s
        ) : s.id.startsWith("term_") ? (
          <TermLink key={i} handle={s.id} />
        ) : (
          <Copyable key={i} text={s.id}>
            {s.shown ?? s.id}
          </Copyable>
        ),
      )}
    </>
  );
}
