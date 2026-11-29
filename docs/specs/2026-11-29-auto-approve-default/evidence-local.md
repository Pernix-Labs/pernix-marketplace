# Local CI evidence: auto-approve-default at 0eb04e1

Commit `0eb04e139281fd8e6de66eb5709c8d845fec9bc1` (head of `avataraps/spec-auto-approve-default`), run 2026-11-29 07:17-08:26 local. Nothing pushed, no GitHub job triggered, no repo file changed except this record.

## Result

Of 61 recorded steps, 58 exited 0. The failures were the Linux setup step corepack shim (fixed by the next setup step, see Deviations), the known flake `staging_expiry_23h_kept_25h_expired` in step 49 (rerun once as step 50, green), and `web/e2e/a11y.spec.ts:813` in the Linux web e2e step (step 61). The a11y failure is not a known flake and was not rerun. `web/e2e/drag.spec.ts:581` did not fail.

| Job | Leg | Steps | Result | Totals |
|---|---|---|---|---|
| cargo | macos-15 | 11 | pass | cargo test: workspace 2122 passed / 0 failed / 5 ignored (180 suites); workspace all-features 2148 / 0 / 7 (181); pernix-orca all-features 264 / 0 / 0 (17). Sum 4534 passed, 0 failed, 12 ignored |
| web | macos-15 | 7 | pass | vitest 86 files, 1368 passed. Playwright e2e 1173 passed, 89 skipped, 0 failed |
| embed | macos-15 | 9 | pass | Playwright e2e:daemon 12 passed, 1 skipped, 0 failed |
| windows cross-clippy | macOS host | 2 | pass | `--target x86_64-pc-windows-msvc`, with and without `--all-features`. Windows is cross-clippy only, no Windows tests ran |
| check | ubuntu-24.04 | 6 | pass | node --test: 453 tests, 452 pass, 0 fail, 1 skipped, 0 cancelled (includes "manuals emitted for claude, opencode and agy") |
| cargo | ubuntu-24.04 | 11 (+1 setup, +1 rerun) | pass after known-flake rerun | Step 49 (first run) FAILED on `crates/pernix-daemon/tests/attachments.rs` `staging_expiry_23h_kept_25h_expired` ("25 h old upload not swept", line 215), cargo stopped at that binary: 572 / 1 / 2 (47 suites). Rerun: workspace 2123 / 0 / 4 (180); all-features 2149 / 0 / 6 (181); pernix-orca 265 / 0 / 0 (17). Sum with the rerun 4537 passed, 0 failed, 10 ignored |
| web | ubuntu-24.04 | 7 (+1 setup) | FAIL | vitest 86 files, 1368 passed. Playwright e2e 1156 passed, 89 skipped, 1 failed, 16 did not run. Failed: `[desktop] e2e/a11y.spec.ts:813` "docs, reports and annotation › no horizontal scroll at 1440, 393 and 320": scrollWidth of `/items/it_5bec000001/docs?doc=design` at 320 was 325 (expected <= 320) |

Service tripwire `crates/pernix-svc/tests/tripwire.rs`: 4 passed (`not_live`, `select_refuses_without_fake`, `workflows_never_build_live_tests`, `executor_is_only_spawner`) in every complete cargo test workspace run on both hosts (steps 8, 9, 50, 51). The failed first run (step 49) stopped before the pernix-svc binaries.

## Tool versions

| Tool | macOS | Linux container |
|---|---|---|
| rustc | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (0ef1bc386 2026-11-09) |
| cargo | 1.100.0 (3acc79c0c 2026-11-05) | 1.100.0 (3acc79c0c 2026-11-05) |
| cargo-deny | 0.20.2 (preinstalled, `~/.cargo/bin/cargo-deny`) | 0.20.2 (`cargo install --locked` in the container) |
| node | v22.18.0 (= `web/.nvmrc` 22.18.0 = check job 22.18.0) | v22.18.0 (nodejs.org linux-arm64 tarball, SHASUMS256 verified) |
| pnpm | 12.18.0 (`packageManager` pin) | 12.18.0 (`packageManager` pin, fetched by corepack in the container) |
| Playwright | 1.65.0, chromium headless shell 1254 | 1.65.0, chromium headless shell 1254 |
| Docker image | | `ubuntu:24.04` `sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289` (local, `--pull never`), arm64, Docker 29.9.2 |

## Method

- **Source.** `S=$(mktemp -d)` with the default TMPDIR, no TMPDIR override. `git clone --no-local` of the worktree into `<S>/src`, `checkout` of the sha, `status --porcelain` empty. The Linux copy was a second clone at the same sha (origin removed), porcelain empty, copied in with `docker cp` and `chown -R ci:ci`.
- **macOS.** Steps of jobs cargo, web and embed (macos-15 leg), then Windows cross-clippy, in order, each under `timeout -k 30 <n>` and `bash --noprofile --norc -eo pipefail -c` (the Actions `shell: bash` form), the whole run under `caffeinate -i -s` and `env -i` with `HOME=<S>/home`, `PATH=<S>/bin:~/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin`, `RUSTUP_HOME=~/.rustup` (read-only use, `rustup toolchain install` reported the existing 1.100.0), `CARGO_HOME=<S>/cargo-home`, `CARGO_TARGET_DIR=<S>/target-mac`, `XDG_*` and pnpm store/cache/state dirs (`npm_config_store_dir`, `npm_config_cache_dir`, `npm_config_state_dir`) under `<S>`, `CI=true`, `EXE=` (empty). `<S>/bin/node` was a symlink to the nvm node v22.18.0. `command -v` was empty for orca, gh, claude, agy, opencode and pernix in the run env before step 1. cargo-deny: the preinstalled `~/.cargo/bin/cargo-deny` 0.20.2, nothing installed.
- **pnpm (host).** `<S>/bin/pnpm` runs `node ~/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs`, read-only. Before first use: the dir, its parents and `pnpm.mjs` are not symlinks, `pnpm.mjs` is 3808 bytes. sha256 before (07:17) and after the last use (08:25) were identical: `pnpm.mjs` `00a71c6390b24fe710a6ef4cb2947bb3eb0148697e6d2cd58dd2a05e32d23666`, `pnpm-native` `eff3e14790ea5d22613f1d87d02ce944c6e6ca75c9191480e9ca29bfceebc6bd`, `~/.cache/node/corepack` file list `693b1675bfb9c7ea7cde3a1065b7c07fa7f5628026edda6e3d219ba798cbb0d5` (`find ~/.cache/node/corepack -type f -exec shasum -a 256 {} + | sort | shasum -a 256`, the precedent method, same value as the precedent). No file under `~/.cache/node/corepack` is newer than the run start. No corepack, npm or npx command on the host.
- **Playwright.** `PLAYWRIGHT_BROWSERS_PATH=<S>/ms-playwright` was set, but `web/scripts/e2e.mjs` overrides it to `web/.cache/ms-playwright` inside the clean clone (inside `<S>`), where the browsers landed on both hosts. Headless only. `~/Library/Caches` has no `ms-playwright`, pnpm, node or cargo file newer than the run start. The 48 newer files there belong to macOS system services (CloudKit, com.apple.*) and a GitKraken CLI session cache, none written by the run.
- **Embed adaptation.** `<S>/src/target` was a symlink to `<S>/target-mac`, so the `e2e:daemon` step ran unchanged. It is the only `git status --porcelain` entry after the macOS run (`?? target`).
- **Windows.** Cross-clippy only. Target `x86_64-pc-windows-msvc` was already installed. Nothing installed with rustup.
- **Linux.** Run after the macOS run ended. `timeout 30 docker info` succeeded (29.9.2). One `ubuntu:24.04` container, `docker run -d --pull never` with no `-e`, `-v`, socket or credentials. Setup as container root: `apt-get update`, `apt-get install build-essential curl git pkg-config ca-certificates xz-utils`, user `ci` (uid 1001). As `ci`: node 22.18.0 tarball into `~/node` (`sha256sum -c` against SHASUMS256.txt: OK), rustup 1.29.3 (`--default-toolchain none --profile minimal`), then `rustup toolchain install` as the cargo job step per `rust-toolchain.toml`. pnpm: `corepack enable` in the container fetched pnpm 12.18.0 for the `packageManager` pin (corepack checks the registry sha512 `9d7882d5…63beb3` of the tarball). Its `bin/pnpm.mjs` sha256 equals the host's `00a71c63…23666`. Steps ran with `docker exec -u ci` under `env -i HOME=/home/ci PATH=/home/ci/bin:/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true COREPACK_ENABLE_DOWNLOAD_PROMPT=0`, with `timeout -k 30 <n>` inside the container. Check step `sudo apt-get install -y jq` ran as `apt-get install -y jq` as container root (no sudo in the image). Playwright apt deps: `node node_modules/@playwright/test/cli.js install-deps chromium` as container root after `e2e:install` (the build.yml comment's `playwright install-deps chromium`). Container removed at the end. `docker volume ls` was identical before and after.
- **Power and disk.** AC attached, 55 %, not charging at every job start and end (07:17 to 08:25). Free disk at job starts 104 GiB down to 59 GiB (container), 104 GiB at the end after cleanup.
- **Cleanup.** `rm -rf <S>` (clones, target dirs, homes, browsers), container removed, no new volume. The shared spec `CARGO_TARGET_DIR` was not used.
- **Deviations.** (1) Setup step 33: node 22.18.0's bundled corepack shim runs `bin/pnpm.cjs`, which pnpm 12.18.0 does not ship (`MODULE_NOT_FOUND`). Step 34 replaced the container shim `/home/ci/bin/pnpm` with the host wrapper form (`exec node ~/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs`) on the corepack-downloaded files, inside the container only. Step 34 ran at 07:50 during the check job, which does not use pnpm. (2) The rerun of step 49 (step 50) ran after the Linux web job, before the container was removed. Its power reading was taken right after it (08:25: AC, 55 %, 59 GiB). (3) The web job ran on Linux for the first time (the precedent left it out of scope), so the a11y failure has no Linux baseline.

## Steps

#### 1. cargo / macos-15

- command: `rustup toolchain install`
- exit: 0, duration: 0 s, start 07:17:30

```text
$ rustup toolchain install
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '/private<S>/src/rust-toolchain.toml'
```

#### 2. cargo / macos-15

- command: `cargo fmt --all --check`
- exit: 0, duration: 2 s, start 07:17:30

```text
$ cargo fmt --all --check
```

#### 3. cargo / macos-15

- command: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- exit: 0, duration: 20 s, start 07:17:32

```text
    Checking pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 19.90s
```

#### 4. cargo / ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 17 s, start 07:17:52

```text
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.01s
```

#### 5. cargo / ubuntu-24.04

- command: `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 2 s, start 07:18:09

```text
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (/private<S>/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.76s
```

#### 6. cargo / macos-15

- command: `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- exit: 0, duration: 1 s, start 07:18:11

```text
$ cargo clippy -p pernix-orca --lib --locked -- -D warnings
    Checking pernix-orca v0.0.1 (/private<S>/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.37s
```

#### 7. cargo / macos-15

- command: `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- exit: 0, duration: 3 s, start 07:18:12

```text
   Compiling pernix-svc v0.0.1 (/private<S>/src/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.49s
```

#### 8. cargo / macos-15

- command: `cargo test --workspace --locked`
- exit: 0, duration: 780 s, start 07:18:15

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

#### 9. cargo / macos-15

- command: `cargo test --workspace --all-features --locked`
- exit: 0, duration: 787 s, start 07:31:15

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

#### 10. cargo / macos-15

- command: `cargo test -p pernix-orca --all-features --locked`
- exit: 0, duration: 24 s, start 07:44:22

```text
test fake_cli_copies_bin_and_cfg ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### 11. cargo / macos-15

- command: `cargo deny --locked check advisories licenses bans ; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans ; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans`
- exit: 0, duration: 2 s, start 07:44:46

```text
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
bans ok
```

#### 12. web / macos-15

- command: `pnpm install --frozen-lockfile`
- exit: 0, duration: 7 s, start 07:44:48

```text
+ preact-render-to-string 6.8.3
+ typescript 7.0.2
+ vite 8.3.8
+ vitest 5.1.0
Done in 7.2s using pnpm v12.18.0
```

#### 13. web / macos-15

- command: `pnpm run typecheck`
- exit: 0, duration: 1 s, start 07:44:55

```text
$ pnpm run typecheck
$ tsc
```

#### 14. web / macos-15

- command: `pnpm run lint`
- exit: 0, duration: 2 s, start 07:44:56

```text
$ pnpm run lint
$ biome check .
Checked 561 files in 135ms. No fixes applied.
```

#### 15. web / macos-15

- command: `pnpm test`
- exit: 0, duration: 3 s, start 07:44:58

```text
      Tests  1368 passed (1368)
   Start at  07:44:59
   Duration  2.01s (transform 50%, import 24%, tests 23%, worker 2%)
    Isolate  86 workers spawned · ~76ms startup each (spawn + environment, per file)
             at least ~647ms faster with isolate: false — reuses workers across files instead of one per file
```

#### 16. web / macos-15

- command: `pnpm run build`
- exit: 0, duration: 1 s, start 07:45:01

```text
2680	663	786	assets/SystemPage-DBhHZ7uv.css
2684	948	1117	assets/text-DoONdwsA.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16202	5860	6425	assets/ThreadsTab-Qk4jw3B5.js
3703	1498	1633	assets/upload-fI1uRij9.js
```

#### 17. web / macos-15

- command: `pnpm run e2e:install`
- exit: 0, duration: 14 s, start 07:45:02

```text
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  81% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.4 MiB
FFmpeg (playwright ffmpeg v1013) downloaded to /private<S>/src/web/.cache/ms-playwright/ffmpeg-1013
```

#### 18. web / macos-15

- command: `pnpm run e2e`
- exit: 0, duration: 137 s, start 07:45:16

```text
B14 64 KiB doc paint -> visible gutter placed median 3.2 ms (5.6, 3.2, 3.0, 3.2, 3.1)
B14 64 KiB unit buttons in the DOM: 57
·
  89 skipped
  1173 passed (2.3m)
```

#### 19. embed / macos-15

- command: `rustup toolchain install`
- exit: 0, duration: 0 s, start 07:47:34

```text
$ rustup toolchain install
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '/private<S>/src/rust-toolchain.toml'
```

#### 20. embed / macos-15

- command: `pnpm --dir web install --frozen-lockfile`
- exit: 0, duration: 0 s, start 07:47:34

```text
$ pnpm --dir web install --frozen-lockfile
✓ Lockfile passes supply-chain policies (verified 2m ago)
Lockfile is up to date, resolution step is skipped
Done in 11ms using pnpm v12.18.0
```

#### 21. embed / macos-15

- command: `pnpm --dir web run build`
- exit: 0, duration: 1 s, start 07:47:34

```text
2680	663	786	assets/SystemPage-DBhHZ7uv.css
2684	948	1117	assets/text-DoONdwsA.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16202	5860	6425	assets/ThreadsTab-Qk4jw3B5.js
3703	1498	1633	assets/upload-fI1uRij9.js
```

#### 22. embed / macos-15

- command: `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host`
- exit: 0, duration: 8 s, start 07:47:35

```text
   Compiling pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
   Compiling pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
   Compiling pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 8.43s
```

#### 23. embed / macos-15

- command: `cargo build --locked -p pernix-cli --bin pernix`
- exit: 0, duration: 10 s, start 07:47:43

```text
   Compiling pernix-model v0.0.1 (/private<S>/src/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (/private<S>/src/crates/pernix-svc)
   Compiling pernix-rules v0.0.1 (/private<S>/src/crates/pernix-rules)
   Compiling pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.05s
```

#### 24. embed / macos-15

- command: `cargo build --locked -p pernix-orca --features fake --bin fake-orca`
- exit: 0, duration: 0 s, start 07:47:53

```text
$ cargo build --locked -p pernix-orca --features fake --bin fake-orca
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.02s
```

#### 25. embed / macos-15

- command: `cargo build --locked -p pernix-store --features fake --bin fake-gh`
- exit: 0, duration: 7 s, start 07:47:53

```text
$ cargo build --locked -p pernix-store --features fake --bin fake-gh
   Compiling serde v1.0.229
   Compiling pernix-model v0.0.1 (/private<S>/src/crates/pernix-model)
   Compiling pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.11s
```

#### 26. embed / macos-15

- command: `pnpm --dir web run e2e:install`
- exit: 0, duration: 1 s, start 07:48:00

```text
$ pnpm --dir web run e2e:install
$ node scripts/e2e.mjs install
```

#### 27. embed / macos-15

- command: `PERNIX_WEB_HOST=$PWD/target/debug/examples/web_host$EXE PERNIX_CLI=$PWD/target/debug/pernix$EXE pnpm --dir web run e2e:daemon`
- exit: 0, duration: 4 s, start 07:48:01

```text
$ node scripts/e2e.mjs --config=playwright.daemon.config.ts
Running 13 tests using 3 workers
···········°·
  1 skipped
  12 passed (3.3s)
```

#### 28. windows / cross-clippy

- command: `cargo clippy --keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`
- exit: 0, duration: 16 s, start 07:48:05

```text
    Checking pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.88s
```

#### 29. windows / cross-clippy

- command: `cargo clippy --keep-going --workspace --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings`
- exit: 0, duration: 15 s, start 07:48:21

```text
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.34s
```

#### 30. setup / ubuntu-24.04

- command: `apt-get update -q && apt-get install -y -q build-essential curl git pkg-config ca-certificates xz-utils && useradd -m -u 1001 ci`
- exit: 0, duration: 24 s, start 07:49:12

```text
Setting up libgd3:arm64 (2.3.3-9ubuntu5) ...
Setting up libc-devtools (2.39-0ubuntu8.12) ...
Setting up libheif-plugin-aomdec:arm64 (1.17.6-1ubuntu4.10) ...
Setting up libheif-plugin-aomenc:arm64 (1.17.6-1ubuntu4.10) ...
Processing triggers for libc-bin (2.39-0ubuntu8.12) ...
```

#### 31. setup / ubuntu-24.04

- command: `cd /home/ci && curl -fsSLO https://nodejs.org/dist/v22.18.0/node-v22.18.0-linux-arm64.tar.xz && curl -fsSLO https://nodejs.org/dist/v22.18.0/SHASUMS256.txt && grep ' node-v22.18.0-linux-arm64.tar.xz$' SHASUMS256.txt | sha256sum -c - && tar -xJf node-v22.18.0-linux-arm64.tar.xz && mv node-v22.18.0-linux-arm64 node && rm node-v22.18.0-linux-arm64.tar.xz && node --version`
- exit: 0, duration: 5 s, start 07:49:38

```text
$ cd /home/ci && curl -fsSLO https://nodejs.org/dist/v22.18.0/node-v22.18.0-linux-arm64.tar.xz && curl -fsSLO https://nodejs.org/dist/v22.18.0/SHASUMS256.txt && grep ' node-v22.18.0-linux-arm64.tar.xz$' SHASUMS256.txt | sha256sum -c - && tar -xJf node-v22.18.0-linux-arm64.tar.xz && mv node-v22.18.0-linux-arm64 node && rm node-v22.18.0-linux-arm64.tar.xz && node --version
node-v22.18.0-linux-arm64.tar.xz: OK
v22.18.0
```

#### 32. setup / ubuntu-24.04

- command: `curl -fsSL https://sh.rustup.rs -o rustup-init.sh && sh rustup-init.sh -y --default-toolchain none --profile minimal --no-modify-path && rustup --version`
- exit: 0, duration: 3 s, start 07:49:43

```text
cargo:rerun-if-env-changed=CFLAGS_aarch64-unknown-linux-gnu
CFLAGS_aarch64-unknown-linux-gnu = None
rustup 1.29.3 (edbc831ce 2026-11-02)
info: This is the version for the rustup toolchain manager, not the rustc compiler.
info: no `rustc` is currently active
```

#### 33. setup / ubuntu-24.04

- command: `mkdir -p /home/ci/bin && corepack enable --install-directory /home/ci/bin pnpm && pnpm --version`
- exit: 1, duration: 0 s, start 07:49:46

```text
    at process.processTicksAndRejections (node:internal/process/task_queues:89:21) {
  code: 'MODULE_NOT_FOUND',
  requireStack: []
}
Node.js v22.18.0
```

#### 34. setup / ubuntu-24.04

- command: `pnpm wrapper on corepack-downloaded pnpm.mjs`
- exit: 0, duration: 3 s, start 07:50:06

```text
' > /home/ci/bin/pnpm && chmod +x /home/ci/bin/pnpm && cd /home/ci/src/web && pnpm --version
#!/bin/sh
exec node /home/ci/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs "$@"
Downloading the pnpm 12.18.0 binary for linux-arm64...
12.18.0
```

#### 35. check / ubuntu-24.04

- command: `apt-get install -y jq`
- exit: 0, duration: 2 s, start 07:49:46

```text
Unpacking jq (1.7.1-3ubuntu0.24.04.2) ...
Setting up libonig5:arm64 (6.9.9-1build1) ...
Setting up libjq1:arm64 (1.7.1-3ubuntu0.24.04.2) ...
Setting up jq (1.7.1-3ubuntu0.24.04.2) ...
Processing triggers for libc-bin (2.39-0ubuntu8.12) ...
```

#### 36. check / ubuntu-24.04

- command: `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`
- exit: 0, duration: 43 s, start 07:49:48

```text
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 42374.416228
```

#### 37. check / ubuntu-24.04

- command: `node scripts/build.mjs --check`
- exit: 0, duration: 0 s, start 07:50:31

```text
$ node scripts/build.mjs --check
build.mjs --check: clean (1 owned plugin(s), 40 generated file(s))
```

#### 38. check / ubuntu-24.04

- command: `sh scripts/install.sh --check-tools`
- exit: 0, duration: 0 s, start 07:50:31

```text
$ sh scripts/install.sh --check-tools
tools OK (git, node, jq)
opencode: not found
agy: not found
```

#### 39. check / ubuntu-24.04

- command: `sh -n scripts/install.sh`
- exit: 0, duration: 0 s, start 07:50:31

```text
$ sh -n scripts/install.sh
```

#### 40. check / ubuntu-24.04

- command: `sh -n src/pernix/bin/pernix-bootstrap`
- exit: 0, duration: 0 s, start 07:50:31

```text
$ sh -n src/pernix/bin/pernix-bootstrap
```

#### 41. cargo / ubuntu-24.04

- command: `rustup toolchain install`
- exit: 0, duration: 16 s, start 07:50:31

```text
info: syncing channel updates for 1.100.0-aarch64-unknown-linux-gnu
info: latest update on 2026-11-12 for version 1.100.0 (0ef1bc386 2026-11-09)
info: downloading 5 components
info: the active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been installed
info: it's active because: overridden by '/home/ci/src/rust-toolchain.toml'
```

#### 42. cargo-setup / ubuntu-24.04

- command: `cargo install --locked cargo-deny@0.20.2 --root /home/ci/.cargo`
- exit: 0, duration: 62 s, start 07:50:47

```text
   Compiling spdx v0.13.4
   Compiling cargo-deny v0.20.2
    Finished `release` profile [optimized] target(s) in 1m 02s
  Installing /home/ci/.cargo/bin/cargo-deny
   Installed package `cargo-deny v0.20.2` (executable `cargo-deny`)
```

#### 43. cargo / ubuntu-24.04

- command: `cargo fmt --all --check`
- exit: 0, duration: 3 s, start 07:51:49

```text
$ cargo fmt --all --check
```

#### 44. cargo / ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- exit: 0, duration: 17 s, start 07:51:52

```text
    Checking pernix-store v0.0.1 (/home/ci/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/home/ci/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/home/ci/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/home/ci/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.14s
```

#### 45. cargo / ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 15 s, start 07:52:09

```text
    Checking pernix-cli v0.0.1 (/home/ci/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/home/ci/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/home/ci/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/home/ci/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.80s
```

#### 46. cargo / ubuntu-24.04

- command: `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 2 s, start 07:52:24

```text
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (/home/ci/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.35s
```

#### 47. cargo / ubuntu-24.04

- command: `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- exit: 0, duration: 1 s, start 07:52:26

```text
$ cargo clippy -p pernix-orca --lib --locked -- -D warnings
    Checking pernix-orca v0.0.1 (/home/ci/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.36s
```

#### 48. cargo / ubuntu-24.04

- command: `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- exit: 0, duration: 3 s, start 07:52:27

```text
   Compiling pernix-svc v0.0.1 (/home/ci/src/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.78s
```

#### 49. cargo / ubuntu-24.04

- command: `cargo test --workspace --locked`
- exit: 101, duration: 435 s, start 07:52:30

```text
thread 'staging_expiry_23h_kept_25h_expired' panicked at crates/pernix-daemon/tests/attachments.rs:215:5:
25 h old upload not swept
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
failures:
    staging_expiry_23h_kept_25h_expired
test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.80s
error: test failed, to rerun pass `-p pernix-daemon --test attachments`
```

#### 50. cargo / ubuntu-24.04 (rerun of step 49, known flake)

- command: `cargo test --workspace --locked`
- exit: 0, duration: 628 s, start 08:14:59

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
```

#### 51. cargo / ubuntu-24.04

- command: `cargo test --workspace --all-features --locked`
- exit: 0, duration: 721 s, start 07:59:45

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
```

#### 52. cargo / ubuntu-24.04

- command: `cargo test -p pernix-orca --all-features --locked`
- exit: 0, duration: 21 s, start 08:11:46

```text
test fake_cli_runs_at_once_while_other_threads_fork ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.23s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### 53. cargo / ubuntu-24.04

- command: `cargo deny --locked check advisories licenses bans ; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans ; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans`
- exit: 0, duration: 2 s, start 08:12:07

```text
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
bans ok
```

#### 54. web / ubuntu-24.04

- command: `pnpm install --frozen-lockfile`
- exit: 0, duration: 7 s, start 08:12:09

```text
+ preact-render-to-string 6.8.3
+ typescript 7.0.2
+ vite 8.3.8
+ vitest 5.1.0
Done in 7.2s using pnpm v12.18.0
```

#### 55. web / ubuntu-24.04

- command: `pnpm run typecheck`
- exit: 0, duration: 1 s, start 08:12:16

```text
$ pnpm run typecheck
$ tsc
```

#### 56. web / ubuntu-24.04

- command: `pnpm run lint`
- exit: 0, duration: 1 s, start 08:12:17

```text
$ pnpm run lint
$ biome check .
Checked 561 files in 149ms. No fixes applied.
```

#### 57. web / ubuntu-24.04

- command: `pnpm test`
- exit: 0, duration: 3 s, start 08:12:18

```text
      Tests  1368 passed (1368)
   Start at  06:12:18
   Duration  2.93s (transform 60%, import 20%, tests 18%, worker 2%)
    Isolate  86 workers spawned · ~84ms startup each (spawn + environment, per file)
             at least ~718ms faster with isolate: false — reuses workers across files instead of one per file
```

#### 58. web / ubuntu-24.04

- command: `pnpm run build`
- exit: 0, duration: 1 s, start 08:12:21

```text
2680	663	786	assets/SystemPage-DBhHZ7uv.css
2684	948	1117	assets/text-DoONdwsA.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16202	5860	6425	assets/ThreadsTab-Qk4jw3B5.js
3703	1498	1633	assets/upload-fI1uRij9.js
```

#### 59. web / ubuntu-24.04

- command: `pnpm run e2e:install`
- exit: 0, duration: 17 s, start 08:12:22

```text
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 1.9 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  80% of 1.9 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 1.9 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.9 MiB
FFmpeg (playwright ffmpeg v1013) downloaded to /home/ci/src/web/.cache/ms-playwright/ffmpeg-1013
```

#### 60. web-setup / ubuntu-24.04

- command: `node node_modules/@playwright/test/cli.js install-deps chromium`
- exit: 0, duration: 18 s, start 08:12:40

```text
Setting up libgl1:arm64 (1.7.0-1build1) ...
Setting up x11-xkb-utils (7.7+8build2) ...
Setting up xserver-common (2:21.1.12-1ubuntu1.9) ...
Setting up xvfb (2:21.1.12-1ubuntu1.9) ...
Processing triggers for libc-bin (2.39-0ubuntu8.12) ...
```

#### 61. web / ubuntu-24.04

- command: `pnpm run e2e`
- exit: 1, duration: 105 s, start 08:12:59

```text
    [desktop] › e2e/a11y.spec.ts:813:3 › docs, reports and annotation › no horizontal scroll at 1440, 393 and 320
  89 skipped
  16 did not run
  1156 passed (1.7m)
[ELIFECYCLE] Command failed with exit code 1.
```


## Linux a11y.spec.ts:813 baseline

Question: is the step 61 failure of `[desktop] e2e/a11y.spec.ts:813` pre-existing on base `7a300eb3d4fdd67ab222799ffa36d0fb5bc3f088`? Run 2026-11-29 08:29-08:34 local.

**Conclusion: pre-existing on base: yes.** Base and head fail identically in 3 of 3 runs each, scrollWidth 325 at 320 on `/items/it_5bec000001/docs?doc=design`. The overflow is the doc header (DocHead) of the Docs page, not the annotation view.

Correction to the failure description: the failing path is the Docs view (`DOCS`, waits for `.px-docs__body h1`). The annotation view (`DESIGN` = `/items/it_5bec000001/attachments/at_00000d0002`, `.px-note`) has scrollWidth 320 at 320 on both commits.

### Method

- Power and disk: AC attached, 55 %, not charging at start and end. Free disk 104 GiB at start, 101 GiB at end. `timeout 30 docker info`: 29.9.2, linux aarch64.
- Source: `S=$(mktemp -d)`, `git clone --no-local` of the worktree into `<S>/base` and `<S>/head`, `checkout` of each sha, origin removed, `status --porcelain` empty for both. Copied in with `docker cp`, `chown -R ci:ci /home/ci`.
- Container: one `docker run -d --pull never ubuntu:24.04 sleep infinity` (image `sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289`, arm64), no `-e`, `-v`, socket or credentials. Root setup as in the Linux method above: `apt-get install build-essential curl git pkg-config ca-certificates xz-utils`, `useradd -m -u 1001 ci`.
- As `ci`: node 22.18.0 linux-arm64 tarball (`sha256sum -c` against SHASUMS256.txt: OK). pnpm: `corepack enable --install-directory /home/ci/bin pnpm && pnpm --version` exited 1 (`MODULE_NOT_FOUND`, as step 33), then the step 34 wrapper `/home/ci/bin/pnpm` = `exec node /home/ci/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs "$@"`, `pnpm --version` 12.18.0, `pnpm.mjs` sha256 `00a71c63…23666` (same as the host and step 34).
- Every web command: `docker exec -u ci -w /home/ci/<base|head>/web` with `env -i HOME=/home/ci PATH=/home/ci/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CI=true COREPACK_ENABLE_DOWNLOAD_PROMPT=0 timeout -k 30 240 bash --noprofile --norc -eo pipefail -c '<cmd>'`.
- Playwright apt deps: `node node_modules/@playwright/test/cli.js install-deps chromium` as container root after `e2e:install`, exit 0.
- Filter form: `pnpm run e2e e2e/a11y.spec.ts:813` (runs the test in the `desktop` and `mobile` projects).
- Deviation: a first set of 3 runs per commit had no `pnpm run build`, so the fake served no `web/dist` and every test failed at `page.goto` with `net::ERR_EMPTY_RESPONSE` (both projects, exit 1). Those 6 runs are invalid and not counted. `pnpm run build` (exit 0 on both, as web job step 58) was added before the counted runs below.

### Setup exit codes

| Command | base | head |
|---|---|---|
| `pnpm install --frozen-lockfile` | 0 | 0 |
| `pnpm run e2e:install` | 0 | 0 |
| `install-deps chromium` (root, once) | 0 | (shared) |
| `pnpm run build` | 0 | 0 |

### Runs

| Commit | Run | Exit | desktop | mobile | scrollWidth at 320, Docs view |
|---|---|---|---|---|---|
| base 7a300eb | 1 | 1 | fail | pass | 325 |
| base 7a300eb | 2 | 1 | fail | pass | 325 |
| base 7a300eb | 3 | 1 | fail | pass | 325 |
| head 0eb04e1 | 1 | 1 | fail | pass | 325 |
| head 0eb04e1 | 2 | 1 | fail | pass | 325 |
| head 0eb04e1 | 3 | 1 | fail | pass | 325 |

Same output on all 6 runs:

```text
  1) [desktop] › e2e/a11y.spec.ts:813:3 › docs, reports and annotation › no horizontal scroll at 1440, 393 and 320
    Error: scrollWidth of /items/it_5bec000001/docs?doc=design at 320
    Expected: <= 320
    Received:    325
    > 825 |         expect(scroll, `scrollWidth of ${path} at ${width}`).toBeLessThanOrEqual(inner);
  1 failed
  1 passed
```

### Overflowing elements at 320

Throwaway `web/e2e/probe.spec.ts`, copied into the container clones only (not committed): same session and views as the test, viewport 320x900, `page.evaluate` lists every element with `getBoundingClientRect().right > innerWidth`. Run with `pnpm run e2e e2e/probe.spec.ts --project=desktop`, exit 0 on both. Base and head output is identical.

| View | scrollWidth | Elements past 320 (tag.class, right px, text start) |
|---|---|---|
| Docs `/items/it_5bec000001/docs?doc=design` | 325 | `a.px-tabs__tab` 392.6 "Reports3" (+ its `span.px-tabs__label`, `span.px-tabs__count`); `a.px-docswitch__tab` 373.6 "TTasks"; `div.px-dochead__text` 324.6 "DesignPending reviewSubmitted · 10d ago · waits for you"; `h2.px-dochead__title` 324.6 "DesignPending review"; `p.px-dochead__record` 324.6 "Submitted · 10d ago · waits for you"; `div.px-dochead__actions` 324.6 "Request changesApprove"; `button.px-btn.px-btn--primary.px-btn--touch` 324.6 "Approve" |
| Reports `/items/it_5bec000001/reports?report=at_00000f0001` | 320 | `a.px-tabs__tab` 392.6 "Reports3" (+ label, count) |
| Annotation `/items/it_5bec000001/attachments/at_00000d0002` | 320 | `a.px-tabs__tab` 392.6 "Reports3" (+ label, count) |

The item tabs and doc switcher pass 320 on every view without raising scrollWidth, so their own scrollers contain them. The 325 comes from the DocHead block (`.px-dochead__text` and `.px-dochead__actions`, width 291.6, right edge 324.6), present only on the Docs view.

### Tool versions

node v22.18.0, pnpm 12.18.0, Playwright 1.65.0 with `chromium_headless_shell-1254` (in `web/.cache/ms-playwright` of each clone), Docker 29.9.2, `ubuntu:24.04` arm64 as above.

### Cleanup

Container removed (`docker rm -f`). `docker volume ls -q | shasum -a 256` identical before and after (`5d9449dd…cb909`). `rm -rf <S>`.
