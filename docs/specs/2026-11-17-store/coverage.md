# Coverage: Store

Every acceptance criterion of requirements.md mapped to the tests that prove it. Paths are relative to `crates/pernix-store/`.

## Requirements

R1.1 — tests/format.rs::render_matches_golden_bytes
R1.2 — tests/bootstrap.rs::fresh_repo_gets_orphan_branch_worktree_exclude_and_user
R1.3 — src/git.rs::argv_and_env_carry_every_d1_override (`core.autocrlf=false`), src/seal.rs::independent_of_dir_location, CI legs ubuntu-24.04, macos-15, windows-2025
R1.4 — src/layout.rs::login_validation, src/layout.rs::media_extensions, src/lines.rs::qa_case_path_is_validated
R1.5 — src/layout.rs::longest_path_constant
R1.6 — src/worktree.rs::schema_marker_newer_or_malformed
R2.1 — tests/format.rs::render_matches_golden_bytes
R2.2 — src/frontmatter.rs::quoting_rule, src/frontmatter.rs::every_key_reads_back_and_rejects_variations
R2.3 — tests/format.rs::adversarial_titles_round_trip, src/frontmatter.rs::hard_titles_round_trip
R2.4 — tests/format.rs::golden_loads_to_fixture_and_resave_changes_nothing, src/frontmatter.rs::example_reads_and_rerenders_byte_stable
R2.5 — src/frontmatter.rs::every_key_reads_back_and_rejects_variations, src/merge.rs::stamp_keeps_rev_above_u32
R2.6 — tests/format.rs::unknown_key_and_crlf_are_corrupt_with_line
R3.1 — tests/roundtrip.rs::rules_sequences_round_trip, tests/d1.rs::s02_same_item_both_sides_one_lww_and_fast_forward_converges
R3.2 — src/lines.rs::fold_keeps_max_w_later_on_tie_first_seen_order
R3.3 — src/lines.rs::fixture_round_trips_byte_for_byte, src/text.rs::actor_text_both_ways
R3.4 — src/lines.rs::dedupe_seq_and_corrupt_lines, src/merge.rs::union_dedupes_and_terminates
R3.5 — src/lines.rs::dedupe_seq_and_corrupt_lines, tests/d1.rs::s02_same_item_both_sides_one_lww_and_fast_forward_converges
R3.6 — src/lines.rs::extra_key_is_corrupt_for_every_line, tests/format.rs::unknown_key_and_crlf_are_corrupt_with_line
R4.1 — src/attach.rs::stage_hashes_counts_and_takes, src/attach.rs::line_counts
R4.2 — src/attach.rs::limits_at_and_over
R4.3 — tests/format.rs::render_matches_golden_bytes
R4.4 — tests/coverage_gaps.rs::earlier_doc_version_stays_readable_through_open_attachment
R4.5 — tests/roundtrip.rs::arbitrary_item_round_trips
R4.6 — tests/coverage_gaps.rs::earlier_doc_version_stays_readable_through_open_attachment
R5.1 — tests/roundtrip.rs::arbitrary_item_round_trips
R5.2 — tests/roundtrip.rs::rules_sequences_round_trip
R5.3 — tests/roundtrip.rs::arbitrary_item_round_trips
R5.4 — src/lines.rs::lww_line_is_deterministic, tests/roundtrip.rs::rules_sequences_round_trip
R6.1 — tests/bootstrap.rs::fresh_repo_gets_orphan_branch_worktree_exclude_and_user
R6.2 — tests/bootstrap.rs::linked_worktree_caller_acts_on_main_checkout
R6.3 — tests/bootstrap.rs::remote_branch_is_adopted
R6.4 — tests/bootstrap.rs::deleted_worktree_is_repaired_with_pending_writes, src/worktree.rs::branch_without_worktree_is_re_added, src/worktree.rs::moved_repo_is_repaired
R6.5 — tests/bootstrap.rs::second_open_changes_nothing, src/worktree.rs::exclude_keeps_bytes_and_line_style
R6.6 — tests/bootstrap.rs::occupied_path_is_refused_and_kept
R6.7 — tests/bootstrap.rs::foreign_branch_is_refused
R6.8 — tests/bootstrap.rs::branch_checked_out_elsewhere_is_refused
R6.9 — tests/bootstrap.rs::bare_repo_and_plain_dir_are_refused
R6.10 — src/worktree.rs::fresh_creates_orphan_worktree_exclude_and_user, tests/d1.rs::s05_linked_worktrees_and_everyday_git
R7.1 — tests/bootstrap.rs::pernix_user_wins_over_passed_login
R7.2 — tests/bootstrap.rs::fresh_repo_gets_orphan_branch_worktree_exclude_and_user
R7.3 — tests/bootstrap.rs::unset_user_and_bad_logins_write_nothing
R7.4 — tests/d1.rs::s11_own_logins_share_items_outside_login_read_only
R7.5 — tests/bootstrap.rs::own_logins_gate_writes_to_other_login_dirs, tests/d1.rs::s11_own_logins_share_items_outside_login_read_only
R7.6 — tests/bootstrap.rs::unset_user_and_bad_logins_write_nothing
R7.7 — tests/bootstrap.rs::own_logins_gate_writes_to_other_login_dirs
R7.8 — structural: Purity grep below (only `git` is spawned)
R8.1 — tests/crash.rs::after_tmp_write, tests/crash.rs::after_rename
R8.2 — tests/crash.rs::after_tmp_write, after_rename, after_update_index, after_commit_tree, after_merge_update_ref, before_worktree_read_tree, push_spawned
R8.3 — tests/repo.rs::leftover_save_intent_is_completed_not_quarantined
R8.4 — tests/bootstrap.rs::second_open_in_process_is_locked_until_drop, tests/bootstrap.rs::lock_held_by_child_is_reclaimed_after_it_dies
R9.1 — tests/repo.rs::commit_due_debounces_and_clears
R9.2 — tests/repo.rs::commit_message_trailer_and_unsigned, tests/repo.rs::hand_edit_inside_commit_window_restores_store_write
R9.3 — tests/repo.rs::hooks_never_run, tests/repo.rs::commit_message_trailer_and_unsigned, src/git.rs::hooks_never_run
R9.4 — tests/repo.rs::identity_unset_keeps_pending
R9.5 — tests/repo.rs::commit_message_trailer_and_unsigned, tests/d1.rs::s05_linked_worktrees_and_everyday_git
R9.6 — src/repo.rs::commit_with_nothing_pending_spawns_nothing, tests/alloc.rs::empty_commit_allocates_nothing
R10.1 — tests/sync.rs::fetch_due_five_minutes_after_each_run
R10.2 — src/merge.rs::two_branches_merge_without_conflict_state, src/merge.rs::finish_intent_completes_a_killed_merge, tests/crash.rs::after_merge_update_ref
R10.3 — src/merge.rs::union_dedupes_and_terminates
R10.4 — src/merge.rs::identical_lww_lines_from_two_clones, tests/d1.rs::s01_disjoint_items_never_lww
R10.5 — src/merge.rs::lww_later_write_wins_and_logs_loser
R10.6 — src/merge.rs::lww_later_write_wins_and_logs_loser, tests/d1.rs::s02_same_item_both_sides_one_lww_and_fast_forward_converges
R10.7 — src/merge.rs::sealed_one_side_freezes_and_quarantines_late_data
R10.8 — src/merge.rs::unrelated_histories_and_fast_forward, src/merge.rs::unrelated_base_merges_like_diverged
R10.9 — src/merge.rs::per_path_classes
R10.10 — tests/index.rs::refresh_touches_only_listed_ids
R10.11 — tests/sync.rs::no_remote_and_no_remote_branch_are_no_ops
R10.12 — tests/sync.rs::unreachable_remote_is_network_and_keeps_local_data
R10.13 — src/merge.rs::sealed_one_side_freezes_and_quarantines_late_data, src/merge.rs::sealed_both_sides, tests/d1.rs::s03_late_edits_for_sealed_item_go_to_quarantine
R11.1 — tests/repo.rs::push_due_after_commit_when_policy_allows
R11.2 — src/remote.rs::default_policy, src/remote.rs::owner_parsing, tests/sync.rs::default_policy_decides_push
R11.3 — tests/sync.rs::injected_race_converges_with_fast_forwards_only
R11.4 — tests/sync.rs::injected_race_converges_with_fast_forwards_only, tests/d1.rs::s07_remote_ahead_diverged_and_race
R11.5 — tests/sync.rs::protected_branch_is_push_rejected_and_commits_kept
R11.6 — tests/sync.rs::default_policy_decides_push
R12.1 — tests/format.rs::terminal_save_seals_then_refuses, src/seal.rs::value_matches_d9_definition
R12.2 — tests/repo.rs::sealing_save_then_sealed_and_seal_check
R12.3 — tests/format.rs::terminal_save_seals_then_refuses
R12.4 — tests/repo.rs::sealed_item_edit_is_left_and_reported_tampered
R12.5 — src/seal.rs::independent_of_dir_location, CI legs ubuntu-24.04, macos-15, windows-2025
R12.6 — src/merge.rs::sealed_one_side_freezes_and_quarantines_late_data, tests/d1.rs::s03_late_edits_for_sealed_item_go_to_quarantine
R12.7 — src/seal.rs::match_and_mismatch_cases
R13.1 — tests/repo.rs::hand_edit_added_and_deleted_files_are_quarantined_and_restored
R13.2 — tests/repo.rs::hand_edit_added_and_deleted_files_are_quarantined_and_restored
R13.3 — tests/repo.rs::sealed_item_edit_is_left_and_reported_tampered
R13.4 — tests/index.rs::unreadable_item_is_listed_with_corrupt
R13.5 — tests/d1.rs::s08_hand_edits_and_foreign_commits_lose_nothing
R13.6 — src/worktree.rs::rm_rf_restores_pending_from_orphaned_index, src/worktree.rs::admin_dir_gone_reports_lost_pending
R14.1 — tests/alloc.rs::cold_scan_allocates_at_most_four_per_item, tests/perf.rs::cold_scan_and_seal_verify_within_budget
R14.2 — tests/index.rs::entry_holds_every_r14_2_field
R14.3 — tests/index.rs::board_adapter_matches_rules
R14.4 — src/index.rs::entry_is_at_most_112_bytes, tests/roundtrip.rs::arbitrary_item_round_trips
R14.5 — tests/index.rs::duplicate_id_in_two_clones_keeps_the_first
R14.6 — tests/index.rs::refresh_touches_only_listed_ids, tests/index.rs::put_needs_no_disk_read
R15.1 — src/remote.rs::classification_samples, src/git.rs::stderr_classification
R15.2 — src/error.rs::display_is_one_line
R15.3 — tests/repo.rs::temp_files_are_deleted_at_open, tests/d1.rs::s07_remote_ahead_diverged_and_race
R15.4 — src/git.rs::fresh_lock_is_busy_after_ladder
R16.1 — src/git.rs::ssh_default_skipped_when_user_has_one
R16.2 — src/git.rs::argv_and_env_carry_every_d1_override, src/remote.rs::classification_samples
R16.3 — src/git.rs::version_parsing
R16.4 — src/git.rs::version_parsing, src/git.rs::missing_git
R16.5 — tests/coverage_gaps.rs::reads_spawn_no_git (unix legs; Windows has no shell wrapper)
R17.1 — tests/d1.rs::s01_disjoint_items_never_lww
R17.2 — tests/d1.rs::s02_same_item_both_sides_one_lww_and_fast_forward_converges, tests/d1.rs::s02_criss_cross_converges_byte_identical
R17.3 — tests/d1.rs::s03_late_edits_for_sealed_item_go_to_quarantine
R17.4 — tests/d1.rs::s04_independent_bootstraps_merge
R17.5 — tests/d1.rs::s05_linked_worktrees_and_everyday_git
R17.6 — tests/crash.rs::after_tmp_write, after_rename, after_update_index, after_commit_tree, after_merge_update_ref, before_worktree_read_tree, push_spawned
R17.7 — tests/d1.rs::s07_remote_ahead_diverged_and_race
R17.8 — tests/d1.rs::s08_hand_edits_and_foreign_commits_lose_nothing
R17.9 — tests/d1.rs::s09_sealed_item_tamper_is_mismatch_and_untouched
R17.10 — tests/d1.rs::s10_two_logins_one_remote_never_lww
R17.11 — tests/d1.rs::s11_own_logins_share_items_outside_login_read_only
R18.1 — src/lib.rs::scratch_is_isolated
R18.2 — src/lib.rs::scratch_is_isolated, tests/sync.rs::injected_race_converges_with_fast_forwards_only
R18.3 — structural: Purity grep below (tests spawn only `git` through `src/testutil.rs`)
R18.4 — CI "Build pipeline" run, all 7 legs

## Decisions

DC1 — tests/repo.rs::hand_edit_added_and_deleted_files_are_quarantined_and_restored
DC2 — tests/sync.rs::default_policy_decides_push, src/remote.rs::default_policy
DC3 — tests/d1.rs::s11_own_logins_share_items_outside_login_read_only
DC4 — tests/repo.rs::identity_unset_keeps_pending, src/merge.rs::sealed_one_side_freezes_and_quarantines_late_data
DC5 — tests/d1.rs::s03_late_edits_for_sealed_item_go_to_quarantine, tests/d1.rs::s09_sealed_item_tamper_is_mismatch_and_untouched
DC6 — src/lines.rs::dedupe_seq_and_corrupt_lines, tests/d1.rs::s02_same_item_both_sides_one_lww_and_fast_forward_converges

## Purity

`grep -rn "process::" crates/pernix-store/src` matches:
- `src/git.rs`: `use std::process::{Child, Command, Stdio}` and Windows `CommandExt`. Every `Command::new` takes the resolved git binary.
- `src/testutil.rs` (`#[cfg(test)]`, also included by `tests/support/mod.rs`): `Command::new("git")` and `std::process::id()`.
- `src/crash.rs`: `std::process::abort()` (crash points, no spawn).
- `src/repo.rs`: `std::process::id()` in the lock file text (no spawn).

No source file spawns `gh`, `claude`, `agy`, `opencode` or `orca`.
