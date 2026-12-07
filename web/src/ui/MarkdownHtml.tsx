import { useLayoutEffect, useRef } from "preact/hooks";
import { label, onTermClick, TERM_RE } from "./TermLink";

/** C9 (D3): wrap each inline `code` whose whole text is a handle in the TermLink button. */
export function upgradeHandles(root: Element): void {
  for (const c of root.querySelectorAll("code")) {
    const h = c.textContent ?? "";
    if (!TERM_RE.test(h) || c.closest("pre, button")) continue;
    const b = document.createElement("button");
    b.type = "button";
    b.className = "px-link px-link--mono";
    b.dataset.term = h;
    b.setAttribute("aria-label", label(h));
    c.replaceWith(b);
    b.append(c);
  }
}

/** The only place daemon-rendered (sanitised) markdown HTML enters the DOM (C2). */
export function MarkdownHtml({ html, class: cls }: { html: string; class?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    upgradeHandles(root);
    return onTermClick(root);
  }, [html]);
  return (
    <div
      ref={ref}
      class={cls ? `${cls} px-md` : "px-md"}
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
}
