# CI evidence

Commit: `056a092b8a80a026b0379b7f3ed9c4d62d957fec` (spec branch head, main `8d4231d` merged as `8d23937`). `git rev-parse HEAD` after `git checkout --detach 056a092` in the worker worktree. `git status --short --ignored` was empty before the run: no `node_modules`, no `web/dist`, no `target`.
Date: 2026-11-28
Status: every step of every job exits 0. The run had two harness-only false starts, recorded under History.

## Environment

| Leg | rustc | cargo | node | pnpm | cargo-deny | Playwright | OS |
|---|---|---|---|---|---|---|---|
| macOS (host, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | 12.18.0 | 0.20.2 | 1.65.0 (chromium_headless_shell-1254) | Darwin 27.2.0 |
| Linux (`ubuntu:24.04` container, aarch64) | 1.100.0 (0ef1bc386 2026-11-09) | 1.100.0 (3acc79c0c 2026-11-05) | v22.18.0 | n/a | 0.20.2 | n/a | Ubuntu 24.04.5 LTS (Noble Numbat) |

Docker server 29.9.2 (linux/aarch64). rustup 1.29.3 on both legs.

macOS:
- One `mktemp -d` scratch dir inside the worktree held HOME, CARGO_HOME (with a copy of the host `cargo-deny` 0.20.2 in its `bin`), CARGO_TARGET_DIR (used by this run only) and the pnpm wrapper. RUSTUP_HOME was the real toolchain store. TMPDIR was a second `mktemp -d` under `/tmp` (see History).
- Scrub: `unset CLAUDE_CONFIG_DIR`, then 30 explicit `unset ORCA_<NAME>` lines, one per `ORCA_*` name `env` showed. Post-check: `env | grep -c '^ORCA_'` = 0 and no `CLAUDE_CONFIG_DIR`. Every step then ran under `env -i` with only `HOME CARGO_HOME CARGO_TARGET_DIR RUSTUP_HOME TMPDIR CI=true LANG TERM PATH`. `command -v orca`, `claude`, `opencode` and `agy` were each empty in that env.
- pnpm: the corepack shim is broken on this host. The pinned pnpm 12.18.0 ran through a scratch wrapper, `exec sh ~/Library/Caches/node/corepack/v1/pnpm/12.18.0/pnpm "$@"`, with neither path a symlink. No npm or npx. No lockfile change.
- Every job ran under `caffeinate -i -s`. Each step ran under `/usr/bin/timeout -k 30 <bound>` (installs, fmt, lint and typecheck 900 s, clippy and builds 2400 s, tests 3600 s, e2e 2400 s).
- `web/scripts/e2e.mjs` puts Playwright browsers and HOME under `web/.cache` in the worktree. All runs were headless. `web/node_modules`, `web/dist` and `web/.cache` were deleted between the web and embed jobs, so embed started from a fresh-checkout state.
- Tails show the worktree as `<repo>`, the scratch dir as `<scratch>` and TMPDIR as `<tmp>`.

Linux:
- Tree: `git archive 056a092` extracted into the scratch dir (0 `._*` files), bind-mounted read-only at `/src`. No other mounts, no `-e`, no host env, no sockets, no credentials. Default bridge network, used for package fetch only. Script fed on stdin (`docker run --rm -i ... bash -s`). The whole run was under `timeout 14400`.
- Setup ran as root: apt (`jq curl build-essential git xz-utils ca-certificates pkg-config`), the node 22.18.0 linux-arm64 tarball and `useradd runner`. As `runner`: rustup (`--default-toolchain none`) and the cargo-deny 0.20.2 aarch64 musl release binary. Every job step ran as `runner` through `runuser -u runner -- env -i HOME PATH CI=true LANG USER`.
- `docker images ubuntu` before and after: `ubuntu:24.04 9c7f200c07e3` only. The image existed before and was kept. Both containers were `--rm`. No image or volume was created (`docker volume ls` unchanged).

## pmset and disk before each job

| Job | Time (UTC) | `pmset -g batt` | Free (`df -g .`) |
|---|---|---|---|
| 1 macOS cargo (rerun) | 06:30:10 | AC attached, 55 % | 103 GiB |
| 2 Windows cross-clippy | 06:54:40 | AC attached, 55 % | 105 GiB |
| 3 macOS web | 06:55:11 | AC attached, 55 % | 105 GiB |
| 4 macOS embed | 06:57:52 | AC attached, 55 % | 105 GiB |
| 5 Linux check + cargo | 06:58:51 | AC attached, 55 % | 104 GiB |
| 5 Linux check (rerun) | 07:24:02 | AC attached, 55 % | 103 GiB |

## Totals

| Job | Totals |
|---|---|
| macOS cargo | 362 result lines: passed 4150, failed 0, ignored 12 |
| Linux cargo | 362 result lines: passed 4153, failed 0, ignored 10 |
| macOS web vitest | 85 files, 1311 passed, 0 failed |
| macOS web Playwright | 1050 passed, 86 skipped, 0 failed |
| macOS embed Playwright (`e2e:daemon`) | 12 passed, 1 skipped, 0 failed |
| Linux check `node --test` | 286 tests: 285 pass, 0 fail, 1 skipped |
| Overall | 10961 passed, 0 failed, 110 ignored or skipped |

## Verdicts

- macOS cargo: pass (13/13 steps exit 0).
- Windows cross-clippy: pass (2/2). Windows cargo tests, web and embed were not run because there is no Windows host.
- macOS web: pass (7/7). Build entry 40820 B (budget 40960).
- macOS embed: pass (9/9).
- Linux check: pass (5/5, on the rerun with a git-initialized tree).
- Linux cargo: pass (13/13).

## macOS `cargo` job

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| 1 | `rustup toolchain install` | 0 | 0s |  | info: using existing install for 1.100.0-aarch64-apple-darwin<br>info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed<br>info: it's active because: overridden by '<repo>/rust-toolchain.toml' |
| 2 | `cargo fmt --all --check` | 0 | 2s |  | (no output) |
| 3 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 6s |  |    Compiling pernix-svc v0.0.1 (<repo>/crates/pernix-svc)<br>warning: pernix-api@0.0.1: web/dist missing: pernixd serves the placeholder page. Run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build, then rebuild.<br>    Checking pernix-cli v0.0.1 (<repo>/crates/pernix-cli)<br>    Checking pernix-daemon v0.0.1 (<repo>/crates/pernix-daemon)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.95s |
| 4 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 5s |  |   \|<br>  \| deserialize_with = "opt_cow"<br>  \|<br>  = note: ts-rs failed to parse this attribute. It will be ignored.<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.73s |
| 5 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 0s |  |     Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.03s |
| 6 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 0s |  |     Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.01s |
| 7 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 1s |  |    Compiling pernix-svc v0.0.1 (<repo>/crates/pernix-svc)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.58s |
| 8 | `cargo test --workspace --locked` | 0 | 711s | 172 result lines: passed 1931, failed 0, ignored 5 |    Doc-tests pernix_svc<br>running 2 tests<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok<br>test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s |
| 9 | `cargo test --workspace --all-features --locked` | 0 | 715s | 173 result lines: passed 1955, failed 0, ignored 7 |    Doc-tests pernix_svc<br>running 2 tests<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok<br>test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s |
| 10 | `cargo test -p pernix-orca --all-features --locked` | 0 | 18s | 17 result lines: passed 264, failed 0, ignored 0 | test fake_cli_copies_bin_and_cfg ... ok<br>test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s<br>   Doc-tests pernix_orca<br>running 0 tests<br>test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s |
| 11 | `cargo deny --locked check advisories licenses bans` | 0 | 1s |  |              ├── pernix-api v0.0.1 (*)<br>             ├── (dev) pernix-cli v0.0.1 (*)<br>             ├── pernix-daemon v0.0.1 (*)<br>             └── pernix-engine v0.0.1 (*)<br>advisories ok, bans ok, licenses ok |
| 12 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 1s |  |     └── thiserror-impl v2.0.21<br>        └── thiserror v2.0.21<br>            └── ts-rs v12.0.1<br>                └── pernix-model v0.0.1 (*)<br>bans ok |
| 13 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  | bans ok |

## Windows (cross-clippy only)

`rustup target list --installed` lists `x86_64-pc-windows-msvc`, so nothing was installed. No Windows host: Windows tests, web and embed were not run.

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| W1 | `cargo clippy --keep-going --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 16s |  |     Checking pernix-store v0.0.1 (<repo>/crates/pernix-store)<br>    Checking pernix-cli v0.0.1 (<repo>/crates/pernix-cli)<br>    Checking pernix-engine v0.0.1 (<repo>/crates/pernix-engine)<br>    Checking pernix-daemon v0.0.1 (<repo>/crates/pernix-daemon)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.87s |
| W2 | `cargo clippy --keep-going --workspace --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 15s |  |     Checking pernix-cli v0.0.1 (<repo>/crates/pernix-cli)<br>    Checking pernix-engine v0.0.1 (<repo>/crates/pernix-engine)<br>    Checking pernix-api v0.0.1 (<repo>/crates/pernix-api)<br>    Checking pernix-daemon v0.0.1 (<repo>/crates/pernix-daemon)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.26s |

## macOS `web` job (cwd `web/`, headless)

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| 14 | `pnpm install --frozen-lockfile` | 0 | 7s |  | + preact-render-to-string 6.8.3<br>+ typescript 7.0.2<br>+ vite 8.3.8<br>+ vitest 5.1.0<br>Done in 7.2s using pnpm v12.18.0 |
| 15 | `pnpm run typecheck` | 0 | 1s |  | $ tsc |
| 16 | `pnpm run lint` | 0 | 1s |  | $ biome check .<br>Checked 542 files in 119ms. No fixes applied. |
| 17 | `pnpm test` | 0 | 3s | vitest: files 85 passed (85), tests 1311 passed (1311) |       Tests  1311 passed (1311)<br>   Start at  08:55:22<br>   Duration  1.87s (transform 47%, import 26%, tests 25%, worker 2%)<br>    Isolate  85 workers spawned · ~76ms startup each (spawn + environment, per file)<br>             at least ~641ms faster with isolate: false — reuses workers across files instead of one per file |
| 18 | `pnpm run build` | 0 | 2s |  | 3394 803 956 assets/ThreadsTab-Bm43a2pk.css<br>16190 5868 6423 assets/ThreadsTab-CdaAlFiS.js<br>1438 450 570 assets/Toggle-CKd4VkVY.css<br>2617 1158 1271 assets/Toggle-DIjhdP62.js<br>3703 1501 1636 assets/upload-DtxqspEX.js |
| 19 | `pnpm run e2e:install` | 0 | 13s |  | \|…\|  70% of 1.4 MiB<br>\|…\|  81% of 1.4 MiB<br>\|…\|  90% of 1.4 MiB<br>\|…\| 100% of 1.4 MiB<br>FFmpeg (playwright ffmpeg v1013) downloaded to <repo>/web/.cache/ms-playwright/ffmpeg-1013 |
| 20 | `pnpm run e2e` | 0 | 124s | playwright: 86 skipped, 1050 passed | B14 64 KiB doc paint -> visible gutter placed median 3.5 ms (3.8, 3.7, 3.4, 3.5, 3.3)<br>B14 64 KiB unit buttons in the DOM: 57<br>·<br>  86 skipped<br>  1050 passed (2.1m) |

## macOS `embed` job

CI's `$PWD/target` maps to the scratch CARGO_TARGET_DIR. `EXE` is empty on macOS.

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| E1 | `rustup toolchain install` | 0 | 1s |  | info: using existing install for 1.100.0-aarch64-apple-darwin<br>info: the active toolchain `1.100.0-aarch64-apple-darwin` has been installed<br>info: it's active because: overridden by '<repo>/rust-toolchain.toml' |
| E2 | `pnpm --dir web install --frozen-lockfile` | 0 | 0s |  | + preact-render-to-string 6.8.3<br>+ typescript 7.0.2<br>+ vite 8.3.8<br>+ vitest 5.1.0<br>Done in 86ms using pnpm v12.18.0 |
| E3 | `pnpm --dir web run build` | 0 | 1s |  | 3394 803 956 assets/ThreadsTab-Bm43a2pk.css<br>16190 5868 6423 assets/ThreadsTab-CdaAlFiS.js<br>1438 450 570 assets/Toggle-CKd4VkVY.css<br>2617 1158 1271 assets/Toggle-DIjhdP62.js<br>3703 1501 1636 assets/upload-DtxqspEX.js |
| E4 | `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host` | 0 | 8s |  |    Compiling pernix-api v0.0.1 (<repo>/crates/pernix-api)<br>   Compiling pernix-cli v0.0.1 (<repo>/crates/pernix-cli)<br>   Compiling pernix-engine v0.0.1 (<repo>/crates/pernix-engine)<br>   Compiling pernix-daemon v0.0.1 (<repo>/crates/pernix-daemon)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.91s |
| E5 | `cargo build --locked -p pernix-cli --bin pernix` | 0 | 10s |  |    Compiling pernix-model v0.0.1 (<repo>/crates/pernix-model)<br>   Compiling pernix-svc v0.0.1 (<repo>/crates/pernix-svc)<br>   Compiling pernix-rules v0.0.1 (<repo>/crates/pernix-rules)<br>   Compiling pernix-cli v0.0.1 (<repo>/crates/pernix-cli)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.78s |
| E6 | `cargo build --locked -p pernix-orca --features fake --bin fake-orca` | 0 | 0s |  |     Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.02s |
| E7 | `cargo build --locked -p pernix-store --features fake --bin fake-gh` | 0 | 7s |  |    Compiling serde v1.0.229<br>   Compiling pernix-model v0.0.1 (<repo>/crates/pernix-model)<br>   Compiling pernix-store v0.0.1 (<repo>/crates/pernix-store)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.06s |
| E8 | `pnpm --dir web run e2e:install` | 0 | 14s |  | \|…\|  70% of 1.4 MiB<br>\|…\|  81% of 1.4 MiB<br>\|…\|  90% of 1.4 MiB<br>\|…\| 100% of 1.4 MiB<br>FFmpeg (playwright ffmpeg v1013) downloaded to <repo>/web/.cache/ms-playwright/ffmpeg-1013 |
| E9 | `PERNIX_WEB_HOST=<scratch>/target/debug/examples/web_host PERNIX_CLI=<scratch>/target/debug/pernix pnpm --dir web run e2e:daemon` | 0 | 5s | playwright: 1 skipped, 12 passed | $ node scripts/e2e.mjs --config=playwright.daemon.config.ts<br>Running 13 tests using 3 workers<br>···········°·<br>  1 skipped<br>  12 passed (4.8s) |

## Linux `check` job (`ubuntu:24.04`, user `runner`, rerun)

Fresh container. S1b to S3b are root setup. G1 makes the copied tree a one-commit git repo as `runner`, because the CI checkout has `.git` and `tests/unit/release-workflow.test.mjs` runs `git ls-files` (see History). `sudo apt-get install -y jq` is covered by S1b.

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| S1b | `apt-get update -q && apt-get install -y -q jq curl build-essential git xz-utils ca-certificates pkg-config` | 0 | 25s |  | Setting up libgd3:arm64 (2.3.3-9ubuntu5) ...<br>Setting up libc-devtools (2.39-0ubuntu8.12) ...<br>Setting up libheif-plugin-aomdec:arm64 (1.17.6-1ubuntu4.10) ...<br>Setting up libheif-plugin-aomenc:arm64 (1.17.6-1ubuntu4.10) ...<br>Processing triggers for libc-bin (2.39-0ubuntu8.12) ... |
| S2b | `curl -fsSL https://nodejs.org/dist/v22.18.0/node-v22.18.0-linux-arm64.tar.xz -o /tmp/node.tar.xz && mkdir -p /opt/node && tar -xJf /tmp/node.tar.xz -C /opt/node --strip-components=1 && /opt/node/bin/node --version` | 0 | 4s |  | v22.18.0 |
| S3b | `useradd -m runner && cp -a /src /home/runner/repo && chown -R runner:runner /home/runner/repo && ls /home/runner/repo` | 0 | 1s |  | scripts<br>src<br>tests<br>web<br>xtask |
| G1 | `git init -q && git add -A && git -c user.name=ci -c user.email=ci@localhost commit -qm "tree 056a092" && git ls-files \| wc -l && git status --short \| wc -l` | 0 | 2s |  | 1705<br>0 |
| L1 | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | 0 | 41s | node --test: tests 286, pass 285, fail 0, cancelled 0, skipped 1 | # fail 0<br># cancelled 0<br># skipped 1<br># todo 0<br># duration_ms 40718.762519 |
| L2 | `node scripts/build.mjs --check` | 0 | 0s |  | build.mjs --check: clean (1 owned plugin(s), 17 generated file(s)) |
| L3 | `sh scripts/install.sh --check-tools` | 0 | 0s |  | tools OK (git, node, jq)<br>opencode: not found<br>agy: not found |
| L4 | `sh -n scripts/install.sh` | 0 | 0s |  | (no output) |
| L5 | `sh -n src/pernix/bin/pernix-bootstrap` | 0 | 0s |  | (no output) |

## Linux `cargo` job (`ubuntu:24.04`, user `runner`)

S1 to S5 are setup (S1 to S3 as root). The check-job steps in this container (L1 to L5) are superseded by the rerun above.

| # | Command | Exit | Time | Test totals | Last lines |
|---|---|---|---|---|---|
| S1 | `apt-get update -q && apt-get install -y -q jq curl build-essential git xz-utils ca-certificates pkg-config` | 0 | 23s |  | Setting up libgd3:arm64 (2.3.3-9ubuntu5) ...<br>Setting up libc-devtools (2.39-0ubuntu8.12) ...<br>Setting up libheif-plugin-aomdec:arm64 (1.17.6-1ubuntu4.10) ...<br>Setting up libheif-plugin-aomenc:arm64 (1.17.6-1ubuntu4.10) ...<br>Processing triggers for libc-bin (2.39-0ubuntu8.12) ... |
| S2 | `curl -fsSL https://nodejs.org/dist/v22.18.0/node-v22.18.0-linux-arm64.tar.xz -o /tmp/node.tar.xz && mkdir -p /opt/node && tar -xJf /tmp/node.tar.xz -C /opt/node --strip-components=1 && /opt/node/bin/node --version` | 0 | 5s |  | v22.18.0 |
| S3 | `useradd -m runner && cp -a /src /home/runner/repo && chown -R runner:runner /home/runner/repo && ls /home/runner/repo` | 0 | 0s |  | scripts<br>src<br>tests<br>web<br>xtask |
| S4 | `curl -fsSL https://sh.rustup.rs \| sh -s -- -y --profile minimal --default-toolchain none --no-modify-path && rustup --version` | 0 | 19s |  | info: downloading 5 components<br>warn: the missing active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been auto-installed<br>warn: this might cause rustup commands to take longer time to finish than expected<br>info: you may opt out with `RUSTUP_AUTO_INSTALL=0` or `rustup set auto-install disable`<br>info: the currently active `rustc` version is `rustc 1.100.0 (0ef1bc386 2026-11-09)` |
| S5 | `curl -fsSL https://github.com/EmbarkStudios/cargo-deny/releases/download/0.20.2/cargo-deny-0.20.2-aarch64-unknown-linux-musl.tar.gz \| tar -xz -C /tmp && mv /tmp/cargo-deny-0.20.2-aarch64-unknown-linux-musl/cargo-deny ~/.cargo/bin/ && cargo-deny --version` | 0 | 1s |  | cargo-deny 0.20.2 |
| L6 | `rustup toolchain install` | 0 | 0s |  | info: using existing install for 1.100.0-aarch64-unknown-linux-gnu<br>info: the active toolchain `1.100.0-aarch64-unknown-linux-gnu` has been installed<br>info: it's active because: overridden by '<repo>/rust-toolchain.toml' |
| L7 | `cargo fmt --all --check` | 0 | 2s |  | (no output) |
| L8 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 16s |  |     Checking pernix-store v0.0.1 (<repo>/crates/pernix-store)<br>    Checking pernix-cli v0.0.1 (<repo>/crates/pernix-cli)<br>    Checking pernix-engine v0.0.1 (<repo>/crates/pernix-engine)<br>    Checking pernix-daemon v0.0.1 (<repo>/crates/pernix-daemon)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.28s |
| L9 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 14s |  |     Checking pernix-cli v0.0.1 (<repo>/crates/pernix-cli)<br>    Checking pernix-engine v0.0.1 (<repo>/crates/pernix-engine)<br>    Checking pernix-api v0.0.1 (<repo>/crates/pernix-api)<br>    Checking pernix-daemon v0.0.1 (<repo>/crates/pernix-daemon)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.51s |
| L10 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 2s |  |     Checking sha2 v0.11.1<br>    Checking rand v0.10.4<br>    Checking proptest v1.12.0<br>    Checking pernix-orca v0.0.1 (<repo>/crates/pernix-orca)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.23s |
| L11 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 1s |  |     Checking pernix-orca v0.0.1 (<repo>/crates/pernix-orca)<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.30s |
| L12 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 2s |  |    Compiling pernix-svc v0.0.1 (<repo>/crates/pernix-svc)<br>   Compiling syn v3.0.10<br>    Checking serde_json v1.0.154<br>   Compiling serde_derive v1.0.229<br>    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.76s |
| L13 | `cargo test --workspace --locked` | 0 | 670s | 172 result lines: passed 1932, failed 0, ignored 4 |    Doc-tests pernix_svc<br>running 2 tests<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok<br>test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s |
| L14 | `cargo test --workspace --all-features --locked` | 0 | 660s | 173 result lines: passed 1956, failed 0, ignored 6 |    Doc-tests pernix_svc<br>running 2 tests<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 77) - compile fail ... ok<br>test crates/pernix-svc/src/selfdel.rs - selfdel::input_is_bin_path_only (line 81) - compile fail ... ok<br>test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s |
| L15 | `cargo test -p pernix-orca --all-features --locked` | 0 | 20s | 17 result lines: passed 265, failed 0, ignored 0 | test fake_cli_runs_at_once_while_other_threads_fork ... ok<br>test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.16s<br>   Doc-tests pernix_orca<br>running 0 tests<br>test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s |
| L16 | `cargo deny --locked check advisories licenses bans` | 0 | 2s |  |              ├── pernix-api v0.0.1 (*)<br>             ├── (dev) pernix-cli v0.0.1 (*)<br>             ├── pernix-daemon v0.0.1 (*)<br>             └── pernix-engine v0.0.1 (*)<br>advisories ok, bans ok, licenses ok |
| L17 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  |     └── thiserror-impl v2.0.21<br>        └── thiserror v2.0.21<br>            └── ts-rs v12.0.1<br>                └── pernix-model v0.0.1 (*)<br>bans ok |
| L18 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s |  | bans ok |

## History

- First macOS cargo attempt: steps 8, 9 and 10 exited 101 (`cargo test`). Every failure was `SocketPathTooLong` (len 120, max 103), e.g. `crates/pernix-api/src/listen.rs:645` `cli_socket_modes_peer_pid_and_stale_handling`, plus 18 `pernix-orca` client and transport tests at `crates/pernix-orca/src/client.rs:537`. Cause: the harness set TMPDIR inside the deep worktree scratch path. CI's TMPDIR is short. TMPDIR moved to `mktemp -d /tmp/pnxev.XXXXXX` and job 1 was rerun in full. The table above is the rerun. No product code changed.
- First Linux container: L1 (`node --test ...`) exited 1. One failure, `url_base_single_place` (`tests/unit/release-workflow.test.mjs:168`): `git ls-files -z` gave `fatal: not a git repository`, because a `git archive` tree has no `.git` and the CI checkout does. Its other check steps (L2 to L5) and every cargo step (L6 to L18) exited 0. The check job was rerun in a fresh container with step G1 added. No product code changed.
