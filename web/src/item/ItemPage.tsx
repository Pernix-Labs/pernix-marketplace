import "./item.css";
import { useEffect, useLayoutEffect, useRef } from "preact/hooks";
import type { Fail } from "../client/http";
import { DocTabPips } from "../docs/TabPips";
import { useLive } from "../live";
import { announcement } from "../move/flow";
import { reportCount } from "../reports/count";
import { Link } from "../router";
import type { Params } from "../routes";
import { useStore } from "../store";
import { useNow } from "../time";
import { Copyable } from "../ui/Copyable";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";
import { Tabs } from "../ui/Tabs";
import { Details } from "./Details";
import { Header } from "./Header";
import { HistoryList } from "./HistoryList";
import { ItemTop } from "./ItemTop";
import { ItemLoadError, ItemSkeleton, takeSkeletonFocus } from "./lazy";
import { MissingNote } from "./MissingNote";
import { Notice } from "./Notice";
import { Overview } from "./Overview";
import {
  annotate,
  assign,
  attachments,
  docs,
  expertChats,
  experts,
  Panel,
  type Part,
  reports,
  roleAgents,
  threads,
} from "./panels";
import { useItem } from "./useItem";

export const notFound = (f: Fail) =>
  (f.type === "api" && (f.status === 404 || f.error.kind === "not-found")) ||
  (f.type === "http" && f.status === 404);

const WARM = { docs, reports, threads, assignments: assign };
/** DS1: pointer or focus on a lazy tab link prefetches its chunk (delegated: `Tabs` links take no handlers). */
const warm = (e: Event) => {
  const a = (e.target as Element).closest?.(
    'a[href$="/docs"], a[href*="/docs?"], a[href$="/reports"], a[href$="/threads"], a[href$="/assignments"]',
  );
  const t = a?.getAttribute("href")?.split("?")[0].split("/").pop() as
    | keyof typeof WARM
    | undefined;
  if (t) WARM[t].prefetch();
};

export function ItemPage({ params }: { params: Params }) {
  const id = params.id;
  const { view, fail, retry, set, fresh } = useItem(id);
  const project = useRef<string | undefined>(undefined);
  project.current = view?.project;
  // A project default changed: no item event says so. Before the first view, any project may be this item's.
  useEffect(() => {
    const on = (e: Event) => {
      const name = JSON.parse((e as MessageEvent<string>).data).project;
      if (!project.current || name === project.current) void fresh(true);
    };
    addEventListener("px-project", on);
    return () => removeEventListener("px-project", on);
  }, [id]);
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
      document
        .querySelector<HTMLElement>('.px-item h1[tabindex="-1"]')
        ?.focus({ preventScroll: true });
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
          <>
            There is no item <Copyable text={id}>{id}</Copyable> on this board.
          </>
        </EmptyState>
      </div>
    );
  if (!view && fail) return <ItemLoadError onRetry={retry} />;
  if (!view) return <ItemSkeleton id={id} />;

  const at = view.attachments.find((a) => a.id === params.at);
  const tab =
    params.at === undefined
      ? (params.tab ?? "overview")
      : at && typeof at.kind === "object" && "spec-doc" in at.kind
        ? "docs"
        : "overview";
  const history = tab === "history";
  const tabs = [
    { href: `/items/${id}`, label: "Overview", active: tab === "overview" },
    ...(view.docs && (view.type === "spec" || view.needsQa)
      ? [
          {
            href: `/items/${id}/docs`,
            label: "Docs",
            active: tab === "docs",
            pips: <DocTabPips view={view} />,
          },
        ]
      : []),
    {
      href: `/items/${id}/threads`,
      label: "Threads",
      count: view.threads.length,
      active: tab === "threads",
    },
    {
      href: `/items/${id}/reports`,
      label: "Reports",
      count: reportCount(view),
      active: tab === "reports",
    },
    { href: `/items/${id}/history`, label: "History", active: history },
    {
      href: `/items/${id}/assignments`,
      label: "Assignments",
      count: view.assignments.length,
      active: tab === "assignments",
    },
  ];
  const props = { view, set, fresh, at: params.at };
  const lazyMain: [Part, string] | null =
    params.at !== undefined
      ? [annotate, "Can't load this tab"]
      : tab === "docs"
        ? [docs, "Can't load this tab"]
        : tab === "reports"
          ? [reports, "Can't load this tab"]
          : tab === "threads"
            ? [threads, "Can't load this tab"]
            : tab === "assignments"
              ? [assign, "Can't load this tab"]
              : null;
  const lazyPanel = lazyMain && (
    <Panel
      of={lazyMain[0]}
      props={props}
      failed={lazyMain[1]}
      key={lazyMain[0].name + (params.at ?? "")}
    />
  );
  const attachmentsPanel = (
    <Panel of={attachments} props={props} failed="Can't load attachments" key="attachments" />
  );
  const expertsPanel = (
    <Panel of={experts} props={props} failed="Can't load the experts" key="experts" />
  );
  const chatsPanel = (
    <Panel of={expertChats} props={props} failed="Can't load expert chats" key="chats" />
  );
  const agentsPanel = view.roleAgents && (
    <Panel of={roleAgents} props={props} failed="Can't load the agents" key="agents" />
  );
  const canMove = view.writable && writable;
  return (
    <div class="px-item">
      <div class="px-sr-only" role="status" aria-live="polite">
        {said}
      </div>
      <ItemTop id={id} tab={params.at ?? tab}>
        <Header
          view={view}
          mobile={mobile}
          canMove={canMove}
          system={system}
          now={now}
          set={set}
          fresh={fresh}
        />
        <div class="px-item__tabs" onPointerOver={warm} onFocusCapture={warm}>
          <Tabs label="Item" size={mobile ? "touch" : "md"} tabs={tabs} />
        </div>
      </ItemTop>
      <Notice view={view} mobile={mobile} set={set} fresh={fresh} />
      <MissingNote list={view.missingExperts} mobile={mobile} />
      {mobile ? (
        <div class="px-item__main">
          {lazyPanel ??
            (history ? (
              <HistoryList view={view} now={now} />
            ) : (
              <>
                <Overview view={view} now={now} mobile set={set} fresh={fresh} />
                <Panel of={assign} props={props} failed="Can't load assignments" key="assign" />
                {attachmentsPanel}
                {expertsPanel}
                {chatsPanel}
                <Details view={view} system={system} mobile now={now} set={set} fresh={fresh} />
                {agentsPanel}
                {view.history.length > 0 && <HistoryList view={view} now={now} />}
              </>
            ))}
        </div>
      ) : (
        <div class="px-item__cols">
          <div class="px-item__main">
            {lazyPanel ??
              (history ? (
                <HistoryList view={view} now={now} />
              ) : (
                <>
                  <Overview view={view} now={now} mobile={false} set={set} fresh={fresh} />
                  {attachmentsPanel}
                  {expertsPanel}
                  {chatsPanel}
                </>
              ))}
          </div>
          <aside class="px-item__side">
            <Details view={view} system={system} now={now} set={set} fresh={fresh} />
            {agentsPanel}
          </aside>
        </div>
      )}
    </div>
  );
}
