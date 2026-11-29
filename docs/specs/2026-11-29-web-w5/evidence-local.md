# Local CI evidence: web-w5 at 1574c40

Commit `1574c40f6ea699bba44bd9af8cb5eb5b885050ec` (head of `avataraps/spec-web-w5`), run 2026-11-29 12:32-13:39 local. Nothing pushed, no GitHub job triggered, no repo file changed except this record.

## Result

Of 66 recorded steps, 65 exited 0. The one non-zero exit is step 32, a recording step outside build.yml: `fc-list` is not installed by the precedent apt set (exit 127, see Deviations). No CI step failed and nothing was rerun. `web/e2e/a11y.spec.ts:815` (the precedent's `:813`, moved two lines) passed on Linux in the full e2e step and alone, with scrollWidth 320 at 320 on the Docs view. `web/e2e/drag.spec.ts:581` passed 50 of 50 on both hosts.

| Job | Leg | Steps | Result | Totals |
|---|---|---|---|---|
| cargo | macos-15 | 11 | pass | cargo test: workspace 2122 passed / 0 failed / 5 ignored (180 suites); workspace all-features 2148 / 0 / 7 (181); pernix-orca all-features 264 / 0 / 0 (17). Sum 4534 passed, 0 failed, 12 ignored |
| web | macos-15 | 7 | pass | vitest 89 files, 1400 passed. Playwright e2e 1372 passed, 94 skipped, 0 failed, 0 flaky |
| embed | macos-15 | 9 | pass | Playwright e2e:daemon 12 passed, 1 skipped, 0 failed |
| windows cross-clippy | macOS host | 2 | pass | `--target x86_64-pc-windows-msvc`, with and without `--all-features`. Windows is cross-clippy only, no Windows tests ran |
| check | ubuntu-24.04 | 6 | pass | node --test: 453 tests, 452 pass, 0 fail, 1 skipped, 0 cancelled (includes "manuals emitted for claude, opencode and agy") |
| cargo | ubuntu-24.04 | 11 (+1 setup) | pass | cargo test: workspace 2123 / 0 / 4 (180); workspace all-features 2149 / 0 / 6 (181); pernix-orca all-features 265 / 0 / 0 (17). Sum 4537 passed, 0 failed, 10 ignored |
| web | ubuntu-24.04 | 7 (+2 setup) | pass | vitest 89 files, 1400 passed. Playwright e2e 1372 passed, 94 skipped, 0 failed, 0 flaky |

Extra evidence (outside build.yml):

| Run | Host | Result |
|---|---|---|
| `pnpm run e2e e2e/drag.spec.ts:581 --repeat-each=50 --project=desktop` | macOS (step 30) | 50 / 50 passed, 0 failed, 0 flaky |
| same | Linux container (step 64) | 50 / 50 passed, 0 failed, 0 flaky |
| `pnpm run e2e e2e/a11y.spec.ts:815` "docs, reports and annotation › no horizontal scroll at 1440, 393 and 320" | Linux container (step 65) | 2 passed (desktop and mobile) |
| throwaway probe, Docs view `/items/it_5bec000001/docs?doc=design` at 320 | Linux container (step 66) | scrollWidth 320, innerWidth 320 (precedent: 325). See DocHead below |

Service tripwire `crates/pernix-svc/tests/tripwire.rs`: 4 passed (`not_live`, `select_refuses_without_fake`, `workflows_never_build_live_tests`, `executor_is_only_spawner`) in every cargo test workspace run on both hosts (steps 8, 9, 51, 52).

## Tool versions

| Tool | macOS | Linux container |
|---|---|---|
| rustc | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (0ef1bc386 2026-11-09) |
| cargo | 1.100.0 (3acc79c0c 2026-11-05) | 1.100.0 (3acc79c0c 2026-11-05) |
| cargo-deny | 0.20.2 (preinstalled, `~/.cargo/bin/cargo-deny`) | 0.20.2 (`cargo install --locked` in the container) |
| node | v22.18.0 (= `web/.nvmrc` 22.18.0 = check job 22.18.0) | v22.18.0 (nodejs.org linux-arm64 tarball, SHASUMS256 verified) |
| pnpm | 12.18.0 (`packageManager` pin) | 12.18.0 (`packageManager` pin, fetched by `corepack install` in the container) |
| Playwright | 1.65.0, chromium headless shell 1254 | 1.65.0, chromium headless shell 1254 |
| rustup | (host install, read-only use) | 1.29.3 (edbc831ce 2026-11-02) |
| Docker image | | `ubuntu:24.04` `sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289` (local, `--pull never`), arm64, Docker 29.9.2 |

## Method

- **Source.** `S=$(mktemp -d)` with the default TMPDIR, no TMPDIR override. `git clone --no-local` of the worktree into `<S>/src` under `env -i HOME=<S>/home PATH=/usr/bin:/bin GIT_CONFIG_NOSYSTEM=1`, `checkout` of the sha, `rev-parse HEAD` = the sha, `status --porcelain` empty. The Linux copy was a second clone at the same sha (origin removed), porcelain empty, copied in with `docker cp` and `chown -R ci:ci /home/ci`.
- **macOS.** Steps of jobs cargo, web and embed (macos-15 leg), then Windows cross-clippy, then the drag repeat, in order, each under `timeout -k 30 <n>` and `bash --noprofile --norc -eo pipefail -c` (the Actions `shell: bash` form), the whole run under `caffeinate -i -s` and `env -i` with `HOME=<S>/home`, `PATH=<S>/bin:~/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin`, `RUSTUP_HOME=~/.rustup` (read-only use, `rustup toolchain install` reported the existing 1.100.0), `CARGO_HOME=<S>/cargo-home`, `CARGO_TARGET_DIR=~/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-web-w5`, `XDG_*` and pnpm store/cache/state dirs (`npm_config_store_dir`, `npm_config_cache_dir`, `npm_config_state_dir`) under `<S>`, `PLAYWRIGHT_BROWSERS_PATH=<S>/ms-playwright`, `CI=true`, `EXE=` (empty). TMPDIR was not set in the run env, as the precedent. `<S>/bin/node` was a symlink to the nvm node v22.18.0. `command -v` was empty for orca, gh, claude, agy, opencode and pernix in the run env before step 1. cargo-deny: the preinstalled `~/.cargo/bin/cargo-deny` 0.20.2, nothing installed.
- **Cargo target dir.** The sanctioned shared dir `~/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-web-w5` did not exist before the run, so it held no stale binaries and no `cargo clean -p` was needed. Created with `mkdir` at 12:32. Neither it nor `.cargo-target` is a symlink. Written only by cargo, used by no other run, removed with `rm -rf` at 13:39.
- **pnpm (host).** `<S>/bin/pnpm` is `#!/bin/sh` + `exec <S>/bin/node ~/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs "$@"` (absolute paths), read-only. Before first use: `~/.cache`, every dir down to `bin`, `pnpm.mjs` and `pnpm-native` are not symlinks, `pnpm.mjs` is 3808 bytes. sha256 before (12:32) and after the last use (13:05) were identical: `pnpm.mjs` `00a71c6390b24fe710a6ef4cb2947bb3eb0148697e6d2cd58dd2a05e32d23666`, `pnpm-native` `eff3e14790ea5d22613f1d87d02ce944c6e6ca75c9191480e9ca29bfceebc6bd`, `~/.cache/node/corepack` file list `693b1675bfb9c7ea7cde3a1065b7c07fa7f5628026edda6e3d219ba798cbb0d5` (`find ~/.cache/node/corepack -type f -exec shasum -a 256 {} + | sort | shasum -a 256`, the precedent method, same values as the precedent). No file under `~/.cache/node/corepack` is newer than the run start. No corepack, npm or npx command on the host.
- **Playwright.** `web/scripts/e2e.mjs` overrides `PLAYWRIGHT_BROWSERS_PATH` to `web/.cache/ms-playwright` inside the clean clone (inside `<S>`), where the browsers landed on both hosts. Headless only. `~/Library/Caches` has no `ms-playwright`, pnpm, node, cargo or rust file newer than the run start. The 78 newer files there belong to macOS system services (CloudKit 39, com.apple.* 33, GeoServices 1, PassKit 1) and a GitKraken CLI session cache (4), none written by the run.
- **Embed adaptation.** `<S>/src/target` was a symlink to the cargo target dir, so the `e2e:daemon` step ran unchanged. It is the only `git status --porcelain` entry after the macOS run (`?? target`).
- **Windows.** Cross-clippy only. Target `x86_64-pc-windows-msvc` was already installed. Nothing installed with rustup.
- **Linux.** Run after the macOS run ended (13:05). `timeout 30 docker info` succeeded (29.9.2, linux aarch64). One `ubuntu:24.04` container, `docker run -d --pull never --name pxci-webw5 ubuntu:24.04 sleep infinity` with no `-e`, `-v`, socket or credentials. Setup as container root: `apt-get update`, `apt-get install build-essential curl git pkg-config ca-certificates xz-utils`, user `ci` (uid 1001). As `ci`: node 22.18.0 tarball into `~/node` (`sha256sum -c` against SHASUMS256.txt: OK), rustup 1.29.3 (`--default-toolchain none --profile minimal`), then `rustup toolchain install` as the cargo job step per `rust-toolchain.toml`. pnpm: `corepack install` in `web/` fetched pnpm 12.18.0 for the `packageManager` pin, then the precedent step 34 wrapper `/home/ci/bin/pnpm` = `exec node /home/ci/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs "$@"`. Its `bin/pnpm.mjs` sha256 equals the host's `00a71c63…23666`. Every `ci` step ran as one `docker exec -u ci -w <dir>` under `env -i HOME=/home/ci PATH=/home/ci/bin:/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true COREPACK_ENABLE_DOWNLOAD_PROMPT=0` with `timeout -k 30 <n> bash --noprofile --norc -eo pipefail -c` inside the container. Root steps ran as `docker exec -u root` under `env -i HOME=/root PATH=/home/ci/node/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin DEBIAN_FRONTEND=noninteractive` with the same timeout and bash form. Check step `sudo apt-get install -y jq` ran as `apt-get install -y jq` as container root (no sudo in the image). Playwright apt deps: `node node_modules/@playwright/test/cli.js install-deps chromium` as container root after `e2e:install` (the build.yml comment's `playwright install-deps chromium`). Container removed at the end. `docker volume ls -q | shasum -a 256` was `5d9449dd…cb909` before and after.
- **Fonts (Linux).** With the precedent apt set only (step 32): font packages `fonts-dejavu-core` 2.37-8, `fonts-dejavu-mono` 2.37-8, `fontconfig-config`, `libfontconfig1`, `libfreetype6`. The `fontconfig` binaries package is not in that set, so `fc-list` and `fc-match` do not exist (exit 127). Font files: the 8 DejaVu files under `/usr/share/fonts/truetype/dejavu` (Sans, Sans-Bold, Serif, Serif-Bold, Sans Mono x4). After `install-deps chromium` (step 62, the state for the e2e and a11y runs): `fontconfig` plus `fonts-freefont-ttf`, `fonts-ipafont-gothic`, `fonts-liberation`, `fonts-noto-color-emoji`, `fonts-tlwg-loma-otf`, `fonts-unifont`, `fonts-wqy-zenhei`, `xfonts-cyrillic`, `xfonts-encodings`, `xfonts-scalable`, `xfonts-utils` were installed, DejaVu still present. `fc-list` lists 58 faces. `fc-match sans-serif` = `DejaVuSans.ttf: "DejaVu Sans" "Book"`. This is the same order as the precedent (its a11y failure also ran after `install-deps`).
- **Power and disk.** AC attached, 55 %, not charging at every job start and end (12:32 to 13:39). Free disk 115 GiB at start, 103 GiB after the macOS run, lowest 69 GiB (container, after step 63), 114 GiB at the end after cleanup. Never under the 8 GiB or 30 % stop line.
- **Cleanup.** Container removed (`docker rm -f pxci-webw5`), no new volume. `rm -rf <S>` (clones, homes, cargo home, pnpm dirs, browsers) and `rm -rf` of the cargo target dir, both checked absent after.
- **Deviations.** (1) Step 32 is a recording step added for the DocHead question, not a build.yml step. It exited 127 because `fc-list` is not installed by the precedent apt set. The fonts were recorded again after `install-deps` (step 62, exit 0) with `|| echo` guards and a font file list. (2) Step 36 used `corepack install` (container only) to fetch pnpm 12.18.0 instead of the precedent's failing `corepack enable` shim (precedent step 33), then the precedent step 34 wrapper unchanged. (3) Root steps ran under `env -i` with `DEBIAN_FRONTEND=noninteractive`. (4) The a11y test moved from line 813 to 815 at this head, so the filter is `e2e/a11y.spec.ts:815`, same test title. (5) Precedent steps 4 and 5 were labeled `ubuntu-24.04` though they ran on macOS. Here they are labeled `macos-15`.

## Steps

#### 1. cargo / macos-15

- command: `rustup toolchain install`
- exit: 0, duration: 0 s, start 12:32:44

```text
$ rustup toolchain install
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '/private<S>/src/rust-toolchain.toml'
```

#### 2. cargo / macos-15

- command: `cargo fmt --all --check`
- exit: 0, duration: 2 s, start 12:32:44

```text
$ cargo fmt --all --check
```

#### 3. cargo / macos-15

- command: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- exit: 0, duration: 20 s, start 12:32:46

```text
    Checking pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 19.18s
```

#### 4. cargo / macos-15

- command: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 16 s, start 12:33:06

```text
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.21s
```

#### 5. cargo / macos-15

- command: `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 3 s, start 12:33:22

```text
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (/private<S>/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.66s
```

#### 6. cargo / macos-15

- command: `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- exit: 0, duration: 0 s, start 12:33:25

```text
$ cargo clippy -p pernix-orca --lib --locked -- -D warnings
    Checking pernix-orca v0.0.1 (/private<S>/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.34s
```

#### 7. cargo / macos-15

- command: `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- exit: 0, duration: 4 s, start 12:33:25

```text
   Compiling pernix-svc v0.0.1 (/private<S>/src/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.10s
```

#### 8. cargo / macos-15

- command: `cargo test --workspace --locked`
- exit: 0, duration: 790 s, start 12:33:30

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

#### 9. cargo / macos-15

- command: `cargo test --workspace --all-features --locked`
- exit: 0, duration: 799 s, start 12:46:40

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

#### 10. cargo / macos-15

- command: `cargo test -p pernix-orca --all-features --locked`
- exit: 0, duration: 25 s, start 12:59:59

```text
test fake_cli_copies_bin_and_cfg ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### 11. cargo / macos-15

- command: `cargo deny --locked check advisories licenses bans ; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans ; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans`
- exit: 0, duration: 2 s, start 13:00:24

```text
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
bans ok
```

#### 12. web / macos-15

- command: `pnpm install --frozen-lockfile`
- exit: 0, duration: 10 s, start 13:00:26

```text
+ preact-render-to-string 6.8.3
+ typescript 7.0.2
+ vite 8.3.8
+ vitest 5.1.0
Done in 9.2s using pnpm v12.18.0
```

#### 13. web / macos-15

- command: `pnpm run typecheck`
- exit: 0, duration: 1 s, start 13:00:36

```text
$ pnpm run typecheck
$ tsc
```

#### 14. web / macos-15

- command: `pnpm run lint`
- exit: 0, duration: 2 s, start 13:00:37

```text
$ pnpm run lint
$ biome check .
Checked 578 files in 137ms. No fixes applied.
```

#### 15. web / macos-15

- command: `pnpm test`
- exit: 0, duration: 4 s, start 13:00:39

```text
      Tests  1400 passed (1400)
   Start at  13:00:41
   Duration  2.00s (transform 48%, import 25%, tests 25%, worker 2%)
    Isolate  89 workers spawned · ~77ms startup each (spawn + environment, per file)
             at least ~681ms faster with isolate: false — reuses workers across files instead of one per file
```

#### 16. web / macos-15

- command: `pnpm run build`
- exit: 0, duration: 2 s, start 13:00:43

```text
2680	661	785	assets/SystemPage-CMkzdG7o.css
2684	947	1116	assets/text-CCi_f9_Q.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16170	5837	6401	assets/ThreadsTab-C8_aSr15.js
3703	1488	1631	assets/upload-DYV6NEdW.js
```

#### 17. web / macos-15

- command: `pnpm run e2e:install`
- exit: 0, duration: 19 s, start 13:00:45

```text
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  81% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.4 MiB
FFmpeg (playwright ffmpeg v1013) downloaded to /private<S>/src/web/.cache/ms-playwright/ffmpeg-1013
```

#### 18. web / macos-15

- command: `pnpm run e2e`
- exit: 0, duration: 166 s, start 13:01:04

```text
B14 64 KiB doc paint -> visible gutter placed median 3.0 ms (3.6, 3.6, 2.9, 3.0, 2.9)
B14 64 KiB unit buttons in the DOM: 57
·
  94 skipped
  1372 passed (2.8m)
```

#### 19. embed / macos-15

- command: `rustup toolchain install`
- exit: 0, duration: 0 s, start 13:03:50

```text
$ rustup toolchain install
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '/private<S>/src/rust-toolchain.toml'
```

#### 20. embed / macos-15

- command: `pnpm --dir web install --frozen-lockfile`
- exit: 0, duration: 0 s, start 13:03:50

```text
$ pnpm --dir web install --frozen-lockfile
✓ Lockfile passes supply-chain policies (verified 3m ago)
Lockfile is up to date, resolution step is skipped
Done in 11ms using pnpm v12.18.0
```

#### 21. embed / macos-15

- command: `pnpm --dir web run build`
- exit: 0, duration: 1 s, start 13:03:50

```text
2680	661	785	assets/SystemPage-CMkzdG7o.css
2684	947	1116	assets/text-CCi_f9_Q.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16170	5837	6401	assets/ThreadsTab-C8_aSr15.js
3703	1488	1631	assets/upload-DYV6NEdW.js
```

#### 22. embed / macos-15

- command: `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host`
- exit: 0, duration: 9 s, start 13:03:51

```text
   Compiling pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
   Compiling pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
   Compiling pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 8.53s
```

#### 23. embed / macos-15

- command: `cargo build --locked -p pernix-cli --bin pernix`
- exit: 0, duration: 10 s, start 13:04:00

```text
   Compiling pernix-model v0.0.1 (/private<S>/src/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (/private<S>/src/crates/pernix-svc)
   Compiling pernix-rules v0.0.1 (/private<S>/src/crates/pernix-rules)
   Compiling pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.92s
```

#### 24. embed / macos-15

- command: `cargo build --locked -p pernix-orca --features fake --bin fake-orca`
- exit: 0, duration: 0 s, start 13:04:10

```text
$ cargo build --locked -p pernix-orca --features fake --bin fake-orca
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.01s
```

#### 25. embed / macos-15

- command: `cargo build --locked -p pernix-store --features fake --bin fake-gh`
- exit: 0, duration: 7 s, start 13:04:10

```text
$ cargo build --locked -p pernix-store --features fake --bin fake-gh
   Compiling serde v1.0.229
   Compiling pernix-model v0.0.1 (/private<S>/src/crates/pernix-model)
   Compiling pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.03s
```

#### 26. embed / macos-15

- command: `pnpm --dir web run e2e:install`
- exit: 0, duration: 0 s, start 13:04:17

```text
$ pnpm --dir web run e2e:install
$ node scripts/e2e.mjs install
```

#### 27. embed / macos-15

- command: `PERNIX_WEB_HOST=$PWD/target/debug/examples/web_host$EXE PERNIX_CLI=$PWD/target/debug/pernix$EXE pnpm --dir web run e2e:daemon`
- exit: 0, duration: 4 s, start 13:04:17

```text
$ node scripts/e2e.mjs --config=playwright.daemon.config.ts
Running 13 tests using 3 workers
···········°·
  1 skipped
  12 passed (3.6s)
```

#### 28. windows / cross-clippy

- command: `cargo clippy --keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`
- exit: 0, duration: 16 s, start 13:04:22

```text
    Checking pernix-store v0.0.1 (/private<S>/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.76s
```

#### 29. windows / cross-clippy

- command: `cargo clippy --keep-going --workspace --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings`
- exit: 0, duration: 16 s, start 13:04:39

```text
    Checking pernix-cli v0.0.1 (/private<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/private<S>/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/private<S>/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/private<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.09s
```

#### 30. extra / macos-15

- command: `pnpm run e2e e2e/drag.spec.ts:581 --repeat-each=50 --project=desktop`
- exit: 0, duration: 12 s, start 13:04:55

```text
$ pnpm run e2e e2e/drag.spec.ts:581 --repeat-each=50 --project=desktop
$ node scripts/e2e.mjs e2e/drag.spec.ts:581 --repeat-each=50 --project=desktop
Running 50 tests using 5 workers
··················································
  50 passed (11.2s)
```

#### 31. setup / ubuntu-24.04

- command: `apt-get update -q && apt-get install -y -q build-essential curl git pkg-config ca-certificates xz-utils && useradd -m -u 1001 ci`
- exit: 0, duration: 29 s, start 13:05:56

```text
Setting up libgd3:arm64 (2.3.3-9ubuntu5) ...
Setting up libc-devtools (2.39-0ubuntu8.12) ...
Setting up libheif-plugin-aomdec:arm64 (1.17.6-1ubuntu4.10) ...
Setting up libheif-plugin-aomenc:arm64 (1.17.6-1ubuntu4.10) ...
Processing triggers for libc-bin (2.39-0ubuntu8.12) ...
```

#### 32. setup / ubuntu-24.04

- command: `dpkg -l | grep -i font ; echo "--- fc-list" ; fc-list ; echo "--- fc-match sans-serif" ; fc-match sans-serif`
- exit: 127, duration: 0 s, start 13:06:25

```text
ii  fonts-dejavu-mono               2.37-8                            all          Vera font family derivate with additional characters
ii  libfontconfig1:arm64            2.15.0-1.1ubuntu2                 arm64        generic font configuration library - runtime
ii  libfreetype6:arm64              2.13.2+dfsg-1ubuntu0.2            arm64        FreeType 2 font engine, shared library files
--- fc-list
bash: line 1: fc-list: command not found
```

#### 33. setup / ubuntu-24.04

- command: `chown -R ci:ci /home/ci`
- exit: 0, duration: 0 s, start 13:07:03

```text
$ chown -R ci:ci /home/ci
```

#### 34. setup / ubuntu-24.04

- command: `cd /home/ci && A=$(uname -m | sed s/aarch64/arm64/\;s/x86_64/x64/) && curl -fsSLO https://nodejs.org/dist/v22.18.0/node-v22.18.0-linux-$A.tar.xz && curl -fsSLO https://nodejs.org/dist/v22.18.0/SHASUMS256.txt && grep " node-v22.18.0-linux-$A.tar.xz\$" SHASUMS256.txt | sha256sum -c - && tar -xJf node-v22.18.0-linux-$A.tar.xz && mv node-v22.18.0-linux-$A node && rm node-v22.18.0-linux-$A.tar.xz && node --version`
- exit: 0, duration: 6 s, start 13:07:03

```text
$ cd /home/ci && A=$(uname -m | sed s/aarch64/arm64/\;s/x86_64/x64/) && curl -fsSLO https://nodejs.org/dist/v22.18.0/node-v22.18.0-linux-$A.tar.xz && curl -fsSLO https://nodejs.org/dist/v22.18.0/SHASUMS256.txt && grep " node-v22.18.0-linux-$A.tar.xz\$" SHASUMS256.txt | sha256sum -c - && tar -xJf node-v22.18.0-linux-$A.tar.xz && mv node-v22.18.0-linux-$A node && rm node-v22.18.0-linux-$A.tar.xz && node --version
node-v22.18.0-linux-arm64.tar.xz: OK
v22.18.0
```

#### 35. setup / ubuntu-24.04

- command: `curl -fsSL https://sh.rustup.rs -o rustup-init.sh && sh rustup-init.sh -y --default-toolchain none --profile minimal --no-modify-path && rustup --version`
- exit: 0, duration: 3 s, start 13:07:09

```text
cargo:rerun-if-env-changed=CFLAGS_aarch64-unknown-linux-gnu
CFLAGS_aarch64-unknown-linux-gnu = None
info: This is the version for the rustup toolchain manager, not the rustc compiler.
rustup 1.29.3 (edbc831ce 2026-11-02)
info: no `rustc` is currently active
```

#### 36. setup / ubuntu-24.04

- command: `corepack install && mkdir -p /home/ci/bin && printf "#!/bin/sh\nexec node /home/ci/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs \"\$@\"\n" > /home/ci/bin/pnpm && chmod +x /home/ci/bin/pnpm && cat /home/ci/bin/pnpm && pnpm --version && sha256sum /home/ci/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs`
- exit: 0, duration: 4 s, start 13:07:12

```text
#!/bin/sh
exec node /home/ci/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs "$@"
Downloading the pnpm 12.18.0 binary for linux-arm64...
12.18.0
00a71c6390b24fe710a6ef4cb2947bb3eb0148697e6d2cd58dd2a05e32d23666  /home/ci/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs
```

#### 37. check / ubuntu-24.04

- command: `apt-get install -y jq`
- exit: 0, duration: 3 s, start 13:07:16

```text
Unpacking jq (1.7.1-3ubuntu0.24.04.2) ...
Setting up libonig5:arm64 (6.9.9-1build1) ...
Setting up libjq1:arm64 (1.7.1-3ubuntu0.24.04.2) ...
Setting up jq (1.7.1-3ubuntu0.24.04.2) ...
Processing triggers for libc-bin (2.39-0ubuntu8.12) ...
```

#### 38. check / ubuntu-24.04

- command: `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`
- exit: 0, duration: 43 s, start 13:07:19

```text
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 42430.671935
```

#### 39. check / ubuntu-24.04

- command: `node scripts/build.mjs --check`
- exit: 0, duration: 0 s, start 13:08:02

```text
$ node scripts/build.mjs --check
build.mjs --check: clean (1 owned plugin(s), 40 generated file(s))
```

#### 40. check / ubuntu-24.04

- command: `sh scripts/install.sh --check-tools`
- exit: 0, duration: 0 s, start 13:08:02

```text
$ sh scripts/install.sh --check-tools
tools OK (git, node, jq)
opencode: not found
agy: not found
```

#### 41. check / ubuntu-24.04

- command: `sh -n scripts/install.sh`
- exit: 0, duration: 0 s, start 13:08:02

```text
$ sh -n scripts/install.sh
```

#### 42. check / ubuntu-24.04

- command: `sh -n src/pernix/bin/pernix-bootstrap`
- exit: 0, duration: 0 s, start 13:08:02

```text
$ sh -n src/pernix/bin/pernix-bootstrap
```

#### 43. cargo / ubuntu-24.04

- command: `rustup toolchain install`
- exit: 0, duration: 21 s, start 13:08:02

```text
info: syncing channel updates for 1.100.0-aarch64-unknown-linux-gnu
info: latest update on 2026-11-12 for version 1.100.0 (0ef1bc386 2026-11-09)
info: downloading 5 components
info: the active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been installed
info: it's active because: overridden by '/home/ci/src/rust-toolchain.toml'
```

#### 44. cargo-setup / ubuntu-24.04

- command: `cargo install --locked cargo-deny@0.20.2 --root /home/ci/.cargo`
- exit: 0, duration: 65 s, start 13:08:23

```text
   Compiling spdx v0.13.4
   Compiling cargo-deny v0.20.2
    Finished `release` profile [optimized] target(s) in 1m 04s
  Installing /home/ci/.cargo/bin/cargo-deny
   Installed package `cargo-deny v0.20.2` (executable `cargo-deny`)
```

#### 45. cargo / ubuntu-24.04

- command: `cargo fmt --all --check`
- exit: 0, duration: 2 s, start 13:09:28

```text
$ cargo fmt --all --check
```

#### 46. cargo / ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- exit: 0, duration: 17 s, start 13:09:30

```text
    Checking pernix-store v0.0.1 (/home/ci/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/home/ci/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/home/ci/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/home/ci/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.48s
```

#### 47. cargo / ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 16 s, start 13:09:47

```text
    Checking pernix-cli v0.0.1 (/home/ci/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/home/ci/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/home/ci/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/home/ci/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.70s
```

#### 48. cargo / ubuntu-24.04

- command: `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 2 s, start 13:10:03

```text
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (/home/ci/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.36s
```

#### 49. cargo / ubuntu-24.04

- command: `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- exit: 0, duration: 1 s, start 13:10:05

```text
$ cargo clippy -p pernix-orca --lib --locked -- -D warnings
    Checking pernix-orca v0.0.1 (/home/ci/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.31s
```

#### 50. cargo / ubuntu-24.04

- command: `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- exit: 0, duration: 3 s, start 13:10:06

```text
   Compiling pernix-svc v0.0.1 (/home/ci/src/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.81s
```

#### 51. cargo / ubuntu-24.04

- command: `cargo test --workspace --locked`
- exit: 0, duration: 722 s, start 13:10:09

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
```

#### 52. cargo / ubuntu-24.04

- command: `cargo test --workspace --all-features --locked`
- exit: 0, duration: 676 s, start 13:22:11

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
```

#### 53. cargo / ubuntu-24.04

- command: `cargo test -p pernix-orca --all-features --locked`
- exit: 0, duration: 19 s, start 13:33:27

```text
test fake_cli_runs_at_once_while_other_threads_fork ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.14s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### 54. cargo / ubuntu-24.04

- command: `cargo deny --locked check advisories licenses bans ; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans ; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans`
- exit: 0, duration: 2 s, start 13:33:47

```text
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
bans ok
```

#### 55. web / ubuntu-24.04

- command: `pnpm install --frozen-lockfile`
- exit: 0, duration: 10 s, start 13:33:49

```text
+ preact-render-to-string 6.8.3
+ typescript 7.0.2
+ vite 8.3.8
+ vitest 5.1.0
Done in 9.5s using pnpm v12.18.0
```

#### 56. web / ubuntu-24.04

- command: `pnpm run typecheck`
- exit: 0, duration: 1 s, start 13:33:59

```text
$ pnpm run typecheck
$ tsc
```

#### 57. web / ubuntu-24.04

- command: `pnpm run lint`
- exit: 0, duration: 0 s, start 13:34:00

```text
$ pnpm run lint
$ biome check .
Checked 578 files in 176ms. No fixes applied.
```

#### 58. web / ubuntu-24.04

- command: `pnpm test`
- exit: 0, duration: 3 s, start 13:34:00

```text
      Tests  1400 passed (1400)
   Start at  11:34:01
   Duration  2.75s (transform 56%, import 23%, tests 19%, worker 2%)
    Isolate  89 workers spawned · ~74ms startup each (spawn + environment, per file)
             at least ~658ms faster with isolate: false — reuses workers across files instead of one per file
```

#### 59. web / ubuntu-24.04

- command: `pnpm run build`
- exit: 0, duration: 1 s, start 13:34:03

```text
2680	661	785	assets/SystemPage-CMkzdG7o.css
2684	947	1116	assets/text-CCi_f9_Q.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16170	5837	6401	assets/ThreadsTab-C8_aSr15.js
3703	1488	1631	assets/upload-DYV6NEdW.js
```

#### 60. web / ubuntu-24.04

- command: `pnpm run e2e:install`
- exit: 0, duration: 23 s, start 13:34:04

```text
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 1.9 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  80% of 1.9 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 1.9 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.9 MiB
FFmpeg (playwright ffmpeg v1013) downloaded to /home/ci/src/web/.cache/ms-playwright/ffmpeg-1013
```

#### 61. web-setup / ubuntu-24.04

- command: `node node_modules/@playwright/test/cli.js install-deps chromium`
- exit: 0, duration: 31 s, start 13:34:27

```text
Setting up libgl1:arm64 (1.7.0-1build1) ...
Setting up x11-xkb-utils (7.7+8build2) ...
Setting up xserver-common (2:21.1.12-1ubuntu1.9) ...
Setting up xvfb (2:21.1.12-1ubuntu1.9) ...
Processing triggers for libc-bin (2.39-0ubuntu8.12) ...
```

#### 62. web-setup / ubuntu-24.04

- command: `dpkg -l | grep -i font ; echo "--- fc-list" ; fc-list || echo "fc-list rc=$?" ; echo "--- fc-match sans-serif" ; fc-match sans-serif || echo "fc-match rc=$?" ; echo "--- font files" ; find /usr/share/fonts -type f | sort`
- exit: 0, duration: 0 s, start 13:34:58

```text
/usr/share/fonts/truetype/liberation/LiberationSerif-BoldItalic.ttf
/usr/share/fonts/truetype/liberation/LiberationSerif-Italic.ttf
/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf
/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf
/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc
```

#### 63. web / ubuntu-24.04

- command: `pnpm run e2e`
- exit: 0, duration: 171 s, start 13:34:58

```text
B14 64 KiB doc paint -> visible gutter placed median 5.9 ms (5.9, 5.5, 5.9, 6.0, 6.0)
B14 64 KiB unit buttons in the DOM: 57
·
  94 skipped
  1372 passed (2.8m)
```

#### 64. extra / ubuntu-24.04

- command: `pnpm run e2e e2e/drag.spec.ts:581 --repeat-each=50 --project=desktop`
- exit: 0, duration: 13 s, start 13:37:49

```text
$ pnpm run e2e e2e/drag.spec.ts:581 --repeat-each=50 --project=desktop
$ node scripts/e2e.mjs e2e/drag.spec.ts:581 --repeat-each=50 --project=desktop
Running 50 tests using 5 workers
··················································
  50 passed (11.4s)
```

#### 65. extra / ubuntu-24.04

- command: `pnpm run e2e e2e/a11y.spec.ts:815`
- exit: 0, duration: 2 s, start 13:38:02

```text
$ pnpm run e2e e2e/a11y.spec.ts:815
$ node scripts/e2e.mjs e2e/a11y.spec.ts:815
Running 2 tests using 2 workers
··
  2 passed (1.4s)
```

#### 66. extra / ubuntu-24.04

- command: `pnpm run e2e e2e/probe.spec.ts --project=desktop`
- exit: 0, duration: 2 s, start 13:38:23

```text
PROBE /items/it_5bec000001/attachments/at_00000d0002 1440 {"scroll":1440,"inner":1440,"titleFont":"system-ui, -apple-system, \"Segoe UI\", Roboto, sans-serif","titleRight":1024,"actionsRight":1024}
PROBE /items/it_5bec000001/attachments/at_00000d0002 393 {"scroll":393,"inner":393,"titleFont":"system-ui, -apple-system, \"Segoe UI\", Roboto, sans-serif","titleRight":377,"actionsRight":377}
PROBE /items/it_5bec000001/attachments/at_00000d0002 320 {"scroll":320,"inner":320,"titleFont":"system-ui, -apple-system, \"Segoe UI\", Roboto, sans-serif","titleRight":304,"actionsRight":304}
·
  1 passed (1.3s)
```

## DocHead at 320 (Linux)

Question: does the precedent's Linux overflow (scrollWidth 325 at 320 on the Docs view, from `.px-dochead__text` and `.px-dochead__actions`, right edge 324.6) still occur at this head?

**Answer: no.** `[desktop]` and `[mobile] e2e/a11y.spec.ts:815` passed in the full e2e run (step 63) and alone (step 65). A throwaway `web/e2e/probe.spec.ts`, copied into the container clone only after step 65 (not committed, not present during the full e2e run), opens the same session and the same three views as the test and logs `document.documentElement.scrollWidth`, `innerWidth`, and the `.px-dochead__title` font family and right edges of `.px-dochead__title` and `.px-dochead__actions`. Run with `pnpm run e2e e2e/probe.spec.ts --project=desktop`, exit 0 (step 66). Fonts as in the Linux fonts method: `fc-match sans-serif` = DejaVu Sans.

| View | Width | scrollWidth | innerWidth | `.px-dochead__title` right | `.px-dochead__actions` right |
|---|---|---|---|---|---|
| Docs `/items/it_5bec000001/docs?doc=design` | 1440 | 1440 | 1440 | 278.5 | 1007 |
| Docs | 393 | 393 | 393 | 360 | 360 |
| Docs | 320 | **320** | 320 | 287 | 287 |
| Reports `/items/it_5bec000001/reports?report=at_00000f0001` | 320 | 320 | 320 | (none) | (none) |
| Annotation `/items/it_5bec000001/attachments/at_00000d0002` | 320 | 320 | 320 | 304 | 304 |

`.px-dochead__title` computed font family on every view: `system-ui, -apple-system, "Segoe UI", Roboto, sans-serif`.

```text
PROBE /items/it_5bec000001/docs?doc=design 320 {"scroll":320,"inner":320,"titleFont":"system-ui, -apple-system, \"Segoe UI\", Roboto, sans-serif","titleRight":287,"actionsRight":287}
```
