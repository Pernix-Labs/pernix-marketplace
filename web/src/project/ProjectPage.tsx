import "./project.css";
import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { ActorView, ContextView, ProjectCommand, ProjectView, RulingView } from "../api";
import { STATUSES } from "../board/order";
import { useLive } from "../live";
import { loader, takeSkeletonFocus } from "../pages/lazy";
import { Link, navigate, setLeaveGuard, useRoute } from "../router";
import type { Params } from "../routes";
import { plural, projectOf, syncWord } from "../system/model";
import { projectLabel, statusLabel } from "../text/labels";
import { RECONNECT } from "../threads/title";
import { useNow } from "../time";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
import { Select } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import { StatusChip } from "../ui/StatusChip";
import { Tabs } from "../ui/Tabs";
import { toast } from "../ui/toasts";
import { Who } from "../ui/Who";
import { history, send } from "./api";
import { Charter, Version } from "./Charter";
import { Context } from "./Context";
import { Rulings } from "./Rulings";
import {
  dayTime,
  eventText,
  NO_REPO,
  RENAME_LIMIT,
  type Refusal,
  refusal,
  SAVE_FAILED,
  STALE,
  whoText,
} from "./text";
import { type ProjectReadError, useProject } from "./useProject";

const TABS = [
  ["charter", "Charter"],
  ["rulings", "Rulings"],
  ["context", "Context"],
  ["history", "History"],
] as const;
type TabKey = (typeof TABS)[number][0];

const editorChunk = loader(() => import("./CharterEditor"));
const dialogChunk = loader(() => import("./dialogs"));
const confirmChunk = loader(() => import("../item/ConfirmDialog"));
const historyChunk = loader(() => import("./History"));
const HISTORY_TEXT = {
  event: eventText,
  Who: ({ a }: { a: ActorView }) => <Who a={a} text={whoText} />,
  when: dayTime,
  Html: MarkdownHtml,
};

type Open =
  | { kind: "charter" | "ruling" | "context" }
  | { kind: "retire"; r: RulingView }
  | { kind: "remove"; c: ContextView }
  | { kind: "switch"; to: string; replace?: boolean };
type Ask = { key: string; busy: boolean; error: string | null };
type Mods = {
  editor?: typeof import("./CharterEditor");
  dialogs?: typeof import("./dialogs");
  confirm?: typeof import("../item/ConfirmDialog");
  history?: typeof import("./History");
};

import { LegacyProject } from "./LegacyProject";
import { ProjectsList } from "./ProjectsList";

const targetOf = (c: ContextView) => c.path ?? c.link ?? "";
const hrefOf = (k: string) => `/projects/${encodeURIComponent(k)}`;
const decode = (seg: string) => {
  try {
    return decodeURIComponent(seg);
  } catch {
    return null;
  }
};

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
export function ProjectPage({ params }: { params: Params }) {
  const { board, system, writable } = useLive();
  const [open, setOpen] = useState<Open | null>(null);
  // F1: the editor is apart from `open`, so a dialog never unmounts it or its draft.
  // P1: it holds the key of the project it was opened on.
  const [editing, setEditing] = useState<string | null>(null);
  const [mods, setMods] = useState<Mods>({});
  const [lost, setLost] = useState<Open | null>(null);
  const [ask, setAsk] = useState<Ask>({ key: "", busy: false, error: null });
  const [notice, setNotice] = useState<string | null>(null);
  const [hist, setHist] = useState<"off" | "on" | "lost">("off");
  const mobile = useMobile();
  const h1 = useRef<HTMLHeadingElement>(null);
  const { url } = useRoute();
  useLayoutEffect(() => {
    if (takeSkeletonFocus()) h1.current?.focus();
  }, []);
  const projects = system?.projects ?? [];
  const q = new URLSearchParams(url.split("?")[1]);
  const key = decode(params.key);
  const p = projectOf(projects, key);
  const tab: TabKey = TABS.find(([k]) => k === q.get("t"))?.[0] ?? "charter";
  useNow(); // re-renders every minute: Project has no poll (F5)
  const now = Date.now();
  const entries = board?.entries ?? [];
  // R2.3: items, repos, filters and project data carry the stored name; `key` is the Orca id, for `?p=` only.
  const name = p?.name ?? "";
  const pd = useProject(name);
  useEffect(() => {
    // R2.6. A microtask: the shell's route effect runs after this one on a URL change and sets the route title.
    if (name) queueMicrotask(() => (document.title = `${name} · Pernix`));
  }, [name, url]);
  const count = (n: string) => entries.filter((e) => e.project === n).length;
  const items = p ? entries.filter((e) => e.project === name) : [];
  const repos = p ? (system?.repos ?? []).filter((r) => r.project === name) : [];
  const byStatus = STATUSES.map((s) => [s, items.filter((e) => e.status === s).length] as const);
  const loading = !board || !system;
  const showHistory = () =>
    historyChunk.load().then(
      (m) => {
        setMods((x) => ({ ...x, history: m }));
        setHist("on");
      },
      () => setHist("lost"),
    );
  const onHistoryTab = mobile && tab === "history";
  useEffect(() => {
    if (onHistoryTab) void showHistory();
  }, [onHistoryTab]);
  const go = (o: Open) => {
    setLost(null);
    const [l, slot] =
      o.kind === "charter"
        ? ([editorChunk, "editor"] as const)
        : o.kind === "ruling" || o.kind === "context"
          ? ([dialogChunk, "dialogs"] as const)
          : ([confirmChunk, "confirm"] as const);
    (l.load() as Promise<unknown>).then(
      (m) => {
        setMods((x) => ({ ...x, [slot]: m }));
        setAsk({ key: crypto.randomUUID(), busy: false, error: null });
        o.kind === "charter" ? setEditing(p?.key ?? null) : setOpen(o);
      },
      () => setLost(o),
    );
  };
  // P1: with the editor open, leaving its project by any path (nav link, back/forward, another page) asks first.
  const rows = useRef(projects);
  rows.current = projects;
  useEffect(() => {
    if (!editing) return;
    setLeaveGuard((to) => {
      const u = new URL(to, location.href);
      const seg = u.pathname.match(/^\/projects\/([^/]+)$/)?.[1];
      const stay = !!seg && projectOf(rows.current, decode(seg))?.key === editing;
      if (!stay) go({ kind: "switch", to });
      return stay;
    });
    return () => setLeaveGuard(null);
  }, [editing]);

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
        <EmptyState
          title="Project not found"
          size={mobile ? "mobile" : "page"}
          action={
            <Link
              href="/projects"
              class={`px-btn px-btn--secondary px-btn--${mobile ? "touch" : "md"}`}
            >
              Go to projects
            </Link>
          }
        >
          There is no Orca project {key ?? params.key}.
        </EmptyState>
      </div>
    );
  // F2: a failed reread keeps the last view while the editor is open, so its draft stays.
  const view = pd.error && !editing ? null : pd.view;
  const size = mobile ? "touch" : "md";
  const why = !writable ? RECONNECT : view?.repos === 0 ? NO_REPO : null;

  const close = () => {
    setEditing(null);
    document.getElementById("px-proj-charter")?.focus();
  };
  const write = async (cmd: ProjectCommand, key: string): Promise<Refusal | null> => {
    const r = await send(name, cmd, key);
    if (r.ok) {
      toast("success", r.value.summary);
      setNotice(r.value.held < r.value.repos ? r.value.summary : null);
      if (cmd.kind === "save-charter") close();
      else setOpen(null);
      void pd.reread();
      return null;
    }
    const x = refusal(r.fail);
    if (x.gone || x.stale) void pd.reread();
    return x;
  };
  const pick = (k: string) => navigate(hrefOf(k));
  const confirmWrite = async (cmd: ProjectCommand) => {
    setAsk((a) => ({ ...a, busy: true, error: null }));
    const x = await write(cmd, ask.key);
    if (x) setAsk((a) => ({ ...a, busy: false, error: x.text }));
  };
  const btn = (
    label: string,
    o: Open,
    variant: "secondary" | "ghost" = "secondary",
    named?: string,
  ) => (
    <Button
      aria-label={named}
      variant={variant}
      size={size}
      disabled={!!why}
      title={why ?? undefined}
      onClick={() => go(o)}
    >
      {label}
    </Button>
  );
  const m = mods;
  const gesture = (
    <>
      {lost && (
        <Banner
          tone="error"
          role="alert"
          size={mobile ? "mobile" : "desktop"}
          title="Can't load this dialog"
          action={
            <Button size={size} onClick={() => go(lost)}>
              Retry
            </Button>
          }
        />
      )}
      {notice && <Banner tone="info" size={mobile ? "mobile" : "desktop"} title={notice} />}
      {open?.kind === "ruling" && m.dialogs && (
        <m.dialogs.AddRuling write={write} onClose={() => setOpen(null)} />
      )}
      {open?.kind === "context" && m.dialogs && (
        <m.dialogs.AddContext write={write} onClose={() => setOpen(null)} />
      )}
      {open?.kind === "switch" && m.confirm && (
        <m.confirm.Confirm
          title="Discard your charter draft?"
          body="Your draft isn't saved. Leaving this project discards it."
          confirm="Discard"
          busyLabel="Discard"
          tone="danger"
          local
          busy={false}
          error={null}
          onConfirm={() => {
            setOpen(null);
            setEditing(null);
            navigate(open.to, { force: true, replace: open.replace });
          }}
          onClose={() => setOpen(null)}
        />
      )}
      {(open?.kind === "retire" || open?.kind === "remove") && m.confirm && (
        <m.confirm.Confirm
          {...(open.kind === "retire"
            ? {
                title: "Retire this ruling?",
                body: `“${open.r.quote}” leaves the standing rulings. It stays in history.`,
                confirm: "Retire",
                busyLabel: "Retiring…",
              }
            : {
                title: "Remove this context?",
                body: `${targetOf(open.c)} leaves the context list. It stays in history.`,
                confirm: "Remove",
                busyLabel: "Removing…",
              })}
          tone="danger"
          busy={ask.busy}
          error={ask.error}
          onConfirm={() =>
            confirmWrite(
              open.kind === "retire"
                ? { kind: "retire-ruling", id: open.r.id }
                : { kind: "remove-context", id: open.c.id },
            )
          }
          onClose={() => !ask.busy && setOpen(null)}
        />
      )}
    </>
  );
  const state = (
    <DataState view={pd.view} error={pd.error} reread={() => void pd.reread()} mobile={mobile} />
  );
  const cards = view && {
    charter: (
      <Charter
        view={view}
        mobile={mobile}
        action={btn(view.charter ? "Edit charter" : "Write the charter", { kind: "charter" })}
        editor={
          editing === p.key &&
          m.editor && (
            <m.editor.CharterEditor
              view={view}
              mobile={mobile}
              text={{ stale: STALE, Version, failed: SAVE_FAILED }}
              write={write}
              reread={pd.reread}
              onClose={close}
            />
          )
        }
      />
    ),
    rulings: (
      <Rulings
        rulings={view.rulings}
        add={btn("Add ruling", { kind: "ruling" })}
        retire={(r) => btn("Retire", { kind: "retire", r }, "ghost", `Retire ruling “${r.quote}”`)}
      />
    ),
    context: (
      <Context
        context={view.context}
        add={btn("Add context", { kind: "context" })}
        remove={(c) =>
          btn("Remove", { kind: "remove", c }, "ghost", `Remove context ${targetOf(c)}`)
        }
      />
    ),
  };
  const historyPart = (
    <>
      {hist === "lost" && (
        <Banner
          tone="error"
          role="alert"
          size={mobile ? "mobile" : "desktop"}
          title="Can't load history"
          action={
            <Button size={size} onClick={() => void showHistory()}>
              Retry
            </Button>
          }
        />
      )}
      {hist === "on" && m.history && (
        <m.history.History
          key={name}
          frame={pd.frame}
          read={(before) => history(name, before)}
          text={HISTORY_TEXT}
          mobile={mobile}
        />
      )}
    </>
  );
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
        {items.length > 0 && (
          <Link
            href={`/board?project=${encodeURIComponent(p.key)}`}
            class={`px-btn px-btn--ghost px-btn--${size}`}
          >
            Open on the board
          </Link>
        )}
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
        onChange={(k) => (editing ? go({ kind: "switch", to: hrefOf(k) }) : pick(k))}
      />
      {why && <p class="px-proj__meta">{why}</p>}
      {mobile ? (
        <>
          {view && (
            <Tabs
              label="Project data"
              size="touch"
              tabs={TABS.map(([k, label]) => ({
                href: `${hrefOf(p.key)}?t=${k}`,
                label,
                count: k === "charter" || k === "history" ? undefined : view[k].length,
                active: k === tab,
              }))}
            />
          )}
          {state}
          {gesture}
          {/* F1: an open editor stays mounted on other tabs so its draft survives. */}
          {(tab === "charter" || editing) && <div hidden={tab !== "charter"}>{cards?.charter}</div>}
          {tab === "history" ? view && historyPart : tab !== "charter" && cards?.[tab]}
          {side}
        </>
      ) : (
        <div class="px-proj__cols">
          <div class="px-proj__col">
            {state}
            {gesture}
            {cards?.charter}
            {cards?.rulings}
          </div>
          <div class="px-proj__col">
            {cards?.context}
            {side}
          </div>
          {view && (
            <div class="px-proj__history">
              <Button
                size={size}
                aria-expanded={hist === "on"}
                onClick={() => (hist === "on" ? setHist("off") : void showHistory())}
              >
                History
              </Button>
              {historyPart}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/** The page of `/projects`, `/projects/:key` or `/project`, so the three routes share one lazy entry. */
export function ProjectRoute({ params }: { params: Params }) {
  const k = useRoute().route.key;
  return k === "projects" ? (
    <ProjectsList />
  ) : k === "project-legacy" ? (
    <LegacyProject />
  ) : (
    <ProjectPage params={params} />
  );
}
