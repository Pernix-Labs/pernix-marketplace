import "./filterbar.css";
import { useEffect, useRef, useState } from "preact/hooks";
import type { BoardEntry, Status, SystemStatus } from "../api";
import { statusLabel } from "../text/labels";
import { Button } from "../ui/Button";
import {
  chipValue,
  countText,
  DIM_LABEL,
  type Dim,
  emptyText,
  FilterMenu,
  MenuChip,
  type MenuDim,
  MineChip,
  type Row,
  rows,
  SearchBox,
  selected,
  summary,
  withDim,
} from "./FilterMenu";
import { FilterSheet, IconsButton, OrderButton } from "./FilterSheet";
import { active, EMPTY, type Filters } from "./filters";
import { STATUSES } from "./order";

export type FilterBarProps = {
  filters: Filters;
  onChange: (f: Filters) => void;
  entries: BoardEntry[];
  system: SystemStatus | null;
  total: number;
  shown: number;
  mobile: boolean;
  /** replaces the "<shown> of <total> items" count, e.g. while loading */
  count?: string;
  /** ticked columns; none ticked means every column */
  cols: Status[];
  onCols: (cols: Status[]) => void;
  /** shown items per column, for the Columns menu and the hidden count */
  counts: Map<Status, number>;
};

const DIMS: Dim[] = ["project", "repo", "type", "flag"];

const typing = (t: EventTarget | null) =>
  t instanceof HTMLElement && (t.isContentEditable || !!t.closest("input, textarea, select"));

export function FilterBar(p: FilterBarProps) {
  return p.mobile ? <FilterSheet {...p} /> : <DesktopBar {...p} />;
}

function DesktopBar({
  filters: f,
  onChange,
  entries,
  system,
  total,
  shown,
  count,
  cols,
  onCols,
  counts,
}: FilterBarProps) {
  const [open, setOpen] = useState<MenuDim | null>(null);
  const search = useRef<HTMLInputElement>(null);
  const opener = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "/" || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      e.preventDefault();
      search.current?.focus();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  const off = STATUSES.filter((s) => cols.length > 0 && !cols.includes(s));
  const hidden = off.length ? off.reduce((n, s) => n + (counts.get(s) ?? 0), 0) : undefined;
  const menu = (
    d: MenuDim,
    sel: string[],
    value: string,
    list: () => Row[],
    pick: (values: string[]) => void,
    empty: string,
    note?: string,
  ) => (
    <span key={d} class="px-fb-anchor">
      <MenuChip
        label={DIM_LABEL[d]}
        value={value}
        applied={sel.length > 0}
        open={open === d}
        onOpen={() => setOpen(open === d ? null : d)}
        onClear={() => pick([])}
        chipRef={open === d ? opener : undefined}
      />
      {open === d && (
        <FilterMenu
          dim={d}
          rows={list()}
          selected={sel}
          note={note}
          empty={empty}
          onChange={pick}
          onClose={() => setOpen(null)}
          opener={opener}
        />
      )}
    </span>
  );

  return (
    <div class="px-fb-bar">
      <SearchBox value={f.text} onInput={(text) => onChange({ ...f, text })} inputRef={search} />
      {DIMS.map((d) =>
        menu(
          d,
          selected(f, d),
          chipValue(f, d, system),
          () => rows(d, entries, f, system),
          (vs) => onChange(withDim(f, d, vs, entries, system)),
          emptyText(d, !!system),
          d === "repo" && f.projects.length > 0 ? "Repos of the chosen projects." : undefined,
        ),
      )}
      {menu(
        "column",
        cols,
        summary(cols.map(statusLabel)),
        () => STATUSES.map((s) => ({ key: s, label: statusLabel(s), count: counts.get(s) ?? 0 })),
        (vs) => onCols(vs as Status[]),
        "",
      )}
      <MineChip on={f.mine} onChange={(mine) => onChange({ ...f, mine })} />
      <OrderButton />
      <IconsButton />
      <span class="px-fb-count">{count ?? countText(shown, total, hidden)}</span>
      {active(f) > 0 && (
        <Button variant="ghost" size="sm" onClick={() => onChange(EMPTY)}>
          Clear filters
        </Button>
      )}
    </div>
  );
}
