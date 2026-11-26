# CI evidence (final head)

Commit: `a857308238c1c22c4867771ba2819365ab018b82` (spec branch head after review round 1: `49016e9` release.yml split, `a68897f` bootstrap fd 3 and flag skip, `a4b01c2` ps1 redirect, `da8e423` xtask dist, `0e92a20` .gitattributes, `6a50cfa` and `ee6f9be` pernix-cli purge hint and help, plus design and journal commits), run from a fresh `git clone --no-hardlinks` of the spec worktree, checked out detached.
Date: 2026-11-26
Status: every step exits 0. No GitHub workflow ran (CI ruling: GitHub refuses macOS jobs for billing, human ruling O1). Every step below is a local run of the same command.

Earlier run: the task 8 run on `4728a2c` also exited 0 on every step (Mac cargo 1430/0/5 and 1454/0/7, pernix-orca 236/0/0; Linux cargo 1431/0/4 and 1455/0/6, pernix-orca 237/0/0; vitest 1171 passed; playwright 820 passed, 78 skipped; node L2 275 pass, 1 skipped; bootstrap 28 pass, 1 skipped, and 29/29 with real binaries; ps1 13/13). That run is replaced by the one below.

## Environment

| Leg | rustc | cargo | node | pnpm | cargo-deny | other |
|---|---|---|---|---|---|---|
| macOS host (aarch64, AC power) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | 12.18.0 | 0.20.2 | rustup 1.29.3, perl 5.34.1 (timeouts), ruby 2.6.10p210 (E1d), docker 29.9.2 |
| Linux (`ubuntu:24.04` container, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | n/a | 0.20.2 | rustup 1.29.3, `/bin/sh` = dash |
| ps1 (`mcr.microsoft.com/powershell@sha256:663a172849444279d8e7b50e19977b6e42380eae6856bdc8931ca08e2e03e92a`, lts-ubuntu-22.04, linux/amd64 emulated) | n/a | n/a | n/a | n/a | n/a | pwsh 7.4.7 |

macOS:
- The runner script started with `unset CLAUDE_CONFIG_DIR` and one `unset` per `ORCA_*` name in the parent env (30 names), and ran under `caffeinate -s` on AC power.
- Every step ran as `env -i HOME=<scratch>/home TMPDIR=<scratch>/tmp LANG=en_US.UTF-8 TERM=dumb PATH=<shim>:~/.cargo/bin:<node 22.18.0 bin>:/usr/bin:/bin:/usr/sbin:/sbin RUSTUP_HOME=~/.rustup CARGO_HOME=~/.cargo CARGO_TARGET_DIR=<scratch>/target perl -e 'alarm shift; exec @ARGV' <bound> bash -c '<command>'`. The environment had no `ORCA_*`, no `CLAUDE_*` and no `PERNIX_*` variables (V0 tail), except the steps that set `PERNIX_LIVE_SVC=1` (compile and `dist` only) or `PERNIX_TEST_REAL_BIN_DIR` (E5c).
- `CARGO_TARGET_DIR` was a fresh scratch dir, so no `cargo clean -p` was needed and no other worktree's build was used.
- pnpm: the web steps ran the cached pnpm 12.18.0 launcher (the `packageManager` pin) through a scratch PATH shim (`exec node <corepack cache>/pnpm/12.18.0/bin/pnpm.mjs "$@"`). No npm or npx.
- Tails show the clone as `<clone>`, the scratch dir as `<scratch>` and the home dir as `~`.

Linux:
- Method of `docs/specs/2026-11-23-service/ci-evidence.md`: no mounts, no host env, no sockets. The clone (with `.git`) was copied in with `docker cp` as a tar made with `COPYFILE_DISABLE=1 --no-xattrs --no-mac-metadata` (0 AppleDouble entries).
- Setup (LS, 42 s) ran as root: apt (`jq`, `build-essential`, `git`, `curl`, `xz-utils`, `pkg-config`, `sudo`, `ca-certificates`, `file`), the node 22.18.0 tarball, the cargo-deny 0.20.2 release binary, rustup 1.29.3 (`rustup-init` from the 1.29.3 archive) for user `runner` with no default toolchain. Setup exited 0.
- `check` step 3 (`sudo apt-get install -y jq`) ran as root without `sudo` (`runner` has no sudoers entry): exit 0, `jq is already the newest version (1.7.1-3ubuntu0.24.04.2)`. Every other step ran as the non-root user `runner` through `docker exec -u runner` under `env -i HOME=/home/runner USER=runner LANG=C.UTF-8 PATH=/home/runner/.cargo/bin:/usr/local/bin:/usr/bin:/bin`, each step under `timeout <bound>`.
- The rust-toolchain.toml toolchain was installed by rustup's auto-install during LV (`rustup -V` in the repo, 18 s), so L7 `rustup toolchain install` reports `using existing install`.

Test totals are summed over every `test result:` line (cargo) or taken from the runner summary (node, vitest, playwright, pwsh).

## Totals per platform

| Platform | Suite | Passed | Failed | Ignored/skipped |
|---|---|---|---|---|
| macOS | cargo C8 + C9 + C10 | 3126 (1433 + 1457 + 236) | 0 | 12 (5 + 7 + 0) |
| macOS | vitest W4 | 1171 | 0 | 0 |
| macOS | playwright W7 | 820 | 0 | 78 |
| macOS | node E1a + E5a + E5c | 98 (37 + 30 + 31) | 0 | 1 (E5a `real binaries`) |
| Linux | cargo L14 + L15 + L16 | 3129 (1434 + 1458 + 237) | 0 | 10 (4 + 6 + 0) |
| Linux | node L2 + E3j | 311 (281 + 30) | 0 | 2 (`real binaries`) |
| ps1 (pwsh in Linux image) | E6 | 14 | 0 | 0 |
| Windows | none run | 0 | 0 | 0 (cross-clippy only, not proven) |

## macOS `cargo (macos-15)` job

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| C1 | `rustup toolchain install` | 0 | 1s |  |
| C2 | `cargo fmt --all --check` | 0 | 1s |  |
| C3 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 14s |  |
| C4 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 14s |  |
| C5 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 2s |  |
| C6 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 1s |  |
| C7 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 4s |  |
| C8 | `cargo test --workspace --locked` | 0 | 646s | 135 result lines: passed 1433, failed 0, ignored 5 |
| C9 | `cargo test --workspace --all-features --locked` | 0 | 639s | 136 result lines: passed 1457, failed 0, ignored 7 |
| C10 | `cargo test -p pernix-orca --all-features --locked` | 0 | 22s | 15 result lines: passed 236, failed 0, ignored 0 |
| C11 | `cargo deny --locked check advisories licenses bans` | 0 | 1s |  |
| C12 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  |
| C13 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  |

## macOS `web (macos-15)` job (cwd `web/`, headless)

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| W1i | `pnpm install --frozen-lockfile` | 0 | 7s |  |
| W2 | `pnpm run typecheck` | 0 | 1s |  |
| W3 | `pnpm run lint` | 0 | 2s |  |
| W4 | `pnpm test` | 0 | 3s | vitest: 79 files, 1171 passed, 0 failed |
| W5 | `pnpm run build` | 0 | 1s | entry 39990 B (budget 40960) |
| W6 | `pnpm run e2e:install` | 0 | 13s |  |
| W7 | `pnpm run e2e` | 0 | 107s | playwright: 820 passed, 78 skipped, 0 failed |

## Linux `check` and `cargo (ubuntu-24.04)` jobs (`ubuntu:24.04`, user `runner`)

| # | Command | Exit | Time | Test totals |
|---|---|---|---|---|
| L1 | `apt-get install -y jq` (root, for `sudo apt-get install -y jq`) | 0 | 1s |  |
| L2 | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | 0 | 40s | tests 282, pass 281, fail 0, skipped 1 (`real binaries`, no `PERNIX_TEST_REAL_BIN_DIR`) |
| L3 | `node scripts/build.mjs --check` | 0 | 0s |  |
| L4 | `sh scripts/install.sh --check-tools` | 0 | 0s |  |
| L5 | `sh -n scripts/install.sh` | 0 | 0s |  |
| L6 | `sh -n src/pernix/bin/pernix-bootstrap` | 0 | 0s |  |
| L7 | `rustup toolchain install` | 0 | 0s |  |
| L8 | `cargo fmt --all --check` | 0 | 2s |  |
| L9 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 15s |  |
| L10 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 14s |  |
| L11 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 2s |  |
| L12 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 1s |  |
| L13 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 3s |  |
| L14 | `cargo test --workspace --locked` | 0 | 581s | 135 result lines: passed 1434, failed 0, ignored 4 |
| L15 | `cargo test --workspace --all-features --locked` | 0 | 576s | 136 result lines: passed 1458, failed 0, ignored 6 |
| L16 | `cargo test -p pernix-orca --all-features --locked` | 0 | 20s | 15 result lines: passed 237, failed 0, ignored 0 |
| L17 | `cargo deny --locked check advisories licenses bans` | 0 | 2s |  |
| L18 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  |
| L19 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 1s |  |

## Windows (cross-clippy only, not proven)

| # | Command | Exit | Time |
|---|---|---|---|
| X1 | `cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc --locked -- -D warnings` | 0 | 14s |

Compile check only. No Windows binary was built or run, and no Windows test ran. The `cargo (windows-2025)` and `web (windows-2025)` jobs are not proven.

## Release evidence E1-E7

`<s>` is the scratch dir. Workspace version 0.0.1.

| # | Step | Command | Exit | Time | Result |
|---|---|---|---|---|---|
| E1a | E1 static (R9.1) | `node --test tests/unit/release-workflow.test.mjs tests/unit/build.test.mjs` | 0 | 1s | tests 37, pass 37, fail 0 |
| E1b | E1 | `node scripts/build.mjs --check` | 0 | 0s | `clean (1 owned plugin(s), 17 generated file(s))` |
| E1c | E1 | `sh -n` on `src/pernix/bin/pernix-bootstrap`, `src/pernix/hooks/bin/bootstrap.sh`, `src/pernix/hooks/bin/pernix-bin.sh` | 0 | 0s | all three ok |
| E1d | E1 | `/usr/bin/ruby -ryaml -e 'YAML.load_file(ARGV[0])' .github/workflows/release.yml` | 0 | 0s | parses |
| E2a | E2 macOS arm64 (R9.2) | `cargo xtask dist --target aarch64-apple-darwin --version 0.0.1 --out <s>/e2/dist` | 0 | 38s | release build, `PERNIX_LIVE_SVC=1` set by xtask |
| E2b | E2 | `cargo xtask sums --version 0.0.1 --dir <s>/e2/dist --target aarch64-apple-darwin` | 0 | 0s | 2 lines |
| E2c | E2 | `(cd <s>/e2/dist && shasum -a 256 -c SHA256SUMS)` | 0 | 0s | both `OK` |
| E2d | E2 | `cargo xtask manifest --sums <s>/e2/dist/SHA256SUMS --version 0.0.1 --url-base http://127.0.0.1:1 --out <s>/e2/dist/manifest.txt --target aarch64-apple-darwin` | 0 | 0s | `format 1`, `version 0.0.1`, 2 asset lines |
| E2e | E2 | both binaries `--version`; `file`; `codesign -v pernixd-…` | 0 | 1s | `pernix 0.0.1`, `pernixd 0.0.1`, Mach-O arm64, signature valid. Live binaries ran `--version` only (R8.4) |
| E3a | E3 Linux (R9.3) | `rustup target add aarch64-unknown-linux-musl x86_64-unknown-linux-musl` | 0 | 11s |  |
| E3b | E3 | `cargo xtask dist --target aarch64-unknown-linux-musl --version 0.0.1 --out /work/s/dist` | 0 | 36s |  |
| E3c | E3 | `cargo xtask dist --target x86_64-unknown-linux-musl --version 0.0.1 --out /work/s/dist` | 0 | 33s | cross-linked with `rust-lld` |
| E3d | E3 | `cargo xtask sums --version 0.0.1 --dir /work/s/dist --target aarch64-unknown-linux-musl --target x86_64-unknown-linux-musl` | 0 | 0s | 4 lines |
| E3e | E3 | `(cd /work/s/dist && sha256sum -c SHA256SUMS)` | 0 | 0s | 4 × `OK` |
| E3f | E3 | `cargo xtask manifest … --url-base http://127.0.0.1:1 … --target aarch64-unknown-linux-musl --target x86_64-unknown-linux-musl` | 0 | 0s | `format 1`, `version 0.0.1`, 4 asset lines |
| E3g | E3 | aarch64 `pernix --version`, `pernixd --version` | 0 | 1s | `pernix 0.0.1`, `pernixd 0.0.1` (live, `--version` only) |
| E3h | E3 | `ldd` + `file` on both aarch64 binaries | 0 | 0s | `not a dynamic executable`, `statically linked` |
| E3i | E3 | ELF `e_machine` (`od -An -tx2 -j18 -N2`, asserted `003e`) + `file` on both x86_64 binaries | 0 | 0s | `0x003e`, `static-pie linked`. Built only, not run |
| E3j | E3 / R9.7 | `node --test tests/integration/bootstrap.test.mjs` (`/bin/sh` = dash) | 0 | 12s | tests 31, pass 30, fail 0, skipped 1 (`real binaries`) |
| E4a | E4 (R9.4) | `rustup target add x86_64-apple-darwin aarch64-pc-windows-msvc x86_64-pc-windows-msvc` | 0 | 0s | std only, already up to date |
| E4b | E4 | `PERNIX_LIVE_SVC=1 cargo clippy --target x86_64-apple-darwin -p pernix-cli -p pernix-daemon --locked -- -D warnings` | 0 | 8s | cross-check only, not proven |
| E4c | E4 | same, `--target x86_64-pc-windows-msvc` | 0 | 3s | cross-check only, not proven |
| E4d | E4 | same, `--target aarch64-pc-windows-msvc` | 0 | 7s | cross-check only, not proven |
| E5a | E5 bootstrap Mac (R9.5) | `node --test tests/integration/bootstrap.test.mjs` | 0 | 26s | tests 31, pass 30, fail 0, skipped 1 (`real binaries`) |
| E5b | E5 | `cargo build --release --locked -p pernix-cli -p pernix-daemon && cargo build --locked -p pernix-orca --features fake --bin fake-orca && cargo build --locked -p pernix-store --features fake --bin fake-gh`, copied to `<s>/realbin` | 0 | 42s | non-live; `pernixd 0.0.1` |
| E5c | E5 (R9.6) | `PERNIX_TEST_REAL_BIN_DIR=<s>/realbin node --test tests/integration/bootstrap.test.mjs` | 0 | 29s | tests 31, pass 31, fail 0, skipped 0; `real binaries` reached `pernix daemon install --from <staging>` under `PERNIX_SVC_FAKE` |
| E6 | E6 ps1 (R9.7) | `docker create --name pxev-ps1 --network none <pwsh image>@sha256:663a1728… pwsh -NoProfile -File /work/repo/tests/integration/bootstrap-ps1.test.ps1`; `docker cp` clean tar to `/work/repo`; `docker start -a` | 0 | 38s | 14/14 passed (fresh, idempotent, upgrade, never downgrade, bad checksum, missing checksum, 404, drop mid-body, redirect to http refused, stalled body hits deadline, install start failure, unsupported, exit 75, path only skipped off Windows). Script logic only: real Windows not proven |
| E7 | E7 cleanup (R9.8) | see below | 0 |  | `~/.pernix`, `~/.local/bin`, `~/Library/LaunchAgents` unchanged; `~/.claude` see below |

R5 NFR timing (measured on the Mac in E5a and E5c, also in the container in E3j and L2): `idempotent rerun` asserts the best of three up-to-date runs < 200 ms (no network, one `pernixd --version`), and `hook backgrounds the install`, `hook with network down`, `hung probe` and `hung probe with child keeps no hook stdout` assert the hook returns < 1000 ms. All passed. `deadline` (shortened `PERNIX_BOOTSTRAP_DEADLINE_S` against a stalled server) passed.

R8.4: live-built binaries (E2, E3) ran only `--version`. Only the non-live E5b binaries ran `daemon install`, `daemon stop`, under `PERNIX_SVC_FAKE` with a scratch HOME.

### E7 cleanup

- Real HOME check: a listing (path, mtime, ctime, mode; depth 1) of `~/.pernix`, `~/.local/bin`, `~/Library/LaunchAgents` and `~/.claude` was taken before V0 and after E6 (59 lines each). No line under `~/.pernix`, `~/.local/bin` or `~/Library/LaunchAgents` changed. Seven `~/.claude` entries changed mtime and ctime only (`.last-cleanup`, `backups`, `file-history`, `paste-cache`, `projects`, `session-env`, `tasks`), with no entry added or removed. These are the session files of the Claude Code agents running on the host during the run. Every step ran with `HOME=<scratch>/home`, and `<scratch>/home` had no `.claude` entry after the run (only `Library`).
- After the runs: no `pernixd` or scratch-path process other than the runner itself (`pgrep`) and no pernix TCP listener (`lsof -iTCP -sTCP:LISTEN`).
- Both containers (`pxev-linux`, `pxev-ps1`) had no mounts, and neither image declares a volume, so no volume was created. Both were removed with `docker rm -f` (exit 0), and the `--rm` pwsh version probe removed itself. `docker ps -a` shows no `pxev` container. The images `ubuntu:24.04` and the pinned pwsh image were already present and were kept.
- The scratch dir (`/tmp/pxev.*`: clone, target dir, scratch HOME, tars, logs) was deleted with `rm -rf`. The spec worktree `git status` shows only this file and the coordinator's uncommitted `journal.md` edit.

## Tails (last 20 lines per step)

`docker info` precondition (R9.7, checked before the Linux and ps1 legs): exit 0, server 29.9.2 running, so both container legs ran. V0 shows `docker: command not found` because docker is not on the scrubbed step PATH; the container legs ran from the runner script, not from a step.

#### V0

```text
rustc 1.100.0 (0ef1bc386 2026-11-09)
cargo 1.100.0 (3acc79c0c 2026-11-05)
v22.18.0
12.18.0
cargo-deny 0.20.2
This is perl 5, version 34, subversion 1 (v5.34.1) built for darwin-thread-multi-2level
bash: docker: command not found
a857308238c1c22c4867771ba2819365ab018b82
_ CARGO_HOME CARGO_TARGET_DIR HOME LANG PATH PWD RUSTUP_HOME SHLVL TERM TMPDIR ```

#### C1

```text
info: using existing install for 1.100.0-aarch64-apple-darwin
info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed
info: it's active because: overridden by '<clone>/rust-toolchain.toml'
info: checking for self-update (current version: 1.29.3)
```

#### C2

```text
```

#### C3

```text
    Checking tower v0.5.3
    Checking xtask v0.0.1 (<clone>/xtask)
    Checking proptest v1.12.0
   Compiling serde_derive v1.0.229
   Compiling tokio-macros v2.7.2
   Compiling clap_derive v4.6.7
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
    Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.23s
```

#### C4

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
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 12.97s
```

#### C5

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
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.76s
```

#### C6

```text
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.36s
```

#### C7

```text
   Compiling proc-macro2 v1.0.107
   Compiling quote v1.0.47
   Compiling serde_core v1.0.229
   Compiling serde v1.0.229
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.64s
```

#### C8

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

#### C9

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

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s

```

#### C10

```text
test orca_closed_while_all_cli_is_unavailable ... ok
test socket_down_cli_reachable_is_degraded_all_cli_with_floors ... ok
test show_failures_while_all_cli_spawn_no_status ... ok

test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.33s

     Running tests/smoke.rs (<scratch>/target/debug/build/pernix-orca/d19e65903d9e248e/out/smoke-d19e65903d9e248e)

running 2 tests
test fake_orca_bin_is_built ... ok
test fake_cli_copies_bin_and_cfg ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s

   Doc-tests pernix_orca

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

```

#### C11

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

#### C12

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

#### C13

```text
bans ok
```

#### W1i

```text
Downloading @biomejs/cli-darwin-arm64@2.6.8: 10.64 MB/32.72 MB
Downloading @biomejs/cli-darwin-arm64@2.6.8: 17.89 MB/32.72 MB
Downloading @biomejs/cli-darwin-arm64@2.6.8: 29.54 MB/32.72 MB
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

Done in 7.1s using pnpm v12.18.0
```

#### W2

```text
$ tsc
```

#### W3

```text
$ biome check .
Checked 485 files in 110ms. No fixes applied.
```

#### W4

```text
 ✓ scripts/check-pm.test.mjs (3 tests) 27ms
 ✓ src/annotate/mix.test.ts (2 tests) 3ms
 ✓ src/annotate/range.test.ts (5 tests) 5ms
 ✓ src/reports/cap.test.ts (3 tests) 2ms
 ✓ src/time.test.ts (9 tests) 5ms
 ✓ src/form/locks.test.ts (2 tests) 2ms
 ✓ src/form/agents.test.ts (2 tests) 2ms
 ✓ src/editor/icons.test.ts (7 tests) 3ms
 ✓ src/store.test.ts (2 tests) 2ms
 ✓ src/reports/count.test.ts (1 test) 2ms
 ✓ src/app.test.tsx (1 test) 5ms

 Test Files  79 passed (79)
      Tests  1171 passed (1171)
   Start at  <time>
   Duration  1.70s (transform 50%, import 24%, tests 23%, worker 2%)

    Isolate  79 workers spawned · ~74ms startup each (spawn + environment, per file)
             at least ~573ms faster with isolate: false — reuses workers across files instead of one per file

```

#### W5

```text
    7352  group src/annotate/NoteEditor.tsx (cap 7469)
    4561  group src/item/stages.tsx (cap 4677)
    1314  group src/item/approvals.tsx (cap 1449)
    3031  group src/item/confirm.tsx (cap 3167)
    1633  group src/item/ConfirmDialog.tsx (cap 1764)
     329  group src/board/search.ts (cap 440)
    1096  group src/item/changes.tsx (cap 1228)
   40319  route /board (cap 40995)
   57338  route /items/:id (cap 57440)
   64084  route /items/:id/threads (cap 64089)
   68881  route /items/:id/threads+compose (cap 68891)
   61899  route /items/:id+stage (cap 62003)
   60853  route /items/:id/docs (cap 60951)
   60332  route /items/:id/reports (cap 60444)
   67462  route /items/:id/attachments/:at (cap 67519)
   72465  route /items/:id/attachments/:at+note (cap 72523)
   60020  route /items/new (cap 60375)
   60020  route /items/:id/edit (cap 60375)
   39990  entry (budget 40960)
  114902  total (no cap)
```

#### W6

```text
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                        |  50% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                                |  60% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                        |  70% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■                |  80% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■        |  90% of 100.1 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 100.1 MiB
Chrome Headless Shell 158.0.8127.18 (playwright chromium-headless-shell v1254) downloaded to <clone>/web/.cache/ms-playwright/chromium_headless_shell-1254
Downloading FFmpeg (playwright ffmpeg v1013) from https://cdn.playwright.dev/dbazure/download/playwright/builds/ffmpeg/1013/ffmpeg-mac-arm64.zip
|                                                                                |   0% of 1.4 MiB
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

#### W7

```text
B12 threads-click -> threads-paint median 31.2 ms (38.1, 26.7, 29.0, 31.2, 31.6)
  ✓  893 [perf] › e2e/perf.spec.ts:468:1 › B12 warm Threads chunk: tab click -> list painted <= 600 ms, no chunk request (711ms)
B13 reply-click -> post-sending median 16.1 ms (14.2, 13.5, 17.7, 16.1, 17.2)
  ✓  894 [perf] › e2e/perf.spec.ts:506:1 › B13 Reply click -> Sending post painted <= 300 ms (962ms)
B14 docs-click -> docs-paint median 28.6 ms (29.3, 28.6, 33.0, 20.3, 20.1)
  ✓  895 [perf] › e2e/perf.spec.ts:561:1 › B14 warm Docs chunk: tab click -> doc header painted <= 600 ms (858ms)
B15 reports-click -> reports-paint median 31.2 ms (39.4, 31.2, 29.3, 27.5, 32.3)
  ✓  896 [perf] › e2e/perf.spec.ts:572:1 › B15 warm Reports chunk: tab click -> report list painted <= 600 ms (678ms)
B16 selection-end -> selection-bar median 20.5 ms (33.9, 20.8, 20.5, 13.6, 17.3)
  ✓  897 [perf] › e2e/perf.spec.ts:586:1 › B16 200-block doc: selection end -> Selection bar painted <= 300 ms (1.3s)
B14 1024 KiB parse -> doc text paint median 323.2 ms (369.0, 323.2, 324.4, 303.2, 312.3)
B14 1024 KiB doc paint -> visible gutter placed median 55.2 ms (55.2, 58.9, 55.2, 40.8, 59.2)
B14 1024 KiB unit buttons in the DOM: 57
B14 64 KiB parse -> doc text paint median 25.1 ms (23.9, 25.8, 25.8, 25.1, 23.8)
B14 64 KiB doc paint -> visible gutter placed median 3.8 ms (10.4, 3.8, 3.9, 3.0, 2.8)
B14 64 KiB unit buttons in the DOM: 57
  ✓  898 [perf] › e2e/perf.spec.ts:633:1 › B14 annotate 1 MiB with marks: parseDoc + first gutter layout (5.0s)

  78 skipped
  820 passed (1.8m)
```

#### X1

```text
    Checking regex-syntax v0.8.11
    Checking xtask v0.0.1 (<clone>/xtask)
    Checking proptest v1.12.0
   Compiling serde_derive v1.0.229
   Compiling tokio-macros v2.7.2
   Compiling clap_derive v4.6.7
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
    Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.63s
```

#### E1a

```text
ok 36 - build matrix is exactly the six R1.3 targets
  ---
  duration_ms: 0.180875
  type: 'test'
  ...
# Subtest: publish needs every build via assemble
ok 37 - publish needs every build via assemble
  ---
  duration_ms: 0.102375
  type: 'test'
  ...
1..37
# tests 37
# suites 0
# pass 37
# fail 0
# cancelled 0
# skipped 0
# todo 0
# duration_ms 1343.648375
```

#### E1b

```text
build.mjs --check: clean (1 owned plugin(s), 17 generated file(s))
```

#### E1c

```text
sh -n ok: src/pernix/bin/pernix-bootstrap
sh -n ok: src/pernix/hooks/bin/bootstrap.sh
sh -n ok: src/pernix/hooks/bin/pernix-bin.sh
```

#### E1d

```text
yaml ok
ruby 2.6.10p210 (2022-04-12 revision 67958) [universal.arm64e-darwin26]
```

#### E2a

```text
   Compiling matchit v0.8.4
   Compiling tower v0.5.3
   Compiling bitflags v2.13.2
   Compiling serde_derive v1.0.229
   Compiling tokio-macros v2.7.2
   Compiling clap_derive v4.6.7
   Compiling tokio v1.54.1
   Compiling clap v4.6.7
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling serde_urlencoded v0.7.1
   Compiling axum v0.8.9
   Compiling hyper v1.12.0
   Compiling hyper-util v0.1.21
   Compiling pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
   Compiling pernix-store v0.0.1 (<clone>/crates/pernix-store)
   Compiling pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
   Compiling pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `release` profile [optimized] target(s) in 36.68s
```

#### E2b

```text
7d0344883ae5f44c30adc2396c1446c242a1ebf01f7ce8f3deb961dff83a6e7b  pernix-0.0.1-aarch64-apple-darwin
1682dc71298a8c8f68a53b5b129dc99e6cd2b2a2efd4224deae582dd68144f4b  pernixd-0.0.1-aarch64-apple-darwin
```

#### E2c

```text
pernix-0.0.1-aarch64-apple-darwin: OK
pernixd-0.0.1-aarch64-apple-darwin: OK
```

#### E2d

```text
format 1
version 0.0.1
asset aarch64-apple-darwin pernix pernix-0.0.1-aarch64-apple-darwin 7d0344883ae5f44c30adc2396c1446c242a1ebf01f7ce8f3deb961dff83a6e7b http://127.0.0.1:1/pernix-0.0.1-aarch64-apple-darwin
asset aarch64-apple-darwin pernixd pernixd-0.0.1-aarch64-apple-darwin 1682dc71298a8c8f68a53b5b129dc99e6cd2b2a2efd4224deae582dd68144f4b http://127.0.0.1:1/pernixd-0.0.1-aarch64-apple-darwin
```

#### E2e

```text
pernix 0.0.1
pernixd 0.0.1
pernix-0.0.1-aarch64-apple-darwin:  Mach-O 64-bit executable arm64
pernixd-0.0.1-aarch64-apple-darwin: Mach-O 64-bit executable arm64
codesign-ok
```

#### E4a

```text
info: component rust-std for target x86_64-apple-darwin is up to date
info: component rust-std for target aarch64-pc-windows-msvc is up to date
info: component rust-std for target x86_64-pc-windows-msvc is up to date
aarch64-apple-darwin
aarch64-pc-windows-msvc
x86_64-apple-darwin
x86_64-pc-windows-msvc
x86_64-unknown-linux-gnu
```

#### E4b

```text
    Checking mio v1.2.5
    Checking signal-hook-registry v1.4.8
    Checking tower v0.5.3
    Checking digest v0.11.3
    Checking serde_path_to_error v0.1.20
    Checking sha2 v0.11.1
    Checking tokio v1.54.1
    Checking pernix-model v0.0.1 (<clone>/crates/pernix-model)
    Checking serde_urlencoded v0.7.1
    Checking clap v4.6.7
    Checking axum v0.8.9
    Checking hyper v1.12.0
    Checking hyper-util v0.1.21
    Checking pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
    Checking pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
    Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.28s
```

#### E4c

```text
   Compiling getrandom v0.4.3
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Checking tokio v1.54.1
   Compiling pernix-svc v0.0.1 (<clone>/crates/pernix-svc)
    Checking pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Checking pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Checking hyper v1.12.0
    Checking pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
    Checking hyper-util v0.1.21
    Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.97s
```

#### E4d

```text
    Checking serde_path_to_error v0.1.20
    Checking digest v0.11.3
    Checking clap v4.6.7
    Checking sha2 v0.11.1
    Checking pernix-model v0.0.1 (<clone>/crates/pernix-model)
    Checking serde_urlencoded v0.7.1
    Checking socket2 v0.6.5
    Checking mio v1.2.5
    Checking pernix-orca v0.0.1 (<clone>/crates/pernix-orca)
    Checking axum v0.8.9
    Checking tokio v1.54.1
    Checking hyper v1.12.0
    Checking hyper-util v0.1.21
    Checking pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Checking pernix-rules v0.0.1 (<clone>/crates/pernix-rules)
    Checking pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
    Checking pernix-api v0.0.1 (<clone>/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.12s
```

#### E5a

```text
ok 30 - real binaries # SKIP PERNIX_TEST_REAL_BIN_DIR not set
  ---
  duration_ms: 0.177583
  type: 'test'
  ...
# Subtest: bootstrap_scan sh
ok 31 - bootstrap_scan sh
  ---
  duration_ms: 0.420292
  type: 'test'
  ...
1..31
# tests 31
# suites 0
# pass 30
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 25663.370958
```

#### E5b

```text
   Compiling pernix-cli v0.0.1 (<clone>/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (<clone>/crates/pernix-engine)
   Compiling pernix-api v0.0.1 (<clone>/crates/pernix-api)
   Compiling pernix-daemon v0.0.1 (<clone>/crates/pernix-daemon)
    Finished `release` profile [optimized] target(s) in 34.06s
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.03s
   Compiling serde_core v1.0.229
   Compiling serde v1.0.229
   Compiling serde_json v1.0.154
   Compiling pernix-model v0.0.1 (<clone>/crates/pernix-model)
   Compiling pernix-store v0.0.1 (<clone>/crates/pernix-store)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.59s
total 14856
drwxr-xr-x@  6 <user>  wheel      192 Nov 26 10:12 .
drwx------@ 11 <user>  wheel      352 Nov 26 09:45 ..
-rwxr-xr-x@  1 <user>  wheel   669624 Nov 26 10:12 fake-gh
-rwxr-xr-x@  1 <user>  wheel   687064 Nov 26 10:12 fake-orca
-rwxr-xr-x@  1 <user>  wheel  2122896 Nov 26 10:12 pernix
-rwxr-xr-x@  1 <user>  wheel  4120160 Nov 26 10:12 pernixd
pernixd 0.0.1
```

#### E5c

```text
ok 30 - real binaries
  ---
  duration_ms: 6292.011709
  type: 'test'
  ...
# Subtest: bootstrap_scan sh
ok 31 - bootstrap_scan sh
  ---
  duration_ms: 1.238084
  type: 'test'
  ...
1..31
# tests 31
# suites 0
# pass 31
# fail 0
# cancelled 0
# skipped 0
# todo 0
# duration_ms 28933.527959
```

#### LV

```text
rustup 1.29.3 (edbc831ce 2026-11-02)
info: This is the version for the rustup toolchain manager, not the rustc compiler.
info: syncing channel updates for 1.100.0-aarch64-unknown-linux-gnu
info: latest update on 2026-11-12 for version 1.100.0 (0ef1bc386 2026-11-09)
info: downloading 5 components
warn: the missing active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been auto-installed
warn: this might cause rustup commands to take longer time to finish than expected
info: you may opt out with `RUSTUP_AUTO_INSTALL=0` or `rustup set auto-install disable`
info: the currently active `rustc` version is `rustc 1.100.0 (0ef1bc386 2026-11-09)`
v22.18.0
cargo-deny 0.20.2
a857308238c1c22c4867771ba2819365ab018b82
/usr/bin/dash
runner
```

#### L1

```text
Reading package lists...
Building dependency tree...
Reading state information...
jq is already the newest version (1.7.1-3ubuntu0.24.04.2).
0 upgraded, 0 newly installed, 0 to remove and 2 not upgraded.
```

#### L2

```text
ok 281 - parseListDocument rejects malformed lines
  ---
  duration_ms: 0.658625
  type: 'test'
  ...
# Subtest: parseBool accepts only true/false
ok 282 - parseBool accepts only true/false
  ---
  duration_ms: 0.481375
  type: 'test'
  ...
1..282
# tests 282
# suites 0
# pass 281
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 39246.738642
```

#### L3

```text
build.mjs --check: clean (1 owned plugin(s), 17 generated file(s))
```

#### L4

```text
tools OK (git, node, jq)
opencode: not found
agy: not found
```

#### L5

```text
```

#### L6

```text
```

#### L7

```text
info: using existing install for 1.100.0-aarch64-unknown-linux-gnu
info: the active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been installed
info: it's active because: overridden by '/work/repo/rust-toolchain.toml'
info: checking for self-update (current version: 1.29.3)
rustc 1.100.0 (0ef1bc386 2026-11-09)
cargo 1.100.0 (3acc79c0c 2026-11-05)
```

#### L8

```text
```

#### L9

```text
    Checking sha2 v0.11.1
    Checking xtask v0.0.1 (/work/repo/xtask)
    Checking proptest v1.12.0
   Compiling serde_derive v1.0.229
   Compiling tokio-macros v2.7.2
   Compiling clap_derive v4.6.7
    Checking tokio v1.54.1
    Checking clap v4.6.7
    Checking pernix-model v0.0.1 (/work/repo/crates/pernix-model)
    Checking serde_urlencoded v0.7.1
    Checking axum v0.8.9
    Checking hyper v1.12.0
    Checking hyper-util v0.1.21
    Checking pernix-rules v0.0.1 (/work/repo/crates/pernix-rules)
    Checking pernix-store v0.0.1 (/work/repo/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/work/repo/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/work/repo/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/work/repo/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/work/repo/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.70s
```

#### L10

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
    Checking pernix-rules v0.0.1 (/work/repo/crates/pernix-rules)
    Checking pernix-store v0.0.1 (/work/repo/crates/pernix-store)
    Checking pernix-cli v0.0.1 (/work/repo/crates/pernix-cli)
    Checking pernix-engine v0.0.1 (/work/repo/crates/pernix-engine)
    Checking pernix-api v0.0.1 (/work/repo/crates/pernix-api)
    Checking pernix-daemon v0.0.1 (/work/repo/crates/pernix-daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.94s
```

#### L11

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
    Checking pernix-orca v0.0.1 (/work/repo/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.34s
```

#### L12

```text
    Checking pernix-orca v0.0.1 (/work/repo/crates/pernix-orca)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.30s
```

#### L13

```text
   Compiling proc-macro2 v1.0.107
   Compiling quote v1.0.47
   Compiling serde_core v1.0.229
   Compiling serde v1.0.229
   Compiling pernix-svc v0.0.1 (/work/repo/crates/pernix-svc)
   Compiling syn v3.0.10
    Checking serde_json v1.0.154
   Compiling serde_derive v1.0.229
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.83s
```

#### L14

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

#### L15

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

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s

```

#### L16

```text
test socket_down_cli_reachable_is_degraded_all_cli_with_floors ... ok
test status_shape_with_cli_missing_stays_unsupported ... ok

test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.23s

     Running tests/smoke.rs (target/debug/build/pernix-orca/dbf2c74fafa8a02c/out/smoke-dbf2c74fafa8a02c)

running 3 tests
test fake_orca_bin_is_built ... ok
test fake_cli_copies_bin_and_cfg ... ok
test fake_cli_runs_at_once_while_other_threads_fork ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.14s

   Doc-tests pernix_orca

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

```

#### L17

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

#### L18

```text
  ┌─ /work/repo/Cargo.lock:7:1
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

#### L19

```text
bans ok
```

#### E3a

```text
info: downloading 2 components
```

#### E3b

```text
   Compiling digest v0.11.3
   Compiling tower v0.5.3
   Compiling sha2 v0.11.1
   Compiling serde_derive v1.0.229
   Compiling tokio-macros v2.7.2
   Compiling clap_derive v4.6.7
   Compiling tokio v1.54.1
   Compiling clap v4.6.7
   Compiling pernix-model v0.0.1 (/work/repo/crates/pernix-model)
   Compiling serde_urlencoded v0.7.1
   Compiling axum v0.8.9
   Compiling hyper v1.12.0
   Compiling hyper-util v0.1.21
   Compiling pernix-rules v0.0.1 (/work/repo/crates/pernix-rules)
   Compiling pernix-store v0.0.1 (/work/repo/crates/pernix-store)
   Compiling pernix-cli v0.0.1 (/work/repo/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (/work/repo/crates/pernix-engine)
   Compiling pernix-api v0.0.1 (/work/repo/crates/pernix-api)
   Compiling pernix-daemon v0.0.1 (/work/repo/crates/pernix-daemon)
    Finished `release` profile [optimized] target(s) in 35.65s
```

#### E3c

```text
   Compiling http-body v1.1.0
   Compiling http-body-util v0.1.5
   Compiling axum-core v0.5.6
   Compiling digest v0.11.3
   Compiling sha2 v0.11.1
   Compiling tower v0.5.3
   Compiling serde_path_to_error v0.1.20
   Compiling pernix-model v0.0.1 (/work/repo/crates/pernix-model)
   Compiling serde_urlencoded v0.7.1
   Compiling axum v0.8.9
   Compiling clap v4.6.7
   Compiling hyper v1.12.0
   Compiling hyper-util v0.1.21
   Compiling pernix-rules v0.0.1 (/work/repo/crates/pernix-rules)
   Compiling pernix-store v0.0.1 (/work/repo/crates/pernix-store)
   Compiling pernix-cli v0.0.1 (/work/repo/crates/pernix-cli)
   Compiling pernix-engine v0.0.1 (/work/repo/crates/pernix-engine)
   Compiling pernix-api v0.0.1 (/work/repo/crates/pernix-api)
   Compiling pernix-daemon v0.0.1 (/work/repo/crates/pernix-daemon)
    Finished `release` profile [optimized] target(s) in 32.44s
```

#### E3d

```text
4adb431d418f639faf8e8e95e1fcd9f6aa072d17244221b62d06ad41646d7a1a  pernix-0.0.1-aarch64-unknown-linux-musl
0ba7a49e2d26daefd4b5896d14c17686152a4606a20e0c631a6133d86a5ba6b7  pernix-0.0.1-x86_64-unknown-linux-musl
687ac75935c9e87c4567707abe140ac33062dee147c776b2c07c4464d8663c1b  pernixd-0.0.1-aarch64-unknown-linux-musl
14b16199a05c2ddb5736eb579d92c0b48e56cc97d93fcbca195489c7c2760a1c  pernixd-0.0.1-x86_64-unknown-linux-musl
```

#### E3e

```text
pernix-0.0.1-aarch64-unknown-linux-musl: OK
pernix-0.0.1-x86_64-unknown-linux-musl: OK
pernixd-0.0.1-aarch64-unknown-linux-musl: OK
pernixd-0.0.1-x86_64-unknown-linux-musl: OK
```

#### E3f

```text
format 1
version 0.0.1
asset aarch64-unknown-linux-musl pernix pernix-0.0.1-aarch64-unknown-linux-musl 4adb431d418f639faf8e8e95e1fcd9f6aa072d17244221b62d06ad41646d7a1a http://127.0.0.1:1/pernix-0.0.1-aarch64-unknown-linux-musl
asset aarch64-unknown-linux-musl pernixd pernixd-0.0.1-aarch64-unknown-linux-musl 687ac75935c9e87c4567707abe140ac33062dee147c776b2c07c4464d8663c1b http://127.0.0.1:1/pernixd-0.0.1-aarch64-unknown-linux-musl
asset x86_64-unknown-linux-musl pernix pernix-0.0.1-x86_64-unknown-linux-musl 0ba7a49e2d26daefd4b5896d14c17686152a4606a20e0c631a6133d86a5ba6b7 http://127.0.0.1:1/pernix-0.0.1-x86_64-unknown-linux-musl
asset x86_64-unknown-linux-musl pernixd pernixd-0.0.1-x86_64-unknown-linux-musl 14b16199a05c2ddb5736eb579d92c0b48e56cc97d93fcbca195489c7c2760a1c http://127.0.0.1:1/pernixd-0.0.1-x86_64-unknown-linux-musl
```

#### E3g

```text
pernix 0.0.1
pernixd 0.0.1
```

#### E3h

```text
	not a dynamic executable
pernix-0.0.1-aarch64-unknown-linux-musl: ELF 64-bit LSB executable, ARM aarch64, version 1 (SYSV), statically linked, stripped
	not a dynamic executable
pernixd-0.0.1-aarch64-unknown-linux-musl: ELF 64-bit LSB executable, ARM aarch64, version 1 (SYSV), statically linked, stripped
```

#### E3i

```text
pernix-0.0.1-x86_64-unknown-linux-musl e_machine=0x003e
pernix-0.0.1-x86_64-unknown-linux-musl: ELF 64-bit LSB pie executable, x86-64, version 1 (SYSV), static-pie linked, stripped
pernixd-0.0.1-x86_64-unknown-linux-musl e_machine=0x003e
pernixd-0.0.1-x86_64-unknown-linux-musl: ELF 64-bit LSB pie executable, x86-64, version 1 (SYSV), static-pie linked, stripped
```

#### E3j

```text
ok 30 - real binaries # SKIP PERNIX_TEST_REAL_BIN_DIR not set
  ---
  duration_ms: 0.219917
  type: 'test'
  ...
# Subtest: bootstrap_scan sh
ok 31 - bootstrap_scan sh
  ---
  duration_ms: 0.507625
  type: 'test'
  ...
1..31
# tests 31
# suites 0
# pass 30
# fail 0
# cancelled 0
# skipped 1
# todo 0
# duration_ms 12477.812964
```

#### E6

```text
ok - fresh
ok - idempotent
ok - upgrade
ok - never downgrade
ok - bad checksum
ok - missing checksum
ok - 404
ok - drop mid-body
ok - redirect to http refused
ok - stalled body hits deadline
ok - install start failure
ok - unsupported
ok - exit 75
ok - path only skipped off Windows
14/14 passed
```


# Closeout (task 9, R10)

## Merge report

Paste this section verbatim into the PR body and the human notice (R10.3, R10.5).

### Unproven (R10.1)

Human ruling O1: no tag was pushed, no GitHub release was created and no workflow ran. Everything below is unproven until MT-REL-1 (`docs/test-cases/product/MT-REL-1-first-tag.md`) or a later run proves it.

- U1. A real tag-triggered `Release` run on GitHub (`.github/workflows/release.yml`). Only static checks (E1) and local runs of the same `cargo xtask` commands (E2, E3) ran. The `tag` → `build` → `assemble` → `publish` chain, `fail-fast`, the artifact upload and download, and "nothing is published when a target fails" (R1.9) never ran.
- U2. Release upload to `Pernix-Labs/pernix-releases` with `PERNIX_RELEASES_TOKEN` (`gh release create`). The repo and the secret do not exist yet.
- U3. The 5 targets other than `aarch64-apple-darwin` on real runners: `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` (cross clippy only, E4), `x86_64-unknown-linux-musl` (built and linked in an arm64 container, never run, E3c/E3i), `aarch64-unknown-linux-musl` (built and run `--version` in a container only, E3).
- U4. `x86_64-apple-darwin` and both Windows binaries running. None was built.
- U5. Windows Git Bash sh bootstrap on real Windows: target mapping by `PROCESSOR_ARCHITECTURE`/`PROCESSOR_ARCHITEW6432`, the HKCU `Path` edit, and `PERNIX_BIN` as a `cygpath -u` path (`/c/...`).
- U6. ps1 bootstrap on real Windows. ps1 ran only under pwsh 7.4.7 in the Linux amd64 image (emulated on arm64, E6, 14/14 passed). Windows PowerShell 5.1 and the HKCU `Environment` `Path` registry write (`AddPath`, kept as `REG_EXPAND_SZ`, `WM_SETTINGCHANGE` broadcast) never ran (`path only skipped off Windows`).
- U7. A live-built (`PERNIX_LIVE_SVC=1`) `pernix daemon install` driven by the bootstrap on any real host with a real service manager. Live binaries ran `--version` only. Install ran with non-live binaries under `PERNIX_SVC_FAKE` (E5c).
- U8. SmartScreen and Gatekeeper first-run behaviour of the unsigned binaries (Q13 (a)).
- U9. The `cargo (windows-2025)` and `web (windows-2025)` CI jobs (X1 is a cross clippy only).
- U10. The `real binaries` bootstrap case ran on the Mac only (E5c). It was skipped in the Linux container (E3j, L2: no `PERNIX_TEST_REAL_BIN_DIR`).
- U11. The plain-uninstall path that skips a default data dir that is not a pernix dir (pernix never installed there) writes no uninstall marker (`default_dir_without_marker_skips_data_step`). The bootstrap hook would then install again. Not covered by R11.1 tests as a marker case.
- U15. Limit (foreman msg_e260789728e9): the bootstrap reads the uninstall marker only from the default data dir, so `pernix --data-dir X daemon uninstall` is followed by a reinstall.
- U12. `crates/pernix-svc/src/swap.rs` install step S2 generic metadata-error branch (marker metadata error other than not found) has no test. `respect_uninstall_fails_closed_on_unreadable` covers the not-a-regular-file case only.
- U13. The Linux `check` job step `sudo apt-get install -y jq` ran as root without `sudo` in the container (L1). The real `sudo` on `ubuntu-24.04` never ran.
- U14. The agy tree hook path never ran. `hook backgrounds the install` runs only the claude tree `hooks/bin/bootstrap.sh` and `hooks/bin/pernix-bin.sh`. The agy copies (`agy/hooks/bin/bootstrap.sh` with `agy/bin/pernix-bootstrap`, run through `agy/hooks/wrap-agy.sh`) are covered only by emission tests and `node scripts/build.mjs --check` (R4.1, R7.5).
- U16. A real tag run of the `assemble`/`publish` split (`49016e9`): the secretless `assemble` job uploading `release`, and `publish` downloading it and running `gh release create` with `GH_TOKEN` on that step only. Only the static tests (E1a, L2) ran.

### Behaviour changes in the P8 service CLI (R10.5)

1. `pernix daemon uninstall --purge` keeps `<data>` (`~/.pernix`, `%USERPROFILE%\.pernix` on Windows) holding `install.lock` and `uninstalled` instead of removing it. It prints one line saying the marker is kept and how to remove it.
2. `pernix daemon uninstall` (with or without `--purge`) writes the uninstall marker `<data>/uninstalled`. `pernix daemon install` clears it.
3. New flag `pernix daemon install --respect-uninstall`: with the marker present it changes nothing, prints `skipped: uninstalled by the user` and exits 0. The SessionStart hook and the background run use it, so the plugin never reinstalls after an explicit uninstall. A foreground `sh pernix/bin/pernix-bootstrap` does not, so it reinstalls and clears the marker.

### Follow-ups the human can ask for (R10.4)

- F1. Bootstrap opt-out env switch (Q8 (b)). Not in this spec: product change.
- F2. Run MT-REL-1 at the first tag, then move each item it proves off the unproven list.
- F3. Windows legs (U5, U6, U9) once Actions billing allows Windows runners.

## Design amendments recorded at implementation

The full list of shipped-contract amendments, including the review round 1 fixes, is in `design.md` section "Amendments (shipped contract, 2026-11-26)". The table below keeps DA1-DA8, which that section cites.

| # | Amendment | Commit |
|---|---|---|
| DA1 | Hook `pernixd --version` probe watchdog is 0.5 s, not 0.8 s (0.87 s measured against the 1 s hook bound; foreman accepted msg_d9b8cbc96dcb). | `5b048b3` |
| DA2 | The deadline line prints the effective limit (`gave up after <limit> s (...)`). | `5b048b3` |
| DA3 | Last background failure line (C answer O1): when an install is due, the hook line gets the suffix `(last attempt failed: <msg>)`; when none is due, the hook prints `pernix: last background install failed: <msg>`. | `5b048b3` |
| DA4 | sh `say()` writes to saved fd 3, so lines from bounded steps with redirected stdout still reach the caller. | `bbfe852` |
| DA5 | ps1 DR12: user `Path` read and written raw through the HKCU `Environment` registry key, keeping `REG_EXPAND_SZ`, then a `WM_SETTINGCHANGE` broadcast, instead of `SetEnvironmentVariable`. | `d88eb6d` |
| DA6 | ps1 downloads use an `HttpWebRequest` chunk loop bounded by min(120 s, time left), instead of `Invoke-WebRequest -TimeoutSec`. | `d88eb6d` |
| DA7 | ps1 runs `daemon install` through `Process` with a one-line failure on a start error. | `4cba73e`, `d88eb6d` |
| DA8 | `PERNIX_BIN` on Windows Git Bash is a `cygpath -u` path (`/c/...`). | `5b048b3` |

## Requirement-to-test table

Pass/fail is from the runs above on `a857308`. Node tests ran in E1a (`release-workflow.test.mjs`, `build.test.mjs`), E5a/E5c (Mac) and E3j/L2 (Linux, dash). Rust tests ran in C8/C9 (Mac) and L14/L15 (Linux). ps1 cases ran in E6. "Pass" means every listed test passed in each run that included it. "Unproven" items refer to U1-U16.

| Req | Test name(s) or evidence step | Result |
|---|---|---|
| R1.1 | `tag push is the only trigger` | pass (E1a, L2) |
| R1.2 | `tag_check_ok`, `tag_check_mismatch_names_both` (`xtask/src/release.rs`), `tag_check_cli` (`xtask/tests/cli.rs`) | pass (C8, L14); real run U1 |
| R1.3 | `build matrix is exactly the six R1.3 targets`; `expected_names`, `exe_suffix` | pass (E1a, L2, C8, L14); targets on real runners U3, U4 |
| R1.4 | `no PERNIX_LIVE_SVC`; `tripwire.rs` `workflows_never_build_live_tests`; E2a | pass (E1a, L2, C8, L14) |
| R1.5 | `every cargo run is cargo xtask` | pass (E1a, L2) |
| R1.6 | `uses pinned to the three allowed actions`, `permissions read only` (gh release step) | pass (E1a, L2) |
| R1.7 | `permissions read only`, `token only in a job without checkout or cargo`, `checkout never persists credentials` | pass (E1a, L2); U2 |
| R1.8 | `every job has timeout-minutes` | pass (E1a, L2) |
| R1.9 | `publish needs every build via assemble` | pass (E1a, L2); real run U1, U16 |
| R1.10 | `url_base_single_place` | pass (E1a, L2) |
| R2.1 | `sums_golden`, `manifest_golden`, `expected_names`, `help_lists_release_commands`; E2a-E2d, E3b-E3f | pass |
| R2.2 | `help_is_ok`, `bogus_is_usage`, `help_lists_release_commands` | pass (C8, L14) |
| R2.3 | C11/L17 `cargo deny`, every cargo step `--locked`; `xtask/Cargo.toml` adds only `sha2.workspace = true` | pass |
| R2.4 | `sums_missing_binary_fails`, `sums_extra_file_fails`, `manifest_set_mismatch_fails` | pass (C8, L14) |
| R2.5 | `sums_twice_identical` | pass (C8, L14) |
| R2.6 | `no PERNIX_LIVE_SVC`, `no_live_cargo_test`; E2a (xtask sets it on its `cargo build` child) | pass (E1a, L2, C8, L14) |
| R2.7 | `version_line_check`, `dist_wrong_version_refused_before_cargo`, `dist_bad_version_line_copies_nothing`; E2e, E3g | pass |
| R3.1 | `manifest_golden`, `manifest_bad_line_fails`, `manifest_url_rules`; E2d, E3f | pass |
| R3.2 | `committed_manifest_parses`, `manifest_bad_line_fails` | pass (C8, L14) |
| R3.3 | `manifest_empty`, `empty manifest` | pass |
| R3.4 | `every cargo run is cargo xtask` (only xtask, rustup and `gh release create` steps) | pass (E1a, L2); manual step MT-REL-1 step 7 |
| R3.5 | `manifest_version_not_above_workspace` | pass (C8, L14) |
| R4.1 | `bin files emitted to claude and agy trees with modes` | pass (E1a, L2) |
| R4.2 | `bin dir entry and symlink refused`, `bin name colliding with agy/bin refused` | pass (E1a, L2) |
| R4.3 | `--check reports missing, drifted, mode drifted and extra bin files`, `removed bin source is pruned`; E1b, L3 | pass |
| R4.4 | `plugin without bin/ output unchanged`; `tests/unit/golden.test.mjs` unchanged | pass (E1a, L2) |
| R4.5 | `hook backgrounds the install` (runs `hooks/bin/bootstrap.sh` from the generated tree, then removes the bootstrap) | pass; agy tree path not run directly (U14) |
| R5.1 | `target map`, `unsupported platform` | pass; Git Bash and Rosetta unproven (U5) |
| R5.2 | `idempotent rerun` | pass |
| R5.3 | `never downgrade` | pass |
| R5.4 | `fresh install`, `non-https URL` | pass |
| R5.5 | `bad checksum` | pass |
| R5.6 | `fresh install`, `real binaries` (E5c), `bootstrap_scan sh` | pass; live install U7 |
| R5.7 | `exit 75`, `install fails` | pass |
| R5.8 | `concurrent` | pass |
| R5.9 | stage check in `fresh install`, `bad checksum`, `interrupted download`, `deadline` | pass |
| R5.10 | `writes confined`, `real HOME untouched`, `bootstrap_scan sh` | pass |
| R5.11 | `background failure shown next session` | pass |
| R5.12 | `missing checksum` | pass |
| R5.13 | `failed download 404 and 500`, `interrupted download` | pass |
| R5.14 | `deadline` | pass |
| R6.1 | ps1 cases `fresh`, `idempotent`, `upgrade`, `never downgrade`, `bad checksum`, `missing checksum`, `404`, `drop mid-body`, `redirect to http refused`, `stalled body hits deadline`, `install start failure`, `unsupported`, `exit 75`; `bootstrap_scan ps1` | pass (E6 14/14, E1a); PS 5.1 unproven (U6) |
| R6.2 | hooks call only the sh bootstrap (`src/pernix/hooks/bin/bootstrap.sh`); `hook backgrounds the install` | pass |
| R6.3 | ps1 `path only skipped off Windows`; unix hint in `fresh install` (hint optional in the assert) | pass for the skip; Windows `Path` edit unproven (U5, U6) |
| R7.1 | `hook backgrounds the install` (`PERNIX_BIN` from `pernix-bin.sh` before and after install); E1b | pass |
| R7.2 | `hook backgrounds the install`, `background failure shown next session` | pass (< 1000 ms) |
| R7.3 | `hook backgrounds the install` (bootstrap removed: exit 0, no output) | pass |
| R7.4 | `hook backgrounds the install` (second hook run prints nothing) | pass |
| R7.5 | `node scripts/build.mjs --check` (E1b, L3); `tests/unit/agy-emission.test.mjs` | pass |
| R7.6 | `hook with network down`, `hung probe`, `hung probe with child keeps no hook stdout` | pass (< 1000 ms) |
| R8.1 | `uses pinned to the three allowed actions`, `every job has timeout-minutes` | pass |
| R8.2 | `bootstrap_scan sh`, `bootstrap_scan ps1` | pass |
| R8.3 | `crates/pernix-svc/tests/tripwire.rs` (`not_live`, `select_refuses_without_fake`, `executor_is_only_spawner`, `workflows_never_build_live_tests`), file unchanged | pass (C8, L14) |
| R8.4 | `real binaries` uses non-live E5b binaries under `PERNIX_SVC_FAKE`; stubs elsewhere; E2e/E3g `--version` only | pass |
| R8.5 | `web/scripts/check-pm.test.mjs` (W4); `node:test` only in new tests | pass |
| R8.6 | `no_private_literals` | pass (E1a, L2) |
| R9.1 | E1a-E1d; `every cargo run is cargo xtask` | pass |
| R9.2 | E2a-E2e | pass |
| R9.3 | E3a-E3i | pass (x86_64 built only) |
| R9.4 | E4b-E4d | pass (cross-check only) |
| R9.5 | E5a, E5c (`tests/integration/bootstrap.test.mjs`, 31 tests) | pass |
| R9.6 | E5b, E5c `real binaries` | pass |
| R9.7 | E3j (Linux container), E6 (pwsh image), `docker info` precondition (V0 tail) | pass; script logic only (U6) |
| R9.8 | E7; `real HOME untouched` | pass |
| R9.9 | this file | pass |
| R10.1 | "Unproven (R10.1)" above | done |
| R10.2 | `docs/test-cases/product/MT-REL-1-first-tag.md` | done (human, not run) |
| R10.3 | "Merge report" section above | done |
| R10.4 | "Follow-ups" above | done |
| R10.5 | "Behaviour changes" above | done |
| R11.1 | `uninstall_writes_marker`, `uninstall_creates_data_for_marker`, `uninstall_failure_writes_no_marker` (`purge.rs`); `full_uninstall_leaves_no_service_files` (`svc_uninstall.rs`) | pass (C8, L14); see U11, U15 |
| R11.2 | `purge_keeps_marker_and_dir`, `purge_after_marker_passes_resolve`, `purge_keeps_unknown_entries` (`purge.rs`); `purge_removes_known_and_keeps_unknown` (`svc_uninstall.rs`); `purge_help_names_what_stays` (`cli.rs`) | pass |
| R11.3 | `install_clears_marker`, `install_marker_remove_error_changes_nothing` (`swap.rs`); `explicit_install_after_uninstall_clears_marker` | pass |
| R11.4 | `respect_uninstall_skips_with_marker`, `respect_uninstall_fails_closed_on_unreadable` (`swap.rs`); `uninstall_then_flagged_install_skips` (`svc_uninstall.rs`); `flagged_install_json_skipped` (`svc_install.rs`) | pass; metadata-error branch U12 |
| R11.5 | `respect_uninstall_without_marker_installs`, `respect_uninstall_upgrade_unaffected` | pass |
| R11.6 | `uninstall then hook`, `explicit install then hook`, `hook and run pass the flag`, `flag skip is not treated as installed` | pass; `--data-dir` limit U15 |
| R11.7 | `marker unreadable` | pass |
| R11.8 | `bootstrap_scan sh` (no marker write or delete) | pass |
| R11.9 | rows R11.1-R11.7 | pass |
| R11.10 | `purge_removes_known_and_keeps_unknown` (`kept_line` asserted once) | pass |
| R11.11 | `purge_keeps_unknown_entries`, `purge_removes_known_and_keeps_unknown`, `repo_dir_untouched_by_bytes_and_mtime` (updated, not deleted) | pass |
