Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-27-watch-doorbell

Spec branch head at the gate: `9b2d9e6` for cargo, `3bfbb65` for web (tasks 1-4 approved, task 4 at `d3a5eb2`, gate fixes `83ac249`, `7d22d6d`, `9b2d9e6`, `3bfbb65`). Base: main `edb09c5`. Sources: tasks.md, design "Requirement to test", "S1 conditions", "Additions", [journal.md](./journal.md), `git diff edb09c5..9b2d9e6`, verifier notes N1-N4 in the journal, and the coordinator's task 5 inputs (msg_9a13d9f5daa1).

## 1. Requirement to test

Every test name below was confirmed with `grep -E 'fn <name>\b'` in its file at `9b2d9e6` (93 names, all found, none renamed or moved against design.md). A criterion without a test gives the reason.

| Req | Test | File |
|---|---|---|
| R1.1 | `rings_once_after_settle`, `burst_rings_once` | `crates/pernix-engine/tests/bell.rs` |
| R1.2 | `outstanding_sends_nothing_more` | `crates/pernix-engine/tests/bell.rs` |
| R1.3 | `live_stream_suppresses`, `stream_end_with_unacked_rings`, `replay_dropped_mid_way_rings` | `crates/pernix-engine/tests/bell.rs` |
| R1.3 | `stream_close_with_unacked_rings_without_other_events` (stream-close wake, task 4) | `crates/pernix-daemon/tests/bell.rs` |
| R1.4 | `self_and_prestart_events_never_ring`, `draft_audience_never_rings` | `crates/pernix-engine/tests/bell.rs` |
| R1.5 | `ack_to_head_ends_cycle`, `caught_up_ends_cycle`, `event_after_marker_starts_new_cycle` | `crates/pernix-engine/tests/bell.rs` |
| R1.6 | `ui_merge_ci_system_events_ring` | `crates/pernix-daemon/tests/bell.rs` |
| R1.7 | `bell_ops_round_trip`, `bell_crash_points` | `crates/pernix-engine/tests/journal.rs` |
| R1.7 | `restart_no_storm`, `restart_unrung_cycle_rings` | `crates/pernix-engine/tests/bell.rs` |
| R1.8 | `attention_note_durable_and_rings` | `crates/pernix-engine/tests/bell.rs` |
| R1.8 | `drain_replays_attention_note` | `crates/pernix-cli/tests/watch.rs` |
| R1.8 | `attention_line_once_per_reason` (kept, assertion changed under Q2 O1, section 2.4) | `crates/pernix-engine/tests/liveness.rs` |
| R2.1, R2.2 | `argv_pinned`, `type_is_status_never_dispatch_bound` | `crates/pernix-orca/src/bell.rs` |
| R2.3 | `mailbox_coordinator_run_worker_term_plain_term` | `crates/pernix-engine/src/watch.rs` |
| R2.3 | `doorbell_cannot_settle_gate_or_reopen` | `crates/pernix-daemon/tests/bell.rs` |
| R2.4 | `inactive_worker_never_rung` | `crates/pernix-daemon/tests/bell.rs` |
| R2.4 | `settled_worker_states_never_rung`, `live_worker_states_rung`, `unknown_worker_state_rung_and_logged_once` | `crates/pernix-engine/src/watch.rs` |
| R2.5 | `no_row_or_orca_down_no_send_then_rings` | `crates/pernix-engine/tests/bell.rs` |
| R2.6 | `texts_golden`, `argv_from_counts_and_mailbox_only` | `crates/pernix-orca/src/bell.rs` |
| R2.7 | `cwd_is_root` | `crates/pernix-orca/tests/bell.rs` |
| R2.7 | `repo_at_root_refused` | `crates/pernix-orca/src/bell.rs` |
| R2.8 | `env_has_no_orca_vars` | `crates/pernix-orca/tests/bell.rs` |
| R2.9 | `command_returns_before_send`, `one_child_at_a_time` | `crates/pernix-daemon/tests/bell.rs` |
| R2.9 | `hung_send_killed_at_15s` | `crates/pernix-orca/tests/bell.rs` |
| R2.10 | `only_bell_writes_to_orca` (`"check"` is a forbidden verb) | `crates/pernix-daemon/tests/nospawn.rs` |
| R3.1-R3.4, R3.6 | `outcome_ok`, `outcome_held`, `outcome_not_found`, `outcome_refused`, `outcome_garbage`, `outcome_exit_nonzero`, `outcome_orca_missing`, `held_found_anywhere_in_receipt` | `crates/pernix-orca/tests/bell.rs` |
| R3.3 | `not_found_not_resent_same_mailbox` | `crates/pernix-engine/tests/bell.rs` |
| R3.5 | `mailbox_change_rings_again` | `crates/pernix-engine/tests/bell.rs` |
| R4.1-R4.3 | `spacing_60s`, `rering_once_at_30min`, `two_ignored_sends_then_silence` | `crates/pernix-engine/tests/bell.rs` |
| R4.1, R1.7 | `spacing_60s_across_cycles`, `spacing_60s_across_restart` (review R1-F1) | `crates/pernix-engine/tests/bell.rs` |
| R3.3, R3.5, R4.3 | `mailbox_flap_bounded` (review R1-F2) | `crates/pernix-engine/tests/bell.rs` |
| R1.1, R1.5 | `post_marker_event_after_full_owed_rings` (review R2-F1) | `crates/pernix-engine/tests/bell.rs` |
| R4.2, R3.5 | `mailbox_flap_back_keeps_rering` (review R2-F3) | `crates/pernix-engine/tests/bell.rs` |
| R1.5, R4.1 | `fold_from_previous_cycle_ignored` (review R1-F3) | `crates/pernix-engine/tests/bell.rs` |
| R4.2, R4.3 | `fold_panic_waits_for_rering` (review R1-F4) | `crates/pernix-daemon/tests/bell.rs` |
| R4.4 | `ring_cost_1_8_32_keys` (figures in design.md "Cost" and section 5) | `crates/pernix-daemon/tests/bell_perf.rs` |
| R4.5 | `dispatch_offline_keys_alloc_free`, `owe_cycle_allocs` | `crates/pernix-engine/tests/watch_alloc.rs` |
| R4.5 | `ack_handler_counts` (N = 1, 8, 32 totals equal) | `crates/pernix-daemon/tests/watch_alloc.rs` |
| R5.1 | `drain_replays_like_rearm`, `drain_with_board_flags_sets_query`, `drain_json_lines` | `crates/pernix-cli/tests/watch.rs` |
| R5.2 | `drain_nothing_prints_caught_up` | `crates/pernix-cli/tests/watch.rs` |
| R5.2, R5.4 | `drain_caught_up_ack_batched` (review R1-F6) | `crates/pernix-cli/src/watch.rs` |
| R5.3 | `drain_marker_last_frame` | `crates/pernix-engine/tests/watch.rs` |
| R5.3 | `drain_stream_ends_after_marker` | `crates/pernix-daemon/tests/watch_stream.rs` |
| R5.4 | `drain_completes_cycle` | `crates/pernix-daemon/tests/bell.rs` |
| R5.5 | `drain_unreachable_exits_3`, `drain_eof_before_marker_exits_3`, `drain_protocol_mismatch_exits_4` | `crates/pernix-cli/tests/watch_loop.rs` |
| R5.6 | `drain_sigkill_repeats_same_identity` | `crates/pernix-cli/tests/watch.rs` |
| R5.7 | `drain_human_key` | `crates/pernix-cli/tests/watch.rs` |
| R5.8 | `drain_with_agy_is_usage` | `crates/pernix-cli/src/watch.rs` |
| R5.9 | `help_lists_drain` | `crates/pernix-cli/src/line.rs` |
| R6.1, R6.4 | existing suites green (section 5); changed tests in section 2.4 | `crates/pernix-engine/tests/watch.rs`, `crates/pernix-cli/tests/watch.rs`, `crates/pernix-cli/tests/watch_loop.rs`, `crates/pernix-daemon/tests/watch_stream.rs` |
| R6.2, R6.3 | `doorbell_marks_nothing_delivered`, `ignored_cycle_replays_on_next_drain` | `crates/pernix-daemon/tests/bell.rs` |
| R6.3 (addition b) | `views_independent_of_doorbell` | `crates/pernix-daemon/tests/bell.rs` |
| R6.5 | `agent_stream_allowed` | `crates/pernix-cli/tests/watch.rs` |
| R7.1 | `mail_flags_rejected` | `crates/pernix-cli/src/watch.rs` |
| R7.2 | `mail_params_bad_request` | `crates/pernix-api/src/watch.rs` |
| R7.2 | `watch_arm_with_mail_is_bad_request` | `crates/pernix-daemon/tests/auth.rs` |
| R7.3 | `old_mail_ops_ignored_and_dropped` | `crates/pernix-engine/tests/journal.rs` |
| R7.4 | orca-reader inbox tests unchanged (no diff to the inbox tests in `crates/pernix-orca/tests/`) | `crates/pernix-orca/tests/` |
| R7.5, R9.2 | `generated_types_additive` (with the PROTOCOL 3 allowlist), TS drift test; gate step `gen-ts` clean | `crates/pernix-model/tests/ts.rs` |
| R8.1 | S1 is shipped: `only_bell_writes_to_orca`, `ring_only_from_lane` | `crates/pernix-daemon/tests/nospawn.rs` |
| R8.2 | `engine_and_api_spawn_nothing`, `daemon_dependency_graph_excludes_writer`, `daemon_sources_never_name_worker_start` (unchanged), `daemon_sources_never_name_orca_writes` (amended) | `crates/pernix-daemon/tests/nospawn.rs` |
| R8.2 | `test_env_resolves_no_orca` (extended) | `crates/pernix-cli/tests/orca_tripwire.rs` |
| R8.3 | C1 `only_bell_writes_to_orca`; C2 `cli_args_are_reads_only` (`crates/pernix-orca/src/method.rs`), `argv_pinned`; C3 `argv_from_counts_and_mailbox_only`, `mailbox_refuses_other_grammar` (`crates/pernix-orca/src/bell.rs`), `bell_crate_links_no_model`; C4 `ring_only_from_lane`, `command_returns_before_send` | `crates/pernix-daemon/tests/nospawn.rs` and the files named |
| R8.4 | every `crates/pernix-orca/tests/bell.rs` test runs the fake-orca; `fake_cli_prints_logs_and_exits` (log carries `cwd=`) | `crates/pernix-orca/tests/bell.rs`, `crates/pernix-orca/tests/fake.rs` |
| R9.1 | `protocol_is_3` (renamed from `protocol_stays_2`) | `crates/pernix-api/src/lib.rs` |
| R9.1 | `stalled_body_through_the_binary` (stub literal `"protocol":3`), `drain_protocol_mismatch_exits_4` | `crates/pernix-cli/tests/commands.rs`, `crates/pernix-cli/tests/watch_loop.rs` |
| R9.3 | No test: no hand-written web file reads a changed type. Gate steps typecheck, lint, test and build pass (section 5, rows 19-22) | section 5 |
| R10.1 | No test: procedure. Every task ran with scratch HOME, scratch data dirs and the scrubbed env; the gate procedure is in section 5 | section 5 |
| R10.2 | `test_env_resolves_no_orca` | `crates/pernix-cli/tests/orca_tripwire.rs` |
| R10.2 | `daemon_harness_resolves_no_orca` (reworked for review R2-F2: runs on every host) | `crates/pernix-daemon/tests/bell.rs` |
| R10.3 | `every_fixture_is_sanitized` (now scans `fixtures/bell`) | `crates/pernix-orca/tests/fixtures.rs` |
| R10.4 | the rows above | – |
| R10.5 | No test: procedure (section 5: `timeout -k 30` on every step, `cargo clean -p` of every member, fresh scratch `CARGO_TARGET_DIR`) | section 5 |
| R10.6 | No test: manual cases MT-BELL-1..7 (section 4) | section 4 |
| R11.1, R11.2 | No test: this file | – |

## 2. Deviations

### 2.1 Rulings and design gate amendments

- **C5 / P4 R3.1 and DD9.** The orca-reader "read-only method table" is amended by one write outside the table: `crates/pernix-orca/src/bell.rs` spawns `orca orchestration send --from pernix … --json` through the reader's CLI spawner. The read `Method` table stays reads only (`cli_args_are_reads_only`).
- **C5 / proposal.** The sentence "Orca writes go through the `orca` CLI … in the caller's own process" is amended: pernixd writes one doorbell, from its `pernix-bell` lane thread, never from a request handler.
- **DA1.** A worker is inactive only when a field holds a `SETTLED` string or its terminal row is gone. Every other state is active and gets the bare handle. An unknown string is logged once per value per boot.
- **DA2.** The bell lane restarts after a panic with a 1 s backoff doubling to 60 s, reset after a completed ring. A panic in `ring` becomes `Failed(Panic)` on a live thread.
- **Q6.** No web grant was used. No hand-written `web/` file changed on this branch: `git diff --stat edb09c5..9b2d9e6 -- web` lists only the five `web/src/api/` files in 2.6.

### 2.2 Shipped differently from design.md

- **N1, task 1.** `crates/pernix-orca/src/lib.rs` makes the `cli` module `pub` so the api lane can build a `Cli`. The verifier noted `pub use cli::Cli` would be narrower.
- **Task 1, `run_argv`.** `Cli::run_argv` returns `Result<bool, …>` (the reader's success flag), not `Result<Range<usize>, ErrorKind>`. `run_argv` and the output buffer are `pub(crate)`.
- **Task 1, `ring` signature.** `pernix_orca::bell::ring(cli, &Ring, repos)` takes the snapshot's repo and worktree paths as a third argument for the DB4 repo-at-`/` guard.
- **N2, fix `0090934`.** An `ok` or held receipt with a non-zero exit is `Failed(exit)` (R3.4). Error envelopes keep their Orca code whatever the exit.
- **Task 2, `caughtUp`.** `WatchAck.caughtUp` is a required `boolean` in the generated TS (always sent by the CLI), not optional.
- **Task 2, clippy.** `#[allow(clippy::large_enum_variant)]` on `WatchLine`.
- **N4, task 2.** `pernix watch --drain` sends the last burst's ack and then a separate `caughtUp: true` ack POST. Design drain step 5 describes one ack carrying both.
- **N3.** The stale "watch mail DW7" doc comment on `orca_changed` in `crates/pernix-engine/src/orca.rs` now reads "doorbell mailbox refresh" (gate fix `83ac249`).
- **Task 3, signatures.** `Core::{bell_due, bell_job, fold_bell, bell_wake}` keep the design signatures. Orca up/down for the mailbox rule comes from `sync_matrix`.
- **Task 3, `bell_due`.** Returns `Millis(0)` when a closed stream was swept lazily, so the lane runs at once and the sweep owes the unacked events.
- **Task 4, R1.3 stream-close wake.** `crates/pernix-api/src/watch.rs` notifies `bell_wake` when a stream closes, so a key with unacked lines and no further events still rings. Test `stream_close_with_unacked_rings_without_other_events`.
- **Task 4, `Running::core()`.** A `#[doc(hidden)]` test hook on the running daemon for the daemon bell tests.
- **Task 4, C4 tripwire.** `ring_only_from_lane` scans every name and import path that reaches the send (`bell::ring`, `bell::cli`, `orca_ring`, glob and renamed imports, `bell_job`), not only the literal `bell::ring(`. It allows one serve site, `bell::orca_ring(&p.orca)` in `crates/pernix-api/src/lib.rs`, which builds the ring closure handed to the lane. A planted-handler self-test covers each form. The api `bell` module is private.

### 2.3 Grants beyond declared Files

| Task | Edit | Approval |
|---|---|---|
| 1 | Exact-log asserts adjusted for the fake-orca `cwd=` field: `crates/pernix-orca/tests/cli_spawn.rs` (`log` helper), `crates/pernix-orca/tests/fake.rs`, `crates/pernix-cli/tests/item_start.rs`, `crates/pernix-cli/tests/spec_materialize.rs` | C (journal 13:26) |
| 2 | `crates/pernix-model/tests/ts.rs` PROTOCOL 3 removal allowlist | C (journal 13:35) |
| 2 | Compile-forced edits: `crates/pernix-cli/src/run.rs`, `crates/pernix-model/tests/wire_roundtrip.rs`, `crates/pernix-engine/tests/liveness.rs`, `crates/pernix-daemon/tests/watch_alloc.rs` | C |
| 3 | Two `crates/pernix-engine/tests/liveness.rs` assertion changes under Q2 O1 | C (journal 14:01) |
| 4 | `crates/pernix-api/src/watch.rs` stream-close wake | C (journal 14:09) |
| 5 | rustfmt of `crates/pernix-cli/tests/watch.rs`, `watch_loop.rs`, `crates/pernix-engine/tests/watch.rs`, `crates/pernix-daemon/tests/watch_stream.rs`, `crates/pernix-model/tests/ts.rs`; N3 comment in `crates/pernix-engine/src/orca.rs` (`83ac249`) | C (msg_9a13d9f5daa1) |
| 5 | `#[cfg(unix)]` on three imports in `crates/pernix-daemon/tests/bell.rs` used only by the unix stream-close test (`7d22d6d`, G3) | task 4 declared file, gate rule |
| 5 | `held_found_anywhere_in_receipt` uses a fresh scratch per receipt (`9b2d9e6`, G4) | task 1 declared file, gate rule |
| 5 | `web/pnpm-lock.yaml` restored to `edb09c5` (`3bfbb65`, G6). It undoes my mistaken commit and adds no change against main | coordinator rule: never commit a lockfile change |

### 2.4 Changed or removed existing tests

Removed (R7 mail removal):

| Test | File | Why |
|---|---|---|
| `protocol_stays_2` | `crates/pernix-api/src/lib.rs` | renamed `protocol_is_3` (R9.1) |
| `ack_out_matches_the_wire_type` | `crates/pernix-cli/src/watch.rs` | compared the CLI ack with `WatchAck.mail`, which is gone |
| `mail_lines` | `crates/pernix-cli/src/line.rs` | the `mail` line formatter and `decode_mail` were removed (R7.1) |
| `help_carries_the_mail_note_and_line_forms` | `crates/pernix-cli/src/watch.rs` | mail note removed from `--help`; replaced by `help_lists_drain` |
| `help_prints_synopsis_tables_and_mail_note` | `crates/pernix-cli/tests/watch.rs` | same, through the binary |
| `mail_lines_by_mailbox_type_filter_once_per_id_and_gap` | `crates/pernix-cli/tests/watch.rs` | mail lines removed (R7.1, R7.2) |
| `watch_mail_line_allocations` | `crates/pernix-cli/tests/alloc.rs` | mail line formatting removed |
| `mail_mailboxes_filter_gap_once`, `pending_ttl_drop_reports_gap` | `crates/pernix-engine/tests/watch.rs` | daemon mail collection and `mail-gap` removed |
| `pending_cap_and_retention` | `crates/pernix-engine/tests/journal.rs` | `pend` op no longer folds (R7.3) |

Changed:

| Test | File | Why |
|---|---|---|
| `arm_query_parses_every_param`, `bad_values_name_the_field` | `crates/pernix-api/src/watch.rs` | `mail`/`types` params removed, `drain=1` added |
| `query_from_flags`, `usage_errors`, `usage_exits_2_before_connecting` | `crates/pernix-cli/src/watch.rs` | `--mail`/`--mail-types` removed, `--drain` added |
| `usage_errors_exit_2_before_connecting` | `crates/pernix-cli/tests/watch.rs` | same, through the binary |
| `state_lines` | `crates/pernix-cli/src/line.rs` | `mail-gap` state row replaced by `caught-up` |
| `json_lines_decode_to_watch_line` | `crates/pernix-cli/src/line.rs` | mail frame splice removed; `caught-up` state added and its exact JSON line asserted |
| `burst_coalesces_into_one_write_then_acks` | `crates/pernix-cli/tests/watch_loop.rs` | mail frame and ack `mail` field removed; asserts `caughtUp: false` |
| `stalled_body_through_the_binary` | `crates/pernix-cli/tests/commands.rs` | stub `/healthz` literal `"protocol":2` -> 3 |
| `worker_start_argv_from_matrix` | `crates/pernix-cli/tests/item_start.rs` | fake-orca log gained `\tcwd=` |
| `new_coords_created_in_topo_order` | `crates/pernix-cli/tests/spec_materialize.rs` | same |
| `fake_cli_prints_logs_and_exits` | `crates/pernix-orca/tests/fake.rs` | same, asserts the field |
| `log` helper | `crates/pernix-orca/tests/cli_spawn.rs` | strips the `cwd=` field |
| `argv_per_method` | `crates/pernix-orca/src/cli.rs` | argv built through `run_argv` |
| `every_fixture_is_sanitized` | `crates/pernix-orca/tests/fixtures.rs` | scans `fixtures/bell` (R10.3) |
| `human_watch_arm_with_mail_is_bad_request` -> `watch_arm_with_mail_is_bad_request` | `crates/pernix-daemon/tests/auth.rs` | renamed: an old CLI's `mail=1` arm (and `types=`) is now `bad-request` `query` for the human and for an agent (R7.2) |
| `ack_with_a_failing_claim_is_403`, `ack_of_another_agents_stream_is_404` | `crates/pernix-daemon/tests/auth.rs` | ack body without the removed `mail` member; status asserts unchanged |
| `ack_handler_counts` | `crates/pernix-daemon/tests/watch_alloc.rs` | ack body without `mail`, with `caughtUp` |
| `fold_every_op` | `crates/pernix-engine/tests/journal.rs` | `mail`/`pend`/`mack` ops no longer fold; new ops folded |
| `retention` | `crates/pernix-engine/tests/journal.rs` | `mack` ops and the `mail_done` retention assert removed; delivered retention unchanged |
| `crash_during_compaction` | `crates/pernix-engine/tests/journal.rs` | per-key `pending` mail assert removed (field gone); delivered sets still compared |
| `observations_write_nothing` | `crates/pernix-engine/tests/liveness.rs` | Q2 O1: a dead-worker notice now journals a `note` op |
| `attention_line_once_per_reason` | `crates/pernix-engine/tests/liveness.rs` | Q2 O1: notes are durable and replay; still once per reason |
| `arm_uses_request_publish`, `replay_boundary_each_once`, `ack_between_slices_drops_frame`, `merge_into_complete_item_delivered`, `unopened_slot_keeps_delivered`, `board_matches_at_event_time`, `moved_handle_closed_for_old_key`, `ack_only_from_own_key`, `failed_append_rewritten_at_next_write`, `joined_handle_owns_from_join`, `merge_into_complete_cost_new_only`, `dag_events_published_and_replayed`, `dag_lines_and_self_exclusion` | `crates/pernix-engine/tests/watch.rs` | signature only: `WatchArgs.mail` -> `drain`, `ack` without mail ids, `WatchAck.caught_up`; assertions on events unchanged |
| `generated_types_additive` | `crates/pernix-model/tests/ts.rs` | `MailView`, `mail-gap` removed; PROTOCOL 3 removal allowlist; `caught-up` tag |
| `watch_lines` | `crates/pernix-model/tests/wire_roundtrip.rs` | mail member gone, `caught-up` state added |
| `watch_lines_decode_from_str_with_escapes` | `crates/pernix-model/tests/wire_roundtrip.rs` | mail line and escaped mail-id ack cases removed; asserts an ack without `caughtUp` decodes as `false` |

Derivation: every `#[test]`/`#[tokio::test]` fn in each `.rs` file of `git diff edb09c5..9b2d9e6`, old body against new body with whitespace ignored. `glued_fragment_skipped` (`crates/pernix-engine/tests/journal.rs`) is unchanged: its body and doc line match `edb09c5`, and the diff hunk only names it as the context line above the `pending_cap_and_retention` removal. `open_token_exchange_one_use_and_expiry` (auth.rs) and `tags_match_serde` (ts.rs), listed here before rework 1, are unchanged and were removed from the table. `daemon_sources_never_name_orca_writes` and `test_env_resolves_no_orca` are tripwires (2.5).

### 2.5 Tripwire changes

- `crates/pernix-daemon/tests/nospawn.rs`:
  - `engine_and_api_spawn_nothing`, `daemon_dependency_graph_excludes_writer`, `daemon_sources_never_name_worker_start`: unchanged.
  - `daemon_sources_never_name_orca_writes`: amended. 16 quoted write verbs (`send`, `reply`, `ask`, `check`, `task-create`, `task-update`, `worker-start`, `worker-release`, `run-create`, `gate-resolve`, and the `terminal`/`worktree` write subcommands) join the strict rule, `pernix-orca` is strict except `src/bin/`, and `"send"` is allowed only in `crates/pernix-orca/src/bell.rs` (C2).
  - Added `only_bell_writes_to_orca` (C1, with a planted second `"send"` self-test), `bell_crate_links_no_model` (C3), `ring_only_from_lane` (C4, see 2.2).
- `crates/pernix-cli/tests/orca_tripwire.rs`: `test_env_resolves_no_orca` also asserts the daemon harness's Orca child env resolves no `orca` (R10.2).
- `crates/pernix-svc/tests/tripwire.rs`: unchanged.

### 2.6 Generated `web/src/api/` files

Regenerated: `WatchAck.ts`, `WatchLine.ts`, `WatchState.ts`, `index.ts`. Deleted: `MailView.ts`. New: none.

### 2.7 Tests renamed or moved against design.md

None against design.md: all 93 names cited there are at their design files. One existing test outside the design table was renamed: `human_watch_arm_with_mail_is_bad_request` -> `watch_arm_with_mail_is_bad_request` (2.4).

## 3. PROTOCOL 3 upgrade lines

- Old CLI (2) + new daemon (3): every command refuses at `/healthz`; `pernix watch` prints `pernix: protocol mismatch: daemon 3, cli 2` and exits 4.
- New CLI (3) + old daemon (2): `pernix watch` prints `pernix: protocol mismatch: daemon 2, cli 3` and exits 4. The release bootstrap installs CLI and daemon together.

## 4. Limits and manual cases

Limits (requirements L1-L7, design L8-L11, review round 1 L12):

- **L1.** Codex: every Orca wake ends in a sandbox approval prompt and later mail is held. Doorbells to Codex are sent and do not work until the sandbox allows `orca` and `pernix`.
- **L2.** Orca does not check `--from`. A release that enforces it stops every doorbell. Events stay safe and the daemon logs the refusal.
- **L3.** The real `recipient_delivery_held` receipt shape is unmeasured. Fixtures are synthetic and the held code is found anywhere in the receipt.
- **L4.** OpenCode and antigravity take the wake only at turn end.
- **L5.** Antigravity may prompt before running `orca`.
- **L6.** Chat agents and plain agent terminals are unverified recipients. A chat agent without `ORCA_TERMINAL_HANDLE` is a Human caller and has no key to ring.
- **L7.** Auto-watched agents that never armed a watch now get woken (no mute, by ruling).
- **L8.** A key that ignores both sends of a cycle hears nothing more until its mailbox changes or it drains or arms. Its events replay then.
- **L9.** A lane panic delays doorbells by its backoff (at most 60 s). A lane that panics on every step logs once per backoff period and never rings.
- **L10.** After a daemon restart an open cycle is `blind` and ends only by a completed drain, so one extra ring is possible.
- **L11.** A settled worker string that Orca adds later and `SETTLED` lacks counts as active, so such a worker could be rung until the string is added. Unknown strings are logged.
- **L12 (review R1-F5, not fixed).** A voluntary `pernix watch --drain` with no open cycle opens one when its stream ends. If the CLI's ack takes more than 2 s (slow stdout, large replay, paused shell), the key may get one doorbell for lines the agent is already reading. Q2 at-least-once otherwise; nothing is lost.

Manual cases (human only, never run by an agent):

- **MT-BELL-1** Real doorbell to a dispatched Claude worker: worker woken, `check` shows the mail from `pernix`, `pernix watch --drain` prints the missed line and `pernix: caught up`.
- **MT-BELL-2** Doorbell to a coordinator (`run:<id>`): coordinator woken, `check --run` shows the mail.
- **MT-BELL-3** Plain agent terminal (not worker, not coordinator) as bare-handle recipient.
- **MT-BELL-4** Chat-mode agent: does its env carry `ORCA_TERMINAL_HANDLE`, and does it receive?
- **MT-BELL-5** Real `recipient_delivery_held` receipt shape.
- **MT-BELL-6** Bare-handle mail to a live but finished worker: does Orca reopen it? The R2.4 guard stays either way.
- **MT-BELL-7** Real worker `dispatchStatus`, `outcome`, `terminalState`, `liveness` strings while working, finished, failed and stopped (confirms `SETTLED`).

## 5. Gate evidence

Cargo steps at head `9b2d9e6da91e9d5e30d353656d0c0d93f7713d9b`, run 2026-11-27 17:51-18:31 (+0200). Web steps 17-23 were rerun at `3bfbb65` (18:34, G6), which differs from `9b2d9e6` only in `web/pnpm-lock.yaml`, a file cargo does not read. macOS only. Nothing was pushed and no workflow ran. Only this closeout and the design.md amendment were committed after the gate.

**Method.** Scratch HOME and a fresh scratch `CARGO_TARGET_DIR`, both deleted afterwards. `CARGO_HOME` and `RUSTUP_HOME` pointed at the real toolchain stores, read only. `PATH` = cargo bin, node bin, `/usr/bin:/bin:/usr/sbin:/sbin`, and `command -v orca claude opencode agy` was empty. Every `ORCA_*` variable and `CLAUDE_CONFIG_DIR` was removed by an explicit `unset` line, then checked with `env | grep`. Every step ran under `timeout -k 30` (cargo test 3600 s, others 1800 s) and the whole run under `caffeinate -i -s`. Before each clippy block and each test block: `cargo clean -p` of all 10 members (`pernix-api`, `pernix-cli`, `pernix-daemon`, `pernix-engine`, `pernix-model`, `pernix-orca`, `pernix-rules`, `pernix-store`, `pernix-svc`, `xtask`), then the fake-orca, fake-gh and `pernix-cli --features fake` builds.

**Tools.** macOS 27.2 (Darwin 27.2.0 arm64, Apple M1 Pro), rustc and cargo 1.100.0, cargo-deny 0.20.2, node v22.18.0, pnpm 12.18.0 (cached corepack 11.3.0 launcher, self-switching per the `packageManager` pin).

| # | Command | rc | Duration | Counts / last line |
|---|---|---|---|---|
| 1 | `cargo fmt --all --check` | 0 | 2 s | no output |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 15 s | `Finished` |
| 3 | same `--all-features` | 0 | 16 s | `Finished` |
| 4 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 3 s | `Finished` |
| 5 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 1 s | `Finished` |
| 6 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 1 s | `Finished` |
| 7 | `cargo clippy --keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 16 s | `Finished` |
| 8 | same `--all-features` | 0 | 17 s | `Finished` |
| 9 | `cargo test --workspace --locked --no-fail-fast` | 0 | 750 s | 169 suites, 1815 passed, 0 failed, 5 ignored |
| 10 | `cargo test --workspace --all-features --locked --no-fail-fast` | 0 | 759 s | 170 suites, 1839 passed, 0 failed, 7 ignored |
| 11 | `cargo test -p pernix-orca --all-features --locked --no-fail-fast` | 0 | 24 s | 17 suites, 264 passed, 0 failed |
| 12 | `cargo deny --locked check advisories licenses bans` | 0 | 2 s | `advisories ok, bans ok, licenses ok` |
| 13 | both `deny-pure.toml` bans checks (`pernix-model`, `pernix-rules`) | 0 | 0 s | `bans ok` |
| 14 | `cargo test --release -p pernix-daemon --test bell_perf -- --nocapture` | 0 | 57 s, 36 s | figures in design.md "Cost" |
| 15 | `cargo test --release -p pernix-cli --test alloc --test perf -- --nocapture` | 0 | 205 s, 171 s | alloc 1 passed (1 ignored by design), perf 5 passed, plus 4 passed |
| 16 | `cargo test --release -p pernix-daemon --test watch_alloc --test watch_perf --test alloc --test perf -- --nocapture` | **101** | 58 s, 61 s | 3 binaries pass. `watch_perf::board_arm_holds_and_item_show_latency` fails: `max_hold 5.065084ms over 5ms`, rerun `5.204333ms` (G1) |
| 17 | `cargo xtask gen-ts && git diff --exit-code web/src/api` + no untracked | 0 | 2 s | clean |
| 18 | `pnpm -C web install --frozen-lockfile --offline` | **1** | 0 s | `Failed to resolve pnpm@12.18.0 in package mirror`: offline, the `packageManager` self-switch cannot resolve. Lockfile untouched (`git diff --exit-code web/pnpm-lock.yaml` rc 0). Steps 19-22 ran on the `web/node_modules` installed at the same locked versions in G2 (G6) |
| 19 | `pnpm -C web typecheck` | 0 | 3 s | `tsc`, no output |
| 20 | `pnpm -C web lint` | 0 | 1 s | `Checked 512 files … No fixes applied.` |
| 21 | `pnpm -C web test` | 0 | 2 s | 80 files, 1177 passed |
| 22 | `pnpm -C web build` | 0 | 1 s | entry 40 041 B (budget 40 960) |
| 23 | `git status --porcelain` | 0 | 0 s | clean |

Release steps 14-16 ran twice at `9b2d9e6`: the gate run and the one rerun the standards allow. Durations are listed in that order.

**Power.** The Mac was on AC power at 55 %, not charging, for the whole run. `pmset -g batt` read 55 % at every job boundary (cargo 17:51:25 -> 18:18:55, release 18:18:55 -> 18:25:40, web 18:25:40 -> 18:25:59, release rerun 18:26:13 -> 18:30:41, web rerun 18:34:31 -> 18:34:40).

### Findings

- **G1. Release `watch_perf` lock hold over its 5 ms cap under gate load. Not caused by this branch.** `board_arm_holds_and_item_show_latency` measured 5.07 ms and then 5.20 ms when it ran with the other release binaries at `9b2d9e6`. It passed at `7d22d6d` (4.26 ms), and `9b2d9e6` changed only a pernix-orca test. With the test run alone, 3 interleaved runs per head in the same scrubbed env gave base `edb09c5` 4.22, 4.30 and 4.19 ms against head 4.21, 4.26 and 4.20 ms. The branch adds no measurable hold, so the arm path has about 0.8 ms headroom on this host. Left for the coordinator: this test and cap are watch spec C2 and not in any task 1-4 file.
- **G2. pnpm network fetch in an earlier run (superseded).** At `7d22d6d`, `pnpm install --frozen-lockfile --offline` failed because the store had no `pnpm-12.18.0` tarball. pnpm 12 ignored `npm_config_store_dir` and used the scratch HOME store. The next step, `pnpm typecheck`, then ran pnpm's own pre-run install, which downloaded the locked packages from the registry into the scratch store. They passed its lockfile supply-chain check, and `web/pnpm-lock.yaml` stayed unchanged against HEAD. This broke the coordinator's no-network rule. It was not intended, and the coordinator should know about it. At `9b2d9e6` the offline install passed from that scratch store, but only against the lockfile rewritten in G6. The scratch store is deleted. `web/node_modules` (gitignored) now exists in this worktree because of that install.
- **G3. Fixed in `7d22d6d`.** Windows cross-clippy (both feature sets) exited 101 at `83ac249`. In `crates/pernix-daemon/tests/bell.rs`, `bytes::Bytes`, `http_body_util::{BodyExt, Empty}` and `hyper_util::rt::TokioIo` are used only by the `#[cfg(unix)]` test `stream_close_with_unacked_rings_without_other_events`, so they are unused on Windows. They are now `#[cfg(unix)]`.
- **G4. Fixed in `9b2d9e6`.** At `7d22d6d`, `cargo test --workspace --all-features` failed in `crates/pernix-orca/tests/bell.rs::held_found_anywhere_in_receipt` with `Failed(Exit)` for the second receipt. The same test passed in the plain and `-p pernix-orca` runs. The test copied fake-orca over the same just-executed path three times in one scratch dir, and an in-place rewrite of an executed binary can get the next exec killed on macOS. Each receipt now gets its own scratch dir. The test passed 5 isolated runs and every step of the final gate. The root cause is inferred and was not proven by reproduction.
- **G5. Gate script (environment).** The first release run failed `pernix-cli` `alloc`/`perf` with `fake-gh not built`, because the release fake binaries had not been built. The script now builds release fake-orca, fake-gh and `pernix-cli --features fake`, and the step passes.
- **G6. Lockfile committed by mistake, then restored.** My first `pnpm --version` probe in `web/` (run in the real HOME before the gate) self-switched pnpm and added `@pnpm/exe` 12.18.0 under `packageManagerDependencies` in `web/pnpm-lock.yaml`. My `git commit -a` for `7d22d6d` swept that change in. `3bfbb65` restores the file to `edb09c5`, so the branch carries no lockfile change against main. With the base lockfile, `pnpm install --offline` cannot resolve the pnpm self-switch (row 18), as in the spec-engine precedent. The web gate ran on the existing `node_modules`. The coordinator may want `7d22d6d` and `3bfbb65` squashed so history shows no lockfile change.
- Windows tests, Linux jobs, the web e2e and embed jobs were not run. Only the task's gate list was run.

## 6. Review round 1

Fixes for [review-r1.md](./review-r1.md), each with a test that failed before the fix and passes after it.

- **R1-F1 (blocking).** `Key.last_ring` records the key's last send in any cycle. `bell_job` sets it when a ring is taken, and `rang` sets it when the ring is folded. It survives `quiet` and restarts: a rewrite writes `{"op":"quiet","w":…,"at":<last send>}` before the key's cycle ops. An older doorbell daemon ignores the extra `at`. `due` now waits for `max(since + 2 s, last_ring + 60 s)`, so R4.1 holds across cycles. Tests: `spacing_60s_across_cycles`, `spacing_60s_across_restart`.
- **R1-F2.** `Bell.tried` lists each mailbox rung in the cycle, with its send count and a not-found mark. There are at most 4 mailboxes per cycle. `eligible` refuses a mailbox that already has 2 sends or a not-found answer, and refuses a fifth distinct mailbox. A flap therefore gives at most 2 sends per mailbox (R4.3), never resends to a not-found mailbox (R3.3), and still rings once on a real change (R3.5). A total cap alone cannot meet R3.3 once A→B→A happens. A rewrite writes each mailbox's sends, so the counts survive compaction and restart. Test: `mailbox_flap_bounded`.
- **R1-F3.** `BellJob` and `BellDone` carry the cycle start (`since`). `fold_bell` clears `inflight` and drops the `rang` when the key's `since` differs. The send still counts for R4.1, because `bell_job` set `last_ring`. Test: `fold_from_previous_cycle_ignored`.
- **R1-F4.** If a ring was taken but never folded (the fold panicked or the thread is gone), `bell_recover` counts it in memory as a rung-unknown send. The key then waits for its 30 min re-ring, and the re-ring goes out once. This is in memory only, so a restart forgets it, and it is charged to the open cycle. With this fix, L9's "never rings" does not apply to a fold that panics: the key rings once more, at the re-ring time. New seam: `Core::seam_panic_next_fold_bell`. Test: `fold_panic_waits_for_rering`.
- **R1-F5.** Not fixed, by coordinator ruling. Recorded as L12.
- **R1-F6.** The drain end now sends pending identities through `ack`'s batches under `ACK_MAX`, then posts `{events: [], caughtUp: true}`. If an identity is still unacked, the drain exits 3 instead of printing `caught up`. Test: `drain_caught_up_ack_batched`.

Changed existing tests: `crates/pernix-engine/tests/journal.rs::bell_ops_round_trip`. It no longer asserts that the rewrite has no `quiet`, because the rewrite now carries the last send. Key 1's rewritten count to `term_b` is 1, not 2, because counts are now per mailbox. The test also asserts the `tried` list and `last_ring`. The `Op::Quiet { w, at: None }` literals were updated in both `bell_history` and `bell_ops_round_trip`. Compile-forced edit outside the declared files, approved by the coordinator (msg_0ad6be492515): `crates/pernix-daemon/tests/bell_perf.rs`, the one `fold_bell` statement now passes `since: job.since` (rustfmt wraps it over 9 lines).

Release `bell_perf` after the fixes: the first run failed with a 32-key lock max of 4.67 ms (mean 203 µs) while the host load average was about 4. Two reruns passed, with 32-key lock max 278 µs and 120 µs and mean 54 µs and 50 µs, inside the design.md "Cost" figures.

## 7. Review round 2

Fixes for [review-r2.md](./review-r2.md). R2-F1 and R2-F3 each have a test that failed before the fix and passes after it.

- **R2-F1.** `Bell.over` (in memory) marks an `owed` overflow. A drain's `arm_finish` clears it after the stream's sent lines are owed, so any overflow from then on is post-marker. `caughtUp` sets `blind` to `over` instead of clearing it, and the new cycle it opens for post-marker events keeps `blind`. A post-marker event therefore always rings, and only a completed drain ends that cycle. Test: `post_marker_event_after_full_owed_rings`.
- **R2-F2.** `Daemon::new` asserts the fake `orca` is a file under the scratch root. `Daemon::opts` asserts every Opts it builds has `orca_cli` set under the scratch root. `assert_harness_resolves_no_orca` drops the `resolve_cli` equality, which passed vacuously on a Mac with `/Applications/Orca.app`. `daemon_harness_resolves_no_orca` now rings on every host through a `Cli` whose configured path is a missing scratch file: `not-found-exe`, `spawns == 0`, no fallback to the app bundle. Shown to fail by a temporary `orca_cli: None` in `Daemon::opts` (reverted). The `orca_tripwire.rs` comment is corrected. No real Orca CLI was run.
- **R2-F3.** `Watch::orca` sets `sends` from the `tried` count of the computed mailbox when it equals `to`, and to 0 otherwise. After A→B→A within the spacing, `due` again waits for the 30 min re-ring, so `eligible` does not refuse and the key does not park. `bell_job` still parks on any refusal: with `due` correct, a time-bound refusal no longer occurs on this path. Test: `mailbox_flap_back_keeps_rering`.

Changed existing tests: `crates/pernix-daemon/tests/bell.rs::daemon_harness_resolves_no_orca` (above). Not touched: `crates/pernix-daemon/tests/perf.rs` and `crates/pernix-daemon/tests/alloc.rs` build an engine `Config` with `orca_cli: None` for `Core` only, which runs no bell lane.

## 8. Gate fix: Linux bell.rs flake

Fix for [ci-evidence.md](./ci-evidence.md) F3. Reproduced in an `ubuntu:24.04` container (non-root `ci`, `CARGO_BUILD_JOBS=2`, a `git bundle` copy of the branch, no host env, credentials or sockets, rustup per `rust-toolchain.toml`). Before the fix, 2 of 5 isolated runs of `cargo test -p pernix-daemon --test bell --locked` passed. The failures matched F3: `bell.rs:227` twice and `bell.rs:108` once.

- **Lost wake in the bell lane (production bug).** `crates/pernix-api/src/bell.rs`: after any empty `bell_job` the lane set `idle`. A job can come back empty only because the ring is not due yet, for example after a wake from the owe's own `notify_one`. If the clock then passed the due time before the lane read it again, the lane waited for a wake that might never come, and the ring stayed unsent until some unrelated owe, fold or Orca change. In production this needs a delay between the empty job and the next due read that spans the due time. Under the test clock the window is wide. The lane now keeps the time of the empty job (`empty_at`) and waits for a wake only when the due time was already past at that job. The decision is the new pure `wait`. Test: `bell::tests::due_passed_after_empty_job_rings`, which failed before the fix (`None` for `Some(0ns)`). With only the test fixes below and this change reverted, 3 of 10 container runs passed, each failure a `settle` with no send.
- **Test race: CI round before the drain.** `ui_merge_ci_system_events_ring` moved the clock a minute before draining the CI item's events. That let the CI round record its `system` event before the drain, which acked it, so the later drain was empty (`bell.rs:227`). The test also counted the assignee `a1`'s ring as the watcher's. It now drains before the clock moves and waits for the watcher's own second ring (`settle_by`).
- **Test race: fold after a clock move.** `settle` and `until_sends` returned when fake-orca logged the send, before the lane folded it. A clock move in between stamped the fold's `rang` at the moved time and pushed the re-ring 30 min later (`ignored_cycle_replays_on_next_drain`, `bell.rs:86`, 1 of 10 macOS runs). Both now also wait until no key is `inflight`. `command_returns_before_send` and `one_child_at_a_time` measure from the child's start, so they use the new `ring`, which does not wait for the fold.

After the fix: 10 of 10 isolated runs in the container and 10 of 10 on macOS. One container batch of 10 on the same code passed 6 of 10, each failure a first `ring` with no send (`one_child_at_a_time`, `command_returns_before_send`, `drain_completes_cycle`). That was not reproduced in the next 70 container runs (40 with a state dump on that panic, 30 plain), so the cause is not known. `cargo test --workspace --locked --no-fail-fast`: container 169 suites, 1825 passed, 0 failed, 4 ignored; macOS 169 suites, 1824 passed, 0 failed, 5 ignored. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` and `cargo fmt --all --check` exit 0 on macOS.

**Mitigation for the unexplained batch (PR #31 review B1).** The 6-of-10 batch above stays unexplained and on record. Its symptom, a first ring with no send, is what a lane sleeping with no timeout while a ring is owed would show, and the lane still had that state: `wait` returned `None` when the due time was past and the last job came back empty. Any missed wake of that class (clock read order, a gate that opens with no notify, a lost `Notify`) would leave the agent unrung until some unrelated event. The lane now never sleeps unbounded while a due time exists. In that state it asks again after 1 s, and with no due time it still sleeps until a wake (design.md, record-only note). The state logs one line per reason per 60 s of the lane clock, naming why `bell_job` returned nothing (`spacing`, `in flight`, `not eligible` or `other`, from `Watch::bell_idle`) and the key `w<n>`, so the unknown cause shows in the field. Tests, each failing before the change: `bell::tests::due_passed_after_empty_job_rings` (`None` for `Some(1s)`), and `crates/pernix-daemon/tests/bell.rs::owed_ring_behind_empty_job_needs_no_wake`, which mutes `bell_wake` and skips one ready job through the engine `seams` feature (`Watch::{mute_wake, skip_job}`) and requires the send within 2 s of the empty job (before: no send in 2 s). `bell::tests::stuck_log_once_per_reason_per_minute` covers the rate limit. Evidence at `d4f82ea` ([ci-evidence.md](./ci-evidence.md) section 1): the `bell.rs` loop passed 100 of 100 runs in the Linux container (1500 tests) and 30 of 30 on macOS (450 tests), each run with one stuck-lane line, the seam test's own. Every cargo step passed on both hosts except the Linux release `clap_parse_time`, which is over its ceiling at `a2f9c82` too (F4).
