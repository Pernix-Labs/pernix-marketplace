---
status: approved
createdAt: 2026-12-05T18:32:42Z
updatedAt: 2026-12-05T19:11:43Z
approvedAt: 2026-12-05T19:11:43Z
---

# Design: One-Off items get a coordinator

**Spec ID:** 2026-12-05-oneoff-coordinator
**Requirements:** [requirements.md](./requirements.md)

## Overview

One-Off (no skips) starts a coordinator C, same skill as Spec. C skips doc phases, DAG and Closeout steps 1-2, dispatches one worker (branch, commit, push), then runs Closeout steps 3-10 unchanged: record branch/push, PR, move to code-review, independent reviewer, QA pair, verdict, merge. Report-only One-Off (`Skips::ALL`) keeps today's direct prompt (Q2 O2). Board unchanged for the flow (Q1 O1). Auto Merge for One-Off follows RL5 (R9, D7): rules, model, store, engine, web and text change at the exclusion sites X1-X14. E6: foreman addresses C at `run:<C run>`, the mailbox the daemon doorbell already rings, never `dispatch:<d>`.

Change set: one `match` arm in `start_prompt`, manual text, tests, two architecture docs; then D7 (One-Off Auto Merge).

## Supersedes

- **auto-merge-default** (`docs/specs/2026-11-28-auto-merge-default/`), by RL5 and R9:
  - **D5** (resolution: `self.ty == ItemType::Spec && ...`): One-Off resolves like a Spec (R9.1).
  - **R1.4** `SpecOnly` clause, **R3.2**, **R5.4**, **Q6**: One-Off is settable, resolves own ?? default, shows the control (R9.3, R9.1, R9.8).
  - **R1.5 and DV4** (EditType resets the value): EditType keeps the value, no event (R9.5).
  - **D1, DV-F5, C4 migrate, DV-PRE** (a One-Off always stores `false`): a One-Off is stored like a Spec (R9.4, R9.6).
  - **D3** legacy rule: extended to non-terminal One-Offs (R9.6).
  - **D9** (`autoMergeSetting` Spec only): any type (R9.7).
  - Those docs stay as written; this note and R9 are the record.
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
- **Merge**: `auto_merge_resolved` follows own value or default for One-Off (RL5, D7). Foreman `## PR verdict` reads `autoMerge`/`pr.permission` for every type already (R4.2), so no manual merge text changes.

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
  - Answer wake (R7.2): `send --to run:<C run> --type question --subject "FOREMAN: answer <msg_id> re: <question subject>" ...`. Drops the `<C dispatch>` definition. Superseded 2026-12-08 (v0.0.11 e2e R7-3): the reply alone wakes C, no send.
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

### D7. One-Off Auto Merge (R9, RL5)

Rule: Auto Merge is no longer type-gated anywhere. Auto Approve stays Spec-only. Every change below deletes a type check or a One-Off branch; nothing new is added.

| Site | Today | Change | R |
|---|---|---|---|
| X1 `crates/pernix-model/src/item.rs:67-79` | `ty == Spec &&` in both fns | `auto_merge_resolved`: `self.auto_merge.unwrap_or(default)`; `follows_default`: `self.auto_merge.is_none()`; doc comments `:40`, `:67` drop "Spec only" / "One-Off is always false" | R9.1, R9.2 |
| X2 `crates/pernix-rules/src/fields.rs:108-111` | `spec_only` then `human_only` | drop `spec_only`; `human_only` stays | R9.3 |
| X3 `crates/pernix-rules/src/fields.rs:62-74` | non-H Spec -> One-Off refused if own Auto Approve or Auto Merge | condition keeps only `item.auto_approve.is_some()`; action always `SetAutoApprove` | R9.5 |
| X4 `crates/pernix-rules/src/fields.rs:196-201` | reset `auto_merge` to `None`/`Some(false)`, event | delete the reset and its event; value carried | R9.5 |
| X5 `crates/pernix-rules/src/transition.rs:65-75`, `:131-147` | H-only check and stored value Spec-only, One-Off `Some(false)` | H-only check for `cmd.auto_merge` on any type (Auto Approve check stays Spec-only); `let auto_merge = cmd.auto_merge;` event when `is_some()`; drop the review F5 comment | R9.4 |
| X6 `crates/pernix-store/src/item_io.rs:639-653` | `&& item.ty == ItemType::Spec` | drop the type test; doc comment says non-terminal item | R9.6 |
| X7 `crates/pernix-engine/src/core.rs:2186-2192` | `auto_merge_setting` when `Ui && Spec` | when `Ui`; `auto_approve_setting` unchanged. `crates/pernix-model/src/wire.rs:162` doc: "UI listener only (D9)"; regenerate `web/src/api/AutoMergeSetting.ts` with `cargo xtask gen-ts`, never hand-edit | R9.7 |
| X8 `crates/pernix-engine/src/migrate.rs:355` | `(!spec).then_some(false)` | `None` | R9.6 |
| X9 `web/src/item/Details.tsx:143` | `edit && v.type === "spec"` | `edit` | R9.8 |
| X10 `web/src/form/SidePanels.tsx:242-259`, `:349` | default read, Off fallback and Approvals panel gated by `spec` | default read and Off fallback for any type; panel renders for any type, Auto Approve radio inside stays `spec`-gated | R9.8 |
| X11 `web/src/form/state.ts:144-146`, `:175`, `:213-217` | One-Off body `autoMerge: false`; base `null` for One-Off; diff inside `if (spec)` | body: send `v.autoMerge` when not null for any type; base as the Spec branch for any type; `set-auto-merge` diff outside the `spec` block | R9.8 |
| X12 `web/src/system/AutoMergeDefault.tsx:27-28`, `crates/pernix-cli/src/cli.rs:506` | "Spec items" | "Spec and One-Off items" (merge lines only; Auto Approve lines `:31-32` unchanged) | R9.11 |
| X13 `src/pernix/skills/pernix/SKILL.src.md:34`, `src/pernix/agents/pernix-foreman.src.md:128` | exit 10 naming `SetAutoApprove` or `SetAutoMerge` | name `SetAutoApprove` only, "own Auto Approve value"; regenerate `pernix/` | R9.11 |
| X15 `web/e2e/fake/server.ts:227-238`, `:392-397` | fake resolves Auto Merge for Spec only | Auto Merge resolution and `set-auto-merge` for any type; Auto Approve stays Spec-only | R9.8 |
| X14 `docs/architecture/store.md:18`, `:20`, `:36` | One-Off always `false`; legacy rule Spec-only; One-Offs readable by older daemon | item without own value writes no key; legacy rule for any non-terminal item; older daemon reads only items whose value and history come from it | R9.11 |

- **No change:** `flags.rs:93`, `deps.rs:266` (already resolved), `crates/pernix-cli/src/build.rs`, `crates/pernix-api`, `web/src/item/approvals.tsx`, `form/text.ts`, wire shape, `PROTOCOL`.
- **Report-only One-Off (R9.10):** no skips branch anywhere. The value is stored and shown but T15 has no merge, so it has no effect.
- **Legacy (R9.6):** existing One-Offs store `false`. Old daemons never wrote `SetAutoMerge` on a One-Off (`SpecOnly`), so a One-Off `false` without event is never a human Off: it loads unset and follows the default. A One-Off retyped from a Spec with an own value has an event (X4 today) and stays Off, the safe direction. Default off: resolved value of every existing item unchanged.
- **Older daemon (NFR):** a One-Off with no key is read-side only there, as a Spec already is (auto-merge-default D13a). Upgrade together, unchanged rule.
- **Error handling:** non-H `SetAutoMerge` on a One-Off now returns `HumanOnly` instead of `SpecOnly`; `pernix item auto-merge` maps it with the existing exit code for `HumanOnly`.

## Data Models

None for D1-D6. D7: no new field, event, route or wire type; `Item.auto_merge` and `ItemView.auto_merge_setting` change meaning for One-Off only (R9).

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

### D7 tests (R9.12)

Existing tests that pin the old One-Off rule are updated in place.

- **Rules** `crates/pernix-rules/tests/fields.rs`:
  - `one_off_has_no_auto_fields` -> `one_off_has_no_auto_approve`: `SetAutoApprove` still `SpecOnly`; `SetAutoMerge` by H accepted, by non-H `HumanOnly` (R9.3).
  - `set_auto_merge_tri_state_history`: add One-Off loop (R9.3).
  - `edit_type_resets_to_unset` -> `edit_type_keeps_auto_merge`: value kept both directions, no `auto-merge` event; `edit_type_events_carry_reset_fields` and the `:759-774` refusal test: non-H retype refused only for own Auto Approve (R9.5).
  - `crates/pernix-rules/tests/transitions.rs` `create_unset_or_explicit`, `create_explicit_records_event`, `create_explicit_values_human_only`: add One-Off cases (R9.4).
  - flags/preconditions: One-Off with resolved on and approved PR, green CI: no MergePermission flag, T14 `MergePermission` passes; off: flag and refusal (R9.2). Reuse `merge_permission_follows_resolved`, `t14_follows_resolved_only` with a One-Off fixture.
- **Store** `crates/pernix-store/tests/roundtrip.rs`: `sealed_and_one_off_not_converted` -> `sealed_not_converted_one_off_converted` (non-terminal One-Off `false` without event loads unset; with event stays Off; sealed stays Off); `resolved_identical_before_and_after_conversion` keeps One-Off fixtures with default off (R9.6).
- **Engine** `crates/pernix-engine/tests/settings.rs::resolved_read_every_combination` (covers X1 for every own x default x type): `want = own.unwrap_or(default)` for both types; `autoMergeSetting` present on Ui for both (R9.1, R9.7). `crates/pernix-engine/tests/migrate.rs` (`one_off` fixture `:357`): migrated One-Off stores unset (R9.6).
- **CLI** `crates/pernix-cli/tests/commands.rs` `item_auto_merge_tri_state`, `create_auto_merge_bare_on_off_absent`: add a One-Off case through the fake-backed daemon (R9.9).
- **Web** vitest: `web/src/item/approvals.test.tsx:123` -> One-Off shows the control when editable (R9.8); `web/src/form/state.test.ts:53`, `:113`, `:309` -> One-Off body and diff as Spec (R9.8); `web/src/system/AutoMergeDefault.test.tsx:108`, `:117` text (R9.11). Playwright `web/e2e/approvals.spec.ts:288` (fake daemon) -> One-Off control; `web/e2e/axe.spec.ts` green.
- **Manuals** `tests/unit/pernix-manuals.test.mjs:1340-1345`, `tests/unit/pernix-skill.test.mjs:105`: new X13 text; `:1019` `item auto-merge` grant row stays H.

### End-to-End Testing
- None automated (live Orca forbidden). E6 address correctness rests on D3 matching the shipped doorbell form (`bell.rs` tests) and the 1.4.203 probe (send `run:<id>` delivered).

## Task outline (for tasks phase)

Two workers max, disjoint files:
- **W1 Rust:** D1 + `prompt.rs`, `item_start.rs`, `transitions.rs` tests.
- **W2 Text:** D2, D3, D5, manual tests, regenerate `pernix/`.
- **W3 Rust + text (D7):** X1-X8, X12 CLI help, X13, X14 and their tests.
- **W4 Web (D7):** X9-X12 web, X15 and web tests. Disjoint from W3 (W3 owns the regenerated `web/src/api/AutoMergeSetting.ts`; the type shape is unchanged), so W3 and W4 run in parallel.

## Open questions

None. Q1-Q4 ruled (requirements.md).

## Links

- Related specs: `docs/specs/2026-11-27-watch-doorbell` (mailbox rules), `2026-11-28-auto-merge-default` (D5, R1.4, R1.5, R3.2, R5.4, DV4 superseded for One-Off by D7), `2026-11-27-spec-engine` (R7.2 superseded).
- Architecture docs: `docs/architecture/assignee-start.md`, `docs/architecture/spec-engine.md`, `docs/architecture/watch-doorbell.md`.
