import "./attach.css";
import { useRef, useState } from "preact/hooks";
import type { AttachmentView, ItemView } from "../api";
import { attachmentUrl } from "../client/attachments";
import { useLive } from "../live";
import { Link } from "../router";
import { actorText } from "../text/history";
import type { TabProps } from "../threads/ThreadsTab";
import { READ_ONLY, RECONNECT, titleOf } from "../threads/title";
import { age, useNow } from "../time";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { toast } from "../ui/toasts";
import { display } from "./display";
import {
  ADD_FILE,
  ATTACHMENTS,
  bytes,
  fromThread,
  mediaText,
  NO_ATTACHMENTS,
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
  return (
    <Link href={`/items/${view.id}/threads?thread=${id}`}>{fromThread(t ? titleOf(t) : id)}</Link>
  );
}

/** DS9 / R7: the card group renders the list only; upload code and ImageView load on first gesture. */
export function AttachmentsCard({ view, set }: TabProps) {
  const { writable: online } = useLive();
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
  const list = view.attachments.slice().sort((a, b) => b.at - a.at);
  const n = list.length;
  return (
    <section class="px-panel px-att" aria-label={ATTACHMENTS}>
      {!view.writable && (
        <Banner tone="info" title={READ_ONLY} size={mobile ? "mobile" : "desktop"} />
      )}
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
                  {actorText(a.by)} · {age(a.at, now)} {origin(view, a)}
                </span>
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
