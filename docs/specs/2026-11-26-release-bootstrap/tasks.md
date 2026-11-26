---
status: approved
createdAt: 2026-11-26T04:57:52Z
updatedAt: 2026-11-26T07:17:11Z
approvedAt: 2026-11-26T04:58:58Z
completedAt: 2026-11-26T07:17:11Z
---

# Tasks: release-bootstrap

**Spec ID:** 2026-11-26-release-bootstrap
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

Common to every task (repeat of binding rules; each worker reads this block plus its own):

- Read requirements.md and design.md sections named in the task. Follow them exactly; a gap → `orca orchestration ask`, never guess.
- SAFETY: scratch HOME and data dirs only, never real `~/.pernix`, `~/.claude`, `~/.local/bin`, `~/Library/LaunchAgents`; never a real service manager (tripwire `crates/pernix-svc/tests/tripwire.rs` stays green); live-built (`PERNIX_LIVE_SVC=1`) binaries only ever run `--version`; never real `orca`, `claude`, `agy`, `opencode`, gh auth, SSH keys, `~/.gitconfig`; listeners loopback, ephemeral ports; never push, tag, create a release, run or rerun a workflow; no sudo, osascript, security, sfltool, GUI, browser, Docker Desktop start.
- Env scrub: explicit `unset CLAUDE_CONFIG_DIR` and one explicit `unset NAME` line per inherited `ORCA_*` name (find with `env | cut -d= -f1 | grep '^ORCA_'`); never zsh parameter-expansion patterns.
- Rust: `export PATH="$HOME/.cargo/bin:$PATH"`. Every gate command under a hard timeout: `perl -e 'alarm shift; exec @ARGV' <s> <cmd>` (cargo test 1500, clippy 900, node tests 600). Cargo tasks use their own scratch `CARGO_TARGET_DIR` (never shared with a concurrent run), `cargo clean -p <member>` for each member the gate builds before the gate, scratch dir deleted before worker_done. Disk: stop if free space < 8 GiB.
- JS: pnpm only, `node:test` only, no new dependency, check-pm test stays green. No new action, crate or tool beyond design.md.
- Every task leaves `node scripts/build.mjs --check` green. No real user name, home path, private repo name or token-shaped literal in committed files. Commits carry no co-author line.

- [x] 1 xtask release commands (`tag-check`, `dist`, `sums`, `manifest`)
  - Files: xtask/src/release.rs, xtask/src/main.rs, xtask/Cargo.toml, xtask/tests/cli.rs, tests/fixtures/release/manifest.txt, Cargo.lock
  - Isolation: worktree
  - Purpose: R2 commands, the only code that builds, hashes and writes the manifest (design "Components: xtask", DR3, DR4, DR5, "Data Models").
  - Leverage: `xtask/src/main.rs` dispatch and `gen_ts()` (`$CARGO` lookup) stay; widen the match to an arg slice, add 4 arms → `release.rs`, 4 `USAGE` lines. `gen-ts` arm and `gen_ts()` byte-unchanged. `sha2.workspace = true` edge only (no new crate in `Cargo.lock`). Hand arg loop, no clap.
  - Do NOT touch `version_matches_plugin` (task 3 replaces it) and do NOT create `src/pernix/bin/` (task 3).
  - Implement per design table: `tag-check <tag>`; `dist --target --version --out` (refuse version ≠ `CARGO_PKG_VERSION` or target ∉ `TARGETS` before spawning cargo; child `cargo build --release --locked -p pernix-cli -p pernix-daemon --bin pernix --bin pernixd --target <t>` with `PERNIX_LIVE_SVC=1`, musl targets `CARGO_TARGET_<T>_LINKER=rust-lld`; copy to `<bin>-<v>-<t>[.exe]`; `pernixd <v>\n` byte check); `sums --version --dir [--target]...`; `manifest --sums --version --url-base --out [--target]...`; `manifest --empty --out`. Manifest text format exactly as design "manifest.txt"; `tests/fixtures/release/manifest.txt` = writer output for the fixed test sums.
  - Tests (names exact): `release.rs` `tag_check_*`, `expected_names`, `sums_golden`, `sums_twice_identical`, `sums_missing_binary_fails`, `sums_extra_file_fails`, `manifest_golden`, `manifest_bad_line_fails`, `manifest_set_mismatch_fails`, `manifest_url_rules`, `manifest_empty`, `version_line_check`, `exe_suffix`; `xtask/tests/cli.rs`: usage lists 4 commands, `help_is_ok`/`bogus_is_usage` unchanged, `dist --version 9.9.9` refused before any cargo spawn.
  - Gate: `cargo fmt --all --check`; `cargo clippy -p xtask --all-targets --locked -- -D warnings`; `cargo test -p xtask --locked`; `cargo test -p pernix-svc --test tripwire --locked`; `node scripts/build.mjs --check`. Never run `dist` in this task (task 8 does).
  - Proves: R2.1-R2.7, R1.2 (command side), R3.2 format side.

- [x] 2 Generator asset rule for `src/<plugin>/bin/`
  - Files: scripts/build.mjs, tests/unit/build.test.mjs
  - Isolation: worktree
  - Purpose: R4 (design "scripts/build.mjs (changed)", reuse table).
  - Leverage: `loadPlugin`, `listDir`, `buildManifest` `put(path, bytes, mode)`, `diffManifest`, `materialize` prune, existing `agy/bin` rule (`scripts/build.mjs:236-257`).
  - Implement: `loadPlugin` reads `src/<p>/bin/` (real dir, flat regular files; dir/symlink entry → fail `src/<p>/bin/<f>: bin/ must be flat regular files`; name also in `src/<p>/agy/bin/` → fail `src/<p>/bin/<f>: also in src/<p>/agy/bin/`); mode 0o755 if any exec bit else 0o644; `buildManifest` emits `<p>/bin/<f>` and `<p>/agy/bin/<f>`; `MANAGED_SUBTREES` += `bin`.
  - Do not add `src/pernix/bin/` here; repo output stays byte-identical (`--check` clean).
  - Tests (new cases in `tests/unit/build.test.mjs`, tmp src trees): `bin files emitted to claude and agy trees with modes`, `--check reports missing, drifted, mode drifted and extra bin files`, `removed bin source is pruned`, `bin dir entry and symlink refused`, `bin name colliding with agy/bin refused`, `plugin without bin/ output unchanged`; existing tests and goldens untouched.
  - Gate: `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs`; `node scripts/build.mjs --check`.
  - Proves: R4.1-R4.4.

- [x] 3 Plugin manifest, version decoupling, LF attributes
  - Deps: 1, 2
  - Files: src/pernix/bin/manifest.txt, src/pernix/VERSION, xtask/src/main.rs, Cargo.toml, .gitattributes, pernix/bin/manifest.txt, pernix/agy/bin/manifest.txt, pernix/.claude-plugin/plugin.json
  - Isolation: worktree
  - Purpose: R3.3, R3.5 (Q2 (a)), DR13, `.gitattributes` (design Integration Points).
  - Implement: `cargo xtask manifest --empty --out src/pernix/bin/manifest.txt` (`format 1`, `version 0.0.0`); `src/pernix/VERSION` 0.0.1 → 0.0.2; `Cargo.toml` comment `# == src/pernix/VERSION (R1.6)` → `# plugin VERSION decoupled (P9 Q2)`; in `xtask/src/main.rs` replace `version_matches_plugin` by `manifest_version_not_above_workspace` (`include_str!("../../src/pernix/bin/manifest.txt")`, version ≤ `CARGO_PKG_VERSION`, zero-asset manifest passes) and add `committed_manifest_parses`; `.gitattributes` += `/src/pernix/** text eol=lf`, `/pernix/** text eol=lf`; regenerate with `node scripts/build.mjs` (only the listed `pernix/` files change; if others change, stop and ask).
  - Gate: `cargo test -p xtask --locked`; `cargo clippy -p xtask --all-targets --locked -- -D warnings`; `node scripts/build.mjs --check`; `node --test --test-concurrency=1 tests/unit/*.test.mjs`.
  - Proves: R3.2, R3.3, R3.5 (`manifest_version_not_above_workspace`, `committed_manifest_parses`).

- [x] 4 POSIX sh bootstrap, SessionStart hooks, bootstrap integration tests
  - Deps: 3
  - Files: src/pernix/bin/pernix-bootstrap, src/pernix/hooks/hooks.src.yaml, src/pernix/hooks/bin/bootstrap.sh, src/pernix/hooks/bin/pernix-bin.sh, tests/integration/bootstrap.test.mjs, .github/workflows/build.yml, pernix/bin/pernix-bootstrap, pernix/agy/bin/pernix-bootstrap, pernix/hooks/hooks.json, pernix/hooks/wrap-claude.sh, pernix/hooks/bin/bootstrap.sh, pernix/hooks/bin/pernix-bin.sh, pernix/opencode/plugin.ts, pernix/agy/hooks.json, pernix/agy/hooks/wrap-agy.sh, pernix/agy/hooks/bin/bootstrap.sh, pernix/agy/hooks/bin/pernix-bin.sh
  - Isolation: worktree
  - Purpose: R5, R7, R11.6-R11.8 bootstrap side (design "src/pernix/bin/pernix-bootstrap", flowchart, DR8-DR12, DR14 bootstrap bullet, DR15, "Hooks (new)", "Bootstrap state", "Output lines", "Error Handling").
  - Implement: one sh script, modes foreground / `--hook` / `--run`; target map (Rosetta via `sysctl -n hw.optional.arm64`); P8 paths per OS; manifest parse; zero-asset manifest silent; missing/bad checksum refused (R5.12); installed = `<bin>/pernixd --version` + `<data>/service.json`; never downgrade; marker check `<data>/uninstalled` in hook/run only (present → silent, unreadable → line), flag `--respect-uninstall` in `--run` only, marker never written/removed; `mkdir` lock with 10 min age-out + `stage.*` sweep; https-only URL rule (loopback http for tests); curl (`--proto '=https' --proto-redir '=https'`, `--max-time min(120, remaining)`) else wget; `sha256sum` else `shasum -a 256`; chmod 0755 then `<stage>/pernix daemon install --from <stage>`; exit 75 silent; Windows Git Bash `powershell.exe … pernix-bootstrap.ps1 -PathOnly` after success (DR12; ps1 arrives in task 6, missing ps1 → skip PATH step with no extra line); unix PATH hint suffix; `trap` cleanup; detach `nohup sh "$self" --run </dev/null >"$log" 2>&1 &`; hook probe 0.8 s kill watchdog; 300 s overall deadline via `bounded` helper, install only with ≥ 60 s left, `PERNIX_BOOTSTRAP_DEADLINE_S` may only lower it; `last.txt`/`bootstrap.log`; exact output lines from design table. Hooks per design (`../../bin/` relative, `pernix-bin.sh` prints `{"PERNIX_BIN":…}` only when installed). Regenerate `pernix/` (`node scripts/build.mjs`); if emitted paths differ from the Files list, stop and ask C before committing.
  - `.github/workflows/build.yml` `check` job only: append `tests/integration/bootstrap.test.mjs` to the `node --test` line; add `- run: sh -n src/pernix/bin/pernix-bootstrap`. Nothing else in build.yml.
  - Tests (`tests/integration/bootstrap.test.mjs`, node:test, `isolatedEnv`, loopback server `127.0.0.1:0` with modes ok/404/500/drop mid-body/slow/drip, stub `pernix`/`pernixd` per design): one `test()` per design R9.5 row, names exact: `fresh install`, `idempotent rerun`, `upgrade v1 to v2`, `never downgrade`, `bad checksum`, `missing checksum`, `empty manifest`, `failed download 404 and 500`, `interrupted download`, `non-https URL`, `unsupported platform`, `target map`, `concurrent`, `exit 75`, `install fails`, `hook backgrounds the install`, `background failure shown next session`, `stopped daemon respected`, `uninstall then hook`, `explicit install then hook`, `hook and run pass the flag`, `marker unreadable`, `hook with network down`, `hung probe`, `deadline`, `writes confined`, `real HOME untouched`, `real binaries` (skipped unless `PERNIX_TEST_REAL_BIN_DIR`), `bootstrap_scan sh` (no `| sh`, `| bash`, `eval`, `sudo`, `su `, `doas`, `osascript`, `security`; `uninstalled` only in `[ -f`/`[ -r`/`[ -e`/`[ -L` tests).
  - Gate: `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`; `sh -n` on bootstrap and both hook scripts; `node scripts/build.mjs --check`; `cargo test -p pernix-svc --test tripwire --locked`.
  - Proves: R5.1-R5.14, R7.1-R7.6, R11.6-R11.8, R8.2 (sh half), R8.4, R9.5 cases, NFR up-to-date < 200 ms (`idempotent rerun`).

- [x] 5 Release workflow and its static test
  - Deps: 1
  - Files: .github/workflows/release.yml, tests/unit/release-workflow.test.mjs
  - Isolation: worktree
  - Purpose: R1, R8.1, R9.1 static half (design "release.yml (new)", DR1, DR3, DR6, DR7).
  - Implement: workflow shape exactly per design (`tag` → 6-row `build` matrix per DR1, `fail-fast: true` → `publish`; top `permissions: contents: read`; top `env: RELEASE_REPO: Pernix-Labs/pernix-releases`; every job `timeout-minutes`; only `cargo xtask tag-check|dist|sums|manifest` runs; `gh release create … --repo "$RELEASE_REPO"` with `GH_TOKEN: ${{ secrets.PERNIX_RELEASES_TOKEN }}` on that step only). `uses:` only `actions/checkout`, `actions/upload-artifact`, `actions/download-artifact`, each pinned to a full 40-hex commit sha with `# vX.Y.Z` comment: resolve each sha from the action's official GitHub repo release tag (read-only `git ls-remote https://github.com/actions/<name> refs/tags/<tag>`; no gh auth; record tag + sha in the commit message). Never name `PERNIX_LIVE_SVC`. Never run the workflow.
  - Tests (`tests/unit/release-workflow.test.mjs`, line-structural, names exact): `tag push is the only trigger`, `uses pinned to the three allowed actions`, `every job has timeout-minutes`, `permissions read only`, `no PERNIX_LIVE_SVC`, `every cargo run is cargo xtask`, `url_base_single_place` (`git ls-files` content: `pernix-releases` only on the `RELEASE_REPO:` line and in `manifest.txt` files), `no_private_literals` (files this spec adds: no `/Users/`, `C:\Users\<name>`, `ghp_`, `github_pat_`).
  - Gate: those tests; `/usr/bin/ruby -ryaml -e 'YAML.load_file(ARGV[0])' .github/workflows/release.yml`; `cargo test -p pernix-svc --test tripwire --locked` (`workflows_never_build_live_tests` green with the new file); `node scripts/build.mjs --check`.
  - Proves: R1.1-R1.10 (static), R8.1, R8.3, R8.6, R9.1 (static part).

- [x] 6 PowerShell bootstrap and its tests
  - Deps: 4, 5
  - Files: src/pernix/bin/pernix-bootstrap.ps1, tests/integration/bootstrap-ps1.test.ps1, tests/unit/release-workflow.test.mjs, pernix/bin/pernix-bootstrap.ps1, pernix/agy/bin/pernix-bootstrap.ps1
  - Isolation: worktree
  - Purpose: R6, R5.14 ps1 side (design "pernix-bootstrap.ps1 (new)", DR12).
  - Implement: `param([switch]$PathOnly)`; PS 5.1 built-ins only; same decisions, lines, exit codes as sh foreground; TLS 1.2 process flag; `Invoke-WebRequest -UseBasicParsing -TimeoutSec min(120, remaining) -MaximumRedirection 5`; `Get-FileHash -Algorithm SHA256`; lock dir; 300 s stopwatch deadline, install only with ≥ 60 s left; no marker check, no `--respect-uninstall` (foreground only); `-PathOnly` adds bin dir to User `Path` when missing (skipped when `$IsWindows` is false); `chmod 0755` staged files on non-Windows pwsh. Never `Invoke-Expression`/`iex`, `-Verb RunAs`, `Set-ExecutionPolicy`. Regenerate `pernix/`.
  - Tests: `tests/integration/bootstrap-ps1.test.ps1` (plain asserts, own `TcpListener` server on `127.0.0.1:0` in a thread job; cases `fresh`, `idempotent`, `upgrade`, `never downgrade`, `bad checksum`, `missing checksum`, `404`, `drop mid-body`, `unsupported`, `exit 75`, `path only skipped off Windows`); `tests/unit/release-workflow.test.mjs` += `bootstrap_scan ps1` (no `iex`, `Invoke-Expression`, `RunAs`, `Set-ExecutionPolicy`, `sudo`).
  - Run the ps1 test only if `docker info` already succeeds: official Microsoft PowerShell image pinned by digest (resolve digest with `docker pull` + `docker inspect --format '{{index .RepoDigests 0}}'`, record it in the commit message), `docker create --network none <image>@sha256:<digest> pwsh -NoProfile -File /work/tests/integration/bootstrap-ps1.test.ps1`, `docker cp` a clean tar (`COPYFILE_DISABLE=1`, no AppleDouble) to `/work`, `docker start -a`, `docker rm`. `docker info` fails → static scan only; say so in worker_done. Never start Docker Desktop.
  - Gate: `node --test --test-concurrency=1 tests/unit/*.test.mjs`; `node scripts/build.mjs --check`; ps1 container run (or recorded static-only).
  - Proves: R6.1-R6.3, R8.2 (ps1 half), R9.7 (ps1 part).

- [x] 7 Uninstall marker in pernix-svc and pernix-cli
  - Deps: 1
  - Files: crates/pernix-svc/src/purge.rs, crates/pernix-svc/src/swap.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/svc.rs, crates/pernix-daemon/tests/svc_uninstall.rs, crates/pernix-daemon/tests/svc_install.rs
  - Isolation: worktree
  - Purpose: R11.1-R11.5, R11.9-R11.11 (design DR14, "Crate changes (R11 only)"; foreman msg_b4e16a210f20, msg_538356b9c2a2). Allowed daemon/CLI change for this purpose only (NG3).
  - Implement: `purge.rs` `UNINSTALLED = "uninstalled"`; step 7 writes the marker last under the held `InstallLock` (create `<data>` 0700 if absent; 0600 via temp + rename; content `uninstalled by pernix daemon uninstall at <unix ms>`); failure before → no marker; `--purge` skips marker and `install.lock`, no `rmdir`, marker not in `kept`; `Report.marker`, `Report.purge_kept_marker`. `swap.rs` `Plan.respect_uninstall`, S2 step right after `InstallLock::acquire` per DR14 (plain: remove, error → exit 5 nothing changed; flagged: regular file → `Report.skipped = true`, unreadable/non-regular → exit 5 fail closed, absent → plain install), `Report.skipped`. `cli.rs` `Daemon::Install { from, respect_uninstall }` (`--respect-uninstall`). `svc.rs`: pass flag; skipped → exit 0 line `skipped: uninstalled by the user`, `--json` `"skipped": true`; uninstall lines `marker: wrote <path> (the plugin will not reinstall; run pernix daemon install to undo)`; with `--purge` instead exactly the DR14 `data: kept …` line (unix `rm -rf <data>`, Windows `Remove-Item -Recurse -Force "<data>"`). No new route, form, exit code, dependency, wire type; `Cargo.lock` unchanged.
  - Tests new (names exact): `purge.rs` `uninstall_writes_marker`, `uninstall_creates_data_for_marker`, `uninstall_failure_writes_no_marker`, `purge_keeps_marker_and_dir`, `purge_after_marker_passes_resolve`; `swap.rs` `install_clears_marker`, `install_marker_remove_error_changes_nothing`, `respect_uninstall_skips_with_marker`, `respect_uninstall_fails_closed_on_unreadable`, `respect_uninstall_without_marker_installs`, `respect_uninstall_upgrade_unaffected`; `svc_uninstall.rs` `uninstall_then_flagged_install_skips`, `explicit_install_after_uninstall_clears_marker`; `svc_install.rs` `flagged_install_json_skipped`.
  - Tests updated, never deleted (R11.11): `purge.rs` `purge_keeps_unknown_entries` (`purge.rs:648` → data dir holds exactly `install.lock`, `uninstalled` + unknown; every seeded `KNOWN`/`UNINSTALL` file still asserted gone); `svc_uninstall.rs` `purge_removes_known_and_keeps_unknown` (`:109` same, plus `data: kept …` line exactly once in stdout), `repo_dir_untouched_by_bytes_and_mtime` (dir contents assert), `full_uninstall_leaves_no_service_files` (marker present, `marker: wrote` line); refusal tests unchanged and assert no marker.
  - Gate (own scratch `CARGO_TARGET_DIR`): `cargo clean -p pernix-svc -p pernix-cli -p pernix-daemon -p pernix-orca -p pernix-store`; `cargo build -p pernix-orca --features fake --bin fake-orca`; `cargo build -p pernix-store --features fake --bin fake-gh`; `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`; `cargo test -p pernix-svc -p pernix-cli -p pernix-daemon --locked`; `cargo test -p pernix-cli --test parity --locked`; tripwire green. Then `cargo test --workspace --all-features --locked` once.
  - Proves: R11.1-R11.5, R11.9-R11.11, R8.3, NG3 scope.

- [x] 8 Local CI evidence (E1-E7)
  - Deps: 2, 4, 5, 6, 7
  - Files: docs/specs/2026-11-26-release-bootstrap/ci-evidence.md
  - Purpose: R9.1-R9.9 (design "Local evidence" E1-E7) plus local runs of every CI job step (CI ruling: GitHub refuses macOS jobs for billing).
  - Setup: AC power, wrap every step in `caffeinate -s`; clean clone of the spec head into a scratch dir (`git clone --no-hardlinks <worktree> <scratch>` then checkout the head sha; never the human repos); scratch `CARGO_TARGET_DIR`, scratch HOME, env scrub as common block; hard timeout per step.
  - Run and record per step (command, exit code, last 20 lines, tool versions `rustc -V`, `cargo -V`, `node -v`, `pnpm -v`, `cargo deny -V`, commit sha), summed real test totals (passed/failed/ignored per run):
    - macOS jobs of `.github/workflows/build.yml`: every step of `cargo (macos-15)` and `web (macos-15)` with the same commands and flags, in order (`web` steps from `web/` with pnpm).
    - Linux: only if `docker info` already succeeds: `ubuntu:24.04` container per `docs/specs/2026-11-23-service/ci-evidence.md` method (no mounts, clean tar via `docker cp`, non-root user `runner`, node 22.18.0, rustup 1.100.0), every step of the `cargo (ubuntu-24.04)` and `check` jobs. Else record "Linux not run: docker info failed".
    - Windows: cross-clippy only (`cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc --locked -- -D warnings`), recorded as not proven.
    - E1 static; E2 macOS arm64 `dist`/`sums`/`shasum -a 256 -c`/`manifest`/`--version` (live binaries: `--version` only); E3 container `dist` both musl targets, `sha256sum -c`, aarch64 `--version` + `ldd`, x86_64 ELF `e_machine` 0x3e, `bootstrap.test.mjs` under dash; E4 `PERNIX_LIVE_SVC=1 cargo clippy --target <t> -p pernix-cli -p pernix-daemon --locked -- -D warnings` for `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` (`rustup target add` std only); E5 `bootstrap.test.mjs` on the Mac, then with `PERNIX_TEST_REAL_BIN_DIR` = non-live `cargo build --release -p pernix-cli -p pernix-daemon` + fake-orca + fake-gh; E6 ps1 container run (or static-only record); E7 cleanup (scratch dirs, containers, volumes; real HOME check entries unchanged).
  - Any failure: record it, fix nothing outside this file, report `--outcome failed` naming the step unless C says otherwise.
  - Proves: R9.1-R9.9, R5 NFR timing, R8.4.

- [x] 9 Closeout docs: unproven list, first-tag checklist, follow-ups, requirement-to-test table
  - Deps: 8
  - Files: docs/specs/2026-11-26-release-bootstrap/ci-evidence.md, docs/test-cases/product/MT-REL-1-first-tag.md
  - Purpose: R10.1-R10.5 (design "Closeout (R10)").
  - `ci-evidence.md` gains: R10.1 unproven list (at least: real tag run on GitHub, upload to the release repo, 5 non-macOS-arm64 targets on real runners, `x86_64-apple-darwin` and Windows binaries running, Windows Git Bash and ps1 on real Windows (ps1 on Linux pwsh only or static-only), live-built `daemon install` from the bootstrap on any real host, SmartScreen/Gatekeeper first run, anything task 8 recorded as not run); R10.4 follow-ups (bootstrap opt-out switch, Q8 (b)); R10.5 list (purge keeps `<data>` with `install.lock` + `uninstalled`; uninstall writes the marker, install clears it; new `pernix daemon install --respect-uninstall`); requirement-to-test table: every R1.1-R11.11 criterion → test name(s) or evidence step, with pass/fail from task 8.
  - `docs/test-cases/product/MT-REL-1-first-tag.md` (MT-PEER-1 format, "human only, never run by an agent", ≤ 10 steps, exact commands, expected output, undo): step 1 create public repo `Pernix-Labs/pernix-releases` (or another name, then edit `RELEASE_REPO`) with an initial commit and secret `PERNIX_RELEASES_TOKEN` (fine-grained, contents: write on that repo only); version bump; merge; tag + push; watch the Release run; verify 14 assets + `shasum -a 256 -c`; `cargo xtask manifest` from the release `SHA256SUMS` into `src/pernix/bin/manifest.txt`, `node scripts/build.mjs`, PR; last: fresh scratch HOME bootstrap on the Mac → `pernix: installed X.Y.Z`, undo `pernix daemon uninstall`.
  - Acceptance: R10.3 text ready to paste verbatim into PR body and notice (section `## Merge report`).
  - Proves: R10.1-R10.5.

## Requirement-to-task map

| Requirement | Task | Tests / evidence |
|---|---|---|
| R1.1-R1.10 | 5 (static), 1 (`tag-check`), 8 | `release-workflow.test.mjs`, `url_base_single_place`, E1; real run unproven (9) |
| R2.1-R2.7 | 1, 8 | `release.rs` unit, `xtask/tests/cli.rs`, E2, E3 |
| R3.1-R3.5 | 1, 3 | `manifest_*`, `committed_manifest_parses`, `manifest_version_not_above_workspace` |
| R4.1-R4.5 | 2, 4 | `build.test.mjs` bin cases, `--check` |
| R5.1-R5.14 | 4 | `bootstrap.test.mjs` |
| R6.1-R6.3 | 6 | `bootstrap-ps1.test.ps1`, `bootstrap_scan ps1` |
| R7.1-R7.6 | 4 | `hook backgrounds the install`, `hook with network down`, `hung probe`, `--check` |
| R8.1-R8.6 | 4, 5, 6, 7 | scans, tripwire, `no_private_literals` |
| R9.1-R9.9 | 8 | E1-E7, `ci-evidence.md` |
| R10.1-R10.5 | 9 | `ci-evidence.md`, `MT-REL-1-first-tag.md` |
| R11.1-R11.5, R11.9-R11.11 | 7 | `purge.rs`/`swap.rs` unit, `svc_uninstall.rs`, `svc_install.rs` (new + updated) |
| R11.6-R11.8 | 4 | `uninstall then hook`, `explicit install then hook`, `hook and run pass the flag`, `marker unreadable`, `bootstrap_scan sh` |
