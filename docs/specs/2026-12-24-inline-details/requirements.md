---
status: approved
createdAt: 2026-12-24T16:29:23Z
updatedAt: 2026-12-24T16:32:35Z
approvedAt: 2026-12-24T16:32:35Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Edit an item's details in place, by clicking a value

**Spec ID:** 2026-12-24-inline-details

## Introduction

Item it_465d7d102d. Human (message ms_b117de7ca4): "Item details, make inputs that are normally editable through the "Edit" page editable here in-line by clicking on them, similar to how Jira works." Today most Details values are plain text, changing one needs the Edit page. After this spec a click on a value opens its input in the card, same rules as Edit page.

Terms: *value* = text in a Details row at rest. *Editor* = input(s) that replace or open at it. *Choice editor* = one pick saves. *Save editor* = has Save and Cancel.

## Facts

- **F1.** Details rows: Type, Category, Priority, Size, Assignee, Agent and model, Project, Repo, Branch, Skips, QA (Task), Report and Accepted (Spike), Created (`web/src/item/Details.tsx:337-379`). Phone omits Agent and model, Repo, Branch, Created (`:352`, `:356-357`, `:378`).
- **F2.** Same `Details` component serves item page, board item dialog and phone (`web/src/item/ItemPage.tsx:206`, `:226`).
- **F3.** QA row already edits in place by radio. Locked QA shows value without reason (`web/src/item/Details.tsx:96-119`). Refused save shows only a toast (`web/src/item/approvals.tsx:58-62`).
- **F4.** Edit page shows Project and Repo read-only, "Fixed after create." (`web/src/form/SidePanels.tsx:101-127`).
- **F5.** Edit page locks: `locksOf(view)`, reason `lockedIn(status)`, e.g. "Locked in Specifying." (`web/src/form/FormPage.tsx:261-270`). Any locked stage locks whole Skips field (`web/src/form/locks.ts:23-24`). Daemon locks Type, Agent, Model, Effort outside Draft and Planned (`crates/pernix-rules/src/fields.rs:424-443`).
- **F6.** Size of a Task is fixed "Tiny" (`web/src/form/MainPanel.tsx:106-110`). Task to Spec has no valid size until one is chosen: "Choose a size." (`web/src/form/FormPage.tsx:451-455`, `web/src/form/state.ts` `retype`).
- **F7.** Skips change sends a reason with it, Edit shows Reason once set differs (`web/src/form/SidePanels.tsx:383-393`). Task offers no QA skip, Spike no skips (`:260`, `:342`).
- **F8.** Agent, Model, Effort depend on each other: new agent clears model and effort (`web/src/assign/matrix.ts:119`). One change can need several commands (`:145-160`).
- **F9.** Edit save reads latest item first, sends only changed fields, reuses request key on retry (`web/src/form/submit.ts:44-80`). Remote change notes: "Changed to X since you opened it." (`web/src/form/FormPage.tsx:124-143`).
- **F10.** Done, Abandoned and other-login items have no Edit action (`web/src/item/Header.tsx:191`).
- **F11.** Dialog Details column is 200 px between 640 and 900 px, key above value (`web/src/board/board.css:618-631`).
- **F12.** Only innermost popup or modal answers Escape (`web/src/ui/onScreen.ts:91-95`, `web/src/ui/Dialog.tsx:36`).

## Decisions

- **D1. Editable rows:** Type, Category, Priority, Size, Agent and model, Skips, QA. Project and Repo stay plain: Edit page cannot change them (F4).
- **D2. Skips and Agent and model are save editors.** Skips needs several picks plus reason (F7). Agent, model, effort depend on each other (F8), saving per pick would store half a choice.
- **D3. Type is a choice editor, except when new type needs a size** (F6): size choice appears in same editor, choosing size saves both.
- **D4. QA keeps its radio, always visible.** Already in place, one click. Gets shared lock reason (R3.2) and field error (R5.1).
- **D5. Phone shows Agent and model row too.** Goal: same on phone. Repo, Branch, Created stay hidden there, not editable.
- **D6. Remote change while editor is open:** warn at field, keep editor open, next deliberate choice wins. Same meaning as Edit page note (F9).

## Goals

- **G1.** Every Details value the Edit page can change is changed in the card, without leaving item page or dialog.
- **G2.** Same allowed values, locks and error texts as Edit page, from same code.
- **G3.** Works by mouse, touch, keyboard and screen reader, on item page, in dialog at every width, on phone.
- **G4.** No silent loss: refused save and remote change both show at field.

## Non-goals

- **NG1.** Title, description, dependencies: not in Details card.
- **NG2.** Approvals card (Auto Approve, Auto Merge) and Agents card: already edit in place, unchanged.
- **NG3.** Edit page change or removal. It stays.
- **NG4.** New daemon rule, command or API field.

## Requirements

### Requirement 1: Open and choose

1. WHEN user clicks an editable value (D1, except QA) THEN card SHALL open its editor in that row, current value selected, focus in editor.
2. Editors SHALL offer same options, in same order, with same labels and helpers as Edit page for that item, including unlisted saved agent or model and agent list notices.
3. WHEN user picks a different value in a choice editor (Type, Category, Priority, Size) THEN card SHALL save it and close editor.
4. IF picked type has no valid size yet (D3) THEN editor SHALL ask for size with "Choose a size." and SHALL save type and size together once size is picked.
5. WHEN user picks Save in a save editor (Skips, Agent and model) THEN card SHALL save all its changes. Skips editor SHALL show Reason once set differs.
6. WHEN picked or saved value equals saved value THEN card SHALL close editor and send nothing.
7. WHEN user presses Escape, picks Cancel or clicks outside THEN card SHALL close editor, keep old value, send nothing, ask nothing.
8. Card SHALL have at most one editor open. WHEN user clicks another editable value THEN first editor SHALL close per R1.7 and second SHALL open.
9. IF value is not set THEN "Not set" or "None" SHALL be clickable like any value.

### Requirement 2: Saving

1. WHILE save runs THEN row SHALL show it is busy and SHALL NOT send a second save.
2. WHEN save succeeds THEN row and rest of page SHALL show saved item without reload.
3. WHEN type changes THEN Details rows SHALL follow new type (Size, Skips, QA, Report, Accepted).

### Requirement 3: Not editable

1. Assignee, Project, Repo, Branch, Created, Report, Accepted SHALL stay as today. Project link SHALL open project.
2. WHILE field is locked per `ItemView.locks` THEN value SHALL be plain text, not focusable as control. Card SHALL show each different lock reason once, as visible text in Edit page's words, naming its fields (e.g. Type, Agent and model: "Locked in In Progress."). Every locked value SHALL be tied to its reason for screen readers.
3. Size of a Task and Skips of a Spike SHALL be plain text without reason (F6, F7).
4. IF item is Done, Abandoned or on another login's board THEN all values SHALL be plain text without per-row reason (page already says read-only).
5. WHILE page is offline THEN no editor SHALL open and no save SHALL be sent. Values SHALL say "Reconnect to save." the way Approvals card does.
6. An editable value SHALL look clickable on hover and on keyboard focus. On touch it SHALL be recognisable without hover. Plain values SHALL NOT share that look.

### Requirement 4: Keyboard and screen reader

1. Every editable value SHALL be reachable with Tab in row order and open with Enter or Space.
2. Its accessible name SHALL hold field name and current value, and it SHALL be exposed as a control that opens an editor.
3. Every option, Save and Cancel SHALL be usable by keyboard alone.
4. WHEN editor closes by choice, Save, Cancel or Escape THEN focus SHALL return to that row's value, also after its text changed. WHEN it closes by outside click THEN focus SHALL stay where user clicked.
5. Escape in an editor inside board item dialog SHALL close only editor, dialog SHALL stay open.
6. Errors (R5.1) and remote-change notes (R5.4) SHALL be announced and tied to field.

### Requirement 5: Refused save and remote change

1. IF save is refused THEN row SHALL show Edit page's error text for that refusal at field, and old value SHALL stay the shown value. Applies to QA too, no toast for it.
2. IF save fails by network or server error THEN row SHALL show "Couldn't save." and user SHALL be able to try again without a double change.
3. IF only part of an Agent and model save is stored THEN row SHALL show stored values and say what was saved and what not, as Edit page does.
4. WHEN open field changes elsewhere THEN editor SHALL stay open, keep user's unsaved picks and show Edit page's note "Changed to X since you opened it.".
5. Before sending, card SHALL compare with latest item. IF field changed elsewhere and note was not yet shown THEN card SHALL NOT send, SHALL show note, and SHALL send only on user's next choice or Save.
6. IF field becomes locked while its editor is open THEN card SHALL NOT send, SHALL close editor, and field SHALL join its reason's line (R3.2).
7. A change elsewhere to another field SHALL NOT close editor or be overwritten by save.
8. WHEN user opens that editor again or a save succeeds THEN old error and note SHALL go.

### Requirement 6: Places and widths

1. R1 to R5 SHALL hold on item page, in board item dialog and on phone (< 640 px).
2. Phone SHALL show Agent and model row (D5) and use touch-size controls and bottom sheets as Edit page does.
3. In 200 px Details column (F11) every editor, error, note and reason SHALL be fully readable and usable: no sideways scroll, no control cut off or off screen.
4. Card with open editor SHALL pass axe with no violations, light and dark.

## Constraints

- Reuse Edit page code: field list and diff `web/src/form/state.ts`, locks `web/src/form/locks.ts`, errors `web/src/form/errors.ts`, texts `web/src/form/text.ts`, pickers `web/src/assign/Pickers.tsx`. No second copy of a rule, option list or message.
- First-load size near limit: no new static import on entry graph, no raised size in `web/scripts/size-limits.mjs` without coordinator's yes with numbers. Never trade feature for size.
- No new dependency.
- Neighbours: PR #247 (item header chip), item it_6854bc2ffe (`web/src/shell`, Settings). Avoid their files.
- No UI text exposing internal switch state (project ruling).
- Tests: no more than needed, none on wall-clock time.
- Before verdict: screenshots of view and edit state attached to item: dialog, item page, phone, light and dark.

## Changelog

- 2026-12-24: first draft.
- 2026-12-24: R3.2, R5.6: each lock reason shows once per card, naming its fields, not in every row (note #1).
