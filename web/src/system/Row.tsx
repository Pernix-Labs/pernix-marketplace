import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef } from "preact/hooks";

const off = (el: Element) => !el.isConnected || el.matches(":disabled");

export function Group({
  id,
  title,
  help,
  side,
  busy,
  focus,
  children,
}: {
  id: string;
  title: string;
  help?: ComponentChildren;
  side?: ComponentChildren;
  busy?: boolean;
  focus?: { sel: string } | null;
  children: ComponentChildren;
}) {
  const box = useRef<HTMLElement>(null);
  const head = useRef<HTMLHeadingElement>(null);
  useLayoutEffect(() => {
    if (!focus) return;
    const el = box.current?.querySelector<HTMLElement>(focus.sel);
    (el && !off(el) ? el : head.current)?.focus();
  }, [focus]);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    let last: Element | null = null;
    const on = (e: FocusEvent) => {
      last = e.target as Element;
    };
    // Removing a focused control can also fire focusout, so look again once the DOM has settled.
    const out = () =>
      queueMicrotask(() => {
        if (last && !off(last) && document.activeElement !== last) last = null;
      });
    const guard = new MutationObserver(() => {
      if (!last || !off(last)) return;
      const now = document.activeElement;
      const lost = now === document.body || now === last;
      last = null;
      if (lost) head.current?.focus({ preventScroll: true });
    });
    el.addEventListener("focusin", on);
    el.addEventListener("focusout", out);
    guard.observe(el, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["disabled"],
    });
    return () => {
      guard.disconnect();
      el.removeEventListener("focusin", on);
      el.removeEventListener("focusout", out);
    };
  }, []);
  return (
    <section ref={box} class="px-set__group" aria-labelledby={id} aria-busy={busy || undefined}>
      <div>
        <h2 ref={head} id={id} class="px-set__title" tabindex={-1}>
          {title}
        </h2>
        {help && <p class="px-set__help">{help}</p>}
        {side && <div class="px-set__side">{side}</div>}
      </div>
      <div class="px-set__rows">{children}</div>
    </section>
  );
}

export function Row({
  name,
  field,
  id,
  mark,
  say,
  help,
  helpId,
  control,
  children,
}: {
  name: ComponentChildren;
  field?: boolean;
  id?: string;
  mark?: "saving" | "saved" | null;
  say?: string;
  help?: ComponentChildren;
  helpId?: string;
  control?: ComponentChildren;
  children?: ComponentChildren;
}) {
  return (
    <li class="px-set__row">
      <div class="px-set__main">
        <div class="px-set__text">
          <div class="px-set__name">
            {field ? <label for={id}>{name}</label> : <span id={id}>{name}</span>}
            {mark && (
              <span class={`px-set__mark px-set__mark--${mark}`} aria-hidden="true">
                {mark === "saving" ? (
                  <>
                    <span class="px-set__spin" />
                    Saving…
                  </>
                ) : (
                  "✓ Saved"
                )}
              </span>
            )}
          </div>
          {help && (
            <p id={helpId} class="px-set__help">
              {help}
            </p>
          )}
        </div>
        <div class="px-set__control">{control}</div>
      </div>
      {say !== undefined && (
        <span class="px-sr-only" role="status" aria-live="polite">
          {say}
        </span>
      )}
      {children}
    </li>
  );
}

export function Line({
  tone,
  alert,
  name,
  children,
  actions,
}: {
  tone?: "error" | "warn";
  alert?: boolean;
  name?: string;
  children: ComponentChildren;
  actions?: ComponentChildren;
}) {
  return (
    <div class={`px-set__line${tone ? ` px-set__line--${tone}` : ""}`}>
      <p role={alert ? "alert" : undefined}>
        {name && <span class="px-sr-only">{`${name}: `}</span>}
        {children}
      </p>
      {actions && <div class="px-set__act">{actions}</div>}
    </div>
  );
}
