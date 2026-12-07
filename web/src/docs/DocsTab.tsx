import "./docs.css";
import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef } from "preact/hooks";
import type { DocKind } from "../api";
import type { PartProps } from "../item/panels";
import { Link, navigate, useRoute } from "../router";
import { docLabel } from "../text/labels";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { Skeleton } from "../ui/Skeleton";
import { DocHead, KINDS } from "./DocHead";
import { before, defaultDoc, kindsOf } from "./model";
import { useRendered } from "./rendered";
import { afterBody, afterTitle, LOAD_FAILED, NO_DOCS, noDoc, openDoc, TO_OVERVIEW } from "./text";

export function DocsTab({ view, set, fresh }: PartProps) {
  const { url } = useRoute();
  const mobile = useMobile();
  const base = `/items/${view.id}`;
  const q = new URLSearchParams(url.split("?")[1] ?? "").get("doc");
  const kinds = kindsOf(view);
  const known = kinds.includes(q as DocKind);
  const doc = known ? (q as DocKind) : defaultDoc(view);
  useEffect(() => {
    if (q !== null && !known) navigate(`${base}/docs`, { replace: true });
  }, [q, known, base]);
  const painted = useRef(false);
  useLayoutEffect(() => {
    if (painted.current) return;
    painted.current = true;
    requestAnimationFrame(() => setTimeout(() => performance.mark("pernix:docs-paint"), 0));
  }, []);
  const i = KINDS.indexOf(doc);
  const current = view.docs?.[i]?.current ?? null;
  const body = useRendered(view.id, current);
  const size = mobile ? "mobile" : "page";
  const down = useRef<EventTarget | null>(null);
  // Back when the dialog was pushed over the item page, else replace: a direct load stays in Pernix (C11, D4).
  const close = () =>
    history.state?.from === base ? history.back() : navigate(base, { replace: true });
  const swap = (e: MouseEvent) => {
    const a = (e.target as Element).closest(
      `a[href="${base}/docs"], a[href^="${base}/docs?"], a[href^="#"]`,
    );
    if (!a || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    const href = a.getAttribute("href") ?? base;
    if (!href.startsWith("#")) return navigate(href, { replace: true });
    // A native #anchor would push an entry without `from`, so close could not go Back (C11).
    history.replaceState(history.state, "", href);
    let id = href.slice(1);
    try {
      id = decodeURIComponent(id);
    } catch {}
    // Only the dialog: the item page behind it can hold the same id.
    for (const n of (e.currentTarget as Element).querySelectorAll("[id]"))
      if (n.id === id) return n.scrollIntoView();
  };
  const dialog = (body: ComponentChildren) => (
    // biome-ignore lint/a11y/useKeyWithClickEvents lint/a11y/noStaticElementInteractions: backdrop click mirrors Escape and Close (R4.3).
    <div
      class="px-docs-dialog"
      onPointerDown={(e) => {
        down.current = e.target;
      }}
      onClickCapture={swap}
      onClick={(e) => {
        const t = e.target as Element;
        if (t.classList.contains("px-scrim") && down.current === t) close();
      }}
    >
      <Overlay size="lg" title={docLabel(doc)} onClose={close}>
        {body}
      </Overlay>
    </div>
  );

  // A Task without QA declared yes holds no docs (R3.1).
  if (!view.docs || kinds.length === 0)
    return dialog(
      <section class="px-docs" aria-label="Docs">
        <EmptyState
          title={NO_DOCS}
          size={size}
          action={
            <Link href={base} class={`px-btn px-btn--secondary px-btn--${mobile ? "touch" : "sm"}`}>
              {TO_OVERVIEW}
            </Link>
          }
        />
      </section>,
    );

  const missing = view.docs[i].gate === "missing";
  const prev = before(view, doc);
  const open = (e: MouseEvent) => {
    if (mobile || !current) return;
    if ((e.target as Element).closest("a, button") || getSelection()?.toString()) return;
    navigate(`${base}/attachments/${current}`);
  };
  return dialog(
    <section class="px-docs" aria-label="Docs">
      <DocHead view={view} doc={doc} mobile={mobile} head={!missing} set={set} fresh={fresh} />
      {missing ? (
        prev ? (
          <EmptyState
            title={afterTitle(doc, prev)}
            size={size}
            action={
              <Link
                href={`${base}/docs?doc=${prev}`}
                class={`px-btn px-btn--secondary px-btn--${mobile ? "touch" : "sm"}`}
              >
                {openDoc(prev)}
              </Link>
            }
          >
            {afterBody(doc, prev, view.agent ?? "The agent")}
          </EmptyState>
        ) : (
          <EmptyState title={noDoc(doc)} size={size} />
        )
      ) : body.state === "ok" ? (
        // biome-ignore lint/a11y/useKeyWithClickEvents lint/a11y/noStaticElementInteractions: desktop pointer shortcut; Request changes and the record link reach the same view.
        <div class="px-docs__body" onClick={open}>
          <MarkdownHtml html={body.html} />
        </div>
      ) : body.state === "failed" ? (
        <EmptyState
          title={LOAD_FAILED}
          size={size}
          action={
            <Button size={mobile ? "touch" : "sm"} onClick={body.retry}>
              Retry
            </Button>
          }
        />
      ) : (
        <div class="px-docs__body" aria-busy="true">
          <Skeleton />
          <Skeleton />
          <Skeleton />
        </div>
      )}
    </section>,
  );
}
