import "./docs.css";
import { useEffect, useLayoutEffect, useRef } from "preact/hooks";
import type { DocKind } from "../api";
import type { PartProps } from "../item/panels";
import { Link, navigate, useRoute } from "../router";
import { agentLabel } from "../text/labels";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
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
  // A doc switch or a #anchor inside the page: replaced, so no entry is added and Back leaves the page.
  const swap = (e: MouseEvent) => {
    const a = (e.target as Element).closest(
      `a[href="${base}/docs"], a[href^="${base}/docs?"], a[href^="#"]`,
    );
    if (!a || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    const href = a.getAttribute("href") ?? base;
    if (!href.startsWith("#")) return navigate(href, { replace: true });
    // A native #anchor would push an entry without the router's state, so goBack would miss it (C11).
    history.replaceState(history.state, "", href);
    let id = href.slice(1);
    try {
      id = decodeURIComponent(id);
    } catch {}
    // Only this page: the item header and the tabs above can hold the same id.
    for (const n of (e.currentTarget as Element).querySelectorAll("[id]"))
      if (n.id === id) return n.scrollIntoView();
  };

  // A Task without QA declared yes holds no docs (R3.1).
  if (!view.docs || kinds.length === 0)
    return (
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
      </section>
    );

  const missing = view.docs[i].gate === "missing";
  const prev = before(view, doc);
  const open = (e: MouseEvent) => {
    if (mobile || !current) return;
    if ((e.target as Element).closest("a, button") || getSelection()?.toString()) return;
    navigate(`${base}/attachments/${current}`);
  };
  return (
    <section class="px-docs" aria-label="Docs" onClickCapture={swap}>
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
            {afterBody(doc, prev, view.agent ? agentLabel(view.agent) : "The agent")}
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
    </section>
  );
}
