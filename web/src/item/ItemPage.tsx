import "./item.css";
import type { Fail } from "../client/http";
import { useLive } from "../live";
import { Link } from "../router";
import type { Params } from "../routes";
import { useNow } from "../time";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { ErrorPage } from "../ui/ErrorPage";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { Tabs } from "../ui/Tabs";
import { Details } from "./Details";
import { Header } from "./Header";
import { HistoryList } from "./HistoryList";
import { Notice } from "./Notice";
import { Overview } from "./Overview";
import { useItem } from "./useItem";

export const notFound = (f: Fail) =>
  (f.type === "api" && (f.status === 404 || f.error.kind === "not-found")) ||
  (f.type === "http" && f.status === 404);

export function ItemPage({ params }: { params: Params }) {
  const id = params.id;
  const { view, fail, retry } = useItem(id);
  const { writable, system } = useLive();
  const mobile = useMobile();
  const now = useNow();
  const size = mobile ? "mobile" : "page";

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
  if (!view && fail)
    return (
      <div class="px-item px-item--center">
        <h1 class="px-sr-only" tabindex={-1}>
          Can't load this item
        </h1>
        <ErrorPage
          title="Can't load this item"
          size={mobile ? "mobile" : "desktop"}
          action={
            <Button variant="secondary" size={mobile ? "touch" : "md"} onClick={retry}>
              Retry
            </Button>
          }
        />
      </div>
    );
  if (!view)
    return (
      <div class="px-item" aria-busy="true">
        <h1 class="px-sr-only" tabindex={-1}>
          {id}
        </h1>
        <div class="px-item__skel">
          <Skeleton />
          <Skeleton />
        </div>
        <div class="px-panel px-item__skelcard">
          <Skeleton />
          <Skeleton />
          <Skeleton />
        </div>
      </div>
    );

  const history = params.tab === "history";
  const canMove = view.writable && writable;
  return (
    <div class="px-item">
      <Header view={view} mobile={mobile} canMove={canMove} system={system} now={now} />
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
