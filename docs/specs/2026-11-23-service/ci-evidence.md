# CI evidence (task 6, final run)

Commit: `902920ae9af446cae28502eac820ec7229aee649` (spec branch head after the service coverage test `a3bcd31` and the `calls.jsonl` race fixes `fa33676` and `902920a`), run from a fresh clone checked out detached.
Date: 2026-11-23
Status: every step exits 0.

## Environment

| Leg | rustc | cargo | node | pnpm | cargo-deny |
|---|---|---|---|---|---|
| macOS (host, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | 12.18.0 | 0.20.2 |
| Linux (`ubuntu:24.04` container, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | n/a | 0.20.2 |

macOS:
- Every step ran under `env -i` with a scratch HOME. The environment had no `ORCA_*`, no `CLAUDE_CONFIG_DIR` and no `PERNIX_*` variables, except the compile-only clippy lines that set `PERNIX_LIVE_SVC=1`.
- Builds used the shared `CARGO_TARGET_DIR`. `cargo clean -p` ran for every workspace member before the first cargo step and after the clone was deleted. Each step was wrapped in `perl -e 'alarm shift; exec @ARGV' <bound>`.
- Tails show the clone path as `<clone>`.

Linux:
- The container had no mounts, no host env and no sockets. The repo (a clean clone with `.git`) was copied in with `docker cp` as a tar made with `COPYFILE_DISABLE=1 --no-xattrs --no-mac-metadata`.
- The whole run was wrapped in `timeout 3600` and each step in `timeout <bound>`.
- Setup ran as root: apt (`jq`, `build-essential`, `git`, `curl`, `xz-utils`, `pkg-config`, `sudo`, `ca-certificates`), the node 22.18.0 tarball, the cargo-deny 0.20.2 release binary, and rustup for user `runner`. Setup exited 0. Every job step ran as the non-root user `runner`.

pnpm note: the host corepack shim (node 22.18.0) still cannot load pnpm 12.18.0. The web steps ran the cached pnpm 12.18.0 launcher (the `packageManager` pin) through a scratch PATH shim (`exec sh <corepack cache>/pnpm/12.18.0/pnpm "$@"`). No npm or npx was used.

## macOS `cargo` job

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| 1 | `rustup toolchain install` | 0 | 0s |  | info: using existing install for 1.100.0-aarch64-apple-darwin<br>info: the active toolchain '1.100.0-aarch64-apple-darwin' has been installed<br>info: it's active because: overridden by '<clone>/rust-toolchain.toml' |
| 2 | `cargo fmt --all --check` | 0 | 1s |  | (no output) |
| 3 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 8s |  | Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)<br>Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 7.33s |
| 4 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 8s |  | Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)<br>Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 8.09s |
| 5 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 1s |  | Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 1.08s |
| 6 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 1s |  | Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 0.30s |
| 7 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 0s |  | Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 0.58s |
| 8 | `cargo test --workspace --locked` | 0 | 553s | 117 result lines: passed 1193, failed 0, ignored 4 | test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok<br>test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s |
| 9 | `cargo test --workspace --all-features --locked` | 0 | 557s | 118 result lines: passed 1215, failed 0, ignored 5 | test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok<br>test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s |
| 10 | `cargo test -p pernix-orca --all-features --locked` | 0 | 21s | 15 result lines: passed 236, failed 0, ignored 0 | Doc-tests pernix_orca<br>running 0 tests<br>test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s |
| 11 | `cargo deny --locked check advisories licenses bans` | 0 | 1s |  | ├── pernix-daemon v0.0.1 (*)<br>└── pernix-engine v0.0.1 (*)<br>advisories ok, bans ok, licenses ok |
| 12 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  | └── ts-rs v12.0.1<br>└── pernix-model v0.0.1 (*)<br>bans ok |
| 13 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 1s |  | bans ok |

## macOS `web` job (cwd `web/`, headless)

Step 17 totals: Test Files 37 passed (37), Tests 549 passed (549). Step 20 totals: 233 passed, 44 skipped.

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| 14 | `pnpm install --frozen-lockfile` | 0 | 0s |  | + vite 8.3.8<br>+ vitest 5.1.0<br>Done in 123ms using pnpm v12.18.0 |
| 15 | `pnpm run typecheck` | 0 | 1s |  | $ tsc |
| 16 | `pnpm run lint` | 0 | 1s |  | $ biome check .<br>Checked 312 files in 65ms. No fixes applied. |
| 17 | `pnpm test` | 0 | 2s |  |    Duration  904ms (transform 59%, tests 21%, import 17%, worker 3%)<br>    Isolate  37 workers spawned · ~84ms startup each (spawn + environment, per file)<br>             at least ~262ms faster with isolate: false — reuses workers across files instead of one per file |
| 18 | `pnpm run build` | 0 | 1s |  | 218  entry  theme-boot.js<br>40411  entry (budget 40960)<br>53684  total (budget 57344) |
| 19 | `pnpm run e2e:install` | 0 | 13s |  | \|…        \|  90% of 1.4 MiB<br>\|…\| 100% of 1.4 MiB<br>FFmpeg (playwright ffmpeg v1013) downloaded to <clone>/web/.cache/ms-playwright/ffmpeg-1013 |
| 20 | `pnpm run e2e` | 0 | 53s |  | ·<br>44 skipped<br>233 passed (52.0s) |

## gen-ts

Step 22 is `git status --porcelain` after gen-ts: empty output means no drift.

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| 21 | `cargo xtask gen-ts` | 0 | 8s |  | running 1 test<br>.<br>test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.86s |
| 22 | `git status --porcelain` | 0 | 0s |  | (no output) |

## Windows (cross-clippy only)

Target `x86_64-pc-windows-msvc` was already installed. Step 25 is the compile-only clippy of design.md "Tripwire" item 4.

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| 23 | `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 8s |  | Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)<br>Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 7.51s |
| 24 | `cargo clippy --workspace --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 8s |  | Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)<br>Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 8.21s |
| 25 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 1s |  | Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 0.45s |

## Linux `check` and `cargo` jobs (`ubuntu:24.04`, user `runner`)

L1 totals: tests 232, pass 232, fail 0.

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| L1 | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs` | 0 | 26s |  | # skipped 0<br># todo 0<br># duration_ms 25804.131095 |
| L2 | `node scripts/build.mjs --check` | 0 | 0s |  | build.mjs --check: clean (1 owned plugin(s), 2 generated file(s)) |
| L3 | `sh scripts/install.sh --check-tools` | 0 | 0s |  | tools OK (git, node, jq)<br>opencode: not found<br>agy: not found |
| L4 | `sh -n scripts/install.sh` | 0 | 0s |  | (no output) |
| L5 | `rustup toolchain install` | 0 | 15s |  | info: the active toolchain '1.100.0-aarch64-unknown-linux-gnu' has been installed<br>info: it's active because: overridden by '/work/repo/rust-toolchain.toml'<br>info: checking for self-update (current version: 1.29.3) |
| L6 | `cargo fmt --all --check` | 0 | 2s |  | (no output) |
| L7 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 14s |  | Checking pernix-api v0.0.1 (/work/repo/crates/pernix-api)<br>Checking pernix-daemon v0.0.1 (/work/repo/crates/pernix-daemon)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 14.23s |
| L8 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 12s |  | Checking pernix-api v0.0.1 (/work/repo/crates/pernix-api)<br>Checking pernix-daemon v0.0.1 (/work/repo/crates/pernix-daemon)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 12.54s |
| L9 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 3s |  | Checking proptest v1.12.0<br>Checking pernix-orca v0.0.1 (/work/repo/crates/pernix-orca)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 2.48s |
| L10 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0s |  | Checking pernix-orca v0.0.1 (/work/repo/crates/pernix-orca)<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 0.31s |
| L11 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 3s |  | Checking serde_json v1.0.154<br>Compiling serde_derive v1.0.229<br>Finished 'dev' profile [unoptimized + debuginfo] target(s) in 3.08s |
| L12 | `cargo test --workspace --locked` | 0 | 471s | 117 result lines: passed 1193, failed 0, ignored 3 | test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok<br>test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s |
| L13 | `cargo test --workspace --all-features --locked` | 0 | 484s | 118 result lines: passed 1215, failed 0, ignored 4 | test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok<br>test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s |
| L14 | `cargo test -p pernix-orca --all-features --locked` | 0 | 19s | 15 result lines: passed 237, failed 0, ignored 0 | Doc-tests pernix_orca<br>running 0 tests<br>test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s |
| L15 | `cargo deny --locked check advisories licenses bans` | 0 | 2s |  | ├── pernix-daemon v0.0.1 (*)<br>└── pernix-engine v0.0.1 (*)<br>advisories ok, bans ok, licenses ok |
| L16 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  | └── ts-rs v12.0.1<br>└── pernix-model v0.0.1 (*)<br>bans ok |
| L17 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  | bans ok |

## History

- First attempt, at `a3bcd31`: macOS step 8 (`cargo test --workspace --locked`) exited 101. `crates/pernix-cli/tests/watch_loop.rs` `sigterm_during_agy_flush_exits_143_within_3_s` panicked in its `calls()` helper with `EOF while parsing an object, line 1, column 7`. Cause: the test polled `calls.jsonl` while the fake `agy` was still writing its first line, and the helper parsed the partial line. Fixed in `fa33676`.
- Second attempt, at `fa33676`: macOS step 9 (`cargo test --workspace --all-features --locked`) exited 101. `crates/pernix-cli/tests/session.rs` `open_hands_the_printed_url_to_the_fake_opener` panicked at `crates/pernix-cli/tests/common/mod.rs:135` with `calls.jsonl line: EOF while parsing an object, line 1, column 129`. Cause: the same race in the shared `common::calls()`. Fixed in `902920a`: `common::calls()` and the daemon `support` `calls()` read only newline-terminated lines (shared `support::complete_lines`), `watch_loop.rs` delegates to `common::calls()`, and a malformed complete line still fails.
- Third attempt, at `902920a`: the first Linux container failed L1 and L2 because the macOS tar added `._*` AppleDouble files to the copied repo (`build.mjs --check`: `extra: pernix/._agy` and 3 more). The container was removed and the Linux job was rerun in a new container from a tar without them. The results above are from that rerun.

## Merge of main (PR updated)

Merged head: `903712f7aead8d12904ff8a6927912a886212bf1` (`git merge --no-ff origin/main`, no conflicts). origin/main merged: `93faa6c6354ef28091eff028f6128d1e1a8f31f0` (item-form, #17). `cargo xtask gen-ts` (600 s) exited 0 and changed no files.

Run in the spec checkout under `env -i` with a scratch HOME (no `ORCA_*`, no `CLAUDE_CONFIG_DIR`, no `PERNIX_*` except the compile-only live clippy line), shared `CARGO_TARGET_DIR`, each step under `perl -e 'alarm shift; exec @ARGV' <bound>`. `cargo clean -p` ran for every workspace member before the first cargo step. pnpm 12.18.0 through the same scratch PATH shim as above. No npm or npx.

| # | Command | Exit | Time | Totals | Last lines |
|---|---|---|---|---|---|
| M1 | `pnpm install --frozen-lockfile` | 0 | 7s |  | Done in 7.7s using pnpm v12.18.0 |
| M2 | `pnpm run typecheck` | 0 | 1s |  | $ tsc |
| M3 | `pnpm run lint` | 0 | 2s |  | Checked 350 files in 76ms. No fixes applied. |
| M4 | `pnpm test` | 0 | 2s | vitest: 48 files, 697 passed | Test Files 48 passed (48)<br>Tests 697 passed (697) |
| M5 | `pnpm run build` | 0 | 1s |  | 40764  entry (budget 40960)<br>69510  total (no cap) |
| M6 | `pnpm run e2e:install` | 0 | 13s |  | FFmpeg (playwright ffmpeg v1013) downloaded to <repo>/web/.cache/ms-playwright/ffmpeg-1013 |
| M7 | `pnpm run e2e` | 0 | 62s | 379 passed, 50 skipped | 50 skipped<br>379 passed (1.0m) |
| M8 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 9s |  | Finished 'dev' profile [unoptimized + debuginfo] target(s) in 8.19s |
| M9 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 9s |  | Finished 'dev' profile [unoptimized + debuginfo] target(s) in 8.66s |
| M10 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 1s |  | Finished 'dev' profile [unoptimized + debuginfo] target(s) in 1.08s |
| M11 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0s |  | Finished 'dev' profile [unoptimized + debuginfo] target(s) in 0.30s |
| M12 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 1s |  | Finished 'dev' profile [unoptimized + debuginfo] target(s) in 0.59s |
| M13 | `cargo test --workspace --locked` | 0 | 565s | 117 result lines: passed 1193, failed 0, ignored 4 | test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s |
| M14 | `cargo test --workspace --all-features --locked` | 0 | 558s | 118 result lines: passed 1215, failed 0, ignored 5 | test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s |
| M15 | `cargo test -p pernix-orca --all-features --locked` | 0 | 20s | 15 result lines: passed 236, failed 0, ignored 0 | test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s |
| M16 | `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 7s |  | Finished 'dev' profile [unoptimized + debuginfo] target(s) in 7.08s |
| M17 | `cargo clippy --workspace --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 8s |  | Finished 'dev' profile [unoptimized + debuginfo] target(s) in 8.31s |
