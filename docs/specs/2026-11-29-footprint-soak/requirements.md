---
status: approved
createdAt: 2026-11-29T15:02:06Z
updatedAt: 2026-11-30T05:06:05Z
approvedAt: 2026-11-29T15:09:32Z
---

# Requirements: Footprint soak (self-measurement, footer, watchdog, soak)

**Spec ID:** 2026-11-29-footprint-soak
**Author:** architect worker, task_9a27403f7485. Revised with human gate rulings (gate_f75220da3be3), task_45026ed327a0.

## Introduction

Plan P14 (`proposal.md` §4 row P14: "Self-measurement footer, watchdog, nightly CPU and RSS soak", crates `crates/pernix-daemon`, `.github/workflows/nightly.yml`). Base main `22f31b7`. Four parts: `pernixd` measures own CPU and resident memory; System page footprint footer (screen 12) shows them; watchdog records limit breaches on System page and in the log and on breach steps Orca tiers one rung slower; soak test runs daemon under scripted fake load, fails on CPU or memory growth past bounds.

Facts (main `22f31b7`):
- **F1.** Targets, proposal §1.8 (`proposal.md:61`) and AR D9 (`research/architecture.md:37-38`): under 0.15 % of a core sustained, under 40 MB RSS, zero allocations per unchanged Orca tick. K18 (`proposal.md:92`): Rust daemon and CLI with allocation targets and a zero-allocation test.
- **F2.** AR §9.8: "Keep the self-measurement footer and the watchdog that steps tiers down (arch §10)". AR §12 port table: `meter` (self-measurement footer, watchdog) verdict R, "same contract". Contract = orca-dashboard `docs/architecture/orca-dashboard.md` §10: own CPU (`getrusage(RUSAGE_SELF)`, `GetProcessTimes`) and own RSS sampled once a minute, never Orca's processes; watchdog: breach in two consecutive samples steps every tier one rung slower, each 15 min clear restores one rung, startup burst ignored for 2 samples (`BURST_HOLD_SAMPLES`). Dashboard limits were 0.5 % and 150 MB; Pernix D9 is 0.15 % and 40 MB.
- **F3.** AR §11: "A CPU/RSS soak runs nightly and does not gate PRs." Proposal places P14 nightly in `.github/workflows/nightly.yml`.
- **F4.** Screen 12 design (`design/screens/system/build.py:650-660`, desktop and mobile, light and dark): footer "Footprint" with rows CPU "0.04 % of a core · target under 0.15 %", Memory "21 MB · target under 40 MB", Idle tick "0 allocations", In memory "174 items · cold scan 38 ms". Notes (`build.py:831`): "A miss turns the number caution-coloured; it never raises a flag on items." No banner for a miss.
- **F5.** No approved doc says the daemon kills or restarts itself on a breach. Service managers restart only on failed exit: launchd `KeepAlive {SuccessfulExit:false}`, systemd `Restart=on-failure`, Task Scheduler PT1M repetition; HKCU `Run` fallback has no crash restart (service requirements R2.3-R2.6, `docs/specs/2026-11-23-service/requirements.md:95-98`).
- **F6.** Route: `GET /api/system` (`crates/pernix-api/src/routes.rs:197`, both listeners) serves `SystemStatus` (`crates/pernix-model/src/wire.rs:1581`), built in `crates/pernix-engine/src/status.rs`. Earlier specs: "Footprint fields SHALL be absent until P14" (engine-api R15.5); web-w5 closeout FU2, assignee-ui FU1/FU2, project-store NG2 defer them here.
- **F7.** `PROTOCOL = 5` (`crates/pernix-api/src/lib.rs:46`, `crates/pernix-cli/src/conn.rs:12`). `SystemStatus` and members decode leniently (only `SetAutoMergeDefault`, `SetAutoApproveDefault` use `deny_unknown_fields`). Additive precedent: project-store Q6 (optional fields, `PROTOCOL` unchanged, old-bodies-decode test both ways); main-era `SystemStatus` shape test at `crates/pernix-model/tests/wire_roundtrip.rs:1934`.
- **F8.** Orca reader runs on thread `pernix-orca` (`crates/pernix-api/src/lib.rs:265`): `step` then `park_timeout(due)`. Wake period: T0 band 2/5/10 s while Orca answers (`crates/pernix-orca/src/schedule.rs:82`), probe backoff up to 120 s (`RUNGS_S`) while unavailable. `pernix-api` has `libc` and `windows-sys` with `Win32_System_Threading` and `Win32_System_ProcessStatus` (`Cargo.toml:21,29`): `getrusage`, `proc_pid_rusage`, `GetProcessTimes`, `K32GetProcessMemoryInfo` need no new dependency or feature. `pernix-engine` has no `libc`.
- **F9.** Measured on this host (aarch64 macOS, scratch C bench, 100 000 calls, `-O2`): `proc_pid_rusage(getpid(), RUSAGE_INFO_V4)` 0.48-0.59 µs per call (CPU time and resident size in one call), `getrusage(RUSAGE_SELF)` 0.26 µs. One sample per 60 s = under 0.000001 % of a core. Linux `/proc/self/statm` read: not measured (no Linux host outside evidence).
- **F10.** Last measured idle footprint (embed-web `ci-evidence.md` "Footprint", `cef44b7`, release aarch64-apple-darwin): idle RSS at 60 s 4.7 MiB, RSS 60 s after one app load 5.3 MiB, idle CPU over 300 s < 0.0034 % (measurement floor). Not re-measured on `22f31b7`.
- **F11.** Existing caps: perf and alloc tests use release ceilings, 10x in debug (`crates/pernix-daemon/tests/perf.rs:36`). Watch idle test measures another process's CPU and peak RSS (`crates/pernix-cli/tests/perf.rs:268-340`, macOS `proc_pid_rusage`, Linux `/proc/<pid>/stat` + `VmHWM`), 60 s idle, CPU ceiling 6 ms, RSS 5 MiB release. Zero-allocation unchanged-tick tests: `crates/pernix-orca/tests/alloc.rs`, `crates/pernix-daemon/tests/alloc.rs`.
- **F12.** Web: entry 41 079 of 41 085 B (`web/scripts/check-size.mjs:7`). System page is a lazy route group: `src/system/SystemPage.tsx` cap 10 243 B, route `/system` cap 51 328 B. Page polls `/api/system` every 5 s while open (`POLL_MS`). Copy report = shown values only (`web/src/system/model.ts:327`).
- **F13.** CI: `.github/workflows/build.yml` (jobs `check`, `cargo`, `web`, `embed`) and `release.yml`. GitHub Actions refuses every job for billing; earlier specs ran CI evidence locally.
- **F14.** Not measured today: cold scan time (no stored duration in `Core::rescan`, `crates/pernix-engine/src/core.rs:515`); allocations at runtime (`pernixd` uses the system allocator, counting allocators are test-only).

Source keys: **K** = charter, **PR** = `proposal.md`, **AR** = `research/architecture.md`, **OD** = orca-dashboard architecture, **DS12** = design screen 12.

## Alignment with Product Vision

- K18, PR §1.8, AR D9: measure the targets in the product itself, not only in tests; zero-allocation unchanged tick stays asserted.
- AR §9.8, OD §10: "If this dashboard ever becomes noticeable, it should be the dashboard that tells you, not Task Manager or Activity Monitor." Own process only.
- AR §11: soak does not gate PRs. Short version runs per PR locally; workflow file is manual-dispatch only until billing allows jobs (Q7 ruling). Closeout states how to turn the schedule on.
- DS12: footer rows and caution colour on a miss; never a flag on items.

## Rulings

- **RL1 (foreman brief, human Q3):** watchdog never exits, kills or restarts the daemon (F5). It records breaches and steps Orca tiers per AR §9.8, AR §12, OD §10 (R3.7-R3.9).
- **RL2 (foreman brief):** entry chunk 41 079 of 41 085 B. Everything new in lazy code. Measure per commit. Any entry growth: coordinator asks with bytes before it lands. Hash-churn-only overrun (no entry source file in the commit) may raise the cap by the measured bytes, at most 64 B in total over this spec. Never trim a feature for size.
- **RL3 (foreman brief):** LIVE ORCA FORBIDDEN. No test, gate, evidence step or manual check calls real `orca`, `gh`, `claude`, `agy`, `opencode`, touches real repos, `~/.pernix` or foreman state. No test installs or starts a real launchd, systemd or Task Scheduler service.
- **RL4 (foreman brief):** no new external dependency without asking first; prefer `libc`, `std`, `windows-sys` (in workspace).
- **RL5 (foreman brief):** soak longer than 2 min only in an evidence slot the human grants. No `#[ignore]` reaches main.
- **RL6 (foreman brief):** Windows: cross-clippy only; closeout lists what is untested on Windows.
- **RL7 (standing):** UI text plain, no internal state names; pnpm only; axe covers new UI light and dark, desktop and mobile.
- **RL8 (human gate):** independent review before evidence. Ask the coordinator "evidence slot?" before any soak over 2 min and before any 20-run workspace series (R4.5).
- **RL9 (human Q5):** if the runtime allocation counter moves any release perf ceiling over 2 %, stop and ask the human before dropping the Idle tick row. The row is in the approved design.
- **RL10 (human R4):** the short soak's CPU bound must not flake. No retry, no widened bound to hide noise beyond the debug factor (Q8).

## Goals

- **G1.** `GET /api/system` carries own CPU (% of one core) and own resident memory of `pernixd`, sampled without a new thread or timer and without heap allocation per sample.
- **G2.** System page shows the screen 12 footprint footer in lazy code; entry chunk does not grow.
- **G3.** Watchdog compares samples to stated limits, shows a breach on System page and in the daemon log, and on breach steps every Orca tier one rung slower, restoring one rung per 15 min clear. Daemon never exits or restarts.
- **G4.** One soak test runs `pernixd` under scripted fake load for a set duration and fails when CPU or memory pass stated bounds. A short run is part of the normal test job; the same test runs for longer from one local command; a manual-dispatch workflow file runs that command.
- **G5.** `PROTOCOL` decision proven by tests (Q1); unchanged-tick zero-allocation tests stay green.

## Non-goals

- **NG1.** Charter image upload, stable project id, rulings in dispatch prompts, plugin manuals and skills. Brief exclusions, own specs.
- **NG2.** Kill, exit or restart on a breach. RL1, F5.
- **NG3.** Measuring Orca, `git` or `gh` processes, or counting children's CPU as own. OD §10: a figure we cannot attribute is worse than none. `RUSAGE_SELF` excludes children. MT-CI-3 (human, real `gh`) stays the children check.
- **NG4.** OD footer extras with no DS12 row: spawn count, ticks/min, tier cadence numbers, per-method last call, T3, update and threads lines. Not in the Pernix design. The slowed-state line (R2.8) is plain text, no cadences.
- **NG5.** Breach history and step-down across daemon restarts. In memory only; a restart starts at no step-down; the log line (R3.5) is the durable record.
- **NG6.** `pernix system` human output. `--json` carries the new field as served; K14 covers mutating routes only.
- **NG7.** Running or rerunning any GitHub workflow. Billing refuses jobs; workers never run workflows.
- **NG8.** New external dependency, allocator switch (mimalloc, dhat). RL4, AR §9.8 "start with the system allocator". The Q5 counter wraps the system allocator.
- **NG9.** A `schedule` trigger in the workflow file (Q7 ruling). Turning it on is a later one-line change.

## Requirements

### Requirement 1: Self-measurement

**User Story:** As the human, I want `pernixd` to measure its own CPU and memory cheaply, so that I see its cost without Activity Monitor.

#### Acceptance Criteria

1. WHEN the `pernix-orca` thread wakes AND at least 60 s passed since the last sample (or none exists) THEN the daemon SHALL take one sample of own CPU time (user + system) and own resident memory. No new thread, timer, task or wake source SHALL be added for sampling (Q2).
2. A sample SHALL make zero heap allocations; the unchanged-tick zero-allocation tests (`crates/pernix-orca/tests/alloc.rs`, `crates/pernix-daemon/tests/alloc.rs`) SHALL stay green, and a new counting-allocator test SHALL assert 0 allocations across 100 samples.
3. Sources: macOS `proc_pid_rusage(getpid())` (CPU and `ri_resident_size`); Linux `getrusage(RUSAGE_SELF)` and `/proc/self/statm` resident pages read into a stack buffer; Windows `GetProcessTimes` and `K32GetProcessMemoryInfo` `WorkingSetSize`. IF a source fails THEN that value SHALL be absent, never zero, and the daemon SHALL keep running.
4. The daemon SHALL keep the last 16 samples in a fixed-size ring (no growth) and derive: CPU % of one core averaged over the most recent span of at least 15 min (or since start when uptime is shorter, marked as such); CPU % over the last span of at least 60 s; current resident bytes; highest resident bytes since start.
5. WHEN `GET /api/system` is served THEN `SystemStatus` SHALL carry an optional `footprint` object with: CPU 15 min (or since start) and its span, CPU 1 min, resident bytes now and peak, sample age, the limits in force (R3.1), breach state (R3.3), item count in memory and the last cold scan duration (R1.6), idle tick allocations (R1.9), and step-down state (rungs stepped, since when, R3.7). Values SHALL be read from memory; serving SHALL make no syscall for measurement.
6. WHEN `Core::rescan` runs at start or after a roots change THEN its duration SHALL be stored and served as cold scan ms (DS12 "In memory").
7. WHEN fewer than 2 samples exist THEN CPU fields SHALL be absent and the footer SHALL say it is still measuring.
8. A test SHALL check self-reported resident bytes against an outside read of the same pid (as `crates/pernix-cli/tests/perf.rs` `usage`) within 10 % or 1 MiB, and self-reported CPU time within 10 ms over a 5 s busy loop, on macOS and Linux.
9. (Q5 O1) `pernixd` SHALL wrap the system allocator with a thread-local counter (no atomics, no new dependency) read around unchanged ticks on the `pernix-orca` thread, and serve allocations on the last unchanged tick. Design SHALL measure the wrapper on the `perf.rs` rows. IF any release ceiling moves over 2 % THEN work SHALL stop and the human SHALL be asked before the row is dropped (RL9).

### Requirement 2: Footprint footer

**User Story:** As the human, I want the System page footer to show the daemon's own numbers against the targets, so that I notice when Pernix becomes costly.

#### Acceptance Criteria

1. WHEN the System page shows a status with `footprint` THEN it SHALL render the DS12 footer below the repos table (desktop) and below the repo list (mobile): "Footprint" eyebrow; rows CPU ("<n> % of a core · target under 0.15 %"), Memory ("<n> MB · target under 40 MB"), Idle tick ("<n> allocations", R1.9), In memory ("<n> items · cold scan <n> ms"). Target numbers SHALL come from the served limits, not literals.
2. IF the status has no `footprint` (older daemon) THEN the footer SHALL not render and the page SHALL not error.
3. WHEN a value is over its limit THEN that value SHALL use the caution colour AND carry text saying so (for example "over target since 14:31"), so colour is never the only signal. No flag, badge or banner on items or board (DS12).
4. The footer SHALL update with the existing 5 s System poll; it SHALL add no request, no timer and no request on idle when the page is closed.
5. The footer code SHALL load only in lazy code (System route group or its own lazy chunk). Entry bytes SHALL be measured per commit and recorded in the commit body; RL2 applies to any growth.
6. Copy report SHALL include the footer's shown lines.
7. Tests: vitest for value text (absent, measuring, normal, over, since start, slowed one rung, slowed several rungs, restored), e2e against the web fake for footer present, absent, slowed and restored, axe scan of the System page with the footer normal, slowed and restored (design gate DQ1 ruling), light and dark, desktop and mobile, no violations. UI text SHALL hold no internal state or field names.
8. WHEN the watchdog has stepped tiers down (R3.7) THEN the footer SHALL show one plain line, for example "Reading Orca less often since 14:31 to stay under target". WHEN all rungs are restored (R3.8) THEN the footer SHALL replace it with one plain line, for example "Reading Orca at the normal rate again since 15:02", served from wire data, until the next step-down (design gate DQ1 ruling). No tier names, cadences or rung numbers in UI text.

   Amendment 2026-12-12 (human, after the v0.0.16 test; changes criteria 1, 3, 6, 7 and 8): "remove the "Reading Orca less often..." warning, remove the "target under 0.20%" and "target under 40 MB". those are internal concerns." The footer shows measurements only: CPU "<n> % of a core", Memory "<n> MB", Idle tick and In memory. It shows no target, no rate line (slowed or restored) and, by foreman decision, no over-target text or colour, which mean nothing without the target. Copy report is unchanged: it still carries the targets, the over-target text and the rate line. The watchdog, its limits and the daemon log (Requirement 3) are unchanged.

### Requirement 3: Watchdog

**User Story:** As the human, I want the daemon to notice when it passes its own limits and tell me on the System page, so that a slow leak or hot loop is visible before it hurts.

#### Acceptance Criteria

1. Limits (Q4): CPU 15 min average over 0.15 % of one core; resident memory over 40 MB. Limits SHALL be constants in one place, served with the footprint.
   Amendment 2026-11-30: the human raised the CPU limit to 0.2 % of one core (`LIMIT_CPU_PPM = 2_000`): "Raise the CPU limit to 0.2%. No other changes." Record: [amendment-cpu-limit.md](./amendment-cpu-limit.md).
2. WHEN 2 consecutive samples are over a limit AND both samples were taken after the startup hold (first 2 samples after start and after each cold scan) THEN that limit SHALL enter breach with its start time and peak value.
3. WHEN 2 consecutive samples are under a breached limit THEN that breach SHALL end; the most recent ended breach per limit (start, end, peak) SHALL stay served until the daemon exits.
4. The watchdog SHALL NOT exit, restart or signal the daemon, and SHALL NOT raise item flags. Its only action beyond recording is the tier step (R3.7, R3.8).
5. WHEN a breach starts or ends, or a rung is stepped down or restored, THEN the daemon SHALL write one stderr log line (`pernixd: footprint ...`), at most one per transition.
6. Tests with an injected sample source and clock SHALL cover: hold, one sample over (no breach), two over (breach), two under (end), CPU and memory separately and together, source failure (absent value, no breach); step-down on breach start, step-up after 15 min clear, step-up timer restart on a new breach, cap at the top rung, never under 2 s, offset 0 leaves every cadence and idle wake unchanged, log line per step.
7. (Q3 O2, AR §9.8, AR §12, OD §10) WHEN a limit enters breach (R3.2) THEN every Orca tier SHALL move one rung slower on `RUNGS_S` `[2, 5, 10, 20, 60, 120]` s, never below 2 s, and the step SHALL be served (R1.5), shown (R2.8) and logged (R3.5).
8. (OD §10) WHEN no limit has been in breach for 15 min THEN one rung SHALL be restored; each further 15 min clear SHALL restore one more, until no step remains.
9. Proposals for the design gate (not in an approved doc; design.md states each and asks the human):
   - P1. One rung per breach start. A breach that lasts another 15 min steps one more rung, capped at 120 s.
   - P2. The 15 min clear clock starts when the last breach ends (R3.3) and restarts on any new breach.
   - P3. Tiers off the ladder (T2b 300 s) stay unchanged; tiers on it stop at 120 s.
   - P4. Probe backoff while Orca is unavailable is unchanged (it already walks the rungs).
   - P5. Forced reads (read-now, start-request pickup) are not slowed; `READ_NOW_MIN_MS` floor stays.
   - P6. Implemented as a rung-offset input to `Schedule` (`crates/pernix-orca/src/schedule.rs`), pure and unit-tested per rung; no allocation, no clock read.

### Requirement 4: Soak

**User Story:** As the human, I want a soak that runs the daemon under scripted load and fails on growth, so that leaks and creeping CPU are caught without a paid CI runner.

#### Acceptance Criteria

1. One Rust integration test (for example `crates/pernix-daemon/tests/soak.rs`) SHALL start `pernixd` as a child with scratch HOME, scratch data dir, loopback ephemeral ports, `fake-orca` and `fake-gh`, and drive the scripted load (Q6) for a duration read from an env var, default the short duration (Q7).
2. The test SHALL measure the child from outside every 5 s (macOS `proc_pid_rusage`, Linux `/proc/<pid>`), and SHALL fail WHEN any bound of Q6 is passed: absolute memory, memory growth after warm-up, CPU average, CPU growth between first and last steady window. Debug builds SHALL use 10x CPU bounds (F11 pattern, Q8); memory bounds SHALL be the same in debug unless the design measures otherwise. No retry and no other widening (RL10).
3. The test SHALL also read `/api/system` `footprint` during the run and fail IF the daemon's own figures disagree with the outside measurement beyond R1.8 tolerances, or IF a breach or step-down is reported while the outside measurement is under the limits.
4. WHEN the test ends THEN it SHALL write a plain-text report (samples, bounds, verdict, OS, build profile, duration) to a path from an env var, default inside its scratch dir, and SHALL remove its scratch dir on pass.
5. The short run SHALL be part of `cargo test --workspace` on macOS and Linux and SHALL take at most 60 s wall. No `#[ignore]`. Windows: the test SHALL compile (cross-clippy) and skip with a printed reason, since no Windows host exists (RL6).
6. The short run shares the machine with the rest of `cargo test --workspace`, so its CPU bound SHALL NOT flake (RL10). Design SHALL pick one:
   - (a) show 0 failures in 20 consecutive full `cargo test --workspace` runs on macOS and in the Linux container. These runs are evidence-class load and SHALL run only in an evidence slot the human grants (RL8).
   - (b) run the short soak's CPU assertion only in its own serial step, keeping its memory assertions in the workspace run.
7. The longer run SHALL be one local command documented in the test's header (for example `PERNIX_SOAK_SECS=1800 cargo test --release -p pernix-daemon --test soak -- --nocapture`). Any run over 2 min needs the human's evidence slot (RL5, RL8).
8. (Q7 ruling) `.github/workflows/nightly.yml` SHALL trigger on `workflow_dispatch` only, with no `schedule`, so nothing fails nightly while billing refuses jobs. It SHALL run the same command, print the report to the job log (no upload step, no new action; design gate DQ7 ruling), and never be the only way to run the soak. Its header comment and the closeout SHALL say how to turn the schedule on (add `schedule: - cron: '0 3 * * *'` under `on:`). No worker runs it (NG7).
9. No soak or test SHALL touch real Orca, `gh`, service managers, `~/.pernix`, or write outside its scratch dir (RL3).

### Requirement 5: Protocol and compatibility

**User Story:** As the human, I want old and new CLI and daemon to keep working together, so that an upgrade on one machine does not break the other.

#### Acceptance Criteria

1. Every new wire field SHALL be optional; no field removed or renamed. `PROTOCOL` SHALL stay 5 unless Q1 rules otherwise.
2. An old-bodies-decode test SHALL decode new `SystemStatus` JSON (with `footprint`) with main `22f31b7` types, and main-era JSON (without `footprint`) with new types, both re-encoding unchanged (extends `wire_roundtrip.rs:1934`).
3. `pernix --json system` against the new daemon SHALL pass the field through; the CLI roundtrip tests (`crates/pernix-cli/tests/system.rs`, `commands.rs:539`) SHALL stay green.
4. Generated TS (`web/src/api/*.ts`) SHALL be regenerated, not hand-edited; gen-ts drift check green; at most 8 new generated files per commit.

## Non-Functional Requirements

### Code Architecture and Modularity
- OS calls for sampling live where `libc` and `windows-sys` already are (`pernix-api` or `pernix-daemon`); pure ring, averages and watchdog rules in a crate without OS calls, unit-tested with injected samples.
- `unsafe` only in the sampling functions, local `#[allow(unsafe_code)]` with a reason and a `// SAFETY:` line per call (P1 lint table).

### Performance
- Sampling cost stated in design.md, measured on this host for macOS and in the Linux evidence container: target under 5 µs per sample, under 0.0001 % of a core at one sample per 60 s (F9: macOS 0.5 µs).
- Zero heap allocations per sample and per `footprint` field served beyond the existing `SystemStatus` build.
- With no step-down in force, no change to Orca reader cadence, idle wakes or idle request count (engine-api R16, board-ui idle budgets). A step-down only lengthens cadences (R3.7).
- Web: no entry growth (RL2); System route cap raised only by measured bytes in the commit body.

### Security
- Footprint holds numbers only: no paths, tokens, pids or user names. Copy report stays secret-free.
- Soak and tests: scratch HOME and data dirs, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` by explicit `unset` lines, loopback ephemeral ports, fakes only (RL3). Tripwire `crates/pernix-svc/tests/tripwire.rs` stays green.

### Reliability
- A failed sample source never stops the daemon or the Orca thread (R1.3), and never steps tiers (absent value, no breach).
- Soak short run must not flake: bounds sized from measured variance in design.md, with the measured spread stated; CPU bound per R4.6, no retry (RL10).
- No `#[ignore]` reaches main.

### Usability
- Plain UI text; numbers with units; "measuring" before 2 samples; over-limit shown by colour and text (R2.3); slowed state in plain words (R2.8).
- Closeout lists untested on Windows: sampling sources, allocation counter, step-down against a Windows daemon, footer against a Windows daemon, soak (skips there).

## Open questions

1. [x] **Q1 Route and PROTOCOL.** Which route carries the numbers, and must `PROTOCOL` move from 5?
   - O1 (rec): optional `footprint` on `SystemStatus` at `GET /api/system` (F6, earlier specs reserved it there; System page already polls it). `PROTOCOL` stays 5: lenient decode (F7) means an older CLI ignores the field and a newer CLI reads it as absent from an older daemon; the web hides the footer when absent (R2.2). Proof: R5.2 both-direction old-bodies-decode test plus R5.3 CLI roundtrips, as project-store Q6.
   - O2: new route `GET /api/footprint`. Rejected: second poll from the page, new route on both listeners, no gain.
   - O3: `PROTOCOL` 5 -> 6. Rejected: no decode break exists to guard against; a bump forces every CLI and daemon upgrade in lockstep.
   - **Ruled O1 (rec).** R5.
2. [x] **Q2 Measurement cost and cadence.** No extra thread or timer that costs steady CPU.
   - O1 (rec): sample on an existing `pernix-orca` thread wake, at most once per 60 s (R1.1). Wake period is 2-10 s with Orca up, up to 120 s with Orca down (F8), so sample spacing is 60-130 s; averages divide CPU delta by wall delta, so spacing does not skew them. Measured cost 0.5 µs per sample on macOS (F9): under 0.000001 % of a core. Idle wakes unchanged.
   - O2: sample on each `/api/system` request. Zero cost when nobody looks, but the watchdog then sees nothing while the page is closed. Rejected for G3.
   - O3: own 60 s timer. Rejected by the brief (adds a wake source).
   - **Ruled O1 (rec).** R1.1.
3. [x] **Q3 Watchdog action.** AR §9.8 and AR §12 ("same contract") say the watchdog steps Orca tiers one rung slower on a breach and restores one rung per 15 min clear (F2).
   - O1: record only, no cadence change. Rejected: drops an approved requirement.
   - O2: record and step tiers per OD §10 (rung-offset input to `Schedule`, tests per rung, plain footer line).
   - **Ruled O2.** Human: "implement the step-down as the approved architecture says (AR 9.8, AR 12) ... and also record it on the System page and in the log. Record-only would drop an approved requirement. It still never exits or restarts." Step-up from OD §10 (each 15 min clear restores one rung). Parts not in an approved doc are proposals P1-P6 for the design gate (R3.9). R2.8, R3.4-R3.9.
4. [x] **Q4 Watchdog limits.** Approved docs state CPU 0.15 % of a core sustained and 40 MB RSS (F1); they state no sample count, hold or clear rule for Pernix.
   - O1 (rec): limits = D9 (CPU on the 15 min average, memory on each sample); breach after 2 consecutive samples over, end after 2 under, hold 2 samples after start and each cold scan (OD §10 values). Memory on resident bytes (RSS, as D9 says), not macOS phys footprint.
   - O2: CPU on the 1 min average. Rejected: D9 says "sustained"; 1 min peaks at start-up and cold scan would breach by design.
   - **Ruled O1 (rec).** R3.1-R3.3. A breach also triggers the step-down (R3.7).
5. [x] **Q5 "Idle tick: 0 allocations" row.** DS12 shows a live allocation count per unchanged Orca tick; `pernixd` cannot count allocations today (F14).
   - O1 (rec): `pernixd` wraps the system allocator with a thread-local counter (no atomics) read around unchanged ticks on the `pernix-orca` thread; served as allocations on the last unchanged tick. Cost: one thread-local add per allocation on every thread; design.md measures it on `perf.rs` rows and falls back to O2 if any release ceiling moves by more than 2 %.
   - O2: drop the row; footer shows CPU, Memory, In memory. Zero-allocation tick stays proven by tests only. Deviation from DS12.
   - O3: static text from tests. Rejected: not a measurement.
   - **Ruled O1.** Human: if the fallback triggers (a perf ceiling moves over 2 %), stop and ask before dropping the row; the row is in the approved design. R1.9, RL9.
6. [x] **Q6 Soak load and bounds.** No approved doc states soak load or growth bounds. Proposed, to be confirmed by design.md measurement (each bound set from measured spread, re-asked if it moves):
   - Load: 300-item fixture store across 2 scratch repos; `fake-orca` with terminal rows changing every 10 s (one watched agent, keeps T0 at 2 s); one SSE client; one `pernix watch --board`; `GET /api/system` every 5 s (System page open); one item edit per 15 s and one thread post per 30 s via `pernix`; `fake-gh` with one pending PR.
   - Bounds: resident memory under 40 MB at every sample (D9); growth from end of warm-up (first 20 % of the run, at least 10 s) to end at most 2 MiB short run, at most 4 MiB in 30 min; CPU average over the steady part under 0.15 % of a core release (D9 applied to this load); last steady window CPU at most 1.5x the first steady window plus 0.01 % of a core.
   - Rec: accept the load shape; bounds above as starting values; design.md replaces them with measured values plus stated margin.
   - **Ruled rec.** R4.1-R4.3. CPU bound of the short run also under R4.6.
7. [x] **Q7 Nightly while GitHub refuses jobs.**
   - O1: one test, three uses. Short run inside `cargo test --workspace` (R4.5); long run by one local command (R4.7), 30 min for evidence, needs the evidence slot; workflow file on a daily schedule and manual dispatch. Evidence is local: macOS host plus Linux `ubuntu:24.04` non-root container, report files quoted in `evidence-local.md`.
   - O2: no workflow file until billing works. Leaves proposal P14 row's file missing.
   - **Ruled: O1 with `workflow_dispatch` only, no `schedule`,** so nothing fails nightly while billing blocks jobs. File comment and closeout say how to turn the schedule on. R4.8, NG9.
8. [x] **Q8 Short run in the debug test job.** `cargo test --workspace` builds debug. R4.2 uses 10x CPU bounds in debug and the same memory bounds. Rec: accept; if debug memory exceeds 40 MB on the fixture, design.md states a debug memory bound from measurement and asks.
   - **Ruled rec.** R4.2. The 10x debug factor is the only allowed widening (RL10).
