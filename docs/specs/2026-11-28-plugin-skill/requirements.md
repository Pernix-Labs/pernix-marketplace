---
status: approved
createdAt: 2026-11-28T07:47:37Z
updatedAt: 2026-11-28T07:58:57Z
approvedAt: 2026-11-28T07:52:21Z
---

# Requirements: plugin-skill

**Spec ID:** 2026-11-28-plugin-skill
**Author:** architect worker, task_b1335892c023

## Introduction

Breakdown row M1 (`plugin-hooks-skill`) of foreman proposal.md §4. Builds the agent-facing parts of the `pernix` plugin in `src/pernix/`, emitted to `pernix/` by `scripts/build.mjs` for Claude, OpenCode and agy:

1. `pernix` skill: how an agent uses the `pernix` CLI (reach, claim, items, docs, threads, gates, doorbell).
2. Hooks: session bootstrap (already shipped by release-bootstrap, kept) and a new pre-tool guard that refuses hand edits under `.pernix/` (file-edit tools and Bash).
3. `pernix-review` skill: copy of `developer-common` 1.1.0 `assisted-review` (proposal Q14 (a), renamed by Q2 ruling).
4. Unit tests under `tests/unit/`.

CHANGE vs proposal (human ruling 2026-11-27, binding): no arm-watch reminder hook; no text anywhere tells an agent to start, mount or re-arm a `Monitor` or a long-running watch. Human: "I am keep on moving away from requiring the agent to mount a `Monitor`. Not all agents support it and it has a timeout before which it needs to be re-armed." Agents wake on the daemon's doorbell (one Orca mail per watcher key) and run `pernix watch --drain`. Codex is unsupported for doorbells (watch-doorbell NG6, L1): the skill says so, no workaround.

Builds on main `f99a8db`. Contracts used, all merged: cli (commands, claim, exit codes, `--json`), watch and watch-doorbell (`--drain`, doorbell text, exit codes, limits L1-L12), release-bootstrap (hooks `bootstrap`, `pernix-bin`, `PERNIX_BIN`; its NG6 assigns the guard and skill to M1), assignee-start Q10 (`PERNIX_AGENT`/`PERNIX_MODEL` prefix), store (daemon is sole writer of the `pernix` branch, P41 ruling D1).

Interpretation (reviewer may strike): "gates" covers doc approvals and the stage records an agent writes (`review record`, `qa *`, `pr *`), because Code Review needs `pernix-review` + `pernix review record` together (K5).

## Alignment with Product Vision

- K1: agents use the board through the same CLI as the UI. The skill is how they learn it.
- K5: Code Review = `assisted-review` procedure by an independent agent. Copy ships in the one plugin as `pernix-review`.
- K14, K15: CLI parity, watch without terminal send. Doorbell + drain replaces Monitor (ruling).
- P41 ruling D1 / store: agents never hand-edit the `pernix` branch. The guard enforces it at the tool layer.
- Charter end goal: one plugin houses the workflow. M2 manuals build on this skill.

## Goals

- **G1.** `pernix` skill emitted for Claude, OpenCode and agy, covering reach, claim, items, docs, threads, gates, doorbell; every command and flag it names exists in the CLI (R1, R2, R3).
- **G2.** No emitted file of the `pernix` plugin tells an agent to use a `Monitor`, a background watch or a re-arm; no arm-watch hook exists (R4).
- **G3.** A pre-tool guard on all three harnesses refuses file-edit tool calls whose target lies under a `.pernix` directory, and Bash commands naming a `.pernix` path unless read-only, with a reason naming the `pernix` command family (R5, R6). Seat belt, not a security boundary.
- **G4.** Bootstrap hooks unchanged and green; the skill uses `PERNIX_BIN` (R7).
- **G5.** `pernix-review` (copy of `assisted-review`) emitted for all three harnesses, provenance pinned (R8).
- **G6.** Unit tests cover every criterion with fakes only, scratch HOME, no live binaries; `node scripts/build.mjs --check` green (R9, R10).

## Non-goals

- **NG1.** Coordinator and foreman manuals on `pernix` verbs. M2.
- **NG2.** Cutover, migrate run, plan.md/registry.md retirement, release tag. M3.
- **NG3.** Any change under `crates/`, `Cargo.*`, `xtask/`, `web/`. Not this row. A skill need that requires a CLI change stops the spec and asks.
- **NG4.** Arm-watch reminder hook, `Monitor` use, OpenCode `monitor` tool declaration. Removed by ruling 2026-11-27.
- **NG5.** Codex doorbell support or workaround. watch-doorbell NG6, L1.
- **NG6.** SessionStart "my open items" context (architecture §12 `inject-in-progress-specs` replacement). The CLI has no `--mine`/`--open` filter on `item list`; needs a CLI change (NG3). Accepted by foreman ruling 2026-11-28; listed as a closeout follow-up with the CLI change it needs (`item list --mine`) (R10.5).
- **NG7.** PreCompact pointer hook (`keep-spec-pointers` replacement), context-pressure hooks, comment-verbosity hooks. Not in row M1.
- **NG8.** Changes to the `spec-workflow-orca` plugin or any other marketplace. Out of repo.
- **NG9.** Bootstrap behaviour changes (opt-out switch `PERNIX_BOOTSTRAP=off`, PATH edits). release-bootstrap owns it; candidate in foreman plan.md.
- **NG10.** Foreman-only verbs in the skill (`item start` execution of start requests, `spec materialize`, `worker dispose`, `migrate`). M2.

## Definitions

- **Skill tree.** Emitted files of one skill: `pernix/skills/<name>/`, `pernix/opencode/skills/<name>/`, `pernix/agy/skills/<name>/`.
- **Plugin tree.** Everything `scripts/build.mjs` emits under `pernix/`.
- **Guarded path.** An absolute path, after `\` -> `/`, lexical removal of `.` and `..` segments, and resolution of a relative path against the canonical `cwd`, that has at least one segment equal to `.pernix` (ASCII case-insensitive). Covers `<repo>/.pernix/` (item worktree) and `~/.pernix/` (data dir).
- **File-edit call.** A canonical `pre-tool-guard` stdin with `tool` in `Edit`, `Write`, `MultiEdit` (adapters map OpenCode `edit`/`write` and agy `edit_file`/`write_file` to these).
- **Bash call.** A canonical `pre-tool-guard` stdin with `tool` = `Bash` and string `args.command` (adapters map the OpenCode shell tool, `shell` in `TOOL_ALIASES`, and agy `run_command` with `CommandLine` to this).
- **Stage.** One simple command of a Bash call's text, split at `|`, `||`, `&&`, `;`, `&` and newline. Its command word is the first word after leading `NAME=value` assignments.
- **Names a `.pernix` segment.** Some word of the command text (for a `NAME=value` word, its value), after quote removal, split at `/` and `\`, has a part equal to `.pernix` (ASCII case-insensitive). `$VAR` and glob characters stay as written.
- **CLI form.** A `words` entry of `FORMS` in `crates/pernix-cli/src/forms.rs`.
- **Doorbell text.** Subject and body literals in `crates/pernix-cli/src/watch.rs` `HELP` (watch-doorbell design "Doorbell text").

## Requirements

### Requirement 1: `pernix` skill exists on all harnesses

**User Story:** As an agent on Claude, OpenCode or agy, I want a `pernix` skill, so that I know how to work the board without reading the CLI source.

#### Acceptance Criteria

1. WHEN `node scripts/build.mjs` runs THEN it SHALL emit a `pernix` skill tree for `claude`, `opencode` and `agy` from `src/pernix/skills/pernix/SKILL.src.md` (plus body-only overrides only where a harness needs different text).
2. WHEN `node scripts/build.mjs --check` runs on the committed tree THEN it SHALL exit 0.
3. The skill `description` SHALL name its triggers: an Orca message from `pernix`, an item id `it_` + 10 hex, or a board task (item, doc, thread, approval, review, QA, PR). Length 1-1024 chars (existing validator).
4. The skill SHALL be model-invocable (no `disable-model-invocation: true`).
5. Each emitted `SKILL.md` SHALL be at most 16 384 bytes.

### Requirement 2: Skill content

**User Story:** As an agent, I want one page that tells me each step and the exact command, so that I act on the board correctly first time.

#### Acceptance Criteria

1. The skill body SHALL hold one `##` section per topic, in this order: Reach, Claim, Items, Docs, Threads, Gates, Doorbell, Exit codes, Never.
2. Reach SHALL say: call `pernix`, or `"$PERNIX_BIN"` when `pernix` is not on PATH; `pernix daemon status` checks the daemon; on exit 3 (daemon unavailable) run `pernix daemon start` once, then report to the coordinator or human; the session bootstrap installs or upgrades the binary and service.
3. Claim SHALL say: inside an Orca terminal the CLI sends the claim from `ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY`, `ORCA_WORKTREE_ID` by itself; an agent SHALL never set, change or unset those variables; when its start prompt gives `PERNIX_AGENT` and `PERNIX_MODEL`, prefix every `pernix` call with them; exit 13 (not verified) means stop and report, never retry as another identity.
4. Items SHALL cover `item list`, `item show`, `item create`, `item edit`, `item move`, `item dep add|rm`, `item attach`, `item notes`, with `--json` for parsing.
5. Docs SHALL cover `doc upload`, `doc submit`, `item notes` for change requests, and say Spec docs (`requirements`, `design`, `tasks`) are edited as local files and uploaded, never by editing `.pernix/`.
6. Threads SHALL cover `thread open`, `thread reply`, `thread resolve`, `thread reopen`, `thread read`, `--needs-reply`, `--cite`, `--body-file`; a new comment opens a thread, a follow-up replies inside it (K13).
7. Gates SHALL say: a doc outside the item's Auto Approve set waits for the human; an agent SHALL NOT approve it unless the human approved verbally, then `doc approve --via verbal --quote "<verbatim>"`; `--via auto-approve` only for a doc in the Auto Approve set and only by the foreman; an agent never approves, reviews or QAs work it implemented (K5, K6); stage records via `review record`, `qa cases`, `qa case-review`, `qa run`, `qa waive`, `pr ci`, `pr verdict`; Code Review runs the `pernix-review` skill then `review record`.
8. Doorbell SHALL say: an Orca message from `pernix` with the doorbell subject means run `pernix watch --drain`; drain prints missed lines, acks, prints `pernix: caught up`, exits 0; lines with the same `<item> <key>/<group>` are repeats to drop; OpenCode and agy take the wake at turn end (L4); subscriptions come from auto-watch or `pernix watch --item <id> --drain`.
9. Doorbell SHALL state that Codex is not supported for doorbells (its sandbox blocks `orca`), with no workaround.
10. The doorbell subject and body the skill quotes SHALL equal the Doorbell text byte for byte.
11. Exit codes SHALL list at least 0, 2, 3, 4, 12, 13, 15 with the meanings in `crates/pernix-cli/src/watch.rs` `HELP` and cli R15.
12. Never SHALL list: hand edits under `.pernix/` (use `pernix`), git commands in `.pernix/`, setting claim env, approving own work, starting a `Monitor` or background watch.

### Requirement 3: Skill names only real commands and flags

**User Story:** As a maintainer, I want the skill checked against the CLI, so that a CLI rename breaks a test instead of an agent.

#### Acceptance Criteria

1. WHEN tests run THEN every `pernix <words...>` command in a code span or code block of the `pernix` skill SHALL match a CLI form (longest word prefix).
2. WHEN tests run THEN every `--<flag>` on such a command SHALL be a long flag declared in `crates/pernix-cli/src/cli.rs` or `crates/pernix-cli/src/watch.rs` `HELP`. Limit: checked against the set of all declared long flags, not per command.
3. The test SHALL read those files as text only; it SHALL NOT build or run `pernix`.

### Requirement 4: No Monitor, no re-arm

**User Story:** As the human, I want no agent told to mount a Monitor or re-arm a watch, so that agents without a Monitor tool work and nothing times out.

#### Acceptance Criteria

1. WHEN tests run THEN no file in the plugin tree emitted from `src/pernix/skills/pernix/` or `src/pernix/hooks/` SHALL contain (case-insensitive) `Monitor`, `re-arm`, `rearm`, `arm a watch`, `arm the watch`, `run_in_background`, or `persistent: true`, except one line of the skill's `## Never` section that forbids a `Monitor` (R2.12).
2. WHEN tests run THEN every `pernix watch` occurrence in the `pernix` skill SHALL carry `--drain` or `--help` in the same command.
3. `src/pernix/plugin.src.json` SHALL NOT declare the OpenCode `monitor` tool, and `src/pernix/hooks/hooks.src.yaml` SHALL declare no hook whose output mentions a watch.
4. The copied `pernix-review` files are exempt from R4.1 only if they contain a listed word; the closeout SHALL list each exemption (expected: none).

### Requirement 5: Guard refuses hand edits under `.pernix/`

**User Story:** As the human, I want agents stopped before they edit item files by hand, so that the daemon stays the only writer (store, P41 D1).

#### Acceptance Criteria

1. `src/pernix/hooks/hooks.src.yaml` SHALL declare a `pre-tool-guard` hook with matcher `Edit|Write|MultiEdit|Bash`, script `src/pernix/hooks/bin/<id>.sh` (POSIX sh, `jq` only).
2. WHEN a file-edit call targets a guarded path THEN the guard SHALL print `{"decision":"deny","reason":<r>}` where `<r>` is one line, at most 300 chars, names the target path and says to use `pernix` commands (`pernix doc upload`, `pernix item edit`, `pernix thread reply`).
3. WHEN a file-edit call targets a path that is not guarded THEN the guard SHALL print nothing and exit 0.
4. Segment rule: `.pernix-notes/x`, `x.pernix/y`, `pernix/x` SHALL NOT be guarded; `.pernix/x`, `.Pernix/x`, `a\.pernix\b` SHALL be guarded; `/r/.pernix/../src/a` SHALL NOT be guarded; `/r/src/../.pernix/a` SHALL be guarded.
5. IF `file_path` is relative THEN it SHALL resolve against canonical `cwd`; IF `cwd` is empty and the path is relative THEN the segment rule SHALL apply to the path as given.
6. IF the call is not a file-edit call or has no string `file_path` THEN the guard SHALL print nothing and exit 0.
7. Bash rule (Q1 O2), applied to every Bash call in this order:
   1. IF the command text names no `.pernix` segment THEN the guard SHALL print nothing and exit 0.
   2. IF any redirect target (the word after a redirect operator) names a `.pernix` segment THEN the guard SHALL deny, for every command, `pernix` and `pernixd` included. Otherwise, IF every stage's command word is `pernix` or `pernixd` (bare, a path ending in `/pernix` or `/pernixd`, or `"$PERNIX_BIN"`) THEN the guard SHALL print nothing and exit 0. `pernix` and `pernixd` commands are never denied; a redirect into `.pernix/` is (foreman ruling 2026-11-28).
   3. IF the text holds any redirect (`>`, `>>`, `<`, `<<`, `>&`, `&>`, `N>`), subshell or substitution (`(`, `$(`, backtick, `<(`, `>(`), `eval`, `xargs`, or cannot be split into words (unbalanced quote, trailing `\`) THEN the guard SHALL deny.
   4. WHEN every stage's command word is on the allowlist THEN the guard SHALL print nothing and exit 0; otherwise it SHALL deny. Allowlist: `cat`, `head`, `tail`, `ls`, `wc`, `grep`, `rg`, and `git` (optionally `-C <path>`) with subcommand `log`, `show`, `diff`, `status` or `blame`.
   5. A Bash deny SHALL print `{"decision":"deny","reason":<r>}` with `<r>` one line, at most 300 chars, saying writes under `.pernix/` go through `pernix` commands.
8. The Bash rule SHALL be tested table-driven, one row per case with expected allow or deny, covering at least: single- and double-quoted `.pernix` paths (`cat '.pernix/a'` allow, `rm ".pernix/a"` deny); `cd .pernix && cat x` and `cd .pernix && rm x` (deny: `cd` is not on the allowlist); `git -C .pernix status` allow, `git -C .pernix commit -m x` deny; env-var forms (`cat "$HOME/.pernix/a"` allow, `rm -rf "$tmp/.pernix"` deny, `P=.pernix; rm $P/a` deny); glob forms (`ls .pernix/*` allow, `rm .pernix/*` deny, `rm .pern*/a` allow: names no segment); every R5.7.3 construct (deny); `pernix doc upload it_0123456789 requirements .pernix/x` and `pernixd --version` with a `.pernix` word (allow); `pernix item show x > .pernix/y` (deny); `pernix item show x > /tmp/y` (allow); a command with no `.pernix` word (allow); `.pernix-notes/x` (allow).
9. The skill's `## Never` section and the closeout SHALL state plainly that the guard is a seat belt, not a security boundary: a path built at run time (for example from a variable set by another command, or a glob) passes.
10. Limit (record): symlinks are not resolved; OpenCode or agy edit tools outside the adapters' alias tables (e.g. a patch tool) are not guarded; adapters fail open (R6.5).

### Requirement 6: Guard on all three harnesses

**User Story:** As an agent on any supported harness, I get the same refusal.

#### Acceptance Criteria

1. WHEN the build runs THEN the guard SHALL be wired in `pernix/hooks/hooks.json` (PreToolUse), `pernix/opencode/plugin.ts`, and `pernix/agy/hooks.json` by the existing generators, with no generator change unless design shows one is needed.
2. WHEN a recorded-shape fake payload for each harness (Claude `Edit`/`Write`/`MultiEdit`, OpenCode `edit`/`write`, agy `edit_file`/`write_file`) targets a guarded path and is fed through that harness's generated adapter THEN the harness-native output SHALL be a deny carrying the R5.2 reason.
3. WHEN the same payloads target an unguarded path THEN each adapter SHALL produce no decision.
4. WHEN a Bash call fake payload for each harness (Claude `Bash`, the OpenCode shell tool the adapter maps to `Bash`, agy `run_command`) carries a command R5.7 denies THEN each adapter's harness-native output SHALL be a deny carrying the R5.7.5 reason; WHEN it carries a command R5.7 allows THEN each adapter SHALL produce no decision.
5. Per adapter (Claude, OpenCode, agy) one test SHALL run the generated adapter with a guard script that crashes (non-zero exit) and one that times out or, where the adapter has no timeout, never returns valid output; in each case the tool call SHALL NOT be blocked (no deny decision) and the adapter SHALL write exactly one stderr line. Design.md states each adapter's timeout source.

### Requirement 7: Session bootstrap kept

**User Story:** As an agent, I want the CLI and daemon reachable at session start without doing anything.

#### Acceptance Criteria

1. Hook declarations `bootstrap` (startup-context) and `pernix-bin` (environment-export), their scripts and `src/pernix/bin/` SHALL stay byte-identical to main `f99a8db`; generated wiring (`hooks.json`, `wrap-claude.sh`, `plugin.ts`, agy hooks) SHALL change only by the R5 guard addition (file-edit and Bash matchers).
2. WHEN the gate runs THEN `tests/integration/bootstrap.test.mjs` SHALL pass unchanged.
3. No new `startup-context` hook SHALL be added (NG4, NG6).

### Requirement 8: `pernix-review` (copy of `assisted-review`)

**User Story:** As a Code Review agent, I want the `assisted-review` procedure in the Pernix plugin, so that K5 works without the old marketplace (Q14 (a)).

#### Acceptance Criteria

1. `src/pernix/skills/pernix-review/` SHALL hold `SKILL.src.md`, `SKILL.opencode.src.md`, `SKILL.agy.src.md`, `briefs.md`, `formats.md` copied from `developer-common` 1.1.0 `assisted-review`, byte-identical except two listed deviations: the frontmatter `name` field (`pernix-review`) and one header line in each `SKILL*.src.md` body naming the origin (`developer-common` 1.1.0 `assisted-review`).
2. Design.md SHALL record the source plugin, version and sha256 of each source file; a unit test SHALL assert that each committed copy, with the two deviations reverted, hashes to the recorded source value.
3. WHEN the build runs THEN the skill SHALL be emitted for all three harnesses with `briefs.md` and `formats.md` beside each `SKILL.md`.
4. The skill name SHALL be `pernix-review` (Q2 O2), so `scripts/install.sh` reports no name collision with `developer-common`'s `assisted-review`.

### Requirement 9: Version

#### Acceptance Criteria

1. `src/pernix/VERSION` SHALL be bumped one patch above main's `0.0.2`, so installed plugins pick up the new tree; emitted manifests follow via the build.

### Requirement 10: Tests and safety

**User Story:** As the human, I want proof with no risk to my machine.

#### Acceptance Criteria

1. Tests SHALL live in `tests/unit/*.test.mjs` (node:test, zero dependencies), use `tests/helpers/isolated-env.mjs` scratch HOME, and scrub `CLAUDE_CONFIG_DIR` and `ORCA_*`.
2. No test, gate or evidence step SHALL run the real `orca`, `gh`, `claude`, `agy`, `opencode` or `pernix` binaries, open a network connection, touch `~/.pernix`, `~/.claude`, real plugin dirs, real repos or any service manager.
3. `tests/unit/test-env-isolation.test.mjs` and `crates/pernix-svc/tests/tripwire.rs` SHALL stay green.
4. Gate (each step under a hard timeout): `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`; `sh -n` on every hook script; `node scripts/build.mjs --check`; `cargo test -p pernix-svc --test tripwire --locked`.
5. The closeout SHALL hold a requirement-to-test table (every criterion -> test name and file, or why none), an explicit deviation list, the seat-belt statement (R5.9), and a follow-ups list naming the 'my open items' SessionStart hook (NG6) with the CLI change it needs (`item list --mine`).

## Non-Functional Requirements

### Code Architecture and Modularity
- One hook script per hook id; guard logic in `src/pernix/hooks/bin/`. Shared sh helpers only if two scripts need them.
- Reuse the existing generators and adapters; no new hook intent (architecture §13 item 4).
- No new dependency, tool or action.

### Performance
- Guard: runs on every file-edit and Bash call (matcher); target < 50 ms per call on this host, measured once and recorded.
- Skill size: R1.5.

### Security
- Guard denies by path segment, case-insensitive, after normalisation (R5.4), and Bash writes naming a `.pernix` segment (R5.7). Seat belt, not a security boundary (R5.9). Fail-open adapter contract is a known limit (R5.10, R6.5).
- No real user name, home path, private repo name or token-shaped literal in committed files or fixtures.
- Skill never tells an agent to read `cli.token` or set claim env.

### Reliability
- Tests deterministic, no sleeps on wall clock, no network.

### Usability
- Skill text: plain, short sentences, exact commands in code spans; one section per topic (R2.1).
- Guard reason gives the next command to run (R5.2).

## Open questions

1. [x] **Q1. Bash scope of the guard.** **Ruled 2026-11-28 (foreman): O2**, with rules folded into R5.7-R5.9 and R6.4: trigger only on a `.pernix` segment in the command text; every stage on the read-only allowlist; redirect, subshell, eval, xargs or unparseable text denies; `pernix` and `pernixd` never denied; table-driven tests for quoting, `cd .pernix && ...`, env-var and glob forms; seat-belt statement in skill and closeout. File-edit tools are covered (R5). Agents can still write `.pernix/` through Bash (`echo >`, `sed -i`, `git -C .pernix commit`). Options: (O1) file-edit tools only; Bash passes. (O2) also deny a Bash command whose text has a guarded path segment, unless every pipeline segment starts with a read-only allowlist verb (`cat`, `head`, `tail`, `ls`, `wc`, `grep`, `rg`, `git log|show|diff|status|blame`); redirects (`>`, `>>`) always deny. (O3) deny any Bash command that mentions a guarded path. **Rec: O2.** Blocks the realistic writes, lets reads pass. Cost: heuristic; false denies on commands in the pernix-marketplace repo itself that touch a scratch `.pernix` (tests, `rm -rf "$tmp/.pernix"`), worked around by running them from a test file.
2. [x] **Q2. Name of the copied review skill.** **Ruled 2026-11-28 (foreman): O2 `pernix-review`**; sha256 provenance test against `developer-common` 1.1.0 kept; the skill header names the origin (R8). `scripts/install.sh` fails with `name collision` on OpenCode when `developer-common` (old marketplace) already links `assisted-review`; Claude and agy namespace by plugin. Options: (O1) keep `assisted-review`; OpenCode install of `pernix` fails while `developer-common` is installed for OpenCode. (O2) rename to `pernix-review`; no collision; K5 text and M2 manuals say `pernix-review`. **Rec: O2.** A failing install is worse than a new name.
