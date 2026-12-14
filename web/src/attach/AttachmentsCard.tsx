import "./attach.css";
import { useRef, useState } from "preact/hooks";
import type { AttachmentView, DocKind, ItemView } from "../api";
import { attachmentUrl } from "../client/attachments";
import { useLive } from "../live";
import { Link } from "../router";
import { actorText } from "../text/history";
import type { TabProps } from "../threads/ThreadsTab";
import { RECONNECT, readOnlyText, threadFallback, titleOf } from "../threads/title";
import { age, useNow } from "../time";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { useMobile } from "../ui/media";
import { toast } from "../ui/toasts";
import { Who } from "../ui/Who";
import { display } from "./display";
import {
  ADD_FILE,
  ATTACHMENTS,
  bytes,
  earlierText,
  fromThread,
  mediaText,
  NO_ATTACHMENTS,
  notesText,
  OPEN_FAILED,
} from "./text";

type Mod = typeof import("./upload");

const START_FAILED = "Couldn't start the upload. Try again.";
/** Kept across remounts: its store may still hold this item's rows (F5). */
let loaded: Mod | null = null;

function Thumb({ item, a }: { item: string; a: AttachmentView }) {
  const [V, setV] = useState<Mod["ImageView"] | null>(null);
  return (
    <>
      <button
        type="button"
        class="px-att__thumb"
        aria-label={a.name}
        onClick={() =>
          import("./upload").then(
            (m) => setV(() => m.ImageView),
            () => toast("error", OPEN_FAILED),
          )
        }
      >
        <img src={attachmentUrl(item, a.id)} alt="" loading="lazy" />
      </button>
      {V && <V item={item} a={a} onClose={() => setV(null)} />}
    </>
  );
}

function origin(view: ItemView, a: AttachmentView) {
  if (a.origin === "item") return null;
  const id = a.origin.post.thread;
  const t = view.threads.find((x) => x.id === id);
  const name = t ? titleOf(t) : id;
  const link = <Link href={`/items/${view.id}/threads?thread=${id}`}>{fromThread(name)}</Link>;
  return name === id || name === threadFallback(id) ? <Copyable text={id}>{link}</Copyable> : link;
}

/** `ItemView.docs` order. Copy of board/Card `KINDS`: importing it pulls Card into this group. */
const KINDS: readonly DocKind[] = ["requirements", "design", "test-cases", "tasks"];
const docOf = (a: AttachmentView) =>
  typeof a.kind === "object" && "spec-doc" in a.kind ? a.kind["spec-doc"] : null;

/** E13: one row per spec doc, its current version; the doc's other versions are that row's history. */
function rowsOf(view: ItemView) {
  const older = new Map<string, { a: AttachmentView; n: number }[]>();
  const rows = view.attachments.filter((a) => !docOf(a));
  KINDS.forEach((k, i) => {
    const all = view.attachments.filter((a) => docOf(a) === k).sort((a, b) => a.at - b.at);
    const head = all.find((a) => a.id === view.docs?.[i].current) ?? all.at(-1);
    if (!head) return;
    rows.push(head);
    older.set(head.id, all.flatMap((a, n) => (a === head ? [] : [{ a, n: n + 1 }])).reverse());
  });
  return { rows: rows.sort((a, b) => b.at - a.at), older };
}

function History({ view, old }: { view: ItemView; old: { a: AttachmentView; n: number }[] }) {
  const now = useNow();
  return (
    <details class="px-att__history">
      <summary>{earlierText(old.length)}</summary>
      <ul>
        {old.map(({ a, n }) => {
          const notes = view.submissions
            .filter((s) => s.target === a.id)
            .reduce((k, s) => k + s.notes.length, 0);
          return (
            <li key={a.id}>
              <Link href={`/items/${view.id}/attachments/${a.id}`}>Version {n}</Link>{" "}
              <span class="px-att__detail">
                <Who a={a.by} text={actorText} /> · {age(a.at, now)}
                {notes > 0 && ` · ${notesText(notes)}`}
              </span>
            </li>
          );
        })}
      </ul>
    </details>
  );
}

/** DS9 / R7: the card group renders the list only; upload code and ImageView load on first gesture. */
export function AttachmentsCard({ view, set }: TabProps) {
  const { writable: online, system } = useLive();
  const mobile = useMobile();
  const now = useNow();
  const input = useRef<HTMLInputElement>(null);
  const [Mod, setMod] = useState<Mod | null>(loaded);
  const pick = (files: File[]) =>
    import("./upload").then(
      (m) => {
        loaded = m;
        setMod(m);
        m.addFiles(view.id, files, set);
      },
      () => toast("error", START_FAILED),
    );

  const ro = view.status === "done" || view.status === "abandoned" || !view.writable;
  const roText = readOnlyText(view, system);
  const { rows: list, older } = rowsOf(view);
  const n = list.length;
  return (
    <section class="px-panel px-att" aria-label={ATTACHMENTS}>
      {roText && <Banner tone="info" title={roText} size={mobile ? "mobile" : "desktop"} />}
      <header class="px-panel__head">
        <h2 class="px-panel__title">{ATTACHMENTS}</h2>
        <span class="px-panel__meta">{n === 1 ? "1 file" : `${n} files`}</span>
      </header>
      {n === 0 ? (
        <p class="px-att__empty">{NO_ATTACHMENTS}</p>
      ) : (
        <ul class="px-att__list">
          {list.map((a) => (
            <li key={a.id} class="px-att__row">
              {display(a) === "image" ? (
                <Thumb item={view.id} a={a} />
              ) : (
                <span class="px-att__icon">{mediaText(a.media)}</span>
              )}
              <div class="px-att__body">
                {display(a) === "image" ? (
                  <span class="px-att__name">{a.name}</span>
                ) : a.media === "markdown" ? (
                  <Link class="px-att__name" href={`/items/${view.id}/attachments/${a.id}`}>
                    {a.name}
                  </Link>
                ) : (
                  <a class="px-att__name" href={attachmentUrl(view.id, a.id)} download={a.name}>
                    {a.name}
                  </a>
                )}
                <span class="px-att__detail">
                  <Who a={a.by} text={actorText} /> · {age(a.at, now)} {origin(view, a)}
                </span>
                {!!older.get(a.id)?.length && <History view={view} old={older.get(a.id) ?? []} />}
              </div>
              <span class="px-att__size">{bytes(a.size)}</span>
            </li>
          ))}
        </ul>
      )}
      {Mod && <Mod.FileRows item={view.id} ro={ro} off={online ? undefined : "px-att-offline"} />}
      {!ro && (
        <div class="px-att__add">
          <input
            ref={input}
            type="file"
            multiple
            hidden
            onChange={(e) => {
              const files = [...(e.currentTarget.files ?? [])];
              e.currentTarget.value = "";
              if (files.length) pick(files);
            }}
          />
          <Button
            variant="secondary"
            size={mobile ? "touch" : "sm"}
            disabled={!online}
            aria-describedby={online ? undefined : "px-att-offline"}
            onClick={() => input.current?.click()}
          >
            {ADD_FILE}
          </Button>
          {!online && (
            <span id="px-att-offline" class="px-panel__meta">
              {RECONNECT}
            </span>
          )}
        </div>
      )}
    </section>
  );
}
