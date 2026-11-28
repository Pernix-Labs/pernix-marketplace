---
status: approved
createdAt: 2026-11-28T07:55:14Z
updatedAt: 2026-11-28T07:59:21Z
approvedAt: 2026-11-28T07:59:21Z
---

# Design: plugin-skill

**Spec ID:** 2026-11-28-plugin-skill
**Requirements:** [requirements.md](./requirements.md)

## Overview

Three sources added under `src/pernix/`, one hook declaration, one generator fix, four test files. Build emits them to `pernix/` for Claude, OpenCode, agy. No crate, `web/`, `xtask/` or CI change.

| Source | Emits | Req |
|---|---|---|
| `src/pernix/skills/pernix/SKILL.src.md` | `pernix/{,opencode/,agy/}skills/pernix/SKILL.md` | R1-R4 |
| `src/pernix/skills/pernix-review/` (5 files, copy) | `pernix/{,opencode/,agy/}skills/pernix-review/{SKILL.md,briefs.md,formats.md}` | R8 |
| `src/pernix/hooks/bin/no-hand-edits.sh` + `hooks.src.yaml` entry | `pernix/hooks/bin/`, `pernix/agy/hooks/bin/`, wiring in `hooks.json`, `wrap-claude.sh`, `plugin.ts`, agy `hooks.json`/`wrap-agy.sh` | R5-R7 |
| `scripts/lib/hooks.mjs` `guardUnit` + `runCapture` (OpenCode only) | `pernix/opencode/plugin.ts`, `tests/fixtures/golden/expected/opencode/plugin.ts` | R6.5 |
| `src/pernix/VERSION` `0.0.2` -> `0.0.3` | `pernix/.claude-plugin/plugin.json`, `pernix/agy/plugin.json` | R9 |

Trial build (scratch src root, `pernix-review` copied with `name` changed): 26 files, `pernix-review` emitted with assets on all three harnesses, `SKILL.md` 6 755-6 986 B. Existing generator handles skills, assets and per-harness overrides as is.

## Code Reuse Analysis

### Existing Components to Leverage
- **`scripts/build.mjs`**: skill loading (`SKILL.src.md`, `SKILL.<h>.src.md` overrides, assets via `walkFiles`), `--check`. No change.
- **`scripts/lib/hooks.mjs` `emitWrapClaudeSh`**: Claude `pre-tool-guard` branch: canonical `{event,tool,args,cwd}`, `GUARD_RESPONSE_JQ`, `fail_open` (one stderr line, exit 0). No change.
- **`scripts/lib/agy-hooks.mjs` `emitWrapAgySh`**: `CANONICAL_JQ` maps `edit_file`/`write_file` -> `Edit`/`Write` with `Path` -> `file_path`, `run_command` -> `Bash` with `CommandLine` -> `command` (adapter's own `export ...; ` prefix stripped); `run_capture` watchdog, limit `MULTI_HARNESS_AGY_HOOK_TIMEOUT` (default 25 s). No change.
- **`scripts/lib/hooks.mjs` OpenCode units**: `TOOL_ALIASES` (`shell` -> `Bash`, `edit` -> `Edit|MultiEdit`, `write` -> `Write`), `canonicalArgs` (relative `path` -> absolute `file_path`), `guardBefore`. Changed (DD7).
- **`tests/helpers/isolated-env.mjs`** `isolatedEnv`, `scratchDir`: scratch HOME and scrubbed env for every spawn.
- **`tests/unit/adapters.test.mjs`** `fakeCtx`/`loadPluginTs` pattern and **`tests/unit/agy-adapter.test.mjs`** `makePlugin` pattern: copied in reduced form into the new adapter test (both are file-local, not exported).
- **`tests/fixtures/agy/pre-tool-{edit-file,write-file,run-command}.json`**: recorded agy stdin shapes, overridden per case.
- **CLI sources as text**: `crates/pernix-cli/src/forms.rs` (`words: &[...]`), `crates/pernix-cli/src/cli.rs` (`#[arg(long ...)]` fields), `crates/pernix-cli/src/watch.rs` `HELP`, `crates/pernix-cli/src/exit.rs` (`Local::X => n`, `ErrorKind::X => n`).

### Integration Points
- **release-bootstrap hooks** `bootstrap`, `pernix-bin`: untouched; the guard joins `hooks.src.yaml` after them.
- **`scripts/install.sh`** collision check keys skills by dir name (`prompt:<name>`): `pernix-review` never collides with `developer-common`'s `assisted-review`.
- **`developer-common` 1.1.0 `assisted-review`** (old marketplace, read-only): source of the copy, hashes pinned below.

## Architecture

```mermaid
graph TD
  subgraph src/pernix
    SK[skills/pernix/SKILL.src.md]
    RV[skills/pernix-review/*]
    HY[hooks/hooks.src.yaml]
    G[hooks/bin/no-hand-edits.sh]
  end
  B[scripts/build.mjs] --> SK & RV & HY & G
  B --> C[pernix/hooks: hooks.json + wrap-claude.sh]
  B --> O[pernix/opencode/plugin.ts]
  B --> A[pernix/agy: hooks.json + wrap-agy.sh]
  C -- canonical stdin --> G
  O -- canonical stdin --> G
  A -- canonical stdin --> G
  G -- deny JSON or nothing --> C & O & A
```

Guard decision (one `jq` program, POSIX sh wrapper):

```mermaid
flowchart TD
  I[canonical stdin] --> T{tool}
  T -- Edit/Write/MultiEdit --> P{file_path string?}
  P -- no --> N[print nothing]
  P -- yes --> NP[normalise: backslash to slash, join cwd, fold . and ..] --> S{segment .pernix?}
  S -- no --> N
  S -- yes --> DF[deny: file reason]
  T -- Bash --> L[lex command]
  L --> S1{names .pernix segment?}
  S1 -- no --> N
  S1 -- yes --> RT{redirect target names .pernix?}
  RT -- yes --> DB
  RT -- no --> S2{every stage pernix/pernixd?}
  S2 -- yes --> N
  S2 -- no --> S3{unparseable, redirect, subshell, eval, xargs?}
  S3 -- yes --> DB[deny: bash reason]
  S3 -- no --> S4{every stage allowlisted?}
  S4 -- yes --> N
  S4 -- no --> DB
  T -- other --> N
```

### Design decisions

- **DD1. One hook, one script.** Hook id `no-hand-edits`, intent `pre-tool-guard`, matcher `Edit|Write|MultiEdit|Bash`. Script `src/pernix/hooks/bin/no-hand-edits.sh` = `exec jq -c "$PROG"` reading canonical stdin; whole rule in one jq program (no other tool, one process per call). Missing `jq` -> exit 127 -> adapter fail-open line.
- **DD2. Path normalisation in jq (R5.4, R5.5).** `gsub("\\\\";"/")`; absolute when it starts with `/` or matches `^[A-Za-z]:/`; else `cwd + "/" + path` when `cwd != ""`, else as given. Split on `/`, drop `""` and `.`, `..` pops the previous kept segment (no-op at root). Guarded when any kept segment `ascii_downcase == ".pernix"`. No filesystem access: symlinks not resolved (R5.10).
- **DD3. Bash lexer in jq (R5.7).** `explode` + `reduce` state machine, states `n` (normal), `sq`, `dq`, flag `esc`.
  - `n`: space/tab end a word; `'` -> `sq`; `"` -> `dq`; `\` escapes next char; `|`, `&`, `;`, LF end the word and the stage (`||`, `&&` one boundary); `>`, `<` set `redir` (covers `>>`, `<<`, `>&`, `&>`, `N>`, `<(`, `>(`), end the current word, and mark the next completed word as a redirect target (a run of `>`, `<`, `&` chars is one operator; `N` before it stays its own word); `(`, `)`, backtick set `sub`; `$` before `(` sets `sub`; `#` at word start ends lexing of the line (comment) but keeps `redir`/`sub` already set.
  - `sq`: `'` -> `n`; every other char literal (backslash kept).
  - `dq`: `"` -> `n`; `\` escapes next char; backtick or `$(` sets `sub`.
  - End in `sq`, `dq` or `esc` -> `bad` (unparseable).
  - `$VAR`, `${VAR}`, `*`, `?`, `[` stay literal in the word.
  - Output `{bad, redir, sub, targets: [word...], stages: [[word...]...]}`; target words also stay in their stage; empty stages dropped.
- **DD4. Bash steps (R5.7.1-R5.7.4), in order.**
  1. Names segment: some word (value part for `^[A-Za-z_][A-Za-z0-9_]*=`), split on `/` and `\`, has a part `ascii_downcase == ".pernix"`. When `bad`: raw text matched against `(^|[\s/\\'"=])\.pernix($|[\s/\\'"])` (case-insensitive) instead. No -> nothing.
  2. Any word in `targets` names a `.pernix` segment (step 1 rule) -> deny, for every command, `pernix` included. Else command word = first word not `NAME=value`; every stage's command word in `pernix`, `pernixd`, `$PERNIX_BIN`, `${PERNIX_BIN}` or ends with `/pernix` / `/pernixd` -> nothing. Checked before step 3, so `pernix item show x > /tmp/y` passes (foreman ruling 2026-11-28: "never denied" means the command, not its redirect target).
  3. `bad` or `redir` or `sub`, or any word equal to `eval` or `xargs` -> deny.
  4. Every stage's command word in `cat head tail ls wc grep rg`, or `git` with words `[git, sub]` or `[git, -C, <p>, sub]` and `sub` in `log show diff status blame` -> nothing; else deny. `cd`, `find`, `sed`, `sh` are not allowlisted. A stage with no command word (only `NAME=value`) is not allowlisted.
- **DD5. Reasons (R5.2, R5.7.5).** File: `pernix: <path> is under .pernix/, which only the Pernix daemon writes. Use pernix commands instead: pernix doc upload, pernix item edit, pernix thread reply.` `<path>` = normalised path, cut to its last 150 chars with leading `...` when longer (reason <= 300 chars). Bash: `pernix: this command names .pernix/, which only the Pernix daemon writes. Only cat, head, tail, ls, wc, grep, rg and git log/show/diff/status/blame may name it; change items with pernix commands.` (195 chars). File reason fixed text 151 chars + path <= 153. Newlines impossible: fixed text plus a path with control chars replaced by `?`.
- **DD6. Skill: one body for all harnesses.** No `SKILL.<h>.src.md` overrides: wake behaviour differs only by one sentence (Claude wakes on mail; OpenCode and agy at turn end), written once. No `allowed-tools` (agents need their normal Bash permission). Frontmatter `name: pernix`, `description` below.
- **DD7. OpenCode guard fail-open (R6.5) needs a generator change.** Today `guardBefore` skips a non-zero exit silently (0 stderr lines) and has no timeout (a hung guard blocks the tool call). Change in `scripts/lib/hooks.mjs`:
  - `runCapture(cmd, argv, stdinData, timeoutMs?)`: when `timeoutMs` given, a timer kills the child (`SIGKILL`) and resolves `{ code: -1, stdout: "", timedOut: true }`; timer cleared on close.
  - Module const `GUARD_TIMEOUT_MS` = `MULTI_HARNESS_OPENCODE_GUARD_TIMEOUT_MS` when a positive integer, else `25000` (agy's adapter limit).
  - `guardBefore`: `runHookScript(id, stdin, GUARD_TIMEOUT_MS)`; `timedOut` -> `console.error("[<plugin>] hook '<id>' timed out after <n> ms; failing open")`; `code !== 0` -> `console.error("[<plugin>] hook '<id>' exited <code>; failing open")`; then `continue`. `null` keeps its existing one `spawn failed` line.
  - Hints, startup, env, pressure units unchanged. Regenerates `pernix/opencode/plugin.ts` and the golden fixture `tests/fixtures/golden/expected/opencode/plugin.ts` (golden plugin has a guard): listed deviation (changed existing fixture).
- **DD8. Timeout source per adapter (R6.5).**

| Adapter | Crash | Timeout source | Timeout test |
|---|---|---|---|
| Claude `wrap-claude.sh` | `fail_open "... exited <rc>"` | none in adapter; Claude Code's own hook timeout (default 60 s, harness side, untestable without `claude`) | invalid output (`not json`) -> `fail_open "... invalid guard response"` |
| OpenCode `plugin.ts` | DD7 line | `GUARD_TIMEOUT_MS` (DD7) | env 200, script `sleep 5` |
| agy `wrap-agy.sh` | `fail_open "... hook exited <rc>"` | `MULTI_HARNESS_AGY_HOOK_TIMEOUT` (default 25 s) | env 1, script `sleep 5` |

- **DD9. `pernix-review` header line (R8.1).** Inserted after the `# Assisted review` H1 and its blank line in each of `SKILL.src.md`, `SKILL.opencode.src.md`, `SKILL.agy.src.md`: `Origin: developer-common 1.1.0 assisted-review, copied into Pernix as pernix-review.` followed by one blank line. Revert = drop those two lines; in `SKILL.src.md` also `name: pernix-review` -> `name: assisted-review`. `briefs.md`, `formats.md` unchanged. H1, description, `allowed-tools`, `/tmp/assisted-review/` work dir and `assisted-review-*.md` report name stay (byte-identical rule).
- **DD10. Version.** `src/pernix/VERSION` -> `0.0.3`.

## Components and Interfaces

### C1 `pernix` skill (`src/pernix/skills/pernix/SKILL.src.md`)
- **Purpose:** R1, R2. Target <= 9 000 B (cap 16 384, R1.5).
- **Frontmatter:** `name: pernix`; `description: Use the Pernix board through the pernix CLI. Use when an Orca message from pernix says run pernix watch --drain, when a task names an item id (it_ plus 10 hex), or when you create, read or change board items, Spec docs, threads, approvals, reviews, QA or PRs.`
- **Body sections, in order (R2.1), contents:**
  - `## Reach`: `pernix`, else `"$PERNIX_BIN"`; `pernix daemon status`; exit 3 -> `pernix daemon start` once, then report; bootstrap installs/upgrades at session start; never `daemon install|uninstall|stop`.
  - `## Claim`: env trio sent by the CLI; never set/change/unset; `PERNIX_AGENT=<a> PERNIX_MODEL=<m> pernix ...` when the start prompt gives them; exit 13 -> stop, report.
  - `## Items`: `pernix item list --json`, `item show <id> --json`, `item create`, `item edit <id> --title|--description-file`, `item move <id> --to <status>`, `item dep add|rm`, `item attach <id> <file>`, `item notes <id> <file>`.
  - `## Docs`: write `requirements.md`/`design.md`/`tasks.md` locally; `pernix doc upload <id> <doc> <path>`; `pernix doc submit <id> <doc>`; change requests: `pernix item notes <id> <file>` (watch line carries the command).
  - `## Threads`: `thread open <id> --title --body|--body-file [--needs-reply] [--cite <id>]`, `thread reply <id> <th> --body`, `thread resolve`, `thread reopen`, `thread read`; new comment = new thread, follow-ups reply (K13).
  - `## Gates`: Auto Approve rule; `doc approve <id> <doc> --via verbal --quote "<verbatim>"` only after human approval; `--via auto-approve` foreman only; independence (K5, K6); `review record <id> <report> --verdict <v> --findings <n>`; `qa cases|case-review|run|waive`; `pr ci|verdict`; Code Review = `pernix-review` skill then `review record`.
  - `## Doorbell`: quoted subject and body (R2.10, byte-equal to `HELP`); `pernix watch --drain`; `pernix: caught up`, exit 0; drop repeats by `<item> <key>/<group>`; Claude wakes on the mail, OpenCode and agy at turn end; subscribe with `pernix watch --item <id> --drain`; Codex: not supported for doorbells, its sandbox blocks `orca`; no workaround.
  - `## Exit codes`: table `| code | name | meaning |` rows 0 ok, 1 internal, 2 usage, 3 unreachable, 4 protocol, 5 local, 6 replaced, 10 rule, 12 auth, 13 not-verified, 15 bad-request, 16 not-found; names = kebab of `exit.rs` variants (`ok` for 0, which has no variant).
  - `## Never`: hand edits under `.pernix/`; git in `.pernix/`; claim env; approving or reviewing own work; a `Monitor` or background watch (the one allowed R4.1 line); the seat-belt sentence (R5.9): "The `.pernix/` guard is a seat belt, not a security boundary: a path built at run time passes."
- **Dependencies:** CLI contract (cli, watch, watch-doorbell, assignee-start Q10).

### C2 Guard (`src/pernix/hooks/bin/no-hand-edits.sh`)
- **Purpose:** R5. DD1-DD5.
- **Interface:** canonical `pre-tool-guard` stdin -> stdout `{"decision":"deny","reason":"..."}` or empty; exit 0.
- **hooks.src.yaml** appended:
  ```yaml
  - id: no-hand-edits
    intent: pre-tool-guard
    matcher: Edit|Write|MultiEdit|Bash
  ```
- **Wiring per harness (R6.1):** Claude `PreToolUse` group matcher `Edit|Write|MultiEdit|Bash`; OpenCode `GUARDS` entry (matches `edit`, `write`, `shell`); agy `PreToolUse` groups `edit_file`, `write_file`, `run_command` (MultiEdit alias folds into `edit_file`), guard group before the `pernix-bin` environment-export group (D3 order).

### C3 `pernix-review` (`src/pernix/skills/pernix-review/`)
- **Purpose:** R8. DD9.
- **Provenance (developer-common 1.1.0, `src/developer-common/skills/assisted-review/`):**

| File | sha256 |
|---|---|
| `SKILL.src.md` | `59571fbff3e5943959e72713bf186ca789cc156cb277236667f54f3d1631fc3c` |
| `SKILL.opencode.src.md` | `10a0c6a9d87f8f191323aae75b75d7015bf4397422f447839f114ece9726eb27` |
| `SKILL.agy.src.md` | `42fa07dc87817d48da80c212d214acbf27644e12d7c1d0e950efc5a87e723535` |
| `briefs.md` | `7b4b0bc4c54d7ab757119133b378775dd8e2dabe04a28c433e2632dfb53e812d` |
| `formats.md` | `082af117b4241af04702af38c61220762745874922e902d895779857f3ced1c8` |

### C4 OpenCode generator fix (`scripts/lib/hooks.mjs`)
- **Purpose:** R6.5. DD7.

### C5 Bootstrap pins (R7)
- sha256 at `f99a8db`: `src/pernix/hooks/bin/bootstrap.sh` `abfdfffef552a84bbdd6caaafe5923d24a60a5f9c28b26746eaa1b60569c83df`; `src/pernix/hooks/bin/pernix-bin.sh` `afaeb080095d7c76556dc385349c7f4526b67d7b42378d576b544de2035afa70`; `src/pernix/bin/manifest.txt` `bd4ac784fbc394b1d6bbdec9aac0215bccdd1b0d162a98f146e67649df4f7314`; `src/pernix/bin/pernix-bootstrap` `02f0af969fef0c85a5598f73083369374c1b5e3238e3f63e5b4abef8da66e7f4`; `src/pernix/bin/pernix-bootstrap.ps1` `61abc67e86c0c3bd5824de10ff7e859b46c5b4c501300ba37657b5217840c2c7`.

## Data Models

```
Canonical guard stdin (existing contract):
  { event: "pre-tool-guard", tool: "Edit"|"Write"|"MultiEdit"|"Bash"|..., args: {file_path?, command?, ...}, cwd: string }
Guard stdout: "" | { decision: "deny", reason: string (1 line, <= 300 chars) }
Lexer state (jq, internal): { st: "n"|"sq"|"dq", esc: bool, word: string|null, stage: [string], stages: [[string]], targets: [string], want_target: bool, redir: bool, sub: bool, bad: bool }
Bash case row (test): { cmd: string, cwd: string, expect: "allow"|"deny", why: string }
```

## Error Handling

1. **Guard crash, `jq` missing, bad output:** adapter fails open with one stderr line; tool runs (R6.5, limit R5.10).
2. **Guard hang:** Claude: harness hook timeout; OpenCode: `GUARD_TIMEOUT_MS` kill + one line; agy: watchdog + one line.
3. **Non-string `file_path`/`command`, unknown tool:** nothing printed (R5.6).
4. **Unparseable Bash naming `.pernix`:** deny (R5.7.3); not naming it: allow.
5. **Path built at run time** (`d=$(ls -d .pern*); rm "$d/x"` has `$(` -> deny; `cd "$(...)"` -> deny; `rm .pern*/a` -> allow): seat belt, stated in skill and closeout (R5.9).

## Testing Strategy

All tests node:test, `tests/unit/`, spawns use `isolatedEnv(scratch)` (scratch HOME, `CLAUDE_CONFIG_DIR` and `ORCA_*` removed), `PATH` from the host only for `sh` and `jq`; no `orca`, `gh`, `claude`, `agy`, `opencode`, `pernix` binary anywhere (fake agy not needed: `wrap-agy.sh` is run directly). Scratch dirs from `mkdtemp`, removed in `t.after`.

### Unit Testing

**`tests/unit/pernix-skill.test.mjs`** (reads `pernix/` emitted tree and CLI sources as text):
- `skill emitted for claude, opencode and agy` (R1.1); `build check clean` runs `node scripts/build.mjs --check` (R1.2); `description names triggers and fits 1024` (R1.3); `skill is model-invocable` (R1.4); `each SKILL.md at most 16384 bytes` (R1.5).
- `sections in order` (R2.1); one test per section rule, names `reach section`, `claim section`, `items section`, `docs section`, `threads section`, `gates section`, `doorbell section`, `codex unsupported stated`, `never section` (R2.2-R2.9, R2.12): each asserts required command spans and phrases listed in C1.
- `doorbell text equals watch HELP` (R2.10): extract `subject:`/`body:` lines from `crates/pernix-cli/src/watch.rs` `HELP`, compare with the skill's quoted lines.
- `exit codes match exit.rs` (R2.11): parse `(Local|ErrorKind)::(\w+) => (\d+)` and skill table rows; required set present; each row's code equals the source.
- `every command is a CLI form` (R3.1): extract `pernix ...` from code spans/blocks, strip env prefixes and `"$PERNIX_BIN"`, longest-prefix match against `words: &[...]` in `forms.rs` (plus `--help`, `--version`).
- `every flag is a declared long flag` (R3.2): set = snake->kebab names of `pub <name>:` fields under `#[arg(long` in `cli.rs`, explicit `long = "x"`, and `--x` tokens in watch `HELP`.
- R3.3: no test; by construction (the test file only calls `readFileSync` on the CLI sources), checked in review.
- `no monitor or re-arm words` (R4.1, R4.4: same scan over `pernix-review` emitted files, exemptions printed), `every pernix watch uses --drain or --help` (R4.2), `no monitor tool and no watch hook` (R4.3).
- `version bumped to 0.0.3` (R9.1): `src/pernix/VERSION` and both emitted `plugin.json`.

**`tests/unit/pernix-guard.test.mjs`** (runs `sh src/pernix/hooks/bin/no-hand-edits.sh` with canonical stdin):
- `file edits: segment rule` table (R5.2-R5.4): every R5.4 path, plus deny-reason shape (one line, <= 300 chars, names path and the three commands), 400-char path cut.
- `file edits: relative paths` (R5.5): relative + cwd, relative + empty cwd.
- `other tools and bad args pass` (R5.6): `Read`, `Grep`, `Edit` with numeric `file_path`, missing `args`.
- `bash rule` table (R5.7.1-R5.7.5, R5.8): every R5.8 case, plus `cat .pernix/a | wc -l` allow, `cat .pernix/a > out` deny, `cat .pernix/a 2>/dev/null` deny, `cat <(ls .pernix)` deny, `` cat `ls .pernix` `` deny, `ls .pernix; rm .pernix/a` deny, `eval cat .pernix/a` deny, `ls .pernix | xargs cat` deny, `cat '.pernix/a` (unbalanced) deny, `cat .pernix/a \` deny, `PERNIX_AGENT=c PERNIX_MODEL=m pernix item show it_0123456789` allow, `"$PERNIX_BIN" doc upload ... .pernix/x` allow, `pernix item show x > .pernix/y` deny (redirect target), `pernix item show x > /tmp/y` allow (step 2 before 3), `git -C .pernix log` allow, `git --no-pager -C .pernix log` deny, `grep '>' .pernix/a` allow (quoted `>` is no redirect), `cat .PERNIX/a` allow and `rm .PERNIX/a` deny. Each row asserts decision and, on deny, the R5.7.5 reason.
- `guard under 50 ms` (NFR): median of 20 runs printed, asserted < 200 ms (debug slack on slow hosts), figure recorded in closeout.

**`tests/unit/pernix-guard-adapters.test.mjs`** (uses the committed `pernix/` adapters, copied to scratch for crash variants):
- `claude adapter denies guarded edits and bash` / `claude adapter passes unguarded calls` (R6.2-R6.4): `sh pernix/hooks/wrap-claude.sh no-hand-edits` with `{tool_name, tool_input, cwd}` for `Edit`, `Write`, `MultiEdit`, `Bash`; deny -> `permissionDecision:"deny"` with reason.
- `opencode adapter ...` same pair: import scratch copy of `pernix/opencode/plugin.ts` (`STRIP_TYPES_OK` skip rule as in `adapters.test.mjs`), `execute.before` with `edit`, `write`, `shell`; deny = rejects with reason.
- `agy adapter ...` same pair: `pernix/agy/hooks/wrap-agy.sh PreToolUse no-hand-edits` with `tests/fixtures/agy/pre-tool-{edit-file,write-file,run-command}.json` overridden (`Path`, `CommandLine`, `workspacePaths`).
- `wiring present in all three trees` (R6.1): `hooks.json` matcher, `plugin.ts` `HOOKS` entry, agy groups for `edit_file`, `write_file`, `run_command`.
- `<adapter> guard crash fails open with one stderr line` and `<adapter> guard timeout fails open with one stderr line` for `claude`, `opencode`, `agy` (R6.5; Claude timeout row = invalid output per DD8): stdout has no deny / promise resolves, stderr split on LF has exactly one non-empty line.

**`tests/unit/pernix-review.test.mjs`:**
- `copies hash to developer-common 1.1.0 after reverting deviations` (R8.1, R8.2): table C3.
- `emitted with briefs and formats on all harnesses` (R8.3).
- `no assisted-review skill in the pernix tree` (R8.4).

**R7 (in `pernix-guard-adapters.test.mjs`):** `bootstrap sources unchanged` (R7.1: C5 hashes, first two `hooks.src.yaml` entries equal `bootstrap`/`startup-context` and `pernix-bin`/`environment-export`); `one startup-context hook` (R7.3). R7.2 = existing `tests/integration/bootstrap.test.mjs` in the gate.

**R10:** R10.1-R10.3 by construction plus existing `tests/unit/test-env-isolation.test.mjs` and `crates/pernix-svc/tests/tripwire.rs` in the gate; R10.4 gate below; R10.5 closeout.

### Integration Testing
- Existing `tests/unit/adapters.test.mjs`, `agy-adapter.test.mjs`, `golden.test.mjs` (fixture regenerated, DD7), `build.test.mjs`, `tests/integration/install.test.mjs`, `tests/integration/bootstrap.test.mjs` stay green.

### Gate (R10.4, each under `timeout`)
```sh
unset CLAUDE_CONFIG_DIR
unset ORCA_TERMINAL_HANDLE
unset ORCA_PANE_KEY
unset ORCA_WORKTREE_ID
timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs
timeout 60 sh -c 'for f in src/pernix/hooks/bin/*.sh pernix/hooks/*.sh pernix/agy/hooks/*.sh; do sh -n "$f" || exit 1; done'
timeout 60 node scripts/build.mjs --check
timeout 900 caffeinate -i -s cargo test -p pernix-svc --test tripwire --locked
```
(The worker also unsets every other `ORCA_*` it finds with explicit `unset` lines.)

### End-to-End Testing
- None automated: live harnesses forbidden. Manual cases for the human only, never run by an agent: MT-GUARD-1 Claude session refuses `Write` to `<repo>/.pernix/x`; MT-GUARD-2 OpenCode same; MT-GUARD-3 agy same; MT-SKILL-1 doorbell mail -> agent runs `pernix watch --drain`.

### Closeout (R10.5)
`closeout.md`: requirement-to-test table from this section; deviations (DD7: `scripts/lib/hooks.mjs` and `tests/fixtures/golden/expected/opencode/plugin.ts` are outside the M1 file list `src/pernix/`, `pernix/`, `tests/unit/`; any test renamed); seat-belt statement; R4.4 exemptions (expected none); guard timing; follow-ups: FU1 'my open items' SessionStart hook needs `pernix item list --mine` (CLI change); FU2 Claude adapter has no own guard timeout (relies on Claude Code's).

## Open questions

1. [x] **Q1. OpenCode generator change (DD7).** **Ruled 2026-11-28 (foreman): O1**: `runCapture` timeout 25 s default with env override, one `console.error` line on crash or timeout, regenerate `pernix/opencode/plugin.ts` and the golden fixture, diff limited to that, recorded as a deviation from the M1 file list. R6.5 needs one stderr line on a crashed guard and a bound on a hung guard; the OpenCode adapter has neither, so `scripts/lib/hooks.mjs` changes and the golden fixture `tests/fixtures/golden/expected/opencode/plugin.ts` is regenerated (R6.1 allows it when design shows the need). Options: (O1) change as DD7 with a 25 s default; (O2) crash line only, no timeout, record the hang as a limit; (O3) no generator change, record both as limits and drop the OpenCode rows of R6.5 (requirement deviation). **Rec: O1.** Only way R6.5 holds on OpenCode; ~15 generated lines.

## Links

- Related specs: `docs/specs/2026-11-26-release-bootstrap` (hooks, NG6), `docs/specs/2026-11-27-watch-doorbell` (doorbell text, `--drain`, L1, L4), `docs/specs/2026-11-22-cli` (forms, claim, R15 exit codes), `docs/specs/2026-11-26-assignee-start` (Q10 env prefix).
- Inputs: foreman proposal.md §4 row M1, architecture.md §12-13, foreman plan.md P74 and P41 rulings.
