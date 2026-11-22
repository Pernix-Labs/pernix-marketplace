import "./item.css";
import { useLayoutEffect, useRef } from "preact/hooks";
import type { Fail } from "../client/http";
import { useLive } from "../live";
import { announcement } from "../move/flow";
import { Link } from "../router";
import type { Params } from "../routes";
import { useStore } from "../store";
import { useNow } from "../time";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";
import { Tabs } from "../ui/Tabs";
import { Details } from "./Details";
import { Header } from "./Header";
import { HistoryList } from "./HistoryList";
import { ItemLoadError, ItemSkeleton, takeSkeletonFocus } from "./lazy";
import { Notice } from "./Notice";
import { Overview } from "./Overview";
import { useItem } from "./useItem";

export const notFound = (f: Fail) =>
  (f.type === "api" && (f.status === 404 || f.error.kind === "not-found")) ||
  (f.type === "http" && f.status === 404);

export function ItemPage({ params }: { params: Params }) {
  const id = params.id;
  const { view, fail, retry, set, fresh } = useItem(id);
  const said = useStore(announcement);
  const { writable, system } = useLive();
  const mobile = useMobile();
  const now = useNow();
  const size = mobile ? "mobile" : "page";
  const painted = useRef(false);
  // B9: once per mount, after the layout effect of the first render with a view.
  useLayoutEffect(() => {
    if (!view || painted.current) return;
    painted.current = true;
    requestAnimationFrame(() => setTimeout(() => performance.mark("pernix:item-paint"), 0));
  }, [view]);
  useLayoutEffect(() => {
    if (takeSkeletonFocus())
      document.querySelector<HTMLElement>('.px-item h1[tabindex="-1"]')?.focus();
  });

  if (!view && fail && notFound(fail))
    return (
      <div class="px-item px-item--center">
        <h1 class="px-sr-only" tabindex={-1}>
          Item not found
        </h1>
        <EmptyState
          icon="board"
          title="Item not found"
          size={size}
          action={
            <Link
              href="/board"
              class={`px-btn px-btn--secondary px-btn--${mobile ? "touch" : "md"}`}
            >
              Go to board
            </Link>
          }
        >
          There is no item {id} on this board.
        </EmptyState>
      </div>
    );
  if (!view && fail) return <ItemLoadError onRetry={retry} />;
  if (!view) return <ItemSkeleton id={id} />;

  const history = params.tab === "history";
  const canMove = view.writable && writable;
  return (
    <div class="px-item">
      <div class="px-sr-only" role="status" aria-live="polite">
        {said}
      </div>
      <Header
        view={view}
        mobile={mobile}
        canMove={canMove}
        system={system}
        now={now}
        set={set}
        fresh={fresh}
      />
      <Notice view={view} mobile={mobile} />
      {!mobile && (
        <Tabs
          label="Item"
          tabs={[
            { href: `/items/${id}`, label: "Overview", active: !history },
            { href: `/items/${id}/history`, label: "History", active: history },
          ]}
        />
      )}
      {mobile ? (
        <div class="px-item__main">
          <Overview view={view} now={now} mobile />
          <Details view={view} system={system} mobile />
          {view.history.length > 0 && <HistoryList view={view} now={now} />}
        </div>
      ) : (
        <div class="px-item__cols">
          <div class="px-item__main">
            {history ? (
              <HistoryList view={view} now={now} />
            ) : (
              <Overview view={view} now={now} mobile={false} />
            )}
          </div>
          <aside class="px-item__side">
            <Details view={view} system={system} />
          </aside>
        </div>
      )}
    </div>
  );
}
