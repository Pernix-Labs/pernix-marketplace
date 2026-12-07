import type { ComponentChildren } from "preact";
import type { CharterView, ProjectView } from "../api";
import { Banner } from "../ui/Banner";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { Who } from "../ui/Who";
import { dayTime, savedText } from "./text";

/** C8: a charter version row; its handle is a TermLink. Text equals `versionText`. */
export const Version = ({ c }: { c: CharterView }) => (
  <p class="px-proj__meta">
    <Who a={c.by} text={() => savedText(c)} />
    {` · ${dayTime(c.at)}`}
  </p>
);

export function Charter({
  view,
  mobile,
  action,
  editor,
}: {
  view: ProjectView;
  mobile: boolean;
  action?: ComponentChildren;
  editor?: ComponentChildren;
}) {
  const c = view.charter;
  return (
    <section class="px-proj__card" aria-labelledby="px-proj-charter">
      <h2 id="px-proj-charter" class="px-proj__title" tabindex={-1}>
        Charter
      </h2>
      {editor || (
        <>
          {view.conflicts.length > 0 && (
            <Banner
              tone="warning"
              size={mobile ? "mobile" : "desktop"}
              title="Another version of the charter was saved elsewhere"
            >
              <ul class="px-proj__rows">
                {view.conflicts.map((x) => (
                  <li key={x.rev} class="px-proj__conflict">
                    <Version c={x} />
                    <MarkdownHtml class="px-proj__charter" html={x.html} />
                  </li>
                ))}
              </ul>
            </Banner>
          )}
          {c ? (
            <>
              <MarkdownHtml class="px-proj__charter" html={c.html} />
              <Version c={c} />
            </>
          ) : (
            <p class="px-proj__meta">No charter yet</p>
          )}
          {action}
        </>
      )}
    </section>
  );
}
