---
status: approved
createdAt: 2026-11-17T07:49:35Z
updatedAt: 2026-11-17T07:52:46Z
approvedAt: 2026-11-17T07:52:46Z
---

# Requirements: Platform skeleton

**Spec ID:** 2026-11-17-platform-skeleton
**Author:** architect worker, task_6763961e760d

## Introduction

Breakdown row P1 of Pernix (`proposal.md` §4). Lays down build and CI frame for whole platform: Rust cargo workspace with every planned crate stubbed, `web/` Vite + Preact + TS scaffold, `xtask`, CI on macOS, Windows, Linux. No product behaviour. Later specs (P2-P14, W1-W4) fill crates one by one without reshaping workspace, crate boundaries or CI jobs.

## Alignment with Product Vision

- K18: Rust, heavy attention to performance and heap allocations. P1 fixes toolchain, lint set, release profile and dependency set every later crate inherits.
- `proposal.md` §1.8: two binaries `pernixd` (daemon) and `pernix` (CLI), pure model and rules crates, Preact + TS SPA embedded later in `pernixd`.
- `architecture.md` §3 crate layout, §9 allocation strategy, §11 CI matrix on ubuntu, macos, windows.
- Q12 ruling (recommended option b): v1 ships macOS, Windows, Linux. CI on all three from first Rust PR.
- K22: designs approved (2026-11-17, design system 2.1), P1 deps (L2, designs) met.

## Goals

- **G1.** `cargo build --workspace --locked` succeeds on macOS, Windows, Linux with crates `pernix-model`, `pernix-rules`, `pernix-store`, `pernix-orca`, `pernix-engine`, `pernix-api`, `pernix-svc`, `pernix-daemon` (bin `pernixd`), `pernix-cli` (bin `pernix`), `xtask`.
- **G2.** Toolchain, edition, lints, release profile, workspace dependency versions fixed in one place each and inherited by every member.
- **G3.** `pernixd --version` and `pernix --version` print name and workspace version, exit 0.
- **G4.** `web/` typechecks, lints, tests and builds with locked deps, Node version same as existing CI.
- **G5.** CI runs cargo job and web job on `ubuntu`, `macos`, `windows` beside existing generator job `check`, all green on the P1 PR.
- **G6.** `design.md` names every lint and every third-party dependency P1 uses with its performance or allocation reason. It may also carry the planned dependency set for P2-P14 with reasons as an informative table, marked not binding on versions.

## Non-goals

- **NG1.** Any product behaviour: model types, store, Orca reader, routes, daemon loop, CLI commands. Own specs P2-P8.
- **NG2.** Windows GUI subsystem for `pernixd` (`windows_subsystem`). P8 service scope.
- **NG3.** Release workflow, cross targets (`aarch64-*`, `*-musl`, Windows ARM), checksums, bootstrap. P9.
- **NG4.** Web app shell, design tokens, routing, SSE, Playwright. W1.
- **NG5.** Embedding `web/dist` in `pernixd`. P10.
- **NG6.** TS type generation from Rust. P5.
- **NG7.** Zero-allocation tick test, counting `GlobalAlloc`, `dhat` bench job, nightly soak. P4, P14.
- **NG8.** Any change to generator, plugin tree (`src/`, `pernix/`, `scripts/`, `tests/`) or existing `check` job steps. Already correct, L2 scope.
- **NG9.** README or `docs/architecture/` prose beyond spec closeout rule.

## Requirements

### Requirement 1: Workspace and crates

**User Story:** As implementer of a later P spec, I want every planned crate present with fixed name, path and dependency direction, so that my PR touches only its own crates.

#### Acceptance Criteria

1. WHEN `cargo metadata --locked` runs at repo root THEN workspace SHALL list exactly members `crates/pernix-model`, `crates/pernix-rules`, `crates/pernix-store`, `crates/pernix-orca`, `crates/pernix-engine`, `crates/pernix-api`, `crates/pernix-svc`, `crates/pernix-daemon`, `crates/pernix-cli`, `xtask`.
2. WHEN workspace builds THEN `pernix-daemon` SHALL produce binary `pernixd` and `pernix-cli` SHALL produce binary `pernix`. All other `pernix-*` crates SHALL be libraries.
3. WHEN a member manifest is read THEN it SHALL inherit `version`, `edition`, `rust-version`, `license`, `repository` from `[workspace.package]` and lints from `[workspace.lints]`.
4. WHEN `design.md` is approved THEN it SHALL fix internal crate dependency graph (which `pernix-*` crate may depend on which), and P1 manifests SHALL declare exactly that graph as path dependencies.
5. IF `pernix-model` or `pernix-rules` gains a normal dependency on an async runtime or I/O crate (`tokio`, `hyper`, `axum`, `notify`, or any crate design.md lists as I/O) THEN CI SHALL fail.
6. WHEN workspace version is read THEN it SHALL equal `src/pernix/VERSION` (`0.0.1`) at P1 merge.

### Requirement 2: Toolchain and pinning

**User Story:** As maintainer, I want one pinned toolchain and pinned dependency versions, so that every machine and CI runner builds same bits.

#### Acceptance Criteria

1. WHEN `rustup` resolves toolchain in repo THEN `rust-toolchain.toml` SHALL select one exact stable version (`x.y.z`, not `stable`) with components `rustfmt` and `clippy`.
2. WHEN `[workspace.package]` is read THEN `edition` SHALL be `2024` and `rust-version` SHALL equal toolchain version.
3. WHEN `[workspace.dependencies]` is read THEN it SHALL list only third-party crates a workspace member actually depends on (normal, dev or build), each with exact version requirement (`=x.y.z`) and `default-features = false` unless design.md states why defaults are needed. A crate enters it, exactly pinned, in the spec that first uses it, so its version is chosen then and lands in `Cargo.lock`.
4. WHEN a member declares a third-party dependency THEN it SHALL use `workspace = true`. Member manifests SHALL NOT carry version strings for third-party crates.
5. WHEN repo is checked out THEN `Cargo.lock` SHALL be committed, and every CI cargo command SHALL pass `--locked`.
6. WHEN P1 stubs compile THEN they SHALL use std only at runtime. Third-party crates enter `[workspace.dependencies]` and member manifests in the spec that first uses them (R2.3).

### Requirement 3: Lints and profiles

**User Story:** As human owner (K18), I want allocation and performance lints and a lean release profile from day one, so that later crates cannot drift from the performance bar.

#### Acceptance Criteria

1. WHEN `[workspace.lints]` is read THEN it SHALL include `unsafe_code = "deny"` and clippy lints targeting needless heap allocation and copies beyond clippy defaults, each named with reason in `design.md`.
2. WHEN CI runs clippy THEN `cargo clippy --workspace --all-targets --locked -- -D warnings` SHALL exit 0.
3. WHEN `cargo fmt --all --check` runs THEN it SHALL exit 0, using one committed `rustfmt.toml` or rustfmt defaults as design.md states.
4. WHEN release profile is read THEN it SHALL set `lto`, `codegen-units`, `strip`, `panic` per `architecture.md` §9.9 or design.md's stated deviation.

### Requirement 4: Binaries print version

**User Story:** As agent or human, I want `pernixd` and `pernix` to report their version, so that install and bootstrap specs have a fixed probe.

#### Acceptance Criteria

1. WHEN `pernixd --version` runs THEN it SHALL print `pernixd <workspace version>` plus newline to stdout and exit 0.
2. WHEN `pernix --version` runs THEN it SHALL print `pernix <workspace version>` plus newline to stdout and exit 0.
3. WHEN `-V` is passed instead of `--version` THEN output and exit code SHALL equal criteria 1 and 2.
4. IF either binary gets no argument or any other argument THEN it SHALL print one usage line to stderr and exit 2.
5. WHEN either binary runs THEN it SHALL NOT read config, write files, open sockets or spawn processes.

### Requirement 5: Tests

**User Story:** As maintainer, I want one test per crate wired now, so that later specs add tests to an existing harness.

#### Acceptance Criteria

1. WHEN `cargo test --workspace --locked` runs THEN each of the 10 members SHALL run at least one passing test.
2. WHEN `pernix-daemon` and `pernix-cli` tests run THEN each SHALL execute its built binary (`CARGO_BIN_EXE_*`) and assert Requirement 4 criteria 1, 3, 4.
3. WHEN a test spawns a process THEN it SHALL clear inherited env, set `HOME` (and `USERPROFILE` on Windows) to a fresh temp dir, and pass no `CLAUDE_CONFIG_DIR` or `ORCA_*` variable.
4. WHEN any test runs THEN it SHALL NOT invoke real `claude`, `agy`, `opencode` or `orca`, touch live config, or raise an OS auth or permission dialog.

### Requirement 6: xtask

**User Story:** As implementer of P5 and P9, I want an `xtask` crate and alias in place, so that build and release commands land as subcommands without new wiring.

#### Acceptance Criteria

1. WHEN `cargo xtask --help` runs at repo root THEN `.cargo/config.toml` alias SHALL run `xtask` and it SHALL print usage and exit 0.
2. IF `cargo xtask` gets an unknown subcommand THEN it SHALL print usage to stderr and exit 2.
3. WHEN P1 merges THEN `xtask` SHALL carry no subcommand with side effects.

### Requirement 7: Web scaffold

**User Story:** As implementer of W1, I want a Vite + Preact + TS app under `web/` with typecheck, lint, test and build already green, so that W1 starts on screens, not tooling.

#### Acceptance Criteria

1. WHEN `npm ci` runs in `web/` THEN it SHALL install from committed `web/package-lock.json` with every direct dependency pinned to exact version.
2. WHEN `npm run typecheck`, `npm run lint`, `npm test`, `npm run build` run in `web/` THEN each SHALL exit 0.
3. WHEN `web/` declares Node version THEN it SHALL equal Node version used by existing CI job (`22.18.0`).
4. WHEN `npm test` runs THEN at least one component test SHALL render root component without a real browser.
5. WHEN `npm run build` completes THEN `web/dist/` SHALL reference no external URL (no CDN, no remote font), so later CSP `default-src 'self'` holds.
6. WHEN repo is checked out THEN `web/node_modules/`, `web/dist/` and cargo `target/` SHALL be git-ignored.
7. WHEN app renders THEN it SHALL show placeholder only. No screen from `design/`.

### Requirement 8: CI

**User Story:** As foreman, I want stable named CI jobs on three OSes, so that every later P and W PR is gated the same way and branch protection can name jobs once.

#### Acceptance Criteria

1. WHEN a push or pull request event fires THEN CI SHALL run cargo job and web job, each on `ubuntu`, `macos`, `windows`, plus unchanged existing job `check`.
2. WHEN cargo job runs THEN it SHALL run, in order, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, and `cargo deny check advisories licenses bans`. `cargo deny` SHALL read its config from the path design.md fixes, and `bans` SHALL enforce Requirement 1 criterion 5.
3. WHEN web job runs THEN it SHALL run `npm ci`, typecheck, lint, test, build in `web/`.
4. WHEN one OS leg fails THEN other legs SHALL still run to completion and report.
5. WHEN cargo job installs toolchain THEN it SHALL take version from `rust-toolchain.toml`, not a separate CI pin.
6. WHEN CI runs on Windows THEN fmt and lint results SHALL equal Linux results for same commit (line endings fixed by `.gitattributes` or tool config).
7. WHEN `design.md` is approved THEN it SHALL fix job ids and display names. Later specs SHALL add steps inside these jobs, not rename them.
8. WHEN P1 PR is opened THEN all CI jobs SHALL pass on it with no other PR merged first.

## Non-Functional Requirements

### Code Architecture and Modularity
- `pernix-model`, `pernix-rules`: pure, no async, no I/O (R1.5).
- Only `pernix-orca` and `pernix-svc` may spawn processes in later specs. Design.md records this per crate.
- Stub crates hold no placeholder APIs beyond what their one test needs.

### Performance
- Every dependency choice in design.md states its allocation and runtime cost and the rejected alternative.
- P1 binaries pull no third-party crate (R2.6).
- CI caches cargo registry and build output so repeat runs stay fast. Cache key includes `Cargo.lock` and toolchain version.

### Security
- Web build self-contained (R7.5).
- CI actions referenced by version tag or SHA as existing workflow does. No new secrets.
- Tests sandboxed per R5.3, R5.4.

### Reliability
- `--locked` everywhere (R2.5). Toolchain pinned (R2.1). Same commands pass locally and in CI.

### Usability
- Local dev runs same commands as CI: cargo commands at root, npm scripts in `web/`.
