Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-29-footprint-soak

Spec branch head at closeout: `500592a3`. Base: main `22f31b7`. Sources: requirements.md, design.md, [review.md](./review.md) (rounds 1-3), [evidence-local.md](./evidence-local.md), [journal.md](./journal.md) (gate and note lines), `git log 22f31b7..500592a3` commit bodies.

`pernixd` samples its own CPU and resident memory on the `pernix-orca` thread at most once per 60 s, serves them as optional `SystemStatus.footprint` on `GET /api/system`, and the System page shows the DS12 footer. The watchdog records breaches (System page, `pernixd: footprint ...` stderr lines) and steps Orca tiers one rung slower per breach start, restoring one rung per 15 min clear (Q3 O2, AR §9.8, AR §12, OD §10: implemented). It never exits, kills or restarts the daemon (RL1). `crates/pernix-daemon/tests/soak.rs` runs `pernixd` under scripted fake load. `PROTOCOL` stays 5.

## 1. Requirement to test

Names found with `grep -n` at `500592a3`. Rust paths from the repo root, web paths from `web/`.

| Criterion | Tests (file: name) |
|---|---|
| R1.1, R1.4, R1.7 | `crates/pernix-engine/src/meter.rs`: `due_uses_gap`, `fewer_than_two_samples_no_cpu`, `since_start_span_then_fifteen_minutes`, `base_skips_slots_without_cpu`, `clock_back_keeps_previous_cpu`, `view_is_copy` |
| R1.2 | `crates/pernix-daemon/tests/alloc.rs`: `meter_and_footprint_allocate_nothing` (allocs and reallocs, review F4) |
| R1.3 | `crates/pernix-api/src/meter_os.rs`: `sample_reads_cpu_and_rss`; `meter.rs`: `source_none_is_absent_and_never_breaches` |
| R1.5, R1.6 | `crates/pernix-daemon/tests/system.rs`: `system_serves_footprint` |
| R1.8 | `crates/pernix-daemon/tests/system.rs`: `own_sample_matches_outside` (macOS, Linux) |
| R1.9 | `crates/pernix-api/src/alloc_count.rs`: `counts_own_thread_only`; `crates/pernix-daemon/tests/idle_allocs.rs`: `unchanged_tick_serves_zero_allocs`, `window_counts_forced_allocation` |
| R2.1-R2.8 | `src/system/footprint.test.ts` (14 tests, states absent to restored, report lines, no internal names); `e2e/system.spec.ts`: "footprint footer: DS12 rows below the repos, in the copy report", "footprint footer absent for a daemon that does not send it", "footprint footer slowed: caution value with text, slowed line", "footprint footer restored: normal rate line, no slowed line"; `e2e/axe.spec.ts`: "axe: System footprint footer ${fp} ${scheme}" |
| R3.1-R3.3, R3.6 | `meter.rs`: `hold_at_start`, `hold_after_scan`, `one_over_is_no_breach`, `two_over_then_two_under_ends_and_keeps`, `cpu_breach_alone`, `cpu_and_rss_together`, `start_hold_burst_is_no_breach`, `rescan_burst_is_no_breach`, `overload_after_hold_still_breaches` |
| R3.5 | `crates/pernix-api/src/lib.rs`: `footprint_lines` |
| R3.7, R3.8, P1-P6 | `meter.rs`: `continued_breach_steps_per_fifteen_minutes_capped`, `clear_restores_one_rung_per_fifteen_minutes_and_slowed_state`, `new_breach_restarts_clear_clock`, `overlapping_breaches_each_step_on_own_clock`; `crates/pernix-orca/src/schedule.rs`: `slow_offset_table_per_tier`, `slow_offset_0_keeps_next_due_sequence`, `slow_offset_ticks_and_t2b`, `slow_offset_leaves_backoff_and_read_now`; `crates/pernix-daemon/tests/system.rs`: `watchdog_steps_orca_down_and_back` |
| R4.1-R4.7 | `crates/pernix-daemon/tests/soak.rs`: `soak`, `soak_reports_child_death`, `soak_reports_start_death` (debug only) |
| R4.8 | `.github/workflows/nightly.yml` (no test; workers never run workflows, NG7) |
| R5.1, R5.2 | `crates/pernix-model/tests/wire_roundtrip.rs`: `footprint_old_bodies_decode` |
| R5.3 | `crates/pernix-cli/tests/system.rs`: `system_json_footprint` |

## 2. Bundle

From the `c5fe203d` body (task 6). No later commit touches `web/src`.

| What | Before -> after (B, gzip) | Cap |
|---|---|---|
| entry | 41079 -> 41076 (-3, hash churn) | 41085 unchanged |
| group `src/system/SystemPage.tsx` | 10228 -> 11015 (+787) | 10243 -> 11030 (DQ6) |
| route `/system` | 51307 -> 52091 (+784) | 51328 -> 52112 (DQ6) |
| group `src/project/ProjectPage.tsx` | 12744 -> 12751 (churn) | 12744 -> 12751 |
| group `src/project/CharterEditor.tsx` | 5209 -> 5212 (churn) | 5209 -> 5212 |
| group `src/item/confirm.tsx` | 4995 -> 5002 (churn) | 4998 -> 5002 |
| route `/project` | 53823 -> 53827 (churn) | 53823 -> 53827 |

Hash-churn cap raises total 18 B of the 64 B RL2 allowance (coordinator ruling, journal 2026-11-29T16:22:59Z).

## 3. Measurements

### 3.1 DQ2: load CPU and bound used

- Measured (task 7, `e9099aac` body, 5 quiet short runs, macOS aarch64 release): steady load CPU mean **0.185 %** of a core, spread **0.167-0.198 %**. Debug 0.39-0.49 %.
- Mean x 2 = 0.37 % exceeded the 0.3 % stop line. Human ruled O1 (journal 2026-11-29T21:00:15Z): bound **0.37 % release, 3.7 % debug**. Last steady window at most 1.5 x first + 0.01 % (0.1 % debug). No limit or load change in this spec.
- Evidence runs (evidence-local "DQ2"): every run under the bound. Long soaks 0.167 % macOS, 0.154 % Linux.
- RSS bound 40 MiB in both profiles (release about 12.1 MiB, debug about 19.7 MiB). Growth bound 1 MiB short, 4 MiB long, Linux release short 5.55 MiB (section 3.4).

### 3.2 Long soaks (N2)

1800 s release, one after the other, nothing else running (evidence-local "Long soaks"). Both PASS.

| | macOS | Linux container |
|---|---|---|
| CPU breach start | about 3 min in (186 s), peak 0.188 %, R4.3 confirmed | about 3 min in, peak 0.195 %, R4.3 confirmed |
| Step-down | to rung 2, never restored | to rung 2, never restored |
| Time slowed | about 26 min | about 26 min |
| RSS breach | none | none |

The scripted load holds the 15 min CPU average just above the 0.15 % D9 limit, so the reader stays slowed by design (DQ2, N2). Own vs outside agreement: 30 self-samples each, all ok.

Amendment 2026-11-30: the human raised the CPU limit to 0.2 % of one core (`LIMIT_CPU_PPM = 2_000`): "Raise the CPU limit to 0.2%. No other changes." Record: [amendment-cpu-limit.md](./amendment-cpu-limit.md).

Amendment 2026-12-01: the short soak runs once per CI job, in the serial `PERNIX_SOAK_CPU=1` step only, not also in both `cargo test --workspace` runs. Record: [amendment-soak-once.md](./amendment-soak-once.md).

### 3.3 Top-3 CPU consumers (human request)

One quiet 40 s release run per variant with one activity switched off (scratch patch, not committed). Steady CPU in % of a core.

| Variant | Task 7 macOS | Evidence macOS (Δ) | Evidence Linux (Δ) |
|---|---|---|---|
| baseline | 0.187 | 0.219 | 0.174 |
| post off | 0.142 | 0.176 (-0.043) | 0.154 (-0.020) |
| `/api/system` off | 0.147 | 0.183 (-0.036) | 0.174 (0.000) |
| edit off | 0.157 | 0.179 (-0.040) | 0.191 (+0.017) |
| terminals off | 0.158 | 0.149 (-0.070) | 0.155 (-0.019) |
| watch off | 0.164 | 0.210 (-0.009) | 0.168 (-0.006) |
| hot agent off | 0.168 | 0.208 (-0.011) | 0.166 (-0.008) |
| SSE off | 0.185 | 0.174 (-0.045) | 0.136 (-0.038) |

Top three: task 7 macOS post, `/api/system` poll, edit. Evidence macOS terminals, SSE, post. Evidence Linux SSE, post, terminals. Noise: one run per variant and task 7's baseline spread was 0.031 points, so drops under about 0.03 are inside run noise. Post is in the top three every time.

### 3.4 Linux release short-run RSS growth (evidence F1)

- Evidence F1: 2 of 8 Linux release variant runs failed the 1 MiB short bound (post off 2.77 MiB, a single 2.66 MiB step at 10-15 s; SSE off 1.60 MiB).
- Warm-up rulings: O3 (`23987679`, end after the first write cycle) left a 5 s judged window with no write. O1 (`13eca50e`) ends warm-up after the first item edit and fails a short run unless the judged window is at least 15 s and holds a write.
- At `13eca50e`, Linux release run 1 failed: growth 1.51 MiB, a one-time step between 20 and 25 s with no write.
- Foreman ruled O1 (journal 2026-11-30T03:09:46Z): per-OS bound by the DQ2 rule. First set from 10 runs (largest 1 347 584 B, 2.57 MiB, `bfc40b65`). PR review widened it to the largest growth in every recorded Linux release short run: 2 908 160 B (post off, evidence F1), so `GROWTH_SHORT_LINUX_RELEASE` = 2 x that = **5.55 MiB**, under the 6 MiB stop line. The post-off scratch patch only removed the thread-post load, and unpatched runs show the same one-time steps (1.25-1.54 MiB), so the patch does not cause the step. Linux release short run only; macOS, Linux debug and the long run keep 1 MiB and 4 MiB.
- `MALLOC_ARENA_MAX=1` diagnostic (2 runs, scratch patch): growth 0 B, no step. Cause fits a second glibc malloc arena opening on a thread's first contended allocation. No product change.
- The 5.55 MiB bound covers every recorded Linux release short run, including the 1.51 MiB `13eca50e` run 1. A step larger than 2.77 MiB is unrecorded but not ruled out. No CI path runs the Linux release short soak: `build.yml` runs the short soak in debug, and `nightly.yml` runs the long soak only.

### 3.5 DQ4 allocator table (`319d639c` body)

Release `crates/pernix-daemon/tests/perf.rs`, base vs C3 `CountAlloc` as `#[global_allocator]`, 7 interleaved runs per row, medians. Gate **not tripped**: no row over +2 % of ceiling (max +1.12 %), daemon open +1.5 % of row (spread 13.9 %), render 1 MiB -6.4 % (spread 5.5 %). C3 kept, C3b not built.

| row | ceiling ms | base ms | base spread % | counted ms | Δ % of row | Δ % of ceiling |
|---|---|---|---|---|---|---|
| command (edit title, apply + save, mean of 200) | 50 | 9.994 | 8.6 | 9.98 | -0.1 | -0.03 |
| board read, 300 items, Human viewer with moves | 4 | 0.3546 | 3.4 | 0.3532 | -0.4 | -0.04 |
| search, 300 items | 1 | 0.06785 | 5.8 | 0.06703 | -1.2 | -0.08 |
| agent board_begin hold | 5 | 0.1409 | 16.9 | 0.1407 | -0.1 | -0.00 |
| agent board read, 300 items | 400 | 30.02 | 24.0 | 26.43 | -12.0 | -0.90 |
| item read with locks + prUrl, 211 events | 5 | 0.397 | 3.5 | 0.3951 | -0.5 | -0.04 |
| item read with unread, 214 events | 5 | 0.4538 | 5.7 | 0.4456 | -1.8 | -0.16 |
| mark read, 1 000 marks (mean of 20) | 20 | 6.557 | 16.1 | 6.765 | +3.2 | +1.04 |
| human post incl. marks write, 1 000 marks (mean of 20) | 50 | 16.98 | 14.3 | 16.33 | -3.8 | -1.30 |
| warm pass, 300 items (Core::open incl. repo open and scan) | 300 | 190 | 21.3 | 183 | -3.6 | -2.31 |
| event append (mean of 1000) | 0.02 | 0.001107 | 2.5 | 0.001103 | -0.4 | -0.02 |
| /healthz (mean of 1000) | 0.05 | 1.3e-05 | 15.4 | 1.3e-05 | +0.0 | +0.00 |
| item read, tampered (10 paths) | 40 | 23.59 | 9.0 | 24.04 | +1.9 | +1.12 |
| show changes, 10 paths | 100 | 42.98 | 22.6 | 41.79 | -2.8 | -1.19 |
| restore, 10 paths | 500 | 44.72 | 9.7 | 44.36 | -0.8 | -0.07 |
| render with lines, 64 KiB mixed (mean of 400) | 3 | 1.879 | 1.9 | 1.779 | -5.3 | -3.34 |
| render with lines, 1 MiB mixed (mean of 30) | 60 | 35.8 | 5.5 | 33.5 | -6.4 | -3.83 |
| daemon open, reads.json 10 000 marks | 20 | 2.565 | 13.9 | 2.603 | +1.5 | +0.19 |

### 3.6 Sample cost and idle

- macOS: 0.475 µs per sample (task 4), idle RSS 4 752 KiB.
- Linux (evidence M1, M2): about 2.1 µs per sample (`getrusage` 0.28 µs plus `/proc/self/statm` 1.8 µs), about 0.0000035 % of a core. Idle release `pernixd` RSS 6 468 kB at 65 s, CPU 0.0019 % of a core.

## 4. Deviations

From design.md:
- **DV1 (C8).** Component file is `web/src/system/FootprintFooter.tsx`, not `Footprint.tsx`: the latter collides with `footprint.ts` on case-insensitive disks (coordinator ruling msg_ca149d7a8a51).
- **DV2 (C1, P1).** A CPU and RSS breach starting on the same sample steps +2 rungs: one rung per breach start (coordinator ruling, journal 2026-11-29T16:07:13Z). Each limit has its own continued-breach clock (`260bd890`).
- **DV3 (C1, review F1).** When a hold ends, `cpu15` rebases to the sample that ended it, so the start burst and a cold scan stay out of the CPU breach check (human ruling, journal 2026-11-29T22:14:24Z; `4b18cc91`, design C1 line `2acc96f8`).
- **DV4 (C4).** Samples are stamped at the OS read, after the Orca step, not before it (`19817a3f`).
- **DV5 (C9, R1.8).** Linux outside CPU reads the process CPU clock (`clock_getcpuclockid`, ns), not `/proc/<pid>/stat` ticks; 10 ms tolerance kept (`1d693ddc`).
- **DV6 (C9, evidence F1).** Warm-up ends at the later of 20 % of the run (at least 10 s) and the first sample after the first item edit. A short run needs a judged window of at least 15 s with a write (`13eca50e`). Linux release short-run growth bound 5.55 MiB (section 3.4).
- **DV7 (C9).** The soak's SSE client is a raw `TcpStream`, not hyper (verify 7 note).

Files widened beyond design's list:
- `crates/pernix-api/Cargo.toml`: the `libc` target cfg widened from macOS to macOS and Linux (review F5). `libc` is the pinned workspace dependency `=0.2.191`, `default-features = false`. No version, feature or `Cargo.lock` change.
- `crates/pernix-cli/src/out.rs`, `crates/pernix-daemon/tests/logs.rs`, `crates/pernix-engine/tests/{core,liveness}.rs`: `footprint: None` and the new `Shared` fields in literals.
- `crates/pernix-daemon/tests/idle_allocs.rs` (real-counter test, tasks.md revision), `web/scripts/check-size.test.mjs` (cap pins), `web/e2e/fake/fixtures.ts`.

## 5. Stated limits

- **N1.** Short-run own-vs-outside agreement is weak: the 40 s run gets one own sample (start), so it covers RSS only. CPU agreement is proved by `own_sample_matches_outside`.
- **Serial soak step.** `PERNIX_SOAK_CPU=1 ... --test-threads=1` totals about 60 s for 3 tests (60.4-60.9 s, review round 3). R4.5 bounds the `soak` test alone (about 46 s debug).
- **Footer not checked against a real daemon.** No `web/e2e-daemon` test opens `/system` (evidence "Embed job"). The footer is e2e-checked against the web fake only, on every OS.
- **Long soak stays slowed.** Under the scripted load the reader steps down to rung 2 about 3 min in and is never restored (section 3.2).
- **macOS outside peak.** `crates/pernix-daemon/tests/support/usage.rs` peak is lifetime physical footprint, below RSS. Report-only.
- **NG5.** Breaches and step-down live in memory only. A restart starts at no step-down; the stderr line is the durable record.
- **Windows untested (RL6).** Cross-clippy only. Not run on Windows: sampling sources (`GetProcessTimes`, `K32GetProcessMemoryInfo` in `crates/pernix-api/src/meter_os.rs`); allocation counter (`CountAlloc` as `#[global_allocator]`, idle tick allocations); watchdog step-down and restore against a Windows daemon; System page footer against a Windows daemon; soak skips (its skip print is unobserved).

## 6. Incident: pnpm home store write

Verify 6 ran pnpm with `npm_config_store_dir` in scratch. pnpm 12 ignores `npm_config_*`, so its auto-install wrote `~/Library/pnpm/store/v11` (journal 2026-11-29T16:39:01Z). Ruled O1 (journal 2026-11-29T16:39:41Z): leave the store, nobody deletes under the home directory.

Binding fix for every later pnpm call, to carry into the next spec's goal:
1. `export pnpm_config_store_dir="$SCRATCH/pnpm-store"`, `pnpm_config_cache_dir="$SCRATCH/pnpm-cache"`, `pnpm_config_verify_deps_before_run=false`.
2. Dry check before any other pnpm call: `pnpm store path` must print the scratch path, else stop and ask.
3. `stat -f '%m %z' ~/Library/pnpm/store/v11/index.db` before and after every pnpm call. Any change: stop and ask.

Evidence runs after the fix: `index.db` unchanged (`1795970041 16187392`) before and after every pnpm call.

## 7. Follow-ups

- **FU1 Review nits left open.**
  - F3: the CPU row shows "Still measuring" forever when the CPU source fails (EH1 says "unavailable"). Needs a wire hint.
  - F5: recorded in section 4 (libc target cfg only), no change needed.
  - F7: CPU ppm divides by the wall-clock delta. A forward wall-clock step understates CPU for up to 15 min. `Sample.mono_ms` exists.
  - F11: after a mid-run rescan the footer shows "Over target" for one minute with no breach, then "Still measuring" for one minute, then "since start" for 15 min while the span starts at the rescan. No watchdog effect.
  - F14: start-phase soak failures say `pernixd exited mid-run`.
  - F15: the start-death report prints zeros as measurements.
  - F16: soak setup still panics before the report when no child exists yet.
- **FU2 Linux release short-run growth above 2.77 MiB** is unrecorded but not ruled out (section 3.4). Local only.
- **FU3 Footer e2e against a real daemon.** Add a `web/e2e-daemon` test that opens `/system`.
- **FU4 Nightly schedule.** `nightly.yml` is `workflow_dispatch` only (Q7, NG9). To turn it on, add under `on:`:
  ```yaml
    schedule:
      - cron: '0 3 * * *'
  ```
- **FU5 Pre-existing timing flakes under parallel load** (untouched code, passed on rerun): `crates/pernix-engine/tests/watch.rs` `long_item_replay_linear`, `spec_materialize` `dry_run_writes_nothing`, `crates/pernix-daemon/tests/bell_perf.rs:261`, `crates/pernix-cli/tests/login.rs:233`.
- **FU6 Evidence F2.** `pernix-cli` `orca_write` tests fail with ETXTBSY when `TMPDIR` and `CARGO_TARGET_DIR` are on different filesystems: `fake()` (`crates/pernix-cli/src/orca_write.rs:362`) falls back from a hard link to a copy, and a parallel fork holding its write fd makes exec fail. CI runners keep both on one filesystem.
- **FU7 Evidence F3.** `web/scripts/check-pm.test.mjs` needs a git work tree. A `git archive` export must be made a scratch git repo first.
- **FU8 Shared cargo target dir.** `$HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak` is left for the coordinator to remove after closeout.

## 8. CI evidence

Local run at `ae5dccf`, macOS aarch64 plus Linux `ubuntu:24.04` non-root container, reruns at `2398767`, `13eca50`, `bfc40b6`. Full record in [evidence-local.md](./evidence-local.md). No GitHub workflow was run.

| Job | Host | Totals |
|---|---|---|
| cargo | macOS | workspace 2160 / 0 / 5 ignored. All-features 2186 / 0 / 7. Serial soak step 3 / 0 |
| cargo subset | Linux | workspace 2161 / 0 / 4 (with `TMPDIR` on the target volume, F2). Serial soak step 3 / 0 |
| web | macOS | vitest 1415 passed. Playwright 1392 passed, 94 skipped, 0 failed |
| embed | macOS | `e2e:daemon` 12 passed, 1 skipped, 0 failed |
| windows | macOS host | cross-clippy only |
| long soak 1800 s | macOS, Linux | PASS both (section 3.2) |
| short soaks after F1 | macOS, Linux | 10 of 10 macOS; Linux debug 5 of 5, Linux release 5 of 5 at `bfc40b6` |
