# Local CI evidence: manuals-project-store at 5f34336

Commit `5f34336541d57b835536ad8563e55d9d74907bcd` (branch head), run 2026-11-29 15:33-16:49 +0200. Nothing pushed, no GitHub job triggered, no repo file changed except this record.

## Result

All 47 recorded steps of the valid run exited 0 with no rerun. The known flake `web/e2e/drag.spec.ts:581` did not fail. A first macOS run (run 1, 15:33-15:48) was discarded because of a harness fault, see Method and section "Run 1".

| Job | Leg | Steps | Result | Totals |
|---|---|---|---|---|
| cargo | macos-15 | 11 | pass | cargo test: workspace 2122 passed / 0 failed / 5 ignored (180 suites); workspace all-features 2148 / 0 / 7 (181); pernix-orca all-features 264 / 0 / 0 (17). Sum 4534 passed, 0 failed, 12 ignored |
| web | macos-15 | 7 | pass | vitest 89 files, 1400 passed. Playwright e2e 1372 passed, 94 skipped, 0 failed |
| embed | macos-15 | 9 | pass | Playwright e2e:daemon 12 passed, 1 skipped, 0 failed |
| windows cross-clippy | macOS host | 2 | pass | `--target x86_64-pc-windows-msvc`, with and without `--all-features` |
| check | ubuntu-24.04 | 6 | pass | node --test: 483 tests, 482 pass, 0 fail, 1 skipped (`real binaries`, `PERNIX_TEST_REAL_BIN_DIR` not set), 0 cancelled |
| cargo | ubuntu-24.04 | 11 (+1 setup) | pass | cargo test: workspace 2123 / 0 / 4 (180); all-features 2149 / 0 / 6 (181); pernix-orca 265 / 0 / 0 (17). Sum 4537 passed, 0 failed, 10 ignored |

Service tripwire `crates/pernix-svc/tests/tripwire.rs`: 4 passed (`not_live`, `select_refuses_without_fake`, `workflows_never_build_live_tests`, `executor_is_only_spawner`) in every cargo test workspace run on both hosts.

The job and step list of `.github/workflows/build.yml` is identical to the one recorded in `docs/specs/2026-11-28-manuals-on-board/evidence-local.md` (`git diff 05d76cf..5f34336 -- .github/workflows/build.yml` is empty).

## Tool versions

| Tool | macOS | Linux container |
|---|---|---|
| rustc | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (0ef1bc386 2026-11-09) |
| cargo | 1.100.0 (3acc79c0c 2026-11-05) | 1.100.0 (3acc79c0c 2026-11-05) |
| cargo-deny | 0.20.2 (preinstalled) | 0.20.2 (`cargo install --locked` in the container) |
| node | v22.18.0 (= `web/.nvmrc` 22.18.0 = check job 22.18.0) | v22.18.0 (nodejs.org linux-arm64 tarball, SHASUMS256 verified) |
| pnpm | 12.18.0 (`packageManager` pin) | not used (web/embed not in Linux scope) |
| Playwright | 1.65.0, chromium headless shell 1254 | not used |
| Docker image | | `ubuntu:24.04` `sha256:9c7f200c07e3d4a03e7249d2c16bf66a51120fb876aa2242cf31451412543289` (local, `--pull never`), aarch64 |

## Method

- **Source.** `S=$(mktemp -d /tmp/ev.XXXXXX)`, `git clone --no-local` of the worktree, `checkout` of the sha, `status --porcelain` empty. The Linux copy was a second clone at the same sha (origin removed), porcelain empty, copied in with `docker cp` and `chown`.
- **Run 1 and the scratch path.** Run 1 used `S=$(mktemp -d)` (under the macOS user temp dir, `<S1>`) and `TMPDIR=<S1>/tmp` to keep test temp files inside the scratch dir. Three tests in `crates/pernix-cli/tests/migrate.rs` (`cli_never_writes_pernix_dir`, `project_parts_against_older_daemon_write_nothing`, `sources_untouched`) panicked at `UnixListener::bind` with `path must be shorter than SUN_LEN`, in both `cargo test --workspace` steps and their reruns. A probe with a 65-character `TMPDIR` also failed. The default macOS temp dir is 50 characters, and the earlier record did not set `TMPDIR`. Run 1 was stopped at that verdict, `<S1>` removed, and the whole macOS leg rerun from a fresh clone with `S` under `/tmp` and `TMPDIR=<S>/t` (24 characters). Finding: these tests fail on macOS when `TMPDIR` is 65 characters or longer. They pass with 24 characters, and the default is 50.
- **macOS.** Steps of jobs cargo, web and embed (macos-15 leg) in order, each under `timeout -k 30 <n>`, the whole run under `caffeinate -i -s` and `env -i` with `HOME=<S>/home`, `PATH=<S>/bin:~/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin`, `RUSTUP_HOME=~/.rustup` (read-only use, `rustup toolchain install` reported the existing 1.100.0), `CARGO_HOME=<S>/cargo-home`, `CARGO_TARGET_DIR=<S>/target-mac`, `TMPDIR=<S>/t`, `XDG_*` and pnpm store/cache/state dirs under `<S>`, `CI=true`, `EXE=` (empty, as the matrix sets for non-Windows). `<S>/bin/node` is a symlink to the installed node v22.18.0. `command -v` was empty for orca, gh, claude, agy, opencode and pernix inside that env, in both runs.
- **pnpm.** `<S>/bin/pnpm` (checked not to exist and not to be a symlink before writing) runs `node ~/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs`, which spawns the cached `pnpm-native`. sha256 before run 1 and after the Linux run were identical: `pnpm.mjs` `00a71c6390b24fe710a6ef4cb2947bb3eb0148697e6d2cd58dd2a05e32d23666`, `pnpm-native` `eff3e14790ea5d22613f1d87d02ce944c6e6ca75c9191480e9ca29bfceebc6bd`, sha256 of the sorted per-file sha256 list of the whole `~/.cache/node/corepack` `0689b762504ceebcbff2b0f65941d804d9e206180c058a6eb81aefe9ae2d5460`. No npm, npx or package-lock.json.
- **Playwright.** `PLAYWRIGHT_BROWSERS_PATH=<S>/ms-playwright` was set, but `web/scripts/e2e.mjs` overrides it to `web/.cache/ms-playwright` inside the clean clone (inside `<S>`), where the browsers landed. `~/Library/Caches/ms-playwright` has no file newer than the run 1 start. Headless only.
- **Embed adaptation.** The `e2e:daemon` step reads `$PWD/target/debug/...`. With `CARGO_TARGET_DIR=<S>/target-mac`, `<S>/src/target` was a symlink to it, so the step ran unchanged. It is the only `git status --porcelain` entry after the macOS run (`?? target`).
- **Windows.** Cross-clippy only, the command from `docs/specs/2026-11-28-plugin-skill/closeout.md` 9.4. Target `x86_64-pc-windows-msvc` was already installed.
- **Linux.** Run after the macOS run ended. One `ubuntu:24.04` container, `docker run -d --pull never` with no `-e`, `-v`, socket or credentials. Setup as container root: `apt-get install build-essential curl git pkg-config ca-certificates xz-utils`, user `ci` (uid 1001). As `ci`: node 22.18.0 into `~/node` (`sha256sum -c` against `SHASUMS256.txt`: OK), rustup (`--default-toolchain none`), then `rustup toolchain install` as the cargo job step per `rust-toolchain.toml`. Steps ran with `docker exec -u ci` under `env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true`. Check step 1 `sudo apt-get install -y jq` ran as `apt-get install -y jq` as container root (no sudo in the image). All other steps ran as `ci`. `git status --porcelain` in the container clone was empty after the run. Container removed at the end, the volume list was unchanged.
- **Gated test.** `PERNIX_TEST_REAL_BIN_DIR` was never set. `tests/unit/adapters.test.mjs` `real binaries` reported `# SKIP PERNIX_TEST_REAL_BIN_DIR not set`. No `#[ignore]` or skip was added.
- **Power and disk.** AC attached, 55 %, not charging at every job start and end (15:33 to 16:49). Free disk stayed above 70 GiB.
- **Cleanup.** `<S>` removed after this record was written. Nothing else was copied out.

## Steps

#### 1. cargo / macos-15

- command: `rustup toolchain install`
- exit: 0, duration: 0 s

```text
$ rustup toolchain install
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '<S>/src/rust-toolchain.toml'
```

#### 2. cargo / macos-15

- command: `cargo fmt --all --check`
- exit: 0, duration: 2 s

```text
$ cargo fmt --all --check
```

#### 3. cargo / macos-15

- command: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- exit: 0, duration: 20 s

```text
    Checking pernix-store v0.0.1 (<S>/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<S>/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 19.75s
```

#### 4. cargo / macos-15

- command: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 17 s

```text
    Checking pernix-cli v0.0.1 (<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<S>/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (<S>/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.20s
```

#### 5. cargo / macos-15

- command: `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 2 s

```text
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (<S>/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.80s
```

#### 6. cargo / macos-15

- command: `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- exit: 0, duration: 1 s

```text
$ cargo clippy -p pernix-orca --lib --locked -- -D warnings
    Checking pernix-orca v0.0.1 (<S>/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.33s
```

#### 7. cargo / macos-15

- command: `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- exit: 0, duration: 4 s

```text
   Compiling pernix-svc v0.0.1 (<S>/src/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.66s
```

#### 8. cargo / macos-15

- command: `cargo test --workspace --locked`
- exit: 0, duration: 787 s

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

#### 9. cargo / macos-15

- command: `cargo test --workspace --all-features --locked`
- exit: 0, duration: 797 s

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

#### 10. cargo / macos-15

- command: `cargo test -p pernix-orca --all-features --locked`
- exit: 0, duration: 24 s

```text
test fake_cli_copies_bin_and_cfg ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### 11. cargo / macos-15

- command: `set -e ; cargo deny --locked check advisories licenses bans ; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans ; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans`
- exit: 0, duration: 3 s

```text
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
bans ok
```

#### 12. web / macos-15

- command: `pnpm install --frozen-lockfile`
- exit: 0, duration: 10 s

```text
+ preact-render-to-string 6.8.3
+ typescript 7.0.2
+ vite 8.3.8
+ vitest 5.1.0
Done in 9.5s using pnpm v12.18.0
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
Checked 578 files in 136ms. No fixes applied.
```

#### 15. web / macos-15

- command: `pnpm test`
- exit: 0, duration: 3 s

```text
      Tests  1400 passed (1400)
   Start at  16:17:34
   Duration  1.96s (transform 49%, tests 25%, import 24%, worker 2%)
    Isolate  89 workers spawned · ~74ms startup each (spawn + environment, per file)
             at least ~661ms faster with isolate: false — reuses workers across files instead of one per file
```

#### 16. web / macos-15

- command: `pnpm run build`
- exit: 0, duration: 2 s

```text
2680	661	785	assets/SystemPage-CMkzdG7o.css
2684	947	1116	assets/text-CCi_f9_Q.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16170	5837	6401	assets/ThreadsTab-C8_aSr15.js
3703	1488	1631	assets/upload-DYV6NEdW.js
```

#### 17. web / macos-15

- command: `pnpm run e2e:install`
- exit: 0, duration: 17 s

```text
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  80% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.4 MiB
FFmpeg (playwright ffmpeg v1013) downloaded to <S>/src/web/.cache/ms-playwright/ffmpeg-1013
```

#### 18. web / macos-15

- command: `pnpm run e2e`
- exit: 0, duration: 168 s

```text
B14 64 KiB doc paint -> visible gutter placed median 3.1 ms (3.1, 3.0, 4.0, 3.2, 3.0)
B14 64 KiB unit buttons in the DOM: 57
·
  94 skipped
  1372 passed (2.8m)
```

#### 19. embed / macos-15

- command: `rustup toolchain install`
- exit: 0, duration: 0 s

```text
$ rustup toolchain install
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '<S>/src/rust-toolchain.toml'
```

#### 20. embed / macos-15

- command: `pnpm --dir web install --frozen-lockfile`
- exit: 0, duration: 0 s

```text
$ pnpm --dir web install --frozen-lockfile
✓ Lockfile passes supply-chain policies (verified 3m ago)
Lockfile is up to date, resolution step is skipped
Done in 15ms using pnpm v12.18.0
```

#### 21. embed / macos-15

- command: `pnpm --dir web run build`
- exit: 0, duration: 1 s

```text
2680	661	785	assets/SystemPage-CMkzdG7o.css
2684	947	1116	assets/text-CCi_f9_Q.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16170	5837	6401	assets/ThreadsTab-C8_aSr15.js
3703	1488	1631	assets/upload-DYV6NEdW.js
```

#### 22. embed / macos-15

- command: `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host`
- exit: 0, duration: 8 s

```text
   Compiling pernix-api v0.0.1 (<S>/src/crates/pernix-api)
   Compiling pernix-cli v0.0.1 (<S>/src/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (<S>/src/crates/pernix-engine)
   Compiling pernix-daemon v0.0.1 (<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 8.66s
```

#### 23. embed / macos-15

- command: `cargo build --locked -p pernix-cli --bin pernix`
- exit: 0, duration: 11 s

```text
   Compiling pernix-model v0.0.1 (<S>/src/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (<S>/src/crates/pernix-svc)
   Compiling pernix-rules v0.0.1 (<S>/src/crates/pernix-rules)
   Compiling pernix-cli v0.0.1 (<S>/src/crates/pernix-cli)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.16s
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
   Compiling pernix-model v0.0.1 (<S>/src/crates/pernix-model)
   Compiling pernix-store v0.0.1 (<S>/src/crates/pernix-store)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.22s
```

#### 26. embed / macos-15

- command: `pnpm --dir web run e2e:install`
- exit: 0, duration: 0 s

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
  12 passed (3.6s)
```

#### 28. windows / cross-clippy

- command: `cargo clippy --keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`
- exit: 0, duration: 16 s

```text
    Checking pernix-store v0.0.1 (<S>/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<S>/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.66s
```

#### 29. windows / cross-clippy

- command: `cargo clippy --keep-going --workspace --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings`
- exit: 0, duration: 17 s

```text
    Checking pernix-cli v0.0.1 (<S>/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<S>/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (<S>/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<S>/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.32s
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
- exit: 0, duration: 44 s

```text
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 43253.602145
```

#### 32. check / ubuntu-24.04

- command: `node scripts/build.mjs --check`
- exit: 0, duration: 0 s

```text
+ '[' -n '' ']'
+ echo '$ node scripts/build.mjs --check'
$ node scripts/build.mjs --check
+ docker exec -u ci -w /home/ci/src <ct> env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true timeout -k 30 300 bash -c 'node scripts/build.mjs --check'
build.mjs --check: clean (1 owned plugin(s), 40 generated file(s))
```

#### 33. check / ubuntu-24.04

- command: `sh scripts/install.sh --check-tools`
- exit: 0, duration: 0 s

```text
$ sh scripts/install.sh --check-tools
+ docker exec -u ci -w /home/ci/src <ct> env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true timeout -k 30 300 bash -c 'sh scripts/install.sh --check-tools'
tools OK (git, node, jq)
opencode: not found
agy: not found
```

#### 34. check / ubuntu-24.04

- command: `sh -n scripts/install.sh`
- exit: 0, duration: 0 s

```text
+ '[' -n '' ']'
+ echo '$ sh -n scripts/install.sh'
$ sh -n scripts/install.sh
+ docker exec -u ci -w /home/ci/src <ct> env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true timeout -k 30 300 bash -c 'sh -n scripts/install.sh'
```

#### 35. check / ubuntu-24.04

- command: `sh -n src/pernix/bin/pernix-bootstrap`
- exit: 0, duration: 0 s

```text
+ '[' -n '' ']'
+ echo '$ sh -n src/pernix/bin/pernix-bootstrap'
$ sh -n src/pernix/bin/pernix-bootstrap
+ docker exec -u ci -w /home/ci/src <ct> env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true timeout -k 30 300 bash -c 'sh -n src/pernix/bin/pernix-bootstrap'
```

#### 36. cargo / ubuntu-24.04

- command: `rustup toolchain install`
- exit: 0, duration: 15 s

```text
info: syncing channel updates for 1.100.0-aarch64-unknown-linux-gnu
info: latest update on 2026-11-12 for version 1.100.0 (0ef1bc386 2026-11-09)
info: downloading 5 components
info: the active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been installed
info: it's active because: overridden by '/home/ci/src/rust-toolchain.toml'
```

#### 37. cargo-setup / ubuntu-24.04

- command: `cargo install --locked cargo-deny@0.20.2 --root /home/ci/.cargo`
- exit: 0, duration: 66 s

```text
   Compiling spdx v0.13.4
   Compiling cargo-deny v0.20.2
    Finished `release` profile [optimized] target(s) in 1m 06s
  Installing /home/ci/.cargo/bin/cargo-deny
   Installed package `cargo-deny v0.20.2` (executable `cargo-deny`)
```

#### 38. cargo / ubuntu-24.04

- command: `cargo fmt --all --check`
- exit: 0, duration: 3 s

```text
+ '[' -n '' ']'
+ echo '$ cargo fmt --all --check'
$ cargo fmt --all --check
+ docker exec -u ci -w /home/ci/src <ct> env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true timeout -k 30 300 bash -c 'cargo fmt --all --check'
```

#### 39. cargo / ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --locked -- -D warnings`
- exit: 0, duration: 16 s

```text
    Checking pernix-store v0.0.1 (/home/ci/src/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/home/ci/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/home/ci/src/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (/home/ci/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.60s
```

#### 40. cargo / ubuntu-24.04

- command: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 16 s

```text
    Checking pernix-cli v0.0.1 (/home/ci/src/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/home/ci/src/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/home/ci/src/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/home/ci/src/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.57s
```

#### 41. cargo / ubuntu-24.04

- command: `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- exit: 0, duration: 3 s

```text
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (/home/ci/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.39s
```

#### 42. cargo / ubuntu-24.04

- command: `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- exit: 0, duration: 0 s

```text
+ echo '$ cargo clippy -p pernix-orca --lib --locked -- -D warnings'
$ cargo clippy -p pernix-orca --lib --locked -- -D warnings
+ docker exec -u ci -w /home/ci/src <ct> env -i HOME=/home/ci PATH=/home/ci/.cargo/bin:/home/ci/node/bin:/usr/local/bin:/usr/bin:/bin CARGO_TARGET_DIR=/home/ci/target CI=true timeout -k 30 900 bash -c 'cargo clippy -p pernix-orca --lib --locked -- -D warnings'
    Checking pernix-orca v0.0.1 (/home/ci/src/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.31s
```

#### 43. cargo / ubuntu-24.04

- command: `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- exit: 0, duration: 3 s

```text
   Compiling pernix-svc v0.0.1 (/home/ci/src/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.92s
```

#### 44. cargo / ubuntu-24.04

- command: `cargo test --workspace --locked`
- exit: 0, duration: 711 s

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
```

#### 45. cargo / ubuntu-24.04

- command: `cargo test --workspace --all-features --locked`
- exit: 0, duration: 691 s

```text
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
```

#### 46. cargo / ubuntu-24.04

- command: `cargo test -p pernix-orca --all-features --locked`
- exit: 0, duration: 20 s

```text
test fake_cli_runs_at_once_while_other_threads_fork ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.16s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### 47. cargo / ubuntu-24.04

- command: `set -e ; cargo deny --locked check advisories licenses bans ; cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans ; cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans`
- exit: 0, duration: 3 s

```text
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
bans ok
```

## Run 1 (discarded)

Failing steps of run 1 under `TMPDIR=<S1>/tmp`. All other run 1 steps exited 0. Cause in Method.

#### R1.8. cargo / macos-15

- command: `cargo test --workspace --locked`
- exit: 101, duration: 151 s

```text
    cli_never_writes_pernix_dir
    project_parts_against_older_daemon_write_nothing
    sources_untouched
test result: FAILED. 34 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.65s
error: test failed, to rerun pass `-p pernix-cli --test migrate`
```

#### R1.9. cargo / macos-15 (rerun, attempt 2)

- command: `cargo test --workspace --locked`
- exit: 101, duration: 106 s

```text
    cli_never_writes_pernix_dir
    project_parts_against_older_daemon_write_nothing
    sources_untouched
test result: FAILED. 34 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.82s
error: test failed, to rerun pass `-p pernix-cli --test migrate`
```

#### R1.10. cargo / macos-15

- command: `cargo test --workspace --all-features --locked`
- exit: 101, duration: 152 s

```text
    cli_never_writes_pernix_dir
    project_parts_against_older_daemon_write_nothing
    sources_untouched
test result: FAILED. 34 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.02s
error: test failed, to rerun pass `-p pernix-cli --test migrate`
```

#### R1.11. cargo / macos-15 (rerun, attempt 2)

- command: `cargo test --workspace --all-features --locked`
- exit: 101, duration: 105 s

```text
    cli_never_writes_pernix_dir
    project_parts_against_older_daemon_write_nothing
    sources_untouched
test result: FAILED. 34 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.90s
error: test failed, to rerun pass `-p pernix-cli --test migrate`
```
