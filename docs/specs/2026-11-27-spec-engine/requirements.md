---
status: approved
createdAt: 2026-11-27T05:48:00Z
updatedAt: 2026-11-27T05:52:32Z
approvedAt: 2026-11-27T05:52:32Z
---

# Requirements: Spec engine (tasks parser and validator, materialize, prompt render, DAG events, dispose)

**Spec ID:** 2026-11-27-spec-engine
**Author:** architect worker, task_8c7b11c0d914

## Introduction

Plan P70 = breakdown row P12 (proposal §4): tasks.md parser and validator (accepting ticked boxes), materialize (approved task DAG to Orca tasks), prompt render, DAG events, dispose. Crates `pernix-rules`, `pernix-engine`, `pernix-cli` (+ `pernix-model`, `pernix-store`, `pernix-api`, `pernix-orca` only where a command, stored key, wire type or fake needs it; regenerated `web/src/api/*.ts`). One PR, merges and passes tests alone. Builds on assignee-start (#29 `7ccf461`).

Rust successor of the orca-spec-workflow shell DAG path (claude-marketplace `src/spec-workflow-orca/skills/orca-spec-workflow/scripts/dag/`): `lib/parse-tasks.sh`, `validate-dag.sh`, `materialize-dag.sh`, `render-task-spec.sh`, `dag-event.sh`, `journal-append.sh`, `dispose-worker.sh` (AR §12 verdict R, AR §14 C14). User = the Spec item's assignee, which is the coordinator (C) per human ruling 2026-11-26 (below): C starts architects and workers, reviews their work, attaches the docs; it does not write them.

Today (main `7ccf461`):
- Spec docs are item attachments with daemon gates: `DocState { gate, current, approval { by, via, quote, at, hash } }` (`pernix-model/src/docs.rs`). Upload and submit: AS or FM (`pernix-rules/src/docs.rs`). An edit to an approved doc resets it to draft.
- No tasks parser, no DAG state, no Orca task writes anywhere in `crates/` (grep `dag`, `task-create`: none outside Orca read schema).
- Start prompt: fixed template `pernix-engine/src/prompt.rs::start_prompt` ("P12 replaces"), same text for Spec and One-Off.
- Orca writer: `pernix-cli/src/orca_write.rs` runs `worker-start` only; fake orca `pernix-orca/src/bin/fake-orca.rs` maps argv to fixtures; tripwires `pernix-cli/tests/orca_tripwire.rs`, `pernix-daemon/tests/nospawn.rs`.
- T7 (In Progress → next stage) has no DAG precondition (`pernix-rules/src/table.rs`); WM T6 asks for "Spec: DAG `status` exit 0".
- Web switches `Op`, `Action`, `RuleError`, `Pre`, `FlagReason` exhaustively (`web/src/text/never.ts` `assertNever`, used in `history.ts`, `rules.ts`, `pre.ts`, `flags.ts`). `EventKind` and `EventDetail` are not switched exhaustively (assignee-start added `Attention` with no web change).

Source keys: **PR** = proposal.md, **AR** = research/architecture.md, **WM** = research/workflow-model.md, **K** = charter (plan.md), **DS** = design screen notes (`design/screens/*/build/*.py`), **AS-n** = assignee-start requirement n, **L-n** = assignee-start closeout limit n. Old scripts by file name.

## Alignment with Product Vision

- K9, K10, PR "Decided by default" 7: Spec DAG tasks are not board items; the Tasks attachment is the plan, its live progress shows on the item.
- K11: materialize reads only an approved Tasks doc, at the approved hash.
- K12: every DAG mutation is an item history event (WM §2: "spec `journal.md` → item history, DAG events as `op: dag`").
- K14: every new route has a CLI command (parity test).
- K15: DAG events reach watchers through the existing event and watch path.
- K18: parser and validator are pure, allocation-bounded, property-tested.
- K22: the foreman drives implementation; C runs the DAG without per-step human approval.
- AR D6, AS-8: `pernixd` spawns nothing; every Orca write runs in the caller's CLI process.

## Rulings and deviations

### Binding rulings

- **RL1 (human 2026-11-26, via foreman, assignee-start R-3):** "the "Specifying" agent who is assigned the item isn't the one writing the specs. It coordinates and reviews its architects and workers, like the orca-spec-workflow documents today." Binding for this spec: Spec assignee = coordinator.
- **RL2 (foreman brief):** efforts, models and agents come from the Orca-read matrix (`GET /api/agents`, AS-12); no built-in list.
- **RL3 (foreman brief):** `pernix watch` delivery unchanged while thread th_64d1ba551e (P69) is open; DAG events use the existing event/watch path only.
- **RL4 (foreman brief):** LIVE ORCA FORBIDDEN (R14).
- **RL5 (standing):** max two independent review rounds; record-only amendments need no gate; closeout carries a requirement-to-test table (R16).

### Deviations from proposal, designs and old scripts

- **DV1.** PR §1.1 Specifying "The assignee writes Requirements, Design and Tasks"; DS `board/build/notes.py:7` same text; DS `item/build/p4_docs.py:58` "claude writes Tasks once Design is approved". Follows RL1: the assignee coordinates, architects write, the assignee uploads and submits (existing AS rights). Effect: R7 (coordinator start prompt), R6 (architect phase prompts). Design note texts are W4's (NG1).
- **DV2.** Old grammar: "Checkboxes = plan notation, never ticked. Doc FROZEN"; `parse-tasks.sh` rejects `- [x]`. Ticked boxes are accepted and ignored for identity (R1.3, R5.6); plan Candidate "Make the validator accept ticks after materialize".
- **DV3.** Old `Agent:` hints validated against the shipped `agent-matrix.json` (`claude`, `codex`, `cursor`, `opencode`; default `claude:opus:medium`). Validated against the Orca-read matrix instead (RL2, R2.6, Q3).
- **DV4.** Old map `.claude/orca-spec/runs/<run>/dag-map.json`, machine-local, written once at the end of a run. DAG state lives on the item (committed on the `pernix` branch) and is recorded per created task (R4, R5.9).
- **DV5.** Old `journal-append.sh` lines in `docs/specs/<id>/journal.md` → item history events and watch events (R10).
- **DV6.** DS `item/build/p4_docs.py:28` Tasks "Live progress from the item branch. The assignee ticks a box when the task's commit is pushed." Progress comes from DAG state, not branch ticks (per Q4 rec).
- **DV7.** AS NG4 kept Orca writes other than `worker-start` as foreman/C verbs. This spec moves `task-create`, `task-update --status blocked`, `worker-release`, `terminal close`, `worktree rm` into `pernix` CLI commands (R5, R8, R12), all in the caller's process.
- **DV8.** Old `render-task-spec.sh` named plugin script paths (`validate-dag.sh`, `agent-matrix.sh list`, the grammar template file). Rendered prompts name `pernix` commands and carry the grammar inline (R6.4).
- **DV9.** Old `dag-event.sh` had no way past the rework cap (WM §1.6 notes the gap). Override per Q7.
- **DV10.** Old `dispose-worker.sh rm-worktree` deleted the pushed remote branch. Per Q5 rec, `pernix` prints the remote delete command instead of running it.

## Goals

- **G1.** A tasks.md in the DAG grammar, ticked or not, parses and validates with every error listed, offline and in the daemon, with one pure parser.
- **G2.** C turns the approved Tasks doc of its Spec item into Orca tasks with one command; reruns create only what is missing or changed; no duplicate Orca task under replay, race or partial failure.
- **G3.** Prompts for impl workers, verifiers, rework, architect phases and the Spec coordinator render deterministically from item data, with repo standards folded in.
- **G4.** DAG events (impl done, verify done, rework, cap) run as a deterministic state machine on the item, recorded in history and visible to watchers and the item view.
- **G5.** C disposes finished workers and their worktrees with one command per worker and one sweep, never closing its own terminal or losing uncommitted work.
- **G6.** `pernixd` still spawns nothing; no test reaches a real `orca`.
- **G7.** Wire changes additive; generated types regenerated; `PROTOCOL` stays 2 unless design names a break.

## Non-goals

- **NG1.** Hand-written `web/` files (W4: Tasks progress UI, DV1 texts, refusal texts). threads-docs-ui owns `web/` except `web/src/api`. Exception only as ruled in Q1.
- **NG2.** Migrate (P13), release changes, plugin manuals and hooks (M1, M2: the coordinator and foreman manuals on `pernix` verbs).
- **NG3.** Any change to how `pernix watch` delivers events or mail (RL3).
- **NG4.** Running `worker-start` for DAG tasks. Orca readiness (`task-list --ready`) and the live-worker cap (`ORCA_SPEC_MAX_WORKERS`) stay with C; `pernix` prints the dispatch command (R8.4).
- **NG5.** Spec DAG tasks as board items (PR default 7, WM A5).
- **NG6.** Gate-to-thread mapping (`thread-gates.sh`): replaced by doc approvals and item threads already shipped.
- **NG7.** `inbox-watch.sh`, `dash-call.sh`, `agent-matrix.sh` (AR §12 verdict X or replaced by AS-12).
- **NG8.** Starting architects or workers through `pernix item start` (that path stays the item assignee's start, AS-4).
- **NG9.** One-Off start prompt changes beyond what R7 needs.

## Requirements

Each criterion ends with its test as `→ crate/tests/file.rs::name` (design may rename; closeout keeps the table). Criteria that depend on an open question say "per Qn".

### Requirement 1: Tasks parser

**User Story:** As C, I want one parser for the DAG grammar, so that validator, materialize, render and status read the plan the same way. (`parse-tasks.sh`, AR §12)

#### Acceptance Criteria

1. WHEN a tasks.md is parsed THEN the parser SHALL return, in document order, every task with its coord, title, the fields `Deps`, `Files`, `Agent`, `Verify`, `Isolation` (first occurrence wins, trimmed), and every other indented line as body, verbatim; frontmatter, `##` headings and non-indented prose SHALL end the current task. → `pernix-rules/tests/tasks_parse.rs::fields_body_and_order`
2. WHEN a top-level line starts `- [` THEN it SHALL be a task line: coord = first token with one trailing `.` stripped, matching `^[0-9]+(\.[0-9]+)*$`; otherwise a parse error with its 1-based line number. → `pernix-rules/tests/tasks_parse.rs::coord_rules_and_line_numbers`
3. WHEN the marker is `- [ ]`, `- [x]` or `- [X]` THEN the task SHALL parse the same way and carry the tick as a separate flag; any other marker SHALL be a parse error. (DV2) → `pernix-rules/tests/tasks_parse.rs::ticked_boxes_accepted`
4. WHEN coords are compared anywhere (deps, duplicates, map keys, status order) THEN the comparison SHALL be on the coord string, so `2.10` and `2.1` differ. → `pernix-rules/tests/tasks_parse.rs::coords_compare_as_strings`
5. WHEN input is CRLF, has a BOM, or is not valid UTF-8 THEN CRLF and BOM SHALL parse like LF without them, and invalid UTF-8 SHALL be one error naming the byte offset. → `pernix-rules/tests/tasks_parse.rs::crlf_bom_utf8`
6. WHEN any input up to the attachment size cap is parsed THEN the parser SHALL not panic and SHALL round-trip every task line, field and body line it read (property test). → `pernix-rules/tests/tasks_props.rs::parse_never_panics_and_round_trips`
7. WHEN every tasks.md under this repo's `docs/specs/*/tasks.md` is parsed THEN each SHALL parse with zero errors (ticked and unticked plans in history). → `pernix-rules/tests/tasks_parse.rs::repo_plans_parse`

### Requirement 2: DAG validator

**User Story:** As an architect and as C, I want every structural error listed before approval, so that every Orca-ready task is safe to dispatch. (`validate-dag.sh`)

#### Acceptance Criteria

1. WHEN a parsed plan is validated THEN it SHALL report all of these as errors, each with coord or line: parse errors; no tasks; duplicate coords; a dep on itself; a dep on an unknown coord; a cycle (naming one coord on it); `Verify:` present but empty; `Isolation:` other than `worktree`. → `pernix-rules/tests/tasks_validate.rs::structural_errors_all_listed`
2. WHEN two tasks list the same path in `Files` and neither reaches the other through `Deps` THEN it SHALL be an error naming both coords and the path. → `pernix-rules/tests/tasks_validate.rs::shared_file_needs_dep_path`
3. WHEN the longest dependency chain exceeds 10 THEN it SHALL be a warning, not an error. → `pernix-rules/tests/tasks_validate.rs::deep_chain_warns`
4. WHEN the plan is valid THEN the result SHALL carry task count and max depth (old `OK: N task(s), max depth D.`). → `pernix-rules/tests/tasks_validate.rs::ok_summary`
5. WHEN errors exist in stage order (parse and graph errors, then cycles, then file overlap) THEN later stages SHALL not run on a broken graph and SHALL not report false overlaps (old staged exits). → `pernix-rules/tests/tasks_validate.rs::stages_stop_on_broken_graph`
6. WHEN a task has `Agent:` THEN the hint SHALL be checked against the Orca-read matrix (RL2) with the syntax and `any` meaning of Q3: at matrix `source: orca` an unknown agent, a model the agent does not list, or an effort the model does not list SHALL be an error naming the listed values; at `stale` or `agents-only` only the agent SHALL be checked and model/effort SHALL pass with a warning; at `unavailable` or with no matrix (offline validate) hints SHALL be syntax-checked only, with one warning. (Mirrors AS-12.12/12.13) → `pernix-rules/tests/tasks_validate.rs::agent_hints_against_matrix`
7. WHEN the validator runs THEN it SHALL be pure (no I/O, matrix passed in) and validate a 200-task plan in under 5 ms on CI hardware. → `pernix-rules/tests/tasks_validate.rs::pure_and_fast`

### Requirement 3: `pernix spec validate`

**User Story:** As an architect, I want to validate my tasks.md before handing it back, so that C never submits a broken plan. (`render-task-spec.sh --phase dag` "MUST pass before pending-review flip")

#### Acceptance Criteria

1. WHEN `pernix spec validate <file>` runs THEN it SHALL print every error and warning (one per line, `ERROR:` / `WARN:` prefix as the old script) and the R2.4 summary, exit 0 when valid, and exit a distinct code stated in design when not. → `pernix-cli/tests/spec_validate.rs::plain_output_and_exit`
2. WHEN `--json` is given THEN the output SHALL decode to the generated wire type of the validation result. → `pernix-cli/tests/spec_validate.rs::json_decodes`
3. WHEN the daemon is reachable THEN agent hints SHALL be checked against its matrix (R2.6); WHEN it is not THEN validation SHALL still run with the offline warning and SHALL not fail for that reason. → `pernix-cli/tests/spec_validate.rs::offline_still_validates`
4. WHEN validate runs THEN it SHALL write nothing and make no Orca call. → `pernix-cli/tests/spec_validate.rs::read_only`
5. WHEN Tasks is submitted or approved (`SubmitDoc` / `ApproveDoc` for `tasks`) THEN, per Q6, the daemon SHALL refuse a Tasks attachment that fails R2.1-R2.2 with the validation errors, and nothing SHALL change. → `pernix-rules/tests/docs.rs::invalid_tasks_refused_at_submit` (per Q6)

### Requirement 4: DAG state on the item

**User Story:** As C and as the foreman, I want the coord-to-Orca-task map and every round on the item, so that a restart, a second machine or a new C resumes exactly. (DV4, AR §12 "coord <-> task map in the item")

#### Acceptance Criteria

1. WHEN a Spec item has been materialized THEN it SHALL store: the Tasks attachment id and hash materialized from; per coord its Orca task id, replaced task ids, agent flags, `Verify`, `Isolation`, a spec hash, removed mark, verify rounds `{sha, verifyTask | none, verdict?, requests?}`, rework count, rework task, approved, escalated. → `pernix-store/tests/dag.rs::dag_state_round_trip`
2. WHEN an item file without DAG keys loads THEN it SHALL mean "not materialized"; files are not backfilled; a file with DAG keys SHALL round-trip byte-identical; sealed main-era items SHALL check `Match`. → `pernix-store/tests/compat.rs::dag_keys_absent_and_round_trip`
3. WHEN DAG state changes THEN it SHALL change only through daemon commands with idempotency keys (no hand edit path), and one history event SHALL be appended per change (per Q1). → `pernix-engine/tests/dag.rs::every_change_has_history`
4. WHEN the item is read (`GET /api/items/{id}`, `pernix item show --json`) THEN `ItemView` SHALL carry an optional DAG view: per coord state (R9.1), counts approved / total (removed excluded), and the materialized-from attachment. → `pernix-engine/tests/dag.rs::item_view_carries_dag`
5. WHEN the same item is changed on two machines between syncs THEN DAG state SHALL follow the store's existing last-writer-wins rule with the losing values in history. → `pernix-store/tests/dag.rs::dag_lww_losers_in_history`

### Requirement 5: Materialize

**User Story:** As C, I want `pernix spec materialize <id>` to compile the approved Tasks doc into Orca tasks, so that no agent retypes the plan. (`materialize-dag.sh`)

#### Acceptance Criteria

1. WHEN materialize runs THEN the daemon SHALL refuse before any Orca call unless: item type Spec; status In Progress; caller AS (the open assignment's verified handle) or FM; Tasks gate `approved`; the approved attachment's hash equals `approval.hash`; the plan passes R2.1, R2.2 and R2.6. Refusals SHALL use the existing refusal output and rule exit code (10). → `pernix-engine/tests/dag.rs::materialize_preconditions`
2. WHEN the check passes THEN the daemon SHALL take a per-item materialize lease (like the AS-5 start lease, R-L); a second check while it is held SHALL be refused with "materialize already in progress", nothing spawned; the lease SHALL release on record, on an explicit failure report, or on expiry stated in design. → `pernix-cli/tests/spec_materialize.rs::concurrent_materialize_one_writer`
3. WHEN coords are new THEN the CLI SHALL run one `orca orchestration task-create --spec-file <f> [--deps <json ids>] --json` per coord in topological order (deps first, ties in document order), each spec rendered by R6.1, the file owner-only and deleted after the call, each child under a hard timeout stated in design. → `pernix-cli/tests/spec_materialize.rs::new_coords_created_in_topo_order`
4. WHEN a rerun finds every coord unchanged THEN it SHALL make no Orca write and no item change, and print `0 created, 0 replaced, 0 orphaned, N unchanged, 0 warning(s)`. → `pernix-cli/tests/spec_materialize.rs::unchanged_rerun_writes_nothing`
5. WHEN a coord's rendered spec or dep ids changed (drift) THEN, by its Orca task status read with one `task-list --json`: `completed` → warning, coord kept; `dispatched` → warning, coord kept; any other → old task `task-update --status blocked`, new task created, old id appended to replaced ids. A coord removed from the doc SHALL be marked removed (and its task blocked unless completed or dispatched, which warn); a removed coord that returns SHALL get a fresh task. → `pernix-cli/tests/spec_materialize.rs::drift_replace_orphan_reintroduce`
6. WHEN the spec hash is computed THEN it SHALL cover the rendered spec text and compact dep ids, and SHALL NOT change when only checkbox ticks change (DV2). → `pernix-rules/tests/tasks_render.rs::ticks_do_not_drift`
7. WHEN any warning remains THEN materialize SHALL exit a distinct code stated in design (old exit 3: drift needs a decision) after recording everything else. → `pernix-cli/tests/spec_materialize.rs::warnings_exit_code`
8. WHEN `--dry-run` is given THEN it SHALL print each planned create, replace and orphan, make no Orca write and no item change; the task-list read MAY run and its failure SHALL only suppress drift decisions with one warning. → `pernix-cli/tests/spec_materialize.rs::dry_run_writes_nothing`
9. WHEN a `task-create` fails or times out after earlier creates succeeded THEN the CLI SHALL record the coords created so far, report which coord failed with Orca's error, and exit a distinct code; a rerun SHALL create only the remaining coords. (DV4: old script saved the map only at the end) → `pernix-cli/tests/spec_materialize.rs::partial_failure_records_created`
10. WHEN the record post fails after Orca tasks were created THEN the CLI SHALL retry with the same idempotency key per existing CLI rules, then print every created coord and task id and exit a distinct "created, not recorded" code used for nothing else. → `pernix-cli/tests/spec_materialize.rs::created_not_recorded_exit`
11. WHEN materialize records THEN one history event SHALL carry the counts created, replaced, orphaned, unchanged, warned and the attachment id. → `pernix-engine/tests/dag.rs::materialize_history_counts`

### Requirement 6: Prompt render

**User Story:** As C, I want role prompts rendered from item data, so that any agent kind gets a self-contained, identical brief. (`render-task-spec.sh`)

#### Acceptance Criteria

1. WHEN an impl spec renders for a coord THEN it SHALL hold, in old order and wording with `pernix` names (DV8): role line, spec reference (item id and title), rules (touch only declared Files, no Spec doc edits, one commit naming the coord, `worker_done` body with commit SHA, failure = `--outcome failed`, blocked → `orca orchestration ask`), `TASK:` and the task block normalized to `- [ ]`, then standards (R6.5). → `pernix-rules/tests/tasks_render.rs::impl_spec_golden`
2. WHEN a verify spec renders with a SHA (and optional note) THEN it SHALL hold the read-only verifier role, `git show <sha>`, the standard check or the task's custom `Verify:` line, the `APPROVE` / `REJECT` body contract and the task block; `Verify: none` SHALL refuse to render. → `pernix-rules/tests/tasks_render.rs::verify_spec_golden`
3. WHEN a rework spec renders THEN it SHALL be the impl spec plus `REWORK <n> — verifier change requests (fix ALL, same rules as original task):` and the requests verbatim. → `pernix-rules/tests/tasks_render.rs::rework_spec_golden`
4. WHEN an architect phase spec renders (`requirements`, `design`, `dag`, `closeout`) with a spec dir and optional goal THEN it SHALL match the old phase texts with DV1 and DV8 applied: the architect writes only the doc file in the spec dir and never runs `pernix doc` commands (C uploads and submits); `dag` carries the grammar inline and `pernix spec validate <file>` as the must-pass check; `closeout` keeps its three steps. → `pernix-rules/tests/tasks_render.rs::phase_specs_golden`
5. WHEN the item's repo root has `.claude/orca-spec/standards.md` with non-blank content THEN every rendered spec SHALL end with `STANDARDS (human feedback — binding):` and the file verbatim; otherwise nothing is added. → `pernix-cli/tests/spec_render.rs::standards_folded`
6. WHEN the same inputs render twice THEN output bytes SHALL be equal; renders SHALL take item data only from the Tasks attachment version recorded at the last materialize (R4.1), or the approved version before the first. → `pernix-rules/tests/tasks_render.rs::deterministic_and_pinned_version`
7. WHEN `pernix spec render` runs (impl, `--verify --sha`, `--phase`) THEN it SHALL print the spec to stdout and change nothing. → `pernix-cli/tests/spec_render.rs::render_prints_only`

### Requirement 7: Spec item start prompt is the coordinator prompt

**User Story:** As the human, I want the Spec assignee told it coordinates, so that it never writes the spec docs itself. (RL1, DV1)

#### Acceptance Criteria

1. WHEN `pernix item start` starts a Spec item THEN the prompt file SHALL state the coordinator role: start architects and workers through Orca, review their work, attach and submit docs, never write the docs itself; and name the `pernix spec` commands (render phase, validate, materialize, event, status, worker dispose and sweep) and the existing identity, show and watch lines of `start_prompt`. → `pernix-engine/tests/prompt.rs::spec_start_prompt_is_coordinator`
2. WHEN a One-Off item starts THEN the prompt SHALL stay the AS-Q9 template unchanged. → `pernix-engine/tests/prompt.rs::one_off_prompt_unchanged`
3. WHEN either prompt renders THEN standards SHALL be folded per R6.5. → `pernix-cli/tests/item_start.rs::start_prompt_folds_standards`

### Requirement 8: DAG events

**User Story:** As C, I want one command per worker message to advance the coord, so that verify minting, rework and the cap never depend on judgment. (`dag-event.sh`)

#### Acceptance Criteria

1. WHEN `pernix spec event <id> impl-done --coord <c> --sha <sha> [--note]` runs for a coord with `Verify: none` THEN the coord SHALL be approved and the round recorded with no Orca call; otherwise the CLI SHALL create one verify task (spec R6.2) and the round `{sha, verifyTask}` SHALL be recorded. → `pernix-engine/tests/dag.rs::impl_done_mints_verify_or_approves`
2. WHEN impl-done repeats for a coord and SHA that already have a round THEN it SHALL change nothing, make no Orca call and print the existing verify task. → `pernix-cli/tests/spec_event.rs::impl_done_replay_noop`
3. WHEN `verify-done --verdict approve` runs THEN the latest round SHALL get the verdict and the coord SHALL be approved; WHEN `--verdict reject --requests-file <f>` runs and rework count < 2 THEN one rework task SHALL be created (spec R6.3), count +1, task recorded; a reject without a readable requests file SHALL be refused; a repeat on an already judged latest round SHALL change nothing. → `pernix-engine/tests/dag.rs::verify_done_approve_reject_replay`
4. WHEN a task is minted THEN the output SHALL print the Orca dispatch command C runs next, as the old script: verify `worker-start --task <t> --worktree current --agent claude` (agent per Q3), rework with the coord's agent flags and `--worktree current`, or `new-child --name spec-<c>-rework<n>` for `Isolation: worktree`. → `pernix-cli/tests/spec_event.rs::dispatch_command_printed`
5. WHEN a third reject arrives (rework count 2) THEN the verdict SHALL be recorded, the coord marked escalated, no task created, flag `waiting: foreman` raised on the item (reason per Q1), a watch line sent (R10), and the CLI SHALL exit a distinct code (old exit 3). Further events on that coord SHALL be refused until resolved per Q7. → `pernix-engine/tests/dag.rs::third_reject_escalates`
6. WHEN two event calls for the same coord race, or a call is replayed after a lost response THEN at most one Orca task SHALL be created per coord round (check phase lease as R5.2, idempotency key from item, coord, SHA or round). → `pernix-cli/tests/spec_event.rs::one_task_per_round_under_race`
7. WHEN an event names a coord not in the map, a removed coord, or `verify-done` with no round THEN it SHALL be refused with the reason and nothing SHALL change. → `pernix-engine/tests/dag.rs::event_refusals`
8. WHEN an event command runs THEN the caller rules SHALL be R5.1's (AS or FM, Spec, In Progress, materialized) and the Orca create failure paths SHALL be R5.9-R5.10's. → `pernix-engine/tests/dag.rs::event_actor_and_status`

### Requirement 9: DAG status

**User Story:** As C and as the foreman, I want one status read, so that "closeout next" is a fact, not a guess. (`dag-event.sh status`)

#### Acceptance Criteria

1. WHEN `pernix spec status <id>` runs THEN it SHALL print one row per non-removed coord in document order: coord, state (`awaiting-impl`, `verify-round-<n>:pending|approve|reject`, `approved`, `escalated`), `rework:<n>`; then `all coords approved — closeout next.` with exit 0, or `work remains.` with a distinct exit code. → `pernix-cli/tests/spec_status.rs::table_and_exit`
2. WHEN `--json` is given THEN the output SHALL decode to the R4.4 view type. → `pernix-cli/tests/spec_status.rs::json_decodes`
3. WHEN the item was never materialized THEN status SHALL say so and exit the work-remains code. → `pernix-cli/tests/spec_status.rs::not_materialized`
4. WHEN a Spec item moves In Progress → Code Review (T7) THEN, per Q2, the move SHALL be refused unless the item is materialized and every non-removed coord is approved. → `pernix-rules/tests/preconditions.rs::t7_spec_needs_dag_complete` (per Q2)

### Requirement 10: DAG events on the existing event and watch path

**User Story:** As the foreman and the web UI, I want DAG progress and escalations as item events, so that I see them without polling. (K12, K15, RL3)

#### Acceptance Criteria

1. WHEN a DAG change commits (materialize, round, verdict, rework, escalation, override) THEN the engine SHALL publish it through the existing event log and broadcast with `EventKind` `dag` (additive member) and a detail naming coord and change; history replay and cursors SHALL cover it like other history events. → `pernix-engine/tests/watch.rs::dag_events_published_and_replayed`
2. WHEN a watcher of the item, or a board-query watcher, is not the actor THEN it SHALL get one line `<id> dag <coord> <change> by=<actor>`; the escalation line SHALL end `| decide: <command>` per Q7. Self-exclusion and coalescing SHALL apply unchanged. → `pernix-engine/tests/watch.rs::dag_lines_and_self_exclusion`
3. WHEN this spec merges THEN `pernix watch` delivery code (stream, mail lines, `--agy`, wake behaviour) SHALL be unchanged except for the new line format. → no test: review item (RL3), diff of `pernix-cli/src/watch.rs` and `pernix-api/src/watch.rs` limited to the line format

### Requirement 11: Rework cap override

**User Story:** As the foreman, I want to grant one more round after the cap, so that an escalated coord can finish without rewriting the plan. (DV9, PR §1.1 override)

#### Acceptance Criteria

1. WHEN, per Q7, FM or H runs the override on an escalated coord with a reason THEN the coord SHALL leave `escalated`, allow one more rework round, and record history with the reason; AS SHALL be refused. → `pernix-engine/tests/dag.rs::override_grants_one_round` (per Q7)
2. WHEN the override is sent twice with one key THEN the second SHALL replay the first result. → `pernix-engine/tests/dag.rs::override_idempotent` (per Q7)

### Requirement 12: Worker dispose

**User Story:** As C, I want every finished worker's terminal closed and its worktree accounted for, so that nothing leaks and no work is lost. (`dispose-worker.sh`, SKILL "Every `worker_done` is handled by dispose first")

#### Acceptance Criteria

1. WHEN `pernix worker dispose <dispatch> [--wait-settle <s>] [--dry-run]` runs THEN it SHALL: poll `worker-show` until the dispatch settles (default 20 s, 0 disables); run `worker-release` for every dispatch that ran in the terminal (every dispatch amended 2026-12-17, it_d11dd5437d); treat `terminal list` as ground truth; force-close the worker terminal when still live; print the transcript archive receipt and the `worker-read` command. → `pernix-cli/tests/worker_dispose.rs::dispose_one_closes_terminal`
2. WHEN the target terminal is the caller's own, or an unsettled dispatch still holds it THEN dispose SHALL refuse with the old distinct exit codes (3 own terminal, 4 live dispatch), closing nothing. → `pernix-cli/tests/worker_dispose.rs::refuses_own_and_live`
3. WHEN the dispatch created its worktree and another unsettled dispatch lives in it THEN dispose SHALL refuse (old exit 6); when disposed THEN it SHALL print the worktree removal reminder; a reused worktree SHALL get neither. → `pernix-cli/tests/worker_dispose.rs::created_worktree_occupancy`
4. WHEN the terminal is still alive after close THEN dispose SHALL exit 5 with the handle. → `pernix-cli/tests/worker_dispose.rs::still_alive_exit`
5. WHEN `pernix worker sweep [--run <id>] [--dry-run]` runs THEN it SHALL close every live terminal of a settled dispatch in scope (run given, else the caller's bound run, else all), never the caller's own, never one held by an unsettled dispatch, never one Orca marks as kept open, whose line SHALL name the dispose that closes it (kept open amended 2026-12-17, it_d11dd5437d), without waiting. → `pernix-cli/tests/worker_dispose.rs::sweep_scoped`
6. WHEN `pernix worker rm-worktree <dispatch> [--abandoned]` runs THEN it SHALL remove only a worktree the dispatch created, only when its branch is merged into the caller's branch (else old exit 7, kept) unless `--abandoned`; uncommitted edits SHALL be archived as a diff first, unmerged commits under `--abandoned` as a patch; then `orca worktree rm` and the local branch; remote branch handling per Q5. `sweep --worktrees` SHALL do the same for every created worktree of the run, never abandoned. → `pernix-cli/tests/worker_dispose.rs::rm_worktree_archives_first`
7. WHEN dispose commands run THEN they SHALL make no daemon item change (Orca and git only) and SHALL not need the daemon. → `pernix-cli/tests/worker_dispose.rs::no_item_change`
8. WHEN exit codes are printed THEN 0, 2-7 SHALL keep the old meanings, documented in `--help`. → `pernix-cli/tests/worker_dispose.rs::exit_codes_documented`

### Requirement 13: Orca writes stay in the CLI

**User Story:** As the human, I want the daemon still unable to write to Orca, so that no UI click or bug acts as a coordinator. (AS-8, R-W)

#### Acceptance Criteria

1. WHEN the code builds THEN every new Orca write (`task-create`, `task-update`, `worker-release`, `terminal close`, `worktree rm`) and read run by these commands (`task-list`, `worker-show`, `terminal list`) SHALL live in `pernix-cli` beside the `worker-start` writer, run in the caller's process with its environment, stdin null, under hard timeouts. → `pernix-cli/tests/spec_materialize.rs::child_env_inherited_and_timeout`
2. WHEN the tripwire runs THEN `daemon_dependency_graph_excludes_writer` SHALL still pass, and the source scan SHALL also fail if `pernix-engine`, `pernix-api` or `pernix-daemon` sources name `task-create`, `task-update`, `worker-release`, `terminal close` or `worktree rm`. → `pernix-daemon/tests/nospawn.rs::daemon_sources_never_name_orca_writes`
3. WHEN `orca` cannot be resolved THEN each command SHALL exit with the local error naming `orca` and change nothing (AS-4.10). → `pernix-cli/tests/spec_materialize.rs::orca_missing_changes_nothing`
4. WHEN Orca output echoes into CLI output THEN it SHALL pass the existing scrub and clip (AS DV33). → `pernix-cli/tests/spec_materialize.rs::orca_text_scrubbed`

### Requirement 14: Test safety (binding, copied into every task)

**User Story:** As the human, I want tests that can never touch my Orca, so that running them is always safe. (RL4, standards)

#### Acceptance Criteria

1. WHEN any test exercises an Orca call of R13.1 THEN it SHALL use the in-repo `fake-orca` (extended: per-call sequences so repeated `task-create` returns distinct ids, `task-list` / `worker-show` / `terminal list` state fixtures) injected only through `PERNIX_TEST_ORCA` in fake-feature builds (AS D7); a non-fake build SHALL ignore it. → `pernix-cli/tests/orca_tripwire.rs::injection_ignored_without_test_feature` (existing, extended to the new commands)
2. WHEN a test process resolves `orca` without the injection THEN resolution SHALL fail, asserted by the existing tripwire. → `pernix-cli/tests/orca_tripwire.rs::test_env_resolves_no_orca` (existing)
3. WHEN fixtures for these Orca commands exist THEN they SHALL be synthetic and sanitized (no real user name, home path, private repo name or token-shaped literal), checked by the existing fixture scan. → `pernix-orca/tests/fixtures.rs` (existing scan, new fixture dir included)
4. WHEN git is needed (rm-worktree, merged check, archives) THEN tests SHALL use scratch repos and scratch bare remotes under scratch HOME (store `testutil.rs` precedent), env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` by explicit `unset` lines, no `~/.gitconfig`, gh auth or SSH keys. → no single test: harness rule, review of `pernix-cli/tests/common`
5. WHEN real Orca behaviour must be checked (`task-create` receipt id field, `--spec-file` acceptance on `task-create`, `task-update` status names, `worker-release` / `worker-show` fields, `terminal close`) THEN it SHALL be a manual case for the human with the exact command in tasks.md, never run by an agent; if design needs a fact first, C asks the foreman with the exact command. → no test: manual case
6. WHEN gates run THEN each SHALL have a hard timeout; one shared `CARGO_TARGET_DIR` per spec with `cargo clean -p <member>` before each gate; `cargo build -p pernix-orca --features fake --bin fake-orca` after cleaning `pernix-orca`; stop under 8 GiB free disk; delete own temp files. → no test: gate procedure

### Requirement 15: Wire, generated types, compatibility

**User Story:** As the foreman, I want this PR to merge alone beside threads-docs-ui, so that nothing else breaks. (AS-9)

#### Acceptance Criteria

1. WHEN wire types change THEN changes SHALL be additive (new optional fields, new types, `EventKind` member); new members of exhaustively switched unions (`Op`, `Action`, `RuleError`, `Pre`, `FlagReason`) only as ruled in Q1. → CI `gen-ts` diff clean
2. WHEN `cargo xtask gen-ts` runs THEN `web/src/api/*.ts` SHALL equal the committed files; at most 8 new generated files per commit (standards). → CI `gen-ts` job
3. WHEN CI runs THEN web typecheck, lint, unit, build and e2e SHALL pass with no hand-written `web/` change beyond Q1's grant. → CI `web` job
4. IF no type changes incompatibly THEN `PROTOCOL` SHALL stay 2, stated at the design gate; otherwise design SHALL name the type and bump it. → `pernix-api/src/lib.rs::protocol_stays_2` (existing)
5. WHEN new routes exist THEN each SHALL have a CLI command and the route parity test SHALL pass; CLI-only local commands (`spec validate`, `spec render`, `worker *`) SHALL be listed as local in the parity test. → `pernix-cli/tests/parity.rs` (existing, extended)
6. WHEN dependencies are listed THEN `Cargo.toml` SHALL gain no new external crate without a ruled question. → review item
7. WHEN the second of this spec and threads-docs-ui merges THEN it SHALL merge main and rerun `cargo xtask gen-ts`. → no test: merge procedure

### Requirement 16: Closeout

**User Story:** As the foreman, I want a requirement-to-test table and the web seams, so that I can verify each criterion and W4 can build without reading Rust. (RL5, standing ruling 2026-11-23)

#### Acceptance Criteria

1. WHEN the spec closes THEN `closeout.md` SHALL hold: a requirement-to-test table (every criterion, test name confirmed by grep at the closeout head, or the reason for no test); shipped deviations; limits; CI evidence; and "Web seams": DAG view fields, `EventKind` `dag` detail and line format, new history ops and refusal variants with texts, DV1 design-note texts W4 must change. → no test: document check at verdict

## Non-Functional Requirements

### Code Architecture and Modularity
- Parser, validator, render, spec hash, DAG state machine: pure modules in `pernix-rules` (no I/O, matrix and standards text passed in), shared by CLI and engine.
- Engine: DAG commands as `CommandKind` members through the existing check/record path with leases (`pernix-engine/src/lease.rs` pattern).
- CLI: one module per command family (`spec`, `worker`); every Orca child through the existing spawn and `orca_write` rules.

### Performance
- Parse + validate 200 tasks < 5 ms (R2.7); no per-tick cost: DAG state changes only on commands, 0 allocations per unchanged Orca tick stays true.
- Materialize: one `task-list` read plus one Orca call per created, replaced or blocked task; no polling.
- Daemon CPU and RSS targets unchanged (< 0.15 % core, < 40 MB).

### Security
- Spec files owner-only, deleted after each call. Orca text scrubbed before print (R13.4).
- Caller identity from the verified Orca terminal claim, never a flag. Daemon gains no spawn path (R13.2).
- Dispose never closes the caller's terminal; rm-worktree archives before any delete.

### Reliability
- No Orca task without a record attempt; created-not-recorded is a distinct printed outcome (R5.10).
- Replays and races mint at most one task per coord round (R5.2, R8.6).
- Drift never discards completed or dispatched work (R5.5).

### Usability
- Refusals name the rule and the next command. Minting prints the dispatch command (R8.4). Escalation lines carry the decision command (R10.2).

## Risks

- **RK1.** `task-create` receipt id path and `--spec-file` support are unknown on current Orca (old script tried 5 id paths and passed `--spec` text inline). Strict shape check + manual case (R14.5). Inline `--spec` puts item text in argv (process list).
- **RK2.** New `Op` / `Action` / `FlagReason` / `Pre` members break web typecheck (`assertNever`). Q1.
- **RK3.** Daemon restart between check and record drops the lease (L1 analog): a second caller may create duplicate Orca tasks; the later record is refused and its tasks print as created-not-recorded.
- **RK4.** Orca task state names (`completed`, `dispatched`, `blocked`) unconfirmed on 1.4.278; unknown states treated as replaceable would block live work. Design maps unknown states to "warn, keep".
- **RK5.** `worker-release` / `worker-show` / `terminal list` shapes drift across Orca releases; dispose depends on them (old script's ground-truth rules). Fixtures + manual case.
- **RK6.** Standards path `.claude/orca-spec/standards.md` is the old plugin's location; M1 may move it.

## Open questions

1. [ ] **Q1 New union members and web compile.** K12 needs a history op per DAG change; refusals need actions for the new commands; escalation needs a flag reason; R9.4 needs a precondition. Web switches all five unions exhaustively. Options: (O1) add `Op` members (`dag-materialized`, `dag-round`, `dag-verdict`, `dag-rework`, `dag-escalated`, `dag-override`), `Action` members for the new commands, `FlagReason` `dag-cap { coord }`, `Pre` `dag-complete` (if Q2); coordinator grants a compile-only hand-written web change (one arm each in `web/src/text/history.ts`, `rules.ts`, `flags.ts`, `pre.ts`), as assignee-start Q6 O1. (O2) no new members: DAG log in its own stored file outside history (K12 gap), refusals reuse an existing `Action` (wrong text), escalation as watch line only (no flag). (O3) wait for threads-docs-ui to merge, then add the arms in this PR. **Rec: O1.** `PROTOCOL` stays 2.
2. [ ] **Q2 T7 gate on DAG completion.** WM T6 lists "Spec: DAG `status` exit 0"; PR and designs do not. Options: (O1) Spec T7 refused unless materialized and every non-removed coord approved; (O2) refused only when materialized and incomplete (unmaterialized Spec items pass); (O3) no gate, C's discipline. **Rec: O1** (one rule, same as the old closeout trigger).
3. [ ] **Q3 `Agent:` hint syntax and `any`.** Old: `any | claude[:model[:effort]] | codex… | cursor[:model] | opencode`, `any` = `claude:opus:medium`. Options: (O1) `any | <agent>[:<model-id>[:<effort>]]` with matrix ids; `any` = the matrix default agent and its default model, effort omitted; at `unavailable` a task with `any` refuses materialize with the matrix reason. (O2) `any` = the Spec item's own agent, model, effort. (O3) `any` = `claude` with the first `recommended` model. Verifier agent: same rule as `any`. **Rec: O1** (no built-in list, RL2).
4. [ ] **Q4 Tasks live progress source.** DS p4_docs: "Live progress from the item branch. The assignee ticks a box when the task's commit is pushed." Options: (O1) progress = DAG state (approved / total) in the item view; ticks accepted, not counted; (O2) daemon reads ticks from the branch copy of tasks.md (git read of a feature branch, new path); (O3) a tick-only Tasks re-upload keeps the approval (rule change to doc gates). **Rec: O1** (DV6).
5. [ ] **Q5 Remote branch delete in rm-worktree.** Old script deleted the pushed remote branch. Options: (O1) parity: delete it; (O2) delete local branch only, print the `git push <remote> --delete <branch>` command; (O3) port only dispose and sweep, keep `rm-worktree` in shell. **Rec: O2** (outward-facing delete stays a human or C choice; DV10).
6. [ ] **Q6 Validate at Tasks submit and approve.** Options: (O1) `SubmitDoc` and `ApproveDoc` for `tasks` refuse a plan failing R2.1-R2.2 (agent hints not checked there); (O2) only materialize validates. **Rec: O1** (an approved plan that cannot materialize forces a re-gate).
7. [ ] **Q7 Rework cap override.** Options: (O1) FM or H `pernix spec event <id> override --coord <c> --reason <text>` grants one more rework round, history with reason; (O2) no override, a Tasks amendment with a new coord is the only way on. **Rec: O1** (matches the item-level override, PR §1.1).
8. [ ] **Q8 New CLI surface.** Proposed: `pernix spec validate <file> [--json]`; `pernix spec materialize <id> [--dry-run]`; `pernix spec render <id> <coord> [--verify --sha <sha>] [--note <line>]` and `pernix spec render --phase requirements|design|dag|closeout --spec-dir <dir> [--goal <text>]`; `pernix spec event <id> impl-done --coord <c> --sha <sha> [--note <line>]`, `… verify-done --coord <c> --verdict approve|reject [--requests-file <f>]`, `… override` (Q7); `pernix spec status <id> [--json]`; `pernix worker dispose <dispatch> [--wait-settle <s>] [--dry-run]`, `pernix worker sweep [--run <id>] [--worktrees] [--dry-run]`, `pernix worker rm-worktree <dispatch> [--abandoned] [--dry-run]`. Options: (O1) as proposed; (O2) all under `pernix spec` (`spec dispose`). **Rec: O1** (`worker` matches AR §12 `pernix worker dispose`; dispose is not item-scoped).
