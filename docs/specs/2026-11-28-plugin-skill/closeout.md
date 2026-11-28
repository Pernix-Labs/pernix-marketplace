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
