# Local CI evidence: auto-merge-default at 7123bc2

Commit `7123bc2e8ed6dfc0b369d2c503c18b39596459e4` (spec branch head, includes origin/main `795abc2`, so the check job ran `tests/unit/pernix-manuals.test.mjs` against this CLI), run 2026-11-28 18:13-19:10 local. Nothing pushed, no GitHub job triggered, no repo file changed except this record (uncommitted).

## Result

All 47 recorded steps exited 0 on the first run. No rerun was needed. The known flake `web/e2e/drag.spec.ts:581` did not fail.

| Job | Leg | Steps | Result | Totals |
|---|---|---|---|---|
| cargo | macos-15 | 11 | pass | cargo test: workspace 1973 passed / 0 failed / 5 ignored (175 suites); workspace all-features 1997 / 0 / 7 (176); pernix-orca all-features 264 / 0 / 0 (17). Sum 4234 passed, 0 failed, 12 ignored |
| web | macos-15 | 7 | pass | vitest 86 files, 1340 passed. Playwright e2e 1140 passed, 86 skipped, 0 failed |
| embed | macos-15 | 9 | pass | Playwright e2e:daemon 12 passed, 1 skipped, 0 failed |
| windows cross-clippy | macOS host | 2 | pass | `--target x86_64-pc-windows-msvc`, with and without `--all-features`. Windows is cross-clippy only, no Windows tests ran |
| check | ubuntu-24.04 | 6 | pass | node --test: 453 tests, 452 pass, 0 fail, 1 skipped, 0 cancelled (includes "manuals emitted for claude, opencode and agy") |
| cargo | ubuntu-24.04 | 11 (+1 setup) | pass | cargo test: workspace 1974 / 0 / 4 (175); all-features 1998 / 0 / 6 (176); pernix-orca 265 / 0 / 0 (17). Sum 4237 passed, 0 failed, 10 ignored |

Service tripwire `crates/pernix-svc/tests/tripwire.rs`: 4 passed (`not_live`, `select_refuses_without_fake`, `workflows_never_build_live_tests`, `executor_is_only_spawner`) in every cargo test workspace run on both hosts.

## Tool versions

| Tool | macOS | Linux container |
|---|---|---|
| rustc | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (0ef1bc386 2026-11-09) |
| cargo | 1.100.0 (3acc79c0c 2026-11-05) | 1.100.0 (3acc79c0c 2026-11-05) |
| cargo-deny | 0.20.2 (preinstalled, `~/.cargo/bin/cargo-deny`) | 0.20.2 (`cargo install --locked` in the container) |
| node | v22.18.0 (= `web/.nvmrc` 22.18.0 = check job 22.18.0) | v22.18.0 (nodejs.org linux-arm64 tarball, SHASUMS256 verified) |
| pnpm | 12.18.0 (`packageManager` pin) | not used (web/embed not in Linux scope) |
| Playwright | 1.65.0, chromium headless shell 1254 | not used |
| Docker image | | `ubuntu:24.04` `sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289` (local, `--pull never`), arm64, Docker 29.9.2 |

## Method

- **Source.** `S=$(mktemp -d)`, `git clone --no-local` of the worktree into `<S>/src`, `checkout` of the sha, `status --porcelain` empty. The Linux copy was a second clone at the same sha (origin removed), porcelain empty, copied in with `docker cp` and `chown -R ci:ci`.
- **macOS.** Steps of jobs cargo, web and embed (macos-15 leg), then Windows cross-clippy, in order, each under `timeout -k 30 <n>` and `bash --noprofile --norc -eo pipefail -c` (the Actions `shell: bash` form), the whole run under `caffeinate -i -s` and `env -i` with `HOME=<S>/home`, `PATH=<S>/bin:~/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin`, `RUSTUP_HOME=~/.rustup` (read-only use, `rustup toolchain install` reported the existing 1.100.0), `CARGO_HOME=<S>/cargo-home`, `CARGO_TARGET_DIR=<S>/target-mac`, `XDG_*` and pnpm store/cache/state dirs (`npm_config_store_dir`, `npm_config_cache_dir`, `npm_config_state_dir`) under `<S>`, `CI=true`, `EXE=` (empty). `<S>/bin/node` was a symlink to the nvm node v22.18.0. `command -v` was empty for orca, gh, claude, agy, opencode and pernix before step 1. cargo-deny: the preinstalled `~/.cargo/bin/cargo-deny` 0.20.2, nothing installed.
- **pnpm.** O1. `<S>/bin/pnpm` runs `node ~/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs`, read-only. Before first use: the dir and `pnpm.mjs` are not symlinks, `pnpm.mjs` is 3808 bytes. sha256 before (18:13), after the macOS run and again after the last pnpm use (19:10) were identical: `pnpm.mjs` `00a71c6390b24fe710a6ef4cb2947bb3eb0148697e6d2cd58dd2a05e32d23666`, `pnpm-native` `eff3e14790ea5d22613f1d87d02ce944c6e6ca75c9191480e9ca29bfceebc6bd`, `~/.cache/node/corepack` file list `693b1675bfb9c7ea7cde3a1065b7c07fa7f5628026edda6e3d219ba798cbb0d5`. The list hash is `find ~/.cache/node/corepack -type f -exec shasum -a 256 {} + | sort | shasum -a 256` (path and content of every file). It differs from the precedent value because the precedent's method is not recorded. Before and after equality is the check. No corepack, npm or npx command.
- **Playwright.** `PLAYWRIGHT_BROWSERS_PATH=<S>/ms-playwright` was set, but `web/scripts/e2e.mjs` overrides it to `web/.cache/ms-playwright` inside the clean clone (inside `<S>`), where the browsers landed. `~/Library/Caches/ms-playwright` has no file newer than the run start. Headless only.
- **Embed adaptation.** `<S>/src/target` was a symlink to `<S>/target-mac`, so the `e2e:daemon` step ran unchanged. It is the only `git status --porcelain` entry after the macOS run (`?? target`).
- **Windows.** Cross-clippy only, the precedent's commands. Target `x86_64-pc-windows-msvc` was already installed. Nothing installed with rustup.
- **Linux.** Run after the macOS run ended. `docker info` succeeded (29.9.2). One `ubuntu:24.04` container, `docker run -d --pull never` with no `-e`, `-v`, socket or credentials. Setup as container root: `apt-get update`, `apt-get install build-essential curl git pkg-config ca-certificates xz-utils`, user `ci` (uid 1001). As `ci`: node 22.18.0 tarball into `~/node` (`sha256sum -c` against SHASUMS256.txt: OK), rustup 1.29.3 (`--default-toolchain none --profile minimal`), then `rustup toolchain install` as the cargo job step per `rust-toolchain.toml`. Steps ran with `docker exec -u ci` under `env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true`, with `timeout -k 30 <n>` inside the container. Check step 1 `sudo apt-get install -y jq` ran as `apt-get install -y jq` as container root (no sudo in the image). Container removed at the end, no volume created (the image declares none, and no volume in `docker volume ls` is newer than 2026-11-21).
- **Power and disk.** AC attached, 55 %, not charging at every job start and end (18:13 to 19:10). Free disk at job starts 103 GiB down to 91 GiB, 61 GiB at the end.
- **Deviations.** None from the precedent beyond the recorded list-hash method.

## Steps

#### 1. cargo / macos-15

- command: `rustup toolchain install`
- exit: 0, duration: 0 s

```text
$ rustup toolchain install
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '/private<S>/src/rust-toolchain.toml'
```

#### 2. cargo / macos-15

- command: `cargo fmt --all --check`
- exit: 0, duration: 2 s

```text
$ cargo fmt --all --check
```

#### 3. cargo / macos-15

- command: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- exit: 0, duration: 19 s

```text
    Checking pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 19.59s
```

#### 4. cargo / macos-15

- command: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 18 s

```text
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.87s
```

#### 5. cargo / macos-15

- command: `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 2 s

```text
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (/private<S>/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.85s
```

#### 6. cargo / macos-15

- command: `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- exit: 0, duration: 1 s

```text
$ cargo clippy -p pernix-orca --lib --locked -- -D warnings
    Checking pernix-orca v0.0.1 (/private<S>/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.34s
```

#### 7. cargo / macos-15

- command: `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- exit: 0, duration: 4 s

```text
   Compiling pernix-svc v0.0.1 (/private<S>/src/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.80s
```

#### 8. cargo / macos-15

- command: `cargo test --workspace --locked`
- exit: 0, duration: 766 s

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

#### 9. cargo / macos-15

- command: `cargo test --workspace --all-features --locked`
- exit: 0, duration: 774 s

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

#### 10. cargo / macos-15

- command: `cargo test -p pernix-orca --all-features --locked`
- exit: 0, duration: 24 s

```text
test fake_cli_copies_bin_and_cfg ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### 11. cargo / macos-15

- command: `set -e ; cargo deny --locked check advisories licenses bans ; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans ; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans`
- exit: 0, duration: 2 s

```text
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
bans ok
```

#### 12. web / macos-15

- command: `pnpm install --frozen-lockfile`
- exit: 0, duration: 12 s

```text
+ preact-render-to-string 6.8.3
+ typescript 7.0.2
+ vite 8.3.8
+ vitest 5.1.0
Done in 11s using pnpm v12.18.0
```

#### 13. web / macos-15

- command: `pnpm run typecheck`
- exit: 0, duration: 1 s

```text
$ pnpm run typecheck
$ tsc
```

#### 14. web / macos-15

- command: `pnpm run lint`
- exit: 0, duration: 1 s

```text
$ pnpm run lint
$ biome check .
Checked 550 files in 128ms. No fixes applied.
```

#### 15. web / macos-15

- command: `pnpm test`
- exit: 0, duration: 3 s

```text
      Tests  1340 passed (1340)
   Start at  18:40:41
   Duration  1.97s (transform 50%, import 24%, tests 23%, worker 2%)
    Isolate  86 workers spawned · ~76ms startup each (spawn + environment, per file)
             at least ~654ms faster with isolate: false — reuses workers across files instead of one per file
```

#### 16. web / macos-15

- command: `pnpm run build`
- exit: 0, duration: 2 s

```text
9676	3333	3717	assets/SystemPage-v5h1HJcb.js
2684	946	1117	assets/text-BJfeNW3K.js
16202	5858	6425	assets/ThreadsTab-B1Gh-lTD.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
3703	1490	1632	assets/upload-CJ8DO_Eu.js
```

#### 17. web / macos-15

- command: `pnpm run e2e:install`
- exit: 0, duration: 17 s

```text
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  81% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.4 MiB
FFmpeg (playwright ffmpeg v1013) downloaded to /private<S>/src/web/.cache/ms-playwright/ffmpeg-1013
```

#### 18. web / macos-15

- command: `pnpm run e2e`
- exit: 0, duration: 135 s

```text
B14 64 KiB doc paint -> visible gutter placed median 3.0 ms (2.9, 5.3, 3.0, 3.1, 2.8)
B14 64 KiB unit buttons in the DOM: 57
·
  86 skipped
  1140 passed (2.2m)
```

#### 19. embed / macos-15

- command: `rustup toolchain install`
- exit: 0, duration: 0 s

```text
$ rustup toolchain install
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '/private<S>/src/rust-toolchain.toml'
```

#### 20. embed / macos-15

- command: `pnpm --dir web install --frozen-lockfile`
- exit: 0, duration: 0 s

```text
$ pnpm --dir web install --frozen-lockfile
✓ Lockfile passes supply-chain policies (verified 2m ago)
Lockfile is up to date, resolution step is skipped
Done in 11ms using pnpm v12.18.0
```

#### 21. embed / macos-15

- command: `pnpm --dir web run build`
- exit: 0, duration: 1 s

```text
9676	3333	3717	assets/SystemPage-v5h1HJcb.js
2684	946	1117	assets/text-BJfeNW3K.js
16202	5858	6425	assets/ThreadsTab-B1Gh-lTD.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
3703	1490	1632	assets/upload-CJ8DO_Eu.js
```

#### 22. embed / macos-15

- command: `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host`
- exit: 0, duration: 9 s

```text
   Compiling pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
   Compiling pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
   Compiling pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 8.40s
```

#### 23. embed / macos-15

- command: `cargo build --locked -p pernix-cli --bin pernix`
- exit: 0, duration: 9 s

```text
   Compiling pernix-model v0.0.1 (/private<S>/src/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (/private<S>/src/crates/pernix-svc)
   Compiling pernix-rules v0.0.1 (/private<S>/src/crates/pernix-rules)
   Compiling pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.58s
```

#### 24. embed / macos-15

- command: `cargo build --locked -p pernix-orca --features fake --bin fake-orca`
- exit: 0, duration: 0 s

```text
$ cargo build --locked -p pernix-orca --features fake --bin fake-orca
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.01s
```

#### 25. embed / macos-15

- command: `cargo build --locked -p pernix-store --features fake --bin fake-gh`
- exit: 0, duration: 7 s

```text
$ cargo build --locked -p pernix-store --features fake --bin fake-gh
   Compiling serde v1.0.229
   Compiling pernix-model v0.0.1 (/private<S>/src/crates/pernix-model)
   Compiling pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 6.96s
```

#### 26. embed / macos-15

- command: `pnpm --dir web run e2e:install`
- exit: 0, duration: 1 s

```text
$ pnpm --dir web run e2e:install
$ node scripts/e2e.mjs install
```

#### 27. embed / macos-15

- command: `PERNIX_WEB_HOST=$PWD/target/debug/examples/web_host$EXE PERNIX_CLI=$PWD/target/debug/pernix$EXE pnpm --dir web run e2e:daemon`
- exit: 0, duration: 4 s

```text
$ node scripts/e2e.mjs --config=playwright.daemon.config.ts
Running 13 tests using 3 workers
···········°·
  1 skipped
  12 passed (3.8s)
```

#### 28. windows / cross-clippy

- command: `cargo clippy --keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`
- exit: 0, duration: 16 s

```text
    Checking pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.42s
```

#### 29. windows / cross-clippy

- command: `cargo clippy --keep-going --workspace --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings`
- exit: 0, duration: 15 s

```text
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.89s
```

#### 30. check / ubuntu-24.04

- command: `apt-get install -y jq`
- exit: 0, duration: 2 s

```text
Unpacking jq (1.7.1-3ubuntu0.24.04.2) ...
Setting up libonig5:arm64 (6.9.9-1build1) ...
Setting up libjq1:arm64 (1.7.1-3ubuntu0.24.04.2) ...
Setting up jq (1.7.1-3ubuntu0.24.04.2) ...
Processing triggers for libc-bin (2.39-0ubuntu8.12) ...
```

#### 31. check / ubuntu-24.04

- command: `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`
- exit: 0, duration: 43 s

```text
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 42446.575602
```

#### 32. check / ubuntu-24.04

- command: `node scripts/build.mjs --check`
- exit: 0, duration: 0 s

```text
$ node scripts/build.mjs --check
build.mjs --check: clean (1 owned plugin(s), 40 generated file(s))
```

#### 33. check / ubuntu-24.04

- command: `sh scripts/install.sh --check-tools`
- exit: 0, duration: 0 s

```text
$ sh scripts/install.sh --check-tools
tools OK (git, node, jq)
opencode: not found
agy: not found
```

#### 34. check / ubuntu-24.04

- command: `sh -n scripts/install.sh`
- exit: 0, duration: 0 s

```text
$ sh -n scripts/install.sh
```

#### 35. check / ubuntu-24.04

- command: `sh -n src/pernix/bin/pernix-bootstrap`
- exit: 0, duration: 0 s

```text
$ sh -n src/pernix/bin/pernix-bootstrap
```

#### 36. cargo / ubuntu-24.04

- command: `rustup toolchain install`
- exit: 0, duration: 28 s

```text
info: syncing channel updates for 1.100.0-aarch64-unknown-linux-gnu
info: latest update on 2026-11-12 for version 1.100.0 (0ef1bc386 2026-11-09)
info: downloading 5 components
info: the active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been installed
info: it's active because: overridden by '/home/ci/src/rust-toolchain.toml'
```

#### 37. cargo-setup / ubuntu-24.04

- command: `cargo install --locked cargo-deny@0.20.2 --root /home/ci/.cargo`
- exit: 0, duration: 62 s

```text
   Compiling spdx v0.13.4
   Compiling cargo-deny v0.20.2
    Finished `release` profile [optimized] target(s) in 1m 01s
  Installing /home/ci/.cargo/bin/cargo-deny
   Installed package `cargo-deny v0.20.2` (executable `cargo-deny`)
```

#### 38. cargo / ubuntu-24.04

- command: `cargo fmt --all --check`
- exit: 0, duration: 3 s

```text
$ cargo fmt --all --check
```

#### 39. cargo / ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- exit: 0, duration: 16 s

```text
    Checking pernix-store v0.0.1 (/home/ci/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/home/ci/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/home/ci/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/home/ci/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.51s
```

#### 40. cargo / ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 15 s

```text
    Checking pernix-cli v0.0.1 (/home/ci/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/home/ci/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/home/ci/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/home/ci/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.41s
```

#### 41. cargo / ubuntu-24.04

- command: `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 3 s

```text
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (/home/ci/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.38s
```

#### 42. cargo / ubuntu-24.04

- command: `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- exit: 0, duration: 0 s

```text
$ cargo clippy -p pernix-orca --lib --locked -- -D warnings
    Checking pernix-orca v0.0.1 (/home/ci/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.38s
```

#### 43. cargo / ubuntu-24.04

- command: `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- exit: 0, duration: 3 s

```text
   Compiling pernix-svc v0.0.1 (/home/ci/src/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.99s
```

#### 44. cargo / ubuntu-24.04

- command: `cargo test --workspace --locked`
- exit: 0, duration: 670 s

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
```

#### 45. cargo / ubuntu-24.04

- command: `cargo test --workspace --all-features --locked`
- exit: 0, duration: 640 s

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
```

#### 46. cargo / ubuntu-24.04

- command: `cargo test -p pernix-orca --all-features --locked`
- exit: 0, duration: 21 s

```text
test fake_cli_runs_at_once_while_other_threads_fork ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.24s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### 47. cargo / ubuntu-24.04

- command: `set -e ; cargo deny --locked check advisories licenses bans ; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans ; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans`
- exit: 0, duration: 2 s

```text
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
bans ok
```

