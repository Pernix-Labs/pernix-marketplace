Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-26-assignee-start

Spec branch head at closeout: `5f32b91` (tasks 1-15, 18-21, 10.1-10.3 merged; task 16 folded into 15; D17 record-phase test `21047ee`). Sources: tasks.md "Covers" lines, design requirement-to-test tables (incl. "Rev 3.2 additions"), [journal.md](./journal.md), task commit bodies, the task 10.3 report and the verifier notes recorded in the journal.

Architecture: [docs/architecture/assignee-start.md](../../architecture/assignee-start.md).

## 1. Requirement to test

Every test name confirmed with `grep -E 'fn <test>\b' <file>` at `5f32b91`. A row without a test gives the reason.

| Req | Test | File |
|---|---|---|
| R1.1 | `matrix_built_from_catalog` (renamed, see 3.1 DV1) | `crates/pernix-engine/tests/catalog.rs` |
| R1.2 | `matrix_entries_are_valid_names` (updated for open effort, R-3b) | `crates/pernix-rules/tests/matrix.rs` |
| R1.3 | `create_and_edit_refuse_pair_outside_matrix` | `crates/pernix-rules/tests/matrix.rs` |
| R1.4 | `effort_outside_agent_refused` (updated: per model, `source: orca`) | `crates/pernix-rules/tests/matrix.rs` |
| R1.5 | `start_refuses_item_outside_matrix` | `crates/pernix-rules/tests/matrix.rs` |
| R1.6 | `pre_matrix_items_load_unchanged` | `crates/pernix-store/tests/compat.rs` |
| R1.7 | `every_agent_allowed_every_start_stage` (renamed, DV2) | `crates/pernix-rules/tests/matrix.rs` |
| R1.8 | `recommended_marker_display_only`, `recommended_by_family` | `crates/pernix-rules/tests/matrix.rs` |
| R1.8 | served field: `matrix_read_returns_all_entries` | `crates/pernix-daemon/tests/agents.rs` |
| R1.8 | served field: `agents_plain_and_json` | `crates/pernix-cli/tests/agents.rs` |
| R2.1 | `matrix_read_returns_all_entries` | `crates/pernix-daemon/tests/agents.rs` |
| R2.2 | `agents_plain_and_json` | `crates/pernix-cli/tests/agents.rs` |
| R2.3 | parity table, `agents` row (existing test, extended) | `crates/pernix-cli/tests/parity.rs` |
| R3.1 | `request_recorded_with_history` | `crates/pernix-rules/tests/start_request.rs` |
| R3.2 | `request_refusals` (actor rows H, FM allowed; AS, RV, QA, SYS refused) | `crates/pernix-rules/tests/start_request.rs` |
| R3.3 | `request_under_full_capacity_recorded` (fixture changed by task 18) | `crates/pernix-rules/tests/start_request.rs` |
| R3.4 | `cancel_clears_and_refuses_when_none` | `crates/pernix-rules/tests/start_request.rs` |
| R3.5 | `start_clears_request` | `crates/pernix-rules/tests/start_request.rs` |
| R3.6 | `leaving_planned_clears_request` | `crates/pernix-rules/tests/start_request.rs` |
| R3.7 | `start_request_line_names_command` (+ golden lines in `crates/pernix-cli/src/line.rs` unit tests) | `crates/pernix-engine/tests/watch.rs` |
| R3.8 | `pending_request_in_view_and_flags` | `crates/pernix-engine/tests/core.rs` |
| R3.9 | `request_idempotent` | `crates/pernix-rules/tests/start_request.rs` |
| R3.10 | parity table, `item request-start`, `item cancel-start` rows | `crates/pernix-cli/tests/parity.rs` |
| R4.1 | `receipt_flags_keep_record_only` | `crates/pernix-cli/tests/item_start.rs` |
| R4.2 | `caller_not_allowed_no_spawn` | `crates/pernix-cli/tests/item_start.rs` |
| R4.3 | `precheck_refusal_spawns_nothing` | `crates/pernix-cli/tests/item_start.rs` |
| R4.4 | `worker_start_argv_from_matrix`, `repo_is_registered_root_from_worktree` | `crates/pernix-cli/tests/item_start.rs` |
| R4.4 | unit `argv_json_without_full` | `crates/pernix-cli/src/orca_write.rs` |
| R4.5 | `child_env_inherited_and_timeout` (restructured by task 12, DV12) | `crates/pernix-cli/tests/item_start.rs` |
| R4.6 | `receipt_posted_as_start`, `unconfirmed_states_recorded_with_warning` | `crates/pernix-cli/tests/item_start.rs` |
| R4.7 | `start_moves_item_and_records_assignment` | `crates/pernix-daemon/tests/start_flow.rs` |
| R4.8 | `success_output_plain_and_json` | `crates/pernix-cli/tests/item_start.rs` |
| R4.9 | `post_retry_same_key_replays` | `crates/pernix-cli/tests/item_start.rs` |
| R4.10 | `orca_missing_changes_nothing` | `crates/pernix-cli/tests/item_start.rs` |
| R5.1 | `worker_start_failure_records_nothing` (updated for the Orca 1.4.278 failure shape) | `crates/pernix-cli/tests/item_start.rs` |
| R5.1 | unit `failure_fields_reported` (updated, task 21) | `crates/pernix-cli/src/orca_write.rs` |
| R5.2 | `bad_receipt_records_nothing` | `crates/pernix-cli/tests/item_start.rs` |
| R5.3 | `started_not_recorded_exit`, `record_phase_capacity_full_exits_21_with_force_hint` (D17) | `crates/pernix-cli/tests/item_start.rs` |
| R5.4 | `concurrent_starts_one_worker_start` | `crates/pernix-cli/tests/item_start.rs` |
| R5.5 | `start_lease_blocks_second_start` | `crates/pernix-engine/tests/core.rs` |
| R5.6 | `record_releases_lease` | `crates/pernix-daemon/tests/start_flow.rs` |
| R5.7 | `failure_report_releases_lease` | `crates/pernix-cli/tests/item_start.rs` |
| R5.8 | `start_lease_expires` | `crates/pernix-engine/tests/core.rs` |
| R5.9 | `lease_freed_after_holder_crash` | `crates/pernix-engine/tests/core.rs` |
| R5.10 | `daemon_restart_drops_leases` | `crates/pernix-daemon/tests/start_flow.rs` |
| R6.1 | `join_by_dispatch_and_resolver` | `crates/pernix-engine/tests/liveness.rs` |
| R6.2 | `states_table` | `crates/pernix-engine/tests/liveness.rs` |
| R6.3 | `orca_down_freezes_not_gone` | `crates/pernix-engine/tests/liveness.rs` |
| R6.4 | `handle_churn_not_gone` | `crates/pernix-engine/tests/liveness.rs` |
| R6.5 | `observations_raise_flags`, `outcome_unknown_start_flags_attention` (R-3c, D3a) | `crates/pernix-engine/tests/liveness.rs` |
| R6.6 | `observations_write_nothing` | `crates/pernix-engine/tests/liveness.rs` |
| R6.7 | `liveness_in_item_view` | `crates/pernix-daemon/tests/start_flow.rs` |
| R6.8 | `unchanged_orca_steps_and_healthz_allocate_nothing` (existing, open-assignment and catalog fixtures) | `crates/pernix-daemon/tests/alloc.rs` |
| R6.9 | `join_only_open_assignments` | `crates/pernix-engine/tests/liveness.rs` |
| R7.1 | `dead_worker_keeps_status`, `attention_line_once_per_reason` (watch-line part, DV4) | `crates/pernix-engine/tests/liveness.rs` |
| R7.2 | `restart_per_ruling` | `crates/pernix-rules/tests/start_request.rs` |
| R7.3 | existing T14 rows, unchanged | `crates/pernix-rules/tests/transitions.rs` |
| R8.1 | `daemon_dependency_graph_excludes_writer` | `crates/pernix-daemon/tests/nospawn.rs` |
| R8.2 | `daemon_sources_never_name_worker_start` | `crates/pernix-daemon/tests/nospawn.rs` |
| R8.3 | `engine_and_api_spawn_nothing` (unchanged) | `crates/pernix-daemon/tests/nospawn.rs` |
| R8.3 | `executor_is_only_spawner` (unchanged) | `crates/pernix-svc/tests/tripwire.rs` |
| R9.1 | `generated_types_additive` (updated: a string-literal union may widen to `string`, R-3b) | `crates/pernix-model/tests/ts.rs` |
| R9.2 | No test (CI). `cargo xtask gen-ts` diff clean, section 5. 11 new generated files over 5 commits, each <= 8. | - |
| R9.3 | No test (CI). Web job, section 5. Hand-written web changes: only the Q6 grant arms and W1/W2 (DV17). | - |
| R9.4 | `request_key_absent_and_round_trip` | `crates/pernix-store/tests/compat.rs` |
| R9.5 | `protocol_stays_2` | `crates/pernix-api/src/lib.rs` |
| R9.6 | No test (diff). `git diff main..5f32b91 -- Cargo.toml Cargo.lock 'crates/*/Cargo.toml'` is empty. `cargo deny` green, section 5. | - |
| R9.7 | No test (merge procedure). | - |
| R10.1 | `orca_source_needs_fake_feature` (renamed, DV3) | `crates/pernix-cli/tests/orca_tripwire.rs` |
| R10.2 | `test_env_resolves_no_orca` | `crates/pernix-cli/tests/orca_tripwire.rs` |
| R10.3 | existing fixture scan over `tests/fixtures/orca/worker-start/` and `catalog/` (DV5) | `crates/pernix-orca/tests/fixtures.rs` |
| R10.4 | No test (harness rule, `crates/pernix-cli/tests/common`). | - |
| R10.5 | No test (manual). MT-START-1, MT-START-2, section 4. | - |
| R10.6 | No test (gate procedure). Section 5. | - |
| R11.1 | No test (document). Section 2. | - |
| R12.1 | `installed_agents_strict_shape` | `crates/pernix-orca/tests/catalog.rs` |
| R12.2 | `model_catalog_strict_shape` | `crates/pernix-orca/tests/catalog.rs` |
| R12.3 | unit `catalog_rows_ride_t2b` | `crates/pernix-orca/src/schedule.rs` |
| R12.3 | `unchanged_catalog_publishes_nothing` | `crates/pernix-orca/tests/catalog.rs` |
| R12.4 | `matrix_source_states` | `crates/pernix-engine/tests/catalog.rs` |
| R12.5 | `last_good_survives_restart` | `crates/pernix-engine/tests/catalog.rs` |
| R12.6 | `matrix_read_reports_source` | `crates/pernix-daemon/tests/agents.rs` |
| R12.6 | `agents_fallback_line` | `crates/pernix-cli/tests/agents.rs` |
| R12.7 | `no_model_choice_passes_start` | `crates/pernix-rules/tests/matrix.rs` |
| R12.7 | `fallback_start_agent_only` | `crates/pernix-cli/tests/item_start.rs` |
| R12.8 | `unlisted_model_per_source` | `crates/pernix-rules/tests/matrix.rs` |
| R12.8 | `unlisted_model_prints_fix` | `crates/pernix-cli/tests/item_start.rs` |
| R12.9 | No test (manual). MT-MATRIX-1, MT-MATRIX-2, section 4. | - |
| R12.10 | `effort_open_value` | `crates/pernix-model/tests/wire_roundtrip.rs` |
| R12.10 | `effort_fingerprint_unchanged_for_old_values` | `crates/pernix-rules/tests/idempotency.rs` |
| R12.10 | `old_effort_values_round_trip_byte_identical` | `crates/pernix-store/tests/compat.rs` |
| R12.11 | `matrix_efforts_exactly_as_listed` (reader part in `model_catalog_strict_shape`) | `crates/pernix-engine/tests/catalog.rs` |
| R12.12 | `unlisted_effort_refused_fresh` | `crates/pernix-rules/tests/matrix.rs` |
| R12.12 | `unlisted_effort_prints_fix` | `crates/pernix-cli/tests/item_start.rs` |
| R12.13 | `effort_never_blocks_when_not_fresh` | `crates/pernix-rules/tests/matrix.rs` |
| R12.13 | `stale_effort_passed_or_omitted` (runs under `agents-only`, DV20) | `crates/pernix-cli/tests/item_start.rs` |
| R12.14 | `system_status_reports_matrix_mode` | `crates/pernix-daemon/tests/agents.rs` |
| R12.14 | `system_plain_shows_matrix_mode` | `crates/pernix-cli/tests/system.rs` |
| R13.1 | `limit_default_set_and_restart` | `crates/pernix-engine/tests/limit.rs` |
| R13.2 | `limit_route_read_set_actors` | `crates/pernix-daemon/tests/limit.rs` |
| R13.2 | `limit_read_and_set` | `crates/pernix-cli/tests/limit.rs` |
| R13.3 | `count_rule` | `crates/pernix-engine/tests/limit.rs` |
| R13.4 | `limit_reached_warns_exit_22` | `crates/pernix-cli/tests/item_start.rs` |
| R13.5 | `force_starts_and_records_override` | `crates/pernix-cli/tests/item_start.rs` |
| R13.6 | `force_help_text` | `crates/pernix-cli/tests/item_start.rs` |
| R13.7 | `request_under_full_capacity_recorded` (existing) | `crates/pernix-rules/tests/start_request.rs` |
| R13.8 | `restart_ignores_limit` | `crates/pernix-rules/tests/start_request.rs` |
| R13.9 | `concurrent_starts_respect_limit` | `crates/pernix-cli/tests/item_start.rs` |
| R13.9 | `leases_count_toward_limit` (+ board-read moves equal item-read moves, task 18 rework) | `crates/pernix-engine/tests/limit.rs` |
| R13.10 | `views_carry_count_and_limit` | `crates/pernix-daemon/tests/limit.rs` |
| R13.11 | parity, `limit_forms` (`limit`, `limit set` rows) | `crates/pernix-cli/tests/parity.rs` |

Extra tests not in the design table: `identity_from_open_record`, `start_commit_releases_lease_on_any_path` (`crates/pernix-engine/tests/core.rs`), `start_check_refuses_non_spawner_first` (`crates/pernix-daemon/tests/agents.rs`), `agents_only_change_runs_the_join` (task 4), unit `extra_fields_tolerated_and_other_state_kept` (`crates/pernix-cli/src/orca_write.rs`).

## 2. Web seams (for W4)

### Routes and bodies
- `GET /api/agents` -> `AgentMatrixView { source: MatrixSource, readAt: Millis | null, reason: string | null, agents: AgentEntryView[] }`. `MatrixSource` = `"orca" | "agents-only" | "stale" | "unavailable"`. `reason` is always present, `null` for `orca` (DV19).
- `AgentEntryView { name, label, isDefault, models: ModelEntryView[] }`. `models: []` means the agent offers no model or effort choice: show "agent only, no model/effort choice". No `stages` field (R-2).
- `ModelEntryView { id, label, isDefault, efforts: Effort[], recommended: boolean }`. The model picker uses `id` / `label`. `recommended` marks "recommended for orchestration" (true for claude models whose id has a family token `opus` or `fable`). Never preselect, default or filter by it (D13, D16).
- `Effort` = `string` (1-16 bytes `[a-z0-9-]`, R-3b). The effort picker must offer exactly the efforts Orca lists for the chosen model (`ModelEntryView.efforts`, Orca order, empty = none). Effort values display raw (`effortLabel` returns the value). Until W4, `web/src/form/SidePanels.tsx` still offers `low`, `medium`, `high` (D20 "Not built").
- `GET /api/system` -> `SystemStatus.agents?: MatrixStatusView { source, readAt, reason }` and `SystemStatus.inProgress?: InProgressView`.
- Start button = `POST /api/items/{id}/commands` `{ "kind": "request-start" }`. Cancel = `{ "kind": "cancel-start-request", "reason": string | null }`. Request restart = `request-start` on an item with an open assignment (Q7 b1). `restart` is CLI only. The start route `POST /api/items/{id}/start` is CLI listener only; its types are not exported.
- `GET /api/limit` -> `InProgressView { count, limit }`. `PUT /api/limit` body `SetLimit { inProgressLimit }` (1..=99) -> `InProgressView`. `Board.inProgress?: InProgressView`. The Start button stays a request and is never blocked by the limit (R13.7).

### View fields
- `ItemView.startRequest?: StartRequestView { by: ActorView, at: Millis, restart: boolean }` -> "Start requested" / "Restart requested" banner.
- `AssignmentView.liveness?: LivenessView { state: LivenessState, since, heartbeat: Millis | null, observedAgeMs: number | null }` on the open record. `BoardEntry.liveness?: LivenessState` for the card dot. `LivenessState` = `"working" | "idle" | "blocked" | "gone" | "unknown"`. The Rust enum is `LivenessState`, not `LiveState` (DV6).
- Flag `waiting-foreman` with reason `start-requested`, age from `startRequest.at`. Web label "Start requested" (granted arms in `web/src/text/flags.ts`, `web/src/item/Header.tsx`).
- History ops `start-requested { agent, model, restart }` -> "Start requested for {agent} · {model}" (restart: "Restart requested …"). `start-request-cancelled { reason }` -> "Start request cancelled" (+ ": {reason}"). The arm omits "by {who}": the history row already shows the actor (DV7).
- Watch events: `EventKind` `attention`, `EventDetail.attention { reason: FlagReason, dispatch }` (task 14, additive).

### Refusal texts (design "Web seams")
| Refusal | UI text |
|---|---|
| `preconditions` with `agent-set` / `model-set` failing | "Agent and model must come from the Pernix agent matrix" (web `pre.ts` still says "An agent" / "A model" until W4) |
| `actor-not-allowed` action `start` | "Only you can request a start" / "Only the foreman starts workers" |
| `actor-not-allowed` action `override` on `PUT /api/limit` | "Only you or the foreman can change the limit" |
| `nothing-held` on cancel | "No start request to cancel" |
| `assignment-open` | "Already assigned" (also the start-lease refusal, D11b) |
| `bad-request` on `PUT /api/limit` | value outside 1..=99 |

Web today renders these through the generic arms in `web/src/text/rules.ts` (e.g. "An assignment is still open.", "Nothing is held."). W4 replaces them.

### CLI texts the UI may mirror
- Start lease held: `rule: Start already in progress for <id> (another `pernix item start` holds it; retry after it finishes or in 3 min)`. Open assignment: `rule: <id> is already assigned`. Both exit 10.
- Caller may not spawn: the refusal plus `ask for a start instead: pernix item request-start <id>`.
- Exit 22: `In-progress item limit reached (<count>/<limit>): <id> not started. Use --force only on clear human instruction, an urgent request or a blocker.`
- Exit 21: `worker started, not recorded: dispatch <ctx> task <task> terminal <term>` and `record it with: pernix item start <id> --dispatch … --task … --handle …` (record refused at the limit: plus `--force`).
- Exit 20: `worker-start failed at <failedStage>: <lastError>` plus `residual: <entry>` lines; timeout: `worker-start timed out; it may have started: check `orca orchestration worker-list``.
- Non-ready receipt: `worker started, first turn not seen yet (state <state>)`; `outcome_unknown` adds `worker start outcome unknown: the worker may not exist; check orca orchestration worker-list before starting again`.
- Unlisted model / effort (exit 10): `models Orca lists for <agent>: …` or `efforts Orca lists for <model>: …` (or `none`) and `fix: pernix item edit <id> --model <m>` / `--effort <e>` / `--effort none`.
- Effort not passed: `effort <e> not passed: not in the last Orca list for <model>` or `… <agent> offers no model/effort choice`.
- Watch line: `<id> assign <key>/<n> by=<actor> start requested for <agent> · <model> | run: pernix item start <id>` (restart: `restart requested … | run: pernix item start <id> --restart --cause "<text>"`). Attention: `<id> attention <key>/<n> by=system worker terminal gone`.
- `pernix limit`: `in-progress: <count>/<limit>`.

### Matrix mode reason texts (design D22)
| Mode | `reason` |
|---|---|
| `orca` | `null` |
| `agents-only` | per agent, joined with `; `: `catalog refused by Orca for <agent>: <code> <message>`, `catalog shape unknown for <agent>`, `catalog incomplete for <agent>`, `catalog unreachable for <agent>` |
| `stale` | `orca unreachable since <UTC time>; last list read <UTC time>`, or `last-good list from <UTC time>, no Orca read yet` |
| `unavailable` | `nothing read from Orca and no last-good list`, or `last-good list malformed, renamed <file name>` |

`pernix system` plain line: `agents  <mode>  read <age> ago[  <reason>]`. `pernix agents` plain header when not `orca`: `source: <mode> (read <age> ago): <reason>`.

**Until the human runs MT-MATRIX-1, the model list may be in agent-only fallback on real Orca (`pernix system` line `agents  agents-only …`): items then start with `--agent` only, with no model or effort choice.**

## 3. Shipped differently from design

### 3.1 Deviations
- **DV1.** R1.1 test is `crates/pernix-engine/tests/catalog.rs::matrix_built_from_catalog` (replaces `matrix_content_matches_ruling`, rev 3). D1 (shipped const matrix) is superseded by R-3. `Matrix::placeholder()` stays in `pernix-rules` as a test-only fixture with no daemon caller (C ruling, 10.3 Q2).
- **DV2.** R1.7 test renamed `every_agent_allowed_every_start_stage` (from `stage_not_allowed_for_agent_refused`, R-2). R1.8 added (R-2). `AgentEntryView.stages` dropped (R-2).
- **DV3.** R10.1 test renamed `orca_source_needs_fake_feature` (from `injection_ignored_without_test_feature`).
- **DV4.** R7.1 watch-line test is `attention_line_once_per_reason` (task 14 new name). Delivered by `Watch::notice` to streaming watchers only, no replay.
- **DV5.** R10.3 is covered by the existing `crates/pernix-orca/tests/fixtures.rs` scan, not a new `fixtures_clean.rs::worker_start_fixtures_sanitized`.
- **DV6.** Rust `LiveState` renamed `LivenessState` (clash with `web/src/live.ts`).
- **DV7.** Web history arm omits "by {who}". `ItemView.startRequest` is filled by task 13, not task 1.
- **DV8.** Start lease duration is a `START_LEASE` const (180 s), not a `Config.start_lease` field (C ruling msg_d67343c4eff3).
- **DV9.** `may_spawn` = `FM && !H` (H also holds FM in `roles.rs`; design shows `roles.contains(Role::FM)`). Human caller is refused before `NotVerified` on the start route.
- **DV10.** `StartPlan` has no `restart` flag (design Data Models lists it, no criterion needs it).
- **DV11.** C12 source-scan wording: closure-wide scan for `orca_write` and the `worker_start(` call form; the `worker-start` string only in engine, api and daemon sources (matrix field `worker_start` allowed).
- **DV12.** `crates/pernix-cli/tests/item_start.rs::child_env_inherited_and_timeout` restructured (task 12): checks inherited env on the completed second start, so the 300 ms kill no longer races the fake orca log line.
- **DV13.** Task 16 folded into task 15 (Q12 marker removal).
- **DV14.** Q1, Q4, Q5 ruled by R-3 (Orca-read matrix, foreman spawns, H and FM request and cancel). FD1-FD14 applied as recommended (R-3b): daemon reads Orca (FD1), socket with CLI fallback for agents (FD2), `agentSession.modelCatalog` with `savedOnly` (FD3 as built, R-3c), T2b refresh (FD4), last-good `<data>/agents.json` (FD5), unlisted model refused with the fix at `source: orca` (FD6), count = open agent assignments in Specifying / In Progress plus other items' live leases (FD7 O2), default 3 (FD8), global (FD9), `<data>/settings.json` (FD10), H and FM set (FD11), `--force [--reason]` beside `--capacity-override` (FD12 O3), `GET`/`PUT /api/limit` + `inProgress?` fields (FD13), `pernix limit [set <n>]` (FD14).
- **DV15.** `AgentEntryView` / `ModelEntryView` reshaped in rev 3 (`ModelEntryView.id` replaces `name` + `workerStart`, `efforts` moved from agent to model, `passEffort` dropped). Both types are new vs main, so additive.
- **DV16.** NG7 dropped (R-3b): `Effort` is an open value (`Low | Medium | High | Other`). Model-rules T4/T5 "agent and model set" now passes without a model for an agent without model choice (replaces the D1 `default` pseudo-model).
- **DV17.** Web W1 (`effortLabel` returns the raw value) and W2 (labels test pins the open set) approved by the foreman (msg_124aee2f2721). Q6 arms in `web/src/text/history.ts`, `web/src/text/flags.ts`, `web/src/item/Header.tsx`. Five lazy size caps raised to measured + 128 (task 1): `/items/:id/threads` 64089 -> 64274, `+compose` 68891 -> 69074, `/items/:id/attachments/:at` 67519 -> 67652, `+note` 72523 -> 72654, `src/threads/ThreadsTab.tsx` 11719 -> 11853. Entry cap 40 960 unchanged (entry 39 987 B at task 13).
- **DV18.** Model-rules R5.8 running cap: count and scope changed (FD7 O2, FD9 O1). Existing tests changed by task 18 (meaning kept: refusal at the limit, override passes, human never counted, `blocked (capacity)` at Planned): `crates/pernix-rules/tests/support/mod.rs` (`running` -> `in_progress`), `crates/pernix-rules/tests/preconditions.rs::t4_t5_start`, `crates/pernix-rules/tests/flags.rs::blocked_capacity_at_planned`, `crates/pernix-rules/tests/props.rs` generators, `crates/pernix-rules/tests/start_request.rs::request_under_full_capacity_recorded`, `crates/pernix-engine/tests/board.rs::snap_board_answers_as_index_board`, `crates/pernix-engine/tests/ci.rs` and `crates/pernix-engine/tests/watch.rs` fixtures, `crates/pernix-store/tests/index.rs::board_adapter_matches_rules` (`counts_toward_cap`).
- **DV19.** `AgentMatrixView.reason` and `MatrixStatusView.reason` are always serialized (`null` for `orca`), design says `reason?` (MT-MATRIX-1 expects `"reason": null`).
- **DV20.** Task 10.3: harness default source is `orca` (seeded `agents.json` and fake catalog with claude `opus-5.5`, `sonnet-5.5`, `low medium high`). `stale_effort_passed_or_omitted` runs under `agents-only` (a start needs Orca up). `CatalogMiss::Unreachable` text tested in the engine only. An agent with a miss offers no models even if last round's models are kept. Section-stale is not detected, only Orca up/down. Record model fallback is `default`, not `unknown`. `crates/pernix-api/src/watch.rs` gained one `c.sync_matrix(&p)` line (C approved).
- **DV21.** Task 10.1 (R-3c, as built): socket agent rows are bare id strings + `settings` (disabled dropped, default applied, no `name`), socket object rows are a shape error routed to the CLI, zero agents = empty list with `read_at`. Catalog params `{"savedOnly":true,"agent"}`; refusal, `origin: "unknown"`, `listingInProgress: true`, `complete: false` = no catalog. Model route off -> `CatalogMiss::Unreachable` per agent; Orca model order kept.
- **DV22.** Task 21 (R-3c): fixtures `starting.json` added, `turn-unobserved.json` = `outcome_unknown`, `failed.json` = concise result shape. Changed tests: unit `extra_fields_tolerated_and_other_state_kept` (`dispatched` -> `outcome_unknown`), unit `failure_fields_reported` and `worker_start_failure_records_nothing` (the `failedStage` / `lastError` line and residual terminal, not the top-level `error`). New: `argv_json_without_full`, `repo_is_registered_root_from_worktree`, `unconfirmed_states_recorded_with_warning`, `outcome_unknown_start_flags_attention`.
- **DV23.** R-3b tests updated, never deleted: `crates/pernix-model/tests/ts.rs::generated_types_additive`, `web/src/text/labels.test.ts`, `crates/pernix-store/src/text.rs` unit round trip, `crates/pernix-cli/src/cli.rs` unit `or_none::<Effort>`, `crates/pernix-store/tests/roundtrip.rs` `effort()` generator, `crates/pernix-rules/tests/props.rs` effort column, `crates/pernix-rules/tests/matrix.rs::matrix_entries_are_valid_names`, `::effort_outside_agent_refused`, catalog fixtures (`xhigh`, `max`, `ultra` kept). `crates/pernix-cli/src/build.rs` usage case `huge` -> `X-High`.
- **DV24.** Edits outside a task's Files, granted by C: compile-forced edits (tasks 1, 15), fixture literal swaps in about 28 test files (task 2), `props.rs` (task 3), `liveness.rs` `Open` agent/model and `tests/liveness.rs` fixture (task 5), `forms.rs` and `tests/commands.rs` (task 9), `crates/pernix-engine/src/core.rs` refused-human role (task 12), `crates/pernix-engine/src/status.rs` arms (10.1), `forms.rs` and `ts.rs` (task 19), one-line AGENTS notify in `orca.rs` (task 4).
- **DV25.** Not run red first: task 5, task 10.2, task 10.3 (tests written first, first run after the API compiled). Task 10.3 removed per-test requirement doc lines to stay within the comment hook budget.
- **DV26.** Until 10.3 the worker-start argv carried the placeholder model id (10.2). Since 10.3 it carries the Orca catalog id.
- **DV27.** CI fix after task 17 (E1): test helpers hard-link the built fake binary instead of copying it, and copy only if linking fails, so no write fd exists at exec (ETXTBSY). The stale destination is removed first (E3). Sites: `crates/pernix-cli/src/orca_write.rs` `fake()`, `crates/pernix-cli/tests/common/mod.rs::fakes`, `crates/pernix-daemon/tests/support/mod.rs::fake_orca`, `crates/pernix-store/tests/credentials.rs` `Env::new`. Commits `85d684c`, `c23e138`. `crates/pernix-orca/tests/support/mod.rs::fake_cli` keeps its probe-exec retry. The `pernixd` copy in `Svc::with_orca` stays a copy because `svc_install.rs` overwrites it.
- **DV28.** CI fix after task 17 (E2): `crates/pernix-orca/src/bin/fake-orca.rs` declares `mode` as `mut` only under `#[cfg(unix)]`. Unix behaviour is unchanged. Commit `4285862`.
- **DV29.** R9.5 test is `crates/pernix-api/src/lib.rs::protocol_stays_2`, not `crates/pernix-cli/tests/version.rs` (design "Requirement to test" R9.5): that file has no protocol check.
- **DV30.** Independent review round 1, F1: a rederive whose noted open assignments move the in-progress count rederives every Planned item once more, so on boot or a rescan a Planned item scanned before an open In Progress item gets `blocked (capacity)` (`crates/pernix-engine/src/core.rs` `rederive`). Test `crates/pernix-engine/tests/limit.rs::boot_planned_before_open_is_capacity_blocked`, red first. Commit `bacb2d9`.
- **DV31.** Independent review round 1, F2: the start check stores the item's agent and model on the lease and the record phase records those, so an agent/model edit during the lease window does not change the recorded assignment. Effort is not stamped: `start_record` never records effort. Test `crates/pernix-engine/tests/limit.rs::record_keeps_model_of_the_check`, red first. Commit `5bd6724`.
- **DV32.** Independent review round 1, F3: a socket timeout on one agent's `modelCatalog` marks the remaining agents `Unreachable` without another call, without marking the socket failed (`crates/pernix-orca/src/reader.rs` `read_models`). Test `crates/pernix-orca/tests/catalog.rs::timeout_skips_the_remaining_agents`, red first. Commits `1012c9c`, `233d4a2` (rustfmt).
- **DV33.** Independent review round 1, F4: child stderr is kept up to 1 MiB (`crates/pernix-cli/src/spawn.rs`), echoed Orca text is cut at 4 KiB and marked `[truncated]` before the scrub, and the scrub treats `[A-Za-z0-9_-]` as one run, keeping a bare uuid or `term_<uuid>` handle (C ruling O2) (`crates/pernix-cli/src/start.rs`). Tests `spawn::tests::stderr_drain_is_capped`, `start::tests::echoed_orca_text_is_clipped`, `start::tests::scrub_hides_dashed_tokens` (red first), `start::tests::scrub_keeps_handles_and_uuids` (guard, green before). `scrub_hides_token_runs_only` updated: `ghp_<token>` now redacts whole. Independent review round 2: the clip ran before the scrub, so a token straddling the cut kept a short run; the scrub now runs first. Test `start::tests::token_at_the_cut_is_hidden`, red first (its first cut built a 41-char token and failed on its own length check; fixed in `e779d47`, then red on the old order at the no-token assert). Commits `bd5926b`, `b559759`, `e779d47`.

### 3.2 Rev 3 rule change
T4/T5 "agent and model set" passes without a model for an agent that offers no model choice (C1 rev 3).

## 4. Manual cases (human only, never run by an agent)

- **MT-START-1:** `pernix item start <id>` on a real Planned item from the foreman terminal; check receipt recorded, Orca worker started in the expected worktree (`new-child` same repo), `--base-branch` honoured.
- **MT-START-2:** kill the worker's terminal; board shows `gone` and `attention` within one Orca tick; check the real Orca `dispatchStatus` / `terminalState` strings against D5.
- **MT-MATRIX-1** (human only; Orca open; the daemon of this build running; from the foreman's Orca terminal):
  1. `orca agent installed --json`: expect `"ok": true` and `result.agents` listing `claude` (agent list readable).
  2. `pernix system`: wait until the `orca` line says `connected`, then read the `agents` line.
  3. `pernix agents --json`.
  - **RPC reachable:** `"source": "orca"` and `"reason": null`; the `claude` entry has non-empty `models` whose ids and `efforts` match Orca Settings (e.g. `xhigh`, `max` where Orca lists them); `pernix system` shows `agents  orca  read <age> ago`.
  - **Refused:** `"source": "agents-only"` and `reason` contains `catalog refused by Orca for claude:` followed by Orca's error code and message; `pernix agents` prints `claude  agent only, no model/effort choice`. Send the reason to the foreman: FD3 O2 (cache-file read) is the next question.
  - **Refused, `savedOnly` named in the code or message:** this Orca does not support the saved-only read; Pernix never falls back to the listing form. Send the reason to the foreman (Orca upgrade or FD3 O2).
  - **Incomplete (`catalog incomplete for <agent>`):** Orca has no saved catalog yet (`origin: "unknown"`) or is listing (`listingInProgress: true`). Pernix never starts a listing: rerun step 3 after 5 min (T2b); still incomplete -> send the `pernix agents --json` output to the foreman.
  - **Zero agents:** `pernix agents --json` with `"agents": []` and `readAt` set while step 1 lists agents -> send both outputs to the foreman (reachable Orca, nothing enabled or a shape change).
  - **Other:** `catalog shape unknown` -> send the `pernix agents --json` output to the foreman (Orca's answer changed); `stale` or `unavailable` -> the daemon cannot reach Orca: check the `orca` line of `pernix system` first.
- **MT-MATRIX-2:** quit Orca: `pernix agents` shows `stale` with age, a Planned item still starts after Orca is back; restart the daemon with Orca quit: `stale` from the last-good file.

## 5. Limits

- **L1.** A daemon restart between check and record drops the start lease; a second caller may then start a second worker, and the later record exits 21 (D12 residual, accepted).
- **L2 (RK1).** `worker-start` receipt fields beyond `ok`, `result.dispatchId`, `taskId`, `state`, `terminal` are unknown; strict check, MT-START-1.
- **L3 (RK2).** Real Orca `dispatchStatus` / `terminalState` strings for failed, lost and dead terminals are not in fixtures; unknown strings map to no observation; MT-START-2.
- **L4.** Forward skew: an old CLI or daemon meeting a new effort value (`xhigh`) or a new `Op` member fails decode; a new CLI sending `xhigh` to an old daemon gets `BadRequest`. `PROTOCOL` does not catch it; the release bootstrap upgrades both together (RK10).
- **L5.** Agent-only fallback on real Orca until the human runs MT-MATRIX-1 (section 2).
- **L6.** Lease expiry is lazy: an expired lease leaves a stale `blocked (capacity)` on Planned items until the next rederive (task 18, accepted).
- **L7.** An installed-agent reorder alone does not republish the matrix (verify 10.1, no requirement).
- **L8.** An unreadable `<data>/agents.json` (any read error other than not found) is renamed `.bad-<ms>` like a malformed one; it is a cache, rebuilt on the next Orca read.
- **L9.** `crates/pernix-daemon/tests/watch_perf.rs::board_arm_holds_and_item_show_latency` is load-sensitive (691 ms vs 50 ms seen once under parallel gates, passed on rerun).
- **L10 (RK6).** `agentSession.modelCatalog` may refuse Pernix's token or change in any Orca release; effect bounded to agent only.
- **L11 (RK7).** The global limit flags every Planned item `blocked (capacity)` while full.
- **L12 (RK8).** Model ids over 32 bytes are dropped (`ModelName`), counted in `RowDrop`.
- **L13 (RK9).** Orca effort values outside `[a-z0-9-]{1,16}` are dropped and logged.
- **L14 (RK11).** Older Orca without `savedOnly` gives no catalog (agent only) until upgraded.
- **L15 (RK12).** The `outcome_unknown` attention mark lives in daemon memory; after a restart the flag comes only from the 5-min no-heartbeat grace.
- **L16 (RK13).** `lastError` type is unknown: printed as a string, else compact JSON.
- **L17.** Test only: the copy fallback in the four DV27 helpers (e.g. `crates/pernix-cli/src/orca_write.rs:229-232`) can still hit ETXTBSY when scratch and target sit on different filesystems (`hard_link` fails with EXDEV), and can truncate the built binary if `remove_file` fails (Windows exe in use) and the copy lands on its own hard link.
- **L18.** `design/screens/board/build/notes.py:37` (running cap 2 per repo) and `:114` (agent matrix shipped with the plugin, efforts low, medium, high) still describe the pre-branch state; left for a later design refresh (C ruling, no edit, no re-export).
- **L19.** Orca may create the worker just after the 150 s kill; the abort releases the lease, so another check can start a second worker for the item; MT-START covers the manual check (review round 1 F5, not fixed by C ruling: design D4).

## 6. CI evidence

Head `e779d47ba2964f90fd063874cecca628a7fcecf9` (after the review round 1 and round 2 fixes, DV30-DV33), run 2026-11-27 in a clean detached worktree (macOS) and a clone of that sha in `ubuntu:24.04` as non-root user `ci`. Scratch HOME, own scratch `CARGO_TARGET_DIR` per run, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`, `PATH` without any `orca`, `opencode`, `agy` or `claude`, every step under `timeout` (cargo test 3600 s, others 1800 s or 600 s), macOS under `caffeinate -s`. macOS ran first and Linux started after it ended, so no test steps overlapped (E4). Cargo test steps run with `--no-fail-fast` for complete totals. GitHub macOS jobs not rerun. A macOS run at `b559759` failed only `crates/pernix-cli/src/start.rs::start::tests::token_at_the_cut_is_hidden` (test bug, see DV33), so the run was repeated at `e779d47`, and an earlier run at `233d4a2` was stopped for the round 2 fix.

Tools. macOS: Darwin 27.2.0 arm64 (macOS 27.2.1), cargo/rustc 1.100.0, cargo-deny 0.20.2, node v22.18.0, pnpm 12.18.0 (corepack cache binary). Linux: Ubuntu 24.04.5 LTS aarch64 (linuxkit 7.0.14), cargo/rustc 1.100.0, cargo-deny 0.20.2, node v22.18.0, jq 1.7, git 2.43.0.

Totals at `e779d47`. macOS: `cargo test --workspace` 150 suites, 1600 passed, 0 failed, 5 ignored. `--all-features` 151 suites, 1624 passed, 0 failed, 7 ignored. `-p pernix-orca --all-features` 16 suites, 244 passed. vitest 1177 passed, e2e 820 passed and 78 skipped, e2e:daemon 12 passed and 1 skipped. Linux: `cargo test --workspace` 150 suites, 1601 passed, 0 failed, 4 ignored. `--all-features` 151 suites, 1625 passed, 0 failed, 6 ignored. `-p pernix-orca --all-features` 16 suites, 245 passed. node 286 tests, 285 pass, 0 fail, 1 skipped. Summed: macOS 3468 cargo passed, 2009 web passed; Linux 3471 cargo passed, 285 node passed; 0 failed anywhere.

### 6.1 macOS (cargo, web, embed jobs)

| # | Command | Exit | Last lines |
|---|---|---|---|
| 1 | `cargo fmt --all --check` | 0 | (no output) |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | `Finished` |
| 3 | same `--all-features` | 0 | `Finished` |
| 4 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | `Finished` |
| 5 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | `Finished` |
| 6 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | `Finished` |
| 7-9 | fake builds: `fake-orca`; `pernix-store --features fake --bins`; `pernix-cli --features fake --bins` | 0 | `Finished` |
| 10 | `cargo test --workspace --locked --no-fail-fast` | 0 | 150 suites, 1600 passed, 0 failed, 5 ignored (701 s) |
| 11 | `cargo test --workspace --all-features --locked --no-fail-fast` | 0 | 151 suites, 1624 passed, 0 failed, 7 ignored (714 s) |
| 12 | `cargo test -p pernix-orca --all-features --locked` | 0 | 16 suites, 244 passed (24 s) |
| 13 | `cargo deny --locked check advisories licenses bans` + both `deny-pure.toml` bans checks | 0 | `advisories ok, bans ok, licenses ok`, `bans ok`, `bans ok` |
| 14 | `cargo xtask gen-ts` + `git diff --exit-code web/src/api` + no untracked | 0 | clean |
| 15 | `pnpm install --frozen-lockfile` + `git diff --exit-code pnpm-lock.yaml` | 0 | lockfile untouched |
| 16 | `pnpm run typecheck` | 0 | `tsc` clean |
| 17 | `pnpm run lint` | 0 | `Checked 504 files … No fixes applied.` |
| 18 | `pnpm test` | 0 | 80 files, 1177 tests passed |
| 19 | `pnpm run build` (incl. `check-dist`, `check-size`, `compress`) | 0 | entry 39 970 B (budget 40 960), total 114 964 B; every route under its cap |
| 20 | `pnpm run e2e:install` | 0 | headless shell only |
| 21 | `pnpm run e2e` | 0 | 820 passed, 78 skipped (1.8 m) |
| 22 | `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host` | 0 | `Finished` |
| 23-25 | `pernix` bin, `fake-orca`, `fake-gh` builds | 0 | `Finished` |
| 26 | `pnpm --dir web run e2e:daemon` (web_host + pernix from the scratch target) | 0 | 12 passed, 1 skipped |
| 27 | `git status --porcelain` | 0 | clean |

### 6.2 Linux (`ubuntu:24.04`, non-root; check and cargo jobs)

| # | Command | Exit | Last lines |
|---|---|---|---|
| 1 | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | 0 | 286 tests, 285 pass, 0 fail (1 skipped), 340 s |
| 2 | `node scripts/build.mjs --check` | 0 | |
| 3 | `sh scripts/install.sh --check-tools` | 0 | |
| 4-5 | `sh -n scripts/install.sh`, `sh -n src/pernix/bin/pernix-bootstrap` | 0 | |
| 6 | `cargo fmt --all --check` | 0 | |
| 7-11 | the five clippy steps of 6.1 #2-#6 | 0 | `Finished` |
| 12-14 | fake builds | 0 | `Finished` |
| 15 | `cargo test --workspace --locked --no-fail-fast` | 0 | 150 suites, 1601 passed, 0 failed, 4 ignored (689 s) |
| 16 | `cargo test --workspace --all-features --locked --no-fail-fast` | 0 | 151 suites, 1625 passed, 0 failed, 6 ignored (749 s) |
| 17 | `cargo test -p pernix-orca --all-features --locked` | 0 | 16 suites, 245 passed (22 s) |
| 18 | `cargo deny` (3 checks) | 0 | ok |
| 19 | `cargo xtask gen-ts` diff | 0 | clean |
| 20 | `git status --porcelain` | 0 | clean |

### 6.3 Windows

Cross-clippy only (no Windows host): `cargo clippy --keep-going --workspace --all-targets [--all-features] --locked --target x86_64-pc-windows-msvc -- -D warnings` on macOS at `e779d47`, exit 0 both times, no error. Windows tests and web not run.

### 6.4 Findings

- **E1.** Fixed (DV27). Linux `pernix-cli` lib tests failed with ETXTBSY at `5f32b91`: `fake()` in `crates/pernix-cli/src/orca_write.rs` copied `fake-orca` and exec'd it while parallel test threads forked. At `c23e138`: 20 of 20 Linux lib runs and both Linux workspace test steps pass.
- **E2.** Fixed (DV28). Windows cross-clippy unused `mut` in `crates/pernix-orca/src/bin/fake-orca.rs:30`. Cross-clippy exit 0 at `c23e138`.
- **E3.** The first DV27 cut (`85d684c`) truncated `target/debug/fake-orca` to 0 bytes on Linux. `fake_orca()` in `crates/pernix-daemon/tests/support/mod.rs` runs twice on one scratch dir, and the copy fallback copied the binary onto its own hard link. Later `fake-orca` execs failed with `Exec format error` (39 failures). `crates/pernix-orca/tests/smoke.rs::fake_cli_runs_at_once_while_other_threads_fork` hung: its panic skipped `stop`, so its fork threads never ended. Fixed in `c23e138`. That test alone with `timeout 300` passes at `c23e138` (1.34 s) and at `5f32b91` (1.50 s).
- **E4.** `crates/pernix-cli/tests/login.rs::slow_gh_outlasts_the_request_timeout` failed in both macOS step 10 runs that overlapped the Linux job (`no answer within 1s`, exit 3). It passed 5 of 5 alone and in the idle rerun (10r). It is load-sensitive (1 s `--timeout` vs a 1.5 s fake `gh`) and is not caused by the fixes.
- **E5.** Earlier E1-E4 were found at `5f32b91` and `c23e138`. At `e779d47` no step failed and nothing was rerun. `crates/pernix-cli/tests/login.rs::slow_gh_outlasts_the_request_timeout` (E4) and `crates/pernix-daemon/tests/watch_perf.rs::board_arm_holds_and_item_show_latency` passed in every run. The 8 new cargo tests since `c23e138` (DV30-DV33) account for the higher totals.
