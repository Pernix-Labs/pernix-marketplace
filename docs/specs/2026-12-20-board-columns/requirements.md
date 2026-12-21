---
status: approved
createdAt: 2026-12-20T20:55:04Z
updatedAt: 2026-12-21T04:35:32Z
approvedAt: 2026-12-21T04:37:10Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Board: show and hide columns with the existing multi-select

**Spec ID:** 2026-12-20-board-columns

## Introduction

Item it_1bace28eba. "Columns" row on desktop board scrolls to columns, human finds that not helpful. Row becomes "Columns" chip with menu in filter bar, to show and hide columns. Existing board filter multi-select reused exactly as it works today (human, thread th_6c3d2c57dc: "Make no changes to the multi-select input.").

## Facts

- **F1.** Desktop board renders `Rail` above columns: nine status buttons with counts, click scrolls to column, hint "Shift + scroll moves sideways", buttons "Previous column", "Next column" (`web/src/board/Rail.tsx:52-87`, used `web/src/board/BoardPage.tsx:491`). Screenshot: at_6ad318a287.
- **F2.** Desktop renders all nine `STATUSES` in `.px-board__cols`, which scrolls sideways itself (`web/src/board/BoardPage.tsx:492-506`, `web/src/board/board.css:121-126`).
- **F3.** Rail counts = items per status after filters and search (`web/src/board/BoardPage.tsx:333`, `:349`).
- **F4.** Phone renders one column with `StatusSwitcher` over nine statuses. Picked status is `status=` in address (`web/src/board/BoardPage.tsx:466-486`, `web/src/board/query.ts:19`).
- **F5.** Filters Project, Repo, Type, Flag on desktop: `MenuChip` + `FilterMenu`. Nothing ticked = chip value "All". Click on row ticks it, more clicks add, chip value per `summary` ("Spec +1"). Footer "Clear" (unticks all) + "Done". Chip with ticks has clear button `Clear <label>` (`web/src/board/FilterMenu.tsx:73-79`, `:132-175`, `:225-278`).
- **F6.** `CheckRows` shows label + count per row. Row with count 0 is disabled while unticked (`web/src/board/FilterMenu.tsx:191-223`).
- **F7.** Filters live in address query as repeated ticked values (`type=spec&type=task`) and in `localStorage` key `pernix.board.query`. Bare `/board` restores stored query (`web/src/board/query.ts:5-47`, `web/src/board/BoardPage.tsx:111-125`).
- **F8.** Count text: "`<total>` items", or "`<shown>` of `<total>` items" when filtered (`web/src/board/FilterMenu.tsx:87-88`, `web/src/board/FilterBar.tsx:98`).
- **F9.** Unknown `status` value is ignored and removed from address (`web/src/board/BoardPage.tsx:139-142`).
- **F10.** Column shows first `cardsPerColumn` cards + "Show N more". Expanded set kept per status (`web/src/board/Column.tsx:25-26`, `web/src/board/BoardPage.tsx:356-362`).
- **F11.** Drag finds drop targets from rendered `.px-col[data-status]` (`web/src/board/drag.ts:280`). "Move to" lists from `STATUSES` (`web/src/move/MoveTo.tsx:25`).

## Decisions

- **D1. Form: "Columns" chip with menu in filter bar, after Flag.** Reason: same input human already knows. `Rail`, arrows and hint removed: human finds scrolling by this row not helpful.
- **D2. Nothing ticked = every column shown.** Unticking last row or "Clear" shows every column again. Reason: same meaning as filters; board never without columns.
- **D3. Address: `column=<status>`, repeated, one per ticked status.** None = every column. Stored with filters. Reason: filters store ticked values same way (F7).
- **D4. Hidden column = not on screen, still counted.** Not a drop target, still in "Move to". Count text says how many items are in hidden columns. Reason: human must see that items are hidden.
- **D5. Phone unchanged.** One column + `StatusSwitcher`, no Columns chip, `column` ignored. Reason: phone already shows one chosen column.
- **D6. Zero-count status row: disabled while unticked, as in filters (F6).** Reason: human ruled no change to multi-select; column without items shows nothing. Cost: while columns are chosen, empty column cannot be added as drop target; "Move to" and "Clear" cover it.

## Goals

- **G1.** Desktop board has no Columns row, arrows or sideways hint. Columns chip shows and hides columns.
- **G2.** Human sees count per status and that items are hidden.

## Non-goals

- **NG1.** General rule for multi-selects ("Select all" footer, "Only" button). Dropped by human ruling, thread th_6c3d2c57dc: "Let's keep it as it is today."
- **NG2.** Any change to look or behavior of existing multi-selects, board filters included. Same ruling.
- **NG3.** Reordering columns. Not asked.
- **NG4.** Hiding statuses on phone. D5.
- **NG5.** Loading placeholder's columns. it_a7aad54adf owns them.

## Requirements

### Requirement 1: Columns input

1. WHEN desktop board renders THEN filter bar SHALL show chip "Columns" after "Flag", and board SHALL NOT show Columns row, "Previous column", "Next column" or "Shift + scroll moves sideways".
2. WHEN user opens chip THEN board SHALL show same menu as Type filter, with nine statuses in `STATUSES` order, each with label and count, footer "Clear" and "Done".
3. Count per status SHALL be items matching filters and search, for shown and hidden columns alike.
4. WHILE no row is ticked THEN board SHALL show every column and chip SHALL read "Columns All".
5. WHEN user ticks first row THEN board SHALL show only that column; WHEN user ticks more rows THEN board SHALL add those columns.
6. WHILE rows are ticked THEN board SHALL show only ticked columns, in `STATUSES` order whatever the tick order, and chip SHALL show applied style, value (e.g. "Draft +1") and clear button "Clear Columns", as filters do.
7. WHEN user unticks last ticked row, presses "Clear" or presses "Clear Columns" THEN board SHALL show every column.
8. IF status has count 0 and is unticked THEN its row SHALL be disabled; IF it is ticked THEN row SHALL stay enabled and column SHALL stay shown.
9. WHEN shown columns do not fit width THEN column area alone SHALL scroll sideways, not page.

### Requirement 2: Items in hidden columns

1. WHILE at least one column is hidden THEN count text SHALL read "`<shown>` of `<total>` items · `<n>` in hidden columns": `<shown>` = matching items in shown columns, `<total>` = all board items, `<n>` = matching items in hidden columns.
2. WHILE no column is hidden THEN count text SHALL stay as today (F8).
3. IF filters and search match items only in hidden columns THEN board SHALL show ticked columns without cards, and count text per R2.1.
4. IF filters and search match no item THEN board SHALL show "No items match" as today; its filter count SHALL NOT include Columns.
5. WHEN user drags card THEN only shown columns SHALL be drop targets.
6. WHEN user opens "Move to" THEN it SHALL list statuses as today, hidden ones included.
7. WHEN item moves to hidden column THEN its card SHALL leave view, and count in Columns menu and `<n>` SHALL rise.
8. WHEN hidden column is shown again THEN "Show N more" state SHALL be as before hiding.
9. WHEN user presses "Clear filters" THEN column choice SHALL stay. "Clear filters" SHALL NOT appear for column choice alone. Reason: Columns is view choice, not filter.

### Requirement 3: Address and reload

1. WHILE rows are ticked THEN address SHALL carry one `column=<status>` per ticked row; WHILE none is ticked THEN no `column`.
2. WHEN page reloads or user returns to bare `/board` THEN column choice SHALL restore as filters do (F7).
3. IF `column` holds unknown status THEN board SHALL ignore that value and remove it from address, as `status` does (F9); IF no known value is left THEN board SHALL show every column.
4. IF `column` lists all nine statuses THEN board SHALL show every column, keep nine rows ticked and address unchanged, as filter with every row ticked does today. Count text per R2.2.

### Requirement 4: Phone

1. WHILE phone layout is active THEN board SHALL show one column with `StatusSwitcher` over nine statuses, no Columns chip, and count text as today, whatever `column` holds.
2. WHEN user changes filter or status on phone THEN known `column` values SHALL stay in address and stored query.

## Constraints

- Existing multi-select stays as is: `MenuChip`, `FilterMenu`, `CheckRows`, `Select`, `Menu` look and behave as today for every current use.
- Contrast, focus marks and touch areas (44 px on phone) as rest of app, light and dark. No sideways scroll of whole page.
- First page stays within `web/scripts/size-limits.mjs`. PR reports size numbers before and after. No raised size and no new import in entry's static graph without coordinator's answer.
- Only needed tests, none that depend on time.
- Implementation starts after it_41b769506c is merged. it_16051212eb and it_873baf3032 change select looks: Columns chip follows filters. Take main into branch before PR.
- PR names what it_a7aad54adf must follow: no Columns row in placeholder, Columns chip in filter bar (R1.1), placeholder columns match column choice (R1.6).

## Ruled questions

- **Q1.** Filter ticks: stay as today, no "Select all", no "Only" (human, th_6c3d2c57dc).
- **Q2.** Count text: O1, "`<shown>` of `<total>` items · `<n>` in hidden columns" (foreman). Shows that items are hidden.

## Changelog

- 2026-12-21: general multi-select rule dropped per human ruling (th_6c3d2c57dc); Columns uses existing multi-select, nothing ticked = all shown, address `column=`; Q1, Q2 folded.
- 2026-12-20: first draft.
