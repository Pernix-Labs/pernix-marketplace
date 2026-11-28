---
status: approved
createdAt: 2026-11-28T11:13:25Z
updatedAt: 2026-11-28T12:03:23Z
approvedAt: 2026-11-28T11:17:12Z
completedAt: 2026-11-28T12:03:23Z
---

# Tasks: manuals-on-board

**Spec ID:** 2026-11-28-manuals-on-board
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

Branch `avataraps/spec-manuals`, one PR, merges after the foreman's start-prompt one-off (`crates/pernix-engine/src/prompt.rs`). Builds on main `6c96d64`. DAG: 1, 2, 3, 4 are roots with disjoint write-sets, each in its own worktree; 5 after all four; 6 after 5.

Live workers <= 2

Ids (R5.7, DD3, C1, AM1, D10, ...) refer to requirements.md and design.md, including design "Amendment 2026-11-28" (AM1, AM2). Test names come from design "Testing Strategy". A test renamed or moved while building is a deviation: say so in worker_done (closeout input). Generated `pernix/` files are written only by `node scripts/build.mjs`, never by hand. No task touches `crates/`, `Cargo.*`, `xtask/`, `web/` or any claude-marketplace file. A `pernix` command, flag or exit code the design needs and the CLI lacks: stop and ask the coordinator, never invent one.

1.5.0 sources are read as text from the claude-marketplace checkout at commit `04f90f9` with `git -C <checkout> show 04f90f9:<path>` (read-only). The coordinator gives `<checkout>` in the dispatch prompt; never write that path into a committed file. Before porting, check each source's sha256 equals design Overview; mismatch -> stop and ask.

Gate subset G-node (tasks 1-5), each line as written, from the worktree root:
```sh
unset CLAUDE_CONFIG_DIR
unset ORCA_TERMINAL_HANDLE
unset ORCA_PANE_KEY
unset ORCA_WORKTREE_ID
# plus one explicit `unset NAME` line per other ORCA_* variable `env` shows
timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs
timeout 60 node scripts/build.mjs --check
```

Every task block below carries the same SAFETY and STANDARDS lines; they are binding.

- [x] 1 Foreman agent `pernix-foreman`
  - Files: src/pernix/agents/pernix-foreman.src.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md
  - Isolation: worktree
  - Verify: G-node passes; `git diff --name-only` shows only Files; emitted agent at most 24000 bytes; R2.1 and R5.1 word scan of the three emitted files hits only `NEVER_LINE`
  - Purpose: R1.1-R1.3, R1.5, R2-R8, R13, R14 for the foreman (design C1).
  - Read first: requirements.md R1-R8, R13-R15, Duty map, LM1-LM3; design.md DD1-DD7, DD10, DD11, DD14, DD15, DD16, C1, Duty placement (rows with `F`), Amendment AM1 and AM2; M1 skill `src/pernix/skills/pernix/SKILL.src.md` (read only: never contradict it, quote its doorbell text block byte for byte); CLI sources as text: `crates/pernix-cli/src/forms.rs`, `cli.rs`, `watch.rs` (`HELP`), `exit.rs`; `crates/pernix-engine/src/kind.rs` (watch kinds); `scripts/lib/emit.mjs` `emitAgent` (frontmatter keys); 1.5.0 `src/spec-workflow-orca/agents/orca-spec-foreman.src.md` (port source; `.agy.src.md` deltas are watcher text, drop them).
  - Implement `src/pernix/agents/pernix-foreman.src.md`, one body, no harness override files:
    - Frontmatter DD1: `name: pernix-foreman`, `description` exactly DD2 foreman text, `claude-model: opus`, `color: yellow`. No `memory`, no `tools`.
    - Sections in C1 order with C1 contents. Pinned strings, exact: DD3 Mail wake and Doorbell wake steps in order, idle sentence, harness sentences (agy sentence included); DD4 foreman column, one bullet per kind starting `` - `<kind>` ``, `assign` included, last bullet `- Other kinds: read, no action.`; DD5 board state and the `.pernix-foreman/foreman.md` format; DD6 foreman side with the AM1 subject `--subject "FOREMAN: answer <msg_id> re: <question subject>"`; DD10 failed-post rule; DD15 exits on the same line as their command; every `F` row of Duty placement in its named section.
    - `## First action` per C1 and DD16 with AM2: `run-list` lookup only when `.pernix-foreman/foreman.md` is missing or has no `foreman run:` line; objective exactly `pernix foreman: <cwd name>`; several match -> `first match in list order`; write the found id back to the file; no status line (nobody above the foreman on mail). Never write `newest if several`.
    - `## PR verdict` holds exactly one `- Merge permission:` line: DD7 O2 text byte for byte (Q7 open; if the coordinator says Q7 was ruled O1 in thread `th_eca0a652d6`, write O1 and say so in worker_done).
    - `## Never`: every M1 `## Never` rule (R14.3) plus `NEVER_LINE` (design C1, byte for byte) and the built-in question tool line. `NEVER_LINE` is the only line in the file with an R2.1 word.
    - Product-change definition (R6.6): the two bullets starting `- Product change:` and `- Not a product change:` copied byte for byte from 1.5.0 `agents/orca-spec-foreman.src.md` (task 2 copies the same two lines).
    - Only `orca` and `gh` commands from the DD14 table. Every `pernix watch` carries `--drain` (or `--help`). Every `pernix` command in a code span is a form in `forms.rs`; every `--flag` is declared in `cli.rs` or watch `HELP`.
    - Size: target 18000 B, cap 24000 B (DD11); trim, agents have no assets.
    - `node scripts/build.mjs` emits the three agent files.
  - Self-check before worker_done: R2.1 list (case-insensitive) and R5.1 list over the three emitted files, paste hits (expected: `NEVER_LINE` only); byte size; `cmp` of the three bodies below frontmatter. Report every place the text departs from design wording, and anything the CLI lacked (should be none: you stopped and asked).
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; check a target is not a symlink before writing; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): JS uses pnpm only (never npm/npx/package-lock.json), no new dependency, action or tool without asking; disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; [comment-verbosity-ok] only for generator headers in generated files, if a commit is refused stop and ask; no subagents; questions via orca orchestration ask, never AskUserQuestion.

- [x] 2 Coordinator skill `pernix-coordinator` and `resume.md`
  - Files: src/pernix/skills/pernix-coordinator/SKILL.src.md, src/pernix/skills/pernix-coordinator/resume.md, pernix/skills/pernix-coordinator/SKILL.md, pernix/skills/pernix-coordinator/resume.md, pernix/opencode/skills/pernix-coordinator/SKILL.md, pernix/opencode/skills/pernix-coordinator/resume.md, pernix/agy/skills/pernix-coordinator/SKILL.md, pernix/agy/skills/pernix-coordinator/resume.md
  - Isolation: worktree
  - Verify: G-node passes; `git diff --name-only` shows only Files; `SKILL.md` and `resume.md` each at most 24000 bytes; R2.1 and R5.1 word scan of the six emitted files hits only `NEVER_LINE` in `SKILL.md`
  - Purpose: R1.1, R1.2, R1.4, R1.5, R2-R4, R6, R9-R14 for the coordinator (design C2).
  - Read first: requirements.md R1-R4, R6, R7.4-R7.6, R9-R15, Duty map; design.md DD1-DD4, DD6, DD8-DD11, DD14-DD16, C2, Duty placement (rows with `C`), Amendment AM1 and AM2; M1 skill `src/pernix/skills/pernix/SKILL.src.md` (read only: never contradict it, quote its doorbell text block byte for byte); CLI sources as text: `crates/pernix-cli/src/forms.rs`, `cli.rs`, `watch.rs` (`HELP`), `exit.rs` (`Worker`, `SPEC_HELP`); `crates/pernix-engine/src/kind.rs`; `scripts/build.mjs` skill assets (`walkFiles`); 1.5.0 `skills/orca-spec-workflow/SKILL.src.md`, `references/supervised.md`, `references/resume.md` (port sources; `.agy` deltas are watcher text, drop them) and the product-change bullets in `agents/orca-spec-foreman.src.md`.
  - Implement:
    - `SKILL.src.md` frontmatter DD1: `name: pernix-coordinator`, `description` exactly DD2 coordinator text, `user-invocable: true`; no `disable-model-invocation`, no `allowed-tools`. One body, no harness override files.
    - Sections in C2 order with C2 contents. Pinned strings, exact: DD3 Mail wake and Doorbell wake steps in order, idle sentence, harness sentences (agy sentence included), auto-watch sentence, start-prompt sentence; DD4 coordinator column, one bullet per kind starting `` - `<kind>` ``, last bullet `- Other kinds: read, no action.`; DD6 C side, matching an answer by subject prefix `FOREMAN: answer <msg_id>` (AM1); DD8 cap rule; DD10 failed-post rule; DD15 exits on the same line as their command; every `C` row of Duty placement in its named section or `resume.md` section.
    - `## Start`: objective exactly `pernix <id>` in `orca orchestration run-create --objective "pernix <id>" --json`.
    - `## Resume`: DD9 pointer paragraph naming `resume.md` and how to find `<skill dir>`.
    - `resume.md` sections `## Compaction`, `## Restart`, `## Reboot`, `## Lost mail`, `## PR verdict first` (C2):
      - `## Compaction` (AM1): after `run-current` and `run-use`, `orca orchestration check --full --json`, then `orca orchestration inbox --terminal run:<run> --limit 50 --full`; act once on each `FOREMAN: answer <msg_id>` the summary does not show acted on; then the rest of the C2 list.
      - `## Restart` (DD16, AM2): `orca orchestration run-list --json` (pinned fact: `.result.runs[]` holds only `{id, objective}`, newest first, no creation-time field); objective exactly `pernix <id>`; several match -> `first match in list order`; `run-use`; then, only when several matched, one status line to the foreman, exactly `orca orchestration send --type status --subject "run lookup: <n> runs match pernix <id>, using <run>" --task-id <task> --dispatch-id <dispatch> --json` (ids from the assignment record); none matches -> question to the foreman naming the item. Never write `newest if several`.
    - `## Never`: every M1 `## Never` rule (R14.3) plus `NEVER_LINE` (design C1, byte for byte) and the built-in question tool line. `NEVER_LINE` is the only line in the tree with an R2.1 word.
    - Product-change definition (R6.6): the two bullets starting `- Product change:` and `- Not a product change:` copied byte for byte from 1.5.0 `agents/orca-spec-foreman.src.md` (task 1 copies the same two lines).
    - No `.pernix-foreman` anywhere in C. Only `orca` and `gh` commands from the DD14 table. Every `pernix watch` carries `--drain` (or `--help`). Every `pernix` command is a form in `forms.rs`; every `--flag` is declared in `cli.rs` or watch `HELP`.
    - Size: `SKILL.md` target 16000 B, `resume.md` target 5000 B, cap 24000 B each (DD11); over cap -> move a section to a reference file named from `SKILL.md` and tell the coordinator (adds a Files entry).
    - `node scripts/build.mjs` emits the three trees.
  - Self-check before worker_done: R2.1 and R5.1 lists over the six emitted files, paste hits (expected: `NEVER_LINE` only); byte sizes; the three trees byte-equal (`diff -r`). Report every place the text departs from design wording.
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; check a target is not a symlink before writing; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): JS uses pnpm only (never npm/npx/package-lock.json), no new dependency, action or tool without asking; disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; [comment-verbosity-ok] only for generator headers in generated files, if a commit is refused stop and ask; no subagents; questions via orca orchestration ask, never AskUserQuestion.

- [x] 3 Version bump, test-helper exports, M1 version assertion
  - Files: src/pernix/VERSION, pernix/.claude-plugin/plugin.json, tests/helpers/cli-forms.mjs, tests/unit/pernix-skill.test.mjs
  - Isolation: worktree
  - Verify: G-node passes; `git diff --name-only` shows only Files
  - Purpose: R1.6, R15 helpers (design DD12, DD13).
  - Read first: design.md DD12, DD13, Code Reuse Analysis; `tests/helpers/cli-forms.mjs`; `tests/unit/pernix-skill.test.mjs` file-locals `codeTexts`, `commands`, `declaredFlags` and test `version bumped to 0.0.3`; `crates/pernix-cli/src/exit.rs` (`Local`, `ErrorKind`, `Start`, `Worker`, `SPEC_HELP`), `cli.rs`, `watch.rs` `HELP`.
  - Implement:
    - `src/pernix/VERSION` -> `0.0.4`; `node scripts/build.mjs` updates `pernix/.claude-plugin/plugin.json`.
    - `tests/helpers/cli-forms.mjs` adds exports `codeTexts(md)`, `pernixCommands(md)`, `declaredFlags()` (same logic as the M1 file-locals, which stay in the M1 test as they are) and `exitFamily(words)` per DD12: `item start` -> `{0}` ∪ `Local` ∪ `ErrorKind` ∪ `Start`; `worker *` -> `Worker`; `spec *` -> codes listed in `SPEC_HELP`, ranges expanded; else `{0}` ∪ `Local` ∪ `ErrorKind`. Codes read from `exit.rs` text, never hardcoded. Existing exports unchanged.
    - `tests/unit/pernix-skill.test.mjs` test `version bumped to 0.0.3` (name kept): every emitted manifest that carries `version` equals `src/pernix/VERSION`, and VERSION is not below `0.0.3` (DD13). No other change to that file.
  - Self-check before worker_done: paste `node -e` output of `exitFamily` for `['item','start']`, `['worker','dispose']`, `['spec','event']`, `['item','show']`, and of `declaredFlags().size`. Report the DD13 change as a deviation (changes an M1 test).
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; check a target is not a symlink before writing; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): JS uses pnpm only (never npm/npx/package-lock.json), no new dependency, action or tool without asking; disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; [comment-verbosity-ok] only for generator headers in generated files, if a commit is refused stop and ask; no subagents; questions via orca orchestration ask, never AskUserQuestion.

- [x] 4 Manual-test checklists MT-MAN-1..3 (human only)
  - Files: docs/test-cases/product/MT-MAN-1-claude.md, docs/test-cases/product/MT-MAN-2-opencode.md, docs/test-cases/product/MT-MAN-3-agy.md
  - Isolation: worktree
  - Verify: G-node passes; `git diff --name-only` shows only Files; each file names cases (a)-(i)
  - Purpose: R16.1-R16.3 (design "End-to-End Testing", AM1, AM2).
  - Read first: requirements.md R16, LM1-LM3; design.md "End-to-End Testing" (case table, shared preconditions, harness notes), DD16, Amendment AM1 and AM2; `docs/test-cases/product/MT-PEER-1-human-terminal-cli.md` (format).
  - Implement three files in MT-PEER-1 format (ID, Kind line `manual product case, **human only, never run by an agent**`, Spec, Preconditions, Steps, Expected, Record). Shared preconditions and cases (a)-(i) from the design table, numbered, each with exact commands or UI actions and expected results. Case (h) includes the AM2 check (`run-list --json` returns `.result.runs[]` with `{id, objective}`, newest first) and the AM1 check (C compacted after the foreman answered and before C acted: C finds the answer in `check` or `orca orchestration inbox` and acts once). OpenCode and agy files: Expected of (b), (c), (g), (i) say the wake lands at turn end (LM2). agy file: (a)-(c) note agy may ask before running `orca`; the human approves (L5). Placeholders (`<scratch repo>`, `<p>`, `<r>`, `<id>`) only: no real path, user or repo name. You write these files only: never run any step in them.
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; check a target is not a symlink before writing; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; no subagents; questions via orca orchestration ask, never AskUserQuestion.

- [x] 5 Manual tests `tests/unit/pernix-manuals.test.mjs`
  - Deps: 1, 2, 3, 4
  - Files: tests/unit/pernix-manuals.test.mjs, src/pernix/agents/pernix-foreman.src.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md, src/pernix/skills/pernix-coordinator/SKILL.src.md, src/pernix/skills/pernix-coordinator/resume.md, pernix/skills/pernix-coordinator/SKILL.md, pernix/skills/pernix-coordinator/resume.md, pernix/opencode/skills/pernix-coordinator/SKILL.md, pernix/opencode/skills/pernix-coordinator/resume.md, pernix/agy/skills/pernix-coordinator/SKILL.md, pernix/agy/skills/pernix-coordinator/resume.md, docs/test-cases/product/MT-MAN-1-claude.md, docs/test-cases/product/MT-MAN-2-opencode.md, docs/test-cases/product/MT-MAN-3-agy.md
  - Isolation: worktree
  - Verify: G-node passes with `pernix-manuals.test.mjs` included and every test named below present; `git diff --name-only` shows only Files
  - Purpose: R1-R16 automated proof (design "Unit Testing", Duty placement, AM1, AM2). Manual and MT files are in Files only to fix text the tests expose.
  - Read first: requirements.md (all criteria); design.md "Testing Strategy" (Unit Testing table, R14.4 pins), Duty placement, DD3, DD4, DD6, DD7, DD12, DD14, DD15, DD16, Data Models, Amendment AM1 and AM2; `tests/helpers/cli-forms.mjs` (task 3 exports), `tests/helpers/isolated-env.mjs`; `tests/unit/pernix-skill.test.mjs` (patterns, M1 `## Never` needles, `HELP` regex); `crates/pernix-model/src/wire.rs` `EventKind`; the emitted manuals and MT files.
  - Implement `tests/unit/pernix-manuals.test.mjs` (node:test, zero dependencies, `readFileSync` only; one spawn: `node scripts/build.mjs --check` under `isolatedEnv(scratchDir(t))`; no `orca`, `gh`, `claude`, `agy`, `opencode` or `pernix` binary, no network):
    - Every test named in design "Unit Testing", one per name, asserting what its row says.
    - `duty map placement`: table-driven, one row per Duty placement line including D10 `C` `resume.md` `## Compaction` and both `DD16` rows (AM2); present strings section-scoped, absent strings whole-file case-insensitive; every row also inherits the R2.1 and R5.1 absent lists.
    - Amendment rows: `foreman answer mail names msg_id and question subject` (F `## C traffic`: the one `orca orchestration send` command containing `FOREMAN: answer` holds both `<msg_id>` and `<question subject>` in its `--subject` value); `resume compaction recovers answered asks` (C `resume.md` `## Compaction`: `orca orchestration check --full --json` and `orca orchestration inbox` after `run-use`, and `FOREMAN: answer <msg_id>`); `run lookup takes first match and reports` (C `## Restart`: `first match in list order` before `orca orchestration send --type status`; F `## First action`: `first match in list order`; no manual file holds `newest if several`).
    - Consts in the file: `NEVER_LINE`, `MERGE_LINE` (DD7 O2, or O1 only if the coordinator says Q7 was ruled), product-change bullets (from task 1 and 2 text, which copy 1.5.0), `ORCA_ALLOW` and `GH_ALLOW` (DD14), R2.1 word regex, R5.1 list plus the `*.sh` names of 1.5.0 `skills/orca-spec-workflow/scripts/dag/` (from `git -C <checkout> ls-tree --name-only 04f90f9 <that dir>`, copied as literals), R14.4 sha256 table. `exitFamily` per command line (R14.2, R15.3).
    - A test that fails on manual or MT text: fix the source, rerun `node scripts/build.mjs`, list each change in worker_done. A test that cannot pass without a CLI or design change: stop and ask.
  - Report in worker_done: test count, every renamed, added or dropped test vs design, every manual or MT edit.
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; check a target is not a symlink before writing; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): JS uses pnpm only (never npm/npx/package-lock.json), no new dependency, action or tool without asking; disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; [comment-verbosity-ok] only for generator headers in generated files, if a commit is refused stop and ask; no subagents; questions via orca orchestration ask, never AskUserQuestion.

- [x] 6 Full gate, start-prompt check and closeout
  - Deps: 5
  - Files: docs/specs/2026-11-28-manuals-on-board/closeout.md
  - Verify: every gate command below exits 0 on the spec branch head after main is merged; closeout.md holds every section below
  - Purpose: R17.3-R17.5, R18; prove the branch merges and passes alone.
  - Before dispatch (coordinator, not the worker): merge main into the spec branch so the start-prompt one-off is in.
  - Read first: requirements.md (every criterion), design.md "Testing Strategy", "Gate", "Closeout (R18)", Duty placement, Overview sha256 table, Amendment AM1 and AM2; worker_done notes of tasks 1-5 (from the coordinator); `docs/specs/2026-11-28-plugin-skill/closeout.md` (format).
  - Run on the spec branch head (read-only except closeout.md). Record `pmset -g batt` first (stop and ask under 30 %). Env scrubbed with the G-node `unset` lines. Then:
    - `timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`
    - `timeout 60 node scripts/build.mjs --check`
    - `export PATH="$HOME/.cargo/bin:$PATH"; cargo clean -p pernix-svc; timeout 900 caffeinate -i -s cargo test -p pernix-svc --test tripwire --locked` (the spec's one shared `CARGO_TARGET_DIR`)
    - Start-prompt check: `timeout 10 grep -o 'pernix-[a-z-]*' crates/pernix-engine/src/prompt.rs`; the skill name the start prompt names must equal `pernix-coordinator` exactly. No skill named (one-off not merged yet) -> record a skip note with the head sha; the coordinator re-checks after merging main. A different name -> report it as a failure, do not fix.
  - `closeout.md` sections: (1) requirement-to-test table: every criterion -> test name and file, or MT case and why no automated test (R3.6, R12.2, R16.2 g and i name their MT case; R15.5, R17.1-R17.3, R17.5 by construction plus gate; R16.4, R18 n/a); amendment rows AM1, AM2 with their tests; (2) deviations, explicit: DD4 `assign` kind added, DD13 M1 test assertion changed, Q3 interim state file `.pernix-foreman/foreman.md`, DD7 merge line shipped (O2 unless Q7 was ruled; closeout is gated on thread `th_eca0a652d6`: if the human rules O1 there, the coordinator dispatches a rework that changes the one manual line and `MERGE_LINE`), QD1 outcome (DD16), AM1 answer-mail subject, AM2 first-match rule and C status line, every test renamed or moved vs design, every manual edit task 5 made; (3) Duty map with each duty's final section, `DD16` rows included; (4) limits LM1-LM3 and LM4 narrowed (DD16, AM1); (5) sha256 of each 1.5.0 source (design Overview); (6) manual cases MT-MAN-1..3, human only, never run by an agent; (7) start-prompt check result or skip note; (8) gate evidence table: command, rc, test counts, duration, head sha, node and cargo versions, battery line.
  - If any gate step fails: do not fix code; report the failing step and its output in worker_done.
  - SAFETY (binding): tests use scratch HOME and scratch dirs from mktemp only; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and `unset` of every `ORCA_*` set; never run the real orca, gh, claude, agy, opencode or pernix; never touch ~/.pernix, ~/.claude, real plugin dirs, human repos, ~/.gitconfig, gh auth or SSH keys; never a real service manager (tripwire `crates/pernix-svc/tests/tripwire.rs` stays green); no push, tag or workflow run; no sudo, osascript, security, sfltool; never drive desktop or browser; every gate command under a hard timeout; no writes outside your worktree and your mktemp scratch; check a target is not a symlink before writing; never touch ~/.cache/node/corepack or ~/Library/Caches; no real user name, home path, private repo name or token-shaped literal in committed files; commits carry no co-author line.
  - STANDARDS (binding): cargo jobs under `caffeinate -i -s`, record `pmset -g batt`, stop and ask under 30 %; `cargo clean -p pernix-svc` before the cargo step (shared target dir); disk: stop and ask under 8 GiB free, delete your scratch dirs before worker_done; no subagents; questions via orca orchestration ask, never AskUserQuestion.

## Requirement-to-task map

| Req | Task | Tests (file) |
|---|---|---|
| R1.1-R1.5 | 1, 2, 5 | `pernix-manuals.test.mjs` |
| R1.6 | 3, 5 | `pernix-manuals.test.mjs` `version bumped to 0.0.4`; DD13 in `pernix-skill.test.mjs` |
| R2.1-R2.4 | 1, 2, 5 | `pernix-manuals.test.mjs` |
| R3.1-R3.7 | 1, 2, 5 | `pernix-manuals.test.mjs`; live part of R3.6 MT (a)-(c) |
| R4.1-R4.3 | 1, 2, 5 | `pernix-manuals.test.mjs` `duty map placement` |
| R5.1-R5.7 | 1, 5 | `pernix-manuals.test.mjs` |
| R6.1-R6.7 | 1, 2, 5 | `pernix-manuals.test.mjs` |
| R7.1-R7.3, R7.7 | 1, 5 | `pernix-manuals.test.mjs` |
| R7.4-R7.6 | 2, 5 | `pernix-manuals.test.mjs` |
| R8.1-R8.8 | 1, 5 | `pernix-manuals.test.mjs` |
| R9.1-R12.5 | 2, 5 | `pernix-manuals.test.mjs`; R12.2 live MT (g) |
| R12.2, AM1 | 1, 2, 5 | `foreman answer mail names msg_id and question subject`, `resume compaction recovers answered asks`; MT (h) |
| R13.1-R13.6 | 1, 2, 5 | `pernix-manuals.test.mjs` |
| DD16, AM2 | 1, 2, 5 | `run lookup takes first match and reports`, `duty map placement` (`DD16` rows); MT (h) |
| R14.1-R14.4 | 1, 2, 5 | `pernix-manuals.test.mjs` |
| R15.1-R15.4 | 3, 5 | `pernix-manuals.test.mjs` with `tests/helpers/cli-forms.mjs` exports |
| R15.5 | 5 | by construction (text reads only) |
| R16.1-R16.3 | 4, 5 | `pernix-manuals.test.mjs` |
| R16.4, R17, R18 | 6 | gate, start-prompt check, closeout |
