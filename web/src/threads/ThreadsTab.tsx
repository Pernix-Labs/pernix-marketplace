import "./threads.css";
import type { RefObject } from "preact";
import { useEffect, useLayoutEffect, useRef } from "preact/hooks";
import type { PartProps } from "../item/panels";
import { useLive } from "../live";
import { Link, navigate, useRoute } from "../router";
import { useStore } from "../store";
import { useNow } from "../time";
import { Banner } from "../ui/Banner";
import { EmptyState } from "../ui/EmptyState";
import { useLeaveGuard } from "../ui/guard";
import { useMobile } from "../ui/media";
import { composer, dirty, discard, drafts, sentRows } from "./ComposerStub";
import { NewThread } from "./NewThread";
import { type Io, landed, queue } from "./send";
import { Thread } from "./Thread";
import { ThreadList } from "./ThreadList";
import { EMPTY_BODY, EMPTY_BODY_MOBILE, EMPTY_TITLE, PICK_BODY, PICK_TITLE } from "./text";
import { readOnlyText } from "./title";

export type TabProps = PartProps;

export function ThreadsTab({ view, set, fresh }: TabProps) {
  const { url } = useRoute();
  const { writable: online, system } = useLive();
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

  const pane = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const el = pane.current;
    if (!t || !el) return;
    const from = document.querySelector(".px-item__top")?.getBoundingClientRect().bottom ?? 0;
    const body = el.closest(".px-dialog__body, .px-sheet__body");
    const to = body?.getBoundingClientRect().bottom ?? innerHeight;
    const y = el.getBoundingClientRect().top;
    if (y < from || y > (from + to) / 2) el.scrollIntoView({ behavior: "instant" });
  }, [t?.id]);

  const ro = view.status === "done" || view.status === "abandoned" || !view.writable;
  const io: Io = { view, set, fresh };
  useStore(drafts);
  const all = useStore(queue(view.id));
  // F4: a queued post whose real post landed leaves, in every thread, so dirty() clears.
  useEffect(() => {
    for (const x of view.threads) for (const p of landed(view.id, x)) sentRows.delete(p.key);
  }, [view.threads, all]);
  // R3.8: drafts survive a thread switch, so moves inside the tab pass.
  const { dialog } = useLeaveGuard(
    dirty(view.id),
    false,
    (to) => to.split(/[?#]/)[0] === base,
    () => discard(view.id),
  );
  const size = mobile ? "touch" : "sm";
  const startHref = `${base}?thread=new`;
  const roText = readOnlyText(view, system);
  const banner = roText && (
    <Banner tone="info" title={roText} size={mobile ? "mobile" : "desktop"} />
  );

  if (view.threads.length === 0 && q !== "new")
    return (
      <section class="px-threads" aria-label="Threads">
        {banner}
        {dialog}
        <EmptyState
          title={EMPTY_TITLE}
          size={mobile ? "mobile" : "page"}
          action={
            !ro && (
              <Link
                href={startHref}
                class={`px-btn px-btn--primary px-btn--${size}`}
                onPointerEnter={composer.prefetch}
              >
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
        <h2 class="px-panel__title">
          Threads <span class="px-panel__meta">({view.threads.length})</span>
        </h2>
        {!ro && (
          <Link
            href={startHref}
            class={`px-btn px-btn--secondary px-btn--${size}`}
            onPointerEnter={composer.prefetch}
          >
            New thread
          </Link>
        )}
      </header>
      <ThreadList view={view} open={t?.id} now={now} />
    </section>
  );
  const right = t ? (
    <Thread key={t.id} t={t} io={io} ro={ro} online={online} now={now} mobile={mobile} />
  ) : q === "new" && !ro ? (
    <NewThread io={io} online={online} mobile={mobile} />
  ) : mobile ? null : (
    <EmptyState title={PICK_TITLE}>{PICK_BODY}</EmptyState>
  );

  return (
    <section class="px-threads" aria-label="Threads" ref={mobile ? pane : undefined}>
      {banner}
      {dialog}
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
          <div class="px-threads__open" ref={pane as RefObject<HTMLDivElement>}>
            {right}
          </div>
        </div>
      )}
    </section>
  );
}
