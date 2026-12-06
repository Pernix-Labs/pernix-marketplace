---
status: approved
createdAt: 2026-11-26T12:56:36Z
updatedAt: 2026-11-26T19:00:02Z
approvedAt: 2026-11-26T19:00:02Z
---

# Requirements: Assignee start (agent matrix, liveness join, start request, `pernix item start`)

**Spec ID:** 2026-11-26-assignee-start
**Author:** architect worker, task_f1c505ec2f17

## Introduction

Plan P65 = breakdown row P11 (proposal §4): agent matrix, liveness join, start request, `pernix item start` running `orca orchestration worker-start` in the caller. One PR in `crates/pernix-engine`, `crates/pernix-cli`, `crates/pernix-orca` (+ `pernix-rules`, `pernix-model`, `pernix-api` only where a command or wire type needs it, regenerated `web/src/api/*.ts`). Merges and passes tests alone.

Today (main `445f39f`):
- `CommandKind::Start(StartArgs)` (T4/T5, actors H, FM) records a receipt the caller supplies: `AssignmentStart { dispatch, task, worktree, actor }` (`pernix-model/src/command.rs`, `pernix-rules/src/transition.rs` `check_start`). Preconditions `AssigneeResolved`, `AgentSet`, `ModelSet`, `StartEdges`, (`ImplementEdges` T5), `Capacity`.
- `pernix item start <id>` records only: `--human`, or receipt flags `--dispatch --task --worktree --handle --agent --model` (`pernix-cli/src/cli.rs` `Start`; cli spec D4: "P11 adds the `worker-start` run").
- No matrix: `agent` / `model` are free `AgentName` (1-24) / `ModelName` (1-32) strings (model-rules NG5, item-form Q1 O1; web seam `web/src/form/agents.ts`).
- `Observations` filled with `seal` only (`pernix-engine/src/core.rs` `obs`); `liveness`, `dispatch`, `last_heartbeat` empty, so `waiting: human` (agent blocked) and `attention` (dispatch failed/lost, terminal gone, no heartbeat) never fire (engine-api NG6, design line 42).
- `pernix-orca` reads only (orca-reader NG1, D5); `Snapshot` has `terminals`, `agents` (`worktree.ps`), `workers` (`workerList`), `runs`, `worktrees`. `TermIndex` (`pernix-engine/src/verify.rs`) joins terminals, runs, workers for actor verification.
- No start request anywhere (grep: none in crates).
- Daemon spawn tripwire `crates/pernix-daemon/tests/nospawn.rs` scans engine and api sources only; the daemon links `pernix-orca`, which spawns `orca` for CLI-fallback reads.
- `PROTOCOL = 2`. Web switches `Op`, `RuleError`, `FlagKind`, `EndReason` and others exhaustively (`assertNever`, e.g. `web/src/text/history.ts`); api-gaps R12.3 forbids new members in those unions without a web change.

Revision 3 (ruling R-3, foreman msg_83b0d0fcdfd6): agents, models and efforts are read from Orca (R12, replaces the shipped matrix of Q1 O1; NG6 revoked); request actors H and FM, spawn FM only (Q4, Q5); new in-progress item limit with `--force` built on the existing running cap (R13). FD1-FD14 ruled = recommendations (foreman msg_7f291753b955).

Revision 3.1 (ruling R-3b, foreman msg_7f291753b955): NG7 dropped. Effort is an open value validated against the Orca catalog entry of the item's model (R12.10-R12.13); system status shows the matrix mode and why (R12.14); MT-MATRIX-1 has exact commands (R12.9, design D22).

Source keys: **PR** = proposal.md, **AR** = research/architecture.md, **WM** = research/workflow-model.md, **K** = charter (plan.md), **DS0n** = design screen notes (`design/screens/*/build/*.py` notes text, `design/INDEX.md`), merged spec ids by folder name.

## Alignment with Product Vision

- K2: agent + model "decides what agent takes the item when started"; picked from "all Orca agents", read from Orca (R-3, R12); PR §1.3 shipped-matrix deviation withdrawn.
- K4: In Progress requires an assignee; start is how one is set (WM T4/T5).
- K14: every UI action has a CLI command (start request, cancel, matrix read).
- K15: a UI Start reaches the foreman through its watch (PR §1.8, AR §8.4, DS08 "Start").
- K18: liveness join adds zero allocations per unchanged Orca tick (PR §1.8 targets).
- AR D6 / §15: `pernixd` never starts workers; `worker-start` runs in the caller's process with the caller's run, `--from` handle and env.
- WM §1.2, A4, R2: item status never derives from dispatch state; worker trouble is a flag.

## Goals

- **G1.** An item's agent, model and effort are checked against one Pernix agent matrix on create, edit and start; the matrix is readable by CLI and UI.
- **G2.** The foreman (and others per Q4) starts a Planned item with one command, `pernix item start <id>`: the CLI runs `worker-start` itself, then records the receipt; the item moves to Specifying / In Progress with an assignment record.
- **G3.** The human requests a start without a terminal; the request is recorded on the item, cancellable, shown to the foreman's watch with the command to run, and cleared by the start.
- **G4.** Each open agent assignment shows liveness (working, idle, blocked, gone, unknown) from Orca reads, and `attention` / `waiting: human` flags fire from real observations.
- **G5.** The daemon still cannot spawn `worker-start`; tests never run a real `orca` and fail if one is resolved from `PATH`.
- **G7.** The foreman never exceeds the in-progress item limit by accident: the limit is stored, readable and settable by the human and the foreman, enforced by `pernix item start`, and overridable only with `--force` (R13).
- **G6.** Wire changes additive; generated types regenerated; `PROTOCOL` stays 2 unless design names an incompatible change.

## Non-goals

- **NG1.** Hand-written `web/` files (W4 builds Start, liveness, Assignments tab, header More). Exception only if the coordinator rules so under Q6. threads-docs-ui owns `web/` except `web/src/api`.
- **NG2.** Spec engine: tasks parser, materialize, prompt render, DAG events, dispose (P12). P11 sends a fixed minimal prompt (Q9).
- **NG3.** Migrate (P13), release changes (P9 done), service changes.
- **NG4.** Orca writes other than `worker-start` (`terminal switch` "open in Orca", `terminal send`, `orchestration send|reply|check`, `worker_done`, dispose, worker stop). AR §8.5: those stay Orca verbs of the foreman or C.
- **NG5.** Starting reviewer or QA agents through Pernix. No breakdown row assigns it to P11; matrix role data for them is Q2.
- **NG6.** ~~Asking Orca for an agent listing.~~ Revoked by R-3: the matrix is read from Orca (R12). Still out: any Orca write for the matrix, any live Orca call by an agent or test.
- **NG7.** ~~New `Effort` members~~ Dropped by R-3b: efforts are exactly the ones Orca lists for the model (R12.10-R12.13).
- **NG8.** Role changes to existing commands (human ruling: `record-ci` stays System-only; T4/T5 actors stay H, FM).
- **NG9.** Chat workers without a terminal (AR §8.6, R6): liveness shows `unknown`; no probe in this spec.

## Requirements

Each criterion ends with its test as `→ crate/tests/file.rs::name` (design may rename; tasks.md keeps the table). Criteria that depend on an open question say "per Qn".

### Requirement 1: Agent matrix

**User Story:** As the foreman, I want one list of agents, models and efforts that `worker-start` accepts, so that an item never names an agent or model that cannot start. (K2, PR §1.3, AR §7, DS07 Validation, DS08 Start)

#### Acceptance Criteria

1. WHEN the daemon runs THEN one matrix SHALL be available, built from Orca reads (R12, ruling R-3): per agent its id, label and whether it offers a model choice; per model its id (the `worker-start --model` value), label, allowed efforts and the orchestration recommendation marker (R1.8); no stage permissions (Q2, ruling R-2). (Rev 3: content no longer shipped; test renamed.) → `pernix-engine/tests/catalog.rs::matrix_built_from_catalog`
2. WHEN a matrix is built THEN agent names SHALL be unique, each SHALL parse as `AgentName`, each model as `ModelName`, each effort SHALL parse as `Effort` (R12.10; R-3b: the test no longer matches the closed set `low|medium|high`). → `pernix-rules/tests/matrix.rs::matrix_entries_are_valid_names`
3. WHEN `create` (T1/T2) or `EditAgentModel` sets an agent that is not in the matrix, or a model the agent does not list THEN the command SHALL be refused with the refusal of Q6, and nothing SHALL change. → `pernix-rules/tests/matrix.rs::create_and_edit_refuse_pair_outside_matrix`
4. WHEN `EditEffort` or `create` sets an effort not listed for the item's model and `source` is `orca` THEN it SHALL be refused the same way (R-3b, R12.12; other sources: R12.13). → `pernix-rules/tests/matrix.rs::effort_outside_agent_refused`
5. WHEN `Start` (any path) runs on an item whose agent/model/effort is not valid in the matrix THEN it SHALL be refused before any `worker-start` and before any item change. → `pernix-rules/tests/matrix.rs::start_refuses_item_outside_matrix`
6. WHEN an item written before this spec carries an agent/model outside the matrix THEN it SHALL load, read and round-trip unchanged; only create, edit and start check the matrix. → `pernix-store/tests/compat.rs::pre_matrix_items_load_unchanged`
7. WHEN a start or start request runs for an item of either type (start stage Specifying for Spec, In Progress for One-Off) THEN every matrix agent SHALL pass the agent check for that stage; the matrix SHALL carry no stage dimension. (Ruling R-2, Q2) → `pernix-rules/tests/matrix.rs::every_agent_allowed_every_start_stage`
8. WHEN the matrix is read (`GET /api/agents`, `pernix agents` plain and `--json`) THEN each model SHALL carry `recommended`, true exactly for models of agent `claude` whose model family is `opus` or `fable` (family read from the Orca model id, D16; ruling R-3), false for all others; no command SHALL be refused, and no agent, model or effort SHALL be defaulted or preselected, because of it. (Ruling R-2) → `pernix-rules/tests/matrix.rs::recommended_marker_display_only` (+ `matrix_read_returns_all_entries`, `agents_plain_and_json` assert the served field)

### Requirement 2: Matrix read surface

**User Story:** As the web developer (W4) and as an agent, I want to read the matrix, so that pickers and prompts show only valid choices. (K14, DS07 "Agent and model: from the Pernix agent matrix", item-form DS6 seam)

#### Acceptance Criteria

1. WHEN a client reads the matrix through the surface ruled in Q3 THEN the response SHALL carry every R1.1 field, in matrix order. → `pernix-daemon/tests/agents.rs::matrix_read_returns_all_entries`
2. WHEN the CLI reads it THEN plain output SHALL list one agent per line with its models and efforts, and `--json` SHALL decode to the generated wire type. → `pernix-cli/tests/agents.rs::agents_plain_and_json`
3. WHEN the matrix read route exists THEN the route parity test SHALL pass with a CLI command for it. → `pernix-cli/tests/parity.rs` (existing, extended)

### Requirement 3: Start request

**User Story:** As the human, I want to press Start in the UI and have the foreman start the worker, so that I never need a terminal to start work. (PR §1.8, AR §8.4, DS08 "Start", DS01 "Dropping a Planned item … records a start request")

#### Acceptance Criteria

1. WHEN H or FM (ruling R-3) issues a start request on a Planned item that passes every Start precondition except `Capacity` and `AssigneeResolved`, and R1.5/R1.7 THEN the item SHALL record one pending request (requester, time) and a history line (per Q6). → `pernix-rules/tests/start_request.rs::request_recorded_with_history`
2. IF the item is not Planned, already has a pending request, has an open assignment, or fails a precondition other than `Capacity` THEN the request SHALL be refused with the failing preconditions and nothing SHALL change. → `pernix-rules/tests/start_request.rs::request_refusals`
3. WHEN capacity is full at request time THEN the request SHALL be recorded and the item SHALL show `blocked` (capacity) as today. → `pernix-rules/tests/start_request.rs::request_under_full_capacity_recorded`
4. WHEN H or FM (ruling R-3) cancels a pending request THEN the request SHALL clear with a history line; cancelling with none pending SHALL be refused. → `pernix-rules/tests/start_request.rs::cancel_clears_and_refuses_when_none`
5. WHEN a `Start` commits on an item with a pending request THEN the request SHALL clear in the same commit. → `pernix-rules/tests/start_request.rs::start_clears_request`
6. WHEN the item leaves Planned by any other move (Draft, Abandoned) THEN a pending request SHALL clear in the same commit. → `pernix-rules/tests/start_request.rs::leaving_planned_clears_request`
7. WHEN a request is recorded THEN each watcher of the item, including a board-query watcher, SHALL get one watch line naming item id, requester, agent and model, and the exact command `pernix item start <id>`. → `pernix-engine/tests/watch.rs::start_request_line_names_command`
8. WHEN a request is pending THEN the item view SHALL carry it (requester, time) and flag `waiting: foreman` reason `start-requested` (ruling R-3) SHALL show with its age. → `pernix-engine/tests/core.rs::pending_request_in_view_and_flags`
9. WHEN the request or cancel is sent twice with one idempotency key THEN the second SHALL replay the first result. → `pernix-rules/tests/start_request.rs::request_idempotent`
10. WHEN request and cancel exist as commands THEN each SHALL have a CLI command (names per Q12), passing the parity test. → `pernix-cli/tests/parity.rs` (existing, extended)

### Requirement 4: `pernix item start` runs `worker-start` in the caller

**User Story:** As the foreman, I want `pernix item start <id>` to start the worker and record it, so that one command replaces task-create, worker-start and bookkeeping. (PR §1.8, AR D6, §8.1-8.3, cli spec D4 and design line 39)

#### Acceptance Criteria

1. WHEN `pernix item start <id>` runs without receipt flags and without `--human` THEN the CLI SHALL run the start flow R4.2-R4.8; with receipt flags or `--human` it SHALL record only, as today. → `pernix-cli/tests/item_start.rs::receipt_flags_keep_record_only`
2. WHEN the caller is not the foreman (ruling R-3: `may_spawn` = FM only; human from a terminal not added) THEN the CLI SHALL refuse before any Orca call and print the start-request command to use instead. → `pernix-cli/tests/item_start.rs::caller_not_allowed_no_spawn`
3. WHEN the start flow begins THEN the CLI SHALL ask the daemon whether `Start` would pass for this caller and item (status, actor, preconditions, matrix, open assignment) and SHALL NOT run `worker-start` when it would not; the refusal SHALL print as other command refusals and exit with the existing rule exit code (10). → `pernix-cli/tests/item_start.rs::precheck_refusal_spawns_nothing`
4. WHEN the precheck passes THEN the CLI SHALL run exactly one `orca orchestration worker-start` with: the item's agent, and `--model` / `--effort` only as the matrix says the agent takes them; `--from` = caller's Orca terminal handle; placement, repo and base branch per Q8, the base branch fetched first (`git fetch origin <branch>`) and passed as `origin/<branch>`, the local branch only when the fetch fails, with a warning (amended 2026-12-06, v0.0.6 e2e R2-3); the prompt per Q9 passed by file, the file created owner-only and deleted after the call; `--json`. → `pernix-cli/tests/item_start.rs::worker_start_argv_from_matrix`, `pernix-cli/tests/item_start.rs::new_child_base_is_fetched_remote_head`
5. WHEN `worker-start` runs THEN the child SHALL inherit the caller's environment unchanged (Orca run binding, handle), stdin null, stdout/stderr captured, and SHALL be killed after a hard timeout stated in design. → `pernix-cli/tests/item_start.rs::child_env_inherited_and_timeout`
6. WHEN `worker-start` exits 0 with a receipt of the shape ruled in Q8 THEN the CLI SHALL post `Start` with that receipt (dispatch, task, worktree path, worker handle, item agent and model) using an idempotency key derived from the dispatch id. → `pernix-cli/tests/item_start.rs::receipt_posted_as_start`
7. WHEN `Start` commits THEN the item SHALL move to Specifying (Spec) or In Progress (One-Off) with one new assignment record and the assignee auto-watched, as T4/T5 do today. → `pernix-daemon/tests/start_flow.rs::start_moves_item_and_records_assignment`
8. WHEN the start flow succeeds THEN plain output SHALL be one line naming item, agent, model, worker handle and dispatch id; `--json` SHALL print the applied result plus the receipt fields as one typed object. → `pernix-cli/tests/item_start.rs::success_output_plain_and_json`
9. WHEN the receipt post fails on transport THEN the CLI SHALL retry with the same key within the existing CLI retry rules; a replayed result SHALL count as success. → `pernix-cli/tests/item_start.rs::post_retry_same_key_replays`
10. WHEN `orca` cannot be resolved THEN the CLI SHALL exit with a local error naming `orca` and SHALL change nothing. → `pernix-cli/tests/item_start.rs::orca_missing_changes_nothing`

### Requirement 5: Start failures

**User Story:** As the foreman, I want every failed start to leave the board truthful and tell me what Orca left behind, so that I never lose a worker or record a ghost. (PR §1.6 idempotency, WM A4/R2, plan Candidates "dispatch fails at input sends no message")

#### Acceptance Criteria

1. WHEN `worker-start` exits non-zero, returns `ok:false`, or times out THEN the CLI SHALL change no item, keep any pending request, print Orca's error with its `stage`, `effects` and `residualResources` when present, and exit with a distinct code stated in design. → `pernix-cli/tests/item_start.rs::worker_start_failure_records_nothing`
2. WHEN `worker-start` exits 0 but the receipt fails the shape check THEN the CLI SHALL change no item, print the raw receipt (token-scrubbed) and exit with the R5.1 code. → `pernix-cli/tests/item_start.rs::bad_receipt_records_nothing`
3. WHEN the worker started but the record phase fails (daemon unreachable after retries, or a refusal caused by a state change since the check) THEN the CLI SHALL print the receipt and the handling ruled in Q11, and exit with its own distinct code ("worker started, not recorded"); this code SHALL be used for no other outcome. (Ruling R-L, below) → `pernix-cli/tests/item_start.rs::started_not_recorded_exit`
4. WHEN two callers start the same item at once THEN exactly one SHALL pass the check phase and run `worker-start`; the other SHALL be refused before any spawn with the start-in-progress refusal and exit 10, and the fake orca SHALL log exactly one `worker-start` invocation. (Ruling R-L) → `pernix-cli/tests/item_start.rs::concurrent_starts_one_worker_start`
5. WHEN the check phase passes THEN the daemon SHALL hold an in-memory start lease on that item for a duration stated in design (at least the CLI kill bound plus margin); WHILE the lease is held, any other check phase, `Start` or `Restart` on that item not carrying the lease's token SHALL be refused with the start-in-progress refusal and change nothing. (Ruling R-L) → `pernix-engine/tests/core.rs::start_lease_blocks_second_start`
6. WHEN the record phase ends (commit or refusal) THEN the lease SHALL be released, and a new check phase SHALL pass if Start rules allow. (Ruling R-L) → `pernix-daemon/tests/start_flow.rs::record_releases_lease`
7. WHEN the CLI reports a failure after the check phase (orca missing, `worker-start` failed or timed out, bad receipt, prompt file not written) THEN the daemon SHALL release the lease at once. (Ruling R-L) → `pernix-cli/tests/item_start.rs::failure_report_releases_lease`
8. WHEN the lease duration passes without record or failure report THEN the lease SHALL expire and a new check phase SHALL pass. (Ruling R-L) → `pernix-engine/tests/core.rs::start_lease_expires`
9. WHEN the CLI dies between check and record THEN the item SHALL be startable again after the lease expires, with no item change. (Ruling R-L) → `pernix-engine/tests/core.rs::lease_freed_after_holder_crash`
10. WHEN the daemon restarts THEN no lease SHALL survive; a check phase after restart SHALL pass if Start rules allow, and a record from a pre-restart holder SHALL be accepted if Start rules allow. (Ruling R-L) → `pernix-daemon/tests/start_flow.rs::daemon_restart_drops_leases`

### Requirement 6: Liveness join

**User Story:** As the human, I want each running item to show whether its agent is working, idle, blocked or gone, so that I see stuck work without opening Orca. (PR §1.2 `attention`, AR §8.5, DS08 "Liveness", DS12 "Liveness freezes at its last value", WM F2/F4)

#### Acceptance Criteria

1. WHEN the Orca terminals, workers or agents section changes THEN the engine SHALL join each open agent assignment to Orca rows: dispatch id to worker row, worker or record handle to terminal row through the four-identity resolver (pane key, pty id, handle), terminal pane key to `worktree.ps` agent row. → `pernix-engine/tests/liveness.rs::join_by_dispatch_and_resolver`
2. WHEN joined THEN liveness SHALL be: `blocked` when the agent row is blocked; `gone` when a fresh successful terminals read has no row for the assignee and the worker row (if any) has no live terminal (a read that leaves out other hosts only is complete for `local`, orca-reader R4.5 ruling O2; amended 2026-12-05, v0.0.4 e2e E9; a missing worker row is not gone while the worker list is cut by the page cap); `working` when terminal output or worker observation is within 60 s; `idle` otherwise; `unknown` when no read was ever made or the assignee has no terminal (NG9). → `pernix-engine/tests/liveness.rs::states_table`
3. WHEN Orca is unavailable or the needed section is stale THEN liveness SHALL keep its last value and time, SHALL NOT become `gone`, and the view SHALL carry the observation age. → `pernix-engine/tests/liveness.rs::orca_down_freezes_not_gone`
4. WHEN Orca restarts and the assignee's handle changes with the same pane key or pty id THEN liveness SHALL follow the new handle and SHALL NOT become `gone`. → `pernix-engine/tests/liveness.rs::handle_churn_not_gone`
5. WHEN the join yields `blocked`, `gone`, dispatch `failed` / `lost`, or a heartbeat time THEN `Observations` SHALL carry them, so existing flag rules raise `waiting: human` (agent blocked), `attention` (terminal gone, dispatch failed/lost, no heartbeat 5 min after start). Orca dispatch strings SHALL map per a design table; unknown strings SHALL map to no dispatch observation. → `pernix-engine/tests/liveness.rs::observations_raise_flags`
6. WHEN observations change THEN no item file, history line or git commit SHALL be written, and item status SHALL NOT change, except: WHEN an open record's liveness becomes `gone` THEN the engine SHALL end it as `system` (`EndAssignment`, reason `done` when the Orca worker row's outcome is `succeeded`, else `dropped`), status unchanged. Amended 2026-12-05 (v0.0.4 e2e E5/E9, foreman ruling Q3). Amended 2026-12-06 (v0.0.6 e2e R2-7): an outcome `succeeded` seen on any read since the record opened counts after the worker row is gone (disposed); a foreman `EndAssignment` `done` on the last record the system ended `dropped` corrects it to `done` (model-rules R12.5). → `pernix-engine/tests/liveness.rs::observations_write_nothing`, `::dead_worker_keeps_status`, `::disposed_after_success_ends_done_either_order`
7. WHEN an item view or board entry is read THEN the open assignment's liveness (state, since, last heartbeat, observation age) SHALL be served as an optional wire field; time-based states (`working` → `idle`) SHALL be computed at read time. → `pernix-daemon/tests/start_flow.rs::liveness_in_item_view`
8. WHEN an unchanged Orca tick runs THEN the join SHALL allocate nothing; `unchanged_orca_steps_and_healthz_allocate_nothing` SHALL stay green with open assignments present. → `pernix-daemon/tests/alloc.rs` (existing test, fixture with open assignments added)
9. WHEN the join runs THEN it SHALL cost at most one pass over open assignments per changed publish, never a scan of all items per tick. → `pernix-engine/tests/liveness.rs::join_only_open_assignments`

### Requirement 7: Dead worker and restart

**User Story:** As the foreman, I want a dead worker flagged and a clear way to restart or drop it, so that items never sit stuck or move backwards on their own. (WM §1.2 F4, A4, R2; DS08 "Terminal gone": Primary "Request restart", Secondary "Drop assignment"; DS09 "Move back to Planned ends the assignment with reason dropped")

#### Acceptance Criteria

1. WHEN a worker's terminal is gone or its dispatch failed or was lost THEN the item SHALL keep its status and its open assignment; the behaviour beyond the flag (auto-end, watch line) SHALL be as ruled in Q7. → `pernix-engine/tests/liveness.rs::dead_worker_keeps_status`
2. WHEN a restart is requested or run per Q7 THEN the old record SHALL end `failed` with a cause, a new record SHALL start, and the item status SHALL be as ruled in Q7. → `pernix-rules/tests/start_request.rs::restart_per_ruling`
3. WHEN the assignment is dropped THEN the existing T14 path SHALL apply unchanged (Planned, record ends `dropped`, branch kept). → `pernix-rules/tests/transitions.rs` (existing)

### Requirement 8: Daemon cannot spawn `worker-start`

**User Story:** As the human, I want the daemon unable to start workers, so that no UI click or bug acts as a coordinator. (AR D6, §15 "Daemon runs worker-start itself" rejected; engine-api R12.8, P1 D4)

#### Acceptance Criteria

1. WHEN the code is built THEN the `worker-start` writer SHALL live in `pernix-cli` (or a crate only `pernix-cli` depends on), and `pernix-daemon`, `pernix-api` and `pernix-engine` SHALL NOT reach it through normal (non-dev) dependencies, so `pernixd` cannot contain it; the tripwire SHALL walk the workspace manifests and fail if that dependency graph reaches the writer. (Ruling R-W, amends the earlier `pernix-orca` placement) → `pernix-daemon/tests/nospawn.rs::daemon_dependency_graph_excludes_writer`
2. WHEN the tripwire runs THEN it SHALL also fail if `pernix-engine`, `pernix-api` or `pernix-daemon` sources name the writer or the string `worker-start`. (Ruling R-W) → `pernix-daemon/tests/nospawn.rs::daemon_sources_never_name_worker_start`
3. WHEN existing tripwires run THEN `engine_and_api_spawn_nothing` and `crates/pernix-svc/tests/tripwire.rs` SHALL stay green unchanged. → existing tests

### Requirement 9: Wire, generated types, compatibility

**User Story:** As the foreman, I want this PR to merge alone beside threads-docs-ui, so that nothing else breaks. (api-gaps R12, ci-recorder R8, brief "additive wire only")

#### Acceptance Criteria

1. WHEN wire types change THEN changes SHALL be additive (new optional fields `?:`, new types); new members in exhaustively switched unions only as ruled in Q6. → `xtask` gen-ts check in CI (`cargo xtask gen-ts` diff clean)
2. WHEN `cargo xtask gen-ts` runs THEN `web/src/api/*.ts` SHALL equal the committed files; at most 8 new generated files per commit (standards). → CI `gen-ts` job
3. WHEN CI runs THEN web typecheck, lint, unit, build and e2e SHALL pass with no hand-written `web/` change, unless Q6 rules otherwise. → CI `web` job
4. WHEN an item file without the new keys (pending request) loads THEN it SHALL mean "no request"; files are not backfilled; a file written with the new key SHALL round-trip byte-identical; sealed main-era items SHALL check `Match`. → `pernix-store/tests/compat.rs::request_key_absent_and_round_trip`
5. IF no wire type changes incompatibly THEN `PROTOCOL` SHALL stay 2, stated at the design gate; otherwise design SHALL name the type and bump it. → `pernix-cli/tests/version.rs` (existing protocol check)
6. WHEN dependencies are listed THEN `Cargo.toml` SHALL gain no new external crate without a ruled open question. → `cargo deny` / review (no test: dependency list is a review item)
7. WHEN the second of this spec and threads-docs-ui merges THEN it SHALL merge main and rerun `cargo xtask gen-ts`. → no test: merge procedure

### Requirement 10: Test safety (binding, copied into every task)

**User Story:** As the human, I want tests that can never start a real agent or touch my Orca, so that running them is always safe. (brief LIVE ORCA FORBIDDEN, standards)

#### Acceptance Criteria

1. WHEN any test exercises `worker-start` THEN it SHALL use the in-repo fake orca (`fake-orca`, extended for `orchestration worker-start`) injected by a test-only path or flag (design names it); a CLI built without the test feature SHALL ignore the injection. → `pernix-cli/tests/orca_tripwire.rs::injection_ignored_without_test_feature`
2. WHEN a test process resolves `orca` without the injection THEN resolution SHALL fail (scrubbed `PATH` holding no `orca`, no macOS app path under scratch HOME), and a tripwire test SHALL assert it. → `pernix-cli/tests/orca_tripwire.rs::test_env_resolves_no_orca`
3. WHEN fixtures for `worker-start` output exist THEN they SHALL be synthetic and sanitized: synthetic handles, ids, paths; no real user name, home path, private repo name or token-shaped literal. → `pernix-orca/tests/fixtures_clean.rs::worker_start_fixtures_sanitized` (reuses `record-orca-fixtures` `leaks` check)
4. WHEN any test runs THEN it SHALL use scratch HOME and data dirs, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines) then given synthetic `ORCA_TERMINAL_HANDLE` where needed, loopback ephemeral ports, never a real service manager, real repos, `~/.gitconfig`, gh auth, SSH keys or remote push. → no single test: harness rule, checked by review of `crates/pernix-cli/tests/common`
5. WHEN real Orca behaviour must be checked (receipt shape, placement, a real start) THEN it SHALL be a manual case for the human with the exact command, written in tasks.md; never run by an agent. → no test: manual case
6. WHEN gates run THEN each SHALL have a hard timeout; each concurrent cargo worker its own scratch `CARGO_TARGET_DIR`, deleted before done (foreman msg_b566f5655d36); `cargo build -p pernix-orca --features fake --bin fake-orca` after cleaning `pernix-orca`; stop under 8 GiB free disk. → no test: gate procedure

### Requirement 11: Web seams at closeout

**User Story:** As the W4 developer, I want the routes, fields and refusal texts listed, so that W4 builds Start, liveness and the Assignments tab without reading Rust. (brief)

#### Acceptance Criteria

1. WHEN the spec closes THEN `tasks.md` closeout SHALL hold a "Web seams" section listing: matrix read route and type; start request and cancel command bodies; `ItemView` / `BoardEntry` new fields (pending request, liveness); refusal variants and their texts for matrix, request, cancel, restart; the watch line format; rev 3: `AgentMatrixView.source` / read time, model `efforts` and `recommended`, limit route and body, `Board.inProgress?`, `SystemStatus.inProgress?` / `agents?`, exit 22 text; rev 3.1: `Effort` is `string` (values from the model's `efforts`), matrix mode reason texts (D22), and the plain statement that until the human runs MT-MATRIX-1 the model list may be in agent-only fallback on real Orca. → no test: document check at verdict

### Requirement 12: Matrix read from Orca (ruling R-3; FD1-FD6 ruled = rec; R-3b)

**User Story:** As the human, I want agents, models and efforts to come from Orca, so that the pickers always match what my Orca can start, and a broken Orca read never stops work. (K2 "all Orca agents", R-3 Q1 O2, probe report P66)

#### Acceptance Criteria

1. WHEN the reader reads installed agents (socket `preflight.installedAgents`, CLI fallback `orca agent installed --json`, FD2) THEN it SHALL keep rows whose `id` parses as `AgentName`, take `name` and `default`, ignore unknown fields, drop invalid rows (counted, never fatal), and report a section error on an unknown top-level shape. → `pernix-orca/tests/catalog.rs::installed_agents_strict_shape`
2. WHEN the reader reads an agent's model catalog (FD3) THEN it SHALL keep models whose `id` parses as `ModelName`, keep each model's effort `value` strings in Orca order (R-3b: no mapping to a closed set; a non-string or over-16-byte value is dropped and counted), ignore unknown fields, and treat a missing, refused, incomplete or unknown-shape answer as "no catalog for that agent". → `pernix-orca/tests/catalog.rs::model_catalog_strict_shape`
3. WHEN catalog reads run THEN they SHALL be read-only rows of the method table, ride the refresh policy of FD4, and an unchanged answer SHALL publish nothing; `unchanged_orca_steps_and_healthz_allocate_nothing` SHALL stay green with catalog rows present. → `pernix-orca` schedule unit test `catalog_rows_ride_t2b`; `pernix-daemon/tests/alloc.rs` (existing)
4. WHEN the matrix is built THEN its `source` SHALL be `orca` (agents and every agent's catalog fresh), `agents-only` (agents read, at least one agent without catalog: that agent offers no model choice), `stale` (last value kept: Orca down or section stale, or loaded from the last-good file before the first read) or `unavailable` (nothing ever read or persisted). → `pernix-engine/tests/catalog.rs::matrix_source_states`
5. WHEN a matrix with `source: orca` is built THEN it SHALL be saved as last-good in the data dir (FD5), and a daemon start SHALL load it as `stale` until the first read. → `pernix-engine/tests/catalog.rs::last_good_survives_restart`
6. WHEN the matrix is read (`GET /api/agents`, `pernix agents` plain and `--json`, `GET /api/system`) THEN it SHALL carry `source`, read time and reason; in any source other than `orca` the plain output and system status SHALL say "agent only, no model/effort choice" for each agent without a catalog. → `pernix-daemon/tests/agents.rs::matrix_read_reports_source`, `pernix-cli/tests/agents.rs::agents_fallback_line`
7. WHEN an agent offers no model choice (no catalog, or `source: unavailable`) THEN create, edit and start SHALL NOT refuse for model or effort, start SHALL pass `--agent` only, and the record SHALL keep the item's model (or `default`). WHEN `source` is `unavailable` THEN any parseable agent SHALL pass the agent check. No matrix state SHALL block a start. → `pernix-rules/tests/matrix.rs::no_model_choice_passes_start`, `pernix-cli/tests/item_start.rs::fallback_start_agent_only`
8. WHEN `source` is `orca` and the item's stored model (or effort) is no longer listed for its agent THEN start SHALL be handled per FD6 (rec: refused before any spawn, `Preconditions` with `ModelSet` failing, the CLI printing the listed models and the exact `pernix item edit <id> --model <m>` fix, exit 10); WHEN `source` is `stale` or `agents-only` THEN it SHALL start with the stored model passed as-is and no `--effort`. → `pernix-rules/tests/matrix.rs::unlisted_model_per_source`, `pernix-cli/tests/item_start.rs::unlisted_model_prints_fix`
9. WHEN Orca behaviour must be confirmed (RPC reachable with Pernix's token, real catalog shape) THEN it SHALL be manual cases MT-MATRIX-1, MT-MATRIX-2 for the human, with the exact commands and the output that means "RPC reachable" vs "refused" (design D22); agents build the strict-shape readers and fallback against synthetic fixtures only. The closeout SHALL state plainly that until the human runs MT-MATRIX-1 the model list may be in agent-only fallback on real Orca. → no test: manual cases, closeout check
10. WHEN an effort value is read (CLI `--effort`, command body, item file, history line) THEN any value of 1-16 bytes `[a-z0-9-]` SHALL parse as `Effort`; `low`, `medium`, `high` SHALL keep their item-file bytes, history-line bytes, wire strings and idempotency fingerprints, so items and history written before R-3b load and round-trip byte-identical and replay their idempotency keys; any other value SHALL be refused (`BadRequest` on a body, usage exit 2 on the CLI, a store read error as for any malformed value). (Ruling R-3b) → `pernix-model/tests/wire_roundtrip.rs::effort_open_value`, `pernix-rules/tests/idempotency.rs::effort_fingerprint_unchanged_for_old_values`, `pernix-store/tests/compat.rs::old_effort_values_round_trip_byte_identical`
11. WHEN a matrix is built THEN each model SHALL offer exactly the efforts Orca lists for it that parse as `Effort` (incl. `xhigh`, `max`, `ultra` where listed; none where Orca lists none), in Orca order; values that do not parse SHALL be dropped and counted in the daemon log. (Ruling R-3b) → `pernix-engine/tests/catalog.rs::matrix_efforts_exactly_as_listed`
12. WHEN `source` is `orca` and create, `EditEffort` or a start (check phase or record-only form) carries an effort not listed for the item's model (any effort when the model lists none) THEN it SHALL be refused `Preconditions` (`ModelSet` failed, primary `ModelMissing`) before any spawn and nothing SHALL change; the CLI SHALL print the efforts Orca lists for that model (`none` when it lists none) and, for edit and start, the exact fix `pernix item edit <id> --effort <e>` (first listed value) or `pernix item edit <id> --effort none`, exit 10. (Ruling R-3b, like FD6) → `pernix-rules/tests/matrix.rs::unlisted_effort_refused_fresh`, `pernix-cli/tests/item_start.rs::unlisted_effort_prints_fix`
13. WHEN `source` is `stale`, `agents-only` or `unavailable` THEN no command SHALL be refused for its effort; a start SHALL pass `--effort <e>` only when `--model` is passed and the last list names `e` for that model, else it SHALL start without `--effort` and print one line `effort <e> not passed: <reason>` (`not in the last Orca list for <model>` / `<agent> offers no model/effort choice`); the effort SHALL never block a start. (Ruling R-3b, fallback argv rule R12.8) → `pernix-rules/tests/matrix.rs::effort_never_blocks_when_not_fresh`, `pernix-cli/tests/item_start.rs::stale_effort_passed_or_omitted`
14. WHEN `GET /api/system`, `pernix system` (plain and `--json`), `GET /api/agents` or `pernix agents` is read THEN it SHALL show the active matrix mode (`orca`, `agents-only`, `stale`, `unavailable`) and, for every mode other than `orca`, why, in the reason texts of design D22 (e.g. `catalog refused by Orca for claude: <code> <message>`). (Ruling R-3b) → `pernix-daemon/tests/agents.rs::system_status_reports_matrix_mode`, `pernix-cli/tests/system.rs::system_plain_shows_matrix_mode`

### Requirement 13: In-progress item limit and `--force` (ruling R-3; FD7-FD14 ruled = rec)

**User Story:** As the human, I want one stored limit on running items that the foreman respects, so that agents never start more work than I allow without a clear reason. (R-3 Q3 O1 + limit; reuses model-rules R5.8/R5.9 running cap, D3)

#### Acceptance Criteria

1. WHEN the daemon starts THEN the in-progress item limit SHALL be the stored value, else the default (FD8); it SHALL be the running cap of model-rules R5.8 (one concept: `Ctx.cap`, `Pre::Capacity`, `CapacityFull`, `blocked (capacity)`), stored per FD10 and surviving restart. → `pernix-engine/tests/limit.rs::limit_default_set_and_restart`
2. WHEN H (UI route or CLI) or FM (CLI) reads or sets the limit (FD11) THEN the value SHALL be served or stored at once; another actor SHALL be refused `ActorNotAllowed { action: Override }`; a value outside 1..=99 SHALL be refused `BadRequest`; nothing SHALL change on refusal. → `pernix-daemon/tests/limit.rs::limit_route_read_set_actors`, `pernix-cli/tests/limit.rs::limit_read_and_set`
3. WHEN the count is taken THEN it SHALL count per FD7 (rec: items in Specifying or In Progress with an open agent assignment) over the scope of FD9 (rec: the whole daemon), plus live start leases of other items. → `pernix-engine/tests/limit.rs::count_rule`
4. WHEN `pernix item start` runs at or above the limit without `--force` THEN it SHALL NOT start (no spawn, no lease kept, no item change), SHALL print `In-progress item limit reached (<count>/<limit>): <id> not started` plus the `--force` rule, and SHALL exit with its own code 22. → `pernix-cli/tests/item_start.rs::limit_reached_warns_exit_22`
5. WHEN `--force` is given (FD12) THEN the start SHALL proceed above the limit and the item history SHALL record `override` of `capacity` with the caller as event actor and the reason. → `pernix-cli/tests/item_start.rs::force_starts_and_records_override`
6. WHEN `pernix item start --help` is shown THEN `--force` SHALL read: only on clear human instruction, an urgent request or a blocker; recorded in history. → `pernix-cli/tests/item_start.rs::force_help_text`
7. WHEN a start is requested (queued) at or above the limit THEN the request SHALL be recorded (R3.3, unchanged). → `pernix-rules/tests/start_request.rs::request_under_full_capacity_recorded` (existing)
8. WHEN `--restart` runs on an item already counted THEN the limit SHALL NOT block it. → `pernix-rules/tests/start_request.rs::restart_ignores_limit`
9. WHEN two `pernix item start` for different items run at one below the limit THEN exactly one SHALL pass the check phase; the other SHALL exit 22 with no spawn. → `pernix-cli/tests/item_start.rs::concurrent_starts_respect_limit`, `pernix-engine/tests/limit.rs::leases_count_toward_limit`
10. WHEN the board, system status or limit route is read THEN they SHALL carry current count and limit (FD13, additive optional fields). → `pernix-daemon/tests/limit.rs::views_carry_count_and_limit`
11. WHEN the limit route and command exist THEN the route parity test SHALL pass (FD14 names). → `pernix-cli/tests/parity.rs` (existing, extended)

## Non-Functional Requirements

### Code Architecture and Modularity
- Matrix: pure data + check functions in `pernix-rules` (or `pernix-model` if the wire type needs it); no I/O.
- Liveness join: engine module fed by `Published` (reuses `TermIndex`); pure mapping functions unit-tested.
- `worker-start` writer: `pernix-orca` module separate from the read method table; called from `pernix-cli` only (R8).
- CLI start flow: one module; spawn stays in the CLI's existing spawn module rules except env inheritance (R4.5).

### Performance
- Unchanged Orca tick: 0 allocations (R6.8). Join cost O(open assignments) per changed publish (R6.9).
- `pernix item start` adds one `orca` spawn plus existing HTTP calls; no polling.
- Daemon CPU and RSS targets unchanged (< 0.15 % core, < 40 MB).

### Security
- Prompt file owner-only, deleted after the call (R4.4). Receipt printed token-scrubbed (R5.2).
- No new listener. Daemon gains no spawn path (R8).
- Caller identity for the spawn comes from the verified Orca terminal claim, never from a flag.

### Reliability
- No item change unless `worker-start` succeeded and the receipt parsed (R5.1, R5.2). Started-but-unrecorded is a distinct, printed outcome (R5.3).
- Liveness never reports `gone` from stale or missing reads (R6.3, R6.4).

### Usability
- Refusals name the failing rule and the command to use instead (R4.2, R4.3).
- Start-request watch line carries the exact command (R3.7).

## Risks

- **RK1.** `worker-start` receipt shape and flags are not recorded anywhere in this repo or claude-marketplace (no fixture; foreman manual names only `ready`, `stage`, `effects`, `residualResources`). Wrong field names fail at first real use. Q8.
- **RK2.** Adding `Op` / `RuleError` / `FlagReason` members breaks web typecheck (`assertNever`), so R3 cannot merge alone without a ruling. Q6.
- **RK3.** Started-but-unrecorded workers (R5.3) are real Orca workers with no board record. Q11.
- **RK4.** Agents' CLI calls carry agent/model only through `PERNIX_AGENT` / `PERNIX_MODEL` (cli D7); env set in a prompt may not persist between an agent's shell calls. Q10.
- **RK5.** `gone` false positives under Orca restart pane-key placeholders (plan Candidates 2026-11-12). R6.4 + manual case.
- **RK6.** Orca cross-repo lineage: `--worktree new-child` across repos exits 0 but persists nothing (foreman manual, Orca 1.4.190). Q8.

## Rulings

- **R-W (foreman, msg_ca56c6e6427b, 2026-11-26):** "The worker-start writer lives in pernix-cli (or a crate only pernix-cli depends on), so pernixd cannot contain it at all; amend R8.1 text (my ruling, record it) and make the tripwire assert the dependency graph (pernix-daemon/api/engine do not depend on the writer crate/module) in addition to the source scan." Effect: R8.1, R8.2.
- **R-L (foreman, msg_ca56c6e6427b, 2026-11-26):** "two workers for one item is not acceptable as the normal outcome of a race. The check phase must take a short start lease in the daemon (in memory, per item, expires after the 150 s kill bound plus margin, released by the record phase or an explicit failure report from the CLI): a second check while a lease is held is refused with a clear 'start already in progress' refusal (reuse an existing RuleError if one fits, else ask), exit 10, nothing spawned. Exit 21 then remains only for 'spawned but the record failed' (daemon down, refusal after a state change)." Effect: R5.3-R5.10.
- **Design-phase ruling (foreman, 2026-11-26):** Q3, Q6 (O1), Q8, Q9, Q10, Q11 answered; see each question below. Q1, Q2, Q4, Q5, Q7, Q12 are with the human; design marks them PROVISIONAL.
- **R-2 (foreman, msg_9c97b43c985f, 2026-11-26, partial human answers):** human verbatim: "Q2 define "Specifying". Ideally I want no restrictions. Just claude opus or fable being recommended for orchestration roles" / "Q4 O1" (= Q7 a2+b1) / "Q5 O1" (= Q12 as proposed) / "Q1 have an agent investigate if current orca version exposes available agent and model list/options". Foreman: Q2 no stage gate at all; Opus and Fable marker smallest additive shape, nothing refused or defaulted by it; Q7 rec confirmed; Q12 names confirmed; Q1, Q4, Q5 held. Effect: R1.1, R1.7 amended, R1.8 added; Q2, Q7, Q12 answered.

- **R-3 (foreman, msg_83b0d0fcdfd6, 2026-11-26, human final answers, thread closed):** human verbatim: "Q1 O2" / "Q2 You understood correctly. I want to clarify that the "Specifying" agent who is assigned the item isn't the one writing the specs. It coordinates and reviews its architects and workers, like the orca-spec-workflow documents today. Please confirm that this is the plan." / "Q3 O1 but add the limit into the prdocut and make it adjustable from the UI and by the foreman. When the foreman tries to start an item while at the limit, the cli warns that in-progress item limit was reached. This can be overriden by passing a `--force` flag which will get the running items above the limit. It should only be used if there is clear need by human instruction, urgent request or blocker." Foreman mapping: (A) Q1 O2 = agents, models, efforts read from Orca; fallback "agent only, no model/effort choice", shown in system status and the matrix read, never blocks a start; an item whose stored model is no longer listed is startable or refused with the fix. (B) Q2 confirmed (no gate, marker on Claude Opus and Fable) and the marker keys on model families read from Orca; the Spec assignee coordinates and reviews, it does not write specs: nothing to build, the fixed starter prompt (C6) stays neutral. (C) Q4 + Q5 (thread O1): H and FM request, FM runs `pernix item start`, both cancel, `waiting: foreman` while queued; `may_spawn` stays FM (human from a terminal not added); new in-progress item limit: stored, read/set by H (route) and FM (CLI); start at or above it refused with a warning and own exit code unless `--force`, which records the override with the caller in history; queueing never blocked; `--restart` of a counted item not blocked. (D) limit command and `--force` join the CLI surface (Q12 list). Effect: R1.1, R1.8, R3.1, R3.4, R3.8, R4.2 amended; NG6 revoked; R12, R13 added; Q1, Q4, Q5 answered; FD1-FD14 (design) wait on the foreman.

- **R-3b (foreman msg_7f291753b955, 2026-11-26, rev 3 verdict, binding):** "approve rev 3 with FD1-FD14 = your recommendations, and one change. NG7 cannot stay: the human chose 'agents, models and effort levels are read from Orca' (Q1 O2), so the efforts offered and accepted for a model are exactly the ones Orca lists for it (incl. xhigh, max, ultra where listed; none where Orca lists none). Make effort an open value validated against the catalog entry of the item's model (fresh catalog: unlisted effort refused like FD6 with the listed values and the edit command; stale/agents-only: passed through or omitted per your fallback argv rule, never blocking). If that needs an incompatible wire or stored-format change (closed enum today), say exactly what breaks and bring it to me before building; additive widening that old data still loads under is fine without asking. Update the tests that pin the old effort set, never delete them. Also: MT-MATRIX-1 must tell the human exactly what to run and what output means 'RPC reachable' vs 'refused', and closeout must say plainly that until the human runs it the model list may be in agent-only fallback on real Orca. System status shows which mode is active and why. Release 12, 13 and the new tasks." Effect: NG7 dropped; effort = open value (`[a-z0-9-]{1,16}`) validated against the Orca catalog entry of the item's model: `source: orca` -> unlisted effort refused like FD6 with the listed values and the edit command; `stale` / `agents-only` / `unavailable` -> passed through or omitted per the fallback argv rule, never blocking; old effort values load and round-trip unchanged. R1.2, R1.4, R12.2, R12.9, R11.1 amended; R12.10-R12.14 added; FD1-FD14 = recommendations; tests that pin the old effort set updated, never deleted (design "Revision 3.1").
- **R-3c (foreman msg_015930ef7f4a + msg_b96dc66cb4ac, 2026-11-26, rev 3.2, record-only, no gate):** Orca 1.4.278 probe facts F2-F6 and open point d corrected in design ("Revision 3.2"); "no requirement may change". Foreman follow-up verbatim: "ok. Rev 3.2 as a record-only amendment, no gate. One addition to task 21: an 'outcome_unknown' receipt recorded as started must put the attention flag on the item (the worker may not exist), with a test." No requirement text changed.

## Open questions

1. [x] **Q1 Matrix content.** **Ruled (R-3): O2 = read from Orca (R12); the options below are superseded.** Open (R-2): an investigation runs on whether the current Orca version exposes agent and model lists; the matrix may become read-from-Orca or hybrid (would revise NG6). Which agents, models, `--model` values and efforts ship. Sources disagree: Orca `worker-start --help` ids `claude, codex, cursor, antigravity, muse, zcode, opencode, opencode2` (AR §7); designs `claude, opencode, antigravity, codex` (`design/screens/common.py` AGENTS, DS07 picker); old `agent-matrix.json` `claude, codex, cursor, opencode` (OpenCode: no `--model`/`--effort` via worker-start; codex: effort via config). Models: designs show `opus-5.5`; worker-start takes aliases or full ids. Options: (O1) designs' four agents; claude models `opus-5.5`, `sonnet-5.5`, `haiku-5.5`, `fable-5.2` mapped to `--model claude-opus-5-5` etc., efforts low/medium/high passed; codex models from old matrix (`gpt-5.6-sol`, `gpt-5.6-terra`, `gpt-5.6-luna`, `gpt-5.5`), efforts passed; opencode one entry "config default", no `--model`, no effort; antigravity one entry "default", no `--model`, no effort until someone confirms its flags. (O2) every Orca worker-start id. (O3) claude only for v1. **Rec: O1** (matches approved designs; unknown flags never passed).
2. [x] **Q2 Stage and role dimension.** Brief: matrix says "which agent kinds may take which stage or role". Proposal/designs say nothing. Options: (O1) per agent a stage set for start: Specifying only `claude` (spec-workflow skill and approval hooks live in Claude sessions until M1/M2), In Progress all matrix agents; reviewer/QA roles not gated (no Pernix start path for them, NG5). (O2) no stage dimension in v1: any matrix agent for any start. (O3) also gate RV/QA commands by agent (rule change on review/QA commands). **Rec: O1.** **Ruled (R-2): no stage gate at all (O2); every matrix agent may take every stage; Claude Opus and Claude Fable carry a display-only `recommended` marker for orchestration roles (R1.8).**
3. [x] **Q3 Where the matrix lives and how it is read.** (O1) compiled into the binaries (Rust const table in `pernix-rules`), new `GET /api/agents` + new command `pernix agents [--json]`. (O2) compiled in, served as an optional field of `GET /api/system` (`pernix system --json`), no new command. (O3) a data file in the plugin dir read at daemon start (editable without release; needs path discovery and a reload story). **Rec: O1** (one source, versioned with the rules that check it; matrix changes ride a release like any rule). **Ruled: O1 (const in `pernix-rules`, `GET /api/agents` + `pernix agents [--json]`).**
4. [x] **Q4 Who may run the spawn (`pernix item start` start flow).** Rules T4/T5 allow H and FM. A human CLI outside Orca has no `--from` handle and no run; whether Orca accepts `worker-start` without them is unknown. Options: (O1) foreman only (verified Orca terminal claim with foreman bit); human uses start request (UI or CLI). (O2) foreman and human; human must run it inside an Orca terminal. (O3) any verified agent in an Orca terminal (C starting its own helpers). **Rec: O1** (one coordinator path, failures land in the foreman's inbox per AR §15). **Ruled (R-3): O1, foreman only; human from a terminal not added.**
5. [x] **Q5 Start request rules.** DS08: "You and the foreman start"; "You may cancel it until the worker starts"; banner "Start requested", no flag named. Options for (a) who requests: H only / H and FM; (b) who cancels: H only / H and FM (FM declining); (c) flag while pending: none (banner only) / `waiting: foreman` with a new reason (union member, see Q6). **Rec: (a) H only (FM starts directly), (b) H and FM (FM records why in history reason), (c) `waiting: foreman`**, so the foreman's board query and Needs-you logic see it. **Ruled (R-3): (a) H and FM, (b) H and FM, (c) `waiting: foreman`.**
6. [x] **Q6 Compatibility of new union members.** R3 needs history lines (K12: every mutation) and likely new refusal and flag reasons; web switches `Op`, `RuleError`, `FlagKind`/reasons exhaustively, so new members fail web typecheck. Options: (O1) add `Op` members (`start-requested`, `start-request-cancelled`) and the Q5 flag reason; coordinator grants this spec a compile-only hand-written web change (history text and flag label arms) or sequences it after threads-docs-ui and lets it add those arms; matrix and stage refusals reuse `Preconditions` with `AgentSet` / `ModelSet` failing (no new `RuleError`). (O2) no new members: request stored as an item field, history reuses an existing op (none fits; K12 audit text would be wrong). (O3) bump `PROTOCOL` to 3 and add new `RuleError` variants too (bigger web change). **Rec: O1.** `PROTOCOL` stays 2 under O1 (new members are additive for same-version CLI and embedded web; old CLIs are refused by the existing protocol check only if design finds a decode break). **Ruled: O1; compile-only hand-written web change granted (history text + flag label arms only); `PROTOCOL` stays 2.**
7. [x] **Q7 Dead worker and restart.** Proposal: `attention` flag only (PR §1.2); WM A4/R2: never move items from dispatch state. DS08: Primary "Request restart" when terminal gone. `Start` requires Planned, so a restart that keeps In Progress needs a rule change; drop + start sends a Spec item in In Progress back through Specifying (T4), which is wrong. Options: (a) on death: (a1) flag only, (a2) flag + one watch line to the item's watchers per assignment and reason (non-history event); (b) restart: (b1) new restart command: ends the open record `failed` with cause and records a new receipt, status unchanged, allowed in Specifying / In Progress, H and FM; UI "Request restart" = start request with a restart marker; `pernix item start <id>` runs it when the open record's liveness is `gone` or dispatch failed/lost; (b2) no restart in P11 (W4 shows Drop only); (b3) drop to Planned + start. **Rec: a2 + b1** (a2 closes the plan Candidate "failed dispatch sends the coordinator no message"). **Ruled (R-2): a2 + b1.**
8. [x] **Q8 `worker-start` invocation and receipt shape.** Unknown without a live probe: receipt JSON field names (dispatch id, task id, worker terminal handle, worktree id or path); prompt flag (`--spec-file` per AR §8 vs `--spec` / `--task` after `task-create` per the foreman manual); whether `--from` is required; placement (AR §8: `--worktree new-child --base-branch <branch>`; foreman manual: `--repo` always explicit, cross-repo `new-child` silently persists nothing, use `new-top-level`). I may not run `orca`. Options: (O1) human runs, read-only first: `orca orchestration worker-start --help` and `orca orchestration task-create --help`; then one throwaway start in a scratch Orca repo: `orca orchestration worker-start --spec "Reply worker_done now and stop." --agent claude --repo path:<scratch repo> --worktree new-top-level --name pernix-probe --json --full`, pasting output; I sanitize it into a synthetic fixture. (O2) build from recorded `workerList` field names (`dispatchId`, `taskId`, `terminalHandle`, `worktreeId`) and the foreman manual, with a strict shape check and a manual case before W4. **Rec: O1** for `--help` (no worker started), O2 fallback if the human declines the throwaway start. Placement rec: `--repo path:<item repo root>`, `new-child` when the caller's worktree is in the same repo, else `new-top-level`. **Ruled: no throwaway start, no human probe; foreman read the `--help` texts (Orca 1.4.267); receipt fields `ok`, `result.dispatchId`, `result.taskId`, `result.state`, `result.terminal`, `error` on failure; strict shape check, unknown fields tolerated, synthetic fixtures, manual case; placement as recommended plus `--base-branch` with `new-child`.**
9. [x] **Q9 Prompt sent to the worker.** Prompt render is P12. Options: (O1) fixed template: item id and title, "read it with `pernix item show <id>` and follow its description", the identity lines of Q10, "arm `pernix watch`"; (O2) item description verbatim; (O3) caller passes `--prompt-file` (new flag). **Rec: O1**, P12 replaces it. **Ruled: O1.**
10. [x] **Q10 Worker identity (agent and model on its CLI calls).** cli D7: `PERNIX_AGENT` / `PERNIX_MODEL` "set by the launcher (P11 worker-start prompt)". Shell env may not persist across an agent's tool calls. Options: (O1) daemon fills agent/model of a verified handle from its open assignment record when the claim has no `X-Pernix-Agent` (no env needed; record is authoritative); (O2) prompt tells the worker to prefix each `pernix` call with the env; (O3) both. **Rec: O3** (O1 authoritative, O2 kept for calls before the record exists). **Ruled: O3.**
11. [x] **Q11 Started but not recorded (R5.3).** Options: (O1) print receipt plus the exact `pernix item start <id> --dispatch … --task … --worktree … --handle … --agent … --model …` record-only command to retry, leave the worker running, exit distinct code; (O2) also stop the worker through an Orca verb (needs a verb outside NG4, unknown flags). **Rec: O1.** **Ruled: O1.**
12. [x] **Q12 New CLI surface.** Brief requires a question for any command or flag beyond `pernix item start`. Proposed: `pernix item request-start <id>`, `pernix item cancel-start <id> [--reason]`, `pernix agents [--json]` (Q3 O1), `pernix item start <id> --restart --cause <text>` (Q7 b1). No `--agent/--model/--effort` override on the start flow: they come from the item (edit first); AR §8 shows overrides, but they would clash with today's receipt flags `--agent/--model`. Options: (O1) as proposed; (O2) overrides allowed, applied as `EditAgentModel` / `EditEffort` before start (new flags `--set-agent` etc.). **Rec: O1.** **Ruled (R-2): O1, names as proposed.** Actor rules ruled R-3 (H and FM). Rev 3 adds `pernix item start --force [--reason <text>]` and the limit command (names FD14).
13. [x] **FD1-FD14 (rev 3).** Foreman decisions on the Orca read and the limit: design "Foreman decisions". **Ruled (R-3b): all = recommendations.**
