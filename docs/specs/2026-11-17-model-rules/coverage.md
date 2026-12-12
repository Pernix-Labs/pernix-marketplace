# Coverage: Model and rules

One line per acceptance criterion. Paths are relative to `crates/`. `pernix-model/src/*.rs` names are unit tests in that module's `tests` block.

R1.1 — pernix-model/src/id.rs::round_trip_every_kind, pernix-rules/tests/transitions.rs::create_rejects_colliding_id_and_short_entropy
R1.2 — pernix-model/src/id.rs::rejects
R1.3 — pernix-model/src/time.rs::order_and_sub
R1.4 — pernix-model/src/text.rs::title
R1.5 — pernix-model/src/text.rs::git_sha, pernix-model/src/text.rs::branch, pernix-model/src/text.rs::dispatch_and_task_ids, pernix-model/src/text.rs::handle, pernix-model/src/text.rs::names
R1.6 — pernix-rules/tests/preconditions.rs::t17_back_to_draft_needs_reason, pernix-rules/tests/preconditions.rs::override_needs_hold_and_reason
R2.1 — pernix-rules/tests/transitions.rs::creation_rows
R2.2 — pernix-rules/tests/transitions.rs::spec_defaults_auto_approve_all_and_auto_merge_off
R2.3 — pernix-rules/tests/fields.rs::lock_table_planning_fields, pernix-rules/tests/fields.rs::lock_table_open_fields
R2.4 — pernix-rules/tests/fields.rs::auto_approve_is_human_only, pernix-rules/tests/fields.rs::auto_merge_is_human_only
R2.5 — pernix-rules/tests/relates_to.rs::unknown_relates_to_rejected
R3.1 — pernix-model/src/status.rs::status_set
R3.2 — pernix-rules/tests/transitions.rs::every_pair_every_role
R3.3 — pernix-rules/tests/transitions.rs::every_pair_every_role, pernix-rules/tests/transitions.rs::one_off_never_enters_specifying
R3.4 — pernix-rules/tests/transitions.rs::every_pair_every_role
R3.5 — pernix-rules/tests/pr.rs::facts_recorded
R4.1 — pernix-model/src/actor.rs::role_set
R4.2 — pernix-rules/tests/transitions.rs::every_pair_every_role
R4.3 — pernix-rules/tests/transitions.rs::every_pair_every_role
R4.4 — pernix-rules/tests/docs.rs::verbal_approval_records_quote, pernix-rules/tests/fields.rs::ruling_carries_quote
R4.5 — pernix-rules/tests/transitions.rs::human_assignee_blocks_agent_as_moves
R5.1 — pernix-rules/tests/preconditions.rs::t4_t5_start
R5.2 — pernix-rules/tests/review.rs::independence_rejects_current_and_past_assignee, pernix-rules/tests/qa.rs::record_actors
R5.3 — pernix-rules/tests/qa.rs::record_actors
R5.4 — pernix-rules/tests/review.rs::round_cap_holds_at_third_rejection_then_override_allows_fourth_round, pernix-rules/tests/qa.rs::qa_round_cap_holds_at_third_code_fail
R5.5 — pernix-rules/tests/review.rs::round_cap_holds_at_third_rejection_then_override_allows_fourth_round
R5.6 — pernix-rules/tests/preconditions.rs::override_needs_hold_and_reason
R5.7 — pernix-rules/tests/preconditions.rs::several_failures_listed_with_first_as_primary
R5.8 — pernix-rules/tests/preconditions.rs::t4_t5_start
R5.9 — pernix-rules/tests/preconditions.rs::t4_t5_start
R6.1 — pernix-model/src/status.rs::skips, pernix-rules/tests/fields.rs::skips_actor_rules
R6.2 — pernix-rules/tests/fields.rs::skips_actor_rules
R6.3 — pernix-rules/tests/preconditions.rs::t7_in_progress_to_next_stage
R6.4 — pernix-rules/tests/fields.rs::lock_table_skip_entries
R7.1 — pernix-rules/tests/deps.rs::add_and_remove, pernix-rules/tests/deps.rs::self_edge_and_unknown_target
R7.2 — pernix-rules/tests/deps.rs::two_and_three_cycles_name_the_path
R7.3 — pernix-rules/tests/deps.rs::gate_per_until
R7.4 — pernix-rules/tests/deps.rs::gate_per_until
R7.5 — pernix-rules/tests/deps.rs::merge_readiness
R7.6 — pernix-rules/tests/deps.rs::lock_after_gate_point
R7.7 — pernix-rules/tests/deps.rs::abandoned_target_stays_unresolved_and_named
R8.1 — pernix-rules/tests/docs.rs::full_state_machine
R8.2 — pernix-rules/tests/docs.rs::upload_shape
R8.3 — pernix-rules/tests/docs.rs::submit_needs_draft_or_new_version
R8.4 — pernix-rules/tests/docs.rs::edit_after_approval_resets
R8.5 — pernix-rules/tests/docs.rs::hash_must_match_current
R8.6 — pernix-rules/tests/docs.rs::order_r_then_d_then_t
R8.7 — pernix-rules/tests/docs.rs::foreman_approves_auto_approve_docs_only, pernix-rules/tests/docs.rs::human_vias_and_other_actors
R8.8 — pernix-rules/tests/docs.rs::verbal_approval_records_quote
R8.9 — pernix-rules/tests/notes.rs::request_changes_on_pending_review_doc, pernix-rules/tests/notes.rs::request_changes_on_approved_doc_moves_approval, pernix-rules/tests/notes.rs::request_changes_on_doc_needs_approver
R8.10 — pernix-rules/tests/deps.rs::merge_readiness, pernix-rules/tests/flags.rs::merge_permission_waits_on_human
R8.11 — pernix-rules/tests/preconditions.rs::t7_in_progress_to_next_stage, pernix-rules/tests/preconditions.rs::t9_code_review_forward, pernix-rules/tests/preconditions.rs::t12_qa_forward, pernix-rules/tests/preconditions.rs::t14_pr_to_done
R8.12 — pernix-rules/tests/qa.rs::cases_need_design_approved_or_in_progress
R9.1 — pernix-rules/tests/preconditions.rs::t7_t11_open_review_round
R9.2 — pernix-rules/tests/review.rs::records_report_for_current_round
R9.3 — pernix-rules/tests/review.rs::records_report_for_current_round
R9.4 — pernix-rules/tests/preconditions.rs::t8_code_review_back, pernix-rules/tests/preconditions.rs::t9_code_review_forward
R10.1 — pernix-rules/tests/qa.rs::cases_then_review_moves_to_execution
R10.2 — pernix-rules/tests/qa.rs::case_paths_validated
R10.3 — pernix-rules/tests/qa.rs::cases_then_review_moves_to_execution
R10.4 — pernix-rules/tests/qa.rs::fail_routing_per_class (FAIL carries `FailClass` by type, so `FailUnclassified` cannot be constructed)
R10.5 — pernix-rules/tests/qa.rs::fail_routing_per_class
R10.6 — pernix-rules/tests/qa.rs::fail_routing_per_class, pernix-rules/tests/flags.rs::qa_env_fail_on_current_run
R10.7 — pernix-rules/tests/qa.rs::waiver_rules
R10.8 — pernix-rules/tests/qa.rs::cases_need_design_approved_or_in_progress
R11.1 — pernix-rules/tests/preconditions.rs::t12_qa_forward, pernix-rules/tests/pr.rs::facts_recorded
R11.2 — pernix-rules/tests/pr.rs::ci_per_head_and_reset_on_new_head
R11.3 — pernix-rules/tests/pr.rs::facts_recorded
R11.4 — pernix-rules/tests/pr.rs::merge_permission_grant_and_revoke
R11.5 — pernix-rules/tests/deps.rs::merge_readiness
R11.6 — pernix-rules/tests/pr.rs::facts_recorded
R11.7 — pernix-rules/tests/pr.rs::cleanup_records_fate_per_assignment
R12.1 — pernix-rules/tests/preconditions.rs::start_records_assignment_and_rejects_open_one
R12.2 — pernix-rules/tests/preconditions.rs::t4_t5_start
R12.3 — pernix-rules/tests/assignment.rs::end_once_with_reason
R12.4 — pernix-rules/tests/preconditions.rs::start_records_assignment_and_rejects_open_one
R12.5 — pernix-rules/tests/assignment.rs::records_append_only
R12.6 — pernix-rules/tests/assignment.rs::pause_and_resume
R12.7 — pernix-rules/tests/assignment.rs::branch_and_push
R13.1 — pernix-rules/tests/flags.rs::oldest_reason_wins, pernix-rules/tests/flags.rs::deterministic
R13.2 — pernix-rules/tests/flags.rs::blocked_dependency_only_on_next_gated_move, pernix-rules/tests/flags.rs::blocked_capacity_at_planned
R13.3 — pernix-rules/tests/flags.rs::doc_approval_routes_by_auto_approve, pernix-rules/tests/flags.rs::thread_turn_human_on_open_threads_only, pernix-rules/tests/flags.rs::merge_permission_waits_on_human, pernix-rules/tests/flags.rs::proposal_for_every_draft_but_a_never_approved_human_one, pernix-rules/tests/preconditions.rs::human_draft_is_marked_only_after_a_move_back, pernix-rules/tests/preconditions.rs::t17_clears_the_go_and_t18_stays_closed, pernix-rules/tests/flags.rs::agent_blocked_from_liveness
R13.4 — pernix-rules/tests/flags.rs::doc_approval_routes_by_auto_approve, pernix-rules/tests/flags.rs::pr_verdict_pending_waits_on_foreman, pernix-rules/tests/flags.rs::round_cap_held, pernix-rules/tests/flags.rs::qa_env_fail_on_current_run
R13.5 — pernix-rules/tests/flags.rs::attention_from_observations, pernix-rules/tests/flags.rs::no_heartbeat_boundary
R13.6 — pernix-rules/tests/flags.rs::attention_from_observations
R13.7 — pernix-rules/tests/flags.rs::paused_open_assignment, pernix-rules/tests/flags.rs::terminal_item_yields_only_tampered
R13.8 — pernix-rules/tests/flags.rs::severity_order, pernix-model/src/flag.rs::severity_order_and_oldest_wins
R13.9 — pernix-rules/tests/flags.rs::deterministic
R14.1 — pernix-rules/tests/threads.rs::any_actor_opens_a_thread_with_first_post, pernix-rules/tests/threads.rs::replies_post_in_open_threads_only
R14.2 — pernix-rules/tests/threads.rs::any_actor_opens_a_thread_with_first_post
R14.3 — pernix-rules/tests/threads.rs::resolve_and_reopen_actors
R14.4 — pernix-rules/tests/threads.rs::turn_table_through_apply
R14.5 — pernix-rules/tests/threads.rs::replies_post_in_open_threads_only
R14.6 — pernix-rules/tests/threads.rs::cites_must_exist_and_body_is_bounded
R14.7 — pernix-rules/tests/threads.rs::any_actor_opens_a_thread_with_first_post
R15.1 — pernix-model/src/text.rs::byte_limits, pernix-rules/tests/threads.rs::cites_must_exist_and_body_is_bounded
R15.2 — pernix-rules/tests/attachments.rs::any_actor_adds_with_origin_item
R15.3 — pernix-rules/tests/attachments.rs::image_limit_10_mib, pernix-rules/tests/attachments.rs::file_limit_5_mib, pernix-rules/tests/threads.rs::post_image_rejects
R15.4 — pernix-rules/tests/threads.rs::post_images_are_item_attachments
R15.5 — pernix-rules/tests/threads.rs::post_images_are_item_attachments
R15.6 — pernix-rules/tests/attachments.rs::image_limit_10_mib, pernix-rules/tests/attachments.rs::file_limit_5_mib, pernix-rules/tests/docs.rs::upload_shape, pernix-rules/tests/review.rs::records_report_for_current_round, pernix-rules/tests/qa.rs::cases_then_review_moves_to_execution
R16.1 — pernix-rules/tests/notes.rs::draft_fields_and_numbering, pernix-rules/tests/notes.rs::target_must_be_markdown
R16.2 — pernix-rules/tests/notes.rs::range_bounds
R16.3 — pernix-rules/tests/notes.rs::draft_fields_and_numbering
R16.4 — pernix-rules/tests/notes.rs::edit_and_delete_by_author_while_draft, pernix-rules/tests/notes.rs::sent_notes_are_frozen
R16.5 — pernix-rules/tests/notes.rs::submission_groups_own_drafts_on_target
R16.6 — pernix-rules/tests/notes.rs::request_changes_on_pending_review_doc, pernix-rules/tests/notes.rs::draft_doc_request_sends_without_gate_change
R16.7 — pernix-rules/tests/notes.rs::draft_fields_and_numbering, pernix-rules/tests/notes.rs::submission_groups_own_drafts_on_target
R16.8 — pernix-rules/tests/notes.rs::sent_notes_stay_on_old_version
R17.1 — pernix-model/src/history.rs::append_numbers_from_one, pernix-rules/tests/idempotency.rs::events_carry_key_and_fingerprint
R17.2 — pernix-rules/tests/props.rs::p1_rejected_leaves_item_unchanged
R17.3 — pernix-rules/tests/props.rs::every_kind_is_accepted
R17.4 — pernix-rules/tests/fields.rs::ruling_carries_quote
R17.5 — pernix-rules/tests/props.rs::p3_history_append_only
R18.1 — pernix-rules/tests/props.rs::p2_terminal_rejects_everything, pernix-rules/tests/preconditions.rs::terminal_items_reject_every_actor
R18.2 — pernix-rules/tests/preconditions.rs::t18_abandon
R18.3 — pernix-rules/tests/relates_to.rs::follow_up_relates_to_terminal_items
R19.1 — pernix-rules/tests/transitions.rs::creation_rows, pernix-rules/tests/transitions.rs::create_rejects_colliding_id_and_short_entropy
R19.2 — pernix-rules/tests/idempotency.rs::replay_is_a_no_op, pernix-rules/tests/idempotency.rs::same_key_other_command_conflicts, pernix-rules/tests/props.rs::p5_retry_is_idempotent
R19.3 — pernix-rules/tests/idempotency.rs::events_carry_key_and_fingerprint
R19.4 — pernix-rules/tests/transitions.rs::moves_query_matches_apply
R19.5 — pernix-model/src/error.rs::display_one_line, pernix-rules/tests/preconditions.rs::several_failures_listed_with_first_as_primary
R19.6 — Gate steps `cargo deny --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` and the same for crates/pernix-rules (no single test)
R19.7 — pernix-rules/tests/props.rs::p6_deterministic
R20.1 — pernix-rules/tests/transitions.rs::every_pair_every_role, pernix-rules/tests/transitions.rs::creation_rows
R20.2 — pernix-rules/tests/transitions.rs::every_pair_every_role, pernix-rules/tests/preconditions.rs::t1_t2_creation through pernix-rules/tests/preconditions.rs::t18_fm_only_for_own_items_without_human_go
R20.3 — pernix-rules/tests/props.rs::p2_terminal_rejects_everything, pernix-rules/tests/props.rs::p4_dependencies_stay_acyclic, pernix-rules/tests/props.rs::p3_history_append_only, pernix-rules/tests/props.rs::p5_retry_is_idempotent, pernix-rules/tests/props.rs::p6_deterministic
R20.4 — Gate step `env -i ... HOME=<scratch> cargo test --workspace --locked` and CI legs `cargo (ubuntu-24.04)`, `cargo (macos-15)`, `cargo (windows-2025)` (no single test)
R20.5 — all Gate steps (fmt, clippy `-D warnings`, `cargo test --workspace --locked`, both `cargo deny` steps) and the CI `check` and `cargo` legs (no single test)
