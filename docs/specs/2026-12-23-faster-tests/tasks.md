---
status: approved
createdAt: 2026-12-23T06:24:00Z
updatedAt: 2026-12-28T13:18:41Z
approvedAt: 2026-12-23T06:28:28Z
completedAt: 2026-12-24T14:29:59Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Faster tests: smaller fixtures, fewer repeats, no fixed waits

**Spec ID:** 2026-12-23-faster-tests
**Requirements:** [requirements.md](./requirements.md) (approved, R1-R13)
**Design:** [design.md](./design.md) (approved, C1-C13)
**Item:** it_0291655b83

## DAG shape

```
1 ──> 3
2 ──> 3
4   5   6   7   8   9   10   11   12      (roots, no deps)
```

- 11 roots run in parallel. Only 3 waits (on 1 and 2: both write `crates/pernix-engine/tests/core.rs` or need `Scratch::copy_of`).
- Every task `Isolation: worktree`: own child worktree from the spec branch, merged back on done. Own scratch `CARGO_TARGET_DIR` per worker.
- Live workers <= 4. Each Rust worker needs one full scratch target dir, verifiers count too: check free disk (8 GiB rule) before each start.
- One PR for the whole spec. No release, bump or tag.
- R13 CI time table: coordinator closeout at PR time (design C13). No task.

Owners of files more than one change touches:

| File | Written by |
| --- | --- |
| `crates/pernix-engine/tests/core.rs` | 1, then 3 |
| `crates/pernix-store/src/testutil.rs` | 2 only |
| `crates/pernix-store/src/git.rs` | 1 only, ladder seam only (it_64d6ca2146 edits it too) |
| `crates/pernix-engine/Cargo.toml` | 1 only |
| `crates/pernix-daemon/tests/support/mod.rs` | 5 only |
| `.github/workflows/build.yml` | 9 only |

### Requirements to tasks

| Task | Change | Requirements | Design |
| --- | --- | --- | --- |
| 1 | A11 | R11.1-R11.3 | C11 |
| 2 | A4 (store) | R7.1-R7.3 | C7 |
| 3 | A4 (engine) | R7.1-R7.3 | C7 |
| 4 | A5 | R8.1-R8.3 | C8 |
| 5 | A8 | R9.1-R9.3 | C9 |
| 6 | A9 | R10.1-R10.3 | C10 |
| 7 | A2 | R5.1-R5.4 | C5 |
| 8 | A12 (Rust) | R4.2, R4.3 | C4 |
| 9 | A3, A6 | R6.1, R6.2, R12.1-R12.3 | C6, C12 |
| 10 | A1, A13 | R1.1-R1.4, R2.1 | C1 |
| 11 | A10 | R3.1-R3.3 | C2 |
| 12 | A12 (web) | R4.1, R4.3 | C3 |

## All tasks

### Rules

- Read first: requirements Introduction, Facts, Goals, Non-goals, Constraints; the design component of your task; this section; STANDARDS of your dispatch.
- Spike report (source of A-changes): `pernix item download it_7af0912706 it_7af0912706-report.md -o <scratch dir>/report.md`. Real `pernix` only for that.
- Test-only. Product defaults (`RING_CAP`, `STALL`, `Bounds::DEFAULT`, `BUSY_LADDER_MS`) and product behaviour unchanged (G3). Seams exist only in test builds (`seams` / `fake` features, `#[doc(hidden)]` test fields).
- Each kept test keeps every assertion it has today (G2, R4.3). No new test (NG4).
- Write only files in Files. Compiler or a failing test names another file (for example a full struct literal of `Env`, `Opts` or `Daemon` elsewhere) -> `orca orchestration ask` first.
- Line numbers in docs move. Find code by symbol name. Code contradicts design -> ask, never guess.
- No test may depend on wall clock, sleep or fixed timeout. Condition waits poll with a cap and assert with state in the message.
- Never call real `orca` (except `orca orchestration` mail), `claude`, `agy`, `opencode`. Never touch installed `pernixd`, its login service or data dir, `~/.local/bin`, `~/Library/LaunchAgents`. Never `gh auth`. Loopback listeners only. Headless only.
- No new dependency, action or tool. pnpm only.
- Quoted heredocs only (`<<'EOF'`). Commit on your branch, small plain messages, no co-author line. Add files by name. No push, PR, rebase, tag, CI run or rerun.
- Committed text: no real user name, home path, private repo name, token-shaped text.
- Scratch: one dir from `mktemp -d`. Delete at end with `rm -rf` on its literal printed path, own command.
- Long commands: `caffeinate -i -s timeout 3600 <command>`. `pmset -g batt` per run: below 30 % -> ask. Free disk below 8 GiB -> ask.
- Agents: worker and verifier `claude:claude-opus-5-5:medium` (item). Verifier gives all findings in one round.

### Rust gates (tasks 1-9)

`export PATH="$HOME/.cargo/bin:$PATH"`, `CARGO_TARGET_DIR=<scratch>/target`. Explicit `unset CLAUDE_CONFIG_DIR` and `unset` of each `ORCA_*` var. Then:

1. `cargo fmt --all --check`
2. Every clippy line of `.github/workflows/build.yml` (`cargo clippy ...` lines and `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc ...`). The default-features line proves seams compile out.
3. Before daemon tests: `cargo build -p pernix-orca --features fake --bin fake-orca`, `cargo build -p pernix-store --features fake --bins`, `cargo build -p pernix-cli --bin pernix`.
4. `cargo test -p <each crate the task touches> --all-features --no-fail-fast`, plus the task's named tests.
5. Task touching `pernix-store`, `pernix-cli` or `pernix-svc` product code: also `cargo test -p <that crate>` without `--all-features` (defaults hold).

Report in `worker_done`: wall time of each changed test before and after (from `cargo test` output or `--nocapture` timing), same machine.

### Web gates (tasks 10-12)

Node 22.18.0. Once per shell:

```sh
export pnpm_config_store_dir=<scratch>/pnpm-store
export pnpm_config_cache_dir=<scratch>/pnpm-cache
export pnpm_config_verify_deps_before_run=false
```

pnpm 12.18.0 through its `bin/pnpm.mjs` with node (corepack shim broken); wrapper only in scratch. `pnpm store path` must print scratch. `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`, one command each: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, `pnpm test`, `pnpm run build`, `pnpm run e2e:install` once, `pnpm run e2e` (whole suite, both projects). Never two suites or a build and a suite in one checkout.

Report in `worker_done`: Playwright test count and wall time per project, before and after.

### Before the PR (coordinator)

All tasks merged back: full `cargo test --workspace --all-features --no-fail-fast`, Rust and web gates once on the spec branch. PR body per R13 (design C13).

## Tasks

- [x] 1 Busy ladder seam (A11)
  - Files: crates/pernix-store/src/git.rs, crates/pernix-store/src/lib.rs, crates/pernix-store/Cargo.toml, crates/pernix-engine/Cargo.toml, crates/pernix-engine/tests/core.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: lock tests stop waiting out the real git busy ladder. Read requirements R11, F13, design C11.
  - Steps:
    1. `crates/pernix-store/Cargo.toml`: `seams = []` with a comment naming the busy ladder. `crates/pernix-engine/Cargo.toml`: engine `seams` becomes `["pernix-store/seams"]`.
    2. `git.rs`: `#[cfg(feature = "seams")] thread_local! LADDER: Cell<&'static [u64]>` = `&BUSY_LADDER_MS`, beside `THREAD_SPAWNS`. `fn ladder() -> &'static [u64]`: thread-local under `seams`, `&BUSY_LADDER_MS` otherwise. `exec` iterates `ladder()`. `#[cfg(feature = "seams")] #[doc(hidden)] pub fn seam_short_busy_ladder()` sets `&[1; 6]`.
    3. `lib.rs`: re-export `seam_short_busy_ladder` under `seams`.
    4. `crates/pernix-engine/tests/core.rs`: first line of `failed_auto_bind_reports_once` and `bind_login_rescans_when_the_machine_write_fails` calls `pernix_store::seam_short_busy_ladder()`. Nothing else in this file.
  - Limit: `git.rs` diff = `LADDER`, `ladder()`, the `exec` loop line, `seam_short_busy_ladder`. Nothing in `Git::resolve` or other code (it_64d6ca2146 changes it). `BUSY_LADDER_MS` value unchanged.
  - Acceptance: Rust gates green. Both tests pass, each under 5 s (today 27-30 s for the first). `cargo test -p pernix-store` without features builds and passes. `git diff main -- crates/pernix-store/src/git.rs` holds only the 4 parts above.

- [x] 2 Prepared world copy in store tests (A4, store part)
  - Files: crates/pernix-store/src/testutil.rs, crates/pernix-store/tests/index_behind.rs, crates/pernix-store/tests/bootstrap.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: per-case worlds become copies of one template built once per test function. Read requirements R7, F9, design C7 (all of it, including table and Rule).
  - Steps:
    1. `testutil.rs`: `Scratch::copy_of(template: &Scratch) -> Scratch` as design C7 steps 1-3: fresh `Scratch::new()`, recursive std `fs` copy keeping mtimes (`File::set_modified`), path rewrite in every copied file outside `objects/` dirs (native, `/`-separated, backslash-escaped forms of the template root). Short doc comment. `#![allow(dead_code)]` stays.
    2. `index_behind.rs`: `World::template()` (today's `World::new()` body) and `World::from(&template)` (copy, re-rooted `bare`/`main`/`data`/`index`/`old_index`, `b` reopened with `open(&s, &b_main, 3)`). Convert exactly the sites of the design C7 table: `index_behind_is_joined`, `index_in_step_is_left_alone`, `folder_gone_and_repair_cut_keeps_the_pending_item`, `quarantine_lines_survive_a_failed_write`, `old_pending_index_does_not_replace_a_newer_write`, `gc_after_a_cut_repair_keeps_the_pending_item`, helper `closed_until_the_object_is_back`. `World::running()`, `sealed_behind`, `late_for_a_seal`, single-world tests and `copy_dir` stay as they are. `open_cut_at_any_git_command_is_finished_by_the_next` stays unconverted (Q3).
    3. `bootstrap.rs` `staged_file_of_a_lost_user_worktree_never_reaches_the_board`: template = `s.repo("r")`, first `open`, `worktree remove --force .pernix`. Each case copies it. `.GIT` case-fold check reads the template's `main`.
    4. A case changes result because copied index is stat-dirty -> `copy_of` runs `git update-index -q --refresh` in each copied worktree (design C7 "Stat risk"). Say in `worker_done` whether it was needed.
  - Acceptance: Rust gates green for `pernix-store`. Every converted test passes with unchanged assertions, each case owns its copy (R7.3). `worker_done` lists each converted test with before/after wall time.

- [x] 3 Prepared world copy in engine core.rs (A4, engine part)
  - Deps: 1, 2
  - Files: crates/pernix-engine/tests/core.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: `closed_repo_step_then_sync_reopens_it` copies two prepared templates instead of building each case's setup. Read requirements R7, design C7 bullet "`core.rs` `closed_repo_step_then_sync_reopens_it`". Uses `Scratch::copy_of` from task 2 (`testutil.rs` is `#[path]`-included at the top of this file).
  - Steps:
    1. Before the `chunks(4)` loop build two templates, `opened = false` and `opened = true` (bare, seed, pending root, cores `a` and `b` with items k1-k4, all cores dropped).
    2. Test-local `Env::copy_of(&template)`: `Scratch::copy_of` plus the template's `TestClock` values and `TestEntropy::n`, so new ids never collide with template items.
    3. Each `check` takes its copy. Templates shared read-only across scoped threads. No repo reopened at copy time.
  - Limit: change only this test and its local helpers. Task 1's two `seam_short_busy_ladder()` lines stay.
  - Acceptance: Rust gates green for `pernix-engine`. Test passes with every case and assertion unchanged. `worker_done`: before/after wall time.

- [x] 4 Event ring seam (A5)
  - Files: crates/pernix-engine/src/events.rs, crates/pernix-engine/src/core.rs, crates/pernix-daemon/tests/events.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: ring overflow test overruns a 64-slot ring, not 2048. Read requirements R8, F10, design C8.
  - Steps:
    1. `events.rs`: `EventLog` gains `cap: usize`. `EventLog::new` sets `cap = RING_CAP`, channel as today. `push` compares with `self.cap`. `pub(crate) fn set_cap(&mut self, cap)`: assert `tx.receiver_count() == 0`, set `cap`, rebuild `tx` with `broadcast::channel(cap)`, trim `ring` to `cap`. Positions and `boot` kept.
    2. `core.rs`: `#[cfg(feature = "seams")] pub fn seam_ring_cap(&mut self, cap: usize)` beside `seam_panic_next_bell_job`, calls `self.log.set_cap(cap)`. No `Config` field (ruling Q2).
    3. `crates/pernix-daemon/tests/events.rs` `ring_overflow_and_stalled_subscriber`: `const CAP: usize = 64`. After `d.start()`, before any stream opens, `core.lock().seam_ring_cap(CAP)`. Loop bound `RING_CAP` -> `CAP`. Drop the `RING_CAP` import.
  - Acceptance: Rust gates green for `pernix-engine`, `pernix-daemon`. Unit test at `events.rs` `EventLog::new` still fills `RING_CAP` (R8.3). `RING_CAP` still `2048`.

- [x] 5 SSE stall seam (A8)
  - Files: crates/pernix-api/src/watch.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-daemon/src/main.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/watch_stream.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: stall disconnect test uses a 1 s bound and waits on the disconnect, not `STALL + 3 s`. Read requirements R9, F11, design C9.
  - Steps:
    1. `lib.rs`: `#[doc(hidden)] Opts::stall: Option<Duration>` ("Test seam: watch stall bound; `None` = `sse::STALL`"), like `meter_gap_ms`. `App::stall: Duration = opts.stall.unwrap_or(sse::STALL)`. `routes.rs` only if `App` is built or read there.
    2. `watch.rs`: the stall call passes `app.stall`. `sse.rs` unchanged.
    3. `main.rs`: `stall: None`.
    4. `support/mod.rs`: `Daemon` gains `pub stall: Option<Duration>` (default `None`), forwarded into `Opts` like `meter_gap_ms`.
    5. `watch_stream.rs` `stalled_watch_reader_is_disconnected_after_the_bound`: `d.stall = Some(Duration::from_secs(1))`. Replace the sleep, without reading the socket, by a poll of the core (50 ms, 10 s cap) until the engine holds no live arm for terminal A. Then existing EOF read and "commands never delayed" assertion unchanged. Engine has no read for that state -> ask, do not add product code.
  - Limit: `watch_stream.rs:90` sleep stays (NG5).
  - Acceptance: Rust gates green for `pernix-api`, `pernix-daemon`. Test passes under 5 s (today over 33 s). `sse.rs` unit test still uses `STALL`.

- [x] 6 svc hang bounds seam (A9)
  - Files: crates/pernix-svc/src/stop.rs, crates/pernix-cli/src/svc.rs, crates/pernix-cli/src/lib.rs, crates/pernix-daemon/tests/svc_ops.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: svc hang tests use short bounds in fake builds. Read requirements R10, F12, design C10 (F12 correction: no public `Bounds::FAST` today).
  - Steps:
    1. `stop.rs`: `pub const Bounds::FAST`: graceful 1 s, manager 1 s, kill 2 s, identity 15 s, poll 100 ms. Doc comment: test bound, fake builds only. `swap::tests::FAST` unchanged.
    2. `lib.rs`: `Env::pernix_test_svc_fast: Option<OsString>`, doc like `pernix_test_kill_ms`. `Env::from_os` fills it from `PERNIX_TEST_SVC_FAST` only under `#[cfg(feature = "fake")]`, else `None`.
    3. `svc.rs`: `fn bounds(env: &Env) -> Bounds` (`cfg!(feature = "fake") && env.pernix_test_svc_fast.is_some()` -> `FAST`, else `DEFAULT`). Use at the 4 `Bounds::DEFAULT` sites (one via `env`, three via `ctx.env`).
    4. `svc_ops.rs`: `fallback_manager_stop_when_graceful_hangs`, `kill_through_kill_proven_when_both_hang`, `kill_refused_after_pid_record_start_rewritten` call `s.cli_env(&fast, ...)` with `fast = Env { pernix_test_svc_fast: Some("1".into()), ..s.env.clone() }`. Step-order and output asserts stay. `t.elapsed() >= 10 s` -> `>= Bounds::FAST.graceful`. No OS env var set.
  - Limit: `svc_cli.rs`, `svc_install.rs` unchanged (install-lock bound is not `Bounds`).
  - Acceptance: Rust gates green for `pernix-svc`, `pernix-cli`, `pernix-daemon`. `cargo test -p pernix-cli` without features passes. Tripwire `crates/pernix-svc/tests/tripwire.rs` green. Three tests each under 10 s.

- [x] 7 Small alloc worlds (A2)
  - Files: crates/pernix-daemon/tests/alloc.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: zero-bound alloc tests build a 10-item world, one world for `ci_due_allocates_nothing`. Read requirements R5, F7, design C5.
  - Steps:
    1. `world(s, pr)` -> `world(s, pr, items, edits)`. `const SMALL: (usize, usize) = (10, 10)` (or two args, worker's pick).
    2. `ci_due_allocates_nothing`, `unchanged_orca_steps_and_healthz_allocate_nothing`, `meter_and_footprint_allocate_nothing` pass `SMALL`. Other callers pass `(ITEMS, EDITS)` (R5.4).
    3. `ci_due_allocates_nothing`: one `world(&s, false, SMALL)`, assert not due and count, then `to_pr(&mut core, id)`, assert due and count. Both `(0, 0)` asserts and messages stay.
  - Acceptance: Rust gates green for `pernix-daemon` (`cargo test -p pernix-daemon --all-features --test alloc` at least, then the crate). Every zero-bound test still asserts `(0, 0)`.

- [x] 8 bell.rs condition waits (A12, Rust)
  - Files: crates/pernix-daemon/tests/bell.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: two fixed 3 s sleeps become condition waits. Read requirements R4.2, R4.3, F15, NG5, design C4.
  - Steps:
    1. Sleep after `settle(&d, want)` (F15 `:414`): delete. `settle` already waits.
    2. Orca-absent sleep (F15 `:635`): after `d.clock.advance(SETTLE)`, poll (50 ms, 10 s cap, `until_sends` shape) until W's bell key shows the cycle folded: `!inflight` and the outcome `Watch::fold_bell` records for a failed ring. Name the field from `fold_bell`. Then `assert!(sends(&d).is_empty())` unchanged. No test read for that state -> ask, no product code.
  - Limit: other sleeps in `bell.rs` stay (NG5).
  - Acceptance: Rust gates green for `pernix-daemon` (`--test bell` at least). No `sleep` at the two sites. Both tests keep their assertions. Run each changed test 20 times (`for` loop, own commands): all pass.

- [x] 9 CI switches: alloc binaries on Linux only, one d1 seed on PRs (A3, A6)
  - Files: .github/workflows/build.yml, crates/pernix-store/tests/d1.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: nextest skips F8 alloc binaries on Windows and macOS. PRs run one `d1` seed, `main` and local runs all three. Read requirements R6, R12, F8, F14, design C6, C12.
  - Steps:
    1. `build.yml`: replace the `cargo nextest run --workspace --all-features --locked` step with the design C6 block (filter on `runner.os != 'Linux'`, `env: PERNIX_TEST_ONE_SEED`). Exactly the 5 F8 binaries. One comment line naming A3 and A6. No other step changes.
    2. `d1.rs` `s01_disjoint_items_never_lww`: `let seeds = if std::env::var("PERNIX_TEST_ONE_SEED").as_deref() == Ok("1") { &SEEDS[..1] } else { &SEEDS[..] };`, loop over `seeds`. Compare with `"1"`: empty means all seeds. `testutil.rs` unchanged.
    3. If `cargo-nextest` is installed locally: `cargo nextest list --workspace --all-features -E 'not (<the C6 filter>)'` lists none of the 5 binaries and still lists `pernix-engine::watch_alloc`, `pernix-orca::alloc`, `pernix-rules::alloc`. Not installed: say so, do not install.
  - Acceptance: YAML parses (`python3 -c 'import yaml'` if available, else `ruby -ryaml`, else say unchecked). Rust gates green for `pernix-store`. `PERNIX_TEST_ONE_SEED=1 cargo test -p pernix-store --all-features --test d1 s01` runs one seed, unset runs three (show timings). CI itself is not run (coordinator).

- [x] 10 Mobile project scope, fake.spec desktop only (A1, A13)
  - Files: web/playwright.config.ts
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: `mobile` project runs only specs that differ on a phone plus smoke set. Read requirements R1, R2, F3, design C1.
  - Steps:
    1. Project `mobile`: computed `testMatch` at config load. Read `web/e2e/*.spec.ts` with `node:fs`. Keep a spec if its source matches `/\bisMobile\b|viewportSize\(\)/`. Union smoke set `["board", "item", "nav", "form-create"]`. Drop `perf.spec.ts`. Project `desktop` unchanged. One comment line naming A1.
    2. `fake.spec.ts` drops out by the rule (R2). No separate rule.
    3. Compare the computed list with design C1 "Today's match (51 specs)". Different -> list differences in `worker_done`. A spec with a `!isMobile` skip missing from the list -> ask.
  - Acceptance: web gates green. `pnpm exec playwright test --list --project=mobile` holds no `fake.spec.ts` and every test that today runs on mobile only (44 tests, R1.3). Desktop list identical to before (`--list --project=desktop`, diff before/after).

- [x] 11 axe scope (A10)
  - Files: web/e2e/axe.spec.ts
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: dark scans check `color-contrast` only. Mobile checks only mobile-specific screens. Read requirements R3, F4, design C2.
  - Steps:
    1. `scan(page, path, scheme)`: `light` keeps `.withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])`. `dark` uses `.withRules(["color-contrast"])`. Every caller passes its scheme, doc-marks test passes the scheme of each of its two scans.
    2. `MOBILE_PAGES = new Set(["/board", `/items/${ID}`])`. A test runs on `mobile` only if it reads `isMobile` or is a `PAGES` entry in `MOBILE_PAGES`. Every other test starts with `test.skip(isMobile, "same screen as desktop (A10)")`.
  - Acceptance: web gates green. Light desktop scans run the same rule set as before (R3.2). `--list --project=mobile` for `axe.spec.ts` shows only the design C2 mobile screens as runnable.

- [x] 12 No fixed waits in web e2e (A12, web)
  - Files: web/e2e/clock.ts, web/e2e/annotate-delete.spec.ts, web/e2e/drag.spec.ts, web/e2e/filters.spec.ts, web/e2e/form-edit.spec.ts, web/e2e/item.spec.ts, web/e2e/live.spec.ts, web/e2e/move-keyboard.spec.ts, web/e2e/w4-lazy.spec.ts, web/e2e/w5-lazy.spec.ts
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: all 19 `page.waitForTimeout` calls become condition waits. Read requirements R4.1, R4.3, F5, design C3.
  - Steps:
    1. `clock.ts`: `settled(page, fake)`: `page.evaluate(() => fetch("/healthz"))`, then `expect.poll` until `fake.requests` holds it. Short comment: earlier requests are on the wire before the barrier.
    2. Confirm each site's class in code first (T1 timer debounce, T2 absence of a request or late answer, T3 web-first assertion follows). Site guards something else -> ask.
    3. T1 (`form-edit`, `live`, `move-keyboard`): install `page.clock` before navigation, replace wait with `advance(page, fake, <debounce> + 1)`.
    4. T2 (`annotate-delete`, `drag` x6, `filters` x2, `item` x3, `w4-lazy`, `w5-lazy` x2): `await settled(page, fake)`.
    5. T3 (`filters`, the `expectShown` site): delete the wait.
  - Acceptance: web gates green. `grep -rn waitForTimeout web/e2e` empty. Each changed test keeps its assertions. Each changed test run with `--repeat-each=20` on desktop: all pass.

## Changelog

- 2026-12-23: first draft.
- 2026-12-23: coordinator ruling: Live workers <= 4 (85 GiB free, verifiers count, 8 GiB check stays).
