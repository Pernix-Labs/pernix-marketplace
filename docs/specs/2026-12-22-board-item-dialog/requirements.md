---
status: approved
createdAt: 2026-12-22T20:40:53Z
updatedAt: 2026-12-22T20:40:53Z
approvedAt: 2026-12-22T20:43:56Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Board: open an item in a large dialog over the board

**Spec ID:** 2026-12-22-board-item-dialog

## Introduction

Item it_16adbb6a5b. Human (message ms_41ed5d4ae5): "make clicking on items from the "Board" open them in a big dialog (similar to jira). It should be the same UI as on the item page, but inside the dialog so we don't lose context of the board. clicking the item id should open it in its dedicated page in a new tab". Today a card click leaves the board for `/items/<id>`. After this spec a plain click opens the item page UI in a large dialog over the board. Board stays behind it, unchanged.

## Facts

- **F1.** Card title area is `Link` to `/items/<id>` with `aria-label` = `cardName` (`web/src/board/Card.tsx:211-227`, `:282-292`). Card id is `Copyable` text outside the link (`web/src/board/Card.tsx:251`).
- **F2.** `Link` handles only plain primary click: other button, Cmd, Ctrl, Shift, Alt or `target` fall to browser default (`web/src/router.ts:215-216`). Middle-click and Cmd-click on card open `/items/<id>` in new tab today.
- **F3.** Card `keydown` uses only M, ContextMenu, Shift+F10 (move menu). Enter on link follows link (`web/src/board/drag.ts:179-190`).
- **F4.** Item page is route `item` `/items/:id`, `item-tab` `/items/:id/:tab` (`docs|threads|reports|history|assignments`), `annotate` `/items/:id/attachments/:at`, all `ItemRoute` (`web/src/routes.ts:41`, `:150-173`). `ItemRoute` = lazy chunk of `ItemPage` with `ItemSkeleton` (`web/src/item/lazy.tsx:27-32`).
- **F5.** `ItemPage` picks tab from `params.tab`. Tabs are `Link`s to `/items/<id>/<tab>` (`web/src/item/ItemPage.tsx:110-151`). Docs, Threads, Reports read `doc`, `thread`, `report` from address query (`web/src/docs/DocsTab.tsx:20`, `web/src/threads/ThreadsTab.tsx:28`, `web/src/reports/ReportsTab.tsx:82`).
- **F6.** Item header shows desktop Back button to board, id as `Copyable`, `h1` title with `tabindex=-1` (`web/src/item/Header.tsx:545-571`). Header actions link to `/items/<id>/edit`, `/items/<id>/docs?doc=`, `/items/<id>/threads?thread=`, `/items/<id>/assignments`, `/system` (`web/src/item/Header.tsx:388-489`).
- **F7.** Item UI links leading off item: other items (`web/src/item/Dependencies.tsx:39`), attachments (`web/src/item/Details.tsx:63`), project (`web/src/item/Details.tsx:354`, `web/src/item/Header.tsx:578`).
- **F8.** Shared modal: `Dialog` sizes `sm|md|lg|fit`, close button "Close", Escape, optional outside click; `useModal` inerts rest of page, traps Tab, restores focus to opener on close (`web/src/ui/Dialog.tsx:38-139`). `Overlay` renders `BottomSheet` on phone (`full` for `lg`), `Dialog` otherwise (`web/src/ui/Overlay.tsx:5-11`). Phone = width < 640 px (`web/src/ui/media.ts:4`).
- **F9.** Image view opens in own root on `body`, closes when another modal inerts it, returns focus to thumbnail (`web/src/attach/ImageView.tsx:36-58`).
- **F10.** Board filters, phone `status`, `column` live in address query and in `localStorage` `pernix.board.query`. Bare `/board` restores stored query (`web/src/board/query.ts:5-50`, `web/src/board/BoardPage.tsx:108-124`). Unknown `status` value is removed from address (`web/src/board/BoardPage.tsx:139-142`).
- **F11.** Board saves column sideways scroll and "Show N more" state per history entry via `useRemembered`, restored on Back (`web/src/board/BoardPage.tsx:359-370`, `web/src/router.ts:156-165`). `navigate` push scrolls window to top (`web/src/router.ts:104-105`). Board heading is hidden `h1` with `tabindex=-1` (`web/src/board/BoardPage.tsx:246`).
- **F12.** Thread composer and note editor guard leaving with unsaved text: "Discard changes?" dialog (`web/src/threads/ThreadsTab.tsx:50`, `web/src/annotate/NoteEditor.tsx:102`, `web/src/ui/guard.tsx:13-25`).
- **F13.** Board reads live store `useLive().board`. Item page reads `useItem(id)`, refreshed by live events (`web/src/board/BoardPage.tsx:90`, `web/src/item/useItem.ts:5`, `:108`).
- **F14.** E2E checks with axe exist (`web/e2e/docs-page.spec.ts:1`, `web/e2e/a11y.spec.ts:318`).

## Decisions

- **D1. Address changes while dialog is open.** Open pushes one history entry: board query plus `item=<id>`. Open tab adds `tab=<tab>` (none = Overview), sub-tab keeps `doc`, `thread`, `report`. Back closes dialog, Forward reopens, reload and shared link reopen it over board. Reason: human asked for Jira-like dialog, Jira keeps dialog in address. Back closing dialog matches what user sees. `item` is never stored in `pernix.board.query`: bare `/board` never reopens old dialog.
- **D2. Tab switch inside dialog replaces entry, never pushes.** Reason: one Back always closes dialog, board never needs many Backs.
- **D3. Middle-click, Cmd-click, Ctrl-click, Shift-click on card keep browser default: item page `/items/<id>` in new tab or window.** Card `href` stays `/items/<id>`. "Copy link" on card gives item page. Reason: already today's behaviour (F2), standard for links, gives second way to dedicated page.
- **D4. Links leaving item (edit, attachment, other item, project, System) behave as on item page.** They navigate, board and dialog are left. Back returns to board with dialog open (D1). Reason: smallest change. Address keeps board and dialog.
- **D5. Phone: same dialog as full-height bottom sheet (`Overlay` `lg`).** Reason: existing phone pattern (F8). Board behind stays.
- **D6. Desktop Back button of item header hidden in dialog.** Dialog has Close. Reason: two ways back confuse.

## Goals

- **G1.** Plain click on board card opens item UI in large dialog over board. Board unchanged after close.
- **G2.** Dialog content = item page UI, same components.
- **G3.** Item id in dialog opens dedicated item page in new tab.
- **G4.** Dialog accessible, on desktop and phone.

## Non-goals

- **NG1.** Dialog on Needs you, Projects or item page. Not asked: human named Board.
- **NG2.** Previous/next item arrows in dialog. Not asked.
- **NG3.** Change to item page itself at `/items/<id>`. Stays as today.
- **NG4.** New item and Edit forms in dialog. Not asked.
- **NG5.** Attachment annotate view (`/items/<id>/attachments/<at>`) inside dialog. D4.

## Requirements

### Requirement 1: Open from card

1. WHEN user clicks card link with primary button and no modifier key THEN board SHALL open item dialog for that item and SHALL NOT leave board.
2. WHEN card link has focus and user presses Enter THEN board SHALL open item dialog for that item.
3. WHEN user middle-clicks card, or clicks it with Cmd, Ctrl or Shift THEN browser SHALL open `/items/<id>` per its default (new tab or window), and board SHALL NOT open dialog.
4. Card link `href` SHALL stay `/items/<id>`.
5. WHEN card drag or move gesture ends THEN board SHALL NOT open dialog (click after drag stays blocked as today).
6. WHEN user clicks copy button of card id THEN board SHALL copy id and SHALL NOT open dialog.
7. IF item chunk is not yet loaded THEN dialog SHALL open at once with item loading skeleton.

### Requirement 2: Dialog content

1. Dialog SHALL render item page UI from same components as `/items/<id>`: header, notice, tabs Overview, Docs, Threads, Reports, History, Assignments, fields, attachments, agents, history, actions, same as item page shows for that item.
2. Dialog SHALL NOT show item header Back button.
3. WHEN user picks tab in dialog THEN dialog SHALL show that tab in place and SHALL replace address with `tab=<tab>` per D2.
4. WHEN user follows header action or link to this item's tab (`docs?doc=`, `threads?thread=`, `assignments`) THEN dialog SHALL show that tab and sub-tab in place.
5. WHEN user follows link leaving item (edit, attachment, other item, project, System) THEN app SHALL navigate as item page does today (D4).
6. Dialog SHALL have accessible name = item id and title.
7. IF item does not exist THEN dialog SHALL show "Item not found" as item page does. IF item cannot load THEN dialog SHALL show item page load error with retry.

### Requirement 3: Item id opens dedicated page

1. Dialog SHALL show item id as link to `/items/<id>` that opens in new tab (`target="_blank"`, `rel="noopener"`).
2. Link SHALL have accessible name saying it opens item page in new tab.
3. Copy button of id SHALL stay next to it and SHALL copy id.
4. WHEN user follows id link THEN dialog and board SHALL stay open in current tab.

### Requirement 4: Address

1. WHEN dialog opens from card THEN app SHALL push one history entry with current board query plus `item=<id>`.
2. WHILE dialog shows tab other than Overview THEN address SHALL carry `tab=<tab>`, plus `doc`, `thread` or `report` when that tab uses it.
3. WHEN user presses browser Back while dialog is open THEN dialog SHALL close and board SHALL show as before open.
4. WHEN user presses Forward after that THEN dialog SHALL open again on same tab.
5. WHEN `/board?…&item=<id>` loads (reload, pasted link) THEN board SHALL render with its query and dialog SHALL open over it.
6. IF `item` value is not valid id (`it_` + 10 hex) THEN board SHALL ignore it and remove it from address. IF `tab` value is not valid tab THEN dialog SHALL show Overview and remove `tab` from address.
7. Stored board query (`pernix.board.query`) SHALL NOT contain `item`, `tab`, `doc`, `thread` or `report`.
8. WHEN dialog closes by Close, Escape or outside click THEN address SHALL return to board query without dialog params: go back in history if dialog entry was pushed in app, else replace entry.

### Requirement 5: Close and board state

1. WHEN user presses Escape, Close button or clicks outside dialog THEN dialog SHALL close. Escape SHALL close only topmost modal (confirm or menu over dialog closes first).
2. WHEN dialog closes THEN board window scroll, column sideways scroll, filters, search, Columns, phone status and "Show N more" state SHALL equal state before open.
3. WHEN dialog closes THEN focus SHALL return to card link it was opened from. IF that card is gone (filtered out, item moved off view) or dialog opened from address load THEN focus SHALL go to board heading.
4. WHILE thread composer or note editor in dialog has unsaved text THEN any close SHALL first show "Discard changes?" as leaving item page does. "Keep editing" SHALL keep dialog open.

### Requirement 6: Live updates

1. WHEN item changes from dialog (move, field edit, approval, assignment, any action) THEN its board card SHALL show change without reload, while dialog is open and after close.
2. WHEN item changes from elsewhere while dialog is open THEN dialog SHALL show change as item page does.
3. WHEN item moves to status hidden by Columns or filters while dialog is open THEN dialog SHALL stay open.

### Requirement 7: Look, phone, accessibility

1. Desktop: dialog SHALL use shared `Dialog` patterns (scrim, head, Close `IconButton`, tokens). Width SHALL be large: at most viewport minus margins, at least room for item two-column layout when viewport allows. Dialog body SHALL scroll, page behind SHALL NOT.
2. Phone (< 640 px): dialog SHALL show as full-height bottom sheet (`BottomSheet` `full`) with item phone layout.
3. WHILE dialog is open THEN rest of page SHALL be inert and Tab SHALL cycle inside dialog.
4. WHEN dialog opens THEN focus SHALL go to dialog item heading, not to id copy button.
5. Dialog SHALL have `role="dialog"`, `aria-modal="true"`, accessible name per R2.6.
6. Board with open dialog, desktop and phone width, SHALL pass axe checks with no violations.
7. Confirm dialogs, menus, image view opened from dialog SHALL open over it and return focus into it on close.

## Constraints

- Reuse item page components. No copied item UI.
- Item code stays in its lazy chunk. No new static import on entry graph (web size rule). Size growth beyond slack: ask coordinator with numbers.
- No new dependency.
- Item page at `/items/<id>` unchanged in behaviour.
- No UI text exposing internal switch state (project ruling).
- Tests: no more than needed, no wall-clock timing.

## Changelog

- 2026-12-22: first draft.
