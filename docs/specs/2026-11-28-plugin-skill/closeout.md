Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-28-plugin-skill

Spec branch head at the gate: `2565cc5` (tasks 1 `dd21fdc`, 2 `02db74e` + reworks `b1e9ba3`, `71dbb6a`, 3 `e365caa`, 4 `aa30ae9`, 5 `7bb76a1`, all verified APPROVE). Base: main `f99a8db`. Sources: tasks.md, design "Testing Strategy", [journal.md](./journal.md), `git diff f99a8db..2565cc5`, and the coordinator's task 6 inputs (msg_86975b00e966).

## 1. Requirement to test

Every test name below was confirmed with `grep "^test('<name>'"` in its file at `2565cc5` and seen as `ok` in the gate run. Files are under `tests/unit/` unless a path is given.

| Req | Test | File |
|---|---|---|
| R1.1 | `skill emitted for claude, opencode and agy` | `pernix-skill.test.mjs` |
| R1.2 | `build check clean`; gate step G3 | `pernix-skill.test.mjs` |
| R1.3 | `description names triggers and fits 1024` | `pernix-skill.test.mjs` |
| R1.4 | `skill is model-invocable` | `pernix-skill.test.mjs` |
| R1.5 | `each SKILL.md at most 16384 bytes` | `pernix-skill.test.mjs` |
| R2.1 | `sections in order` | `pernix-skill.test.mjs` |
| R2.2 | `reach section` | `pernix-skill.test.mjs` |
| R2.3 | `claim section` | `pernix-skill.test.mjs` |
| R2.4 | `items section` | `pernix-skill.test.mjs` |
| R2.5 | `docs section` | `pernix-skill.test.mjs` |
| R2.6 | `threads section` | `pernix-skill.test.mjs` |
| R2.7 | `gates section` | `pernix-skill.test.mjs` |
| R2.8 | `doorbell section` | `pernix-skill.test.mjs` |
| R2.9 | `codex unsupported stated` | `pernix-skill.test.mjs` |
| R2.10 | `doorbell text equals watch HELP` | `pernix-skill.test.mjs` |
| R2.11 | `exit codes match exit.rs` | `pernix-skill.test.mjs` |
| R2.12 | `never section` | `pernix-skill.test.mjs` |
| R3.1 | `every command is a CLI form` | `pernix-skill.test.mjs` |
| R3.2 | `every flag is a declared long flag` | `pernix-skill.test.mjs` |
| R3.3 | none, by construction: the test reads CLI sources with `readFileSync` only and runs no binary | n/a |
| R4.1 | `no monitor or re-arm words` | `pernix-skill.test.mjs` |
| R4.2 | `every pernix watch uses --drain or --help` | `pernix-skill.test.mjs` |
| R4.3 | `no monitor tool and no watch hook` | `pernix-skill.test.mjs` |
| R4.4 | `pernix-review has no monitor or re-arm words` (moved, section 2) | `pernix-review.test.mjs` |
| R5.1 | `wiring present in all three trees`; `one startup-context hook` reads `hooks.src.yaml` | `pernix-guard-adapters.test.mjs` |
| R5.2 | `file edits: segment rule` (reason shape, 400-char path cut) | `pernix-guard.test.mjs` |
| R5.3 | `file edits: segment rule` | `pernix-guard.test.mjs` |
| R5.4 | `file edits: segment rule` | `pernix-guard.test.mjs` |
| R5.5 | `file edits: relative paths` | `pernix-guard.test.mjs` |
| R5.6 | `other tools and bad args pass` | `pernix-guard.test.mjs` |
| R5.7.1-R5.7.5 | `bash rule` | `pernix-guard.test.mjs` |
| R5.8 | `bash rule` (table-driven, every R5.8 row plus the design extra rows) | `pernix-guard.test.mjs` |
| R5.9 | `never section` (seat-belt sentence); this file, section 3 | `pernix-skill.test.mjs` |
| R5.10 | none, record-only limit; section 5 | n/a |
| R6.1 | `wiring present in all three trees` | `pernix-guard-adapters.test.mjs` |
| R6.2, R6.4 (deny) | `claude adapter denies guarded edits and bash`, `opencode adapter denies guarded edits and bash`, `agy adapter denies guarded edits and bash` | `pernix-guard-adapters.test.mjs` |
| R6.3, R6.4 (allow) | `claude adapter passes unguarded calls`, `opencode adapter passes unguarded calls`, `agy adapter passes unguarded calls` | `pernix-guard-adapters.test.mjs` |
| R6.5 | `claude guard crash fails open with one stderr line`, `claude guard timeout fails open with one stderr line`, `opencode guard crash ...`, `opencode guard timeout ...`, `agy guard crash ...`, `agy guard timeout ...` (same suffix) | `pernix-guard-adapters.test.mjs` |
| R7.1 | `bootstrap sources unchanged` | `pernix-guard-adapters.test.mjs` |
| R7.2 | existing suite, unchanged since `f99a8db` (empty diff), gate step G1 | `tests/integration/bootstrap.test.mjs` |
| R7.3 | `one startup-context hook` | `pernix-guard-adapters.test.mjs` |
| R8.1, R8.2 | `copies hash to developer-common 1.1.0 after reverting deviations` | `pernix-review.test.mjs` |
| R8.3 | `emitted with briefs and formats on all harnesses` | `pernix-review.test.mjs` |
| R8.4 | `no assisted-review skill in the pernix tree` | `pernix-review.test.mjs` |
| R9.1 | `version bumped to 0.0.3` | `pernix-skill.test.mjs` |
| R10.1 | by construction (every new test uses `isolatedEnv` scratch HOME) plus existing `test-env-isolation.test.mjs` in G1 | `test-env-isolation.test.mjs` |
| R10.2 | by construction (no real binary, no network, scratch dirs only) plus G4 tripwire | `crates/pernix-svc/tests/tripwire.rs` |
| R10.3 | gate steps G1 and G4, both green | `test-env-isolation.test.mjs`, `crates/pernix-svc/tests/tripwire.rs` |
| R10.4 | gate, section 9 | n/a |
| R10.5 | this file | n/a |

## 2. Deviations

### 2.1 Rulings and files outside the M1 file list

- D1. DD7 (Q1 ruled O1): `scripts/lib/hooks.mjs` (OpenCode `runCapture` timeout, `GUARD_TIMEOUT_MS`, two fail-open lines) and the regenerated golden fixture `tests/fixtures/golden/expected/opencode/plugin.ts` lie outside the M1 file list (`src/pernix/`, `pernix/`, `tests/unit/`). Task 1 `dd21fdc`.
- D2. R5.10 citation fix (record-only): requirements.md R5.10 had its citation corrected in place at the design gate (foreman msg_8438c29c296e, journal 07:58:26Z). It now reads "adapters fail open (R6.5)". No code change.
- D3. Only `pernix/.claude-plugin/plugin.json` carries a version. The design R9 row also names the agy `plugin.json`, which carries none. `version bumped to 0.0.3` checks `src/pernix/VERSION` and every emitted manifest that has a `version`.
- D13. E1 fix `f206e3a`: the agy generator `scripts/lib/agy-hooks.mjs` and its golden fixture `tests/fixtures/golden/expected/agy/hooks/wrap-agy.sh` lie outside the M1 file list. The change (`wait "$pid" 2>/dev/null` in `run_capture`, regenerated into `pernix/agy/hooks/wrap-agy.sh`) is needed for R6.5 on dash, where the shell printed `Terminated` for the killed guard and broke the one-line fail-open stderr contract (9.6 E1, 9.7).

### 2.2 Record-only design.md fixes (design.md not edited)

- D4. DD5 arithmetic: the file reason's path cut is 146 chars (151 fixed chars + 149 path chars = 300). DD5 says 150 chars with leading `...`, which gives 304 and breaks R5.2.
- D5. DD4 step 1 says words split on `/` and `\` only. The shipped guard also splits named segments on whitespace, `(`, `)`, backtick, `;`, `|`, `&`, `<`, `>`, `=`, `'` and `"`, so a `.pernix` inside a quoted substitution or after `--opt=` is found (task 2 reworks `b1e9ba3`, `71dbb6a`, after two verify REJECTs).
- D6. design.md "Error Handling" 5 says `d=$(ls -d .pern*); rm "$d/x"` is denied. It names no `.pernix` segment, so step 1 allows it. This matches R5.9 (a path built at run time passes).

### 2.3 Tests renamed or moved against design.md

- D7. R4.4 scan moved from `tests/unit/pernix-skill.test.mjs` (`no monitor or re-arm words`) to `tests/unit/pernix-review.test.mjs` as `pernix-review has no monitor or re-arm words`, so tasks 3 and 4 stayed parallel. `tests/unit/pernix-skill.test.mjs:199-202` also keeps a diagnostic-only copy of that loop (prints exemptions, asserts nothing).
- D8. Task 5 timeout rows for OpenCode and agy use `exec sleep 5` instead of `sleep 5`, so the kill reaches the sleeping process.
- No other test was renamed or moved. Every other design test name exists under the same name (crash and timeout rows are generated by one `test()` per adapter loop).

### 2.4 Independent review round 1

| # | Finding | Deviation |
|---|---|---|
| D9 | F4 | A substitution or subshell anywhere in a Bash command naming `.pernix` is denied before the `pernix`/`pernixd` exemption. This is stricter than the literal R5.7.2 order. The foreman's intent is that `pernix` commands are exempt, not shell commands nested in them. |
| D10 | F5 | Words starting with `--output` or `--pre` and stages with a `NAME=value` prefix are not on the read-only allowlist, so `rg --pre`, `git diff --output` and `X=1 cat .pernix/a` deny. |
| D11 | F7 | `docs/architecture/plugin-skill.md` was added after review, as `docs/specs/README.md` requires at closeout. |

### 2.5 Independent review round 2

Findings F1-F6 and C7 fixed in `0b0133b`.

| # | Finding | Deviation |
|---|---|---|
| D12 | F1 | Named words also split on `{`, `}` and `,`, so `rm -rf {.pernix,}` and `rm -rf .pernix{,}` deny and `cat {.pernix,x}/a` stays allowed. A segment split across braces, such as `.per{nix,}`, still passes (seat belt). |

## 3. Seat-belt statement (R5.9)

The `.pernix/` guard is a seat belt, not a security boundary. A path built at run time passes: for example a path from a variable set by another command, a glob such as `rm .pern*/a`, or ANSI-C quoting such as `rm $'.pernix/a'`. The skill's `## Never` section says the same.

## 4. R4.4 exemptions

None. `pernix-review has no monitor or re-arm words` found no listed word in the emitted `pernix-review` files.

## 5. Limits

- L1. R5.10: symlinks are not resolved; OpenCode or agy edit tools outside the adapters' alias tables (for example a patch tool) are not guarded; adapters fail open on crash, timeout or bad output (R6.5).
- L2. The Claude adapter `wrap-claude.sh` has no guard timeout of its own. A hung guard is bounded only by Claude Code's hook timeout (harness side, untestable without `claude`). The Claude timeout row tests invalid output instead (DD8).
- L3. Conservative false positives: `rm "my .pernix"` and a redirect to `"/tmp/a .pernix"` deny, because the quoted space split finds a `.pernix` part.
- L4. Task 5 verify nits, not fixed: fail-open rows count stderr lines but do not check the `failing open` text; Bash deny rows do not assert empty stderr.

## 6. Guard timing

`guard under 50 ms` prints the median of 20 runs. Task 2 runs: 9-23 ms (latest 9.3 ms and 13.9 ms). Gate run at `2565cc5`: 9.2 ms. Target < 50 ms met.

## 7. Follow-ups

- FU1. 'My open items' SessionStart hook (NG6) needs a CLI change: `pernix item list --mine`.
- FU2. Claude adapter guard timeout relies on Claude Code's own hook timeout (L2). An adapter-side timeout needs a generator change in `wrap-claude.sh`.
- FU3. F10 (review round 1): the Bash deny reason restates the allowlist in prose, so it can drift from the rule. Not fixed.

## 8. Manual cases (human only, never run by an agent)

| Case | Steps | Expected |
|---|---|---|
| MT-GUARD-1 | Claude session with the plugin installed: `Write` to `<repo>/.pernix/x` | refused with the R5.2 reason |
| MT-GUARD-2 | OpenCode session: `write` to `<repo>/.pernix/x` | refused with the R5.2 reason |
| MT-GUARD-3 | agy session: `write_file` to `<repo>/.pernix/x` | refused with the R5.2 reason |
| MT-SKILL-1 | send the agent a doorbell mail from `pernix` | agent runs `pernix watch --drain` |

## 9. Gate evidence

Head `2565cc528f65713b8ec49e6f692ee7df3eb14857`, run 2026-11-28 in the spec branch checkout, read-only except this file. macOS (Darwin 27.2.0). Nothing was pushed and no workflow ran.

**Method.** `CLAUDE_CONFIG_DIR` and all 30 `ORCA_*` variables set in the worker shell were removed by explicit `unset` lines, then checked empty with `env | grep`. Tests use their own `isolatedEnv` scratch HOME. `CARGO_TARGET_DIR` unset (the checkout's own `target/`); `cargo clean -p pernix-svc` ran before G4.

**Tools.** node v22.18.0, jq-1.7.1-apple, cargo 1.100.0 (3acc79c0c 2026-11-05).

**Battery.** `-InternalBattery-0 (id=37027939) 55%; AC attached; not charging present: true`, recorded before G1 and before G4.

| # | Command | rc | Duration | Counts / last line |
|---|---|---|---|---|
| G1 | `timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | 0 | 102 s | 333 tests, 332 pass, 0 fail, 1 skipped (`real binaries`, `PERNIX_TEST_REAL_BIN_DIR` not set) |
| G2 | `timeout 60 sh -c 'for f in src/pernix/hooks/bin/*.sh pernix/hooks/*.sh pernix/agy/hooks/*.sh; do sh -n "$f" \|\| exit 1; done'` | 0 | < 1 s | no output |
| G3 | `timeout 60 node scripts/build.mjs --check` | 0 | < 1 s | `build.mjs --check: clean (1 owned plugin(s), 31 generated file(s))` |
| G4 | `export PATH="$HOME/.cargo/bin:$PATH"; timeout 900 caffeinate -i -s cargo test -p pernix-svc --test tripwire --locked` | 0 | 5 s | 4 passed, 0 failed (`not_live`, `select_refuses_without_fake`, `workflows_never_build_live_tests`, `executor_is_only_spawner`) |

### 9.1 Workflow-job evidence: head and method

Head `0563d8693ece81916afcc7bf380c144e3158510d` (PR #35), run 2026-11-28, method of migrate closeout 8.1. GitHub refuses every job for billing. GitHub jobs were not rerun, nothing was pushed and no workflow was triggered.

- **macOS.** Every step of the cargo, web and embed jobs of `.github/workflows/build.yml` (macos-15 leg), plus the gen-ts drift check, `git status --porcelain` and Windows cross-clippy, in a clean detached worktree made with `git worktree add --detach <scratch>/wt 0563d86` (removed and `git worktree prune` at the end). Scratch HOME, scratch `CARGO_HOME` (rustup proxies and cargo-deny 0.20.2 copied into its bin) and a scratch `CARGO_TARGET_DIR` created fresh for this run and deleted at the end. `RUSTUP_HOME` was the real toolchain store, read-only use, so the `rustup toolchain install` step was not run (1.100.0 with rustfmt and clippy already installed). `PATH` was `<scratch>/cargo-home/bin:<scratch>/bin:/usr/bin:/bin:/usr/sbin:/sbin`, with `command -v` empty for `orca`, `claude`, `opencode`, `agy`, `gh` and `pernix`. Env scrubbed by explicit `unset` lines for `CLAUDE_CONFIG_DIR` and all 30 `ORCA_*` variables, with a post-check that none remained. The fake builds (#7-#9) are the gate prelude the tests need, as in migrate.
- **pnpm.** 12.18.0, as `packageManager` pins. `<scratch>/bin/pnpm` was a symlink to the native 12.18.0 binary in `~/Library/pnpm/package-manager-store` (read-only use), `<scratch>/bin/node` a symlink to node v22.18.0. The pnpm store and Playwright browsers lived under the scratch HOME and `web/.cache` of the worktree. Playwright ran headless Chromium only.
- **Timeouts.** Every step ran under `timeout -k 30`: cargo test 3600 s, clippy, builds and e2e 1800 s, others 600 s. Cargo test steps used `--no-fail-fast`.
- **Power.** The Mac was on AC power for the whole run. Every macOS job ran under `caffeinate -i -s`, and each job start and end recorded `pmset -g batt` and the `pmset -g log` sleep count (9.5).
- **Linux.** Run after the macOS jobs ended, so no steps overlapped and no target dir was shared. Container `ubuntu:24.04` (already present locally, `--pull never`), non-root user `ci` (uid 1001), apt as root only during setup. The repo came from a `git bundle` of the sha copied in with `docker cp`: no bind mount, no host env, credentials, SSH keys, gh auth or sockets. Network only for apt, node, rustup, cargo-deny and crates downloads. `rustup toolchain install` ran in setup per `rust-toolchain.toml`. `--memory 8319504384` = Docker `MemTotal` (NCPU 10), `CARGO_BUILD_JOBS=2` for every cargo step, `CARGO_TARGET_DIR=~/target` inside the container. The host-side script ran under `caffeinate -i -s -w <pid>`. The container was removed at the end. No image was pulled and no volume was created.
- **Disk.** Host free space was 114 GiB at the start and never below 95 GiB. The Docker VM disk was 393 GiB free at the start and never below 352 GiB.

Tools. macOS: macOS 27.2.1 (Darwin 27.2.0 arm64), rustc 1.100.0 (0ef1bc386 2026-11-09), cargo 1.100.0 (3acc79c0c 2026-11-05), cargo-deny 0.20.2, node v22.18.0, pnpm 12.18.0 (native binary), jq 1.7.1, git 2.54.0. Linux: Ubuntu 24.04.5 LTS aarch64 (linuxkit 7.0.14), rustc/cargo 1.100.0 (rustup per `rust-toolchain.toml`), cargo-deny 0.20.2 (release binary), node v22.18.0, jq 1.7, git 2.43.0.

Totals at `0563d86`:

| Run | macOS | Linux |
|---|---|---|
| `cargo test --workspace` | 172 suites, 1931 passed, 0 failed, 5 ignored | 172 suites, 1932 passed, 0 failed, 4 ignored |
| `--all-features` | 173 suites, 1955 passed, 0 failed, 7 ignored | 173 suites, 1956 passed, 0 failed, 6 ignored |
| `-p pernix-orca --all-features` | 17 suites, 264 passed, 0 failed, 0 ignored | 17 suites, 265 passed, 0 failed, 0 ignored |
| **cargo sum** | 362 suites, 4150 passed, 0 failed, 12 ignored | 362 suites, 4153 passed, 0 failed, 10 ignored |
| web | vitest 1311 (85 files), e2e 1102 (86 skipped), e2e:daemon 12 (1 skipped): 2425 passed, 0 failed | – |
| check job | – | `node --test` 339 tests, 337 passed, **1 failed**, 1 skipped |

Every macOS step and both Windows cross-clippy steps passed. On Linux every cargo step passed and check step 1 failed (E1). The known flake `web/e2e/drag.spec.ts:581` passed, so no rerun was needed.

### 9.2 macOS (cargo, web, embed jobs)

| # | Command | Exit | Duration | Last lines |
|---|---|---|---|---|
| 1 | `cargo fmt --all --check` | 0 | 2 s | (no output) |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 21 s | `Finished` |
| 3 | same `--all-features` | 0 | 17 s | `Finished` |
| 4 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 3 s | `Finished` |
| 5 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 1 s | `Finished` |
| 6 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 3 s | `Finished` |
| 7-9 | fake builds: `fake-orca`; `pernix-store --features fake --bins`; `pernix-cli --features fake --bins` | 0 | 2 s, 9 s, 9 s | `Finished` |
| 10 | `cargo test --workspace --locked --no-fail-fast` | 0 | 768 s | 172 suites, 1931 passed, 0 failed, 5 ignored |
| 11 | `cargo test --workspace --all-features --locked --no-fail-fast` | 0 | 763 s | 173 suites, 1955 passed, 0 failed, 7 ignored |
| 12 | `cargo test -p pernix-orca --all-features --locked --no-fail-fast` | 0 | 24 s | 17 suites, 264 passed |
| 13 | `cargo deny --locked check advisories licenses bans` + both `deny-pure.toml` bans checks | 0 | 2 s | `bans ok` |
| 14 | `cargo xtask gen-ts` + `git diff --exit-code web/src/api` + no untracked | 0 | 14 s | clean |
| 15 | `pnpm install --frozen-lockfile` + `git diff --exit-code pnpm-lock.yaml` | 0 | 7 s | `Done in 7s using pnpm v12.18.0`, lockfile untouched |
| 16 | `pnpm run typecheck` | 0 | 1 s | (no output) |
| 17 | `pnpm run lint` | 0 | 2 s | `Checked 543 files in 139ms. No fixes applied.` |
| 18 | `pnpm test` | 0 | 3 s | 85 files, 1311 tests passed |
| 19 | `pnpm run build` | 0 | 1 s | entry 40 838 B (budget 40 960), total 136 309 B |
| 20 | `pnpm run e2e:install` | 0 | 13 s | chromium headless shell and ffmpeg downloaded to `web/.cache/ms-playwright` |
| 21 | `pnpm run e2e` | 0 | 130 s | 1102 passed, 86 skipped (2.2 m) |
| 22-23 | embed `pnpm --dir web install --frozen-lockfile`, `pnpm --dir web run build` | 0 | 0 s, 1 s | as 15 and 19 |
| 24 | `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host` | 0 | 10 s | `Finished` |
| 25-27 | `pernix` bin, `fake-orca`, `fake-gh` builds | 0 | 5 s, 0 s, 0 s | `Finished` |
| 28 | embed `pnpm --dir web run e2e:install` | 0 | 0 s | already installed |
| 29 | `pnpm --dir web run e2e:daemon` (web_host + pernix from the scratch target) | 0 | 4 s | 12 passed, 1 skipped (3.2 s) |
| 30 | `git status --porcelain` | 0 | 0 s | clean |

### 9.3 Linux (`ubuntu:24.04`, non-root; check and cargo jobs, cargo steps with `CARGO_BUILD_JOBS=2`)

| # | Command | Exit | Duration | Last lines |
|---|---|---|---|---|
| 1 | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | **1** | 42 s | 339 tests, 337 pass, 1 fail, 1 skipped (`real binaries`, `PERNIX_TEST_REAL_BIN_DIR` not set). Failed: `agy guard timeout fails open with one stderr line` (E1) |
| 2 | `node scripts/build.mjs --check` | 0 | 0 s | `build.mjs --check: clean (1 owned plugin(s), 31 generated file(s))` |
| 3 | `sh scripts/install.sh --check-tools` | 0 | 0 s | `opencode: not found`, `agy: not found` |
| 4-5 | `sh -n scripts/install.sh`, `sh -n src/pernix/bin/pernix-bootstrap` | 0 | 0 s | (no output) |
| 6 | `cargo fmt --all --check` | 0 | 2 s | (no output) |
| 7-11 | the five clippy steps of 9.2 #2-#6 | 0 | 40 s, 30 s, 3 s, 0 s, 4 s | `Finished` |
| 12-14 | fake builds | 0 | 1 s, 11 s, 13 s | `Finished` |
| 15 | `cargo test --workspace --locked --no-fail-fast` | 0 | 782 s | 172 suites, 1932 passed, 0 failed, 4 ignored |
| 16 | `cargo test --workspace --all-features --locked --no-fail-fast` | 0 | 833 s | 173 suites, 1956 passed, 0 failed, 6 ignored |
| 17 | `cargo test -p pernix-orca --all-features --locked --no-fail-fast` | 0 | 27 s | 17 suites, 265 passed |
| 18 | `cargo deny` (3 checks) | 0 | 2 s | `bans ok` |
| 19 | `cargo xtask gen-ts` diff | 0 | 17 s | clean |
| 20 | `git status --porcelain` | 0 | 0 s | clean |

### 9.4 Windows

Cross-clippy only (no Windows host): `cargo clippy --keep-going --workspace --all-targets [--all-features] --locked --target x86_64-pc-windows-msvc -- -D warnings` on macOS at `0563d86`, exit 0 both times (16 s, 17 s). Windows tests, web and embed not run.

### 9.5 Power and sleep per job

| Job | Start (+0200) | End (+0200) | Wall | Sum of steps | Battery | Sleep count |
|---|---|---|---|---|---|---|
| macOS cargo | 11:01:52 | 11:29:12 | 1640 s | 1638 s | 55%, AC → 55%, AC | 130 → 130 |
| macOS web | 11:29:14 | 11:31:53 | 159 s | 157 s | 55%, AC → 55%, AC | 130 → 130 |
| macOS embed | 11:31:55 | 11:32:17 | 22 s | 20 s | 55%, AC → 55%, AC | 130 → 130 |
| Windows cross-clippy | 11:32:19 | 11:32:55 | 36 s | 33 s | 55%, AC → 55%, AC | 130 → 130 |
| Linux setup (root, then `ci`) | 11:33:11 | 11:34:06 | 55 s | – | 55%, AC → 55%, AC | 130 → 130 |
| Linux check | 11:34:10 | 11:34:52 | 42 s | 42 s | 55%, AC → 55%, AC | 130 → 130 |
| Linux cargo | 11:34:57 | 12:04:22 | 1765 s | 1765 s | 55%, AC → 55%, AC | 130 → 130 |

The Mac stayed on AC power (attached, not charging) throughout. `pmset -g log` has no Sleep entry on 2026-11-28, so no job overlapped a sleep. Each job's wall clock matches its step sum within 0-3 s.

### 9.6 Findings

- **E1.** Linux check step 1 fails, macOS G1 passes. `tests/unit/pernix-guard-adapters.test.mjs:212` (`agy guard timeout fails open with one stderr line`) expects one stderr line and got two: `Terminated` followed by `pernix wrap-agy.sh: PreToolUse no-hand-edits: hook timed out after 1s` (`2 !== 1`). The wrapper's watchdog in `run_capture` (`pernix/agy/hooks/wrap-agy.sh:128-153`) sends TERM to the backgrounded guard, and on Ubuntu, where `/bin/sh` is dash, the shell prints `Terminated` for the killed job. The decision is still `allow` (fail-open holds). Only the one-line stderr contract breaks. The cause is inferred from the log, not isolated by a rerun. Not fixed here.
- **E2.** Environment, not code. As in migrate E2, pnpm ran as the native 12.18.0 binary through a scratch symlink (9.1).

### 9.7 Addendum: E1 fix on 1da9c68

Head `1da9c687a6ac6355c93f0aaec09a2e61c24e9bc0`, run 2026-11-28, same method as 9.1 for the check job only. Nothing was pushed and no workflow was triggered.

**E1 cause and fix.** In `run_capture` the watchdog sends TERM to the backgrounded guard, and dash (Ubuntu `/bin/sh`) reports the signal-killed job on the shell's stderr at `wait "$pid"`. Fix `f206e3a`: `wait "$pid" 2>/dev/null` in `scripts/lib/agy-hooks.mjs`, regenerated into `pernix/agy/hooks/wrap-agy.sh` and its golden fixture. The guard's own stderr is still replayed from `$tmp/err` (deviation D13).

**Unchanged inputs.** `git diff --stat 0563d86..1da9c68` touches only `scripts/lib/agy-hooks.mjs`, `pernix/agy/hooks/wrap-agy.sh`, `tests/fixtures/golden/expected/agy/hooks/wrap-agy.sh`, `closeout.md` and `journal.md`. The cargo, web and embed jobs of `.github/workflows/build.yml` read `crates/`, `xtask/`, `web/`, `Cargo.*`, `deny*.toml` and `rust-toolchain.toml`, and no crate, xtask or web source references `pernix/agy`, `scripts/lib` or `tests/fixtures`. So the cargo, web, embed and Windows cross-clippy results of 9.1-9.4 at `0563d86` stand for `1da9c68`.

**Method.** Linux: fresh `ubuntu:24.04` container (local image, `--pull never`, `--memory 8319504384`), apt as root only during setup, non-root user `ci` (uid 1001), node v22.18.0 release tarball, repo from a `git bundle` of `HEAD` copied in with `docker cp` and checked out detached at the sha. No bind mount, no host env, credentials or sockets. Steps ran under `env -i HOME=/home/ci PATH=/home/ci/node/bin:/usr/bin:/bin`. Host script under `caffeinate -i -s -w <pid>`, container removed at the end. macOS: clean detached worktree `git worktree add --detach <scratch>/wt 1da9c68` (removed and `git worktree prune` at the end), scratch HOME, `PATH=<scratch>/bin:/usr/bin:/bin:/usr/sbin:/sbin` (`node` symlink only), explicit `unset` of `CLAUDE_CONFIG_DIR` and all 30 `ORCA_*` variables with a post-check that none remained, `command -v` empty for `orca`, `claude`, `opencode`, `agy`, `gh` and `pernix`, run under `caffeinate -i -s`. `sudo apt-get install -y jq` was not run on macOS (system jq recorded). Every step ran under `timeout -k 30 600`.

**Tools.** Linux: Ubuntu 24.04.5 LTS aarch64 (linuxkit 7.0.14), node v22.18.0, jq 1.7 (`apt-get install -y jq` installed 1.7.1-3ubuntu0.24.04.2), git 2.43.0. macOS: macOS 27.2.1 (Darwin 27.2.0 arm64), node v22.18.0, jq-1.7.1-apple, git 2.54.0.

**Power.** `-InternalBattery-0 (id=37027939) 55%; AC attached; not charging present: true` at start and end of both runs. `pmset -g log` sleep count 130 before and after.

| # | Command | Linux exit | Linux duration | macOS exit | macOS duration | Last lines |
|---|---|---|---|---|---|---|
| 0 | `sudo apt-get install -y jq` (as root in setup) | 0 | 3 s | not run | – | `Setting up jq (1.7.1-3ubuntu0.24.04.2)` |
| 1 | `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` | 0 | 44 s | 0 | 102 s | 339 tests, 338 pass, 0 fail, 1 skipped. macOS log: `ok 271 - agy guard timeout fails open with one stderr line`, skip is `real binaries` (`PERNIX_TEST_REAL_BIN_DIR` not set) |
| 2 | `node scripts/build.mjs --check` | 0 | 0 s | 0 | 0 s | `build.mjs --check: clean (1 owned plugin(s), 31 generated file(s))` |
| 3 | `sh scripts/install.sh --check-tools` | 0 | 0 s | 0 | 0 s | `tools OK (git, node, jq)`, `opencode: not found`, `agy: not found` |
| 4 | `sh -n scripts/install.sh` | 0 | 0 s | 0 | 0 s | (no output) |
| 5 | `sh -n src/pernix/bin/pernix-bootstrap` | 0 | 0 s | 0 | 0 s | (no output) |
| 6 | `git status --porcelain` | 0 | 0 s | 0 | 0 s | clean |

Totals at `1da9c68`: Linux check job 6 of 6 steps passed, `node --test` 339 tests, 338 passed, 0 failed, 1 skipped. macOS check job 6 of 6 steps passed (apt step not run), same counts. Wall clock: Linux 12:18:37-12:19:45 +0200 (setup 21 s, check 45 s), macOS 12:20:07-12:21:50 +0200. E1 is resolved. No step failed.
