Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-27-spec-engine

Spec branch head at closeout: `75d11c7` (tasks 1-7 merged, gate fixes `79f617d` and `6e8b133`). Sources: tasks.md, design "Requirement to test", [journal.md](./journal.md), `git log 7ccf461..75d11c7`, verifier notes recorded in the journal, and the coordinator's closeout inputs (msg_1583b5f6ed33).

Architecture: [docs/architecture/spec-engine.md](../../architecture/spec-engine.md).

## 1. Requirement to test

Every test name confirmed with `grep -E 'fn <test>\b' <file>` at `75d11c7` (100 names, all found). The rows marked with a finding code (F1-F8, G1, G3) were added by the review fixes and confirmed the same way at the final head. A row without a test gives the reason.

| Req | Test | File |
|---|---|---|
| R1.1 | `fields_body_and_order` | `crates/pernix-rules/tests/tasks_parse.rs` |
| R1.2 | `coord_rules_and_line_numbers` | `crates/pernix-rules/tests/tasks_parse.rs` |
| R1.3 | `ticked_boxes_accepted` | `crates/pernix-rules/tests/tasks_parse.rs` |
| R1.4 | `coords_compare_as_strings` | `crates/pernix-rules/tests/tasks_parse.rs` |
| R1.5 | `crlf_bom_utf8` | `crates/pernix-rules/tests/tasks_parse.rs` |
| R1.6 | `parse_never_panics_and_round_trips` | `crates/pernix-rules/tests/tasks_props.rs` |
| R1.7 | `repo_plans_parse` | `crates/pernix-rules/tests/tasks_parse.rs` |
| R2.1 | `structural_errors_all_listed` | `crates/pernix-rules/tests/tasks_validate.rs` |
| R2.2 | `shared_file_needs_dep_path` | `crates/pernix-rules/tests/tasks_validate.rs` |
| R2.3 | `deep_chain_warns` | `crates/pernix-rules/tests/tasks_validate.rs` |
| R2.4 | `ok_summary` | `crates/pernix-rules/tests/tasks_validate.rs` |
| R2.5 | `stages_stop_on_broken_graph` | `crates/pernix-rules/tests/tasks_validate.rs` |
| R2.6 | `agent_hints_against_matrix` | `crates/pernix-rules/tests/tasks_validate.rs` |
| R2.7 | `pure_and_fast` (RG9 bound: median of 5 runs < 100 ms in the test profile; release measurement in section 9) | `crates/pernix-rules/tests/tasks_validate.rs` |
| R2 | `record_title_fits_store_limit` (F1, `9caedb3`) | `crates/pernix-rules/tests/tasks_parse.rs` |
| R3.1 | `plain_output_and_exit` | `crates/pernix-cli/tests/spec_validate.rs` |
| R3.2 | `json_decodes` | `crates/pernix-cli/tests/spec_validate.rs` |
| R3.3 | `offline_still_validates` | `crates/pernix-cli/tests/spec_validate.rs` |
| R3.4 | `read_only` | `crates/pernix-cli/tests/spec_validate.rs` |
| R3.5 | `invalid_tasks_refused_at_submit` | `crates/pernix-rules/tests/docs.rs` |
| R3.5 | `submit_and_approve_check_tasks` | `crates/pernix-engine/tests/dag.rs` |
| R4.1 | `dag_state_round_trip` | `crates/pernix-store/tests/dag.rs` |
| R4.1 | `long_and_empty_titles_keep_item_loadable` (F1, `9caedb3`) | `crates/pernix-engine/tests/dag.rs` |
| R4.2 | `dag_keys_absent_and_round_trip` | `crates/pernix-store/tests/compat.rs` |
| R4.3 | `every_change_has_history` | `crates/pernix-engine/tests/dag.rs` |
| R4.4 | `item_view_carries_dag` | `crates/pernix-engine/tests/dag.rs` |
| R4.5 | `dag_lww_losers_in_history` | `crates/pernix-store/tests/dag.rs` |
| R5.1 | `materialize_preconditions` | `crates/pernix-engine/tests/dag.rs` |
| R5.2 | `concurrent_materialize_one_writer` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R5.2 | `dag_lease_busy_restart_pending_expiry` (lease side) | `crates/pernix-engine/tests/dag.rs` |
| R5.2 | `same_holder_second_check_busy` (F2, `9caedb3`) | `crates/pernix-engine/tests/dag.rs` |
| R5.2 | `same_holder_materialize_race_one_writer` (F2, `9caedb3`) | `crates/pernix-cli/tests/spec_race.rs` |
| R5.3 | `new_coords_created_in_topo_order` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R5.4 | `unchanged_rerun_writes_nothing` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R5.5 | `drift_replace_orphan_reintroduce` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R5.5 | `decide_table` (decide and orphan tables, unknown status keeps) | `crates/pernix-rules/tests/dag.rs` |
| R5.6 | `ticks_do_not_drift` | `crates/pernix-rules/tests/tasks_render.rs` |
| R5.7 | `warnings_exit_code` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R5.8 | `dry_run_writes_nothing` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R5.9 | `partial_failure_records_created` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R5.10 | `created_not_recorded_exit` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R5.10 | `record_replay_without_lease` (replay after commit) | `crates/pernix-engine/tests/dag.rs` |
| R5.11 | `materialize_history_counts` | `crates/pernix-engine/tests/dag.rs` |
| R6.1 | `impl_spec_golden` | `crates/pernix-rules/tests/tasks_render.rs` |
| R6.2 | `verify_spec_golden` | `crates/pernix-rules/tests/tasks_render.rs` |
| R6.3 | `rework_spec_golden` | `crates/pernix-rules/tests/tasks_render.rs` |
| R6.4 | `phase_specs_golden` | `crates/pernix-rules/tests/tasks_render.rs` |
| R6.5 | `standards_folded` | `crates/pernix-cli/tests/spec_render.rs` |
| R6.6 | `deterministic_and_pinned_version` | `crates/pernix-rules/tests/tasks_render.rs` |
| R6.7 | `render_prints_only` | `crates/pernix-cli/tests/spec_render.rs` |
| R7.1 | `spec_start_prompt_is_coordinator` | `crates/pernix-engine/tests/prompt.rs` |
| R7.2 | `one_off_prompt_unchanged` | `crates/pernix-engine/tests/prompt.rs` |
| R7.3 | `start_prompt_folds_standards` | `crates/pernix-cli/tests/item_start.rs` |
| R8.1 | `impl_done_mints_verify_or_approves` | `crates/pernix-engine/tests/dag.rs` |
| R8.2 | `impl_done_replay_noop` | `crates/pernix-cli/tests/spec_event.rs` |
| R8.3 | `verify_done_approve_reject_replay` | `crates/pernix-engine/tests/dag.rs` |
| R8.3 | `requests_over_cap_refused` (F5, `9caedb3`) | `crates/pernix-rules/tests/dag.rs` |
| R8.3 | `event_text_over_cap_refused` (F5, `9caedb3`) | `crates/pernix-engine/tests/dag.rs` |
| R8.4 | `dispatch_command_printed` | `crates/pernix-cli/tests/spec_event.rs` |
| R8.5 | `third_reject_escalates` | `crates/pernix-engine/tests/dag.rs` |
| R8.5 | `third_reject_exits_escalated` (CLI exit 34) | `crates/pernix-cli/tests/spec_event.rs` |
| R8.5 | `dag_cap_waiting_foreman` (flag) | `crates/pernix-rules/tests/flags.rs` |
| R8.5 | `coord_machine_cap_and_grants` | `crates/pernix-rules/tests/dag.rs` |
| R8.6 | `one_task_per_round_under_race` | `crates/pernix-cli/tests/spec_event.rs` |
| R8.6 | `same_holder_impl_done_race_one_create` (F2, `9caedb3`) | `crates/pernix-cli/tests/spec_event.rs` |
| R8.7 | `event_refusals` | `crates/pernix-engine/tests/dag.rs` |
| R8.8 | `event_actor_and_status` | `crates/pernix-engine/tests/dag.rs` |
| R9.1 | `table_and_exit` | `crates/pernix-cli/tests/spec_status.rs` |
| R9.2 | `json_decodes` | `crates/pernix-cli/tests/spec_status.rs` |
| R9.3 | `not_materialized` | `crates/pernix-cli/tests/spec_status.rs` |
| R9.4 | `t7_spec_needs_dag_complete` | `crates/pernix-rules/tests/preconditions.rs` |
| R9.4 | `t7_refusal_names_coords` (RG2 text) | `crates/pernix-cli/tests/spec_status.rs` |
| R9.4 | `reject_after_approval_reopens_coord`, `escalating_reject_after_approval_reopens_coord` (F4, `9caedb3`) | `crates/pernix-rules/tests/dag.rs` |
| R10.1 | `dag_events_published_and_replayed` | `crates/pernix-engine/tests/watch.rs` |
| R10.2 | `dag_lines_and_self_exclusion` | `crates/pernix-engine/tests/watch.rs` |
| R10.2 | unit `dag_escalation_line` | `crates/pernix-cli/src/line.rs` |
| R10.3 | no test: review item. `git diff 7ccf461..75d11c7 -- crates/pernix-cli/src/watch.rs crates/pernix-api/src/watch.rs` is empty. | — |
| R11.1 | `override_grants_one_round` | `crates/pernix-engine/tests/dag.rs` |
| R11.1 | `override_needs_fm_or_h_and_reason` | `crates/pernix-rules/tests/dag.rs` |
| R11.2 | `override_idempotent` | `crates/pernix-engine/tests/dag.rs` |
| R12.1 | `dispose_one_closes_terminal` | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.2 | `refuses_own_and_live` | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.2 | `worker_list_failure_changes_nothing` (F3, `20514f5`) | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.3 | `created_worktree_occupancy` | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.3 | `rm_worktree_list_failure_changes_nothing` (F3, `20514f5`) | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.3 | `occupant_show_failure_refuses` (G1, `aa496bf`) | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.4 | `still_alive_exit` | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.5 | `sweep_scoped` (bound-run case added by F6, `20514f5`) | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.6 | `rm_worktree_archives_first`, `rm_worktree_prints_archive_path` (DQ3) | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.6 | `rm_still_present_restores_index` (F7, `20514f5`) | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.7 | `no_item_change` | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.8 | `exit_codes_documented` | `crates/pernix-cli/tests/worker_dispose.rs` |
| R12.8 | unit `worker_codes` | `crates/pernix-cli/src/exit.rs` |
| R13.1 | `child_env_inherited_and_timeout` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R13.1 | `signal_killed_create_outcome_unknown` (F8, `20514f5`) | `crates/pernix-cli/tests/spec_materialize.rs` |
| R13.1 | `ctrl_c_during_create_outcome_unknown` (G3, `aa496bf`) | `crates/pernix-cli/tests/spec_event.rs` |
| R13.2 | `daemon_sources_never_name_orca_writes` (+ existing `daemon_dependency_graph_excludes_writer`, `engine_and_api_spawn_nothing`, `daemon_sources_never_name_worker_start`) | `crates/pernix-daemon/tests/nospawn.rs` |
| R13.3 | `orca_missing_changes_nothing` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R13.4 | `orca_text_scrubbed` | `crates/pernix-cli/tests/spec_materialize.rs` |
| R14.1 | `orca_source_needs_fake_feature` (existing, unchanged: the injection rule lives in `orca_source`, shared by every command). The design name `injection_ignored_without_test_feature` does not exist; see section 10. | `crates/pernix-cli/tests/orca_tripwire.rs` |
| R14.2 | `test_env_resolves_no_orca` (extended: `spec materialize` exits 5, `worker dispose` exits 2, fake orca never runs) | `crates/pernix-cli/tests/orca_tripwire.rs` |
| R14.3 | `every_fixture_is_sanitized` (existing scan, now also walks `tests/fixtures/dag`) | `crates/pernix-orca/tests/fixtures.rs` |
| R14.4 | no single test: harness rule. Scratch repos, bare remotes and scratch HOME live in `crates/pernix-cli/tests/common`. | — |
| R14.5 | no test: manual cases, section 7. | — |
| R14.6 | no test: gate procedure (tasks.md prelude). | — |
| R15.1, R15.2 | CI `gen-ts` job; local `cargo xtask gen-ts && git diff --exit-code web/src/api` rc 0 (section 9). 9 new generated files, split over tasks 1 and 4. | — |
| R15.3 | CI `web` job; local typecheck, lint, test, build rc 0 (section 9). | — |
| R15.4 | `protocol_stays_2` (existing). `PROTOCOL` = 2. | `crates/pernix-api/src/lib.rs` |
| R15.5 | parity tests (existing, extended: `/dag`, `/dag/spec` forms; local `spec validate`, `spec render --phase`, `worker *`), e.g. `every_cli_route_has_a_form`, `clap_leaves_match_forms` | `crates/pernix-cli/tests/parity.rs` |
| R15.6 | no test: review item. The only manifest change is `pernix-cli` gaining `pernix-rules` (workspace crate) and the dev-dependency feature `pernix-engine/seams`. No external crate. | — |
| R15.7 | no test: merge procedure. | — |
| R16.1 | no test: this document. | — |

Tests added by rulings:

| Ruling | Test | File |
|---|---|---|
| (a) storage | `lost_dag_tasks_from_lww_loser` | `crates/pernix-store/tests/dag.rs` |
| (a) engine | `lww_lost_tasks_surface_as_drift` | `crates/pernix-engine/tests/dag.rs` |
| (a) CLI | `lww_lost_record_rematerializes_as_drift` | `crates/pernix-cli/tests/spec_materialize.rs` |
| (a) CLI | `lww_lost_record_shows_in_status` | `crates/pernix-cli/tests/spec_status.rs` |
| (b) | `archive_failure_leaves_checkout_as_found` | `crates/pernix-cli/tests/worker_dispose.rs` |
| (c) | unit `spec_codes` (30-35), `worker_codes` | `crates/pernix-cli/src/exit.rs` |
| DQ4 / DD2 | `repeat_reject_without_grant_changes_nothing` | `crates/pernix-rules/tests/dag.rs` |
| DQ4 / DD2 | `override_grants_one_round` | `crates/pernix-engine/tests/dag.rs` |

## 1a. Independent review

Round 1: head `68fde9f`, report counts 2 blocker / 4 should-fix / 3 nit.

- **F1** (blocker) task title over 120 chars or empty bricks the item after materialize: fixed in `9caedb3`.
- **F2** (blocker) the same caller's second DAG check took over its own lease: fixed in `9caedb3`.
- **F3** (should-fix) a failed `worker-list` read as no workers: fixed in `20514f5`.
- **F4** (should-fix) a reject after approval left `approved` set: fixed in `9caedb3`.
- **F5** (should-fix) the daemon accepted unbounded verifier requests: fixed in `9caedb3`.
- **F6** (should-fix) `worker sweep` without `--run` ignored the bound run: fixed in `20514f5`.
- **F7** (nit) rm-worktree left the index staged when `orca worktree rm` failed: fixed in `20514f5`.
- **F8** (nit) a signal-killed `task-create` was not reported as outcome unknown: fixed in `20514f5` (materialize), event path completed by G3.
- **F9** (nit) spec hash covers title, attachment ids and standards: recorded as limit LS10.

Round 2: head `aa39967`, report counts 0 blocker / 1 should-fix / 4 nit.

- **G1** (should-fix) occupancy check treated a failed `worker-show` as not in the worktree: fixed in `aa496bf`.
- **G2** (nit) sweep scope falls back to the unscoped list when the bound run cannot be resolved: recorded as limit LS12.
- **G3** (nit) Ctrl-C during an event's `task-create` killed pernix before it reported: fixed in `aa496bf`.
- **G4** (nit) a CLI killed without its handler blocks the item's DAG until lease expiry: recorded as limit LS11.
- **G5** (nit) sweep's live-dispatch guard sees only the scoped run's rows: recorded as limit LS13.

## 2. Rulings

Requirements gate (foreman msg_2fd92bf600ec):

- **RG1 (Q1 O1).** Compile-only web arms, one per new union member, in `history.ts`, `rules.ts`, `flags.ts`, `pre.ts`. Shipped, section 5.
- **RG2 (Q2 O1).** T7 needs the DAG complete for Spec items. The refusal names the open coords. Section 3.
- **RG3 (Q3 O1).** `Agent: any | <agent>[:<model-id>[:<effort>]]`. `any` = matrix default agent and its default model, effort omitted. `any` at `unavailable` is a validation error carrying the matrix reason.
- **RG4 (Q4 O1).** Tasks progress = DAG state. Section 4.
- **RG5 (Q5 O2).** rm-worktree deletes the local branch only and prints `git push <remote> --delete <branch>`.
- **RG6 (Q6 O1).** `SubmitDoc` and `ApproveDoc` for `tasks` refuse a plan failing R2.1-R2.2 (`Dag(TasksInvalid)`, no matrix).
- **RG7 (Q7 O1).** Override by FM or H only, reason mandatory, recorded in history, one extra round per override.
- **RG8 (Q8 O1).** CLI names `pernix spec …` and `pernix worker …` as proposed.
- **RG9.** R2.7 test bound: median of 5 runs, 200 tasks, < 100 ms in the test profile.
- **RG10.** Design states refusal variants, exit codes, leases and the no-Orca-write proof. Every extra went to C first (DQ1-DQ4, grants in section 10).
- **RG11.** Orca facts only from `orca skills get orchestration`. Unknowns are manual cases (section 7).

Design gate (foreman msg_6a84d1b0de09):

- **DQ1 O1.** One more compile-only arm in `web/src/item/Header.tsx`: `case "dag-cap":` in the no-action list. Nothing else in that file.
- **DQ2.** DD1 is a record-only amendment of R10.2. The watch line is `<id> dag <key>/<group> by=<actor> <coord> <change>`.
- **DQ3 O1.** rm-worktree archives in `<pernix data dir>/archives/<dispatch>/`, and the command prints the archive path.
- **DQ4 as designed, plus DD2 test.** Override records a grant only. C then resends `verify-done --verdict reject --requests-file <f>` for the escalating round, which mints the rework. Without an unused grant a repeat reject changes nothing (`repeat_reject_without_grant_changes_nothing`).
- **(a).** An LWW loss that drops a `dag` record with created Orca task ids surfaces as drift. `pernix_store::lost_dag_tasks` reads loser `state.json` texts from `Op::Lww` history. Materialize blocks those tasks like removed coords (completed or dispatched warn), and `ItemView.dag.lost` lists them. `pernix spec status` prints `<coord>  lost: task <t> (drift; rerun pernix spec materialize <id>)`.
- **(b).** rm-worktree restores the index and leaves files as found, deletes nothing and exits 2 when an archive step fails.
- **(c).** Exit codes 30-35 asserted in `exit.rs` like 20-22.

Tasks gate (foreman msg_4fbf1ec45f19): per-task `CARGO_TARGET_DIR`, record-only Prelude field, Verify none on tasks 7 and 8.

## 3. User-visible rule (RG2)

`pernix item move <id>` from In Progress to Code Review (T7) on a Spec item is refused unless the item is materialized and every non-removed coord is approved (`Pre::DagComplete`, `PreFailure::DagIncomplete { open, total }`). One-Off items pass. CLI output, exit 10:

```
rule: <id> cannot move to Code Review: DAG tasks not approved: <c1>, <c2> (<open> of <total>); see pernix spec status <id>
  failed: dag-incomplete
```

With no DAG: `rule: <id> cannot move to Code Review: no DAG yet; run pernix spec materialize <id>`, then the `failed:` lines. Web precondition text: `"Every DAG task approved"`. Web failure text: `` `${open} of ${total} DAG tasks are not approved yet.` ``

## 4. Deviation RG4 / DV6, and DV1 note texts for W4

- **DV6.** The approved design note `design/screens/item/build/p4_docs.py:28` says Tasks shows "Live progress from the item branch. The assignee ticks a box when the task's commit is pushed." Shipped: progress comes from DAG state (`ItemView.dag.approved` / `total`, removed coords excluded). Ticks are accepted by the parser and ignored for identity and progress. W4 corrects the note.
- **DV1.** The assignee coordinates and architects write the docs. W4 changes these note texts:
  - `design/screens/board/build/notes.py:7`: "Specifying (Spec only): the assignee writes Requirements, Design and Tasks."
  - `design/screens/item/build/p4_docs.py:58`: "claude writes Tasks once Design is approved."
  - Proposal §1.1 Specifying, same wording.

## 5. Web seams

### `ItemView.dag?: DagView` (generated, `web/src/api/`)

```ts
DagView      { from: string | null, at: Millis | null, approved: number, total: number,
               coords: DagCoordView[], lost: DagLostView[] }
DagCoordView { coord: string, title: string, state: DagState, round: number, verdict: DagVerdict | null,
               rework: number, task: string, reworkTask: string | null, removed: boolean, escalatedAt: Millis | null }
DagLostView  { coord: string, task: string }
DagState     = "awaiting-impl" | "verifying" | "approved" | "escalated"
DagVerdict   = "approve" | "reject"
TasksCheck   { tasks: number, depth: number, issues: TaskIssue[] }
TaskIssue    { level: "error" | "warn", line: number | null, coord: string | null, message: string }
```

`from` and `at` are null when only lost tasks are known (no DAG on this clone). `total` counts coords not removed. `coords` keep document order with removed coords included.

### History op `{ dag: DagChange }`, `EventKind` `"dag"`

Watch line: `<id> dag <key>/<group> by=<actor> <summary>`. Summaries (`crates/pernix-engine/src/kind.rs`):

| `DagChange` | Summary |
|---|---|
| `materialized` | `DAG materialized: <c> created, <r> replaced, <o> orphaned, <u> unchanged, <w> warning(s)` |
| `round` (task) | `<coord> impl done at <sha7>: verify round <n> minted` |
| `round` (verifyTask null) | `<coord> impl done at <sha7>: approved (Verify none)` |
| `verdict` | `<coord> round <n> approve` / `<coord> round <n> reject` |
| `rework` | `<coord> rework <n> minted` |
| `escalated` | `<coord> escalated after <n> rejects \| decide: pernix spec event <id> override --coord <coord> --reason "<text>"` |
| `override` | `<coord> override: one more round (<reason>)` |

### Refusals `{ dag: DagRefusal }` (CLI texts, `crates/pernix-cli/src/spec.rs`, prefixed `rule: `)

| Variant | Text |
|---|---|
| `busy { until }` | `DAG of <id> busy: another pernix spec command holds it (retry after it finishes or after <UTC>)` |
| `restart-pending` | `<id> restart in progress; rerun after it records` |
| `not-materialized` | `<id> has no DAG yet; run pernix spec materialize <id>` |
| `unknown-coord` | `<id> has no coord <c>` |
| `coord-removed` | `coord <c> of <id> was removed from Tasks` |
| `coord-escalated` | `coord <c> of <id> is escalated; the foreman decides: pernix spec event <id> override --coord <c> --reason "<text>"` |
| `not-escalated` | `coord <c> of <id> is not escalated` |
| `no-round` | `coord <c> of <id> has no verify round; run impl-done first` |
| `requests-missing` | `a reject needs the verifier's change requests (--requests-file)` |
| `verify-none` | `coord <c> of <id> has Verify: none; nothing to verify` |
| `tasks-invalid` | `Tasks of <id> is not a valid DAG (<n> errors)` + `  ERROR: …` lines (first 20) |
| `lease-lost`, `plan-changed` | record phase only, exit 33 with the created tasks |

Reused: `wrong-stage` (`pernix spec needs <id> In Progress (now <status>)`), `actor-not-allowed` (`only the assignee or the foreman runs pernix spec on <id>` / `only the foreman or you may override`). The model `Display` texts (`crates/pernix-model/src/dag.rs`) omit the item id and print `Busy` as `until <ms> ms`. W4 owns the web texts.

New union members: `Op` `dag`, `RuleError` `dag`, `Action` `spec-dag` and `spec-dag-override`, `Pre` `dag-complete`, `PreFailure` `dag-incomplete`, `FlagReason` `dag-cap` (`waiting: foreman` while any coord is escalated, raised at the earliest escalation), `EventKind` `dag`.

### Web arms (the only hand-written web edits besides section 10 grants)

| File | Arm | Text |
|---|---|---|
| `web/src/text/history.ts` | `if ("dag" in op)` | `"DAG updated"` |
| `web/src/text/rules.ts` | `case "spec-dag"` | `"run the spec DAG"` |
| `web/src/text/rules.ts` | `case "spec-dag-override"` | `"override a DAG cap"` |
| `web/src/text/rules.ts` | `if ("dag" in e)` | the generic fallback |
| `web/src/text/rules.ts` | `dag-incomplete` failure | `` `${open} of ${total} DAG tasks are not approved yet.` `` (gate fix `6e8b133`) |
| `web/src/text/pre.ts` | `case "dag-complete"` | `"Every DAG task approved"` |
| `web/src/text/flags.ts` | `case "dag-cap"` | `"A DAG task hit its rework cap."` |
| `web/src/item/Header.tsx` | `case "dag-cap":` in the no-action list (DQ1) | — |

## 6. Limits

- **LS1.** A daemon restart between check and record drops the DAG lease. A duplicate plan is possible, and the late record exits 33.
- **LS2.** Orca may create a task after the 30 s kill. A rerun can leave a stray Orca task. The CLI prints the `task-list` and `task-update --status blocked` commands (MT-DAG-4).
- **LS3.** A restart of C during a materialize orphans the old C's created tasks. The record is refused and exit 33 lists them.
- **LS4.** SIGKILL of the CLI during materialize loses the record of tasks already created.
- **LS5.** Orca task status names and the `task-create` receipt id field are unconfirmed (MT-DAG-1, MT-DAG-2). The id ladder and keep-and-warn for unknown statuses bound the damage.
- **LS6.** Orca closes finished worker terminals itself. Dispose mostly confirms and releases, and stays for the archive receipt and for leaked or kept-open terminals.
- **LS7.** Lost tasks (ruling a) whose coord is in neither the plan nor the DAG are offered again on each materialize.
- **LS8.** A live Orca worker row with a malformed dispatch id is dropped, so the live-dispatch refusal cannot see it (coord 5 verifier note, theoretical).
- **LS9.** An all-unchanged materialize posts no record, so it writes no idempotency key.
- **LS10 (F9).** The spec hash covers the item title, the Requirements and Design attachment ids and the standards. Editing any of them drifts every coord, and kept coords warn on every later run (exit 31).
- **LS11 (G4).** A CLI killed without its handler (SIGKILL, panic) blocks the item's DAG until the lease expires. A materialize lease is up to 30 s × (2 + 2·coords + orphans).
- **LS12 (G2).** When the bound run cannot be resolved, sweep falls back to `worker-list` without `--run` (Orca's own bound-run scope). A terminal reused across runs can pass an old run.
- **LS13 (G5).** Sweep's live-dispatch guard sees only the scoped run's rows (inherited from `dispose-worker.sh`).

## 7. Manual cases (human only, never run by an agent)

Pernix data in a scratch Orca repo the human picks.

- **MT-DAG-1.** `orca orchestration task-create --help`: `--spec-file` and `--deps` accepted, and the receipt id field. Then `pernix spec materialize <scratch item>` and `orca orchestration task-list --json`: the tasks exist with their deps.
- **MT-DAG-2.** `orca orchestration task-list --json` on a run with a completed, a dispatched and a ready task: status strings are `completed`, `dispatched`, `ready`.
- **MT-DAG-3.** `orca orchestration task-update --help`: `--id` and `--status blocked` accepted.
- **MT-DAG-4.** `orca orchestration task-list --json` after an interrupted materialize: no stray task.
- **MT-DISP-1.** `pernix worker dispose <dispatch of a finished worker>`: `closed` and `archive:` lines. Then `orca terminal list --json`: the handle is not connected.

## 8. Exit codes

| Command | 0 | Codes |
|---|---|---|
| `spec validate` | valid (warnings allowed) | 30 invalid · 2 usage · 5 file unreadable |
| `spec materialize` | all recorded, no warning | 31 warnings remain (also dry-run) · 32 Orca call failed, timed out or interrupted (successes recorded) · 33 Orca tasks created, not recorded · 10-18 daemon refusal · 3 daemon unreachable · 5 `orca` not found |
| `spec event impl-done` / `verify-done` | committed or replay | 34 escalated · 32 · 33 · 10-18 · 3 · 5 |
| `spec event override` | committed | 10-18 · 3 |
| `spec status` | all non-removed coords approved | 35 work remains (incl. not materialized) · 3 · 16 |
| `spec render` | printed | 10 · 16 · 3 |
| `worker dispose` / `sweep` / `rm-worktree` | done or nothing to do | 2 usage or environment (incl. `orca` not found, archive failure) · 3 own terminal · 4 live dispatch · 5 still alive after close · 6 created worktree occupied · 7 branch not merged; worst code wins |
| `item move` (T7) | — | 10 with the RG2 text |

`Spec` and `Worker` enums in `crates/pernix-cli/src/exit.rs`, asserted by `spec_codes` and `worker_codes`.

## 9. CI evidence

Task 7 rerun at `75d11c7`, each under its hard timeout, after `cargo clean -p` of every member and the fake-orca and fake-gh rebuilds:

| Command | Result |
|---|---|
| `cargo fmt --all --check` | rc 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | rc 0 |
| `cargo test --workspace --no-fail-fast` | rc 0, 1722 passed, 0 failed, 5 ignored, 164 suites, 726 s |
| `cargo xtask gen-ts && git diff --exit-code web/src/api` | rc 0 |
| `pnpm -C web typecheck` | rc 0 |
| `pnpm -C web lint` | rc 0 |
| `pnpm -C web test` | rc 0, 80 files, 1177 passed |
| `pnpm -C web build` | rc 0 |
| `cargo test --release -p pernix-rules --test tasks_validate pure_and_fast -- --nocapture` | 200 tasks, median 3.255 ms (R2.7 target 5 ms) |

Toolchain: rustc and cargo 1.100.0, node v22.18.0, pnpm 12.18.0. The first task 7 run at `8f3e7a4` was red: 2 daemon tests and the web size gate. Both were fixed by `79f617d` and `6e8b133` (section 10). C adds the macOS and Linux workflow-job evidence before the PR verdict.

Environment notes:
- Pre-existing flake `pernix-cli` unit `orca_write::ready_receipt_parses` (since `7ccf461`), about 1 in 31 runs.
- Per-crate `pernix-cli` tests needed `pernix-engine/seams`. Fixed by the dev-dependency feature.
- The gate prelude must build fake-gh (`cargo build -p pernix-store --features fake --bin fake-gh`) after cleaning `pernix-store`.
- The local pnpm 12.18.0 corepack binary is broken (missing `bin/pnpm.cjs`). Gates ran through the cached 11.3.0 launcher self-switching to 12.18.0. The lockfile was restored.

## 10. Shipped deviations and grants

### Deviations from design

- **N2 rework spec order.** The rework spec puts `STANDARDS` before the `REWORK <n>` block (old `dag-event.sh` parity). R6.5 says standards end every spec.
- **too-large plan refusal.** A plan over 1 MiB refuses `too-large` without naming the coord count (design "Data Models").
- **DD1 / DQ2.** Watch line grammar `<id> dag <key>/<group> by=<actor> <coord> <change>`.
- **DD2 / DQ4.** Override records a grant, then C resends the reject to mint the rework.
- **DD3.** New Orca calls in `crates/pernix-cli/src/orca_write.rs` (task verbs) and `orca_worker.rs` (dispose verbs).
- **DD4 / DQ3.** Archives in `<data dir>/archives/<dispatch>/`.
- **`WarnUnknown`.** `Decision` and `Orphan` gained a `WarnUnknown` variant for an unknown or missing Orca status (RK4), separate from `WarnCompleted` / `WarnDispatched`.
- **`DagView`.** `from` and `at` are optional, and `lost: DagLostView[]` was added (ruling a). `DagLostView` replaces the design's possible `Coord` alias as the ninth new generated file.
- **`DagRequest`.** The idempotency `key` sits at the top level of the request, beside the flattened phase, not inside `Record`.
- **F1 stored title.** The stored `DagCoord.title` is clipped to 120 chars (the coord when blank). The rendered spec keeps the full title.
- **F5 text cap.** Verifier requests and the impl-done note are capped at 16 KiB, enforced in the daemon (`pernix_rules::dag::TEXT_MAX`), shared with the CLI cap.
- **F2 lease.** A lease-taking DAG check refuses `Busy` on any live lease, the caller's own included. Direct no-Orca commits still pass for the holder.
- **F8 signal detection.** A signal-killed Orca child is detected by `orca_write`'s `exit signal:` error text. shortcut: a typed error is the follow-up.
- **R14.1 test name.** The design names `injection_ignored_without_test_feature`. The existing test is `orca_source_needs_fake_feature`, unchanged. The command extensions went into `test_env_resolves_no_orca`.

### Grants beyond declared Files

| Task | Edit | Approval |
|---|---|---|
| 1 | Compile-forced Rust edits: `crates/pernix-rules/src/transition.rs`, `table.rs`, `crates/pernix-store/src/item_io.rs`, `crates/pernix-rules/tests/support`, props tests, store format and roundtrip tests, `lines.jsonl` fixture | C (msg_06d28434d896) |
| 1 | Type-level Covers lists in `web/src/text/flags.test.ts`, `history.test.ts`, `rules.test.ts` | foreman msg_0847aa3d8b5a |
| 1 rework | `crates/pernix-cli/tests/parity.rs` skip for `CmdTag::Dag` (removed in task 6) | C |
| 5 | `crates/pernix-cli/src/forms.rs` local rows for `worker *`, `parity.rs` local worker forms, `crates/pernix-orca/tests/fixtures.rs` scan covers `fixtures/dag`, fake-orca `worktree-rm-removes` switch | C (msg_8fc694dfbf2c) |
| 6 | `forms.rs`; `crates/pernix-cli/tests/commands.rs` happy-path `Dag` skip (override covered by `spec_event.rs::third_reject_exits_escalated`); `crates/pernix-cli/tests/deps.rs` gains `pernix-rules`; `pernix-cli` dev-dependency `pernix-engine` feature `seams` | C |
| gate fix `79f617d` | `crates/pernix-daemon/tests/commands.rs` `TAGS` lists `dag` (rejection-only); `crates/pernix-api/src/dag.rs` `spec` checks `only(Cli)` before auth | C (task_11e8b9bf9ab7) |
| gate fix `6e8b133` | `web/src/text/rules.ts` `dag-incomplete` failure text; `web/scripts/check-size.mjs` and `check-size.test.mjs` caps | foreman msg_b2764f8600e0 |

### Bundle caps

Foreman msg_b2764f8600e0: dedupe first, no unclear texts, raise only the exceeded caps by the measured remainder, log here.

| Chunk | Before (B) | After (B) |
|---|---|---|
| ItemPage group | 14839 | 14860 |
| `/items/:id` | 57440 | 57529 |
| `/items/:id/threads` | 64274 | 64275 |
| `/threads` + compose | 69074 | 69077 |
| `/items/:id` + stage | 62003 | 62089 |
| `/docs` | 60951 | 61044 |
| `/reports` | 60444 | 60518 |
| `/attachments/:at` | 67652 | 67656 |
| `/attachments/:at` + note | 72654 | 72661 |
| entry | 40027 | 40041 (cap 40960, unchanged) |

Four routes beyond the first failures rose because the old `dag-incomplete` failure text duplicated the `pre.ts` text, which gzip stored as a back-reference. The correct text is new bytes. The entry gained no import and stays under its cap.
