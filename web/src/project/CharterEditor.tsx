import type { FunctionComponent } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { CharterView, ProjectCommand, ProjectView } from "../api";
import { newKey } from "../client/key";
import { MarkdownEditor } from "../editor/MarkdownEditor";
import { useLive } from "../live";
import type { Seg } from "../text/labels";
import { RECONNECT } from "../threads/title";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { Segs } from "../ui/TermLink";
import type { Refusal } from "./text";

export type Write = (cmd: ProjectCommand, key: string) => Promise<Refusal | null>;

export type Open = {
  base: string | null;
  seen: string[];
  key: string;
  state: "editing" | "new-conflict" | "stale";
  error: Seg[] | null;
};

const revs = (v: ProjectView) => v.conflicts.map((c) => c.rev);

export const opened = (v: ProjectView): Open => ({
  base: v.charter?.rev ?? null,
  seen: revs(v),
  key: newKey(),
  state: "editing",
  error: null,
});

/** C2: a new current rev is stale (case A); a new conflict rev blocks Save and grows `seen` (case B); a conflict gone from the view leaves `seen` (F5). */
export function guard(o: Open, v: ProjectView): Open {
  if ((v.charter?.rev ?? null) !== o.base)
    return o.state === "stale" ? o : { ...o, state: "stale", error: null };
  const now = revs(v);
  if (now.some((r) => !o.seen.includes(r)))
    return { ...o, seen: now, state: "new-conflict", error: null };
  return now.length < o.seen.length ? { ...o, seen: now } : o;
}

export const saveCmd = (o: Open, text: string): ProjectCommand => ({
  kind: "save-charter",
  base: o.base,
  text,
  ...(o.seen.length ? { resolves: o.seen } : {}),
});

export async function attempt(
  o: Open,
  text: string,
  read: () => Promise<ProjectView | null>,
  write: Write,
  failed: string,
): Promise<Open | null> {
  const v = await read();
  if (!v) return { ...o, error: [failed] };
  const g = guard(o, v);
  // Only a moved base or a new conflict blocks; a conflict that left only shrinks `seen`.
  if (g.state === "stale" || g.seen.some((r) => !o.seen.includes(r))) return g;
  const x = await write(saveCmd(g, text), g.key);
  if (!x) return null;
  return x.stale ? { ...g, state: "stale", error: null } : { ...g, error: x.text };
}

// `text` comes from the page: importing ./text from the route chunk adds an entry preload (E1).
export function CharterEditor({
  view,
  mobile,
  text: { stale: STALE, Version, failed },
  write,
  reread,
  onClose,
}: {
  view: ProjectView;
  mobile: boolean;
  text: { stale: string; Version: FunctionComponent<{ c: CharterView }>; failed: string };
  write: Write;
  reread: () => Promise<ProjectView | null>;
  onClose(): void;
}) {
  const { writable } = useLive();
  const size = mobile ? "touch" : "md";
  const [draft, setDraft] = useState(view.charter?.text ?? "");
  const [o, setO] = useState(() => opened(view));
  const [busy, setBusy] = useState(false);
  const [show, setShow] = useState(false);
  const latest = useRef(view);
  latest.current = view;
  const box = useRef<HTMLDivElement>(null);
  const go = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => box.current?.querySelector("textarea")?.focus(), []);
  useEffect(() => setO((x) => guard(x, view)), [view]);

  const save = async () => {
    setBusy(true);
    const n = await attempt(o, draft, reread, write, failed);
    if (!n) return;
    setO(guard(n, latest.current));
    setBusy(false);
  };
  const cur = view.charter;
  const stale = o.state === "stale";
  const editor = (
    <MarkdownEditor
      submit={go}
      value={draft}
      onInput={setDraft}
      item={null}
      label="Charter"
      imageOff="Images can't be added here."
    />
  );
  return (
    <div ref={box} class="px-proj__editor">
      {o.state === "new-conflict" && (
        <Banner
          tone="warning"
          role="alert"
          size={mobile ? "mobile" : "desktop"}
          title="Another version was saved while you were editing. Read it below, then save again."
        />
      )}
      {stale && (
        <Banner
          tone="warning"
          role="alert"
          size={mobile ? "mobile" : "desktop"}
          title={STALE}
          action={
            <div class="px-proj__acts">
              <Button size={size} onClick={() => setShow(!show)}>
                {show ? "Hide current version" : "Show current version"}
              </Button>
              <Button
                size={size}
                onClick={() => {
                  setO(opened(view));
                  setShow(false);
                }}
              >
                Use my draft on the current version
              </Button>
            </div>
          }
        />
      )}
      {view.conflicts.length > 0 && (
        <section class="px-proj__conflicts" aria-label="Versions saved elsewhere">
          <p class="px-proj__meta">
            Saved elsewhere. Saving replaces these versions; they stay in history.
          </p>
          {view.conflicts.map((c) => (
            <article key={c.rev} class="px-proj__conflict">
              <Version c={c} />
              <MarkdownHtml class="px-proj__charter" html={c.html} />
            </article>
          ))}
        </section>
      )}
      {stale && show ? (
        <div class="px-proj__beside">
          {editor}
          <section class="px-proj__current" aria-label="Current version">
            {cur ? (
              <>
                <Version c={cur} />
                <MarkdownHtml class="px-proj__charter" html={cur.html} />
              </>
            ) : (
              <p class="px-proj__meta">No charter yet</p>
            )}
          </section>
        </div>
      ) : (
        editor
      )}
      {o.error && (
        <p class="px-proj__error" role="alert">
          <Segs segs={o.error} />
        </p>
      )}
      {!writable && <p class="px-proj__meta">{RECONNECT}</p>}
      <div class="px-proj__acts">
        <Button size={size} disabled={busy} onClick={onClose}>
          Cancel
        </Button>
        <Button
          ref={go}
          variant="primary"
          size={size}
          disabled={busy || stale || !writable || draft.trim() === ""}
          aria-busy={busy || undefined}
          onClick={save}
        >
          {busy ? "Saving…" : "Save"}
        </Button>
      </div>
    </div>
  );
}
