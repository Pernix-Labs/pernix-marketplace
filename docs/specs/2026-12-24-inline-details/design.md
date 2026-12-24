---
status: approved
createdAt: 2026-12-24T16:33:08Z
updatedAt: 2026-12-24T21:30:18Z
approvedAt: 2026-12-24T21:31:02Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Edit an item's details in place, by clicking a value

**Spec ID:** 2026-12-24-inline-details
**Requirements:** [requirements.md](./requirements.md)

## Overview

Web only. At rest an editable value is a `<button>` in its Details row. First click loads lazy part `item/edit.tsx`. It opens a `Menu` (Type, Category, Priority, Size) or a `Popover` (Skips, Agent and model), on phone a `BottomSheet`. Saving runs Edit page's own `save()`. Paths are under `web/src/` unless they start with `web/`.

## Code reuse

| Existing | Use |
| --- | --- |
| `fromView`, `retype`, `merge`, `diff`, `SIZES` (`form/state.ts`) | Draft values, size after type change, changed fields. Unchanged |
| `save` (`form/submit.ts:44`), `Keys` (`client/assign.ts`) | Send, order of commands, partial result, same key on retry. Unchanged |
| `toErrors`, `savedText` (`form/errors.ts`) | Error at field, "Saved: … Not saved: …". Unchanged |
| `locksOf` (`form/locks.ts`), `lockedIn`, `CHOOSE_SIZE`, `RECONNECT`, `SAVE_FAILED` (`form/text.ts`) | Locks and texts |
| `noteFor` (`form/FormPage.tsx:124`) | Moves to `form/note.ts`, both import it |
| `TYPES`, `PRIORITY_OPTIONS`, `CATEGORY_OPTIONS` (`form/MainPanel.tsx:39-47`), size list (`:106`) | Move to `form/options.ts`. Import from `MainPanel` would load the Markdown editor |
| Skips checkboxes and Reason (`form/SidePanels.tsx:342-393`) | Move to `form/Skips.tsx` with their rules in `form/skips.css`. Same markup |
| `MatrixPickers` (`assign/Pickers.tsx`) | Agent, model, effort, list notices, unlisted saved values. `asGiven` off, helpers as in `SidePanels.tsx` `Who` |
| `Menu`, `Popover`, `BottomSheet`, `usePopup`, `useOnScreen` (`ui/`) | Focus in, focus back, Escape for innermost only, outside press, on-screen place also inside dialog |
| `part`, prefetch and load-failure pattern of `Approvals` (`item/Details.tsx`, `item/panels.tsx`) | Loading `edit.tsx` |

Not used: `Select` for choice rows (needs a second click), `item/approvals.tsx` `save` for these fields (shows refusals as toast).

## Components and interfaces

### Row states (`item/Details.tsx`)

`ROWS` (`item/rows.ts`) maps each row to its name and field keys, e.g. `agent` → "Agent and model", `agent`, `model`, `effort`. Row states, lock line and Submit read it, no second list.

`fieldState(v, key)`, checked in this order:

| State | When | Shown |
| --- | --- | --- |
| plain | `!v.writable`, `terminal(v)`, Size of Task, Skips of Spike | Text, no reason (R3.3, R3.4) |
| locked | any of row's `ROWS` keys in `locksOf(v)`, or learned from a refusal | Text, reason in lock line |
| editable | else | Value button. Offline: `disabled`, `title={RECONNECT}` as Approvals |

Spike check comes before locks: daemon always lists a Spike's skips as locked (`crates/pernix-rules/src/fields.rs` `skip_locked`).

### Value button

- `<button class="px-kv__edit">`, `aria-label` = "Priority: High", `aria-haspopup` = `menu` or `dialog`, `aria-expanded`, `aria-describedby` = its error or note.
- Busy: `aria-busy` and `aria-disabled`, not `disabled`, so focus stays. Clicks ignored.
- Look: small `chevron-down` always visible (touch has no hover), background on hover, global focus ring. Wraps text, no ellipsis. Phone: 44 px high.
- Phone gets Agent and model row (D5). `agentText` stays the shown text; editor starts from item's own agent, not the inherited one.

### Lock line (R3.2)

Under the `<dl>`, one `<p class="px-kvs__lock">` per different reason: "Type, Agent and model, Skips: Locked in In Progress." Names are row names in row order. Reasons from `lockedIn(v.status, v.outcome)` and learned refusals, grouped by text.

Each locked value also holds the reason as `px-sr-only` text, visible line is `aria-hidden`. `aria-describedby` on a plain `<dd>` is often not read, so it is not used.

### Lazy part (`item/edit.tsx`, `item/edit.css`)

```ts
// item/rows.ts
type Key = "type" | "category" | "priority" | "size" | "agent" | "skips";
type Row = Key | "needsQa";
const ROWS: Record<Row, { name: string; keys: FieldKey[] }>;
// item/editSave.ts
type Msg = { tone: "error" | "note"; text: string } | null;
submit({ fields, draft, base, noted, view, keys, fresh }): Promise<{ view: ItemView | null; events: EventView[]; msg: Msg; locked: string | null }>
// item/edit.tsx
Editor({ field, name, view, base, note, noteId, busy, mobile, opener, onClose(draft: FormValues | null) })
```

- `name` = row name, title of save editor. `noteId` = id of shown error or note, target of value button's `aria-describedby`. `busy` = this row's save runs, shown on Save.
- `fields: FieldKey[]` = row's `ROWS` keys. Type row adds `size`, saved with it.
- `base` = `fromView(view)` when editor opened, row's part moves to latest view once note shows (see Submit). `Details` holds one `open: { field, base } | null` (R1.8), `busy`, `msgs` per field, and one `Keys` per item.
- Choice editor: `Menu`, current value checked. Phone: `Menu` in `BottomSheet`, as `Select` does.
- Type: pick runs `retype`. No size and new type is not Task → same menu shows group "Choose a size." with sizes of new type. Pick saves both in one `edit-type`. Leaving sends nothing. `Menu` calls `onClose` after every pick: `Editor` ignores that one call.
- Save editor: `Popover`, 320 px wide or window minus edges. Width does not follow the 200 px column, `useOnScreen` shifts it left. Buttons Cancel and Save. Phone: `BottomSheet` with same footer.
- Popover and not an inline panel: outside press closes on `pointerdown`. An inline panel would collapse then, next row would move and the click would miss it.
- `.px-popover` has `overflow-y: auto` (`ui/atoms.css:345`), which clips a `Select` menu inside it on item page. In `edit.css` this popover is `overflow: visible`, and `auto` only when `useOnScreen` caps its height (then menu is reached by scroll).
- Error and note sit inside the open popup: in a save editor above its buttons, in a choice editor in `Menu`'s `head` (see Popup changes), on phone in the sheet above the menu. After the editor closes they stand under the value in its row. Error `role="alert"`, note `role="status"`.

### Popup changes (`ui/`)

- `Menu` gets optional `head?: ComponentChildren`: one line in the panel, outside `role="menu"`. `Editor` passes `null` while there is no message, so items do not remount when one appears. Without the prop `Menu` renders as before.
- `head` stands on the panel side away from the value: last line when the panel opens downward, first line when it opens upward. Panel grows into free space, no option moves.
- No room to grow: options list gets the smaller height and scrolls. `head` stays outside the scrolling part, fully visible. Options keep their position.
- `useOnScreen` keeps the side only when the popup itself grows. On scroll and resize it flips as in the base code.
- `useModal` moves focus on open only when nothing inside the dialog already has it. So a `Menu` in a `BottomSheet` keeps focus on its current value.

### Submit

```mermaid
flowchart TD
  P[Pick or Save] --> E{"row equals its base?<br/>(value at open, latest view once note shows)"}
  E -- yes --> C[Close, send nothing]
  E -- no --> F["fresh(true): read latest"]
  F --> L{locked now?}
  L -- yes --> LC[Close, join lock line]
  L -- no --> R{field changed since base,<br/>differs from pick, no note yet?}
  R -- yes --> N["Send nothing, show note,<br/>row's base = latest view"]
  R -- no --> S["save(id, draft, latest, keys, base)"]
  S -- ok --> D["set(view), clear error and note"]
  S -- refused --> X[Old value, error at field]
```

- "Changed" = differs from value the row shows now, never from value at open.
- Once note shows, row's base = latest view, for menus and for Skips and Agent popovers alike. It follows later views until editor closes, also after a refusal. So picking the value from open is a change and is sent, picking the value shown now closes and sends nothing.
- Other fields keep their base. `save` merges only fields that differ from `base`, so remote changes there survive (R5.5 to R5.7).
- Menu: after note, pick applies to latest view. Type runs `retype` on it, so size follows latest view too.
- Popover: picks stay, only base moves. Skips shows Reason when set differs from that base.
- Choice editor closes on pick, note then stands in its row. Next open takes latest view as `base`, so next pick that differs from it sends. Save editor stays open with picks; note stops only one Save, next Save sends picks that differ from row's base.
- Save editor stays open while busy and after a refusal, with picks kept.
- View change while open (SSE): field differs from `base` → note from `noteFor`, row's base = latest view, editor stays. Note stays until R5.8 clears it. Field locked → editor closes unsent, focus goes to that row's `<dd tabindex="-1">` if it was in the editor.
- Row counts as changed when any of its `fields` changed, e.g. effort in Agent row.

### QA row

Radio stays. `post` for `declare-qa` uses `submit` with `needsQa`, so refusal shows in Radio's `helper` with `invalid`, no toast. Lock joins lock line. Spike Accept keeps `approvals.save`.

## Data and wire changes

None. No daemon, API or stored data change.

## Size

- New in `web/scripts/size-limits.mjs`: `LAZY_IMPORTS` pair `src/item/Details.tsx > src/item/edit.tsx` and a `SIZES` line for `src/item/edit.tsx`.
- Code shared by `FormPage` and `edit.tsx` leaves `FormPage.js` for shared chunks. Expected: new names in `ENTRY_PRELOADS`, some bytes in entry. No new `ENTRY_MODULES`. Not measured yet.
- First task builds this split and reports numbers. Any new preload path or raised size needs coordinator's yes before merge. Copying rules to avoid it is not an option.

## Error handling

| Case | Result |
| --- | --- |
| `edit.tsx` does not load | Error banner with Retry in card, as Approvals |
| Refusal names field | `errors.fields` text at row |
| Refusal names no field | `errors.banner` text at row |
| `field-locked` | Learned lock, editor closes, reason in lock line |
| Network or 5xx | "Couldn't save.", same key on next try. If first try had landed, fresh read shows picked value and nothing is sent |
| Part of Agent and model stored | Stored values plus `savedText` |
| Offline while open | Editor stays, picks and Save do nothing, `RECONNECT` shown |
| 401 | Shell's session-ended flow |
| Item id changes | Open editor, messages and `Keys` drop |

## Unit tests

- `item/details-edit.test.tsx`: row state per type, lock, terminal, other login, offline. Lock line groups fields by reason. Spike skips have no reason.
- `item/editSave.test.ts`: `submit`: equal sends nothing, remote change stops once then sends, other field's change kept, lock stops, partial save text, retry reuses key.
- Existing form tests stay green after moves, no copies.
- `item/item.test.tsx` "values" and `item/approvals.test.tsx` QA cases follow new markup.

## Integration tests

- One Playwright file against `web/e2e/fake`: pick by mouse and by keyboard, focus back, Escape in board dialog keeps dialog, switch from one open editor to another row, `Select` in Agent popover at 640 px dialog, phone sheet, axe light and dark.
- `web/e2e/fake` may need a refused edit and a remote edit; check what it answers first.

## Open questions

1. **Q1.** New preload paths on entry: coordinator decides on measured numbers from first task. Design does not depend on answer otherwise.

## Changelog

- 2026-12-24: first draft.
- 2026-12-24: frontmatter dates fixed; `submit` takes `fields`, `ROWS` in `item/rows.ts` named; Submit: once note shows, row's base is latest view (code review, foreman ruling on BUG-3).
- 2026-12-24: code review round 4: `Editor` props complete, test file is `item/editSave.test.ts`, note sits inside open popup, new "Popup changes" (`Menu` `head`, kept side of `useOnScreen`, `useModal` focus guard).
- 2026-12-24: code review round 5: `submit` return has `events` (CONV-1 of round 4).
