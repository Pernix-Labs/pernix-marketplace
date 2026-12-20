---
status: approved
createdAt: 2026-12-20T12:42:00Z
updatedAt: 2026-12-20T12:42:00Z
approvedAt: 2026-12-20T12:45:14Z
---

# Design: Settings page, one column with headings at the left

**Spec ID:** 2026-12-20-settings-layout
**Requirements:** [requirements.md](./requirements.md)

## Overview

Web only. `SettingsPage` renders four `Group`s of rows. One `Row` component serves number, switch and address rows. One hook `useSave` serves number and switch. Agents keep their own lazy part and their own row markup. Agent dialog is cut out of `RoleRows` and shared with the item page. New look lives in a new `settings.css` under root class `px-set`, so System page and item page keep theirs.

Designed against branch of it_41b769506c at `3ba90fc2`. Line numbers are from there. Paths are under `web/src/` unless they start with `web/`, `docs/` or `crates/`.

## Code reuse

| Existing | Use |
| --- | --- |
| `ui/Toggle.tsx`, `ui/toggle.css` | No caller today, only `controls.test.tsx`. Its `<button role="switch">` becomes exported `Switch`, `Toggle` renders `Switch`. Markup unchanged |
| `.px-field`, `.px-field__box`, `.px-field__input` (`ui/atoms.css:250-324`) | Number field. `TextField` itself not used: it puts label and help inside the field |
| `Select`, `TextField`, `Checkbox`, `Button`, `IconButton`, `Icon`, `Skeleton`, `CodeBlock`, `Qr` | As today |
| `item/ConfirmDialog.tsx` `Confirm` | Agent dialog, as today. New: confirmation of Remove |
| `assign/Pickers.tsx` `MatrixPickers` | Agent dialog, unchanged |
| `EffortIcon` (`board/glyphs.tsx:91`), `modelLabel`, `agentLabel` (`text/labels.ts:130`, `:151`), `logoFor` (`board/Card.tsx:73`, gets `export`), `Avatar` | Role row as on cards. All are entry modules already |
| `usePoll` (`system/poll.ts`) | Third value = Retry. Fourth (`now(true)`) throws away a read that is under way and reads again |
| `live.boardReads()`, `LiveState.boardSeq` (`live.ts`) | Tells a board read started before a save from one started after |
| `retryOnce`, `limitValue`, `LIMIT_ERROR`, `ago` (`system/model.ts`), `ruleSegs` | As today |
| `open` (`ui/Dialog.tsx`) | List of open layers, for Escape in the add form |
| `GET /api/limit`, `GET /api/settings/cards-per-column` (`crates/pernix-api/src/routes.rs:232`) | Exist in pernixd, web client does not call them yet. Needed for R3.9 |

## Components and interfaces

### Files

| File | Change |
| --- | --- |
| `system/Row.tsx` | **New.** `Group`, `Row`, `Line` |
| `system/save.ts` | **New.** `useSave` |
| `system/settings.css` | **New.** Everything under `.px-set` |
| `system/SettingsPage.tsx` | Groups, title row, loading and error of the limit, frame of the agents group. Banner and cards go |
| `system/NumberSetting.tsx` | Rewritten on `Row` and `useSave`. Confirmation and toast go |
| `system/Limit.tsx`, `system/CardsPerColumn.tsx` | Texts, `read`, value after a save |
| `system/AutoMergeDefault.tsx` | `DefaultCard` becomes switch row. `explain`, `approveExplain`, `changedText`, Radio, toasts go. Exports keep their names |
| `system/RoleDefaults.tsx` | Own row list, count, `Default: …`, opens `AgentDialog` |
| `system/Network.tsx` | Rows, add form behind a button, confirmation |
| `assign/RoleRows.tsx` | Dialog moves into exported `AgentDialog` in the same file. List markup, texts, "Clear" and `roles.css` classes of the item page unchanged |
| `item/ConfirmDialog.tsx` | One optional prop `also?: { label: string; onClick(): void }`: ghost button, first in the footer |
| `ui/Toggle.tsx` | `Switch` exported |
| `client/assign.ts`, `client/settings.ts` | `limit()` and `cardsPerColumn()`, one GET each |
| `system/system.css` | Delete only classes left without a user: `__card--wide`, `__limitact`, `__net*`, `__pair`. All others serve `SystemPage`, `ForemanCard` or `RepoState` and stay byte for byte |
| `web/e2e/fake/server.ts` | Answers `GET /api/settings/cards-per-column` (has only PUT, line 1261) |
| `web/scripts/size-limits.mjs` | `LAZY_IMPORTS`: `NumberSetting > ConfirmDialog` replaced by `Network > ConfirmDialog`. Sizes: see [Size](#size) |
| `docs/architecture/assignee-ui.md` | Row "System and Settings" rewritten, report's rules 1 to 6 for adding a setting |
| `docs/architecture/listen-addresses.md` | Row "Web": rows, add form behind a button, Remove asks |

No file is deleted.

How both other pages keep their look: every new rule starts with `.px-set`, set only on the Settings root. Dialogs render in place, not in a portal, so page dialogs are inside that scope and item dialogs are not.

### `Group`, `Row`, `Line`

```tsx
Group({ id, title, help?, side?, busy?, focus?, children })   // side: "Applies to"
Row({ name, field?, id, mark?, say?, help, helpId?, control, children? })
Line({ tone?: "error" | "warn", alert?, name?, children, actions? }) // text left, buttons right
```

- `Group.focus: { sel: string } | null`. Layout effect on a new object: focus `sel` inside the group, or the heading when `sel` is missing or off. Runs after a dialog's own focus restore.
- `Group` also guards R7.3: remembers last focused element (`focusin`), a `MutationObserver` on the section checks it. Element gone and `document.activeElement` is `body` → heading, `preventScroll`. Covers Retry, limit row, address, pairing block, switch and form that vanish on a read.
- `Row` has no state. `mark` = `"saving" | "saved" | null`.

`RoleDefaults` gets `Group`, `Line` and the grey loading rows **as props** from `SettingsPage`. Measured in a scratch build: a module imported by both parts adds preload path `rolldown-runtime.js` to the entry, which the rules forbid. Passed as props: no new preload path.

Alternatives: O1 `Toggle` as a row: no place for "Saved", On/Off and errors. O2 agents as `Row`: four columns, different parts. O3 agents loaded with the page: moves the pickers into the System part.

### `useSave`

```ts
type Phase<T> =
  | { k: "saving" | "saved"; v: T }
  | { k: "failed"; v: T; why: Seg[]; kind: "kept" | "lost" | "alone" }
  | null;
useSave<V, T>({ write(v: T, key): Promise<Result<V>>, read(): Promise<Result<V>>, of(view: V): T,
                refused(f: Fail): Seg[] | null, ended(view: V | null): void })
  → [phase, clear, send, busy]
```

`send(v)`:

1. `busy.current` set → return. Else set it, `phase = saving`.
2. `retryOnce(() => write(v, key))`, new key per press. Values are absolute, so "Try again" with a new key is safe.
3. Answer OK → `ended(view)`, `saved`.
4. Refusal or error → `ended(null)`, `failed`. `refused(f)` gives a text that stands alone (range error on `bad-request`, "Update pernixd …" on 404 of a switch): `alone`. Else rule text or "Couldn't save.": `kept`.
5. No answer (`network`, or `offline` because the connection went between press and call) → one `read()`. OK → `ended(view)`, then `saved` if `of(view) === v`, else `failed`, `kept`, "Couldn't save.". Not OK → `ended(null)`, `failed`, `lost`.
6. `busy` off.

Only timer: effect on `saved`, `setTimeout(clear, SAVED_MS)`, `SAVED_MS = 4000`. JS and not CSS animation, because `ui/base.css:80` switches animations off for reduced motion and "Saved" would stay.

Shown phase is derived against the current value, so nothing stale shows: `saved` only while `v === current`, `failed` only while `v !== current`.

Text of `failed`: `kept` = why, closing full stop if missing, then what holds, from the **current** value at render: "The limit is still 3.", "Cards per column is still 7.", "Auto Merge is still on.". `lost` = "Can't reach pernixd. The change may have been saved." `alone` = why.

### Number row

State: `text`, `seen` (as today, `NumberSetting.tsx:47-52`: new `current` replaces text at render, now also drops a `failed`), `phase`.

```mermaid
stateDiagram-v2
  [*] --> Loading
  Loading --> Same: value read
  Loading --> LoadError: read failed, connected
  LoadError --> Loading: Retry
  Same --> Changed: type, n differs
  Same --> Invalid: type, no number 1 to 99
  Changed --> Invalid: type
  Invalid --> Changed: type
  Changed --> Same: Cancel, Escape, or value changed elsewhere
  Invalid --> Same: Cancel, Escape, or value changed elsewhere
  Changed --> Saving: Enter, Save
  Saving --> Same: stored, shows Saved
  Saving --> Failed: kept or lost
  Saving --> Invalid: bad-request
  Failed --> Saving: Try again
  Failed --> Same: Cancel, Escape, or value changed elsewhere
  Failed --> Changed: type
```

| State | Field | Under the row | Off |
| --- | --- | --- | --- |
| Changed | Edge `--accent-ink` | "Not saved. Press Enter or Save. 1 to 99." Cancel, Save | |
| Invalid | Error edge | "Enter a whole number from 1 to 99." Cancel, Save | Save |
| Saving | `readOnly`, typed value | Nothing. "Saving…" beside name | Enter, Escape do nothing |
| Failed | Error edge, typed value | Text above. Cancel, Try again | |
| Not connected | Disabled, typed value readable | Line stays | All |

`readOnly` instead of `disabled` while saving keeps the focus. `07` counts as 7.

Value after a save, until a read that started later lands:

- **Limit:** `limit` override of today (`SettingsPage.tsx:50`, `:59`) plus `usePoll`'s fourth value. A poll that began before the save is thrown away, else it would put the old number back.
- **Cards per column:** override `{ n, seq: live.boardReads() }`, dropped when `boardSeq > seq`.

Limit row: `got` without `inProgress` → no row. `failed && !got` → "Can't load the in-progress limit." `failed && got` → value stays, "Can't refresh the limit." as alert, "Showing the check from 5 s ago." beside it outside the alert so the age is not announced again. Both only while `writable`. Cards: `board === null` and not `starting` → "Can't load cards per column.", no Retry.

### Switch row

State: `view`, `old` (404), `failed`, `last` (ref, counter), `phase`. Shown value: `saving` → `phase.v`, else `view.on`.

Reads: effect on `tick` = `got` of `usePoll`, as `Network` does today. So on open and after each good refresh, same occasions as the limit (R3.11).

```ts
const read = async () => {
  const n = ++last.current;
  const r = await c.read();
  if (n !== last.current || busy.current) return;   // R3.12
  if (r.ok) setView(r.value); else if (!view) …     // R3.13: keep a known value
};
// useSave's ended(v): ++last.current; if (v) setView(v)
```

```mermaid
sequenceDiagram
  participant P as refresh
  participant S as switch row
  participant D as pernixd
  P->>S: new tick
  S->>D: GET, n = 5
  Note over S: press: saving, busy
  S->>D: PUT on = true
  alt GET answer before the PUT ends
    D-->>S: off
    Note over S: dropped, busy
  end
  D-->>S: PUT answer
  Note over S: ended: last = 6, view = on, Saved
  alt GET answer after the PUT ended
    D-->>S: off
    Note over S: dropped, 5 is not 6
  end
  P->>S: next tick
  S->>D: GET, n = 7, its answer counts
```

| Begin of the read | Answer | Result |
| --- | --- | --- |
| Before press or during save | During save | Dropped by `busy` |
| Before press or during save | After save ended | Dropped by `last` |
| After save ended | Any | Counts |
| Before a newer read | After it | Dropped by `last` |

Own read after a lost reply runs inside `useSave` with `busy` on, so refresh reads cannot overtake it. No focus call and no `saved` in `read` (R3.13).

While saving, press does nothing and the switch keeps its normal colours. No 404 text with control, no Try again after 404. First read failed → "Can't load Auto Merge." with Retry.

### Agents group

`SettingsPage` holds frame `Agents`: while the code loads, `Group` with heading, "What each role starts with.", "Applies to" off, five role names with grey bars and "Change" off. Code fails → `Line` "Can't load the default agents." with Retry. If focus is in the group when the code arrives, `RoleDefaults` starts with `focus` on its heading.

`RoleDefaults` reads and follows as today (`:56-79`).

| State | Shows |
| --- | --- |
| No data for the chosen scope yet | Grey rows. "Applies to" off only before the first data, so it keeps the focus when a project is chosen |
| Read failed, connected | Line "Can't load the default agents." with Retry, above rows if there are any for this scope |
| Data | Rows, count from `rows.filter(r => r.own).length`, left out when 0 |
| `repos === 0` | Today's sentence (F21), Change off |
| Partial save | Today's `Banner` above the rows |

`rowsOf` adds `fallback: Saved` = entry of all of Pernix (project chosen) or `builtIn`. Source text: own → "Set for all of Pernix" / "Set for this project", else "From all of Pernix" / "Built-in default". `inherited()` stays for the item page.

### `AgentDialog`

```tsx
AgentDialog({ row, where, body, fallback?, save, onClose })
// save(role, next | null): Promise<boolean | string>   string = reason, shown in the dialog
```

- Mounted while open. Holds `next`, `tried`, `busy`, `error` and the loaded `ConfirmDialog`. Logic of `RoleRows.tsx:77-87` moves unchanged (F19).
- Item page: `body` and toasts as today, `save` returns a boolean, no `fallback`. Nothing visible changes.
- Settings: `body` = T9. `save` returns the reason instead of a toast, shown as alert through `Confirm`'s `error`: a toast can lie outside a bottom sheet's view and is announced politely. Success messages stay toasts (F20).
- `fallback` given (own value only) → `also: "Use default: Opus, medium"` sends `null`, same command as "Clear". Failure sets `tried`, choice stays.
- Closing for any reason → `focus` `[data-role="qa"] button`.
- Phone: `Confirm` is a bottom sheet already. Buttons stacked: Save, Cancel, Use default.
- Long default name: button text wraps, rule in `settings.css`.

### Network group

Rows through `Row`: name = network, below it address with port in mono. No network known: address is the name. Right: "Not encrypted" when `allowUnencrypted`, buttons when desk. Under it: reason (`STATE_TEXT`) when not `serving`, pairing block, error. First row T11 or T12, "Always on".

While loading: two rows of grey bars, no name. Whether "This computer" is true depends on `desk`, which the same read brings.

| Part | Behaviour |
| --- | --- |
| Pairing | Logic `mint`, `expiry`, `show` unchanged. Order as in `A9`: link, Copy link / New link / Close, "Works once, for 60 seconds.", QR code |
| Add form | State `adding`. Button row replaced by form: Address, Custom address, warning with `alert` icon, box to tick, reason, Add, Cancel. Today's state and checks. Cancel, Escape and success reset all of it |
| Escape in the form | `onKeyDown` on the form, ignored while `open.length > 0` (menu or sheet is above) or while busy. Needed because the form sees the key before the menu's listener on `document` |
| Add under way | Add stays enabled with `aria-busy`, second press ignored, so a refusal does not lose the focus |
| Remove | `Confirm`, tone `danger`: "Remove 192.0.2.10?", "Devices that use this address lose the connection.", "Remove" / "Removing…". Refusal in the dialog. Dialog code fails to load → "Couldn't open. Try again." under the address |
| Not desk | Same rows, no buttons, no block, last row lock icon and T14 |
| Read fails | Line "Can't load network access." with Retry, known rows stay. 404 or non-JSON answer: "Update pernixd to change network access", no Retry |

### Title row and connection

Title, foreman button (unchanged props), then "Reconnect to save." when `!writable && conn !== "offline"`. In the title row, so nothing moves. `Shell.tsx:94` shows the banner exactly for `offline`.

## Layout

Frames in `direction-B.png`: 2560 px frame is 2000 px wide (scale 0.78125), 1440 and 390 px frames are 1:1. Measured from pixels. 2560 and 1440 are identical.

| Measure | 2560 and 1440 px | 390 px | Expressed as |
| --- | --- | --- | --- |
| Page padding | 24 top, 32 sides | 16 | `--space-6`, `--space-8` / `--space-4` |
| Column | 1160 wide, x 32 to 1192 | 358 | `max-width: 1224px` with padding |
| Left column | 260, gap 40 | Full width, above | `grid: 260px minmax(0,1fr)`, 40px |
| Rows | 860 wide, from x 332 | 358 | |
| Title to button | 12 | Button at right edge | `--space-3` |
| Title row to first line | 20 | 12 | `--space-5` / `--space-3` |
| Line between groups | 1 px, whole column | Same | `--border` |
| Line between rows | 1 px, rows only | Same | `--hairline`, none after the last |
| Space above and below a group | 24 | 24 | `--space-6` |
| Heading, help | 14/20, 12/16, gap 2 | Same | `--type-heading-14`, `--type-caption-12`, `--space-0-5` |
| Help to "Applies to" | 16 | 16 | `--space-4` |
| "Applies to" to rows | Side by side | 8 | `--space-2` |
| "Applies to" | 200 x 32 | 200 x 44 | `Select` `md` / `touch` |
| Number, switch, address row | At least 60 | At least 60, grows with text | `min-height: 60px`, 12 top and bottom (`--space-3`) |
| Name, row help | 13/18 strong, 12/16, gap 2 | Same | `--type-label-13-strong`, `--type-caption-12` |
| Role row | 52 | 78, own value 94 | `min-height: 52px`, 8 top and bottom / `--space-3` |
| Bar of an own value | 3 wide, whole row, `--accent-ink` | Same | `box-shadow: inset 3px 0` |
| Role row inset | 12 left | 12 left | `--space-3` |
| Role columns | 104, 243, 92, 292, button. Gap 12 | Name, then logo, model, effort, then source, one below the other. Button right, centred | `104px minmax(0,5fr) 92px minmax(0,6fr) auto` |
| Number field | 64 x 32, text right | 72 x 44 | |
| Switch | 28 x 16, word 8 before it | 44 x 24 | `Switch` `md` / `touch` |
| Buttons in rows | 28 high | 44 high | `Button` `sm` / `touch` |
| Add row | 12 above and below button | Same | `--space-3` |

Line under a row: text left, buttons right, wraps. On a phone buttons drop below the text, at the right, as in `A2`.

| Width | Layout |
| --- | --- |
| From 1224 px | As 1440 |
| 960 to 1223 px | Same, right column shrinks to 596 |
| 640 to 959 px | Head above rows as on the phone. Rows, role columns and controls as on the desktop. Narrowest right column of a role row would be under 600 px otherwise |
| Below 640 px | Phone, `useMobile()` |

Touch (R8.2): `.px-toggle::before` with `inset: -10px 0` makes 44 x 44, drawn size stays. `.px-check` gets `min-height: 44px`. All else uses `touch` sizes.

No sideways scroll (R8.1): all grid columns `minmax(0, …)`, `overflow-wrap: anywhere` on address, reason, model, link and dialog title, buttons wrap, `Select` cuts with an ellipsis.

## Markup and names

| Element | Role, name, description |
| --- | --- |
| Group | `<section aria-labelledby>` with `<h2 tabindex="-1">`. `aria-busy` while loading. Rows in `<ul>` / `<li>` |
| Number | `<input inputmode="numeric">`, name from `<label for>` = row name. `aria-describedby` = help, plus line when there is one. `aria-invalid` on range error and failure |
| Switch | `<button role="switch">`, `aria-labelledby` name, `aria-describedby` help. Name is a `<span>`, so a press on the text changes nothing. Visible On/Off `aria-hidden`, state is heard once |
| Mark "Saving…", "✓ Saved" | `aria-hidden`. Heard through the polite region |
| Polite region | One per number and switch row, always mounted: `<span class="px-sr-only" role="status" aria-live="polite">`. "In-progress limit: Saving…", "…: Saved", "…: Not saved. Press Enter or Save. 1 to 99." Empty otherwise. Same text while typing on, so announced once |
| Error line | `<p role="alert">` with hidden prefix "In-progress limit: ". Not in the polite region |
| Role row | Name. Visible logo, short model, effort `aria-hidden`. Hidden text "Claude, claude-opus-5-5, effort high", then source and default as visible text. Tooltip: `title` with agent name and exact id |
| Address row | Plain text |
| Pairing link, QR code | As today, QR code `role="img"` |
| Lock row | Icon `aria-hidden`, sentence as text |

Button names (visible word first): "Save in-progress limit", "Cancel in-progress limit", "Try again in-progress limit", "Retry in-progress limit", same for the others. "Change QA agent". "Pair a device with 192.0.2.10", "Remove 192.0.2.10", "Copy link for …", "New link for …", "Close link for …". "Add an address", "Add address", "Cancel adding an address".

Not by colour alone: own value has bar and text, error has text, switch has knob and word.

## Focus

| After | Focus | How |
| --- | --- | --- |
| Save, Enter, Cancel, Escape, Try again of a number | Field | Direct call in the handler, field is always there |
| Try again of a switch | Switch | Same |
| Agent dialog closes | Row's "Change" | `Group.focus` |
| "Add an address" | Address field | `Group.focus` `.px-select` |
| Add done, Cancel, Escape of the form, address removed | "Add an address" | `Group.focus` `[data-add]` |
| Removal cancelled | That "Remove" | `Group.focus` `[data-remove="…"]` |
| Close of the pairing block | That "Pair a device" | `Group.focus` `[data-pair="…"]` |
| Control gone or off in another way | Target, else heading of the group | `Group.focus` fallback, `MutationObserver` guard |

Set explicitly, not left to the dialog's restore: Safari does not focus a clicked button, and the opener may be gone.

Visible mark: switch and checkbox have only a ring of 18 to 25 % accent. On this page they get `outline: 2px solid var(--accent-ink)`, offset 2 px.

## Colours

Calculated from `ui/tokens.css`. `--canvas` = page, `--surface` = field and dialog.

| What | Colour on background | Light | Dark | Needs |
| --- | --- | --- | --- | --- |
| Edge of field, select, checkbox | `--ink-3` on `--canvas` | 3.62 | 4.71 | 3 |
| Same, inside and in the dialog | `--ink-3` on `--surface` | 3.92 | 4.34 | 3 |
| Switch off | `--ink-3` on `--canvas` | 3.62 | 4.71 | 3 |
| Knob, off | `--on-solid` on `--ink-3` | 3.92 | 4.13 | 3 |
| Switch on | `--accent-solid` on `--canvas` | 6.27 | 3.76 | 3 |
| Knob, on | `--on-solid` on `--accent-solid` | 6.79 | 5.17 | 3 |
| Effort bars | `--ink-2` on `--canvas` | 6.93 | 8.16 | 3 |
| Edge of a changed field, bar, "Set for …" | `--accent-ink` on `--canvas` | 6.27 | 8.38 | 4.5 |
| Names, values | `--ink` on `--canvas` | 16.59 | 16.60 | 4.5 |
| Help, source, default | `--ink-2` on `--canvas` | 6.93 | 8.16 | 4.5 |
| "Saved" | `--positive-600` on `--canvas` | 4.92 | 8.78 | 4.5 |
| Errors | `--negative-600` on `--canvas` | 6.03 | 6.85 | 4.5 |
| Errors in the dialog | `--negative-600` on `--surface` | 6.52 | 6.31 | 4.5 |
| "Not encrypted", warning | `--caution-600` on `--canvas` | 5.15 | 9.33 | 4.5 |
| Remove in the confirmation | `--on-solid` on `--negative-solid` | 5.67 | 5.18 | 4.5 |
| Value in a field that is off | `--ink-2` on `--sunken` | 6.57 | 7.07 | Exempt, stays readable (R4.7) |

For comparison, today's `--control` on `--canvas`: 1.42 and 1.79.

Rules, all under `.px-set`:

- Edge: `.px-set :where(.px-field__box, .px-check__box)` → `--ink-3`. `:where` keeps the weight of one class, so today's focus, error, read-only and off edges still win.
- Switch off: `.px-toggle[aria-checked="false"]:enabled` → `--ink-3`. On and disabled → `--ink-3`, as in `A7`.
- Placeholder and helper text in menus: `--ink-2`. Today `--ink-3`, 3.92 light, below 4.5 for text.

No token changes.

## Data and wire changes

None. Two GET routes that exist get their first web caller.

## Error handling

| Case | Result |
| --- | --- |
| Refusal, 4xx, 5xx, 401 on a save | Reason or "Couldn't save.", then value that holds, Try again. 401 also opens today's session dialog |
| `bad-request` on a number | Range error alone, Save off |
| 404 on a switch | "Update pernixd to set the Auto Merge default", no control |
| No answer twice | Own read decides: Saved, kept or lost |
| Connection lost during a save | Same. Result of the save stays in its row, Try again is off until connected. It is the result of a press, not an error caused by being offline, so R4.7 holds |
| Not connected | No load or refresh error is shown, controls off, values and typed number stay |
| Refresh of a switch fails | Nothing, value stays |
| Address removed elsewhere while its confirmation is open | Remove shows pernixd's answer. Cancel puts focus on the heading |
| Dialog code cannot be loaded | Agent: today's message "Couldn't open. Try again.". Remove: same text under the address |

## Size

| File | Lazy part |
| --- | --- |
| `Row.tsx`, `save.ts`, `settings.css`, `SettingsPage`, `NumberSetting`, `Limit`, `CardsPerColumn`, `AutoMergeDefault`, `Network`, `Toggle.tsx`, `toggle.css` | `system/SystemPage.tsx` |
| `RoleDefaults` | `system/RoleDefaults.tsx` |
| `RoleRows` with `AgentDialog` | Shared by `system/RoleDefaults.tsx` and `item/RoleAgents.tsx` |
| `ConfirmDialog` | `item/ConfirmDialog.tsx` |

Scratch build of the branch, gzip bytes. "Limit" = recorded + `SLACK` 1024.

| Part | Recorded | Branch now | Limit | Expected after |
| --- | --- | --- | --- | --- |
| entry | 49837 | 50138 | 50861 | Up to +50 |
| `system/SystemPage.tsx` | 17622 | 18198 | 18646 | 19800 to 20600, **over** |
| `system/RoleDefaults.tsx` | 14754 | 15285 | 15778 | 15800 to 16100, **probably over** |
| `item/RoleAgents.tsx` | 11782 | 12137 | 12806 | +100 to +200 |
| `item/ConfirmDialog.tsx` | 1738 | 2186 | 2762 | +50 |

- Trial with `Switch`, a `Group` stub and role names in `SettingsPage`: `SystemPage` 18976, entry +4, no new entry module, no new preload path. Trial with `EffortIcon`, `modelLabel`, `Avatar` in `RoleDefaults`: +46, same result.
- "Expected after" is an estimate, the rest is measured.
- Build asks the coordinator with real numbers before it changes a line in `SIZES`. No function is cut for size.
- `ENTRY_MODULES` and `ENTRY_PRELOADS` stay as they are. `Radio` stays in the System part through `RepoState`.
- PR reports every row of this table, before and after, against `main` with it_41b769506c.

## Unit tests

Shortest list. No timers, no sleeps. Order of answers is controlled with promises the test resolves.

| File in `web/src/system/` | Change |
| --- | --- |
| `AutoMergeDefault.test.tsx` | One `test.each` over both switches instead of two blocks: one PUT and "Saved", refusal with value kept, 404. Lost reply, three cases: new value stored, old value stored, read fails. **Extended for R3.11 to R3.13:** a read that began before the save answers after it and changes nothing, next tick's read does. Removed: changed text, explain text, toasts |
| `Limit.test.tsx` | First two stay, "Set limit" becomes Save. Third ("Change the value to save") removed |
| `CardsPerColumn.test.tsx` | Both F1 cases and "before the board loads" stay. Case 1 extended: board read older than the save does not bring the old value back. Refusal test without dialog. Removed: focus on heading, dialog wording |
| `RoleDefaults.test.tsx` | Same two tests, `save` taken from `AgentDialog` |
| `Network.test.tsx` | Opens the form first, Remove through `Confirm`, new texts. No new test |
| `web/src/ui/controls.test.tsx` | Unchanged, covers `Switch` through `Toggle` |

## Integration tests

Playwright against the fake daemon, `web/e2e/`.

| File | Change |
| --- | --- |
| `settings.spec.ts` | Switch instead of radios, row texts instead of toasts. Cards: no dialog. Retry test looks for "Can't load the in-progress limit." **One new test** at 390 px: IPv6 address, long project name, long model id, form and pairing block open: no sideways scroll, every control in `main` has a touch area of 44 x 44 |
| `limit.spec.ts` | Range test stays. D10 becomes: typing sends nothing, Enter sends one PUT, second Enter during `fake.hold` sends none, "Saved", focus in the field. Refusals show in the row. Offline keeps the typed number and shows "Reconnect to save." once |
| `listen.spec.ts` | Form behind its button, Escape with open menu closes only the menu. Remove: Cancel sends nothing and returns focus, Remove sends DELETE and focuses "Add an address" |
| `role-agents.spec.ts` | Settings parts: new row texts, "Use default" instead of Clear, reason in the dialog. **Item parts unchanged**, they prove NG5 |
| `system.spec.ts:443-480` | Three tests: new names, refresh error in the row |
| `a11y.spec.ts` | `/settings` view: card selector `.px-set .px-field__box` (dark test needs an element with a background), limit steps without dialog. Polite text "In-progress limit: Saved" once. `settings.css` joins the list of files with colour tokens only |
| `axe.spec.ts` | Two card tests (Auto Merge, Auto Approve) removed, page scan covers them. Network scan opens the form. Agent dialog scan stays |
| `nested.spec.ts:283`, `board.spec.ts:94`, `remote.spec.ts:71` | New names, no limit dialog |
| `nav.spec.ts:419` | Removed, its behaviour goes (F8) |

By hand or by the test cases, not automated: look against the picture at three widths, "Saved" going away, screen reader output.

## Requirement to design

| Requirement | Met by |
| --- | --- |
| R1.1, R1.2, R1.3 | [Layout](#layout), `Group` |
| R1.4 | Title row and connection, Layout |
| R1.5 | Texts in the component sections, count in Agents group |
| R2.1, R2.2 | `Row`, `Switch`, Markup |
| R2.3, R2.5 | `mark`, `SAVED_MS`, no toast in `useSave` |
| R2.4 | `Line` inside its own `Row`, one `useSave` per row |
| R3.1 to R3.6 | `useSave`, Number row, Switch row |
| R3.7 | Same PUT, value after a save |
| R3.8 to R3.10 | `useSave` steps 4, 5, 2, text of `failed` |
| R3.11 to R3.13 | Switch row, read table |
| R4.1 | Grey values in each group, Agents frame. Address rows without a name until `desk` is known |
| R4.2, R4.5, R4.6 | Limit row, Switch row, Agents and Network tables, banner removed |
| R4.3 | Agents frame |
| R4.4 | Limit row, `refused`, Network "Read fails" |
| R4.7 to R4.9 | Title row and connection, Number table, Error handling |
| R5.1, R5.2, R5.7, R5.8 | Agents group, role row in Layout and Markup |
| R5.3 to R5.6 | `AgentDialog` |
| R6.1 to R6.7 | Network group |
| R7.1 to R7.4 | Focus, Escape in the form |
| R7.5 to R7.7 | Markup and names |
| R8.1, R8.2 | Layout, last two paragraphs |
| R8.3, R8.4 | Colours |
| R8.5 | `.px-set` scope, `RoleRows` and `system.css` in Files |
| R8.6 | Size |

## Open questions

None. Size lines need the coordinator's word during the build, see [Size](#size).

## Changelog

- 2026-12-20: first version.
