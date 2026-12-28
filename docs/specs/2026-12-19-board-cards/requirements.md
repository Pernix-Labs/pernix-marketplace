---
status: approved
createdAt: 2026-12-19T17:43:24Z
updatedAt: 2026-12-19T17:44:30Z
approvedAt: 2026-12-19T17:44:30Z
---

# Requirements: New board cards (direction A, icon row)

**Spec ID:** 2026-12-19-board-cards
**Item:** it_3e282aae61

## Introduction

Board cards show main details as icons in fixed places. Cards not started show agent, model and effort of next start. Human chose direction A in Spike it_0e2bd0f925.

Item description is binding. Report = `board-cards-design.md`, sheet = `board-cards-build-sheet.md`, pictures = attachments of the item. Report and sheet hold exact shapes, styles and texts. This doc does not repeat them.

"(decided here)" marks behaviour neither item nor report fixes.

## Facts

- **F1.** Card today: id, shield on finished cards with matching seal, type word, "Replaced", title, chips for category/priority/size, flags, assignee, doc marks (`web/src/board/Card.tsx:126-167`). Title stops after two lines (`web/src/board/board.css:249-256`).
- **F2.** Card link covers whole card, also the first row (`web/src/board/board.css:225-230`). Only the copy button sits above it (`board.css:205-207`). Drag starts anywhere on a movable card except the copy button (`web/src/board/drag.ts:165-169`). Phone: long press opens Move to (`drag.ts:224-230`).
- **F3.** Link's spoken name replaces all text inside the link (`Card.tsx:70-87`, `:139`).
- **F4.** Board data has item's own `agent` and `model`, no effort, nothing from project or global settings (`crates/pernix-model/src/wire.rs:774-813`).
- **F5.** For a started item, board data pairs the assigned terminal with item's own agent and model, not those of the agent that started. Item without own agent gives `unknown` (`crates/pernix-engine/src/core.rs:1899-1907`, `crates/pernix-store/src/index.rs:505-514`).
- **F6.** Next start takes first entry found: one start, item, project, global, built-in (`claude`, `opus`, medium). Entry is one unit: no model or effort borrowed from a lower level (`crates/pernix-model/src/role_agent.rs:54-78`, `:180-199`). An entry therefore always exists, but the start can still refuse it.
- **F7.** Start refuses for missing agent in two cases: item has own model or effort but no own agent; or Orca does not list the agent. While Orca's list is unavailable, an unlisted agent passes (`crates/pernix-rules/src/role_agent.rs:169-194`, `crates/pernix-rules/src/matrix.rs:121-127`).
- **F8.** Started agent's record has agent and model (model can be empty), no effort (`crates/pernix-model/src/actor.rs:21-28`). Global entries keep every change with its time (`crates/pernix-engine/src/board.rs:28-30`), project entries too (`crates/pernix-engine/src/project.rs:306-321`).
- **F9.** Moving a started item back to Planned clears the assignee. Moving it back to Draft ends the work but keeps the old assignee (`crates/pernix-rules/src/transition.rs:637-664`, `crates/pernix-rules/src/table.rs:317-334`).
- **F10.** Effort is free text from Orca: 1-16 characters, not only the five known levels (`crates/pernix-model/src/item.rs:169-183`).
- **F11.** Spec with QA skipped holds no test cases (`crates/pernix-rules/src/docs.rs:208-217`). Board data has `gates` and `skips`. Card draws all four marks for every Spec, none for a Task (`Card.tsx:164`).
- **F12.** Contrast fault 1: approved mark uses white letters in both modes (`web/src/ui/atoms.css:86-89`). Same style is used in the item's Docs tab (`web/src/docs/TabPips.tsx:21`, `web/src/docs/DocHead.tsx:181`).
- **F13.** Contrast fault 2: every card gets opacity 0.55 while the connection is not ready (`web/src/board/board.css:271-273`, `BoardPage.tsx:228`).
- **F14.** Shared parts: `FlagChip` and `Assignee` also in Needs you (`web/src/needs/NeedsPage.tsx:185-186`), `Assignee` in form and move dialog, "Pending review" text in Docs tab and rule texts (`web/src/text/labels.ts:96-111`).
- **F15.** Loading card is four plain lines, other shape than the card (`BoardPage.tsx:481-493`).
- **F16.** App has no tooltip component.

## Goals

- **G1.** Each detail has one fixed place on every card, as in the pictures.
- **G2.** Human sees which agent, model and effort a card uses or will use, without opening it.
- **G3.** Every icon can be explained by mouse, keyboard, screen reader and on a phone.
- **G4.** Card text reaches contrast 4.5:1, icons and marks 3:1, in light and dark.

## Non-goals

- **NG1.** Item page, Needs you list, forms, new filters, files in `design/`.
- **NG2.** "Selected" card state. Board has no selection.
- **NG3.** Docs tab contrast (F12). It must look as before. Same fault stays there.
- **NG4.** New text in `pernix board` CLI output. New data is in its `--json`.

## Requirements

### Requirement 1: places on the card

1. THE card SHALL show, in this order: row 1 type icon, id, then at the right edge priority, size, category icons; row 2 title; row 3 flags; row 4 agent, model, effort at the left, doc marks at the right.
2. THE card SHALL show type icon, id and title on every readable item of type Spec, Task and Spike in every status.
3. IF priority is Medium or not set THEN THE card SHALL show no priority icon.
4. IF size is not set, or is Tiny on a Task, THEN THE card SHALL show no size icon. Tiny on a Spec or Spike is shown.
   > Note 2026-12-28 (it_07c4c879c4): 1.3 and 1.4 are outdated by the human's decision in it_1fecbd6608 (2026-12-26, PR #282): "The only case where they should not be shown is if they were never set." A card shows Medium and Tiny like every other value, and no icon only for a value never set.
5. IF category is not set THEN THE card SHALL show no category icon.
6. IF a row has no content THEN THE card SHALL leave no empty row.
7. THE card SHALL show the full title at every length. Long titles, names without spaces and many flags make the card taller. Nothing is cut off or overlaps at card widths 200, 256 and 358 px, nor at 358 px with text at 200 %.
8. WHEN an item cannot be read THE card SHALL look and work as today.

### Requirement 2: flags and card states

1. THE card SHALL show all flags of the item with word and age, most serious first: Tampered, Needs attention, Waiting on you, Waiting on foreman, Blocked, Paused.
2. Only Needs attention, Tampered (both red) and Waiting on you (orange) SHALL have a solid colour and colour the card edge. Tampered's edge is dashed. With several, the most serious sets the edge (decided here).
3. WHEN an Abandoned item was replaced by another THE card SHALL show "Replaced" in the flag row, after any flag, never cut off.
4. Done and Abandoned cards SHALL have a light title and a flat background, and no shield. WHEN their saved files changed THE card SHALL show Tampered.
5. Hover, keyboard focus, dragging, read-only and offline SHALL look as in `03-all-states-*`. Focus takes the edge colour, flag stays visible.
6. A card that cannot be dragged because pernixd refuses writes to the item SHALL have the flat background of "Read-only".

### Requirement 3: agent, model and effort

1. WHILE an item is in Draft or Planned, or is open without an assignee, THE card SHALL show agent, model and effort of the next start's Coordinator entry (F6), with dashed frame, grey text and the word "planned". An old assignee left on a Draft or Planned item is not shown (decided here, F9).
2. WHILE an agent is assigned in Specifying, In Progress, Code Review, QA or PR THE card SHALL show the agent and model that really started, full logo, dark text. Later changes of project or global settings do not change it.
3. In the same statuses THE card SHALL show the effort chosen for its start: one-start choice, else item's own entry, else the settings valid at that time. IF the started agent is not the agent of that entry, or the effort cannot be determined, THEN no effort is shown (decided here).
4. IF the started agent's model is not recorded THEN THE card SHALL show the model of the entry in 3.3 under the same conditions, else the agent's name (decided here).
5. THE dot on the logo SHALL be filled green for working, hollow for idle, red for blocked or gone. No dot when the state is unknown.
6. WHEN the human is the assignee and 3.1 does not apply THE card SHALL show avatar and "You", no effort.
7. Done and Abandoned cards SHALL show the last assigned agent by the rules 3.2-3.4, grey text, no dot. IF nobody is assigned THEN no agent, model or effort is shown.
8. IF the next start would be refused because it has no usable agent (F7) THEN THE card SHALL show an empty dashed frame and the words "No agent", without model, effort or "planned" (decided here). Tooltip gives the reason in plain words: "No agent chosen for the next start. Choose one on the item page." or "Orca does not list <agent>. Choose another agent on the item page."
9. IF only the model or effort would be refused THEN THE card SHALL still show the planned entry. Item page and the start say what is wrong, as today (decided here).
10. IF no model is set THEN THE card SHALL show the agent's name instead: Claude, Codex, OpenCode, Antigravity, others as written.
11. THE card SHALL show short model names by the report's five rules. Examples that must hold: `claude-opus-5-5` "Opus 5.5", `claude-haiku-4-5-20251001` "Haiku 4.5", `opus` "Opus", `anthropic/claude-sonnet-5-5` "Sonnet 5.5", `gpt-5.6-luna` "GPT-5.6 Luna", `openrouter/vendor/new-model-v4` "new-model-v4".
12. THE effort icon SHALL have five levels: low, medium, high, xhigh, max. Any other level is shown as its word (decided here). No effort set: nothing shown.
13. Neighbouring effort levels SHALL be clearly different at real card size, in the same place, in light and dark. PR shows all five levels at real size in both modes. Foreman judges from that picture.

### Requirement 4: doc marks

1. A Spec with at least one written doc SHALL show R D C T. IF QA is skipped THEN no C.
2. IF none of a Spec's docs is written THEN THE card SHALL show no marks.
3. A Task SHALL show only C, once its test cases are written. Before that, nothing (decided here, same rule as 4.2). IF QA is skipped THEN nothing.
4. A Spike SHALL show no marks.
5. Missing, Draft, Waiting for approval, Approved and Changes requested SHALL look as in the report, different by shape and not only by colour.

### Requirement 5: board data

1. pernixd SHALL send for each readable item what Requirements 3 and 4 need, including the "no usable agent" case, to every reader of the board, human or agent.
2. THE planned entry on the card SHALL equal the entry the start would use at that moment, for each level: item, project, global, built-in.
3. WHEN the item's own entry, or a project or global entry, changes THEN an open board SHALL show the new planned agent without a page reload.

### Requirement 6: tooltips and spoken names

1. WHEN the mouse points at a type, priority, size, category, effort, agent or doc icon THE card SHALL show a tooltip for that icon. Texts: "Spec", "Priority High", "Size Large", "Category Bug", "Effort medium", "Claude, claude-opus-5-5, working" (full model name; "planned" before the start; no state word when finished or unknown), "Design: Waiting for approval" (one per mark).
2. WHILE a card has keyboard focus, Right and Left arrow SHALL move through its icons one by one and show the same tooltip. A screen reader says it. Tab goes on to the next control as today, so icons add no Tab stops (decided here: a board can hold over 60 cards).
3. WHEN Escape is pressed, focus leaves the card, the board scrolls or a press starts THEN the tooltip SHALL close. Escape leaves focus where it was.
4. THE tooltip SHALL be fully visible inside the window, also at column and window edges.
5. Click on an icon SHALL open the item, also in a new tab with the usual keys. Enter opens the item also while an icon's tooltip is shown.
6. Drag started on an icon SHALL drag the card. Copy button, M key and right-click SHALL work as today.
7. THE card's spoken name SHALL contain id, type, title, every shown icon with its name, flags with age, agent, short model, effort, "planned" or agent state, doc marks with state, and the status. Hidden details (Medium, Tiny on a Task, no docs) are not spoken (decided here).
8. THE keyboard hint of a card SHALL also name the arrow keys. A card that cannot be moved SHALL not be told to press M.
9. On touch there SHALL be no tooltip. Tap opens the item, long press opens Move to, as today.

### Requirement 7: icon sheet

1. THE board SHALL have a button "What the icons mean" next to the filters, on wide screens with its words, on the phone as an icon with that spoken name and a touch area of at least 44 by 44 px.
2. WHEN the button is pressed THE board SHALL show every icon with name and meaning for type, category, priority, size, effort and docs, as in `04-icon-sheet-*`, and the planned frame and the state dots (decided here: phones have no other explanation for them). It says that Medium, and Tiny on Tasks, are not shown on cards.
3. THE sheet SHALL use the same icons as the cards, scroll at 390 px without cut text, close with its close button and Escape, and return focus to the button.
4. Opening or closing the sheet SHALL change no filter, scroll position or chosen status.

### Requirement 8: loading, offline and contrast

1. THE loading card SHALL have the rows, padding and edge of a new card with a one-line title and no flag, on wide screens and the phone.
2. Letters on approved marks on cards SHALL reach 4.5:1 in light and dark (fault 1).
3. WHILE the board is offline or reconnecting THE cards SHALL keep full text strength, show the offline look and not be draggable (fault 2). Id reaches 4.5:1 in light and dark.
4. All other card text SHALL reach 4.5:1, icons and marks 3:1, in both modes and all card states.

### Requirement 9: rest of the app

1. Item page with Docs tab, Needs you list, forms, dialogs, projects, system and settings SHALL look and read as before, also when they use the same parts or the same board data.
2. Filters, search, sort order, cards per column, status switcher and swipe SHALL work as before.

## Constraints

- Compare built cards with the pictures in light and dark at 1440 and 390 px. PR shows screenshots of the real app. Where effort bars differ from the pictures, 3.13 wins.
- Bundle size: measure. If a limit is exceeded, ask the foreman with numbers. Never drop a function for size.
- Only needed tests, none that depend on time.
- No new dependency. No text that exposes internal switch state.
- Item's "Rules for this repo" apply.

## Changelog

- 2026-12-19: first version.
- 2026-12-28: note under 1.4: 1.3 and 1.4 outdated by it_1fecbd6608 (it_07c4c879c4).
