# Verification: api-gaps (spec A)

**Spec ID:** 2026-11-23-api-gaps
**Requirements:** [requirements.md](./requirements.md)
**Amendments:** [amendments.md](./amendments.md)

One row per acceptance criterion of R1-R9, R12, R13. Test = `file::fn`. R10-R11 are deferred to spec api-gaps-2 and out of scope.

Totals: 70 criteria, 65 with a test, 5 without (R3.8, R5.9, R5.10, R12.2, R12.9).

## R1 Project display name

| AC | Test |
|---|---|
| R1.1 | `crates/pernix-daemon/tests/system.rs::projects_and_machine` |
| R1.2 | `crates/pernix-daemon/tests/system.rs::projects_and_machine` |
| R1.3 | `crates/pernix-daemon/tests/system.rs::projects_and_machine` |
| R1.4 | `crates/pernix-cli/tests/system.rs::system_blocks_and_actions` |

## R2 Board text search

| AC | Test |
|---|---|
| R2.1 | `crates/pernix-daemon/tests/search.rs::search_matches_id_title_description_any_case`, `crates/pernix-daemon/tests/search.rs::route_search_and_merged_description` |
| R2.2 | `crates/pernix-daemon/tests/search.rs::search_matches_id_title_description_any_case` |
| R2.3 | `crates/pernix-daemon/tests/search.rs::search_matches_id_title_description_any_case` (command), `crates/pernix-daemon/tests/search.rs::route_search_and_merged_description` (merge) |
| R2.4 | `crates/pernix-daemon/tests/search.rs::search_matches_id_title_description_any_case`, `crates/pernix-daemon/tests/search.rs::route_search_and_merged_description` |
| R2.5 | `crates/pernix-daemon/tests/search.rs::search_matches_id_title_description_any_case` |
| R2.6 | `crates/pernix-daemon/tests/perf.rs::budgets_over_300_items`, `crates/pernix-daemon/tests/alloc.rs::engine_rows_meet_their_bounds` |
| R2.7 | `crates/pernix-cli/tests/commands.rs::every_form_happy_path_and_rejection`, `crates/pernix-cli/tests/parity.rs::search_route_is_item_list_text` |

## R3 PR URL, per-job checks, run URL

| AC | Test |
|---|---|
| R3.1 | `crates/pernix-daemon/tests/pr_data.rs::system_record_ci_checks_run_url_and_pr_url` |
| R3.2 | `crates/pernix-rules/tests/pr.rs::record_ci_replaces_checks_and_run_url_on_head`, `crates/pernix-daemon/tests/pr_data.rs::system_record_ci_checks_run_url_and_pr_url`, `crates/pernix-store/tests/format.rs::state_json_pr_checks_and_run_url` |
| R3.3 | `crates/pernix-rules/tests/pr.rs::record_ci_replaces_checks_and_run_url_on_head`, `crates/pernix-daemon/tests/pr_data.rs::system_record_ci_checks_run_url_and_pr_url` |
| R3.4 | `crates/pernix-rules/tests/pr.rs::record_ci_replaces_checks_and_run_url_on_head`, `crates/pernix-store/tests/compat.rs::main_era_files_load` |
| R3.5 | `crates/pernix-rules/tests/pr.rs::record_ci_validation_table` |
| R3.6 | `crates/pernix-rules/tests/pr.rs::record_ci_fingerprint_covers_checks_and_run_url` |
| R3.7 | `crates/pernix-daemon/tests/pr_data.rs::http_pr_data_runs_no_gh` (with child `http_pr_data_child`) |
| R3.8 | No test. Deviation in amendments.md: `record-ci` stays `System`-only, so the `pr ci --check`/`--run-url` flags were not added. |

## R4 Tampered files, show changes, restore, item path

| AC | Test |
|---|---|
| R4.1 | `crates/pernix-daemon/tests/seal.rs::tampered_show_restore_and_path`, `crates/pernix-store/tests/seal.rs::paths_and_diff_table` |
| R4.2 | `crates/pernix-store/tests/seal.rs::paths_and_diff_table`, `crates/pernix-daemon/tests/seal.rs::tampered_show_restore_and_path` |
| R4.3 | `crates/pernix-store/tests/seal.rs::restore_refusals` (no source, foreign seal commit) |
| R4.4 | `crates/pernix-store/tests/seal.rs::restore_success_touches_only_the_item_dir`, `crates/pernix-daemon/tests/seal.rs::tampered_show_restore_and_path` |
| R4.5 | `crates/pernix-daemon/tests/seal.rs::tampered_show_restore_and_path` (agent refused `human-only`) |
| R4.6 | `crates/pernix-store/tests/seal.rs::restore_refusals`, `crates/pernix-daemon/tests/seal.rs::tampered_show_restore_and_path` |
| R4.7 | `crates/pernix-store/tests/seal.rs::restore_refusals`, `crates/pernix-cli/tests/commands.rs::every_form_happy_path_and_rejection` |
| R4.8 | `crates/pernix-store/tests/seal.rs::restore_success_touches_only_the_item_dir` |
| R4.9 | `crates/pernix-store/tests/crash.rs::restore_after_tmp_write`, `crates/pernix-store/tests/crash.rs::restore_after_rename`, `crates/pernix-store/tests/crash.rs::restore_after_update_index` |
| R4.10 | `crates/pernix-daemon/tests/seal.rs::tampered_show_restore_and_path`, `crates/pernix-cli/tests/commands.rs::every_form_happy_path_and_rejection` |
| R4.11 | `crates/pernix-cli/tests/parity.rs::seal_and_path_forms`, `crates/pernix-cli/tests/commands.rs::every_form_happy_path_and_rejection` |

## R5 Machine name and field on LWW

| AC | Test |
|---|---|
| R5.1 | `crates/pernix-store/src/merge.rs::tests::lww_diff_fields_in_field_order_and_machines`, `crates/pernix-store/src/merge.rs::tests::lww_line_carries_fields_and_machines` |
| R5.2 | `crates/pernix-store/tests/sync.rs::two_clones_resolve_same_pair_to_identical_lww_lines` |
| R5.3 | `crates/pernix-store/src/merge.rs::tests::lww_line_carries_fields_and_machines` |
| R5.4 | `crates/pernix-model/tests/wire_roundtrip.rs::api_gaps_model_optional_fields` (`HistoryView.op` carries `Op::Lww` as-is) |
| R5.5 | `crates/pernix-store/tests/machine.rs::default_name_is_os_and_seed_hex_in_clone_config_only`; 2026-12-05 amendment: `machine.rs::taken_default_is_replaced_before_first_write`, `free_default_is_kept`, `human_name_is_never_changed`, `name_never_changes_after_first_write`, `unreadable_remote_keeps_default_and_retries`, `stale_remote_ref_renames_default_before_first_write`, `same_remote_tip_is_checked_once`, `human_marker_is_written_before_the_name`, `crates/pernix-store/src/repo.rs::tests::free_machine_tries_short_names_then_a_longer_suffix`, `repo.rs::tests::taken_machines_reads_frontmatter_and_history_only` |
| R5.6 | `crates/pernix-cli/tests/login.rs::machine_default_set_and_refused`, `crates/pernix-store/tests/machine.rs::set_applies_to_later_writes_only` |
| R5.7 | `crates/pernix-daemon/tests/system.rs::projects_and_machine`, `crates/pernix-cli/tests/system.rs::system_blocks_and_actions` |
| R5.8 | `crates/pernix-store/tests/machine.rs::set_applies_to_later_writes_only` (not in item path), `crates/pernix-store/tests/machine.rs::default_name_is_os_and_seed_hex_in_clone_config_only` (not in `Debug`), `crates/pernix-store/tests/machine.rs::invalid_config_writes_no_marker_and_reports` (not in reports). Commit messages and outbound requests are not asserted. |
| R5.9 | No test. Fixtures and tests use synthetic names (`mac-7f3a`, `linux-09bc`); checked by review. |
| R5.10 | No test. Closeout doc statement in [docs/architecture/store.md](../../architecture/store.md) "Machine name". |
| R5.11 | `crates/pernix-store/tests/machine.rs::default_name_is_os_and_seed_hex_in_clone_config_only` |
| R5.12 | `crates/pernix-model/src/text.rs::tests::machine_name_table`, `crates/pernix-store/tests/machine.rs::invalid_config_writes_no_marker_and_reports`, `crates/pernix-cli/tests/login.rs::machine_default_set_and_refused` |

## R6 Moves on BoardEntry

| AC | Test |
|---|---|
| R6.1 | `crates/pernix-daemon/tests/board_moves.rs::board_moves_equal_item_moves_per_viewer`, `crates/pernix-engine/tests/board.rs::snap_board_answers_as_index_board` |
| R6.2 | `crates/pernix-daemon/tests/board_moves.rs::board_moves_equal_item_moves_per_viewer` |
| R6.3 | `crates/pernix-daemon/tests/board_moves.rs::unreadable_entry_has_no_moves` |
| R6.4 | `crates/pernix-daemon/tests/perf.rs::budgets_over_300_items`, `crates/pernix-daemon/tests/alloc.rs::engine_rows_meet_their_bounds`, `crates/pernix-daemon/tests/board_moves.rs::command_mid_agent_board_read_completes_first` |

## R7 Moves vs `assignee-required`

| AC | Test |
|---|---|
| R7.1 | `crates/pernix-rules/src/table.rs::tests::start_rows_need_assignee` |
| R7.2 | `crates/pernix-rules/tests/props.rs::allowed_needs_are_sufficient` |
| R7.3 | `crates/pernix-daemon/tests/board_moves.rs::board_moves_equal_item_moves_per_viewer`, `crates/pernix-cli/src/out.rs::tests::start_moves_show_needs_assignee` |

## R8 Locks on ItemView

| AC | Test |
|---|---|
| R8.1 | `crates/pernix-daemon/tests/board_moves.rs::board_moves_equal_item_moves_per_viewer` |
| R8.2 | `crates/pernix-rules/tests/fields.rs::locks_match_check` |
| R8.3 | `crates/pernix-rules/tests/fields.rs::terminal_locks_everything` |

## R9 Attachment headers

| AC | Test |
|---|---|
| R9.1 | `crates/pernix-daemon/tests/attachment_headers.rs::every_media_type_serves_pinned_headers` (path and SVG deviations in amendments.md AA2, "R9 SVG") |
| R9.2 | `crates/pernix-daemon/tests/attachment_headers.rs::every_media_type_serves_pinned_headers` |

## R12 Wire, generated types, compatibility

| AC | Test |
|---|---|
| R12.1 | `crates/pernix-model/tests/ts.rs::no_drift` |
| R12.2 | No Rust test. Covered by the web CI jobs (typecheck, lint, unit, build, e2e). |
| R12.3 | `crates/pernix-model/tests/wire_roundtrip.rs::api_gaps_model_optional_fields`, `crates/pernix-model/tests/ts.rs::no_drift` |
| R12.4 | `crates/pernix-rules/tests/idempotency.rs::added_fields_absent_keep_old_fingerprints`, `crates/pernix-rules/tests/transitions.rs::absent_or_empty_behaves_as_today`, `crates/pernix-model/tests/wire_roundtrip.rs::api_gaps_model_optional_fields` |
| R12.5 | `crates/pernix-api/src/lib.rs::tests::protocol_stays_2` |
| R12.6 | `crates/pernix-store/tests/repo.rs::item_md_machine_marker`, `crates/pernix-store/tests/format.rs::state_json_pr_checks_and_run_url` |
| R12.7 | `crates/pernix-store/tests/compat.rs::main_era_files_load` |
| R12.8 | `crates/pernix-store/tests/compat.rs::new_keys_round_trip` |
| R12.9 | No test. Merge-order process step. |

## R13 Deps and skips on CreateItem

| AC | Test |
|---|---|
| R13.1 | `crates/pernix-daemon/tests/create_deps.rs::create_with_deps_and_skips_is_one_group_or_nothing`, `crates/pernix-rules/tests/transitions.rs::success_appends_group_in_input_order` |
| R13.2 | `crates/pernix-daemon/tests/create_deps.rs::create_with_deps_and_skips_is_one_group_or_nothing`, `crates/pernix-rules/tests/transitions.rs::each_refusal_creates_nothing`, `crates/pernix-rules/tests/transitions.rs::self_and_cycle_are_impossible`, `crates/pernix-rules/tests/transitions.rs::terminal_targets_follow_add_dependency` (terminal target accepted, deviation in amendments.md) |
| R13.3 | `crates/pernix-rules/tests/transitions.rs::absent_or_empty_behaves_as_today` |
| R13.4 | `crates/pernix-rules/tests/idempotency.rs::create_fingerprint_covers_deps_skips_and_reason`, `crates/pernix-daemon/tests/create_deps.rs::create_with_deps_and_skips_is_one_group_or_nothing` |
| R13.5 | `crates/pernix-model/tests/wire_roundtrip.rs::api_gaps_model_optional_fields`, `crates/pernix-model/tests/ts.rs::no_drift` |
| R13.6 | `crates/pernix-daemon/tests/create_deps.rs::create_with_deps_and_skips_is_one_group_or_nothing` |
| R13.7 | `crates/pernix-cli/tests/commands.rs::every_form_happy_path_and_rejection`, `crates/pernix-cli/src/build.rs::tests::create_deps_and_skips_reach_the_body` |
