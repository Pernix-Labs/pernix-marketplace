# CI evidence (task 6)

Commit: `b8148699720535232642ce13c4753ac2fc436ecd` (spec branch head, which contains fix commit `71223ea`), run from a fresh clone checked out detached.
Date: 2026-11-23
Status: every step exits 0.

## Environment

| Leg | rustc | cargo | node | pnpm | cargo-deny |
|---|---|---|---|---|---|
| macOS (host, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | 12.18.0 | 0.20.2 |
| Linux (`ubuntu:24.04` container, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | n/a | 0.20.2 |

macOS:
- Every step ran under `env -i` with a scratch HOME.
- The environment had no `ORCA_*`, no `CLAUDE_CONFIG_DIR` and no `PERNIX_*` variables, except the one compile-only clippy line.
- Builds used the shared `CARGO_TARGET_DIR`, and each step was wrapped in `perl -e 'alarm shift; exec @ARGV' <bound>`.

Linux:
- The container had no mounts, no host env and no sockets. The repo was copied in with `docker cp`.
- The whole run was wrapped in `timeout 3600` and each step in `timeout <bound>`.
- Setup ran as root. Every job step ran as the non-root user `runner` (`useradd -m runner`), because two tests fail under root by design.

pnpm note: the host corepack shim (node 22.18.0) cannot load pnpm 12.18.0 (`Cannot find module .../pnpm/12.18.0/bin/pnpm.cjs`). The web steps therefore ran the cached pnpm 12.18.0 binary (the `packageManager` pin) through a scratch PATH shim. No npm or npx was used.

## macOS `cargo` job

| # | Command | Exit | Time | Last lines |
|---|---|---|---|---|
| 1 | `rustup toolchain install` | 0 | 0s | toolchain `1.100.0-aarch64-apple-darwin` installed |
| 2 | `cargo fmt --all --check` | 0 | 2s | (no output) |
| 3 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 11s | Finished `dev` profile |
| 4 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 11s | Finished `dev` profile |
| 5 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 2s | Finished `dev` profile |
| 6 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0s | Finished `dev` profile |
| 7 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` (compile-only) | 0 | 3s | Finished `dev` profile |
| 8 | `cargo test --workspace --locked` | 0 | 566s | 117 result lines: passed 1165, failed 0, ignored 4 |
| 9 | `cargo test --workspace --all-features --locked` | 0 | 564s | 118 result lines: passed 1187, failed 0, ignored 5 |
| 10 | `cargo test -p pernix-orca --all-features --locked` | 0 | 22s | 15 result lines: passed 236, failed 0, ignored 0 |
| 11 | `cargo deny --locked check advisories licenses bans` | 0 | 1s | advisories ok, bans ok, licenses ok |
| 12 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 1s | bans ok |
| 13 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s | bans ok |

## macOS `web` job (cwd `web/`, headless)

| # | Command | Exit | Time | Last lines |
|---|---|---|---|---|
| 14 | `pnpm install --frozen-lockfile` | 0 | 10s | Done using pnpm v12.18.0 |
| 15 | `pnpm run typecheck` | 0 | 1s | `$ tsc` |
| 16 | `pnpm run lint` | 0 | 1s | Checked 312 files. No fixes applied. |
| 17 | `pnpm test` | 0 | 2s | Test Files 37 passed (37), Tests 549 passed (549) |
| 18 | `pnpm run build` | 0 | 1s | entry and total within size budgets |
| 19 | `pnpm run e2e:install` | 0 | 18s | chromium headless shell into `web/.cache/ms-playwright` |
| 20 | `pnpm run e2e` | 0 | 51s | 233 passed, 44 skipped (51.2s) |

## gen-ts

| # | Command | Exit | Time | Last lines |
|---|---|---|---|---|
| 21 | `cargo xtask gen-ts` | 0 | 11s | test result: ok. 1 passed |
| 22 | `git status --porcelain` is empty | 0 | 0s | (empty) |

## Windows (cross-clippy only)

| # | Command | Exit | Time | Last lines |
|---|---|---|---|---|
| 23 | `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 7s | Finished `dev` profile |
| 24 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` (compile-only, design.md Tripwire item 4, run at `83e218468c79636191e4f0bcb87eb7d82976b5a4`) | 0 | 1s | Compiling pernix-svc v0.0.1, Finished `dev` profile |

## Linux `check` and `cargo` jobs (`ubuntu:24.04`, user `runner`)

Setup steps ran as root: apt (`jq`, `build-essential`, `git`, `curl`, `xz-utils`, `pkg-config`, `sudo`), the node 22.18.0 tarball, rustup, and the cargo-deny 0.20.2 release binary. All exited 0.

| # | Command | Exit | Time | Last lines |
|---|---|---|---|---|
| L1 | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs` | 0 | 26s | tests 232, pass 232, fail 0 |
| L2 | `node scripts/build.mjs --check` | 0 | 0s | build.mjs --check: clean (1 owned plugin(s), 2 generated file(s)) |
| L3 | `sh scripts/install.sh --check-tools` | 0 | 0s | tools OK (git, node, jq), opencode: not found, agy: not found |
| L4 | `sh -n scripts/install.sh` | 0 | 0s | (no output) |
| L5 | `rustup toolchain install` | 0 | 17s | (tail not captured) |
| L6 | `cargo fmt --all --check` | 0 | 2s | (no output) |
| L7 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 17s | Finished |
| L8 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 14s | Finished |
| L9 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 3s | Finished |
| L10 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0s | Finished |
| L11 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` (compile-only) | 0 | 3s | Finished |
| L12 | `cargo test --workspace --locked` | 0 | 509s | 117 result lines: passed 1165, failed 0, ignored 3 |
| L13 | `cargo test --workspace --all-features --locked` | 0 | 590s | 118 result lines: passed 1187, failed 0, ignored 4 |
| L14 | `cargo test -p pernix-orca --all-features --locked` | 0 | 20s | 15 result lines: passed 237, failed 0, ignored 0 |
| L15 | `cargo deny --locked check advisories licenses bans` | 0 | 1s | advisories ok, bans ok, licenses ok |
| L16 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 1s | bans ok |
| L17 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s | bans ok |

L2 to L5 tails were not kept by the first run. L2 is the host rerun of the same deterministic check at `83e2184`. L3 is the fixed output of the `--check-tools` branch of `scripts/install.sh` for a container with git, node and jq and without opencode or agy. L5 has no recoverable tail.

## History

The first run, at `7c95a92`, failed two legs:
- Windows cross-clippy: `crates/pernix-cli/src/svc.rs:467` called the unix-only `pernix_svc::owner::euid()`.
- Linux `cargo test`: two tests in `crates/pernix-daemon/tests/svc_install.rs` failed.

Both failures are fixed in `71223ea`.
