---
status: approved
createdAt: 2026-12-23T06:40:00Z
updatedAt: 2026-12-23T10:36:59Z
approvedAt: 2026-12-23T10:38:50Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Faster tests: smaller fixtures, fewer repeats, no fixed waits

**Spec ID:** 2026-12-23-faster-tests

## Preconditions

- Worktree at PR head. `BASE=$(git merge-base HEAD origin/main)`. Base checkout: `git worktree add <scratch>/base $BASE` (removed after run).
- Scratch: `S=$(mktemp -d)`. `CARGO_TARGET_DIR=$S/target`. `pnpm_config_store_dir=$S/pnpm-store`, `pnpm_config_cache_dir=$S/pnpm-cache`, `pnpm_config_verify_deps_before_run=false`. `pnpm store path` prints scratch.
- Env: explicit `unset CLAUDE_CONFIG_DIR` plus one `unset` line per `ORCA_*` var. `export PATH="$HOME/.cargo/bin:$PATH"`. Cargo jobs under `caffeinate -i -s` and a hard `timeout`. `pmset -g batt` per evidence job, stop below 30 %.
- `cargo-nextest` (CI version): `cargo install --locked --root $S/tools cargo-nextest --version 0.9.154`, `export PATH="$S/tools/bin:$PATH"`.
- Fakes only: `cargo build -p pernix-orca --features fake --bin fake-orca`, `cargo build -p pernix-store --features fake --bins`, `cargo build -p pernix-cli --bin pernix`. No live pernixd, orca, socket. Headless Playwright only.
- In `web/`: `pnpm install --frozen-lockfile`, `pnpm run build`, `pnpm run e2e:install`. e2e serves `web/dist`: rebuild after every `web/src` edit or revert. No `--` after `pnpm run e2e` (pnpm 12 passes it through, filters ignored).
- "Diff" below = `git diff $BASE...HEAD -- <path>`.
- Record per case: command, exit code, pass/skip counts, wall time.

## Cases

### TC1 Mobile Playwright scope

Covers: R1.1-R1.4, R2.1

1. Head and base: `pnpm run e2e --list --project=mobile > mobile.txt`, same for `--project=desktop`.
2. Diff the two `desktop` lists.
3. Head `mobile.txt`: check spec set equals C1 match list (56): keep-rule `/\bisMobile\b|viewportSize\(\)|\bproject\.name\b/` plus smoke set `board`, `item`, `nav`, `form-create` and layout set `project-history`. Check no `fake.spec.ts`, no `perf.spec.ts`.
4. Base: `grep -ln "skip(!isMobile" web/e2e/*.spec.ts`. Each test in those specs with a `!isMobile` skip (44) is in head `mobile.txt`.
5. Head `desktop.txt` contains `fake.spec.ts`, 42 tests.
6. Diff `--stat` over `web/`: config change only in `web/playwright.config.ts`. No spec edited for scope marks.
7. `pnpm run e2e --project=mobile`.

Expected: desktop lists identical. Mobile spec set equals C1 list, 56 specs. All 44 mobile-only tests listed. fake.spec on desktop only. Mobile run green, no new failures vs base.

### TC2 axe scope

Covers: R3.1-R3.3

1. Read head `scan()` in `web/e2e/axe.spec.ts`: `light` keeps `.withTags(["wcag2a","wcag2aa","wcag21a","wcag21aa"])`, `dark` uses `.withRules(["color-contrast"])`. Every caller passes its scheme, doc-marks test both scans.
2. `pnpm run e2e axe.spec.ts --list` head and base, both projects. Desktop test names identical.
3. Mobile list: only `MOBILE_PAGES` entries (`/board`, `/items/<ID>`) and the `isMobile` tests (Auto Merge menu, Auto Approve menu, Settings Network access, W5 states, offline board). Others skip with `same screen as desktop (A10)`.
4. `pnpm run e2e axe.spec.ts`.
5. Mutation, scratch only: set one dark-scheme text color token in `web/src` to the dark background color. Run `axe.spec.ts --project=desktop`. Revert with `git checkout` on that file.

Expected: steps 1-4 as listed, run green. Step 5: dark scan fails on `color-contrast`, then passes after revert.

### TC3 No fixed waits in web e2e

Covers: R4.1, R4.3

1. `grep -rn "waitForTimeout" web/e2e` on head.
2. Diff the 9 F5 specs: no `expect` line removed except a replaced wait. Each former site now uses `advance(page, fake, …)` (T1), `settled(page, fake)` (T2), or nothing before a web-first assertion (T3) per C3.
3. Read `settled` in `web/e2e/clock.ts`: barrier `fetch("/healthz")` then `expect.poll` on `fake.requests`. No timeout literal used as a wait.
4. `pnpm run e2e annotate-delete drag filters form-edit item live move-keyboard w4-lazy w5-lazy --repeat-each=5`.
5. Mutation, scratch only: in `live.spec.ts` test "item page re-reads only on its own item's events" change `fake.emit(event(other.id))` to `fake.emit(event(e.id))`. `pnpm run e2e live.spec.ts -g "re-reads only on its own"`. Revert.

Expected: step 1 no match. Step 4 all pass, zero flakes in 5 repeats. Step 5 fails on both projects at the first `expect(reads(fake, get)).toBe(n)` (`advance` + `settled` window catches a debounced re-read).

### TC4 bell.rs condition waits

Covers: R4.2, R4.3

1. Diff `crates/pernix-daemon/tests/bell.rs`: no `sleep(Duration::from_secs(3))` at former `:414`, `:635`. `:635` site polls (50 ms, 10 s cap) a `fold_bell` field. `assert!(sends(&d).is_empty())` and other asserts unchanged. Sleeps at NG5 lines untouched.
2. `cargo nextest run -p pernix-daemon --all-features --test bell`.
3. Mutation, scratch only: at the `:635` site make the fake orca answer the ring (bell sent). Rerun. Revert.

Expected: step 2 green, both former sites finish well under 3 s each. Step 3 fails at `sends(&d).is_empty()` or the poll cap, not silently green.

### TC5 Small alloc worlds

Covers: R5.1-R5.4

1. Diff `crates/pernix-daemon/tests/alloc.rs`: `world(s, pr, items, edits)`, `SMALL = (10, 10)` used only by the three F7 zero-bound tests. Callers at former `:265`, `:439` pass `(ITEMS, EDITS)`. `ITEMS = 300`, `EDITS = 200` unchanged.
2. `ci_due_allocates_nothing`: one `world(` call, then `to_pr`. Both `(0, 0)` asserts and messages present.
3. `cargo nextest run -p pernix-daemon --all-features --test alloc`. Compare wall time with base.
4. Mutation, scratch only: add `let _v: Vec<u8> = Vec::with_capacity(1);` inside the counted section of `ci_due_allocates_nothing` PR half. Rerun. Revert.

Expected: steps 1-2 as listed. Step 3 green, faster than base. Step 4 fails on the `(0, 0)` assert.

### TC6 CI switches in build.yml

Covers: R6.1, R6.2, R12.1, R12.2

1. Diff `.github/workflows/build.yml`: only the nextest step changed (C6). `runner.os != 'Linux'` adds the `-E 'not (...)'` filter naming exactly the 5 F8 binaries. `env: PERNIX_TEST_ONE_SEED` is `'1'` on `pull_request`, `''` otherwise. Doc and soak steps unchanged.
2. Locally: `cargo nextest list --workspace --all-features -E '<filter from step 1>'` vs the same without `-E`. Diff of binary ids.
3. PR CI run, read only (`gh run view <id> --log`, no rerun): Ubuntu nextest log lists `pernix-daemon::alloc` etc. Windows log lists none of the 5. `pernix-engine::watch_alloc`, `pernix-orca::alloc`, `pernix-rules::alloc` run on Windows.
4. Same PR run: nextest step env shows `PERNIX_TEST_ONE_SEED: 1` on both OS.

Expected: filter removes exactly the 5 F8 binaries, nothing else. CI logs match. Main-push behaviour (R6.1 main, R12.2) verified from the first `main` run after merge by the coordinator, listed as unverified in the PR body.

### TC7 Prepared world per test

Covers: R7.1-R7.3

1. Read `Scratch::copy_of` in `crates/pernix-store/src/testutil.rs`: fresh root per call, recursive copy with mtimes, path rewrite (native, `/`, backslash-escaped) outside `objects/`.
2. Diff `index_behind.rs`, `bootstrap.rs`, `core.rs`: converted sites exactly C7 table plus `staged_file_of_a_lost_user_worktree_never_reaches_the_board` and `closed_repo_step_then_sync_reopens_it`. Each case calls `copy_of`/`from`/`Env::copy_of`. Template never mutated after build. Case asserts unchanged.
3. `cargo nextest run -p pernix-store --all-features --test index_behind --test bootstrap` and `cargo nextest run -p pernix-engine --all-features --test core closed_repo_step_then_sync_reopens_it`. Compare wall time with base.
4. Isolation: run step 3 with `--no-capture` twice in a row and with `cargo test ... -- --test-threads=8`. Then `ls` scratch roots under the system temp dir left behind.
5. Mutation, scratch only: in `copy_of` skip the path rewrite. Rerun `index_behind_is_joined`. Revert.

Expected: step 3 green, faster than base. Step 4 green both ways, no leaked temp dirs. Step 5 fails (copy fidelity is asserted by the cases themselves).

### TC8 Event ring seam

Covers: R8.1, R8.2

1. Read `crates/pernix-engine/src/core.rs`: `seam_ring_cap` under `#[cfg(feature = "seams")]`. No new `Config` field.
2. Diff `crates/pernix-daemon/tests/events.rs`: `const CAP: usize = 128`, `core.lock().seam_ring_cap(CAP)` after `d.start()` before any stream, loop bound `CAP`. Overflow and stalled-subscriber asserts unchanged.
3. `cargo nextest run -p pernix-daemon --all-features --test events ring_overflow_and_stalled_subscriber`.
4. Mutation, scratch only: loop condition `events < ids.len() * 2` (no small events: only the 40 big frames go to the stalled stream, under its 64 buffer, no overrun). Rerun. Revert.

Expected: step 3 green. Step 4 fails the `event: resync` count assert (1, not 2).

### TC9 SSE stall seam

Covers: R9.1, R9.2

1. Read `crates/pernix-api/src/{lib,watch}.rs`: `Opts::stall: Option<Duration>` `#[doc(hidden)]`, `App::stall = opts.stall.unwrap_or(sse::STALL)`, `watch.rs` passes `app.stall`.
2. Diff `crates/pernix-daemon/tests/watch_stream.rs`: `d.stall = Some(1 s)`. `STALL + 3 s` sleep gone, replaced by core poll (50 ms, 10 s cap). EOF read and "commands never delayed" assert unchanged. `:90` sleep untouched (NG5).
3. `cargo nextest run -p pernix-daemon --all-features --test watch_stream stalled_watch_reader_is_disconnected_after_the_bound`.
4. Mutation, scratch only: set `d.stall = None`. Rerun under `timeout 60`.

Expected: step 3 green in a few seconds (base ~33 s). Step 4 fails at the 10 s poll cap with state in the message.

### TC10 svc hang bounds seam

Covers: R10.1, R10.3

1. Read `crates/pernix-svc/src/stop.rs`: `pub const Bounds::FAST` (graceful 1 s, manager 1 s, kill 2 s, identity 15 s, poll 100 ms).
2. Read `crates/pernix-cli/src/svc.rs`: `bounds(env)` used at the four F12 sites.
3. Diff `crates/pernix-daemon/tests/svc_ops.rs`: the 3 named tests use `s.cli_env(&fast, …)`. Step-order and output asserts unchanged. `>= 10 s` became `>= Bounds::FAST.graceful`. No OS env var set.
4. `cargo nextest run -p pernix-daemon --all-features --test svc_ops kill_through_kill_proven_when_both_hang kill_refused_after_pid_record_start_rewritten fallback_manager_stop_when_graceful_hangs`. Compare wall time with base.
5. `cargo test -p pernix-svc --test tripwire`.

Expected: step 4 green, each test seconds not tens of seconds. Tripwire green.

### TC11 Busy ladder seam

Covers: R11.1, R11.2

1. Read `crates/pernix-store/src/git.rs` diff: only `LADDER` thread-local, `ladder()`, the `exec` loop line, `seam_short_busy_ladder` (all `seams`-gated). Nothing in `Git::resolve`.
2. `crates/pernix-store/Cargo.toml` has `seams = []`. `crates/pernix-engine/Cargo.toml` has `seams = ["pernix-store/seams"]`.
3. `cargo nextest run -p pernix-engine --all-features --test core failed_auto_bind_reports_once bind_login_rescans_when_the_machine_write_fails`. Compare wall time with base (27-30 s).
4. Mutation, scratch only: drop the `seam_short_busy_ladder()` line from `failed_auto_bind_reports_once`. Rerun. Revert.

Expected: step 3 green, each test a few seconds. Step 4 green but back to base time (seam is the only speedup, asserts unchanged).

### TC12 d1 seeds switch

Covers: R12.1-R12.3

1. Read `crates/pernix-store/tests/d1.rs` `s01_disjoint_items_never_lww`: `&SEEDS[..1]` only when var equals `"1"`. `SEEDS` in `testutil.rs` unchanged.
2. Run `cargo nextest run -p pernix-store --all-features --test d1 s01_disjoint_items_never_lww` three times: var unset, `PERNIX_TEST_ONE_SEED=1`, `PERNIX_TEST_ONE_SEED=`.
3. Mutation, scratch only: make seed index 0 body fail on purpose (assert false when `seed == SEEDS[0]`). Run with `=1`. Then make seed index 2 fail, run with `=1` and unset. Revert.

Expected: step 2 all green, `=1` about a third of unset time, empty equals unset. Step 3: seed 0 failure caught with `=1`. Seed 2 failure missed with `=1`, caught unset.

### TC13 Defaults unchanged in non-seams build

Covers: R8.3, R9.3, R10.2, R11.3

1. Diff shows no change to `RING_CAP = 2048` (`events.rs:21`), `STALL` (`sse.rs:18`), `Bounds::DEFAULT` (`stop.rs`), `BUSY_LADDER_MS` (`git.rs:43`).
2. `crates/pernix-daemon/src/main.rs` passes `stall: None`. No product caller of `seam_ring_cap` or `seam_short_busy_ladder` (`grep -rn` outside `tests/` and `#[cfg]` blocks).
3. `PERNIX_TEST_SVC_FAST` read only under `#[cfg(feature = "fake")]` in `crates/pernix-cli/src/lib.rs`. `bounds()` guards with `cfg!(feature = "fake")`.
4. `cargo clippy --workspace --all-targets --locked -- -D warnings` (default features).
5. `cargo build -p pernix-cli --bin pernix` (no features). `nm`/`strings` the binary: `PERNIX_TEST_SVC_FAST` absent.
6. `cargo test -p pernix-store` and `cargo test -p pernix-cli` without `--all-features`. `cargo test -p pernix-engine --lib events` (RING_CAP test). `cargo test -p pernix-api --lib sse` (STALL test).

Expected: all green. String absent from non-fake binary.

### TC14 Full gate, no check lost

Covers: R1.2, R5.3, R7.2, R10.3

1. Head and base: `cargo nextest list --workspace --all-features --locked`. Diff test names.
2. `git diff --stat $BASE...HEAD`: every file in requirements Constraints (product, plumbing, report lists) or the specs dir. No `package.json`, lockfile, or new dependency.
3. `cargo fmt --all --check`. Every clippy line of `build.yml:50-53`.
4. `cargo test --workspace --all-features --no-fail-fast`.
5. `pnpm run typecheck`, `pnpm run lint`, `pnpm run e2e`, `pnpm exec vitest run scripts/check-pm.test.mjs`.

Expected: test name lists identical. Diff stat inside allowed files. All gates exit 0.

### TC15 PR body table

Covers: R13.1-R13.4

1. `gh pr view <PR> --json body` (read only).
2. Open each run id in the table with `gh run view <id>`. Check nextest "Summary [ N s]" and Playwright step times for Ubuntu and Windows match the logs. Check baseline row equals F16 with run 51187161338.

Expected: table with baseline and PR run side by side, both run ids, macOS marked not measured. Coverage given up and unverified list present. No defect section. Numbers match logs. Every PR number below its F16 baseline (G1), else listed as a finding.

## Changelog

- 2026-12-23: first draft.
- 2026-12-23: TC1 mobile set = revised C1 (56 specs, `project.name`, layout set `project-history`). TC8 CAP 64 -> 128 (ruling msg_be8e50c1c915).
- 2026-12-23: QA run 1 fixes: TC3 step 5 and TC8 step 4 mutations replaced (old ones could not fail). Preconditions: nextest in scratch, `pnpm run build` before e2e. No `--` in e2e commands. check-pm through vitest.
