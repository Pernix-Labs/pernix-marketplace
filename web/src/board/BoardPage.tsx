import "./board.css";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import type { Board, BoardEntry, Needs, PreconditionReport, Stage, Status } from "../api";
import { prefetchForm } from "../form/lazy";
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
import { Link } from "../router";
import { useStore } from "../store";
import { statusLabel } from "../text/labels";
import { useNow } from "../time";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";
import { MOVE_HINT_ID } from "./Card";
import { Column } from "./Column";
import { attach, loadMoveUi, type MoveUi, moveRequest, prefetch } from "./drag";
import { FilterBar } from "./FilterBar";
import {
  active,
  applyFilters,
  EMPTY,
  type Filters,
  hits,
  load,
  prune,
  save,
  searchText,
} from "./filters";
import { columns, STATUSES } from "./order";
import { Rail } from "./Rail";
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
  const [filters, setFilters] = useState<Filters>(load);
  const change = (f: Filters) => {
    setFilters(f);
    save(f);
  };

  useEffect(() => {
    if (!board) return;
    const p = prune(filters, board.entries);
    if (JSON.stringify(p) !== JSON.stringify(filters)) change(p);
  }, [board]);
  useEffect(() => searchText(filters.text), [filters.text, board]);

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
  useEffect(() => () => menuRef.current?.g.close(), []);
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
        Press M to move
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
      {board ? (
        <Loaded board={board} filters={filters} onChange={change} mobile={mobile} system={system} />
      ) : (
        <Loading mobile={mobile} filters={filters} onChange={change} />
      )}
    </div>
  );
}

function Loaded({
  board,
  filters,
  onChange,
  mobile,
  system,
}: {
  board: Board;
  filters: Filters;
  onChange: (f: Filters) => void;
  mobile: boolean;
  system: ReturnType<typeof useLive>["system"];
}) {
  const now = useNow();
  const scroller = useRef<HTMLDivElement>(null);
  const total = board.entries.length;
  const h = useStore(hits);
  const shown = optimistic.apply(applyFilters(board.entries, filters, h));

  const fkey = JSON.stringify(filters);
  const slots = useRef<{ fkey: string; cols?: Map<Status, string[]> }>({ fkey });
  if (slots.current.fkey !== fkey) slots.current = { fkey };
  const cols = columns(shown, slots.current.cols);
  slots.current.cols = cols;

  const byId = useMemo(() => {
    const m = new Map<string, { entry: BoardEntry; sig: string }>();
    for (const e of shown) m.set(e.id, { entry: e, sig: JSON.stringify(e) });
    return m;
  }, [board, optimistic.overlay.get(), fkey, h]);
  const counts = new Map(STATUSES.map((s) => [s, cols.get(s)?.length ?? 0]));

  const firstPick = useRef<Status | null>(null);
  if (firstPick.current === null && shown.length > 0) firstPick.current = initialStatus(shown);
  const [pick, setPick] = useState<Status | null>(null);
  const status = pick ?? firstPick.current ?? "draft";

  const k = active(filters);
  const bar = (
    <FilterBar
      filters={filters}
      onChange={onChange}
      entries={board.entries}
      system={system}
      total={total}
      shown={shown.length}
      mobile={mobile}
    />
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
              <Link
                href="/items/new"
                class={`px-btn px-btn--primary px-btn--${mobile ? "touch" : "md"}`}
                onPointerEnter={prefetchForm}
                onFocus={prefetchForm}
              >
                New item
              </Link>
            }
          >
            The foreman adds items as it plans. You can add one too, or run pernix item create.
          </EmptyState>
        </div>
      </>
    );

  if (shown.length === 0 && k > 0 && !h.pending)
    return (
      <>
        {bar}
        <div class="px-board__center">
          <EmptyState
            icon="filter"
            title="No items match"
            size={mobile ? "mobile" : "page"}
            action={
              <Button
                variant="secondary"
                size={mobile ? "touch" : "md"}
                onClick={() => onChange(EMPTY)}
              >
                Clear filters
              </Button>
            }
          >
            {noMatchText(k, total - shown.length, total)}
          </EmptyState>
        </div>
      </>
    );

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
            mobile
          />
        </div>
      </>
    );

  return (
    <>
      {bar}
      <Rail counts={counts} scroller={scroller} columnsKey={fkey} />
      <div class="px-board__cols" ref={scroller}>
        {STATUSES.map((s) => (
          <Column
            key={s + fkey}
            status={s}
            ids={cols.get(s) ?? []}
            byId={byId}
            now={now}
            filtered={k > 0}
          />
        ))}
      </div>
    </>
  );
}

function Loading({
  mobile,
  filters,
  onChange,
}: {
  mobile: boolean;
  filters: Filters;
  onChange: (f: Filters) => void;
}) {
  const skel = (n: number) =>
    Array.from({ length: n }, (_, i) => (
      <div key={i} class="px-skelcard" aria-hidden="true">
        <span class="px-skel" />
        <span class="px-skel" />
        <span class="px-skel" />
        <span class="px-skelcard__row">
          <span class="px-skel" />
          <span class="px-skel" />
        </span>
      </div>
    ));
  return (
    <div class="px-board__loading">
      <FilterBar
        filters={filters}
        onChange={onChange}
        entries={[]}
        system={null}
        total={0}
        shown={0}
        mobile={mobile}
        count="Loading items"
      />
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
    </div>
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
