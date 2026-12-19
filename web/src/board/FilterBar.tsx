import "./filterbar.css";
import { useEffect, useRef, useState } from "preact/hooks";
import type { BoardEntry, SystemStatus } from "../api";
import { Button } from "../ui/Button";
import {
  chipValue,
  countText,
  DIM_LABEL,
  type Dim,
  emptyText,
  FilterMenu,
  MenuChip,
  MineChip,
  rows,
  SearchBox,
  selected,
  withDim,
} from "./FilterMenu";
import { FilterSheet, IconsButton } from "./FilterSheet";
import { active, EMPTY, type Filters } from "./filters";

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
}: FilterBarProps) {
  const [open, setOpen] = useState<Dim | null>(null);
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

  return (
    <div class="px-fb-bar">
      <SearchBox value={f.text} onInput={(text) => onChange({ ...f, text })} inputRef={search} />
      {DIMS.map((d) => (
        <span key={d} class="px-fb-anchor">
          <MenuChip
            label={DIM_LABEL[d]}
            value={chipValue(f, d, system)}
            applied={selected(f, d).length > 0}
            open={open === d}
            onOpen={() => setOpen(open === d ? null : d)}
            onClear={() => onChange(withDim(f, d, [], entries, system))}
            chipRef={open === d ? opener : undefined}
          />
          {open === d && (
            <FilterMenu
              dim={d}
              rows={rows(d, entries, f, system)}
              selected={selected(f, d)}
              note={
                d === "repo" && f.projects.length > 0 ? "Repos of the chosen projects." : undefined
              }
              empty={emptyText(d, !!system)}
              onChange={(vs) => onChange(withDim(f, d, vs, entries, system))}
              onClose={() => setOpen(null)}
              opener={opener}
            />
          )}
        </span>
      ))}
      <MineChip on={f.mine} onChange={(mine) => onChange({ ...f, mine })} />
      <IconsButton />
      <span class="px-fb-count">{count ?? countText(shown, total)}</span>
      {active(f) > 0 && (
        <Button variant="ghost" size="sm" onClick={() => onChange(EMPTY)}>
          Clear filters
        </Button>
      )}
    </div>
  );
}
