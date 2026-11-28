---
status: approved
createdAt: 2026-11-28T08:01:29Z
updatedAt: 2026-11-28T08:35:04Z
approvedAt: 2026-11-28T08:02:22Z
completedAt: 2026-11-28T08:35:04Z
---

# Tasks: plugin-skill

**Spec ID:** 2026-11-28-plugin-skill
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

Branch `avataraps/spec-plugin-skill`, one PR, merges and passes tests alone. Builds on main `f99a8db`. DAG: 1, 3, 4 in parallel (disjoint write-sets, each in its own worktree); 2 after 1 (both regenerate `pernix/opencode/plugin.ts`); 5 after 1 and 2; 6 after all. At most 2 live workers.

Requirement and design ids below (R5.7, DD3, C1, ...) refer to requirements.md and design.md. Test names come from design.md "Testing Strategy". A test renamed or moved while building is a deviation: say so in worker_done (closeout input). Generated `pernix/` files are written only by `node scripts/build.mjs`, never by hand.

Record-only notes for the closeout (no gate): R4.4 scan lives in `tests/unit/pernix-review.test.mjs` (design lists it under `pernix-skill.test.mjs`) so tasks 3 and 4 stay parallel; only `pernix/.claude-plugin/plugin.json` carries a version today (design R9 row names agy `plugin.json` too); design R3.3 has no test (by construction).

Every task block below carries the same SAFETY and STANDARDS lines; they are binding.

- [x] 1 OpenCode guard fail-open: runCapture timeout and crash/timeout lines
  - Files: scripts/lib/hooks.mjs, pernix/opencode/plugin.ts, tests/fixtures/golden/expected/opencode/plugin.ts
  - Isolation: worktree
  - Verify: timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs && timeout 60 node scripts/build.mjs --check; git diff --name-only shows only Files
  - Purpose: R6.5 on OpenCode (design DD7, DD8; Q1 ruled O1 2026-11-28).
  - Read first: design.md DD7, DD8, "Error Handling" 1-2; `scripts/lib/hooks.mjs` `guardUnit`, the emitted `runCapture`/`runHookScript` text, `PRESSURE_WAIT_MS` pattern; `tests/unit/adapters.test.mjs` test `plugin.ts: guard fail-open on script crash, invalid JSON, and invalid guard shape`; `tests/unit/golden.test.mjs`.
  - Implement (generator text in `scripts/lib/hooks.mjs`, OpenCode units only):
    - `runCapture(cmd, argv, stdinData, timeoutMs?)`: with `timeoutMs`, a timer kills the child with `SIGKILL` and resolves `{ code: -1, stdout: "", timedOut: true }`; timer cleared on `close`; settled-once rule kept.
    - `runHookScript(id, stdinData, timeoutMs?)` passes it through.
    - Module const `GUARD_TIMEOUT_MS`: `process.env.MULTI_HARNESS_OPENCODE_GUARD_TIMEOUT_MS` when it is a positive integer (`^[1-9][0-9]*$`), else `25000`.
    - `guardBefore`: `runHookScript(hook.id, stdin, GUARD_TIMEOUT_MS)`; `r?.timedOut` -> `console.error("[<plugin>] hook '<id>' timed out after <n> ms; failing open")`, `continue`; `r && r.code !== 0` -> `console.error("[<plugin>] hook '<id>' exited <code>; failing open")`, `continue`; `null` unchanged (its existing `spawn failed` line). Each message one line, no newline inside.
    - No other unit (hints, startup, env, pressure, compaction) changes. No Claude or agy adapter change.
  - Regenerate: `node scripts/build.mjs` (updates `pernix/opencode/plugin.ts`); regenerate the golden expected file with `node scripts/build.mjs --src-root tests/fixtures/golden/src --out-root <mktemp dir>` and copy only `golden-plugin/opencode/plugin.ts` over `tests/fixtures/golden/expected/opencode/plugin.ts`; other golden files must be byte-identical (`golden.test.mjs` green).
  - Tests: none new here (R6.5 rows land in task 5 against the pernix tree). Existing `tests/unit/adapters.test.mjs`, `golden.test.mjs`, `build.test.mjs` green.
  - Deviation to report in worker_done: `scripts/lib/hooks.mjs` and the golden fixture are outside the M1 file list (ruled).
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): JS uses pnpm only (never npm/npx/package-lock.json), no new dependency, action or tool without asking; disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; [comment-verbosity-ok] only for generator headers in generated files, if a commit is refused stop and ask; questions via orca orchestration ask.

- [x] 2 Guard script `no-hand-edits` and its direct tests
  - Deps: 1
  - Files: src/pernix/hooks/hooks.src.yaml, src/pernix/hooks/bin/no-hand-edits.sh, pernix/hooks/hooks.json, pernix/hooks/wrap-claude.sh, pernix/hooks/bin/no-hand-edits.sh, pernix/opencode/plugin.ts, pernix/agy/hooks.json, pernix/agy/hooks/wrap-agy.sh, pernix/agy/hooks/bin/no-hand-edits.sh, tests/unit/pernix-guard.test.mjs
  - Isolation: worktree
  - Verify: timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs && timeout 60 sh -n src/pernix/hooks/bin/no-hand-edits.sh && timeout 60 node scripts/build.mjs --check; git diff --name-only shows only Files (a Files entry the build does not change may stay untouched)
  - Purpose: R5.1-R5.8, R5.10 (design DD1-DD5, C2, Data Models, Error Handling 3-5).
  - Read first: requirements.md R5 (all), R7.1; design.md DD1-DD5, both flowcharts, C2, "Testing Strategy" `tests/unit/pernix-guard.test.mjs`; `scripts/lib/hooks.mjs` header (canonical contract); `src/pernix/hooks/hooks.src.yaml`.
  - Implement:
    - Append to `src/pernix/hooks/hooks.src.yaml` (after `bootstrap`, `pernix-bin`, which stay byte-identical): `id: no-hand-edits`, `intent: pre-tool-guard`, `matcher: Edit|Write|MultiEdit|Bash`.
    - `src/pernix/hooks/bin/no-hand-edits.sh`: POSIX sh, `exec jq -c "$PROG"` over canonical stdin; whole rule in one jq program. File-edit path: DD2. Bash: DD3 lexer (records redirect targets), DD4 steps in order: (1) names no `.pernix` segment -> nothing; (2) a redirect target names a `.pernix` segment -> deny, for every command, `pernix` included; else every stage's command word `pernix`/`pernixd`/`$PERNIX_BIN`/`${PERNIX_BIN}`/ends `/pernix`|`/pernixd` -> nothing; (3) `bad`, `redir`, `sub`, word `eval` or `xargs` -> deny; (4) all stages allowlisted -> nothing, else deny. Reasons exactly as DD5. Other tools and non-string args -> nothing.
    - `node scripts/build.mjs` regenerates the wiring listed in Files.
  - Tests (`tests/unit/pernix-guard.test.mjs`, node:test, `isolatedEnv` from `tests/helpers/isolated-env.mjs`, spawn `sh src/pernix/hooks/bin/no-hand-edits.sh`): `file edits: segment rule` (every R5.4 path, reason shape: one line, <= 300 chars, names path and `pernix doc upload`, `pernix item edit`, `pernix thread reply`; 400-char path cut), `file edits: relative paths` (R5.5), `other tools and bad args pass` (R5.6), `bash rule` table (every R5.8 row incl. `pernix item show x > .pernix/y` deny and `pernix item show x > /tmp/y` allow, plus every extra row in design "Testing Strategy"; deny rows assert the DD5 Bash reason), `guard under 50 ms` (median of 20 runs printed, assert < 200 ms; report the figure in worker_done).
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): JS uses pnpm only (never npm/npx/package-lock.json), no new dependency, action or tool without asking; disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; [comment-verbosity-ok] only for generator headers in generated files, if a commit is refused stop and ask; questions via orca orchestration ask.

- [x] 3 `pernix` skill, version bump, skill tests
  - Files: src/pernix/skills/pernix/SKILL.src.md, pernix/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, src/pernix/VERSION, pernix/.claude-plugin/plugin.json, tests/unit/pernix-skill.test.mjs
  - Isolation: worktree
  - Verify: timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs && timeout 60 node scripts/build.mjs --check; git diff --name-only shows only Files
  - Purpose: R1, R2, R3, R4.1-R4.3, R9 (design DD6, DD10, C1).
  - Read first: requirements.md R1-R4, R5.9, R9; design.md DD6, DD10, C1 (frontmatter, every section's content), "Testing Strategy" `tests/unit/pernix-skill.test.mjs`; CLI contract sources (read only, as text): `crates/pernix-cli/src/forms.rs`, `crates/pernix-cli/src/cli.rs`, `crates/pernix-cli/src/watch.rs` (`HELP`), `crates/pernix-cli/src/exit.rs`; `docs/specs/2026-11-27-watch-doorbell/closeout.md` limits L1, L4.
  - Implement:
    - `src/pernix/skills/pernix/SKILL.src.md`: frontmatter exactly as C1; one body, no harness overrides, no `allowed-tools`; sections in order Reach, Claim, Items, Docs, Threads, Gates, Doorbell, Exit codes, Never with the C1 contents; doorbell subject and body copied byte for byte from `watch.rs` `HELP`; Codex sentence (not supported for doorbells, its sandbox blocks `orca`, no workaround); Never includes the one `Monitor` line and the seat-belt sentence (R5.9). Plain short sentences, commands in code spans. Target <= 9 000 B. No instruction to arm, mount or re-arm anything; every `pernix watch` carries `--drain` (or `--help`). If a needed command or flag does not exist in the CLI, stop and ask (no CLI change in this spec).
    - `src/pernix/VERSION` -> `0.0.3`.
    - `node scripts/build.mjs`.
  - Tests (`tests/unit/pernix-skill.test.mjs`, read files only, no binary run): `skill emitted for claude, opencode and agy`, `build check clean`, `description names triggers and fits 1024`, `skill is model-invocable`, `each SKILL.md at most 16384 bytes`, `sections in order`, `reach section`, `claim section`, `items section`, `docs section`, `threads section`, `gates section`, `doorbell section`, `codex unsupported stated`, `never section` (incl. seat-belt sentence), `doorbell text equals watch HELP`, `exit codes match exit.rs` (`ok` for 0), `every command is a CLI form`, `every flag is a declared long flag`, `no monitor or re-arm words` (files emitted from `src/pernix/skills/pernix/` and `src/pernix/hooks/`), `every pernix watch uses --drain or --help`, `no monitor tool and no watch hook`, `version bumped to 0.0.3` (`src/pernix/VERSION` and every emitted `plugin.json` that carries a version).
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): JS uses pnpm only (never npm/npx/package-lock.json), no new dependency, action or tool without asking; disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; [comment-verbosity-ok] only for generator headers in generated files, if a commit is refused stop and ask; questions via orca orchestration ask.

- [x] 4 `pernix-review` copy, provenance and emission tests
  - Files: src/pernix/skills/pernix-review/SKILL.src.md, src/pernix/skills/pernix-review/SKILL.opencode.src.md, src/pernix/skills/pernix-review/SKILL.agy.src.md, src/pernix/skills/pernix-review/briefs.md, src/pernix/skills/pernix-review/formats.md, pernix/skills/pernix-review/SKILL.md, pernix/skills/pernix-review/briefs.md, pernix/skills/pernix-review/formats.md, pernix/opencode/skills/pernix-review/SKILL.md, pernix/opencode/skills/pernix-review/briefs.md, pernix/opencode/skills/pernix-review/formats.md, pernix/agy/skills/pernix-review/SKILL.md, pernix/agy/skills/pernix-review/briefs.md, pernix/agy/skills/pernix-review/formats.md, tests/unit/pernix-review.test.mjs
  - Isolation: worktree
  - Verify: timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs && timeout 60 node scripts/build.mjs --check; git diff --name-only shows only Files
  - Purpose: R8, R4.4 (design DD9, C3).
  - Read first: requirements.md R8, R4.1, R4.4; design.md DD9, C3 (sha256 table), "Testing Strategy" `tests/unit/pernix-review.test.mjs`.
  - Source: `src/developer-common/skills/assisted-review/` (5 files) of the old marketplace checkout at `developer-common` 1.1.0; the coordinator gives its absolute path in the dispatch prompt (never write that path into a committed file). Read-only. Before copying, check each source file's sha256 equals design C3; any mismatch -> stop and ask.
  - Implement: copy the 5 files to `src/pernix/skills/pernix-review/`; in `SKILL.src.md` set `name: pernix-review`; in each of the three `SKILL*.src.md` insert after the `# Assisted review` H1 and its blank line the line `Origin: developer-common 1.1.0 assisted-review, copied into Pernix as pernix-review.` and one blank line. Nothing else changes. `node scripts/build.mjs`.
  - Tests (`tests/unit/pernix-review.test.mjs`): `copies hash to developer-common 1.1.0 after reverting deviations` (drop the two inserted lines, restore `name: assisted-review`, compare sha256 to C3), `emitted with briefs and formats on all harnesses`, `no assisted-review skill in the pernix tree` (no skill dir named `assisted-review` under `pernix/skills`, `pernix/opencode/skills`, `pernix/agy/skills`), `pernix-review has no monitor or re-arm words` (R4.4: same word list as R4.1 over the emitted `pernix-review` files; report any hit as an exemption in worker_done, expected none). Report in worker_done that R4.4 lives here, not in `pernix-skill.test.mjs` (recorded move).
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): JS uses pnpm only (never npm/npx/package-lock.json), no new dependency, action or tool without asking; disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; [comment-verbosity-ok] only for generator headers in generated files, if a commit is refused stop and ask; questions via orca orchestration ask.

- [x] 5 Guard through all three adapters, fail-open rows, bootstrap pins
  - Deps: 1, 2
  - Files: tests/unit/pernix-guard-adapters.test.mjs
  - Isolation: worktree
  - Verify: timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs && timeout 60 node scripts/build.mjs --check; git diff --name-only shows only Files
  - Purpose: R6.1-R6.5, R7.1, R7.3 (design DD7, DD8, C2 wiring, C5).
  - Read first: requirements.md R6, R7; design.md DD7, DD8, C2 "Wiring per harness", C5 (sha256 pins), "Testing Strategy" `tests/unit/pernix-guard-adapters.test.mjs` and R7 paragraph; `tests/unit/adapters.test.mjs` (`fakeCtx`, `loadPluginTs`, `STRIP_TYPES_OK`) and `tests/unit/agy-adapter.test.mjs` (`makePlugin`) for harness patterns (copy reduced helpers, they are file-local); `tests/fixtures/agy/pre-tool-{edit-file,write-file,run-command}.json`.
  - Implement (test file only; if an adapter misbehaves, stop and ask, do not change generators or `pernix/`):
    - Run the committed adapters: Claude `sh pernix/hooks/wrap-claude.sh no-hand-edits` with `{tool_name, tool_input, cwd}`; OpenCode: copy `pernix/opencode/plugin.ts` and `pernix/hooks/bin/` into a mktemp tree `<t>/p/opencode`, `<t>/p/hooks/bin`, import it, call `execute.before` with `edit`, `write`, `shell`; agy: copy `pernix/agy/hooks/` into mktemp, run `./hooks/wrap-agy.sh PreToolUse no-hand-edits` with the agy fixtures overridden (`Path`, `CommandLine`, `workspacePaths`), `HOME`/`XDG_STATE_HOME`/`TMPDIR` in scratch.
    - Crash and timeout variants replace `bin/no-hand-edits.sh` in the scratch copy: crash = `exit 7`; Claude timeout row = invalid output (`printf 'not json\n'`), OpenCode = `sleep 5` with `MULTI_HARNESS_OPENCODE_GUARD_TIMEOUT_MS=200` set before import, agy = `sleep 5` with `MULTI_HARNESS_AGY_HOOK_TIMEOUT=1`.
  - Tests: `claude adapter denies guarded edits and bash`, `claude adapter passes unguarded calls`, `opencode adapter denies guarded edits and bash`, `opencode adapter passes unguarded calls`, `agy adapter denies guarded edits and bash`, `agy adapter passes unguarded calls`, `wiring present in all three trees`, `claude guard crash fails open with one stderr line`, `claude guard timeout fails open with one stderr line`, `opencode guard crash fails open with one stderr line`, `opencode guard timeout fails open with one stderr line`, `agy guard crash fails open with one stderr line`, `agy guard timeout fails open with one stderr line` (each: no deny / call proceeds, stderr has exactly one non-empty line), `bootstrap sources unchanged` (C5 hashes, first two `hooks.src.yaml` entries), `one startup-context hook`.
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): JS uses pnpm only (never npm/npx/package-lock.json), no new dependency, action or tool without asking; disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; [comment-verbosity-ok] only for generator headers in generated files, if a commit is refused stop and ask; questions via orca orchestration ask.

- [x] 6 Full gate and closeout
  - Deps: 1, 2, 3, 4, 5
  - Files: docs/specs/2026-11-28-plugin-skill/closeout.md
  - Verify: every R10.4 gate command exits 0 on the merged spec branch; closeout.md holds every section below
  - Purpose: R10.4, R10.5; prove the branch merges and passes alone (G1-G6).
  - Read first: requirements.md (every criterion), design.md "Testing Strategy", "Gate", "Closeout (R10.5)"; worker_done notes of tasks 1-5 (from the coordinator); `docs/specs/2026-11-27-watch-doorbell/closeout.md` for the evidence format.
  - Run on the spec branch head (no worktree; read-only except closeout.md), env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and one `unset` line per `ORCA_*` variable set, record `pmset -g batt` first (stop and ask under 30 %):
    - `timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`
    - `timeout 60 sh -c 'for f in src/pernix/hooks/bin/*.sh pernix/hooks/*.sh pernix/agy/hooks/*.sh; do sh -n "$f" || exit 1; done'`
    - `timeout 60 node scripts/build.mjs --check`
    - `export PATH="$HOME/.cargo/bin:$PATH"; timeout 900 caffeinate -i -s cargo test -p pernix-svc --test tripwire --locked` (spec's single shared `CARGO_TARGET_DIR`; `cargo clean -p pernix-svc` first)
  - `closeout.md` sections: (1) requirement-to-test table: every criterion of requirements.md -> test name and file, or why none (R3.3 by construction; R7.2 existing `tests/integration/bootstrap.test.mjs`; R10.1-R10.3 by construction plus gate); (2) deviations, explicit: DD7 `scripts/lib/hooks.mjs` and `tests/fixtures/golden/expected/opencode/plugin.ts` outside the M1 file list (ruled Q1 O1), R5.10 citation fix (record-only), R4.4 test moved to `pernix-review.test.mjs`, version only in `pernix/.claude-plugin/plugin.json`, every test renamed or moved vs design; (3) seat-belt statement (R5.9): the `.pernix/` guard is a seat belt, not a security boundary, a path built at run time passes; (4) R4.4 exemptions (expected none); (5) limits: R5.10, Claude adapter has no own guard timeout; (6) guard timing from task 2; (7) follow-ups: FU1 'my open items' SessionStart hook needs `pernix item list --mine` (CLI change), FU2 Claude adapter guard timeout relies on Claude Code's own hook timeout; (8) manual cases MT-GUARD-1..3, MT-SKILL-1 (human only, never run by an agent); (9) gate evidence table: command, rc, test counts, duration, head sha, node/jq/cargo versions, battery line.
  - If any gate step fails: do not fix code; report the failing step and output in worker_done.
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; never a real service manager (tripwire stays green); no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): cargo jobs under `caffeinate -i -s`, record `pmset -g batt`, stop and ask under 30 %; before the cargo step `cargo clean -p pernix-svc`; disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; questions via orca orchestration ask.

## Requirement-to-task map

| Req | Task | Tests (file) |
|---|---|---|
| R1.1-R1.5 | 3 | `pernix-skill.test.mjs` |
| R2.1-R2.12 | 3 | `pernix-skill.test.mjs` |
| R3.1-R3.2 | 3 | `pernix-skill.test.mjs`; R3.3 by construction |
| R4.1-R4.3 | 3 | `pernix-skill.test.mjs` |
| R4.4 | 4 | `pernix-review.test.mjs` |
| R5.1-R5.8, R5.10 | 2 | `pernix-guard.test.mjs` |
| R5.9 | 3, 6 | `pernix-skill.test.mjs` `never section`; closeout |
| R6.1-R6.4 | 2 (wiring), 5 | `pernix-guard-adapters.test.mjs` |
| R6.5 | 1 (OpenCode generator), 5 | `pernix-guard-adapters.test.mjs` |
| R7.1, R7.3 | 5 | `pernix-guard-adapters.test.mjs` |
| R7.2 | 6 | `tests/integration/bootstrap.test.mjs` (existing) |
| R8.1-R8.4 | 4 | `pernix-review.test.mjs` |
| R9.1 | 3 | `pernix-skill.test.mjs` |
| R10.1-R10.5 | 6 | gate, closeout |
