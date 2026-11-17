---
status: approved
createdAt: 2026-11-17T08:03:53Z
updatedAt: 2026-11-17T08:20:46Z
approvedAt: 2026-11-17T08:06:12Z
completedAt: 2026-11-17T08:20:46Z
---

# Tasks: Platform skeleton

**Spec ID:** 2026-11-17-platform-skeleton
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar — parsed by scripts/dag/*.sh in the orca-spec-workflow skill. One task:

  - [ ] <coord> <title>          coord = 1, 2.1, 4.1.2 … unique, dotted numeric
                                 (indented here so the parser never reads this example as a task)
  - Deps: 1, 2.1                 optional; coords this task waits on; absent = root
  - Files: src/a.ts, src/b.ts    declared write-set; tasks sharing a file MUST be dep-ordered
  - Agent: any                   optional, default any = claude:opus:medium; any | claude[:model[:effort]] | codex[:model[:effort]] | cursor[:model] | opencode
                                 opencode uses its configured model; per-task OpenCode models are not supported by worker-start.
                                 Valid combos: scripts/dag/agent-matrix.sh list
  - Verify: standard             optional; standard | none | <custom instruction line>. default standard
  - Isolation: worktree          optional; task runs in fresh child worktree, merged back on done
  - <body: purpose, leverage, acceptance criteria — self-contained; worker sees ONLY this + docs refs>

Checkboxes = plan notation, never ticked. Doc FROZEN once approved; runtime state lives in
orca (task-list) and docs/specs/<id>/journal.md.
-->

Shape: 1 → (2 ∥ 3) → 4 (∥ 3 if 3 still running) → 5. Max 2 parallel. Task 3 isolated (own worktree) because it can overlap 2 or 4 in time. All others run in the spec worktree.

- [ ] 1 Install Rust toolchain, verify every version and lint name, pin toolchain, repo hygiene
  - Files: rust-toolchain.toml, .gitignore, .gitattributes, docs/specs/2026-11-17-platform-skeleton/design.md
  - Agent: any
  - Verify: standard
  - Purpose: host has no Rust. Install it without prompts, then check every pin in design.md against real sources before any later task pins it (foreman condition 1, 2).
  - Refs: design.md sections "Toolchain", "Lints", "Dependencies and why", "CI", "cargo deny configs", "Repo hygiene"; requirements R2.1, R2.2, R7.6, R8.6.
  - Standing rules: never drive human desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows). No command that can raise OS auth or permission dialog. No sudo, no Homebrew, no shell-profile edits. Tests run with scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoke real claude, agy, opencode or orca, never touch live config. Commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Install rustup, nothing else: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain none`. Default `~/.rustup`, `~/.cargo`. Call tools as `~/.cargo/bin/<tool>` or set `PATH="$HOME/.cargo/bin:$PATH"` inside each command. Any prompt, dialog or failure: stop, ask.
    2. Current stable version: read `[pkg.rust] version` from `https://static.rust-lang.org/dist/channel-rust-stable.toml`. Design says `1.100.0`. Take the real current stable `x.y.z`.
    3. Write `rust-toolchain.toml` per design "Toolchain" with that exact `channel`, `components = ["rustfmt", "clippy"]`, `profile = "minimal"`. In repo root run `rustup toolchain install` (no argument). Confirm `rustc -V`, `cargo clippy -V`, `cargo fmt --version` resolve to that version. Record `rustup -V` (RSK1 needs ≥ 1.28).
    4. Lint names: in a `mktemp -d` scratch crate outside repo (edition 2024, `rust-version` = pinned), copy design.md `[workspace.lints.rust]` and `[workspace.lints.clippy]` tables verbatim into `[lints.rust]`/`[lints.clippy]`, plus `clippy.toml` with `avoid-breaking-exported-api = false`. Run `cargo clippy -- -D warnings` on pinned toolchain. Unknown lint or unknown clippy.toml key = error: fix the lint list (rename or drop with reason) in design.md table. Also confirm each lint's group column matches `cargo clippy --explain <lint>` / clippy lint list for that version.
    5. npm: `npm view <pkg> version` and `npm view <pkg>@<pin> version` for `preact`, `vite`, `typescript`, `@biomejs/biome`, `vitest`, `preact-render-to-string`. Pin must exist. Check `vite` and `vitest` `engines.node` accept `22.18.0` and `vitest` peer range accepts the `vite` pin. Check `typescript` pin provides a `tsc` bin.
    6. CI tools: confirm `cargo-deny` `0.21.0` release exists with prebuilt assets for x86_64/aarch64 apple-darwin, x86_64-unknown-linux-musl, x86_64-pc-windows-msvc (`gh release view 0.21.0 -R EmbarkStudios/cargo-deny`) and that `taiki-e/install-action@v2` supports `cargo-deny`. Confirm tags exist: `actions/checkout@v4`, `actions/setup-node@v4`, `Swatinem/rust-cache@v2`, `taiki-e/install-action@v2` (`git ls-remote --tags https://github.com/<owner>/<repo>`). Confirm runner labels `ubuntu-24.04`, `macos-15`, `windows-2025` are current GitHub-hosted images (actions/runner-images README).
    7. Correct design.md in place wherever reality differs (version numbers, lint names, groups, the `1.100.0` in Workspace manifest + Toolchain + layout block). Keep `status: approved`, bump `updatedAt` (ISO 8601 UTC). Version or name corrections need no re-gate. A tool swap (different crate, package, action or tool) needs one: stop and ask before writing it.
    8. Repo hygiene per design "Repo hygiene": append `/target/`, `/web/node_modules/`, `/web/dist/` to `.gitignore` (keep existing lines). Create `.gitattributes` with exactly the design block.
    9. One commit: `rust-toolchain.toml`, `.gitignore`, `.gitattributes`, design.md.
  - Acceptance: `~/.cargo/bin/rustup show active-toolchain` in repo root names the pinned version. rustup install touched no shell profile (`git diff` of none, `~/.zshrc`/`~/.bash_profile`/`~/.profile` mtimes unchanged). design.md pins = verified reality. worker_done body lists every correction made (old → new) or "no corrections", plus the pinned Rust version.

- [ ] 2 Cargo workspace: root manifest, 9 crate stubs, binaries, xtask, Cargo.lock
  - Deps: 1
  - Files: Cargo.toml, Cargo.lock, clippy.toml, .cargo/config.toml, crates/pernix-model/Cargo.toml, crates/pernix-model/src/lib.rs, crates/pernix-rules/Cargo.toml, crates/pernix-rules/src/lib.rs, crates/pernix-store/Cargo.toml, crates/pernix-store/src/lib.rs, crates/pernix-orca/Cargo.toml, crates/pernix-orca/src/lib.rs, crates/pernix-svc/Cargo.toml, crates/pernix-svc/src/lib.rs, crates/pernix-engine/Cargo.toml, crates/pernix-engine/src/lib.rs, crates/pernix-api/Cargo.toml, crates/pernix-api/src/lib.rs, crates/pernix-daemon/Cargo.toml, crates/pernix-daemon/src/main.rs, crates/pernix-daemon/tests/version.rs, crates/pernix-cli/Cargo.toml, crates/pernix-cli/src/main.rs, crates/pernix-cli/tests/version.rs, xtask/Cargo.toml, xtask/src/main.rs, xtask/tests/cli.rs
  - Agent: any
  - Verify: standard
  - Purpose: fixed crate names, paths, dependency edges, lints, profile and test harness every later spec fills (R1-R6).
  - Refs: design.md sections "Repo layout added by P1", "Crate dependency graph", "Workspace manifest", "Lints", "Profiles", "Binaries", "xtask", "Testing Strategy"; requirements R1-R6. Toolchain already installed and pinned in `rust-toolchain.toml` (task 1). Use pinned version for `rust-version`.
  - Standing rules: never drive human desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows). No command that can raise OS auth or permission dialog. No sudo, no Homebrew, no shell-profile edits. Tests run with scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoke real claude, agy, opencode or orca, never touch live config. Commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Root `Cargo.toml` exactly per design: virtual manifest, `resolver = "3"`, `members = ["crates/*", "xtask"]`, `[workspace.package]` (version `0.0.1` = `src/pernix/VERSION`, `rust-version` = `rust-toolchain.toml` channel), `[workspace.lints.rust]` + `[workspace.lints.clippy]` tables from design.md (as corrected by task 1), `[profile.release]`. No `[workspace.dependencies]` table (R2.3, R2.6). No `rustfmt.toml`.
    2. `clippy.toml`: `avoid-breaking-exported-api = false`. `.cargo/config.toml`: `[alias] xtask = "run --quiet --locked --package xtask --"`.
    3. 7 lib crates: manifest per design member template (all `*.workspace = true`, `[lints] workspace = true`), path deps exactly per graph table. `src/lib.rs` = one `//!` doc line + `#[cfg(test)]` module with `fn crate_name()` asserting `env!("CARGO_PKG_NAME")`. No placeholder API.
    4. `pernix-daemon` (`[[bin]] name = "pernixd"`) and `pernix-cli` (`[[bin]] name = "pernix"`): path deps per graph, `src/main.rs` per design "Binaries" (std only, `concat!` version line, `write_all`, `args_os`, usage to stderr exit 2). Unused path deps must not warn under clippy `-D warnings`; if they do, ask rather than adding a lint allow.
    5. `xtask`: no internal deps. `src/main.rs` per design "xtask": `--help`/`-h` usage to stdout exit 0, else usage stderr exit 2, `usage: cargo xtask <command>` + `commands: (none yet)`. Unit test `version_matches_plugin()` via `include_str!("../../src/pernix/VERSION")`.
    6. Integration tests `crates/pernix-daemon/tests/version.rs`, `crates/pernix-cli/tests/version.rs`, `xtask/tests/cli.rs` with design `run()` helper (`env_clear`, `HOME` + `USERPROFILE` = fresh temp dir, `CARGO_BIN_EXE_<name>`). Cases per design "Integration Testing".
    7. `cargo generate-lockfile`, commit `Cargo.lock`.
    8. Local gate, all must exit 0 (PATH set inside each command, tests sandboxed):
       ```sh
       export PATH="$HOME/.cargo/bin:$PATH"
       cargo fmt --all --check
       cargo clippy --workspace --all-targets --locked -- -D warnings
       S=$(mktemp -d); env -i PATH="$HOME/.cargo/bin:/usr/bin:/bin" HOME="$S" RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" cargo test --workspace --locked
       cargo metadata --locked --format-version 1 --no-deps   # exactly 10 members, R1.1
       cargo xtask --help; echo $?                              # 0
       cargo xtask bogus; echo $?                               # 2
       ./target/debug/pernixd --version; ./target/debug/pernix -V   # "pernixd 0.0.1", "pernix 0.0.1"
       ```
    9. One commit with all Files.
  - Acceptance: every step-8 command passes. `cargo test` output shows ≥ 1 passing test in each of 10 members (R5.1). No third-party crate in `Cargo.lock`. Manifests declare exactly the graph edges. worker_done body pastes the test summary line per member.

- [ ] 3 Web scaffold under web/
  - Deps: 1
  - Files: web/package.json, web/package-lock.json, web/.nvmrc, web/tsconfig.json, web/biome.json, web/vite.config.ts, web/index.html, web/src/main.tsx, web/src/app.tsx, web/src/app.test.tsx, web/scripts/check-dist.mjs, web/scripts/check-dist.test.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: Vite + Preact + TS app with typecheck, lint, test, build green so W1 starts on screens, not tooling (R7).
  - Refs: design.md sections "Web scaffold (R7)" and "Dependencies and why" web table (pins as corrected by task 1), risk RSK3; requirements R7.1-R7.7. `.gitignore` already ignores `/web/node_modules/`, `/web/dist/` (task 1). Node `22.18.0` is installed locally.
  - Standing rules: never drive human desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows, no `vite` dev server opening a browser). No command that can raise OS auth or permission dialog. No sudo, no Homebrew, no shell-profile edits. Tests run with scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoke real claude, agy, opencode or orca, never touch live config. Commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Create every file per design "Web scaffold" table: exact pins (no `^`/`~`), scripts `typecheck`/`lint`/`test`/`build` as design, `.nvmrc` = `22.18.0`, no `@preact/preset-vite`, no external URL in `index.html`. Placeholder App only (R7.7), no screen from `design/`.
    2. `check-dist.mjs`: export `findExternalRefs(text)`, scan `dist/**/*.{html,css}` for `src=`/`href=`/`url(`/`@import` pointing at `http:`, `https:` or `//`, print file + ref, exit 1 on any. Guard the CLI entry so importing it from the test does not run the scan. `check-dist.test.mjs` cases per design; make `vitest run` pick up both test files (configure `test.include` if needed).
    3. Lockfile per RSK3: remove `web/node_modules` and `web/package-lock.json` if present, then `npm install` once from clean. Confirm lockfile lists platform optional packages for linux-x64, darwin-arm64, win32-x64 for each native dep (rollup, biome, TS 7 native, any other). Then `rm -rf node_modules && npm ci`.
    4. Local gate in `web/`, all exit 0:
       ```sh
       npm run typecheck && npm run lint
       S=$(mktemp -d); env -i PATH="$(dirname "$(command -v node)"):/usr/bin:/bin" HOME="$S" npm test
       npm run build
       ```
       Negative check of R7.5: temporarily add `<link href="https://cdn.example/x.css">` to `index.html`, `npm run build` must exit 1 naming the ref, then revert. Do not commit it.
    5. One commit with all Files. `web/node_modules`, `web/dist` not committed.
  - Acceptance: step-4 commands pass. `web/package.json` direct deps all exact. Lockfile has cross-OS optional binaries. worker_done body lists final pins.

- [ ] 4 cargo deny configs and local deny gate
  - Deps: 2
  - Files: deny.toml, deny-pure.toml
  - Agent: any
  - Verify: standard
  - Purpose: advisories, licenses, bans for workspace and the R1.5 purity ban for `pernix-model`, `pernix-rules` (R8.2, R1.5).
  - Refs: design.md sections "cargo deny configs", "CI" step 8, "End-to-End Testing" (R1.5 manual proof), RSK5; requirements R1.5, R8.2. Workspace and `Cargo.lock` exist (task 2). Toolchain at `~/.cargo/bin`.
  - Standing rules: never drive human desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows). No command that can raise OS auth or permission dialog. No sudo, no Homebrew, no shell-profile edits. Tests run with scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoke real claude, agy, opencode or orca, never touch live config. Commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Install `cargo-deny` at the version design.md pins (task 1 verified it) from the prebuilt GitHub release asset for this host into `~/.cargo/bin` (`gh release download` + `tar`), no `cargo install`, no Homebrew. Confirm `cargo deny --version`.
    2. Write `deny.toml`, `deny-pure.toml` per design. If a key is rejected by that cargo-deny version, fix to the equivalent valid key and note it.
    3. Local gate, all exit 0:
       ```sh
       export PATH="$HOME/.cargo/bin:$PATH"
       cargo deny --locked check advisories licenses bans
       cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml check --config deny-pure.toml bans
       cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml check --config deny-pure.toml bans
       ```
    4. R1.5 negative proof, not committed: in a throwaway copy (`git worktree add` under `mktemp -d`, detached), add `tokio` as a normal dep of `pernix-model`, update lock, run the model `deny-pure.toml` command: must fail naming `tokio`. Remove that worktree (`git worktree remove --force`). Spec worktree and `Cargo.lock` unchanged.
    5. One commit with both Files.
  - Acceptance: step-3 commands pass. Negative proof failed as expected. worker_done body quotes the negative-proof failure line (C carries it to the PR body) and any key fix.

- [ ] 5 CI jobs cargo and web, pushed and green on all legs
  - Deps: 2, 3, 4
  - Files: .github/workflows/build.yml, Cargo.toml, Cargo.lock, crates/pernix-daemon/tests/version.rs, crates/pernix-cli/tests/version.rs, xtask/tests/cli.rs, deny.toml, deny-pure.toml, .gitattributes, web/package.json, web/package-lock.json, web/vite.config.ts, web/biome.json, web/scripts/check-dist.mjs
  - Agent: any
  - Verify: standard
  - Purpose: gate every later P and W PR with stable job ids on 3 OSes. Prove all 7 legs green before C opens the PR (R8, R8.8). Files beyond `build.yml` are touched only as fix-ups a red CI leg proves necessary.
  - Refs: design.md sections "CI (R8)", "cargo deny configs", "Repo hygiene", risks RSK1, RSK2, RSK3, RSK5; requirements R8.1-R8.8. Existing job `check` in `.github/workflows/build.yml` stays byte-identical (NG8).
  - Standing rules: never drive human desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows). No command that can raise OS auth or permission dialog. No sudo, no Homebrew, no shell-profile edits. Tests run with scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoke real claude, agy, opencode or orca, never touch live config. Commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Add jobs `cargo` and `web` to `.github/workflows/build.yml` exactly per design: ids, display names `cargo (${{ matrix.os }})`/`web (${{ matrix.os }})`, matrix `ubuntu-24.04`, `macos-15`, `windows-2025`, `fail-fast: false`, `defaults.run.shell: bash`, step order and commands as design (versions as corrected by task 1). Toolchain from `rust-toolchain.toml` via bare `rustup toolchain install`, no toolchain action, no separate CI pin (R8.5). `web` uses `node-version-file: web/.nvmrc`, npm cache on `web/package-lock.json`, `working-directory: web`. Job `check` untouched: `git diff` shows only added lines below it.
    2. Re-run locally before push: task 2 step-8 cargo gate, task 4 step-3 deny gate, task 3 step-4 web gate (sandboxed as there). All exit 0.
    3. Commit. Push current branch (never `main`, no PR: C opens it at closeout) non-interactively: `GIT_TERMINAL_PROMPT=0 GIT_SSH_COMMAND="ssh -o BatchMode=yes" git push -u origin HEAD`. If push or `gh` needs credentials or a prompt, stop and ask.
    4. Watch the push run: `gh run list --branch <branch> --workflow "Build pipeline"`, `gh run watch <id> --exit-status`. Red leg: read `gh run view <id> --log-failed`, fix root cause in a file within Files, re-run the matching local gate, commit, push, repeat. Windows env (RSK2): re-add only `SystemRoot` to the test helper env, comment why. rustup too old (RSK1): fall back to `rustup show`. Advisory-DB outage (RSK5): rerun the leg, no code change. Fix that needs a file outside Files or a tool swap: ask.
  - Acceptance: one push run on the final commit with all 7 legs green: `check`, `cargo (ubuntu-24.04)`, `cargo (macos-15)`, `cargo (windows-2025)`, `web (ubuntu-24.04)`, `web (macos-15)`, `web (windows-2025)`. worker_done body = run URL + final SHA + each fix-up made (file, why).
