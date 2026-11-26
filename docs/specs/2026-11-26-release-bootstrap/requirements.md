---
status: approved
createdAt: 2026-11-26T04:33:33Z
updatedAt: 2026-11-26T04:55:25Z
approvedAt: 2026-11-26T04:55:25Z
---

# Requirements: release-bootstrap (tag release, checksum manifest, sh/ps1 bootstrap, SessionStart hook)

**Spec ID:** 2026-11-26-release-bootstrap
**Author:** architect worker, task_77edaecfb4dc

## Introduction

Plan P63 = proposal §4 row P9 (`proposal.md:133`): "Tag release on all targets, checksum manifest, sh and ps1 bootstrap, SessionStart hook, generator asset rule." Paths: `.github/workflows/release.yml`, `xtask/`, `src/pernix/`, `scripts/build.mjs`, `pernix/`.

Product text (`proposal.md:61`, §1.8): "Release binaries ship prebuilt with a SHA-256 manifest and a SessionStart bootstrap that installs or upgrades the binary and the login service on macOS, Windows and Linux." Detail: research `architecture.md` D7 (`:30-33`), §10 (`:254-292`).

Human ruling 2026-11-26 (thread th_1fe0273d78, `plan.md:58`): **"O1"** = start now, test locally as far as possible; real tagged GitHub release, Windows and Intel builds stay unproven until Actions billing is fixed; merge report says so. Consequence: no tag push, no GitHub release, no workflow run. Workflow proven by static checks + running its build/package/checksum steps locally through the same scripts the workflow calls. Bootstrap proven end to end against a loopback file server with scratch HOME. R9, R10 encode this.

Rulings used (binding): Q11-Q16 = recommended options (`plan.md:70`): Q11 (a) public release repo (`proposal.md:168`), Q12 (b) macOS + Windows x64 + Linux + Windows ARM (`proposal.md:169`), Q13 (a) no signing, accept first-run warnings (`proposal.md:170`). Supply chain (goal): no new third-party action or dependency without asking; actions pinned by commit sha; artifacts carry checksums; bootstrap never pipes a download into a shell, never needs sudo.

Existing inputs reused (checked before design, as the goal asks):

| Existing | File | Reuse |
|---|---|---|
| `xtask` dispatch + `gen-ts` | `xtask/src/main.rs:6-51` | add subcommands beside `gen-ts`; `gen-ts` untouched. Alias `cargo xtask` (`.cargo/config.toml`) unchanged |
| version sync test | `xtask/src/main.rs:55-61` (P1 R1.6, `platform-skeleton/requirements.md:59`) | replaced per Q2 (a) (R3.5; "P9 may change the sync rule", `platform-skeleton/design.md:498`) |
| `sha2` workspace pin | `Cargo.toml` `sha2 =0.11.1`; reason row names P9 (`platform-skeleton/design.md:462`) | checksums in xtask; no new crate |
| `[profile.release]` | `Cargo.toml` (`lto thin`, `codegen-units 1`, `strip`, `panic abort`; `architecture.md:250`) | release builds use it unchanged |
| generator manifest, `--check`, modes, prune | `scripts/build.mjs:326-401`, `:409-463` | new bin rule plugs into `buildManifest`; `--check` covers it |
| hook intents `startup-context`, `environment-export` | `scripts/lib/hooks.mjs:8-9`, `:27-41`; agy `scripts/lib/agy-hooks.mjs:83-87`; OpenCode units `:518-528` | bootstrap and `PERNIX_BIN` hooks use existing intents; no new intent |
| plugin installer (L2, PR #2) | `scripts/install.sh` | unchanged; it installs the `pernix/` tree that carries the bootstrap |
| P8 install + swap | `pernix daemon install --from <dir>` (`service/requirements.md:117-127` R4; `service/design.md:249-284` S1-S10) | bootstrap's only install step; P8 owns lock (exit 75), version probe, swap, rollback |
| P8 path table | `service/design.md:195-204` | bin dir `~/.local/bin`, `%LOCALAPPDATA%\Pernix\bin`; data dir `~/.pernix` |
| P8 tripwire | `crates/pernix-svc/tests/tripwire.rs` `workflows_never_build_live_tests` | must stay green (Q3) |
| test isolation | `tests/helpers/isolated-env.mjs`; `tests/integration/install.test.mjs` pattern | bootstrap tests |
| container method | `service/ci-evidence.md:12-20`, `:105` (`ubuntu:24.04`, `docker cp` of a clean tar, no mounts) | Linux local runs |

## Alignment with Product Vision

- Charter K18 (Rust daemon + CLI) and K19 (one plugin, marketplace "Pernix Labs"): users get `pernix`/`pernixd` without a Rust toolchain.
- D7 (`architecture.md:30-33`): bootstrap replaces the orca-dashboard staged plugin-cache auto-updater and covers OpenCode and agy, where auto-update is off.
- K15 / proposal §1.9: agents need `pernix` on PATH or `PERNIX_BIN` to run `pernix watch` (deferred here by watch NG4, cli NG3, service NG1).
- Rulings > designs > proposal. No design screen covers install; screen 12 shows daemon version only (`design/screens/system/build.py:666`), unchanged.

## Goals

- **G1.** `release.yml` on a `vX.Y.Z` tag builds `pernix` + `pernixd` for 6 targets, writes `SHA256SUMS`, publishes one release; every build/package/checksum step is one `cargo xtask` call that also runs locally.
- **G2.** The plugin tree carries a manifest pinning version, URL and SHA-256 per target per binary, plus the sh and ps1 bootstrap, emitted by `scripts/build.mjs` and covered by `--check`.
- **G3.** A SessionStart hook installs or upgrades binaries and the login service through `pernix daemon install --from <verified dir>`, prints at most one line, never blocks the session, never needs elevation, never runs unverified bytes.
- **G4.** Harness sessions find the CLI through `PERNIX_BIN` even when PATH is stale.
- **G5.** Evidence (R9): static workflow checks, local xtask runs (macOS arm64 native, Linux container, other targets cross-check), bootstrap end to end against a loopback server with scratch HOME. Nothing touches real install dirs, `~/.pernix`, `~/.claude`, service managers, remotes, tags or releases.
- **G6.** Closeout lists exactly what is unproven and a short manual checklist for the human's first real tag (R10).

## Non-goals

- **NG1.** Embedding the web SPA in `pernixd`, ETag, CSP. P10 (`proposal.md:135`). Release binaries carry no web assets yet.
- **NG2.** Starting workers (P11), spec engine (P12). Breakdown.
- **NG3.** Any daemon or CLI behaviour change, except exactly the uninstall marker of R11 (foreman msg_b4e16a210f20): `pernix daemon uninstall` writes it, `pernix daemon install` clears it or, with the new `--respect-uninstall` flag, honours it. Code in `crates/pernix-svc` (`purge.rs`, `swap.rs`) and the `daemon install`/`uninstall` command in `crates/pernix-cli`, tests in `crates/pernix-daemon/tests`. Nothing else in the daemon or CLI changes; tripwire test unchanged (Q3 (a)).
- **NG4.** Hand-written `web/` files. threads-docs-ui owns `web/` except `web/src/api`; this spec regenerates nothing there (no wire change).
- **NG5.** Code signing, notarization, Authenticode. Ruled Q13 (a). Any later signing = new question for the human.
- **NG6.** Other SessionStart hooks (arm-watch reminder, `.pernix/` hand-edit guard, `pernix` skill). M1 (`proposal.md:142`); M1's "bootstrap" hook is delivered here.
- **NG7.** `pernix-bootstrap --from-source` (`architecture.md:292`). A source build without `PERNIX_LIVE_SVC=1` cannot install (service RK4); developers keep the MT-SVC flow (`PERNIX_LIVE_SVC=1 cargo build --release` + `pernix daemon install --from target/release`).
- **NG8.** Shell rc edits on unix. Q7.
- **NG9.** Nightly or PR-time release builds, `nightly.yml`. P14.
- **NG10.** Running the release workflow, pushing a tag, creating a GitHub release, creating the public release repo or its token secret. Human ruling O1; repo/secret creation is the human's (Q1).

## Requirements

### Requirement 1: Tag release workflow

Sources: `proposal.md:61`, `:133`; `architecture.md:256-257`, `:269-271`; rulings Q11, Q12, Q13 (`plan.md:70`); goal (supply chain).

**User Story:** As the human, I want a tag to produce a release for every supported platform, so that users never build from source.

#### Acceptance Criteria

1. `.github/workflows/release.yml` SHALL trigger only on `push` of tags matching `v[0-9]+.[0-9]+.[0-9]+`; no `pull_request`, `schedule` or `workflow_dispatch` trigger.
2. WHEN the tag version differs from the workspace version in `Cargo.toml` THEN the workflow SHALL fail before any build, naming both values.
3. The workflow SHALL build `pernix` and `pernixd` in the release profile for exactly: `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`, `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` (separate per-target assets, no universal2 file).
4. Release binaries SHALL be built with live service managers (`PERNIX_LIVE_SVC=1`, service DS1), since P8 install needs them (service RK4). Per Q3 (a) xtask sets the variable on its own `cargo build` child (R2.6) and `release.yml` SHALL never name it, so the tripwire test stays green unchanged.
5. Every build, package and checksum step SHALL be a single `cargo xtask <cmd>` invocation (R2); the workflow SHALL hold no inline build logic beyond toolchain/target setup and upload.
6. Every `uses:` SHALL pin a full 40-hex commit sha with the version tag as a trailing comment; only `actions/checkout`, `actions/upload-artifact` and `actions/download-artifact` SHALL appear (Q4 (a)); no other action; release creation and upload SHALL use the runner's preinstalled `gh` (no release action).
7. Workflow `permissions` SHALL default to `contents: read`; `GITHUB_TOKEN` SHALL stay read-only in every job; only the publish job SHALL use the fine-grained token secret (contents: write on the release repo only, Q1 (a)).
8. Every job SHALL set `timeout-minutes`.
9. WHEN all target jobs succeed THEN one publish job SHALL create one release named `vX.Y.Z` holding every binary of R1.3, `SHA256SUMS` and the plugin manifest (R3); IF any target job fails THEN nothing SHALL be published.
10. The release host SHALL be the public repo `Pernix-Labs/pernix-releases` (Q1 (a), following human ruling Q11 (a)). The name is a default the human may change, so the release URL base SHALL be defined in exactly one place: one `release.yml` `env` value passed as the URL-base input of the R2 manifest command. A test SHALL fail when the URL base appears in any other committed source, script or workflow file.

### Requirement 2: xtask release commands

Sources: `architecture.md:72` ("xtask: … release packaging, checksums, plugin manifest"), `:269-271`; `platform-skeleton/design.md:113`, `:410`, `:462`.

**User Story:** As a maintainer, I want the workflow's steps as xtask commands, so that the same code runs in CI and locally.

#### Acceptance Criteria

1. `cargo xtask` SHALL gain release subcommands (names in design) for: build both binaries for one target into an output dir under asset names `<bin>-<version>-<target>[.exe]`; write `SHA256SUMS` (`sha256sum` text format, sorted) for a dir; write the plugin manifest (R3) from a `SHA256SUMS` file, a version and a URL base.
2. `cargo xtask gen-ts` and `--help` behaviour SHALL stay unchanged except `--help` listing new commands.
3. Checksums SHALL use the workspace `sha2` pin; xtask SHALL add no crate to `Cargo.lock`.
4. IF the output dir is missing a binary, or `SHA256SUMS` lists a file absent from the dir or misses one present THEN the command SHALL fail naming the file.
5. WHEN the checksum command runs twice on the same files THEN output SHALL be byte-identical.
6. xtask SHALL be the only place that sets `PERNIX_LIVE_SVC=1` for release builds, on its own `cargo build` child (Q3 (a)); `release.yml` SHALL never name the variable; no xtask code path SHALL run `cargo test` with it set.
7. WHEN a built binary's `--version` (`pernixd X.Y.Z`, `crates/pernix-daemon/src/main.rs:20`) does not match the version argument THEN the build command SHALL fail.

### Requirement 3: Checksum manifest in the plugin

Sources: `proposal.md:61` ("SHA-256 manifest"); `architecture.md:30-31`, `:265`, `:270-271`.

**User Story:** As the bootstrap, I want the plugin to pin each binary's URL and SHA-256, so that a download is trusted only if it matches bytes the plugin was shipped with.

#### Acceptance Criteria

1. Per Q5 (a), release assets SHALL be raw binaries (12 files + `SHA256SUMS`, no archives), and the plugin source SHALL hold one manifest at `src/pernix/bin/` as a line-based text file that sh and ps1 read with built-ins (no jq, no JSON parser), naming: version, and per target per binary: file name, HTTPS URL, SHA-256.
2. The manifest SHALL be written only by the R2 manifest command; a test SHALL fail when a committed manifest does not parse or a hash is not 64 lowercase hex.
3. WHEN no release exists yet (this spec's merge state) THEN the committed manifest SHALL pin no assets and the bootstrap SHALL do nothing and print nothing (Q10 (a)).
4. After a tag, an agent or the human SHALL run the R2 manifest command on the release's `SHA256SUMS` and land the result in a normal PR (Q10 (a)); the workflow SHALL NOT push commits or branches or open PRs.
5. Per Q2 (a), plugin `src/pernix/VERSION` SHALL be decoupled from the workspace version: the P1 R1.6 equality test (`xtask/src/main.rs:55-61`) SHALL be replaced by a test asserting manifest version (= last released binary version) ≤ workspace version; a manifest with no assets (R3.3) passes.

### Requirement 4: Generator asset rule

Sources: `proposal.md:133` ("generator asset rule"); `scripts/build.mjs:13-14` (ownership), `:236-257` (agy-only `agy/bin`), `:326-401` (emission), `:55` (`MANAGED_SUBTREES`).

**User Story:** As the plugin build, I want plain plugin files (bootstrap, manifest) copied into every harness tree, so that each harness's hook can reach them.

#### Acceptance Criteria

1. `scripts/build.mjs` SHALL accept `src/<plugin>/bin/` as flat regular files and emit them into each harness tree that runs hooks (Claude/OpenCode tree `<plugin>/bin/`, agy tree `<plugin>/agy/bin/`) with source bytes and exec bit preserved.
2. IF `src/<plugin>/bin/` holds a directory, symlink or a name that also exists in `src/<plugin>/agy/bin/` THEN the build SHALL fail naming the path.
3. `node scripts/build.mjs --check` SHALL report missing, drifted, mode-drifted and extra files under the new paths; a removed source file SHALL be pruned on write.
4. Plugins without `src/<plugin>/bin/` SHALL generate byte-identical output to today (golden tests in `tests/unit/build.test.mjs`, `tests/unit/golden.test.mjs` unchanged).
5. Generated hook scripts SHALL locate the bootstrap relative to their own location in each harness tree, never via an absolute path or `CLAUDE_PLUGIN_ROOT` alone.

### Requirement 5: POSIX sh bootstrap

Sources: `proposal.md:61`; `architecture.md:272-277`, `:287-289`; P8 R4.1-R4.5 (`service/requirements.md:121-125`); goal (no unverified pipe, no sudo).

**User Story:** As a user on macOS, Linux or Windows Git Bash, I want the plugin to install or upgrade Pernix by itself, so that I never run manual setup.

#### Acceptance Criteria

1. `pernix-bootstrap` (POSIX sh, `sh -n` clean, runs under `/bin/sh` on macOS, `dash` on Linux, Git Bash on Windows) SHALL map the host to one R1.3 target (macOS arm64 hardware → `aarch64-apple-darwin` even under a Rosetta shell; Linux → `*-unknown-linux-musl`; MINGW/MSYS → `*-pc-windows-msvc` by `PROCESSOR_ARCHITECTURE`/`PROCESSOR_ARCHITEW6432`); IF no target matches THEN it SHALL print one line naming the platform and exit without network access.
2. WHEN `<bin>/pernixd --version` equals the manifest version AND `<data>/service.json` exists THEN it SHALL make no network request, spawn nothing else, print nothing, exit 0.
3. WHEN the manifest version is lower than the installed version THEN it SHALL change nothing (no downgrade) and print nothing.
4. WHEN an install or upgrade is due THEN it SHALL download both binaries into a fresh staging dir under `<data>/` (owner-only), with a bounded time per request, HTTPS only (plain `http://127.0.0.1:<port>` allowed for tests), using `curl` or else `wget`.
5. WHEN a downloaded file's SHA-256 differs from the manifest THEN it SHALL delete the staging dir, execute nothing from it, change nothing installed, and print one line naming the file and both hashes.
6. WHEN both hashes match THEN it SHALL set mode 0755 and run `<staging>/pernix daemon install --from <staging>` (P8 R4); downloaded bytes SHALL never be passed to a shell or interpreter.
7. IF `daemon install` exits 75 (another install running, P8 R4.2) THEN the bootstrap SHALL exit silently; IF it exits otherwise non-zero THEN it SHALL print one line with the exit code and the P8 message's first line.
8. Two concurrent bootstraps SHALL leave one install and no partial staging dir (own lock on the staging area plus P8 install lock).
9. Staging SHALL be removed after every outcome.
10. The script SHALL never call `sudo`, `su`, `doas`, `osascript`, `security` or write outside `<data>/` and the P8 bin dir (bin dir only through `daemon install`).
11. Output SHALL be at most one line per run; a failure in a background run (R7.2) SHALL be reported as that one line in the next session.
12. IF the manifest has no SHA-256 for a binary the target needs (entry missing, empty or not 64 lowercase hex) THEN it SHALL execute nothing downloaded, delete any staging dir, change nothing installed, and print one line naming the missing entry.
13. IF a download fails or is interrupted (non-200 status, connection dropped mid-body, timeout, short file) THEN it SHALL delete the staging dir, execute nothing from it, leave the existing install (bin dir, service definition, `service.json`) byte-for-byte untouched, and print one line naming the file and cause.
14. The background run (`--run`, R7.2) and the foreground run SHALL enforce one hard overall deadline of 300 s from start: every child (download, hash, install) gets at most the remaining time and is killed at the deadline; `daemon install` starts only when at least 60 s remain; on deadline the run removes staging, releases its lock, changes nothing installed, and reports one line. The deadline may be shortened (never lengthened) by `PERNIX_BOOTSTRAP_DEADLINE_S` for tests.

### Requirement 6: PowerShell bootstrap

Sources: `proposal.md:133` ("sh and ps1 bootstrap"); `architecture.md:272-273`, `:277-278`.

**User Story:** As a Windows user without Git Bash in the loop, I want the same bootstrap in PowerShell, so that Windows installs work the same way.

#### Acceptance Criteria

1. `pernix-bootstrap.ps1` SHALL implement R5.1-R5.13 with the same manifest, same decisions and same one-line outputs, using only Windows PowerShell 5.1 built-ins (`Invoke-WebRequest`, `Get-FileHash`), parsing with no `Invoke-Expression`/`iex`, no `-Verb RunAs`, no `Set-ExecutionPolicy` change.
2. Per Q6 (a), ps1 SHALL be the manual Windows path with the identical contract; the sh bootstrap stays the hook path on every OS, Git Bash included.
3. Per Q7 (a): on Windows, ps1 and the sh bootstrap under Git Bash SHALL add the P8 bin dir to HKCU `Environment` `Path` when missing, keeping existing entries, without elevation; on unix there SHALL be no rc edit, only one hint line (the run's one line) when `~/.local/bin` is not on PATH; harness sessions use `PERNIX_BIN` (R7.1).

### Requirement 7: SessionStart hooks

Sources: `proposal.md:61`; `architecture.md:30-33`, `:272-275` (`startup-context` hook, background, one line), `:279-280` (`environment-export`, `PERNIX_BIN`); service NG1 (`service/requirements.md:44`); cli NG3; watch NG4.

**User Story:** As an agent session, I want Pernix installed and reachable when the session starts, without waiting on a download.

#### Acceptance Criteria

1. `src/pernix/hooks/hooks.src.yaml` SHALL declare a `startup-context` hook that runs the bootstrap, and an `environment-export` hook that exports `PERNIX_BIN` = absolute path of the installed `pernix` (P8 bin dir) when that file exists; generated for Claude, OpenCode and agy by the existing pipeline.
2. Per Q9 (a), the startup hook SHALL check versions in the foreground within 1 s, run any download/install detached in the background, print at most one line of context (`pernix: installing X.Y.Z in the background`), and show the result in the next session (R5.11).
6. The hook path SHALL do no network I/O, so it SHALL return within the 1 s bound with the network down; its only child (`<bin>/pernixd --version`) SHALL run under a kill watchdog that keeps the whole hook within 1 s (a killed probe counts as an unreadable version: one line, no install).
3. IF the bootstrap fails or is missing THEN the hook SHALL fail open (session starts, existing `FAIL_OPEN_SH` behaviour, `scripts/lib/hooks.mjs:76`).
4. WHEN the hook runs on an up-to-date host (R5.2) THEN it SHALL add no context line.
5. `node scripts/build.mjs --check` SHALL be clean with the new hooks; agy and OpenCode emission notices SHALL not report the hooks as dropped.

### Requirement 8: Supply chain and safety checks

Sources: goal (supply chain, SAFETY); service C5 tripwire; `tests/helpers/isolated-env.mjs`.

**User Story:** As the human, I want the rules enforced by tests, so that a later edit cannot quietly break them.

#### Acceptance Criteria

1. A test SHALL fail WHEN any `uses:` in `release.yml` lacks a 40-hex sha, WHEN a job lacks `timeout-minutes`, or WHEN an action other than `actions/checkout`, `actions/upload-artifact`, `actions/download-artifact` appears (Q4 (a)).
2. A test SHALL fail WHEN either bootstrap contains a download piped into a shell or interpreter (`| sh`, `| bash`, `iex`, `Invoke-Expression`), or `sudo`/`RunAs`.
3. `crates/pernix-svc/tests/tripwire.rs` SHALL pass unchanged (Q3 (a)).
4. No test SHALL run a live-built (`PERNIX_LIVE_SVC=1`) `pernix` against a service manager; bootstrap tests SHALL use non-live binaries with `PERNIX_SVC_FAKE` or stub binaries.
5. The check-pm test SHALL stay green; no JS dependency added; Node tests use `node:test` only.
6. No committed file SHALL contain a real user name, home path, private repo name or token-shaped literal.

### Requirement 9: Local verification (ruling O1)

Sources: human ruling O1 (`plan.md:58`, goal); service `ci-evidence.md` method.

**User Story:** As the foreman, I want evidence for everything provable without GitHub Actions, so that the merge rests on runs, not on reading YAML.

#### Acceptance Criteria

1. Static: R8.1 test, `node scripts/build.mjs --check`, `sh -n` on the sh bootstrap and hook scripts, YAML parse of `release.yml` SHALL pass; a test SHALL assert every workflow build/package/checksum step is a `cargo xtask` call that R9.2-R9.3 also ran.
2. macOS arm64 (native, scratch `CARGO_TARGET_DIR`, hard timeout): the R2 commands SHALL build `aarch64-apple-darwin`, write `SHA256SUMS` that `shasum -a 256 -c` accepts, write a manifest that parses; both binaries SHALL print `--version` = workspace version.
3. Linux (`ubuntu:24.04` container, no mounts, clean tar copy, hard timeout): same commands SHALL build `aarch64-unknown-linux-musl`, which SHALL run `--version` in the container and be statically linked; `x86_64-unknown-linux-musl` SHALL build or be cross-checked (design picks).
4. Other targets (`x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`): `cargo clippy --target <t> -p pernix-cli -p pernix-daemon --locked -- -D warnings` with `PERNIX_LIVE_SVC=1` SHALL pass; recorded as cross-check only, not proven.
5. Bootstrap end to end (automated `node:test`, loopback HTTP server on `127.0.0.1:0`, `isolatedEnv` scratch HOME and data dir): SHALL prove fresh install, checksum verify, refuse a bad checksum (nothing executed: stub marker absent; nothing installed), upgrade (v1 → v2), idempotent rerun (zero requests on the server, no install call, no output), never downgrade (manifest lower than installed: zero requests, bin dir byte-identical, no output), checksum missing from the manifest refused (R5.12: nothing executed, nothing installed), failed or interrupted download (server drops the connection mid-body; server answers non-200) leaves the existing install byte-identical (R5.13), unsupported platform, concurrent runs, exit-75 silence, R11 marker cases (uninstall then hook: no install, no output, zero requests; explicit foreground install after uninstall, then hook: normal; marker unreadable: no install, one line, again next session; hook and `--run` pass `--respect-uninstall`, foreground does not), hook ≤ 1 s with the network down and with a hung `pernixd --version`, `--run` ends within a shortened deadline against a stalled server (staging removed, lock released, install untouched).
6. At least one R9.5 run SHALL use real non-live binaries built by the R2 command on macOS arm64 and reach `pernix daemon install --from <staging>` under `PERNIX_SVC_FAKE` with success; upgrade may use stubs.
7. R9.5 SHALL run in the Linux container too. ps1 (Q6 (a)): the R9.5 cases SHALL run under `pwsh` in the official Microsoft PowerShell image pinned by digest (dev-only tool), pulled with the docker CLI already in use; Docker Desktop SHALL never be started. IF `docker info` fails THEN ps1 evidence SHALL be static-only (R8.2 scan) and recorded as such. Either way this proves script logic only; real Windows stays unproven (R10.1).
8. Every run SHALL assert real HOME, `~/.pernix`, `~/.claude`, `~/.local/bin`, `~/Library/LaunchAgents` untouched (no new or changed entries), and SHALL leave no listener, container, volume or scratch dir behind.
9. Evidence SHALL be recorded per step (command, commit, result) in `docs/specs/2026-11-26-release-bootstrap/ci-evidence.md`.

### Requirement 10: Closeout report

Sources: human ruling O1 ("merge report says so"); `plan.md:60`.

**User Story:** As the human, I want to know exactly what is unproven and what to check at the first real tag.

#### Acceptance Criteria

1. Closeout SHALL list every unproven item, at least: real tag-triggered run on GitHub, release upload to the Q1 host, the 5 non-macOS-arm64 targets on real runners, `x86_64-apple-darwin` and Windows binaries running, Windows Git Bash and ps1 bootstrap on real Windows (ps1 proven on Linux `pwsh` only, or static-only per R9.7), live-built `daemon install` from the bootstrap on any real host, SmartScreen/Gatekeeper first-run behaviour (Q13 (a)).
2. Closeout SHALL give a manual first-tag checklist (≤ 10 steps, exact commands, expected output, undo), human only. Step 1 SHALL be: create the public repo (`Pernix-Labs/pernix-releases`, or the human's chosen name, then set the R1.10 URL base) and the fine-grained token secret (contents: write on that repo only). Then the version bump; last step a fresh-HOME bootstrap on the Mac.
3. The merge report (PR body and notice) SHALL carry R10.1 verbatim.
4. Closeout SHALL list follow-ups the human can ask for, at least: a bootstrap opt-out env switch (Q8 (b): not in this spec, product change).
5. The merge report (PR body and human notice) SHALL list both P8 behaviour changes and the new flag (foreman 2026-11-26, msg_538356b9c2a2): (1) `pernix daemon uninstall --purge` keeps `<data>` holding `install.lock` and `uninstalled` instead of removing it; (2) `pernix daemon uninstall` writes the uninstall marker and `pernix daemon install` clears it; (3) new `pernix daemon install --respect-uninstall`.

### Requirement 11: Respect an explicit uninstall

Sources: foreman request-changes msg_b4e16a210f20 (design RK7 rejected: "after an explicit 'pernix daemon uninstall' the next session must NOT reinstall the service"); P8 uninstall/purge (`service/design.md:293-307`, `crates/pernix-svc/src/purge.rs` `UNINSTALL`, `KNOWN`, `uninstall`); P8 install S2 (`service/design.md:272`).

**User Story:** As a user who ran `pernix daemon uninstall`, I want the plugin to leave Pernix uninstalled, so that my action is respected without a new switch.

#### Acceptance Criteria

1. WHEN `pernix daemon uninstall` (with or without `--purge`) succeeds THEN it SHALL, as its last step under the install lock, write the marker `<data>/uninstalled` (0600; `<data>` created 0700 when absent), where `<data>` is the P8 data dir: `$HOME/.pernix` on macOS and Linux, `%USERPROFILE%\.pernix` on Windows. IF uninstall fails THEN it SHALL write no marker.
2. `--purge` SHALL keep the marker and `install.lock`, SHALL NOT list them as unknown entries, and SHALL keep `<data>` holding only those two; every other purge rule stays as merged.
3. WHEN `pernix daemon install` runs without `--respect-uninstall` THEN, after taking the install lock and before any other change, it SHALL delete the marker (absent is fine); IF deletion fails THEN it SHALL change nothing and exit 5 naming the marker.
4. WHEN `pernix daemon install --respect-uninstall` runs AND the marker is a regular file THEN it SHALL change nothing, print `skipped: uninstalled by the user`, exit 0. IF the marker's state cannot be read (metadata error other than not found, or not a regular file) THEN it SHALL change nothing and exit 5 naming the marker (fail closed).
5. WHEN the marker is absent THEN `--respect-uninstall` SHALL behave exactly as plain install, so upgrades of an installed service are unaffected.
6. The bootstrap `--hook` and `--run` paths SHALL check the marker before any download and SHALL pass `--respect-uninstall` to `daemon install`; a present marker SHALL mean no download, no install, no output. The foreground bootstrap SHALL neither check the marker nor pass the flag (an explicit run is the user's intent), so its install clears the marker.
7. IF the marker exists but is not a readable regular file, or `<data>` exists but cannot be searched THEN the hook SHALL not install and SHALL print one line `pernix: cannot read uninstall marker <path>; not installing`, again in every later session until fixed; a `--run` that finds this SHALL report the same line in the next session (R5.11).
8. The bootstrap SHALL never write or delete the marker; only `daemon uninstall` writes it and only `daemon install` deletes it.
9. Tests: `pernix-svc` unit and `pernix-daemon/tests` (fake manager, scratch HOME) SHALL prove R11.1-R11.5 (uninstall writes marker; purge keeps it and the dir; plain install clears it; flagged install skips with marker, fails closed on an unreadable marker, installs and upgrades without one); R9.5 SHALL prove R11.6-R11.7.
10. WHEN `pernix daemon uninstall --purge` succeeds THEN its output SHALL include exactly one line saying the uninstall marker is kept and how to remove it (delete the data dir, or reinstall with `pernix daemon install`); exact text in design.md DR14 (foreman 2026-11-26, msg_538356b9c2a2).
11. The existing purge tests (`crates/pernix-svc/src/purge.rs` `purge_keeps_unknown_entries`, `crates/pernix-daemon/tests/svc_uninstall.rs` `purge_removes_known_and_keeps_unknown` and the other purge cases) SHALL be updated, not deleted, and SHALL still prove every other file is gone: after `--purge` the data dir holds exactly `install.lock` and `uninstalled` plus any unknown entries (foreman 2026-11-26, msg_538356b9c2a2).

## Non-Functional Requirements

### Code Architecture and Modularity
- xtask stays a dev tool, not shipped (`platform-skeleton/design.md:113`). Release logic in xtask, platform glue in the two bootstrap scripts, hook scripts thin (call the bootstrap).
- No daemon or CLI crate changes beyond the R11 uninstall marker (NG3).

### Performance
- Up-to-date SessionStart (R5.2): no network, one `pernixd --version` spawn, under 200 ms on the Mac (measured in R9.5).
- Hook ≤ 1 s, network up or down (Q9 (a), R7.6). Detached run ≤ 300 s total (R5.14).

### Security
- Integrity = SHA-256 pinned in the plugin, checked before any execute (`architecture.md:265`). HTTPS for real URLs.
- No elevation; per-user dirs only (`architecture.md:277`; service NG7).
- Staging dir owner-only; no secrets in workflow logs; publish token scoped to the release repo only (Q1 (a)).

### Reliability
- Bootstrap failure never blocks a session (R7.3). Interrupted download leaves no partial install (R5.9, R5.13; P8 S1 recovery).
- Concurrent sessions in two harnesses (`architecture.md:289-290`): one install, others silent (R5.7-R5.8).
- An explicit uninstall is never undone by a session start (R11); a marker that cannot be read fails closed (R11.7).

### Usability
- At most one line per session (`architecture.md:275`); silent when up to date.

## Open questions

1. [x] **Q1 Release host.** Ruling Q11 (a) says public release repo; name and credentials are open. (a) New public repo `Pernix-Labs/pernix-releases`; human creates it and a fine-grained token (contents: write on that repo only) as secret in `pernix-marketplace`; publish job uses it. (b) Make `pernix-marketplace` public; releases on it with `GITHUB_TOKEN` (`contents: write`). (c) Keep private, bootstrap uses `gh release download` (rejected by Q11). Rec: (a). Human creates repo + secret after merge; URLs in the manifest come from the R2 URL base, so tests never need it. **Ruled: (a), follows human ruling Q11 (a) (public release repo); repo name `Pernix-Labs/pernix-releases` is a default the human may change, so the release URL base lives in ONE place (R1.10); creating the public repo + fine-grained token secret (contents: write on that repo only) is step 1 of the first-tag checklist (R10.2). (foreman 2026-11-26, msg_5768d0cd9046)**
2. [x] **Q2 Plugin version vs binary version.** Today `src/pernix/VERSION` == workspace version (P1 R1.6, `xtask/src/main.rs:55-61`). A manifest PR lands after the tag, and plugin caches refresh on a version change (assumption: Claude plugin update keys on version), so it needs a plugin bump that breaks equality. (a) Decouple: plugin `VERSION` free; test asserts manifest version == last released binary version ≤ workspace version. (b) Keep equal; each release = tag vX, then manifest PR bumps both to vX+1 pre-release (binaries of X shipped by plugin X+1). (c) Keep equal, plugin cache refresh by content only (unverified). Rec: (a). **Ruled: (a) decouple, with the test described (R3.5). (foreman 2026-11-26, msg_5768d0cd9046)**
3. [x] **Q3 Tripwire vs release build.** `workflows_never_build_live_tests` (`crates/pernix-svc/tests/tripwire.rs`) fails on any `PERNIX_LIVE_SVC` line in a workflow other than `cargo clippy`; release needs a live build (P8 integration note, `service/design.md:61`). (a) xtask sets `PERNIX_LIVE_SVC=1` on its own `cargo build` child; `release.yml` never names the var; tripwire unchanged (R2.6). (b) Amend the test to allow `cargo build --release` lines in `release.yml`. Rec: (a). **Ruled: (a) (R1.4, R2.6, R8.3). (foreman 2026-11-26, msg_5768d0cd9046)**
4. [x] **Q4 Actions in `release.yml`.** Cross-job binary transfer needs `actions/upload-artifact` and `actions/download-artifact` (GitHub-owned, new to this repo), plus `actions/checkout` (already used, by tag). (a) Those three only, pinned by sha; no third-party action (no rust-cache, no install-action). (b) No artifact actions: create a draft release first, each target job uploads with `gh`, publish job downloads with `gh`, hashes and flips draft. Rec: (a). **Ruled: (a) allowed: GitHub-owned `actions/upload-artifact` and `actions/download-artifact`, pinned by full commit sha, version in a comment; no other new action (R1.6, R8.1). (foreman 2026-11-26, msg_5768d0cd9046)**
5. [x] **Q5 Asset and manifest format.** Research says archives + `manifest.json` (`architecture.md:269-271`); proposal says only "binaries … SHA-256 manifest". (a) Raw binaries (12 files + `SHA256SUMS`), manifest as a line-based text file sh and ps1 read with built-ins (no jq). (b) One `.tar.gz`/`.zip` per target + `manifest.json` (needs tar/Expand-Archive and a JSON parser in sh). Rec: (a). **Ruled: (a) (R3.1). (foreman 2026-11-26, msg_5768d0cd9046)**
6. [x] **Q6 ps1 role and proof.** Hooks run through sh on every harness (`wrap-claude.sh`; Windows Claude Code uses Git Bash), so sh is the hook path everywhere. No `pwsh` on this Mac. (a) ps1 = manual Windows path with identical contract; local proof by running the R9.5 cases in a `pwsh` container image pinned by digest (new dev-only tool); Windows itself unproven. (b) ps1 static checks only (parse in the same container or none), Windows manual checklist. (c) sh hook calls ps1 on Windows. Rec: (a) if the image is approved, else (b). **Ruled: (a) allowed as a dev-only tool: official Microsoft PowerShell image pinned by digest, pulled with the docker CLI already in use (never start Docker Desktop; if the daemon is not running, record static-only and say so); proves script logic only, real Windows listed as unproven (R6.2, R9.7, R10.1). (foreman 2026-11-26, msg_5768d0cd9046)**
7. [x] **Q7 PATH.** P8 leaves PATH to P9 (service NG2). (a) No rc edits on unix: one hint line when `~/.local/bin` is not on PATH, `PERNIX_BIN` hook for harness sessions; Windows ps1/Git Bash adds the bin dir to HKCU `Environment` `Path` (no elevation, `architecture.md:277-278`). (b) Also append to shell rc files. (c) `PERNIX_BIN` only, no Windows registry edit. Rec: (a). **Ruled: (a) (R6.3). (foreman 2026-11-26, msg_5768d0cd9046)**
8. [x] **Q8 Opt-out.** Proposal silent; plugin install then auto-installs a login service. (a) `PERNIX_BOOTSTRAP=off` env skips the bootstrap with no output. (b) No opt-out. Rec: (a), product change, small. **Ruled: (b) no opt-out in this spec: the proposal does not ask for one and a new env switch is a product change; listed in closeout as a follow-up the human can ask for (R5.12 removed, R10.4). (foreman 2026-11-26, msg_5768d0cd9046)**
9. [x] **Q9 Background vs foreground.** (a) Hook checks versions in the foreground (≤ 1 s), spawns download + install detached, prints `pernix: installing X.Y.Z in the background`; result shown next session. (b) Foreground with a 20 s bound, then give up. Rec: (a) per `architecture.md:274`. **Ruled: (a) (R7.2). (foreman 2026-11-26, msg_5768d0cd9046)**
10. [x] **Q10 Manifest at merge and after a tag.** No release exists. (a) Merge with a manifest pinning no assets (bootstrap silent); after the first tag, an agent or the human runs the R2 manifest command on the release's `SHA256SUMS` and opens a normal PR. (b) Workflow opens the manifest PR itself (needs `pull-requests: write` and pushes a branch). Rec: (a). **Ruled: (a) (R3.3, R3.4). (foreman 2026-11-26, msg_5768d0cd9046)**
