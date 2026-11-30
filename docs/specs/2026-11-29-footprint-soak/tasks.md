---
status: approved
createdAt: 2026-11-29T15:35:29Z
updatedAt: 2026-11-30T05:06:05Z
approvedAt: 2026-11-29T15:37:36Z
completedAt: 2026-11-30T03:40:52Z
---

# Tasks: Footprint soak (self-measurement, footer, watchdog, soak)

**Spec ID:** 2026-11-29-footprint-soak
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar: see the orca-spec-workflow tasks template. Checkboxes = plan notation, never ticked.
Order: 1 wire || 2 schedule -> 3 meter (deps 1) || 6 web (deps 1) -> 4 daemon (deps 2, 3) -> 5 CountAlloc + DQ4 gate
-> 7 soak + workflows -> 8 independent review -> 9 evidence (waits for the human's "evidence slot?").
Max 2 live workers. Same-file pairs ordered by Deps: lib.rs/routes.rs (1, 4, 5), system.rs (4, 5),
support/mod.rs and support/usage.rs (4, 7). Closeout is the coordinator's (DQ2 load CPU and bound, DQ4 table,
Windows-untested list come from task 5, 7, 9 reports).

Safety block S (binding; each task repeats it):
LIVE ORCA FORBIDDEN: never call the real orca, gh, claude, agy or opencode, never the live Orca socket, human repos,
~/.pernix, ~/.claude, ~/.gitconfig, gh auth or SSH keys, never a real launchd/systemd/Task Scheduler service
(tripwire crates/pernix-svc/tests/tripwire.rs green); fakes only; scratch HOME and scratch data dirs; env scrubbed
with explicit `unset CLAUDE_CONFIG_DIR` and one `unset` line per ORCA_* name (no zsh pattern expansion); loopback
ephemeral ports. No-writes-outside rule: no write, move or delete outside the worktree and a mktemp scratch dir;
wrappers/shims only in that scratch dir; check a target is not a symlink before writing; never touch
~/.cache/node/corepack or ~/Library/Caches. `export PATH="$HOME/.cargo/bin:$PATH"`;
`export CARGO_TARGET_DIR="$HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak"`
(create if missing, not a symlink, cargo writes only); `cargo clean -p <member>` per member a gate builds before
the gate; after `cargo clean -p pernix-orca` run `cargo build -p pernix-orca --features fake --bin fake-orca`.
Every gate under a hard timeout and `caffeinate -i -s`. No `#[ignore]`. No new dependency, action or tool. No
co-author lines. Stop and ask if disk < 8 GiB or battery < 30 %. Soak runs: default 40 s, never over 2 min.
pnpm: read-only cached pnpm 12.18.0 under ~/.cache/node/corepack (store and cache in scratch, checksum pnpm.mjs
before and after, report both), fallback corepack with COREPACK_HOME in scratch; never npm/npx/package-lock.json.
No subagents; questions via `orca orchestration ask`. Workers never push, tag or run a workflow.
-->

- [ ] 1 Wire types, gen-ts, old-bodies-decode, `status::build` param (C6 wire, R5)
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-model/tests/ts.rs, crates/pernix-engine/src/status.rs, crates/pernix-api/src/routes.rs, crates/pernix-cli/src/out.rs, web/src/api/
  - Agent: any
  - Verify: standard
  - Purpose: land `Footprint` and its parts on the wire once, with the one gen-ts run, no behaviour change.
  - Read first: design.md Data Models, C6, DQ1 ruling; requirements.md R1.5, R5.
  - Steps:
    - `wire.rs`: `Footprint`, `FootprintLimits`, `LimitState`, `EndedBreach`, `Slowed` exactly per design Data Models (camelCase, integers only, `restoredAt?: Millis`, `slowed` and `restoredAt` never both set). `SystemStatus.footprint: Option<Footprint>`, skipped when `None`, lenient decode. `PROTOCOL` stays 5.
    - `status::build` gains `footprint: Option<Footprint>`; `routes.rs` passes `None`. Fill `footprint: None` at every `SystemStatus` literal (`status.rs`, `pernix-cli/src/out.rs` tests, `wire_roundtrip.rs`).
    - `cargo xtask gen-ts` once. Exactly 5 new files in `web/src/api/`: `Footprint.ts`, `FootprintLimits.ts`, `LimitState.ts`, `EndedBreach.ts`, `Slowed.ts`. More than 8 -> stop and escalate before committing. Edit `ts.rs` only if its additive/union tests need the new names.
    - `wire_roundtrip.rs` near `:1934` (R5.2): vendored copy of main `22f31b7` `SystemStatus` type (as project-store Q6). New JSON with `footprint` (one body with `slowed`, one with `restoredAt`) decodes into old types; main-era JSON decodes into new types; both re-encode unchanged.
  - Acceptance: `cargo test -p pernix-model -p pernix-engine -p pernix-api -p pernix-cli --locked` green; gen-ts drift check clean; `cargo clippy --workspace --all-targets --locked -- -D warnings` green; `/api/system` output byte-identical to base (no `footprint` key).
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak, no #[ignore], no new dependency or action, no co-author lines).

- [ ] 2 Schedule rung offset (C5, R3.7, R3.8, P3-P6)
  - Files: crates/pernix-orca/src/schedule.rs, crates/pernix-orca/src/reader.rs
  - Agent: any
  - Verify: standard
  - Purpose: pure rung-offset input on `Schedule` so the watchdog can slow tiers.
  - Read first: design.md C5, DQ1 ruling (P1-P6 accepted); requirements.md R3.6-R3.9.
  - Steps:
    - `Schedule::set_slow(&mut self, k: u8)`, `Reader::set_slow(k)` forwards. `cadence_ms` result `s` on `RUNGS_S` index `i` -> `RUNGS_S[min(i + k, 5)]`; `s` off the ladder (T2b 300 s) unchanged (P3); `k = 0` returns input unchanged.
    - Untouched: `is_unavailable` probe backoff (P4), `forced` / `read_now` / `READ_NOW_MIN_MS` (P5). No allocation, no clock read (P6).
    - Unit tests: per tier per offset 0-5 table (design C5 effect table), T2b unchanged, probe backoff unchanged, `read_now` 2 s floor unchanged, never under 2 s, offset 0 equals current `next_due` sequence. Existing tests unchanged and green.
  - Acceptance: `cargo test -p pernix-orca --all-features --locked` green incl. `crates/pernix-orca/tests/alloc.rs` (0 allocations per unchanged tick); clippy `-p pernix-orca --all-targets --all-features` and `--lib` `-D warnings` green.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak, no #[ignore], no new dependency or action, no co-author lines).

- [ ] 3 `pernix_engine::meter`: ring, averages, watchdog, slowed state (C1)
  - Deps: 1
  - Files: crates/pernix-engine/src/meter.rs, crates/pernix-engine/src/lib.rs
  - Agent: any
  - Verify: standard
  - Purpose: pure meter and watchdog rules, injected samples, no OS calls.
  - Read first: design.md C1, Architecture state diagram, Data Models (`meter::View`), Error Handling 3, DQ1 ruling; requirements.md R1.4, R1.7, R3.1-R3.9.
  - Steps:
    - Constants in one place: `LIMIT_CPU_PPM = 1_500`, `LIMIT_RSS = 40 << 20`, `HOLD_SAMPLES = 2`, `MIN_GAP_MS = 60_000`, `CLEAR_MS = 900_000`, `RING = 16`, `MAX_SLOW = 5`.
      - Amendment 2026-11-30: the human raised the CPU limit to 0.2 % of one core (`LIMIT_CPU_PPM = 2_000`): "Raise the CPU limit to 0.2%. No other changes." Record: [amendment-cpu-limit.md](./amendment-cpu-limit.md).
    - `Sample`, `Meter` (fixed arrays, no `Vec`; gap passed in so tests and task 4's seam can shorten it), `due`, `push(s, scans) -> Step`, `view() -> View` (`Copy`, reuses task 1 wire parts `LimitState`, `EndedBreach`, `Slowed`), `set_idle_allocs`. `Step { offset, changed, events: [Option<Event>; 4] }`, `Event` = `BreachStart`, `BreachEnd`, `SlowDown(u8)`, `SlowUp(u8)`.
    - Rules exactly per C1: ppm CPU, `cpu1`, `cpu15` with since-start span, `None` handling (absent never 0, neither over nor under), hold at start and on `scans` change, breach 2 over / end 2 under, last ended breach kept, offset +1 on breach start and per further 15 min (cap 5), -1 per 15 min clear with clock restart, Δwall ≤ 0 keeps previous CPU. Slowed state: 0 -> 1 sets `slowed_since`, clears `restored_at`; further steps and partial restores keep `slowed_since`; k -> 0 clears it and sets `restored_at`.
    - Unit tests (`#[cfg(test)]` in `meter.rs`, injected samples): every case in design Testing Strategy `meter.rs` bullet incl. the slowed-state cases and `SlowUp(0)`.
  - Acceptance: `cargo test -p pernix-engine --all-features --locked` green; clippy `--workspace --all-targets --all-features -D warnings` green; `meter.rs` has no `unsafe`, no `Vec`, no syscall.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak, no #[ignore], no new dependency or action, no co-author lines).

- [ ] 4 Daemon self-measurement: OS source, Orca thread hook, cold scan, served footprint (C2, C4, C6 route, C7)
  - Deps: 2, 3
  - Files: crates/pernix-api/src/meter_os.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-engine/src/orca.rs, crates/pernix-engine/src/core.rs, crates/pernix-daemon/tests/alloc.rs, crates/pernix-daemon/tests/system.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/support/usage.rs, crates/pernix-cli/tests/system.rs
  - Agent: any
  - Verify: standard
  - Purpose: `pernixd` samples itself on the existing Orca thread wake, runs the watchdog, steps tiers, logs, and serves `footprint`. No `CountAlloc` here (task 5): `idleTickAllocs` stays absent.
  - Read first: design.md C2, C4, C6, C7, Error Handling, Testing Strategy (unit `meter_os.rs`, alloc, integration); requirements.md R1, R3.4, R3.5, R5.3, NFR Performance.
  - Steps:
    - `meter_os.rs`: `pub fn sample(mono_ms, wall) -> Sample` per C2 (macOS `proc_pid_rusage` V4 + `mach_timebase_info` once, Linux `getrusage` + `/proc/self/statm` into `[u8; 96]`, Windows `GetProcessTimes` + `K32GetProcessMemoryInfo`). Zero heap allocation. `// SAFETY:` line and local `#[allow(unsafe_code)]` with reason per call. Failure -> that field `None`.
    - `Shared` (`orca.rs`): `meter: Mutex<View>`, `scans: OnceLock<Arc<AtomicU32>>`. `core.rs` `rescan`: time `Index::scan` with `cfg.clock.mono_ms()`, store `scan_ms`, bump `scans`; `Core::scans()`, `Core::scan_ms()`. `pernix_api::start` sets `Shared.scans` after `Core::open`.
    - `orca_thread` (C4) without the alloc part: after `step`, if `meter.due(now)`: push `meter_os::sample` (or `Opts.meter_source` seam), `reader.set_slow(st.offset)` on change and re-run `next_due` before park, one stderr line per event (`pernixd: footprint ...`, `SlowUp(0)` -> `pernixd: footprint normal rate restored`), publish view. No new thread, timer or wake.
    - `Opts.meter_source: Option<Arc<dyn Fn(u64, Millis) -> Sample + Send + Sync>>` plus gap override, plain optional fields as `Opts.ack_hook`.
    - Route: `footprint` from the view copy, `core.index_len()`, `core.scan_ms()`, `sampleAgeMs` from `clock.mono_ms()`, `slowed` / `restoredAt` from the view. No syscall.
    - `support/usage.rs`: move `usage(pid)` from `crates/pernix-cli/tests/perf.rs:268-320` (CLI keeps its copy), add current RSS (`ri_resident_size`, `VmRSS`); `pub mod usage` in `support/mod.rs`.
    - Tests: R1.8 own vs outside (RSS within 10 % or 1 MiB, CPU within 10 ms over a 5 s busy loop, macOS and Linux; `system.rs`); alloc 0 across 100 `sample` + `push` + view copy, `/api/system` row at its bound plus 0, unchanged-tick rows 0 (`alloc.rs`); `/api/system` carries `footprint` after a forced sample, items and cold scan set, `idleTickAllocs` absent (`system.rs`); step-down end to end with `FakeRuntime` and injected over-limit source: T0 at next rung and `slowed` served, then clear + `TestClock` 15 min: back to 2 s, `slowed` absent, `restoredAt` set, log lines present (`system.rs`); `pernix --json system` passes `footprint` (`crates/pernix-cli/tests/system.rs`).
    - Report in worker_done: macOS sample cost (µs) and idle CPU/RSS of release `pernixd` (65 s, scratch HOME, fakes only).
  - Acceptance: `cargo test --workspace --locked` and `--all-features` green; clippy workspace and `--target x86_64-pc-windows-msvc` (`cargo clippy --keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`) green; existing zero-allocation tests green; offset 0 leaves cadences and idle wakes unchanged.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak, fake-orca rebuilt after clean, no #[ignore], no new dependency or action, no co-author lines).

- [ ] 5 `CountAlloc` and Idle tick row behind the DQ4 gate (C3, C3b, R1.9)
  - Deps: 4
  - Files: crates/pernix-api/src/alloc_count.rs, crates/pernix-api/src/lib.rs, crates/pernix-daemon/src/main.rs, crates/pernix-daemon/tests/idle_allocs.rs, crates/pernix-daemon/tests/perf.rs
  - Agent: any
  - Verify: Gate table (C3, and C3b if tripped) in worker_done and commit body; Idle tick row committed only if not tripped or after the human's ruling.
  - Purpose: thread-local allocation counter read around unchanged Orca ticks, served as `idleTickAllocs`, landing only through the DQ4 gate.
  - Read first: design.md C3, C3b, DQ4 gate, C4 flow, DQ4 ruling; requirements.md R1.9, RL9.
  - Steps:
    - `alloc_count.rs` C3: `CountAlloc` forwarding to `System`, `thread_local!` `const`-init `Cell<u64>` bumped on `alloc`, `alloc_zeroed`, `realloc` (`try_with`, as `crates/pernix-daemon/tests/alloc.rs:35-60`); `thread_allocs()`. Unit test with `#[cfg(test)] #[global_allocator]`: own-thread allocation counted, other thread's not.
    - `orca_thread`: `a0 = thread_allocs()` before `step`; unchanged (`Arc::ptr_eq`) and `Opts.counts_allocs` -> `meter.set_idle_allocs(thread_allocs() - a0)`. `Opts.counts_allocs: bool` default `false` (field absent, never a false 0).
    - DQ4 gate (verbatim from design.md):
      1. On the implementation commit, rerun the M3 table: release, `crates/pernix-daemon/tests/perf.rs` with C3 as `#[global_allocator]` vs without, 7 interleaved runs per row, medians, base spread %, Δ % of row, Δ % of ceiling.
      2. Trip IF any row's Δ % of ceiling is over 2 % (RL9, ruled as percent of ceiling) OR "daemon open, reads.json 10 000 marks" or "render with lines, 1 MiB mixed" has Δ % of row above its base spread %.
      3. Not tripped: keep C3, record the table in the commit body and closeout.
      4. Tripped: build C3b, rerun the same table with C3b. Send both tables (C3, C3b) to the coordinator for the human with `orca orchestration ask`, then stop. The Idle tick row (`#[global_allocator]` in `crates/pernix-daemon/src/main.rs`, `Opts.counts_allocs = true`, served `idleTickAllocs`) does not land until the human rules. Footer and wire code may land: the row renders only when `idleTickAllocs` is present.
    - The `perf.rs` `#[global_allocator]` edit is a temporary measurement edit: revert it before committing; `perf.rs` is never committed changed.
    - C3b (only if tripped): `count_on(on: bool)`, TLS `ON: Cell<bool>` and `N: Cell<u64>` `const` init, count only when `ON`; `orca_thread` `count_on(true)` before `step`, `count_on(false)` after. Unit test: off -> no count.
    - After the gate passes or the human rules: `main.rs` `#[global_allocator] static ALLOC: pernix_api::alloc_count::CountAlloc = CountAlloc;` and `counts_allocs: true`.
    - Real-count test, new binary `crates/pernix-daemon/tests/idle_allocs.rs` (never a binary that already declares a global allocator, e.g. `tests/alloc.rs`): declares `#[global_allocator] static A: pernix_api::alloc_count::CountAlloc = CountAlloc;` and `mod support;`. Case 1: in-process daemon with `FakeRuntime` (unchanging fixture), `Opts.counts_allocs: true`, gap override and `Opts.meter_source` to force a sample after an unchanged Orca tick -> `/api/system` `idleTickAllocs` present and `== 0`. Case 2 (unit-level equivalent of a forced allocation on the `pernix-orca` thread during a tick): on a spawned thread run the C4 window (`a0 = thread_allocs()`, one `Box::new(0u8)`, `thread_allocs() - a0`) -> `1`; with C3b also: same window with `count_on(false)` -> `0`. This test lands with the Idle tick row (after the gate passes or the human rules).
  - Acceptance: gate table(s) reported; `cargo test -p pernix-daemon --test idle_allocs --locked` green (case 1 `idleTickAllocs == 0` from the real counter, case 2 counts the forced allocation); `cargo test --workspace --locked` and `--all-features` green; existing zero-allocation tests green; clippy workspace and Windows cross-clippy green; `perf.rs` unchanged in the commit.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak, no #[ignore], no new dependency or action, no co-author lines).

- [ ] 6 Web footprint footer, rate line, e2e, axe, size caps (C8, R2)
  - Deps: 1
  - Files: web/src/system/footprint.ts, web/src/system/footprint.test.ts, web/src/system/Footprint.tsx, web/src/system/SystemPage.tsx, web/src/system/system.css, web/e2e/system.spec.ts, web/e2e/axe.spec.ts, web/e2e/fake/fixtures.ts, web/e2e/fake/server.ts, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Agent: any
  - Verify: standard
  - Purpose: DS12 footer on the System page from `SystemStatus.footprint`, inside the SystemPage lazy chunk.
  - Read first: design.md C8, D4, D5, DQ1 ruling, DQ6 ruling; requirements.md R2 (R2.7, R2.8 as edited), RL2.
  - Steps:
    - `footprint.ts`: `footprintRows`, `slowedText`, `rateText`, `footprintReport` with the exact C8 texts. Rate line: `slowed` -> "Reading Orca less often since 14:31 to stay under target" (same for any rung count); else `restoredAt` -> "Reading Orca at the normal rate again since 15:02"; else none. Local HH:MM. MB = 2^20 B. CPU = `ppm / 10 000` %, 2 decimals. Targets from served limits.
    - `Footprint.tsx`: rows below repos table (desktop) / list (mobile); caution class plus text on over values; rate line plain text; Idle tick row only when `idleTickAllocs` present; nothing when `footprint` absent.
    - `SystemPage.tsx`: static import, render `<Footprint>`, copy report = `reportText(s, now) + footprintReport(...)`. `model.ts` untouched. No new request or timer.
    - vitest `footprint.test.ts`: every case in design Testing Strategy web bullet (absent, measuring, normal, over, since start, slowed one/several, restored, neither, Idle tick absent, report lines, no rung counts, tier names, cadences or field names in text).
    - Web fake fixtures: footprint states normal, slowed, restored, absent. `system.spec.ts`: present, absent, slowed line, restored line with no slowed line. `axe.spec.ts`: footer normal, slowed, restored; light and dark; desktop and mobile; no violations.
    - Sizes: entry 0 B growth; any entry growth -> stop and ask with bytes (RL2; hash-churn-only overrun with no entry source file in the commit may raise the cap by measured bytes, at most 64 B total). Raise `src/system/SystemPage.tsx` group cap (10 243) and `/system` route cap (51 328) by the measured bytes in `check-size.mjs` and `check-size.test.mjs`; delta over 1 500 B -> stop and ask with numbers (DQ6). Commit body records entry, SystemPage group and `/system` route bytes.
  - Acceptance: `pnpm run typecheck`, `pnpm run lint`, `pnpm test`, `pnpm run build` (size check), `pnpm run e2e` green in `web/`; gen-ts drift clean; pnpm.mjs checksums before and after reported.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, no-writes-outside rule, pnpm read-only from cache with store in scratch, never npm/npx, no #[ignore], no new dependency or action, no co-author lines; shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak if cargo runs).

- [ ] 7 Soak test, CI soak step, manual-dispatch nightly workflow (C9, C10, R4)
  - Deps: 4, 5
  - Files: crates/pernix-daemon/tests/soak.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/support/usage.rs, .github/workflows/nightly.yml, .github/workflows/build.yml
  - Agent: any
  - Verify: standard
  - Purpose: soak that runs `pernixd` under the Q6 scripted fake load and fails on memory or CPU past measured bounds; short run in the workspace tests.
  - Read first: design.md C9, C10, DQ2, DQ3, DQ5, DQ7 rulings, Gate notes N1, N2; requirements.md R4 (R4.8 as edited), Q6, Q8, RL10.
  - Steps:
    - `soak.rs` per C9: setup (scratch, 300 items over 2 repos, `FakeRuntime`, `fake-gh` one pending PR, `Proc::spawn_env` gains `orca_user_data: Option<&Path>` in `support/mod.rs`), Q6 load threads, outside `usage(pid)` every 5 s plus `/api/system` `footprint`, `PERNIX_SOAK_SECS` default 40 (wall ≤ 60 s), warm-up 20 % min 10 s.
    - Assertions per C9: RSS bound every sample, RSS growth, own RSS vs outside (N1: RSS only), R4.3 breach check exactly as C9 (same-span outside reading via `sampleAgeMs`, fail only beyond the R1.8 tolerance, "at limit" recorded), CPU mean and growth only with `PERNIX_SOAK_CPU=1` (DQ3 (b)), step-down not asserted absent (N2), debug CPU bounds 10x.
    - Report per C9 to `PERNIX_SOAK_REPORT` or scratch, printed to stdout pass or fail; scratch removed on pass. Header documents the long run command and the evidence-slot rule. Windows: compiles, skips with a printed reason.
    - Bounds (DQ2 O1, DQ5): 5 short release runs and 5 short debug runs on macOS (each ≤ 60 s; none over 2 min). CPU bound = release steady mean × 2, stated with spread; over 0.3 % of a core -> stop and ask. Memory: 40 MiB absolute; growth = max(measured growth × 2, 1 MiB) short run, 4 MiB in 30 min; CPU growth last window ≤ 1.5 × first + 0.01 %. Debug RSS over 40 MiB -> stop and ask with numbers. Write the bounds and the measured load CPU with spread in `soak.rs` comments and the worker_done body (closeout input).
    - `build.yml` cargo job: one step after workspace tests: `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1`.
    - `nightly.yml` per C10: `workflow_dispatch` only, matrix `ubuntu-24.04`, `macos-15`, only actions `build.yml` already uses, builds `fake-orca`, runs the long command with `--nocapture` (report in the job log, no upload step), header comment says how to turn the schedule on. Never run either workflow.
  - Acceptance: `cargo test --workspace --locked` green with the short soak inside it; `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1` green 5 of 5; clippy workspace and Windows cross-clippy green; no soak over 2 min run; tripwire green.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak, fake-orca rebuilt after clean, no #[ignore], no new dependency or action, no co-author lines).

- [ ] 8 Independent assisted review
  - Deps: 5, 6, 7
  - Files: docs/specs/2026-11-29-footprint-soak/review.md
  - Agent: any
  - Verify: none
  - Purpose: review of the whole branch diff against main `22f31b7` by an agent that wrote none of tasks 1-7.
  - Read first: requirements.md, design.md, this tasks.md.
  - Steps:
    - Use the `developer-common:assisted-review` skill on the branch diff. Check against the design: R1-R5, DQ1-DQ7 rulings, N1, N2, zero-allocation paths, `unsafe` confined to `meter_os.rs` / `alloc_count.rs` with `SAFETY` lines, no new dependency or action, entry bytes 0, no `#[ignore]`, no live-binary calls, no writes outside scratch.
    - Write findings with codes (F1, ...) and severity to `review.md`. Change no code.
  - Acceptance: `review.md` written; worker_done body lists finding count by severity.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, no-writes-outside rule, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak if cargo runs, no #[ignore], no new dependency or action, no co-author lines).

- [ ] 9 Local CI evidence, Linux container, long soak (after "evidence slot?")
  - Deps: 8
  - Files: docs/specs/2026-11-29-footprint-soak/evidence-local.md
  - Agent: any
  - Verify: Each evidence job's command, exit status and report quoted in evidence-local.md.
  - Purpose: evidence-class runs, only inside the evidence slot the human grants.
  - Read first: design.md M1-M4, C9, C10, Testing Strategy (gates and evidence); requirements.md R4.7, RL5, RL8.
  - Steps:
    - First `orca orchestration ask` "evidence slot?" and wait. Nothing below runs before the human's yes.
    - `docker info` fails -> stop and ask. Record `pmset -g batt` and free disk per job; battery < 30 % or disk < 8 GiB -> stop and ask.
    - macOS local CI: `cargo clean -p` per member, fake-orca rebuild, every `build.yml` cargo step incl. the serial soak step, web job steps (pnpm read-only from cache), Windows cross-clippy.
    - Linux `ubuntu:24.04` non-root container (scratch volume, no host home mount): `cargo test --workspace --locked`, R1.8 test, short soak, serial soak CPU step, Linux sample cost (`/proc/self/statm` + `getrusage`, M1) and idle `pernixd` CPU/RSS (M2).
    - Long soak, macOS and Linux container: `PERNIX_SOAK_SECS=1800 PERNIX_SOAK_CPU=1 cargo test --release -p pernix-daemon --test soak -- --nocapture`; quote both reports incl. step-down history and any "at limit" results (N2).
    - `evidence-local.md`: every command, exit status, report, the DQ2 measured load CPU and bound used, and the Windows-untested list (sampling sources, allocation counter, step-down, footer against a Windows daemon, soak skips). Remove containers, volumes, scratch dirs and the shared target dir after.
  - Acceptance: every job green or its failure quoted; cleanup done and stated.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak, never start Docker Desktop, never run a GitHub workflow, no #[ignore], no new dependency or action, no co-author lines).
