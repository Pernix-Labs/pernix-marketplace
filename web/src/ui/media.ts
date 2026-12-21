import type { RefObject } from "preact";
import { useEffect, useLayoutEffect, useState } from "preact/hooks";

const MOBILE = "(max-width: 639.98px)";

const query = () => (typeof matchMedia === "function" ? matchMedia(MOBILE) : null);

export function useMobile(): boolean {
  const [mobile, setMobile] = useState(() => query()?.matches ?? false);
  useEffect(() => {
    const mq = query();
    if (!mq) return;
    const on = () => setMobile(mq.matches);
    on();
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  }, []);
  return mobile;
}

// Text area code lives here, in the entry: as its own chunk it costs every field page about 680 B gzip.

/** Cmd+Enter on macOS, Ctrl+Enter elsewhere clicks `submit`: its disabled rule, focus handling and send guard apply. */
export function submitKey(e: KeyboardEvent, submit?: RefObject<HTMLButtonElement | null>): void {
  if (!submit || e.key !== "Enter" || e.altKey || e.shiftKey) return;
  const mac = /Mac|iPhone|iPad/.test(navigator.platform);
  if (!(mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey)) return;
  // Safari reports an IME commit as keyCode 229 with isComposing false.
  if (e.isComposing || e.keyCode === 229) return;
  e.preventDefault();
  if (!e.repeat) submit.current?.click();
}

export function grow(el: HTMLTextAreaElement): void {
  const box = el.parentElement;
  if (!box || !el.isConnected) return;
  const top = el.scrollTop;
  // Holds the box while the area measures at height 0, so no scrolling parent loses its position.
  box.style.minHeight = `${box.offsetHeight}px`;
  // Not auto: a stretching flex child would measure as tall as the held box and never shrink.
  el.style.height = "0";
  const h = el.scrollHeight + el.offsetHeight - el.clientHeight;
  el.style.height = `${h}px`;
  box.style.minHeight = "";
  // In a dialog the text stops growing where the dialog meets the screen; min-height still holds.
  const body = el.closest(".px-dialog__body, .px-sheet__body");
  const over = body ? body.scrollHeight - body.clientHeight : 0;
  if (over > 0) el.style.height = `${h - over}px`;
  el.scrollTop = top;
}

export function useGrow(ref: RefObject<HTMLTextAreaElement | null>): void {
  const [watch] = useState(() => {
    let at: HTMLTextAreaElement | null = null;
    let width = -1;
    let ro: ResizeObserver | undefined;
    const onInput = (e: Event) => grow(e.currentTarget as HTMLTextAreaElement);
    // Next frame: after other resize listeners (the phone keyboard's room), and no resize loop error.
    const later = () =>
      requestAnimationFrame(() => {
        if (!at) return;
        grow(at);
        // shortcut: a shorter field (the phone keyboard) keeps only a caret at the end in view, add a mirror if mid-text carets get lost.
        if (at === document.activeElement && at.selectionEnd === at.value.length)
          at.scrollTop = at.scrollHeight;
      });
    return (el: HTMLTextAreaElement | null) => {
      if (el === at) return;
      const view = window.visualViewport ?? window;
      at?.removeEventListener("input", onInput);
      view.removeEventListener("resize", later);
      ro?.disconnect();
      at = el;
      width = -1;
      if (!el) return;
      el.addEventListener("input", onInput);
      view.addEventListener("resize", later);
      ro ??= new ResizeObserver(([e]) => {
        if (e.contentRect.width === width) return;
        width = e.contentRect.width;
        later();
      });
      ro.observe(el);
    };
  });
  useLayoutEffect(() => {
    watch(ref.current);
    if (ref.current) grow(ref.current);
  });
  useLayoutEffect(() => () => watch(null), []);
}
