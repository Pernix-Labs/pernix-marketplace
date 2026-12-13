# Timing-dependent tests: audit (2026-12-01)

Human direction, 2026-12-01: "why do we have tests that depend on timing? are they needed? the 120s test adds a flat 120s on each CI and test run... that sounds like a lot. please see if they are really needed, if they actually give a high value signal. if not just remove the test".

Scope: every Rust and web test whose pass or fail depends on wall-clock time, sleeps, timeouts, scheduling order, CPU speed or a performance measurement. Read-only audit. Nothing is removed by this document.

## Sources

- CI: last green `main` run 46554998000 (head `aec5d4a4`, 2026-12-01 01:38-02:50 UTC), job logs of `cargo` and `web` on ubuntu-24.04, macos-15, windows-2025.
- Random failures: every failed Build pipeline job since 2026-11-30 (150 failed jobs across 35 runs and their re-run attempts; 60 have logs, 90 return `BlobNotFound`). Failures caused by work in progress on `spec-windows-green` (Windows DACL, `e2e-daemon` smoke, `check-size` path separators) are excluded as not random.
- Local: Apple M1 Pro, 10 cores, debug build. `cargo test --workspace --locked` with `--report-time` (per-test time), `pnpm test` (vitest JSON), `pnpm run e2e` (Playwright JSON reporter).
- CI prints no per-test time: cargo prints one `finished in` per test binary, and the CI Playwright run uses the dot reporter. CI columns below are per test binary (Rust) or per project (web), for one run of that binary. Every Rust binary runs twice per cargo job (see F1). `-` means the binary does not run on that OS (unix-only or macOS/Linux-only).

## Verdict key

- KEEP: high-value signal, deterministic or bounded loosely enough that only a hang fails it.
- REWORK: valuable, but should not depend on timing. The row says how.
- MOVE: valuable only as a measurement. Run it in the nightly workflow or a non-blocking job, not on every pull request.
- REMOVE: low signal or duplicate.

Budgets in approved docs (B1-B16, K18 allocations, footprint) are product requirements. A test guarding one is MOVE or REWORK, never REMOVE, unless another test guards the same budget.

## F. Findings

- F1. The cargo job runs the whole workspace twice. `cargo test --workspace --locked` (2168 tests) and `cargo test --workspace --all-features --locked` (2196 tests) run the same binaries. Dev-dependencies already turn on `seams` and `fake` in the first run (`crates/pernix-daemon/Cargo.toml:29`, `crates/pernix-cli/Cargo.toml:46-48`, `crates/pernix-engine/Cargo.toml:27`), so `--all-features` adds only the `ts` and `record` features (28 tests). The first run is a strict subset of the second. It costs 34.0 min on Windows, 19.6 min on macOS, 10.5 min on Linux per pipeline run. `cargo test -p pernix-orca --all-features` (0.3-0.6 min) is also a subset.
- F2. Windows cargo, 71.5 min: 2 x (5.3 min build + 28.1 min tests) in the two workspace test steps, 0.6 + 0.6 min in the soak and orca steps, 1.7 min of clippy, the rest setup and cache. Tests, not builds, take the time: 56 of 71 minutes. Windows runs each test binary 3-30x slower than Linux (process spawn, file system, git). The biggest Windows binaries, per run: `pernix-daemon tests/alloc.rs` 164.6 s, `pernix-store tests/d1.rs` 160.2 s, `pernix-daemon tests/events.rs` 86.8 s, `pernix-daemon tests/perf.rs` 83.3 s, `pernix-cli tests/alloc.rs` 76.6 s, `pernix-cli tests/migrate.rs` 72.7 s, `pernix-store tests/sync.rs` 59.9 s, `pernix-cli tests/watch.rs` 50.0 s, `pernix-daemon tests/watch_perf.rs` 35.9 s, `pernix-daemon tests/watch_stream.rs` 35.6 s. Those ten are 15.8 of the 28.1 minutes.
- F3. Real sleeps on every pull request: 65 s in `crates/pernix-cli/tests/perf.rs:327`, 62 s in `crates/pernix-cli/tests/alloc.rs:432`, 30 s (`STALL`) in `crates/pernix-daemon/tests/watch_stream.rs:114`, 10-15 s product bounds in the `svc_ops` and `svc_cli` tests, 40 s short soak run three times per macOS and Linux job (`crates/pernix-daemon/tests/soak.rs:47`). Because each binary runs twice, the first two cost about 4 min of wall time per macOS or Linux cargo job.
- F4. The "120 s" B8 tests do not wait 120 s. `web/e2e/budget.spec.ts:85` and its 8 siblings install Playwright's page clock and advance it in 10 s steps (`web/e2e/clock.ts:9`). Each takes 0.3-0.7 s of real time locally, 3.9 s for all nine. They failed 3 times on Windows before PR #49 fixed `advance()`; no failure since.
- F5. Every pull request runs the Build pipeline twice: `on: [push, pull_request]` (`.github/workflows/build.yml:2`) starts one run for the branch push and one for the pull request.
- F6. `.github/workflows/nightly.yml` is manual dispatch only ("while GitHub refuses jobs"). Anything moved there runs only when someone dispatches it until a `schedule:` is added.
- F7. The vitest suite (1417 tests, 2.7 s of test time locally, 6-10 s per CI job) uses fake timers and has no random failure. Nothing to change.

## T. Rust tests that depend on time

| ID | Test | Guards | Clock | Local | CI binary lin / mac / win | Random failures | Verdict |
|---|---|---|---|---|---|---|---|
| T1 | `crates/pernix-cli/tests/perf.rs:327` `watch_idle_cpu_rss_latency_and_replay` | watch P7 idle CPU, RSS, event latency (`2026-11-22-watch`, R11.4 measurement) | real, 5 s + 60 s sleep | 78.2 s | 72.3 / 81.0 / - | none | MOVE: a measurement in a debug build with 10x ceilings; 65 s of sleep on every run. Nightly release run applies the real ceilings. |
| T2 | `crates/pernix-cli/tests/perf.rs:131` `budgets` | CLI Budgets table (`2026-11-22-cli` R16, K18), median of 50 spawns, 10x debug | real | 3.1 s | in T1 binary; win 11.8 | none | MOVE: measurement only, same reason as T1. |
| T3 | `crates/pernix-cli/tests/perf.rs:235` `clap_parse_time` | `2026-11-22-cli` K18 parse cost | real | 0.6 s | in T1 binary | none | MOVE: measurement only. |
| T4 | `crates/pernix-cli/tests/alloc.rs:377` `watch_event_and_idle_allocations` | K18 allocations of `pernix watch` decode (`2026-11-21-engine-api` K18) | real: 62 s sleep for one 60 s keepalive | 66.8 s | 65.8 / 69.2 / 76.6 | none | REWORK: the event part counts allocations and stays. Split the 62 s idle part into its own test and MOVE it to nightly now; follow-up: inject the watch keepalive interval so the idle part runs in about 1 s on pull requests. |
| T5 | `crates/pernix-cli/tests/login.rs:233` `slow_gh_outlasts_the_request_timeout` | `--timeout` covers daemon I/O only (`2026-11-17-store` DC6) | real: fake gh 1.5 s vs `--timeout 1` | 4.7 s | 3.8 / 8.1 / 11.9 | 3 (Windows, "no answer within 1s") | REWORK: in open PR #48 (sizes the request budget for real daemon work). Not touched here. |
| T6 | `crates/pernix-cli/tests/watch_loop.rs:553` `drain_unreachable_exits_3` | doorbell R5.5 no backoff | real, < 2 s | 1.0 s | 19.8 / 26.0 / - | none | KEEP: the bound only separates "exit now" from a multi-second backoff. |
| T7 | `crates/pernix-cli/tests/watch_loop.rs:910` `sigterm_during_agy_flush_exits_143_within_3_s` | watch F9 stop signal | real, < 3 s | 19.1 s | in T6 binary | none | KEEP: bound is the requirement; never failed. |
| T8 | `crates/pernix-cli/tests/spec_materialize.rs:407`, `crates/pernix-cli/tests/item_start.rs:173` `child_env_inherited_and_timeout` | spec-engine and assignee-start child timeout | real, fake child outlives a short timeout, < 4 s | 2.5 s each | 2.4 / 10.0 / 20.7 | none | KEEP: checks the kill, bound is loose. |
| T9 | `crates/pernix-cli/tests/spec_materialize.rs:274` `dry_run_writes_nothing` | spec-engine R5.8 | none in the test body (default CLI timeout only) | 2.2 s | in T8 binary | in today's known list; no failing log among the 60 available | KEEP: the test does not measure time; if it fails again, read the log before blaming timing. |
| T10 | `crates/pernix-daemon/tests/perf.rs:172` `budgets_over_300_items` | Performance table (`2026-11-21-engine-api` Requirement 16, K18), 10x debug ceilings | real | 32.7 s | 23.5 / 36.3 / 83.3 | none | MOVE: measurement; 83 s per run on Windows. Nightly release run applies the real ceilings. |
| T11 | `crates/pernix-daemon/tests/bell_perf.rs:252` `ring_cost_1_8_32_keys` | doorbell "Cost" (`2026-11-27-watch-doorbell` R4.4): lock per ring <= 1 ms release, 10 ms debug; `bell_due` allocates nothing | real | 3.0 s | 0.6 / 3.7 / 6.2 | in known list (`:261`, the lock ceiling) | REWORK: assert the lock ceiling only in release (as `long_item_replay_linear` already does) and run it in the nightly release job; the allocation assert stays on every pull request. |
| T12 | `crates/pernix-daemon/tests/watch_perf.rs:138` `board_arm_holds_and_item_show_latency` | watch P7 core-lock hold <= 5 ms (`2026-11-22-watch` R11.5) | real | 8.7 s | 3.1 / 15.5 / 35.9 | none | MOVE: measurement only. |
| T13 | `crates/pernix-daemon/tests/bell.rs:448` `command_returns_before_send` | doorbell C4, R2.9: a command never waits for `orca` | real: < 500 ms while fake orca sleeps 3 s | 4.0 s | 20.9 / 29.7 / 29.6 | 1 (Windows, 575 ms) | REWORK: the requirement is "does not wait for the 3 s send", so bound it at 2.5 s instead of 500 ms. Still real time, but 5x headroom over the observed worst. |
| T14 | `crates/pernix-daemon/tests/bell.rs:479` `one_child_at_a_time` | R2.9 serial rings | real, lower bound >= 600 ms vs 800 ms sleep | 5.2 s | in T13 binary | none | KEEP: a lower bound cannot fail from a slow runner. |
| T15 | `crates/pernix-daemon/tests/bell.rs:693` `owed_ring_behind_empty_job_needs_no_wake` | doorbell wake rule | real, < 2 s | 4.6 s | in T13 binary | none | KEEP: loose bound. |
| T16 | `crates/pernix-daemon/tests/attachments.rs:182` `staging_expiry_23h_kept_25h_expired` | 24 h upload expiry (`2026-11-17-store` design) | injected clock + 2 s real poll | 0.9 s | 0.5 / 1.3 / 3.6 | 1 (Windows) | REWORK: in open PR #50 (mtimes before the clock moves). Not touched here. |
| T17 | `crates/pernix-daemon/tests/events.rs:99` `ring_overflow_and_stalled_subscriber` | a stalled reader never blocks commands (`2026-11-22-watch` R11.5) | real, worst command < 2 s | 29.3 s | 17.9 / 32.6 / 86.8 | none | KEEP: correctness test with a loose bound. Its cost is the event count, not the clock (follow-up: fewer events on Windows). |
| T18 | `crates/pernix-daemon/tests/watch_stream.rs:114` `stalled_watch_reader_is_disconnected_after_the_bound` | R11.5, R2-F8 disconnect after `STALL` | real 30 s (`crates/pernix-api/src/sse.rs:18`) | 38.7 s | 34.4 / 41.5 / - | none | REWORK (follow-up): make `STALL` a daemon setting the test sets to about 1 s; `pump_gives_up_on_a_stalled_reader` (`crates/pernix-api/src/sse.rs:254`) already covers the logic on a paused clock. |
| T19 | `crates/pernix-daemon/tests/soak.rs:47` `soak` (+ `:54`, `:62`) | footprint-soak R4 short run (C9, DQ3 (b)) | real 40 s | 47.0 s + 11.9 s + 6.1 s | 41.6 / 49.0 / skipped, plus 48.4 / 65.8 / - in the serial CPU step | none | MOVE (dedupe): it runs three times per macOS and Linux job (both workspace runs and the serial CPU step). Run it only in the serial `PERNIX_SOAK_CPU=1` step, which asserts memory too. Approved 2026-12-01 as an amendment to `docs/specs/2026-11-29-footprint-soak/design.md:247`: `docs/specs/2026-11-29-footprint-soak/amendment-soak-once.md`. |
| T20 | `crates/pernix-daemon/tests/svc_ops.rs:125` `fallback_manager_stop_when_graceful_hangs`, `:143` `kill_through_kill_proven_when_both_hang` | service graceful 10 s, manager 5 s, kill 5 s bounds (`2026-11-23-service` R4.3) | real, waits the bounds | 11.7 s, 18.7 s | 16.6 / 19.0 / - | none | KEEP now; REWORK follow-up: `pernix_svc::stop::Bounds` is already a struct, a test-scale `Bounds` would cut these to about 1 s. |
| T21 | `crates/pernix-daemon/tests/svc_cli.rs:178` `mismatch_restart_lock_busy_exits_75` | lock busy waits the R4.3 bound (15 s) | real | 16.7 s | 16.1 / 16.1 / - | none | KEEP now; same follow-up as T20. |
| T22 | `crates/pernix-daemon/tests/svc_cli.rs:123` `mismatch_with_matching_record_restarts_once_then_continues` | one restart per CLI process (`2026-11-23-service`, R11.2) | real, 15 s identity bound after start | 2.0 s | in T21 binary | 2 (macOS, "pernixd did not answer after start in time" at 16.7 s) | REWORK (follow-up, investigate): a 2 s test that hits a 15 s bound is a start race, not a slow runner. |
| T23 | `crates/pernix-daemon/tests/system.rs:206` `own_sample_matches_outside` | footprint self-measurement within 10 ms CPU over a 5 s busy loop | real | 4.6 s | 4.7 / 8.9 / - | none | KEEP: compares two measurements of the same process, not an absolute speed. |
| T24 | `crates/pernix-daemon/tests/instance.rs:120` `lock_held_until_process_exit` | install S9 lock release | real, freed < 50 ms after exit | 0.4 s | 2.3 / 1.4 / - | none | KEEP. |
| T25 | `crates/pernix-daemon/tests/ci_recorder.rs:168` `gh_hang_blocks_nothing_and_stop_reaps` | ci-recorder: a hung gh blocks nothing | real, loose bounds | 2.2 s | 2.5 / 4.1 / 9.3 | none | KEEP. |
| T26 | `crates/pernix-daemon/tests/start_flow.rs:187` `liveness_in_item_view` | `2026-11-21-engine-api` R6.7 liveness | real: poll capped at 100 x 50 ms = 5 s | 1.1 s | 0.3 / 2.8 / 4.5 | 1 (Windows, state still `unknown`) | REWORK: poll to the shared 20-30 s deadline instead of 5 s; the pass condition is unchanged. |
| T27 | `crates/pernix-engine/tests/watch.rs:1695` `long_item_replay_linear` | watch F18, gate C2: replay is linear | real: 4x events must cost < 7x time | 3.0 s | 1.9 / 10.4 / 28.4 | 1 (Windows, 7.1x) | REWORK: identities stay on every pull request; the ratio assert runs only in release, like the hold assert next to it, and so in the nightly release run. Follow-up: count rescans instead of timing them. |
| T28 | `crates/pernix-engine/tests/watch.rs:1928` `merge_into_complete_cost_new_only` | watch hold per reopen | real, <= 50 ms debug | 1.5 s | in T27 binary | none | KEEP: one call against a 50 ms bound. |
| T29 | `crates/pernix-store/tests/perf.rs:97` `cold_scan_and_seal_verify_within_budget` | `2026-11-17-store` NFR Performance (K18): 300-item cold scan and seal | real, 2 s / 5 s debug | 4.7 s | 1.2 / 5.2 / 23.8 | none | MOVE: measurement; nightly release applies 200 ms / 500 ms. |
| T30 | `crates/pernix-store/tests/gh_cli.rs:203`, `crates/pernix-store/tests/credentials.rs:201`, `crates/pernix-store/tests/bootstrap.rs:332` | gh token stall, prompting helper, stale lock reclaim | real, upper bounds 3-60 s against short fake timeouts | 1.0, 0.9, 3.0 s | 1.0 / 4.2 / 10.4 | none | KEEP: loose bounds, prove the timeout fires. |
| T31 | `crates/pernix-store/src/git.rs:592` `rev_parse_median_under_15ms_in_release`, `:693`, `:721`, `:744` | git wrapper ladder, timeout and drain grace | real; the median is asserted in release only, the others are lower bounds or loose upper bounds | 0.6-4.3 s | unit binary | none | KEEP. |
| T32 | `crates/pernix-orca/tests/perf.rs:69` `median_unchanged_tick`, `:102` `fully_cli_routed_spawns_per_minute` | reader tick (printed only), R5.10 CLI spawn rate | real for the printed median; virtual hour for the spawn count | 0.5, 1.1 s | 0.6 / 2.6 / 1.6 | none | KEEP: the median is not asserted and the rate counts spawns on a virtual clock. |
| T33 | `crates/pernix-orca/tests/fake.rs:120`, `:309`, `crates/pernix-orca/tests/bell.rs:114`, `crates/pernix-orca/tests/cli_spawn.rs:146`, `crates/pernix-cli/src/orca_write.rs:546`, `crates/pernix-orca/src/fake/mod.rs:227` | fake delays honoured, CLI timeout kills | real, lower bounds or 3-5 s upper bounds against 300 ms timeouts | < 0.5 s each | < 1 s | none | KEEP. |
| T34 | `crates/pernix-rules/tests/tasks_validate.rs:293` `pure_and_fast` | spec-engine validation is cheap | real, median < 2 s (was 100 ms until 2026-12-13) | 0.1 s | 0.1 / 0.2 / 0.2 | none | KEEP: debug median 20 ms idle, 478 ms highest under load (200 busy processes, 10 cores). |
| T35 | `xtask/tests/cli.rs:12` (`run_env`) | none (test helper) | scheduling order: two parallel tests with the same args (`--help`) share one temp dir; one removes it while the other creates it | 0.25 s | < 0.1 s | 1 (macOS, `AlreadyExists`) | REWORK: one unique dir per call. |
| T36 | `crates/pernix-api/src/sse.rs:217`, `:237`, `:253`, `crates/pernix-api/src/bell.rs:280` | keepalive, stall, backoff steps | tokio paused clock | < 0.1 s | unit binary | none | KEEP: virtual clock already. |
| T37 | Poll-until-deadline helpers: `crates/pernix-daemon/tests/support/mod.rs`, `crates/pernix-daemon/tests/support/world.rs`, `crates/pernix-cli/tests/common/mod.rs`, `crates/pernix-cli/tests/project.rs:37`, `:418`, `crates/pernix-daemon/tests/agents.rs:19`, `crates/pernix-cli/tests/system.rs:311`, `:332` | none (wait for an event, 10-60 s cap) | real | - | - | none | KEEP: event waits; fail only on a hang. |

## W. Web tests that depend on time

| ID | Test | Guards | Clock | Local | CI | Random failures | Verdict |
|---|---|---|---|---|---|---|---|
| W1 | `web/e2e/budget.spec.ts:21` first render median <= 1500 ms | web-shell First render (`2026-11-22-web-shell/design.md:287`, 250 ms dev Mac, 6x CI) | real | 1.3 s | median 100.7 ms on Linux | none | KEEP: 15x headroom over CI, cheap. |
| W2 | `web/e2e/budget.spec.ts:66`, `:85`, `:107`, `:143` (3 generated tests), `:185` (3 generated tests) | B8 idle 120 s: 0 `/api/*`, 1 stream, chunk counts (`2026-11-22-board-ui/design.md:260`, `2026-11-23-item-form/design.md:279`, `2026-11-23-threads-docs-ui/design.md:232`, `2026-11-24-docs-reports-ui/design.md:205`) | virtual page clock, 12 steps of 10 s | 0.3-0.7 s each | in the desktop project | 3 (Windows, `:85`, before #49) | KEEP: product requirement, deterministic since #49, and it costs seconds, not 120 s. |
| W3 | `web/e2e/perf.spec.ts` B2 `:126`, B3 `:148`, B4 `:162`, B5 `:198`, B6 `:257`, B7 `:280`, B9 `:331`, B10 `:416`, B11 `:436`, B12 `:511`, B13 `:549`, B14 `:604`, B15 `:615`, B16 `:629`, B14 annotate `:676` | B2-B9 (`2026-11-22-board-ui/design.md:254-261`), B10-B11 (`2026-11-23-item-form/design.md:280-281`), B12-B13 (`2026-11-23-threads-docs-ui/design.md:233-234`), B14-B16 (`2026-11-24-docs-reports-ui/design.md:206`) | real (`performance.now`, long-task observer) | 40.7 s for the project | perf project, 1 worker, after all others: 56 s / 68 s / 57 s | B5 2 (macOS), B14 annotate 1 (Windows) | MOVE: measurements at 6x CI ceilings on shared runners; run them in a nightly web job. |
| W4 | `web/e2e/system.spec.ts:289` poll every 5 s while visible | `/system` poll cadence (D9) | virtual page clock | 0.5 s | - | 2 (before #49) | KEEP: fixed, deterministic. |
| W5 | `web/e2e/filters.spec.ts:218` "/" focuses search | effect order (rAF, then setTimeout) | scheduling order | 0.2 s | - | 2 (macOS, before fix) | KEEP: fixed by waiting for the effect. |
| W6 | `web/e2e/annotate.spec.ts:344` Tab moves unit to unit into blocks not yet placed | lazy gutter (B14 ruling) | real: 50 ms polling loops (`:264`, `:387`) | 7.6 s desktop, 6.3 s mobile | - | 1 (Windows, 30 s test timeout) | REWORK (follow-up): wait for the gutter-layout mark instead of 50 ms loops; investigate the Windows timeout. |
| W7 | `web/e2e/upload-safety.spec.ts:89` Attachments file accepted | upload safety | none: out-of-order command view (product defect) | - | - | 2 | KEEP: real defect, fix in open PR #52. |
| W8 | `web/e2e/limit.spec.ts:108`, `:154` | limit card refusals and read-only (CL18, R7.3, R13.1) | scheduling order (mobile; Set limit still disabled, then 30 s timeout) | 0.4 s | - | 2 (Linux, mobile) | REWORK (follow-up): investigate the disabled button on mobile before choosing a fix. |
| W9 | Virtual-clock specs: `web/e2e/connection.spec.ts:42-128`, `web/e2e/states.spec.ts:55-81`, `web/e2e/open.spec.ts:32`, `web/e2e/needs.spec.ts:156`, `web/e2e/project.spec.ts:340`, `web/e2e/drag.spec.ts:513`, `web/e2e/form-create.spec.ts:704`, `web/e2e/item.spec.ts:384`, `web/e2e/annotate-delete.spec.ts:12-111` | reconnect, watchdog, undo windows, polling | virtual page clock | under 2 s each | - | none | KEEP. |
| W10 | Negative waits (`waitForTimeout`, 100-800 ms): `web/e2e/drag.spec.ts:140`, `:392`, `:424`, `:477`, `:492`, `:654`, `web/e2e/filters.spec.ts:362`, `:379`, `:402`, `web/e2e/item.spec.ts:405`, `:516`, `:667`, `:743`, `web/e2e/form-edit.spec.ts:173`, `web/e2e/move-keyboard.spec.ts:164`, `web/e2e/live.spec.ts:98`, `web/e2e/w5-lazy.spec.ts:141`, `:159`, `web/e2e/w4-lazy.spec.ts:114`, `web/e2e/annotate-delete.spec.ts:145`, `web/e2e/fake.spec.ts:297` | "nothing happens within N ms" (debounce, no request) | real | about 6 s in total | - | none | KEEP: a slow runner weakens these checks but never fails them. |
| W11 | Vitest timers: 22 files under `web/src` use `vi.useFakeTimers` or timers | UI timers | fake timers | 2.7 s for all 1417 tests | 6.4-10.3 s per job | none | KEEP. |

## S. Slowest tests per suite

### S1. Rust (local per-test time; CI per binary, one run)

| # | Test | Local | CI binary lin / mac / win | Verdict |
|---|---|---|---|---|
| 1 | `crates/pernix-cli/tests/perf.rs:327` `watch_idle_cpu_rss_latency_and_replay` | 78.2 s | 72.3 / 81.0 / - | MOVE (T1) |
| 2 | `crates/pernix-cli/tests/alloc.rs:377` `watch_event_and_idle_allocations` | 66.8 s | 65.8 / 69.2 / 76.6 | REWORK (T4) |
| 3 | `crates/pernix-daemon/tests/soak.rs:47` `soak` | 47.0 s | 41.6 / 49.0 / - | MOVE dedupe (T19) |
| 4 | `crates/pernix-daemon/tests/watch_stream.rs:114` `stalled_watch_reader_is_disconnected_after_the_bound` | 38.7 s | 34.4 / 41.5 / - | REWORK follow-up (T18) |
| 5 | `crates/pernix-store/tests/d1.rs` `s01_disjoint_items_never_lww` | 35.1 s | 5.3 / 42.8 / 160.2 | KEEP: D1 sync correctness; slow from real git, not time |
| 6 | `crates/pernix-daemon/tests/perf.rs:172` `budgets_over_300_items` | 32.7 s | 23.5 / 36.3 / 83.3 | MOVE (T10) |
| 7 | `crates/pernix-daemon/tests/events.rs:99` `ring_overflow_and_stalled_subscriber` | 29.3 s | 17.9 / 32.6 / 86.8 | KEEP (T17) |
| 8 | `crates/pernix-cli/tests/watch_loop.rs` `sigterm_sends_pending_acks_and_exits_143` (and 9 siblings at 13-19 s) | 19.4 s | 19.8 / 26.0 / - | KEEP: the binary runs these in parallel, 20 s wall |
| 9 | `crates/pernix-daemon/tests/svc_ops.rs:143` `kill_through_kill_proven_when_both_hang` | 18.7 s | 16.6 / 19.0 / - | KEEP, follow-up (T20) |
| 10 | `crates/pernix-daemon/tests/alloc.rs` `reads_rows_meet_their_bounds` (and 4 siblings at 10-17 s) | 18.3 s | 6.4 / 26.4 / 164.6 | KEEP: K18 allocation counts, deterministic; slow on Windows from the counting allocator in debug |

### S2. Playwright e2e (local, per test)

Local run: 1392 passed, 94 skipped (mobile skips of desktop-only specs), 205 s wall on 5 workers, 12.9 min of test time.

| # | Test | Project | Local | Verdict |
|---|---|---|---|---|
| 1 | `web/e2e/project-charter.spec.ts:262` charter draft survives Add ruling | mobile | 19.8 s | KEEP: long UI flow, no clock |
| 2 | `web/e2e/project.spec.ts:745` add context path or link | mobile | 12.7 s | KEEP: long UI flow, no clock |
| 3 | `web/e2e/perf.spec.ts:162` B4 | perf | 9.8 s | MOVE (W3) |
| 4 | `web/e2e/perf.spec.ts:676` B14 annotate 1 MiB | perf | 9.0 s | MOVE (W3) |
| 5 | `web/e2e/annotate.spec.ts:344` Tab moves unit to unit | desktop | 7.6 s | REWORK follow-up (W6) |
| 6 | `web/e2e/perf.spec.ts:198` B5 | perf | 6.7 s | MOVE (W3) |
| 7 | `web/e2e/session.spec.ts:27` new session from a second page | desktop | 6.5 s | KEEP: event wait (10 s cap) |
| 8 | `web/e2e/session.spec.ts:27` new session from a second page | mobile | 6.4 s | KEEP |
| 9 | `web/e2e/project.spec.ts:778` write shows summary and rereads | mobile | 6.4 s | KEEP: UI flow |
| 10 | `web/e2e/annotate.spec.ts:344` Tab moves unit to unit | mobile | 6.3 s | REWORK follow-up (W6) |

### S3. Vitest (local, per test)

All 1417 tests take 2.7 s together. The slowest is `web/src/pages/pages.test.tsx` "root page shells show their title and no placeholder text" at 247 ms; the next nine are 52-104 ms. KEEP all.

## C. Counts

| Verdict | Rust | Web | Total |
|---|---|---|---|
| KEEP | 20 | 8 | 28 |
| REWORK | 10 | 2 | 12 |
| MOVE | 7 | 1 (15 perf.spec tests) | 8 |
| REMOVE | 0 | 0 | 0 |

Counts are per row. Rows T8, T20, T30, T31, T33, T36, T37, W2, W3, W9, W10 and W11 each group several tests.

No test qualifies for REMOVE. Every timing test either guards an approved budget (B1-B16, K18, footprint, R4.3, R11.5) or is a correctness test whose timing is a loose bound.

## P. What the pull request does

Approved by the human through the coordinator on 2026-12-01 (Q1-Q5). No test is deleted.

### P1. Where each moved test runs now

Superseded by the human ruling of 2026-12-01: `nightly.yml` is now `.github/workflows/perf.yml` ("Perf and soak (manual)"), manual dispatch only, with time and memory ceilings report-only on hosted runners; `cargo xtask perf` enforces them on the dev Mac before each tag. See `docs/specs/2026-11-29-footprint-soak/amendment-perf-on-demand.md`.

Every moved test still runs in `.github/workflows/nightly.yml` (03:00 UTC and manual dispatch), in release, at its release ceilings. Logs and Playwright traces are uploaded when a nightly job fails.

| Moved test | Mechanism | Nightly job and OS | Run it locally |
|---|---|---|---|
| T1-T3 `crates/pernix-cli/tests/perf.rs` `budgets`, `clap_parse_time`, `watch_idle_cpu_rss_latency_and_replay` | `#[ignore]` | `perf`, Linux, macOS, Windows (the watch test is macOS and Linux only) | `cargo test --release -p pernix-cli --test perf -- --include-ignored` |
| T4 idle half: `crates/pernix-cli/tests/alloc.rs` `watch_event_and_idle_allocations` (events + 62 s idle). The event half stays on every pull request as `watch_event_allocations`. | `#[ignore]` | `perf`, all three | `cargo test --release -p pernix-cli --test alloc -- --ignored --exact watch_event_and_idle_allocations` |
| T10 `crates/pernix-daemon/tests/perf.rs` `budgets_over_300_items`, T12 `crates/pernix-daemon/tests/watch_perf.rs` `board_arm_holds_and_item_show_latency` | `#[ignore]` | `perf`, all three | `cargo test --release -p pernix-daemon --test perf --test watch_perf --test bell_perf -- --include-ignored` (fake bins first, see below) |
| T11 lock ceiling in `crates/pernix-daemon/tests/bell_perf.rs` `ring_cost_1_8_32_keys` (the allocation assert stays on every pull request) | asserted in release only | `perf`, all three | same command as T10 |
| T27 ratio in `crates/pernix-engine/tests/watch.rs` `long_item_replay_linear` (identities stay on every pull request) | asserted in release only | `perf`, all three | `cargo test --release -p pernix-engine --test watch -- --exact long_item_replay_linear` |
| T29 `crates/pernix-store/tests/perf.rs` `cold_scan_and_seal_verify_within_budget` | `#[ignore]` | `perf`, all three | `cargo test --release -p pernix-store --test perf -- --include-ignored` |
| T19 short soak `crates/pernix-daemon/tests/soak.rs` | `#[ignore]` | not nightly: the serial soak step of every `build.yml` cargo job (macOS, Linux), once instead of three times. The 30 min long soak stays nightly. | `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak -- --include-ignored --test-threads=1` |
| W3 `web/e2e/perf.spec.ts` (B2-B16) | Playwright `perf` project exists only with `PERNIX_PERF=1` | `web-perf`, all three | `cd web && PERNIX_PERF=1 pnpm run e2e` |

The daemon perf tests need the fake binaries in the same profile: `cargo build --release -p pernix-orca --features fake --bin fake-orca` and `cargo build --release -p pernix-store --features fake --bin fake-gh` first, as the nightly jobs do.

### P2. Small reworks

T11 (release-only lock ceiling), T13 (2.5 s bound against the 3 s send), T19 (soak once, recorded in `docs/specs/2026-11-29-footprint-soak/amendment-soak-once.md`), T26 (30 s poll deadline), T27 (release-only ratio), T35 (one temp dir per call).

### P3. CI layout

- F1: `cargo test --workspace --locked` and `cargo test -p pernix-orca --all-features --locked` are gone. Proof: `cargo test --no-run --message-format=json` for both commands compiles every workspace crate with the same features except `pernix-model` (`ts` in the all-features run) and `pernix-orca` (`record`); the all-features run also builds the `record-orca-fixtures` bin. Those two crates keep a default-features run: `cargo test -p pernix-model -p pernix-orca --locked`. The default-features guard without test time stays: `cargo clippy --workspace --all-targets --locked`. `release.yml` is unchanged.
- F5: `build.yml` runs on `pull_request`, and on `push` to `main` only. `release.yml` triggers on tags by itself and does not need a Build run. `tests/unit/build-workflow.test.mjs` pins the new trigger.
- F6: `nightly.yml` has `schedule: '0 3 * * *'` plus `workflow_dispatch`.

### P4. Left elsewhere

Open PRs: T5 (#48), T16 (#50), W7 (#52).

Follow-up spec (large reworks): T4 injectable keepalive, T18 configurable `STALL`, T20-T21 test-scale `svc` bounds, T22 start race, T17 event count on Windows, W6, W8, T27 work counting.

## E. Expected effect per pipeline run

Estimates from the per-binary CI times of run 46554998000. Moved tests now run once per job instead of twice, because only the `--all-features` workspace run is left.

| Job | Now | After | Saved by moves | Saved by F1 |
|---|---|---|---|---|
| cargo windows | 71.5 min | about 34 min | about 3.6 min | about 34 min |
| cargo macOS | 43.7 min | about 20 min | about 4.1 min | about 19.6 min |
| cargo Linux | 23.8 min | about 10 min | about 3.4 min | about 10.5 min |
| web (each OS) | 9.7-15.9 min | 1 min less | about 1 min | - |

The pipeline's critical path (Windows cargo) drops from 71.5 min to about 34 min. F5 halves the runner minutes per pull request on top: one pipeline per pull request instead of two.

Random failures, 2026-11-30 to 2026-12-01 (25 occurrences in jobs with logs):

- Removed by this PR: T13, T26, T27, T35 (one each), W3 (B5 x2, B14 x1): 7 occurrences. T11 is in today's known list but has no failing log among those available.
- Fixed by open PRs #48, #50, #52: T5 x3, T16 x1, W7 x2: 6 occurrences.
- Already fixed on `main` (#49 and earlier): W2 x3, W4 x2, W5 x2: 7 occurrences.
- Left for follow-up: T22 x2, W8 x2, W6 x1: 5 occurrences. The `migrate` failure on `spec-windows-green` (1) is excluded as work in progress.

After this PR and #48, #50, #52 merge, 5 of the 25 recorded random failures have no fix, and none of those 5 tests measures time.
