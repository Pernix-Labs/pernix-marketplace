---
status: approved
createdAt: 2026-12-18T19:36:28Z
updatedAt: 2026-12-18T19:51:00Z
approvedAt: 2026-12-18T19:51:48Z
---

# Requirements: Priority, size and category on items

**Spec ID:** 2026-12-18-priority-size
**Item:** it_f18cf41106

## Introduction

Every item gets priority (Low, Medium, High, Urgent) and size (Tiny, Small, Medium, Large). Foreman sets both, human can change both in web app. Draft and Planned columns sort by priority, then size, then age. Foreman's start sweep uses same order.

Every item also gets category (Feature, Bug, NFR, Chore). It says what kind of work item is. Type says how it is executed. Category follows same paths as size, without effect on order.

"Size" is the effort the human asked for. `effort` already means agent's reasoning effort (F1), so name stays free of it.

Marks: **[item]** = decided in item description. **[req]** = decided here, open to correction.

## Facts

Code read at `38fd16da`.

- **F1.** `effort` on an item = reasoning effort of its agent, editable in Draft and Planned only, by human and foreman (`crates/pernix-model/src/item.rs:34`, `crates/pernix-rules/src/fields.rs:58`).
- **F2.** Agent per role: value the human set changes by another actor only with human's quote, else `HumanWordRequired`, exit 10 (`crates/pernix-rules/src/role_agent.rs:38`, `crates/pernix-model/src/role_agent.rs:172`).
- **F3.** All columns sort by `statusSince` ascending, then id (`web/src/board/order.ts:18`). A column keeps its card slots until a card enters or leaves or the filter changes (`web/src/board/order.ts:22`).
- **F4.** Manual's start sweep orders by dependencies, then oldest `createdAt` (`src/pernix/agents/pernix-foreman.src.md:182`). `pernix item list --json` has `statusSince`, no `createdAt` (`crates/pernix-model/src/wire.rs:765`).
- **F5.** `item.md` reader refuses unknown keys (`crates/pernix-store/src/item_io.rs:398`). Older `pernixd` then lists item as unreadable and never rewrites, quarantines, commits or pushes it (`docs/architecture/store.md:93`).
- **F6.** Two precedents for new stored data: Auto Merge wrote at once, with "upgrade together" (`docs/architecture/store.md:93`). Role agents read first, write one release later (`crates/pernix-model/src/role_agent.rs:17`).
- **F7.** CLI and daemon with different `PROTOCOL` refuse each other, CLI exits 4 (`crates/pernix-cli/src/conn.rs:12`).
- **F8.** Type changes in Draft and Planned only (`crates/pernix-rules/src/fields.rs:72`).
- **F9.** Largest emitted foreman manual is 28 189 B (`pernix/agy/agents/pernix-foreman.md`), cap 28 195 B (`tests/unit/pernix-manuals.test.mjs:160`).

## Goals

- **G1.** Human and foreman can read and set priority, size and category of every open item, in web app and CLI.
- **G2.** Draft and Planned show next work first. Foreman starts Planned items in that order.
- **G3.** Priority the human set holds until human says otherwise.

## Non-goals

- **NG1.** Scores, weights, drag to reorder, new page. [item]
- **NG2.** Board filter on priority, size or category. Order already puts urgent items on top, existing filters stay. [req; category: item]
- **NG3.** New order in any column but Draft and Planned. [item]
- **NG4.** Automatic size estimate, or bulk fill of existing items. Foreman sets open ones after release. [item]
- **NG5.** New watch line or doorbell for a priority, size or category change. [req]

## Requirements

### Requirement 1: Values

1. Priority SHALL be one of `low`, `medium`, `high`, `urgent`. Size SHALL be one of `tiny`, `small`, `medium`, `large`. Web app SHALL show them as Low, Medium, High, Urgent and Tiny, Small, Medium, Large. [item]
2. Field SHALL be named "Size" / `size` in web app, CLI and data, never "Effort". [item]
3. Allowed sizes [item]: Task `tiny` only. Spec `small`, `medium`, `large`. Spike any of the four.
4. IF a create or edit gives a size the item's type does not allow THEN daemon SHALL refuse it (CLI exit 10), name the allowed sizes and change nothing.
5. Once set, a priority, size or category SHALL NOT be cleared back to unset. [req]
6. Category SHALL be exactly one of these, named "Category" / `category` in web app, CLI and data [item]:
   - `feature`, shown as Feature: something new or changed for the user.
   - `bug`, shown as Bug: something works wrongly.
   - `nfr`, shown as NFR: how well it works: speed, security, accessibility, reliability.
   - `chore`, shown as Chore: upkeep a user never notices: releases, pins, unreliable tests, refactoring, internal docs.
7. Any type SHALL allow any category. [item]

### Requirement 2: Who sets and changes

1. Human and foreman SHALL be able to set all three fields on create and change them later. Any other actor SHALL be refused (`ActorNotAllowed`). [item; refusal of others: req]
2. All three fields SHALL be editable in every status except Done and Abandoned, unlike `effort` (F1), so foreman can fill items already in progress. [req]
3. Priority counts as human-set WHEN its last set was one of these, else not [req: create and quote cases]:
   - Human gave it on create or in an edit. 3.1 default does not count.
   - Foreman gave it in `pernix item edit --priority <p> --quote "<verbatim>"`. This SHALL count, and be recorded in history, also when value stays the same.

   `--quote` of `pernix item create` approves the item itself and SHALL NOT make its priority human-set. WHEN human's words also name a priority, foreman follows create with the edit above.
4. IF foreman changes a human-set priority without a quote THEN daemon SHALL refuse with `HumanWordRequired` (exit 10) and change nothing. With `--quote "<verbatim>"` it SHALL accept. [item]
5. Size SHALL have no such protection: it is foreman's estimate, and history shows who changed it. [req] Category SHALL have none either, for the same reason: history shows who changed it. [item]
6. WHEN any of the three fields changes THEN item history SHALL record old value, new value, actor, and quote when given.

### Requirement 3: Create

1. IF create gives no priority THEN item SHALL get `medium`, and that value SHALL NOT count as human-set, also when human created it. [item: Medium; human create: req]
   > Note 2026-12-28 (it_07c4c879c4): 3.1 is outdated by it_1fecbd6608 (2026-12-26, PR #282): an item created without a priority is stored without one and shows no priority icon. It sorts as Medium (5.4).
2. WHEN a Task is created THEN its size SHALL be `tiny` without asking. [item]
3. IF foreman creates a Spec or Spike without a size THEN daemon SHALL refuse and name `--size`. [req]
4. Human, or an agent that is not foreman, SHALL be able to create a Spec or Spike without a size. Item then has no size until human or foreman sets it. [req: estimate is foreman's job]
5. Missing priority, size or category SHALL NOT block a move to Planned or a start. [req]
6. IF foreman creates an item of any type, Task included, without a category THEN daemon SHALL refuse and name `--category`. [item]
7. Human, or an agent that is not foreman, SHALL be able to create an item of any type without a category. Item then has no category until human or foreman sets it. [item: human; other agents: req, same rule as 3.4]

### Requirement 4: Type change

1. WHEN type changes to Task THEN size SHALL become `tiny`. [item]
2. IF type changes from Task to Spec and no size is given with the change THEN daemon SHALL refuse, name the allowed sizes and change neither type nor size. [item]
3. Spike to Spec SHALL follow 4.2 when Spike is `tiny`, else size stays, unset included. Change to Spike SHALL keep size. [req]
4. Type change SHALL NOT change priority.
5. Type and its new size SHALL be saved as one change, in CLI and web app.
6. Type change SHALL NOT change category, unset included [item], and SHALL never ask for one or be refused because it is missing [req].

### Requirement 5: Items without values

1. `pernixd` SHALL load items made before this change and SHALL NOT write to them because values are missing. Sealed items SHALL keep their bytes and seal. [item]
2. A Task without a stored size SHALL show and sort as Tiny. [req]
3. Other missing values SHALL show as "Not set" on item page and `-` in CLI text, be absent from card, and be absent or `null` in JSON. [req] Same for a missing category, on every type. [item]
4. In Draft and Planned, missing priority SHALL sort as Medium and missing size after Large. [req: old items are not buried below Low]

### Requirement 6: Order

1. Draft and Planned SHALL sort by: priority (Urgent first), size (Tiny first), age (oldest first), id. [item; id tie-break as today]
2. Age SHALL be `statusSince`, as board uses today (F3), not creation time. [req]
3. Other columns SHALL keep today's order. [item]
4. WHEN priority, size or type of a card in Draft or Planned changes, from any client, THEN column SHALL re-sort without reload. Other field changes SHALL keep slots as today (F3).
5. Order SHALL be the same with a filter on, and on phone and wide screen.
6. Category SHALL NOT affect the order of any column or of the start sweep. [item]

### Requirement 7: CLI

1. `pernix item create` and `pernix item edit` SHALL take `--priority`, `--size` and `--category`. `item edit` SHALL take `--quote` for 2.4.
2. `pernix item list` and `pernix item show` SHALL give all three values, as text and with `--json`.
3. Everything the human can do with the three fields in web app SHALL be possible for foreman in CLI, within 2.4. [item]

### Requirement 8: Web app

1. Card SHALL show priority, size and category in every column, at 390 px and wide screen, without cutting off id, type or flags.
2. Item page SHALL show all three, at 390 px and wide screen.
3. Priority and category SHALL always be readable as a word. Colour or icon may only add to it. [item]
4. Card's accessible name SHALL include all three values, each with its field name, since "Medium" exists in both priority and size.
5. Human SHALL change all three in the existing create and edit form, as agent and effort today. No second editor on item page. [req]
6. Form SHALL offer only sizes allowed for chosen type. Task SHALL show Tiny, not editable. Task to Spec SHALL ask for a size before save.
7. Create form SHALL start with priority Medium. Left untouched, it follows 3.1. For a Spec or Spike, size SHALL start as "Not set" and may stay so (3.4). Category SHALL start as "Not set" for every type and may stay so (3.7).
   > Note 2026-12-28 (it_07c4c879c4): 8.7 "Create form SHALL start with priority Medium" is outdated by it_1fecbd6608 (2026-12-26, PR #282): the create form starts with no priority (`web/src/form/state.ts:139`), and an item created without one is stored without one.
8. Saving other fields of an item without values SHALL NOT write a priority, size or category.

### Requirement 9: Foreman manual and skill

1. Manual SHALL tell foreman to set size from its own estimate and priority from human's instructions, Medium when there are none, on create and on an item another actor created without a size. [item]
2. Manual SHALL say a human-set priority changes only with human's `--quote`. [item]
3. Start sweep SHALL take Planned items in order of 6.1, 6.2 and 5.4. This replaces oldest `createdAt` (F4). [item]
4. Dependencies SHALL win: an item with `blocked` flag is not started, whatever its priority. An order the human named SHALL still win over 6.1. [item; named order: as today]
5. `pernix` skill SHALL list the new flags, allowed sizes per type, the four categories and the refusals (1.4, 2.4, 3.6).
6. Emitted manuals SHALL stay within their size caps (F9: 6 B left). Shorten text first. Raising a cap is foreman's ruling.
7. Manual SHALL say in one or two lines how to choose a category (1.6), within 9.6. [item] Foreman sets it on create and on an item another actor created without one. [req: as size in 9.1]

### Requirement 10: Older versions

1. Older `pernixd` that syncs an item with any of the three fields SHALL at worst show that item as unreadable (F5). It SHALL NOT change, drop or push over the item by itself, and other items SHALL stay usable. One known limit is accepted, and `docs/architecture/store.md` and PR release notes SHALL carry it word for word [foreman ruling msg_e66028b8516c, O1; category: msg_41d408bba59a]:

   > An older `pernixd` never changes an item by itself. But when the same item is edited on an older and on an upgraded clone between two syncs and the older edit is the last, the item loses its new priority, size and category. The history keeps them, and setting them again repairs it.
2. After that `pernixd` is upgraded, item SHALL load with its values, without repair.
3. CLI and daemon of different versions SHALL NOT drop a given priority, size or category silently: they refuse each other (F7).
4. `docs/architecture/store.md` section Upgrade SHALL describe 10.1 to 10.3.
5. The release that adds the fields SHALL also write them, with no read-only release before it. [foreman ruling msg_7c779a73bc82, Q1 O1: human has one machine, others get "upgrade together" note, as Auto Merge and Auto Approve; holds for category too: msg_41d408bba59a]
6. PR release notes SHALL say: upgrade `pernix` and `pernixd` together on every clone that shares the repo's `pernix` branch; until then an older `pernixd` shows items with the new fields as unreadable; and the known limit, in the text of 10.1.

## Constraints

- Change in stored format stays readable by new `pernixd` for every existing item, sealed ones included.
- No new dependency.
- No more tests than necessary, none that depends on time.
- Implementation waits for it_a04f907789 and it_ed724e9415.

## Changelog

- 2026-12-18: first draft.
- 2026-12-18: Q1 ruled O1 (10.5, 10.6), open questions removed. 2.3 settles priority given on create and which quote counts.
- 2026-12-18: 10.1 and 10.6 corrected: known limit when same item is edited on older and upgraded clone between two syncs (foreman ruling msg_e66028b8516c).
- 2026-12-18: category added as third field (human: "add category to the priority and size spec"; foreman msg_41d408bba59a). New 1.6, 1.7, 3.6, 3.7, 4.6, 6.6, 9.7; category named in existing criteria where it follows size. Rules for priority and size unchanged.
- 2026-12-28: notes under 3.1 and 8.7: both outdated by it_1fecbd6608 (it_07c4c879c4).
