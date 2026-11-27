# CI evidence: watch-doorbell (PR #31)

Local runs of `.github/workflows/build.yml` at head `e6da5d44f2d9e17e607b10da106ccb766c93f19f`, 2026-11-27, following `docs/specs/2026-11-27-spec-engine/closeout.md` section 9. GitHub refuses every job for billing. No GitHub job was rerun or triggered, nothing was pushed, and no `gh` call was made.

## 1. Method

- **Checkout.** `git clone --no-local` of the spec worktree into a scratch dir, detached at `e6da5d4`, origin removed. Every run used that clone. None ran in the spec worktree.
- **macOS env.** Started with `env -i` and only these variables: scratch `HOME`, `TMPDIR`, `CARGO_HOME` (holding an APFS clone of the crates registry cache) and `CARGO_TARGET_DIR`, deleted and recreated before run 2. Also `RUSTUP_HOME=$HOME/.rustup` (the real toolchain store, read only) and `GIT_CONFIG_NOSYSTEM=1`. `PATH` was `<scratch>/bin:$HOME/.cargo/bin:<node v22.18.0 bin>:/usr/bin:/bin:/usr/sbin:/sbin`, without `/usr/local/bin` because it holds `orca`. `npm_config_registry=http://127.0.0.1:9/` blocked registry access. The driver then ran explicit `unset` lines for every `ORCA_*` variable present in the parent shell, plus `CLAUDE_CONFIG_DIR`, `SSH_AUTH_SOCK`, `GH_TOKEN` and `GITHUB_TOKEN`. A post-check confirmed none remained and that `command -v` was empty for `orca`, `claude`, `agy` and `opencode`.
- **`uses:` equivalents.** `rustup toolchain install` per `rust-toolchain.toml`. The installed cargo-deny 0.20.2. Node v22.18.0. pnpm 12.18.0 through a `<scratch>/bin/pnpm` wrapper that runs `node $HOME/.cache/node/corepack/v1/pnpm/11.3.0/bin/pnpm.cjs`, which self-switches to 12.18.0 in `web/`. The pnpm store came from an APFS clone of the local store into the scratch HOME.
- **Downloads.** No crate was downloaded (no `Downloaded` line in any cargo log). `pnpm install --frozen-lockfile` succeeded with the registry blocked, so no package came from the registry. `e2e:install` downloaded Chrome Headless Shell 158.0.8127.18 (playwright v1254) and FFmpeg 1013 from the Playwright CDN into `<scratch>/repo/web/.cache/ms-playwright` only, as `web/scripts/e2e.mjs` sets `PLAYWRIGHT_BROWSERS_PATH`. The browser cloned in beforehand was v1248, so it did not match. The e2e runs were headless (`headless: true` in both Playwright configs), and no window opened.
- **Steps.** Every step of the workflow jobs, plus spec-engine's 9.2 additions: fake builds before the tests, `cargo xtask gen-ts` diff, final `git status`. Each step ran under `timeout -k 30 3600`. Cargo test steps added `--no-fail-fast`, as in spec-engine.
- **Order.** macOS cargo, web and embed jobs, then Windows cross-clippy, then Linux, sequentially. No test steps overlapped, and the macOS and Linux runs used separate target dirs.
- **Power.** Every job ran under `caffeinate -i -s` on AC. `pmset -g batt` and the `pmset -g log` sleep count were recorded at each job start and end (section 5).
- **Linux.** `ubuntu:24.04` container `--memory 8319504384` (Docker `MemTotal`, NCPU 10), non-root user `ci` (uid 1001). The repo was copied in as a `git bundle` of the sha with `docker cp`: no bind mount, no host env, credentials, SSH agent or sockets. Network was used only for apt, the node tarball, rustup, the cargo-deny 0.20.2 release tarball and crates. Steps ran as `ci` with `CARGO_TARGET_DIR=/home/ci/target` and `CARGO_BUILD_JOBS=2` for the cargo job. The container was removed with `docker rm -f -v` afterwards. It had no volumes.
- **Run 1 superseded.** The first macOS run used a scratch root under a 120-byte path. 448 tests per workspace test step and `e2e:daemon` failed with `SocketPathTooLong` / `path must be shorter than SUN_LEN` (socket path 177 bytes, max 103). That came from the environment, not the code. Run 2 used the short scratch root `<scratch>` = `/tmp/pxwd` with a fresh target dir and a fresh clone. Run 1's web e2e (820 passed, 78 skipped) and clippy steps matched run 2.

Tools. macOS: macOS 27.2.1 (Darwin 27.2.0 arm64), rustup 1.29.3, rustc 1.100.0 (0ef1bc386 2026-11-09), cargo 1.100.0 (3acc79c0c 2026-11-05), cargo-deny 0.20.2, node v22.18.0, pnpm 12.18.0 (11.3.0 launcher), jq 1.7.1, git 2.54.0, docker client and server 29.9.2. Linux: Ubuntu 24.04.5 LTS aarch64 (linuxkit 7.0.14), rustup 1.29.3, rustc and cargo 1.100.0, cargo-deny 0.20.2, node v22.18.0, jq 1.7.1 (apt), git 2.43.0.

## 2. Totals at `e6da5d4`

| Run | macOS | Linux |
|---|---|---|
| `cargo test --workspace` | 169 suites, 1823 passed, 0 failed, 5 ignored | 169 suites, 1823 passed, **1 failed**, 4 ignored |
| `--all-features` | 170 suites, 1847 passed, 0 failed, 7 ignored | 170 suites, 1848 passed, 0 failed, 6 ignored |
| `-p pernix-orca --all-features` | 17 suites, 264 passed, 0 failed, 0 ignored | 17 suites, 265 passed, 0 failed, 0 ignored |
| **cargo sum** | 356 suites, 3934 passed, 0 failed, 12 ignored | 356 suites, 3936 passed, 1 failed, 10 ignored |
| web | vitest 1177 (80 files), e2e 820 (78 skipped), e2e:daemon 12 (1 skipped): 2009 passed, 0 failed | – |
| check job | – | `node --test` 286 tests, 285 passed, 0 failed, 1 skipped |

The known flake `watch_perf::board_arm_holds_and_item_show_latency` passed in all 6 workspace test steps.

## 3. macOS (cargo, web, embed jobs) and Windows

| # | Job | Command | Exit | Duration | Last lines |
|---|---|---|---|---|---|
| 1 | cargo | `rustup toolchain install` | 1 | 0 s | `1.100.0-aarch64-apple-darwin` installed and active, then `error: rustup is not installed at '<scratch>/cargo-home'` (F1) |
| 2 | cargo | `cargo deny --version` (install-action equivalent) | 0 | 0 s | `cargo-deny 0.20.2` |
| 3 | cargo | `cargo fmt --all --check` | 0 | 2 s | (no output) |
| 4 | cargo | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 17 s | `Finished` |
| 5 | cargo | same `--all-features` | 0 | 17 s | `Finished` |
| 6 | cargo | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 3 s | `Finished` |
| 7 | cargo | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0 s | `Finished` |
| 8 | cargo | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 4 s | `Finished` |
| 9-11 | cargo | `cargo build --locked` of `-p pernix-orca --features fake --bin fake-orca`, `-p pernix-store --features fake --bins`, `-p pernix-cli --features fake --bins` | 0 | 1 s, 9 s, 10 s | `Finished` |
| 12 | cargo | `cargo test --workspace --locked --no-fail-fast` | 0 | 742 s | 169 suites, 1823 passed, 0 failed, 5 ignored |
| 13 | cargo | `cargo test --workspace --all-features --locked --no-fail-fast` | 0 | 750 s | 170 suites, 1847 passed, 0 failed, 7 ignored |
| 14 | cargo | `cargo test -p pernix-orca --all-features --locked --no-fail-fast` | 0 | 23 s | 17 suites, 264 passed |
| 15 | cargo | `cargo deny --locked check advisories licenses bans` + both `deny-pure.toml` bans checks | 0 | 2 s | `bans ok` |
| 16 | cargo | `cargo xtask gen-ts && git diff --exit-code web/src/api` + no untracked | 0 | 13 s | clean |
| 17 | web | `cd web && pnpm install --frozen-lockfile` | 0 | 4 s | `Done in 3.7s using pnpm v12.18.0` |
| 18 | web | `git diff --exit-code web/pnpm-lock.yaml` | 1 | 0 s | `+ '@pnpm/exe@12.18.0'` entries (F2) |
| 19 | web | `git checkout -- web/pnpm-lock.yaml` (scratch clone only) | 0 | 0 s | (no output) |
| 20 | web | `pnpm run typecheck` | 0 | 1 s | `$ tsc` |
| 21 | web | `pnpm run lint` | 0 | 2 s | `Checked 512 files in 111ms. No fixes applied.` |
| 22 | web | `pnpm test` | 0 | 3 s | 80 files, 1177 tests passed |
| 23 | web | `pnpm run build` | 0 | 2 s | entry 40 041 B (budget 40 960), total 115 148 B |
| 24 | web | `pnpm run e2e:install` | 0 | 13 s | headless shell v1254 and FFmpeg 1013 downloaded to the scratch cache |
| 25 | web | `pnpm run e2e` | 0 | 107 s | 820 passed, 78 skipped (1.8 m) |
| 26 | embed | `pnpm --dir web install --frozen-lockfile` | 0 | 1 s | `Lockfile is up to date` |
| 27-28 | embed | lockfile diff, restore | 1, 0 | 0 s | as 18-19 (F2) |
| 29 | embed | `pnpm --dir web run build` | 0 | 1 s | same sizes as 23 |
| 30 | embed | `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host` | 0 | 9 s | `Finished` |
| 31-33 | embed | `pernix` bin, `fake-orca`, `fake-gh` builds | 0 | 4 s, 0 s, 0 s | `Finished` |
| 34 | embed | `pnpm --dir web run e2e:install` | 0 | 1 s | already installed |
| 35 | embed | `PERNIX_WEB_HOST=$CARGO_TARGET_DIR/debug/examples/web_host PERNIX_CLI=$CARGO_TARGET_DIR/debug/pernix pnpm --dir web run e2e:daemon` | 0 | 4 s | 12 passed, 1 skipped |
| 36 | embed | `git status --porcelain` empty | 1 | 0 s | ` M web/pnpm-lock.yaml` (F2) |
| 37 | Windows | `cargo clippy --keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 16 s | `Finished` |
| 38 | Windows | same `--all-features` | 0 | 17 s | `Finished` |

Windows is cross-clippy only (no Windows host). Windows tests, web and embed were not run.

## 4. Linux (`ubuntu:24.04`, non-root; check and cargo jobs, cargo steps with `CARGO_BUILD_JOBS=2`)

Setup as root: `apt-get install build-essential curl git xz-utils ca-certificates`, `useradd -u 1001 ci` (rc 0). Setup as `ci`: bundle clone at the sha, node v22.18.0, rustup `--default-toolchain none`, then `rustup toolchain install` in the repo (1.100.0), cargo-deny 0.20.2. All rc 0, except a version probe run from `$HOME` outside the repo, which had no default toolchain (rc 1, no effect).

| # | Job | Command | Exit | Duration | Last lines |
|---|---|---|---|---|---|
| 1 | check | `apt-get install -y jq` (root, no sudo in the image) | 0 | – | jq 1.7.1 |
| 2 | check | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | 0 | 40 s | 286 tests, 285 pass, 0 fail, 1 skipped |
| 3 | check | `node scripts/build.mjs --check` | 0 | 0 s | `clean (1 owned plugin(s), 17 generated file(s))` |
| 4 | check | `sh scripts/install.sh --check-tools` | 0 | 0 s | `agy: not found` |
| 5-6 | check | `sh -n scripts/install.sh`, `sh -n src/pernix/bin/pernix-bootstrap` | 0 | 0 s | (no output) |
| 7 | cargo | `rustup toolchain install` | 0 | 0 s | `checking for self-update` |
| 8 | cargo | `cargo deny --version` | 0 | 0 s | `cargo-deny 0.20.2` |
| 9 | cargo | `cargo fmt --all --check` | 0 | 3 s | (no output) |
| 10-14 | cargo | the five clippy steps of section 3 #4-#8 | 0 | 54 s, 29 s, 4 s, 0 s, 3 s | `Finished` |
| 15-17 | cargo | fake builds | 0 | 2 s, 10 s, 12 s | `Finished` |
| 18 | cargo | `cargo test --workspace --locked --no-fail-fast` | **101** | 762 s | 169 suites, 1823 passed, 1 failed, 4 ignored. `pernix-daemon --test bell` `ignored_cycle_replays_on_next_drain` (F3) |
| 19 | cargo | `cargo test --workspace --all-features --locked --no-fail-fast` | 0 | 804 s | 170 suites, 1848 passed, 0 failed, 6 ignored |
| 20 | cargo | `cargo test -p pernix-orca --all-features --locked --no-fail-fast` | 0 | 25 s | 17 suites, 265 passed |
| 21 | cargo | `cargo deny` (3 checks) | 0 | 3 s | `bans ok` |
| 22 | cargo | `cargo xtask gen-ts` diff | 0 | 15 s | clean |
| 23 | cargo | `git status --porcelain` empty | 0 | 0 s | clean |

## 5. Power and sleep per job

| Job | Start (+0200) | End (+0200) | Wall | Sum of steps | `pmset -g batt` start → end | Sleep count |
|---|---|---|---|---|---|---|
| macOS cargo | 20:58:11 | 21:24:46 | 1595 s | 1593 s | AC, 55% not charging → same | 373 → 373 |
| macOS web | 21:24:48 | 21:27:02 | 134 s | 132 s | AC, 55% → 55% | 373 → 373 |
| macOS embed | 21:27:04 | 21:27:26 | 22 s | 20 s | AC, 55% → 55% | 373 → 373 |
| Windows cross-clippy | 21:27:28 | 21:28:03 | 35 s | 33 s | AC, 55% → 55% | 373 → 373 |
| Linux check | 21:29:18 | 21:30:02 | 44 s | 40 s + apt jq | AC, 55% → 55% | 373 → 373 |
| Linux cargo | 21:30:04 | 21:58:52 | 1728 s | 1726 s | AC, 55% → 55% | 373 → 373 |

The Mac stayed on AC (`Now drawing from 'AC Power'`, 55%, not charging) throughout. The sleep count was unchanged, so no job overlapped a sleep.

## 6. Findings

- **F1. Environment.** macOS `rustup toolchain install` exits 1 with a scratch `CARGO_HOME`. The toolchain from `rust-toolchain.toml` is reported installed and active, and rustup then fails its own self-install check at `$CARGO_HOME`. The same step exits 0 on Linux, where rustup lives in the default `CARGO_HOME`.
- **F2. Launcher artifact, not code.** Every pnpm call in `web/` through the 11.3.0 launcher self-switch adds `@pnpm/exe@12.18.0` entries to `web/pnpm-lock.yaml`. This affects the lockfile diffs (#18, #27) and the final `git status` (#36). Spec-engine section 9.6 records the same broken 12.18.0 binary and the restored lockfile. The lockfile was restored in the scratch clone only. The branch's `web/pnpm-lock.yaml` is untouched. Install itself passed with `--frozen-lockfile` and no registry access.
- **F3. Branch-caused flake, Linux only.** `crates/pernix-daemon/tests/bell.rs` is new on this branch. It does not exist at base `edb09c5`, so no base comparison is possible. In Linux step 18, `ignored_cycle_replays_on_next_drain` panicked at `bell.rs:108` (`settle`: `no send 1: []`). It passed in Linux step 19 and in both macOS workspace steps. Five isolated reruns in the same container (`cargo test -p pernix-daemon --test bell --locked`, `CARGO_BUILD_JOBS=2`) failed 4 times and passed once. Each failure hit a different test: `ui_merge_ci_system_events_ring` (`bell.rs:227`, system event not in the drain) 3 times, `doorbell_marks_nothing_delivered`, `fold_panic_waits_for_rering` and `command_returns_before_send` (all `bell.rs:108`, no send within the 4×3 s settle window) once each. Five isolated macOS reruns passed 14/14 each. The test timing in `settle` (`SETTLE` clock advance, then a 3 s real-time wait per attempt) does not hold on the 10-vCPU linuxkit VM. A GitHub ubuntu-24.04 runner may fail the same way. Not fixed, per the task.
- **F4. Environment, superseded.** Run 1's `SUN_LEN` failures (section 1). They disappeared with the short scratch root.
