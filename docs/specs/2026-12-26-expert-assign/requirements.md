---
status: approved
createdAt: 2026-12-26T05:41:12Z
updatedAt: 2026-12-26T05:42:40Z
approvedAt: 2026-12-26T05:43:18Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Assign experts to an item, with suggestions

**Spec ID:** 2026-12-26-expert-assign

## Introduction

Item it_6ecb454421. Experts can be created and asked, but not assigned. This spec adds assignment, suggestions, item Experts panel and start prompt line. Base: approved [experts design](../2026-12-24-experts/design.md) Screens 3, 4, D14, HQ1, Appendix B texts. Not designed again.

## Facts

- **F1.** No assignment or suggestion exists in code. `pernix expert list --item` prints all project experts under "Others:". (`crates/pernix-cli/src/expert.rs:242-250`)
- **F2.** Pernix writes the assignee's start prompt itself. (`crates/pernix-engine/src/prompt.rs:11`, `crates/pernix-api/src/start.rs:224`)
- **F3.** Product, architect, teamlead, qa start by `pernix role start` with a text the coordinator gives. Pernix adds no item data to it. (`crates/pernix-cli/src/start.rs:605-690`)
- **F4.** Workers of approved tasks, and a Task's worker, are started by the coordinator through Orca, not by `pernix role start`. (`crates/pernix-engine/src/prompt.rs:35,51`)
- **F5.** Item records refer to a project expert by id, not name. (`crates/pernix-rules/src/consult.rs:48-55`)
- **F6.** Item already shows Expert chats. (`web/src/item/ExpertChats.tsx`)
- **F7.** Settings and CLI already say when an expert can't run, and why. (`web/src/system/Experts.tsx`, `crates/pernix-cli/src/expert.rs:286-300`)
- **F8.** Approved Assign dialog picture has a Required switch. Required belongs to it_1398ec9ec3.

## Goals

- **G1.** Person or foreman assigns, changes, unassigns an expert on an item: desktop, phone, CLI.
- **G2.** Assigned and suggested experts are told apart at a glance.
- **G3.** Agent that starts on a part knows its experts and how to ask them.

## Non-goals

- **NG1.** Required switch, Required tag, "must ask" start line, flag: it_1398ec9ec3.
- **NG2.** Settings > Experts, global settings file, shared lookup by name: it_987ccdc321.
- **NG3.** Dismissing a suggestion (human, th_dbea0387c4).
- **NG4.** Assigning an expert by itself: a suggestion never assigns.

## Requirements

### Requirement 1: Assign, change, unassign

1. WHEN person or foreman assigns an expert to an item THEN system SHALL record expert, part, who and when on that item.
2. Part SHALL be Whole item, Requirements · Product, Design · Architect, Test cases · QA, or Tasks · Team lead (Q1). UI and CLI SHALL offer only parts that item has.
3. One expert SHALL have at most one assignment per item. A part SHALL take any number of experts.
4. WHEN person or foreman changes an assignment THEN system SHALL replace its expert, its part or both, and nothing else.
5. WHEN person or foreman unassigns an expert THEN item SHALL stop showing it as assigned. Past Expert chats SHALL stay.
6. WHEN any other agent tries to assign, change or unassign THEN system SHALL refuse and tell it to ask the foreman.
7. IF expert is unknown, removed, or already assigned to the item THEN system SHALL refuse and name the reason.
8. IF item is done or abandoned THEN system SHALL refuse changes. UI SHALL still show assigned experts, without buttons and without Suggested.
9. WHEN an assignment is made, changed or removed THEN item History SHALL show it with who and when.
10. Assignments SHALL survive a pernixd restart and sync with the item.
11. Person or foreman SHALL be able to assign a global expert (for all projects on this computer) as well as a project expert, in UI and CLI. Name SHALL resolve by the shared lookup of it_987ccdc321: project first, then global.

### Requirement 2: Expert changed later

1. WHEN an assigned expert is renamed or edited THEN item and later start prompts SHALL show its current name and "Ask it about" line (F5).
2. IF an assigned expert was removed from the project THEN start prompts SHALL NOT name it, and its row SHALL stay with "Removed from the project" and only Unassign (Q2).
3. WHEN an expert with the same name is added again THEN that row SHALL work again without a new assignment, unless the record stores the expert's id (F5). Then design SHALL state what happens.
4. IF an assigned expert can't run THEN its row SHALL say so with the reason Settings gives (F7). It SHALL stay assigned.
5. IF the shared lookup says an assigned expert exists only on another computer THEN its row SHALL show "Only on <computer>", in UI, CLI and `--json`. It SHALL stay assigned, with Change and Unassign.
6. IF an assigned expert exists only on another computer THEN start prompts on this computer SHALL NOT name it: asking it here is refused.

### Requirement 3: Experts panel on the item

1. WHEN person opens an item THEN UI SHALL show an Experts panel, on desktop and phone.
2. Panel SHALL show Assigned and Suggested as two groups, each with own heading and count. Suggested rows SHALL be visibly quieter by more than wording, in light and dark.
3. Each assigned row SHALL show expert name, part, and how often it was asked, last by whom and when, or "Not asked yet".
4. Each assigned row SHALL offer Change and Unassign (removed expert: R2.2). Panel SHALL offer "Assign an expert".
5. Each suggested row SHALL show name and why it is suggested, and offer only Assign. WHEN person clicks it THEN UI SHALL open the Assign dialog with that expert and Whole item chosen (Q3).
6. IF no expert is assigned THEN UI SHALL show the approved empty text. IF none is suggested THEN UI SHALL show no Suggested group.
7. WHEN assignments, experts or chats change elsewhere THEN open panel SHALL update without reload.
8. IF person can't write (read-only or offline) THEN buttons SHALL be disabled with reason.
9. Assign and Change dialog SHALL hold Expert and Part, and no Required switch (F8). IF save is refused THEN UI SHALL show why and keep the input.
10. IF neither project nor this computer has an expert THEN UI SHALL say so and where to add one.

### Requirement 4: Suggestions

1. WHEN a word of item title or description matches a word of an expert's name or "Ask it about" line THEN system SHALL suggest that expert.
2. Everyday words ("the", "with", "for") SHALL NOT count as a match.
3. Each suggestion SHALL name the matched word and whether title or description holds it.
4. System SHALL NOT suggest an expert that is assigned to the item, on any part.
5. WHEN title, description or experts change THEN suggestions SHALL follow. Unassigned expert that still matches SHALL be suggested again.
6. System SHALL store no suggestion and call no model for one.

### Requirement 5: Start prompt

1. WHEN an agent starts on a part THEN its start prompt SHALL carry one line per expert assigned to that part or to the whole item: name, "Ask it about" line, exact `pernix expert ask` command with item id.
2. This SHALL hold for the item's assignee (whole item only) and for every role that `pernix role start` starts (F2, F3), without the coordinator adding it by hand.
3. Line SHALL be the approved "not required" text. For a whole-item expert, the coordinator's line MAY add that it passes the expert on in the brief of a worker that needs it, if that fits the size caps (Q1).
4. IF no expert is assigned to the part THEN start prompt SHALL stay as today.
5. WHEN an assignment changes THEN running agents SHALL keep their prompt. Next start and `pernix expert list` SHALL show the change.
6. Code workers SHALL get no line of their own from Pernix (Q1, F4).

### Requirement 6: CLI

1. CLI SHALL let foreman and person assign, change and unassign with the same choices as UI.
2. WHEN `pernix expert list --item <id>` runs THEN it SHALL list assigned experts with their part under "Assigned:", all others under "Others:".
3. IF an assigned expert was removed from the project THEN that list, text and `--json`, SHALL still show its row with that state (Q2).
4. That list SHALL mark suggested experts with the reason, as information, never as an instruction to ask. Assigning one SHALL use the normal assign command, no command of its own (Q3).
5. `--json` SHALL give assignment, part, who, when, and suggestion reason.

## Constraints

- Texts: experts design Appendix B, screens 3 and 4. New text only where a requirement needs one, plain words for an 18-year-old.
- Changed screen: new pictures go to human (light, dark, phone).
- Existing accessibility checks cover panel and dialog.
- R1.11, R2.5 and R2.6 use the lookup it_987ccdc321 provides: call it, do not change it. it_987ccdc321 merges first. Work on project experts can start before.
- UI and CLI parity (ruling pe_968f6dbfa7).
- Item records written by this version SHALL NOT break an older pernixd on a synced computer.
- No more tests than necessary (ruling pe_1ddfadf6eb). Fakes and scratch dirs, no wall-clock tests.

## Rulings

Foreman, msg_9b32bfbfb0f8 (Q1-Q3), msg_6021b33e9004 (4).

1. **Q1.** Parts: Whole item and the four doc parts. A whole-item expert reaches code workers through the coordinator.
2. **Q2.** Assigned expert removed from the project: row stays with its state, in UI, CLI and JSON. Person sees why help is missing.
3. **Q3.** Assign on a suggested row opens the dialog with expert and Whole item filled in. Person picks the part in one step.
4. **Global experts.** This item covers assigning a global expert and "Only on <computer>" on an assigned row, on top of the shared lookup of it_987ccdc321.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: foreman rulings Q1-Q3 folded, with additions (R1.2, R2.2, R2.3, R3.5, R5.3, R5.6, R6.3, R6.4).
- 2026-12-26: foreman ruling msg_6021b33e9004: global experts and "Only on <computer>" (NG2, R1.11, R2.5, R2.6, R3.10).
