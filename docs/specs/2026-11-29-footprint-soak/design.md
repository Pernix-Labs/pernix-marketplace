---
status: approved
createdAt: 2026-11-29T15:22:43Z
updatedAt: 2026-11-30T05:06:05Z
approvedAt: 2026-11-29T15:31:28Z
---

# Design: Footprint soak (self-measurement, footer, watchdog, soak)

**Spec ID:** 2026-11-29-footprint-soak
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-29T15:09:32Z; R2.7, R2.8 edited per design gate DQ1 ruling)
**Design gate:** rulings 2026-11-29T15:26:56Z folded (DQ1-DQ7, notes 1-2).

## Overview

`pernixd` samples own CPU time and resident bytes on the existing `pernix-orca` thread wake, at most once per 60 s. Pure `Meter` (pernix-engine) keeps a 16-slot ring, derives 1 min and 15 min CPU, runs the watchdog (breach, end, step-down, step-up) and hands a `Copy` view to `Shared`. `GET /api/system` copies that view into optional `SystemStatus.footprint`. Web System page renders the DS12 footer from a new file inside the SystemPage chunk. Watchdog steps Orca tiers through a rung-offset input on `Schedule`. Soak test spawns `pernixd` against `FakeRuntime` and `fake-gh`, drives scripted load, measures from outside. Base main `22f31b7`.

Design measurements (this Mac, aarch64 macOS, release, short runs only; Linux "measured in evidence"):

| # | What | Result |
|---|---|---|
| M1 | Sample cost (F9, scratch C bench) | `proc_pid_rusage` V4 0.48-0.59 µs, `getrusage` 0.26 µs. 1 per 60 s = under 0.000001 % of a core. Linux `/proc/self/statm`: measured in evidence |
| M2 | Idle release `pernixd` at `22f31b7`, scratch HOME, `env -i`, Orca absent, 65 s | RSS 4 944 KiB at 5 s and 65 s. CPU 0:00.01 at both (under 10 ms per 60 s, `ps` resolution: under 0.017 % of a core) |
| M3 | Thread-local counting allocator as `#[global_allocator]` on `crates/pernix-daemon/tests/perf.rs`, release, 7 runs each, interleaved | Table in DQ4. Medians within run-to-run spread on 16 of 18 rows |
| M4 | Soak load CPU, estimated from `perf.rs` medians | edit 9.76 ms per 15 s = 0.065 %, post 16.55 ms per 30 s = 0.055 %, board-read-sized `/api/system` 0.35 ms per 5 s = 0.007 %: at least 0.127 % of a core before Orca reads and SSE. Soak bound from measurement: DQ2 |

Disk 115 GiB free, battery 55 % on AC, `docker info` ok (not used: container runs are evidence).

## Code Reuse Analysis

### Existing Components to Leverage
- **`orca_thread`** (`crates/pernix-api/src/lib.rs:263`): loop `step` then `park_timeout`. Sampling and watchdog run after `step`, same thread, no new wake (R1.1, Q2).
- **`pernix_engine::orca::Shared`** (`crates/pernix-engine/src/orca.rs:93`): gains `meter: Mutex<meter::View>` and `scans: OnceLock<Arc<AtomicU32>>`.
- **`Schedule`** (`crates/pernix-orca/src/schedule.rs`): `RUNGS_S` reused as the step ladder; `cadence_ms` maps through the offset. Probe backoff and `forced` paths untouched (P4, P5).
- **`Clock`** (`crates/pernix-engine/src/clock.rs`): `mono_ms` for spans, `now` for served times. `TestClock` drives unit tests.
- **`status::build`** (`crates/pernix-engine/src/status.rs:16`) and `routes::system` (`crates/pernix-api/src/routes.rs:1145`): one more optional field, values from memory.
- **`libc`, `windows-sys`** already in `pernix-api` (`Cargo.toml:21,29`) with `Win32_System_Threading`, `Win32_System_ProcessStatus`. No new dependency (RL4).
- **Counting allocator pattern** (`crates/pernix-daemon/tests/alloc.rs:35-60`): `thread_local!` `Cell`, `try_with`, forwards to `System`. Same shape for runtime counter (R1.9), switch form C3b if the DQ4 gate trips.
- **Outside measurement** `usage(pid)` (`crates/pernix-cli/tests/perf.rs:268-320`, macOS `proc_pid_rusage`, Linux `/proc/<pid>/stat` + status). Moved to `crates/pernix-daemon/tests/support/usage.rs` with current RSS added (`ri_resident_size`, `VmRSS`); CLI perf test keeps its copy (no cross-crate test support exists).
- **Test daemon spawn** `support::Proc::spawn_env` (`crates/pernix-daemon/tests/support/mod.rs:791`), `fake_orca`, `fake_gh_cfg`, `FakeRuntime::start` + `user_data_dir()` (`crates/pernix-orca/src/fake/mod.rs:34,67`), `support::world` seeding.
- **`ceiling()` 10x debug** (`crates/pernix-daemon/tests/perf.rs:36`): same rule in soak (Q8).
- **System page** poll `POLL_MS` 5 s, `reportText` (`web/src/system/model.ts:27,328`), axe and e2e fakes (`web/e2e/axe.spec.ts`, `web/e2e/system.spec.ts`).
- **gen-ts** (`ts_rs` on `wire.rs`): regenerated, drift check.

### Integration Points
- **Wire**: `SystemStatus.footprint: Option<Footprint>`, lenient decode, `PROTOCOL` stays 5 (Q1).
- **Engine `Core`**: `rescan` stores duration and bumps a scan counter (R1.6, R3.2 hold).
- **pernixd `main.rs`**: declares `#[global_allocator]` with `pernix_api::meter::CountAlloc`, sets `Opts.counts_allocs = true`.
- **CI**: `.github/workflows/build.yml` cargo job gains one serial soak CPU step (DQ3 (b)); new `.github/workflows/nightly.yml` manual dispatch only, report to job log, no new action (DQ7).
- **Storage**: none. In memory only (NG5).

## Architecture

Single writer: `pernix-orca` thread owns `Meter`, `Reader`, OS source. Readers (`/api/system`) copy a `Copy` view under a short `Mutex`. Pure rules in engine (no OS calls), OS calls in api (P1 lint table, local `#[allow(unsafe_code)]`).

```mermaid
graph TD
  subgraph orca["pernix-orca thread (existing)"]
    S[step: Reader.tick] --> M{60 s since last sample?}
    M -- no --> P[park_timeout]
    M -- yes --> O[OsSource.sample<br/>pernix-api meter_os.rs]
    O --> R[Meter.push<br/>pernix-engine meter.rs]
    R --> W[watchdog: breach/end,<br/>step-down/step-up]
    W -- offset changed --> SO[Reader.set_slow -> Schedule]
  W -- offset 0->1 / k->0 --> SL[slowed.since / restored_at]
    W -- transition --> L[stderr: pernixd: footprint ...]
    R --> V[Shared.meter = View]
    V --> P
  end
  C[Core.rescan] -- duration, scans += 1 --> SC[Arc AtomicU32 scans]
  SC -. hold 2 samples .-> W
  A[GET /api/system] --> V2[copy View + Core items, scan ms]
  V2 --> F[SystemStatus.footprint]
  F --> WEB[System page footer<br/>SystemPage chunk]
  AL[CountAlloc TLS counter] -. around unchanged tick .-> R
```

Watchdog states per limit (CPU on 15 min average, RSS per sample) and the shared offset:

```mermaid
stateDiagram-v2
  [*] --> Hold: start / cold scan
  Hold --> Clear: 2 samples taken
  Clear --> Over1: sample over
  Over1 --> Clear: sample under
  Over1 --> Breach: 2nd sample over -> offset += 1
  Breach --> Breach: 15 min more in breach -> offset += 1 (P1, cap)
  Breach --> Under1: sample under
  Under1 --> Breach: sample over
  Under1 --> Clear: 2nd sample under -> ended breach kept, clear clock starts (P2)
  Clear --> Clear: 15 min clear and offset > 0 -> offset -= 1, clock restarts; offset reaches 0 -> restored_at = now
```

### Modular Design Principles
- `meter.rs` (engine): ring, averages, watchdog, view. Pure, injected `Sample`, unit-tested.
- `meter_os.rs` (api): one `sample()` per OS, `unsafe` only here.
- `alloc_count.rs` (api): `CountAlloc` and TLS read (C3, or C3b after the DQ4 gate).
- Web: `footprint.ts` text, `Footprint.tsx` render; `model.ts` untouched (shared with `/project`).

## Components and Interfaces

### C1 `pernix_engine::meter` (`crates/pernix-engine/src/meter.rs`, new)
- **Purpose:** R1.4, R1.7, R3.1-R3.3, R3.7-R3.9.
- **Interfaces:**
  - `pub const LIMIT_CPU_PPM: u32 = 1_500` (0.15 % of a core in parts per million), `pub const LIMIT_RSS: u64 = 40 << 20`, `HOLD_SAMPLES: u8 = 2`, `MIN_GAP_MS: u64 = 60_000`, `CLEAR_MS: u64 = 900_000`, `RING: usize = 16` (R3.1: one place).
    - Amendment 2026-11-30: the human raised the CPU limit to 0.2 % of one core (`LIMIT_CPU_PPM = 2_000`): "Raise the CPU limit to 0.2%. No other changes." Record: [amendment-cpu-limit.md](./amendment-cpu-limit.md).
  - `pub struct Sample { mono_ms: u64, wall: Millis, cpu_ns: Option<u64>, rss: Option<u64> }`.
  - `pub struct Meter` (fixed arrays, no `Vec`): `new(now)`, `due(&self, mono_ms) -> bool`, `push(&mut self, s: Sample, scans: u32) -> Step`, `view(&self) -> View`, `set_idle_allocs(&mut self, n: u32)`.
  - `pub struct Step { offset: u8, changed: bool, events: [Option<Event>; 4] }`; `Event` = `BreachStart(Limit)`, `BreachEnd(Limit)`, `SlowDown(u8)`, `SlowUp(u8)` (log lines R3.5, fixed array, no alloc). `SlowUp(0)` logs `pernixd: footprint normal rate restored`.
- **Rules:**
  - CPU % = Δ`cpu_ns` / Δwall ns, as ppm. `cpu1` = last two samples (spacing ≥ 60 s). `cpu15` = newest vs newest slot at least 15 min older; else vs first sample since start, `span_ms` served, web says "since start" when span < 15 min.
  - Fewer than 2 samples with CPU: CPU fields `None` (R1.7). Source `None`: value absent, never 0, counts as neither over nor under (R1.3).
  - Hold: `hold = 2` at start and whenever `scans` differs from last seen (R3.2).
  - Rebase (review F1 ruling): when a hold ends (start hold and every cold-scan hold), `cpu15` skips ring slots taken before the sample that ended the latest hold, so the since-start span and served `cpuSpanMs` start after the hold; once 15 min of post-hold history exists the normal 15 min base applies. `cpu1` unchanged.
  - Breach: 2 consecutive over; end: 2 consecutive under; per limit keeps `since`, `peak`, last ended `(start, end, peak)` (R3.3).
  - Offset (DQ1 ruled P1-P6): `+1` on any breach start; `+1` per further 15 min a breach lasts (P1); cap `MAX_SLOW = 5` (2 s to 120 s). `-1` when no limit in breach for 15 min since last breach end, clock restarts per restore and on any new breach (P2).
  - Slowed state (DQ1 ruling): offset 0 -> 1 sets `slowed_since = wall`, clears `restored_at`. Further steps down and partial restores keep `slowed_since`. Offset k -> 0 clears `slowed_since`, sets `restored_at = wall`. `restored_at` stays until the next step-down or exit (same lifetime as ended breaches, R3.3).
- **Dependencies:** `pernix_model::Millis`, std.
- **Reuses:** `Clock` values from caller.

### C2 OS source (`crates/pernix-api/src/meter_os.rs`, new)
- **Purpose:** R1.3.
- **Interfaces:** `pub fn sample(mono_ms: u64, wall: Millis) -> Sample`; zero heap allocation.
- **macOS:** `proc_pid_rusage(getpid(), RUSAGE_INFO_V4)`: `ri_user_time + ri_system_time` (mach ticks, `mach_timebase_info` read once into a `OnceLock<(u32, u32)>`), `ri_resident_size`.
- **Linux:** `getrusage(RUSAGE_SELF)` `ru_utime + ru_stime`; `/proc/self/statm` via `File::open` (std builds short path `CStr` on stack) + `read` into `[u8; 96]`, field 2 × `sysconf(_SC_PAGESIZE)` (read once).
- **Windows:** `GetProcessTimes(GetCurrentProcess())` kernel + user (100 ns), `K32GetProcessMemoryInfo` `WorkingSetSize`. Cross-clippy only (RL6).
- Each `unsafe` call: `// SAFETY:` line, local `#[allow(unsafe_code)]` with reason. Error: that field `None`.

### C3 `CountAlloc` (`crates/pernix-api/src/alloc_count.rs`, new)
- **Purpose:** R1.9 (Q5 O1).
- **Interfaces:** `pub struct CountAlloc;` `unsafe impl GlobalAlloc` forwarding to `System`, `thread_local!` `Cell<u64>` bumped on `alloc`, `alloc_zeroed`, `realloc` (`try_with`, as `tests/alloc.rs`). `pub fn thread_allocs() -> u64`.
- **Use:** `crates/pernix-daemon/src/main.rs`: `#[global_allocator] static ALLOC: pernix_api::alloc_count::CountAlloc = CountAlloc;`. `Opts.counts_allocs: bool` (pernixd `true`, tests default `false`, then the field is absent, never a false 0).
- **Cost:** M3, DQ4 (ruled O1, gate below).

### C3b `CountAlloc` switch form (only if the DQ4 gate trips)
- Same file and API plus `pub fn count_on(on: bool)`. TLS `ON: Cell<bool>` and `N: Cell<u64>`, both `const` init (no lazy-init branch). `alloc`, `alloc_zeroed`, `realloc`: `if ON.try_with(Cell::get) == Ok(true) { N += 1 }`. Off by default on every thread, so other threads pay one TLS load and one predictable branch.
- `orca_thread` (C4): `count_on(true)` before `step`, `count_on(false)` after. Nothing else turns it on.

### DQ4 gate (copy into the tasks.md task that adds `CountAlloc`)
1. On the implementation commit, rerun the M3 table: release, `crates/pernix-daemon/tests/perf.rs` with C3 as `#[global_allocator]` vs without, 7 interleaved runs per row, medians, base spread %, Δ % of row, Δ % of ceiling.
2. Trip IF any row's Δ % of ceiling is over 2 % (RL9, ruled as percent of ceiling) OR "daemon open, reads.json 10 000 marks" or "render with lines, 1 MiB mixed" has Δ % of row above its base spread %.
3. Not tripped: keep C3, record the table in the commit body and closeout.
4. Tripped: build C3b, rerun the same table with C3b. Send both tables (C3, C3b) to the coordinator for the human with `orca orchestration ask`, then stop. The Idle tick row (`#[global_allocator]` in `crates/pernix-daemon/src/main.rs`, `Opts.counts_allocs = true`, served `idleTickAllocs`) does not land until the human rules. Footer and wire code may land: the row renders only when `idleTickAllocs` is present.

### C4 Orca thread hook (`crates/pernix-api/src/lib.rs` `orca_thread`)
- **Purpose:** wire C1-C3 into the existing loop. No new thread, timer or wake (R1.1).
- **Flow per wake:** (C3b adds `count_on(true)` before `step` and `count_on(false)` after) `a0 = thread_allocs()`; `before = published ptr`; `due = step(..)`; if unchanged (`Arc::ptr_eq`) and `counts_allocs`: `meter.set_idle_allocs(thread_allocs() - a0)`. If `meter.due(now)`: `let st = meter.push(meter_os::sample(now, clock.now()), scans)`; if `st.changed` `reader.set_slow(st.offset)`; log `st.events`; `*shared.meter.lock() = meter.view()`. Then existing `park_timeout`.
- Offset change re-runs `next_due` before park so the new cadence takes effect this wake.

### C5 Schedule rung offset (`crates/pernix-orca/src/schedule.rs`, `reader.rs`)
- **Purpose:** R3.7, R3.8, P3-P6.
- **Interfaces:** `Schedule::set_slow(&mut self, k: u8)`, `Reader::set_slow(k)` forwards. `cadence_ms` result `s` maps: `RUNGS_S` index `i` of `s` -> `RUNGS_S[min(i + k, 5)]`; `s` not on the ladder (T2b 300 s) unchanged (P3). `k = 0` returns input unchanged (offset 0 = today's cadences, idle wakes unchanged).
- Untouched: `is_unavailable` probe backoff (P4), `forced` / `read_now` / `READ_NOW_MIN_MS` (P5). No alloc, no clock read (P6).
- Effect table (offset 1): T0 2/5/10 -> 5/10/20 s, T1 10/60 -> 20/120 s, T2 and T2r 60 -> 120 s, T2b 300 s unchanged. Offset 5: every laddered tier 120 s.

### C6 Wire and route (`crates/pernix-model/src/wire.rs`, `crates/pernix-engine/src/status.rs`, `crates/pernix-api/src/routes.rs`)
- **Purpose:** R1.5, R5.
- `status::build` gains `footprint: Option<Footprint>` param; route builds it from `*shared.meter.lock()` (copy), `core.index_len()`, `core.scan_ms()`, `clock.mono_ms()` for `sampleAgeMs`; `slowed` and `restoredAt` from the view. No syscall, no allocation beyond existing `SystemStatus` build.

### C7 Core scan (`crates/pernix-engine/src/core.rs`)
- **Purpose:** R1.6, R3.2 hold.
- `rescan` wraps `Index::scan` with `cfg.clock.mono_ms()`; stores `scan_ms: Option<u64>`; bumps `scans: Arc<AtomicU32>`. `Core::scans() -> Arc<AtomicU32>`; `pernix_api::start` puts it in `Shared.scans` (`OnceLock`) after `Core::open`. Meter reads it per sample; unset = start hold only.

### C8 Web footer (`web/src/system/footprint.ts`, `web/src/system/Footprint.tsx`, `SystemPage.tsx`, `system.css`)
- **Purpose:** R2.
- `footprint.ts`: `footprintRows(f, now) -> Row[]` (label, value text, over flag, over text), `slowedText(f)`, `rateText(f)`, `footprintReport(f, now) -> string`. Text: "<n> % of a core · target under <limit> %", "<n> MB · target under <limit> MB" (MB = 2^20 B, D2), "<n> allocations", "<n> items · cold scan <n> ms", "Still measuring", "since start", "Over target since 14:31".
- Rate line (DQ1 ruling, R2.8), at most one, from wire data only: `slowed` present -> "Reading Orca less often since 14:31 to stay under target" (`slowed.since`, same text for any rung count); else `restoredAt` present -> "Reading Orca at the normal rate again since 15:02"; else no line. Times local HH:MM. No rung numbers, tier names or cadences.
- `Footprint.tsx`: DS12 rows below repos table (desktop) / list (mobile); caution class on over values plus text (R2.3). Rate line as plain text below the rows, no caution colour when restored. Idle tick row only when `idleTickAllocs` present. Absent `footprint`: renders nothing (R2.2).
- `SystemPage.tsx`: static import (same lazy chunk), renders `<Footprint>`, copy report = `reportText(s, now) + footprintReport(...)` in the page, so `model.ts` and `/project` do not grow.
- No new request or timer: data from existing 5 s poll (R2.4).

### C9 Soak (`crates/pernix-daemon/tests/soak.rs`, `support/usage.rs`, `support/mod.rs`)
- **Purpose:** R4.
- **Setup:** `Scratch` (scratch HOME, data dir), seed 300 items over 2 repos with in-process `Core` + `support::world` helpers, drop `Core`. `FakeRuntime::start(fixtures)` in test process; `Proc::spawn_env` gains `orca_user_data: Option<&Path>` so the child reads `fake.user_data_dir()`. `fake-gh` with one pending PR. Loopback ephemeral ports. Env: `Command::env_clear` + explicit vars (as `Proc`); shell steps use explicit `unset` lines.
- **Load (Q6):** test threads: terminal fixture rewritten every 10 s (one watched agent, T0 2 s); one SSE client (hyper); one `pernix watch --board` in-process via `pernix_cli` (as svc tests drive the CLI in process); `GET /api/system` every 5 s; item edit per 15 s, thread post per 30 s via in-process `pernix_cli`.
- **Measure:** child every 5 s via `usage(pid)` (CPU ns, RSS now, RSS peak); `/api/system` `footprint` read alongside.
- **Duration:** `PERNIX_SOAK_SECS`, default 40 (wall ≤ 60 s with seeding and spawn, R4.5). Warm-up first 20 %, at least 10 s.
- **Assertions:**
  - Always: RSS < bound at every sample; RSS growth warm-up to end ≤ bound; own RSS vs outside within R1.8 tolerance; R4.3 breach check (N2), below.
  - Own-vs-outside agreement covers RSS only (N1): the 40 s short run gets one own sample, so own CPU is absent; CPU agreement is proved by the R1.8 `meter_os.rs` test. Long run prints own CPU beside outside CPU, not asserted.
  - CPU (mean over steady part, first vs last steady window): only when `PERNIX_SOAK_CPU=1` (DQ3 (b)); otherwise printed, not asserted. Bounds per DQ2 O1.
  - R4.3 breach check, per breach start the daemon reports (step-downs follow breach starts, so this covers them): the soak locates the daemon's two breaching samples by wall time from `footprint` `sampleAgeMs` read at each 5 s poll, and takes the outside reading at the instant nearest each sample time. Outside value over that same span: CPU = Δ outside CPU ns / Δ wall over the span the daemon used (15 min, or since start), RSS = outside RSS at each of the two samples. Fail only when the outside value is under the limit by more than the R1.8 agreement tolerance (CPU 10 ms over the span, RSS 10 % or 1 MiB). Inside that band: recorded in the report as "at limit", not asserted. The limit is not widened (RL10); the band absorbs only measurement disagreement.
  - Step-down is not asserted absent (N2): under this load the CPU 15 min average can pass 0.15 % and step tiers down by design.
  - Debug: CPU bounds 10x (Q8), RSS per DQ5.
- **Report:** plain text to `PERNIX_SOAK_REPORT` or `<scratch>/soak-report.txt`, and printed to stdout at the end, pass or fail (DQ7): samples, bounds used, measured steady load CPU and spread (DQ2), verdict, OS, build profile, duration, breaches per limit (start, end, peak, R4.3 result: confirmed, at limit), and whether a step-down happened: first step-down time, highest rung count, restored time, total time slowed (N2). Scratch removed on pass (R4.4).
- **Windows:** `#[cfg(not(any(target_os = "macos", target_os = "linux")))]` test prints skip reason (R4.5).
- **Header:** long run command `PERNIX_SOAK_SECS=1800 PERNIX_SOAK_CPU=1 cargo test --release -p pernix-daemon --test soak -- --nocapture`; over 2 min needs the human's evidence slot (R4.7).

### C10 Workflows (`.github/workflows/nightly.yml` new, `build.yml`)
- `nightly.yml`: `on: workflow_dispatch` only. Matrix `ubuntu-24.04`, `macos-15`; steps as `build.yml` cargo job (`actions/checkout@v4`, `rustup toolchain install`, `Swatinem/rust-cache@v2`), builds `fake-orca` (`cargo build -p pernix-orca --features fake --bin fake-orca`), runs C9 long command (`--nocapture`), so the report prints to the job log (DQ7: no upload step, no new action; the workflow cannot run today, so an upload step would be untested code). Header comment: turn on schedule by adding `schedule: - cron: '0 3 * * *'` under `on:` (R4.8).
- `build.yml` cargo job (DQ3 (b)): one step after workspace tests: `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1`. Workers never run workflows (NG7).

## Data Models

### `Footprint` (wire, camelCase, every field optional unless noted)
```
cpuPpm15?: u32        // parts per million of one core, newest vs >= 15 min older (or since start)
cpuSpanMs?: u64       // span of cpuPpm15
cpuPpm1?: u32
rssBytes?: u64
rssPeakBytes?: u64
sampleAgeMs?: u64
limits: FootprintLimits            // required
cpu: LimitState                    // required
rss: LimitState                    // required
idleTickAllocs?: u32  // absent when pernixd runs without CountAlloc
items: u32                         // required
coldScanMs?: u64
slowed?: Slowed
restoredAt?: Millis   // last time all rungs were restored; absent while slowed or if never slowed (DQ1 ruling)
```
### `FootprintLimits`: `cpuPpm: u32` (1500), `rssBytes: u64` (41 943 040).
### `LimitState`: `overSince?: Millis`, `peak?: u64` (ppm or bytes), `last?: EndedBreach`.
### `EndedBreach`: `start: Millis`, `end: Millis`, `peak: u64`.
### `Slowed`: `rungs: u8` (1-5, not shown in UI), `since: Millis` (time offset left 0; kept across further steps and partial restores).
`slowed` and `restoredAt` are never both present.

Integers only (`SystemStatus` derives `Eq`). 5 new generated TS files (`Footprint`, `FootprintLimits`, `LimitState`, `EndedBreach`, `Slowed`): under the 8-per-commit rule.

### `meter::View` (engine, `Copy`)
Same fields minus `items`, `coldScanMs`, `sampleAgeMs` (route adds them), plus `sampled_mono: Option<u64>`. Includes `slowed` and `restored_at`.

## Error Handling

1. **Sample source fails** (syscall error, `/proc` unreadable): field `None`; no breach from it; daemon and thread continue (R1.3). UI: that row says the value is unavailable.
2. **`mach_timebase_info` denom 0**: treated as failure (CPU `None`).
3. **Clock goes back or same ms**: Δwall ≤ 0 -> CPU value kept from previous, no division.
4. **Mutex poisoned**: `into_inner` (existing pattern in `step`).
5. **Old daemon** (no `footprint`): footer absent, page fine (R2.2). **Old CLI**: ignores field (lenient decode, R5.2).
6. **Breach**: log line, caution colour + text, tiers slowed. No exit, restart, signal, item flag (R3.4, NG2).
7. **Soak child dies**: test fails with child exit status and stderr tail; report still written.

## Testing Strategy

### Unit Testing
- `meter.rs` with injected `Sample` + `TestClock` (R3.6): hold (start, after scan), one over, two over (breach + offset 1), two under (end, ended kept), CPU and RSS separately and together, source `None`, offset +1 per 15 min continued breach (P1), cap 5, 15 min clear restores one, clock restart on new breach (P2), events array per transition, since-start span, fewer than 2 samples. Slowed state: `slowed_since` set on 0 -> 1, kept on further step and partial restore; on k -> 0 `slowed` cleared and `restored_at` set; new step-down clears `restored_at`; `SlowUp(0)` event.
- `schedule.rs`: per tier per offset 0-5 table (C5), T2b unchanged, probe backoff unchanged, `read_now` 2 s floor unchanged, offset 0 equals current `next_due` sequence (existing tests stay green).
- `meter_os.rs` (macOS, Linux): R1.8 test: own RSS vs outside `usage` within 10 % or 1 MiB, own CPU vs outside within 10 ms over 5 s busy loop.
- Alloc (`crates/pernix-daemon/tests/alloc.rs`, existing counter): 0 allocations across 100 `meter_os::sample` + `Meter::push` + view copy (R1.2); `/api/system` row stays at its bound plus 0 for footprint (NFR). Existing unchanged-tick rows stay 0.
- Wire: `wire_roundtrip.rs:1934` extended: new JSON with `footprint` (one body with `slowed`, one with `restoredAt`) decodes into main `22f31b7` types (vendored old type copy as project-store Q6), main-era JSON decodes into new types, both re-encode unchanged (R5.2).
- Web vitest `footprint.test.ts`: absent, measuring, normal, over, since start, slowed one rung, slowed several (same text as one rung), restored ("Reading Orca at the normal rate again since 15:02", no slowed line), neither field (no rate line), Idle tick row absent without `idleTickAllocs`, report lines including the rate line, and no text holds rung counts, tier names, cadences or field names (R2.7).

### Integration Testing
- `crates/pernix-daemon/tests/system.rs`: `/api/system` carries `footprint` after a forced sample (seam: `Opts.meter_source: Option<Arc<dyn Fn(u64, Millis) -> Sample + Send + Sync>>` plus gap override, plain optional field as `Opts.ack_hook` and `Opts.procs`), items and cold scan ms set, `idleTickAllocs` absent when `counts_allocs` false.
- Step-down end to end with `FakeRuntime` and an injected source over limit (`Opts.meter_source`): `calls()` timestamps show T0 at the next rung and `/api/system` serves `slowed`; after injected clear plus `TestClock` 15 min, back to 2 s, `slowed` absent, `restoredAt` set.
- CLI: `pernix --json system` passes `footprint` (`crates/pernix-cli/tests/system.rs`), roundtrips green (R5.3).
- Soak C9 short run in `cargo test --workspace` (macOS, Linux): memory and RSS agreement; CPU assert in serial step `PERNIX_SOAK_CPU=1 ... --test-threads=1` (DQ3 (b)).
- DQ4 gate (C3 section) on the commit that adds `CountAlloc`.

### End-to-End Testing
- `web/e2e/system.spec.ts` with web fake (states normal, slowed, restored, absent): footer present, absent, slowed line, restored line with no slowed line.
- `web/e2e/axe.spec.ts`: System page with footer normal, slowed and restored, light and dark, desktop and mobile (R2.7, RL7).
- Gates and evidence per brief: `cargo clean -p` per member before gates, fake-orca rebuild, scratch HOME, tripwire green, independent review then "evidence slot?" (RL8). Linux `ubuntu:24.04` non-root container in evidence.

## Files

New: `crates/pernix-engine/src/meter.rs`, `crates/pernix-api/src/meter_os.rs`, `crates/pernix-api/src/alloc_count.rs`, `crates/pernix-daemon/tests/soak.rs`, `crates/pernix-daemon/tests/support/usage.rs`, `web/src/system/footprint.ts`, `web/src/system/footprint.test.ts`, `web/src/system/Footprint.tsx`, `.github/workflows/nightly.yml`, 5 `web/src/api/*.ts`. `docs/specs/2026-11-29-footprint-soak/closeout.md` records the DQ4 table and the DQ2 load CPU and bound.
Changed: `crates/pernix-engine/src/{lib.rs,orca.rs,core.rs,status.rs}`, `crates/pernix-orca/src/{schedule.rs,reader.rs}`, `crates/pernix-api/src/{lib.rs,routes.rs}`, `crates/pernix-model/src/wire.rs`, `crates/pernix-model/tests/wire_roundtrip.rs`, `crates/pernix-daemon/src/main.rs`, `crates/pernix-daemon/tests/{alloc.rs,system.rs,support/mod.rs}`, `crates/pernix-cli/tests/system.rs`, `web/src/system/{SystemPage.tsx,system.css}`, `web/e2e/{system.spec.ts,axe.spec.ts}`, web fake, `web/scripts/check-size.mjs` (caps by measured bytes, DQ6), `.github/workflows/build.yml`.

## Decisions

- **D1.** CPU on the wire as ppm of one core (integers; `Eq` on `SystemStatus`). Web shows `ppm / 10 000` %, 2 decimals.
- **D2.** Memory limit 40 MiB (41 943 040 B); footer "MB" = 2^20 B (Activity Monitor unit). D9 says "40 MB"; this reads it as MiB.
- **D3.** Watchdog and sampler on the Orca thread; route copies a `Copy` view. No atomics in the counter, one `Mutex` lock per sample and per request.
- **D4.** Footer code in the SystemPage chunk (static import), not its own chunk: a second lazy chunk costs a request and ~100 B gzip overhead. `model.ts` untouched so `/project` does not grow.
- **D5.** Rate line served as `slowed` / `restoredAt` (wire), text built in web. `restoredAt` lives until the next step-down or exit (DQ1 ruling).
- **D6.** `nightly.yml` uses only actions `build.yml` already uses; report goes to the job log (DQ7).

## Open questions

1. [x] **DQ1 R3.9 proposals P1-P6** (not in an approved doc; OD §10 gives only "steps every tier one rung slower" and "each 15 min clear restores one rung").
   - P1: one rung per breach start, one more per further 15 min in breach, cap at 120 s (offset 5). Rec.
   - P2: 15 min clear clock starts at last breach end, restarts per restore and on any new breach. Rec.
   - P3: T2b 300 s (off ladder) unchanged; laddered tiers stop at 120 s. Rec.
   - P4: probe backoff while Orca unavailable unchanged. Rec.
   - P5: forced reads (`read_now`, start-request pickup) not slowed, 2 s floor stays. Rec.
   - P6: rung-offset input `Schedule::set_slow`, pure, per-rung tests. Rec.
   - Rec: accept P1-P6 as written.
   - **Ruled: accept P1-P6.** Human: "Add: the System page shows that polling is slowed and since when in plain words, and the state after it stepped back." Folded: `Footprint.restoredAt`, rate line in C8, R2.7/R2.8 edited (design gate DQ1 ruling), tests in Testing Strategy.
2. [x] **DQ2 Soak bounds (Q6).** Load measurement needs the soak code, so numbers come in task 1 from 5 short runs (each ≤ 60 s, no evidence slot) on macOS; Linux in evidence. M4 estimate: the scripted load alone is at least 0.127 % of a core release (edit + post + system reads), close to the 0.15 % D9 bound before Orca reads. D9 is the idle-sustained target the watchdog guards, not a load target.
   - O1 (rec): watchdog keeps D9 (0.15 %, 40 MiB). Soak CPU bound = measured steady mean × 2, stated with spread; if that exceeds 0.3 % of a core release, stop and ask. Memory: 40 MiB absolute (D9), growth = max(measured growth × 2, 1 MiB) short run, 4 MiB in 30 min (Q6). CPU growth: last window ≤ 1.5 × first + 0.01 % (Q6).
   - O2: soak CPU bound = D9 0.15 % under this load. Risk: fails by design.
   - O3: lighter load (edit per 60 s, post per 120 s) so D9 applies. Changes the ruled Q6 load.
   - **Ruled rec (O1).** Human: "The closeout states the measured load CPU and the bound used." Folded: C9 report and closeout carry both.
3. [x] **DQ3 R4.6 choice.**
   - (b) (rec): CPU assertions only with `PERNIX_SOAK_CPU=1` in a serial step (`cargo test -p pernix-daemon --test soak -- --test-threads=1`) after workspace tests, in `build.yml` and the local gate. Memory and agreement assertions stay in `cargo test --workspace`. No evidence-class series needed; deterministic placement.
   - (a): CPU assert inside the workspace run, proven by 0 failures in 20 consecutive full workspace runs on macOS and Linux container. Evidence-class load (two platforms × 20 full runs), needs the evidence slot (RL8); a later added test can still break it.
   - **Ruled (b).** C9, C10 `build.yml` step.
4. [x] **DQ4 Counting allocator cost (Q5, RL9).** M3, release, medians of 7 runs each, interleaved:

   | row | ceiling ms | base ms | base spread % | counted ms | Δ % of row | Δ % of ceiling |
   |---|---|---|---|---|---|---|
   | command (edit title, apply + save, mean of 200) | 50 | 9.758 | 7.1 | 9.888 | +1.3 | +0.26 |
   | board read, 300 items, Human viewer with moves | 4 | 0.3547 | 2.7 | 0.3526 | -0.6 | -0.05 |
   | search, 300 items | 1 | 0.06727 | 1.4 | 0.06695 | -0.5 | -0.03 |
   | agent board_begin hold | 5 | 0.143 | 12.1 | 0.1403 | -1.9 | -0.05 |
   | agent board read, 300 items | 400 | 24.08 | 1.7 | 24.16 | +0.3 | +0.02 |
   | item read with locks + prUrl, 211 events | 5 | 0.3839 | 3.9 | 0.3908 | +1.8 | +0.14 |
   | item read with unread, 214 events | 5 | 0.431 | 1.3 | 0.4334 | +0.6 | +0.05 |
   | mark read, 1 000 marks (mean of 20) | 20 | 6.639 | 15.2 | 6.618 | -0.3 | -0.11 |
   | human post incl. marks write, 1 000 marks (mean of 20) | 50 | 16.55 | 6.1 | 16.34 | -1.3 | -0.42 |
   | warm pass, 300 items | 300 | 174.8 | 3.3 | 175.1 | +0.1 | +0.08 |
   | event append (mean of 1000) | 0.02 | 0.001105 | 5.2 | 0.001086 | -1.7 | -0.09 |
   | /healthz (mean of 1000) | 0.05 | 0.000013 | 23.1 | 0.000013 | +0.0 | +0.00 |
   | item read, tampered (10 paths) | 40 | 25.03 | 12.8 | 23.68 | -5.4 | -3.36 |
   | show changes, 10 paths | 100 | 42.45 | 16.5 | 44.79 | +5.5 | +2.35 |
   | restore, 10 paths | 500 | 44.78 | 17.1 | 44.56 | -0.5 | -0.04 |
   | render with lines, 64 KiB mixed (mean of 400) | 3 | 1.746 | 4.0 | 1.776 | +1.8 | +1.02 |
   | render with lines, 1 MiB mixed (mean of 30) | 60 | 32.1 | 2.0 | 33.08 | +3.1 | +1.63 |
   | daemon open, reads.json 10 000 marks | 20 | 2.483 | 5.7 | 2.781 | +12.0 | +1.49 |

   "Moves a ceiling over 2 %" is ambiguous. Read as Δ % of ceiling: one row over 2 % ("show changes" +2.35 %), inside its 16.5 % base spread; one row -3.36 % (faster, noise). Read as Δ % of row: "show changes" +5.5 % (inside spread), "render 1 MiB" +3.1 % (spread 2.0 %), "daemon open" +12.0 % (spread 5.7 %), the last two outside spread. RL9 says stop and ask before dropping the row, so this is the ask.
   - O1 (rec): keep the row (Q5 O1). Read RL9 as Δ % of ceiling with medians; the one row over 2 % is inside run noise. Rerun the M3 table on the implementation commit and record it in the closeout.
   - O2: drop the Idle tick row (Q5 O2). Needs the human's word (RL9).
   - **Ruled O1, 2 % read as percent of ceiling.** Human: "On the implementation commit rerun the table: if 'daemon open' or 'render 1 MiB' is still slower than base by more than its spread, try the cheaper form first (count only while the idle tick runs, behind a thread-local switch that is off elsewhere, so other threads pay one predictable branch) and send me both tables. Charter K18 weighs performance heavily: I will not trade a measurable slowdown on real paths for one footer row without seeing the numbers." Folded: C3b, DQ4 gate (C3 section).
5. [x] **DQ5 Debug memory (Q8).** Debug idle RSS not measured yet. Task 1 measures debug RSS under the soak load; if over 40 MiB, the debug memory bound comes from measurement and is asked then. Rec: accept.
   - **Ruled as proposed.**
6. [x] **DQ6 Entry and System-route bytes (R2.5, RL2).** Entry: 0 B (no import added to the entry graph; all new web code in `src/system/`, loaded by the `/system` route only). Estimate for `Footprint.tsx` + `footprint.ts` + CSS: +900 to +1 300 B gzip in group `src/system/SystemPage.tsx` (cap 10 243) and route `/system` (cap 51 328, at measured value, no headroom). `/project` unchanged (`model.ts` untouched). Rec: raise both caps by the measured bytes in the commit body; ask with numbers if the measured delta exceeds 1 500 B.
   - **Ruled as proposed.**
7. [x] **DQ7 `actions/upload-artifact@v4` in `nightly.yml`.** New action (brief: no new action without asking). Needed for R4.8 "upload the report". Rec: allow, pinned `@v4` like the other actions. Alternative: print the report to the job log only.
   - **Ruled: no new action, report to the job log.** Human: "The workflow cannot run today, so an upload step would be untested code." Folded: C9 prints the report, C10 has no upload step.

### Gate notes (ruled)
- N1 accepted: the 40 s short soak's own-vs-outside agreement covers RSS only; CPU agreement is proved by the R1.8 test (C9).
- N2: R4.3 kept as written. The long soak records in its report whether a step-down happened and for how long, and does not assert its absence (C9). The R4.3 check compares each reported breach with the outside reading over the same span (outside readings nearest the daemon's sample times, located via `sampleAgeMs`) and fails only when outside is under the limit by more than the R1.8 tolerance (CPU 10 ms over the span, RSS 10 % or 1 MiB). Inside that band it records "at limit", not asserted. No widened bound (RL10).

## Links

- ADRs: none new.
- Related specs: `docs/specs/2026-11-23-service/requirements.md` (R2.3-R2.6 restart semantics, F5), engine-api R15.5 and R16, `docs/specs/2026-11-29-web-w5/closeout.md` (FU2, byte table), project-store Q6 (additive wire precedent), embed-web `ci-evidence.md` "Footprint".
- Architecture docs: `research/architecture.md` §9.8, §11, §12, D9 (not in this worktree; quoted via requirements F1-F3); orca-dashboard architecture §6 rungs, §10 meter and watchdog (accepted 2026-11-07).
