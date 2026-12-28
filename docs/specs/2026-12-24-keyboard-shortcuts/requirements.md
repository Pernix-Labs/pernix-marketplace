---
status: approved
createdAt: 2026-12-24T00:00:00Z
updatedAt: 2026-12-24T14:00:00Z
approvedAt: 2026-12-24T14:10:00Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Keyboard shortcuts for New item and the nav, configurable in Settings

**Spec ID:** 2026-12-24-keyboard-shortcuts

## Introduction

Item it_6854bc2ffe. Human (ms_c8eac777e4) wants keyboard shortcuts for New item and every main nav entry, a Settings section to change them, Cmd on macOS and Ctrl on Windows/Linux, and hints over shortcut-bearing elements while Cmd/Ctrl is held. Human's example Cmd/Ctrl+Shift+N never reaches the page, so New item takes `Mod+Shift+Enter` (Q1 ruling). Human asked nav shortcuts numbered in UI order (th_30ea8c9db9).

## Facts

- **F1.** Main nav = 5 entries, same list on desktop top bar and phone tab bar: Board `/board`, Needs you `/needs-you`, Projects `/projects`, System `/system`, Settings `/settings` (`web/src/shell/TabBar.tsx:9`, used by `web/src/shell/TopBar.tsx:47`).
- **F2.** New item control exists 3 times, all `openMessage("new-item")`: top bar `Button` (`web/src/shell/TopBar.tsx:65`, disabled while `!ready`), phone header `IconButton` (`web/src/shell/MobileHeader.tsx:47`, disabled while `!ready`), board empty state (`web/src/board/BoardPage.tsx:512`, disabled while `!writable`).
- **F3.** Top bar nav is hidden while no session (`noSession`): bare `TopBar`, phone header `variant: "none"`, no tab bar (`web/src/shell/Shell.tsx:43`, `web/src/shell/Shell.tsx:53`, `web/src/shell/Shell.tsx:83`).
- **F4.** Phone layout = `(max-width: 639.98px)` via `useMobile` (`web/src/ui/media.ts:4`). Tab bar renders only on phone root pages (`web/src/shell/Shell.tsx:101`).
- **F5.** macOS detection already exists: `/Mac|iPhone|iPad/.test(navigator.platform)`, Cmd on Mac, Ctrl elsewhere, for Cmd/Ctrl+Enter submit (`web/src/ui/media.ts:26`).
- **F6.** Typing guard exists: `typing(t)` = contentEditable or inside `input, textarea, select`; `/` focuses board search unless typing (`web/src/board/FilterBar.tsx:46`, `web/src/board/FilterBar.tsx:71`).
- **F7.** Existing in-field shortcuts: Cmd/Ctrl+Enter submit, which already returns on `shiftKey` or `altKey` (`web/src/ui/media.ts:24`), Cmd/Ctrl+B and Cmd/Ctrl+I in markdown editor (`web/src/editor/MarkdownEditor.tsx:274`).
- **F8.** Per-browser preference precedent: theme in `localStorage` key `pernix.theme` (`web/src/theme.ts:5`). Per-board precedent: cards per column over `/api/settings/cards-per-column` (`web/src/client/settings.ts:19`).
- **F9.** Settings sections are `Group`s: Items, Board, Default agents, Network access, foreman card (`web/src/system/SettingsPage.tsx:210`, `web/src/system/SettingsPage.tsx:215`, `web/src/system/Row.tsx:6`).
- **F10.** Modal dialogs inert everything outside them (`web/src/ui/Dialog.tsx:10`).
- **F12.** Leave guard: while a page has unsaved changes, `navigate` asks the guard first and the page opens "Discard changes?" (`web/src/router.ts:67`, `web/src/router.ts:73`, `web/src/ui/guard.tsx:30`).
- **F11.** Reserved shortcuts, from published sources only (no browser driven):
  - Chrome (macOS, Windows) and Edge (Chromium): `IsReservedCommandOrKey` in `chrome/browser/ui/browser_command_controller.cc` reserves new tab, new window, new incognito window, close tab, close window, restore tab, next/prev tab, exit. Page never sees Cmd/Ctrl+N, Cmd/Ctrl+Shift+N, Cmd/Ctrl+T, Cmd/Ctrl+Shift+T, Cmd/Ctrl+W, Cmd/Ctrl+Shift+W, Ctrl+Tab, Ctrl+Shift+Tab, Cmd+Q, Ctrl+Shift+Q (Linux). Edge: Ctrl+Shift+N = InPrivate window (Microsoft Edge shortcut page).
  - Firefox: keys with `reserved="true"` in `browser/base/content/browser-sets.inc` ignore page `preventDefault`; includes `key_newNavigator` (Accel+N), `key_privatebrowsing` (Accel+Shift+P), new tab, close tab/window, next/prev tab, quit. Accel+Shift+N = `key_undoCloseWindow`, reported reserved (Mozilla bug reports); not confirmed in current source.
  - Safari: no published reserved list. WebKit bug and W3C public-webapps reports: page never sees Cmd+N, Cmd+T, Cmd+W, Cmd+L, Cmd+Q; Apple Safari guide: Cmd+Shift+N = new private window, Cmd+Shift+T reopen tab, Cmd+Shift+[ ] tabs, Cmd+Shift+\ tab overview.
  - macOS system: Cmd+Shift+3, 4, 5 (screenshots), Cmd+Shift+Q (log out) never reach any browser. Cmd+Option+8 toggles Zoom when Accessibility Zoom keys are on.
  - Digit tab switching: Cmd/Ctrl+1 to 8 select tab, 9 last tab, in Chrome, Edge, Firefox (Linux Firefox: Alt+1 to 9), Safari (Apple Safari guide). Not in Chrome `IsReservedCommandOrKey` list; developer reports say page `preventDefault` takes it in Chrome, no published source for Safari or Firefox. Taking it breaks the user's tab keys while Pernix is focused.
  - Digit with Shift: Cmd+Shift+3/4/5 lost on macOS (above). Ctrl+Shift+digit: no binding in Chrome, Edge, Firefox shortcut pages on Windows/Linux; on Linux only lost when the user sets Ctrl+Shift as layout switch (Ubuntu bug 1245473).
  - Digit with Option on macOS: no Chrome or Firefox binding for Cmd+Option+digit found; Safari: Cmd+Option+1 to 9 open Favorites bar items (bookmark guides), not reserved by any published source.
  - Digit with Ctrl+Alt on Windows/Linux: Ctrl+Alt = AltGr on many layouts (German, Polish), AltGr+digit types `²`, `³`, `{`, `[`.
  - French AZERTY: digits need Shift to type; `KeyboardEvent.code` stays `Digit1` either way.

## Goals

- **G1.** Press of a shortcut runs New item or opens a nav entry, in Chrome, Safari, Firefox on macOS, Chrome, Edge, Firefox on Windows, and Chrome, Firefox on Linux.
- **G2.** Settings section changes each shortcut, resets it to default, refuses taken or unreachable shortcuts.
- **G3.** Labels read Cmd (⌘) on macOS, Ctrl on Windows/Linux.
- **G4.** Holding Cmd/Ctrl shows a hint over each visible element with a shortcut; release or window blur hides hints.

## Non-goals

- **NG1.** Shortcuts for other actions (search, move, item tabs). Not asked.
- **NG2.** Board-wide or per-user shortcut storage, CLI command for shortcuts. Shortcuts are a device choice (R6).
- **NG3.** Removing a shortcut (no "none" value). Not asked; reset covers recovery.
- **NG4.** Key sequences (G then B) or single-key shortcuts. Human asked Cmd/Ctrl shortcuts.
- **NG5.** Shortcuts inside Pernix opened as installed app or fullscreen, where browsers free reserved keys. Same rules as a tab.

## Requirements

### Requirement 1: Actions and defaults

Modifier `Mod` = Cmd on macOS, Ctrl on Windows/Linux (F5 detection). Nav defaults are numbered in UI order (F1) and differ per system:

- macOS: `Cmd+Option+<n>` (`⌥⌘1`). Not `Cmd+Shift+<n>`: 3, 4, 5 are macOS screenshots. Not `Cmd+<n>`: steals tab switching.
- Windows/Linux: `Ctrl+Shift+<n>` (`Ctrl+Shift+1`). Not `Ctrl+<n>`: steals tab switching. Not `Ctrl+Alt+<n>`: AltGr.

Defaults:

| Action | macOS | Windows/Linux | Reserved: Chrome mac/win/linux | Safari mac | Firefox mac/win/linux | Edge win | Binding it shadows (not reserved, page may take) |
|---|---|---|---|---|---|---|---|
| New item | `⇧⌘↩` | `Ctrl+Shift+Enter` | no | no | no | no | none on page (Enter binds only in address bar) |
| Board | `⌥⌘1` | `Ctrl+Shift+1` | no | no | no | no | Safari Favorites bar item 1 |
| Needs you | `⌥⌘2` | `Ctrl+Shift+2` | no | no | no | no | Safari Favorites bar item 2 |
| Projects | `⌥⌘3` | `Ctrl+Shift+3` | no | no | no | no | Safari Favorites bar item 3 |
| System | `⌥⌘4` | `Ctrl+Shift+4` | no | no | no | no | Safari Favorites bar item 4 |
| Settings | `⌥⌘5` | `Ctrl+Shift+5` | no | no | no | no | Safari Favorites bar item 5 |

"Reserved" columns from F11 lists. "no" for Safari = absent from Safari reports and Apple guide, not from a reserved list (none published). Linux `Ctrl+Shift+<n>` lost only where the user sets Ctrl+Shift as layout switch (F11).

1. WHEN user presses the shortcut of a nav entry THEN web UI SHALL open that entry exactly as a click on it does (same route, same prefetch).
2. WHEN user presses the New item shortcut AND the top bar or phone header New item control is enabled THEN web UI SHALL run `openMessage("new-item")`.
3. IF the New item control is disabled (F2) THEN web UI SHALL ignore the New item shortcut.
4. WHEN a shortcut runs THEN web UI SHALL call `preventDefault` on the event.
5. WHILE a key repeats from being held (`repeat` true) web UI SHALL not run the action again.
6. WHERE an action has no user choice web UI SHALL use the default from the table.
7. IF a default is reserved in any target browser (F11) THEN it SHALL NOT ship as default.

### Requirement 2: Where shortcuts work and guards

1. WHILE focus is in a text field (`typing(t)` in F6: contentEditable, `input`, `textarea`, `select`) web UI SHALL run shortcuts as elsewhere. Every shortcut carries `Mod` plus `Shift` or `Alt` (R3.1), so it types nothing.
2. WHILE a modal dialog is open (F10), including the New item form, web UI SHALL ignore every shortcut.
3. WHILE the main nav is not rendered (no session, F3) web UI SHALL ignore every shortcut.
4. WHILE the Settings shortcut recorder listens (R5.2) web UI SHALL ignore every shortcut.
5. IF IME composition is active (`isComposing` or `keyCode` 229, as F5 code) THEN web UI SHALL ignore the key.
6. IF on Windows/Linux the key event has `getModifierState("AltGraph")` true THEN web UI SHALL not count it as `Ctrl+Alt` and SHALL not run a shortcut for it.
7. WHEN a nav shortcut is pressed while a leave guard is armed (F12) THEN web UI SHALL go through `navigate` so the guard opens "Discard changes?" exactly as a click on the nav entry does; unsent text SHALL stay until the user picks Discard.
8. WHEN the New item shortcut (`Mod+Shift+Enter`) is pressed in a text field THEN the field's `Mod+Enter` submit (F7) SHALL not run. WHEN `Mod+Enter` is pressed THEN the New item shortcut SHALL not run.

### Requirement 3: Key matching and labels

1. A shortcut SHALL be `Mod` plus `Shift` and/or `Alt` (Option) plus exactly one letter A–Z, digit 0–9 or `Enter`.
2. WHEN a key event has `Mod` and exactly the stored extra modifiers and the stored key THEN web UI SHALL treat it as a match. Extra or missing modifiers SHALL not match. On macOS Ctrl SHALL not stand in for Cmd, on Windows/Linux Meta SHALL not stand in for Ctrl.
3. Key SHALL match by physical key (`KeyboardEvent.code`, `KeyB`, `Digit1`, `Enter`/`NumpadEnter`), so a non-Latin layout (Greek), AZERTY (digits under Shift) and Option on macOS (Option+digit types a character, changes `key`) still match. Top-row digits only: `Numpad1` SHALL not match `Digit1`.
4. On macOS labels SHALL use symbols in macOS order, ⌥⇧⌘ then key (`⇧⌘B`). On Windows/Linux labels SHALL read `Ctrl+Shift+B`, `Ctrl+Alt+B`.
5. Each control with a shortcut SHALL carry `aria-keyshortcuts` with the current shortcut (`Meta+Shift+B` on macOS, `Control+Shift+B` elsewhere).

### Requirement 4: Hint overlay

1. WHEN user holds `Mod` alone (no other key down) for 500 ms THEN web UI SHALL show a hint with the shortcut label over each visible, enabled control that has a shortcut: every nav entry in top bar or tab bar, every New item control (F2).
2. WHEN user releases `Mod`, presses any non-modifier key, the window loses focus (`blur`), or the page becomes hidden (`visibilitychange`) THEN web UI SHALL hide all hints.
3. Pressing `Shift` or `Alt` while `Mod` is held SHALL keep hints shown.
4. WHILE focus is in a text field, web UI SHALL show hints as elsewhere. WHILE R2.2–R2.4 hold (modal dialog, no session, recorder), web UI SHALL not show hints. Holding `Mod` for copy or paste SHALL not flash hints: the other key hides them (R4.2) before 500 ms pass (R4.1).
5. Hints SHALL not take pointer events, not move layout, and be `aria-hidden` (R3.5 carries the shortcut to assistive tech).
6. Hints SHALL show on phone layout (F4) the same way when a hardware keyboard sends `Mod`: over tab bar entries and phone header New item. A phone without keyboard never sends `Mod`, so no phone-specific code SHALL be added.
7. Hint text SHALL meet WCAG AA contrast in light and dark theme.

### Requirement 5: Settings section

1. Settings page SHALL have a new `Group` "Keyboard shortcuts" (id `px-set-keys`) after "Board", one row per action in table order (R1): action name, current shortcut label, Change, Reset. Shown on all layouts.
   - Note 2026-12-28 (it_64b3da15c9): the phone layout (below 640 px) does not show this section, human, 2026-12-28: "Hide the keyboard shortcuts section from mobile (UI only)." The shortcuts, hints and saved choices work as before on the phone. Wider layouts keep the section as written above.
2. WHEN user activates Change THEN row SHALL listen for the next key press and show "Press the new shortcut". Escape SHALL cancel and keep the old shortcut. Focus SHALL return to Change.
3. WHEN pressed shortcut breaks R3.1 THEN row SHALL keep listening and say "Use Cmd and Shift or Option with a letter, number or Return." (macOS) or "Use Ctrl and Shift or Alt with a letter, number or Enter." (Windows/Linux).
4. IF pressed shortcut belongs to another action THEN row SHALL refuse it, keep the old one, and say "Taken by <action>."
5. IF pressed shortcut is in the refused list THEN row SHALL refuse it and say "The browser keeps this shortcut." Refused list: every F11 combo expressible under R3.1: all systems `Mod+Shift+N`, `Mod+Shift+T`, `Mod+Shift+W`, `Mod+Shift+P`, `Mod+Shift+Q`; macOS `Cmd+Shift+3`, `Cmd+Shift+4`, `Cmd+Shift+5`, `Cmd+Option+8`. Ctrl+Alt combos stay allowed on Windows/Linux; AltGr presses never count as Ctrl+Alt (R2.6).
6. WHEN a valid shortcut is pressed THEN row SHALL save it at once (no Save button), show it, and every hint and `aria-keyshortcuts` SHALL use it with no reload.
7. Reset SHALL restore the default, and SHALL be disabled while the shortcut equals the default.
8. Section SHALL work while offline or read-only: it writes no daemon state.
9. Messages SHALL be announced to screen readers (`role="alert"` or live region) and SHALL not expose internal switch state (ruling pe_8457194c34).
10. IF the default belongs to another action THEN Reset SHALL refuse, keep both shortcuts, keep focus on Reset, and say "Taken by <action>."

### Requirement 6: Storage

1. Choices SHALL be stored per browser in `localStorage` key `pernix.shortcuts`, like theme (F8). Only actions that differ from default SHALL be stored.
2. IF stored value is missing, unreadable, not valid JSON, breaks R3.1, is in the refused list, or duplicates another action THEN web UI SHALL use the default for that action and SHALL not throw.
3. IF `localStorage` is unavailable THEN shortcuts SHALL work with defaults and Change SHALL keep the choice for the open page only.
4. WHEN another tab of the same browser changes a choice (`storage` event) THEN this tab SHALL use the new choice.

## Constraints

- Web only (`web/src`). No daemon, model, API or CLI change.
- No new dependency. No new import in the entry static graph or new entry preload path without asking the coordinator with numbers (standards, size rule).
- One document-level keydown listener for all shortcuts, guarded as R2.
- Tests: no wall-clock waits; the 500 ms hold uses fake timers. No more tests than needed (ruling pe_1ddfadf6eb).
- Per-browser reachability (R1 table) is checked from published lists only; Safari has none, so Safari cells rest on WebKit/W3C reports and Apple's guide. Workers and QA run headless and cannot press real browser shortcuts; the human checks reachability by hand.

## Rulings

- **Q1.** New item default `Mod+Shift+Enter`; R3.1 also allows Enter (human, th_30ea8c9db9: `Mod+Shift+N` is reserved in all browsers).

## Changelog

- 2026-12-24: first draft.
- 2026-12-24: Q1 ruled (New item `Mod+Shift+Enter`); nav defaults numbered in UI order per human, `⌥⌘<n>` on macOS, `Ctrl+Shift+<n>` on Windows/Linux; Linux added as target; refused list adds `Cmd+Option+8`.
- 2026-12-24: shortcuts and hints now work in text fields (foreman notes #1, #2); added AltGr, leave-guard and submit guards R2.6–R2.8.
- 2026-12-28 (it_64b3da15c9): R5.1 dated note added; the phone layout hides the Keyboard shortcuts section.
