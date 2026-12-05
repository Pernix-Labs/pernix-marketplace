---
status: approved
createdAt: 2026-12-05T18:32:42Z
updatedAt: 2026-12-05T18:34:21Z
approvedAt: 2026-12-05T18:34:21Z
---

# Design: One-Off items get a coordinator

**Spec ID:** 2026-12-05-oneoff-coordinator
**Requirements:** [requirements.md](./requirements.md)

## Overview

One-Off (no skips) starts a coordinator C, same skill as Spec. C skips doc phases, DAG and Closeout steps 1-2, dispatches one worker (branch, commit, push), then runs Closeout steps 3-10 unchanged: record branch/push, PR, move to code-review, independent reviewer, QA pair, verdict, merge. Report-only One-Off (`Skips::ALL`) keeps today's direct prompt (Q2 O2). Board, store, API, web: no change (Q1 O1, Q3 O1). E6: foreman addresses C at `run:<C run>`, the mailbox the daemon doorbell already rings, never `dispatch:<d>`.

Change set: one `match` arm in `start_prompt`, manual text, tests, two architecture docs.

## Supersedes

- **spec-engine R7.2** (`docs/specs/2026-11-27-spec-engine/requirements.md`) (`one_off_prompt_unchanged`: One-Off gets the assignee prompt byte for byte). Superseded by this spec's R1 for One-Offs without `Skips::ALL`. Holds unchanged for report-only One-Offs (R5, Q2 O2).

## Code Reuse Analysis

### Existing Components to Leverage
- **`start_prompt`** (`crates/pernix-engine/src/prompt.rs`): sole prompt source; only caller `plan` (`crates/pernix-api/src/start.rs:163`). Start and `--restart` both go through it, so R1.6 needs no new path.
- **`Skips::is_all`** (`crates/pernix-model/src/status.rs:117`): report-only test, same predicate T15 uses (`AllStagesSkipped`).
- **Coordinator `## Closeout` steps 3-10** (`src/pernix/skills/pernix-coordinator/SKILL.src.md`): branch, push, PR, review, QA, rework, verdict, merge. One-Off path references them, copies nothing (R8.1).
- **Coordinator `## Implementation` worker-failure rules**: reused for the One-Off worker (R2.5).
- **Standards fold**: C's start prompt already ends with the repo standards block (R7.3). C pastes that block into the worker brief. No `pernix spec render` phase added.
- **`Mailbox::run`** (`crates/pernix-orca/src/bell.rs:22`) and `mailbox()` rule 2 (`crates/pernix-engine/src/watch.rs:457`): a run coordinator's mailbox is `run:<run id>`; the doorbell's pinned argv `orchestration send --to run:<id>` is the shipped, fake-tested proof of that address form (R7.4).
- **Foreman First action run lookup** (`orca orchestration run-list --json`, first Run whose objective equals a fixed string): same recipe finds C's Run by objective `"pernix <id>"` (C's `## Start` `run-create --objective "pernix <id>"`).
- **Rules test fixtures** (`crates/pernix-rules/tests/support`, helpers used by `t7_in_progress_to_next_stage`, `t9_code_review_forward`, `t12_*`, `t14_*` in `transitions.rs`/`preconditions.rs`): R6.2 walk test.
- **`scripts/build.mjs`**: regenerates `pernix/` harness copies (R8.4).

### Integration Points
- **Board rules** (`crates/pernix-rules/src/table.rs`): T5, T7-T15 already `BOTH`. T7 `DocsApproved`/`DagComplete` pass on One-Off. Actors fit Q1 O1: C holds AS (records branch/push, runs T7), reviewer RV (T8/T9), QA agent QA (T10/T12), FM (T14). No change.
- **Merge**: `auto_merge_resolved` false for One-Off (Q3 O1). Foreman `## PR verdict` reads `autoMerge`/`pr.permission` for every type already (R4.2).

## Architecture

```mermaid
graph TD
  S[pernix item start] --> P{start_prompt}
  P -->|Spec| CS[C: Spec prompt, unchanged]
  P -->|One-Off, skips != ALL| CO[C: One-Off coordinator prompt]
  P -->|One-Off, skips == ALL| RO[assignee: today's prompt]
  RO --> T15[T15 In Progress -> Done]
  CO --> W[worker: branch, commit, push, worker_done branch+SHA]
  W --> C3[C: dispose, Closeout 3: item branch, item pushed, gh pr create]
  C3 --> C4[C: Closeout 4: move to code-review T7]
  C4 --> RV[reviewer: Closeout 5, T8/T9]
  RV -->|changes| RW[C: rework worker, push, item pushed] --> C4
  RV -->|pass| QA[case author + QA runner: Closeout 6, T10/T12]
  QA -->|fail:code| RW
  QA -->|pass| PR[PR: checks, foreman verdict, merge per pr.permission]
  PR --> D[C final worker_done one-off id done; foreman cleanup, end, T14 Done]
```

Skips on a One-Off other than ALL: FM may set only ALL (`fields.rs`), so partial skips do not occur; Closeout step 5's `--to pr` branch and `next_stage` cover them anyway (R2.4).

## Components and Interfaces

### D1. Start prompt (`crates/pernix-engine/src/prompt.rs`)
- **Change:** split `ItemType::OneOff` arm by `item.skips.is_all()`.
  - `is_all()` -> today's One-Off text, byte for byte.
  - else -> new text:
    ```
    You are the coordinator (assignee) of Pernix One-Off item {id}: {title}
    Read it:   pernix item show {id}
    Skill:     pernix-coordinator
    Doorbell:  when an Orca message from pernix arrives, run pernix watch --drain. Never start a long-running watch.
    Prefix every pernix call with: PERNIX_AGENT={agent} PERNIX_MODEL={model}
    Role: coordinate. Doc phases (requirements, design, tasks) are skipped: no architect, no pernix spec materialize. Start one worker through Orca orchestration to do the work on a branch, commit and push, then Code Review and QA agents. Never write code yourself.
    Worker reported:  pernix worker dispose <dispatch>, then pernix item branch, pernix item pushed, gh pr create, pernix item move {id} --to code-review
    Leaked terminals: pernix worker sweep
    Record progress through pernix commands, never by editing .pernix/.
    ```
  - Spec arm untouched (R1.5). Standards fold untouched (R1.4). Doc comment: R7.2 -> this spec R1.
- **Interfaces:** `start_prompt(&Item, Option<&str>) -> String`, unchanged.
- **Reuses:** Spec arm's Doorbell/Prefix/Leaked/Record lines verbatim.

### D2. Coordinator manual (`src/pernix/skills/pernix-coordinator/SKILL.src.md`)
- **description:** "Coordinator manual for a Pernix Spec or One-Off item. Use when you are the coordinator (assignee) of a Pernix Spec or One-Off item, when your start prompt's first line starts "You are the coordinator (assignee) of Pernix", or when you drive a Spec item through requirements, design, tasks and implementation, or a One-Off through its worker, review and QA, with Orca workers."
- **`## Role`:** "one Pernix Spec or One-Off item". Architect sentence scoped to Spec.
- **`## Start`:** spec-dir sentence scoped to Spec.
- **New `## One-Off`** (after `## Foreman`, before `## Spec phases`), numbered:
  1. Skip `## Spec phases`, `## Implementation` and Closeout steps 1-2.
  2. One worker: `orca orchestration task-create --spec "<brief>" --json`, then `orca orchestration worker-start --task <t> --worktree current --agent <agent> --json`. Brief = item description verbatim (`pernix item show <id> --json`), the STANDARDS block of your start prompt verbatim, and: work on a new branch, commit, push, `worker_done` body = branch name and head SHA; run no `pernix item` move or record.
  3. `worker_done`: `pernix worker dispose <dispatch>`, then `## Closeout` from step 3 with the worker's branch and SHA (branch already pushed).
  4. Worker failure: `## Implementation` worker-failure rules.
- **Closeout step 10:** subject `"spec <id> done"` -> `"<spec|one-off> <id> done"` (R4.4).
- **Report-only line:** unchanged.
- **Hard rule 2 cap:** no `tasks.md` -> 2, already covers One-Off.

### D3. Foreman manual (`src/pernix/agents/pernix-foreman.src.md`)
- **Role intro (line 11):** "one coordinator (C) per Spec or One-Off item, started by `pernix item start <id>`; a report-only One-Off gets a plain assignee." Drops "the assignees of One-Off items" (R8.2).
- **`## C traffic`**, define once: `<C run>` = the first Run in `orca orchestration run-list --json` `.result.runs[]` whose objective equals `"pernix <id>"` (newest first: a restarted C wins).
  - Answer wake (R7.2): `send --to run:<C run> --type question --subject "FOREMAN: answer <msg_id> re: <question subject>" ...`. Drops the `<C dispatch>` definition.
  - Mid-run (R7.1): `send --to run:<C run> --type question --subject "FOREMAN: <topic>" ...`.
  - No such Run (report-only One-Off assignee): `--to dispatch:<d>` of its open assignment while `worker-show` reports it active.
  - Send fails, or no Run and no active dispatch -> halt rule (R7.3).
- **C final `worker_done`:** recognise `spec <id> done` or `one-off <id> done`.
- **Size:** agy emit is 24 991 B against the 25 000 B foreman cap. Net change must be <= +9 B; offset only inside the edited lines (the Role intro rewrite frees ~25 B). Never trim a feature; over budget -> ask C with numbers.

### D4. `pernix` skill (`src/pernix/skills/pernix/SKILL.src.md`)
- No One-Off assignee flow text there today (lines 31, 34 are type/create rules). No change; implementer re-greps (R8.3).

### D5. Architecture docs (Q4)
- `docs/architecture/assignee-start.md`: Components table, CLI start flow row: prompt by type: Spec and One-Off -> coordinator prompt (`pernix-coordinator`), report-only One-Off -> assignee prompt (`pernix`). Link this spec.
- `docs/architecture/spec-engine.md` line 16: "Coordinator start prompt for Spec items" -> "for Spec and One-Off items (report-only One-Off: assignee prompt; this spec supersedes R7.2)".

### D6. Generated copies
- `node scripts/build.mjs` (pnpm/node 22 per standards) regenerates `pernix/`; `--check` clean. No hand edits.

## Data Models

None. No field, event, route or wire type changes.

## Error Handling

1. **Worker stops without push or branch.** C's Closeout step 3 `pernix item pushed` / T7 refuse (`BranchRecorded`, `HeadRecorded`, R2.6). C sends a rework task or retries per worker-failure rules. Board unchanged.
2. **C tries T9 itself.** C holds AS, not RV: refused. Manual already says "You run no move out of Code Review or QA".
3. **Foreman `run-list` finds no `pernix <id>` Run for a coordinator item** (C died before `run-create`). Halt rule; foreman never guesses a mailbox.
4. **Two C Runs after `--restart`.** List order newest first; first match is the live C. Old Run's mail sits unread, harmless.
5. **Skips changed to ALL after start.** Prompt chosen at start; C's manual report-only line already routes to T15. `--restart` re-renders by current skips.

## Testing Strategy

All fake-backed. No real `orca`, `claude`, `agy`, `opencode`, no live pernixd, no home dirs (RL2).

### Unit Testing
- `crates/pernix-engine/tests/prompt.rs`:
  - `one_off_prompt_unchanged` -> `report_only_one_off_prompt_unchanged`: fixture with `skips = Skips::ALL`, same expected bytes (R5.2).
  - New `one_off_prompt_is_coordinator`: full expected text of D1, plus standards fold; asserts no "Do the work the description asks" (R1.1-R1.4).
  - Spec test unchanged (R1.5).
- `tests/unit/pernix-manuals.test.mjs`:
  - line 126 description pins -> D2 description phrases.
  - lines 499, 609 `dispatch:` pins -> `run:<C run>` forms and the `<C run>` definition (R7.1, R7.2).
  - New: coordinator `## One-Off` section names `## Closeout` step 3 and contains no copied Closeout command lines (R8.1); foreman has no `--to dispatch:<C` (R7).
  - Existing size, build-check and wake tests stay green.

### Integration Testing
- `crates/pernix-cli/tests/item_start.rs::worker_start_argv_from_matrix`: first line -> `You are the coordinator (assignee) of Pernix One-Off item {id}: Argv check` (R1.7). Uses fake-orca only.
- `crates/pernix-rules/tests/transitions.rs` new `one_off_walk_without_docs` (R6.2): One-Off, skips NONE, no docs. Planned -T5(AS)-> In Progress; RecordBranch, RecordPush (AS); T7 (AS) -> Code Review; T9 (RV) before report -> fails `ReportPresent`; review record pass; T9 (RV) -> QA; cases reviewed, run on head, all pass; T12 (QA) -> PR; merged, cleanup, assignment end; T14 (FM) -> Done. Reuses existing fixture helpers.

### End-to-End Testing
- None automated (live Orca forbidden). E6 address correctness rests on D3 matching the shipped doorbell form (`bell.rs` tests) and the 1.4.203 probe (send `run:<id>` delivered).

## Task outline (for tasks phase)

Two workers max, disjoint files:
- **W1 Rust:** D1 + `prompt.rs`, `item_start.rs`, `transitions.rs` tests.
- **W2 Text:** D2, D3, D5, manual tests, regenerate `pernix/`.

## Open questions

None. Q1-Q4 ruled (requirements.md).

## Links

- Related specs: `docs/specs/2026-11-27-watch-doorbell` (mailbox rules), `2026-11-28-auto-merge-default` (D5 One-Off autoMerge false), `2026-11-27-spec-engine` (R7.2 superseded).
- Architecture docs: `docs/architecture/assignee-start.md`, `docs/architecture/spec-engine.md`, `docs/architecture/watch-doorbell.md`.
