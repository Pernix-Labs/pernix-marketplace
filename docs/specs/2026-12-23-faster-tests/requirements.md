---
status: approved
createdAt: 2026-12-23T06:06:51Z
updatedAt: 2026-12-23T06:20:34Z
approvedAt: 2026-12-23T06:21:55Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Faster tests: smaller fixtures, fewer repeats, no fixed waits

**Spec ID:** 2026-12-23-faster-tests

## Introduction

Item it_0291655b83. Do changes A1-A6, A8-A13 of spike it_7af0912706 report (attachment `it_7af0912706-report.md`). Test-only. Product code changes only as test seams for A5, A8, A9, A11; product defaults and behaviour unchanged. Each change stays inside the file list the report gives for it. Goal: shorter CI cargo and web jobs (report estimate: Windows cargo 28 → 21 min, web jobs 4-5 min shorter).

Coverage given up, accepted by human (thread th_a6a0c29b3d, item moved to planned):
- phone runs of screens that look the same on a phone (A1, A10, A13);
- allocation counts on Windows and macOS (A3);
- two of three `d1` seeds on pull requests; main keeps all three (A6).

## Facts

- **F1.** CI runs on `pull_request` (ubuntu-24.04, windows-2025) and on `push` to `main` (adds macos-15), for `cargo` and `web` jobs. (`.github/workflows/build.yml:2-6,31,78`)
- **F2.** Cargo job runs `cargo nextest run --workspace --all-features --locked`. (`.github/workflows/build.yml:58`)
- **F3.** Playwright runs every spec on projects `desktop` and `mobile` (393×852, `isMobile`, `hasTouch`); only `perf` ignored. 88 files in `web/e2e`, 50 specs mention `isMobile`. (`web/playwright.config.ts:26-40`)
- **F4.** `axe.spec.ts` loops every screen over `light` and `dark`, all WCAG rules both times. (`web/e2e/axe.spec.ts:49-51,64,162,381,391`)
- **F5.** `web/e2e` holds 19 `page.waitForTimeout` calls (report counted 25), in `drag` (6), `filters` (3), `item` (3), `w5-lazy` (2), `annotate-delete`, `form-edit`, `live`, `move-keyboard`, `w4-lazy` (1 each).
- **F6.** `web/e2e/fake.spec.ts`: 42 tests of the fake server; 40 use only `request` or `fake`.
- **F7.** daemon alloc `world()` builds `ITEMS = 300`, `EDITS = 200`; `ci_due_allocates_nothing` builds two worlds. Zero-bound tests: `ci_due_allocates_nothing`, `unchanged_orca_steps_and_healthz_allocate_nothing`, `meter_and_footprint_allocate_nothing`. (`crates/pernix-daemon/tests/alloc.rs:94-95,108-187,545-700`)
- **F8.** Allocation test binaries: `crates/pernix-daemon/tests/{alloc,watch_alloc,idle_allocs}.rs`, `crates/pernix-cli/tests/alloc.rs`, `crates/pernix-store/tests/alloc.rs`. CI cost: 37 s Ubuntu, 127 s macOS, 527 s Windows.
- **F9.** `index_behind.rs` builds a fresh `World::new()` per case (bare repo, clone, `Repo::open`s, ~100 git processes). Same pattern in `bootstrap.rs` case tables and `core.rs` `closed_repo_step_then_sync_reopens_it`. (`crates/pernix-store/tests/index_behind.rs:153-246`, `crates/pernix-engine/tests/core.rs:1658`)
- **F10.** `RING_CAP = 2048`; `ring_overflow_and_stalled_subscriber` sends ~2200 commands to overrun it. (`crates/pernix-engine/src/events.rs:21`, `crates/pernix-daemon/tests/events.rs:109-160`)
- **F11.** `STALL = 30 s`, passed as constant; test sleeps `sse::STALL + 3 s`. (`crates/pernix-api/src/sse.rs:18,242`, `crates/pernix-api/src/watch.rs:165`, `crates/pernix-daemon/tests/watch_stream.rs:154`)
- **F12.** CLI svc paths pass `Bounds::DEFAULT` (graceful 10 s, manager 5 s, kill 5 s); hang cases in `svc_ops.rs`, `svc_cli.rs`, `svc_install.rs` wait them out. `Bounds::FAST` exists for unit tests. (`crates/pernix-cli/src/svc.rs:272,397,522,613`, `crates/pernix-svc/src/stop.rs:30-36`)
- **F13.** `BUSY_LADDER_MS = [20, 40, 80, 160, 320, 640]`; `failed_auto_bind_reports_once` holds `.git/config.lock` on purpose (27-30 s). (`crates/pernix-store/src/git.rs:43`, `crates/pernix-engine/tests/core.rs:3352`)
- **F14.** `SEEDS: [u64; 3] = [1, 0x5052_4e58, 0xdead_beef]`, used by `d1` `s01_disjoint_items_never_lww` (200 rounds per seed). (`crates/pernix-store/src/testutil.rs:159`, `crates/pernix-store/tests/d1.rs:299-370`)
- **F15.** `bell.rs` sleeps 3 s at `:414` and `:635`. (`crates/pernix-daemon/tests/bell.rs`)
- **F16.** Spike baseline, CI run 51187161338 (commit 347849eb): nextest wall ubuntu 250 s, macOS 932 s, Windows 1218 s; Playwright step Ubuntu 9.9 min, Windows 12.2 min; macOS Playwright not measured.

## Goals

- **G1.** Cargo and web CI jobs shorter than spike baseline (F16), shown with numbers from this item's own CI runs.
- **G2.** Every check kept by this spec asserts what it asserts today. Only the coverage listed in Introduction is given up.
- **G3.** Product defaults (`RING_CAP`, `STALL`, `Bounds::DEFAULT`, `BUSY_LADDER_MS`) and product behaviour unchanged.
- **G4.** No fixed waits left at the places A8, A12 name.

## Non-goals

- **NG1.** A7 (resolve git once per process). Product change; task it_64d6ca2146.
- **NG2.** Changes outside the report's file list for each A-change, except the plumbing files named in Constraints (foreman ruling msg_340dc3f32ba2).
- **NG3.** Full one-by-one duplicate audit of Rust tests. Report did not do one.
- **NG4.** New tests, except where a seam needs one to keep the default tested (ruling "do not add more tests than necessary").
- **NG5.** Sleeps at `crates/pernix-daemon/tests/bell.rs:333,577,639,717` and `crates/pernix-daemon/tests/watch_stream.rs:90`. Not in A12's file list; each change keeps the report's file list (ruling on Q1).

## Requirements

### Requirement 1: Mobile Playwright project scope (A1)

1. WHEN `pnpm run e2e` runs THEN Playwright SHALL run on the `mobile` project only specs whose cases differ on a phone, plus a mobile smoke set covering board, item, nav and create form.
2. WHEN a spec is outside the mobile set THEN it SHALL still run on the `desktop` project.
3. The 44 tests that run today on mobile only SHALL still run.
4. Changes SHALL stay in `web/playwright.config.ts` and marks (list or tag) in the chosen specs.

### Requirement 2: fake.spec on desktop only (A13)

1. WHEN `pnpm run e2e` runs THEN `web/e2e/fake.spec.ts` SHALL run on the `desktop` project only.

### Requirement 3: axe scope (A10)

1. WHEN `axe.spec.ts` checks a screen in `dark` THEN it SHALL run only the `color-contrast` rule.
2. WHEN `axe.spec.ts` checks a screen in `light` on `desktop` THEN it SHALL run all rules it runs today.
3. WHEN the `mobile` project runs `axe.spec.ts` THEN it SHALL check only mobile-specific screens.

### Requirement 4: No fixed waits (A12)

1. `web/e2e` SHALL contain no `page.waitForTimeout` call. Each replaced wait SHALL wait on a condition (`expect.poll`, a locator assertion or `page.clock`).
2. `crates/pernix-daemon/tests/bell.rs:414,635` SHALL wait on a condition, not a fixed 3 s sleep.
3. WHEN a wait is replaced THEN the test SHALL keep its assertions.

### Requirement 5: Small alloc worlds (A2)

1. WHEN a zero-bound alloc test (F7) builds its world THEN the world SHALL hold about 10 items, not 300.
2. `ci_due_allocates_nothing` SHALL build one world and switch it to the PR case, not build two worlds.
3. Each zero-bound test SHALL still assert `(0, 0)` allocations.
4. Alloc tests with non-zero bounds SHALL keep today's world size.

### Requirement 6: Allocation tests on Linux only (A3)

1. WHEN CI runs on `ubuntu-24.04` (PR and main) THEN all allocation test binaries (F8) SHALL run.
2. WHEN CI runs on `windows-2025` or `macos-15` THEN the allocation test binaries SHALL not run.

### Requirement 7: Prepared world per test file (A4)

1. WHEN a case in `index_behind.rs`, `bootstrap.rs` or `core.rs` `closed_repo_step_then_sync_reopens_it` needs a starting world THEN it SHALL get a copy of a world prepared once per test binary, not a fresh build.
2. Each case SHALL start from the same state it starts from today, including all `.git` files.
3. Cases SHALL not share writable state: each case SHALL own its copy.

### Requirement 8: Event ring seam (A5)

1. A test SHALL set the event ring size through `Core::seam_ring_cap`, a method gated by feature `seams`, not a `Config` field. Default stays `RING_CAP` (`2048`).
2. WHEN `ring_overflow_and_stalled_subscriber` runs THEN it SHALL set a small ring (report: 64) and overrun it.
3. WHEN no ring size is given THEN `Core` SHALL use `2048`.

### Requirement 9: SSE stall seam (A8)

1. The watch stream SHALL take its stall bound as an `App` value with default `sse::STALL` (30 s).
2. WHEN `watch_stream.rs` tests the stall disconnect THEN it SHALL set a short bound (report: 1 s) and wait on the disconnect, not sleep `STALL + 3 s`.
3. WHEN no bound is given THEN the stream SHALL use `STALL`.

### Requirement 10: svc hang bounds seam (A9)

1. WHEN the CLI is built with feature `fake` and the test sets the fast-bounds switch THEN svc paths (`crates/pernix-cli/src/svc.rs:272,397,522,613`) SHALL use `Bounds::FAST`.
2. IF the CLI is built without `fake` THEN svc paths SHALL use `Bounds::DEFAULT` and SHALL not read the switch.
3. The hang tests `kill_through_kill_proven_when_both_hang`, `kill_refused_after_pid_record_start_rewritten`, `fallback_manager_stop_when_graceful_hangs` SHALL stay and keep their step-order assertions.

### Requirement 11: Busy ladder seam (A11)

1. Under feature `seams`, a test SHALL be able to set a short busy ladder.
2. WHEN `failed_auto_bind_reports_once` and `bind_login_rescans_when_the_machine_write_fails` run THEN they SHALL use the short ladder.
3. IF `seams` is off THEN `BUSY_LADDER_MS` SHALL be `[20, 40, 80, 160, 320, 640]`.

### Requirement 12: d1 seeds (A6)

1. WHEN CI runs for a `pull_request` THEN `s01_disjoint_items_never_lww` SHALL run one seed, the first entry of `SEEDS`.
2. WHEN CI runs for a `push` to `main` THEN it SHALL run all three seeds.
3. WHEN the one-seed switch is unset (local runs) THEN it SHALL run all three seeds.

### Requirement 13: CI job time comparison

1. WHEN the item's PR CI completes THEN the PR body SHALL show a table of nextest wall and Playwright step time for Ubuntu and Windows, spike baseline (F16) next to this item's PR run, with run ids.
2. The table SHALL mark macOS as not measured. The coordinator SHALL add macOS numbers from the first `main` run after merge in its final report.
3. The PR body SHALL list the coverage given up (Introduction) and what is unverified.
4. This item fixes no defect: the R13 table, the coverage given up and the unverified list SHALL replace the defect section (repro, cause, red-before test) the item's PR-body rule asks for.

## Constraints

- Change only files in the report's list for each A-change (NG2). Product files only: `crates/pernix-engine/src/events.rs`, `crates/pernix-api/src/{sse,watch}.rs`, `crates/pernix-cli/src/svc.rs`, `crates/pernix-svc/src/stop.rs`, `crates/pernix-store/src/git.rs`, and `crates/pernix-store/src/testutil.rs` (test util), plus `.github/workflows/build.yml` for A3/A6 switches.
- Plumbing files allowed beyond the report lists (foreman ruling msg_340dc3f32ba2): `crates/pernix-engine/src/core.rs`, `crates/pernix-engine/Cargo.toml`, `crates/pernix-api/src/{lib,routes}.rs`, `crates/pernix-daemon/src/main.rs`, `crates/pernix-daemon/tests/support/mod.rs`, `crates/pernix-daemon/tests/svc_ops.rs`, `crates/pernix-cli/src/lib.rs`, `crates/pernix-store/src/lib.rs`, `crates/pernix-store/Cargo.toml` (new `seams` feature), `web/e2e/clock.ts`. Plumbing only: no behaviour or default change. Seams exist only in test builds.
- Task it_64d6ca2146 changes `crates/pernix-store/src/git.rs` at the same time. This spec's `git.rs` change stays limited to the busy-ladder seam (R11).
- No new dependency, action or tool. pnpm only.
- No test that depends on wall-clock time, sleeps or fixed timeouts (item rule).
- Verify: `cargo test --workspace --all-features --no-fail-fast`, `cargo fmt --check`, every CI clippy line (`.github/workflows/build.yml:50-53`), web tests and typecheck.
- Item repo rules apply (scratch dirs, fakes only, no live pernixd or orca, headless only, no CI reruns by workers).

## Changelog

- 2026-12-23: first draft.
- 2026-12-23: coordinator rulings folded: Q1 O1 (NG5), Q2 O1 (R13.1-2), Q3 O1 (R13.4); Open questions removed.
- 2026-12-23: foreman ruling msg_340dc3f32ba2 folded: plumbing files (NG2, Constraints), R8.1 `Core::seam_ring_cap`, `git.rs` overlap with it_64d6ca2146 (Constraints).
