import type { ComponentChildren, RefObject } from "preact";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import { guarded } from "../router";
import { LIVE_ATTR } from "./copy";
import { IconButton } from "./IconButton";

const FOCUSABLE =
  'a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

/** Inerts every sibling up the tree except the toast host, so copy results stay announced (R1.9). */
export function inertOutside(root: HTMLElement): HTMLElement[] {
  const inerted: HTMLElement[] = [];
  for (let el = root; el.parentElement && el !== document.body; el = el.parentElement) {
    for (const sib of el.parentElement.children) {
      if (
        sib !== el &&
        sib instanceof HTMLElement &&
        !sib.inert &&
        !sib.classList.contains("px-toasts") &&
        !sib.hasAttribute(LIVE_ATTR)
      ) {
        sib.inert = true;
        inerted.push(sib);
      }
    }
  }
  return inerted;
}

export function restoreTarget(opener: HTMLElement | null): HTMLElement | null {
  if (opener?.isConnected && opener !== document.body) return opener;
  const main = document.getElementById("main");
  return main?.querySelector<HTMLElement>('h1[tabindex="-1"]') ?? main;
}

/** What a modal focuses on open; nothing when a child (a Menu) already focused itself inside it. */
export function startTarget(root: HTMLElement, initial?: "close"): HTMLElement | null {
  if (root.contains(document.activeElement)) return null;
  if (initial === "close")
    return root.querySelector<HTMLElement>('[class*=__head] [aria-label="Close"]');
  // Footer primary only: a primary inside the body (Docs Approve) must not take focus on open.
  // Nor may the copy button of an id in the heading: Enter would overwrite the clipboard.
  return (
    root.querySelector<HTMLElement>("[class*=__foot] .px-btn--primary:not(:disabled)") ??
    [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].find((el) => !el.matches(".px-copy")) ??
    null
  );
}

// Open modals and popups, innermost last: only it answers Escape and Tab when a confirm sits over a dialog (R4.8).
export const open: HTMLElement[] = [];

export function useModal(
  ref: RefObject<HTMLElement | null>,
  onClose: () => void,
  from?: HTMLElement | null,
  initial?: "close",
) {
  const close = useRef(onClose);
  close.current = onClose;

  // Layout, not passive: Preact defers passive unmount cleanups past paint, so a passive release
  // would leave the page inert while a child's focus restore (Menu, Select) runs.
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    const opener = from ?? (document.activeElement as HTMLElement | null);
    const inerted = inertOutside(root);
    open.push(root);
    const list = () => [...root.querySelectorAll<HTMLElement>(FOCUSABLE)];
    startTarget(root, initial)?.focus();

    const onKey = (e: KeyboardEvent) => {
      // A popup that answered this Escape may already be gone from `open`.
      if (e.defaultPrevented || open.at(-1) !== root) return;
      if (e.key === "Escape") {
        e.preventDefault();
        close.current();
      } else if (e.key === "Tab") {
        const items = list();
        if (!items.length) return e.preventDefault();
        const first = items[0];
        const last = items[items.length - 1];
        const at = document.activeElement;
        if (e.shiftKey && (at === first || !root.contains(at))) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && (at === last || !root.contains(at))) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      open.splice(open.indexOf(root), 1);
      for (const el of inerted) el.inert = false;
      restoreTarget(opener)?.focus();
    };
  }, [ref]);
}

export type DialogSize = "sm" | "md" | "lg" | "xl" | "fit";

export type ModalProps = {
  title: string;
  heading?: ComponentChildren;
  summary?: ComponentChildren;
  children?: ComponentChildren;
  footer?: ComponentChildren;
  onClose: () => void;
  closeOnOutside?: boolean;
  contentHeight?: boolean;
  initialFocus?: "close";
};

export function Dialog({
  size = "sm",
  title,
  heading,
  summary,
  children,
  footer,
  onClose,
  closeOnOutside,
  contentHeight,
  initialFocus,
  animate,
}: ModalProps & { size?: DialogSize; animate?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const [closing, setClosing] = useState(false);
  // An armed leave guard may refuse the close, so only an unguarded close plays the animation.
  const close = () => {
    if (closing) return;
    if (!animate || guarded() || matchMedia("(prefers-reduced-motion: reduce)").matches)
      return onClose();
    setClosing(true);
  };
  useModal(ref, close, undefined, initialFocus);
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents lint/a11y/noStaticElementInteractions: pointer dismiss of the scrim; Escape already closes through useModal.
    <div
      class={`px-scrim px-scrim--center${animate ? " px-scrim--anim" : ""}${closing ? " px-scrim--closing" : ""}`}
      onClick={(e) => closeOnOutside && e.target === e.currentTarget && close()}
      onAnimationEnd={(e) => closing && e.target === e.currentTarget && onClose()}
    >
      <div
        ref={ref}
        class={`px-dialog px-dialog--${size}${contentHeight ? " px-dialog--content" : ""}`}
        role="dialog"
        aria-modal="true"
        aria-label={title}
      >
        <div class="px-dialog__head">
          <div class="px-dialog__text">
            <h2 class="px-dialog__title">{heading ?? title}</h2>
            {summary && <p class="px-dialog__summary">{summary}</p>}
          </div>
          <IconButton icon="close" label="Close" size="sm" onClick={close} />
        </div>
        {children && <div class="px-dialog__body">{children}</div>}
        {footer && <div class="px-dialog__foot">{footer}</div>}
      </div>
    </div>
  );
}
