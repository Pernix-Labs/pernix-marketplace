import { useRef, useState } from "preact/hooks";
import type { ItemType } from "../api";
import { useStore } from "../store";
import { typeLabel } from "../text/labels";
import { BottomSheet } from "../ui/BottomSheet";
import { Button } from "../ui/Button";
import { CountBadge } from "../ui/CountBadge";
import { Icon } from "../ui/Icon";
import { toast } from "../ui/toasts";
import type { FilterBarProps } from "./FilterBar";
import {
  CheckRows,
  chipValue,
  DIM_LABEL,
  type Dim,
  emptyText,
  labelOf,
  listText,
  MenuChip,
  MineChip,
  rows,
  SearchBox,
  selected,
  toggle,
  withDim,
} from "./FilterMenu";
import { active, EMPTY, TYPES } from "./filters";
import { newest, setNewest } from "./order";

export type SheetView = null | "filters" | "project" | "repo" | "flag";
type Pick = Exclude<SheetView, null | "filters">;

const ALL: Record<Pick, string> = { project: "All projects", repo: "All repos", flag: "All" };
const HELP: Record<Pick, string> = {
  project: "Orca projects.",
  repo: "Repos of the chosen projects.",
  flag: "",
};

export function FilterSheet(p: FilterBarProps) {
  const [view, setView] = useState<SheetView>(null);
  const { filters: f, onChange, entries, system } = p;
  // search text has its own visible field, so the badge counts only the sheet's dimensions
  const n = active(f) - (f.text.trim() !== "" ? 1 : 0);
  const chips = (["project", "repo", "type", "flag"] as Dim[]).filter((d) => selected(f, d).length);
  return (
    <div class="px-fb-mobile">
      <div class="px-fb-mobile__top">
        <SearchBox value={f.text} onInput={(text) => onChange({ ...f, text })} touch />
        <button
          type="button"
          class={`px-fb-filters${n > 0 ? " px-fb-filters--on" : ""}`}
          aria-haspopup="dialog"
          onClick={() => setView("filters")}
        >
          <Icon name="filter" />
          Filters
          {n > 0 && <CountBadge count={n} tone="accent" />}
        </button>
        <IconsButton mobile />
      </div>
      <div>
        <OrderButton />
      </div>
      {(chips.length > 0 || f.mine) && (
        <div class="px-fb-applied">
          {chips.map((d) => (
            <MenuChip
              key={d}
              label={DIM_LABEL[d]}
              value={chipValue(f, d, system)}
              applied
              onOpen={() => setView(d === "type" ? "filters" : d)}
              onClear={() => onChange(withDim(f, d, [], entries, system))}
            />
          ))}
          {f.mine && <MineChip on onChange={(mine) => onChange({ ...f, mine })} />}
        </div>
      )}
      {/* called, not mounted: one BottomSheet instance swaps content, so sheets never stack */}
      {view && sheet(view, setView, p)}
    </div>
  );
}

/** Time order of every column but Draft and Planned, which keep priority and size order. */
export function OrderButton() {
  const on = useStore(newest);
  const value = on ? "Newest first" : "Oldest first";
  const action = `${on ? "Show oldest first" : "Show newest first"}. Draft and Planned stay sorted by priority and size.`;
  return (
    // the name keeps the visible value, as axe label-content-name-mismatch requires
    <button
      type="button"
      class="px-fb-chip"
      title={action}
      aria-label={`${value}. ${action}`}
      onClick={() => setNewest(!on)}
    >
      {value}
      <Icon name={on ? "arrow-down" : "arrow-up"} />
    </button>
  );
}

type IconSheetType = typeof import("./IconSheet").IconSheet;

export function IconsButton({ mobile }: { mobile?: boolean }) {
  const [Sheet, setSheet] = useState<IconSheetType | null>(null);
  const btn = useRef<HTMLButtonElement>(null);
  const show = () => {
    btn.current?.focus(); // Safari does not focus a button on click; the sheet returns focus here
    import("./IconSheet").then(
      (m) => setSheet(() => m.IconSheet),
      () => toast("error", "Couldn't open the icon list. Try again."),
    );
  };
  return (
    <>
      {mobile ? (
        <button
          ref={btn}
          type="button"
          class="px-fb-filters px-fb-filters--icon"
          aria-label="What the icons mean"
          aria-haspopup="dialog"
          onClick={show}
        >
          <Icon name="info" />
        </button>
      ) : (
        <button ref={btn} type="button" class="px-fb-chip" aria-haspopup="dialog" onClick={show}>
          <Icon name="info" />
          What the icons mean
        </button>
      )}
      {Sheet && <Sheet onClose={() => setSheet(null)} />}
    </>
  );
}

export function sheet(
  view: Exclude<SheetView, null>,
  setView: (v: SheetView) => void,
  p: FilterBarProps,
) {
  const { filters: f, onChange, entries, system, shown } = p;
  if (view !== "filters") {
    const sel = selected(f, view);
    const names = f.projects.map((k) => labelOf("project", k, system));
    return (
      <BottomSheet
        title={DIM_LABEL[view]}
        onClose={() => setView("filters")}
        footer={[
          <Button
            key="c"
            size="touch"
            onClick={() => onChange(withDim(f, view, [], entries, system))}
          >
            Clear
          </Button>,
          <Button key="d" variant="primary" size="touch" onClick={() => setView("filters")}>
            Done
          </Button>,
        ]}
      >
        {view === "repo" && names.length > 0 && (
          <p class="px-fb-note">{`Repos of ${listText(names)}.`}</p>
        )}
        <CheckRows
          rows={rows(view, entries, f, system)}
          selected={sel}
          onChange={(vs) => onChange(withDim(f, view, vs, entries, system))}
          touch
          empty={emptyText(view, !!system)}
        />
      </BottomSheet>
    );
  }
  const pick = (d: Pick) => {
    const sel = selected(f, d);
    const tags = d !== "flag" && sel.length > 0;
    return (
      <div class="px-fb-pick">
        <span class="px-fb-pick__label">{DIM_LABEL[d]}</span>
        <div class="px-fb-pick__box">
          {tags && (
            <span class="px-fb-tag">
              {labelOf(d, sel[0], system)}
              <button
                type="button"
                class="px-fb-tag__clear"
                aria-label={`Remove ${labelOf(d, sel[0], system)}`}
                onClick={() => onChange(withDim(f, d, sel.slice(1), entries, system))}
              >
                <Icon name="close" />
              </button>
            </span>
          )}
          {tags && sel.length > 1 && <span class="px-fb-tag">{`+${sel.length - 1}`}</span>}
          <button
            type="button"
            class="px-fb-pick__open"
            aria-label={DIM_LABEL[d]}
            onClick={() => setView(d)}
          >
            {!tags && (
              <span class={sel.length ? "" : "px-fb-pick__empty"}>
                {sel.length ? chipValue(f, d, system) : ALL[d]}
              </span>
            )}
            <Icon name="chevron-down" />
          </button>
        </div>
        {HELP[d] && <span class="px-fb-pick__help">{HELP[d]}</span>}
      </div>
    );
  };
  return (
    <BottomSheet
      title="Filters"
      onClose={() => setView(null)}
      footer={[
        <Button key="r" size="touch" onClick={() => onChange({ ...EMPTY, text: f.text })}>
          Reset filters
        </Button>,
        <Button key="s" variant="primary" size="touch" onClick={() => setView(null)}>
          {`Show ${shown} items`}
        </Button>,
      ]}
    >
      {pick("project")}
      {pick("repo")}
      <div class="px-fb-switch">
        <span class="px-fb-switch__text">
          <span class="px-fb-pick__label">Mine</span>
          <span class="px-fb-pick__help">Assigned to you or waiting on you.</span>
        </span>
        <button
          type="button"
          role="switch"
          class="px-fb-switch__track"
          aria-checked={f.mine}
          aria-label="Mine"
          onClick={() => onChange({ ...f, mine: !f.mine })}
        />
      </div>
      <div class="px-fb-pick">
        <span class="px-fb-pick__label">Type</span>
        <div class="px-fb-applied">
          {TYPES.map((t) => {
            const on = f.types.includes(t);
            return (
              <button
                key={t}
                type="button"
                class={`px-fb-chip px-fb-chip--toggle${on ? " px-fb-chip--applied" : ""}`}
                aria-pressed={on}
                onClick={() => onChange({ ...f, types: toggle(f.types, t, !on) as ItemType[] })}
              >
                {on && <Icon name="check" />}
                {typeLabel(t)}
              </button>
            );
          })}
        </div>
      </div>
      {pick("flag")}
    </BottomSheet>
  );
}
