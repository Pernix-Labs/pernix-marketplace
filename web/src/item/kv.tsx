import type { ComponentChildren } from "preact";

export function Panel({
  title,
  meta,
  children,
  class: cls,
}: {
  title?: string;
  meta?: ComponentChildren;
  children: ComponentChildren;
  class?: string;
}) {
  return (
    <section class={`px-panel${cls ? ` ${cls}` : ""}`}>
      {title && (
        <header class="px-panel__head">
          <h2 class="px-panel__title">{title}</h2>
          {meta && <span class="px-panel__meta">{meta}</span>}
        </header>
      )}
      {children}
    </section>
  );
}

export function Kv({
  k,
  mono,
  children,
}: {
  k: string;
  mono?: boolean;
  children: ComponentChildren;
}) {
  return (
    <div class="px-kv">
      <dt class="px-kv__key">{k}</dt>
      <dd class={mono ? "px-kv__val px-kv__val--mono" : "px-kv__val"}>{children}</dd>
    </div>
  );
}
