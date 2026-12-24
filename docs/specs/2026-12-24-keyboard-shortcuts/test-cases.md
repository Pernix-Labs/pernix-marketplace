---
status: approved
createdAt: 2026-12-24T14:06:11Z
updatedAt: 2026-12-24T14:06:11Z
approvedAt: 2026-12-24T15:40:00Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Keyboard shortcuts for New item and the nav, configurable in Settings

**Spec ID:** 2026-12-24-keyboard-shortcuts

## Preconditions

- Playwright headless Chromium, fake server (`web/e2e/fake`), pattern of `web/e2e/nav.spec.ts` and `web/e2e/settings.spec.ts`. New file `web/e2e/keys.spec.ts`. Session posted (`/api/session` with `fake.issueToken()`), board `boardOf(3)`, connection ready.
- Two platform runs per case unless marked: `mac` = `page.addInitScript` defines `navigator.platform` `"MacIntel"`, `Mod` = `Meta`, extra = `Alt`; `win` = `"Win32"`, `Mod` = `Control`, extra = `Shift`. Default nav key n = `Mod+<extra>+Digit<n>`, New item = `Mod+Shift+Enter`.
- Keys via `page.keyboard` only (synthetic CDP events, never a real browser shortcut). `KeyboardEvent` built in `page.evaluate` only where Playwright cannot set a field (`isComposing`, `modifierAltGraph`).
- Hold timer: `page.clock.install()` then `page.clock.runFor(n)`. No `waitForTimeout`, no wall clock.
- Project `desktop` (1440 px) unless marked. `mobile` (393 px) only where named.
- Each case starts with empty `localStorage` unless it sets `pernix.shortcuts` itself.

## Cases

### TC1 Default keys open nav entries and New item

Covers: R1.1, R1.2, R1.4, R1.6, R2.1, R3.2, R3.3

1. On `/board`, for n = 1..5 press nav key n. After each, assert URL = `DESTS[n-1].href`, nav entry `aria-current="page"`, one request of that route's chunk (prefetch) seen.
2. Return to `/board`, focus board search, type `ab`, press nav key 2.
3. On `/board`, press New item key.
4. Close dialog. Add a bubble `keydown` listener on `window` that records `defaultPrevented`, press nav key 3.
5. Press `Control+Alt+Digit1` (mac) / `Meta+Shift+Digit1` (win). Press `Mod+Alt+Shift+Digit1`. Press `Mod+<extra>+Numpad1`.
6. mac only: dispatch `keydown` `code: "Digit1"`, `key: "¡"`, `metaKey`, `altKey`.

Expected: step 1 each route opens as a click does. Step 2 lands on `/needs-you`, search text not changed by the key. Step 3 New item dialog (`h1` "New item") open. Step 4 recorded `defaultPrevented` true. Step 5 no route change, no dialog. Step 6 opens Board.

### TC2 Guards: dialog, not ready, no session, key repeat, IME, AltGr

Covers: R1.3, R1.5, R2.2, R2.3, R2.5, R2.6

1. Open New item dialog with its key. Press nav key 1 and New item key.
2. Close dialog. On `/needs-you` hold nav key 1 down: `keyboard.down` on the digit twice (second has `repeat` true), then up. Count `navigate` calls via `history.length` delta.
3. Set fake offline (pattern of `web/e2e/assign.spec.ts` offline test) so New item button is disabled. Press New item key.
4. Dispatch on `document.activeElement` a `keydown` for nav key 2 with `isComposing: true`, then one with `keyCode: 229`.
5. win only: dispatch `keydown` `code: "Digit7"`, `ctrlKey`, `altKey`, `modifierAltGraph: true`, after storing `pernix.shortcuts` = `{"board":"Alt+Digit7"}` and reload.
6. End sessions with no data (pattern of `web/e2e/session.spec.ts` "card, no dialog"). Press nav key 1 and New item key.

Expected: step 1 dialog stays, route unchanged, one dialog. Step 2 one history entry added. Steps 3-6 no route change and no New item dialog.

### TC3 Shortcut in a text field: submit and leave guard

Covers: R2.7, R2.8

1. Open item thread reply box (pattern of `web/e2e/threads-compose.spec.ts`), type `draft`. Count `POST` thread replies on fake.
2. Press New item key.
3. Close New item dialog. Focus reply box, press `Mod+Enter`.
4. Type more text so the box is unsent. Press nav key 1.
5. In "Discard changes?" pick Cancel. Press nav key 1 again, pick Discard.

Expected: step 2 New item dialog open, zero reply POSTs. Step 3 reply sent once, no New item dialog. Step 4 "Discard changes?" open, route unchanged. Step 5 Cancel keeps route and text; Discard lands on `/board`.

### TC4 Hold Mod shows hints

Covers: R4.1-R4.7, R3.4

1. `page.clock.install()`. On `/board`, `keyboard.down(Mod)`, `runFor(499)`: assert `html` has no `data-keys`. `runFor(1)`.
2. Assert `data-keys` on `html`. Each of 5 nav entries and top bar New item: `::after` content (via `getComputedStyle(el, "::after").content`) = its label (`⌥⌘1`..`⌥⌘5`, `⇧⌘↩` on mac; `Ctrl+Shift+1`..`Ctrl+Shift+5`, `Ctrl+Shift+Enter` on win). `::after` `pointer-events` = `none`. Bounding boxes of nav entries equal before hold. Run `@axe-core/playwright` color-contrast on top bar in light and dark theme (pattern of `web/e2e/axe.spec.ts`).
3. Press and release `Shift` while `Mod` held: hints stay. `keyboard.up(Mod)`: hints gone.
4. Hold `Mod` again 500 ms, fire `window` `blur`: gone. Repeat, set `document.visibilityState` hidden and fire `visibilitychange`: gone.
5. Focus board search, `keyboard.down(Mod)`, `press("KeyC")` at 100 ms, `runFor(1000)`.
6. Focus board search, hold `Mod` 500 ms.
7. Open New item dialog, hold `Mod` 500 ms.
8. Project `mobile`, mac run only: on `/board` hold `Meta` 500 ms.

Expected: steps 1-4 as noted. Step 5 `data-keys` never set. Step 6 hints shown. Step 7 no `data-keys`. Step 8 hints on 5 tab bar entries and phone header New item. Axe reports no contrast violation in either theme.

### TC5 Settings: change, refuse, reset

Covers: R2.4, R3.5, R5.1-R5.10, R6.1

1. Open `/settings`. Assert group "Keyboard shortcuts" (`#px-set-keys`) directly after Board group, rows New item, Board, Needs you, Projects, System, Settings, each with label, Change, Reset (disabled). Repeat on project `mobile`.
2. Board row: click Change. Assert say text "Press the new shortcut". Press nav key 2 (Needs you default). Press `Mod+KeyB` (no extra). Press `Mod+Shift+KeyN`. mac only: press `Meta+Shift+Digit3` and `Meta+Alt+Digit8`. Hold `Mod` 500 ms with `page.clock`.
3. Press Escape.
4. Change again, press `Mod+Shift+KeyB`.
5. Press `Mod+Shift+KeyB` outside recorder. Return to `/settings`. Click Board row Reset. Change New item to `Mod+Shift+KeyA`, change Board to `Mod+Shift+Enter`, click New item Reset. Click Board Reset, then New item Reset.
6. Set fake offline. Change Board row, press `Mod+Shift+KeyB`.

Expected: step 2 route stays `/settings`; messages in `role="alert"`: "Taken by Needs you.", platform text of R5.3, "The browser keeps this shortcut." (each refused key); no `data-keys` while listening. Step 3 old label kept, focus on Change. Step 4 label `⇧⌘B` (mac) / `Ctrl+Shift+B` (win), focus on Change, Reset enabled, `localStorage["pernix.shortcuts"]` = `{"board":"Shift+KeyB"}` only. Top bar Board `aria-keyshortcuts` = `Meta+Shift+B` / `Control+Shift+B` with no reload. Step 5 key opens `/board`; Reset restores default label, Reset disabled, `pernix.shortcuts` holds no `board`. New item Reset says "Taken by Board." in `role="alert"`, both labels kept, focus on Reset; the last two Resets restore both defaults. Step 6 saves as in step 4. No message names an internal switch state.

### TC6 Stored choices: bad data, no storage, other tab

Covers: R6.2-R6.4

1. Set `pernix.shortcuts` = `not json`, reload. Press nav key 1.
2. Set `{"board":"Shift+KeyN","needs-you":"Shift+KeyB","projects":"Shift+KeyB","system":7,"settings":"Shift+KeyZ"}`, reload. Read `aria-keyshortcuts` of each nav entry.
3. New context with `addInitScript` making `localStorage` getter throw. Open `/board`, press nav key 1 from `/settings`. Change Board to `Mod+Shift+KeyB` in Settings, press it.
4. Two pages in one context, both on `/board`. In page B, Settings, change Board to `Mod+Shift+KeyB`. In page A press `Mod+Shift+KeyB`.

Expected: step 1 opens Board, no page error. Step 2 Board, System = default; Needs you, Projects = default (duplicates); Settings = `Shift+KeyZ`. Step 3 no page error, default works, changed key works on that page. Step 4 page A opens Board without reload.

## Out of scope for QA

- Per-browser key reachability (design "Manual checks per browser", R1.7, G1): headless synthetic keys cannot show what a real browser keeps. Human checks it by hand after merge.
- Label and match rules already pinned by unit tests in `web/src/shell/keys.test.ts` beyond what TC1, TC4, TC5 show.

## Changelog

- 2026-12-24: first draft.
