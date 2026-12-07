import { useLayoutEffect, useRef } from "preact/hooks";
import "./markdown.css";

const WRAP = "px-md__table";

/** Puts each table in a focusable scroll region, so the table keeps its role and scrolls from the keyboard. */
export function wrapTables(root: ParentNode) {
  for (const t of root.querySelectorAll("table")) {
    if (t.parentElement?.classList.contains(WRAP)) continue;
    const w = t.ownerDocument.createElement("div");
    w.className = WRAP;
    w.tabIndex = 0;
    w.setAttribute("role", "region");
    w.setAttribute("aria-label", "Table, scrolls sideways");
    t.replaceWith(w);
    w.append(t);
  }
}

/** The only place daemon-rendered (sanitised) markdown HTML enters the DOM (C2). */
export function MarkdownHtml({ html, class: cls }: { html: string; class?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  // Preact rewrites innerHTML only when html changes, so wrapping after each html render is enough.
  useLayoutEffect(() => {
    if (ref.current) wrapTables(ref.current);
  }, [html]);
  return (
    <div
      ref={ref}
      class={cls ? `${cls} px-md` : "px-md"}
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
}
