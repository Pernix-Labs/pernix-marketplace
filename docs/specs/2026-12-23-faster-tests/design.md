---
status: approved
createdAt: 2026-12-23T06:17:28Z
updatedAt: 2026-12-23T06:52:00Z
approvedAt: 2026-12-23T06:52:16Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Faster tests: smaller fixtures, fewer repeats, no fixed waits

**Spec ID:** 2026-12-23-faster-tests
**Requirements:** [requirements.md](./requirements.md)

## Overview

Test-only work, A1-A6, A8-A13 of spike report `it_7af0912706-report.md`. Four seams (R8-R11) follow existing patterns: `#[cfg(feature = "seams")]` `Core::seam_*` methods, `#[doc(hidden)] Opts::<x>: Option<_>` test seams, and `pernix_cli::Env` fields that only `fake` builds honour. Every seam is off by default: product reads the same constant it reads today. CI switches (R6, R12) live in `.github/workflows/build.yml` on the nextest step. Web scope (R1-R3) lives in `web/playwright.config.ts` and `web/e2e/axe.spec.ts`.

Some seams need plumbing files outside the report's per-change lists, allowed by ruling Q1. Each one is listed under its component.

```mermaid
flowchart LR
  subgraph test["test sets"]
    T5["events.rs: core.seam_ring_cap(64)"]
    T8["watch_stream.rs: Daemon.stall = 1 s"]
    T9["svc_ops.rs: Env.pernix_test_svc_fast"]
    T11["core.rs: seam_short_busy_ladder()"]
  end
  subgraph prod["product reads (default when unset)"]
    P5["EventLog.cap (RING_CAP 2048)"]
    P8["App.stall (sse::STALL 30 s)"]
    P9["svc::bounds(env) (Bounds::DEFAULT)"]
    P11["Git::exec ladder (BUSY_LADDER_MS)"]
  end
  T5 -->|"feature seams"| P5
  T8 -->|"Opts.stall"| P8
  T9 -->|"feature fake"| P9
  T11 -->|"feature seams, thread-local"| P11
```

## Code reuse

- **`Core::seam_*` pattern** (`crates/pernix-engine/src/core.rs:3719-3742`): R8 adds `seam_ring_cap` beside `seam_panic_next_bell_job`.
- **`Opts` test seams** (`crates/pernix-api/src/lib.rs:69-97`, `listen_every`, `meter_gap_ms`): R9 adds `stall` the same way. Daemon test support already forwards `meter_gap_ms` (`crates/pernix-daemon/tests/support/mod.rs`).
- **`pernix_cli::Env` test fields honoured only by `fake`** (`crates/pernix-cli/src/lib.rs:51-57`, `pernix_test_kill_ms` read at `crates/pernix-cli/src/spec.rs:316-323`): R10 copies this shape.
- **`Svc::cli_env`** (`crates/pernix-daemon/tests/support/mod.rs:1289`): runs the CLI in process with a given `Env`. R10 tests pass a cloned `Env` with the switch set. No OS env var.
- **`THREAD_SPAWNS` thread-local** (`crates/pernix-store/src/git.rs:33-37`): R11 thread-local ladder follows it.
- **`web/e2e/clock.ts` `advance`**: R4 debounce sites step `page.clock` through it.
- **`bell.rs` helpers `folded`, `until_sends`** (`crates/pernix-daemon/tests/bell.rs:86-108`): R4.2 polls reuse their 50 ms / 10 s cap loop shape.
- **`alloc.rs` `to_pr`** (`crates/pernix-daemon/tests/alloc.rs:190`): R5.2 switches one world to the PR case.
- **`testutil.rs` `Scratch`** (`crates/pernix-store/src/testutil.rs`): shared by store tests (`tests/support/mod.rs`) and engine tests (`#[path]` include, `crates/pernix-engine/tests/core.rs:4`). R7 copy helper goes here, so both get it. `#![allow(dead_code)]` already covers binaries that do not use it.
- **`EventLog::new` unit test** (`crates/pernix-engine/src/events.rs:485-489`): keeps default `RING_CAP` tested (R8.3). No new test.

## Components and interfaces

### C1. Mobile project scope (R1, R2)

- **File:** `web/playwright.config.ts`.
- **Mechanism:** computed `testMatch` list on project `mobile`. At config load, read `web/e2e/*.spec.ts` (`node:fs`). Keep a spec if its source matches `/\bisMobile\b|viewportSize\(\)|\bproject\.name\b/`. Union with smoke set `["board", "item", "nav", "form-create"]` and layout set `["project-history"]`. Drop `perf.spec.ts`. Project `desktop` unchanged.
- **Why three patterns:** specs branch on a phone by fixture (`isMobile`), by size (`viewportSize()`) or by project (`info.project.name === "mobile"`, `!==`).
- **Layout set:** specs that detect the phone layout from the page at run time. No source pattern finds them, so they are named. Today only `project-history` (`:47` `tabs(page).isVisible()`, used at `:49,138`). A new spec of this kind must be added to the set by hand.
- **Today's match (56 specs):** a11y, annotate, approvals, assign, axe, board, board-height, budget, card-tips, copy, description-notes, docs-page, drag, drag-start, filters, focus-same-path, foreman, form-create, form-guard, icon-sheet, image-dialog, item, item-move-lazy, live, messages, move-keyboard, move-mobile, nav, needs, nested, note-plus, path-links, popup, popup-focus, project, project-charter, project-history, remote, reports, role-agents, routes, session, settings, states, swipe, system, tabs-fit, tasks-progress, term-links, theme, threads, threads-guard, threads-lazy, w4-lazy, w5-lazy, confirm. Six of them (board-height, budget, card-tips, drag, move-keyboard, popup-focus) skip every case on mobile today. They match the rule and cost only skip records.
- **Added by this rule:** annotate, foreman, session, theme (`project.name`), project-history (layout set). a11y also reads `project.name` (`:64`) and was in already. theme has no phone-only assertion (one test skips on mobile, one runs the same). It joins by the pattern, and an exception would cost more than its one test.
- **Checked against all 81 non-perf specs.** The 25 left out have no phone branch, so they run on `desktop` only: annotate-delete, attachments, badge, choose-agent, connection, copy-popup, dag-override, diagram, docs, docs-lazy, fake, form-edit, form-images, form-lazy, limit, listen, markdown, open, pickers, repo-login, review-safety, revoke, stages, threads-compose, upload-safety. markdown sets its own widths with `setViewportSize`, the same on both projects.
- **Why computed, not a static list:** a new spec that branches on `isMobile`, `viewportSize()` or `project.name` joins the phone run without a config edit. No tags in specs.
- **R1.3:** every spec with a `!isMobile` skip (24 specs, 44 tests) reads `isMobile`, so it stays in.
- **R2:** `fake.spec.ts` has no match, so it runs on `desktop` only. No separate rule.
- **Expected cut:** about 24 % of mobile runs by static `test(` count (636 of 841 lines stay, `perf` not counted). That is less than the report's 4.4 min because file granularity keeps every case of a spec that branches once.

### C2. axe scope (R3)

- **File:** `web/e2e/axe.spec.ts`.
- `scan(page, path, scheme)`: `light` keeps `.withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])`. `dark` uses `.withRules(["color-contrast"])`. Every caller passes its `scheme`. The doc-marks test (`:296`) passes the scheme of each of its two scans.
- **Mobile screens:** a test runs on `mobile` only if it reads `isMobile` (Auto Merge menu, Auto Approve menu, Settings Network access R6.9, W5 states, offline board) or is a `PAGES` entry in `MOBILE_PAGES = new Set(["/board", `/items/${ID}`])`. Every other test starts with `test.skip(isMobile, "same screen as desktop (A10)")`.

### C3. No fixed waits in web e2e (R4.1, R4.3)

- **Files:** the 9 specs of F5, plus `web/e2e/clock.ts` (Q1 ruling).
- **Class T1, a timer debounce guards the absence.** Install `page.clock` before navigation. Replace the wait with `advance(page, fake, <debounce> + 1)`. Sites: `form-edit:178` (item reader debounce), `live:98` (300 ms), `move-keyboard:172` (300 ms).
- **Class T2, absence of a request after an action or a late answer.** New `settled(page, fake)` in `web/e2e/clock.ts` that waits on a barrier request: `page.evaluate(() => fetch("/healthz"))`, then `expect.poll` until `fake.requests` holds it. A request the page issued earlier is on the wire before the barrier. Sites: `annotate-delete:145`, `drag:140,392,424,477,492,657`, `filters:550,567`, `item:606,754,830`, `w4-lazy:116`, `w5-lazy:141,159`.
- **Class T3, a web-first assertion follows anyway.** Delete the wait. Site: `filters:590` (`expectShown` retries).
- Each test keeps its assertions. The worker confirms each site's class in code before replacing it. A site whose wait guards something else gets an `ask`, not a guess.

### C4. bell.rs condition waits (R4.2)

- **File:** `crates/pernix-daemon/tests/bell.rs`.
- **`:414`:** delete the 3 s sleep. `settle(&d, want)` already waits for `want` sends and a folded ring. The daemon clock is the test's `TestClock`, so no later cycle starts without `d.clock.advance`.
- **`:635` (orca absent):** after `d.clock.advance(SETTLE)`, poll (50 ms, 10 s cap, `until_sends` shape) until W's bell key shows the cycle folded: `!inflight` and an outcome recorded by `Watch::fold_bell` for the failed ring. The worker names the field from `fold_bell`. Then `assert!(sends(&d).is_empty())` unchanged.
- `:333,577,639,717` and `watch_stream.rs:90` stay (NG5).

### C5. Small alloc worlds (R5)

- **File:** `crates/pernix-daemon/tests/alloc.rs`.
- `world(s, pr)` becomes `world(s, pr, items, edits)`. `const SMALL: (usize, usize) = (10, 10)`.
- Zero-bound tests `ci_due_allocates_nothing`, `unchanged_orca_steps_and_healthz_allocate_nothing`, `meter_and_footprint_allocate_nothing` pass `SMALL`. Callers at `:265` and `:439` pass `(ITEMS, EDITS)` (R5.4).
- `ci_due_allocates_nothing`: one `world(&s, false, SMALL)`, then assert not due and count. Then `to_pr(&mut core, id)`, assert due and count. Both `(0, 0)` asserts and messages stay.

### C6. Allocation binaries on Linux only (R6)

- **File:** `.github/workflows/build.yml:58` (nextest step). A nextest filter, no `cfg`, so local runs on every OS keep them.

```yaml
      - run: >-
          cargo nextest run --workspace --all-features --locked
          ${{ runner.os != 'Linux' && '-E ''not (binary_id(pernix-daemon::alloc) | binary_id(pernix-daemon::watch_alloc) | binary_id(pernix-daemon::idle_allocs) | binary_id(pernix-cli::alloc) | binary_id(pernix-store::alloc))''' || '' }}
        env:
          PERNIX_TEST_ONE_SEED: ${{ github.event_name == 'pull_request' && '1' || '' }}
```

- Exactly the F8 binaries. `pernix-engine::watch_alloc`, `pernix-orca::alloc` and `pernix-rules::alloc` are not in F8 and still run on every OS.
- `cargo test --doc` and the soak step are unchanged.

### C7. Prepared world per test (R7)

- **Helper:** `Scratch::copy_of(template: &Scratch) -> Scratch` in `crates/pernix-store/src/testutil.rs`.
  1. `Scratch::new()` for a fresh root.
  2. Recursive std `fs` copy of every file and dir under `template.root`, keeping mtimes (`File::set_modified`).
  3. Path rewrite: in every copied file outside `objects/` dirs whose bytes contain the template root, replace it with the new root. Three forms: native, `/`-separated, and backslash-escaped (git config and JSON on Windows). This covers worktree `.git` files, `worktrees/*/gitdir`, `remote.origin.url`, scratch `.gitconfig`, and data-dir files that hold repo paths.
- **Stat risk:** copied files get new inode and ctime, so git sees index entries as stat-dirty. If a case's result changes because of that, the helper also runs `git update-index -q --refresh` in each copied worktree. That changes cached stat data only, never index entries.
- **Rule:** convert only a world built per case inside a loop or case table. Under nextest every test is its own process, so a single-world test gains nothing and would pay a template build plus a copy. Single-world tests stay as they are (for example `index_behind.rs:324,336,347,398`).
- **Cost model (rough, git processes):** `World::new()` ≈ 100 (report F3). A copy costs no git process. Reopening `b` in the copy ≈ 20 (one `Repo::open`). For a test with N cases: today N × 100, converted 100 + N × 20, saving ≈ 80N − 100.
- **`index_behind.rs`:** `World::template() -> World` = today's `World::new()` body, built once at the top of the converted test. `World::from(&template)`: `Scratch::copy_of`, `bare`/`main`/`data`/`index`/`old_index` re-rooted, and `b` reopened with `open(&s, &b_main, 3)`. Converted sites, confirmed against the code today:

  | Site | Test | Cases | Saving ≈ |
  | --- | --- | --- | --- |
  | `:283` | `index_behind_is_joined` | 9 (`ways`) | 620 |
  | `:313` | `index_in_step_is_left_alone` | 5 (`ways`) | 300 |
  | `:666` | `folder_gone_and_repair_cut_keeps_the_pending_item` | 4 (`glob`) | 220 |
  | `:978` | `quarantine_lines_survive_a_failed_write` | 2 (`reset`) | 60 |
  | `:1096` | `old_pending_index_does_not_replace_a_newer_write` | 2 (`gone`) | 60 |
  | `:1135` | `gc_after_a_cut_repair_keeps_the_pending_item` | 2 (`glob`) | 60 |
  | `:1160` | helper `closed_until_the_object_is_back`, called by 3 tests (`:1183,1188,1195`) | 2 (`gone`) each | 60 each |

  The 2-case sites save little. They are converted because the rule says per-case worlds, and the saving is still positive. `World::running()`, `sealed_behind` and `late_for_a_seal` loops keep a fresh build, because they need A's live in-memory `Repo`.
- **Existing precedent:** `index_behind.rs:1053` `copy_dir` already copies a `.git` dir with plain `fs`. `Scratch::copy_of` does the same and adds mtimes and the path rewrite. `copy_dir` stays as is.
- **`bootstrap.rs` `staged_file_of_a_lost_user_worktree_never_reaches_the_board`:** template = `s.repo("r")`, first `open`, then `worktree remove --force .pernix`. Each case copies it. The `.GIT` case-fold check reads the template's `main`. Today each case runs `repo` (≈5) plus `open` (≈20) plus `worktree remove` (1). Converted: one setup, then copies. Saving ≈ 26 × (cases run − 1): ≈ 104 with 5 cases, ≈ 52 on case-sensitive disks where 2 cases `continue`.
- **`core.rs` `closed_repo_step_then_sync_reopens_it`:** two templates built before the `chunks(4)` loop, `opened = false` and `opened = true` (bare, seed, pending root, plus cores `a` and `b` with items k1-k4, all dropped). Each `check` takes `Env::copy_of(&template)`: `Scratch::copy_of` plus the template's `TestClock` values and `TestEntropy::n`, so new ids never collide with template items. Templates are shared read-only across the scoped threads (R7.3). No repo is reopened at copy time, because each case opens its own `Core` today. Setup per case today: ≈ 5 (`opened = false`, 6 cases) and ≈ 100 (`opened = true`, two cores with creates and syncs, 17 cases). Saving ≈ 16 × 100 + 5 × 5 ≈ 1600 of the test's 5618 (report F3).
- **Scope:** "once per test binary" (R7.1) is implemented as once per test function (Q3 ruling).

### C8. Event ring seam (R8)

- **Files:** `crates/pernix-engine/src/events.rs`, `crates/pernix-engine/src/core.rs` (Q1, Q2 rulings), `crates/pernix-daemon/tests/events.rs`.
- `EventLog` gains `cap: usize`. `EventLog::new(boot)` sets `cap = RING_CAP` and `broadcast::channel(RING_CAP)` as today. `push` compares with `self.cap`.
- `pub(crate) fn EventLog::set_cap(&mut self, cap)`: asserts `tx.receiver_count() == 0`, sets `cap`, rebuilds `tx` with `broadcast::channel(cap)`, and trims `ring` to `cap`. Positions and `boot` are kept.
- `#[cfg(feature = "seams")] pub fn Core::seam_ring_cap(&mut self, cap: usize)` calls `self.log.set_cap(cap)`.
- Test: after `d.start()` and before any stream opens, `core.lock().seam_ring_cap(CAP)` with `const CAP: usize = 64`. The loop bound `RING_CAP` becomes `CAP`. The `RING_CAP` import goes.
- Default: no call, so `RING_CAP` applies. The `events.rs:485` unit test still fills `RING_CAP`.

### C9. SSE stall seam (R9)

- **Files:** `crates/pernix-api/src/watch.rs:165`, plus `crates/pernix-api/src/lib.rs`, `crates/pernix-api/src/routes.rs`, `crates/pernix-daemon/src/main.rs` and `crates/pernix-daemon/tests/support/mod.rs` (Q1 ruling), plus `crates/pernix-daemon/tests/watch_stream.rs`. `sse.rs` is unchanged: `:242` is a unit test that passes `STALL` itself.
- `Opts::stall: Option<Duration>` (`#[doc(hidden)]`, "Test seam: watch stall bound; `None` = `sse::STALL`"). `App::stall: Duration = opts.stall.unwrap_or(sse::STALL)`. `watch.rs:165` passes `app.stall`. `main.rs` passes `stall: None`.
- `support::Daemon` gains `pub stall: Option<Duration>` (default `None`), forwarded like `meter_gap_ms`.
- Test `stalled_watch_reader_is_disconnected_after_the_bound`: `d.stall = Some(Duration::from_secs(1))`. The sleep is replaced, without reading the socket, by a poll of the core (50 ms, 10 s cap) until the engine holds no live arm for terminal A (the `Live` the abort path drops). Then the existing EOF read and the "commands never delayed" assertion run unchanged.

### C10. svc hang bounds seam (R10)

- **Files:** `crates/pernix-svc/src/stop.rs`, `crates/pernix-cli/src/svc.rs`, plus `crates/pernix-cli/src/lib.rs` and `crates/pernix-daemon/tests/svc_ops.rs` (Q1 ruling).
- F12 is wrong on one point: no public `Bounds::FAST` exists. `swap::tests::FAST` (200 ms, `pub(crate)`, `cfg(test)`) is too tight for real processes. New `pub const Bounds::FAST`: graceful 1 s, manager 1 s, kill 2 s, identity 15 s, poll 100 ms. Identity and poll equal `DEFAULT`, since they end early on success. Only the hang waits shrink.
- `Env::pernix_test_svc_fast: Option<OsString>`. The field always exists so daemon tests compile without `fake`. `Env::from_os` fills it from `PERNIX_TEST_SVC_FAST` only under `#[cfg(feature = "fake")]`, so non-fake builds never read the variable (R10.2).
- `svc.rs`: `fn bounds(env: &Env) -> Bounds { if cfg!(feature = "fake") && env.pernix_test_svc_fast.is_some() { Bounds::FAST } else { Bounds::DEFAULT } }`. Used at `:272` (via `env`) and `:397,522,613` (via `ctx.env`).
- Tests: `fallback_manager_stop_when_graceful_hangs`, `kill_through_kill_proven_when_both_hang` and `kill_refused_after_pid_record_start_rewritten` call `s.cli_env(&fast, ...)` with `fast = Env { pernix_test_svc_fast: Some("1".into()), ..s.env.clone() }`. Step-order and output asserts stay. `t.elapsed() >= 10 s` becomes `>= Bounds::FAST.graceful`.
- Not covered: `svc_cli.rs:192` waits the R4.3 install-lock bound (15 s). That is not `Bounds` and is outside A9.

### C11. Busy ladder seam (R11)

- **Files:** `crates/pernix-store/src/git.rs`, `crates/pernix-engine/tests/core.rs`, plus `crates/pernix-store/src/lib.rs`, `crates/pernix-store/Cargo.toml` and `crates/pernix-engine/Cargo.toml` (Q1 ruling).
- pernix-store has no `seams` feature today, only `fake`. Add `seams = []` to `crates/pernix-store/Cargo.toml`. In pernix-engine, `seams = ["pernix-store/seams"]`. Engine dev-deps already turn on engine `seams`.
- `git.rs`: `#[cfg(feature = "seams")] thread_local! { static LADDER: Cell<&'static [u64]> = Cell::new(&BUSY_LADDER_MS) }`. `fn ladder() -> &'static [u64]` returns the thread-local under `seams` and `&BUSY_LADDER_MS` otherwise. `exec` iterates `ladder()`. `#[cfg(feature = "seams")] pub fn seam_short_busy_ladder()` sets `&[1; 6]`: the same 6 retries and the same `GitBusy` after them, with 1 ms sleeps. Re-exported from `lib.rs` under `seams`.
- Shared file: task it_64d6ca2146 changes `crates/pernix-store/src/git.rs` at the same time. This spec's `git.rs` change stays limited to the busy-ladder seam: the `LADDER` thread-local, `ladder()`, the `exec` loop line and `seam_short_busy_ladder`. Nothing in `Git::resolve` or the other code it_64d6ca2146 changes.
- Thread-local, not global: `cargo test` runs tests as threads of one process, and other tests keep the real ladder. Both lock tests run git on the test thread (`Core::open`, `opens` -> `j.run()`, `bind_login`).
- Tests: the first line of `failed_auto_bind_reports_once` and `bind_login_rescans_when_the_machine_write_fails` calls `pernix_store::seam_short_busy_ladder()`.

### C12. d1 seeds (R12)

- **Files:** `crates/pernix-store/tests/d1.rs:301`, `.github/workflows/build.yml` (C6 `env:` line). `testutil.rs` `SEEDS` is unchanged.
- `s01_disjoint_items_never_lww`: `let seeds = if std::env::var("PERNIX_TEST_ONE_SEED").as_deref() == Ok("1") { &SEEDS[..1] } else { &SEEDS[..] };`. Comparing with `"1"` matters: on `push`, the workflow sets the variable to an empty string, which must mean all seeds.
- Local runs leave it unset, so all three seeds run (R12.3).

### C13. CI time table (R13)

- Process only, no code. The worker who opens the PR reads nextest wall time ("Summary [ N s]" line of the nextest step) and the Playwright step duration for Ubuntu and Windows from the PR's Build run. The PR body puts them next to F16 with both run ids, marks macOS "not measured", lists the coverage given up (requirements Introduction) and what is unverified. The coordinator adds macOS from the first `main` run after merge.

## Data and wire changes

None. No stored data, wire format or protocol change. `Opts::stall`, `Env::pernix_test_svc_fast`, `Bounds::FAST` and the `seams` feature on pernix-store are new test-only surface. Production passes `None`, leaves the switch unset, or builds without the feature.

## Error handling

| Case | Result |
| --- | --- |
| `seam_ring_cap` after a stream subscribed | `set_cap` assert panics: test bug, not a product path |
| `copy_of` misses a path form (for example a new abs path in some file) | case fails on its own assertions. No silent coverage loss (report A4 risk) |
| Copied index stat-dirty changes a case result | helper runs `update-index -q --refresh` (C7) |
| `PERNIX_TEST_SVC_FAST` set on a non-fake build | not read. `Bounds::DEFAULT` |
| `PERNIX_TEST_ONE_SEED` empty or unset | all three seeds |
| git work moves off the test thread later | short ladder stops applying: lock tests get slow again, not wrong |
| Bell or stall condition never met | poll asserts after a 10 s cap with the state in the message, like `until_sends` |
| Barrier `/healthz` fetch fails | `page.evaluate` rejects and the test fails at that line |

## Unit tests

- None added (NG4). The existing `events.rs:485` test keeps the `RING_CAP` default tested. `sse.rs:252-263` keeps `STALL` tested. `BUSY_LADDER_MS` and `Bounds::DEFAULT` keep their constants. Non-seam builds use them by code path.

## Integration tests

- Changed only, none added: `crates/pernix-daemon/tests/{alloc,events,watch_stream,bell,svc_ops}.rs`, `crates/pernix-store/tests/{index_behind,bootstrap,d1}.rs`, `crates/pernix-engine/tests/core.rs`, `web/e2e/{axe,annotate-delete,drag,filters,form-edit,item,live,move-keyboard,w4-lazy,w5-lazy}.spec.ts`.
- Gate: `cargo test --workspace --all-features --no-fail-fast`, `cargo fmt --all --check`, every clippy line of `build.yml:50-53` (the default-features line proves the seams compile out), `pnpm run typecheck`, `pnpm run lint`, `pnpm run e2e`.
- Proof that defaults hold: `cargo test -p pernix-store` and `-p pernix-cli` without `--all-features` build and pass (seams and fake off where the crate's own dev-deps leave them off).

## Rulings

1. **Q1.** Ruled O1 (foreman msg_340dc3f32ba2, in requirements NG2 and Constraints): the plumbing files named in C3, C8-C11 are allowed for plumbing only, with no behaviour or default change and seams only in test builds.
2. **Q2.** Ruled O1 (foreman msg_340dc3f32ba2, in requirements R8.1): `Core::seam_ring_cap` under feature `seams`, no `Config` field.
3. **Q3.** Ruled O1 (coordinator, 2026-12-23): the template is built per test function, the same as per binary under nextest and with no leaked temp dir. `open_cut_at_any_git_command_is_finished_by_the_next` stays unconverted.

## Changelog

- 2026-12-23: first draft.
- 2026-12-23: C7 converts only per-case worlds (loops and case tables) with git-process savings; Q3 ruled O1.
- 2026-12-23: Q1 and Q2 ruled O1 (foreman msg_340dc3f32ba2), Open questions replaced by Rulings; C11 limits git.rs to the ladder seam (it_64d6ca2146 edits it too).
- 2026-12-23: C1 keep-rule also matches `project.name` and names `project-history`; match list 51 -> 56 specs, expected cut recounted to 24 % (the old 500 of 856 was a miscount: the old rule kept 588 of 841, 30 %).
