# Pernix plugin: agent-facing parts

What an agent gets from the `pernix` plugin besides the binary: the `pernix` skill that teaches the CLI, the `pernix-foreman` agent and `pernix-coordinator` skill that run Pernix items on the board, the `pernix-review` skill for Code Review, and the `no-hand-edits` guard that refuses hand edits under `.pernix/`. The session bootstrap hooks are unchanged. One source tree under `src/pernix/` is emitted by `node scripts/build.mjs` to the Claude (`pernix/`), OpenCode (`pernix/opencode/`) and agy (`pernix/agy/`) trees. The emitted files are never edited by hand.

Spec: [2026-11-28-plugin-skill](../specs/2026-11-28-plugin-skill/requirements.md), shipped state in its [closeout](../specs/2026-11-28-plugin-skill/closeout.md).
Manuals: [2026-11-28-manuals-on-board](../specs/2026-11-28-manuals-on-board/requirements.md), shipped state in its [closeout](../specs/2026-11-28-manuals-on-board/closeout.md). Project store reads: [2026-11-29-manuals-project-store](../specs/2026-11-29-manuals-project-store/requirements.md), [closeout](../specs/2026-11-29-manuals-project-store/closeout.md). Plugin version `0.0.5`.

## Components

| Component | Where | Role |
|---|---|---|
| `pernix` skill | `src/pernix/skills/pernix/SKILL.src.md` | One body for all harnesses, no overrides, model-invocable, no `allowed-tools`, at most 16384 B. Sections Reach, Claim, Items, Spike, Docs, Threads, Project, Role agents, Gates, Doorbell, Messages, Experts, Exit codes, Never. Experts only points to the reference file `experts.md` beside it ([experts](experts.md)). Project holds every generic project-store fact: read forms, roles, empty view, exit 16 and 18. Items holds the create and retype Auto value refusals and the size, category and priority flags with their refusals; exit 4 means upgrade `pernix` and `pernixd` together. Items also names `item wait` and `doc decide` in one line for the coordinator, "Exit 10 names the reason" ([quiet items](quiet-items.md)); what to do on a `nudge` line stands in the coordinator and foreman manuals only. The doorbell text is byte-equal to `pernix watch --help`. No Monitor and no background watch: every `pernix watch` uses `--drain` or `--help`. |
| Skill tests | `tests/unit/pernix-skill.test.mjs` | Read the CLI sources as text only. Every command is a form in `crates/pernix-cli/src/forms.rs`, every flag a declared clap long flag, the exit table matches `crates/pernix-cli/src/exit.rs`, and each enum placeholder lists the serde values of its clap type in `crates/pernix-model/src/`. |
| `pernix-foreman` agent | `src/pernix/agents/pernix-foreman.src.md` | The human's single contact across items, started as a primary agent (never delegated to). One body for all harnesses, no overrides. Loads `pernix` first. Wakes on Orca mail and the pernixd doorbell only (`orca orchestration check --full --json`, `pernix watch --drain`); nothing runs between wakes, no Monitor. Starts items with `pernix item start`, approves Auto Approve docs, gives PR verdicts, answers C's questions (reply plus `FOREMAN: answer <msg_id> re: <question subject>` mail). Board state lives in items; its only file is `.pernix-foreman/foreman.md` (run id only). Reads charter, rulings and context from the project store on demand, records rulings with `pernix project ruling add` and context with `pernix project context add|rm`, copies legacy `foreman.md` rulings once without editing the file. Creates items with a size and a category, sets a priority on the human's words, and starts Planned items in board order ([store](store.md#priority-size-and-category)). Handles the human's messages from the web app with `pernix message list|show|ask|finish` ([watch doorbell](watch-doorbell.md#message-events)), at start, at every resume and on their watch lines. Cap 31482 B, reason beside the test `each manual file at most 24000 bytes`. |
| `pernix-coordinator` skill | `src/pernix/skills/pernix-coordinator/SKILL.src.md`, `resume.md` | Manual for C, the assignee of one Spec or Task item (a Spike has no coordinator: its assignee gets a plain prompt). Model- and user-invocable, triggered by a start prompt line starting `You are the coordinator (assignee) of Pernix`. Same wake rules as the foreman. Records a wait (`pernix item wait`) before a turn ends on a question to the foreman or on a job outside the PR, answers `doc` `| decide:` lines, and acts on `nudge` lines. Spec: starts one author per doc, open until that doc is approved ([spec-engine](spec-engine.md#docs-and-qa)), then `pernix spec materialize`, workers and closeout. Task: one worker, then closeout from step 3; asks the foreman with `orca orchestration ask`. Reads project rulings and charter at start and before each review; writes nothing to the project store. Finds its Run by objective `pernix <id>` (`run-current`, then `run-list`). `resume.md` is read only after compaction, restart, reboot or lost mail. OpenCode and agy emits drop `user-invocable`. |
| Manuals tests | `tests/unit/pernix-manuals.test.mjs`, `tests/helpers/cli-forms.mjs` | Read the emitted manuals and CLI sources as text. Every `pernix` command is a CLI form, every flag declared, every exit code in its `exit.rs` family (`exitFamily`), every required argument present (`formArgs`, `checkArgs`, a text parse of `cli.rs`), every `orca`/`gh` subcommand allowlisted. Pin wake order, watch-line rules, the merge-permission line (`MERGE_LINE`) and sizes. Live wakes are covered by human-only checklists `docs/test-cases/product/MT-MAN-{1-claude,2-opencode,3-agy}.md`. |
| `pernix-review` skill | `src/pernix/skills/pernix-review/` | Copy of developer-common 1.1.0 `assisted-review`, renamed so the OpenCode install does not collide with `developer-common`. Each `SKILL*.src.md` carries one added line, `Origin: developer-common 1.1.0 assisted-review, copied into Pernix as pernix-review.` `tests/unit/pernix-review.test.mjs` reverts the rename and that line and checks the sha256 of all five files against the pins in design.md C3. |
| Bootstrap hooks | `src/pernix/hooks/bin/bootstrap.sh`, `src/pernix/hooks/bin/pernix-bin.sh`, `src/pernix/bin/` | Unchanged. `bootstrap sources unchanged` pins their sha256. Still the only startup-context hook. |
| Guard | `src/pernix/hooks/bin/no-hand-edits.sh` | Hook id `no-hand-edits`, intent `pre-tool-guard`, matcher `Edit\|Write\|MultiEdit\|Bash`. One `jq` program on canonical stdin. Prints `{"decision":"deny","reason":...}` or nothing, exits 0. Tests in `tests/unit/pernix-guard.test.mjs`. |
| Adapters | `pernix/hooks/wrap-claude.sh`, `pernix/opencode/plugin.ts`, `pernix/agy/hooks/wrap-agy.sh` | Map each harness's payload to the canonical guard input and the guard's answer back to a native deny. Generated by `scripts/lib/hooks.mjs`. Tests in `tests/unit/pernix-guard-adapters.test.mjs`. |

## Guard

### File edits

`Edit`, `Write` and `MultiEdit` (and their OpenCode and agy aliases) take `file_path`. The guard turns `\` into `/`, makes a relative path absolute against `cwd`, splits on `/`, drops empty and `.` segments and lets `..` pop the previous one. The call is denied when any segment equals `.pernix`, case-insensitive. The filesystem is not read, so symlinks are not resolved. Other tools and bad arguments pass.

### Bash

The guard lexes the command in `jq` (normal, single-quote and double-quote states) into stages, words, redirect targets and the flags `bad` (unparseable), `redir` and `sub` (substitution or subshell). The steps run in this order and the first that decides wins:

1. No word names a `.pernix` segment: pass. Words split on `/`, `\`, whitespace, quotes, `=`, `{`, `}` and `,`, so `"$(cat .pernix/a)"`, `--opt=.pernix/a` and the brace expansions `{.pernix,}` and `.pernix{,}` name one. Unparseable text is matched as raw text instead.
2. A redirect target names `.pernix`: deny, for every command, `pernix` included. A substitution or subshell anywhere: deny. Both are checked before the exemption. Then, when every stage's command word is `pernix`, `pernixd`, `$PERNIX_BIN`, `${PERNIX_BIN}` or a path ending in `/pernix` or `/pernixd`: pass. So `pernix item show x > /tmp/y` passes and `pernix doc upload it_x requirements "$(cat .pernix/a)"` is denied.
3. A redirect, `eval`, `xargs` or unparseable text: deny.
4. Every stage's command word is on the read-only allowlist (`cat`, `head`, `tail`, `ls`, `wc`, `grep`, `rg`, `git log|show|diff|status|blame`, also `git -C <p> <sub>`): pass. Otherwise deny. Words starting with `--output` or `--pre` are not allowlisted (`rg --pre`, `git diff --output`), and neither is a stage that starts with a `NAME=value` prefix.

The deny reason names `.pernix/`, the allowlist and `pernix` commands.

### Seat belt

The guard is a seat belt, not a security boundary. A path built at run time passes: a variable set by another command, a glob such as `rm .pern*/a`, or ANSI-C quoting such as `rm $'.pernix/a'`. The skill's `## Never` section says the same.

## Adapter wiring and fail-open

| Harness | Wiring | Crash | Timeout |
|---|---|---|---|
| Claude | `PreToolUse` group, matcher `Edit\|Write\|MultiEdit\|Bash` in `pernix/hooks/hooks.json` | one `fail_open` stderr line on a non-zero exit or invalid output | none in the adapter; Claude Code's own hook timeout (FU2) |
| OpenCode | `GUARDS` entry matching `edit`, `write`, `shell` in `pernix/opencode/plugin.ts` | one `console.error` line, `exited <code>; failing open` | `GUARD_TIMEOUT_MS`: `MULTI_HARNESS_OPENCODE_GUARD_TIMEOUT_MS` when a positive integer up to 2147483647 (the `setTimeout` maximum). A larger value is ignored and the default 25000 is used, as is any non-integer. Kills the child and logs `timed out after <n> ms; failing open` |
| agy | `PreToolUse` groups `edit_file`, `write_file`, `run_command`, before the `pernix-bin` group | one `fail_open` line, `hook exited <rc>` | `MULTI_HARNESS_AGY_HOOK_TIMEOUT`, default 25 s |

On a crash, a timeout or bad output every adapter lets the tool call run and writes exactly one stderr line. A missing `jq` is a crash (exit 127).

## Follow-ups

- FU1. A "my open items" SessionStart hook needs a CLI change: `pernix item list --mine`.
- FU2. The Claude adapter has no guard timeout of its own. One needs a generator change in `wrap-claude.sh`.

## Limits

The guard is a seat belt. These pass or are not covered:

- A path built at run time: a variable set by another command, a glob such as `rm .pern*/a`, or ANSI-C quoting such as `rm $'.pernix/a'`.
- Brace expansion is caught only when `.pernix` stands whole between brace, comma or other separator characters. A segment split across braces, such as `.per{nix,}`, passes.
- Symlinks are not resolved.
- OpenCode and agy edit tools outside the adapters' alias tables, for example a patch tool, are not guarded.
- Every adapter fails open on a guard crash, timeout or bad output.
- The Claude adapter has no timeout of its own (FU2).
- `ADAPTER_SCRIPT_TIMEOUT_S` (25 s, `scripts/lib/hooks.mjs`) bounds every adapter-run hook script: the OpenCode guard default and every agy hook. `agy script limit at least 2 s below the handler timeout` asserts it stays at least 2 s below agy's 30 s handler timeout.
