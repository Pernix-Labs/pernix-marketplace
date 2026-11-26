---
status: approved
createdAt: 2026-11-26T04:44:33Z
updatedAt: 2026-11-26T07:37:18Z
approvedAt: 2026-11-26T07:37:18Z
---

# Design: release-bootstrap

**Spec ID:** 2026-11-26-release-bootstrap
**Requirements:** [requirements.md](./requirements.md) (approved 520752e, foreman rulings msg_5768d0cd9046 folded)

## Overview

Four pieces, one PR:

1. `cargo xtask` gains `tag-check`, `dist`, `sums`, `manifest` (R2). Only code that builds, hashes, writes the manifest. Same commands in CI and locally.
2. `.github/workflows/release.yml` (R1): `tag` (`tag-check`) → `build` (6-target `dist` matrix) → `assemble` (secretless: `sums`, `manifest`, upload artifact `release`) → `publish` (download `release`, `gh release create` to `Pernix-Labs/pernix-releases`; the only job with the token, no checkout, no cargo). No build logic in YAML.
3. Plugin side (R3-R7): `src/pernix/bin/{manifest.txt, pernix-bootstrap, pernix-bootstrap.ps1}`, `src/pernix/hooks/{hooks.src.yaml, bin/bootstrap.sh, bin/pernix-bin.sh}`; `scripts/build.mjs` copies `src/<plugin>/bin/` into each harness tree (R4).
4. Tests + local evidence (R8, R9) and closeout docs (R10).

Crates change only for the uninstall marker (R11, NG3, foreman msg_b4e16a210f20): `pernix-svc` `purge.rs` writes it, `swap.rs` clears or honours it, `pernix-cli` adds `daemon install --respect-uninstall`. Bootstrap installs only through P8 `pernix daemon install --from <staging>`.

## Code Reuse Analysis

### Existing Components to Leverage

| Existing | Reused as is | New / changed |
|---|---|---|
| `xtask/src/main.rs` dispatch (`match (args.next(), args.next())`, `USAGE`, exit 2 on bad args), `gen_ts()` spawning `$CARGO` | dispatch pattern, `$CARGO` lookup, exit-code style; `gen-ts` arm and `gen_ts()` byte-unchanged (R2.2) | match widened to `args.collect::<Vec<_>>()` slices; 4 new arms → `release.rs`; `USAGE` + 4 lines; test `version_matches_plugin` replaced (Q2 (a), R3.5) |
| `xtask/tests/cli.rs` `run()` (env_clear, scratch HOME) | helper | new cases for the 4 commands |
| `.cargo/config.toml` alias `xtask = "run --quiet --locked --package xtask --"` | unchanged | — |
| `sha2 =0.11.1` workspace pin | `Sha256` | xtask `[dependencies] sha2.workspace = true` (edge only, no new crate in `Cargo.lock`, R2.3) |
| `[profile.release]` | unchanged | — |
| `scripts/build.mjs` `loadPlugin`, `listDir`, `buildManifest` `put(path, bytes, mode)`, `diffManifest` (missing/drifted/mode drifted/extra), `materialize` prune, `MANAGED_SUBTREES`, symlink refusal | all | `loadPlugin` reads `src/<p>/bin/` (flat, regular files, collision check vs `agy/bin`); `buildManifest` emits `<p>/bin/<f>` + `<p>/agy/bin/<f>` with source exec bit; `MANAGED_SUBTREES` += `bin` |
| hook pipeline: `loadHooksYaml` intents `startup-context`, `environment-export`; `wrap-claude.sh` (runs `sh hooks/bin/<id>.sh`, fail open, `CLAUDE_ENV_FILE` export); OpenCode `runHookScript` (`<p>/hooks/bin/<id>.sh`); agy `agy/hooks/bin/<id>.sh` (SessionStart / PreInvocation, env export on `run_command`) | all, no new intent | two hook scripts; both resolve `../../bin/` from their own dir, which is `<p>/bin/` (Claude, OpenCode) and `<p>/agy/bin/` (agy) (R4.5) |
| `scripts/install.sh` (L2) | unchanged | — |
| P8 `pernix daemon install --from <dir>` (S1-S10, exit 0/2/5/75, no-op "unchanged"), `pernixd --version` line `pernixd X.Y.Z`, path table, `service.json`, `PERNIX_SVC_FAKE` fake manager | bootstrap's install step, version source, paths, "installed" marker; tests use the fake | — |
| P8 `purge::uninstall` (step 4-5, `UNINSTALL`, `KNOWN`, `install.lock` kept unless `<data>` is removed), `swap::install` S2 (`InstallLock::acquire`, `swap.rs:593-595`), `paths::data_dir`, `record::FILE` | data dir and lock reused for the marker; no new path table entry | uninstall step 7 writes `<data>/uninstalled`; purge keeps it; S2 clears or honours it; `Plan.respect_uninstall: bool` |
| P8 tripwire `workflows_never_build_live_tests` | unchanged, stays green (Q3 (a)) | — |
| `tests/helpers/isolated-env.mjs` `isolatedEnv`, `assertIsolatedEnv` | bootstrap tests | — |
| `tests/integration/install.test.mjs` style (node:test, scratch, fake tools on `PATH`) | pattern | `tests/integration/bootstrap.test.mjs` |
| `docs/specs/2026-11-23-service/ci-evidence.md` container method (`ubuntu:24.04`, clean tar without AppleDouble, `docker cp`, no mounts, node 22.18.0, rustup 1.100.0) | Linux runs | — |
| `crates/pernix-daemon/tests/support/mod.rs:925-960` fake `extra-args`/`env` shape (fake orca, fake gh fail mode, `--ui-addr 127.0.0.1:0`) | real-binary case R9.6 | — |

Overlap check (goal): `gen-ts` and `scripts/build.mjs` do not package, hash or download anything today; no logic moves. `build.mjs` gains one source rule; `xtask` gains one module.

### Integration Points

- **P8 service:** bootstrap runs `<staging>/pernix daemon install --from <staging>`; files named `pernix[.exe]`, `pernixd[.exe]` in staging (S1 expects those names). Respects `stop` (record `enabled=false` + same version → silent).
- **Harnesses:** Claude (`hooks.json` → `wrap-claude.sh`), OpenCode (`opencode/plugin.ts`), agy (`agy/hooks.json`). Generated by existing emitters.
- **CI `build.yml`:** `check` job adds `tests/integration/bootstrap.test.mjs` to its `node --test` line and `sh -n src/pernix/bin/pernix-bootstrap`; `tests/unit/release-workflow.test.mjs` runs through the existing `tests/unit/*.test.mjs` glob. Cargo jobs unchanged (xtask tests ride `cargo test --workspace`).
- **`.gitattributes`:** `/src/pernix/** text=auto eol=lf`, `/pernix/** text=auto eol=lf` (sh scripts must stay LF on Windows checkouts; `text=auto` leaves binary files untouched).

## Architecture

```mermaid
graph TD
  subgraph CI [release.yml on tag vX.Y.Z]
    T[tag: cargo xtask tag-check] --> B[build matrix x6: cargo xtask dist]
    B -->|upload-artifact dist-target| A[assemble, no secrets]
    A --> S[cargo xtask sums]
    S --> M[cargo xtask manifest --url-base]
    M -->|upload-artifact release| P[publish, no checkout or cargo]
    P --> G[gh release create --repo RELEASE_REPO, GH_TOKEN on this step only]
  end
  G --> R[(Pernix-Labs/pernix-releases vX.Y.Z: 12 bins, SHA256SUMS, manifest.txt)]
  R -. human/agent PR, Q10 a .-> SM[src/pernix/bin/manifest.txt]
  SM --> BM[scripts/build.mjs]
  BS[src/pernix/bin/pernix-bootstrap, .ps1] --> BM
  HK[src/pernix/hooks] --> BM
  BM --> TREE[pernix/bin, pernix/agy/bin, hooks]
  TREE --> H[SessionStart hook bootstrap.sh]
  H --> BOOT[pernix-bootstrap --hook]
  BOOT -->|due| BG[pernix-bootstrap --run, detached]
  BG -->|curl/wget + sha256| R
  BG --> I[staging/pernix daemon install --from staging]
  I --> P8[(P8 swap: bin dir, service, service.json)]
```

### Design decisions

- **DR1 Runner map.** `macos-15`: `aarch64-apple-darwin`, `x86_64-apple-darwin` (target add). `windows-2025`: `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` (target add, MSVC ARM64 tools of the image). `ubuntu-24.04`: both `*-unknown-linux-musl`. One runner per target (6 matrix rows), `fail-fast: true`.
- **DR2 musl link = `rust-lld`.** xtask sets `CARGO_TARGET_<T>_LINKER=rust-lld` on its child for both musl targets: static, self-contained crt, no `musl-tools`, no cross tool, same on x86_64 runner and arm64 container. Alternative `ubuntu-24.04-arm` runner rejected: second runner kind, private-repo availability unverified.
- **DR3 Live build only in xtask.** `dist` child env: `PERNIX_LIVE_SVC=1` (Q3 (a)). `--target` always given, so artifacts land in `<target-dir>/<triple>/release/`, never in the host `debug`/`release` dirs that tests use; `pernix-svc/build.rs` `rerun-if-env-changed` keeps the two apart.
- **DR4 Version check without running cross binaries.** `dist` refuses `--version` ≠ xtask's `CARGO_PKG_VERSION` (= workspace) before building, then checks the built `pernixd` bytes contain `pernixd <v>\n` (`VERSION_LINE`, `crates/pernix-daemon/src/main.rs:20`). Works for all 6 targets (R2.7). Local evidence also runs `--version` where the host can (R9.2, R9.3).
- **DR5 Raw assets, text manifest** (Q5 (a)). Asset `<bin>-<version>-<target>[.exe]`. Manifest parsed by `read`/`case` in sh and `-split` in ps1.
- **DR6 URL base in one place** (R1.10). `release.yml` top-level `env: RELEASE_REPO: Pernix-Labs/pernix-releases`; publish builds `--url-base "https://github.com/$RELEASE_REPO/releases/download/$GITHUB_REF_NAME"` and `gh release create --repo "$RELEASE_REPO"`. Literal `pernix-releases` allowed only on that env line and inside xtask-written manifests (test R8 `url_base_single_place`).
- **DR7 Token.** Secret `PERNIX_RELEASES_TOKEN` (fine-grained, contents: write on the releases repo only), used as `GH_TOKEN` on the one `gh release create` step of `publish`. `publish` has no checkout, no toolchain and runs no cargo, so no build script runs beside the token; `sums` and `manifest` run in the secretless `assemble` job. Every checkout sets `persist-credentials: false`. Workflow `permissions: contents: read`, no job overrides (R1.7).
- **DR8 Bootstrap modes.** One sh script, three entry points: `pernix-bootstrap` (foreground, human/tests, prints line, exit 0/1), `--hook` (≤ 1 s: decide, spawn `--run` detached, print one line), `--run` (background worker, writes result to `<data>/bootstrap/last.txt`). ps1 is foreground only (manual path, Q6 (a)) plus `-PathOnly`.
- **DR9 Detach.** `nohup sh "$self" --run </dev/null >"$log" 2>&1 3>&- &`. All three fds redirected and the saved fd 3 closed, so the wrappers' `$(…)` capture (`RUN_SCRIPT_CAPTURE_SH`) and agy's file capture return at once.
- **DR10 Lock.** `mkdir <data>/bootstrap/lock` (atomic on every OS). Held → silent exit. Lock dir older than 10 min → removed (every network step is bounded, worst case ≈ 2 × 120 s + install 35 s, so older = dead holder). Same sweep removes `stage.*` older than 10 min (SIGKILL leftovers). Holder lifetime ≤ 300 s by DR15.
- **DR11 Installed = `<bin>/pernixd --version` + `<data>/service.json` exists.** No daemon call, no network. Unparsable version → refuse (never risk a downgrade).
- **DR12 Windows PATH** (Q7 (a)). After a successful install under Git Bash, sh runs `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <dir>/pernix-bootstrap.ps1 -PathOnly` (process-scope policy only; no user input in the command). ps1 `-PathOnly` reads the user `Path` raw from the HKCU `Environment` registry key (`DoNotExpandEnvironmentNames`) and, when the bin dir is missing, writes it back raw keeping the existing value kind (`REG_EXPAND_SZ` when unset), so `%VAR%` entries survive; then it broadcasts `WM_SETTINGCHANGE` (no elevation). Skipped when not on Windows (`$IsWindows` false on pwsh Core / Linux).
- **DR14 Uninstall marker** (R11). File `<data>/uninstalled` in the P8 data dir (`paths::data_dir`): macOS/Linux `$HOME/.pernix/uninstalled`, Windows `%USERPROFILE%\.pernix\uninstalled`. Content one line `uninstalled by pernix daemon uninstall at <unix ms>`, mode 0600. Smallest mechanism: one file, written and deleted only by Rust under the existing install lock, read by the bootstrap with `[ -f ]`/`[ -r ]`.
  - **Writer:** `purge::uninstall`, new step 7, last, under the held `InstallLock`, only after steps 2-6 succeeded; `<data>` created 0700 when absent (Windows: under the owner-only parent `%USERPROFILE%`). Uninstall failure → no marker.
  - **Purge:** step 5 skips `uninstalled` like `install.lock` (not deleted, not counted in `kept`, no "unknown entries" note); `r.kept.is_empty()` branch no longer removes `install.lock` or `rmdir(data)`: `<data>` stays with `install.lock` + `uninstalled`. A later `uninstall --purge` on that dir passes `resolve` (`install.lock` ∈ `MARKERS`). Output (R11.10, foreman 2026-11-26, msg_538356b9c2a2): `--purge` prints exactly one marker line instead of the plain `marker: wrote …` line: unix `data: kept <data> with install.lock and uninstalled (the uninstall marker stops the plugin reinstalling); to remove it run rm -rf <data>, or reinstall with pernix daemon install`; Windows `data: kept <data> with install.lock and uninstalled (the uninstall marker stops the plugin reinstalling); to remove it run Remove-Item -Recurse -Force "<data>", or reinstall with pernix daemon install` (`<data>` is the resolved path, double-quoted on Windows). When purge kept unknown entries, the hint names only the two files instead of the whole dir: unix `to remove them run rm -f <data>/install.lock <data>/uninstalled`, Windows `to remove them run Remove-Item -Force "<data>\install.lock", "<data>\uninstalled"`. `--purge` help: `Also delete the data directory contents Pernix owns; keeps install.lock and the uninstall marker.`
  - **Clearer:** `swap::install` S2, right after `InstallLock::acquire`, before recovery: `respect_uninstall = false` → `remove_file(marker)` (`NotFound` ok, other error → `Err` at S2, nothing changed, exit 5 `cannot remove <marker>: <err>`); `respect_uninstall = true` → `symlink_metadata(marker)`: regular file → return `Ok(Report { skipped: true, .. })` (exit 0, line `skipped: uninstalled by the user`, nothing changed); `NotFound` → continue as plain install; other error or not a regular file → `Err` at S2, exit 5 `cannot read <marker>: <reason>` (fail closed).
  - **Upgrade unaffected:** an installed service never has a marker (every install clears it at S2), so `--respect-uninstall` = plain install for every upgrade.
  - **Race closed:** a `--run` that passed its marker check before a concurrent uninstall still loses: uninstall writes the marker under the lock, and the flagged install re-checks it under the same lock.
  - **Bootstrap:** `--hook` checks the marker before the lock/spawn; `--run` checks again before downloading and passes `--respect-uninstall`; foreground runs skip the check and the flag (explicit user intent), so their install clears the marker. The bootstrap never writes or deletes it.
  - **Rejected:** heuristics (data dir present, binaries absent): purge removes the evidence and a fresh machine looks the same. Plugin-side state: three harness trees, and `pernix daemon uninstall` cannot find them. A marker in `$HOME` root: litters the home dir.
- **DR15 Bounds.** `--hook`: no network I/O at all (manifest read, `stat`, `mkdir` lock probe, one `pernixd --version`), so network state cannot delay it; the probe runs as `"$bin/pernixd" --version >"$tmp" 2>&1 </dev/null 3>&- & pid=$!` with a 0.5 s `kill -9` watchdog (0.87 s was measured with 0.8 s against the 1 s bound; killed → unreadable version line, no install), keeping the hook ≤ 1 s. `--run` and foreground: hard overall deadline `deadline = start + 300 s` (`date +%s`; `PERNIX_BOOTSTRAP_DEADLINE_S` may only lower it, tests); helper `bounded <cmd>` runs every child with the same kill watchdog set to `deadline - now`; curl also gets `--max-time min(120, remaining)`; `daemon install` starts only when ≥ 60 s remain (P8 bounds: stop 10+5+5 s, identity 15 s); on deadline: kill child, trap removes staging and lock, one line `pernix: gave up after <limit> s (<step>); nothing installed` with the effective limit (to `last.txt` in `--run`). Lock age-out (DR10, 10 min) > 300 s, so a live holder is never aged out.
- **DR13 Plugin version** 0.0.1 → 0.0.2 (plugin tree changes; decoupled per Q2 (a)). `Cargo.toml` comment `# == src/pernix/VERSION (R1.6)` → `# plugin VERSION decoupled (P9 Q2)`.

## Components and Interfaces

### `xtask/src/release.rs` (new) + `xtask/src/main.rs`

```
cargo xtask tag-check <tag>
cargo xtask dist --target <triple> --version <X.Y.Z> --out <dir>
cargo xtask sums --version <X.Y.Z> --dir <dir> [--target <triple>]...
cargo xtask manifest --sums <file> --version <X.Y.Z> --url-base <url> --out <file> [--target <triple>]...
cargo xtask manifest --empty --out <file>
```

| Cmd | Does | Fails (exit 1, one line naming the value) |
|---|---|---|
| `tag-check` | `tag == "v" + CARGO_PKG_VERSION` (R1.2) | `tag v0.2.0 != workspace 0.1.0` |
| `dist` | refuse version ≠ workspace; refuse target ∉ `TARGETS`; spawn `$CARGO build --release --locked -p pernix-cli -p pernix-daemon --bin pernix --bin pernixd --target <t>` with env `PERNIX_LIVE_SVC=1` (+ `CARGO_TARGET_<T>_LINKER=rust-lld` for musl); DR4 byte check on the built `pernixd` in `$CARGO_TARGET_DIR or <ws>/target` `/<t>/release/`, then copy both to `<out>/<bin>-<v>-<t>[.exe]` (a failed check leaves nothing in `<out>`) | cargo exit ≠ 0, missing binary, version line absent |
| `sums` | expected names = `--target` list (default `TARGETS`) × `{pernix, pernixd}`; dir must hold exactly those (+ optional `SHA256SUMS`, `manifest.txt`); write `<dir>/SHA256SUMS` | missing or extra file (R2.4) |
| `manifest` | parse SHA256SUMS (`^[0-9a-f]{64}  <name>$`), names == expected set; url-base `https://…` or `http://127.0.0.1:<port>…`, no whitespace, no trailing `/`; write manifest | bad line, set mismatch, bad url |
| `manifest --empty` | `format 1`, `version 0.0.0` (R3.3) | — |

- `TARGETS: [&str; 6]` = R1.3 list, sorted. `exe(t)` = `.exe` iff `t.ends_with("-windows-msvc")`.
- Hash: `sha2::Sha256` over file bytes, streamed 64 KiB.
- No `cargo test` spawn with `PERNIX_LIVE_SVC` (R2.6): only `dist` sets it, only on `cargo build`.
- Arg parsing: hand loop over `Vec<OsString>`, unknown flag → usage exit 2. No clap (xtask stays dep-free besides `sha2`).

### `.github/workflows/release.yml` (new)

```yaml
name: Release
on:
  push:
    tags: ['v[0-9]+.[0-9]+.[0-9]+']
permissions:
  contents: read
env:
  RELEASE_REPO: Pernix-Labs/pernix-releases
jobs:
  tag:        # ubuntu-24.04, timeout-minutes: 10
    # checkout (persist-credentials: false); rustup toolchain install; cargo xtask tag-check "$GITHUB_REF_NAME"
  build:      # needs: tag; matrix include {target, os} per DR1; fail-fast: true; timeout-minutes: 60; shell bash
    # checkout (persist-credentials: false); rustup toolchain install; rustup target add ${{ matrix.target }}
    # cargo xtask dist --target ${{ matrix.target }} --version "${GITHUB_REF_NAME#v}" --out dist
    # upload-artifact name dist-${{ matrix.target }}, path dist/, if-no-files-found: error
  assemble:   # needs: build; ubuntu-24.04; timeout-minutes: 20; no secrets (runs cargo and crate build scripts)
    # checkout (persist-credentials: false); download-artifact pattern dist-*, merge-multiple: true, path dist
    # rustup toolchain install
    # cargo xtask sums --version "${GITHUB_REF_NAME#v}" --dir dist
    # cargo xtask manifest --sums dist/SHA256SUMS --version "${GITHUB_REF_NAME#v}" --url-base "https://github.com/$RELEASE_REPO/releases/download/$GITHUB_REF_NAME" --out dist/manifest.txt
    # upload-artifact name release, path dist/, if-no-files-found: error
  publish:    # needs: assemble; ubuntu-24.04; timeout-minutes: 20; holds the token: no checkout, no cargo, no toolchain
    # download-artifact name release, path dist
    # gh release create "$GITHUB_REF_NAME" dist/* --repo "$RELEASE_REPO" --title "$GITHUB_REF_NAME" --notes "Pernix $GITHUB_REF_NAME. Verify with SHA256SUMS."   (env GH_TOKEN: secrets.PERNIX_RELEASES_TOKEN, on this step only)
```

- `uses:` only `actions/checkout@<sha> # vX`, `actions/upload-artifact@<sha> # vX`, `actions/download-artifact@<sha> # vX` (Q4 (a)). **The three 40-hex shas and their version comments are resolved at implementation** from the official GitHub repos' release tags; not invented here.
- Never names `PERNIX_LIVE_SVC` (DR3). No cache action. No `workflow_dispatch`.
- `assemble` runs only when all 6 `build` rows succeed (`needs`), and `publish` only when `assemble` succeeds, so a failed target publishes nothing (R1.9).

### `src/pernix/bin/pernix-bootstrap` (new, POSIX sh)

Flow (`--hook` path; foreground mode runs the same steps inline):

```mermaid
flowchart TD
  A[start] --> B{target from uname / sysctl / PROCESSOR_ARCH}
  B -->|none| U[line: unsupported platform; exit]
  B --> C[parse manifest.txt beside script]
  C -->|zero asset lines| Z[silent exit, R3.3]
  C -->|host target lacks a bin or bad hex| X[line: no checksum, R5.12]
  C --> MK{hook or run: uninstalled marker}
  MK -->|regular file| Z
  MK -->|unreadable| MU[line: cannot read uninstall marker; no install]
  MK -->|absent or foreground| D{installed version}
  D -->|unparsable| E[line: cannot read installed version]
  D -->|== manifest and service.json| Z
  D -->|> manifest| Z2[silent, no downgrade R5.3]
  D -->|missing or lower or no record| L{mkdir lock}
  L -->|held| Z
  L --> F[download both to stage.pid, bounded, https]
  F -->|fail / non-200 / short| FD[line: download failed; rm stage, R5.13]
  F --> H{sha256 == manifest}
  H -->|no| HB[line: checksum mismatch; rm stage, R5.5]
  H --> I[chmod 0755; stage/pernix daemon install --from stage, --respect-uninstall in hook/run]
  I -->|0, first line skipped: uninstalled by the user| Z
  I -->|0| OK[line: installed X.Y.Z; Windows: ps1 -PathOnly]
  I -->|75| Z
  I -->|other| IF[line: install failed exit n]
```

- **Target** (R5.1): `Darwin` → `aarch64-apple-darwin` when `uname -m` = `arm64` or `sysctl -n hw.optional.arm64` = `1` (Rosetta shell), else `x86_64-apple-darwin`. `Linux` + `x86_64` / `aarch64|arm64` → `*-unknown-linux-musl`. `MINGW*|MSYS*|CYGWIN*` + `${PROCESSOR_ARCHITEW6432:-$PROCESSOR_ARCHITECTURE}` `AMD64`/`ARM64` → `*-pc-windows-msvc`. Else unsupported.
- **Paths** (P8 table): unix data `$HOME/.pernix`, bin `$HOME/.local/bin`; Windows data `$USERPROFILE/.pernix`, bin `${LOCALAPPDATA:-$USERPROFILE/AppData/Local}/Pernix/bin` (through `cygpath -u` when present).
- **Versions:** `X.Y.Z` numeric compare (`IFS=.` split, three integers). Tags are plain `X.Y.Z` (R1.1).
- **Download** (R5.4): URL must match `https://*` or `http://127.0.0.1:[0-9]*/*`, else refuse. curl: `curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --max-time 120 -o <file> <url>` (`--proto '=http'` only for the loopback form). wget fallback: `wget -q -T 120 -O <file> <url>`. Staging `<data>/bootstrap/stage.$$` created under `umask 077`.
- **Hash:** `sha256sum` else `shasum -a 256`; neither → refuse line.
- **Never** `| sh`, `eval`, `. <download>`, `sudo`, `su`, `doas`, `osascript`, `security` (R5.10, R8.2). Writes only `<data>/bootstrap/`; bin dir only via `daemon install`.
- `trap 'rm -rf "$stage"; rmdir "$lock"' EXIT INT TERM HUP` (R5.9).
- **Output fd:** `exec 3>&1` at start; `say()` prints to fd 3, so a line from a bounded step whose stdout is redirected still reaches the caller. Every child (bounded steps, watchdogs, the hook probe, the detached `--run`) runs with `3>&-`, so none holds the hook's stdout open.
- **Flagged skip:** install exit 0 whose first output line is `skipped: uninstalled by the user` (a marker written after the bootstrap's own check) is a silent no-op: no line, `last.txt` kept.
- **Marker check** (R11.6-R11.7, DR14): `m=$data/uninstalled`; `[ -d "$data" ] && ! [ -x "$data" ]` → unreadable; `[ -f "$m" ] && [ -r "$m" ]` → present (silent exit); `[ -e "$m" ] || [ -L "$m" ]` otherwise → unreadable; else absent.
- **Bounds** (R5.14, R7.6): DR15.

### `src/pernix/bin/pernix-bootstrap.ps1` (new)

- `param([switch]$PathOnly)`. Windows PowerShell 5.1 built-ins only; `Set-StrictMode -Version 2`; `$ErrorActionPreference = 'Stop'` inside `try`.
- Same decisions, lines, exit codes as sh foreground (R6.1). Target from `${env:PROCESSOR_ARCHITEW6432}`/`${env:PROCESSOR_ARCHITECTURE}`; data `$env:USERPROFILE\.pernix`, bin `$env:LOCALAPPDATA\Pernix\bin`.
- TLS: `[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072` (TLS 1.2, process only, PS 5.1).
- Download: `HttpWebRequest` with a 64 KiB chunk loop; every wait (headers, each body chunk) is bounded by min(120 s, time left), so a stalled body hits the deadline. The final `ResponseUri` after redirects must match `https://` or `http://127.0.0.1:<port>/` (same rule as the manifest URL), else the URL refusal line. `Get-FileHash -Algorithm SHA256`; lock `New-Item -ItemType Directory`.
- Install: `stage\pernix.exe daemon install --from <stage>` through `Diagnostics.Process` (redirected stdio, bounded wait, exit code); a start error prints one line `cannot start <exe>: <cause>` and exits 1.
- Non-Windows pwsh (test only): `chmod 0755` on staged files when `$IsLinux -or $IsMacOS`; PATH step skipped.
- Never `Invoke-Expression`/`iex`, `-Verb RunAs`, `Set-ExecutionPolicy` (R6.1, R8.2).
- Foreground only, so no marker check and no `--respect-uninstall` (R11.6). Deadline 300 s via `[Diagnostics.Stopwatch]`; download waits = min(120, remaining); install only with ≥ 60 s left (R5.14).

### Hooks (new)

`src/pernix/hooks/hooks.src.yaml`:

```yaml
- id: bootstrap
  intent: startup-context
- id: pernix-bin
  intent: environment-export
```

- `bin/bootstrap.sh`: `exec sh "$(CDPATH= cd -- "$(dirname -- "$0")/../../bin" && pwd)/pernix-bootstrap" --hook </dev/null`. Missing script → exit 0, empty (fail open, R7.3).
- `bin/pernix-bin.sh`: P8 bin path per OS (Windows Git Bash: a `cygpath -u` path, `/c/...`); `pernix[.exe]` exists → print `{"PERNIX_BIN":"<abs>"}` (backslash and `"` escaped by `sed`); else print nothing (R7.1).
- Both emitted for Claude, OpenCode, agy by existing emitters; agy wires `startup-context` via PreInvocation/SessionStart and `environment-export` via SessionStart + `run_command` (`agy-hooks.mjs:83-88`), so no "not wired" notice (R7.5).

### Crate changes (R11 only)

| File | Change |
|---|---|
| `crates/pernix-svc/src/purge.rs` | `pub const UNINSTALLED: &str = "uninstalled"`; step 5 skips it (and keeps `install.lock`, no `rmdir`) when `--purge`; new step 7 `write_marker(data)` (create `<data>` 0700 if absent, write 0600 via temp + rename) under the held lock; `Report.marker: Option<PathBuf>` for the uninstall line `marker: wrote <path> (the plugin will not reinstall; run pernix daemon install to undo)`; with `--purge` the DR14 `data: kept …` line instead (`Report.purge_kept_marker: bool`) |
| `crates/pernix-svc/src/swap.rs` | `Plan.respect_uninstall: bool`; S2 marker step (DR14); `Report.skipped: bool` beside `unchanged` (no state change, nothing to roll back) |
| `crates/pernix-cli/src/cli.rs` | `Daemon::Install { from, respect_uninstall: bool }` (`--respect-uninstall`); `--purge` help text per DR14 |
| `crates/pernix-cli/src/svc.rs` | pass flag into `Plan`; `report.skipped` → exit 0, line `skipped: uninstalled by the user`, `--json` `SvcReport` gains `"skipped": true` |
| `crates/pernix-daemon/tests/svc_uninstall.rs`, `svc_install.rs` | marker tests (below) |

No new route, form, dependency, exit code or wire type. P6 parity table unchanged (flag on an existing svc form). `Cargo.lock` unchanged.

### `scripts/build.mjs` (changed)

- `loadPlugin`: `binDir = join(dir, 'bin')`; exists → must be a real directory; entries via `listDir`, each `isFile()` (else fail `src/<p>/bin/<f>: bin/ must be flat regular files`); name also in `agyBin.files` → fail `src/<p>/bin/<f>: also in src/<p>/agy/bin/` (R4.2). Returns `bin: { dir, files: [{name, mode}] }`, mode `0o755` if any exec bit else `0o644`.
- `buildManifest`: per file `put(\`${p}/bin/${f}\`, bytes, mode)` and `put(\`${p}/agy/bin/${f}\`, bytes, mode)` (R4.1). `put` duplicate-path guard stays.
- `MANAGED_SUBTREES = ['.claude-plugin', 'skills', 'agents', 'hooks', 'opencode', 'agy', 'bin']` (prune, R4.3).
- No `src/<p>/bin/` → output byte-identical (R4.4).

## Data Models

### Asset names

`pernix-<X.Y.Z>-<target>[.exe]`, `pernixd-<X.Y.Z>-<target>[.exe]`; 12 per release + `SHA256SUMS` + `manifest.txt`.

### `SHA256SUMS`

`<64 lowercase hex>␠␠<asset name>\n`, sorted by name, `sha256sum -c` / `shasum -a 256 -c` compatible.

### `manifest.txt` (`src/pernix/bin/`, generated copies `pernix/bin/`, `pernix/agy/bin/`, release asset)

```
format 1
version 0.1.0
asset aarch64-apple-darwin pernix pernix-0.1.0-aarch64-apple-darwin <sha256> https://github.com/Pernix-Labs/pernix-releases/releases/download/v0.1.0/pernix-0.1.0-aarch64-apple-darwin
asset aarch64-apple-darwin pernixd pernixd-0.1.0-aarch64-apple-darwin <sha256> https://…
...
```

- Fields space-separated, no field holds whitespace. Lines sorted by target, bin. Unknown first word → refuse whole manifest (one line). `format` ≠ `1` → refuse.
- Merge state: `format 1\nversion 0.0.0\n` (zero assets, R3.3).
- Cross-check fixture `tests/fixtures/release/manifest.txt`: xtask unit test asserts its writer output for fixed sums equals it; bootstrap tests parse it.

### Bootstrap state (`<data>/bootstrap/`, 0700)

| Path | Content | Life |
|---|---|---|
| `lock/` | empty dir | held by one `--run` / foreground run |
| `stage.<pid>/pernix[.exe]`, `pernixd[.exe]` | verified downloads | removed on exit (trap) or by sweep > 10 min |
| `last.txt` | last background failure line (0600) | read by the next `--hook`, then deleted (line forms in Output lines); deleted on success |
| `bootstrap.log` | stdout+stderr of last `--run` (0600) | overwritten each `--run` |
| `<data>/uninstalled` (beside `bootstrap/`, DR14) | marker line, 0600 | written by `daemon uninstall`, kept by `--purge`, deleted by plain `daemon install`; bootstrap only reads it |

P8 `uninstall --purge` keeps unknown entries, so `bootstrap/` survives purge (RK8).

### Output lines (R5.11: at most one per run, prefix `pernix: `)

| Case | Line |
|---|---|
| hook, install due | `pernix: installing X.Y.Z in the background` (+ ` (last attempt failed: <line>)` when `last.txt` exists) |
| hook, nothing due, `last.txt` exists | `pernix: last background install failed: <line>` |
| installed | `pernix: installed X.Y.Z` (+ `; add ~/.local/bin to PATH` on unix when missing from `PATH`) |
| unsupported | `pernix: unsupported platform <uname -s>/<uname -m>` |
| no checksum | `pernix: manifest has no checksum for <target> <bin>; nothing installed` |
| mismatch | `pernix: checksum mismatch for <file>: expected <a>, got <b>; nothing installed` |
| download | `pernix: download failed for <file> (<cause>); nothing installed` |
| URL | `pernix: refusing URL <url> (https only); nothing installed` |
| tools | `pernix: no downloader (curl or wget); nothing installed` / `pernix: no sha256 tool (sha256sum or shasum); nothing installed` |
| version | `pernix: cannot read installed version (<text>); nothing changed` |
| install | `pernix: install failed (exit <n>): <first output line>` |
| marker | `pernix: cannot read uninstall marker <path>; not installing` (every session until fixed) |
| deadline | `pernix: gave up after <limit> s (<step>); nothing installed` (effective limit) |
| silent | up to date, downgrade, empty manifest, lock held, exit 75, marker present (hook/run), install exit 0 with first line `skipped: uninstalled by the user` (run) |

Foreground exit: 0 for success and every silent case, 1 for every refusal/failure line. `--hook` always exit 0.

## Error Handling

| Scenario | Handling | User impact |
|---|---|---|
| Tag ≠ workspace version | `tag` job fails, no build (R1.2) | no release |
| One target build fails | publish skipped (`needs`) | no release; rerun after fix is the human's |
| Manifest missing a bin / bad hex | refuse before any download | one line; install unchanged |
| Download non-200, drop mid-body, timeout | curl/wget exit ≠ 0 → rm stage | one line; install byte-identical |
| Checksum mismatch | rm stage, nothing executed | one line |
| P8 install rolled back (exit 5) | report P8 first line | one line; P8 left old binaries running |
| Another install (75) or bootstrap (lock) | silent | none |
| Background child killed by a harness watchdog | stage swept next run; lock aged out | install retried next session |
| No curl/wget, no sha256 tool | refuse line | one line |
| Bootstrap script missing / crashes in hook | wrapper fail open | session starts normally |
| User ran `daemon uninstall` | marker → hook/run silent; flagged install skips under the lock | stays uninstalled until an explicit install |
| Marker unreadable / data dir not searchable | fail closed: no install | one line each session |
| Network down at session start | hook does no network I/O; `--run` download fails or hits the deadline | hook ≤ 1 s; one line next session |
| `pernixd --version` hangs | 0.5 s watchdog kills it | hook ≤ 1 s; one line, no install |
| Stalled server / slow drip | DR15 deadline kills the child at 300 s | run ends; one line next session |

## Testing Strategy

All tests: `isolatedEnv` scratch HOME (`USERPROFILE`, `LOCALAPPDATA` inside scratch too), loopback server `127.0.0.1:0`, every child bounded, scratch removed in `after`. No real `orca`, `claude`, `agy`, `opencode`, no service manager, no network beyond loopback.

### Unit

- `xtask/src/release.rs` tests: `tag_check_*`, `expected_names`, `sums_golden` (fixed files → exact text), `sums_twice_identical` (R2.5), `sums_missing_binary_fails`, `sums_extra_file_fails` (R2.4), `manifest_golden` (= `tests/fixtures/release/manifest.txt`), `manifest_bad_line_fails`, `manifest_set_mismatch_fails`, `manifest_url_rules`, `manifest_empty`, `version_line_check` (bytes with/without `pernixd X.Y.Z\n`), `exe_suffix`.
- `xtask/src/main.rs`: `manifest_version_not_above_workspace` replaces `version_matches_plugin` (R3.5, Q2 (a)); `committed_manifest_parses` (R3.2).
- `crates/pernix-svc/src/purge.rs` tests: `uninstall_writes_marker` (0600, content line, last step), `uninstall_creates_data_for_marker`, `uninstall_failure_writes_no_marker` (fault in step 2), `purge_keeps_marker_and_dir` (dir holds exactly `install.lock`, `uninstalled`; `kept` empty, no note), `purge_after_marker_passes_resolve`. Existing `purge_keeps_unknown_entries` updated, not deleted (R11.11): its `assert!(!e.data.exists(), "empty data dir removed")` (`purge.rs:648`) becomes "data dir holds exactly `install.lock`, `uninstalled`", and its asserts that every seeded `KNOWN`/`UNINSTALL` file is gone stay.
- `crates/pernix-svc/src/swap.rs` tests: `install_clears_marker`, `install_marker_remove_error_changes_nothing` (marker is a non-empty dir → exit-5 error at S2, bin dir byte-identical), `respect_uninstall_skips_with_marker` (nothing changed, fake manager saw no op), `respect_uninstall_fails_closed_on_unreadable` (marker dir; unix: parent dir 0300 → metadata error), `respect_uninstall_without_marker_installs`, `respect_uninstall_upgrade_unaffected` (installed v1 + flag → v2).
- `crates/pernix-daemon/tests/svc_uninstall.rs`: `uninstall_then_flagged_install_skips` (CLI in process, fake manager: exit 0, `skipped` line, no `service.json`, no binaries); `explicit_install_after_uninstall_clears_marker` (plain install → marker gone, then flagged install = normal no-op `unchanged`). `svc_install.rs`: `flagged_install_json_skipped`. Existing tests updated, not deleted (R11.11): `purge_removes_known_and_keeps_unknown` (`svc_uninstall.rs:109` `!s.data.exists()` → data dir holds exactly `install.lock`, `uninstalled`; every other seeded file still asserted gone; stdout has the DR14 `data: kept …` line exactly once), `repo_dir_untouched_by_bytes_and_mtime` (same dir-contents assert), `full_uninstall_leaves_no_service_files` (adds: marker present, `marker: wrote` line); refusal cases unchanged (refused → no marker).
- `xtask/tests/cli.rs`: usage lists 4 commands; `gen-ts` arm untouched (`help_is_ok` text prefix unchanged); `dist --version 9.9.9` refused before cargo spawn.
- `tests/unit/build.test.mjs` (new cases): bin files emitted to both trees with modes; `--check` reports missing/drifted/mode drifted/extra under `bin/`; prune on source removal; dir/symlink/collision refusals; plugin without `bin/` unchanged (existing goldens untouched, R4.4).
- `tests/unit/release-workflow.test.mjs` (new, line-structural; repo has no YAML parser and adds none): trigger is tag push only (R1.1); every `uses:` = one of 3 actions `@[0-9a-f]{40} # v…` (R1.6, R8.1); every job has `timeout-minutes` (R1.8); top `permissions: contents: read`, no other `permissions:` (R1.7); no `PERNIX_LIVE_SVC` (R1.4); every `run:` naming `cargo ` is `cargo xtask {tag-check|dist|sums|manifest}` (R1.5, R9.1); `url_base_single_place`: `git ls-files` content holds `pernix-releases` only on the `RELEASE_REPO:` line and in manifest files (R1.10); `bootstrap_scan`: both bootstraps free of `| sh`, `| bash`, `eval`, `iex`, `Invoke-Expression`, `sudo`, `RunAs`, `Set-ExecutionPolicy` (R8.2), and the sh bootstrap names `uninstalled` only in `[ -f`/`[ -r`/`[ -e`/`[ -L` tests (never written or removed, R11.8); `no_private_literals`: files this spec adds free of `/Users/`, `C:\Users\<name>`, `ghp_`, `github_pat_` (R8.6).

### Integration (`tests/integration/bootstrap.test.mjs`, sh bootstrap, R9.5)

Fixture: test writes `manifest.txt` (fixture format) pointing at `http://127.0.0.1:<port>/`; served bytes = stub `pernix`/`pernixd` shell scripts. Stub `pernixd --version` prints `pernixd <v>`; stub `pernix daemon install --from D` copies D into scratch `~/.local/bin`, writes `<data>/service.json`, appends argv to a marker, exits `$STUB_EXIT` (default 0). Server counts requests; modes: ok, 404, 500, drop mid-body (Content-Length > bytes, then `socket.destroy()`), slow.

| Case | Asserts |
|---|---|
| fresh install | 2 requests; stubs ran once with `daemon install --from <stage>`; bin dir holds both; line `pernix: installed v1`; no `stage.*` left |
| idempotent rerun | 0 requests, no marker growth, empty output, < 200 ms (NFR) |
| upgrade v1 → v2 | 2 requests, bin dir now v2 |
| never downgrade | installed v2, manifest v1: 0 requests, bin dir byte-identical, empty output |
| bad checksum | marker absent (nothing executed), bin dir byte-identical, line names file + both hashes, exit 1 |
| missing checksum (bin line absent; empty sha; 63 hex) | 0 or no executed downloads, nothing installed, line names `<target> <bin>` |
| empty manifest | 0 requests, silent, exit 0 |
| failed download 404 / 500 | existing install byte-identical, no stage, line names file |
| interrupted download (drop mid-body) | same as above |
| non-https URL | refused, 0 requests |
| unsupported platform | fake `uname` → `SunOS`; 0 requests |
| target map | fake `uname`/`sysctl`/`PROCESSOR_ARCHITECTURE`: Rosetta → `aarch64-apple-darwin`; `MINGW64_NT` + `ARM64` → `aarch64-pc-windows-msvc` (fake `powershell.exe` on `PATH` records `-PathOnly` call) |
| concurrent | two foreground runs vs slow server: one install call, other silent, no `stage.*`, no lock left |
| exit 75 | `STUB_EXIT=75`: silent, exit 0 |
| install fails | `STUB_EXIT=5`: line `install failed (exit 5)` |
| `--hook` | returns < 1 s with `installing … in the background`; background finishes (poll `service.json` ≤ 10 s); next `--hook` silent |
| background failure | bad checksum in `--run` → next `--hook` prints `last background install failed: …` once |
| stopped daemon respected | `service.json` `enabled:false` + same version → silent |
| uninstall then hook (R11.6) | marker file present, binaries absent: `--hook` 0 requests, no spawn, empty output; `--run` same |
| explicit install then hook (R11.6) | marker present; foreground run installs, stub argv has no `--respect-uninstall`, stub (emulating P8) deletes marker; next `--hook` normal (silent, up to date) |
| hook/run pass the flag | install due, no marker: stub argv from `--run` contains `--respect-uninstall` |
| marker unreadable (R11.7) | marker chmod 000; marker is a dir; `<data>` chmod 000 (skipped as root): no install, 0 requests, line `cannot read uninstall marker`; second `--hook` prints it again |
| hook with network down (R7.6) | manifest URLs point at a closed loopback port: `--hook` < 1 s, line `installing … in the background`; background run fails, next `--hook` prints `last background install failed: … download failed …` |
| hung probe (R7.6) | stub `pernixd --version` sleeps 30 s: `--hook` < 1 s, line `cannot read installed version`, no install |
| deadline (R5.14) | `PERNIX_BOOTSTRAP_DEADLINE_S=3`, server drips 1 byte/s: `--run` ends ≤ 5 s, line `gave up after …` in `last.txt`, no `stage.*`, no lock, install untouched; value 9999 ignored (deadline stays 300) |
| writes confined | scratch HOME diff only under `.pernix/` and `.local/bin/` (R5.10) |
| real HOME untouched | entries + mtimes of real `~/.pernix`, `~/.claude`, `~/.local/bin`, `~/Library/LaunchAgents` equal before/after (stat only, R9.8) |
| real binaries (R9.6) | only when `PERNIX_TEST_REAL_BIN_DIR` holds non-live `pernix`, `pernixd`, `fake-orca`, `fake-gh`: served as v = workspace; `PERNIX_SVC_FAKE` dir with `extra-args`/`env` per `support/mod.rs:925-960` (fake orca copied as `orca` with empty `fake-orca.cfg`, fake gh in fail mode); `daemon install` exit 0, `service.json` written; cleanup `pernix daemon stop` (same fake), then pid from `run/pernixd.pid` gone |

### ps1 (`tests/integration/bootstrap-ps1.test.ps1`, R9.7)

Plain PowerShell asserts (no Pester), own `TcpListener` HTTP server on `127.0.0.1:0` in a thread job; cases: fresh, idempotent, upgrade, never downgrade, bad checksum, missing checksum, 404, drop mid-body, unsupported (`PROCESSOR_ARCHITECTURE=x86`), exit 75. Stubs = shell scripts named `pernix.exe`/`pernixd.exe`. Runs in the **official Microsoft PowerShell image pinned by digest** (digest resolved at implementation): `docker create --network none <image>@sha256:<digest> pwsh -NoProfile -File /work/tests/integration/bootstrap-ps1.test.ps1`, clean tar `docker cp`, `docker start -a`, `docker rm`. `docker info` fails → ps1 evidence = static scan only, recorded so. Never starts Docker Desktop.

### Local evidence (R9.1-R9.4, R9.7; recorded in `ci-evidence.md`)

| Step | Command (hard timeout via `perl -e 'alarm shift; exec @ARGV'`) | Proves |
|---|---|---|
| E1 static | `node --test tests/unit/release-workflow.test.mjs tests/unit/build.test.mjs`; `node scripts/build.mjs --check`; `sh -n` bootstrap + hook scripts; `/usr/bin/ruby -ryaml -e 'YAML.load_file(ARGV[0])' .github/workflows/release.yml` (system ruby, YAML parse) | R9.1 |
| E2 macOS arm64 | scratch `CARGO_TARGET_DIR`; `cargo xtask dist --target aarch64-apple-darwin --version <ws> --out <s>/dist`; `cargo xtask sums --version <ws> --dir <s>/dist --target aarch64-apple-darwin`; `(cd <s>/dist && shasum -a 256 -c SHA256SUMS)`; `cargo xtask manifest … --url-base http://127.0.0.1:1 …`; both `--version` | R9.2 (live-built binaries only run `--version`, never `daemon`) |
| E3 Linux | `ubuntu:24.04` arm64 container per service method: `dist` for both musl targets, `sums --target …`, `sha256sum -c`; aarch64 `--version` + `ldd` → `not a dynamic executable`; x86_64 ELF header `e_machine` 0x3e; `node --test tests/integration/bootstrap.test.mjs` (dash) | R9.3, R9.7 |
| E4 cross-check | `PERNIX_LIVE_SVC=1 cargo clippy --target <t> -p pernix-cli -p pernix-daemon --locked -- -D warnings` for `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` (`rustup target add` std only) | R9.4, cross-check only |
| E5 bootstrap Mac | `node --test tests/integration/bootstrap.test.mjs`, then again with `PERNIX_TEST_REAL_BIN_DIR` = non-live `cargo build --release -p pernix-cli -p pernix-daemon` + `cargo build -p pernix-orca --features fake --bin fake-orca` + `cargo build -p pernix-store --features fake --bin fake-gh` | R9.5, R9.6 |
| E6 ps1 | pwsh container run above | R9.7 |
| E7 cleanup | remove scratch target dirs, containers, image-unrelated volumes; `git status` clean except intended | R9.8, disk rule |

Live (`PERNIX_LIVE_SVC=1`) binaries from E2/E3 never run `daemon *` (R8.4).

### Closeout (R10)

- `ci-evidence.md` ends with the R10.1 unproven list (verbatim into PR body and notice, R10.3) and the R10.4 follow-up (bootstrap opt-out switch, Q8 (b)).
- PR body and human notice list (R10.5, foreman 2026-11-26, msg_538356b9c2a2): purge keeps `<data>` with `install.lock` + `uninstalled`; uninstall writes the marker, install clears it; new `pernix daemon install --respect-uninstall`.
- `docs/test-cases/product/MT-REL-1-first-tag.md` (human only, ≤ 10 steps, exact commands, expected output, undo). Step 1: create public repo `Pernix-Labs/pernix-releases` (or another name, then edit `RELEASE_REPO`) with an initial commit, and secret `PERNIX_RELEASES_TOKEN` (fine-grained, contents: write on that repo only). Then: bump workspace version; merge; `git tag vX.Y.Z && git push origin vX.Y.Z`; watch Release run; verify 14 assets + `shasum -a 256 -c`; `cargo xtask manifest` from the release `SHA256SUMS` into `src/pernix/bin/manifest.txt`, `node scripts/build.mjs`, PR; after merge, fresh scratch HOME on the Mac: `HOME=<scratch> sh pernix/bin/pernix-bootstrap` → `installed X.Y.Z` (live binary, real launchd under scratch HOME is still a real manager: human only; undo `pernix daemon uninstall`).

## Requirement trace

| Req | Where | Test / evidence |
|---|---|---|
| R1.1-R1.9 | `release.yml`, DR1-DR7 | `release-workflow.test.mjs`; E1; real run unproven (R10.1) |
| R1.10 | DR6 | `url_base_single_place` |
| R2.1-R2.7 | `release.rs` | xtask unit + cli tests; E2, E3 |
| R3.1-R3.5 | `manifest.txt`, `main.rs` test | `manifest_*`, `committed_manifest_parses`, `manifest_version_not_above_workspace` |
| R4.1-R4.5 | `build.mjs`, hook scripts | `build.test.mjs`; `--check` |
| R5.1-R5.13 | `pernix-bootstrap` | `bootstrap.test.mjs` table |
| R6.1-R6.3 | `.ps1`, DR12 | ps1 test (E6) or static only; Windows unproven |
| R7.1-R7.5 | hooks | `build.test.mjs` emission, `--hook` cases, `--check` |
| R8.1-R8.6 | tests above; tripwire untouched | `release-workflow.test.mjs`, `tripwire.rs` |
| R9.1-R9.9 | E1-E7 | `ci-evidence.md` |
| R10.1-R10.4 | closeout docs | foreman review |
| R5.14, R7.6 | DR15 | deadline, network-down, hung-probe cases |
| R11.1-R11.5 | DR14, `purge.rs`, `swap.rs`, `cli.rs`, `svc.rs` | `purge.rs`/`swap.rs` unit, `svc_uninstall.rs`, `svc_install.rs` |
| R11.10-R11.11 | DR14 output line, `purge.rs`, `svc.rs` | updated `purge_keeps_unknown_entries`, `purge_removes_known_and_keeps_unknown`, `repo_dir_untouched_by_bytes_and_mtime` |
| R10.5 | closeout, PR body, human notice | foreman review |
| R11.6-R11.8 | DR14 bootstrap side | `bootstrap.test.mjs` marker cases; `bootstrap_scan` (marker read-only) |

## Implementation plan sketch (for tasks.md; ≤ 2 parallel workers, disjoint files)

| Wave | Task A | Task B |
|---|---|---|
| 1 | xtask: `release.rs`, `main.rs`, `xtask/Cargo.toml`, `xtask/tests/cli.rs`, `tests/fixtures/release/manifest.txt`, `src/pernix/bin/manifest.txt`, `Cargo.toml` comment, `Cargo.lock` (edge only) | `scripts/build.mjs`, `tests/unit/build.test.mjs` |
| 2 | sh bootstrap + hooks: `src/pernix/bin/pernix-bootstrap`, `src/pernix/hooks/**`, `tests/integration/bootstrap.test.mjs` (needs W1 A) | `.github/workflows/release.yml`, `tests/unit/release-workflow.test.mjs`, `.github/workflows/build.yml` check line (needs W1 A) |
| 3 | ps1: `src/pernix/bin/pernix-bootstrap.ps1`, `tests/integration/bootstrap-ps1.test.ps1` | uninstall marker (R11): `crates/pernix-svc/src/{purge,swap}.rs`, `crates/pernix-cli/src/{cli,svc}.rs`, `crates/pernix-daemon/tests/{svc_uninstall,svc_install}.rs`; gate: `cargo clean -p` each member built, `cargo build -p pernix-orca --features fake --bin fake-orca`, `cargo test -p pernix-svc -p pernix-cli -p pernix-daemon --locked`, tripwire and parity green, hard timeouts |
| 4 | regenerate `pernix/` (`node scripts/build.mjs`), `src/pernix/VERSION` 0.0.2, `.gitattributes` (needs W1 B, W2 A, W3) | — |
| 5 | evidence E1-E7 (E5 real-binary case uses the W3 B marker build) + `ci-evidence.md` + `MT-REL-1-first-tag.md` | — |

## Risks

- **RK1** `aarch64-pc-windows-msvc` on `windows-2025` depends on the image's MSVC ARM64 tools; unproven until a real run.
- **RK2** `rust-lld` musl link proven only in the local arm64 container (aarch64 runs, x86_64 built only).
- **RK3** Harness watchdogs (agy 25 s script limit, OpenCode) may kill the detached child; mitigated by retry next session, lock age-out, stage sweep.
- **RK4** Git Bash detach (`nohup … &`) survival and `cygpath` paths on Windows unproven.
- **RK5** macOS arm64 binaries need a valid linker ad-hoc signature after `strip = true`; E2/E5 prove it for downloaded bytes on the Mac. curl sets no quarantine xattr, so no Gatekeeper prompt expected; Windows SmartScreen for ps1 `HttpWebRequest` downloads unproven (Q13 (a) accepts warnings).
- **RK6** Plugin cache refresh on version bump is an assumption (Q2 rationale).
- **RK7** (replaced) Reinstall after uninstall is prevented by DR14. Residual: a user who deletes `<data>` by hand (not via `uninstall`) gets a reinstall next session, same as a fresh machine. An opt-out switch stays a closeout follow-up (Q8 (b)).
- **RK8** `<data>/bootstrap/` survives `uninstall --purge` (P8 keeps unknown entries); `<data>` now also keeps `install.lock` + `uninstalled` after purge by design (DR14).
- **RK9** `gh release create` into an empty repo fails without an initial commit; checklist step 1 says so.

## Links

- Requirements: [requirements.md](./requirements.md)
- Amendments to merged contracts (record-only, R11): P8 uninstall step 7 (marker), step 5 purge keeps marker + `install.lock` and `<data>`, install S2 marker step, `daemon install --respect-uninstall`.
- Related specs: `docs/specs/2026-11-17-platform-skeleton` (xtask, R1.6, sha2 row), `docs/specs/2026-11-23-service` (install S1-S10, uninstall/purge, paths, tripwire, ci-evidence method), `docs/specs/2026-11-22-cli`, `docs/specs/2026-11-22-watch` (`PERNIX_BIN` deferrals)
- Architecture: proposal §1.8, §4 P9; research `architecture.md` D7, §10

## Amendments (shipped contract, 2026-11-26)

Record of the shipped contract. No requirement changes (ci-evidence.md DA1-DA8 plus later fixes).

- `49016e9` release.yml split into `tag` → `build` → `assemble` (secretless, `persist-credentials: false`, uploads `release`) → `publish` (downloads `release`, `gh release create`, `GH_TOKEN` on that step only). Reason: assisted-review R1, a compromised build script in the token job could leak `PERNIX_RELEASES_TOKEN`.
- `5b048b3` DR15 hook probe watchdog 0.5 s, not 0.8 s. Reason: 0.87 s measured against the 1 s hook bound (DA1).
- `5b048b3` Deadline line prints the effective limit. Reason: a lowered test deadline must not print 300 (DA2).
- `5b048b3` Last background failure line forms (C answer O1): suffix on the installing line, or `last background install failed: …` when nothing is due (DA3).
- `bbfe852`, `a68897f` sh `say()` writes to saved fd 3, and every child incl. the hook probe closes fd 3. Reason: lines from redirected bounded steps reach the caller, and no child holds the hook's stdout open (DA4).
- `a68897f` A `--respect-uninstall` skip detected from the `skipped: uninstalled by the user` line is a silent no-op in `--run`. Reason: a marker written after the bootstrap's check must not print `installed`.
- `d88eb6d` DR12 ps1 `Path` via raw HKCU `Environment` registry, keeping `REG_EXPAND_SZ`, then `WM_SETTINGCHANGE`. Reason: `SetEnvironmentVariable` expands `%VAR%` entries (DA5).
- `d88eb6d`, `a4b01c2` ps1 downloads via an `HttpWebRequest` chunk loop bounded by min(120 s, time left); the final `ResponseUri` must be https or the loopback form. Reason: `-TimeoutSec` does not bound a stalled body, and a redirect could land on plain http (DA6).
- `4cba73e`, `d88eb6d` ps1 installs through `Diagnostics.Process` with a one-line start failure. Reason: one line and exit 1 instead of an unhandled error (DA7).
- `5b048b3` `PERNIX_BIN` on Windows Git Bash is a `cygpath -u` path. Reason: the hook consumers run under Git Bash (DA8).
- `da8e423` xtask `dist` checks the version line before copying. Reason: a failed check leaves nothing in `<out>`.
- `0e92a20` `.gitattributes` plugin trees `text=auto eol=lf`. Reason: binary files in the trees stay untouched.
- `6a50cfa` `--purge` kept-entries hint names only `install.lock` and `uninstalled` when unknown entries stay. Reason: a whole-dir delete would remove what purge refused to.
- `ee6f9be` `--purge` help says `install.lock` and the uninstall marker stay. Reason: the old help said the data directory is deleted.

Residuals: the marker follows `--data-dir`, but the bootstrap reads only the default data dir, so `pernix --data-dir X daemon uninstall` is followed by a reinstall; plain uninstall writes no marker when it skips a default dir that is not a pernix dir.
