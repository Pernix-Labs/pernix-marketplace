import "./project.css";
import type { ComponentChildren } from "preact";
import { useLayoutEffect, useRef } from "preact/hooks";
import type { ProjectView } from "../api";
import { EMPTY, save } from "../board/filters";
import { STATUSES } from "../board/order";
import { useLive } from "../live";
import { takeSkeletonFocus } from "../pages/lazy";
import { navigate, useRoute } from "../router";
import { plural, projectOf, syncWord } from "../system/model";
import { projectLabel, statusLabel } from "../text/labels";
import { useNow } from "../time";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";
import { Select } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import { StatusChip } from "../ui/StatusChip";
import { Tabs } from "../ui/Tabs";
import { Charter } from "./Charter";
import { Context } from "./Context";
import { Rulings } from "./Rulings";
import { RENAME_LIMIT } from "./text";
import { type ProjectReadError, useProject } from "./useProject";

const TABS = [
  ["charter", "Charter"],
  ["rulings", "Rulings"],
  ["context", "Context"],
] as const;
type TabKey = (typeof TABS)[number][0];

function Note({ text, children }: { text: string; children?: ComponentChildren }) {
  return (
    <section class="px-proj__card" aria-label="Project data">
      <p class="px-proj__meta">{text}</p>
      {children}
    </section>
  );
}

function DataState(p: {
  view: ProjectView | null;
  error: ProjectReadError | null;
  reread: () => void;
  mobile: boolean;
}) {
  if (p.error?.kind === "key") return <Note text="This project's name can't hold project data." />;
  if (p.error)
    return (
      <Note text="Can't load project data">
        <Button size={p.mobile ? "touch" : "md"} onClick={p.reread}>
          Retry
        </Button>
      </Note>
    );
  if (!p.view)
    return (
      <div class="px-proj__card" aria-hidden="true">
        <Skeleton />
        <Skeleton />
        <Skeleton />
      </div>
    );
  if (p.view.unreadable.length)
    return <Note text={`Couldn't read project data from: ${p.view.unreadable.join(", ")}.`} />;
  return null;
}

/** DS11 + D8: live board and system for Repos and Items; `GET /api/project` for the project cards. */
export function ProjectPage() {
  const { board, system } = useLive();
  const mobile = useMobile();
  const h1 = useRef<HTMLHeadingElement>(null);
  const { url } = useRoute();
  useLayoutEffect(() => {
    if (takeSkeletonFocus()) h1.current?.focus();
  }, []);
  const projects = system?.projects ?? [];
  const q = new URLSearchParams(url.split("?")[1]);
  const p = projectOf(projects, q.get("p"));
  const tab: TabKey = TABS.find(([k]) => k === q.get("t"))?.[0] ?? "charter";
  useNow(); // re-renders every minute: Project has no poll (F5)
  const now = Date.now();
  const entries = board?.entries ?? [];
  // R2.3: items, repos, filters and project data carry the stored name; `key` is the Orca id, for `?p=` only.
  const name = p?.name ?? "";
  const pd = useProject(name);
  const count = (n: string) => entries.filter((e) => e.project === n).length;
  const items = p ? entries.filter((e) => e.project === name) : [];
  const repos = p ? (system?.repos ?? []).filter((r) => r.project === name) : [];
  const byStatus = STATUSES.map((s) => [s, items.filter((e) => e.status === s).length] as const);
  const loading = !board || !system;

  const head = (
    <header class="px-proj__head">
      <p class="px-proj__eyebrow">Project</p>
      <h1 ref={h1} class="px-page__title" tabindex={-1}>
        {p ? projectLabel(p.key, system) : "Project"}
      </h1>
      {p && (
        <p class="px-proj__meta">{`Orca project · ${plural(repos.length, "repo")} · ${plural(items.length, "item")}`}</p>
      )}
    </header>
  );
  if (loading)
    return (
      <div class="px-proj">
        {head}
        {[0, 1].map((i) => (
          <div key={i} class="px-proj__card" aria-hidden="true">
            <Skeleton />
            <Skeleton />
            <Skeleton />
          </div>
        ))}
      </div>
    );
  if (!p)
    return (
      <div class="px-proj">
        {head}
        <EmptyState title="No Orca projects yet" size={mobile ? "mobile" : "page"}>
          Projects you add in Orca show here with their repos and items.
        </EmptyState>
      </div>
    );
  const view = pd.error ? null : pd.view;
  const state = (
    <DataState view={pd.view} error={pd.error} reread={() => void pd.reread()} mobile={mobile} />
  );
  const cards = view && {
    charter: <Charter view={view} mobile={mobile} />,
    rulings: <Rulings rulings={view.rulings} />,
    context: <Context context={view.context} />,
  };
  const side = (
    <>
      <section class="px-proj__card" aria-labelledby="px-proj-repos">
        <h2 id="px-proj-repos" class="px-proj__title">
          Repos
        </h2>
        <ul class="px-proj__list">
          {repos.map((r) => {
            const w = syncWord(r, now);
            return (
              <li key={r.repo}>
                <span class="px-proj__mono">{r.name}</span>
                <span class={`px-proj__word px-proj__word--${w.tone}`}>{w.word}</span>
              </li>
            );
          })}
        </ul>
      </section>
      <section class="px-proj__card" aria-labelledby="px-proj-items">
        <h2 id="px-proj-items" class="px-proj__title">
          Items by status
        </h2>
        {items.length ? (
          <ul class="px-proj__list">
            {byStatus
              .filter(([, n]) => n > 0)
              .map(([s, n]) => (
                <li key={s}>
                  <StatusChip status={s} label={statusLabel(s)} />
                  <span>{n}</span>
                </li>
              ))}
          </ul>
        ) : (
          <p class="px-proj__meta">No items in this project yet.</p>
        )}
        <Button
          variant="ghost"
          size={mobile ? "touch" : "md"}
          onClick={() => {
            save({ ...EMPTY, projects: [name] });
            navigate("/board");
          }}
        >
          Open on the board
        </Button>
      </section>
    </>
  );
  return (
    <div class="px-proj">
      {head}
      <Select
        label="Project"
        size={mobile ? "touch" : "md"}
        value={p.key}
        helper={RENAME_LIMIT}
        options={projects.map((x) => ({
          value: x.key,
          label: projectLabel(x.key, system),
          helper: plural(count(x.name), "item"),
        }))}
        onChange={(k) => navigate(`/project?p=${encodeURIComponent(k)}`, { replace: true })}
      />
      {mobile ? (
        <>
          {view && (
            <Tabs
              label="Project data"
              size="touch"
              tabs={TABS.map(([k, label]) => ({
                href: `/project?p=${encodeURIComponent(p.key)}&t=${k}`,
                label,
                count: k === "charter" ? undefined : view[k].length,
                active: k === tab,
              }))}
            />
          )}
          {state}
          {cards?.[tab]}
          {side}
        </>
      ) : (
        <div class="px-proj__cols">
          <div class="px-proj__col">
            {state}
            {cards?.charter}
            {cards?.rulings}
          </div>
          <div class="px-proj__col">
            {cards?.context}
            {side}
          </div>
        </div>
      )}
    </div>
  );
}
