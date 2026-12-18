import type { ComponentChildren } from "preact";
import type { ContextView } from "../api";
import { PathLink } from "../ui/PathLink";
import { webLink } from "./text";

function Target({ c }: { c: ContextView }) {
  if (c.path !== undefined) return <PathLink path={c.path} />;
  const href = webLink(c.link);
  return href ? (
    <a class="px-proj__mono" href={href} target="_blank" rel="noopener noreferrer">
      {c.link}
    </a>
  ) : (
    <span class="px-proj__mono">{c.link}</span>
  );
}

export function Context({
  context,
  add,
  remove,
}: {
  context: ContextView[];
  add?: ComponentChildren;
  remove?: (c: ContextView) => ComponentChildren;
}) {
  // Two clones changed one note before they synced: both stay until one is removed.
  const twin = (c: ContextView) =>
    context.find((o) => o.id !== c.id && o.replaces !== undefined && o.replaces === c.replaces);
  return (
    <section class="px-proj__card" aria-labelledby="px-proj-context">
      <h2 id="px-proj-context" class="px-proj__title">
        Context
      </h2>
      {context.length ? (
        <ul class="px-proj__rows">
          {context.map((c) => (
            <li key={c.id} class="px-proj__row">
              {c.kind === "note" ? (
                <>
                  <p class="px-proj__event">{c.why}</p>
                  {c.machine && <p class="px-proj__meta">Only on {c.machine}</p>}
                  {twin(c) && (
                    <p class="px-proj__meta">
                      Changed apart from {twin(c)?.id}: merge into one note.
                    </p>
                  )}
                  <p class="px-proj__quote">{c.text}</p>
                </>
              ) : (
                <>
                  <Target c={c} />
                  <p class="px-proj__why">{c.why}</p>
                </>
              )}
              {c.kind !== "note" && remove?.(c)}
            </li>
          ))}
        </ul>
      ) : (
        <p class="px-proj__meta">No context yet.</p>
      )}
      {add}
    </section>
  );
}
