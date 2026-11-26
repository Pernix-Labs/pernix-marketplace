# CI evidence (task 8)

Final run: `226b2211ee1bf9fd9d70f87832d5961b3bcd3c15` (code head), every step exits 0. See "Final run at 226b221".
Earlier run: `cef44b7e15afbe1871a1663ed53b6ecdce0404fc` (spec head, tasks 1-7 merged), kept as history in "Run at cef44b7 (history)". The R6.8 rerun check and the footprint were not rerun, so their numbers are from `cef44b7`.
Date: 2026-11-26
Status: every recorded step exits 0.

CI ruling: GitHub refuses the macOS jobs for billing, so the macOS legs of `cargo`, `web` and `embed` are local runs on this Mac (aarch64). The Linux `cargo` and `check` jobs ran in an `ubuntu:24.04` container. Windows is cross-clippy only and not proven at run time.

## Final run at 226b221

Commit: `226b2211ee1bf9fd9d70f87832d5961b3bcd3c15` (code head), run from a fresh `git clone --no-hardlinks` of the spec checkout, checked out detached.
Date: 2026-11-26
Status: every step exits 0.

Changes since `cef44b7`: `web/scripts/compress.test.mjs` (R4.5 test), `tests/unit/build-workflow.test.mjs` (new), `.github/workflows/build.yml` (`embed` job `EXE` from `matrix.os`), a comment in `crates/pernix-api/src/headers.rs`, and docs. Every step below uses the commands and flags of `build.yml` at `226b221`.

Method: as the `cef44b7` run (see "Environment" below), with these points.
- macOS: AC power, every step under `caffeinate -s`, `perl -e 'alarm shift; exec @ARGV' <bound>` (cargo test 1500 s, clippy and builds 900 s, Playwright 900 s, other steps 600 s, V0 and D2 60 s) and `env -i` with a scratch HOME. The step environment held only `_ CARGO_HOME CARGO_TARGET_DIR CI HOME LANG PATH PWD RUSTUP_HOME SHLVL TERM` (V0). The launching shell ran `unset CLAUDE_CONFIG_DIR` and one `unset` per inherited `ORCA_*` name first. `PATH` held a scratch bin dir (a `node` link and the pnpm 12.18.0 shim `exec sh <corepack cache>/pnpm/12.18.0/pnpm "$@"`), the rustup bin dir and the system dirs. No npm or npx.
- `CARGO_TARGET_DIR` = `<spec-checkout>/target`. `cargo clean -p` of every member ran before the `cargo` job (CL) and before the `embed` job (ECL).
- The `cargo` job ran before any web build: `web/dist` was absent after C13 (CD).
- Linux: `docker info` exit 0 before the run (Docker was already running). Container `t8-linux` from `ubuntu:24.04` with no mounts and no host env (`docker inspect`: `Mounts=[]`, env = image `PATH` only). The clean clone (with `.git`, before any build) went in with `docker cp` as a tar made with `COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata` (0 `._*` entries). Root setup exited 0: apt (`jq`, `build-essential`, `git`, `curl`, `xz-utils`, `pkg-config`, `sudo`, `ca-certificates`), the node 22.18.0 tarball, the cargo-deny 0.20.2 release binary, rustup 1.29.3 for user `runner` with no default toolchain. Every job step ran as `runner` under `timeout <bound>`, the whole run under `timeout 5400`.
- Not rerun: the R6.8 rerun check and the footprint. No file they measure changed since `cef44b7` (`crates/pernix-api/build.rs`, `crates/pernix-api/src/embed.rs` and the daemon code are unchanged, and the `headers.rs` change is a comment). Their numbers in "R6.8 rerun check" and "Footprint" below are from `cef44b7`.

### Environment

| Leg | rustc | cargo | node | pnpm | cargo-deny |
|---|---|---|---|---|---|
| macOS (host, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | 12.18.0 | 0.20.2 |
| Linux (`ubuntu:24.04` container, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | n/a | 0.20.2 |

### macOS `cargo` job

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| V0 | `rustc -V; cargo -V; node -v; pnpm -v; cargo deny -V; git rev-parse HEAD; env \| cut -d= -f1 \| sort \| tr "\n" " "` | 0 | 1s |  |
| CL | `cargo clean -p pernix-api -p pernix-cli -p pernix-daemon -p pernix-engine -p pernix-model -p pernix-orca -p pernix-rules -p pernix-store -p pernix-svc -p xtask` | 0 | 0s |  |
| C1 | `rustup toolchain install` | 0 | 0s |  |
| C2 | `cargo fmt --all --check` | 0 | 1s |  |
| C3 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 9s |  |
| C4 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 10s |  |
| C5 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 1s |  |
| C6 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0s |  |
| C7 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 1s |  |
| C8 | `cargo test --workspace --locked` | 0 | 639s | 137 result lines: passed 1461, failed 0, ignored 5 |
| C9 | `cargo test --workspace --all-features --locked` | 0 | 642s | 138 result lines: passed 1485, failed 0, ignored 7 |
| C10 | `cargo test -p pernix-orca --all-features --locked` | 0 | 19s | 15 result lines: passed 236, failed 0, ignored 0 |
| C11 | `cargo deny --locked check advisories licenses bans` | 0 | 1s |  |
| C12 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 1s |  |
| C13 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  |
| CD | `test ! -e web/dist && echo "web/dist absent"` | 0 | 0s |  |

CL removed 0 files: the shared target held no workspace member artifacts at the start.

### macOS `web` job (cwd `web/`, headless)

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| W1 | `pnpm install --frozen-lockfile` | 0 | 7s |  |
| W2 | `pnpm run typecheck` | 0 | 1s |  |
| W3 | `pnpm run lint` | 0 | 2s |  |
| W4 | `pnpm test` | 0 | 2s | vitest files 80 passed (80), tests 1176 passed (1176) |
| W5 | `pnpm run build` | 0 | 2s |  |
| W6 | `pnpm run e2e:install` | 0 | 13s |  |
| W7 | `pnpm run e2e` | 0 | 107s | 78 skipped, 820 passed |

W4 has one test more than at `cef44b7` (1175): "every .gz equals gzip level 9 of the identity bytes (R4.5)" in `web/scripts/compress.test.mjs`.

### macOS `embed` job

Same commands and order as `build.yml` `embed`. Deviations as at `cef44b7`: `$PWD/target` in E9 is the shared `CARGO_TARGET_DIR` (`<spec-checkout>/target`) and `$EXE` is empty (`matrix.os` is `macos-15`).

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| ECL | `cargo clean -p pernix-api -p pernix-cli -p pernix-daemon -p pernix-engine -p pernix-model -p pernix-orca -p pernix-rules -p pernix-store -p pernix-svc -p xtask` | 0 | 1s |  |
| E1 | `rustup toolchain install` | 0 | 0s |  |
| E2 | `pnpm --dir web install --frozen-lockfile` | 0 | 0s |  |
| E3 | `pnpm --dir web run build` | 0 | 1s |  |
| E4 | `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host` | 0 | 9s |  |
| E5 | `cargo build --locked -p pernix-cli --bin pernix` | 0 | 5s |  |
| E6 | `cargo build --locked -p pernix-orca --features fake --bin fake-orca` | 0 | 0s |  |
| E7 | `cargo build --locked -p pernix-store --features fake --bin fake-gh` | 0 | 6s |  |
| E8 | `pnpm --dir web run e2e:install` | 0 | 0s |  |
| E9 | `PERNIX_WEB_HOST=<spec-checkout>/target/debug/examples/web_host PERNIX_CLI=<spec-checkout>/target/debug/pernix pnpm --dir web run e2e:daemon` | 0 | 4s | 1 skipped, 12 passed |

### macOS `check` job (as far as it runs on macOS)

The `sudo apt-get install -y jq` step was not run (needs sudo). `jq` is the host's `/usr/bin/jq`.

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| K1 | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | 0 | 90s | tests 286, pass 285, fail 0, skipped 1 |
| K2 | `node scripts/build.mjs --check` | 0 | 0s |  |
| K3 | `sh scripts/install.sh --check-tools` | 0 | 0s |  |
| K4 | `sh -n scripts/install.sh` | 0 | 0s |  |
| K5 | `sh -n src/pernix/bin/pernix-bootstrap` | 0 | 0s |  |

### Windows (cross-clippy only, not proven at run time)

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| X1 | `rustup target add x86_64-pc-windows-msvc` | 0 | 0s |  |
| X2 | `cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc --locked -- -D warnings` | 0 | 8s |  |

### Release link (R7.2 on a real binary)

`web/dist` from E3 present. The live-built binaries ran `--version` only.

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| D1 | `OUT=<scratch>/out; rm -rf "${OUT:?}" && cargo xtask dist --target aarch64-apple-darwin --version 0.0.1 --out "$OUT" && ls -la "$OUT"` | 0 | 40s |  |
| D2 | `<scratch>/out/pernixd-0.0.1-aarch64-apple-darwin --version; <scratch>/out/pernix-0.0.1-aarch64-apple-darwin --version` | 0 | 1s |  |

D1 release `pernixd`: 4,731,584 B, the same size as at `cef44b7`.

### Linux `check` and `cargo` jobs (`ubuntu:24.04`, user `runner`)

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| LV0 | `id -un; node -v; cargo deny -V; rustup -V; git rev-parse HEAD; uname -m` | 0 | 15s |  |
| L1 | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | 0 | 39s | tests 286, pass 285, fail 0, skipped 1 |
| L2 | `node scripts/build.mjs --check` | 0 | 0s |  |
| L3 | `sh scripts/install.sh --check-tools` | 0 | 0s |  |
| L4 | `sh -n scripts/install.sh` | 0 | 0s |  |
| L5 | `sh -n src/pernix/bin/pernix-bootstrap` | 0 | 0s |  |
| L6 | `rustup toolchain install` | 0 | 0s |  |
| LV1 | `rustc -V; cargo -V` | 0 | 1s |  |
| L7 | `cargo fmt --all --check` | 0 | 1s |  |
| L8 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 14s |  |
| L9 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 12s |  |
| L10 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 2s |  |
| L11 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0s |  |
| L12 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 3s |  |
| L13 | `cargo test --workspace --locked` | 0 | 515s | 137 result lines: passed 1462, failed 0, ignored 4 |
| L14 | `cargo test --workspace --all-features --locked` | 0 | 519s | 138 result lines: passed 1486, failed 0, ignored 6 |
| L15 | `cargo test -p pernix-orca --all-features --locked` | 0 | 18s | 15 result lines: passed 237, failed 0, ignored 0 |
| L16 | `cargo deny --locked check advisories licenses bans` | 0 | 2s |  |
| L17 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  |
| L18 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 1s |  |

K1 and L1 have two tests more than L1 at `cef44b7` (284): `tests/unit/build-workflow.test.mjs` is new.

### Test totals

| Suite | macOS | Linux |
|---|---|---|
| `cargo test --workspace --locked` | 137 result lines: passed 1461, failed 0, ignored 5 | 137 result lines: passed 1462, failed 0, ignored 4 |
| `cargo test --workspace --all-features --locked` | 138 result lines: passed 1485, failed 0, ignored 7 | 138 result lines: passed 1486, failed 0, ignored 6 |
| `cargo test -p pernix-orca --all-features --locked` | 15 result lines: passed 236, failed 0, ignored 0 | 15 result lines: passed 237, failed 0, ignored 0 |
| vitest (`pnpm test`) | vitest files 80 passed (80), tests 1176 passed (1176) | not run |
| Playwright vs fake (`pnpm run e2e`) | 78 skipped, 820 passed | not run |
| Playwright vs daemon (`e2e:daemon`) | 1 skipped, 12 passed | not run |
| node tests (`check` job) | tests 286, pass 285, fail 0, skipped 1 | tests 286, pass 285, fail 0, skipped 1 |

Summed Rust results, macOS C8+C9+C10: passed 3182, failed 0, ignored 12.
Summed Rust results, Linux L13+L14+L15: passed 3185, failed 0, ignored 10.
Summed JS results, macOS W4+W7+E9+K1: passed 2293, failed 0, skipped 80.
Summed JS results, Linux L1: passed 285, failed 0, skipped 1.

### Cleanup

- Container `t8-linux` removed (`docker rm -f`). `docker volume ls` identical before and after.
- Deleted: the scratch clone (with its `web/dist`, `node_modules` and Playwright cache), the scratch HOME, the `xtask dist` output dir, the repo tar and the step logs. No `pernixd`, `fake-orca`, `fake-gh` or `web_host` process left.
- After the clone was deleted, `cargo clean -p <all members>` (dev: 401 files removed) and `cargo clean -p <all members> --release` (14 files removed) ran in the shared target dir.
- Real HOME: `~/.pernix` absent before and after. The entry names of `~/.claude`, `~/.local/bin` and `~/Library/LaunchAgents` are identical before and after.

Step tails: "Final run tails at 226b221" at the end of this file.

## Run at cef44b7 (history)

The sections from here to `## Cleanup` record the first run, at `cef44b7e15afbe1871a1663ed53b6ecdce0404fc`. Every step exited 0.

## Environment

| Leg | rustc | cargo | node | pnpm | cargo-deny |
|---|---|---|---|---|---|
| macOS (host, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | 12.18.0 | 0.20.2 |
| Linux (`ubuntu:24.04` container, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | n/a | 0.20.2 |

macOS:
- AC power. Every step ran under `caffeinate -s`, `perl -e 'alarm shift; exec @ARGV' <bound>` (cargo test 1500 s, clippy 900 s, node/pnpm 600 s, Playwright 900 s) and `env -i` with a scratch HOME. The step environment held only `_ CARGO_HOME CARGO_TARGET_DIR CI HOME LANG PATH PWD RUSTUP_HOME SHLVL TERM`. No `ORCA_*`, `CLAUDE_CONFIG_DIR` or `PERNIX_*` names, except the per-command `PERNIX_LIVE_SVC=1` and `PERNIX_WEB=require` prefixes shown in the commands. `CI=true` as on GitHub runners.
- Builds used the spec checkout's `CARGO_TARGET_DIR` (`<spec-checkout>/target`). `cargo clean -p` of every workspace member ran before the `cargo` job (CL), before the `embed` job (ECL) and with `--release` before F1 (FCL1) and F3 (FCL2). A third release clean (FCL3) ran in the clone, but its position relative to D1 and F0-F3 is not recorded (see the Footprint table).
- pnpm 12.18.0 (the `packageManager` pin) ran through a scratch PATH shim to the corepack cache launcher (`exec sh <corepack cache>/pnpm/12.18.0/pnpm "$@"`). No npm or npx.
- The `cargo` job ran before any web build: the clone had no `web/dist` during C1-C13 (checked after C13). RUSTUP_HOME and CARGO_HOME point at the host toolchain install.
- Paths in tails: `<clone>` is the scratch clone, `<scratch>` the scratch dir, `<spec-checkout>` the spec worktree, `<main-tree>` the `git archive` of main.

Linux:
- Docker was already running (`docker info` exit 0). Container with no mounts, no host env, no sockets (`docker inspect`: `Mounts=[]`, env = image `PATH` only). The clean clone (with `.git`, before any build) was copied in with `docker cp` as a tar made with `COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata` (0 `._*` entries).
- Setup ran as root and exited 0: apt (`jq`, `build-essential`, `git`, `curl`, `xz-utils`, `pkg-config`, `sudo`, `ca-certificates`; this covers the `check` job's `sudo apt-get install -y jq`), the node 22.18.0 tarball, the cargo-deny 0.20.2 release binary, and rustup (rustup 1.29.3) for user `runner` with no default toolchain. Every job step ran as the non-root user `runner`, each under `timeout <bound>`, the whole run under `timeout 5400`.

## macOS `cargo` job

V0 records the tool versions, commit and step environment names. CL is the `cargo clean -p` of all members.

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| V0 | `rustc -V; cargo -V; node -v; pnpm -v; cargo deny -V; git rev-parse HEAD; env \| cut -d= -f1 \| sort \| tr "\n" " "` | 0 | 1s |  |
| CL | `cargo clean -p pernix-api -p pernix-cli -p pernix-daemon -p pernix-engine -p pernix-model -p pernix-orca -p pernix-rules -p pernix-store -p pernix-svc -p xtask` | 0 | 6s |  |
| C1 | `rustup toolchain install` | 0 | 0s |  |
| C2 | `cargo fmt --all --check` | 0 | 2s |  |
| C3 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 9s |  |
| C4 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 10s |  |
| C5 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 3s |  |
| C6 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0s |  |
| C7 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 2s |  |
| C8 | `cargo test --workspace --locked` | 0 | 632s | 137 result lines: passed 1461, failed 0, ignored 5 |
| C9 | `cargo test --workspace --all-features --locked` | 0 | 635s | 138 result lines: passed 1485, failed 0, ignored 7 |
| C10 | `cargo test -p pernix-orca --all-features --locked` | 0 | 20s | 15 result lines: passed 236, failed 0, ignored 0 |
| C11 | `cargo deny --locked check advisories licenses bans` | 0 | 2s |  |
| C12 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  |
| C13 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  |

## macOS `web` job (cwd `web/`, headless)

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| W1 | `pnpm install --frozen-lockfile` | 0 | 8s |  |
| W2 | `pnpm run typecheck` | 0 | 1s |  |
| W3 | `pnpm run lint` | 0 | 1s |  |
| W4 | `pnpm test` | 0 | 3s | vitest files 80 passed (80), tests 1175 passed (1175) |
| W5 | `pnpm run build` | 0 | 2s |  |
| W6 | `pnpm run e2e:install` | 0 | 13s |  |
| W7 | `pnpm run e2e` | 0 | 107s | 78 skipped, 820 passed |

## macOS `embed` job

Same commands and order as `build.yml` `embed`. Deviations: `$PWD/target` in E9 is the shared `CARGO_TARGET_DIR` (`<spec-checkout>/target`) and `$EXE` is empty (macOS). E7 builds `fake-gh` (accepted deviation in the code). ECL cleaned every member first.

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| ECL | `cargo clean -p pernix-api -p pernix-cli -p pernix-daemon -p pernix-engine -p pernix-model -p pernix-orca -p pernix-rules -p pernix-store -p pernix-svc -p xtask` | 0 | 1s |  |
| E1 | `rustup toolchain install` | 0 | 0s |  |
| E2 | `pnpm --dir web install --frozen-lockfile` | 0 | 0s |  |
| E3 | `pnpm --dir web run build` | 0 | 1s |  |
| E4 | `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host` | 0 | 9s |  |
| E5 | `cargo build --locked -p pernix-cli --bin pernix` | 0 | 6s |  |
| E6 | `cargo build --locked -p pernix-orca --features fake --bin fake-orca` | 0 | 0s |  |
| E7 | `cargo build --locked -p pernix-store --features fake --bin fake-gh` | 0 | 5s |  |
| E8 | `pnpm --dir web run e2e:install` | 0 | 1s |  |
| E9 | `PERNIX_WEB_HOST=<spec-checkout>/target/debug/examples/web_host PERNIX_CLI=<spec-checkout>/target/debug/pernix pnpm --dir web run e2e:daemon` | 0 | 3s | 1 skipped, 12 passed |

## R6.8 rerun check

In the clone, `PERNIX_WEB` unset, after the `embed` job built `web/dist` with `PERNIX_WEB=require`. Each step prints only the `pernix-api` fingerprint lines.

| # | Action | Result |
|---|---|---|
| R1 | first build with `web/dist` | `` Dirty pernix-api v0.0.1 (<clone>/crates/pernix-api): the env variable PERNIX_WEB changed `` |
| R2 | rebuild, nothing changed | `` Fresh pernix-api v0.0.1 (<clone>/crates/pernix-api) `` |
| R3 | `touch web/dist/assets/<one>.js`, rebuild | `` Dirty pernix-api v0.0.1 (<clone>/crates/pernix-api): the file `crates/pernix-api/../../web/dist` has changed (1795690595.008764000s, 4s after last build at 1795690591.466102965s) `` |
| R4 | `web/dist` moved away, rebuild | `` Dirty pernix-api v0.0.1 (<clone>/crates/pernix-api): the file `crates/pernix-api/../../web/dist` is missing `` (placeholder warning printed) |
| R5 | rebuild without `web/dist`, then `web/dist` restored | `` Fresh pernix-api v0.0.1 (<clone>/crates/pernix-api) `` |

R1 is `Dirty` only because the previous build (E4) set `PERNIX_WEB=require`. Unchanged inputs stay `Fresh` with and without `web/dist`, and a touched dist file or a removed `web/dist` marks the crate `Dirty`.

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| R1 | `ls web/dist/index.html && cargo build -v -p pernix-api 2>&1 \| grep -E "(Fresh\|Dirty\|Compiling\|Running).*pernix-api\|Finished"` | 0 | 3s |  |
| R2 | `cargo build -v -p pernix-api 2>&1 \| grep -E "(Fresh\|Dirty\|Compiling\|Running).*pernix-api\|Finished"` | 0 | 0s |  |
| R3 | `f=$(ls web/dist/assets/*.js \| head -1); echo "touch $f"; touch "$f"; cargo build -v -p pernix-api 2>&1 \| grep -E "(Fresh\|Dirty\|Compiling\|Running).*pernix-api\|Finished"` | 0 | 3s |  |
| R4 | `mv web/dist $HOME/dist-aside && cargo build -v -p pernix-api 2>&1 \| grep -E "(Fresh\|Dirty\|Compiling\|Running\|warning).*pernix-api\|Finished"` | 0 | 2s |  |
| R5 | `cargo build -v -p pernix-api 2>&1 \| grep -E "(Fresh\|Dirty\|Compiling\|Running).*pernix-api\|Finished"; mv $HOME/dist-aside web/dist && ls web/dist/index.html` | 0 | 1s |  |

## Windows (cross-clippy only, not proven at run time)

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| X1 | `rustup target add x86_64-pc-windows-msvc` | 0 | 0s |  |
| X2 | `cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc --locked -- -D warnings` | 0 | 12s |  |

## Release link (R7.2 on a real binary)

`web/dist` from E3 present. `xtask dist` builds with `PERNIX_LIVE_SVC=1` and `PERNIX_WEB=require`, then runs the task 4 web check on the built `pernixd` before copying: exit 0 means the release binary is not the placeholder and holds the bytes of every `web/dist` file. The live-built binaries ran `--version` only (D2).

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| D1 | `rm -rf <scratch>/out && cargo xtask dist --target aarch64-apple-darwin --version 0.0.1 --out <scratch>/out && ls -la <scratch>/out` | 0 | 44s |  |
| D2 | `<scratch>/out/pernixd-0.0.1-aarch64-apple-darwin --version; <scratch>/out/pernix-0.0.1-aarch64-apple-darwin --version` | 0 | 1s |  |

## Footprint (R9.1, R9.2)

Same host, same commands, aarch64-apple-darwin. Baseline: `git archive` of main (`ad04c10`, the merge base) into `<main-tree>`, `cargo build --release --locked -p pernix-daemon --bin pernixd` there (F1). Branch: `pnpm --dir web run build` (F2), `PERNIX_WEB=require cargo build --release --locked -p pernix-daemon --bin pernixd` (F3). Both built in the shared target dir after `cargo clean -p <all members> --release`.

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| F0 | `git -C <clone> archive ad04c10c6aa138cabda2d35c3fce3206159bc6b8 \| tar -x -C <main-tree> && ls <main-tree>` | 0 | 1s |  |
| FCL1 | `cargo clean -p pernix-api -p pernix-cli -p pernix-daemon -p pernix-engine -p pernix-model -p pernix-orca -p pernix-rules -p pernix-store -p pernix-svc -p xtask --release` | 0 | 1s |  |
| F1 | `cargo build --release --locked -p pernix-daemon --bin pernixd` | 0 | 30s |  |
| FCL2 | `cargo clean -p pernix-api -p pernix-cli -p pernix-daemon -p pernix-engine -p pernix-model -p pernix-orca -p pernix-rules -p pernix-store -p pernix-svc -p xtask --release` | 0 | 0s |  |
| F2 | `pnpm --dir web run build` | 0 | 0s |  |
| F3 | `PERNIX_WEB=require cargo build --release --locked -p pernix-daemon --bin pernixd` | 0 | 31s |  |
| FCL3 | `cargo clean -p pernix-api -p pernix-cli -p pernix-daemon -p pernix-engine -p pernix-model -p pernix-orca -p pernix-rules -p pernix-store -p pernix-svc -p xtask --release` | 0 | not recorded |  |
| F4 | `cargo build --locked -p pernix-orca --features fake --bin fake-orca; cargo build --locked -p pernix-store --features fake --bin fake-gh` (the footprint run's fake-orca and fake-gh) | 0 | not recorded (cargo reports 0.82s and 5.52s) |  |

FCL3 and F4 are listed in the order of their tails. Only the tails were kept: the run log does not record where FCL3 ran, its duration, F4's duration or F4's exact command line. The F4 command is read from its tail (two dev builds, `pernix-orca` then `pernix-store`, matching E6 and E7). Both exits are 0 per the Status line, and both F4 builds end in `Finished`.

| Binary | Size (bytes) | Size |
|---|---|---|
| main `pernixd` (F1) | 4120160 | 3.93 MiB |
| branch `pernixd` (F3) | 4731568 | 4.51 MiB |
| delta | +611408 | +0.58 MiB |
| release `pernixd` from `xtask dist` (D1, live build) | 4731584 | 4.51 MiB |

Against the 6-10 MB expectation (`architecture.md:251`): the branch release `pernixd` is 4.51 MiB, below the range and under the 10 MB stop line (Q4).

Run per binary: scratch HOME, `pernixd run --data-dir data --ui-addr 127.0.0.1:<free> --orca-user-data <empty> --orca-cli <fake-orca> --orca-install-dir <empty> --gh <fake-gh>` under `timeout 420`, `env -i` with `PATH=/usr/bin:/bin`. `ps -o rss=,time= -p <pid>` at 60 s and 360 s. At 60 s one full app load: `curl --compressed` of `/` and every `web/dist` file except the `.br`/`.gz` siblings (57 requests), then RSS 60 s later. Idle CPU = Δ`time` from 60 s to 360 s / 300 s.

| | main | branch |
|---|---|---|
| idle RSS at 60 s | 4.6 MiB (4736 KiB) | 4.7 MiB (4784 KiB) |
| app load at 60 s | 57 requests, 4560 bytes on the wire, all 404 (no web app on main) | 57 requests, 177978 bytes on the wire, all 200 |
| RSS 60 s after load | 4.8 MiB (4960 KiB) | 5.3 MiB (5456 KiB) |
| RSS at 360 s | 4992 KiB | 5456 KiB |
| CPU time at 60 s / 360 s | 0:00.01 / 0:00.01 | 0:00.03 / 0:00.03 |
| idle CPU 60-360 s | 0.00s / 300s = 0.0000 % | 0.00s / 300s = 0.0000 % |
| exit after SIGTERM | 0 | 0 |

`ps` reports CPU time in 0.01 s steps, so 0.00 s over 300 s means under 0.0034 % of a core. Against D9: branch idle RSS 4.7 MiB < 40 MB (pass), idle CPU < 0.0034 % < 0.15 % (pass). The load window (60-360 s) includes the 57 requests and still adds no measurable CPU time.

Method notes: `--data-dir` is relative to the run dir because the absolute scratch path made the CLI socket path 165 bytes (OS limit 103). `--gh <fake-gh>` and an empty `--orca-install-dir` were added for both binaries so no real `gh` or Orca install is touched. The app load also ran on main (404s) for a like-for-like RSS row.

## Linux `check` and `cargo` jobs (`ubuntu:24.04`, user `runner`)

LV0 and LV1 record the user, tool versions, commit and arch. `rustup -V` in LV0 ran inside the repo, so rustup auto-installed the pinned 1.100.0 toolchain there and L6 found it installed.

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| LV0 | `id -un; node -v; cargo deny -V; rustup -V; git rev-parse HEAD; uname -m` | 0 | 15s |  |
| L1 | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | 0 | 39s | tests 284, pass 283, fail 0, skipped 1 |
| L2 | `node scripts/build.mjs --check` | 0 | 0s |  |
| L3 | `sh scripts/install.sh --check-tools` | 0 | 0s |  |
| L4 | `sh -n scripts/install.sh` | 0 | 0s |  |
| L5 | `sh -n src/pernix/bin/pernix-bootstrap` | 0 | 0s |  |
| L6 | `rustup toolchain install` | 0 | 0s |  |
| LV1 | `rustc -V; cargo -V` | 0 | 0s |  |
| L7 | `cargo fmt --all --check` | 0 | 2s |  |
| L8 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 15s |  |
| L9 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 14s |  |
| L10 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 3s |  |
| L11 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0s |  |
| L12 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 3s |  |
| L13 | `cargo test --workspace --locked` | 0 | 563s | 137 result lines: passed 1462, failed 0, ignored 4 |
| L14 | `cargo test --workspace --all-features --locked` | 0 | 579s | 138 result lines: passed 1486, failed 0, ignored 6 |
| L15 | `cargo test -p pernix-orca --all-features --locked` | 0 | 20s | 15 result lines: passed 237, failed 0, ignored 0 |
| L16 | `cargo deny --locked check advisories licenses bans` | 0 | 2s |  |
| L17 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  |
| L18 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  |

## Test totals

| Suite | macOS | Linux |
|---|---|---|
| `cargo test --workspace --locked` | 137 result lines: passed 1461, failed 0, ignored 5 | 137 result lines: passed 1462, failed 0, ignored 4 |
| `cargo test --workspace --all-features --locked` | 138 result lines: passed 1485, failed 0, ignored 7 | 138 result lines: passed 1486, failed 0, ignored 6 |
| `cargo test -p pernix-orca --all-features --locked` | 15 result lines: passed 236, failed 0, ignored 0 | 15 result lines: passed 237, failed 0, ignored 0 |
| vitest (`pnpm test`) | vitest files 80 passed (80), tests 1175 passed (1175) | not run |
| Playwright vs fake (`pnpm run e2e`) | 78 skipped, 820 passed | not run |
| Playwright vs daemon (`e2e:daemon`) | 1 skipped, 12 passed | not run |
| node tests (`check` job) | not run | tests 284, pass 283, fail 0, skipped 1 |

Summed Rust results, macOS C8+C9+C10: passed 3182, failed 0, ignored 12.
Summed Rust results, Linux L13+L14+L15: passed 3185, failed 0, ignored 10.

macOS has one more ignored test per workspace run than Linux because `crates/pernix-api/tests/procargs.rs` is compiled only on macOS and holds the ignored `procargs_child` helper (read from the source, not from the run logs).

## History

Procedure errors on my side during this run, none in the code under test. The tables above show the final attempt of each step.

- D2, first attempt: exit 127. The script called `<scratch>/out/pernixd`, but `xtask dist` names its outputs `pernixd-0.0.1-aarch64-apple-darwin` and `pernix-0.0.1-aarch64-apple-darwin`. Rerun with the real names.
- F3, first attempt: exit 101, `error[E0432]: unresolved import pernix_model::wire::WebState` in `crates/pernix-api/src/web.rs`. The baseline build F1 in `<main-tree>` had just built main's `pernix-model` into the shared target dir with the same artifact hash, and the clone's build reused it. A second attempt with `cargo clean -p <all members>` (dev profile only) still exited 101, because the release artifacts were not removed. The final F1 and F3 ran after `cargo clean -p <all members> --release`, and each compiled its own `pernix-model`, `pernix-api` and `pernix-daemon` (tails above). The first F1 binary was discarded.
- Footprint, first attempt: `pernixd` exited at start with `CLI socket path is 165 bytes, the OS allows 103` because the absolute scratch data dir was too long. The run was stopped and redone with a relative `--data-dir`.

## Cleanup

- Container `t8-linux` removed (`docker rm -f`). `docker volume ls` identical before and after: no volumes created.
- Deleted: the scratch clone (with its `web/dist`, `node_modules` and Playwright cache), the `git archive` main tree, the scratch HOME, the footprint run dirs and binaries, the `xtask dist` output dir and the repo tar. No `pernixd`, `fake-orca` or `web_host` process left.
- After the clone was deleted, `cargo clean -p <all members>` (dev: 81 files removed) and `cargo clean -p <all members> --release` ran in the shared target dir.
- Real HOME: the entry names of `~/.pernix` (absent before and after), `~/.claude`, `~/.local/bin` and `~/Library/LaunchAgents` are identical before and after the run.

## Merge report

Task 9 (R10.1). Everything from here to `## Step tails at cef44b7` is the ready-to-paste PR body.

---

Embeds the built `web/dist` into `pernixd` at compile time and serves it on the UI listener (spec `docs/specs/2026-11-26-embed-web`). Step-by-step commands, exits, durations and tails are in `docs/specs/2026-11-26-embed-web/ci-evidence.md` (R10.2).

Evidence sha: the code head is `226b221` (`226b2211ee1bf9fd9d70f87832d5961b3bcd3c15`). Later commits touch only `docs/specs`. Every C, W, E, K, X, D and L step below is from the final run at `226b221`. The R6.8 rerun check (R) and the footprint (F) are from `cef44b7`: no file they measure changed since.

Test totals at `226b221`: Rust macOS C8+C9+C10 passed 3182, failed 0, ignored 12. Rust Linux L13+L14+L15 passed 3185, failed 0, ignored 10. vitest W4 1176 passed (80 files). Playwright vs fake W7 820 passed, 78 skipped. Playwright vs daemon E9 12 passed, 1 skipped. node `check` tests K1 (macOS) and L1 (Linux) 285 passed, 0 failed, 1 skipped each.

### Requirement-to-test table

Step codes refer to the step tables in `ci-evidence.md`: C = macOS `cargo` job, W = macOS `web` job, E = macOS `embed` job, K = macOS `check` job, R = R6.8 rerun check (`cef44b7`), X = Windows cross-clippy, D = release link, F = footprint (`cef44b7`), L = Linux `check` and `cargo` jobs. Rust tests ran in C8/C9 (macOS) and L13/L14 (Linux). `web/scripts/*.test.mjs` run under vitest in W4. Every listed step exited 0, every listed test passed.

| Req | Test (file) or evidence step | Result |
|---|---|---|
| R1.1 | `ui_shell_and_assets_cli_and_methods` (`crates/pernix-daemon/tests/web.rs`) | pass C8, C9, L13, L14 |
| R1.2 | `ui_shell_and_assets_cli_and_methods` (`crates/pernix-daemon/tests/web.rs`) | pass C8, C9, L13, L14 |
| R1.3 | `ui_shell_and_assets_cli_and_methods` (`crates/pernix-daemon/tests/web.rs`) | pass C8, C9, L13, L14 |
| R1.4 | `ui_shell_and_assets_cli_and_methods`, `api_paths_unchanged` (`crates/pernix-daemon/tests/web.rs`) | pass C8, C9, L13, L14 |
| R1.5 | `ui_shell_and_assets_cli_and_methods` (`crates/pernix-daemon/tests/web.rs`) | pass C8, C9, L13, L14 |
| R1.6 | "open lands on the board, token gone, Connected, New item enabled" (`web/e2e-daemon/smoke.spec.ts`) | pass E9 |
| R2.1 | `api_paths_unchanged` (`crates/pernix-daemon/tests/web.rs`), `is_api_table` (`crates/pernix-api/src/web.rs`). Limit: the API rows assert not-HTML, `no-store` and no `Content-Encoding`. Unchanged API and SSE behaviour otherwise rests on the existing `ROUTES` parity test in `crates/pernix-api/src/routes.rs` (unchanged, green) | pass C8, C9, L13, L14 |
| R2.2 | `is_asset_table` (`crates/pernix-api/src/web.rs`) | pass C8, C9, L13, L14 |
| R2.3 | `ui_shell_and_assets_cli_and_methods` (`crates/pernix-daemon/tests/web.rs`); "deep links render after reload", "unknown route shows the client not-found page" (`web/e2e-daemon/smoke.spec.ts`) | pass C8, C9, L13, L14, E9 |
| R2.4 | `ui_shell_and_assets_cli_and_methods` (`crates/pernix-daemon/tests/web.rs`), `ctype_table` (`crates/pernix-api/tests/embed_gen.rs`) | pass C8, C9, L13, L14 |
| R2.5 | `ui_shell_and_assets_cli_and_methods` (`crates/pernix-daemon/tests/web.rs`); "missing asset is 404, empty, not HTML" (`web/e2e-daemon/smoke.spec.ts`) | pass C8, C9, L13, L14, E9 |
| R2.6 | `file_lookup_hit_and_miss` (`crates/pernix-api/src/web.rs`); traversal and `%2e%2e` rows in `ui_shell_and_assets_cli_and_methods` (`crates/pernix-daemon/tests/web.rs`) | pass C8, C9, L13, L14 |
| R2.7 | `ui_shell_and_assets_cli_and_methods` (`/theme-boot.js`, `/agents/claude.png`, `crates/pernix-daemon/tests/web.rs`); "menu Dark persists across reload" (`web/e2e-daemon/smoke.spec.ts`) | pass C8, C9, L13, L14, E9 |
| R3.1 | `negotiation_etag_304_and_head` (`crates/pernix-daemon/tests/web.rs`); "every dist file decodes to its bytes in every coding, with ETag and cache rules" (`web/e2e-daemon/bytes.spec.ts`) | pass C8, C9, L13, L14, E9 |
| R3.2 | `negotiation_etag_304_and_head` (`crates/pernix-daemon/tests/web.rs`); `bytes.spec.ts` as R3.1; "shell carries CSP, no-cache and an ETag" (`web/e2e-daemon/smoke.spec.ts`) | pass C8, C9, L13, L14, E9 |
| R3.3 | `etag_format_codings_and_change` (`crates/pernix-api/tests/embed_gen.rs`) | pass C8, C9, L13, L14 |
| R3.4 | `negotiation_etag_304_and_head` (`crates/pernix-daemon/tests/web.rs`), `not_modified_table` (`crates/pernix-api/src/web.rs`) | pass C8, C9, L13, L14 |
| R3.5 | `etag_format_codings_and_change` (`crates/pernix-api/tests/embed_gen.rs`) | pass C8, C9, L13, L14 |
| R3.6 | `api_paths_unchanged` (`crates/pernix-daemon/tests/web.rs`) | pass C8, C9, L13, L14 |
| R4.1 | "br and gz siblings decode to the identity bytes", "skips files of 1 KiB or less, files that do not shrink, and .vite" (`web/scripts/compress.test.mjs`) | pass W4 |
| R4.2 | `coding_table` (`crates/pernix-api/src/web.rs`), `negotiation_etag_304_and_head` (`crates/pernix-daemon/tests/web.rs`) | pass C8, C9, L13, L14 |
| R4.3 | `negotiation_etag_304_and_head` (`crates/pernix-daemon/tests/web.rs`) | pass C8, C9, L13, L14 |
| R4.4 | `bytes.spec.ts` as R3.1; "br and gz siblings decode to the identity bytes" (`web/scripts/compress.test.mjs`) | pass E9, W4 |
| R4.5 | "every .gz equals gzip level 9 of the identity bytes (R4.5)" (`web/scripts/compress.test.mjs`) | pass W4 (`226b221`: 1176 tests, this test included) |
| R4.6 | `api_paths_unchanged` (`crates/pernix-daemon/tests/web.rs`) | pass C8, C9, L13, L14 |
| R4.7 | "check-size and check-dist see the same results before and after (R4.7)" (`web/scripts/compress.test.mjs`) | pass W4 |
| R5.1 | `ui_shell_and_assets_cli_and_methods` (`crates/pernix-daemon/tests/web.rs`); "shell carries CSP, no-cache and an ETag" (`web/e2e-daemon/smoke.spec.ts`) | pass C8, C9, L13, L14, E9 |
| R5.2 | `inline_violation_table` (`crates/pernix-api/tests/embed_gen.rs`) | pass C8, C9, L13, L14 |
| R5.3 | console, page-error and CSP fixture of every smoke test (`web/e2e-daemon/test.ts`) | pass E9 |
| R6.1 | `build_script_spawns_nothing_and_pernix_web_is_no_feature` (`crates/pernix-api/tests/embed_gen.rs`) | pass C8, C9, L13, L14 |
| R6.2 | `plan_table`, `render_names_placeholder_only_in_placeholder_mode` (`crates/pernix-api/tests/embed_gen.rs`); placeholder warning printed in R4 | pass C8, C9, L13, L14, R4 |
| R6.3 | `placeholder_site` (`crates/pernix-daemon/tests/web.rs`), `placeholder_page_is_static_and_marked` (`crates/pernix-api/tests/embed_gen.rs`) | pass C8, C9, L13, L14 |
| R6.4 | `plan_table` (`crates/pernix-api/tests/embed_gen.rs`) | pass C8, C9, L13, L14 |
| R6.5 | `ctype_table` (`crates/pernix-api/tests/embed_gen.rs`) | pass C8, C9, L13, L14 |
| R6.6 | `build_script_spawns_nothing_and_pernix_web_is_no_feature` (`crates/pernix-api/tests/embed_gen.rs`); C9 and L14 run `--all-features` with no `web/dist` | pass C8, C9, L13, L14 |
| R6.7 | `crates/pernix-daemon/tests/web.rs` uses the checked-in fixture site. The `cargo` job ran with no `web/dist` and no node step (C1-C13, L6-L18) | pass |
| R6.8 | No test: cargo fingerprint behaviour. Evidence R1-R5 (touched dist file and removed `web/dist` mark `pernix-api` Dirty, unchanged inputs stay Fresh) | pass R1-R5 |
| R6.9 | `placeholder_site`, `real_embedded_reports_build_state` (`crates/pernix-daemon/tests/web.rs`), `system_prints_web_state` (`crates/pernix-cli/src/out.rs`). Additive `DaemonInfo.web` field | pass C8, C9, L13, L14 |
| R7.1 | "build downloads web-dist before xtask dist", "every cargo run is cargo xtask" (`tests/unit/release-workflow.test.mjs`) | pass K1, L1 |
| R7.2 | `dist_index_absent_copies_nothing`, `dist_asset_absent_copies_nothing`, `dist_all_web_bytes_present_copies` (`xtask/src/release.rs`); real binary check in D1 | pass C8, C9, L13, L14, D1 |
| R7.3 | `dist_without_web_dist_refused_before_cargo` (`xtask/src/release.rs`) | pass C8, C9, L13, L14 |
| R7.4 | "uses pinned to the allowed actions", "web job holds no secret and no cargo", "permissions read only" (`tests/unit/release-workflow.test.mjs`) | pass L1 |
| R7.5 | `crates/pernix-svc/tests/tripwire.rs`, every `xtask` test | pass C8, C9, L13, L14 |
| R7.6 | `tests/unit/release-workflow.test.mjs` (extended: allowed actions, `web` job, xtask-only exception for the `web` job's two pnpm lines) | pass L1 |
| R7.7 | `dist_placeholder_build_copies_nothing` (`xtask/src/release.rs`) | pass C8, C9, L13, L14 |
| R8.1 | `web/playwright.daemon.config.ts`, `web/e2e-daemon/setup.ts` against `web_host` built with `PERNIX_WEB=require` (amended R8.1) | pass E4, E9 |
| R8.2 | every test in `web/e2e-daemon/smoke.spec.ts` | pass E9 |
| R8.3 | "every dist file decodes to its bytes in every coding, with ETag and cache rules" (`web/e2e-daemon/bytes.spec.ts`) | pass E9 |
| R8.4 | `embed` job in `.github/workflows/build.yml`. Local macOS run only, the job has not run on a real runner | partial: local macOS only, PR CI unproven (Unproven 1) |
| R9.1 | No test: report only (ruling Q4). Footprint table | reported F0-F4 |
| R9.2 | No test: report only (ruling Q4). Idle RSS 4.7 MiB < 40 MB, idle CPU < 0.0034 % < 0.15 %, size 4.51 MiB | pass (measured) |
| R9.3 | `serve_embedded_asset` (`crates/pernix-daemon/tests/alloc.rs`) | pass C8, C9, L13, L14 |
| R9.4 | No test: review. The generated table is `static` and no start-up code path touches it | review |
| R10.1 | This table | done |
| R10.2 | Step tables in `ci-evidence.md` (macOS `cargo`, `web`, `embed`, Linux `cargo` and `check`) | done |
| R10.3 | C8-C10, L13-L15 (cargo workspace), W4 (vitest, includes `web/scripts/check-pm.test.mjs`), W7 (e2e vs fake), K1 and L1 (node unit tests) | pass |

### Footprint

aarch64-apple-darwin release `pernixd`, same host, same commands (F0-F4, measured at `cef44b7`):

| | main | branch |
|---|---|---|
| file size | 4,120,160 B (3.93 MiB) | 4,731,568 B (4.51 MiB), +611,408 B |
| idle RSS at 60 s | 4.6 MiB | 4.7 MiB |
| RSS 60 s after one app load | 4.8 MiB | 5.3 MiB |
| idle CPU over 300 s | < 0.0034 % | < 0.0034 % |

Binary size vs the 6-10 MB expectation (`architecture.md:251`): 4.51 MiB, below the range and under the 10 MB stop line, so no foreman ruling is needed (Q4). The `xtask dist` release `pernixd` (D1) is 4,731,584 B.

### Closeout notes

- Real `pernixd` serving to a browser is covered only by the `xtask dist` byte check (D1: every embedded `web/dist` file's bytes present in the release binary, placeholder marker absent) plus the existing daemon tests of `pernixd` `main.rs` glue. The browser smoke runs against the `web_host` example on the production `pernix_api::start` path, not the `pernixd` binary (design OQ1 = O1).
- `crate::PROTOCOL` is unchanged for the additive `DaemonInfo.web`: `git diff main -- crates/pernix-api/src/lib.rs` has no `PROTOCOL` line, and `PROTOCOL` stays `2`.
- R8.1 record-only amendment (requirements.md "Amendments", 2026-11-26): "against a `pernixd` built with `PERNIX_WEB=require`" became "against a daemon built from the production `pernix_api::start` path with `PERNIX_WEB=require`".

### Deviations from design

1. D-a. Design C1: `build.rs` watches `web/` when `web/dist` is absent, because a missing `rerun-if-changed` path is always Dirty on cargo 1.100.0. No-op build 0.06 s, and 0.19 s with a 40k-file `node_modules`.
2. D-b. `Site::state()` was added in task 3, not task 2.
3. D-c. `coding()` takes `has_br` and `has_gz` beyond the design signature (R4.2 fall-through).
4. D-d. The `embed` CI job and the local smoke also build `fake-gh` (`Daemon::new` needs it).
5. D-e. Tests touch files beyond the design Files list: `crates/pernix-engine/tests/core.rs`, `crates/pernix-daemon/tests/stop.rs` (foreman-approved).
6. D-f. `web/tsconfig.json` `include` line (foreman OQ2), while requirements NG1 still names only the two `package.json` lines.
7. D-g. R8.1 record-only amendment (example host, not the `pernixd` binary).
8. D-h. `real_embedded_reports_build_state` checks `Path::exists` at run time, not at compile time.
9. D-i. `xtask dist` checks every embedded file's bytes, not only `index.html` (foreman addition).

### Known limits and nits

- Reviewer nits, not fixed: the `embed.rs` inline check accepts `<script data-src=...>` (design-literal). `compress.mjs` deletes `.br`/`.gz` only when the base file exists. `xtask` `web_files` would demand `x.br.gz` if `x.br` existed (never produced).
- Pre-existing, not this spec: `cargo test -p pernix-cli` alone needs `--features pernix-engine/seams`.

### Unproven

1. `embed` job on real Linux, Windows and macOS runners (GitHub refuses macOS jobs for billing, the macOS leg ran locally).
2. Release workflow run, including the new `web` job.
3. Windows and Linux binaries serving the app. Windows is cross-clippy only (X1-X2) and no Windows test ran.
4. On Linux, vitest, the `web` job, Playwright against the fake and the daemon smoke did not run. Only the `check` and `cargo` jobs ran there.
5. FCL3's position relative to D1 and F0-F3, FCL3's duration, and F4's duration and exact command line were not recorded.

---

## Step tails at cef44b7 (last 20 lines)

Lines longer than 240 characters are cut.

**V0**

```text
rustc 1.100.0 (0ef1bc386 2026-11-09)
cargo 1.100.0 (3acc79c0c 2026-11-05)
v22.18.0
12.18.0
cargo-deny 0.20.2
cef44b7e15afbe1871a1663ed53b6ecdce0404fc
_ CARGO_HOME CARGO_TARGET_DIR CI HOME LANG PATH PWD RUSTUP_HOME SHLVL TERM
```

**CL**

```text
     Removed 64678 files, 10.0GiB total
```

**C1**

```text
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '<clone>/rust-toolchain.toml'
```

**C2**

```text
(no output)
```

**C3**

```text
    Checking pernix-model v0.0.1 (<clone>/crates/pernix-model)
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Checking xtask v0.0.1 (<clone>/xtask)
warning: pernix-api@0.0.1: web/dist missing: pernixd serves the placeholder page. Run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build, then rebuild.
    Checking pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.28s
```

**C4**

```text
  | deserialize_with = "cow_strs"
  |
  = note: ts-rs failed to parse this attribute. It will be ignored.
warning: failed to parse serde attribute
  |
  | deserialize_with = "opt_cow"
  |
  = note: ts-rs failed to parse this attribute. It will be ignored.
warning: failed to parse serde attribute
  |
  | deserialize_with = "opt_cow"
  |
  = note: ts-rs failed to parse this attribute. It will be ignored.
    Checking pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
    Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.54s
```

**C5**

```text
   Compiling serde_core v1.0.229
    Checking memchr v2.8.3
    Checking getrandom v0.4.3
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking serde_json v1.0.154
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.63s
```

**C6**

```text
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.29s
```

**C7**

```text
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
    Checking serde_core v1.0.229
    Checking serde v1.0.229
    Checking serde_json v1.0.154
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.74s
```

**C8**

```text

   Doc-tests pernix_rules

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests pernix_store

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests pernix_svc

running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

**C9**

```text

   Doc-tests pernix_rules

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests pernix_store

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests pernix_svc

running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

**C10**

```text
test cli_remote_error_is_token_scrubbed ... ok
test orca_closed_while_all_cli_is_unavailable ... ok
test show_failures_while_all_cli_spawn_no_status ... ok
test socket_down_cli_reachable_is_degraded_all_cli_with_floors ... ok

test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.34s

     Running tests/smoke.rs (<spec-checkout>/target/debug/build/pernix-orca/fe77d5c61d9e449e/out/smoke-fe77d5c61d9e449e)

running 2 tests
test fake_orca_bin_is_built ... ok
test fake_cli_copies_bin_and_cfg ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s

   Doc-tests pernix_orca

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

**C11**

```text
     │   └── thiserror v2.0.21
     │       └── ts-rs v12.0.1
     │           └── pernix-model v0.0.1 (*)
     └── tokio-macros v2.7.2
         └── tokio v1.54.1
             ├── hyper v1.12.0
             │   ├── hyper-util v0.1.21
             │   │   ├── pernix-api v0.0.1 (*)
             │   │   ├── (dev) pernix-cli v0.0.1 (*)
             │   │   └── (dev) pernix-daemon v0.0.1 (*)
             │   ├── (dev) pernix-api v0.0.1 (*)
             │   ├── (dev) pernix-cli v0.0.1 (*)
             │   └── (dev) pernix-daemon v0.0.1 (*)
             ├── hyper-util v0.1.21 (*)
             ├── pernix-api v0.0.1 (*)
             ├── (dev) pernix-cli v0.0.1 (*)
             ├── pernix-daemon v0.0.1 (*)
             └── pernix-engine v0.0.1 (*)

advisories ok, bans ok, licenses ok
```

**C12**

```text
  ┌─ <clone>/Cargo.lock:7:1
  │
7 │ ╭ syn 2.0.119 registry+https://github.com/rust-lang/crates.io-index
8 │ │ syn 3.0.10 registry+https://github.com/rust-lang/crates.io-index
  │ ╰────────────────────────────────────────────────────────────────┘ lock entries
  │
  ├ syn v2.0.119
    └── ts-rs-macros v12.0.1
        └── ts-rs v12.0.1
            └── pernix-model v0.0.1
  ├ syn v3.0.10
    ├── serde_derive v1.0.229
    │   └── serde v1.0.229
    │       └── pernix-model v0.0.1
    └── thiserror-impl v2.0.21
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)

bans ok
```

**C13**

```text
bans ok
```

**W1**

```text
Downloading @typescript/typescript-darwin-arm64@7.0.2: 9.27 MB/9.27 MB, done
Downloading @biomejs/cli-darwin-arm64@2.6.8: 16.72 MB/32.72 MB
Downloading @biomejs/cli-darwin-arm64@2.6.8: 28.21 MB/32.72 MB
Packages: +47
+++++++++++++++++++++++++++++++++++++++++++++++
Progress: resolved 47, reused 0, downloaded 47, added 47, done

dependencies:
+ preact 11.2.0

devDependencies:
+ @biomejs/biome 2.6.8
+ @playwright/test 1.65.0
+ @types/node 22.20.5
+ preact-render-to-string 6.8.3
+ typescript 7.0.2
+ vite 8.3.8
+ vitest 5.1.0

Done in 7.3s using pnpm v12.18.0
```

**W2**

```text
$ tsc
```

**W3**

```text
$ biome check .
Checked 493 files in 141ms. No fixes applied.
```

**W4**

```text
 ✓ src/item/seal.test.ts (4 tests) 3ms
 ✓ src/client/sse.test.ts (5 tests) 11ms
 ✓ src/annotate/mix.test.ts (2 tests) 3ms
 ✓ src/annotate/range.test.ts (5 tests) 3ms
 ✓ src/reports/cap.test.ts (3 tests) 2ms
 ✓ src/time.test.ts (9 tests) 5ms
 ✓ src/form/locks.test.ts (2 tests) 3ms
 ✓ src/form/agents.test.ts (2 tests) 2ms
 ✓ src/editor/icons.test.ts (7 tests) 3ms
 ✓ src/store.test.ts (2 tests) 2ms
 ✓ src/reports/count.test.ts (1 test) 2ms
 ✓ src/app.test.tsx (1 test) 5ms

 Test Files  80 passed (80)
      Tests  1175 passed (1175)
   Start at  12:53:50
   Duration  1.87s (transform 50%, import 24%, tests 24%, worker 2%)

    Isolate  80 workers spawned · ~79ms startup each (spawn + environment, per file)
             at least ~626ms faster with isolate: false — reuses workers across files instead of one per file
```

**W5**

```text
38377	6560	7481	assets/index-CU2z3j-4.css
30791	10001	11064	assets/ItemPage-B8OEE6kK.js
4921	1146	1314	assets/ItemPage-BVakn0LA.css
1244	410	500	assets/MarkdownEditor-DvSWKefK.css
6515	2582	2852	assets/MarkdownEditor-XjqnJg1_.js
2155	1015	1151	assets/model-4tA_HUoV.js
2132	923	1030	assets/model-BmNjY25Y.js
2486	634	777	assets/MoveTo-DfEdd6jE.css
4151	1689	1858	assets/MoveTo-DGlTdhn9.js
2017	976	1080	assets/NoteEditor-C7WWduP4.js
2879	1062	1224	assets/pre-BvU5Bzqa.js
5787	1918	2100	assets/ReportsTab-Cvt7qYHh.js
1999	529	650	assets/ReportsTab-DSvVE5Po.css
2207	831	907	assets/stages-Cy-ZYvpK.js
2690	961	1134	assets/text-DyxyOFQv.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16255	5929	6486	assets/ThreadsTab-BRbJKIoo.js
2379	605	751	assets/Toggle-BpUn9nX1.css
2719	1193	1302	assets/Toggle-D6qF0Eur.js
3703	1488	1628	assets/upload-SFcHEBNu.js
```

**W6**

```text
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                        |  50% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                |  60% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  80% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 100.1 MiB
Chrome Headless Shell 158.0.8127.18 (playwright chromium-headless-shell v1254) downloaded to <clone>/web/.cache/ms-playwright/chromium_headless_shell-1254
Downloading FFmpeg (playwright ffmpeg v1013) from https://cdn.playwright.dev/dbazure/download/playwright/builds/ffmpeg/1013/ffmpeg-mac-arm64.zip
|                                                                                |   1% of 1.4 MiB
|■■■■■■■■                                                                        |  10% of 1.4 MiB
|■■■■■■■■■■■■■■■■                                                                |  20% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■                                                        |  30% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                                |  40% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                        |  50% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                |  60% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  80% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.4 MiB
FFmpeg (playwright ffmpeg v1013) downloaded to <clone>/web/.cache/ms-playwright/ffmpeg-1013
```

**W7**

```text
·B6 board-update median 0.9 ms (0.9, 0.9, 0.9, 0.6, 0.8)
·B7 gesture start -> targets shown median 20.2 ms (36.1, 20.2, 14.4, 17.3, 24.9)
·B7 gesture start -> targets shown (moves served) median 11.5 ms (20.5, 11.2, 11.3, 11.5, 18.4)
·B9 item-click -> item-paint median 28.4 ms (49.4, 28.4, 27.9, 31.7, 27.3)
·B10 form-click -> form-paint median 33.1 ms (51.9, 30.5, 32.7, 33.4, 33.1)
·B11 form-click -> filled form-paint median 28.5 ms (47.3, 28.5, 28.2, 31.2, 26.8)
·B12 threads-click -> threads-paint median 29.3 ms (32.6, 29.3, 26.1, 27.7, 30.9)
·B13 reply-click -> post-sending median 16.3 ms (14.5, 16.3, 17.6, 23.2, 14.9)
·B14 docs-click -> docs-paint median 29.8 ms (39.0, 29.8, 29.0, 29.6, 31.1)
·B15 reports-click -> reports-paint median 31.9 ms (50.6, 32.3, 31.9, 30.6, 31.0)
·B16 selection-end -> selection-bar median 18.9 ms (33.1, 18.9, 16.0, 19.0, 18.5)
·B14 1024 KiB parse -> doc text paint median 308.5 ms (353.7, 324.8, 306.0, 305.6, 308.5)
B14 1024 KiB doc paint -> visible gutter placed median 57.7 ms (55.2, 57.7, 59.4, 63.8, 43.5)
B14 1024 KiB unit buttons in the DOM: 57
B14 64 KiB parse -> doc text paint median 25.5 ms (27.3, 24.1, 25.5, 23.8, 26.3)
B14 64 KiB doc paint -> visible gutter placed median 2.9 ms (3.0, 2.9, 2.9, 2.7, 2.9)
B14 64 KiB unit buttons in the DOM: 57
·
  78 skipped
  820 passed (1.8m)
```

**ECL**

```text
     Removed 6881 files, 5.9GiB total
```

**E1**

```text
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '<clone>/rust-toolchain.toml'
```

**E2**

```text
✓ Lockfile passes supply-chain policies (verified 2m ago)
Lockfile is up to date, resolution step is skipped
Done in 12ms using pnpm v12.18.0
```

**E3**

```text
38377	6560	7481	assets/index-CU2z3j-4.css
30791	10001	11064	assets/ItemPage-B8OEE6kK.js
4921	1146	1314	assets/ItemPage-BVakn0LA.css
1244	410	500	assets/MarkdownEditor-DvSWKefK.css
6515	2582	2852	assets/MarkdownEditor-XjqnJg1_.js
2155	1015	1151	assets/model-4tA_HUoV.js
2132	923	1030	assets/model-BmNjY25Y.js
2486	634	777	assets/MoveTo-DfEdd6jE.css
4151	1689	1858	assets/MoveTo-DGlTdhn9.js
2017	976	1080	assets/NoteEditor-C7WWduP4.js
2879	1062	1224	assets/pre-BvU5Bzqa.js
5787	1918	2100	assets/ReportsTab-Cvt7qYHh.js
1999	529	650	assets/ReportsTab-DSvVE5Po.css
2207	831	907	assets/stages-Cy-ZYvpK.js
2690	961	1134	assets/text-DyxyOFQv.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16255	5929	6486	assets/ThreadsTab-BRbJKIoo.js
2379	605	751	assets/Toggle-BpUn9nX1.css
2719	1193	1302	assets/Toggle-D6qF0Eur.js
3703	1488	1628	assets/upload-SFcHEBNu.js
```

**E4**

```text
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
   Compiling pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
   Compiling pernix-store v0.0.1 (<clone>/crates/pernix-store)
   Compiling pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
   Compiling pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
   Compiling pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.19s
```

**E5**

```text
   Compiling pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
   Compiling getrandom v0.4.3
   Compiling serde v1.0.229
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
   Compiling pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.52s
```

**E6**

```text
   Compiling pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.19s
```

**E7**

```text
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.47s
```

**E8**

```text
$ node scripts/e2e.mjs install
```

**E9**

```text
$ node scripts/e2e.mjs --config=playwright.daemon.config.ts

Running 13 tests using 3 workers
···········°·
  1 skipped
  12 passed (3.2s)
```

**R1**

```text
web/dist/index.html
       Dirty pernix-api v0.0.1 (<clone>/crates/pernix-api): the env variable PERNIX_WEB changed
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
     Running `<spec-checkout>/target/debug/build/pernix-api/64b24c936a1ca124/out/build_script_build`
     Running `<home>/.rustup/toolchains/1.100.0-aarch64-apple-darwin/bin/rustc --crate-name pernix_api --edition=2024 crates/pernix-api/src/lib.rs --error-format=json --json=diagnostic-rendered-ansi,artifacts,future-incompat,unused-externs- ... (line truncated)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.48s
```

**R2**

```text
       Fresh pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.04s
```

**R3**

```text
touch web/dist/assets/AnnotateView-D-6eNGxA.js
       Dirty pernix-api v0.0.1 (<clone>/crates/pernix-api): the file `crates/pernix-api/../../web/dist` has changed (1795690595.008764000s, 4s after last build at 1795690591.466102965s)
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
     Running `<spec-checkout>/target/debug/build/pernix-api/64b24c936a1ca124/out/build_script_build`
     Running `<home>/.rustup/toolchains/1.100.0-aarch64-apple-darwin/bin/rustc --crate-name pernix_api --edition=2024 crates/pernix-api/src/lib.rs --error-format=json --json=diagnostic-rendered-ansi,artifacts,future-incompat,unused-externs- ... (line truncated)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.39s
```

**R4**

```text
       Dirty pernix-api v0.0.1 (<clone>/crates/pernix-api): the file `crates/pernix-api/../../web/dist` is missing
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
     Running `<spec-checkout>/target/debug/build/pernix-api/64b24c936a1ca124/out/build_script_build`
warning: pernix-api@0.0.1: web/dist missing: pernixd serves the placeholder page. Run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build, then rebuild.
     Running `<home>/.rustup/toolchains/1.100.0-aarch64-apple-darwin/bin/rustc --crate-name pernix_api --edition=2024 crates/pernix-api/src/lib.rs --error-format=json --json=diagnostic-rendered-ansi,artifacts,future-incompat,unused-externs- ... (line truncated)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.38s
```

**R5**

```text
       Fresh pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.13s
web/dist/index.html
```

**X1**

```text
info: component rust-std for target x86_64-pc-windows-msvc is up to date
```

**X2**

```text
    Checking xtask v0.0.1 (<clone>/xtask)
   Compiling num-traits v0.2.19
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
   Compiling serde_derive v1.0.229
   Compiling tokio-macros v2.7.2
   Compiling clap_derive v4.6.7
    Checking proptest v1.12.0
    Checking tokio v1.54.1
    Checking clap v4.6.7
    Checking pernix-model v0.0.1 (<clone>/crates/pernix-model)
    Checking serde_urlencoded v0.7.1
    Checking axum v0.8.9
    Checking hyper v1.12.0
    Checking hyper-util v0.1.21
    Checking pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 12.45s
```

**D1**

```text
   Compiling tokio-macros v2.7.2
   Compiling clap_derive v4.6.7
   Compiling tokio v1.54.1
   Compiling clap v4.6.7
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling serde_urlencoded v0.7.1
   Compiling axum v0.8.9
   Compiling hyper v1.12.0
   Compiling hyper-util v0.1.21
   Compiling pernix-store v0.0.1 (<clone>/crates/pernix-store)
   Compiling pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
   Compiling pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
   Compiling pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `release` profile [optimized] target(s) in 36.84s
total 13400
drwxr-xr-x@  4 <user>  wheel      128 Nov 26 12:57 .
drwxr-xr-x@ 16 <user>  wheel      512 Nov 26 12:57 ..
-rwxr-xr-x@  1 <user>  wheel  2122928 Nov 26 12:57 pernix-0.0.1-aarch64-apple-darwin
-rwxr-xr-x@  1 <user>  wheel  4731584 Nov 26 12:57 pernixd-0.0.1-aarch64-apple-darwin
```

**D2**

```text
pernixd 0.0.1
pernix 0.0.1
```

**F0**

```text
Cargo.lock
Cargo.toml
clippy.toml
crates
deny-pure.toml
deny.toml
design
docs
pernix
README.md
rust-toolchain.toml
scripts
src
tests
web
xtask
```

**F1**

```text
   Compiling pernix-model v0.0.1 (<main-tree>/crates/pernix-model)
   Compiling pernix-orca v0.0.1 (<main-tree>/crates/pernix-orca)
   Compiling pernix-svc v0.0.1 (<main-tree>/crates/pernix-svc)
   Compiling pernix-rules v0.0.1 (<main-tree>/crates/pernix-rules)
   Compiling pernix-store v0.0.1 (<main-tree>/crates/pernix-store)
   Compiling pernix-engine v0.0.1 (<main-tree>/crates/pernix-engine)
   Compiling pernix-api v0.0.1 (<main-tree>/crates/pernix-api)
   Compiling pernix-daemon v0.0.1 (<main-tree>/crates/pernix-daemon)
    Finished `release` profile [optimized] target(s) in 29.95s
```

**F2**

```text
38377	6560	7481	assets/index-CU2z3j-4.css
30791	10001	11064	assets/ItemPage-B8OEE6kK.js
4921	1146	1314	assets/ItemPage-BVakn0LA.css
1244	410	500	assets/MarkdownEditor-DvSWKefK.css
6515	2582	2852	assets/MarkdownEditor-XjqnJg1_.js
2155	1015	1151	assets/model-4tA_HUoV.js
2132	923	1030	assets/model-BmNjY25Y.js
2486	634	777	assets/MoveTo-DfEdd6jE.css
4151	1689	1858	assets/MoveTo-DGlTdhn9.js
2017	976	1080	assets/NoteEditor-C7WWduP4.js
2879	1062	1224	assets/pre-BvU5Bzqa.js
5787	1918	2100	assets/ReportsTab-Cvt7qYHh.js
1999	529	650	assets/ReportsTab-DSvVE5Po.css
2207	831	907	assets/stages-Cy-ZYvpK.js
2690	961	1134	assets/text-DyxyOFQv.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16255	5929	6486	assets/ThreadsTab-BRbJKIoo.js
2379	605	751	assets/Toggle-BpUn9nX1.css
2719	1193	1302	assets/Toggle-D6qF0Eur.js
3703	1488	1628	assets/upload-SFcHEBNu.js
```

**F3**

```text
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
   Compiling pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
   Compiling pernix-store v0.0.1 (<clone>/crates/pernix-store)
   Compiling pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
   Compiling pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
   Compiling pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `release` profile [optimized] target(s) in 29.99s
```

**FCL1**

```text
     Removed 95 files, 77.1MiB total
```

**FCL2**

```text
     Removed 78 files, 76.5MiB total
```

**FCL3**

```text
     Removed 92 files, 80.4MiB total
```

**F4**

```text
   Compiling pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.82s
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.52s
```

### Footprint logs

**main**

```text
port=52339 timeout_pid=96272 pernixd_pid=96275 <scratch>/fp/main-pernixd
healthz 200
t=60s rss_kib=4736 cputime=0:00.01
load: 57 requests, 4560 bytes on the wire
t=121s (60s after load) rss_kib=4960 cputime=0:00.01
t=360s rss_kib=4992 cputime=0:00.01
idle cpu 60-360s: 0.00s / 300s = 0.0000 %
cpu 120-360s (after load): 0.00s / 240s = 0.0000 %
exit=0
```

**branch**

```text
port=52655 timeout_pid=99803 pernixd_pid=99806 <scratch>/fp/branch-pernixd
healthz 200
t=60s rss_kib=4784 cputime=0:00.03
load: 57 requests, 177978 bytes on the wire
t=121s (60s after load) rss_kib=5456 cputime=0:00.03
t=360s rss_kib=5456 cputime=0:00.03
idle cpu 60-360s: 0.00s / 300s = 0.0000 %
cpu 120-360s (after load): 0.00s / 240s = 0.0000 %
exit=0
```

### Linux

**LV0**

```text
runner
v22.18.0
info: syncing channel updates for 1.100.0-aarch64-unknown-linux-gnu
info: latest update on 2026-11-12 for version 1.100.0 (0ef1bc386 2026-11-09)
info: downloading 5 components
warn: the missing active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been auto-installed
warn: this might cause rustup commands to take longer time to finish than expected
info: you may opt out with `RUSTUP_AUTO_INSTALL=0` or `rustup set auto-install disable`
cargo-deny 0.20.2
rustup 1.29.3 (edbc831ce 2026-11-02)
info: This is the version for the rustup toolchain manager, not the rustc compiler.
info: the currently active `rustc` version is `rustc 1.100.0 (0ef1bc386 2026-11-09)`
cef44b7e15afbe1871a1663ed53b6ecdce0404fc
aarch64
```

**L1**

```text
ok 283 - parseListDocument rejects malformed lines
  ---
  duration_ms: 0.327083
  type: 'test'
  ...
# Subtest: parseBool accepts only true/false
ok 284 - parseBool accepts only true/false
  ---
  duration_ms: 0.365958
  type: 'test'
  ...
1..284
# tests 284
# suites 0
# pass 283
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 38906.997518
```

**L2**

```text
build.mjs --check: clean (1 owned plugin(s), 17 generated file(s))
```

**L3**

```text
tools OK (git, node, jq)
opencode: not found
agy: not found
```

**L4**

```text
(no output)
```

**L5**

```text
(no output)
```

**L6**

```text
info: using existing install for 1.100.0-aarch64-unknown-linux-gnu
info: the active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been installed
info: it's active because: overridden by '<repo>/rust-toolchain.toml'
info: checking for self-update (current version: 1.29.3)
```

**LV1**

```text
rustc 1.100.0 (0ef1bc386 2026-11-09)
cargo 1.100.0 (3acc79c0c 2026-11-05)
```

**L7**

```text
(no output)
```

**L8**

```text
    Checking xtask v0.0.1 (<repo>/xtask)
   Compiling pernix-api v0.0.1 (<repo>/crates/pernix-api)
   Compiling serde_derive v1.0.229
   Compiling tokio-macros v2.7.2
   Compiling clap_derive v4.6.7
warning: pernix-api@0.0.1: web/dist missing: pernixd serves the placeholder page. Run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build, then rebuild.
    Checking tokio v1.54.1
    Checking proptest v1.12.0
    Checking clap v4.6.7
    Checking pernix-model v0.0.1 (<repo>/crates/pernix-model)
    Checking serde_urlencoded v0.7.1
    Checking axum v0.8.9
    Checking hyper v1.12.0
    Checking hyper-util v0.1.21
    Checking pernix-rules v0.0.1 (<repo>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<repo>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<repo>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<repo>/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (<repo>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.30s
```

**L9**

```text
  | deserialize_with = "cow_strs"
  |
  = note: ts-rs failed to parse this attribute. It will be ignored.
warning: failed to parse serde attribute
  |
  | deserialize_with = "opt_cow"
  |
  = note: ts-rs failed to parse this attribute. It will be ignored.
warning: failed to parse serde attribute
  |
  | deserialize_with = "opt_cow"
  |
  = note: ts-rs failed to parse this attribute. It will be ignored.
    Checking pernix-rules v0.0.1 (<repo>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<repo>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<repo>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<repo>/crates/pernix-engine)
    Checking pernix-api v0.0.1 (<repo>/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<repo>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.23s
```

**L10**

```text
   Compiling libc v0.2.191
   Compiling serde_core v1.0.229
   Compiling serde_json v1.0.154
    Checking memchr v2.8.3
    Checking cpufeatures v0.3.1
    Checking getrandom v0.4.3
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (<repo>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.47s
```

**L11**

```text
    Checking pernix-orca v0.0.1 (<repo>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.31s
```

**L12**

```text
   Compiling proc-macro2 v1.0.107
   Compiling quote v1.0.47
   Compiling serde_core v1.0.229
   Compiling serde v1.0.229
   Compiling pernix-svc v0.0.1 (<repo>/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.90s
```

**L13**

```text

   Doc-tests pernix_rules

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests pernix_store

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests pernix_svc

running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
```

**L14**

```text

   Doc-tests pernix_rules

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests pernix_store

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests pernix_svc

running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
```

**L15**

```text
test show_failures_while_all_cli_spawn_no_status ... ok
test socket_down_cli_reachable_is_degraded_all_cli_with_floors ... ok
test status_shape_with_cli_missing_stays_unsupported ... ok

test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.22s

     Running tests/smoke.rs (target/debug/build/pernix-orca/dbf2c74fafa8a02c/out/smoke-dbf2c74fafa8a02c)

running 3 tests
test fake_orca_bin_is_built ... ok
test fake_cli_copies_bin_and_cfg ... ok
test fake_cli_runs_at_once_while_other_threads_fork ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.20s

   Doc-tests pernix_orca

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

**L16**

```text
     │   └── thiserror v2.0.21
     │       └── ts-rs v12.0.1
     │           └── pernix-model v0.0.1 (*)
     └── tokio-macros v2.7.2
         └── tokio v1.54.1
             ├── hyper v1.12.0
             │   ├── hyper-util v0.1.21
             │   │   ├── pernix-api v0.0.1 (*)
             │   │   ├── (dev) pernix-cli v0.0.1 (*)
             │   │   └── (dev) pernix-daemon v0.0.1 (*)
             │   ├── (dev) pernix-api v0.0.1 (*)
             │   ├── (dev) pernix-cli v0.0.1 (*)
             │   └── (dev) pernix-daemon v0.0.1 (*)
             ├── hyper-util v0.1.21 (*)
             ├── pernix-api v0.0.1 (*)
             ├── (dev) pernix-cli v0.0.1 (*)
             ├── pernix-daemon v0.0.1 (*)
             └── pernix-engine v0.0.1 (*)

advisories ok, bans ok, licenses ok
```

**L17**

```text
  ┌─ <repo>/Cargo.lock:7:1
  │
7 │ ╭ syn 2.0.119 registry+https://github.com/rust-lang/crates.io-index
8 │ │ syn 3.0.10 registry+https://github.com/rust-lang/crates.io-index
  │ ╰────────────────────────────────────────────────────────────────┘ lock entries
  │
  ├ syn v2.0.119
    └── ts-rs-macros v12.0.1
        └── ts-rs v12.0.1
            └── pernix-model v0.0.1
  ├ syn v3.0.10
    ├── serde_derive v1.0.229
    │   └── serde v1.0.229
    │       └── pernix-model v0.0.1
    └── thiserror-impl v2.0.21
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)

bans ok
```

**L18**

```text
bans ok
```

## Final run tails at 226b221

Last 20 non-empty lines per step, ANSI colour codes removed. Lines longer than 240 characters are cut. `<repo>` is the clone inside the container.

### macOS

**V0**

```text
rustc 1.100.0 (0ef1bc386 2026-11-09)
cargo 1.100.0 (3acc79c0c 2026-11-05)
v22.18.0
12.18.0
cargo-deny 0.20.2
226b2211ee1bf9fd9d70f87832d5961b3bcd3c15
_ CARGO_HOME CARGO_TARGET_DIR CI HOME LANG PATH PWD RUSTUP_HOME SHLVL TERM 
```

**CL**

```text
     Removed 0 files
```

**C1**

```text
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '<clone>/rust-toolchain.toml'
```

**C2**

```text
(no output)
```

**C3**

```text
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Checking pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Checking xtask v0.0.1 (<clone>/xtask)
warning: pernix-api@0.0.1: web/dist missing: pernixd serves the placeholder page. Run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build, then rebuild.
    Checking pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 8.43s
```

**C4**

```text
  | deserialize_with = "cow_strs"
  | 
  = note: ts-rs failed to parse this attribute. It will be ignored.
warning: failed to parse serde attribute
  | 
  | deserialize_with = "opt_cow"
  | 
  = note: ts-rs failed to parse this attribute. It will be ignored.
warning: failed to parse serde attribute
  | 
  | deserialize_with = "opt_cow"
  | 
  = note: ts-rs failed to parse this attribute. It will be ignored.
    Checking pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
    Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.99s
```

**C5**

```text
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.14s
```

**C6**

```text
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.30s
```

**C7**

```text
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.62s
```

**C8**

```text
   Doc-tests pernix_engine
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_model
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_rules
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_store
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

**C9**

```text
  | 
  | deserialize_with = "opt_cow"
  | 
  = note: ts-rs failed to parse this attribute. It will be ignored.
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_rules
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_store
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

**C10**

```text
test unchanged_tick_is_unchanged ... ok
test worker_list_page_cap_marks_workers_partial ... ok
test version_change_reprobes ... ok
test worker_list_reads_every_page ... ok
test shape_drift_routes_to_cli_degraded ... ok
test status_shape_with_cli_missing_stays_unsupported ... ok
test cli_remote_error_is_token_scrubbed ... ok
test cli_child_gets_the_resolved_user_data_dir ... ok
test orca_closed_while_all_cli_is_unavailable ... ok
test socket_down_cli_reachable_is_degraded_all_cli_with_floors ... ok
test show_failures_while_all_cli_spawn_no_status ... ok
test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.34s
     Running tests/smoke.rs (<spec-checkout>/target/debug/build/pernix-orca/fe77d5c61d9e449e/out/smoke-fe77d5c61d9e449e)
running 2 tests
test fake_orca_bin_is_built ... ok
test fake_cli_copies_bin_and_cfg ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

**C11**

```text
     ├── thiserror-impl v2.0.21
     │   └── thiserror v2.0.21
     │       └── ts-rs v12.0.1
     │           └── pernix-model v0.0.1 (*)
     └── tokio-macros v2.7.2
         └── tokio v1.54.1
             ├── hyper v1.12.0
             │   ├── hyper-util v0.1.21
             │   │   ├── pernix-api v0.0.1 (*)
             │   │   ├── (dev) pernix-cli v0.0.1 (*)
             │   │   └── (dev) pernix-daemon v0.0.1 (*)
             │   ├── (dev) pernix-api v0.0.1 (*)
             │   ├── (dev) pernix-cli v0.0.1 (*)
             │   └── (dev) pernix-daemon v0.0.1 (*)
             ├── hyper-util v0.1.21 (*)
             ├── pernix-api v0.0.1 (*)
             ├── (dev) pernix-cli v0.0.1 (*)
             ├── pernix-daemon v0.0.1 (*)
             └── pernix-engine v0.0.1 (*)
advisories ok, bans ok, licenses ok
```

**C12**

```text
warning[duplicate]: found 2 duplicate entries for crate 'syn'
  ┌─ <clone>/Cargo.lock:7:1
  │  
7 │ ╭ syn 2.0.119 registry+https://github.com/rust-lang/crates.io-index
8 │ │ syn 3.0.10 registry+https://github.com/rust-lang/crates.io-index
  │ ╰────────────────────────────────────────────────────────────────┘ lock entries
  │  
  ├ syn v2.0.119
    └── ts-rs-macros v12.0.1
        └── ts-rs v12.0.1
            └── pernix-model v0.0.1
  ├ syn v3.0.10
    ├── serde_derive v1.0.229
    │   └── serde v1.0.229
    │       └── pernix-model v0.0.1
    └── thiserror-impl v2.0.21
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
```

**C13**

```text
bans ok
```

**CD**

```text
web/dist absent
```

**W1**

```text
Downloading @biomejs/cli-darwin-arm64@2.6.8: 2.90 MB/32.72 MB
Downloading @biomejs/cli-darwin-arm64@2.6.8: 5.41 MB/32.72 MB
✓ Lockfile passes supply-chain policies (106 entries in 4s)
Lockfile is up to date, resolution step is skipped
Downloading @typescript/typescript-darwin-arm64@7.0.2: 9.08 MB/9.27 MB
Downloading @biomejs/cli-darwin-arm64@2.6.8: 23.72 MB/32.72 MB
Packages: +47
+++++++++++++++++++++++++++++++++++++++++++++++
Progress: resolved 47, reused 0, downloaded 47, added 47, done
dependencies:
+ preact 11.2.0
devDependencies:
+ @biomejs/biome 2.6.8
+ @playwright/test 1.65.0
+ @types/node 22.20.5
+ preact-render-to-string 6.8.3
+ typescript 7.0.2
+ vite 8.3.8
+ vitest 5.1.0
Done in 7.3s using pnpm v12.18.0
```

**W2**

```text
$ tsc
```

**W3**

```text
$ biome check .
Checked 493 files in 117ms. No fixes applied.
```

**W4**

```text
 ✓ src/item/seal.test.ts (4 tests) 3ms
 ✓ src/client/sse.test.ts (5 tests) 9ms
 ✓ src/client/api-guard.test.ts (2 tests) 37ms
 ✓ scripts/check-pm.test.mjs (3 tests) 34ms
 ✓ src/annotate/mix.test.ts (2 tests) 6ms
 ✓ src/annotate/range.test.ts (5 tests) 3ms
 ✓ src/reports/cap.test.ts (3 tests) 2ms
 ✓ src/time.test.ts (9 tests) 6ms
 ✓ src/form/locks.test.ts (2 tests) 2ms
 ✓ src/editor/icons.test.ts (7 tests) 3ms
 ✓ src/form/agents.test.ts (2 tests) 2ms
 ✓ src/store.test.ts (2 tests) 2ms
 ✓ src/reports/count.test.ts (1 test) 2ms
 ✓ src/app.test.tsx (1 test) 5ms
 Test Files  80 passed (80)
      Tests  1176 passed (1176)
   Start at  14:20:11
   Duration  1.85s (transform 51%, tests 24%, import 23%, worker 2%)
    Isolate  80 workers spawned · ~78ms startup each (spawn + environment, per file)
             at least ~617ms faster with isolate: false — reuses workers across files instead of one per file
```

**W5**

```text
38377	6560	7481	assets/index-CU2z3j-4.css
30791	10001	11064	assets/ItemPage-B8OEE6kK.js
4921	1146	1314	assets/ItemPage-BVakn0LA.css
1244	410	500	assets/MarkdownEditor-DvSWKefK.css
6515	2582	2852	assets/MarkdownEditor-XjqnJg1_.js
2155	1015	1151	assets/model-4tA_HUoV.js
2132	923	1030	assets/model-BmNjY25Y.js
2486	634	777	assets/MoveTo-DfEdd6jE.css
4151	1689	1858	assets/MoveTo-DGlTdhn9.js
2017	976	1080	assets/NoteEditor-C7WWduP4.js
2879	1062	1224	assets/pre-BvU5Bzqa.js
5787	1918	2100	assets/ReportsTab-Cvt7qYHh.js
1999	529	650	assets/ReportsTab-DSvVE5Po.css
2207	831	907	assets/stages-Cy-ZYvpK.js
2690	961	1134	assets/text-DyxyOFQv.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16255	5929	6486	assets/ThreadsTab-BRbJKIoo.js
2379	605	751	assets/Toggle-BpUn9nX1.css
2719	1193	1302	assets/Toggle-D6qF0Eur.js
3703	1488	1628	assets/upload-SFcHEBNu.js
```

**W6**

```text
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                        |  50% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                |  60% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  80% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 100.1 MiB
Chrome Headless Shell 158.0.8127.18 (playwright chromium-headless-shell v1254) downloaded to <clone>/web/.cache/ms-playwright/chromium_headless_shell-1254
Downloading FFmpeg (playwright ffmpeg v1013) from https://cdn.playwright.dev/dbazure/download/playwright/builds/ffmpeg/1013/ffmpeg-mac-arm64.zip
|                                                                                |   1% of 1.4 MiB
|■■■■■■■■                                                                        |  10% of 1.4 MiB
|■■■■■■■■■■■■■■■■                                                                |  20% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■                                                        |  30% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                                |  40% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                        |  50% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                |  60% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  80% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 1.4 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.4 MiB
FFmpeg (playwright ffmpeg v1013) downloaded to <clone>/web/.cache/ms-playwright/ffmpeg-1013
```

**W7**

```text
·B6 board-update median 0.9 ms (1.2, 0.7, 0.9, 0.9, 0.8)
·B7 gesture start -> targets shown median 17.9 ms (45.5, 14.5, 17.9, 14.5, 20.3)
·B7 gesture start -> targets shown (moves served) median 16.8 ms (18.1, 16.7, 16.8, 16.8, 16.8)
·B9 item-click -> item-paint median 28.7 ms (47.9, 25.7, 24.7, 35.0, 28.7)
·B10 form-click -> form-paint median 35.0 ms (37.1, 30.4, 32.2, 35.0, 35.4)
·B11 form-click -> filled form-paint median 31.2 ms (51.8, 33.5, 27.6, 29.8, 31.2)
·B12 threads-click -> threads-paint median 31.0 ms (32.5, 35.9, 30.9, 29.2, 31.0)
·B13 reply-click -> post-sending median 15.6 ms (14.3, 21.0, 18.6, 15.1, 15.6)
·B14 docs-click -> docs-paint median 30.9 ms (32.2, 28.9, 30.9, 33.0, 30.1)
·B15 reports-click -> reports-paint median 33.1 ms (53.7, 33.1, 31.8, 31.0, 33.1)
·B16 selection-end -> selection-bar median 15.7 ms (15.7, 17.1, 13.1, 13.5, 17.5)
·B14 1024 KiB parse -> doc text paint median 333.9 ms (366.1, 367.8, 309.0, 324.1, 333.9)
B14 1024 KiB doc paint -> visible gutter placed median 41.0 ms (33.8, 45.1, 34.5, 42.1, 41.0)
B14 1024 KiB unit buttons in the DOM: 57
B14 64 KiB parse -> doc text paint median 24.6 ms (25.3, 24.6, 21.2, 26.1, 22.3)
B14 64 KiB doc paint -> visible gutter placed median 3.2 ms (3.2, 3.0, 14.5, 2.9, 8.5)
B14 64 KiB unit buttons in the DOM: 57
·
  78 skipped
  820 passed (1.8m)
```

**ECL**

```text
     Removed 6881 files, 5.9GiB total
```

**E1**

```text
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '<clone>/rust-toolchain.toml'
```

**E2**

```text
✓ Lockfile passes supply-chain policies (verified 2m ago)
Lockfile is up to date, resolution step is skipped
Done in 12ms using pnpm v12.18.0
```

**E3**

```text
38377	6560	7481	assets/index-CU2z3j-4.css
30791	10001	11064	assets/ItemPage-B8OEE6kK.js
4921	1146	1314	assets/ItemPage-BVakn0LA.css
1244	410	500	assets/MarkdownEditor-DvSWKefK.css
6515	2582	2852	assets/MarkdownEditor-XjqnJg1_.js
2155	1015	1151	assets/model-4tA_HUoV.js
2132	923	1030	assets/model-BmNjY25Y.js
2486	634	777	assets/MoveTo-DfEdd6jE.css
4151	1689	1858	assets/MoveTo-DGlTdhn9.js
2017	976	1080	assets/NoteEditor-C7WWduP4.js
2879	1062	1224	assets/pre-BvU5Bzqa.js
5787	1918	2100	assets/ReportsTab-Cvt7qYHh.js
1999	529	650	assets/ReportsTab-DSvVE5Po.css
2207	831	907	assets/stages-Cy-ZYvpK.js
2690	961	1134	assets/text-DyxyOFQv.js
3394	803	956	assets/ThreadsTab-Bm43a2pk.css
16255	5929	6486	assets/ThreadsTab-BRbJKIoo.js
2379	605	751	assets/Toggle-BpUn9nX1.css
2719	1193	1302	assets/Toggle-D6qF0Eur.js
3703	1488	1628	assets/upload-SFcHEBNu.js
```

**E4**

```text
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
   Compiling pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
   Compiling pernix-store v0.0.1 (<clone>/crates/pernix-store)
   Compiling pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
   Compiling pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
   Compiling pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.05s
```

**E5**

```text
   Compiling pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.34s
```

**E6**

```text
   Compiling pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.18s
```

**E7**

```text
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.54s
```

**E8**

```text
$ node scripts/e2e.mjs install
```

**E9**

```text
$ node scripts/e2e.mjs --config=playwright.daemon.config.ts
Running 13 tests using 3 workers
···········°·
  1 skipped
  12 passed (3.3s)
```

**K1**

```text
ok 285 - parseListDocument rejects malformed lines
  ---
  duration_ms: 0.25
  type: 'test'
  ...
# Subtest: parseBool accepts only true/false
ok 286 - parseBool accepts only true/false
  ---
  duration_ms: 0.306625
  type: 'test'
  ...
1..286
# tests 286
# suites 0
# pass 285
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 89664.727542
```

**K2**

```text
build.mjs --check: clean (1 owned plugin(s), 17 generated file(s))
```

**K3**

```text
tools OK (git, node, jq)
opencode: not found
agy: not found
```

**K4**

```text
(no output)
```

**K5**

```text
(no output)
```

**X1**

```text
info: component rust-std for target x86_64-pc-windows-msvc is up to date
```

**X2**

```text
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Checking pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Checking xtask v0.0.1 (<clone>/xtask)
    Checking pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 8.02s
```

**D1**

```text
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
   Compiling pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
   Compiling pernix-store v0.0.1 (<clone>/crates/pernix-store)
   Compiling pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
   Compiling pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
   Compiling pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `release` profile [optimized] target(s) in 32.37s
total 13400
drwxr-xr-x@  4 <user>  wheel      128 Nov 26 14:24 .
drwxr-xr-x@ 11 <user>  wheel      352 Nov 26 14:24 ..
-rwxr-xr-x@  1 <user>  wheel  2122928 Nov 26 14:24 pernix-0.0.1-aarch64-apple-darwin
-rwxr-xr-x@  1 <user>  wheel  4731584 Nov 26 14:24 pernixd-0.0.1-aarch64-apple-darwin
```

**D2**

```text
pernixd 0.0.1
pernix 0.0.1
```

### Linux

**LV0**

```text
runner
v22.18.0
info: syncing channel updates for 1.100.0-aarch64-unknown-linux-gnu
info: latest update on 2026-11-12 for version 1.100.0 (0ef1bc386 2026-11-09)
info: downloading 5 components
warn: the missing active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been auto-installed
warn: this might cause rustup commands to take longer time to finish than expected
info: you may opt out with `RUSTUP_AUTO_INSTALL=0` or `rustup set auto-install disable`
cargo-deny 0.20.2
rustup 1.29.3 (edbc831ce 2026-11-02)
info: This is the version for the rustup toolchain manager, not the rustc compiler.
info: the currently active `rustc` version is `rustc 1.100.0 (0ef1bc386 2026-11-09)`
226b2211ee1bf9fd9d70f87832d5961b3bcd3c15
aarch64
```

**L1**

```text
ok 285 - parseListDocument rejects malformed lines
  ---
  duration_ms: 0.374583
  type: 'test'
  ...
# Subtest: parseBool accepts only true/false
ok 286 - parseBool accepts only true/false
  ---
  duration_ms: 0.40225
  type: 'test'
  ...
1..286
# tests 286
# suites 0
# pass 285
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 39177.542268
```

**L2**

```text
build.mjs --check: clean (1 owned plugin(s), 17 generated file(s))
```

**L3**

```text
tools OK (git, node, jq)
opencode: not found
agy: not found
```

**L4**

```text
(no output)
```

**L5**

```text
(no output)
```

**L6**

```text
info: using existing install for 1.100.0-aarch64-unknown-linux-gnu
info: the active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been installed
info: it's active because: overridden by '<repo>/rust-toolchain.toml'
```

**LV1**

```text
rustc 1.100.0 (0ef1bc386 2026-11-09)
cargo 1.100.0 (3acc79c0c 2026-11-05)
```

**L7**

```text
(no output)
```

**L8**

```text
    Checking xtask v0.0.1 (<repo>/xtask)
   Compiling pernix-api v0.0.1 (<repo>/crates/pernix-api)
   Compiling serde_derive v1.0.229
   Compiling tokio-macros v2.7.2
   Compiling clap_derive v4.6.7
warning: pernix-api@0.0.1: web/dist missing: pernixd serves the placeholder page. Run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build, then rebuild.
    Checking proptest v1.12.0
    Checking tokio v1.54.1
    Checking clap v4.6.7
    Checking pernix-model v0.0.1 (<repo>/crates/pernix-model)
    Checking serde_urlencoded v0.7.1
    Checking axum v0.8.9
    Checking hyper v1.12.0
    Checking hyper-util v0.1.21
    Checking pernix-rules v0.0.1 (<repo>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<repo>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<repo>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<repo>/crates/pernix-engine)
    Checking pernix-daemon v0.0.1 (<repo>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.79s
```

**L9**

```text
  | deserialize_with = "cow_strs"
  | 
  = note: ts-rs failed to parse this attribute. It will be ignored.
warning: failed to parse serde attribute
  | 
  | deserialize_with = "opt_cow"
  | 
  = note: ts-rs failed to parse this attribute. It will be ignored.
warning: failed to parse serde attribute
  | 
  | deserialize_with = "opt_cow"
  | 
  = note: ts-rs failed to parse this attribute. It will be ignored.
    Checking pernix-rules v0.0.1 (<repo>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<repo>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<repo>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<repo>/crates/pernix-engine)
    Checking pernix-api v0.0.1 (<repo>/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<repo>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 11.38s
```

**L10**

```text
   Compiling libc v0.2.191
   Compiling serde_core v1.0.229
   Compiling serde_json v1.0.154
    Checking memchr v2.8.3
    Checking cpufeatures v0.3.1
    Checking getrandom v0.4.3
    Checking sha2 v0.11.1
    Checking rand v0.10.4
    Checking proptest v1.12.0
    Checking pernix-orca v0.0.1 (<repo>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.13s
```

**L11**

```text
    Checking pernix-orca v0.0.1 (<repo>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.28s
```

**L12**

```text
   Compiling proc-macro2 v1.0.107
   Compiling quote v1.0.47
   Compiling serde_core v1.0.229
   Compiling serde v1.0.229
   Compiling pernix-svc v0.0.1 (<repo>/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.75s
```

**L13**

```text
   Doc-tests pernix_engine
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_model
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_rules
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_store
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
```

**L14**

```text
  | 
  | deserialize_with = "opt_cow"
  | 
  = note: ts-rs failed to parse this attribute. It will be ignored.
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_rules
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_store
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests pernix_svc
running 2 tests
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok
test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
```

**L15**

```text
test unchanged_tick_is_unchanged ... ok
test worker_list_reads_every_page ... ok
test version_change_reprobes ... ok
test worker_list_page_cap_marks_workers_partial ... ok
test cli_remote_error_is_token_scrubbed ... ok
test cli_child_gets_the_resolved_user_data_dir ... ok
test orca_closed_while_all_cli_is_unavailable ... ok
test show_failures_while_all_cli_spawn_no_status ... ok
test socket_down_cli_reachable_is_degraded_all_cli_with_floors ... ok
test status_shape_with_cli_missing_stays_unsupported ... ok
test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s
     Running tests/smoke.rs (target/debug/build/pernix-orca/e0cb560611d94dfc/out/smoke-e0cb560611d94dfc)
running 3 tests
test fake_orca_bin_is_built ... ok
test fake_cli_copies_bin_and_cfg ... ok
test fake_cli_runs_at_once_while_other_threads_fork ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.12s
   Doc-tests pernix_orca
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

**L16**

```text
     ├── thiserror-impl v2.0.21
     │   └── thiserror v2.0.21
     │       └── ts-rs v12.0.1
     │           └── pernix-model v0.0.1 (*)
     └── tokio-macros v2.7.2
         └── tokio v1.54.1
             ├── hyper v1.12.0
             │   ├── hyper-util v0.1.21
             │   │   ├── pernix-api v0.0.1 (*)
             │   │   ├── (dev) pernix-cli v0.0.1 (*)
             │   │   └── (dev) pernix-daemon v0.0.1 (*)
             │   ├── (dev) pernix-api v0.0.1 (*)
             │   ├── (dev) pernix-cli v0.0.1 (*)
             │   └── (dev) pernix-daemon v0.0.1 (*)
             ├── hyper-util v0.1.21 (*)
             ├── pernix-api v0.0.1 (*)
             ├── (dev) pernix-cli v0.0.1 (*)
             ├── pernix-daemon v0.0.1 (*)
             └── pernix-engine v0.0.1 (*)
advisories ok, bans ok, licenses ok
```

**L17**

```text
warning[duplicate]: found 2 duplicate entries for crate 'syn'
  ┌─ <repo>/Cargo.lock:7:1
  │  
7 │ ╭ syn 2.0.119 registry+https://github.com/rust-lang/crates.io-index
8 │ │ syn 3.0.10 registry+https://github.com/rust-lang/crates.io-index
  │ ╰────────────────────────────────────────────────────────────────┘ lock entries
  │  
  ├ syn v2.0.119
    └── ts-rs-macros v12.0.1
        └── ts-rs v12.0.1
            └── pernix-model v0.0.1
  ├ syn v3.0.10
    ├── serde_derive v1.0.229
    │   └── serde v1.0.229
    │       └── pernix-model v0.0.1
    └── thiserror-impl v2.0.21
        └── thiserror v2.0.21
            └── ts-rs v12.0.1
                └── pernix-model v0.0.1 (*)
bans ok
```

**L18**

```text
bans ok
```

