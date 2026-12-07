import "./markdown.css";

/** The only place daemon-rendered (sanitised) markdown HTML enters the DOM (C2). */
export function MarkdownHtml({ html, class: cls }: { html: string; class?: string }) {
  return <div class={cls ? `${cls} px-md` : "px-md"} dangerouslySetInnerHTML={{ __html: html }} />;
}
