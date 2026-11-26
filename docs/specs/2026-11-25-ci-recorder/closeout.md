Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen); where they differ, this file and [amendments.md](./amendments.md) describe what shipped.

# Closeout: 2026-11-25-ci-recorder

Spec branch head at closeout: 187eb12 (tasks 1-11 merged). Sources: tasks.md "Closes" lines, design "Testing Strategy", [journal.md](./journal.md), amendments A1-A3, task commit bodies.

## 1. Requirement to test (merge gate)

Every test name confirmed with `grep -n 'fn <test>' <file>` at 187eb12. One test per row; a criterion with several tests has several rows. A row without a test gives the reason. No criterion is without a test or a reason.

| Req | Test | File | Task |
|---|---|---|---|
| R1.1 | `eligible_only_open_pr_own_login_github_remote` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R1.2 | `ineligible_branches_never_polled` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R1.2 | `round_none_when_only_non_github_due` | `crates/pernix-engine/src/ci/rec.rs` | 5 |
| R1.3 | `first_poll_15s_after_eligible_or_new_head` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R1.3 | `ci_targets_follow_roots_and_logins` | `crates/pernix-engine/tests/core.rs` | 7 |
| R1.4 | `stops_polling_after_ineligible` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R1.5 | `closed_pr_not_polled_again_until_new_head` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R1.5 | `decide_closed_merged_stop` | `crates/pernix-engine/src/ci/map.rs` | 5 |
| R1.6 | No test (structural). `Recorder::note` has two callers in `crates/pernix-engine/src/core.rs`: `Core::note_ci`, called only from derive sites (`rederive`, the rescan re-note, and the post-write derive), and the rescan prune, which calls `recorder.note(id, None, ..)` to drop targets for items gone from the index. No tick or scheduler path calls it. | - | 7 |
| R2.1 | `token_read_uses_login_user_flag` | `crates/pernix-store/tests/gh_cli.rs` | 6 |
| R2.2 | `token_only_in_query_child_env` | `crates/pernix-store/tests/gh_cli.rs` | 6 |
| R2.2 | `token_absent_from_log_status_history` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R2.3 | `gh_child_env_and_stdin` | `crates/pernix-store/tests/gh_cli.rs` | 6 |
| R2.4 | `two_spawns_per_round` | `crates/pernix-store/tests/gh_cli.rs` | 6 |
| R2.4 | `query_golden_body_one_request_many_items` | `crates/pernix-engine/src/ci/map.rs` | 5 |
| R2.5 | `query_carries_only_owner_repo_number_oid` | `crates/pernix-engine/src/ci/map.rs` | 5 |
| R2.6 | `parse_bad_output` | `crates/pernix-engine/src/ci/map.rs` | 5 |
| R2.6 | `malformed_output_is_status_not_panic` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R3.1 | `records_ci_checks_run_url_as_system` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R3.2 | `decide_head_mismatch_records_pending` | `crates/pernix-engine/src/ci/map.rs` | 5 |
| R3.2 | `head_mismatch_clears_stale_green` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R3.3 | `equal_poll_writes_nothing` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R3.4 | `fold_refused_record_dropped` | `crates/pernix-engine/tests/core.rs` | 7 |
| R3.5 | `recorded_ci_served_and_watcher_woken` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R3.6 | `shape_truncates_drops_bad_urls_caps_64` | `crates/pernix-engine/src/ci/map.rs` | 5 |
| R3.7 | `fresh_idem_key_per_record` | `crates/pernix-engine/tests/core.rs` | 7 |
| R4.1 | `due_none_when_empty` | `crates/pernix-engine/src/ci/rec.rs` | 5 |
| R4.1 | `idle_24h_no_calls_no_due` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R4.1 | `ci_due_allocates_nothing` | `crates/pernix-daemon/tests/alloc.rs` | 11 |
| R4.1 | `unchanged_orca_steps_and_healthz_allocate_nothing` (unchanged) | `crates/pernix-daemon/tests/alloc.rs` | 11 |
| R4.2 | `cadence_fast_slow_shared_round` | `crates/pernix-engine/src/ci/rec.rs` | 5 |
| R4.2 | `fast_after_early_red_while_running` | `crates/pernix-engine/src/ci/rec.rs` | 5 |
| R4.3 | `backoff_ladder_and_reset` | `crates/pernix-engine/src/ci/rec.rs` | 5 |
| R4.4 | `rate_limit_waits_until_reset` | `crates/pernix-engine/src/ci/rec.rs` | 5 |
| R4.5 | `low_remaining_slows_x4` | `crates/pernix-engine/src/ci/rec.rs` | 5 |
| R4.6 | `startup_jitter_window` | `crates/pernix-engine/src/ci/rec.rs` | 5 |
| R4.7 | `cadence_driven_by_test_clock` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R5.1 | `gh_hang_blocks_nothing_and_stop_reaps` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R5.2 | `system_status_ci_rows` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R5.2 | `gh_missing_status` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R5.2 | `auth_failed_status` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R5.3 | `system_ci_suffix_and_json` | `crates/pernix-cli/tests/system.rs` | 9 |
| R5.4 | `ci_log_once_per_state_change` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R5.5 | `failures_write_nothing` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R5.6 | `failures_write_nothing` | `crates/pernix-engine/tests/ci.rs` | 8 |
| R6.1 | `http_pr_data_runs_no_gh` | `crates/pernix-daemon/tests/pr_data.rs` | 2, 9 |
| R6.1 | `http_pr_data_child` | `crates/pernix-daemon/tests/pr_data.rs` | 9 |
| R6.2 | `gh_hang_blocks_nothing_and_stop_reaps` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R6.2 | `no_route_or_command_triggers_recorder` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R6.3 | No test (record-only). Section 4 of this file carries the amendment text. | - | 12 |
| R6.4 | `http_pr_data_child` (`PATH` stub marker absent, then fake-gh log shows only recorder calls) | `crates/pernix-daemon/tests/pr_data.rs` | 9 |
| R7.1 | `http_pr_data_child` (human and agent `record-ci` -> 403 `actor-not-allowed`, item unchanged) | `crates/pernix-daemon/tests/pr_data.rs` | 9 |
| R7.1 | `no_route_or_command_triggers_recorder` (same over UI and CLI listeners) | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R7.2 | No test (diff). `git diff main..187eb12 -- crates/pernix-rules/src/roles.rs` is empty. The only `pernix-rules` change makes `check_url` and `MAX_CHECKS` public (`pr.rs`, `lib.rs`). | - | 3 |
| R7.3 | `no_route_or_command_triggers_recorder` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R8.1 | `ci_status_wire_additive` | `crates/pernix-model/tests/wire_roundtrip.rs` | 4 |
| R8.2 | `no_drift` | `crates/pernix-model/tests/ts.rs` | 4, 11 |
| R8.3 | No test of its own (CI). Web typecheck, lint, unit, build and e2e run in CI. No hand-written `web/` file changed: `git diff main..187eb12 -- web` touches only generated `web/src/api/{CiRecState,CiStatusView,RepoRow,index}.ts` (2 new files). | - | 4 |
| R8.4 | `protocol_stays_2` | `crates/pernix-api/src/lib.rs` | 4 |
| R8.5 | `records_ci_checks_run_url_as_system` (records through the existing `pr-ci` op). No store format change: the store diff adds `child.rs`, `gh.rs`, `bin/fake-gh.rs`, `parse_utc_seconds` and moves `git.rs` spawn code. No item file code changed. | `crates/pernix-engine/tests/ci.rs` | 8 |
| R8.6 | No test (diff). `git diff main..187eb12 -- Cargo.toml Cargo.lock` is empty. `crates/pernix-store/Cargo.toml` only adds the `fake-gh` `[[bin]]` under the existing `fake` feature. No new crate. | - | 6 |
| R9.1 | `purge_refusals` | `crates/pernix-daemon/tests/svc_uninstall.rs` | 1 |
| R9.2 | `purge_refusals` (product unchanged: `git diff main..187eb12 -- crates/pernix-svc crates/pernix-cli/src/svc.rs` is empty) | `crates/pernix-daemon/tests/svc_uninstall.rs` | 1 |
| R9.3 | No test (evidence). Root red-first run recorded in the PR verdict ask from the local ubuntu:24.04 container. Section 6. | - | 1 |
| R10.1 | `http_pr_data_runs_no_gh` (stub runs through `support::exe::run_fresh`) | `crates/pernix-daemon/tests/pr_data.rs` | 2 |
| R10.2 | `run_fresh_retries_busy_exe` (Linux only; never run on the macOS dev host, see section 6) | `crates/pernix-daemon/tests/exe_fresh.rs` | 2 |
| R10.3 | `gh_never_resolved_from_path` (support `fake_gh_exe` returns the cargo-built binary, run in place, never copied) | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R11.1 | No test of its own (rule). Every task carried the binding safety block. Service tripwire tests stay green: `executor_is_only_spawner` (`crates/pernix-svc/tests/tripwire.rs`), `binary_refuses_real_managers` (`crates/pernix-cli/tests/svc_tripwire.rs`). | - | all |
| R11.2 | `gh_never_resolved_from_path` | `crates/pernix-daemon/tests/ci_recorder.rs` | 9 |
| R11.2 | `gh_explicit_path_never_reads_path` | `crates/pernix-store/tests/gh_cli.rs` | 6 |
| R11.3 | No test of its own (list). Each listed case has its row above: R1.x, D4 `state_of_table`, R3.2, R3.3, R4.2-R4.4, R4.5, R1.5, R3.4, R4.1. | - | 5, 8 |
| R11.4 | No test of its own (list). Each listed case has its row above: R2.2, R5.1, R2.6, R5.2, R5.3, plus `gh_missing_status` and `auth_failed_status`. | - | 9 |
| R11.5 | No test (fixtures). Committed responses are synthetic: `crates/pernix-engine/tests/fixtures/gh/*.json`, `crates/pernix-daemon/tests/fixtures/gh/*`. Owner `o`, repo `r`, logins `alpha`/`beta`, token `fake-token-1`. | - | 5, 9 |
| R11.6 | No test (gate procedure). Each task's gate list ran with `timeout`, the shared target dir and `cargo clean -p` per member. | - | all |
| R11.7 | No test (manual, human only). `docs/test-cases/product/MT-CI-1-keychain-token-read.md`, `MT-CI-2-real-graphql-shape.md`, `MT-CI-3-footprint.md`. | - | 11 |
| D4 | `state_of_table` | `crates/pernix-engine/src/ci/map.rs` | 5 |
| DS5 | `round_caps_50_one_flight` | `crates/pernix-engine/src/ci/rec.rs` | 5 |
| A1 | `decide_triggers_a_b_c` | `crates/pernix-engine/src/ci/map.rs` | 5 |
| A1 | `decide_running_progress_is_same` | `crates/pernix-engine/src/ci/map.rs` | 5 |
| A1 | `decide_final_list_once` | `crates/pernix-engine/src/ci/map.rs` | 5 |
| A1 | `ci_run_record_count_bound` | `crates/pernix-engine/tests/ci.rs` | 8 |
| A2 | `token_stall_backoff_doubles_to_6h_reset_on_token_ok` | `crates/pernix-engine/src/ci/rec.rs` | 5 |
| A2 | `token_read_timeout_is_token_stall` | `crates/pernix-store/tests/gh_cli.rs` | 6 |
| A3 (Q1) | `aggregate_zero_checks` | `crates/pernix-engine/tests/ci_aggregate.rs` | 10 |
| A3 (Q1) | `zero_checks_green_after_10_min_from_first_zero_seen` | `crates/pernix-engine/src/ci/rec.rs` | 10 |
| A3 (Q2) | `aggregate_counts_per_q2` | `crates/pernix-engine/tests/ci_aggregate.rs` | 10 |
| A3 | `aggregate_fail_running_pass_order` | `crates/pernix-engine/tests/ci_aggregate.rs` | 10 |
| Billing | `billing_all_fail_is_red_not_merge_ready` (every job `failure`/`startup_failure` -> `red(own)`, `merge_ready` = `CiNotGreen`, no `MergePermission` flag) | `crates/pernix-engine/tests/ci.rs` | 8 |

## 2. Human notice

**RK1 residual (accepted, foreman ruling msg_657ea138764a).** On macOS, if the login keychain is locked, the recorder's `gh auth token` read may cause macOS to show a keychain unlock dialog. The daemon never runs `security`, `gh auth login/refresh/switch` or any keychain call itself, and `gh` runs with no TTY and `GH_PROMPT_DISABLED=1`, but no setting prevents the OS dialog. A token read that does not finish in 10 s is killed and counted as a stalled read. Stalled reads wait 30 min, doubling to a 6 h cap (30, 60, 120, 240, 360, 360 ... min), and reset only after a successful token read. A locked keychain therefore gets at most 7 read attempts in its first 24 h and 4 per day after. This is the same exposure as the store's push and fetch, which read the same keychain entry through the `gh auth git-credential` helper. Linux behaves the same with a locked Secret Service collection. Windows Credential Manager does not prompt. MT-CI-1 is the human's observation of this.

**Behaviour changes.**
- **BC1.** CI is now recorded. `green` raises `WaitingForeman/PrVerdict` (verdict pending) and `WaitingHuman/MergePermission` (approved, no Auto Merge, no grant). `merge_ready` reports `CiGreen` passing or `CiNotGreen` from real data.
- **BC2.** Each record writes a `pr-ci` history line (actor `system`), commits, pushes and wakes watchers. Records happen only on an aggregate change, a newly failing job, or the final list (A1): about 1-3 per CI run per item.
- **BC3.** When the PR head on GitHub differs from `item.head`, the recorder records `pending` with no checks for `item.head`, so a stale green is cleared.

**Q1/Q2 as implemented (A3, human ruling).**
- Q1 (b). A PR head with zero checks records `pending` until 10 min have passed since the recorder first saw that head with zero checks, then `green`. If a check appears later, `ci` follows it. The first-seen time is recorder memory, so a daemon restart starts the 10 min again.
- Q2 (a). Every check on the head counts. One failing check means red. No branch-protection read.
- Billing case. When GitHub refuses every job for account reasons (as for this repo's macOS jobs), the jobs report `failure` or `startup_failure`, so `ci` is `red(own)`. No item merges through the board until billing is fixed. The human accepted this. The red cause shows `own` although it is account/infra (FU3).

## 3. Shipped differently from design

From verifier reports and coordinator decisions.

- **Task 6 (coordinator decision).** `gh` process code (round, classification, DS3 env) and the `fake-gh` bin live in `pernix-store`: `crates/pernix-store/src/gh.rs`, `crates/pernix-store/src/bin/fake-gh.rs`, tests in `crates/pernix-store/tests/gh_cli.rs`. This keeps the no-spawn tripwire (engine-api R12.8, `crates/pernix-daemon/tests/nospawn.rs`) whole. `crates/pernix-engine/src/ci/gh.rs` is a thin adapter. Build with `cargo build -p pernix-store --features fake --bin fake-gh`. tasks.md gate lines naming `cargo build -p pernix-engine --features fake --bin fake-gh` are stale (record-only).
- **Task 6 nits.** The token buffer is zeroed after the query child exits, not right after spawn. Every `child::run` io error maps to `GhMissing`. `retry-after` is not read (`gh api` prints no headers): rate limits come from the GraphQL `RATE_LIMITED` body.
- **Task 5.** Responses are parsed via `serde_json::Value`, not borrowed structs. `shape` takes `now`. `Scripted` sits under the existing `seams` feature. `Fail::Auth` (HTTP 401) does not reset token stalls.
- **Task 7.** `ci_target` lives in `core.rs` (design: `ci::target`), with the `live_pr` check reimplemented inline. R1.6: only derive sites (`rederive`, `after_write`, rescan) call `note`.
- **Task 9.** CI folds arrive on a separate `ci_done` channel. The per-repo state-change log line is emitted from `crates/pernix-api/src/lib.rs`. The stop bound in the hang test is 4 s.
- **Task 10.** `AggCtx.head_seen` is renamed `zero_since`, measured from the first zero-check observation (A3).

## 4. Amendment of api-gaps NG4 and R3.7 (record-only, R6.3)

Recorded here; [api-gaps requirements](../2026-11-23-api-gaps/requirements.md) is not edited.

- api-gaps **NG4** now reads: "Daemon network calls for PR data, except the CI recorder (spec 2026-11-25-ci-recorder). Agents never record CI."
- api-gaps **R3.7** now reads: "serving PR data and client `record-ci` run no `gh` and no network call".

## 5. Quiet-machine recheck (task 11)

`unchanged_orca_steps_and_healthz_allocate_nothing` passed run alone at load average 5.4: 0 allocs / 0 reallocs for Orca steps, 0 / 0 for healthz. `ci_due_allocates_nothing`: 0 / 0 with and without an eligible item. `gen-ts` left `web/` clean.

## 6. R9 and R10 red-first evidence (tasks 1, 2)

- **R9 (task 1, 58325d0).** No root run was available to the worker (macOS host, uid 501, no sudo). The fixed test passes as non-root.
- **R10 (task 2, 63f7e7d).** No Linux run was available to the worker. `run_fresh_retries_busy_exe` is `#[cfg(target_os = "linux")]` and compiles to nothing on macOS.
- Root and Linux red-first evidence and the full workspace gate: recorded in the PR verdict ask from the local ubuntu:24.04 container and macOS runs.

## 7. Follow-ups

- **FU1.** `RecordConflict` from the same query (`mergeable: CONFLICTING`).
- **FU2.** `RecordMerged` and closed-unmerged handling from PR `state`. Until then no item reaches Done through the board.
- **FU3.** Red cause `infra` / `flake` reclassification (role change). Billing-refused jobs show as `own`.
- **FU4.** Web: render recorder status on screen 12 (Q3 (a): repo row detail, banner for `auth-failed` / `gh-missing`).

Architecture: [docs/architecture/ci-recorder.md](../../architecture/ci-recorder.md).
