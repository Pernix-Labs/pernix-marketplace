# CI evidence: watch-doorbell (PR #31)

## 1. Head `d4f82ea` (PR #31 review B1, bounded bell lane wait)

Local runs on 2026-11-28 at head `d4f82ea84fe0fcb01a3977b06ede5d2317b1fb9e`, for this change only. The method is section A1 with these differences. The scratch root is `/tmp/wd-b1`, holding a `git clone --no-local` of the spec worktree, detached at `d4f82ea` with origin removed. The macOS driver is the same `env -i` scratch env, with explicit `unset` lines for the 30 `ORCA_*` variables of the parent shell plus `CLAUDE_CONFIG_DIR`, `SSH_AUTH_SOCK`, `GH_TOKEN` and `GITHUB_TOKEN`, and a tripwire that exits if `orca`, `claude`, `agy` or `opencode` is on `PATH` or any of those variables is left. The Linux container is `ubuntu:24.04` (`--memory 8319504384`), non-root `ci` (uid 1001), with a `git bundle` copied in via `docker cp`. It had no bind mount and no host env, credentials or sockets. `docker exec -e` passed only literal values: `CARGO_TARGET_DIR=/home/ci/target`, `CARGO_BUILD_JOBS=2` and a fixed `PATH`. Every command ran under `timeout -k 30 3600` and `caffeinate -i -s`. Order: Linux bell loop, Linux steps, macOS bell loop, macOS steps (Windows cross-clippy included), with no test steps overlapping. The Mac stayed on AC at 55 %, not charging, and the `pmset -g log` sleep count was 129 at every job start and end. No crate was downloaded on macOS. Tools match section A1 (Linux: Ubuntu 24.04.5 LTS aarch64, linuxkit 7.0.14, rustup 1.29.3, rustc 1.100.0, cargo-deny 0.20.2, git 2.43.0).

**Web and embed jobs were not rerun.** `d4f82ea` changes no file under `web/`, no lockfile and no HTTP route or response shape. Its files are `crates/pernix-api/src/bell.rs`, `crates/pernix-engine/src/watch.rs`, `crates/pernix-daemon/tests/bell.rs` and spec docs. The `cargo xtask gen-ts` diff is clean on both hosts, so the web API types are unchanged. The embed job's daemon build and `e2e:daemon` exercise the web bundle and routes, which this change does not touch, and the daemon crates themselves are covered by the cargo steps below. The check job was not rerun either, because it reads no changed file.

### 1.1 Bell loop: `cargo test -p pernix-daemon --test bell --locked -- --nocapture`

| Host | Runs passed | Tests | Duration |
|---|---|---|---|
| Linux container | **100/100** | 1500 passed, 0 failed (15 per run) | build 61 s, then 11-12 s per run, 1141 s total |
| macOS | **30/30** | 450 passed, 0 failed | build 41 s, then 14-16 s per run, 426 s total |

Every run logged exactly one `pernixd: doorbell: ring due but none taken (other) w0; retry in 1 s` line, 100 on Linux and 30 on macOS. That is the expected line from `owed_ring_behind_empty_job_needs_no_wake`, whose `skip_job` seam reports `other`. No other stuck-lane line appeared, so the field-diagnostic state was not hit by any other test.

### 1.2 Cargo job steps, Windows cross-clippy, release steps

| # | Command | macOS | Linux |
|---|---|---|---|
| 1 | `cargo deny --version` | 0, `cargo-deny 0.20.2` | 0, same |
| 2 | `cargo fmt --all --check` | 0, 2 s | 0, 2 s |
| 3-7 | the five clippy steps of section A3 #4-#8 | 0 ×5: 13, 16, 3, 1, 2 s | 0 ×5: 35, 30, 3, 0, 2 s |
| 8-9 | Windows cross-clippy `--keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`, default and `--all-features` | 0, 0: 16 s, 16 s | – |
| 10-12 | fake builds (fake-orca, pernix-store and pernix-cli `--features fake`) | 0 | 0 |
| 13 | `cargo test --workspace --locked --no-fail-fast` | 0, 742 s: 169 suites, 1826 passed, 0 failed, 5 ignored | 0, 754 s: 169 suites, 1827 passed, 0 failed, 4 ignored |
| 14 | `cargo test --workspace --all-features --locked --no-fail-fast` | 0, 760 s: 170 suites, 1850 passed, 0 failed, 7 ignored | 0, 802 s: 170 suites, 1851 passed, 0 failed, 6 ignored |
| 15 | `cargo test -p pernix-orca --all-features --locked --no-fail-fast` | 0, 25 s: 17 suites, 264 passed | 0, 26 s: 17 suites, 265 passed |
| 16 | `cargo deny` (advisories licenses bans, plus both `deny-pure.toml` bans checks) | 0, `bans ok` | 0, `bans ok` |
| 17 | `cargo xtask gen-ts && git diff --exit-code web/src/api` + no untracked | 0, clean | 0, clean |
| 18-20 | release fake builds | 0 | 0 |
| 21 | `cargo test --release --locked -p pernix-daemon --test bell_perf -- --nocapture` | 0. 32 keys: lock per ring max 337 µs, mean 118 µs, `bell_due` 0 allocs | 0. 32 keys: lock max 148 µs, mean 60 µs, 0 allocs |
| 22 | `cargo test --release --locked -p pernix-cli --test alloc --test perf -- --nocapture` | 0. clap parse 1318 allocs (budget 1500), mean 94 µs (ceiling 300 µs) | **101**. alloc passed; `perf::clap_parse_time` mean 345 µs over its 300 µs ceiling (F4) |
| 23 | `cargo test --release --locked -p pernix-daemon --test watch_alloc --test watch_perf --test alloc --test perf -- --nocapture` | 0, arm `max_hold` 4.33 ms (ceiling 5 ms) | 0, arm `max_hold` 4.54 ms |
| 24 | `git status --porcelain` | 0, clean | 0, clean |

| Run | macOS | Linux |
|---|---|---|
| **cargo sum** (steps 13-15) | 356 suites, 3940 passed, 0 failed, 12 ignored | 356 suites, 3943 passed, 0 failed, 10 ignored |

Against `a2f9c82` each workspace step has 2 more passed tests, 4 per host: `owed_ring_behind_empty_job_needs_no_wake` (`seams` is on for `pernix-daemon` tests) and `stuck_log_once_per_reason_per_minute`.

### 1.3 Findings

- **F4. Linux release `clap_parse_time` over its ceiling (environment, not this change).** It measured 345 µs in step 22, then 331, 324 and 324 µs in 3 isolated reruns at `d4f82ea`, and 325, 323 and 326 µs in 3 isolated runs at `a2f9c82` in the same container. `d4f82ea` changes no `pernix-cli` code. On macOS the same test measures 94 µs. Release steps were not run on Linux in the `a2f9c82` record, so this is the first Linux figure for this test. The 300 µs ceiling does not hold in this aarch64 container.
- F1 and F2 do not apply: no `rustup toolchain install` step and no pnpm step ran in this rerun.

## A. Previous record: head `a2f9c82`

These are local runs of `.github/workflows/build.yml` at head `a2f9c8264514bf47c61820fb6c25a7f2154c3b9b` on 2026-11-27/28, after the Linux `bell.rs` fix `e7844ef`. The method follows `docs/specs/2026-11-27-spec-engine/closeout.md` section 9. GitHub refuses every job for billing. No GitHub job was rerun or triggered, nothing was pushed, and no `gh` call was made.

### A1. Method

- **Checkout.** `git clone --no-local` of the spec worktree into `<scratch>` = `/tmp/wd-ci2` (short root to stay under `SUN_LEN`), detached at `a2f9c82`, origin removed. Every run used that clone. None ran in the spec worktree.
- **macOS env.** The driver started with `env -i` and only these variables: scratch `HOME`, `TMPDIR`, `CARGO_HOME` (holding an APFS clone of the crates registry cache) and a fresh scratch `CARGO_TARGET_DIR`, plus `RUSTUP_HOME=$HOME/.rustup` (the real toolchain store, read only) and `GIT_CONFIG_NOSYSTEM=1`. `PATH` was `<scratch>/bin:$HOME/.cargo/bin:<node v22.18.0 bin>:/usr/bin:/bin:/usr/sbin:/sbin`. It left out `/usr/local/bin` and the Orca app bin, which hold `orca`. `npm_config_registry=http://127.0.0.1:9/` blocked registry access. The driver then ran explicit `unset` lines for all 31 `ORCA_*` variables present in the parent shell, plus `CLAUDE_CONFIG_DIR`, `SSH_AUTH_SOCK`, `GH_TOKEN` and `GITHUB_TOKEN`. A post-check found 0 of them remaining, and `command -v` was empty for `orca`, `claude`, `agy` and `opencode`.
- **`uses:` equivalents.** `rustup toolchain install` per `rust-toolchain.toml`, the installed cargo-deny 0.20.2 and node v22.18.0. pnpm 12.18.0 ran through a `<scratch>/bin/pnpm` wrapper for `node $HOME/.cache/node/corepack/v1/pnpm/11.3.0/bin/pnpm.cjs`, which self-switches to 12.18.0 in `web/`. The pnpm store was an APFS clone of the local store in the scratch HOME, the same as in spec-engine and the previous run.
- **Downloads.** No crate was downloaded on macOS (no `Downloaded` line in any cargo log). `pnpm install --frozen-lockfile` succeeded with the registry blocked, so no package came from the registry. `e2e:install` downloaded Chrome Headless Shell 158.0.8127.18 (playwright v1254) and FFmpeg 1013 from the Playwright CDN. They went into `<scratch>/repo/web/.cache/ms-playwright` only, because `web/scripts/e2e.mjs` sets `PLAYWRIGHT_BROWSERS_PATH`. The local v1248 browser does not match, so it was not used. Both Playwright configs set `headless: true`, and no window opened.
- **Steps.** The run covered every step of the workflow jobs, plus spec-engine's 9.2 additions: fake builds before the tests, the `cargo xtask gen-ts` diff, and a final `git status`. Each step ran under `timeout -k 30 3600`. Cargo test steps added `--no-fail-fast`, as spec-engine did. In the embed job, `$PWD/target` became `$CARGO_TARGET_DIR`.
- **Order.** The macOS cargo, web and embed jobs ran first, then Windows cross-clippy, then Linux check, cargo and the bell loop, one after another. No test steps overlapped, and macOS and Linux used separate target dirs.
- **Power.** Every job ran under `caffeinate -i -s` on AC. `pmset -g batt` and the `pmset -g log` sleep count were recorded at each job start and end (section A5).
- **Linux.** Container `ubuntu:24.04` with `--memory 8319504384` (Docker `MemTotal`, NCPU 10), running as non-root user `ci` (uid 1001). The repo went in as a `git bundle` of the sha via `docker cp`. There was no bind mount, no `-e` and no host env, credentials, SSH agent or sockets. Network was used only for apt, the node tarball, rustup, the cargo-deny 0.20.2 release tarball and crates. Steps ran as `ci` with `CARGO_TARGET_DIR=/home/ci/target`, and with `CARGO_BUILD_JOBS=2` for the cargo job and the bell loop. Afterwards the container was removed with `docker rm -f -v`. It had no volumes, and the host volume list was identical before and after.

Tools. macOS: macOS 27.2.1 (Darwin 27.2.0 arm64), rustup 1.29.3, rustc 1.100.0 (0ef1bc386 2026-11-09), cargo 1.100.0 (3acc79c0c 2026-11-05), cargo-deny 0.20.2, node v22.18.0, pnpm 12.18.0 (11.3.0 launcher), jq 1.7.1, git 2.54.0, docker client and server 29.9.2. Linux: Ubuntu 24.04.5 LTS aarch64 (linuxkit 7.0.14), rustup 1.29.3, rustc and cargo 1.100.0 (`1.100.0-aarch64-unknown-linux-gnu` per `rust-toolchain.toml`), cargo-deny 0.20.2, node v22.18.0, jq 1.7 (apt), git 2.43.0.

### A2. Totals at `a2f9c82`

| Run | macOS | Linux |
|---|---|---|
| `cargo test --workspace` | 169 suites, 1824 passed, 0 failed, 5 ignored | 169 suites, 1825 passed, 0 failed, 4 ignored |
| `--all-features` | 170 suites, 1848 passed, 0 failed, 7 ignored | 170 suites, 1849 passed, 0 failed, 6 ignored |
| `-p pernix-orca --all-features` | 17 suites, 264 passed, 0 failed, 0 ignored | 17 suites, 265 passed, 0 failed, 0 ignored |
| **cargo sum** | 356 suites, 3936 passed, 0 failed, 12 ignored | 356 suites, 3939 passed, 0 failed, 10 ignored |
| web | vitest 1177 (80 files), e2e 820 (78 skipped), e2e:daemon 12 (1 skipped): 2009 passed, 0 failed | – |
| check job | – | `node --test` 286 tests, 285 passed, 0 failed, 1 skipped |
| bell loop | – | 10 runs × 14 tests: 10/10 runs passed, 140 passed, 0 failed |

Every test step passed. The known flake `watch_perf::board_arm_holds_and_item_show_latency` passed in all 4 workspace test steps.

### A3. macOS (cargo, web, embed jobs) and Windows

| # | Job | Command | Exit | Duration | Last lines |
|---|---|---|---|---|---|
| 1 | cargo | `rustup toolchain install` | 1 | 0 s | `1.100.0-aarch64-apple-darwin` installed and active, then `error: rustup is not installed at '<scratch>/cargo-home'` (F1) |
| 2 | cargo | `cargo deny --version` (install-action equivalent) | 0 | 0 s | `cargo-deny 0.20.2` |
| 3 | cargo | `cargo fmt --all --check` | 0 | 2 s | (no output) |
| 4 | cargo | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 18 s | `Finished` |
| 5 | cargo | same `--all-features` | 0 | 16 s | `Finished` |
| 6 | cargo | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 3 s | `Finished` |
| 7 | cargo | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 1 s | `Finished` |
| 8 | cargo | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 3 s | `Finished` |
| 9-11 | cargo | `cargo build --locked` of `-p pernix-orca --features fake --bin fake-orca`, `-p pernix-store --features fake --bins`, `-p pernix-cli --features fake --bins` | 0 | 2 s, 9 s, 9 s | `Finished` |
| 12 | cargo | `cargo test --workspace --locked --no-fail-fast` | 0 | 735 s | 169 suites, 1824 passed, 0 failed, 5 ignored |
| 13 | cargo | `cargo test --workspace --all-features --locked --no-fail-fast` | 0 | 739 s | 170 suites, 1848 passed, 0 failed, 7 ignored |
| 14 | cargo | `cargo test -p pernix-orca --all-features --locked --no-fail-fast` | 0 | 25 s | 17 suites, 264 passed |
| 15 | cargo | `cargo deny --locked check advisories licenses bans` + both `deny-pure.toml` bans checks | 0 | 1 s | `bans ok` |
| 16 | cargo | `cargo xtask gen-ts && git diff --exit-code web/src/api` + no untracked | 0 | 13 s | clean |
| 17 | web | `cd web && pnpm install --frozen-lockfile` | 0 | 5 s | `Done in 1.9s using pnpm v12.18.0` |
| 18 | web | `git diff --exit-code web/pnpm-lock.yaml` | 1 | 0 s | `'@pnpm/exe.android-arm64': 12.18.0` and similar entries (F2) |
| 19 | web | `git checkout -- web/pnpm-lock.yaml` (scratch clone only) | 0 | 0 s | (no output) |
| 20 | web | `pnpm run typecheck` | 0 | 2 s | `$ tsc` |
| 21 | web | `pnpm run lint` | 0 | 1 s | `Checked 512 files in 120ms. No fixes applied.` |
| 22 | web | `pnpm test` | 0 | 3 s | 80 files, 1177 tests passed |
| 23 | web | `pnpm run build` | 0 | 2 s | entry 40 041 B (budget 40 960), total 115 148 B |
| 24 | web | `pnpm run e2e:install` | 0 | 14 s | headless shell v1254 and FFmpeg 1013 downloaded to the scratch cache |
| 25 | web | `pnpm run e2e` | 0 | 107 s | 820 passed, 78 skipped (1.8 m) |
| 26 | embed | `rustup toolchain install` | 1 | 0 s | as 1 (F1) |
| 27 | embed | `pnpm --dir web install --frozen-lockfile` | 0 | 0 s | `Lockfile is up to date` |
| 28-29 | embed | lockfile diff, restore | 1, 0 | 0 s | as 18-19 (F2) |
| 30 | embed | `pnpm --dir web run build` | 0 | 1 s | same sizes as 23 |
| 31 | embed | `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host` | 0 | 10 s | `Finished` |
| 32-34 | embed | `pernix` bin, `fake-orca`, `fake-gh` builds | 0 | 4 s, 0 s, 0 s | `Finished` |
| 35 | embed | `pnpm --dir web run e2e:install` | 0 | 1 s | already installed |
| 36 | embed | `PERNIX_WEB_HOST=$CARGO_TARGET_DIR/debug/examples/web_host PERNIX_CLI=$CARGO_TARGET_DIR/debug/pernix pnpm --dir web run e2e:daemon` | 0 | 4 s | 12 passed, 1 skipped (3.7 s) |
| 37 | embed | `git status --porcelain` empty | 1 | 0 s | ` M web/pnpm-lock.yaml` (F2) |
| 38 | Windows | `cargo clippy --keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 17 s | `Finished` |
| 39 | Windows | same `--all-features` | 0 | 16 s | `Finished` |

Windows is cross-clippy only, because there is no Windows host. Windows tests, web and embed were not run.

### A4. Linux (`ubuntu:24.04`, non-root; check and cargo jobs, cargo steps with `CARGO_BUILD_JOBS=2`)

Setup as root: `apt-get install build-essential curl git xz-utils ca-certificates` and `useradd -m -u 1001 ci`, rc 0. Setup as `ci`: bundle clone at the sha, node v22.18.0, rustup `--default-toolchain none`, then `rustup toolchain install` in the repo (1.100.0) and cargo-deny 0.20.2, all rc 0. A final version probe ran outside the repo, where there is no default toolchain, so `rustc` and `cargo` printed rc 1 there with no effect. Their versions come from steps 6-7.

| # | Job | Command | Exit | Duration | Last lines |
|---|---|---|---|---|---|
| 0 | check | `apt-get install -y jq` (root, no sudo in the image) | 0 | 2 s | jq 1.7 |
| 1 | check | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | 0 | 39 s | 286 tests, 285 pass, 0 fail, 1 skipped |
| 2 | check | `node scripts/build.mjs --check` | 0 | 0 s | `clean (1 owned plugin(s), 17 generated file(s))` |
| 3 | check | `sh scripts/install.sh --check-tools` | 0 | 0 s | `agy: not found` |
| 4-5 | check | `sh -n scripts/install.sh`, `sh -n src/pernix/bin/pernix-bootstrap` | 0 | 0 s | (no output) |
| 6 | cargo | `rustup toolchain install` | 0 | 1 s | `checking for self-update` |
| 7 | cargo | `cargo deny --version` | 0 | 0 s | `cargo-deny 0.20.2` |
| 8 | cargo | `cargo fmt --all --check` | 0 | 2 s | (no output) |
| 9-13 | cargo | the five clippy steps of section A3 #4-#8 | 0 | 39 s, 28 s, 3 s, 1 s, 3 s | `Finished` |
| 14-16 | cargo | fake builds | 0 | 1 s, 11 s, 12 s | `Finished` |
| 17 | cargo | `cargo test --workspace --locked --no-fail-fast` | 0 | 767 s | 169 suites, 1825 passed, 0 failed, 4 ignored |
| 18 | cargo | `cargo test --workspace --all-features --locked --no-fail-fast` | 0 | 803 s | 170 suites, 1849 passed, 0 failed, 6 ignored |
| 19 | cargo | `cargo test -p pernix-orca --all-features --locked --no-fail-fast` | 0 | 26 s | 17 suites, 265 passed |
| 20 | cargo | `cargo deny` (3 checks) | 0 | 2 s | `bans ok` |
| 21 | cargo | `cargo xtask gen-ts` diff | 0 | 17 s | clean |
| 22 | cargo | `git status --porcelain` empty | 0 | 0 s | clean |
| 23-32 | bell | `cargo test -p pernix-daemon --test bell --locked`, 10 times in isolation | 0 ×10 | 32 s (first, includes build), then 11-12 s each | `14 passed; 0 failed; 0 ignored` each time (10/10) |

### A5. Power and sleep per job

| Job | Start (+0200) | End (+0200) | Wall | Sum of steps | `pmset -g batt` start → end | Sleep count |
|---|---|---|---|---|---|---|
| macOS cargo | 23:23:37 | 23:49:55 | 1578 s | 1576 s | AC, 55% not charging → same | 373 → 373 |
| macOS web | 23:49:57 | 23:52:13 | 136 s | 134 s | AC, 55% → 55% | 373 → 373 |
| macOS embed | 23:52:15 | 23:52:37 | 22 s | 20 s | AC, 55% → 55% | 373 → 373 |
| Windows cross-clippy | 23:52:40 | 23:53:14 | 34 s | 33 s | AC, 55% → 55% | 373 → 373 |
| Linux check | 23:54:21 | 23:55:04 | 43 s | 39 s + apt jq 2 s | AC, 55% → 55% | 373 → 373 |
| Linux cargo | 23:55:06 | 00:23:44 | 1718 s | 1716 s | AC, 55% → 55% | 373 → 373 |
| Linux bell loop | 00:23:46 | 00:26:00 | 134 s | 132 s | AC, 55% → 55% | 373 → 373 |

The Mac stayed on AC (`Now drawing from 'AC Power'`, 55%, not charging) throughout. The sleep count did not change, so no job overlapped a sleep.

### A6. Findings

- **F1. Environment.** With a scratch `CARGO_HOME`, macOS `rustup toolchain install` exits 1. It reports the `rust-toolchain.toml` toolchain as installed and active, then fails its own self-install check at `$CARGO_HOME`. The same step exits 0 on Linux, where rustup lives in the default `CARGO_HOME`. This is unchanged from the previous run.
- **F2. Launcher artifact, not code.** Every pnpm call in `web/` goes through the 11.3.0 launcher's self-switch, which adds `@pnpm/exe@12.18.0` entries to `web/pnpm-lock.yaml`. That makes the lockfile diffs (#18, #28) and the final `git status` (#37) fail. Spec-engine section 9.6 records the same broken 12.18.0 binary and the restored lockfile. The lockfile was restored in the scratch clone only, and the branch's `web/pnpm-lock.yaml` is untouched. Install itself passed with `--frozen-lockfile` and no registry access. This is unchanged from the previous run.
- **F3. Resolved at this head.** The Linux `bell.rs` flake from the previous run (section A7) did not reproduce after `e7844ef`. `crates/pernix-daemon/tests/bell.rs` passed in both Linux workspace test steps and in 10 of 10 isolated runs (140 of 140 tests), and in both macOS workspace test steps. No base comparison was needed, because no step failed in a way the branch could cause.

### A7. Previous run (`e6da5d4`, recorded in `6a72dfd`)

Same method and order, at scratch root `/tmp/pxwd`. macOS: 356 suites, 3934 passed, 0 failed, 12 ignored. Web 2009 passed. F1 and F2 as above. Linux: 356 suites, 3936 passed, **1 failed**, 10 ignored. Check job 285 passed. **F3:** in Linux `cargo test --workspace`, `pernix-daemon --test bell` `ignored_cycle_replays_on_next_drain` panicked at `bell.rs:108` (`settle`: `no send 1: []`). It passed in the `--all-features` step and on macOS. Five isolated Linux reruns failed 4 times and passed once, each time in a different test (`ui_merge_ci_system_events_ring`, `doorbell_marks_nothing_delivered`, `fold_panic_waits_for_rering`, `command_returns_before_send`), while macOS passed 5 of 5. The cause was the real-time settle window on the linuxkit VM. `bell.rs` is new on this branch, so no comparison at base `edb09c5` was possible. `e7844ef` fixed the bell lane's lost wake after an early empty job and made the tests deterministic. A first run at a 120-byte scratch root hit `SUN_LEN` socket-path failures (environment) and was superseded.
