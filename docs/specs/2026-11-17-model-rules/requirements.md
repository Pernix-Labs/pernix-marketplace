---
status: approved
createdAt: 2026-11-17T08:38:00Z
updatedAt: 2026-11-17T08:44:20Z
approvedAt: 2026-11-17T08:44:20Z
---

# Requirements: Model and rules

**Spec ID:** 2026-11-17-model-rules
**Author:** architect worker, task_048d9fdafa84

## Introduction

Breakdown row P2 of Pernix (`proposal.md` §4). Fills pure crates `crates/pernix-model` (types) and `crates/pernix-rules` (rules) with the Pernix domain model: items, nine statuses, transition table per type, actors, preconditions, derived flags, dependencies, Spec doc gates, Code Review and QA rounds, PR sub-states, assignments, threads, markdown bodies, image attachments, annotation notes, history, immutability. Rules = pure function: state + command + actor + context -> new state + events, or typed error. No I/O, no async, no clock, no RNG reads. One PR, merges and passes tests alone. Every later P spec (store, engine, API, CLI, watch) builds on these types and enforces product rules only through this layer.

## Alignment with Product Vision

- Charter K1-K13, K23-K25 (plan.md "Pernix charter"): item fields, statuses, transition rules, assignee, independent review and QA, Done immutable, types, Spec docs, Auto Approve, history, threads, markdown, image attachments, annotation.
- K18: Rust, allocation-aware types; P1 lints and `deny-pure.toml` gate stay green.
- Rulings under plan P41: Q5 a (assignee may be the human), Q6 a (random ids only), Q7 b (Auto Merge toggle beside Auto Approve), Q8 a (new Spec items: Auto Approve all three on), one-off never enters Specifying, H2 transition reasons plain text, H3 CLI names `pernix item notes` / `note` (consumed by P6).
- Approved designs (`design/INDEX.md`, notes frames of pages 01, 03-10, 14) state the product rules this spec encodes. Where they differ from `proposal.md` §1, designs win (e.g. assignment end reasons, image limit, Needs-you reasons, Auto Merge).
- `proposal.md` §1.1-1.6, `research/workflow-model.md` §1 (WM): status set, transition table T1-T17, flags F1-F5, doc gates, QA phases, history shape.

## Goals

- **G1.** `pernix-model` defines every domain type in R1-R17. `pernix-rules` exposes one apply function and one query function covering every command in R19. Both crates stay pure: `deny-pure.toml` bans step green.
- **G2.** Every row of the transition table (R3) is implemented with its actors (R4) and preconditions (R5-R11). Every other (type, from, to) pair is rejected with a typed error.
- **G3.** Derived flags (R13) are computed by a pure function from item, board context, observations and `now`, each with its raise time.
- **G4.** Table tests cover every (type, from, to) pair and every actor role per allowed row. Property tests prove terminal immutability, dependency cycle freedom, history append-only, idempotent retry and determinism.
- **G5.** Allocation budget (NFR Performance) holds, verified by tests. `design.md` justifies each type and allocation choice and every third-party crate.

## Non-goals

- **NG1.** File formats, `.pernix` layout, seal computation, last-writer-wins merge, serialization derives used only for storage. P3 store.
- **NG2.** Reading Orca: liveness, heartbeats, dispatch state, terminal presence. P4. Flags take these as observation inputs (R13.6).
- **NG3.** API, actor verification (which identity is the foreman, the human, an agent; identity resolver), markdown rendering and sanitizing, auth. P5.
- **NG4.** CLI commands and output formats (incl. `pernix item notes`). P6. Watch subscriptions, auto-watch, self-exclusion. P7.
- **NG5.** Agent matrix membership check, start request record ("Start requested", cancel), `pernix item start`. P11. P2 checks agent and model are set, not that the pair is in the matrix.
- **NG6.** Tasks parser, DAG progress, Spec DAG tasks as items (decided default 7: they are not board items). P12.
- **NG7.** UI, drag hints, dialogs, Needs-you grouping and ordering. W1-W4. P2 supplies the data those need (R19.4).
- **NG8.** Project page (charter, standing rulings, context docs). Not in P2 scope row; later spec.
- **NG9.** Attachment delete or replace. Not in approved designs. Spec docs and custom markdown files get new versions instead (R8.4, R16.8).
- **NG10.** Item priority or queue order. Not in P2 scope row.
- **NG11.** Migration from plan.md / registry.md. P13.

## Definitions

- **Actor roles.** `H` human. `FM` foreman (an agent identity the engine marks as foreman). `AS` assignee: the actor equal to the item's current assignee. `RV` reviewer: agent recording a Code Review report. `QA` QA agent: agent recording QA case, case-review or run reports. `AG` any agent. `SYS` system (daemon-observed facts: CI, merge, cleanup).
- **Implementer set.** Agent identities of every assignment record on the item (R12), current and past. (D5) An identity is compared by its Orca terminal handle, the same way on every item type: a different terminal is independent whatever its agent and model, and a subagent running in an implementer's terminal is that implementer (amended 2026-12-07, v0.0.8 e2e R4-6, foreman ruling msg_6cf61988f10b).
- **Active statuses.** Specifying, In Progress, Code Review, QA, PR. **Terminal.** Done, Abandoned. **Non-terminal.** all others.
- **Human go.** Item created in Planned by H, or by FM with a recorded human quote; or Draft -> Planned by H, or by FM with a recorded human quote.
- **Stage order.** In Progress -> Code Review -> QA -> PR -> Done. "Next stage" skips stages in the item's skip set (R6).

## Requirements

### Requirement 1: Ids and value types

**User Story:** As a developer of later specs, I want fixed id and value types, so that store, API and CLI share one vocabulary.

#### Acceptance Criteria

1. WHEN an item id is generated THEN it SHALL be `it_` followed by 10 lowercase hex chars, built from caller-supplied random bytes (no RNG read in the crate).
2. WHEN an id string is parsed THEN the model SHALL accept only `<prefix>_<10 lowercase hex>` with the prefix of its kind (`it` item, `th` thread, others fixed in design.md) and SHALL return a typed parse error otherwise.
3. WHEN a timestamp is stored THEN it SHALL be UTC milliseconds since Unix epoch supplied by the caller. Rules SHALL NOT read a clock.
4. WHEN a title is set THEN it SHALL be 1-120 chars after trim, else `TitleInvalid`.
5. WHEN a git SHA, PR number, branch, worktree path, dispatch id, task id or agent handle is stored THEN the model SHALL validate its shape (design.md fixes each) and reject malformed input with a typed error.
6. WHEN a reason (transition, abandon, override, waiver, drop) is required THEN it SHALL be non-empty plain text (H2 ruling), else `ReasonRequired`.

### Requirement 2: Item fields and field locks

**User Story:** As the human, I want every K2 field on the item with clear lock rules, so that board data stays consistent through the lifecycle.

#### Acceptance Criteria

1. WHEN an item exists THEN it SHALL hold: id, type (One-Off | Spec), title, description (markdown), project, repo, status, assignee (none | agent handle | human), agent, model, effort (low | medium | high), dependencies (R7), skips (R6), Auto Approve set and Auto Merge (Spec only, R8), attachments (R15), threads (R14), annotation notes (R16), assignment records (R12), QA, review and PR sub-state (R9-R11), outcome (terminal), `relatesTo` item ids, `createdBy`, history (R17).
2. WHEN a Spec item is created without explicit values THEN Auto Approve SHALL be {Requirements, Design, Tasks} and Auto Merge off (Q8 ruling, design 07).
3. WHEN a field edit is applied THEN rules SHALL enforce the lock table below and reject a locked edit with `FieldLocked { field, status }`.

| Field | Editable |
|---|---|
| type | Draft, Planned |
| project, repo | never after create |
| agent, model, effort, assignee | Draft, Planned (assignee only via R12) |
| title, description | every non-terminal status |
| dependency edge | non-terminal, until the edge's gate point has passed (R7.6) |
| skip entry | until its stage has started or passed |
| Auto Approve entry | until that doc is approved; H only |
| Auto Merge | every non-terminal status; H only |

4. IF an actor other than H edits Auto Approve or Auto Merge THEN rules SHALL reject with `HumanOnly`.
5. WHEN `relatesTo` names an item THEN that item SHALL exist in the board context, else `UnknownItem`.

### Requirement 3: Statuses and transition table

**User Story:** As any actor, I want one transition table per item type, so that every move is checked the same way whoever makes it.

#### Acceptance Criteria

1. WHEN the status enum is read THEN it SHALL have exactly Draft, Planned, Specifying, In Progress, Code Review, QA, PR, Done, Abandoned.
2. WHEN a move matches a row below for the item's type THEN rules SHALL apply it if R4 actor rules and listed preconditions hold.

| # | From -> To | Type | Actors | Preconditions and effects |
|---|---|---|---|---|
| T1 | (new) -> Draft | both | H, FM, AG | title valid |
| T2 | (new) -> Planned | both | H; FM with human quote | title, description non-empty, agent, model set |
| T3 | Draft -> Planned | both | H; FM with human quote | as T2 |
| T4 | Planned -> Specifying | Spec | FM, H (H only for human assignee) | start: assignee set by this command (R12), agent and model set, no unresolved `start` edge (R7), capacity (D3) |
| T5 | Planned -> In Progress | One-Off | as T4 | as T4, plus no unresolved `implement` edge |
| T6 | Specifying -> In Progress | Spec | AS, FM, H | R, D, T approved (R8), no unresolved `implement` edge |
| T7 | In Progress -> next stage | both | AS, FM, H | branch and head SHA recorded; next stage per skips (R6); Code Review entry respects round cap (R5.4) |
| T8 | Code Review -> In Progress | both | RV, FM, H | current round report verdict `changes-requested` (R9) |
| T9 | Code Review -> next stage | both | AS, FM, H | current round report verdict `pass`, round `to` = item head (`ReviewOnHead`); RV records only (amended 2026-12-07, v0.0.8 e2e R4-7, R4-9) |
| T10 | QA -> In Progress | both | QA, FM, H | current run report has >= 1 FAIL classed `code` (R10) |
| T11 | QA -> Code Review | both | AS, FM | Code Review not skipped; head SHA differs from last reviewed SHA; next round reviews only new commits |
| T12 | QA -> next stage | both | QA, AS, FM, H (AS amended 2026-12-06, v0.0.6 e2e R2-11) | cases reviewed `pass`; run report on current head SHA; every case PASS or waived |
| T13 | PR -> In Progress | both | FM, H | reason (PR comments change approved scope) |
| T14 | PR -> Done | both | SYS, FM | merged recorded, cleanup done (R11), assignment ended; outcome `merged` |
| T15 | In Progress -> Done | both, all three stages skipped | AS, FM, H | cleanup done; agent assignment ended `done`; outcome `report` |
| T16 | active -> Planned | both | FM, H | ends current assignment `dropped`, clears assignee; branch and commits untouched |
| T17 | Planned or active -> Draft | both | FM, H | reason; ends current assignment `dropped` if any |
| T18 | non-terminal -> Abandoned | both | H; FM with the human's quote on any item, without a quote only if item `createdBy` FM and it never got a human go (quote amended 2026-12-15, it_0487f805ef) | reason; optional `supersededBy` (existing item, not self); a quote is non-blank and stored with the move; ends current assignment `dropped`; outcome `dropped` or `superseded` |

3. IF a (type, from, to) pair has no row THEN rules SHALL reject with `InvalidTransition { type, from, to }`. A One-Off SHALL never enter Specifying.
4. WHEN a move is applied THEN the item's `statusSince` SHALL equal `now` and history SHALL get a status event (R17).
5. WHEN red CI, a conflict or a rebase is recorded on a PR item THEN status SHALL stay PR (R11).

### Requirement 4: Actors and authorization

**User Story:** As the human, I want each move limited to the actors the rules name, so that no agent grants itself a gate.

#### Acceptance Criteria

1. WHEN a command arrives THEN it SHALL carry an actor: H, SYS, or an agent identity (agent, model, handle) flagged foreman or not. Rules SHALL trust the actor as given (verification is P5).
2. IF the actor's role is not listed for the row or command THEN rules SHALL reject with `ActorNotAllowed { role, action }`.
3. WHEN H issues a command THEN H SHALL be allowed every move FM is allowed, plus H-only actions (Auto Approve, Auto Merge, merge permission, skips on code items).
4. WHEN FM records a human decision (go, doc approval, ruling) THEN the command SHALL carry the human's verbatim quote and history SHALL record `by: human, via: verbal-via-foreman, quote`.
5. IF the item's assignee is the human THEN agent actors SHALL NOT perform AS moves on it.

### Requirement 5: Preconditions, independence, round caps, override

**User Story:** As the human, I want preconditions checked with the exact failing rule named, so that a rejected move tells me what to fix.

#### Acceptance Criteria

1. IF T4 or T5 is attempted without an assignee resolved by the command THEN rules SHALL reject with `AssigneeRequired` (K4).
2. IF the actor recording a Code Review report, QA case review, or QA run report is in the item's implementer set THEN rules SHALL reject with `NotIndependent { role }`.
3. IF the QA case reviewer or the QA executor is the case author THEN rules SHALL reject with `NotIndependent { role: case-author }`.
4. WHEN Code Review records its 3rd `changes-requested` round, or QA its 3rd code-FAIL rejection, THEN rules SHALL hold the item in that stage, set a `round-cap` reason (R13), and reject T8 / T10 with `RoundCapReached { stage }` until an override (D2).
5. WHEN H or FM issues `override { reason }` on a held round cap THEN rules SHALL apply the held move, allow one further round, and record an `override` event with actor and reason.
6. IF an override lacks a reason THEN rules SHALL reject with `ReasonRequired`.
7. WHEN a move is rejected for preconditions THEN the error SHALL list every precondition of that row with pass or fail (design 09), not only the first failure.
8. IF T4 or T5 is attempted while the repo's running count has reached the cap THEN rules SHALL reject with `CapacityFull { repo, cap }` (D3). Running count = items of that repo in an active status, excluding report-only items (all three stages skipped) and human-assigned items. The cap is a context value (configuration, default 2).
9. WHEN H or FM issues `override { reason }` on `CapacityFull` THEN rules SHALL apply the start and record an `override` event with actor and reason.

### Requirement 6: Skips and report-only

**User Story:** As the foreman, I want report-only One-Offs to go In Progress -> Done, so that research items need no review, QA or PR.

#### Acceptance Criteria

1. WHEN skips are set THEN they SHALL be a subset of {code-review, qa, pr} with a reason.
2. IF FM sets skips THEN the item SHALL be a One-Off and the set SHALL be all three, else `HumanOnly`.
3. WHEN next stage is computed THEN rules SHALL take the first stage after the current one in stage order that is not skipped.
4. IF a skip entry is changed after its stage started or passed THEN rules SHALL reject with `FieldLocked`.

### Requirement 7: Dependencies

**User Story:** As the foreman, I want `isBlockedBy` edges with a gate point and no cycles, so that start, implement and merge wait on the right items.

#### Acceptance Criteria

1. WHEN an edge is added THEN it SHALL be `{ target: ItemId, until: start | implement | merge }`, default `start`, target existing in board context, not self.
2. IF adding an edge would create a cycle in the board's `isBlockedBy` graph THEN rules SHALL reject with `DependencyCycle { path }` naming the cycle's item ids.
3. WHEN an edge's target is Done THEN the edge SHALL be resolved (D1).
4. IF T4, T5 is attempted with an unresolved `start` edge, or T5, T6 with an unresolved `implement` edge THEN rules SHALL reject with `DependencyUnresolved { target, until }`.
5. IF merge is recorded or FM merge readiness is queried while an unresolved `merge` edge exists THEN readiness SHALL be false with `DependencyUnresolved` (SYS merge facts are still recorded, R11.6).
6. IF an edge is removed after the item passed its gate point THEN rules SHALL reject with `FieldLocked`.
7. WHEN an edge's target is Abandoned THEN the edge SHALL stay unresolved and the blocked reason SHALL name the abandoned target (D8).

### Requirement 8: Spec doc gates, Auto Approve, Auto Merge

**User Story:** As the human, I want Requirements, Design and Tasks gated in order with a hash-bound approval record, so that no doc moves forward without the right approver.

#### Acceptance Criteria

1. WHEN a Spec item exists THEN it SHALL hold three docs (Requirements, Design, Tasks), each with state `missing | draft | pending-review | approved | changes-requested`, current content hash and version list.
2. WHEN a doc version is uploaded THEN state SHALL become `draft` and its hash SHALL be the new version's.
3. WHEN AS, FM or H submits a `draft` or `changes-requested` doc that has a new version since the request THEN state SHALL become `pending-review`.
4. WHEN an `approved` doc gets a new version THEN state SHALL become `draft`, the approval SHALL move to history, and the item status SHALL stay unchanged.
5. WHEN a doc is approved THEN the command SHALL carry the hash reviewed; IF it differs from the current hash THEN rules SHALL reject with `DocHashMismatch`.
6. IF Design is approved before Requirements, or Tasks before Design THEN rules SHALL reject with `DocOrder { doc, needs }`. On a Spec whose QA is not skipped, submitting or approving Tasks while Test cases is not approved SHALL be rejected with `DocOrder { doc: tasks, needs: test-cases }` (amended 2026-12-07, v0.0.8 e2e R4-2). → `pernix-rules/tests/docs.rs::tasks_wait_for_test_cases`
7. WHEN FM approves a doc THEN the doc SHALL be in the Auto Approve set, else `HumanOnly`; approval record `by: foreman, via: auto-approve`. H approves any doc: `by: human, via: ui | cli | verbal-via-foreman`, with quote for verbal.
8. WHEN an approval is recorded THEN it SHALL store by, via, quote (optional), at, doc hash.
9. WHEN a request-changes submission (R16) targets a doc in `pending-review` or `approved` THEN the doc SHALL become `changes-requested` (D7 for `approved`), with the submission as reason. Allowed actors: those who may approve that doc.
10. WHEN Auto Merge is on THEN merge permission SHALL be implied (R11); WHEN off THEN H's explicit permission is required.
11. IF a Spec item attempts T7, T9, T12 or T14 with any doc not `approved` THEN rules SHALL reject with `DocNotApproved { doc }` (D6).
12. WHEN QA case files are added to a Spec item THEN Design SHALL be approved, else `DocNotApproved { Design }`.

### Requirement 9: Code Review rounds

**User Story:** As the human, I want every review round recorded with its report, so that the audit shows who reviewed what.

#### Acceptance Criteria

1. WHEN the item enters Code Review THEN a new round n SHALL open with reviewed SHA range from the last reviewed SHA (or branch base) to head; WHEN the last reviewed SHA is no ancestor of head (a rebase) THEN the range SHALL start at the merge-base of head with the default branch (`origin/HEAD`), read by the engine from local git; the last reviewed SHA stays when git cannot tell (amended 2026-12-06, v0.0.6 e2e R2-10). → `pernix-daemon/tests/reviews.rs::rebased_round_starts_at_merge_base`
2. WHEN RV records the round report THEN it SHALL attach `review-<n>.md` with verdict `pass | changes-requested`, finding counts by severity, SHA range, reviewer agent, model, handle.
3. IF a report is recorded for a round that already has one THEN rules SHALL reject with `ReportExists { round }`.
4. WHEN T8 or T9 is attempted without a report for the current round THEN rules SHALL reject with `ReportMissing`.
5. WHEN a push is recorded in Code Review THEN the open round (no report) SHALL take the new head as `to`, or, once the last round has a report, a new round SHALL open from the last reviewed SHA to the new head. T9 SHALL reject with `ReviewNotOnHead` unless the last round's `to` equals the item head (amended 2026-12-07, v0.0.8 e2e R4-7). → `pernix-rules/tests/review.rs::push_in_code_review_retargets_or_opens_a_round`

### Requirement 10: QA phases

**User Story:** As the human, I want QA in two phases with classified failures, so that each FAIL routes to the right fix.

#### Acceptance Criteria

1. WHEN the item is in QA THEN it SHALL have phase `cases | execution`, starting at `cases`.
2. WHEN QA case files are recorded THEN each path SHALL be under `docs/test-cases/product/` or `docs/test-cases/feature/`, else `CasePathInvalid`. The recording agent is the case author.
3. WHEN a case review report with verdict `pass` is recorded by a non-author (R5.3) THEN phase SHALL become `execution`.
4. WHEN a run report is recorded THEN it SHALL carry head SHA and per case PASS, FAIL or BLOCKED; every FAIL SHALL carry class `code | case | env`, else `FailUnclassified`.
5. WHEN a run report has a FAIL classed `case` and none classed `code` THEN phase SHALL return to `cases`.
6. WHEN a run report has a FAIL classed `env` THEN status SHALL stay QA and `waiting-foreman` SHALL be raised (D4).
7. WHEN a case is waived THEN the waiver SHALL carry a reason and an existing follow-up item id, else `WaiverInvalid`. The waiver SHALL be by QA, the current case author, or FM/H (case author amended 2026-12-06, v0.0.6 e2e PF23). → `pernix-rules/tests/qa.rs::case_author_waives`
8. WHEN QA case files are recorded on a One-Off THEN the item SHALL be In Progress or later.

### Requirement 11: PR sub-states and merge

**User Story:** As the human, I want PR progress as sub-states with merge permission on the item, so that red CI or a rebase never moves the item backwards.

#### Acceptance Criteria

1. WHEN the item enters PR THEN it SHALL record PR number and head SHA, with `ci: pending`, `conflict: false`, `verdict: pending`, `merge: pending`, `cleanup: pending`; a PR already linked with the same number and head SHALL keep its `ci`, checks, run URL and `conflict`: only a new head resets CI (amended 2026-12-07, v0.0.8 e2e R4-11). → `pernix-rules/tests/pr.rs::move_to_pr_keeps_ci_on_unchanged_head` Entering PR on the PR already linked SHALL record only the status move, no second `pr-opened` event (amended 2026-12-08, v0.0.11 e2e R7-7). → `pernix-rules/tests/pr.rs::move_to_linked_pr_records_no_second_open`
2. WHEN SYS records CI THEN `ci` SHALL be `pending | green | red(own | infra | flake)` for a head SHA. A new head SHA SHALL reset `ci` to pending. WHEN a new head is pushed on a linked PR THEN `verdict` SHALL reset to pending, which raises `waiting-foreman` once CI is green on that head (R13.4) (amended 2026-12-08, v0.0.11 e2e R7-2, p119 R8.3). → `pernix-rules/tests/pr.rs::push_in_pr_resets_verdict_and_waits_on_foreman`
3. WHEN FM or H records a verdict THEN `verdict` SHALL be `changes | approved`. Verdict `approved` and H's merge permission SHALL be refused (`Preconditions`, T14, `ci-not-green`) unless `ci` is green for the item's current head; the engine then reads CI for the item at once (ci-recorder NG9 as amended) (amended 2026-12-06, v0.0.6 e2e R2-12). → `pernix-engine/tests/ci.rs::approval_needs_green_ci_and_reads_it_now`
4. WHEN H grants merge permission THEN it SHALL be recorded; H MAY revoke it before merge. Each is a history event.
5. WHEN merge readiness is queried THEN it SHALL be true only if ci green, no conflict, verdict approved, permission (Auto Merge on or H granted), no unresolved `merge` edge.
6. WHEN SYS records merged with SHA THEN `merge` SHALL be `merged` (a fact: never rejected on a PR item; on a terminal item R18.1 applies).
7. WHEN SYS or FM records cleanup THEN each worktree on the item's assignment records SHALL be removed or kept with a reason; then `cleanup: done`.

### Requirement 12: Assignee and assignment records

**User Story:** As the foreman, I want one record per dispatch attempt, so that retries, drops and failures stay visible after Done.

#### Acceptance Criteria

1. WHEN T4 or T5 starts an agent THEN the command SHALL carry an assignment record (dispatch id, task id, worktree, agent, model, handle, start time) and set assignee to that handle.
2. WHEN H assigns the human in Planned THEN assignee SHALL be `human` and no assignment record SHALL be created.
3. WHEN an assignment ends THEN its record SHALL get end time, end reason `done | dropped | failed(cause) | superseded`, and last pushed SHA if any.
4. IF a second assignment is started while one is open THEN rules SHALL reject with `AssignmentOpen`.
5. WHEN records exist THEN they SHALL be append-only: no record is removed or rewritten except setting its end fields once, and FM correcting a `dropped` end set by `system` to `done`, keeping its end time. The correction SHALL be allowed only when the engine saw Orca report the record's dispatch outcome `succeeded` (kept per dispatch after the worker row goes); a real drop SHALL be refused with `NoOpenAssignment` (amended 2026-12-06, v0.0.6 e2e R2-7). → `pernix-engine/tests/liveness.rs::disposed_after_success_ends_done_either_order`
6. WHEN FM or H pauses an assignment THEN it SHALL record pushed SHA and an optional uncommitted-work note; resume clears the pause.
7. WHEN pushes are recorded THEN the open record's last pushed SHA SHALL update.

### Requirement 13: Derived flags

**User Story:** As the human, I want flags with age instead of extra columns, so that I see why an item waits without losing where its work stands.

#### Acceptance Criteria

1. WHEN flags are derived THEN the function SHALL take item, board context (other items' status, running count per repo, cap), observations (R13.6) and `now`, and SHALL return a set of `{ flag, reason, raisedAt }`; age = `now - raisedAt`.
2. `blocked` SHALL be raised for: an unresolved edge whose gate point is the item's next gated move; or a full running cap at Planned (D3).
3. `waiting-human` SHALL be raised for: a `pending-review` doc not in Auto Approve; an open thread whose turn is the human's (R14.4); a PR with ci green, verdict approved, QA passed or skipped, Auto Merge off and no permission; a Draft item created by FM without a human go; an assignment observed blocked on input.
4. `waiting-foreman` SHALL be raised for: a `pending-review` doc in Auto Approve; a PR with ci green and verdict pending; a held round cap; a QA `env` FAIL (D4).
5. `attention` SHALL be raised from observations: dispatch failed or lost, terminal gone, no heartbeat within 5 minutes of assignment start; and for an unmerged PR whose recorded `conflict` is true (amended 2026-12-06, v0.0.6 e2e R2-4: GitHub runs no `pull_request` CI on a conflicting PR, so it must not read as pending), at any stage with a linked PR, In Progress through PR (amended 2026-12-07, v0.0.8 e2e R4-4). → `pernix-engine/tests/ci.rs::conflicting_pr_recorded_and_flagged`, `pernix-rules/tests/flags.rs::pr_conflict_at_any_stage_with_a_linked_pr`. Its `raisedAt` SHALL be the time the conflict was first recorded since the last clear or PR link, not the PR stage entry (amended 2026-12-08, v0.0.11 e2e R7-1). → `pernix-rules/tests/pr.rs::conflict_flag_raised_at_first_record`
6. WHEN observations are passed THEN they SHALL be plain values (liveness, dispatch state, last heartbeat, seal check result) with their observation times. Rules SHALL NOT fetch them.
7. `paused` SHALL be raised while the open assignment is paused. `tampered` SHALL be raised when the seal observation reports mismatch on a terminal item.
8. WHEN flags are returned THEN they SHALL be ordered by a fixed severity order fixed in design.md.
9. WHEN the same inputs are passed twice THEN output SHALL be identical.

### Requirement 14: Comment threads

**User Story:** As any actor, I want each comment to open its own thread with a known turn, so that topics stay apart and nobody waits unseen.

#### Acceptance Criteria

1. WHEN a top-level comment is posted THEN rules SHALL create a thread (`th_` id) on the item with that post first. Replies SHALL post inside an existing thread.
2. WHEN a post is stored THEN it SHALL hold id, author, at, markdown body, `needsReply` (default true), image attachment ids (R15), cited item ids (existing items), idempotency key.
3. WHEN a thread is resolved THEN actor SHALL be H or the thread's author and an optional note recorded; WHEN reopened THEN actor SHALL be any actor allowed to post (D9).
4. WHEN turn is derived THEN the last non-system post decides: by H with `needsReply` -> agents' turn; by an agent with `needsReply` -> human's turn; `needsReply` false -> nobody's turn. System posts SHALL NOT change turn.
5. IF a post targets a resolved thread THEN rules SHALL reject with `ThreadResolved`.
6. WHEN a thread cites another item THEN the cited id SHALL exist, else `UnknownItem`.
7. WHEN any actor posts on a non-terminal item THEN rules SHALL accept it; no role on the item is required (D9). Auto-watch on post is P7.

### Requirement 15: Markdown and attachments (K23, K24)

**User Story:** As the human, I want markdown bodies and images on posts that also appear in the item's attachments, so that evidence sits next to the message and in one list.

#### Acceptance Criteria

1. WHEN a description, post body or note body is stored THEN it SHALL be markdown text stored verbatim (UTF-8), within a byte limit fixed in design.md, else `BodyTooLarge`.
2. WHEN an attachment is added THEN it SHALL hold id, file name, media type, size, content hash, kind, origin, added by, at. Bytes are not in the model (P3).
3. WHEN an image is attached THEN media type SHALL be PNG, JPEG, GIF or WebP and size <= 10 MB (design 07), else `ImageRejected { reason }`. Other files SHALL be <= 5 MiB (decided default 15), else `AttachmentTooLarge`.
4. WHEN a post carries images THEN each SHALL become an item attachment with origin `{ thread, post }`, in the same apply.
5. WHEN attachments are listed THEN images from posts and directly added files SHALL be one list.
6. WHEN an attachment is recorded THEN kind SHALL be one of: file, image, spec doc version, review report, QA cases, QA case review, QA run report.

### Requirement 16: Annotation notes (K25)

**User Story:** As the human, I want line-anchored notes on any markdown attachment grouped into one request-changes submission, so that agents get precise feedback with line numbers.

#### Acceptance Criteria

1. WHEN a note is added THEN it SHALL target a markdown attachment (Spec doc or custom `.md`) version by hash, carry a 1-based inclusive line range `start <= end <= lineCount` of that version, a markdown body, author, at.
2. IF the range is outside the version's line count THEN rules SHALL reject with `LineRangeInvalid`.
3. WHEN a note is added THEN it SHALL be `draft`, numbered in order on that file version.
4. WHEN the author edits or deletes a `draft` note THEN rules SHALL apply it; IF another actor tries THEN `ActorNotAllowed`; IF the note is sent THEN `NoteSent`.
5. WHEN request changes is submitted THEN all of the submitter's draft notes on that file version SHALL become `sent` in one submission `{ id, by, at, file, version hash, note ids }`. IF none exist THEN `NoNotes`.
6. WHEN a submission targets a Spec doc THEN R8.9 SHALL apply. WHEN it targets a custom file THEN notes SHALL stay on the attachment with no state change.
7. WHEN notes are read for a file THEN each SHALL expose file name, line range, author, at, body, submission id (P6 prints them).
8. WHEN a new file version is added THEN sent notes SHALL stay attached to their old version.

### Requirement 17: History

**User Story:** As the human, I want an append-only history with a timestamp on every mutation, so that I can audit every change (K12).

#### Acceptance Criteria

1. WHEN a command is accepted THEN rules SHALL append >= 1 event `{ seq, at, actor, op, from, to, reason, quote, refs, idempotencyKey }`; `seq` = previous + 1, starting at 1.
2. WHEN a command is rejected THEN state and history SHALL be unchanged.
3. WHEN `op` is enumerated THEN it SHALL cover every command in R19 (status, field edit, dependency, skip, doc version, submit, approval, request changes, note, attachment, thread open, post, resolve, reopen, assignment start, end, pause, resume, push, review report, QA report, waiver, PR fact, verdict, merge permission, cleanup, override, ruling).
4. WHEN H's ruling is recorded THEN the event SHALL carry the verbatim quote.
5. WHEN any sequence of commands is applied THEN prior history SHALL be a prefix of the new history.

### Requirement 18: Done and Abandoned immutable

**User Story:** As the human, I want terminal items frozen, so that history is trustworthy (K8).

#### Acceptance Criteria

1. IF any command by any actor, SYS included, targets a Done or Abandoned item THEN rules SHALL reject with `ItemTerminal` and leave state and history unchanged.
2. WHEN an item is Abandoned THEN T18 SHALL record everything known (outcome, reason, `supersededBy`, assignment end). Cleanup after Abandoned SHALL NOT be written to the item. Done needs no late facts: merge SHA and cleanup are T14/T15 preconditions.
3. WHEN follow-up work is needed THEN it SHALL be a new item with `relatesTo` the terminal item.

### Requirement 19: Rules API

**User Story:** As the engine (P5), I want one pure apply and one pure query, so that every route enforces the same rules.

#### Acceptance Criteria

1. WHEN `apply(state, command, actor, ctx)` is called THEN it SHALL return the new state and appended events, or a typed error; `ctx` carries `now`, random bytes for new ids and board context.
2. WHEN a command carries an idempotency key already in the item's history with the same command THEN rules SHALL return the original events and SHALL NOT change state. WHEN the key matches a different command THEN `IdempotencyConflict`.
3. WHEN every command is typed THEN it SHALL carry an idempotency key.
4. WHEN `moves(item, actor, ctx)` is queried THEN it SHALL return for each status reachable by the item's type: allowed, or rejected with every precondition's pass/fail, plus required inputs (reason, override, confirm-drop) (design 01, 09).
5. WHEN errors are returned THEN each SHALL be a distinct enum variant naming the rule, with data fields, no free-form string as the only content.
6. WHEN the crates build THEN they SHALL perform no I/O, no async, no clock or RNG read, no process spawn; `deny-pure.toml` bans SHALL pass.
7. WHEN the same inputs are passed THEN outputs SHALL be identical (determinism).

### Requirement 20: Tests

**User Story:** As the maintainer, I want table and property tests for every rule, so that later specs cannot break the model silently.

#### Acceptance Criteria

1. WHEN table tests run THEN they SHALL cover each (type, from, to) pair (2 x 9 x 9 plus creation rows): allowed rows with each permitted actor role, every other pair rejected with the expected error.
2. WHEN table tests run THEN each listed actor-role rejection and each precondition failure of T1-T18 SHALL have at least one row.
3. WHEN property tests run THEN they SHALL prove: no command by any actor, SYS included, changes a terminal item or appends to its history (R18.1); any sequence of edge adds leaves the graph acyclic (R7.2); history stays prefix-preserving with `seq` +1 (R17.5); retry with same key is a no-op (R19.2); determinism (R19.7).
4. WHEN tests run THEN they SHALL spawn no process, read no env, touch no file outside the build, and run on all three CI OSes.
5. WHEN `cargo test --workspace --locked`, clippy `-D warnings`, fmt and both `cargo deny` steps run THEN all SHALL pass on the P2 PR alone.

## Non-Functional Requirements

### Code Architecture and Modularity
- `pernix-model`: types, ids, enums, errors, events, no rule logic beyond shape validation. `pernix-rules`: transitions, preconditions, flags, cycle check, apply, moves. Edge `rules -> model` only (P1 D3).
- One module per concern (ids, item, docs, qa, pr, threads, attachments, notes, history; transitions, flags, deps, apply).
- Board context is a read-only view trait or struct the caller fills; rules never own the board.

### Performance (K18)
- Ids, statuses, flags, roles, enums: `Copy`, fixed size, no heap.
- `moves` and flag derivation on one item: zero heap allocations, verified by a counting-allocator test.
- `apply`: allocates only for data the command brings in (moved, not cloned) and the appended events; no clone of existing item data. Verified by test or stated bound in design.md.
- Cycle check: O(V + E) over the board, one scratch allocation at most.
- design.md justifies each collection and string type (inline vs heap, `Vec` vs fixed array) and every third-party crate: exact pin `=x.y.z`, `default-features = false`, entry in `[workspace.dependencies]` with reason; dev-only crates (e.g. `proptest`) also pinned there.

### Security
- Trust boundary is P5. Rules still validate every input shape (ids, sizes, line ranges, paths) and never panic on bad input: typed error instead.
- No `unsafe` outside a test-only allocation counter, if design.md needs one, with stated reason.

### Reliability
- Determinism and idempotency (R19.2, R19.7) let P3 replay and P5 retry safely.
- Rejected commands leave state untouched (R17.2).

### Usability
- Error variants carry enough data for UI and CLI to render the rule message and the precondition list without re-deriving rules.

## Decisions

Product gaps raised during drafting, decided by foreman 2026-11-17 (msg_99bd86e0bf4d). Criteria above cite them.

- **D1 Dependency gate meaning.** An edge resolves when its target is Done. The gate point picks which of this item's moves waits: `start` (T4/T5), `implement` (entering In Progress), `merge` (merge readiness). Follows proposal and design 03. The differing design 07 note is corrected outside this spec; `design/` is untouched here.
- **D2 Round-cap override.** The 3rd rejection from Code Review or QA holds the item in the stage (`waiting-foreman`). Override with reason applies the held backward move to In Progress and allows one more round.
- **D3 Running cap.** Start is rejected with `CapacityFull` when the repo cap is reached. H or FM may override with reason. Counted: active items, excluding report-only and human-assigned. Cap value is configuration, default 2 per repo.
- **D4 QA `env` FAIL.** Raises `waiting-foreman`; the foreman re-runs or waives.
- **D5 Independence scope.** Reviewer and QA agents must differ from every agent that ever held an assignment on the item.
- **D6 Doc amended after Specifying.** Forward moves T7, T9, T12, T14 of a Spec item need all three docs approved.
- **D7 Request changes on an approved doc.** Allowed: doc becomes `changes-requested`, approval moves to history. Matches K25 (Request Changes on any markdown attachment, incl. approved R, D, T).
- **D8 Abandoned dependency target.** Edge stays unresolved; Blocked names the abandoned target until a human removes or replaces the edge.
- **D9 Thread posting.** Any actor may post on a non-terminal item. A post by an agent auto-watches the item (K15, P7).
