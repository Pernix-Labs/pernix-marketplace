# Local CI evidence: project-store at 17eb284

Commit `17eb2841fe971abfa64c6c0d327ac9c45d00dd79` (spec branch head, base origin/main `ef2bf47`, main has not moved), run 2026-11-29 01:52-02:59 local. Nothing pushed, no GitHub job triggered, no PR created, no repo file changed except this record (uncommitted).

## Result

Every job passes. One environment failure in the first macOS run, caused by this run's own deviation from the Method, not by the code: `cargo test --workspace --locked` and `cargo test --workspace --all-features --locked` (steps 08 and 09) failed on the first run and on the rerun with the same 3 tests in `crates/pernix-cli/tests/migrate.rs` (`cli_never_writes_pernix_dir`, `project_parts_against_older_daemon_write_nothing`, `sources_untouched`), each `bind stub: Error { kind: InvalidInput, message: "path must be shorter than SUN_LEN" }`. That run set `TMPDIR=<S>/tmp`, which the precedent Method does not set, so the test's Unix socket path under the temp dir passed the 104-byte `sun_path` limit. Classification: environment (run setup), not flake, not real. Both steps were run a third time with the precedent env (no `TMPDIR`, steps 08m and 09m) and passed. The Linux leg (short `/tmp`) passed the same tests on the first run. The known flake `web/e2e/drag.spec.ts:581` did not fail.

| Job | Leg | Steps | Result | Totals |
|---|---|---|---|---|
| cargo | macos-15 | 11 (+2 failed runs, +2 reruns) | pass (steps 08, 09 after the TMPDIR fix) | cargo test: workspace 2072 passed / 0 failed / 5 ignored (180 suites); workspace all-features 2098 / 0 / 7 (181); pernix-orca all-features 264 / 0 / 0 (17). Sum 4434 passed, 0 failed, 12 ignored. The failed runs stopped at `pernix-cli --test migrate` with 326 / 3 / 3 (18 suites) each |
| web | macos-15 | 7 | pass | vitest 86 files, 1341 passed. Playwright e2e 1140 passed, 86 skipped, 0 failed |
| embed | macos-15 | 9 | pass | Playwright e2e:daemon 12 passed, 1 skipped, 0 failed |
| windows cross-clippy | macOS host | 2 | pass | `--target x86_64-pc-windows-msvc`, with and without `--all-features`. Windows is cross-clippy only, no Windows tests ran |
| check | ubuntu-24.04 | 6 | pass | node --test: 453 tests, 452 pass, 0 fail, 1 skipped, 0 cancelled (includes "manuals emitted for claude, opencode and agy") |
| cargo | ubuntu-24.04 | 11 (+1 setup) | pass | cargo test: workspace 2073 / 0 / 4 (180); all-features 2099 / 0 / 6 (181); pernix-orca 265 / 0 / 0 (17). Sum 4437 passed, 0 failed, 10 ignored |

Service tripwire `crates/pernix-svc/tests/tripwire.rs`: 4 passed (`not_live`, `select_refuses_without_fake`, `workflows_never_build_live_tests`, `executor_is_only_spawner`) in each passing cargo test workspace run (macOS 08m, 09m, Linux 44, 45). The failed runs 08, 08-r, 09, 09-r stopped at `pernix-cli` before `pernix-svc`, so the tripwire did not run in them.

## Tool versions

| Tool | macOS | Linux container |
|---|---|---|
| rustc | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (0ef1bc386 2026-11-09) |
| cargo | 1.100.0 (3acc79c0c 2026-11-05) | 1.100.0 (3acc79c0c 2026-11-05) |
| cargo-deny | 0.20.2 (preinstalled, `~/.cargo/bin/cargo-deny`) | 0.20.2 (`cargo install --locked` in the container) |
| node | v22.18.0 (= `web/.nvmrc` 22.18.0 = check job 22.18.0) | v22.18.0 (nodejs.org linux-arm64 tarball, SHASUMS256 verified) |
| pnpm | 12.18.0 (`packageManager` pin) | not used (web/embed not in Linux scope) |
| Playwright | 1.65.0, chromium headless shell 1254 | not used |
| jq | | 1.7 |
| rustup | | 1.29.3 |
| Docker image | | `ubuntu:24.04` `sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289` (local, `--pull never`), arm64, Docker 29.9.2 |

## Method

- **Source.** `S=$(mktemp -d)`, `git clone --no-local` of the worktree into `<S>/src`, `checkout` of the sha, `status --porcelain` empty. The Linux copy was a second clone at the same sha (origin removed), porcelain empty, copied in with `docker cp` and `chown -R ci:ci`.
- **macOS.** Steps of jobs cargo, web and embed (macos-15 leg), then Windows cross-clippy, in order, each under `timeout -k 30 <n>` and `bash --noprofile --norc -eo pipefail -c`, the whole run under `caffeinate -i -s` and `env -i` with `HOME=<S>/home`, `PATH=<S>/bin:~/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin`, `RUSTUP_HOME=~/.rustup` (read-only use, `rustup toolchain install` reported the existing 1.100.0), `CARGO_HOME=<S>/cargo-home`, `CARGO_TARGET_DIR=<S>/target-mac`, `XDG_*` and pnpm store/cache/state dirs (`npm_config_store_dir`, `npm_config_cache_dir`, `npm_config_state_dir`) under `<S>`, `PLAYWRIGHT_BROWSERS_PATH=<S>/ms-playwright`, `CI=true`, `EXE=` (empty). Steps 01-29 also had `TMPDIR=<S>/tmp` (see Deviations). `<S>/bin/node` was a symlink to the nvm node v22.18.0. `command -v` was empty for orca, gh, claude, agy, opencode and pernix before step 1. cargo-deny: the preinstalled `~/.cargo/bin/cargo-deny` 0.20.2, nothing installed. A step that failed was rerun once (tag `-r`).
- **pnpm.** `<S>/bin/pnpm` runs `<S>/bin/node ~/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs`, read-only. Before first use: the dir and `pnpm.mjs` are not symlinks, `pnpm.mjs` is 3808 bytes. sha256 before (01:52), after the macOS run (02:06) and after the last pnpm use (02:58) were identical: `pnpm.mjs` `00a71c6390b24fe710a6ef4cb2947bb3eb0148697e6d2cd58dd2a05e32d23666`, `pnpm-native` `eff3e14790ea5d22613f1d87d02ce944c6e6ca75c9191480e9ca29bfceebc6bd`, `~/.cache/node/corepack` file list `693b1675bfb9c7ea7cde3a1065b7c07fa7f5628026edda6e3d219ba798cbb0d5` (`find ~/.cache/node/corepack -type f -exec shasum -a 256 {} + | sort | shasum -a 256`, the precedent's method, same value as the precedent). No corepack, npm or npx command.
- **Playwright.** `web/scripts/e2e.mjs` puts the browsers in `web/.cache/ms-playwright` inside the clean clone (inside `<S>`). Headless only. `~/Library/Caches`: 36 files newer than the run start at the end, none matching playwright, pnpm, node, cargo, rust, chrom, corepack, npm or pernix (they belong to other apps such as Apple services, GitKraken and CloudKit). `~/Library/Caches/ms-playwright` has no newer file.
- **Embed adaptation.** `<S>/src/target` was a symlink to `<S>/target-mac`, so the `e2e:daemon` step ran unchanged. It is the only `git status --porcelain` entry after the macOS run (`?? target`).
- **Windows.** Cross-clippy only, the brief's commands (no `--keep-going`). Target `x86_64-pc-windows-msvc` was already installed. Nothing installed with rustup.
- **Linux.** Run after the macOS run ended. `docker info` succeeded (29.9.2, aarch64), Docker Desktop was already running and was not started. One `ubuntu:24.04` container, `docker run -d --pull never` with no `-e`, `-v`, socket or credentials. Setup as container root: `apt-get update`, `apt-get install build-essential curl git pkg-config ca-certificates xz-utils`, user `ci` (uid 1001). As `ci`: node 22.18.0 tarball into `~/node` (`sha256sum -c` against SHASUMS256.txt: OK), rustup 1.29.3 (`--default-toolchain none --profile minimal`), then `rustup toolchain install` as the cargo job step per `rust-toolchain.toml`. Steps ran with `docker exec -u ci -w /home/ci/src` under `env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true`, with `timeout -k 30 <n>` and `bash --noprofile --norc -eo pipefail -c` inside the container. Check step 30 `sudo apt-get install -y jq` ran as `apt-get install -y jq` as container root (no sudo in the image).
- **Power and disk.** AC attached, 55 %, not charging at every job start and end (01:52 to 02:58). Free disk at job starts 102 GiB down to 89 GiB, 58 GiB at the Linux end.
- **Cleanup.** Container `pernix-ci-tmp47O3NxIT7e` removed with `docker rm -f` at 02:59 (`docker ps -a` shows none). No volume created (`docker volume ls` count 90 before and after). `<S>` deleted at 02:59 (`ls` reports No such file or directory).
- **Deviations.** (1) Steps 01-29 ran with `TMPDIR=<S>/tmp`, not in the precedent. It broke steps 08 and 09 (socket path over `SUN_LEN`). Steps 08m and 09m reran them without `TMPDIR` (Rust then uses `/tmp`, the precedent behavior). The other macOS steps passed with it. (2) Windows cross-clippy without `--keep-going`, per the brief.

## Steps

Step tags in run order. `-r` is the one rerun of a failed step. `08m`, `09m` are the reruns without `TMPDIR`.

#### 01. cargo/macos-15

- command: `rustup toolchain install`
- exit: 0, duration: 0 s (01:52:59 to 01:52:59)

```text
$ rustup toolchain install
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '/private<S>/src/rust-toolchain.toml'
```

#### 02. cargo/macos-15

- command: `cargo fmt --all --check`
- exit: 0, duration: 2 s (01:52:59 to 01:53:01)

```text
$ cargo fmt --all --check
```

#### 03. cargo/macos-15

- command: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- exit: 0, duration: 19 s (01:53:01 to 01:53:20)

```text
    Checking pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 19.43s
```

#### 04. cargo/macos-15

- command: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 17 s (01:53:20 to 01:53:37)

```text
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.19s
```

#### 05. cargo/macos-15

- command: `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 2 s (01:53:37 to 01:53:39)

```text
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (/private<S>/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.64s
```

#### 06. cargo/macos-15

- command: `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- exit: 0, duration: 1 s (01:53:39 to 01:53:40)

```text
$ cargo clippy -p pernix-orca --lib --locked -- -D warnings
    Checking pernix-orca v0.0.1 (/private<S>/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.35s
```

#### 07. cargo/macos-15

- command: `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- exit: 0, duration: 3 s (01:53:40 to 01:53:43)

```text
   Compiling pernix-svc v0.0.1 (/private<S>/src/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.54s
```

#### 08. cargo/macos-15

- command: `cargo test --workspace --locked`
- exit: 101, duration: 149 s (01:53:43 to 01:56:12)

```text
    cli_never_writes_pernix_dir
    project_parts_against_older_daemon_write_nothing
    sources_untouched
test result: FAILED. 34 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.38s
error: test failed, to rerun pass `-p pernix-cli --test migrate`
```

#### 08-r. cargo/macos-15

- command: `cargo test --workspace --locked`
- exit: 101, duration: 106 s (01:56:12 to 01:57:58)

```text
    cli_never_writes_pernix_dir
    project_parts_against_older_daemon_write_nothing
    sources_untouched
test result: FAILED. 34 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.84s
error: test failed, to rerun pass `-p pernix-cli --test migrate`
```

#### 09. cargo/macos-15

- command: `cargo test --workspace --all-features --locked`
- exit: 101, duration: 149 s (01:57:58 to 02:00:27)

```text
    cli_never_writes_pernix_dir
    project_parts_against_older_daemon_write_nothing
    sources_untouched
test result: FAILED. 34 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.58s
error: test failed, to rerun pass `-p pernix-cli --test migrate`
```

#### 09-r. cargo/macos-15

- command: `cargo test --workspace --all-features --locked`
- exit: 101, duration: 106 s (02:00:27 to 02:02:13)

```text
    cli_never_writes_pernix_dir
    project_parts_against_older_daemon_write_nothing
    sources_untouched
test result: FAILED. 34 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.91s
error: test failed, to rerun pass `-p pernix-cli --test migrate`
```

#### 10. cargo/macos-15

- command: `cargo test -p pernix-orca --all-features --locked`
- exit: 0, duration: 23 s (02:02:13 to 02:02:36)

```text
test fake_cli_copies_bin_and_cfg ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### 11. cargo/macos-15

- command: `set -e ; cargo deny --locked check advisories licenses bans ; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans ; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans`
- exit: 0, duration: 2 s (02:02:36 to 02:02:38)

```text
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
bans ok
```

#### 12. web/macos-15

- command: `pnpm install --frozen-lockfile`
- exit: 0, duration: 7 s (02:02:38 to 02:02:45)

```text
+ preact-render-to-string 6.8.3
+ typescript 7.0.2
+ vite 8.3.8
+ vitest 5.1.0
Done in 7s using pnpm v12.18.0
```

#### 13. web/macos-15

- command: `pnpm run typecheck`
- exit: 0, duration: 1 s (02:02:45 to 02:02:46)

```text
$ pnpm run typecheck
$ tsc
```

#### 14. web/macos-15

- command: `pnpm run lint`
- exit: 0, duration: 2 s (02:02:46 to 02:02:48)

```text
$ pnpm run lint
$ biome check .
Checked 558 files in 123ms. No fixes applied.
```

#### 15. web/macos-15

- command: `pnpm test`
- exit: 0, duration: 3 s (02:02:48 to 02:02:51)

```text
      Tests  1341 passed (1341)
   Start at  02:02:49
   Duration  1.94s (transform 49%, import 25%, tests 24%, worker 2%)
    Isolate  86 workers spawned · ~76ms startup each (spawn + environment, per file)
             at least ~653ms faster with isolate: false — reuses workers across files instead of one per file
```

#### 16. web/macos-15

- command: `pnpm run build`
- exit: 0, duration: 1 s (02:02:51 to 02:02:52)

```text
2680	663	786	assets/SystemPage-DBhHZ7uv.css
2684	946	1117	assets/text-hdaMdxlh.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16202	5869	6426	assets/ThreadsTab-CAqaLLiD.js
3703	1493	1638	assets/upload-CagdCUuC.js
```

#### 17. web/macos-15

- command: `pnpm run e2e:install`
- exit: 0, duration: 14 s (02:02:52 to 02:03:06)

```text
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  80% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.4 MiB
FFmpeg (playwright ffmpeg v1013) downloaded to /private<S>/src/web/.cache/ms-playwright/ffmpeg-1013
```

#### 18. web/macos-15

- command: `pnpm run e2e`
- exit: 0, duration: 133 s (02:03:06 to 02:05:19)

```text
B14 64 KiB doc paint -> visible gutter placed median 2.7 ms (3.0, 3.0, 2.7, 2.6, 2.5)
B14 64 KiB unit buttons in the DOM: 57
·
  86 skipped
  1140 passed (2.2m)
```

#### 19. embed/macos-15

- command: `rustup toolchain install`
- exit: 0, duration: 0 s (02:05:19 to 02:05:19)

```text
$ rustup toolchain install
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '/private<S>/src/rust-toolchain.toml'
```

#### 20. embed/macos-15

- command: `pnpm --dir web install --frozen-lockfile`
- exit: 0, duration: 0 s (02:05:19 to 02:05:19)

```text
$ pnpm --dir web install --frozen-lockfile
✓ Lockfile passes supply-chain policies (verified 2m ago)
Lockfile is up to date, resolution step is skipped
Done in 14ms using pnpm v12.18.0
```

#### 21. embed/macos-15

- command: `pnpm --dir web run build`
- exit: 0, duration: 1 s (02:05:19 to 02:05:20)

```text
2680	663	786	assets/SystemPage-DBhHZ7uv.css
2684	946	1117	assets/text-hdaMdxlh.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16202	5869	6426	assets/ThreadsTab-CAqaLLiD.js
3703	1493	1638	assets/upload-CagdCUuC.js
```

#### 22. embed/macos-15

- command: `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host`
- exit: 0, duration: 8 s (02:05:20 to 02:05:28)

```text
   Compiling pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
   Compiling pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
   Compiling pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 8.13s
```

#### 23. embed/macos-15

- command: `cargo build --locked -p pernix-cli --bin pernix`
- exit: 0, duration: 10 s (02:05:28 to 02:05:38)

```text
   Compiling pernix-model v0.0.1 (/private<S>/src/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (/private<S>/src/crates/pernix-svc)
   Compiling pernix-rules v0.0.1 (/private<S>/src/crates/pernix-rules)
   Compiling pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.66s
```

#### 24. embed/macos-15

- command: `cargo build --locked -p pernix-orca --features fake --bin fake-orca`
- exit: 0, duration: 0 s (02:05:38 to 02:05:38)

```text
$ cargo build --locked -p pernix-orca --features fake --bin fake-orca
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.01s
```

#### 25. embed/macos-15

- command: `cargo build --locked -p pernix-store --features fake --bin fake-gh`
- exit: 0, duration: 7 s (02:05:38 to 02:05:45)

```text
$ cargo build --locked -p pernix-store --features fake --bin fake-gh
   Compiling serde v1.0.229
   Compiling pernix-model v0.0.1 (/private<S>/src/crates/pernix-model)
   Compiling pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 6.96s
```

#### 26. embed/macos-15

- command: `pnpm --dir web run e2e:install`
- exit: 0, duration: 0 s (02:05:45 to 02:05:45)

```text
$ pnpm --dir web run e2e:install
$ node scripts/e2e.mjs install
```

#### 27. embed/macos-15

- command: `PERNIX_WEB_HOST=$PWD/target/debug/examples/web_host$EXE PERNIX_CLI=$PWD/target/debug/pernix$EXE pnpm --dir web run e2e:daemon`
- exit: 0, duration: 4 s (02:05:45 to 02:05:49)

```text
$ node scripts/e2e.mjs --config=playwright.daemon.config.ts
Running 13 tests using 3 workers
···········°·
  1 skipped
  12 passed (3.2s)
```

#### 28. windows/cross-clippy

- command: `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`
- exit: 0, duration: 15 s (02:05:49 to 02:06:04)

```text
    Checking pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.01s
```

#### 29. windows/cross-clippy

- command: `cargo clippy --workspace --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings`
- exit: 0, duration: 16 s (02:06:04 to 02:06:20)

```text
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.45s
```

#### 08m. cargo/macos-15

- command: `cargo test --workspace --locked`
- exit: 0, duration: 758 s (02:06:53 to 02:19:31)

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
```

#### 09m. cargo/macos-15

- command: `cargo test --workspace --all-features --locked`
- exit: 0, duration: 769 s (02:19:31 to 02:32:20)

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

#### 30. check/ubuntu-24.04

- command: `apt-get install -y jq`
- exit: 0, duration: 2 s (02:33:23 to 02:33:25)

```text
Unpacking jq (1.7.1-3ubuntu0.24.04.2) ...
Setting up libonig5:arm64 (6.9.9-1build1) ...
Setting up libjq1:arm64 (1.7.1-3ubuntu0.24.04.2) ...
Setting up jq (1.7.1-3ubuntu0.24.04.2) ...
Processing triggers for libc-bin (2.39-0ubuntu8.12) ...
```

#### 31. check/ubuntu-24.04

- command: `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`
- exit: 0, duration: 42 s (02:33:25 to 02:34:07)

```text
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 42193.657894
```

#### 32. check/ubuntu-24.04

- command: `node scripts/build.mjs --check`
- exit: 0, duration: 1 s (02:34:07 to 02:34:08)

```text
$ node scripts/build.mjs --check
build.mjs --check: clean (1 owned plugin(s), 40 generated file(s))
```

#### 33. check/ubuntu-24.04

- command: `sh scripts/install.sh --check-tools`
- exit: 0, duration: 0 s (02:34:08 to 02:34:08)

```text
$ sh scripts/install.sh --check-tools
tools OK (git, node, jq)
opencode: not found
agy: not found
```

#### 34. check/ubuntu-24.04

- command: `sh -n scripts/install.sh`
- exit: 0, duration: 0 s (02:34:08 to 02:34:08)

```text
$ sh -n scripts/install.sh
```

#### 35. check/ubuntu-24.04

- command: `sh -n src/pernix/bin/pernix-bootstrap`
- exit: 0, duration: 0 s (02:34:08 to 02:34:08)

```text
$ sh -n src/pernix/bin/pernix-bootstrap
```

#### 36. cargo/ubuntu-24.04

- command: `rustup toolchain install`
- exit: 0, duration: 16 s (02:34:08 to 02:34:24)

```text
info: syncing channel updates for 1.100.0-aarch64-unknown-linux-gnu
info: latest update on 2026-11-12 for version 1.100.0 (0ef1bc386 2026-11-09)
info: downloading 5 components
info: the active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been installed
info: it's active because: overridden by '/home/ci/src/rust-toolchain.toml'
```

#### 37. cargo-setup/ubuntu-24.04

- command: `cargo install --locked cargo-deny@0.20.2 --root /home/ci/.cargo`
- exit: 0, duration: 60 s (02:34:24 to 02:35:24)

```text
   Compiling spdx v0.13.4
   Compiling cargo-deny v0.20.2
    Finished `release` profile [optimized] target(s) in 1m 00s
  Installing /home/ci/.cargo/bin/cargo-deny
   Installed package `cargo-deny v0.20.2` (executable `cargo-deny`)
```

#### 38. cargo/ubuntu-24.04

- command: `cargo fmt --all --check`
- exit: 0, duration: 3 s (02:35:24 to 02:35:27)

```text
$ cargo fmt --all --check
```

#### 39. cargo/ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- exit: 0, duration: 17 s (02:35:27 to 02:35:44)

```text
    Checking pernix-store v0.0.1 (/home/ci/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/home/ci/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/home/ci/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/home/ci/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.80s
```

#### 40. cargo/ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 15 s (02:35:44 to 02:35:59)

```text
    Checking pernix-cli v0.0.1 (/home/ci/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/home/ci/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/home/ci/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/home/ci/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.64s
```

#### 41. cargo/ubuntu-24.04

- command: `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 2 s (02:36:00 to 02:36:02)

```text
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (/home/ci/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.34s
```

#### 42. cargo/ubuntu-24.04

- command: `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- exit: 0, duration: 0 s (02:36:02 to 02:36:02)

```text
$ cargo clippy -p pernix-orca --lib --locked -- -D warnings
    Checking pernix-orca v0.0.1 (/home/ci/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.31s
```

#### 43. cargo/ubuntu-24.04

- command: `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- exit: 0, duration: 3 s (02:36:02 to 02:36:05)

```text
   Compiling pernix-svc v0.0.1 (/home/ci/src/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.83s
```

#### 44. cargo/ubuntu-24.04

- command: `cargo test --workspace --locked`
- exit: 0, duration: 675 s (02:36:05 to 02:47:20)

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
```

#### 45. cargo/ubuntu-24.04

- command: `cargo test --workspace --all-features --locked`
- exit: 0, duration: 646 s (02:47:20 to 02:58:06)

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
```

#### 46. cargo/ubuntu-24.04

- command: `cargo test -p pernix-orca --all-features --locked`
- exit: 0, duration: 22 s (02:58:06 to 02:58:28)

```text
test fake_cli_runs_at_once_while_other_threads_fork ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.17s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### 47. cargo/ubuntu-24.04

- command: `set -e ; cargo deny --locked check advisories licenses bans ; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans ; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans`
- exit: 0, duration: 2 s (02:58:28 to 02:58:30)

```text
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
bans ok
```

