import { useEffect, useLayoutEffect, useRef } from "preact/hooks";
import { track } from "../store";
import { copyButtonEl } from "./copy";
import "./markdown.css";
import { label, onTermClick, TERM_RE } from "./TermLink";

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
    const w = document.createElement("span");
    w.className = "px-copyable";
    w.append(b, copyButtonEl(h));
    c.replaceWith(w);
    b.append(c);
  }
}

/** The only place daemon-rendered (sanitised) markdown HTML enters the DOM (C2). */
export function MarkdownHtml({ html, class: cls }: { html: string; class?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  // Preact rewrites innerHTML only when html changes, so wrapping and upgrading after each html render is enough.
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    wrapTables(root);
    upgradeHandles(root);
    return onTermClick(root);
  }, [html]);
  useEffect(() => {
    const root = ref.current;
    for (const i of root?.querySelectorAll("img") ?? []) track(i.decode());
    if (!root?.querySelector("code.language-mermaid")) return;
    const stop = new AbortController();
    track(
      import("./diagram").then(
        (m) => (stop.signal.aborted ? undefined : m.drawDiagrams(root, stop.signal)),
        () => {},
      ),
    );
    return () => stop.abort();
  }, [html]);
  return (
    <div
      ref={ref}
      class={cls ? `${cls} px-md` : "px-md"}
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
}
