---
status: approved
createdAt: 2026-12-22T20:54:14Z
updatedAt: 2026-12-22T20:54:14Z
approvedAt: 2026-12-22T20:56:16Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Board: open an item in a large dialog over the board

**Spec ID:** 2026-12-22-board-item-dialog

## Preconditions

- Playwright e2e, new file `web/e2e/board-dialog.spec.ts`, fake server (`web/e2e/fake`), pattern of `web/e2e/board.spec.ts` (`ready`, `showStatus`, `col`).
- Board `boardOf(24)`. Item `X` = a board entry, `fake.setItem` gives its `ItemView` with one thread, one doc, one image attachment, one confirm action (approval or move).
- Every case runs in both projects, `desktop` (1440 px) and `mobile` (393 px), unless marked "desktop only". On mobile, pick `X`'s column via `showStatus` first. "Click" = tap on mobile.
- Dialog = `getByRole("dialog", { name: /^X / })`. Board heading = board `h1`.
- No `waitForTimeout`, no clock: waits only on locators, URLs, requests (project ruling: no wall-clock tests). Gate the item chunk with `page.route` hold/release, not delays.
- Card link = `[data-id="X"] .px-card__link`.

## Cases

### TC1 Click card, read, close with Close

Covers: R1.1, R1.4, R1.7, R2.1, R2.2, R2.6, R3.1-R3.3, R4.1, R4.8, R5.1, R5.2, R5.3, R7.3-R7.5

1. Hold item chunk request with `page.route`. On desktop scroll window and one column sideways, click "Show N more" in one column, set a search filter. Note `history.length`, window `scrollY`, column `scrollLeft`.
2. Card link `href` is `/items/X`. Click it.
3. Assert dialog visible with skeleton, URL `/board?<query>&item=X`. Release chunk.
4. Assert dialog: `role=dialog`, `aria-modal=true`, name = id + title. Focus on item `h1`. Header has no Back button. Overview tab content present, tabs Overview to Assignments present.
5. Head id: link `href=/items/X`, `target=_blank`, `rel` has `noopener`, accessible name says new tab. Click copy button: clipboard = `X`, dialog stays.
6. Press Tab through dialog until wrap: focus never leaves dialog. Board links behind are inert.
7. Click Close.

Expected: dialog gone, URL = query before open, `history.length` unchanged from step 3 (went back, no new entry). Window scroll, column scroll, "Show N more" state, search equal step 1. Focus on card link of `X`.

### TC2 Enter opens, Escape and outside click close

Covers: R1.2, R5.1, R5.3

1. Focus card link of `X` with keyboard, press Enter.
2. Press Escape.
3. Press Enter again. Click scrim outside dialog (desktop). On mobile click the sheet scrim if present, else skip this step.

Expected: step 1 opens dialog. Steps 2 and 3 close it, URL has no `item`, focus back on card link each time.

### TC3 Clicks that must not open the dialog (desktop only)

Covers: R1.3, R1.5, R1.6

1. Ctrl-click (Meta on macOS runner) card link of `X`: wait for `context` `page` event.
2. Middle-click card link: wait for `page` event.
3. Shift-click card link: wait for new `page` or popup event.
4. Drag card of `X` to another column (drag helper of `web/e2e/drag.spec.ts`) and drop.
5. Click copy button of card id.

Expected: steps 1-3 open new page at `/items/X`. No step opens a dialog on board, board URL has no `item`. Step 5 clipboard = `X`.

### TC4 Tabs in place, Back closes, Forward reopens

Covers: R2.3, R2.4, R4.2-R4.4

1. Open `X` from card. Note `history.length`.
2. Click tab Threads, then the thread. Click tab Docs. Use header action that links to `docs?doc=` (or `threads?thread=`).
3. Each step: assert dialog still open, tab content shown, URL has `tab=` and matching `doc`/`thread`, `history.length` unchanged.
4. Browser Back once.
5. Browser Forward.

Expected: step 4 dialog closed, board as before open. Step 5 dialog open on same tab and sub-tab as end of step 2.

### TC5 Deep link and reload

Covers: R4.5, R4.7, R4.8, R5.3

1. With stored board query from earlier visit, `page.goto("/board?<filter>&item=X&tab=threads&thread=<t>")` in a fresh page.
2. Assert board filter applied behind, dialog open on Threads with thread `t`.
3. Read `localStorage["pernix.board.query"]`.
4. Reload. Assert dialog open again on same tab.
5. Note `history.length`. Click Close.
6. `page.goto("/board")`.

Expected: step 3 value holds none of `item`, `tab`, `doc`, `thread`, `report`. Step 5 URL = `/board?<filter>`, `history.length` unchanged, focus on board heading. Step 6 board opens with no dialog.

### TC6 Invalid address values

Covers: R4.6

1. `page.goto("/board?item=it_xyz")`.
2. `page.goto("/board?item=X&tab=bogus")`.

Expected: step 1 no dialog, URL `/board`. Step 2 dialog on Overview, URL without `tab`.

### TC7 Id link opens item page in new tab (desktop only)

Covers: R3.4

1. Open `X`. Click head id link, wait for `context` `page` event.

Expected: new page URL `/items/X` showing item page. Original page still on board with dialog open.

### TC8 Links leaving the item

Covers: R2.5

1. Open `X`, switch to Threads tab.
2. Click header Edit link.
3. Browser Back.
4. In dialog click another item link (Dependencies) or project link, then Back.

Expected: step 2 URL `/items/X/edit`, dialog and board gone. Step 3 board with dialog open on Threads tab. Step 4 navigates off, Back returns to board with dialog open.

### TC9 Item not found and load error

Covers: R2.7

1. Make fake answer 404 for item `X`, open it from card.
2. Make fake answer 500 for item `X`, open it from card. Clear the failure, click Retry.

Expected: step 1 dialog shows "Item not found". Step 2 dialog shows item load error, after Retry item content.

### TC10 Unsaved text guards every close

Covers: R5.4

1. Open `X` from card, Threads tab, type text in composer.
2. Press Escape. Assert "Discard changes?" over dialog. Click "Keep editing".
3. Browser Back. Assert "Discard changes?". Click "Keep editing".
4. Click Close, then "Discard".
5. Deep-load `X` with Threads tab, type text, click Close, then "Discard".

Expected: steps 2-3 dialog stays, text kept, URL still has `item`. Step 4 dialog closed, focus on card link. Step 5 dialog closed, URL board query, `history.length` unchanged.

### TC11 Live updates

Covers: R6.1-R6.3, R5.3

1. Open `X`. From dialog run a move action to another status.
2. Assert card of `X` in new column behind dialog (desktop) without reload. Close, assert again.
3. Open `X`. `fake.emit` a title change of `X` from elsewhere. Assert dialog shows new title and name.
4. Set Columns or filter so `X`'s status is hidden, then `fake.emit` a move of `X` into it.
5. Close.

Expected: step 4 dialog stays open. Step 5 focus on board heading (card gone).

### TC12 Modals over the dialog

Covers: R5.1, R7.7

1. Open `X`. Open the confirm action. Press Escape.
2. Open an item menu (More) in dialog. Press Escape.
3. Click image thumbnail, image view opens. Press Escape.

Expected: each Escape closes only the top modal. Dialog stays open, focus back on the control that opened it.

### TC13 Layout

Covers: R7.1, R7.2

1. Desktop: open `X`. Measure dialog box. Scroll dialog body to end. Wheel over scrim.
2. Mobile: open `X`.

Expected: step 1 dialog width = `min(960px, viewport - margins)`, item main and side columns side by side, body scrolls, window `scrollY` unchanged. Step 2 full-height bottom sheet, item phone layout, More button reachable inside sheet.

### TC14 axe with dialog open

Covers: R7.6

1. Open `X` from card, wait for item content. Run `AxeBuilder` with tags of `web/e2e/axe.spec.ts`.

Expected: zero violations, desktop and mobile projects.

## Changelog

- 2026-12-22: first draft.
