---
status: approved
createdAt: 2026-12-26T20:36:00Z
updatedAt: 2026-12-26T20:46:11Z
approvedAt: 2026-12-26T20:46:11Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Required consultation of an expert

**Spec ID:** 2026-12-26-required-consult
**Requirements:** [requirements.md](./requirements.md)
**Base:** [experts design](../2026-12-24-experts/design.md) HQ2, Screens 3 and 4, Appendix B. [expert-assign design](../2026-12-26-expert-assign/design.md). Only differences stand here.

## Overview

Assignment line gains a required mark. pernixd computes missing experts when it reads an item: doc waits for approval, expert is required for it, expert has no answered question. Item view carries the result, so page, dialog, CLI and watch line say the same. Nothing is refused. Approval of such a doc also writes one record line.

```mermaid
flowchart LR
  A[experts.jsonl: required] --> M{missing?}
  C[consultations.jsonl: answered] --> M
  G[Doc gate: pending-review] --> M
  M --> V[Item view: missingExperts]
  V --> N[Note on item page]
  V --> D[Note in approve dialog]
  V --> S[doc submit output, item show]
  M --> W[Watch line at submit]
  M -->|doc approved| R[experts.jsonl: approved-without]
  R --> H[History line]
```

## Decisions

- **D1. Mark on the line.** `assigned` and `changed` lines gain `required`, `changed` also `wasRequired`, for its History text. Both absent when false. No line without them changes meaning (R1.8).
- **D2. Change keeps the mark (R1.2).** In the request, `required` is optional for `change`: absent = keep what the row has, pernixd fills it in. For `assign`, absent = false. Rights: existing `check`, nothing new (R1.3).
- **D3. Not a flag.** Differs from HQ2, which wanted `FlagReason::ConsultMissing`. An item holds one flag per kind (`FlagSet::insert`, `crates/pernix-model/src/flag.rs`): the doc's own approval flag would hide it, or be hidden. So missing experts are an own field of the item view (R3.4). Flags stay as today.
- **D4. Missing, computed on read, never stored.** For each doc with gate `pending-review`: assigned rows with `required`, part = that doc or whole item, not `answered`.
  - `answered`: an `ended` line with outcome `answered` for a turn of that expert. Which expert a turn asked: the match `asked` uses today (`crates/pernix-engine/src/item_experts.rs`), shared by both. Any part, any asker (Q1).
  - Removed, only-on and can't-run rows count too (R3.10).
  - Consultations are read only if a doc waits and a required row applies to it. Other item reads cost nothing more.
- **D5. One text for "not asked" and "asked, no answer"** (foreman point 1): "No answer from PostgreSQL DBA yet." True in both (R3.9). Panel row tells them apart: "Not asked yet" or "Asked 1 time".
- **D6. Record of the approval (R4.2).** New line kind `approved-without {key, at, by, channel, doc, experts: [{expert, name}]}` in `experts.jsonl`. Names are stored, so later rename, unassign or answer changes nothing (R4.3).
  - **Order:** record first, then approval, in one core call, both with the approval's idempotency key. History shows a record only if the item has an approval event with that key. A crash or refusal in between leaves no false line and loses none. A retry with the same key writes no second record.
  - **Older pernixd (foreman point 3): skips it, keeps the approval.** Approval stays its own, unchanged line in `history.jsonl`. `load_expert_assigns` (`crates/pernix-store/src/item_io.rs`) drops a line kind it can't decode and reads the rest, append copies the file as it is.
  - **Rejected: new op, or a new field on the approval, in `history.jsonl`.** Older pernixd refuses the whole item: its op list is closed (expert-assign D1), and `ApprovalDto` denies unknown fields (`crates/pernix-store/src/lines.rs:236`).
- **D7. History.** `Op` gains `DocApprovedWithout {doc, experts}`. View builds it from the record, writer of `history.jsonl` refuses it, as the three expert ops today. Its event id takes the next free group of the key, because the approval itself holds group 0.
- **D8. Watch line (R3.6).** Summary of `doc-submitted` gains the missing names. Two places build it, both get the names from the core: live (`Core::append`, `crates/pernix-engine/src/core.rs:1785`) and replay (`arm_slice`, `crates/pernix-engine/src/watch.rs:1446`). Replay matters most: `pernix watch --drain` reads through it.
  - Replay uses the state at read time, for the latest submit of a waiting doc only. Expert answered meanwhile: today's line.
  - A summary is cut at 200 characters. On this line the title is shortened first, so the names stay.
  - Mark set after submit: item view shows it, no extra doorbell.
- **D9. Start line.** `expert_lines` (`crates/pernix-engine/src/prompt.rs`) swaps one sentence for a required row (R2). Other rows: same bytes as today.
- **D10. Approve dialog (foreman point 2).** Note stands above the approve button, no checkbox, no extra click (R4.1). One dialog approves docs in the web app (`web/src/docs/DocHead.tsx:258`), so one place changes.

## Code reuse

- **Row and view:** `Row`, `fold`, `check` (`crates/pernix-rules/src/expert_assign.rs`), `AssignedExpert`, `view`, `line_of`, `same` (`crates/pernix-engine/src/item_experts.rs`): one field more each.
- **Record:** `append_expert_assign` path, no new file.
- **History:** `expert_history` (`crates/pernix-engine/src/core.rs`).
- **CLI:** `crates/pernix-cli/src/expert_assign.rs`.
- **Web:** `Experts.tsx`, `ExpertAssign.tsx`, `Switch` (`web/src/ui/Toggle.tsx`), `Banner` tone `warning` (`web/src/ui/Banner.tsx`).
- **Dialog:** `Confirm` already takes children above its buttons (`web/src/item/ConfirmDialog.tsx`).

## Components and interfaces

### Backend

- `pernix-model`: fields of D1 and D2, `ExpertAssignLine::ApprovedWithout`, `AssignedExpert.{required, answered}`, `MissingExperts {doc, experts}`, `Op::DocApprovedWithout`.
- `pernix-rules`: `fold` skips `approved-without`. New pure `missing(item, assigned)`.
- `pernix-engine`: item view field, record at approval, watch summary, start line.
- `PROTOCOL` stays: only additions.

### CLI

```text
pernix expert assign <name> --item <id> [--part <part>] [--required <yes|no>]
pernix expert change <name> --item <id> [--to <name>] [--part <part>] [--required <yes|no>]
```

- One flag sets and clears, `yes|no` as `--qa`. `change` needs `--to`, `--part` or `--required`.
- `expert list --item`: tag in text, `assignment.required` in `--json`.
- `doc submit`: exit 0 as today, plus one line per missing expert. Its answer already carries the item view (`Applied.item_view`), so no second request. `item show`: same names in text, `missingExperts` in `--json`.

### Web

- Panel row: tag "Required" after the part.
- Dialog: switch under Part. Change opens with the row's value.
- Note on the item page, under the existing notice and above the tabs, so it shows on every tab and on phone (R3.2).
- Same note in the approve dialog, above the button.
- R3.8 needs no new code: item page already rereads on every event of its item, `consultation` and `item-experts` included (`web/src/item/useItem.ts:69`).

## Data and wire changes

- `experts.jsonl`: D1 fields, D6 line. No migration.
- `POST /api/items/{id}/experts`: `required` on `assign` and `change`.
- `GET /api/items/{id}/experts`: rows gain `required`, `answered`.
- Item view: `missingExperts: [{doc, experts: [{expert, name}]}]`, absent when empty.

## Texts

Approved and unchanged: tag "Required", switch "Required", "(design, architect, required)", "You must ask it at least once."

| Where | Text |
| --- | --- |
| Note, page and dialog | No answer from PostgreSQL DBA yet. This expert is required for the design. |
| Note, more experts | No answer from PostgreSQL DBA and Mongo DBA yet. These experts are required for the design. |
| Switch help, doc part | Flags the design until this expert answers. You or the foreman can still approve it. |
| Switch help, whole item | Flags every doc until this expert answers. You or the foreman can still approve it. |
| Switch help, item without docs | Agents must ask this expert. This item has no docs to flag. |
| History, assigned | assigned PostgreSQL DBA to Design · Architect, required |
| History, mark set / cleared | changed PostgreSQL DBA to Design · Architect, now required / …, no longer required |
| History, approval | approved the design without an answer from PostgreSQL DBA |
| Start line, whole item | Expert "PostgreSQL DBA" is assigned to the whole item. You must ask it at least once. Ask it about: … Run: … |
| Watch line | Design submitted; no answer yet from required expert PostgreSQL DBA |
| `doc submit` | No answer from "PostgreSQL DBA" yet. It is required for the design. Run: pernix expert ask "PostgreSQL DBA" --item it_… "<question>" |

Switch help differs from the approved text in one point: "until this expert answers", not "until the architect asks this expert". Any answered question counts (Q1).

## Screens that change

Rendered headless with Playwright from a scratch prototype on the real web components and the e2e fake server.

1. **P1.** Item page with note. The doc's own approval flag stays beside it.

   ![Item page with note](./pictures/P1-page-light.png)
2. **P2.** Approve dialog, dark.

   ![Approve dialog](./pictures/P2-approve-dark.png)
3. **P3.** Dialog with Required switch. Assign has the same switch, off at first.

   ![Change assignment dialog](./pictures/P3-assign-light.png)
4. **P4.** Panel row with tag.

   ![Experts panel](./pictures/P4-panel-light.png)
5. **P5.** History after the approval.

   ![History](./pictures/P5-history-light.png)
6. **P6.** Phone.

   ![Item page on phone](./pictures/P6-phone-light.png)

Not rendered: two missing experts, switch help for whole item and for an item without docs, phone dialogs.

## Error handling

| Case | Result |
| --- | --- |
| `experts.jsonl` or `consultations.jsonl` can't be read | No note, item opens, approval works. Panel shows its load error |
| Record can't be written | Approval is refused with the store error, nothing is approved, retry is safe |
| Record written, approval refused or crashed | Record is not shown (D6) |
| Doc approved on another computer | Note goes away after sync |
| Same expert changed on two computers | Later line wins, mark included |
| Older pernixd changes the assignment | Mark is lost there, expert counts as not required |

## Unit tests

- `pernix-rules`: `missing`: doc part, whole item, not required, answered, asked without answer. `fold` keeps and clears the mark.
- `prompt.rs`: required line, for part and whole item.

## Integration tests

- `pernix-store`: unknown line kind and unknown field in `experts.jsonl` are skipped, other lines stay (`expert_assigns_append_and_reload`, `crates/pernix-store/tests/roundtrip.rs`). That an older pernixd skips the `approved-without` record is checked by this store test only, never with an older pernixd binary.
- Daemon and CLI, one flow: assign required, submit names the expert, `watch --drain` line, approve, History record, then unassign and record stays. Mark by another agent refused.
- Web: extend `item-experts.spec.ts`: switch, tag, note on page and in dialog, note leaves after an answer. Note, tag and switch join the axe spec.
- QA covers end to end.

## Collisions

- **it_4dffe2cdb3 (PR #284):** no hunk in `item_experts.rs` or `prompt.rs`. It rejects blank answers as failed, which D4 reads right. Shared file: `web/e2e/fake/fixtures.ts`, other lines.
- **it_e72ec900de:** changes agent names later. Pictures show them as main does.

## Changelog

- 2026-12-26: first draft.
- 2026-12-28: as built: switch help "until this expert answers", missing experts as an own field of the item view, not a `ConsultMissing` flag (D3), older pernixd checked by a store test only (it_07c4c879c4).
