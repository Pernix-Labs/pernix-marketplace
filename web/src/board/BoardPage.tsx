import "./board.css";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import type { Board, BoardEntry, Status } from "../api";
import { useLive } from "../live";
import * as optimistic from "../move/optimistic";
import { Link } from "../router";
import { useStore } from "../store";
import { statusLabel } from "../text/labels";
import { useNow } from "../time";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";
import { Column } from "./Column";
import { FilterBar } from "./FilterBar";
import { active, applyFilters, EMPTY, type Filters, load, prune, save } from "./filters";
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

export function BoardPage() {
  const { board, conn, system } = useLive();
  useStore(optimistic.overlay);
  const mobile = useMobile();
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

  usePerfMarks(board);

  return (
    <div class={conn === "ready" ? "px-board" : "px-board px-board--dim"}>
      <h1 class="px-sr-only" tabindex={-1}>
        Board
      </h1>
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
  const shown = optimistic.apply(applyFilters(board.entries, filters));

  const fkey = JSON.stringify(filters);
  const slots = useRef<{ fkey: string; cols?: Map<Status, string[]> }>({ fkey });
  if (slots.current.fkey !== fkey) slots.current = { fkey };
  const cols = columns(shown, slots.current.cols);
  slots.current.cols = cols;

  const byId = useMemo(() => {
    const m = new Map<string, { entry: BoardEntry; sig: string }>();
    for (const e of shown) m.set(e.id, { entry: e, sig: JSON.stringify(e) });
    return m;
  }, [board, optimistic.overlay.get(), fkey]);
  const counts = new Map(STATUSES.map((s) => [s, cols.get(s)?.length ?? 0]));

  const firstPick = useRef<Status | null>(null);
  firstPick.current ??= initialStatus(shown);
  const [pick, setPick] = useState<Status | null>(null);
  const status = pick ?? firstPick.current;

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

  if (shown.length === 0 && k > 0)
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
      requestAnimationFrame(() => setTimeout(() => performance.mark("pernix:board-paint"), 0));
    }
    if (changedAt.current !== null) {
      performance.measure("pernix:board-update", { start: changedAt.current });
      changedAt.current = null;
    }
  });
}
