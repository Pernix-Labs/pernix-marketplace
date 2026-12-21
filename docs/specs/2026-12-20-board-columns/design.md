---
status: approved
createdAt: 2026-12-21T04:45:27Z
updatedAt: 2026-12-21T04:45:27Z
approvedAt: 2026-12-21T04:46:39Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Board: show and hide columns with the existing multi-select

**Spec ID:** 2026-12-20-board-columns
**Requirements:** [requirements.md](./requirements.md)

## Overview

Web only. `Rail` deleted. `DesktopBar` gets fifth `MenuChip` + `FilterMenu`, "Columns". Choice lives in address as `column=`, read and written by `query.ts` beside `status`, **not** in `Filters`. Board renders ticked `STATUSES` only.

Paths under `web/src/board/` unless they start with `web/`. Lines from `6a01a0c1`. Design was built once as scratch prototype: size numbers and test results below are measured there.

```mermaid
flowchart LR
  A["address / pernix.board.query"] -->|decode| B["BoardPage: filters, status, cols"]
  B --> L["Loaded: counts over all 9 statuses"]
  L -->|"cols, counts, onCols"| D["DesktopBar: Columns chip, count text"]
  L -->|"ticked statuses only"| C["Column list"]
  L --> P["Phone: StatusSwitcher, cols unused"]
  D -->|onCols| E["change(filters, status, cols)"]
  E -->|"encode, remember, replaceQuery"| A
```

**Why not a field of `Filters`:** `active`, `EMPTY`, `applyFilters`, `fkey` and `boardFilters` (`web/src/form/FormPage.tsx:118`) all read `Filters`. Kept outside, these hold without extra code: "Clear filters" keeps columns and does not count them (R2.4, R2.9), and ticking a column does not remount others (`key={s + fkey}`).

## Code reuse

| Existing | Use |
| --- | --- |
| `MenuChip` (`FilterMenu.tsx:132`), `CheckRows` (`:191`) | Unchanged. Applied style, `Clear Columns`, disabled zero rows (R1.6, R1.8) |
| `FilterMenu` (`FilterMenu.tsx:225`) | Type of prop `dim` widened. Markup and behavior same for every current use |
| `summary` (`FilterMenu.tsx:76`) | Chip value "All", "Draft +1" |
| `encode`, `decode`, `remember`, `lastQuery` (`query.ts`) | Third value `cols`. Restore on bare `/board` comes free (R3.2) |
| `counts` (`BoardPage.tsx:349`) | Already per status, after filters, search and optimistic moves, all nine. Goes to chip instead of `Rail` (R1.3, R2.7) |
| `expanded` in `Loaded` (`BoardPage.tsx:360`) | Kept above `Column`, so hiding keeps "Show N more" (R2.8). No change |
| `rects` (`drag.ts:278`), `MoveTo` | Drop targets come from rendered `.px-col`, "Move to" from `STATUSES` (R2.5, R2.6). No change |
| `.px-board__cols` `overflow-x: auto` (`board.css:121`) | R1.9. No change |
| `useOnScreen` in `Popover` | Keeps nine-row menu on screen. No change |

## Components and interfaces

### `query.ts`

- `decode(search): { f; status; cols: Status[] }`. `cols` = known `column` values in address order.
- `encode(f, status, cols: Status[] = [])`. Appends `column=<status>` per value, after `status`. Default keeps `legacy.ts` as is.

### `FilterMenu.tsx`

- `export type MenuDim = Dim | "column"`. `Dim` stays four filters, so `FilterSheet`, `rows`, `withDim`, `selected` do not change.
- `DIM_LABEL: Record<MenuDim, string>` gets `column: "Columns"`, `field` gets `column: "columns"`. `FilterMenu` prop `dim: MenuDim`. No search box, as Type.
- `countText(shown, total, hidden?: number)`. `shown` = all matching items. `hidden` given: `` `${shown - hidden} of ${total} items · ${hidden} in hidden columns` ``. Else as today.

### `FilterBar.tsx`

- `FilterBarProps` gets `cols: Status[]`, `onCols(cols: Status[])`, `counts: Map<Status, number>`. `FilterSheet` ignores them (R4.1).
- `DesktopBar`: chip + menu markup of lines 70-94 moves into local function `menu(d, sel, value, list, pick, empty, note)`, called for each of `DIMS`, then for `"column"`. Same markup for both, so chip follows filters in every later style change. `list` is a function: rows computed only for open menu, as today.
- Column rows: `STATUSES.map((s) => ({ key: s, label: statusLabel(s), count: counts.get(s) ?? 0 }))`.
- `hidden` = sum of `counts` over statuses not in `cols`. `undefined` when `cols` is empty or holds all nine (R2.2, R3.4).

### `BoardPage.tsx`

- `change = (f, s = status, c = cols) => set(encode(f, s, c))`. Every current caller keeps columns, phone included (R2.9, R4.2).
- `badStatus` effect (`:139-142`) becomes one check for both keys, one address rewrite:

  ```ts
  const q = new URLSearchParams(search);
  const bad = (status === null && q.has("status")) || q.getAll("column").length > cols.length;
  useEffect(() => {
    if (bad) change(filters);
  }, [bad]);
  ```

- `Loaded` gets prop `ticked: Status[]` (name `cols` is taken there by the `Map`). Passes `cols={ticked}`, `counts`, `onCols={(c) => onChange(filters, picked, c)}` to `FilterBar`.
- Desktop columns: `STATUSES.filter((s) => !ticked.length || ticked.includes(s))` (R1.4-R1.6).
- `<Rail>` and its import go. `scroller` stays: it saves sideways position.

### Deleted

- `Rail.tsx` whole.
- `board.css:61-107`, `:114-119`, and selector `.px-rail__count` at `:108`. Rule for `.px-col__count`, `.px-switch__count` stays.
- `"src/board/Rail.tsx"` in `ENTRY_MODULES` (`web/scripts/size-limits.mjs:100`).
- `IconButton`, chevron icons, `.px-dot` stay: `StatusSwitcher` and `Column` use them.

## Data and wire changes

- Address and `localStorage` `pernix.board.query`: new repeated key `column`. Old stored queries read as every column. No daemon, API or generated type change.

## Error handling

| Case | Result |
| --- | --- |
| Unknown `column` value | Ignored, removed from address, known ones stay. None left: every column (R3.3) |
| Unknown `column` and unknown `status` together | One rewrite removes both |
| Same status twice in address | One column. Chip counts both, as filters with repeated value today. Unticking removes both |
| Matches only in hidden columns | Ticked columns without cards, "0 of 24 items · 6 in hidden columns" (R2.3) |
| No match | "No items match" as today, Columns not counted (R2.4) |
| Loading | Chip there, count text "Loading items", unticked rows disabled (count 0), as Type filter today |

## Size

Entry, gzip 9, `web/scripts/check-size.mjs`:

| | Bytes | Against recorded 49837 |
| --- | --- | --- |
| Before (`6a01a0c1`) | 50212 | +375 |
| Prototype | 49911 | +74 |

Entry shrinks by 301 B. Under 1 KB, so `SIZES` stays. No new static import into entry (`order.ts`, `text/labels.ts` are there), no new preload, no new `import()`. PR reports final numbers.

## Layout effect

- Row gone: columns start 36 px higher.
- Filter bar at 1440 px: one line (52 px), also with Type and Columns ticked. At 1280 px: one line unticked, two lines (88 px) with both ticked, because count text is longer. 88 px = today's bar + row. No sideways page scroll at 1440, 1280, 900, 640.

## Unit tests

- `query.test.ts`: two existing `decode` tests get `cols`. Round trip gets two columns in tick order. Unknown-value test gets `column=limbo&column=qa`.
- `filterbar.test.tsx`: helper `props` gets `cols`, `onCols`, `counts`. "count text" test gets: two ticked = hidden text, all nine ticked = "3 items", no "Clear filters" for columns alone.
- `board.test.tsx`: "Normal: nine columns, rail, counts and total" (`:421`): rail line becomes "Columns" chip reads "All". New: `column=pr&column=draft` renders two columns, Draft before PR, chip "PR +1". Mobile test (`:484`): `not.toContain("Shift + scroll")` becomes `column=pr` in address, still one column, no Columns chip.

## Integration tests

Playwright, `web/e2e/`. Prototype run of whole suite: 2120 tests, 3 failed, all listed here.

- **Deleted:** `board.spec.ts:241` "rail: segment scrolls…", `routes.spec.ts:66` "rail marks in-view columns again…".
- **Changed:** `card-tips.spec.ts:243` "pointer crosses the gap to a tooltip below its icon…". Window there is 200 px high, scrolled to bottom. Page is 36 px shorter, so sticky header now covers the icon. Fix in test: set `.px-header` to `position: static` before the scroll. Checked: 10 of 10 pass in prototype. Product needs no change: user scrolls card out from under header.
- **Added, one, desktop only, in `filters.spec.ts`:** tick Draft in Columns: one column. Tick QA: two columns, address `column=draft&column=qa`, count text with hidden part. "Mine", then "Clear filters": columns stay. Reload: same. "Clear Columns": nine columns, bare address.
- **Already covers new chip:** `popup.spec.ts:67` opens every `.px-fb-anchor` menu at each size and checks it is on screen.
- None waits on time.

## Other items

- **it_873baf3032 (control edges, open).** Its worktree now changes `web/src/ui/tokens.css` (`--control`), `web/src/ui/atoms.css`, `web/e2e/axe.spec.ts`, `design/build/core.py`. No shared file. Columns chip gets new edge through `.px-fb-chip` and `Checkbox`, either merge order.
- **it_a7aad54adf (placeholder, draft).** For PR text: no Columns row to draw. Columns chip is in bar while loading already. Placeholder columns follow `ticked`, which `Loading` does not get yet.

## Not changed

- `design/` sheets still show "Board rail". Requirements do not ask for it.
- `docs/architecture/` does not mention the row.

## Open questions

None.

## Changelog

- 2026-12-21: first draft.
