# Local CI evidence: footprint-soak at ae5dccf

Run start 2026-11-29T23:21:45Z, run end 2026-11-30T01:37:31Z (UTC). Commit `ae5dccf787b1e907d2ed860a31b1fe1046f8270b` (branch head before this record). Evidence slot granted by the human via coordinator (2026-11-29T23:19:31Z, msg_001308786a0d). Nothing pushed, no GitHub workflow run, no repo file changed except this record. Only worker on the machine.

## Result

Every job is green except the findings below. Each failed step is quoted with its cause.

| Job | Where | Result | Totals |
|---|---|---|---|
| cargo (all `build.yml` cargo steps, serial soak step included) | macOS aarch64 | pass, 15 steps exit 0 | workspace 2160 passed / 0 failed / 5 ignored (182 suites). All-features 2186 / 0 / 7 (183). pernix-orca all-features 268 / 0 / 0 (17). Serial soak step 3 / 0 |
| web (all `build.yml` web steps) | macOS aarch64 | pass after harness fix (F3) | vitest 90 files, 1415 passed. Playwright 1392 passed, 94 skipped, 0 failed |
| embed (all `build.yml` embed steps, rework at `e05e668`) | macOS aarch64 | pass after harness fix (step 78b) | 4 cargo builds exit 0. Playwright `e2e:daemon` 13 tests: 12 passed, 1 skipped, 0 failed |
| Windows cross-clippy | macOS host | pass | `--target x86_64-pc-windows-msvc`, with and without `--all-features` |
| Linux cargo subset | `ubuntu:24.04` container, non-root | pass after harness fix (F2) | workspace 2161 / 0 / 4 (182). R1.8 test ok. Short soak PASS. Serial soak step 3 / 0. M1 and M2 measured |
| Long soak 1800 s release | macOS | PASS | steady CPU 0.167 %, RSS growth 0.00 MiB, 1 CPU breach confirmed, step-down to 2 rungs, not restored |
| Long soak 1800 s release | Linux container | PASS | steady CPU 0.154 %, RSS growth 0.25 MiB, 1 CPU breach confirmed, step-down to 2 rungs, not restored |
| Top-3 CPU consumers (short release runs, scratch patch) | macOS, Linux | measured | table in section "Top-3 CPU consumers". 2 of 8 Linux runs failed the short-run RSS growth bound (F1) |

## Findings

- **F1. Linux release short-run RSS growth can exceed the 1 MiB short bound.** Two of the eight Linux release variant runs (post off 2.77 MiB, SSE off 1.60 MiB) failed `rss growth ... over 1.00 MiB`. Both show one RSS step at t=15 s (the first write after the 10 s warm-up end), then flat (post off: 11 476 992 B at 10.1 s, 14 262 272 B at 15.1 s, 14 385 152 B from 30.1 s to 40.1 s). The other six Linux runs grew at most 0.19 MiB, and all eight macOS runs at most 0.16 MiB. Not retained: these sample rows and growth figures were read from the step logs, which were deleted with the scratch dir (section "Cleanup"). Only the step 52 and 58 reports below are quoted. The bound came from macOS runs only (soak.rs header: at most 0.19 MiB measured). These runs used the scratch-patched soak.rs, but the patch only removes load. The committed short run in `cargo test --workspace` and the serial step run debug and passed on Linux (growth 0.22 MiB and 0.18 MiB). It is not asserted here that the committed release short run would trip. Closeout input: Linux release growth variance was not part of the DQ2 measurement. Later: warm-up reruns in sections "Rerun after F1 (warm-up) at 2398767" and "Rerun after F1 (warm-up, O1) at 13eca50", the Linux failure in "Linux failure (41-lin-release-1)" (:1377), the `MALLOC_ARENA_MAX=1` pair and the per-OS bound in "Bound runs (61-lin-bound-01..10, 13eca50 unpatched)" (:1381-1392); outcome in [closeout.md](./closeout.md) section 3.4.
- **F2. `pernix-cli` `orca_write` tests fail with ETXTBSY when `TMPDIR` and `CARGO_TARGET_DIR` are on different filesystems.** First Linux run (step 42): `TMPDIR` unset (`/tmp`, container overlay), target on the `/scratch` volume. `fake()` in `crates/pernix-cli/src/orca_write.rs:362` hard-links `fake-orca` into `TMPDIR` and falls back to a copy. Across filesystems the link fails, the copy is used, and a parallel fork holding the copy's write fd makes exec fail: `Spawn(Os { code: 26, kind: ExecutableFileBusy, message: "Text file busy" })` in `ready_receipt_parses` and `extra_fields_tolerated_and_other_state_kept`. The rerun with the same layout (42b) failed the same way in `task_list_status_map_and_block` (`could not run orca: Text file busy (os error 26)`). With `TMPDIR=/scratch/t` on the target volume (42c) the whole workspace passed. Code not touched by this spec. CI runners keep both on one filesystem.
- **F3. `web/scripts/check-pm.test.mjs` needs a git work tree.** The source was exported with `git archive`, which has no `.git`: `git ls-files ... fatal: not a git repository` (step 19, the only failure: 1 suite, 1412 tests passed). After `git init` and one commit of the export in scratch (scratch HOME, no system or global git config; 1863 tracked files, same count as the worktree), step 19b passed. Harness fault, not a code finding.
- **F4. M2 CPU source.** The first M2 run (47) read `/proc/<pid>/schedstat`, which covers the main thread only, so it showed 0 over 60 s (step 47 output not retained, deleted with the scratch dir). Step 47b sums `/proc/<pid>/task/*/schedstat` over all 7 threads. 47b is the M2 result.

## DQ2: measured load CPU and bound used

- Bound used (soak.rs, ruled O1 plus foreman DQ2 ruling): steady CPU mean <= 0.370 % of a core release, 3.700 % debug. Last window <= 1.5 x first + 0.010 % release (0.100 % debug).
- Measured steady load CPU in this run:

| Run | OS | Profile | Steady CPU mean | First window | Last window | Bound |
|---|---|---|---|---|---|---|
| serial soak step | macOS | debug | 0.555 % | 0.555 % | 0.555 % | 3.700 % |
| long soak 1800 s | macOS | release | 0.167 % | 0.200 % | 0.172 % | 0.370 % |
| baseline short (top-3 set) | macOS | release | 0.219 % | | | 0.370 % |
| short soak in workspace subset | Linux | debug | 0.422 % | | | printed only |
| serial soak step | Linux | debug | 0.425 % | | | 3.700 % |
| long soak 1800 s | Linux | release | 0.154 % | 0.193 % | 0.147 % | 0.370 % |
| baseline short (top-3 set) | Linux | release | 0.174 % | | | 0.370 % |

Task 7's design measurement was 0.185 % release macOS (spread 0.167-0.198 %). All runs here are under the bound.

## Long soaks: step-down history (N2, human request)

Both runs used `PERNIX_SOAK_SECS=1800 PERNIX_SOAK_CPU=1 cargo test --release --locked -p pernix-daemon --test soak -- --nocapture`, after the `nightly.yml` release builds of `fake-orca` and `fake-gh`. They ran one after the other with nothing else running (macOS 00:07:40-00:37:46Z, Linux 01:07:16-01:37:17Z).

| | macOS | Linux container |
|---|---|---|
| Reader stepped down | yes | yes |
| Breach | CPU, start 2026-11-30T00:10:46Z (186 s into the step), peak 1879 ppm (0.188 %), not ended. R4.3: confirmed | CPU, start 2026-11-30T01:10:17Z, peak 1949 ppm (0.195 %), not ended. R4.3: confirmed |
| First step-down | 2026-11-30T00:11:46Z | 2026-11-30T01:11:17Z |
| Highest rung | 2 | 2 |
| Restored | no (still slowed at the end) | no (still slowed at the end) |
| Total time slowed | about 1 560 s (26 min) | about 1 565 s (26 min) |
| "At limit" results | none | none |
| RSS breach | none | none |

The 15 min CPU average stayed above the 0.15 % D9 limit under this scripted load (DQ2: the load alone is near 0.15 %), so the reader stayed slowed. Step-down is not asserted absent (N2). Own vs outside agreement: 30 self-samples each, all `ok`.

## Linux runtime of the outside-CPU path and `/proc/self/statm` (coordinator note)

Step 43, first runtime of `clock_getcpuclockid` (outside CPU, `crates/pernix-daemon/tests/support/usage.rs`) and of `/proc/self/statm` sampling (`crates/pernix-api/src/meter_os.rs`):

```text
running 1 test
rss own 7012352 B, outside 7012352..=7012352 B (tolerance 1048576 B)
cpu over 5 s busy loop: own 5001538000 ns, outside bracket 4990788400..=5012856524 ns
test own_sample_matches_outside ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 5.00s
running 1 test
test meter_os::tests::sample_reads_cpu_and_rss ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 94 filtered out; finished in 0.00s
```

## M1 Linux sample cost

Step 46: scratch C bench (`gcc -O2`), 200 000 calls per run, container aarch64:

```text
run 1: getrusage 0.283 us, statm open+read+close 1.817 us
run 2: getrusage 0.281 us, statm open+read+close 1.804 us
run 3: getrusage 0.281 us, statm open+read+close 1.805 us
run 4: getrusage 0.281 us, statm open+read+close 1.799 us
run 5: getrusage 0.285 us, statm open+read+close 1.733 us
```

One sample is about 2.1 µs. At one sample per 60 s that is about 0.0000035 % of a core.

## M2 Linux idle `pernixd`

Step 47b: release `pernixd run --data-dir <scratch> --ui-addr 127.0.0.1:47417`, `env -i HOME=<scratch> PATH=/usr/bin:/bin`, Orca absent, 65 s:

```text
t=5 s: VmRSS 6404 kB, utime+stime 0 ms, schedstat cpu (all threads) 6378668 ns
threads: 7
t=65 s: VmRSS 6468 kB, utime+stime 0 ms, schedstat cpu (all threads) 7497459 ns
cpu 5->65 s: 1118 us over 60 s = 0.0019 % of a core
pernixd exit after SIGTERM: 0
stderr:
```

macOS design M2 for comparison: RSS 4 944 KiB, CPU under 0.017 % (`ps` resolution).

## Top-3 CPU consumers (human request)

Scratch-only patched copy of `crates/pernix-daemon/tests/soak.rs` (never committed, removed with the scratch dir). `SOAK_OFF=<activity>` switches off one activity: `post` (thread open), `system` (`/api/system` 5 s poll, footprint not read, so "0 items" is served), `edit` (item edit), `terminals` (terminal fixture rewrite thread), `watch` (`pernix watch --board`), `hot` (agent `mainAgent.state` not set `working`), `sse` (SSE client). Release, one quiet 40 s run per variant (wall about 45 s), `--test-threads=1 soak --exact`. The write counts confirm the switches (post off 2 writes, edit off 1, others 3).

Not retained: the 14 passing reports (macOS steps 24-31, Linux steps 51 and 53-57) are not quoted. Their logs were deleted with the scratch dir (section "Cleanup"). The CPU values below and the write counts above were taken from each report's `measured:` and `load:` lines before that. Only the two failing Linux reports (steps 52 and 58) are quoted, in section "Soak reports".

| Variant | macOS steady CPU | macOS Δ | Linux steady CPU | Linux Δ | Task 7 macOS |
|---|---|---|---|---|---|
| baseline | 0.219 % | | 0.174 % | | 0.187 % |
| post off | 0.176 % | -0.043 | 0.154 % | -0.020 | 0.142 % |
| /api/system off | 0.183 % | -0.036 | 0.174 % | 0.000 | 0.147 % |
| edit off | 0.179 % | -0.040 | 0.191 % | +0.017 | 0.157 % |
| terminals off | 0.149 % | -0.070 | 0.155 % | -0.019 | 0.158 % |
| watch off | 0.210 % | -0.009 | 0.168 % | -0.006 | 0.164 % |
| hot agent off | 0.208 % | -0.011 | 0.166 % | -0.008 | 0.168 % |
| SSE off | 0.174 % | -0.045 | 0.136 % | -0.038 | 0.185 % |

Top three by drop from this run's baseline:
- macOS: terminals (-0.070), SSE (-0.045), post (-0.043). Edit (-0.040) and /api/system (-0.036) are close behind.
- Linux: SSE (-0.038), post (-0.020), terminals (-0.019).

Post is in the top three on both hosts and in task 7. Task 7's top three were post, /api/system and edit. This run ranks terminals and SSE higher. One run per variant, and task 7's baseline spread was 0.031 points, so differences under about 0.03 are inside run noise. Outside it: macOS terminals (-0.070), SSE (-0.045), post (-0.043), edit (-0.040) and /api/system (-0.036), and Linux SSE (-0.038). The other Linux drops are inside it. Linux runs post off and SSE off reported FAIL for RSS growth (F1). Their CPU values are still valid.

## Embed job, macOS (rework)

Run 2026-11-30T02:37:54Z to 02:39:38Z (UTC) on HEAD `e05e668c` (`git archive e05e668c`), after the task 9 run and the F1 rerun. Source and env as section "Method" with `S=$(mktemp -d /tmp/fsemb.XXXXXX)`: `env -i`, `HOME=<S>/home`, `CARGO_HOME=<S>/cargo-home`, `CARGO_TARGET_DIR=<S>/target`, `TMPDIR=<S>/t`, `XDG_*` under `<S>`, `CI=true`, `EXE=`, `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null`, `unset CLAUDE_CONFIG_DIR` and one `unset` line per `ORCA_*` name, `caffeinate -i -s timeout -k 30 <n> bash -c '<cmd>'`. The export was made a scratch git repo (`git init`, one commit, 1864 tracked files, F3). Steps 70-78b ran from `<S>/src`. pnpm as section "Method": `<S>/bin/pnpm` wrapper, scratch store and cache, `pnpm_config_verify_deps_before_run=false`. `pnpm store path` printed `<S>/pnpm-store/v11` (step 70) before any other pnpm call. `stat -f '%m %z' ~/Library/pnpm/store/v11/index.db` read `1795970041 16187392` before and after every step: unchanged. Probe: `command -v` empty for orca, gh, claude, agy, opencode, pernix. `web_host` runs the production `pernix_api::start` over scratch state, fake Orca and the test peer seam, on a loopback ephemeral port.

Step 78 (the `build.yml` command verbatim) failed because `$PWD/target` assumes the default target dir, and this run used `CARGO_TARGET_DIR=<S>/target`. Step 78b points both variables at `$CARGO_TARGET_DIR`. Report of step 78b:

```text
$ node scripts/e2e.mjs --config=playwright.daemon.config.ts

Running 13 tests using 3 workers
···········°·
  1 skipped
  12 passed (6.0s)
```

The skip is `menu Dark persists across reload` on the mobile project ("the theme menu is desktop only"). No test in `web/e2e-daemon` (`smoke.spec.ts`, `bytes.spec.ts`) opens `/system` or reads the footer, so this job does not check the task 6 footer against a real macOS daemon. That check is still not run on any OS.

Power and disk: "55%; AC attached; not charging" at the start and end of every step. Free disk 105 GiB at the start, 104 GiB at the end.

## Windows: untested (RL6)

Cross-clippy only (steps 14, 15). Not run on Windows:
- sampling sources (`GetProcessTimes`, `K32GetProcessMemoryInfo` in `crates/pernix-api/src/meter_os.rs`)
- allocation counter (`CountAlloc` as `#[global_allocator]`, idle tick allocations)
- watchdog step-down and restore against a real Windows daemon
- System page footer against a Windows daemon
- soak: compiles, and on Windows `soak` prints its skip reason. Not run on Windows, so the skip print itself is unobserved.

## Method

- **Source.** `S=$(mktemp -d /tmp/fs9.XXXXXX)` (short path, SUN_LEN). `git archive ae5dccf | tar -x` into `<S>/src`. Clean build by construction in `CARGO_TARGET_DIR=<S>/target`. Per the coordinator's binding note, nothing ran in the shared target dir and no `cargo clean` ran there. The fake-orca rebuild was step 03, before the daemon tests. `<S>/src` became a scratch git repo after F3.
- **macOS env.** Every step ran under `env -i` with `HOME=<S>/home`, `PATH=<S>/bin:~/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin`, `RUSTUP_HOME=~/.rustup` (read only), `CARGO_HOME=<S>/cargo-home`, `CARGO_TARGET_DIR=<S>/target`, `TMPDIR=<S>/t`, `XDG_*` under `<S>`, `CI=true`, `EXE=` (empty). Explicit `unset` lines for `CLAUDE_CONFIG_DIR` and every `ORCA_*` name present in the worker shell ran before `env -i`. Each step ran as `caffeinate -i -s timeout -k 30 <n> bash -c '<cmd>'`. Probe (step 00): `command -v` empty for orca, gh, claude, agy, opencode, pernix.
- **pnpm.** `<S>/bin/pnpm` (checked absent and not a symlink before writing) runs `node ~/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs` read only (sha256 `00a71c6390b24fe710a6ef4cb2947bb3eb0148697e6d2cd58dd2a05e32d23666`, same as the previous record). `pnpm_config_store_dir=<S>/pnpm-store`, `pnpm_config_cache_dir=<S>/pnpm-cache`, `pnpm_config_verify_deps_before_run=false`. `pnpm store path` printed `<S>/pnpm-store/v11` before any other pnpm call. `stat -f '%m %z' ~/Library/pnpm/store/v11/index.db` read `1795970041 16187392` before and after every pnpm call and at the end: unchanged. Playwright browsers landed in `<S>/src/web/.cache/ms-playwright` (headless only). No npm, npx or package-lock.json.
- **Linux.** Docker Engine 29.9.2 already running (`docker info` ok, Docker Desktop not started by this worker). Image `ubuntu:24.04` `sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289`, `--pull never`, aarch64, kernel 7.0.14-linuxkit, 10 CPUs, 7.9 GiB. One named volume `fs9-scratch` at `/scratch`, no host mount, no `-e`, no socket. Root setup: `apt-get install build-essential curl git pkg-config ca-certificates`, user `ci` (uid 1001). As `ci`: rustup `--default-toolchain none`, then `rustup toolchain install` (1.100.0 per `rust-toolchain.toml`). Source: `git archive` piped in, then `git init` and one commit as for macOS. Steps ran as `docker exec -u ci` under `env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/scratch/target CI=true`, with `TMPDIR=/scratch/t` from step 42c on (F2), and `timeout -k 30`.
- **Power and disk.** `pmset -g batt` and free disk recorded at the start and end of every step: "55%; AC attached; not charging" throughout, from 2026-11-29T23:21:45Z to 2026-11-30T01:37:31Z. Free disk 107 GiB at the start, lowest 73 GiB, 74 GiB at the end.
- **Deviation from `build.yml`.** Serial soak steps 10 and 45 add `--nocapture` so the reports print. Otherwise the commands are verbatim from `build.yml`.
- **Order.** Steps ran one at a time: macOS cargo, macOS web, macOS top-3, macOS long soak, Linux setup and subset, Linux top-3, Linux long soak.

## Steps

Exit and duration per step. Commands ran from `<S>/src` (web steps from `<S>/src/web`). Linux commands ran from `/scratch/src`, and the top-3 runs from `/scratch/src-top3` with `CARGO_TARGET_DIR=/scratch/target-top3` (macOS: `<S>/src-top3`, `<S>/target-top3`).

| # | Where | Command | Exit | s |
|---|---|---|---|---|
| 00-probe | macOS | env probe: unset lines, `env \| sort`, `command -v` for orca gh claude agy opencode pernix, `pnpm --version`, `pnpm store path`, index.db stat | 0 | 1 |
| 01-rustup | macOS | `rustup toolchain install && rustc -V && cargo -V && cargo deny --version` | 0 | 0 |
| 02-fmt | macOS | `cargo fmt --all --check` | 0 | 2 |
| 03-fake-orca | macOS | `cargo build --locked -p pernix-orca --features fake --bin fake-orca` | 0 | 4 |
| 04-clippy-ws | macOS | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 16 |
| 05-clippy-ws-all | macOS | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 16 |
| 06-clippy-orca-all | macOS | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 3 |
| 07-clippy-orca-lib | macOS | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0 |
| 08-clippy-svc-live | macOS | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 3 |
| 09-test-ws | macOS | `cargo test --workspace --locked` | 0 | 840 |
| 10-soak-serial | macOS | `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1 --nocapture` | 0 | 69 |
| 11-test-ws-all | macOS | `cargo test --workspace --all-features --locked` | 0 | 859 |
| 12-test-orca-all | macOS | `cargo test -p pernix-orca --all-features --locked` | 0 | 24 |
| 13-deny | macOS | `set -e; cargo deny --locked check advisories licenses bans; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 2 |
| 14-xclippy-win | macOS | `cargo clippy --keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 16 |
| 15-xclippy-win-all | macOS | `cargo clippy --keep-going --workspace --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 16 |
| 16-web-pnpm_install_--frozen-lockfile | macOS | `pnpm install --frozen-lockfile` | 0 | 7 |
| 17-web-pnpm_run_typecheck | macOS | `pnpm run typecheck` | 0 | 1 |
| 18-web-pnpm_run_lint | macOS | `pnpm run lint` | 0 | 2 |
| 19-web-pnpm_test | macOS | `pnpm test` | 1 | 3 |
| 19b-web-pnpm_test | macOS | `pnpm test` | 0 | 2 |
| 20-web-pnpm_run_build | macOS | `pnpm run build` | 0 | 1 |
| 21-web-pnpm_run_e2e_install | macOS | `pnpm run e2e:install` | 0 | 14 |
| 22-web-pnpm_run_e2e | macOS | `pnpm run e2e` | 0 | 167 |
| 23-top3-build | macOS | `export CARGO_TARGET_DIR=<S>/target-top3; cargo build --release --locked -p pernix-orca --features fake --bin fake-orca && cargo build --release --locked -p pernix-store --features fake --bin fake-gh && cargo test --release --locked -p pernix-daemon --test soak --no-run` | 0 | 109 |
| 24-top3-mac-baseline | macOS | `export CARGO_TARGET_DIR=<S>/target-top3; export SOAK_OFF=baseline; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 46 |
| 25-top3-mac-post | macOS | `export CARGO_TARGET_DIR=<S>/target-top3; export SOAK_OFF=post; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 45 |
| 26-top3-mac-system | macOS | `export CARGO_TARGET_DIR=<S>/target-top3; export SOAK_OFF=system; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 45 |
| 27-top3-mac-edit | macOS | `export CARGO_TARGET_DIR=<S>/target-top3; export SOAK_OFF=edit; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 45 |
| 28-top3-mac-terminals | macOS | `export CARGO_TARGET_DIR=<S>/target-top3; export SOAK_OFF=terminals; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 45 |
| 29-top3-mac-watch | macOS | `export CARGO_TARGET_DIR=<S>/target-top3; export SOAK_OFF=watch; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 46 |
| 30-top3-mac-hot | macOS | `export CARGO_TARGET_DIR=<S>/target-top3; export SOAK_OFF=hot; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 45 |
| 31-top3-mac-sse | macOS | `export CARGO_TARGET_DIR=<S>/target-top3; export SOAK_OFF=sse; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 45 |
| 32-long-mac-build | macOS | `cargo build --release --locked -p pernix-orca --features fake --bin fake-orca && cargo build --release --locked -p pernix-store --features fake --bin fake-gh && cargo test --release --locked -p pernix-daemon --test soak --no-run` | 0 | 109 |
| 33-long-mac-soak | macOS | `PERNIX_SOAK_REPORT=<S>/logs/long-mac-report.txt PERNIX_SOAK_SECS=1800 PERNIX_SOAK_CPU=1 cargo test --release --locked -p pernix-daemon --test soak -- --nocapture` | 0 | 1806 |
| 40-lin-env | Linux | env probe: `id`, `uname -a`, os-release, `env \| sort`, `command -v` for orca gh claude agy opencode pernix | 0 | 0 |
| 41-lin-fake-orca | Linux | `cargo build --locked -p pernix-orca --features fake --bin fake-orca` | 0 | 3 |
| 42-lin-test-ws | Linux | `cargo test --workspace --locked` | 101 | 228 |
| 42b-lin-test-ws-rerun | Linux | `cargo test --workspace --locked` | 101 | 1 |
| 42c-lin-test-ws-tmpdir | Linux | `cargo test --workspace --locked` | 0 | 522 |
| 43-lin-r18 | Linux | `cargo test --locked -p pernix-daemon --test system own_sample_matches_outside -- --exact --nocapture && cargo test --locked -p pernix-api --lib meter_os -- --nocapture` | 0 | 26 |
| 44-lin-soak-short | Linux | `cargo test --locked -p pernix-daemon --test soak -- --nocapture soak --exact` | 0 | 46 |
| 45-lin-soak-serial | Linux | `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1 --nocapture` | 0 | 50 |
| 46-lin-m1 | Linux | `gcc -O2 -o /scratch/bench /scratch/bench.c && /scratch/bench` | 0 | 2 |
| 47-lin-m2 | Linux | `cargo build --release --locked -p pernix-daemon --bin pernixd && bash /scratch/idle.sh` | 0 | 109 |
| 47b-lin-m2-threads | Linux | `bash /scratch/idle.sh` | 0 | 65 |
| 50-top3-lin-build | Linux | `cd /scratch/src-top3; export CARGO_TARGET_DIR=/scratch/target-top3; cargo build --release --locked -p pernix-orca --features fake --bin fake-orca && cargo build --release --locked -p pernix-store --features fake --bin fake-gh && cargo test --release --locked -p pernix-daemon --test soak --no-run` | 0 | 109 |
| 51-top3-lin-baseline | Linux | `cd /scratch/src-top3; export CARGO_TARGET_DIR=/scratch/target-top3; export SOAK_OFF=baseline; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 42 |
| 52-top3-lin-post | Linux | `cd /scratch/src-top3; export CARGO_TARGET_DIR=/scratch/target-top3; export SOAK_OFF=post; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 101 | 41 |
| 53-top3-lin-system | Linux | `cd /scratch/src-top3; export CARGO_TARGET_DIR=/scratch/target-top3; export SOAK_OFF=system; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 42 |
| 54-top3-lin-edit | Linux | `cd /scratch/src-top3; export CARGO_TARGET_DIR=/scratch/target-top3; export SOAK_OFF=edit; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 42 |
| 55-top3-lin-terminals | Linux | `cd /scratch/src-top3; export CARGO_TARGET_DIR=/scratch/target-top3; export SOAK_OFF=terminals; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 41 |
| 56-top3-lin-watch | Linux | `cd /scratch/src-top3; export CARGO_TARGET_DIR=/scratch/target-top3; export SOAK_OFF=watch; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 42 |
| 57-top3-lin-hot | Linux | `cd /scratch/src-top3; export CARGO_TARGET_DIR=/scratch/target-top3; export SOAK_OFF=hot; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 41 |
| 58-top3-lin-sse | Linux | `cd /scratch/src-top3; export CARGO_TARGET_DIR=/scratch/target-top3; export SOAK_OFF=sse; cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 101 | 41 |
| 60-long-lin-build | Linux | `cargo build --release --locked -p pernix-orca --features fake --bin fake-orca && cargo build --release --locked -p pernix-store --features fake --bin fake-gh && cargo test --release --locked -p pernix-daemon --test soak --no-run` | 0 | 100 |
| 61-long-lin-soak | Linux | `PERNIX_SOAK_REPORT=/scratch/long-lin-report.txt PERNIX_SOAK_SECS=1800 PERNIX_SOAK_CPU=1 cargo test --release --locked -p pernix-daemon --test soak -- --nocapture` | 0 | 1801 |
| 70-probe | macOS, `e05e668c` | env probe: unset lines, `env \| sort`, `command -v` for orca gh claude agy opencode pernix, `pnpm --version`, `pnpm store path`, `git init` and one commit | 0 | 5 |
| 71-embed-install | macOS, `e05e668c` | `pnpm --dir web install --frozen-lockfile` | 0 | 7 |
| 72-embed-build | macOS, `e05e668c` | `pnpm --dir web run build` | 0 | 2 |
| 73-embed-web-host | macOS, `e05e668c` | `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host` | 0 | 20 |
| 74-embed-pernix | macOS, `e05e668c` | `cargo build --locked -p pernix-cli --bin pernix` | 0 | 11 |
| 75-embed-fake-orca | macOS, `e05e668c` | `cargo build --locked -p pernix-orca --features fake --bin fake-orca` | 0 | 0 |
| 76-embed-fake-gh | macOS, `e05e668c` | `cargo build --locked -p pernix-store --features fake --bin fake-gh` | 0 | 11 |
| 77-embed-e2e-install | macOS, `e05e668c` | `pnpm --dir web run e2e:install` | 0 | 14 |
| 78-embed-e2e-daemon | macOS, `e05e668c` | `PERNIX_WEB_HOST=$PWD/target/debug/examples/web_host$EXE PERNIX_CLI=$PWD/target/debug/pernix$EXE pnpm --dir web run e2e:daemon` | 1 | 0 |
| 78b-embed-e2e-daemon | macOS, `e05e668c` | `PERNIX_WEB_HOST=$CARGO_TARGET_DIR/debug/examples/web_host$EXE PERNIX_CLI=$CARGO_TARGET_DIR/debug/pernix$EXE pnpm --dir web run e2e:daemon` | 0 | 6 |

## Soak reports

Long-soak reports are quoted in full, sample rows included (t s, outside CPU ms, RSS B, OS lifetime peak B). Short-run reports are quoted without sample rows.

### Long soak, macOS release (step 33, `PERNIX_SOAK_REPORT` file)

```text
pernix soak report: PASS
os macos aarch64, profile release, duration 1800 s (warm-up 360 s), wall 1805.473711583s
load: 301 items over 2 repos, PR item it_3526c527b2, terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 178 writes, 6 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 4.00 MiB, steady CPU mean <= 0.370 %, last window <= 1.5 x first + 0.010 % (CPU asserted)
measured: rss 12.19 MiB at warm-up end, 8.69 MiB at end (growth 0.00 MiB), peak 7.78 MiB; steady CPU mean 0.167 %, first window 0.200 %, last window 0.172 %
own vs outside (30 self-samples; outside range from the stamp to the first reply serving it):
  own rss 5.22 MiB vs outside 4.02 MiB..10.33 MiB (tol 1.03 MiB): ok
  own rss 11.95 MiB vs outside 11.95 MiB..12.00 MiB (tol 1.20 MiB), own cpu 0.306 % vs outside 0.311 % over 60279 ms: ok
  own rss 12.02 MiB vs outside 12.02 MiB..12.03 MiB (tol 1.20 MiB): ok
  own rss 12.06 MiB vs outside 12.06 MiB..12.08 MiB (tol 1.21 MiB), own cpu 0.187 % vs outside 0.185 % over 60297 ms: ok
  own rss 12.11 MiB vs outside 12.11 MiB..12.11 MiB (tol 1.21 MiB), own cpu 0.188 % vs outside 0.187 % over 120563 ms: ok
  own rss 12.11 MiB vs outside 12.12 MiB..12.14 MiB (tol 1.21 MiB), own cpu 0.184 % vs outside 0.184 % over 180700 ms: ok
  own rss 12.19 MiB vs outside 12.19 MiB..12.19 MiB (tol 1.22 MiB), own cpu 0.182 % vs outside 0.182 % over 240816 ms: ok
  own rss 12.19 MiB vs outside 12.19 MiB..12.19 MiB (tol 1.22 MiB), own cpu 0.177 % vs outside 0.177 % over 300933 ms: ok
  own rss 12.20 MiB vs outside 12.20 MiB..12.20 MiB (tol 1.22 MiB), own cpu 0.173 % vs outside 0.173 % over 361059 ms: ok
  own rss 12.25 MiB vs outside 12.25 MiB..12.25 MiB (tol 1.22 MiB), own cpu 0.171 % vs outside 0.171 % over 421160 ms: ok
  own rss 12.27 MiB vs outside 12.27 MiB..12.30 MiB (tol 1.23 MiB), own cpu 0.172 % vs outside 0.172 % over 481274 ms: ok
  own rss 12.27 MiB vs outside 12.27 MiB..12.27 MiB (tol 1.23 MiB), own cpu 0.174 % vs outside 0.174 % over 541388 ms: ok
  own rss 12.28 MiB vs outside 12.28 MiB..12.28 MiB (tol 1.23 MiB), own cpu 0.174 % vs outside 0.174 % over 601518 ms: ok
  own rss 12.28 MiB vs outside 12.28 MiB..12.28 MiB (tol 1.23 MiB), own cpu 0.174 % vs outside 0.174 % over 661630 ms: ok
  own rss 12.30 MiB vs outside 12.30 MiB..12.30 MiB (tol 1.23 MiB), own cpu 0.173 % vs outside 0.173 % over 721744 ms: ok
  own rss 12.31 MiB vs outside 12.30 MiB..12.31 MiB (tol 1.23 MiB), own cpu 0.173 % vs outside 0.173 % over 781857 ms: ok
  own rss 12.31 MiB vs outside 12.31 MiB..12.31 MiB (tol 1.23 MiB), own cpu 0.172 % vs outside 0.172 % over 841961 ms: ok
  own rss 12.33 MiB vs outside 12.33 MiB..12.33 MiB (tol 1.23 MiB), own cpu 0.171 % vs outside 0.171 % over 902064 ms: ok
  own rss 12.34 MiB vs outside 12.34 MiB..12.34 MiB (tol 1.23 MiB), own cpu 0.170 % vs outside 0.170 % over 901896 ms: ok
  own rss 12.33 MiB vs outside 12.33 MiB..12.33 MiB (tol 1.23 MiB), own cpu 0.169 % vs outside 0.169 % over 901757 ms: ok
  own rss 12.31 MiB vs outside 8.31 MiB..12.31 MiB (tol 1.23 MiB), own cpu 0.169 % vs outside 0.169 % over 901677 ms: ok
  own rss 8.34 MiB vs outside 8.34 MiB..8.34 MiB (tol 1.00 MiB), own cpu 0.168 % vs outside 0.169 % over 901614 ms: ok
  own rss 8.41 MiB vs outside 8.41 MiB..8.47 MiB (tol 1.00 MiB), own cpu 0.168 % vs outside 0.168 % over 901552 ms: ok
  own rss 8.52 MiB vs outside 8.52 MiB..8.52 MiB (tol 1.00 MiB), own cpu 0.168 % vs outside 0.168 % over 901483 ms: ok
  own rss 8.53 MiB vs outside 8.53 MiB..8.53 MiB (tol 1.00 MiB), own cpu 0.169 % vs outside 0.168 % over 901429 ms: ok
  own rss 8.55 MiB vs outside 8.55 MiB..8.55 MiB (tol 1.00 MiB), own cpu 0.167 % vs outside 0.167 % over 901383 ms: ok
  own rss 8.56 MiB vs outside 8.56 MiB..8.56 MiB (tol 1.00 MiB), own cpu 0.166 % vs outside 0.165 % over 901339 ms: ok
  own rss 8.58 MiB vs outside 8.58 MiB..8.58 MiB (tol 1.00 MiB), own cpu 0.165 % vs outside 0.165 % over 901264 ms: ok
  own rss 8.58 MiB vs outside 8.58 MiB..8.58 MiB (tol 1.00 MiB), own cpu 0.166 % vs outside 0.165 % over 901207 ms: ok
  own rss 8.58 MiB vs outside 8.58 MiB..8.58 MiB (tol 1.00 MiB), own cpu 0.167 % vs outside 0.166 % over 901156 ms: ok

breaches: 1 reported, 0 unchecked (samples not seen)
  cpu: start 1795997446403, end None, peak Some(1879): confirmed

step-down: first since 1795997506669, highest 2 rungs, restored None, slowed about 1560000 ms
samples (t s, cpu ms, rss, OS lifetime peak):
  0.8 109.1 12304384 7700960
  5.8 125.0 12386304 7782880
  10.8 128.2 12386304 7782880
  15.8 134.0 12484608 7832032
  20.8 152.1 12468224 7848416
  25.8 155.4 12468224 7848416
  30.8 158.5 12468224 7848416
  35.8 174.7 12533760 7848416
  40.8 178.0 12533760 7848416
  45.8 181.8 12533760 7848416
  50.8 197.1 12533760 7848416
  55.8 200.8 12533760 7848416
  60.8 204.4 12533760 7848416
  65.8 229.6 12582912 7897568
  70.8 232.3 12582912 7897568
  75.8 236.0 12582912 7897568
  80.8 257.0 12582912 7897568
  85.8 260.6 12582912 7897568
  90.8 263.5 12582912 7897568
  95.8 289.3 12599296 7913952
  100.8 292.5 12599296 7913952
  105.8 296.5 12599296 7913952
  110.8 314.2 12599296 7913952
  115.8 318.4 12599296 7913952
  120.8 321.5 12599296 7913952
  125.8 345.9 12615680 7930336
  130.8 348.2 12615680 7930336
  135.8 352.1 12615680 7930336
  140.8 372.4 12632064 7930336
  145.8 377.0 12632064 7930336
  150.8 379.3 12632064 7930336
  155.8 405.6 12648448 7946720
  160.8 407.7 12648448 7946720
  165.8 412.1 12648448 7946720
  170.8 424.9 12648448 7946720
  175.8 429.6 12648448 7946720
  180.8 432.8 12648448 7946720
  185.8 456.2 12648448 7946720
  190.8 458.4 12664832 7946720
  195.8 463.2 12664832 7946720
  200.8 481.2 12664832 7963104
  205.8 485.4 12664832 7963104
  210.8 487.5 12664832 7963104
  215.8 512.8 12697600 7995872
  220.8 514.7 12697600 7995872
  225.8 519.0 12697600 7995872
  230.8 538.6 12697600 7995872
  235.8 543.5 12697600 7995872
  240.8 546.3 12697600 7995872
  245.8 568.7 12697600 7995872
  250.8 571.6 12697600 7995872
  255.8 572.8 12697600 7995872
  260.8 593.3 12697600 7995872
  265.8 595.1 12697600 7995872
  270.8 598.0 12697600 7995872
  275.8 620.5 12697600 7995872
  280.8 623.3 12697600 7995872
  285.8 624.6 12697600 7995872
  290.8 642.7 12697600 7995872
  295.8 644.6 12697600 7995872
  300.8 652.8 12730368 7995872
  305.8 674.5 12713984 8012256
  310.8 679.1 12713984 8012256
  315.8 680.2 12713984 8012256
  320.8 700.6 12713984 8012256
  325.8 702.3 12713984 8012256
  330.8 705.0 12713984 8012256
  335.8 727.9 12763136 8045024
  340.8 730.6 12763136 8045024
  345.8 731.8 12763136 8045024
  350.8 753.1 12779520 8061408
  355.8 754.8 12779520 8061408
  360.8 757.8 12779520 8061408
  365.8 776.6 12779520 8061408
  370.8 779.0 12779520 8061408
  375.8 780.5 12779520 8061408
  380.8 800.9 12779520 8061408
  385.8 802.6 12779520 8061408
  390.8 804.7 12779520 8061408
  395.8 827.9 12779520 8061408
  400.8 830.2 12779520 8061408
  405.8 832.0 12779520 8061408
  410.8 848.2 12779520 8061408
  415.8 849.6 12779520 8061408
  420.8 851.9 12779520 8061408
  425.8 873.8 12779520 8061408
  430.8 876.6 12779520 8061408
  435.8 877.8 12779520 8061408
  440.8 892.1 12779520 8061408
  445.8 893.8 12779520 8061408
  450.8 896.4 12779520 8061408
  455.8 919.3 12795904 8061408
  460.8 921.7 12795904 8061408
  465.8 922.9 12795904 8061408
  470.8 938.2 12795904 8061408
  475.8 939.9 12795904 8061408
  480.8 943.6 12795904 8061408
  485.8 968.1 12795904 8061408
  490.8 970.4 12795904 8061408
  495.8 971.7 12795904 8061408
  500.8 990.9 12828672 8061408
  505.8 992.0 12845056 8061408
  510.8 994.1 12845056 8061408
  515.8 1015.7 12845056 8061408
  520.8 1017.1 12845056 8061408
  525.8 1018.7 12845056 8061408
  530.8 1037.1 12877824 8061408
  535.8 1039.0 12845056 8061408
  540.8 1041.1 12845056 8061408
  545.8 1057.9 12845056 8061408
  550.8 1066.5 12845056 8061408
  555.8 1068.3 12845056 8061408
  560.8 1082.3 12845056 8061408
  565.8 1089.1 12845056 8061408
  570.8 1091.8 12845056 8061408
  575.8 1107.3 12861440 8061408
  580.8 1116.6 12861440 8061408
  585.8 1118.3 12861440 8061408
  590.8 1131.8 12861440 8061408
  595.8 1139.7 12861440 8061408
  600.8 1147.6 12894208 8061408
  605.8 1168.2 12861440 8061408
  610.8 1177.2 12861440 8061408
  615.8 1179.0 12861440 8061408
  620.8 1200.3 12861440 8061408
  625.8 1207.5 12861440 8061408
  630.8 1209.1 12861440 8061408
  635.8 1226.0 12861440 8061408
  640.8 1234.9 12861440 8061408
  645.8 1236.3 12861440 8061408
  650.8 1251.9 12861440 8061408
  655.8 1257.5 12861440 8061408
  660.8 1259.8 12861440 8061408
  665.8 1278.5 12861440 8061408
  670.8 1287.6 12861440 8061408
  675.8 1289.4 12861440 8061408
  680.8 1304.3 12861440 8061408
  685.8 1312.2 12861440 8061408
  690.8 1314.5 12861440 8061408
  695.8 1332.6 12861440 8061408
  700.8 1340.3 12861440 8061408
  705.8 1341.9 12861440 8061408
  710.8 1354.0 12877824 8061408
  715.8 1362.1 12877824 8061408
  720.8 1365.9 12877824 8061408
  725.8 1382.9 12877824 8061408
  730.8 1391.2 12877824 8061408
  735.8 1392.8 12877824 8061408
  740.8 1407.1 12894208 8061408
  745.8 1415.0 12894208 8061408
  750.8 1417.4 12894208 8061408
  755.8 1433.9 12894208 8061408
  760.8 1442.1 12894208 8061408
  765.8 1443.7 12894208 8061408
  770.8 1458.5 12894208 8061408
  775.8 1466.0 12894208 8061408
  780.8 1468.9 12877824 8061408
  785.8 1487.4 12877824 8061408
  790.8 1496.3 12877824 8061408
  795.8 1498.1 12877824 8061408
  800.8 1508.5 12877824 8061408
  805.8 1515.8 12877824 8061408
  810.8 1518.7 12877824 8061408
  815.8 1535.9 12877824 8061408
  820.8 1543.1 12894208 8061408
  825.8 1544.6 12894208 8061408
  830.8 1555.6 12894208 8061408
  835.8 1563.1 12894208 8061408
  840.8 1566.8 12894208 8061408
  845.8 1584.1 12894208 8061408
  850.8 1591.6 12894208 8061408
  855.8 1593.3 12894208 8061408
  860.8 1606.3 12894208 8061408
  865.8 1613.4 12894208 8061408
  870.8 1615.7 12894208 8061408
  875.8 1633.1 12894208 8061408
  880.8 1640.8 12894208 8061408
  885.8 1642.6 12894208 8061408
  890.8 1657.8 12894208 8061408
  895.8 1665.0 12894208 8061408
  900.8 1668.4 12894208 8061408
  905.8 1689.3 12910592 8061408
  910.8 1697.7 12910592 8061408
  915.8 1699.2 12910592 8061408
  920.8 1708.7 12910592 8061408
  925.8 1711.9 12910592 8061408
  930.8 1714.0 12910592 8061408
  935.8 1727.6 12943360 8061408
  940.8 1741.2 12910592 8061408
  945.8 1742.5 12910592 8061408
  950.8 1744.8 12910592 8061408
  955.8 1764.8 12910592 8061408
  960.8 1767.5 12910592 8061408
  965.8 1769.2 12910592 8061408
  970.8 1791.0 12910592 8061408
  975.8 1792.8 12910592 8061408
  980.8 1795.3 12910592 8061408
  985.8 1809.2 12926976 8061408
  990.8 1812.0 12926976 8061408
  995.8 1813.4 12926976 8061408
  1000.8 1836.9 12926976 8061408
  1005.8 1838.7 12926976 8061408
  1010.8 1841.4 12926976 8061408
  1015.8 1860.0 12926976 8061408
  1020.8 1862.6 12926976 8061408
  1025.8 1864.0 12926976 8061408
  1030.8 1889.0 12926976 8061408
  1035.8 1890.7 12926976 8061408
  1040.8 1893.2 12926976 8061408
  1045.8 1910.9 12926976 8061408
  1050.8 1913.4 12926976 8061408
  1055.8 1915.0 12926976 8061408
  1060.8 1940.1 12943360 8061408
  1065.8 1941.4 12943360 8061408
  1070.8 1944.4 12943360 8061408
  1075.8 1960.8 12943360 8061408
  1080.8 1964.1 12943360 8061408
  1085.8 1965.7 12943360 8061408
  1090.8 1991.3 12943360 8061408
  1095.8 1992.5 12926976 8061408
  1100.8 1994.6 12926976 8061408
  1105.8 2014.5 12926976 8061408
  1110.8 2017.3 12926976 8061408
  1115.8 2019.0 12926976 8061408
  1120.8 2043.1 12926976 8061408
  1125.8 2044.2 12926976 8061408
  1130.8 2047.0 12926976 8061408
  1135.8 2068.2 12926976 8061408
  1140.8 2069.5 12926976 8061408
  1145.8 2071.0 12926976 8061408
  1150.8 2094.2 12926976 8061408
  1155.8 2097.0 12943360 8061408
  1160.8 2097.5 12943360 8061408
  1165.8 2117.5 12943360 8061408
  1170.8 2118.6 12943360 8061408
  1175.8 2121.3 12943360 8061408
  1180.8 2145.7 12959744 8061408
  1185.8 2148.5 12959744 8061408
  1190.8 2149.5 12959744 8061408
  1195.8 2168.9 12959744 8061408
  1200.8 2171.2 12910592 8061408
  1205.8 2180.5 12910592 8061408
  1210.8 2196.7 8716288 8061408
  1215.8 2198.1 8716288 8061408
  1220.8 2202.6 8749056 8061408
  1225.8 2223.1 8749056 8061408
  1230.8 2224.0 8749056 8061408
  1235.8 2226.6 8749056 8061408
  1240.8 2249.9 8749056 8061408
  1245.8 2252.8 8749056 8061408
  1250.8 2253.4 8749056 8061408
  1255.8 2275.3 8749056 8061408
  1260.8 2275.8 8749056 8061408
  1265.8 2278.4 8749056 8061408
  1270.8 2293.9 8749056 8061408
  1275.8 2296.6 8749056 8061408
  1280.8 2297.5 8749056 8061408
  1285.8 2317.9 8830976 8061408
  1290.8 2319.0 8830976 8061408
  1295.8 2322.0 8830976 8061408
  1300.8 2340.0 8830976 8061408
  1305.8 2342.3 8830976 8061408
  1310.8 2343.3 8830976 8061408
  1315.8 2361.6 8814592 8061408
  1320.8 2363.2 8814592 8061408
  1325.8 2366.0 8814592 8061408
  1330.8 2387.0 8880128 8061408
  1335.8 2389.8 8880128 8061408
  1340.8 2390.8 8880128 8061408
  1345.8 2412.3 8880128 8061408
  1350.8 2413.3 8880128 8061408
  1355.8 2415.6 8880128 8061408
  1360.8 2430.7 8896512 8061408
  1365.8 2433.0 8896512 8061408
  1370.8 2434.1 8896512 8061408
  1375.8 2457.3 8929280 8061408
  1380.8 2458.3 8929280 8061408
  1385.8 2460.8 8929280 8061408
  1390.8 2482.7 8929280 8061408
  1395.8 2485.2 8929280 8061408
  1400.8 2486.1 8929280 8061408
  1405.8 2507.5 8929280 8061408
  1410.8 2508.6 8929280 8061408
  1415.8 2511.2 8929280 8061408
  1420.8 2534.6 8945664 8061408
  1425.8 2536.2 8945664 8061408
  1430.8 2537.3 8945664 8061408
  1435.8 2556.9 8945664 8061408
  1440.8 2558.9 8945664 8061408
  1445.8 2561.8 8945664 8061408
  1450.8 2583.7 8945664 8061408
  1455.8 2585.7 8945664 8061408
  1460.8 2586.8 8945664 8061408
  1465.8 2606.7 8945664 8061408
  1470.8 2607.0 8962048 8061408
  1475.8 2609.7 8962048 8061408
  1480.8 2627.7 8994816 8061408
  1485.8 2629.7 8962048 8061408
  1490.8 2630.7 8962048 8061408
  1495.8 2649.4 8994816 8061408
  1500.8 2653.2 8962048 8061408
  1505.8 2659.6 8962048 8061408
  1510.8 2677.4 8962048 8061408
  1515.8 2685.8 8962048 8061408
  1520.8 2687.0 8962048 8061408
  1525.8 2701.9 8962048 8061408
  1530.8 2708.9 8962048 8061408
  1535.8 2711.2 8962048 8061408
  1540.8 2723.7 8962048 8061408
  1545.8 2731.6 8962048 8061408
  1550.8 2732.5 8962048 8061408
  1555.8 2747.1 8978432 8061408
  1560.8 2754.8 8978432 8061408
  1565.8 2757.4 8978432 8061408
  1570.8 2774.4 8978432 8061408
  1575.8 2780.0 8978432 8061408
  1580.8 2781.1 8978432 8061408
  1585.8 2797.0 8978432 8061408
  1590.8 2804.6 8978432 8061408
  1595.8 2807.5 8978432 8061408
  1600.8 2825.3 8994816 8061408
  1605.8 2831.8 8994816 8077792
  1610.8 2832.6 8994816 8077792
  1615.8 2848.4 8994816 8077792
  1620.8 2855.8 8994816 8077792
  1625.8 2858.2 8994816 8077792
  1630.8 2875.5 8994816 8077792
  1635.8 2883.2 8994816 8077792
  1640.8 2884.2 8994816 8077792
  1645.8 2900.8 8994816 8077792
  1650.8 2908.5 8994816 8077792
  1655.8 2911.2 8994816 8077792
  1660.8 2930.5 8994816 8077792
  1665.8 2939.3 8994816 8077792
  1670.8 2940.3 8994816 8077792
  1675.8 2955.8 8994816 8077792
  1680.8 2964.7 8994816 8077792
  1685.8 2966.4 8994816 8077792
  1690.8 2983.8 8994816 8077792
  1695.8 2992.5 8994816 8077792
  1700.8 2993.5 8994816 8077792
  1705.8 3009.0 8994816 8077792
  1710.8 3016.1 8994816 8077792
  1715.8 3018.7 8994816 8077792
  1720.8 3036.9 8994816 8077792
  1725.8 3045.2 8994816 8077792
  1730.8 3046.2 8994816 8077792
  1735.8 3061.8 8994816 8077792
  1740.8 3068.9 8994816 8077792
  1745.8 3071.8 8994816 8077792
  1750.8 3087.6 8994816 8077792
  1755.8 3095.4 8994816 8077792
  1760.8 3095.9 8994816 8077792
  1765.8 3109.6 9076736 8110560
  1770.8 3116.5 9076736 8126944
  1775.8 3119.2 9076736 8126944
  1780.8 3134.1 9093120 8126944
  1785.8 3142.5 9109504 8159712
  1790.8 3142.9 9109504 8159712
  1795.8 3159.2 9109504 8159712
  1800.8 3168.0 9109504 8159712
```

### Long soak, Linux container release (step 61, `PERNIX_SOAK_REPORT` file)

```text
pernix soak report: PASS
os linux aarch64, profile release, duration 1800 s (warm-up 360 s), wall 1801.481962239s
load: 301 items over 2 repos, PR item it_ae15557d35, terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 178 writes, 6 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 4.00 MiB, steady CPU mean <= 0.370 %, last window <= 1.5 x first + 0.010 % (CPU asserted)
measured: rss 12.57 MiB at warm-up end, 12.82 MiB at end (growth 0.25 MiB), peak 12.82 MiB; steady CPU mean 0.154 %, first window 0.193 %, last window 0.147 %
own vs outside (30 self-samples; outside range from the stamp to the first reply serving it):
  own rss 7.08 MiB vs outside 0.28 MiB..9.87 MiB (tol 1.00 MiB): ok
  own rss 11.04 MiB vs outside 11.04 MiB..11.04 MiB (tol 1.10 MiB), own cpu 0.246 % vs outside 0.245 % over 60004 ms: ok
  own rss 11.07 MiB vs outside 11.07 MiB..12.52 MiB (tol 1.25 MiB): ok
  own rss 12.53 MiB vs outside 12.53 MiB..12.53 MiB (tol 1.25 MiB), own cpu 0.178 % vs outside 0.178 % over 60005 ms: ok
  own rss 12.54 MiB vs outside 12.54 MiB..12.54 MiB (tol 1.25 MiB), own cpu 0.193 % vs outside 0.194 % over 120014 ms: ok
  own rss 12.54 MiB vs outside 12.54 MiB..12.54 MiB (tol 1.25 MiB), own cpu 0.195 % vs outside 0.194 % over 184105 ms: ok
  own rss 12.58 MiB vs outside 12.57 MiB..12.58 MiB (tol 1.26 MiB), own cpu 0.182 % vs outside 0.181 % over 244219 ms: ok
  own rss 12.59 MiB vs outside 12.59 MiB..12.59 MiB (tol 1.26 MiB), own cpu 0.178 % vs outside 0.178 % over 304356 ms: ok
  own rss 12.59 MiB vs outside 12.59 MiB..12.59 MiB (tol 1.26 MiB), own cpu 0.174 % vs outside 0.173 % over 364473 ms: ok
  own rss 12.61 MiB vs outside 12.61 MiB..12.61 MiB (tol 1.26 MiB), own cpu 0.171 % vs outside 0.171 % over 424603 ms: ok
  own rss 12.62 MiB vs outside 12.62 MiB..12.62 MiB (tol 1.26 MiB), own cpu 0.171 % vs outside 0.171 % over 484730 ms: ok
  own rss 12.63 MiB vs outside 12.63 MiB..12.63 MiB (tol 1.26 MiB), own cpu 0.170 % vs outside 0.170 % over 544863 ms: ok
  own rss 12.63 MiB vs outside 12.63 MiB..12.63 MiB (tol 1.26 MiB), own cpu 0.169 % vs outside 0.169 % over 604986 ms: ok
  own rss 12.64 MiB vs outside 12.64 MiB..12.64 MiB (tol 1.26 MiB), own cpu 0.167 % vs outside 0.167 % over 665093 ms: ok
  own rss 12.66 MiB vs outside 12.66 MiB..12.66 MiB (tol 1.27 MiB), own cpu 0.166 % vs outside 0.166 % over 725182 ms: ok
  own rss 12.68 MiB vs outside 12.68 MiB..12.68 MiB (tol 1.27 MiB), own cpu 0.166 % vs outside 0.165 % over 785288 ms: ok
  own rss 12.68 MiB vs outside 12.68 MiB..12.68 MiB (tol 1.27 MiB), own cpu 0.165 % vs outside 0.164 % over 845386 ms: ok
  own rss 12.70 MiB vs outside 12.70 MiB..12.70 MiB (tol 1.27 MiB), own cpu 0.164 % vs outside 0.163 % over 905499 ms: ok
  own rss 12.70 MiB vs outside 12.70 MiB..12.70 MiB (tol 1.27 MiB), own cpu 0.161 % vs outside 0.161 % over 905584 ms: ok
  own rss 12.71 MiB vs outside 12.71 MiB..12.71 MiB (tol 1.27 MiB), own cpu 0.157 % vs outside 0.156 % over 905666 ms: ok
  own rss 12.72 MiB vs outside 12.72 MiB..12.72 MiB (tol 1.27 MiB), own cpu 0.153 % vs outside 0.153 % over 901639 ms: ok
  own rss 12.73 MiB vs outside 12.73 MiB..12.73 MiB (tol 1.27 MiB), own cpu 0.154 % vs outside 0.154 % over 901582 ms: ok
  own rss 12.74 MiB vs outside 12.74 MiB..12.74 MiB (tol 1.27 MiB), own cpu 0.155 % vs outside 0.155 % over 901493 ms: ok
  own rss 12.75 MiB vs outside 12.75 MiB..12.75 MiB (tol 1.27 MiB), own cpu 0.155 % vs outside 0.155 % over 901438 ms: ok
  own rss 12.76 MiB vs outside 12.76 MiB..12.76 MiB (tol 1.28 MiB), own cpu 0.155 % vs outside 0.155 % over 901377 ms: ok
  own rss 12.77 MiB vs outside 12.77 MiB..12.77 MiB (tol 1.28 MiB), own cpu 0.154 % vs outside 0.154 % over 901296 ms: ok
  own rss 12.79 MiB vs outside 12.79 MiB..12.79 MiB (tol 1.28 MiB), own cpu 0.153 % vs outside 0.152 % over 901229 ms: ok
  own rss 12.80 MiB vs outside 12.80 MiB..12.80 MiB (tol 1.28 MiB), own cpu 0.152 % vs outside 0.151 % over 901158 ms: ok
  own rss 12.80 MiB vs outside 12.80 MiB..12.80 MiB (tol 1.28 MiB), own cpu 0.152 % vs outside 0.151 % over 901110 ms: ok
  own rss 12.81 MiB vs outside 12.81 MiB..12.81 MiB (tol 1.28 MiB), own cpu 0.152 % vs outside 0.151 % over 901087 ms: ok

breaches: 1 reported, 0 unchecked (samples not seen)
  cpu: start 1796001017333, end None, peak Some(1949): confirmed

step-down: first since 1796001077342, highest 2 rungs, restored None, slowed about 1565000 ms
samples (t s, cpu ms, rss, OS lifetime peak):
  0.1 42.0 11321344 11321344
  5.1 64.9 11399168 11399168
  10.1 69.5 11440128 11440128
  15.1 73.1 11464704 11464704
  20.1 90.5 11509760 11509760
  25.1 95.6 11546624 11546624
  30.1 100.7 11546624 11546624
  35.1 119.5 11567104 11567104
  40.1 121.4 11567104 11567104
  45.1 126.3 11567104 11567104
  50.1 145.5 11571200 11571200
  55.1 151.3 11571200 11571200
  60.1 155.6 11575296 11575296
  65.1 175.5 11575296 11575296
  70.1 178.2 11575296 11575296
  75.1 183.8 11575296 11575296
  80.1 195.8 11603968 11603968
  85.1 205.5 11603968 11603968
  90.1 208.5 11603968 11603968
  95.1 224.3 11608064 11608064
  100.1 226.6 11608064 11608064
  105.1 230.6 11608064 11608064
  110.1 244.8 11608064 11608064
  115.1 249.8 11608064 11608064
  120.1 255.9 11608064 11608064
  125.1 275.0 13131776 13131776
  130.1 278.4 13131776 13131776
  135.1 282.7 13131776 13131776
  140.1 297.8 13131776 13131776
  145.1 302.9 13131776 13131776
  150.1 306.6 13139968 13139968
  155.1 326.8 13139968 13139968
  160.1 329.3 13139968 13139968
  165.1 335.1 13139968 13139968
  170.1 351.2 13139968 13139968
  175.1 357.8 13139968 13139968
  180.1 362.9 13139968 13139968
  185.1 381.1 13139968 13139968
  190.1 384.5 13139968 13139968
  195.1 390.5 13139968 13139968
  200.1 411.1 13139968 13139968
  205.1 417.1 13139968 13139968
  210.1 423.0 13144064 13144064
  215.1 441.8 13144064 13144064
  220.1 445.5 13144064 13144064
  225.1 453.4 13144064 13144064
  230.1 474.5 13144064 13144064
  235.1 482.9 13144064 13144064
  240.1 488.4 13144064 13144064
  245.1 506.4 13144064 13144064
  250.1 508.5 13144064 13144064
  255.1 514.6 13144064 13144064
  260.1 529.6 13144064 13144064
  265.1 533.8 13144064 13144064
  270.1 536.5 13144064 13144064
  275.1 558.2 13152256 13152256
  280.1 561.9 13152256 13152256
  285.1 565.8 13152256 13152256
  290.1 578.9 13152256 13152256
  295.1 583.2 13152256 13152256
  300.1 596.1 13152256 13152256
  305.1 615.6 13152256 13152256
  310.1 617.9 13152256 13152256
  315.1 621.2 13152256 13152256
  320.1 635.5 13180928 13180928
  325.1 638.8 13180928 13180928
  330.1 641.2 13180928 13180928
  335.1 658.8 13185024 13185024
  340.1 660.5 13185024 13185024
  345.1 664.5 13185024 13185024
  350.1 675.9 13185024 13185024
  355.1 679.3 13185024 13185024
  360.1 683.2 13185024 13185024
  365.1 699.7 13193216 13193216
  370.1 702.4 13193216 13193216
  375.1 706.9 13193216 13193216
  380.1 720.4 13193216 13193216
  385.1 726.8 13193216 13193216
  390.1 730.9 13193216 13193216
  395.1 750.7 13193216 13193216
  400.1 753.2 13193216 13193216
  405.1 757.0 13193216 13193216
  410.1 775.0 13197312 13197312
  415.1 778.2 13197312 13197312
  420.1 782.1 13197312 13197312
  425.1 799.3 13197312 13197312
  430.1 801.4 13197312 13197312
  435.1 806.8 13197312 13197312
  440.1 821.7 13197312 13197312
  445.1 826.3 13197312 13197312
  450.1 829.2 13197312 13197312
  455.1 844.5 13197312 13197312
  460.1 846.8 13197312 13197312
  465.1 850.2 13197312 13197312
  470.1 864.3 13197312 13197312
  475.1 867.4 13197312 13197312
  480.1 871.2 13197312 13197312
  485.1 888.9 13197312 13197312
  490.1 891.7 13197312 13197312
  495.1 894.7 13197312 13197312
  500.1 909.6 13205504 13205504
  505.1 912.7 13205504 13205504
  510.1 915.7 13205504 13205504
  515.1 939.6 13205504 13205504
  520.1 942.1 13205504 13205504
  525.1 945.4 13205504 13205504
  530.1 957.9 13217792 13217792
  535.1 960.1 13217792 13217792
  540.1 963.6 13217792 13217792
  545.1 983.2 13217792 13217792
  550.1 985.9 13217792 13217792
  555.1 989.7 13230080 13230080
  560.1 1006.1 13230080 13230080
  565.1 1009.4 13230080 13230080
  570.1 1012.1 13230080 13230080
  575.1 1030.6 13230080 13230080
  580.1 1032.8 13230080 13230080
  585.1 1036.5 13230080 13230080
  590.1 1050.4 13230080 13230080
  595.1 1054.1 13230080 13230080
  600.1 1062.3 13230080 13230080
  605.1 1083.2 13234176 13234176
  610.1 1085.8 13234176 13234176
  615.1 1089.9 13234176 13234176
  620.1 1110.3 13238272 13238272
  625.1 1114.0 13238272 13238272
  630.1 1116.9 13238272 13238272
  635.1 1138.4 13238272 13238272
  640.1 1141.1 13238272 13238272
  645.1 1144.6 13238272 13238272
  650.1 1158.6 13246464 13246464
  655.1 1161.0 13246464 13246464
  660.1 1163.8 13246464 13246464
  665.1 1183.9 13246464 13246464
  670.1 1186.5 13246464 13246464
  675.1 1189.3 13246464 13246464
  680.1 1204.1 13246464 13246464
  685.1 1208.7 13246464 13246464
  690.1 1211.5 13246464 13246464
  695.1 1229.2 13246464 13246464
  700.1 1231.8 13246464 13246464
  705.1 1237.1 13246464 13246464
  710.1 1252.8 13246464 13246464
  715.1 1256.8 13246464 13246464
  720.1 1260.4 13246464 13246464
  725.1 1278.0 13246464 13246464
  730.1 1280.6 13246464 13246464
  735.1 1283.5 13246464 13246464
  740.1 1296.0 13246464 13246464
  745.1 1299.4 13246464 13246464
  750.1 1301.9 13246464 13246464
  755.1 1323.2 13250560 13250560
  760.1 1325.1 13250560 13250560
  765.1 1328.3 13250560 13250560
  770.1 1345.8 13258752 13258752
  775.1 1349.4 13258752 13258752
  780.1 1351.7 13258752 13258752
  785.1 1369.3 13258752 13258752
  790.1 1372.3 13258752 13258752
  795.1 1375.5 13258752 13258752
  800.1 1389.5 13262848 13262848
  805.1 1390.9 13262848 13262848
  810.1 1394.9 13262848 13262848
  815.1 1411.0 13262848 13262848
  820.1 1413.1 13262848 13262848
  825.1 1416.7 13262848 13262848
  830.1 1431.6 13271040 13271040
  835.1 1434.2 13271040 13271040
  840.1 1438.8 13271040 13271040
  845.1 1459.1 13279232 13279232
  850.1 1461.5 13279232 13279232
  855.1 1463.1 13279232 13279232
  860.1 1480.6 13279232 13279232
  865.1 1482.5 13279232 13279232
  870.1 1486.3 13279232 13279232
  875.1 1504.0 13287424 13287424
  880.1 1507.1 13287424 13287424
  885.1 1509.4 13287424 13287424
  890.1 1523.8 13291520 13291520
  895.1 1525.4 13291520 13291520
  900.1 1530.3 13291520 13291520
  905.1 1553.6 13295616 13295616
  910.1 1556.7 13295616 13295616
  915.1 1559.1 13295616 13295616
  920.1 1578.0 13295616 13295616
  925.1 1579.6 13295616 13295616
  930.1 1582.8 13295616 13295616
  935.1 1597.9 13299712 13299712
  940.1 1603.7 13299712 13299712
  945.1 1606.1 13299712 13299712
  950.1 1615.8 13299712 13299712
  955.1 1625.6 13299712 13299712
  960.1 1630.8 13299712 13299712
  965.1 1643.9 13299712 13299712
  970.1 1650.6 13299712 13299712
  975.1 1653.4 13299712 13299712
  980.1 1663.8 13303808 13303808
  985.1 1670.2 13303808 13303808
  990.1 1673.7 13303808 13303808
  995.1 1689.2 13312000 13312000
  1000.1 1696.9 13312000 13312000
  1005.1 1699.3 13312000 13312000
  1010.1 1708.4 13312000 13312000
  1015.1 1715.1 13312000 13312000
  1020.1 1720.3 13312000 13312000
  1025.1 1733.7 13312000 13312000
  1030.1 1739.9 13312000 13312000
  1035.1 1741.9 13312000 13312000
  1040.1 1753.0 13312000 13312000
  1045.1 1759.0 13312000 13312000
  1050.1 1762.5 13312000 13312000
  1055.1 1775.1 13312000 13312000
  1060.1 1782.7 13312000 13312000
  1065.1 1785.1 13312000 13312000
  1070.1 1793.8 13312000 13312000
  1075.1 1800.4 13312000 13312000
  1080.1 1804.6 13312000 13312000
  1085.1 1816.3 13312000 13312000
  1090.1 1823.0 13312000 13312000
  1095.1 1825.1 13312000 13312000
  1100.1 1836.8 13320192 13320192
  1105.1 1842.5 13320192 13320192
  1110.1 1846.4 13320192 13320192
  1115.1 1860.2 13320192 13320192
  1120.1 1866.8 13320192 13320192
  1125.1 1868.2 13320192 13320192
  1130.1 1878.8 13320192 13320192
  1135.1 1886.4 13320192 13320192
  1140.1 1890.8 13320192 13320192
  1145.1 1903.2 13324288 13324288
  1150.1 1910.7 13324288 13324288
  1155.1 1912.8 13324288 13324288
  1160.2 1922.8 13324288 13324288
  1165.1 1928.0 13324288 13324288
  1170.1 1932.5 13324288 13324288
  1175.1 1943.7 13328384 13328384
  1180.1 1952.1 13328384 13328384
  1185.1 1955.9 13328384 13328384
  1190.1 1966.2 13336576 13336576
  1195.1 1973.0 13336576 13336576
  1200.1 1979.0 13336576 13336576
  1205.1 1995.6 13336576 13336576
  1210.1 2003.8 13336576 13336576
  1215.1 2005.7 13336576 13336576
  1220.1 2021.4 13344768 13344768
  1225.1 2026.7 13344768 13344768
  1230.1 2030.5 13344768 13344768
  1235.1 2043.6 13344768 13344768
  1240.1 2050.4 13344768 13344768
  1245.1 2052.8 13344768 13344768
  1250.1 2063.8 13344768 13344768
  1255.1 2069.6 13344768 13344768
  1260.1 2074.0 13344768 13344768
  1265.1 2087.8 13344768 13344768
  1270.1 2095.7 13344768 13344768
  1275.1 2098.4 13344768 13344768
  1280.1 2111.0 13344768 13344768
  1285.1 2116.1 13344768 13344768
  1290.1 2121.5 13344768 13344768
  1295.1 2136.6 13344768 13344768
  1300.1 2145.6 13344768 13344768
  1305.1 2147.6 13344768 13344768
  1310.1 2160.5 13348864 13348864
  1315.1 2168.8 13348864 13348864
  1320.1 2174.5 13348864 13348864
  1325.1 2192.6 13357056 13357056
  1330.1 2200.6 13357056 13357056
  1335.1 2202.0 13357056 13357056
  1340.1 2215.6 13357056 13357056
  1345.1 2222.6 13357056 13357056
  1350.1 2226.7 13357056 13357056
  1355.1 2240.7 13365248 13365248
  1360.1 2248.9 13365248 13365248
  1365.1 2250.1 13365248 13365248
  1370.1 2261.5 13365248 13365248
  1375.1 2268.6 13365248 13365248
  1380.1 2272.7 13365248 13365248
  1385.1 2287.8 13365248 13365248
  1390.1 2295.3 13365248 13365248
  1395.1 2297.0 13365248 13365248
  1400.1 2310.2 13365248 13365248
  1405.1 2317.6 13365248 13365248
  1410.1 2321.9 13365248 13365248
  1415.1 2335.4 13365248 13365248
  1420.1 2344.9 13365248 13365248
  1425.1 2346.7 13365248 13365248
  1430.1 2359.1 13365248 13365248
  1435.1 2363.2 13365248 13365248
  1440.1 2367.8 13365248 13365248
  1445.1 2379.9 13381632 13381632
  1450.1 2388.0 13381632 13381632
  1455.1 2389.5 13381632 13381632
  1460.1 2400.9 13381632 13381632
  1465.1 2407.3 13381632 13381632
  1470.1 2410.6 13381632 13381632
  1475.1 2422.1 13385728 13385728
  1480.1 2430.4 13385728 13385728
  1485.1 2432.0 13385728 13385728
  1490.1 2442.9 13393920 13393920
  1495.1 2449.9 13393920 13393920
  1500.2 2454.3 13393920 13393920
  1505.1 2471.1 13393920 13393920
  1510.1 2478.8 13393920 13393920
  1515.1 2480.6 13393920 13393920
  1520.1 2493.9 13398016 13398016
  1525.1 2499.8 13398016 13398016
  1530.1 2503.2 13398016 13398016
  1535.1 2512.9 13398016 13398016
  1540.1 2522.8 13398016 13398016
  1545.1 2524.3 13398016 13398016
  1550.1 2529.2 13398016 13398016
  1555.1 2541.9 13410304 13410304
  1560.1 2547.2 13410304 13410304
  1565.1 2549.5 13410304 13410304
  1570.1 2567.9 13410304 13410304
  1575.1 2569.7 13410304 13410304
  1580.1 2572.4 13410304 13410304
  1585.1 2588.1 13422592 13422592
  1590.1 2591.5 13422592 13422592
  1595.1 2593.0 13422592 13422592
  1600.1 2612.3 13426688 13426688
  1605.1 2614.2 13426688 13426688
  1610.1 2617.9 13426688 13426688
  1615.1 2633.7 13426688 13426688
  1620.1 2637.0 13426688 13426688
  1625.1 2639.3 13426688 13426688
  1630.1 2657.0 13426688 13426688
  1635.1 2658.4 13426688 13426688
  1640.1 2661.6 13426688 13426688
  1645.1 2675.8 13426688 13426688
  1650.1 2679.4 13426688 13426688
  1655.1 2680.9 13426688 13426688
  1660.1 2699.1 13426688 13426688
  1665.1 2700.6 13426688 13426688
  1670.1 2703.6 13426688 13426688
  1675.1 2718.9 13426688 13426688
  1680.1 2723.3 13426688 13426688
  1685.1 2726.3 13426688 13426688
  1690.1 2746.3 13426688 13426688
  1695.1 2747.8 13426688 13426688
  1700.1 2751.4 13426688 13426688
  1705.1 2767.8 13430784 13430784
  1710.1 2770.2 13430784 13430784
  1715.1 2771.8 13430784 13430784
  1720.1 2790.1 13430784 13430784
  1725.1 2791.6 13430784 13430784
  1730.1 2794.5 13430784 13430784
  1735.1 2811.2 13430784 13430784
  1740.1 2815.9 13430784 13430784
  1745.1 2817.9 13430784 13430784
  1750.1 2836.5 13430784 13430784
  1755.1 2837.9 13430784 13430784
  1760.1 2841.6 13430784 13430784
  1765.1 2854.4 13434880 13434880
  1770.1 2858.0 13434880 13434880
  1775.1 2860.0 13434880 13434880
  1780.1 2876.0 13434880 13434880
  1785.1 2877.8 13434880 13434880
  1790.1 2881.3 13434880 13434880
  1795.1 2897.1 13443072 13443072
  1800.1 2902.2 13443072 13443072
```

### Serial soak step, macOS debug (step 10)

```text
test soak ... pernix soak report: PASS
os macos aarch64, profile debug, duration 40 s (warm-up 10 s), wall 45.676129166s
load: 301 items over 2 repos, PR item it_748886bc30, terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 3 writes, 2 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 1.00 MiB, steady CPU mean <= 3.700 %, last window <= 1.5 x first + 0.100 % (CPU asserted)
measured: rss 19.48 MiB at warm-up end, 19.67 MiB at end (growth 0.19 MiB), peak 7.52 MiB; steady CPU mean 0.555 %, first window 0.555 %, last window 0.555 %
own vs outside (1 self-samples; outside range from the stamp to the first reply serving it):
  own rss 10.14 MiB vs outside 9.02 MiB..17.36 MiB (tol 1.74 MiB): ok
breaches: none
step-down: none
test soak_reports_child_death ... pernix soak report: FAIL
os macos aarch64, profile debug, duration 5.0 s, cut short of 40 s (warm-up 10 s), wall 9.751990459s
load: 0 items over 2 repos, PR item it_5325ace76f, terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 0 writes, 0 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 1.00 MiB, steady CPU mean <= 3.700 %, last window <= 1.5 x first + 0.100 % (CPU printed only, PERNIX_SOAK_CPU unset)
measured: rss 19.64 MiB at warm-up end, 19.64 MiB at end (growth 0.00 MiB), peak 7.58 MiB; steady CPU mean 0.000 %, first window 0.000 %, last window 0.000 %
own vs outside (1 self-samples; outside range from the stamp to the first reply serving it):
  own rss 10.11 MiB vs outside 8.94 MiB..17.41 MiB (tol 1.74 MiB): ok
breaches: none
step-down: none
fail: pernixd exited mid-run: signal: 9 (SIGKILL); stderr tail (last 40 lines):
fail: no steady samples
test soak_reports_start_death ... pernix soak report: FAIL
os macos aarch64, profile debug, duration 0.0 s, cut short of 40 s (warm-up 10 s), wall 4.261401958s
load: 0 items over 2 repos, PR item , terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 0 writes, 0 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 1.00 MiB, steady CPU mean <= 3.700 %, last window <= 1.5 x first + 0.100 % (CPU printed only, PERNIX_SOAK_CPU unset)
measured: rss 0.00 MiB at warm-up end, 0.00 MiB at end (growth 0.00 MiB), peak 0.00 MiB; steady CPU mean 0.000 %, first window 0.000 %, last window 0.000 %
own vs outside (0 self-samples; outside range from the stamp to the first reply serving it):
breaches: none
step-down: none
fail: start phase: pernixd exited before it was up
fail: pernixd exited mid-run: exit status: 101; stderr tail (last 40 lines):
fail: no steady samples
fail: no footprint self-sample served
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 60.30s
```

### Short soak, Linux debug (step 44)

```text
pernix soak report: PASS
os linux aarch64, profile debug, duration 40 s (warm-up 10 s), wall 41.854064727s
load: 301 items over 2 repos, PR item it_16033860e1, terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 3 writes, 2 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 1.00 MiB, steady CPU mean <= 3.700 %, last window <= 1.5 x first + 0.100 % (CPU printed only, PERNIX_SOAK_CPU unset)
measured: rss 19.54 MiB at warm-up end, 19.77 MiB at end (growth 0.22 MiB), peak 19.77 MiB; steady CPU mean 0.422 %, first window 0.422 %, last window 0.422 %
own vs outside (1 self-samples; outside range from the stamp to the first reply serving it):
  own rss 13.39 MiB vs outside 12.87 MiB..18.14 MiB (tol 1.81 MiB): ok
breaches: none
step-down: none
test soak ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 41.92s
```

### Serial soak step, Linux debug (step 45)

```text
test soak ... pernix soak report: PASS
os linux aarch64, profile debug, duration 40 s (warm-up 10 s), wall 41.748126228s
load: 301 items over 2 repos, PR item it_ac36eb84d3, terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 3 writes, 2 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 1.00 MiB, steady CPU mean <= 3.700 %, last window <= 1.5 x first + 0.100 % (CPU asserted)
measured: rss 19.60 MiB at warm-up end, 19.79 MiB at end (growth 0.18 MiB), peak 19.79 MiB; steady CPU mean 0.425 %, first window 0.425 %, last window 0.425 %
own vs outside (1 self-samples; outside range from the stamp to the first reply serving it):
  own rss 13.39 MiB vs outside 12.59 MiB..18.13 MiB (tol 1.81 MiB): ok
breaches: none
step-down: none
test soak_reports_child_death ... pernix soak report: FAIL
os linux aarch64, profile debug, duration 5.0 s, cut short of 40 s (warm-up 10 s), wall 6.522881294s
load: 0 items over 2 repos, PR item it_b10176a150, terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 0 writes, 0 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 1.00 MiB, steady CPU mean <= 3.700 %, last window <= 1.5 x first + 0.100 % (CPU printed only, PERNIX_SOAK_CPU unset)
measured: rss 19.36 MiB at warm-up end, 19.36 MiB at end (growth 0.00 MiB), peak 19.36 MiB; steady CPU mean 0.000 %, first window 0.000 %, last window 0.000 %
own vs outside (1 self-samples; outside range from the stamp to the first reply serving it):
  own rss 13.39 MiB vs outside 12.70 MiB..18.12 MiB (tol 1.81 MiB): ok
breaches: none
step-down: none
fail: pernixd exited mid-run: signal: 9 (SIGKILL); stderr tail (last 40 lines):
fail: no steady samples
test soak_reports_start_death ... pernix soak report: FAIL
os linux aarch64, profile debug, duration 0.0 s, cut short of 40 s (warm-up 10 s), wall 1.093222501s
load: 0 items over 2 repos, PR item , terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 0 writes, 0 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 1.00 MiB, steady CPU mean <= 3.700 %, last window <= 1.5 x first + 0.100 % (CPU printed only, PERNIX_SOAK_CPU unset)
measured: rss 0.00 MiB at warm-up end, 0.00 MiB at end (growth 0.00 MiB), peak 0.00 MiB; steady CPU mean 0.000 %, first window 0.000 %, last window 0.000 %
own vs outside (0 self-samples; outside range from the stamp to the first reply serving it):
breaches: none
step-down: none
fail: start phase: /proc/15328/status: no VmRSS:
fail: pernixd exited mid-run: exit status: 101; stderr tail (last 40 lines):
fail: no steady samples
fail: no footprint self-sample served
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 49.56s
```

### Top-3 Linux post off, RSS growth failure (step 52, F1)

```text
test soak ... pernix soak report: FAIL
os linux aarch64, profile release, duration 40 s (warm-up 10 s), wall 41.268098477s
load: 301 items over 2 repos, PR item it_b26bafd54e, terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 2 writes, 2 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 1.00 MiB, steady CPU mean <= 0.370 %, last window <= 1.5 x first + 0.010 % (CPU printed only, PERNIX_SOAK_CPU unset)
measured: rss 10.95 MiB at warm-up end, 13.72 MiB at end (growth 2.77 MiB), peak 13.72 MiB; steady CPU mean 0.154 %, first window 0.154 %, last window 0.154 %
own vs outside (1 self-samples; outside range from the stamp to the first reply serving it):
  own rss 7.09 MiB vs outside 0.33 MiB..10.26 MiB (tol 1.03 MiB): ok
breaches: none
step-down: none
fail: rss growth 2.77 MiB over 1.00 MiB
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 41.27s
```

### Top-3 Linux SSE off, RSS growth failure (step 58, F1)

```text
test soak ... pernix soak report: FAIL
os linux aarch64, profile release, duration 40 s (warm-up 10 s), wall 41.136447601s
load: 301 items over 2 repos, PR item it_abcd6c6dd7, terminal rows every 10 s, 1 SSE, 1 watch --board, /api/system every 5 s, edit per 15 s, post per 30 s; 3 writes, 2 fake-gh calls
bounds: rss < 40.00 MiB every sample, rss growth <= 1.00 MiB, steady CPU mean <= 0.370 %, last window <= 1.5 x first + 0.010 % (CPU printed only, PERNIX_SOAK_CPU unset)
measured: rss 10.93 MiB at warm-up end, 12.53 MiB at end (growth 1.60 MiB), peak 12.53 MiB; steady CPU mean 0.136 %, first window 0.136 %, last window 0.136 %
own vs outside (1 self-samples; outside range from the stamp to the first reply serving it):
  own rss 7.27 MiB vs outside 0.32 MiB..10.21 MiB (tol 1.02 MiB): ok
breaches: none
step-down: none
fail: rss growth 1.60 MiB over 1.00 MiB
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 41.14s
```

## Failed steps quoted

Step 19, macOS `pnpm test` (F3):

```text
 FAIL  scripts/check-pm.test.mjs [ scripts/check-pm.test.mjs ]
Error: Command failed: git ls-files -co --exclude-standard -- web .github/workflows
fatal: not a git repository (or any of the parent directories): .git
 Test Files  1 failed | 89 passed (90)
      Tests  1412 passed (1412)
```

Step 78, macOS `e2e:daemon` with the `build.yml` paths (harness, embed section):

```text
Error: web_host failed to start: spawn <S>/src/target/debug/examples/web_host ENOENT
   at setup.ts:29
[ELIFECYCLE] Command failed with exit code 1.
```

Step 42, Linux `cargo test --workspace --locked` (F2):

```text
thread 'orca_write::tests::ready_receipt_parses' (8278) panicked at crates/pernix-cli/src/orca_write.rs:456:25:
called `Result::unwrap()` on an `Err` value: Spawn(Os { code: 26, kind: ExecutableFileBusy, message: "Text file busy" })
thread 'orca_write::tests::extra_fields_tolerated_and_other_state_kept' (8274) panicked at crates/pernix-cli/src/orca_write.rs:471:30:
test result: FAILED. 115 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.45s
error: test failed, to rerun pass `-p pernix-cli --lib`
```

Step 42b, Linux rerun, same layout (F2):

```text
thread 'orca_write::tests::task_list_status_map_and_block' (16444) panicked at crates/pernix-cli/src/orca_write.rs:640:60:
called `Result::unwrap()` on an `Err` value: Failed("could not run orca: Text file busy (os error 26)")
test result: FAILED. 116 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.46s
```

## Cleanup

- Container `fs9-linux` and volume `fs9-scratch` removed. `docker ps -a` is empty. The sorted `docker volume ls -q` list after the run equals the list taken before it (90 volumes, `diff` empty).
- `<S>` (sources, both scratch-patched copies, targets, pnpm store and cache, Playwright browsers, logs) removed after this record was written.
- The shared target dir `$HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-footprint-soak` was not removed. The coordinator's binding note says another worker builds in it, and this run never used it.
- Embed rework: `<S>` (`/tmp/fsemb.*`: source export, target, cargo home, pnpm store and cache, Playwright browsers, logs) removed after this record was written. No container or volume was created. The shared target dir was not used, and no `cargo clean` ran.
- Nothing was written outside the worktree and `<S>` except this file. `~/Library/pnpm/store/v11/index.db` was unchanged (above), and `~/.cache/node/corepack` was only read.

## Rerun after F1 (warm-up) at 2398767

Commit `23987679656cdba66ecb0fffd0a02012a469e685` ("test(daemon): soak warm-up ends after the first write cycle (footprint-soak evidence F1)"). Run start 2026-11-30T01:59:42Z, run end 2026-11-30T02:35:01Z (UTC). Evidence slot granted by the human via coordinator (task_30c680a7dd31). Only heavy worker on the machine. Nothing pushed, no GitHub workflow run.

### Change

Human ruling O3: the one-time RSS step at the first write is warm-up, not growth. `crates/pernix-daemon/tests/soak.rs` only. The warm-up now ends at the later of the old rule (20 % of the run, at least 10 s) and the first 5 s sample read after the first write cycle completed. The first write cycle is three writes, each counted when its in-process `pernix` call returned: the item edit at 15 s, then the item edit and thread post at 30 s. The same warm-up end starts every window that used the old one: RSS growth, the steady CPU mean, and the first and last CPU windows. No cycle completed means no steady samples, which fails the run. The report header prints the warm-up end. Bounds unchanged: 1 MiB short, 4 MiB long, CPU 0.37 % release, 3.7 % debug. The default duration stays 40 s and the wall stays under 60 s (R4.5).

Effect on the 40 s short run: in all 20 runs plus both serial steps the post finished after the 30 s sample, so the warm-up ended at the 35 s sample. The growth and steady windows are the 35 s and 40 s samples (one 5 s span, two samples, non-empty). That span holds no write, so the short run's growth and CPU checks now measure 5 s of reads only. The 1800 s run is unchanged in effect (20 % = 360 s, after the first cycle).

### Method

Same as task 9 (section "Method"), with these differences. macOS: `S=$(mktemp -d /tmp/fsf1.XXXXXX)`, `git archive 2398767 | tar -x` into `<S>/src`, `CARGO_TARGET_DIR=<S>/target`, same `env -i` env (`HOME=<S>/home`, `CARGO_HOME=<S>/cargo-home`, `TMPDIR=<S>/t`, `XDG_*` under `<S>`, `CI=true`, `EXE=`), `unset CLAUDE_CONFIG_DIR` and one `unset` line per `ORCA_*` name in the worker shell (30 names), `caffeinate -i -s timeout -k 30 <n> bash -c '<cmd>'`. Linux: Docker Engine 29.9.2 already running, `docker info` ok. Container `fsf1-linux`, image `ubuntu:24.04` `sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289`, `--pull never`, aarch64, kernel 7.0.14-linuxkit, 10 CPUs. One named volume `fsf1-scratch` at `/scratch`, no host mount. Root setup as task 9, user `ci` (uid 1001), rustup `--default-toolchain none` then `rustup toolchain install` (1.100.0). Source by `git archive` piped in. Steps ran as `docker exec -u ci -w /scratch/src` under `env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/scratch/target TMPDIR=/scratch/t CI=true timeout -k 30 <n>` (TMPDIR on the target volume, F2). Probes: `command -v` empty for orca, gh, claude, agy, opencode, pernix on both.

Power: `pmset -g batt` "55%; AC attached; not charging" at the start (2026-11-30T01:42:57Z, before commit 1) and end (2026-11-30T02:35:01Z), and at the start and end of every step.

Superseded attempt: a first commit `37d7fdb` ran the same 10 macOS short soaks (all PASS, growth 0.00 MiB each) but failed host clippy (`clippy::or_fun_call` on the new report `map_or`) and `cargo test -p pernix-daemon` (`svc_cli` `mismatch_with_matching_record_restarts_once_then_continues`: "pernix not built", because a clean target built only for one crate has no `pernix` binary). The lint was fixed by amending to `2398767`, the build step below now builds `pernix`, and every step was rerun from a new export. Only the `2398767` results count.

### Steps

| # | Where | Command | Exit | s |
|---|---|---|---|---|
| 00-probe | macOS | env probe, `command -v`, `rustc -V`, `cargo -V` | 0 | 0 |
| 01-build | macOS | `cargo build --locked -p pernix-orca --features fake --bin fake-orca && cargo build --locked -p pernix-store --features fake --bin fake-gh && cargo build --locked -p pernix-cli --bin pernix && cargo test --locked -p pernix-daemon --test soak --no-run && cargo build --release --locked -p pernix-orca --features fake --bin fake-orca && cargo build --release --locked -p pernix-store --features fake --bin fake-gh && cargo test --release --locked -p pernix-daemon --test soak --no-run` | 0 | 148 |
| 1x-mac-release-1..5 | macOS | `PERNIX_SOAK_CPU=1 cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 each | 45-46 |
| 1x-mac-debug-1..5 | macOS | `PERNIX_SOAK_CPU=1 cargo test --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 each | 45-47 |
| 20-mac-test-daemon | macOS | `cargo test -p pernix-daemon --locked` | 0 | 345 |
| 21-mac-soak-serial | macOS | `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1 --nocapture` | 0 | 60 |
| 22-mac-fmt | macOS | `cargo fmt --all --check` | 0 | 2 |
| 23-mac-clippy-host | macOS | `cargo clippy -p pernix-daemon --all-targets --locked -- -D warnings` | 0 | 10 |
| 24-mac-clippy-linux | macOS | `cargo clippy -p pernix-daemon --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings` | 0 | 13 |
| 25-mac-clippy-win | macOS | `cargo clippy -p pernix-daemon --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 10 |
| 30-lin-setup | Linux | volume, container, apt, user `ci`, rustup, `git archive` in, `rustup toolchain install` | 0 | - |
| 31-lin-probe | Linux | `id`, `uname -a`, os-release, `nproc`, `env \| sort`, `command -v`, `df -h /scratch` | 0 | 0 |
| 32-lin-build | Linux | same as 01-build | 0 | 138 |
| 4x-lin-release-1..5 | Linux | same as 1x-mac-release | 0 each | 41-42 |
| 4x-lin-debug-1..5 | Linux | same as 1x-mac-debug | 0 each | 41-42 |
| 50-lin-test-daemon | Linux | `cargo test -p pernix-daemon --locked` | 0 | 337 |
| 51-lin-soak-serial | Linux | `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1 --nocapture` | 0 | 50 |
| 52-lin-fmt | Linux | `cargo fmt --all --check` | 0 | 2 |
| 53-lin-clippy-host | Linux | `cargo clippy -p pernix-daemon --all-targets --locked -- -D warnings` | 0 | 10 |

Totals: `cargo test -p pernix-daemon` macOS 229 passed / 0 failed / 0 ignored, Linux 230 / 0 / 0 (46 result lines each). Serial soak step 3 / 0 on both (the two FAIL reports in it are the expected child-death and start-death tests).

### Short soaks (20 runs, all PASS)

Warm-up end 35.0 s in every run. Growth is RSS at 40 s minus RSS at 35 s. CPU is the asserted steady mean (CPU 0.37 % release, 3.7 % debug).

| Run | macOS RSS at warm-up end | macOS growth | macOS CPU | Linux RSS at warm-up end | Linux growth | Linux CPU |
|---|---|---|---|---|---|---|
| release 1 | 12.16 MiB | 0.02 MiB | 0.065 % | 13.73 MiB | 0.00 MiB | 0.050 % |
| release 2 | 12.09 MiB | 0.00 MiB | 0.063 % | 10.98 MiB | 0.00 MiB | 0.062 % |
| release 3 | 12.20 MiB | 0.00 MiB | 0.059 % | 11.05 MiB | 0.00 MiB | 0.062 % |
| release 4 | 12.11 MiB | 0.02 MiB | 0.066 % | 11.09 MiB | 0.00 MiB | 0.035 % |
| release 5 | 12.20 MiB | 0.02 MiB | 0.064 % | 11.16 MiB | 0.00 MiB | 0.083 % |
| debug 1 | 19.69 MiB | 0.00 MiB | 0.195 % | 19.70 MiB | 0.00 MiB | 0.229 % |
| debug 2 | 19.72 MiB | 0.00 MiB | 0.267 % | 22.35 MiB | 0.00 MiB | 0.220 % |
| debug 3 | 19.77 MiB | 0.00 MiB | 0.255 % | 19.71 MiB | 0.00 MiB | 0.204 % |
| debug 4 | 19.66 MiB | 0.00 MiB | 0.175 % | 19.61 MiB | 0.00 MiB | 0.262 % |
| debug 5 | 19.73 MiB | 0.00 MiB | 0.238 % | 19.67 MiB | 0.00 MiB | 0.328 % |
| serial step (debug) | 19.72 MiB | 0.00 MiB | 0.203 % | 21.04 MiB | 0.00 MiB | 0.279 % |

Release steady CPU is now 0.035-0.083 %, against 0.167-0.198 % in the DQ2 runs, because the 35-40 s span carries no write. The bound was not changed.

### Cleanup

- Container `fsf1-linux` and volume `fsf1-scratch` removed. `docker ps -a` is empty. The sorted `docker volume ls -q` list after the run equals the list before it (90 volumes, `diff` empty).
- Both scratch dirs `<S>` (the superseded `37d7fdb` export and the `2398767` export, with targets, cargo homes and logs) removed after this record was written.
- The shared cargo target dir was not used and not removed. No `cargo clean` ran. No pnpm ran.

## Rerun after F1 (warm-up, O1) at 13eca50

Commits `13eca50ebdb2a1b91281c64d63234402011a16ba` ("test(daemon): soak warm-up ends after the first item edit, window assertion (footprint-soak evidence F1)") and `bfc40b6510c8ee394eeff2db584d54463cbc2fa2` ("test(daemon): soak Linux release short-run growth bound from 10 runs (footprint-soak evidence F1)"). Run start 2026-11-30T02:41:43Z, run end 2026-11-30T03:32:36Z (UTC). Evidence slot granted by the human via coordinator (task_e0e696d31aef). Only heavy worker on the machine. Nothing pushed, no GitHub workflow run.

### Change

- `13eca50` (human ruling O1, warm-up): the warm-up ends at the later of 20 % of the run (at least 10 s) and the first 5 s sample read after the first item edit (15 s) returned. RSS growth and every CPU window start there. New check: a short run (at most 60 s) fails with "judged window <t> s with <n> writes: a short run needs at least 15 s and 1 write after the warm-up end" unless the judged window (warm-up end to last sample) is at least 15 s and at least one write completed inside it. Writes are counted per sample. The report's `measured` line prints the window and its write count. Default duration 40 s and the 60 s wall unchanged. No bound changed in this commit.
- `bfc40b6` (foreman ruling O1, per-OS bound, after Linux release run 1 failed, section "Linux failure"): `GROWTH_SHORT_LINUX_RELEASE = 2 * 1_347_584` B (2.57 MiB), the DQ2 rule max(2 x largest growth, 1 MiB) over 10 Linux release short runs, with the 10 values in a `soak.rs` comment. Selected by `cfg!(all(target_os = "linux", not(debug_assertions)))` for the short run only. macOS, Linux debug and the long run keep 1 MiB and 4 MiB. On macOS the `cfg!` is false, so the macOS results at `13eca50` stand. The only other macOS-visible change is a header comment line.

### Method

As section "Rerun after F1 (warm-up) at 2398767", with these differences. macOS: `S=$(mktemp -d /tmp/fso1.XXXXXX)`, `git archive 13eca50 | tar -x` into `<S>/src` (verified identical to the edited tree used for a pre-commit fmt and clippy check), then a scratch git repo (`git init`, one commit, 1864 files, F3). Steps ran through `<S>/step.sh`: one `unset CLAUDE_CONFIG_DIR` line and 30 `unset ORCA_*` lines, then `env -i HOME=<S>/home PATH=<S>/bin:~/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin RUSTUP_HOME=~/.rustup CARGO_HOME=<S>/cargo-home CARGO_TARGET_DIR=<S>/target TMPDIR=<S>/t XDG_*=<S>/xdg/* CI=true EXE= GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null caffeinate -i -s timeout -k 30 <n> bash -c '<cmd>'`. For `bfc40b6`, the new `soak.rs` was copied in and `git archive bfc40b6` was verified identical to `<S>/src` (`diff -r -x .git`). Linux: Docker Engine 29.9.2 already running, `docker info` ok. Container `fso1-linux`, image `ubuntu:24.04` `sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289`, `--pull never`, aarch64, kernel 7.0.14-linuxkit, 10 CPUs. One named volume `fso1-scratch` at `/scratch`, no host mount. Root setup as task 9, user `ci` (uid 1001), rustup `--default-toolchain none`, then `rustup toolchain install` (1.100.0). Source by `git archive 13eca50` piped in, scratch git repo. Steps ran as `docker exec -u ci -w /scratch/src fso1-linux env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/scratch/target TMPDIR=/scratch/t CI=true timeout -k 30 <n> bash -c '<cmd>'`. `bfc40b6` was brought in the same way and verified identical. Probes: `command -v` empty for orca, gh, claude, agy, opencode, pernix on both. No pnpm ran.

Power: `pmset -g batt` "55%; AC attached; not charging" at the start (2026-11-30T02:41:43Z) and end (2026-11-30T03:32:36Z), and at the start and end of every step.

Loop fix: the first Linux batch ran release and debug in two loops, and `break` on failure left only the release loop. So the 5 Linux debug runs (41-49, 410) ran after release run 1 failed, against "stop on any failure". Their results are below. The `bfc40b6` reruns used one loop that stops on the first failure (`|| { ok=0; break; }`).

### Steps

| # | Where | Code | Command | Exit | s |
|---|---|---|---|---|---|
| 00-probe | macOS | 13eca50 | env probe, `command -v`, `rustc -V`, `cargo -V` | 0 | 0 |
| pre-clippy | macOS | edited tree | `cargo fmt --all --check && cargo clippy -p pernix-daemon --all-targets --locked -- -D warnings` | 0 | 17 |
| 01-gitinit | macOS | 13eca50 | `git init`, `git add -A`, one commit | 0 | 3 |
| 02-build | macOS | 13eca50 | build as 01-build of the 2398767 rerun | 0 | 141 |
| 11-15 mac-release-1..5 | macOS | 13eca50 | `PERNIX_SOAK_CPU=1 cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 each | 45-46 |
| 16-19, 110 mac-debug-1..5 | macOS | 13eca50 | `PERNIX_SOAK_CPU=1 cargo test --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 each | 45-47 |
| 20-mac-test-daemon | macOS | 13eca50 | `cargo test -p pernix-daemon --locked` | 0 | 350 |
| 21-mac-soak-serial | macOS | 13eca50 | `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1 --nocapture` | 0 | 61 |
| 22-mac-fmt | macOS | 13eca50 | `cargo fmt --all --check` | 0 | 2 |
| 23-mac-clippy-host | macOS | 13eca50 | `cargo clippy -p pernix-daemon --all-targets --locked -- -D warnings` | 0 | 0 |
| 24-mac-clippy-linux | macOS | 13eca50 | same, `--target x86_64-unknown-linux-gnu` | 0 | 14 |
| 25-mac-clippy-win | macOS | 13eca50 | same, `--target x86_64-pc-windows-msvc` | 0 | 10 |
| 30-lin-setup | Linux | 13eca50 | volume, container, apt, user `ci`, rustup, `git archive` in, toolchain, scratch git repo | 0 | - |
| 31-lin-probe | Linux | 13eca50 | `id`, `uname -a`, os-release, `nproc`, `env \| sort`, `command -v`, `df -h /scratch` | 0 | 0 |
| 32-lin-build | Linux | 13eca50 | same as 02-build | 0 | 138 |
| 41-lin-release-1 | Linux | 13eca50 | same as mac-release | **101 (FAIL)** | 42 |
| 46-49, 410 lin-debug-1..5 | Linux | 13eca50 | same as mac-debug (ran after the failure, loop fix above) | 0 each | 41-42 |
| 60-lin-diag-arena1-1..2 | Linux | 13eca50 + scratch patch | same as mac-release, child env `MALLOC_ARENA_MAX=1` | 0 each | 65, 42 |
| 61-lin-bound-01..10 | Linux | 13eca50 (patch reverted, `git status` clean) | same as mac-release | 0, except 07: 101 | 41-65 |
| pre2-fmt-clippy | macOS | edited tree | fmt, clippy host, Linux debug, Linux `--release`, Windows | 0 | 17 |
| 71-75 lin-release-1..5 | Linux | bfc40b6 | same as mac-release | 0 each | 41-64 |
| 80-lin-test-daemon | Linux | bfc40b6 | `cargo test -p pernix-daemon --locked` | 0 | 365 |
| 81-lin-soak-serial | Linux | bfc40b6 | `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1 --nocapture` | 0 | 50 |
| 82-lin-fmt | Linux | bfc40b6 | `cargo fmt --all --check` | 0 | 3 |
| 83-lin-clippy-host | Linux | bfc40b6 | `cargo clippy -p pernix-daemon --all-targets --locked -- -D warnings` | 0 | 11 |
| 84-lin-targets | Linux | - | `rustup target add x86_64-unknown-linux-gnu x86_64-pc-windows-msvc` (container rustup home) | 0 | 8 |
| 85-lin-clippy-linux | Linux | bfc40b6 | same as 83, `--target x86_64-unknown-linux-gnu` | 0 | 14 |
| 86-lin-clippy-win | Linux | bfc40b6 | same as 83, `--target x86_64-pc-windows-msvc` | 0 | 12 |
| 26-29 mac-fmt, clippy host, linux, win | macOS | bfc40b6 | as 22-25 | 0 each | 0-3 |

Step times of 64-65 s include an incremental rebuild after a source change. The soak wall in those reports was 41.3 s. Totals: `cargo test -p pernix-daemon` macOS 229 passed / 0 failed / 0 ignored (13eca50), Linux 230 / 0 / 0 (bfc40b6), 46 result lines each. Serial soak step 3 / 0 on both. Its `soak` run passed with window 20.0 s and 2 writes (macOS debug growth 0.03 MiB, CPU 0.488 %; Linux debug 0.05 MiB, 0.406 %). The two expected-FAIL tests now also report "judged window 0.0 s with 0 writes", which shows the new check firing.

### Short soaks

Every run: warm-up end 20.0 s, judged window 20.0 s with 2 writes (the 30 s edit and post). Growth is RSS at 40 s minus RSS at 20 s. CPU is the asserted steady mean (bound 0.37 % release, 3.7 % debug). Growth bound 1 MiB, except Linux release at bfc40b6: 2.57 MiB.

| Run | macOS RSS at warm-up end | macOS growth | macOS CPU | Linux RSS at warm-up end | Linux growth | Linux CPU |
|---|---|---|---|---|---|---|
| release 1 (13eca50) | 11.94 MiB | 0.09 MiB | 0.159 % | 11.02 MiB | **1.51 MiB, FAIL** | 0.183 % |
| release 2 (13eca50) | 12.12 MiB | 0.05 MiB | 0.163 % | not run | - | - |
| release 3 (13eca50) | 11.88 MiB | 0.11 MiB | 0.162 % | not run | - | - |
| release 4 (13eca50) | 12.16 MiB | 0.06 MiB | 0.148 % | not run | - | - |
| release 5 (13eca50) | 12.05 MiB | 0.08 MiB | 0.148 % | not run | - | - |
| debug 1 (13eca50) | 19.53 MiB | 0.06 MiB | 0.504 % | 19.77 MiB | 0.05 MiB | 0.372 % |
| debug 2 (13eca50) | 19.58 MiB | 0.03 MiB | 0.484 % | 19.77 MiB | 0.04 MiB | 0.338 % |
| debug 3 (13eca50) | 19.55 MiB | 0.05 MiB | 0.461 % | 19.67 MiB | 0.04 MiB | 0.358 % |
| debug 4 (13eca50) | 19.62 MiB | 0.03 MiB | 0.467 % | 19.73 MiB | 0.05 MiB | 0.385 % |
| debug 5 (13eca50) | 19.56 MiB | 0.05 MiB | 0.494 % | 19.56 MiB | 0.07 MiB | 0.424 % |
| release 1 (bfc40b6) | macOS stands at 13eca50 | | | 12.54 MiB | 0.08 MiB | 0.136 % |
| release 2 (bfc40b6) | | | | 11.02 MiB | 0.07 MiB | 0.135 % |
| release 3 (bfc40b6) | | | | 11.02 MiB | 0.06 MiB | 0.160 % |
| release 4 (bfc40b6) | | | | 11.02 MiB | 0.05 MiB | 0.143 % |
| release 5 (bfc40b6) | | | | 11.03 MiB | 0.07 MiB | 0.154 % |

All 10 macOS runs and the 5 Linux release runs at bfc40b6 passed. Linux debug 5 of 5 passed. Linux release at 13eca50: 1 run, failed.

### Linux failure (41-lin-release-1)

`fail: rss growth 1.51 MiB over 1.00 MiB`. Samples (t s, RSS B): 0.1 11378688, 5.1 11431936, 10.1 11472896, 15.1 11493376, 20.1 11550720, 25.1 13094912, 30.1 13115392, 35.1 13131776, 40.1 13131776. The one-time step (+1.47 MiB) fell between 20.1 s and 25.1 s, where no write ran. The first edit finished before the 20.1 s sample, and the next edit and post ran at 30 s. Stopped and sent to the coordinator, nothing changed. Under the `bfc40b6` bound (2.57 MiB) this run would pass.

### Diagnostic pair, MALLOC_ARENA_MAX=1 (closeout input)

Scratch-only patch in the container, not committed: `("MALLOC_ARENA_MAX", "1")` added to the soak child's env vector in `soak_run` (`Proc::spawn_err` passes it to `pernixd` after `env_clear`). Reverted with `git checkout` before step 61, `git status` empty.

| Run | Growth | CPU | RSS samples 0.1-40.1 s (B) |
|---|---|---|---|
| diag 1 | 0.00 MiB (0 B) | 0.194 % | 10952704, 10956800, 10956800, 10956800, 11005952, 11005952, 11005952, 11005952, 11005952 |
| diag 2 | 0.00 MiB (0 B) | 0.155 % | 10960896, 10981376, 10981376, 10981376, 10985472, 10985472, 10985472, 10985472, 10985472 |

Result: no step in either run, and the whole run grew at most 53 248 B, against steps of 1.25-1.54 MiB in unpatched runs. This fits the ruling's hypothesis: a second glibc malloc arena opening on a thread's first contended allocation. The step's timing varies (15-20 s, 20-25 s, 25-30 s), which fits contention rather than a specific write. Two runs is a small sample, and 1 of 10 unpatched runs stepped inside the window. No product change was made.

### Bound runs (61-lin-bound-01..10, 13eca50 unpatched)

| Run | Growth (B) | Growth | CPU | Steps over 1 MiB between samples |
|---|---|---|---|---|
| 01 | 53 248 | 0.05 MiB | 0.120 % | 15.1-20.1 s (+1.54 MiB, before the warm-up end) |
| 02 | 81 920 | 0.08 MiB | 0.141 % | none |
| 03 | 53 248 | 0.05 MiB | 0.149 % | none |
| 04 | 49 152 | 0.05 MiB | 0.157 % | none |
| 05 | 57 344 | 0.05 MiB | 0.134 % | none |
| 06 | 61 440 | 0.06 MiB | 0.132 % | none |
| 07 | 1 347 584 | 1.29 MiB | 0.132 % | 15.1-20.1 s (+1.46 MiB), 25.1-30.1 s (+1.25 MiB); FAIL against 1 MiB |
| 08 | 69 632 | 0.07 MiB | 0.138 % | none |
| 09 | 49 152 | 0.05 MiB | 0.145 % | none |
| 10 | 32 768 | 0.03 MiB | 0.153 % | none |

Largest 1 347 584 B. Bound max(2 x 1 347 584 B, 1 MiB) = 2 695 168 B (2.57 MiB), under the 6 MiB stop line. Committed in `bfc40b6`.

### Cleanup

- Container `fso1-linux` and volume `fso1-scratch` removed. `docker ps -a` empty, and the sorted `docker volume ls -q` list after equals the list before (90 volumes, `diff` empty).
- Scratch dir `<S>` (`/tmp/fso1.*`: source, target, cargo home, logs, step scripts) removed after this record was written.
- The shared cargo target dir was not used and not removed. No `cargo clean` ran. No pnpm ran.

## PR review rerun at fb75bd7

Commit `fb75bd7c` ("test(daemon): soak Linux release short-run growth bound from every recorded run (footprint-soak PR review)"): `GROWTH_SHORT_LINUX_RELEASE = 2 * 2_908_160` B (5.55 MiB), the DQ2 rule over every recorded Linux release short run. The largest is the F1 "post off" run (step 52, 2.77 MiB). Its scratch patch only removed the thread-post load, and unpatched runs show the same one-time steps (1.25-1.54 MiB), so the patch does not cause the step. Under the 6 MiB stop line. Run start 2026-11-30T03:45:00Z, run end 2026-11-30T03:49:11Z (UTC). Evidence slot granted by the foreman via coordinator (task_84d6beb55755) for one Linux release short run. Nothing pushed during the run, no GitHub workflow run.

### Method

As section "Rerun after F1 (warm-up, O1) at 13eca50", with these differences. Scratch `S=$(mktemp -d /tmp/fsr1.XXXXXX)`, `git archive fb75bd7c | tar -x` into `<S>/src` for the macOS gates, and piped into the container for Linux. Container `fsr1-linux`, volume `fsr1-scratch`, same image, user `ci`, toolchain 1.100.0, scratch git repo, `TMPDIR=/scratch/t` on the volume. One script `<S>/run.sh`: one `unset CLAUDE_CONFIG_DIR` line and 30 `unset ORCA_*` lines, then every step under `env -i` as before. Probes: `command -v` empty for orca, gh, claude, agy, opencode, pernix in the container. Power: `pmset -g batt` "55%; AC attached; not charging" at start and end. No pnpm ran.

### Steps

| # | Where | Command | Exit | s |
|---|---|---|---|---|
| 10-13 lin-setup | Linux | apt, user `ci`, rustup, `git archive` in, toolchain, scratch git repo, probes | 0 | 48 |
| 20-build | Linux | as 01-build of the 2398767 rerun, release part plus debug `pernix` | 0 | 119 |
| 21-lin-release | Linux | `PERNIX_SOAK_CPU=1 cargo test --release --locked -p pernix-daemon --test soak -- --test-threads=1 --nocapture soak --exact` | 0 | 42 |
| 30-mac-fmt | macOS | `cargo fmt --all --check` | 0 | 2 |
| 31-mac-clippy-host | macOS | `cargo clippy -p pernix-daemon --all-targets --locked -- -D warnings` | 0 | 16 |
| 32-mac-clippy-linux | macOS | same, `--target x86_64-unknown-linux-gnu` | 0 | 13 |
| 33-mac-clippy-win | macOS | same, `--target x86_64-pc-windows-msvc` | 0 | 11 |

### Linux release short run (step 21)

```text
test soak ... pernix soak report: PASS
os linux aarch64, profile release, duration 40 s (warm-up end 20.0 s: later of 10 s and the first sample after the first item edit), wall 41.368884977s
bounds: rss < 40.00 MiB every sample, rss growth <= 5.55 MiB, steady CPU mean <= 0.370 %, last window <= 1.5 x first + 0.010 % (CPU asserted)
measured: judged window 20.0 s with 2 writes; rss 13.70 MiB at warm-up end, 13.71 MiB at end (growth 0.02 MiB), peak 13.71 MiB; steady CPU mean 0.138 %, first window 0.138 %, last window 0.138 %
  own rss 7.71 MiB vs outside 0.31 MiB..10.38 MiB (tol 1.04 MiB): ok
breaches: none
step-down: none
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 41.43s
```

Samples (t s, RSS B): 0.1 11358208, 5.1 11415552, 10.1 14225408, 15.2 14254080, 20.1 14360576, 25.1 14360576, 30.1 14376960, 35.2 14381056, 40.1 14381056. A one-time step (+2.68 MiB) fell between 5.1 s and 10.1 s, before the warm-up end, so it is outside the judged growth.

### Cleanup

- Container `fsr1-linux` and volume `fsr1-scratch` removed. `docker ps -a` empty, and the sorted `docker volume ls -q` list after equals the list before (90 volumes, `diff` empty).
- Scratch dir `<S>` removed. The shared cargo target dir was not used. No `cargo clean` ran.
