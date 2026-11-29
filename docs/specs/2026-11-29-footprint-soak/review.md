# Review: Footprint soak (task 8)

**Spec ID:** 2026-11-29-footprint-soak
**Scope:** whole branch diff `22f31b7..4835ad66` (`avataraps/spec-footprint-soak`): DAG commits for tasks 1-7 plus the coordinator one-offs `76b7efcd`, `80ad8dc5`, `19817a3f`, `227365cd`.
**Reviewer:** task 8 worker. Wrote none of tasks 1-7. Read-only on code: no build, no test run, no cargo.
**Method:** `developer-common:assisted-review` checklist, run by this worker alone (the brief forbids subagents). Every changed source file read against requirements.md, design.md, tasks.md and the journal rulings.

## Summary

`pernixd` measures its own CPU and resident memory on the Orca thread and serves them on `/api/system`. The System page shows them as the DS12 footer. A watchdog steps Orca reads slower on a breach. A soak test runs the daemon under scripted fake load.

Findings: 2 important, 0 pre_existing, 7 nit.

## Findings

### Important

- **F1 (important, design-level, plausible). The 2-sample hold does not keep the start burst or a cold scan out of the CPU breach check.** The CPU limit is judged on `cpu15`. Until 15 min of history exists, `cpu15` is the "since start" average, and its base is the first sample (`crates/pernix-engine/src/meter.rs:366-379`). The orca thread starts before `Core::open` (`crates/pernix-api/src/lib.rs:152-167`), and its first loop takes a sample at once (`meter.due` is true with no sample). That base can predate the cold scan. The hold resets when `scans` changes, so it covers samples 2-3, and judging starts near t ≈ 180 s. On an otherwise idle daemon, startup CPU over about 270 ms (0.15 % × 180 s), or over 360 ms at the 240 s sample, gives 2 consecutive samples over the limit. That starts a breach and slows Orca reads on a healthy daemon. Commit `319d639c` measured "warm pass, 300 items (Core::open incl. repo open and scan)" at 190 ms release, so a store of a few hundred more items crosses the limit at every start. The same happens after a roots-change rescan: the scan stays in the 15 min window for 15 min, while the hold lasts 2 samples. The code matches design C1 and R3.2 as written. The gap is between those rules and OD §10's intent ("startup burst ignored"). The soak cannot catch this: its short run is 40 s, and its long run already breaches by load (N2).
  **Fix:** when a hold ends, rebase the CPU average. `base15` should skip ring slots taken before the sample that ended the latest hold, so the "since start" span starts after the hold. Add a meter unit test: a large CPU jump inside the hold, then idle samples, must give no breach. This changes design C1, so it needs a coordinator or human ruling first.

- **F2 (important). The soak writes no report when the child dies or a load step panics (R4.4, design Error Handling 7).** `usage(pid)` asserts on failure (`crates/pernix-daemon/tests/support/usage.rs:32,69,82`, and Linux `/proc/<pid>/status` `expect`/`panic!` at `:83-90`). `system()` asserts HTTP 200 (`crates/pernix-daemon/tests/soak.rs:112`), and load threads are joined with `expect`. If the child dies, the test panics in the measure loop before the report is built. The test fails as it should, but there is no report, no child exit status and no stderr tail. R4.4 says the report is written when the test ends, and EH7 says "test fails with child exit status and stderr tail; report still written". A nightly failure would print nothing useful to the job log.
  **Fix:** check the child with `try_wait` on each poll. On exit, record the exit status and the stderr tail as a `fails` entry, stop the loop, and fall through to the existing report and panic path. Make `usage` and `system` return `Option`/`Result` inside the loop instead of asserting.

### Nit

- **F3 (nit).** The CPU row shows "Still measuring" forever when the CPU source fails. EH1 says the row says the value is unavailable (`web/src/system/footprint.ts:26-30`). The Memory row already tells the two cases apart through `sampleAgeMs`. CPU cannot, because one sample also leaves `cpuPpm15` absent. This needs a wire hint or a "sampled ≥ 2 times" signal to fix.
- **F4 (nit).** `meter_and_footprint_allocate_nothing` asserts that allocations match with and without `footprint`, but not reallocs (`crates/pernix-daemon/tests/alloc.rs:732`). The NFR says zero heap allocations per served field. A longer body can add encode-buffer reallocs unseen. Assert `fp_r` against a bound, or print it as the reason it is excluded.
- **F5 (nit).** `crates/pernix-api/Cargo.toml` widens `libc` from macOS-only to macOS and Linux. That file is in no task's Files list, and requirements F8 says `pernix-api` already had `libc` (it was macOS-only). No new crate and no `Cargo.lock` change, so RL4 holds. Record the change in the closeout.
- **F6 (nit).** The R4.3 breach check gives the verdict "samples not seen" and does not fail when no self-sample matches the breach start within 1 s (`crates/pernix-daemon/tests/soak.rs:715-719`). If matching ever fails, for example under heavy load or clock skew, R4.3 quietly becomes report-only. Count it in the report summary, or fail when a reported breach cannot be checked.
- **F7 (nit).** CPU ppm divides by the wall-clock delta, not the monotonic one (`crates/pernix-engine/src/meter.rs:233,238`). A backward step is handled (keeps the previous value). A forward wall-clock step (NTP correction, manual change) understates CPU for up to 15 min. Design C1 says "Δwall", so this matches the design. `Sample.mono_ms` is already there if this is changed.
- **F8 (nit, info).** `unsafe` outside `meter_os.rs` and `alloc_count.rs` appears only in test support (`crates/pernix-daemon/tests/support/usage.rs`, moved from `crates/pernix-cli/tests/perf.rs`). Every use has a local `#[allow(unsafe_code, reason)]` and a `// SAFETY:` line. Production `unsafe` is confined to the two files, each call with a `SAFETY` line.
- **F9 (nit, info). The `system.rs` test count.** `crates/pernix-daemon/tests/system.rs` has 10 tests: 7 from main plus `own_sample_matches_outside`, `system_serves_footprint` and `watchdog_steps_orca_down_and_back`. Only the first new test is cfg-gated, and it is active on macOS and Linux, so 10 is the correct count there (9 on Windows). `crates/pernix-cli/tests/system.rs` has exactly 6 (5 from main plus `system_json_footprint`). The "6 per run" report most likely counted that binary, or a filtered run. No test is missing. Counted from source. I did not run `--list`.

## Checks against the design

| Check | Result |
|---|---|
| R1 self-measurement: no new thread, timer or wake. Sample after `step`, at most once per gap | Holds (`crates/pernix-api/src/lib.rs:338-356`). F1 covers the hold |
| R1.2 zero allocation per sample | Asserted on the host OS (`alloc.rs`). Linux `statm` path: `File::open` with a short path uses a stack buffer. Not run on Linux (task 9) |
| R1.3 failure means absent, never 0 | Holds in `meter_os.rs` and `meter.rs`. UI side: F3 |
| R1.5 served from memory | `routes::footprint` copies the view. Only `clock.mono_ms()` for `sampleAgeMs`, which the design allows |
| R1.8 own vs outside | `own_sample_matches_outside` brackets the own sample (`76b7efcd`). 10 ms tolerance kept. Linux outside CPU uses `clock_getcpuclockid` (ruling), untested on Linux until task 9 |
| R1.9 / DQ4 counter | C3 thread-local, no atomics. Gate not tripped, table in the `319d639c` body. `perf.rs` unchanged. Real-counter test `idle_allocs.rs` |
| R2 footer | Rows, limits from the wire, caution class plus text, rate line per DQ1, copy report, absent footprint renders nothing. `FootprintFooter.tsx` name per ruling. e2e and axe run on desktop and mobile projects, light and dark |
| R3 watchdog | Hold, 2 over / 2 under, ended breach kept. Same-push CPU+RSS gives +2 rungs (ruling). Per-limit continuation clock (ruling). Cap 5. Clear clock per P2. Slowed/restored state. One log line per event. No exit, restart or signal |
| P3-P6 schedule | `slowed_s` maps on `RUNGS_S` only. T2b, probe backoff and `read_now` untouched. Offset 0 matches today's sequence (test) |
| R4 soak | Scratch HOME and data, `env_clear` child, loopback ephemeral port, `FakeRuntime` + `fake-orca` + `fake-gh`. RSS bound, growth and agreement always. CPU only with `PERNIX_SOAK_CPU=1` (DQ3 (b)). Bounds 0.37 % release / 3.7 % debug (ruling). Report to stdout and file. Scratch kept on fail. Windows skip. F2, F6 |
| R4.8 / DQ7 / NG9 | `nightly.yml`: `workflow_dispatch` only, schedule line in the header comment, only `actions/checkout@v4` and `Swatinem/rust-cache@v2` (both already in `build.yml`), no upload step |
| DQ3 (b) | `build.yml` serial soak step after the workspace tests |
| R5 protocol | `PROTOCOL` 5 (test). Every new field optional. Old-bodies test both ways. 5 new generated TS files plus `index.ts`, `SystemStatus.ts` |
| Entry bytes | 41 079 -> 41 076 (-3 B), cap 41 085 unchanged, per the `c5fe203d` body. Hash-churn raises total 18 B (ruling). SystemPage +787 B, `/system` +784 B (DQ6, under 1 500 B). Not re-measured here |
| No `#[ignore]` | None added |
| No new dependency or action | No new crate. No new action. F5 |
| No live-binary calls | Soak child is `pernixd` with fakes. The in-process `pernix` CLI runs only `item edit`, `thread open` and `watch --board`, which spawn nothing (the CLI's `orca` and `gh` spawns are in `start`, `spec` and login resolve). PATH passes through as in the existing `support/mod.rs` pattern |
| No writes outside scratch | Tests write under `Scratch`. The soak report goes to `PERNIX_SOAK_REPORT` only when the caller sets it |

## Not verified here

- No gate, test, build or size run (task Verify: none). Pass claims come from commit bodies and the journal.
- Linux runtime paths (`/proc/self/statm`, `getrusage`, outside CPU via `clock_getcpuclockid`) and the Windows sources: task 9 evidence and the closeout's Windows-untested list.
- The short-run 60 s wall bound (R4.5) is not asserted in code. The report prints the wall time.

## Round 2

**Scope:** rework commits `51761d8e..2e355f44`: `4b18cc91`, `2acc96f8` (F1), `2e355f44` (clock-back test), `76888a70` (F2), `3740e00a` (F6), `b52508b4` (F4).
**Reviewer:** round 2 worker. Wrote none of the code on this branch.
**Method:** every rework diff read against the round 1 findings, the F1 ruling (journal 2026-11-29T22:14:24Z), design C1 and EH7. Gates run on a `git archive 2e355f44` export in a mktemp scratch dir with its own `HOME` and `CARGO_TARGET_DIR`, every `ORCA_*` variable unset, PATH without the Orca bin dir (macOS aarch64, debug):
- `cargo test -p pernix-engine --all-features --locked`: all binaries pass, 0 ignored.
- `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1 --nocapture` (the `build.yml` serial step), once: 2 passed in 56.1 s. `soak` PASS, wall 45.9 s, steady CPU mean 0.566 % (bound 3.7 % debug), RSS growth 0.09 MiB. `soak_reports_child_death` wall 9.8 s, report FAIL with `signal: 9 (SIGKILL)` and `no steady samples`, as the test expects.
- `cargo test -p pernix-daemon --test alloc --locked meter_and_footprint`: pass. 5 allocs and 4 reallocs with and without `footprint` (body 1 425 B).

Findings: 1 important, 0 pre_existing, 3 nit.

### Round 1 status

- **F1: closed.** `base_mono` is set to the sample that ends each hold (`crates/pernix-engine/src/meter.rs:244`), and `base15` stops at older slots (`:383`). The three ruling tests each fail without the rebase: `start_hold_burst_is_no_breach` (base would be sample 0), `rescan_burst_is_no_breach` (the burst would stay in the 15 min window until minute 25), `overload_after_hold_still_breaches` (breach at minute 13, `over_since` minute 12, span 2 min). The last test shows the rebase does not hide load that starts right after the hold. `rescan_burst_is_no_breach` asserts `cpu_span_ms == 15 min` at minute 40, so the normal 15 min base resumes once post-hold history exists (`:681`). A stale burst value cannot survive through `.or(self.cpu15)`: `cpu15` is `None` on the hold-end sample, so the next clock-back keeps `None`. `cpu1` is unchanged. Design C1 line matches the code. `2e355f44` restores clock-back coverage with both windows present after the hold.
- **F2: not closed.** The measure loop and load threads are fixed (`try_wait` per poll, errors as `fails`, report written). Death before the load starts is still a panic with no report. See F10.
- **F4: closed.** Reallocs asserted equal (`crates/pernix-daemon/tests/alloc.rs:734`), run passes at 4 = 4.
- **F6: closed.** The summary line now reads `N reported, M unchecked (samples not seen)`. Still report-only, which the round 1 fix allowed.

### Important

- **F10 (important). Child death in the start phase still writes no report, and its stderr is now lost.** Before the measure loop, `read` and `system` still panic (`crates/pernix-daemon/tests/soak.rs:565,581,588,608`), and the two `PROC_WAIT` waits assert. That phase covers spawn, the cold scan and `ci_item` (about 4-5 s debug here). `76888a70` also moved the child's stderr from inherit to `<scratch>/pernixd.stderr` (`:545`). On a panic the `Daemon` drops during unwind and its `Scratch` removes the root, so the log goes with it. Before this commit the same crash printed pernixd's stderr straight to the job log. A daemon that crashes at open (the most likely regression) now fails with only `proc_pid_rusage: ...` or `pernixd not up in time` and nothing else. EH7 says the report is written and carries exit status and stderr tail.
  **Fix:** call `exited(&mut p, &log)` in the two start loops and route `read`/`system` errors there into `fails`, then go to the report path (skip load and measure). At least, on the panic path print the stderr tail before unwinding, or keep the scratch.

### Nit

- **F11 (nit). The rebase shows in the footer after a mid-run rescan.** The first held sample still serves `cpuPpm15` on the old base, burst included, so `footprintRows` shows "Over target" for one minute with no breach (`web/src/system/footprint.ts:12-17`). The hold-end sample then serves no `cpuPpm15`, so the row says "Still measuring" for one minute mid-run. For the next 15 min the row says "since start" while the span starts at the rescan. No watchdog effect. Record it in the closeout or word the label "recent".
- **F12 (nit). The death-test report header says `duration 40 s`.** It prints the configured `secs` (`crates/pernix-daemon/tests/soak.rs:887`) while the load ran about 5 s. `wall` is correct. A cut-short run could print the measured load time.
- **F13 (nit). `soak_reports_child_death` does not prove stderr capture.** pernixd wrote nothing to stderr in this run, so the tail was empty and the test only matches the `stderr tail` label. A line the fake load forces onto stderr, asserted in the report, would cover it.

### Checks

| Check | Result |
|---|---|
| 60 s wall per run (R4.5) | `soak` 45.9 s, `soak_reports_child_death` 9.8 s. Serial CI step 56.1 s for both |
| Serial CPU step | `--test-threads=1` keeps the death test out of the CPU-asserted run. Death test runs `cpu_on: false` and its own report path, so `PERNIX_SOAK_REPORT` is not clobbered |
| No `#[ignore]` | None in `51761d8e..2e355f44` |
| No new dependency | No `Cargo.toml` or `Cargo.lock` change |
| No writes outside scratch | stderr log and report under the test `Scratch`. `PERNIX_SOAK_REPORT` only when set |
| No live-binary calls | Death test uses the same `Proc::spawn_err` path (`env_clear`, `fake-orca`, `fake-gh`) as the soak |

## Round 3

**Scope:** rework commits `c2868fba..917f9df1`: `3c8f0eb0` (F10), `b8ccf38c` (F12), `917f9df1` (F13). Only `crates/pernix-daemon/tests/soak.rs` changed.
**Reviewer:** round 3 worker. Wrote none of the code on this branch.
**Method:** each diff read against F2, F10, F12, F13 and EH7. Gates run on a `git archive 917f9df1` export in a mktemp scratch dir with its own `HOME` and `CARGO_TARGET_DIR`, every `ORCA_*` variable unset by explicit lines, PATH without the Orca bin dir (macOS aarch64, debug):
- `cargo test -p pernix-engine --all-features --locked`: all binaries pass, 0 ignored.
- `fake-orca` and `fake-gh` built debug first (a fresh target dir has neither, and the soak panics with `fake-orca not built` without them, as `support/mod.rs:222` says).
- `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1 --nocapture`, once: 3 passed in 60.9 s. `soak` PASS, wall 46.0 s, steady CPU mean 0.577 % (bound 3.7 % debug), RSS growth 0.09 MiB. `soak_reports_child_death` wall 10.0 s, header `duration 5.0 s, cut short of 40 s`. `soak_reports_start_death` wall 4.3 s, report FAIL with `start phase: pernixd exited before it was up`, `exit status: 101` and the tail `thread 'main' ... panicked at crates/pernix-daemon/src/main.rs:114:9: PERNIXD_TEST_PANIC set`.
- After the run: no `pernixd` or fake process left, and all three `pnx-<pid>-N` scratch roots removed.

Findings: 0 important, 0 pre_existing, 3 nit.

### Round 1 and 2 status

- **F2: closed.** With F10 below, every soak path from spawn to report turns a dead child or a failed read into a `fails` entry: start phase (`catch_unwind`, `crates/pernix-daemon/tests/soak.rs:629-697`), load threads (joined, panics as entries), measure loop (`try_wait` per poll). The only panics left before the report come before the child exists or from setup (`Daemon::new`, `seed`, `Proc::spawn_err`), see F16.
- **F10: closed.** Both start loops call `exited` first. `read`/`system` errors return `Err`, and panics in `ci_item` and the `world` helpers are caught. On any start error the child is killed and waited (`:702-703`), so `exited` always finds a status and appends the stderr tail (`:704`). The stderr log lives in the scratch root, which is kept on a `soak` fail (`std::mem::forget(d)`) and read into the report before any drop, so the tail is never lost. `soak_reports_start_death` proves it with a real crash line.
- **F12: closed.** Header prints the measured load time when `loaded < run` (`:968-972`). A full run still prints `40 s`. Asserted in `soak_reports_child_death`.
- **F13: closed.** `soak_reports_start_death` asserts the line pernixd wrote (`PERNIXD_TEST_PANIC set`) in the tail. The SIGKILL test's tail is still empty, which is correct for that case.

### `catch_unwind` soundness

`AssertUnwindSafe` covers `&mut p`, `early`, `own`, `rt` and `h`. A panic can leave `early`/`own` one push short, which only shortens the bracket data. `rt` is not used after a caught panic: `fails` is non-empty, so load and measure are skipped. The child is killed and reaped on the error branch and again by `Proc::drop` (`support/mod.rs:901-905`, kill plus wait, both idempotent), so no zombie. On a pass the `Daemon` drops and `Scratch::drop` removes the root. Verified by the run above.

### Judgments asked

- **Serial CPU step 60.4-60.9 s for 3 tests.** R4.5 bounds "the short run", the `soak` test, at 60 s wall. That run is 46.0 s here. The step total is not the short run and no requirement bounds it. Inside `cargo test --workspace` the three tests run in parallel, so the workspace run is bounded by `soak` alone. No change needed. The job has `timeout-minutes: 45`.
- **Start-death test is debug-only.** Correct. The `PERNIXD_TEST_PANIC` hook is `#[cfg(debug_assertions)]` in `crates/pernix-daemon/src/main.rs:112-115` and existing `logs.rs` uses it the same way. The start-phase report code is profile-independent and shares `exited` and the report path with `soak_reports_child_death`, which runs in release too. Adding a release hook to pernixd to cover test code is not worth it. The nightly release run therefore does not exercise this path, which costs nothing it would otherwise check.

### Nit

- **F14 (nit). Start-phase failures say `pernixd exited mid-run`.** `exited` has one wording (`crates/pernix-daemon/tests/soak.rs:163`). A crash at open reads "exited mid-run: exit status: 101", and a start timeout reads "exited mid-run: signal: 9" for the kill the test itself sent. The `start phase: ...` line above it gives the real cause, so nothing is lost. Dropping "mid-run" would fix it, but the two death tests match the current text.
- **F15 (nit). The start-death report prints zeros as measurements.** `measured: rss 0.00 MiB at warm-up end, 0.00 MiB at end ..., peak 0.00 MiB` comes from `Reading::default()` when `rs` is empty. With `no steady samples` and `no footprint self-sample served` also listed, a reader sees 4 fail lines for one crash. Report-only. Printing "none" when `rs` is empty would be clearer.
- **F16 (nit, info). Setup still panics before the report.** `Daemon::new`, `seed`, `orca`, `fake_gh_cfg`, the stderr `File::create` and `Proc::spawn_err` `expect` before or at spawn (`crates/pernix-daemon/tests/soak.rs:580-600`). No child exists yet, so there is no exit status or stderr to lose, and the panic text names the cause (for example `fake-orca not built`). Outside F2/EH7. No change needed.
