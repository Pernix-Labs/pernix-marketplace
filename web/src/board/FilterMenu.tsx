import type { Ref, RefObject } from "preact";
import { useState } from "preact/hooks";
import type { BoardEntry, FlagKind, ItemType, SystemStatus } from "../api";
import { flagLabel, projectLabel, repoLabel, typeLabel } from "../text/labels";
import { Button } from "../ui/Button";
import { Checkbox } from "../ui/Checkbox";
import { Icon } from "../ui/Icon";
import { Popover } from "../ui/Popover";
import { type Filters, loudFlags, projectNames, reposOf, TYPES } from "./filters";

export type Dim = "project" | "repo" | "type" | "flag";
export type MenuDim = Dim | "column";
export type Row = { key: string; label: string; count: number };

export const DIM_LABEL: Record<MenuDim, string> = {
  project: "Project",
  repo: "Repo",
  type: "Type",
  flag: "Flag",
  column: "Columns",
};
export const FLAGS = Object.keys({
  blocked: 0,
  "waiting-human": 1,
  "waiting-foreman": 2,
  attention: 3,
  paused: 4,
  tampered: 5,
} satisfies Record<FlagKind, number>) as FlagKind[];

const field = {
  project: "projects",
  repo: "repos",
  type: "types",
  flag: "flags",
  column: "columns",
} as const;

export const selected = (f: Filters, d: Dim): string[] => f[field[d]];

export function labelOf(d: Dim, key: string, system: SystemStatus | null): string {
  if (d === "project") return projectLabel(key, system);
  if (d === "repo") return repoLabel(key, system);
  if (d === "type") return typeLabel(key as ItemType);
  return flagLabel(key as FlagKind);
}

export function rows(d: Dim, es: BoardEntry[], f: Filters, system: SystemStatus | null): Row[] {
  const row = (key: string, count: number) => ({ key, label: labelOf(d, key, system), count });
  const byCount = (a: Row, b: Row) => b.count - a.count || a.label.localeCompare(b.label);
  if (d === "project")
    return (system?.projects ?? [])
      .map((p) => row(p.key, es.filter((e) => e.project === p.name).length))
      .filter((r) => r.count > 0 || f.projects.includes(r.key))
      .sort(byCount);
  if (d === "repo") {
    const names = projectNames(f.projects, system);
    const inScope = es.filter((e) => f.projects.length === 0 || names.includes(e.project));
    return reposOf(es, names)
      .map((r) => row(r, inScope.filter((e) => e.repo === r).length))
      .sort(byCount);
  }
  if (d === "type") return TYPES.map((t) => row(t, es.filter((e) => e.type === t).length));
  return FLAGS.map((k) => row(k, es.filter((e) => loudFlags(e).some((x) => x.kind === k)).length));
}

/** A new selection for one dimension; a project change drops repos of unchosen projects. */
export function withDim(
  f: Filters,
  d: Dim,
  values: string[],
  es: BoardEntry[],
  system: SystemStatus | null,
): Filters {
  const next = { ...f, [field[d]]: values };
  if (d !== "project") return next;
  const repos = reposOf(es, projectNames(values, system));
  return { ...next, repos: next.repos.filter((r) => repos.includes(r)) };
}

export const toggle = (vs: string[], v: string, on: boolean) =>
  on ? [...vs.filter((x) => x !== v), v] : vs.filter((x) => x !== v);

export function summary(labels: string[]): string {
  if (labels.length === 0) return "All";
  return labels.length === 1 ? labels[0] : `${labels[0]} +${labels.length - 1}`;
}

export const chipValue = (f: Filters, d: Dim, system: SystemStatus | null) =>
  summary(selected(f, d).map((k) => labelOf(d, k, system)));

export const emptyText = (d: Dim, loaded: boolean) =>
  loaded ? `No ${field[d]} with items` : "Not loaded yet";

/** `hidden`: how many of `shown` are in hidden columns; left out while every column is shown. */
export function countText(shown: number, total: number, hidden?: number): string {
  if (hidden !== undefined)
    return `${shown - hidden} of ${total} items · ${hidden} in hidden columns`;
  return shown === total ? `${total} items` : `${shown} of ${total} items`;
}

export function listText(xs: string[]): string {
  return xs.length < 2 ? (xs[0] ?? "") : `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}`;
}

export function SearchBox({
  value,
  onInput,
  touch,
  inputRef,
}: {
  value: string;
  onInput: (text: string) => void;
  touch?: boolean;
  inputRef?: Ref<HTMLInputElement>;
}) {
  return (
    <div class={`px-fb-search${touch ? " px-fb-search--touch" : ""}`}>
      <Icon name="search" />
      <input
        ref={inputRef}
        class="px-field__input"
        placeholder="Search items"
        aria-label="Search items"
        maxLength={200}
        value={value}
        onInput={(e) => onInput(e.currentTarget.value)}
      />
      {!touch && value === "" && <kbd class="px-fb-kbd">/</kbd>}
      {value !== "" && (
        <button
          type="button"
          class="px-fb-search__clear"
          aria-label="Clear search"
          onClick={() => onInput("")}
        >
          <Icon name="close" />
        </button>
      )}
    </div>
  );
}

export function MenuChip({
  label,
  value,
  applied,
  open,
  onOpen,
  onClear,
  chipRef,
}: {
  label: string;
  value: string;
  applied: boolean;
  open?: boolean;
  onOpen: () => void;
  onClear: () => void;
  chipRef?: Ref<HTMLButtonElement>;
}) {
  const on = applied && !open;
  return (
    <span class={`px-fb-chip${on ? " px-fb-chip--applied" : ""}${open ? " px-fb-chip--open" : ""}`}>
      <button
        ref={chipRef}
        type="button"
        class="px-fb-chip__main"
        aria-haspopup="dialog"
        aria-expanded={!!open}
        onClick={onOpen}
      >
        <span class="px-fb-chip__label">{label}</span>{" "}
        <span class="px-fb-chip__value">{value}</span>
        {!on && <Icon name="chevron-down" />}
      </button>
      {on && (
        <button
          type="button"
          class="px-fb-chip__clear"
          aria-label={`Clear ${label}`}
          onClick={onClear}
        >
          <Icon name="close" />
        </button>
      )}
    </span>
  );
}

export function MineChip({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  return (
    <button
      type="button"
      class={`px-fb-chip px-fb-chip--toggle${on ? " px-fb-chip--applied" : ""}`}
      aria-pressed={on}
      onClick={() => onChange(!on)}
    >
      {on && <Icon name="check" />}
      Mine
    </button>
  );
}

export function CheckRows({
  rows: list,
  selected: sel,
  onChange,
  touch,
  empty,
}: {
  empty: string;
  rows: Row[];
  selected: string[];
  onChange: (values: string[]) => void;
  touch?: boolean;
}) {
  return (
    <div class={`px-fb-rows${touch ? " px-fb-rows--touch" : ""}`}>
      {list.length === 0 && <p class="px-fb-note">{empty}</p>}
      {list.map((r) => {
        const checked = sel.includes(r.key);
        return (
          <div key={r.key} class={`px-fb-row${checked ? " px-fb-row--on" : ""}`}>
            <Checkbox
              label={r.label}
              checked={checked}
              disabled={r.count === 0 && !checked}
              onChange={(on) => onChange(toggle(sel, r.key, on))}
            />
            <span class="px-fb-row__count">{r.count}</span>
          </div>
        );
      })}
    </div>
  );
}

export function FilterMenu({
  dim,
  rows: list,
  selected: sel,
  note,
  empty,
  onChange,
  onClose,
  opener,
}: {
  empty: string;
  dim: MenuDim;
  rows: Row[];
  selected: string[];
  note?: string;
  onChange: (values: string[]) => void;
  onClose: () => void;
  opener: RefObject<HTMLElement | null>;
}) {
  const [q, setQ] = useState("");
  const searchable = dim === "project" || dim === "repo";
  const shown = list.filter((r) => r.label.toLowerCase().includes(q.trim().toLowerCase()));
  const placeholder = dim === "project" ? "Filter projects" : "Filter repos";
  return (
    <Popover label={DIM_LABEL[dim]} onClose={onClose} opener={opener}>
      {searchable && (
        <div class="px-fb-search px-fb-search--menu">
          <Icon name="search" />
          <input
            class="px-field__input"
            placeholder={placeholder}
            aria-label={placeholder}
            value={q}
            onInput={(e) => setQ(e.currentTarget.value)}
          />
        </div>
      )}
      {note && <p class="px-fb-note">{note}</p>}
      <CheckRows
        rows={shown}
        selected={sel}
        onChange={onChange}
        empty={list.length ? `No ${field[dim]} match` : empty}
      />
      <div class="px-fb-menu__foot">
        <Button variant="ghost" size="sm" onClick={() => onChange([])}>
          Clear
        </Button>
        <Button size="sm" onClick={onClose}>
          Done
        </Button>
      </div>
    </Popover>
  );
}
