import type { ComponentType } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { ActorView, ProjectEventView } from "../api";
import type { Result } from "../client/http";
import { Button } from "../ui/Button";

// Helpers come in as props: importing them here splits a new shared chunk (task 6 precedent).
export type HistoryText = {
  event(e: ProjectEventView): string;
  Who: ComponentType<{ a: ActorView }>;
  when(ms: number): string;
  Html: ComponentType<{ html: string; class?: string }>;
};

type State = {
  rows: ProjectEventView[] | null;
  more: boolean;
  paged: boolean;
  fresh: boolean;
  failed: boolean;
};
const START: State = { rows: null, more: false, paged: false, fresh: false, failed: false };

// Instructions reach the human and the foreman only; the view carries null for everyone else (D7a).
const persona = (e: ProjectEventView) =>
  e.kind === "expert-added" || e.kind === "expert-edited" ? e.expert?.instructions : undefined;

/** One History line: the event, its reason and details, then who and when. */
export function Row({ e, text }: { e: ProjectEventView; text: HistoryText }) {
  const target = e.context?.kind === "note" ? undefined : (e.context?.path ?? e.context?.link);
  return (
    <li class="px-proj__row">
      <p class="px-proj__event">{text.event(e)}</p>
      {e.expert?.reason && <p class="px-proj__why">{e.expert.reason}</p>}
      {persona(e) && (
        <details class="px-proj__details">
          <summary>Instructions</summary>
          <p class="px-proj__quote">{persona(e)}</p>
        </details>
      )}
      {e.charter && (
        <details class="px-proj__details">
          <summary>Saved text</summary>
          <text.Html class="px-proj__charter" html={e.charter.html} />
          {e.previous && (
            <>
              <p class="px-proj__meta">Previous version</p>
              <text.Html class="px-proj__charter" html={e.previous.html} />
            </>
          )}
        </details>
      )}
      {e.ruling && <blockquote class="px-proj__quote">{e.ruling.quote}</blockquote>}
      {e.context && (
        <>
          {target !== undefined && <code class="px-proj__mono">{target}</code>}
          <p class="px-proj__why">{e.context.why}</p>
          {e.context.text && <p class="px-proj__quote">{e.context.text}</p>}
        </>
      )}
      <p class="px-proj__meta">
        <text.Who a={e.by} />
        {` · ${text.when(e.at)}`}
      </p>
    </li>
  );
}

/** D7 + DV3: first page on open and on a frame while unpaged; "Show more" appends `before=<last id>`. */
export function History({
  frame,
  read,
  text,
  mobile,
}: {
  frame: number;
  read: (before?: string) => Promise<Result<ProjectEventView[]>>;
  text: HistoryText;
  mobile: boolean;
}) {
  const [s, set] = useState<State>(START);
  const gen = useRef(0);
  const page = async (before?: string) => {
    const at = ++gen.current;
    const r = await read(before);
    if (at !== gen.current) return;
    set((x) =>
      !r.ok
        ? { ...x, failed: true }
        : before
          ? { ...x, rows: [...(x.rows ?? []), ...r.value], more: r.value.length > 0, failed: false }
          : { ...START, rows: r.value, more: r.value.length > 0 },
    );
  };
  const first = () => void page();
  const last = s.rows?.at(-1)?.id;
  const shown = useRef(frame);
  useEffect(() => {
    if (frame !== shown.current && s.paged) set((x) => ({ ...x, fresh: true }));
    else first();
    shown.current = frame;
  }, [frame]);
  const size = mobile ? "touch" : "md";
  return (
    <section class="px-proj__card" aria-labelledby="px-proj-history">
      <h2 id="px-proj-history" class="px-proj__title">
        History
      </h2>
      {s.fresh && (
        <p class="px-proj__meta" role="status">
          New changes.{" "}
          <Button variant="ghost" size={size} onClick={first}>
            Reload history
          </Button>
        </p>
      )}
      {s.rows?.length === 0 && <p class="px-proj__meta">No history yet.</p>}
      {s.rows && s.rows.length > 0 && (
        <ul class="px-proj__rows">
          {s.rows.map((e) => (
            <Row key={`${e.id}-${e.at}`} e={e} text={text} />
          ))}
        </ul>
      )}
      {s.failed && (
        <p class="px-proj__meta" role="alert">
          Can't load history.
        </p>
      )}
      {(s.failed && !s.rows) || (s.more && last) ? (
        <Button
          size={size}
          onClick={() => {
            if (!s.rows) return first();
            set((x) => ({ ...x, paged: true }));
            void page(last);
          }}
        >
          {s.rows ? "Show more" : "Retry"}
        </Button>
      ) : null}
    </section>
  );
}
