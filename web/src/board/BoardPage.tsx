import "./board.css";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import type { Board, BoardEntry, Needs, PreconditionReport, Stage, Status } from "../api";
import { openMessage, prefetchForm } from "../form/lazy";
import { InDialog, ItemRoute } from "../item/lazy";
import { live, useLive } from "../live";
import type { InputKind } from "../move/dialogs";
import {
  announcement,
  beginMove,
  choose,
  current,
  type Gesture,
  say,
  unchecked as uncheckedText,
} from "../move/flow";
import { dialogFor, type MoveInput } from "../move/needs";
import * as optimistic from "../move/optimistic";
import { Link, navigate, replaceQuery, useRemembered, useRoute } from "../router";
import { useKeys } from "../shell/keys";
import { useStore } from "../store";
import { projectLabel, statusLabel } from "../text/labels";
import { useNow } from "../time";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { depTitles as depTitlesOf, ICONS_HINT_ID, MOVE_HINT_ID } from "./Card";
import { Column } from "./Column";
import { attach, loadMoveUi, type MoveUi, moveRequest, prefetch } from "./drag";
import { FilterBar } from "./FilterBar";
import { FLAGS } from "./FilterMenu";
import {
  active,
  applyFilters,
  EMPTY,
  type Filters,
  hits,
  projectNames,
  searchText,
  TYPES,
} from "./filters";
import { columns, newest, STATUSES } from "./order";
import { PausedBanner } from "./PausedBanner";
import { decode, encode, lastQuery, remember, splitDialog } from "./query";
import { StatusSwitcher } from "./StatusSwitcher";

const LOADING: [Status, number][] = [
  ["draft", 3],
  ["planned", 2],
  ["specifying", 1],
  ["in-progress", 2],
  ["code-review", 1],
];

export function noMatchText(k: number, hidden: number, total: number): string {
  const f = k === 1 ? "1 filter hides" : `${k} filters hide`;
  return hidden === total ? `${f} all ${total} items.` : `${f} ${hidden} of ${total} items.`;
}

export function unknownText(
  f: Filters,
  system: ReturnType<typeof useLive>["system"],
  es: BoardEntry[],
): string | null {
  const known = (vs: string[], ok: string[]) => vs.find((v) => !ok.includes(v));
  const repos = [...(system?.repos.map((r) => r.repo) ?? []), ...es.map((e) => e.repo)];
  const bad: [string, string | undefined][] = [
    ["project", f.projects.find((k) => projectNames([k], system).length === 0)],
    ["repo", known(f.repos, repos)],
    ["type", known(f.types, TYPES)],
    ["flag", known(f.flags, FLAGS)],
  ];
  const hit = bad.find(([, v]) => v !== undefined);
  return hit ? `unknown ${hit[0]} ${hit[1]}` : null;
}

export function initialStatus(es: BoardEntry[]): Status {
  let best: BoardEntry | undefined;
  for (const e of es) if (!best || e.statusSince > best.statusSince) best = e;
  return best?.status ?? "draft";
}

type Drop =
  | { g: Gesture; kind: InputKind; to: Status; needs: Needs; hold?: Stage }
  | { g: Gesture; kind: "failed"; to: Status; report: PreconditionReport };

const unchecked = (g: Gesture, text = uncheckedText(g.id)) => {
  say(text);
  g.close();
};

export function BoardPage() {
  const { board, conn, system, writable } = useLive();
  useStore(optimistic.overlay);
  const said = useStore(announcement);
  const mobile = useMobile();
  const root = useRef<HTMLDivElement>(null);
  const [menu, setMenu] = useState<{ g: Gesture; anchor: HTMLElement } | null>(null);
  const [dialog, setDialog] = useState<Drop | null>(null);
  const [ui, setUi] = useState<MoveUi | null>(null);
  const withUi = async (g: Gesture, failText?: string) => {
    try {
      const m = await loadMoveUi();
      setUi(m);
      return m;
    } catch {
      unchecked(g, failText);
      return null;
    }
  };
  const menuRef = useRef<typeof menu>(null);
  const { url } = useRoute();
  const at = url.indexOf("?");
  const stored = at < 0 ? lastQuery() : null;
  const search = at >= 0 ? url.slice(at + 1) : (stored ?? "");
  // The item dialog lives in the address but never in the stored board query (R4.7).
  const { board: boardQuery, item, tab, dialog: dialogQuery } = splitDialog(search);
  const join = (...qs: string[]) => qs.filter(Boolean).join("&");
  const { f: filters, status, cols } = decode(boardQuery);
  // Stored first, so clearing every filter leaves a bare /board that stays clear.
  const set = (q: string) => {
    remember(q);
    replaceQuery(join(q, dialogQuery));
  };
  const change = (f: Filters, s = status, c = cols) => set(encode(f, s, c));
  useLayoutEffect(() => {
    if (stored) replaceQuery(stored);
  }, [stored]);
  // At commit: a deferred store would land after a later clear and undo it via the restore above.
  useLayoutEffect(() => remember(boardQuery), [boardQuery]);
  // Only a bare /board with nothing stored at mount takes the legacy filters (R3.2, D6).
  const blank = useRef(at < 0 && stored === null).current;
  useEffect(() => {
    if (!system || !blank || search !== "") return;
    const rows = system.projects ?? [];
    void import("./legacy").then(({ migrate, forgetLegacy }) => {
      const m = migrate(rows);
      // Lazy: the user may have left /board, so only store it there, as the next board's query.
      if (m && location.pathname === "/board") set(m);
      else if (m) remember(m);
      forgetLegacy();
    });
  }, [system]);
  const q = new URLSearchParams(boardQuery);
  const bad = (status === null && q.has("status")) || q.getAll("column").length > cols.length;
  useEffect(() => {
    if (bad) change(filters);
  }, [bad]);
  useEffect(() => searchText(filters.text), [filters.text, board]);
  // An invalid item drops the dialog params, an invalid tab only itself (R4.6).
  const raw = new URLSearchParams(dialogQuery);
  const junk = (!item && dialogQuery !== "") || (raw.has("tab") && !tab);
  useEffect(() => {
    if (!junk) return;
    raw.delete("tab");
    replaceQuery(item ? join(boardQuery, raw.toString()) : boardQuery);
  }, [junk]);

  // Focus goes back to the card the dialog was opened from, else to the board heading (R5.3).
  const last = useRef<string | null>(null);
  const from = useRef<string | null>(null);
  // In render: the dialog's useModal moves focus in a child layout effect, before ours.
  if (item && item !== last.current && typeof document !== "undefined")
    from.current = document.activeElement?.closest(".px-card") ? item : null;
  useLayoutEffect(() => {
    const was = last.current;
    last.current = item;
    if (item || !was) return;
    const card =
      from.current === was
        ? root.current?.querySelector<HTMLElement>(`[data-id="${was}"] .px-card__link`)
        : null;
    (card ?? root.current?.querySelector("h1"))?.focus();
  }, [item]);
  const boardHref = `/board${boardQuery ? `?${boardQuery}` : ""}`;
  const closeItem = () =>
    history.state?.px ? history.back() : navigate(boardHref, { replace: true, inPlace: true });

  usePerfMarks(board);

  const run = async (g: Gesture, to: Status, input?: MoveInput) => {
    setDialog(null);
    const r = await choose(g, to, input);
    if (!r) g.close();
    else if (await withUi(g, `Couldn't move ${g.id}. Nothing changed.`))
      setDialog({ g, kind: "failed", to, report: r.failed });
  };
  const closeDialog = () => {
    dialog?.g.close();
    setDialog(null);
  };
  const dg = dialog?.g;
  useEffect(() => {
    const g = dg;
    if (!g) return;
    // Dialogs open only after loadMoveUi, so this chunk is already loaded (DS13: keeps needItem off the entry).
    import("../move/MoveTo")
      .then((m) => m.needItem(g))
      .then(() =>
        setDialog((d) => {
          if (d?.g !== g) return d;
          if (!g.failed) return { ...d };
          g.close();
          return null;
        }),
      );
  }, [dg]);

  useEffect(() => {
    const el = root.current;
    if (!el) return;
    const off = attach(el, mobile, async (g, to) => {
      if (to === null || to === g.from) return g.close();
      await current(g);
      const t = g.targets?.find((x) => x.to === to);
      if (g.failed || t?.kind !== "allowed" || !live.writable()) return g.close();
      const kind = dialogFor(to, t.needs, t.hold);
      if (kind === "none") void run(g, to);
      else if ((await withUi(g)) && live.writable())
        setDialog({ g, kind, to, needs: t.needs, hold: t.hold });
      else g.close();
    });
    const offReq = moveRequest.sub(() => {
      const r = moveRequest.get();
      if (!r) return;
      moveRequest.set(null);
      menuRef.current?.g.close();
      const g = beginMove(r.id, r.from);
      const m = { g, anchor: r.anchor };
      menuRef.current = m;
      void withUi(g).then((ok) => {
        if (ok && menuRef.current === m) setMenu(m);
      });
    });
    return () => {
      off();
      offReq();
    };
  }, [mobile]);
  useEffect(() => {
    // `main` reaches down to the tab bar, so a short column can be swiped below its last card.
    const el = root.current?.parentElement;
    if (!mobile || !el) return;
    const stop = new AbortController();
    import("./swipe").then(
      (m) => m.attachSwipe(el, stop.signal),
      () => {},
    );
    return () => stop.abort();
  }, [mobile]);
  useEffect(() => () => menuRef.current?.g.close(), []);
  const tips = useRef<{ refresh(): void; stop(): void } | null>(null);
  useEffect(() => {
    const el = root.current;
    if (!el) return;
    let gone = false;
    void import("./tips").then(
      ({ attachTips }) => {
        if (!gone) tips.current = attachTips(el);
      },
      () => {},
    );
    return () => {
      gone = true;
      tips.current?.stop();
      tips.current = null;
    };
  }, []);
  useEffect(() => {
    if (writable) return;
    menuRef.current?.g.close();
    menuRef.current = null;
    setMenu(null);
    dialog?.g.close();
    setDialog(null);
  }, [writable]);

  return (
    <div ref={root} class={conn === "ready" ? "px-board" : "px-board px-board--dim"}>
      <h1 class="px-sr-only" tabindex={-1}>
        Board
      </h1>
      <span id={MOVE_HINT_ID} hidden>
        Press M to move, Left or Right arrow for the icons
      </span>
      <span id={ICONS_HINT_ID} hidden>
        Press Left or Right arrow for the icons
      </span>
      <div class="px-sr-only" role="status" aria-live="polite">
        {said}
      </div>
      {ui && menu && (
        <ui.MoveTo
          gesture={menu.g}
          anchor={menu.anchor}
          mobile={mobile}
          onDone={() => {
            menu.g.close();
            menuRef.current = null;
            setMenu(null);
          }}
        />
      )}
      {ui && dialog?.kind === "failed" && (
        <ui.FailedDialog
          id={dialog.g.id}
          to={dialog.to}
          report={dialog.report}
          item={dialog.g.item}
          onClose={closeDialog}
        />
      )}
      {ui && dialog && dialog.kind !== "failed" && (
        <ui.InputDialog
          kind={dialog.kind}
          id={dialog.g.id}
          from={dialog.g.from}
          to={dialog.to}
          hold={dialog.hold}
          needs={dialog.needs}
          item={dialog.g.item}
          onConfirm={(input) => void run(dialog.g, dialog.to, input)}
          onClose={closeDialog}
        />
      )}
      {item && (
        <ItemDialog
          item={item}
          tab={tab}
          title={board?.entries.find((e) => e.id === item)?.title ?? ""}
          onClose={closeItem}
        />
      )}
      <Loaded
        board={board}
        filters={filters}
        onChange={change}
        status={status}
        ticked={cols}
        mobile={mobile}
        system={system}
        tips={tips}
      />
    </div>
  );
}

function ItemDialog({
  item,
  tab,
  title,
  onClose,
}: {
  item: string;
  tab: string | null;
  title: string;
  onClose: () => void;
}) {
  const body = useRef<HTMLDivElement>(null);
  // After useModal focused the first control: the item heading, not the id copy button (R7.4).
  useLayoutEffect(() => {
    body.current?.querySelector<HTMLElement>('h1[tabindex="-1"]')?.focus();
  }, [item]);
  return (
    <InDialog.Provider value={true}>
      <Overlay
        size="xl"
        animate
        closeOnOutside
        title={`${item} ${title}`.trim()}
        heading={
          <Copyable text={item} area>
            <a
              class="px-ihead__id"
              href={`/items/${item}`}
              target="_blank"
              rel="noopener"
              aria-label={`${item}, open item page in a new tab`}
            >
              {item}
            </a>
          </Copyable>
        }
        onClose={onClose}
      >
        <div class="px-item-dlg" ref={body}>
          <ItemRoute key={item} params={tab ? { id: item, tab } : { id: item }} />
        </div>
      </Overlay>
    </InDialog.Provider>
  );
}

function Loaded({
  board,
  filters,
  onChange,
  status: picked,
  ticked,
  mobile,
  system,
  tips,
}: {
  board: Board | null;
  filters: Filters;
  onChange: (f: Filters, s?: Status | null, c?: Status[]) => void;
  status: Status | null;
  ticked: Status[];
  mobile: boolean;
  system: ReturnType<typeof useLive>["system"];
  tips: { readonly current: { refresh(): void } | null };
}) {
  const now = useNow();
  const { writable } = useLive();
  const key = useKeys();
  // Every render: cards also leave or appear without new board data (search hits, "more").
  useEffect(() => {
    tips.current?.refresh();
  });
  const scroller = useRef<HTMLDivElement>(null);
  const entries = board?.entries ?? [];
  const total = entries.length;
  const h = useStore(hits);
  const names = projectNames(filters.projects, system);
  const shown = optimistic.apply(applyFilters(entries, filters, h, names));

  const newestFirst = useStore(newest);
  const fkey = JSON.stringify(filters) + newestFirst; // an order switch re-sorts like a filter change
  const slots = useRef<{ fkey: string; cols?: Map<Status, string[]>; shown?: BoardEntry[] }>({
    fkey,
  });
  if (slots.current.fkey !== fkey) slots.current = { fkey };
  const cols = columns(shown, slots.current.cols, slots.current.shown, newestFirst);
  slots.current.cols = cols;
  slots.current.shown = shown;

  const byId = useMemo(() => {
    const titles = new Map((board?.entries ?? []).map((e) => [e.id, e.title]));
    const m = new Map<
      string,
      { entry: BoardEntry; sig: string; depTitles: Record<string, string> }
    >();
    for (const e of shown) {
      const depTitles = depTitlesOf(e, titles);
      m.set(e.id, { entry: e, sig: JSON.stringify([e, depTitles]), depTitles });
    }
    return m;
  }, [board, optimistic.overlay.get(), fkey, h, names.join("\n")]);
  const counts = new Map(STATUSES.map((s) => [s, cols.get(s)?.length ?? 0]));

  const firstPick = useRef<Status | null>(null);
  if (firstPick.current === null && shown.length > 0) firstPick.current = initialStatus(shown);
  const status = picked ?? firstPick.current ?? "draft";
  const setPick = (s: Status) => onChange(filters, s);

  const saved = useRemembered("board", (): { left: number; expanded: Status[] } => ({
    left: scroller.current?.scrollLeft ?? 0,
    expanded: [...expanded],
  }));
  const [expanded, setExpanded] = useState(() => new Set<Status>(saved?.expanded));
  // Updater form: clicks before the next render must not overwrite each other.
  const more = (s: Status) => setExpanded((e) => new Set(e).add(s));
  const left = useRef(saved?.left ?? 0);
  useLayoutEffect(() => {
    if (!left.current || !scroller.current) return;
    scroller.current.scrollLeft = left.current;
    left.current = 0;
  });

  const k = active(filters);
  // One bar while loading and loaded: the search box keeps focus and caret when the board arrives.
  const bar = (
    <>
      <FilterBar
        filters={filters}
        onChange={onChange}
        entries={entries}
        system={board && system}
        total={total}
        shown={shown.length}
        mobile={mobile}
        count={board ? undefined : "Loading items"}
        cols={ticked}
        onCols={(c) => onChange(filters, picked, c)}
        counts={counts}
      />
      <PausedBanner board={board} now={now} mobile={mobile} />
    </>
  );

  if (!board || (filters.projects.length > 0 && !system))
    return (
      <>
        {bar}
        <Loading mobile={mobile} />
      </>
    );

  if (total === 0)
    return (
      <>
        {bar}
        {mobile && (
          <div class="px-board__list">
            <StatusSwitcher status="draft" counts={counts} onChange={setPick} />
          </div>
        )}
        <div class="px-board__center">
          <EmptyState
            icon="board"
            title="No items yet"
            size={mobile ? "mobile" : "page"}
            action={
              <>
                <Link
                  href="/settings#start-a-foreman"
                  class={`px-btn px-btn--secondary px-btn--${mobile ? "touch" : "md"}`}
                >
                  Start a foreman
                </Link>
                <Button
                  variant="primary"
                  size={mobile ? "touch" : "md"}
                  disabled={!writable}
                  {...key("new-item")}
                  onClick={() => openMessage("new-item")}
                  onPointerEnter={prefetchForm}
                  onFocus={prefetchForm}
                >
                  New item
                </Button>
              </>
            }
          >
            The foreman adds items as it plans. You can add one too, or run pernix item create.
          </EmptyState>
        </div>
      </>
    );

  if (shown.length === 0 && k > 0 && !h.pending) {
    const unknown = unknownText(filters, system, entries);
    const empty =
      !unknown && filters.projects.length === 1 && !entries.some((e) => names.includes(e.project));
    return (
      <>
        {bar}
        <div class="px-board__center">
          <EmptyState
            icon="filter"
            title={
              empty ? `No items in ${projectLabel(filters.projects[0], system)}` : "No items match"
            }
            size={mobile ? "mobile" : "page"}
            action={
              <Button
                variant="secondary"
                size={mobile ? "touch" : "md"}
                onClick={() => onChange(empty ? { ...filters, projects: [] } : EMPTY)}
              >
                {empty ? "Clear filter" : "Clear filters"}
              </Button>
            }
          >
            {unknown && `No items match: ${unknown}. `}
            {noMatchText(k, total - shown.length, total)}
          </EmptyState>
        </div>
      </>
    );
  }

  if (mobile)
    return (
      <>
        {bar}
        <div class="px-board__list">
          <StatusSwitcher status={status} counts={counts} onChange={setPick} />
          <Column
            key={status + fkey}
            status={status}
            ids={cols.get(status) ?? []}
            byId={byId}
            now={now}
            filtered={k > 0}
            perColumn={board.cardsPerColumn}
            mobile
            all={expanded.has(status)}
            onMore={() => more(status)}
          />
        </div>
      </>
    );

  return (
    <>
      {bar}
      <div class="px-board__cols" ref={scroller}>
        {STATUSES.filter((s) => !ticked.length || ticked.includes(s)).map((s) => (
          <Column
            key={s + fkey}
            status={s}
            ids={cols.get(s) ?? []}
            byId={byId}
            now={now}
            filtered={k > 0}
            perColumn={board.cardsPerColumn}
            all={expanded.has(s)}
            onMore={() => more(s)}
          />
        ))}
      </div>
    </>
  );
}

function Loading({ mobile }: { mobile: boolean }) {
  const skel = (n: number) =>
    Array.from({ length: n }, (_, i) => (
      <div key={i} class="px-card px-skelcard" aria-hidden="true">
        <span class="px-card__top">
          <span class="px-skel px-skelcard__top" />
        </span>
        <span class="px-skelcard__title">
          <span class="px-skel" />
        </span>
        <span class="px-card__foot">
          <span class="px-skel px-skelcard__foot" />
        </span>
      </div>
    ));
  return (
    <>
      {mobile && (
        <span class="px-sr-only" role="status">
          Loading items
        </span>
      )}
      {mobile ? (
        <div class="px-board__list">
          <StatusSwitcher status="in-progress" counts={null} onChange={() => {}} />
          {skel(4)}
        </div>
      ) : (
        <div class="px-board__cols">
          {LOADING.map(([s, n]) => (
            <section key={s} class="px-col">
              <h2 class="px-col__head">
                <span class={`px-dot px-dot--${s}`} aria-hidden="true" />
                <span class="px-col__name">{statusLabel(s)}</span>
              </h2>
              {skel(n)}
            </section>
          ))}
        </div>
      )}
    </>
  );
}

function usePerfMarks(board: Board | null) {
  const data = useRef(false);
  const painted = useRef(false);
  const prev = useRef<Board | null>(null);
  const changedAt = useRef<number | null>(null);
  const cancelPrefetch = useRef<(() => void) | null>(() => {});
  useEffect(
    () => () => {
      cancelPrefetch.current?.();
      cancelPrefetch.current = null;
    },
    [],
  );
  if (board !== prev.current) {
    if (board && board.entries.length > 0 && !data.current) {
      data.current = true;
      performance.mark("pernix:board-data");
    } else if (prev.current && board) changedAt.current = performance.now();
    prev.current = board;
  }
  useLayoutEffect(() => {
    if (data.current && !painted.current) {
      painted.current = true;
      requestAnimationFrame(() =>
        setTimeout(() => {
          performance.mark("pernix:board-paint");
          if (!cancelPrefetch.current) return;
          if (typeof requestIdleCallback === "function") {
            const id = requestIdleCallback(prefetch, { timeout: 2000 });
            cancelPrefetch.current = () => cancelIdleCallback(id);
          } else {
            const id = setTimeout(prefetch, 2000);
            cancelPrefetch.current = () => clearTimeout(id);
          }
        }, 0),
      );
    }
    if (changedAt.current !== null) {
      performance.measure("pernix:board-update", { start: changedAt.current });
      changedAt.current = null;
    }
  });
}
