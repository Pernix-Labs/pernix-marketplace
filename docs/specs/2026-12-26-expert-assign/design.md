---
status: approved
createdAt: 2026-12-26T05:44:00Z
updatedAt: 2026-12-26T10:18:57Z
approvedAt: 2026-12-26T10:19:34Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Assign experts to an item, with suggestions

**Spec ID:** 2026-12-26-expert-assign
**Requirements:** [requirements.md](./requirements.md)
**Base:** [experts design](../2026-12-24-experts/design.md): screens 3 and 4, D10, D14, Appendix B. [expert-settings design](../2026-12-26-expert-settings/design.md): D9, D12. Only differences stand here.

## Overview

Item gets own append-only file of expert assignments. One item route folds it, joins it with shared lookup and Expert chats, and adds suggestions by word match. UI and CLI read same view. pernixd makes start lines: in assignee prompt, and in the plan that `pernix role start` gets back.

```mermaid
flowchart LR
  P[Person or foreman] -->|POST experts| D[pernixd]
  D --> F[(items/id/experts.jsonl)]
  F --> V[Item experts view]
  L[Shared lookup it_987ccdc321] --> V
  C[(consultations.jsonl)] -->|asked count| V
  T[Title, description] -->|word match| V
  V --> UI[Experts panel, dialog]
  V --> CLI[expert list --item]
  V --> S[Start lines]
  S --> A[Assignee prompt]
  S --> R[pernix role start]
```

## Decisions

- **D1. Own file, no new history op.** Assignments go to `items/<id>/experts.jsonl`, as project experts have own file (experts D10).
  - **Older pernixd (foreman point 3): skips it and keeps it.** Item load opens named files only (`crates/pernix-store/src/item_io.rs:67-76`), scan flags only files git calls changed (`crates/pernix-store/src/repo.rs:1413-1432`), merge unions any `.jsonl` (`crates/pernix-store/src/merge.rs:283`), seal hashes every file (`crates/pernix-store/src/seal.rs:58`). Item loads there as before, without assignments.
  - **Rejected: new op in `history.jsonl`.** An older pernixd refuses the whole item: `OpDto` is a closed list (`crates/pernix-store/src/lines.rs`), item turns `Corrupt` for good (`docs/architecture/store.md:117`).
- **D2. Lines.** `assigned {expert, part}`, `changed {from, expert, part}`, `unassigned {expert}`, each with idempotency key, time, author, channel. Read leniently, as `load_consults` (`item_io.rs:870`): a line this version can't decode is skipped. Fold in order (time, key), one row per expert, last line wins. So two computers that assign at once still give one row (R1.3).
- **D3. Id, not name (R2.3).** Record stores expert's id. Expert added again with same name is a new expert: old row stays "Removed from the project", new one shows under Suggested or can be assigned. Live project expert with same name stands in for an assigned global expert that is here or only on another computer (removed rows stay as above), and Unassign and Change on such a row write one line for every id folded into it.
- **D4. Stored with the id.** Name and agent unit at assignment, plus computer name for a global expert. Another computer can't look those up. A live expert always shows its current name (R2.1).
- **D5. Row state,** from shared lookup, first that fits:

| State | When | Row text | Buttons |
| --- | --- | --- | --- |
| `here` | Project expert live, or global expert live here | none, or "Can't run: …" as Settings | Change, Unassign |
| `removed-project` | Project expert no longer live | Removed from the project | Unassign |
| `removed-computer` | Global expert that this computer's global history knows, no longer live | Removed from this computer | Unassign |
| `only-on` | Global expert that this computer's global history doesn't know | Only on mac-7f3a | Change, Unassign |

- **D6. Lookup boundary.** This item needs three results: project, global here, only on another computer (which one). Lookup by name resolves the CLI's `<name>`. Rows need the same answer by id: from the expert lists that lookup reads. Final shape comes from it_987ccdc321 (Q1). Only `row_state` and the CLI's name step touch it. Computer name alone never decides: it can change, id in the global history does.
- **D7. History (R1.9).** Item view adds assignment lines to shown History, by time, where it builds `HistoryView` (`crates/pernix-engine/src/core.rs:2920`). `Op` gains three variants. Writer of `history.jsonl` refuses them, so they never land there.
- **D8. Suggestions.** Pure function in `pernix-rules`. Splits on anything not letter or digit, ignores case, compares whole words of title and description with words of expert name and "Ask it about". Skips a small fixed list of everyday words. Nothing more: no stems, no scores, no limit. Title before description, first match is the reason, word spelled as in the item. Only live experts that are not assigned. Computed on read, never stored.
- **D9. Everyday words (fixed list):** a, about, all, an, and, are, as, at, be, by, can, do, for, from, has, have, how, i, in, into, is, it, its, new, no, not, of, on, one, or, our, so, that, the, their, them, then, they, this, to, up, use, was, we, what, when, which, who, will, with, you, your, http, https, www, com.
- **D10. Start lines.** One pure function in `prompt.rs` makes a line per `here` expert of the part and the whole item. "Can't run" does not remove a line: sign-in may be fixed before the ask.
  - Assignee: whole-item experts, before STANDARDS. Coordinator's lines are followed by one pass-on line (R5.3): `start_prompt` has no size cap.
  - Role start: `RoleStartPlan` (`crates/pernix-model/src/wire.rs:1501`) gains `experts: Vec<Box<str>>`, absent when empty. CLI appends lines to the coordinator's text. Coordinator adds nothing by hand.
  - No expert: both prompts stay byte for byte as today.
  - Roles: product = Requirements, architect = Design, qa = Test cases, teamlead = Tasks.
- **D11. Rights (R1.6).** Checked in pernixd: human or foreman, as project experts (`crates/pernix-rules/src/project.rs:336`). Refusal tells others to ask the foreman. `PERNIX_EXPERT_RUN` guard refuses experts.
- **D12. Parts of an item (R1.2).** Whole item always. Spec: Requirements, Design, Tasks, and Test cases unless QA is skipped. Task: Test cases when QA is declared yes. Spike: Whole item only. Route gives the list, so UI and CLI match. IF item type changes later, row keeps its old part, Change offers current ones.
- **D13. Suggested look (R3.2).** Own heading, dashed frame, muted text, only Assign. Assigned: solid rows. Colours from existing tokens.

## Code reuse

- **Append path:** `append_consult`, `load_consults` (`crates/pernix-store/src/item_io.rs:870-907`). `JSONL` and `Persisted::jsonl` gain a ninth slot.
- **Route neighbours:** `crates/pernix-api/src/consult.rs`, `routes.rs:211-213,293`.
- **Live update:** `EventLog::consultation` (`crates/pernix-engine/src/events.rs:373`): UI stream only, no doorbell. Same after a sync (`core.rs:3614`).
- **Availability:** route and `mark` of expert-settings D9 (`crates/pernix-cli/src/expert.rs:307`).
- **Web:** `px-panel`, `useConsultations` pattern, `askerRole` names (`web/src/item/ExpertChats.tsx`), `Select` with `avatar`, `Overlay` with `contentHeight` on desktop (expert-settings D12).

## Components and interfaces

### Backend

- `pernix-model`: `ExpertAssignLine`, `ItemPart`, view types, three `Op` variants, `RuleError::{ExpertAlreadyAssigned, ExpertNotAssigned, PartNotOnItem}`.
- `pernix-rules/src/expert_assign.rs` (new): `fold`, `check`, `parts_of(item)`, `suggest(title, description, experts)`.
- `pernix-store`: load and append of `experts.jsonl`. Sealed item refuses.
- `pernix-engine`: view, append, event `item-experts`, start lines.
- `PROTOCOL` stays: only additions.

### CLI

```text
pernix expert assign <name> --item <id> [--part whole|requirements|design|test-cases|tasks]
pernix expert change <name> --item <id> [--to <name>] [--part <part>]
pernix expert unassign <name> --item <id>
```

- `--part` default: `whole`. `change` needs `--to` or `--part`.
- `change` and `unassign` find `<name>` among item's assigned rows, so a removed expert can be unassigned. Two rows with that name: the live one is taken.
- `expert list --item`: "Assigned:" and "Others:". Without `--item`: as today.
- `--json` with `--item`: each expert gains `assignment: {part, by, at, state, computer?}` or `suggested: {word, in}`.

### Web

- `web/src/item/Experts.tsx`: panel, above Expert chats. Loaded with the item's lazy parts, entry's static graph gains nothing.
- `web/src/item/ExpertAssign.tsx`: Assign and Change dialog, loaded on click. Expert list: assignable experts from the route. Change keeps the current expert in the list.
- Panel reads again on `item-experts`, `consultation`, project and item events.
- Read-only or offline: buttons disabled with the app's existing reason.

## Data and wire changes

- `items/<id>/experts.jsonl` (D1, D2). No migration.
- `GET /api/items/{id}/experts` → `{assigned, suggested, choices, parts}`. `assigned`: expert, name, description, agent, part, by, at, state, computer, asked `{count, lastBy, lastRole, lastAt}`. `suggested`: expert, name, agent, `reason {word, in: title|description}`. `choices`: live experts not assigned, project and global, each name once, project first.
- `POST /api/items/{id}/experts` `{assign|change|unassign}` with `Idempotency-Key`, human and CLI.
- `RoleStartPlan.experts`. UI event `item-experts`.
- Expert instructions are in none of these.

## Texts

Approved texts of Appendix B screens 3, 4, list and start line stay. New:

| Where | Text |
| --- | --- |
| Row, removed project expert | Removed from the project |
| Row, removed global expert | Removed from this computer |
| Panel, no expert exists | No experts yet. Add one in Settings. (Settings is a link, "Assign an expert" is hidden) |
| Every expert already assigned | All experts are assigned. (button disabled, this is its reason) |
| Suggestion reason | The title mentions cache. / The description mentions MongoDB. |
| Refused: already assigned | "PostgreSQL DBA" is already assigned to this item. Change it instead. |
| Refused: not assigned any more | "PostgreSQL DBA" is not assigned to this item any more. |
| Refused: expert removed | This expert was removed. Pick another one. |
| Refused: part | This item has no such part. Pick another one. |
| Refused: item done or abandoned | This item is closed. Its experts can't be changed. |
| Refused: other agents | Only the human or the foreman can assign experts. Ask the foreman. |
| History | assigned PostgreSQL DBA to Design · Architect / changed PostgreSQL DBA to Whole item / replaced PostgreSQL DBA with Mongo DBA on Whole item / unassigned PostgreSQL DBA |
| CLI list, assigned | PostgreSQL DBA (design, architect): … / Mongo DBA (whole item): … |
| CLI list, states | PostgreSQL DBA (design, architect, removed from the project) / (…, removed from this computer) / (…, only on mac-7f3a) |
| CLI list, suggested, under Others | Mongo DBA (suggested: the description mentions MongoDB): … |
| CLI done | Assigned "PostgreSQL DBA" to design on it_… / Changed … / Unassigned … |
| Coordinator, after its lines | Name such an expert in the brief of a worker that needs it. |
| Start line, whole item | Expert "PostgreSQL DBA" is assigned to the whole item. Ask it when it can help. Ask it about: … Run: … |

## Screens that change

Rendered headless with Playwright from a scratch prototype on the real web components and the e2e fake server. Each as `desktop-light`, `desktop-dark`, `phone-light` in [pictures](./pictures/):

1. **P1.** `page-*`: panel in its place, above Expert chats.
2. **P2.** `panel-assigned-*`, `panel-suggested-*`, `panel-empty-*`.
3. **P3.** `panel-removed-*`: project expert and global expert.
4. **P4.** `panel-elsewhere-*`: "Only on mac-7f3a" and "Can't run".
5. **P5.** `dialog-assign-*` (opened from a suggested row), `dialog-change-*`. No Required switch.

Differences from the approved pictures: no Required, new state marks, rows show agent and model as in Settings, buttons under the text on phone. Phone dialog is a sheet as high as its content.

Not rendered: load error, save refusal, closed item, "No experts yet".

## Error handling

| Case | Result |
| --- | --- |
| Expert removed while dialog is open | Save refused with text, input stays |
| Changed or unassigned elsewhere meanwhile | "not assigned any more", panel reads again |
| Two computers assign the same expert, then sync | One row, later line wins, both in History |
| Same request sent again (same key) | One line, same answer |
| Line can't be decoded | Skipped, other rows stay |
| Availability unknown or its read fails | No mark |
| Load fails | "Can't load the experts." with Retry |
| Role start: experts can't be read | Start goes on without lines, CLI warns on stderr |

## Unit tests

- `pernix-rules`: fold (change, unassign, two computers), parts per item type, suggest (everyday word, whole word, title first, assigned one left out).
- `prompt.rs`: whole-item line, no expert keeps today's bytes, removed and only-on left out.

## Integration tests

- `pernix-store`: append, load again, unknown line skipped.
- Daemon and CLI: assign, change, unassign, list text and JSON; other agent refused; closed item refused; role start prompt holds the line.
- Web: one e2e spec with panel, suggested Assign to dialog, refusal keeps input. Panel and dialog join existing axe spec.
- QA covers end to end.

## Open questions

1. **Q1.** Exact shape of shared lookup: open until it_987ccdc321's design is approved, foreman sends it. Design holds for the three results in D6.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: foreman rulings msg_26a47eb019cc, msg_fd33553624ce: project expert stands in for same-name global one (D3).
