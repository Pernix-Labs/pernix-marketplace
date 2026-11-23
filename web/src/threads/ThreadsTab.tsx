import "./threads.css";
import type { ComponentType } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { EventView, ItemView } from "../api";
import type { PartProps } from "../item/panels";
import { useLive } from "../live";
import { Link, navigate, useRoute } from "../router";
import { useNow } from "../time";
import { Banner } from "../ui/Banner";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";
import type { Io } from "./send";
import { Thread } from "./Thread";
import { ThreadList } from "./ThreadList";
import {
  EMPTY_BODY,
  EMPTY_BODY_MOBILE,
  EMPTY_TITLE,
  PICK_BODY,
  PICK_TITLE,
  READ_ONLY,
} from "./text";

type Composer = ComponentType<{ value: string; onInput(v: string): void; item: string }>;

// shortcut: `item/panels.tsx` passes only `view` today; until it adds `set`/`fresh`, the event re-read applies 200s.
export type TabProps = PartProps & {
  set?: (v: ItemView, e?: EventView[]) => void;
  fresh?: () => Promise<ItemView | null>;
};

function Slot({ item }: { item: string }) {
  const [draft, setDraft] = useState("");
  const [C, setC] = useState<Composer | null>(null);
  const load = () =>
    import("./Composer").then(
      (m) => setC(() => m.Composer),
      () => {},
    );
  return C ? (
    <C value={draft} onInput={setDraft} item={item} />
  ) : (
    <textarea
      aria-label="Message"
      value={draft}
      onFocus={(e) => !e.currentTarget.value && load()}
      onInput={(e) => setDraft(e.currentTarget.value)}
    />
  );
}

export function ThreadsTab({ view, set, fresh }: TabProps) {
  const { url } = useRoute();
  const { writable: online } = useLive();
  const mobile = useMobile();
  const now = useNow();
  const base = `/items/${view.id}/threads`;
  const q = new URLSearchParams(url.split("?")[1] ?? "").get("thread");
  const t = q && q !== "new" ? view.threads.find((x) => x.id === q) : undefined;
  const unknown = q !== null && q !== "new" && !t;
  useEffect(() => {
    if (unknown) navigate(base, { replace: true });
  }, [unknown, base]);
  const painted = useRef(false);
  useLayoutEffect(() => {
    if (painted.current) return;
    painted.current = true;
    requestAnimationFrame(() => setTimeout(() => performance.mark("pernix:threads-paint"), 0));
  }, []);

  const ro = view.status === "done" || view.status === "abandoned" || !view.writable;
  const io: Io = { view, set: set ?? (() => {}), fresh: fresh ?? (async () => null) };
  const size = mobile ? "touch" : "sm";
  const startHref = `${base}?thread=new`;
  const banner = !view.writable && (
    <Banner tone="info" title={READ_ONLY} size={mobile ? "mobile" : "desktop"} />
  );

  if (view.threads.length === 0 && q !== "new")
    return (
      <section class="px-threads" aria-label="Threads">
        {banner}
        <EmptyState
          title={EMPTY_TITLE}
          size={mobile ? "mobile" : "page"}
          action={
            !ro && (
              <Link href={startHref} class={`px-btn px-btn--primary px-btn--${size}`}>
                Start a thread
              </Link>
            )
          }
        >
          {mobile ? EMPTY_BODY_MOBILE : EMPTY_BODY}
        </EmptyState>
      </section>
    );

  const list = (
    <section class="px-panel px-threads__list" aria-label="Thread list">
      <header class="px-panel__head">
        <h2 class="px-panel__title">Threads</h2>
        <span class="px-panel__meta">{view.threads.length} threads</span>
        {!ro && (
          <Link href={startHref} class={`px-btn px-btn--secondary px-btn--${size}`}>
            New thread
          </Link>
        )}
      </header>
      <ThreadList view={view} open={t?.id} now={now} />
    </section>
  );
  const right = t ? (
    <>
      <Thread key={t.id} t={t} io={io} ro={ro} online={online} now={now} mobile={mobile} />
      {!ro && t.state === "open" && <Slot key={t.id} item={view.id} />}
    </>
  ) : q === "new" && !ro ? (
    <section class="px-panel" aria-label="New thread">
      <h2 class="px-panel__title">New thread</h2>
      <Slot key="new" item={view.id} />
    </section>
  ) : mobile ? null : (
    <EmptyState title={PICK_TITLE}>{PICK_BODY}</EmptyState>
  );

  return (
    <section class="px-threads" aria-label="Threads">
      {banner}
      {mobile ? (
        right ? (
          <>
            <Link href={base} class="px-threads__back">
              Threads
            </Link>
            {right}
          </>
        ) : (
          list
        )
      ) : (
        <div class="px-threads__split">
          {list}
          <div class="px-threads__open">{right}</div>
        </div>
      )}
    </section>
  );
}
