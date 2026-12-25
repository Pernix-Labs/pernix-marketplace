---
status: approved
createdAt: 2026-12-24T14:01:01Z
updatedAt: 2026-12-24T14:40:00Z
approvedAt: 2026-12-24T14:50:00Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Keyboard shortcuts for New item and the nav, configurable in Settings

**Spec ID:** 2026-12-24-keyboard-shortcuts
**Requirements:** [requirements.md](./requirements.md)

## Overview

One new entry module `web/src/shell/keys.ts`, kept to what every page needs: defaults, refused list (R6.2 read check), reading stored choices (`localStorage` `pernix.shortcuts`), key matching, hint and `aria-keyshortcuts` labels, one document `keydown`/`keyup` listener installed by `ShellView`, hint switch. Hints = pure CSS: controls carry `data-key="<label>"` + `aria-keyshortcuts`; holding `Mod` sets `data-keys` on `<html>`, CSS draws `::after` over each `[data-key]:not(:disabled)`. No hint DOM, no portal. Recorder, its texts, Settings row names and the write path (`setShortcut`) = `web/src/system/Shortcuts.tsx`, imported only by `web/src/system/SettingsPage.tsx`, so it lands in the System chunk (Settings shares it, `web/src/routes.ts:68`), not the entry.

## Decisions

- **D1.** Shortcut value = string `[Alt+][Shift+]<code>`, `Mod` implied, `<code>` ∈ `KeyA`–`KeyZ`, `Digit0`–`Digit9`, `Enter`. Regex `/^(Alt\+)?(Shift\+)?(Key[A-Z]|Digit\d|Enter)$/` plus "has `+`" = R3.1. Equality = string equality: match, "taken", refused list all reduce to `===` / `includes`.
- **D2.** Modal guard = `document.querySelector(".px-header")?.closest("[inert]")`. Every modal inerts siblings up the tree (`web/src/ui/Dialog.tsx:10`); popups (`web/src/ui/onScreen.ts:96`) do not, so menus keep shortcuts. No import of `Dialog.tsx`, no change to it.
- **D3.** Session guard = listener installed only while `!noSession` (`web/src/shell/Shell.tsx:43`). Phone detail pages have no tab bar but a session: shortcuts work there (R2.3 is about no session).
- **D4.** Nav action = `PREFETCH[nav](); navigate(href)` with `href` from `DESTS` (`web/src/shell/TabBar.tsx:9`), same call as top bar `follow` (`web/src/shell/TopBar.tsx:21`). Leave guard (R2.7) and `/board` stored query come free from `navigate` (`web/src/router.ts:73`).
- **D5.** New item action = `openMessage("new-item")` gated on `ready` (`s.conn === "ready"`), the same flag that disables both header controls (F2). Board empty state's `writable` stays its own button rule (R1.2 names header controls only).
- **D6.** Recorder keeps listening after every refusal (R5.3–R5.5) until a valid press, Escape, Tab or blur. Tab/blur cancel like Escape, so focus is never trapped.
- **D7.** `isMac()` moves out of `submitKey` into an export of `web/src/ui/media.ts` (`web/src/ui/media.ts:26`), read per call, so tests stub `navigator.platform` without module reloads. `submitKey` uses it; behaviour unchanged.

## Code reuse

- **`store` / `useStore`** (`web/src/store.ts:5`): `shortcuts: Store<Record<Action, string>>`, `recording: Store<boolean>`. Labels and `aria-keyshortcuts` re-render on change (R5.6).
- **Theme storage pattern** (`web/src/theme.ts:11`): `try`/`catch` around `localStorage`, in-memory store as fallback (R6.3).
- **`DESTS`** (`web/src/shell/TabBar.tsx:9`), **`PREFETCH`**, **`Nav`** (`web/src/routes.ts:26`): `Action = "new-item" | Nav`; table order = `["new-item", ...DESTS.map(d => d.nav)]`.
- **`navigate`** (`web/src/router.ts:73`), **`openMessage`** (`web/src/form/lazy.tsx:20`): action targets.
- **`submitKey` IME check** (`web/src/ui/media.ts:29`): same `isComposing || keyCode === 229` test in `combo`.
- **`submitKey` Shift/Alt return** (`web/src/ui/media.ts:26`), **markdown B/I Shift/Alt return** (`web/src/editor/MarkdownEditor.tsx:274`): already satisfy R2.8; exact-modifier match in `combo` covers the other direction. No change.
- **`.px-tip` look** (`web/src/ui/link.css:21`): hint uses same `var(--ink)` on `var(--surface)`, `--type-label-13`, `--r-sm`; that pair already passes AA in both themes (R4.7).
- **`.px-fb-kbd`** (`web/src/board/filterbar.css:39`, entry CSS): style of the shortcut label in Settings rows.
- **`Group`, `Row`, `Line`** (`web/src/system/Row.tsx:6`): section, rows, `role="alert"` messages, `role="status"` say (R5.9).
- **`Button`** (`web/src/ui/Button.tsx`), **`IconButton`**: already spread `...rest`, so `data-key` / `aria-keyshortcuts` pass through.

## Components and interfaces

### `web/src/shell/keys.ts` (new, entry)

- **Purpose:** shortcut state, read path and the global listener. Nothing only Settings uses (ruling Q1).
- **Interfaces:**
  - `type Action = "new-item" | Nav`; `ACTIONS: Action[]` (table order).
  - `defaults(): Record<Action, string>`: `new-item` → `Shift+Enter`; nav n → `Alt+Digit<n>` (macOS) or `Shift+Digit<n>` (else).
  - `refused(): string[]`: `Shift+KeyN|KeyT|KeyW|KeyP|KeyQ`; macOS adds `Shift+Digit3|4|5`, `Alt+Digit8` (R5.5). In the entry because `read()` needs it for R6.2 (coordinator msg_46d2c9814d28).
  - `valid(c)`: D1 regex.
  - `read(): Record<Action, string>`: parse `pernix.shortcuts`; drop entries not string, not `valid`, in `refused`; then any override equal to another action's value falls back to default, repeated until stable (≤ 6 passes). Never throws (R6.2).
  - `KEY = "pernix.shortcuts"`; `shortcuts`, `recording` stores. No write function here.
  - `combo(e): string | null`: null when IME, wrong `Mod` (macOS `metaKey && !ctrlKey`, else `ctrlKey && !metaKey`), or non-macOS `getModifierState("AltGraph")`; `NumpadEnter` → `Enter`; else `[Alt+][Shift+]e.code` (R2.5, R2.6, R3.2, R3.3). `Numpad1` passes through as `Numpad1` and so matches nothing.
  - `label(c)`: macOS `⌥⇧⌘` order + key (`↩` for Enter); else `Ctrl+[Alt+][Shift+]<key>` (R3.4). Needed by hints; Settings reuses it.
  - `useKeys(): (a: Action) => { "aria-keyshortcuts": string; "data-key": string }`: one `useStore` per component, callable in a `map`. ARIA form `Meta|Control+[Alt+][Shift+]<B|1|Enter>` (R3.5).
  - `useShortcuts(on: boolean, ready: boolean)`: installs listeners while `on` (D3). Called once in `ShellView`.
  - Module-level `storage` listener: `e.key === "pernix.shortcuts"` → `shortcuts.set(read())` (R6.4).

```mermaid
flowchart TD
  K[document keydown] --> M{key is Mod?}
  M -- yes --> H{no Shift/Alt, not repeat,<br/>not recording, header not inert}
  H -- yes --> T[start 500 ms timer → set html data-keys]
  M -- no --> S{Shift or Alt?}
  S -- "no, or Alt with AltGraph" --> X[clear timer, hide hints]
  S -- yes --> G
  X --> G{defaultPrevented, recording,<br/>header inert?}
  G -- yes --> Z[ignore]
  G -- no --> C["combo(e) in shortcuts?"]
  C -- no --> Z
  C -- yes --> P[preventDefault]
  P --> R{repeat?}
  R -- yes --> Z
  R -- no --> A{action}
  A -- new-item --> N["ready ? openMessage('new-item')"]
  A -- nav --> V["PREFETCH[nav](); navigate(href)"]
  U[keyup Mod / window blur / visibilitychange hidden] --> X
```

### Call sites (entry, edits)

- `web/src/shell/Shell.tsx`: `useShortcuts(!noSession, ready)`.
- `web/src/ui/NavItem.tsx`: new optional prop `keys` spread on `<a>`.
- `web/src/shell/TopBar.tsx`: `const k = useKeys()`; `keys={k(d.nav)}` on each `NavItem`; `{...k("new-item")}` on New item `Button`.
- `web/src/shell/TabBar.tsx`: `{...k(d.nav)}` on each `Link`.
- `web/src/shell/MobileHeader.tsx`: `{...k("new-item")}` on the root-variant New item `IconButton` (R4.6: no phone-only code).
- `web/src/board/BoardPage.tsx:512`: `{...k("new-item")}` on empty-state New item `Button` (R3.5, R4.1).
- `web/src/ui/media.ts`: `isMac()` export (D7).
- `web/src/shell/shell.css`: hint rule:
  - `:root[data-keys] [data-key]:not(:disabled) { position: relative }` (no offsets: no layout move).
  - `::after { content: attr(data-key); content: attr(data-key) / ""; position: absolute; top: calc(100% - 6px); left: 50%; transform: translateX(-50%); font: var(--type-micro-11); pointer-events: none; z-index: 50; … }`. Second `content` hides text from assistive tech (R4.5); a browser without alt-text syntax keeps the first, and `aria-keyshortcuts` still carries the shortcut. Anchored on the control's lower edge, overlapping it by 6 px, so the control's name stays readable and nothing clips it. `Ctrl+Shift+<n>` is wider than an icon-only entry, so below 960 px every second top bar entry puts its hint on its top edge; on the phone tab bar (lower edge = screen edge) even tabs use the top edge and odd tabs sit over their icon. No two hints overlap.

### `web/src/system/Shortcuts.tsx` (new, System chunk)

- **Purpose:** `Group id="px-set-keys" title="Keyboard shortcuts"`, inserted after the Board group (`web/src/system/SettingsPage.tsx:210`). One `Row` per action: name, `<kbd class="px-fb-kbd">` label, Change, Reset.
- **Interfaces:** `export function Shortcuts()`. No props: no daemon state, works offline and read-only (R5.8).
- **Owns (moved out of the entry, ruling Q1):** `setShortcut(a, c)`: set `shortcuts`, write only non-default entries to `KEY`, `catch {}` on write (R6.1, R6.3). Row names (`New item` + `DESTS` labels). Every recorder text: "Press the new shortcut", both R5.3 texts, "Taken by <action>.", "The browser keeps this shortcut."
- **Recorder:** Change click → `recording.set(true)`, row `say` = "Press the new shortcut". `onKeyDown` on the focused Change button, `preventDefault` on every key but Tab:
  - modifier key alone → wait.
  - Escape → cancel. Tab or `blur` → cancel (D6).
  - `combo(e)` null or not `valid` → R5.3 text, per `isMac()`.
  - in `refused()` → "The browser keeps this shortcut."
  - equal to another action's value → "Taken by <action name>."
  - else `setShortcut`, stop listening, focus stays on Change (R5.2, R5.6).
  - every stop → `recording.set(false)`; unmount also resets it.
- **Reset:** `setShortcut(a, defaults()[a])`; `disabled` while equal to default (R5.7).

## Data and wire changes

- `localStorage["pernix.shortcuts"]` = JSON object `{ [Action]: "<D1 string>" }`, non-default entries only. Per browser, per origin.
- No daemon, API, model or CLI change.

## Size

Ruled (Q1): raise the entry line to the measured number in the same PR; hard cap +2,000 B entry growth without asking again.

- Base: entry 52,059 B gzip, measured on main after #243 (+352 B of slack; the recorded line still reads 51,707). Worker merges `origin/main` before measuring and measures against it.
- Draft of `keys.ts` (first version, recorder texts and `setShortcut` still in it) = 1,550 B gzip -9 alone; hint CSS = 262 B alone. Bundle gzip shares the dictionary, so marginal cost is lower; moving the write path and texts out takes ~150–250 B more off.

| Part | Base | Expected growth | Limit |
| --- | --- | --- | --- |
| entry | 52,059 (measured after #243) | +1,000 to +1,400 B (`keys.ts` ~0.9–1.2 KB, CSS ~0.2 KB, call sites ~0.1 KB) | +2,000 B hard cap; over it, stop and ask the foreman |
| `src/system/SystemPage.tsx` (Settings route) | 21,516 | +800 to +1,100 B | 1,024 B slack; if the build names it, raise its line in the same PR |

- One new `ENTRY_MODULES` line, `src/shell/keys.ts` (approved, ruling Q1). No new preload path, no new `import()` pair, no new lazy group.
- PR body names: base 52,059 B after #243, `origin/main` merged before measuring, measured entry and System numbers, the raised lines.

## Overlap with parallel items

- `web/src/ui/Dialog.tsx`: untouched (D2 reads `inert`, imports nothing).
- `web/src/board/board.css`: untouched (hint CSS in `web/src/shell/shell.css`).
- `web/src/item/`: untouched.
- `web/src/board/BoardPage.tsx`: unavoidable, R3.5/R4.1 need the empty-state button. Two lines: one import, one spread at `:512`. PR #246 (it_12c8ad0693) also changes this file, at hunks `:361`–`:393` and none near the imports or `:512`, so git merges both without conflict. Whoever lands second rebases.

## Error handling

| Case | Result |
| --- | --- |
| `pernix.shortcuts` missing, not JSON, not an object | all defaults |
| stored entry not a string, bad shape, refused, unknown action | that action's default |
| stored entry duplicates another action | that action's default (R6.2) |
| `localStorage` throws on read or write | defaults; choices live in the store for the page (R6.3) |
| AltGr press on Windows/Linux (`AltGraph` true) | `combo` null, no shortcut; hint timer cleared |
| IME composition | `combo` null |
| another handler already `preventDefault`ed | ignored |
| reserved key pressed (browser takes it) | page never sees it; recorder cannot record it, `read()` refuses it if stored |
| modal open, recording, no session | no action, no hint |
| New item shortcut while `!ready` | `preventDefault`, no dialog (R1.3) |
| Shortcuts row unmounts mid-recording | `recording` reset to false |

## Unit tests

Ruling pe_1ddfadf6eb: one test per rule, no more. Fake timers for the 500 ms hold, no wall clock.

- `web/src/shell/keys.test.ts`:
  - `combo`: macOS and Windows stubs of `navigator.platform`; Ctrl not as Cmd on macOS, Meta not as Ctrl elsewhere; extra modifier no match; AltGraph null; IME null; `NumpadEnter` = `Enter`; `Numpad1` ≠ `Digit1`; `code` used, not `key` (Option+1 gives `key` `¡`).
  - `label` and `aria-keyshortcuts` strings for `Shift+Enter`, `Alt+Digit1`, `Shift+Digit1` on both systems.
  - `read`: bad JSON, refused entry, duplicate entry, bad shape → defaults; valid override kept.
  - listener: keydown in an `<input>` runs nav action; header inert → ignored; `repeat` → no second action; New item while `!ready` ignored; hold `Mod` 500 ms shows `data-keys`, keyup/blur hides, `Mod` then `C` before 500 ms never shows; `storage` event switches the shortcut.

## Integration tests

- `web/src/system/Shortcuts.test.tsx`: Change → valid press saves (storage holds only non-defaults) and shows label; taken, refused, bad-shape messages in `role="alert"`; Escape keeps old value, focus on Change; Reset disabled at default, restores default.
- `web/src/shell/shell.test.tsx` (extend): `aria-keyshortcuts` on the 5 nav entries and New item; nav shortcut with an armed leave guard opens "Discard changes?" and keeps the route.

## Manual checks per browser

Workers and QA run headless (constraint). Human tries each key in each browser with Pernix focused, once with focus in board search. Expected: action runs, browser does nothing else. Hold `Mod` 0.5 s: hints show.

| System, browsers | Keys to press |
| --- | --- |
| macOS: Chrome, Safari, Firefox | `⇧⌘↩` New item; `⌥⌘1` Board; `⌥⌘2` Needs you; `⌥⌘3` Projects; `⌥⌘4` System; `⌥⌘5` Settings. In Settings: Change, press `⇧⌘N` → refused or never seen; press `⇧⌘B` → saved, works. Safari: `⌥⌘1`–`⌥⌘5` must not open a Favorites bar item. |
| Windows: Chrome, Edge, Firefox | `Ctrl+Shift+Enter`; `Ctrl+Shift+1` to `Ctrl+Shift+5`. German layout: `AltGr+7` in search types `{`, runs nothing. Settings: Change, press `Ctrl+Alt+B` → saved, works. |
| Linux: Chrome, Firefox | `Ctrl+Shift+Enter`; `Ctrl+Shift+1` to `Ctrl+Shift+5`. With Ctrl+Shift as layout switch, note which are lost. |

## Open questions

1. **Q1.** Ruled O1 (foreman): new entry module `src/shell/keys.ts`, entry line raised to the measured number in the same PR, hard cap +2,000 B; the listener runs on every page and functionality is never traded for size. Only what the entry needs stays there (refused list included, for R6.2).

## Changelog

- 2026-12-24: first draft.
- 2026-12-24: Q1 ruled O1; Size rebased on 52,059 B after #243 with +2,000 B cap; `setShortcut`, recorder texts and row names moved to `web/src/system/Shortcuts.tsx`.
