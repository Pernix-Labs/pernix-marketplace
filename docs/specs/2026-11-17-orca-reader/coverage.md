# Coverage: Orca reader

Each acceptance criterion and decision maps to at least one test. Paths are relative to `crates/pernix-orca/`. In-file unit tests are named `<src file>::tests::<name>`.

## Requirements

- R1.1 — src/discovery.rs::tests::user_data_dir_table
- R1.2 — src/discovery.rs::tests::read_endpoints_and_token
- R1.3 — src/discovery.rs::tests::read_reasons
- R1.4 — tests/drift.rs::unauthorized_and_rejected_token_rediscover_and_retry_once
- R1.5 — tests/fake.rs::default_fixture_in_envelope_and_calls_logged
- R2.1 — src/client.rs::tests::success_request_line_and_result
- R2.2 — tests/drift.rs::keepalives_are_skipped
- R2.3 — tests/drift.rs::close_mid_wrong_id_not_json_are_protocol_and_route_after_three
- R2.4 — src/client.rs::tests::remote_error_scrubbed_and_miss_flagged
- R2.5 — tests/drift.rs::timeout_is_typed
- R2.6 — tests/drift.rs::too_large_line_fails_typed_and_the_next_read_works
- R2.7 — src/client.rs::tests::cli_only_method_not_sent
- R3.1 — src/method.rs::tests::all_is_exactly_the_r3_1_table; recent row: tests/reader.rs::worker_list_reads_every_page (params `{"limit":100}`), tests/allowlist.rs::scripted_session_uses_only_table_methods_and_argv
- R3.2 — tests/allowlist.rs::scripted_session_uses_only_table_methods_and_argv
- R3.3 — tests/drift.rs::recorded_methods_build_expected_snapshot
- R3.4 — src/client.rs::tests::handle_validation_rejects_before_sending
- R3.5 — src/method.rs::tests::no_consuming_or_ack_call
- R4.1 — tests/drift.rs::wrong_type_drops_a_row_or_fails_shape_keeping_the_last_good_section
- R4.2 — src/schema.rs::tests::terminal_list_row_drops
- R4.3 — tests/drift.rs::worker_after_restart_keeps_the_row_with_absent_fields
- R4.4 — src/route.rs::tests::shape_routes_to_cli_until_reprobe
- R4.5 — tests/drift.rs::truncated_terminal_list_is_partial, tests/drift.rs::omitted_hosts_alone_stay_connected
- R4.6 — tests/drift.rs::stale_handle_on_show_is_a_miss
- R4.7 — src/schema.rs::tests::terminal_list_row_drops
- R5.1 — src/cli.rs::tests::argv_per_method
- R5.2 — src/cli.rs::tests::app_path_order
- R5.3 — src/route.rs::tests::three_transport_failures_route_to_cli_then_retry_socket_after_60s
- R5.4 — tests/cli_routing.rs::full_cli_output_is_degraded
- R5.5 — tests/cli_routing.rs::rejected_full_reruns_without_it_until_reprobe
- R5.6 — src/schedule.rs::tests::cli_floors_per_method
- R5.7 — tests/cli_routing.rs::socket_down_cli_reachable_is_all_cli_at_the_floors
- R5.8 — tests/cli_routing.rs::healthy_session_spawns_nothing
- R5.9 — tests/cli_spawn.rs::child_env_is_cli_env_only
- R5.10 — tests/perf.rs::fully_cli_routed_spawns_per_minute
- R6.1 — tests/reader.rs::first_tick_fills_every_section
- R6.2 — tests/reader.rs::t1_runs_on_t0_change_else_on_cadence
- R6.3 — src/schedule.rs::tests::t2_t2r_t2b_cadences; T2 recent page: tests/reader.rs::worker_list_reads_every_page (merge, active wins, one page), ::failed_recent_read_keeps_the_active_list, ::worker_list_page_cap_marks_workers_partial (cap excludes the recent page); `pernix-engine` tests/liveness.rs::failed_dispatch_outside_active_list_raises_dispatch_failed
- R6.4 — src/schedule.rs::tests::t0_bands_unwatched_watched_hot
- R6.5 — tests/reader.rs::terminal_show_only_when_ps_lacks_agent_wait
- R6.6 — src/schedule.rs::tests::backoff_walks_rungs_caps_and_resets
- R6.7 — tests/drift.rs::app_version_change_reprobes
- R6.8 — tests/reader.rs::read_now_marks_all_due_at_most_every_2s
- R7.1 — tests/reader.rs::one_changed_row_changes_only_its_section
- R7.2 — src/snapshot.rs::tests::clone_shares_rows
- R7.3 — tests/drift.rs::recorded_methods_build_expected_snapshot
- R7.4 — src/schema.rs::tests::terminal_list_hash_is_order_insensitive_and_ignores_unkept
- R7.5 — tests/reader.rs::row_order_shuffle_is_unchanged
- R7.6 — tests/reader.rs::reader_ages_advance_while_snapshot_is_held
- R7.7 — tests/drift.rs::wrong_type_drops_a_row_or_fails_shape_keeping_the_last_good_section
- R8.1 — src/route.rs::tests::derive_connected_partial_and_unavailable
- R8.2 — src/route.rs::tests::terminal_show_off_60s_then_retried
- R8.3 — src/route.rs::tests::state_changed_ignores_read_times
- R8.4 — src/route.rs::tests::derive_connected_partial_and_unavailable, src/route.rs::tests::state_changed_ignores_read_times, tests/drift.rs::recorded_methods_build_expected_snapshot, tests/drift.rs::omitted_hosts_alone_stay_connected, ../pernix-engine/tests/core.rs::status_orca_last_read_is_the_newest_section_read, ../pernix-cli/src/out.rs::tests::system_prints_web_state, ../../web/src/system/model.test.ts and ../../web/e2e/system.spec.ts (unread-hosts line)
- R8.5 — src/route.rs::tests::display_and_debug_hold_no_token
- R8.6 — tests/reader.rs::cli_also_drifted_is_unsupported
- R9.1 — tests/alloc.rs::unchanged_ticks_allocate_nothing_and_changed_row_meets_bound
- R9.2 — tests/alloc.rs::unchanged_ticks_allocate_nothing_and_changed_row_meets_bound
- R9.3 — tests/alloc.rs::unchanged_ticks_allocate_nothing_and_changed_row_meets_bound
- R9.4 — tests/alloc.rs::unchanged_ticks_allocate_nothing_and_changed_row_meets_bound
- R9.5 — src/json.rs::tests::differential_generated
- R9.6 — CI cargo job: cargo deny --config deny-pure.toml check bans (pernix-model, pernix-rules) plus the Gate cargo deny check bans; the =x.y.z / default-features = false form of the windows-sys pin is checked by review (task 1 verifier), not a test
- R10.1 — tests/fake.rs::default_fixture_in_envelope_and_calls_logged
- R10.2 — tests/fake.rs::each_script_variant_then_default
- R10.3 — tests/fake.rs::fake_cli_rejects_full_when_told
- R10.4 — tests/fuzz.rs::recorded_inputs_parse
- R10.5 — src/bin/record-orca-fixtures/main.rs::tests::table_names_resolve_and_others_do_not
- R10.6 — src/bin/record-orca-fixtures/sanitize.rs::tests::joins_hold
- R10.7 — tests/fixtures.rs::every_fixture_is_sanitized
- R10.8 — tests/cli_spawn.rs::child_env_is_cli_env_only

## Decisions

- D1 — src/method.rs::tests::all_is_exactly_the_r3_1_table
- D2 — src/schema.rs::tests::run_list_cursor_and_id_hashes_in_row_order
- D3 — src/method.rs::tests::no_consuming_or_ack_call
- D4 — tests/cli_routing.rs::stale_discovery_file_probes_the_cli_once_per_backoff_step
- D5 — tests/drift.rs::recorded_methods_build_expected_snapshot
- D6 — src/discovery.rs::tests::user_data_dir_table
