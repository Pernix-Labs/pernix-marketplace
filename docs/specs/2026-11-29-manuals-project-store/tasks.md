---
status: approved
createdAt: 2026-11-29T12:15:57Z
updatedAt: 2026-11-29T13:06:04Z
approvedAt: 2026-11-29T12:16:48Z
completedAt: 2026-11-29T13:06:04Z
---

# Tasks: manuals read the project store

**Spec ID:** 2026-11-29-manuals-project-store
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

Branch `avataraps/spec-manuals-project-store`, one PR, base main `f54aab3`. DAG: 1 -> 2 -> 3 -> 4, one serial chain in the C worktree: every task writes `tests/unit/pernix-manuals.test.mjs`, and 2-4 write generated `pernix/` files. No isolation.

Live workers <= 2

Ids (R5.2, DD4, Q2, F7, ...) refer to requirements.md and design.md. Test names come from design "Testing Strategy". A test renamed, moved or split while building is a deviation: say so in worker_done (closeout input). Closeout (Q5 limit text DD10, requirement-to-test table, F1-F15 final sections, deviations, FU3 still open) and evidence runs are not DAG tasks.

- [x] 1 Test helper: required args per form (Q5 O1)
  - Files: tests/helpers/cli-forms.mjs, tests/unit/pernix-manuals.test.mjs
  - Verify: gate in the body passes; `git diff --name-only HEAD~1` shows only Files; tests `formArgs reads clap requirements` and `required args per form` exist, assert what design DD10 and Testing Strategy say, and pass; no manual source or `pernix/` file changed
  - Purpose: R10.1, R10.2; design DD10, C4. Read design DD10 in full first.
  - `tests/helpers/cli-forms.mjs`: add export `formArgs()` -> `Map<form words joined by ' ', { flags: Map<name, { required, valued }>, groups: [[a, b]], positional: { min, max } }>` from the same `crates/pernix-cli/src/cli.rs` text walk as `formFlags`, with exactly the DD10 rules (required, valued, positional, `required_unless_present` groups, inline variant `V { f: T },`, `Global` flags in every form, a parent's `global = true` flags and positionals passed to every descendant, flatten counted once). `formFlags()` becomes the flag names of `formArgs()` plus the watch HELP flags; this adds `--project` to every `project *` child form (today missing). Add export `checkArgs(cmd)` on a `pernixCommands` string: drop a trailing ` # ...` shell comment and `[...]` / `[...]...` spans, drop form words; nothing left -> `[]` (reference); `--x`/`--x=v` consumes the next token when valued, other tokens are positionals; report positionals outside `[min, max]` and, only when the line holds a flag, each missing required flag and each group with no member. One-line comment per non-obvious rule; no new dependency.
  - `tests/unit/pernix-manuals.test.mjs`: import the two exports. New test `formArgs reads clap requirements` with the self-check list of design Testing Strategy (`project context add` requires `why` and group `path|link`; `project charter edit` requires `file`, `base`; `project ruling add` group `quote|quote-file`; `item create` requires `type`, `title`, `project`, `repo`; `item show` positional `{1,1}`; `item notes` `{2,2}`; `spec event verify-done` positional `{1,1}` and requires `coord`, `verdict`; every `project *` form has flag `project`; `checkArgs('project context add --project <x> --path <x>')` reports `--why`; `checkArgs('doc submit <x>')` reports a short positional; `checkArgs('item show')` is `[]`). New test `required args per form`: every `pernixCommands` entry of `pernix/agents/pernix-foreman.md`, `pernix/skills/pernix-coordinator/SKILL.md`, `pernix/skills/pernix-coordinator/resume.md`, `pernix/skills/pernix/SKILL.md` has empty `checkArgs`, and every `--flag` of the S entries is in `formFlags()` for its form.
  - Design measured 0 failing lines on the `f54aab3` manuals. A manual line that fails is a helper bug unless DD10 says otherwise; if a manual line would have to change, stop and ask C (no manual change in this task). Existing tests stay unchanged and green, none skipped or removed.
  - Size rule (all tasks): emitted foreman or coordinator file over 24 000 B, or `pernix` skill over 16 384 B -> stop and ask C with the bytes and what would have to be cut; never cut a rule.
  - Gate, from the worktree root, each line as written:
    ```sh
    export PATH="$HOME/.cargo/bin:$PATH"
    export CARGO_TARGET_DIR="$HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-manuals-project-store"
    unset CLAUDE_CONFIG_DIR
    unset ORCA_TERMINAL_HANDLE
    unset ORCA_PANE_KEY
    unset ORCA_WORKTREE_ID
    # one more explicit `unset NAME` line per other ORCA_* name `env` shows
    timeout 120 node scripts/build.mjs
    timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs
    timeout 120 node scripts/build.mjs --check
    timeout 300 cargo clean -p pernix-svc
    caffeinate -i -s timeout 1200 cargo test -p pernix-svc --test tripwire --locked
    ```
    `node scripts/build.mjs` regenerates `pernix/` after any `src/pernix` change (none here; it must leave the tree unchanged).
  - SAFETY (binding): no change under `crates/`, `web/`, `Cargo.*`, `xtask/`, `scripts/`; tests read text only, never build or run `pernix`, `orca`, `gh`, `claude`, `agy`, `opencode`; no Monitor, watch script or poll loop in any manual; no `#[ignore]`, skipped or removed test; no writes outside the worktree and a `mktemp` scratch dir; no real user name, home path, private repo name or token-shaped literal in committed files. Commit Files only, message `manuals-project-store: required args per form (Q5)`, no co-author line.

- [x] 2 `pernix` skill: Project section, create refusal, both binaries, VERSION 0.0.5
  - Deps: 1
  - Files: src/pernix/skills/pernix/SKILL.src.md, src/pernix/VERSION, pernix/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, pernix/.claude-plugin/plugin.json, tests/unit/pernix-skill.test.mjs, tests/unit/pernix-manuals.test.mjs
  - Verify: gate in the body passes; `git diff --name-only HEAD~1` shows only Files; emitted `pernix` SKILL.md files at most 16 384 B; tests `project section`, `exit 16 names project entries`, `pernix and pernixd upgraded together`, `no default words`, `no auto flag on a create line`, `no protocol number`, `version bumped to 0.0.5` exist and pass; `M1 files unchanged` pin of `src/pernix/skills/pernix/SKILL.src.md` equals the new bytes' sha256
  - Purpose: R1.1, R1.10, R2.7, R4.2, R5.4, R6.1, R6.2, R7.1, R7.2, R7.4, R7.5, R8.1, R8.2, R9.2, R10.5, R11.2, R11.3; design DD1, DD2, DD6 (create), DD12, DD13, DD15, C1; rows F10, F11, F12, F13.
  - `src/pernix/skills/pernix/SKILL.src.md`: new `## Project` after `## Threads` with the DD15 text (generic project facts live only here, DD1); `## Items`: after the create line, an agent create with `--auto-approve` or `--auto-merge` is refused (exit 10), only the human sets them, create without them (flags in their own code spans, never on a create line); `## Reach` and exit rows 4 and 16 per DD12. No word `default`, no protocol number, no `(--a | --b)` alternation in a code span, no `plan.md`/`registry.md`/`journal.md`. Every code-span command must pass task 1's `required args per form`.
  - `src/pernix/VERSION`: `0.0.5`. Run `node scripts/build.mjs`; commit every `pernix/` file it rewrites (expected: the three skill files and `pernix/.claude-plugin/plugin.json`; any other path -> list it in worker_done).
  - `tests/unit/pernix-skill.test.mjs`: `SECTIONS` gains `'Project'` after `'Threads'`; new tests `project section` (DD15 needles per Testing Strategy, incl. `who changed what; not an event feed` for R1.10, `read no other file`, `never ask the human to migrate`, exit 16, exit 18 retry with the same `--key`, `human only` for charter edit and ruling retire), `exit 16 names project entries` (row 16 DD12 text), `pernix and pernixd upgraded together` (Reach and row 4; every S line matching `/upgrad/i` names `` `pernix` `` and `` `pernixd` ``). `reach section` needle `bootstrap installs or upgrades` stays.
  - `tests/unit/pernix-manuals.test.mjs`: `M1_SHA` entry for `src/pernix/skills/pernix/SKILL.src.md` -> sha256 of the final bytes; `version bumped to 0.0.4` -> VERSION not below `0.0.4` and equal to every emitted manifest version (name kept); new `version bumped to 0.0.5`; new tests over F, C, R and S emitted files: `no default words` (none of `pernix settings`, `autoMergeDefault`, `autoApproveDefault`, `Use default`, `/\bdefault\b/i`), `no auto flag on a create line` (no `pernixCommands` entry of form `item create` holds `--auto-approve` or `--auto-merge`), `no protocol number` (no `/protocol\s*\d|PROTOCOL\s*=?\s*\d/i`). Existing needles unchanged.
  - Size rule: emitted foreman or coordinator file over 24 000 B, or `pernix` skill over 16 384 B -> stop and ask C with the bytes and what would have to be cut; never cut a rule.
  - Gate, from the worktree root, each line as written:
    ```sh
    export PATH="$HOME/.cargo/bin:$PATH"
    export CARGO_TARGET_DIR="$HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-manuals-project-store"
    unset CLAUDE_CONFIG_DIR
    unset ORCA_TERMINAL_HANDLE
    unset ORCA_PANE_KEY
    unset ORCA_WORKTREE_ID
    # one more explicit `unset NAME` line per other ORCA_* name `env` shows
    timeout 120 node scripts/build.mjs
    timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs
    timeout 120 node scripts/build.mjs --check
    timeout 300 cargo clean -p pernix-svc
    caffeinate -i -s timeout 1200 cargo test -p pernix-svc --test tripwire --locked
    ```
  - SAFETY (binding): no change under `crates/`, `web/`, `Cargo.*`, `xtask/`, `scripts/`; `pernix/` written only by `node scripts/build.mjs`; tests read text only, never build or run `pernix`, `orca`, `gh`, `claude`, `agy`, `opencode`; no Monitor, watch script or poll loop in any manual; no `#[ignore]`, skipped or removed test, no needle dropped; no writes outside the worktree and a `mktemp` scratch dir; no real user name, home path, private repo name or token-shaped literal in committed files. Commit Files only, message `manuals-project-store: pernix skill Project section, 0.0.5`, no co-author line.

- [x] 3 Foreman manual: project data, legacy copy, human-only list, merge read, refusals, sweep
  - Deps: 2
  - Files: src/pernix/agents/pernix-foreman.src.md, src/pernix/skills/pernix-coordinator/SKILL.src.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md, pernix/skills/pernix-coordinator/SKILL.md, pernix/opencode/skills/pernix-coordinator/SKILL.md, pernix/agy/skills/pernix-coordinator/SKILL.md, tests/unit/pernix-manuals.test.mjs
  - Verify: gate in the body passes; `git diff --name-only HEAD~1` shows only Files; the only coordinator source change is the `## Load first` list; every emitted foreman file at most 24 000 B (report the agy bytes); the foreman tests named in the body exist, assert what design says (incl. both DD4 trim needles and the DD9 refused/unparseable read needle) and pass; `merge permission line` and `product change defined verbatim` unchanged and green
  - Purpose: R1.2-R1.4, R1.7 (F), R1.9, R2.1-R2.3, R2.5, R2.6, R3, R4.1, R4.4, R4.5, R5.1-R5.3, R6.2-R6.4, R7.3, R8.1-R8.3, R9.3, R10.4 (F rows); design DD1, DD3, DD4, DD5, DD6, DD8, DD9, DD11, DD12, DD13, DD14, C2; rows F1, F2, F3, F7, F8, F9, F10, F15.
  - `src/pernix/agents/pernix-foreman.src.md`: new `## Project data` after `## Board state` per design C2, naming only foreman actions (generic facts are in the `pernix` skill `## Project`, DD1); `## Load first` list `reach, claim, items, docs, threads, project, gates, doorbell and exit codes`; `## Board state` DD3 format block and `Nothing else: ...`, DD6 create and retype lines (retype text from the rule: any own Auto Approve or Auto Merge value, on, off or none, refusal naming `SetAutoApprove` or `SetAutoMerge`; One-Off -> Spec is never refused that way); `## Watch lines` `thread-open` DD5; `## Reaching the human` DD11 human-only bullet and DD12 exit 4 line; product-change lead sentence DD13 (the two `PRODUCT_CHANGE` bullets stay byte-equal); `## Starting items` DD8 sweep line; `## Gates` needle DD11/R1.4; `## PR verdict` DD9; `## First action` step 2 and `## Resume` restart step 2 link `Legacy lines: [Project data](#project-data).`
  - Design-gate condition DD4 (foreman, verbatim): "DD4: byte-equal skip can miss a quote that differs only in surrounding whitespace or a trailing newline: compare after trimming outer whitespace, add with the trimmed text (still verbatim inside), and test both." The legacy steps say: trim outer whitespace of the legacy quote and of each `quote` in `pernix project rulings --project <key> --all --json` before comparing; add with the trimmed text, inside unchanged. The test asserts both needles (compare after trimming; add the trimmed text).
  - Design-gate condition DD9 (foreman, verbatim): "DD9: 'read fails -> no merge' must also cover a refused or unparseable read, and the foreman says so on the item thread." The `## PR verdict` merge bullet says: the `pernix item show <id> --json` read right before `gh pr merge` fails, is refused or does not parse -> no merge, and say so on the item's thread. The test asserts it, inOrder after `gh pr merge <n> --squash`.
  - Size condition (foreman, verbatim): "Size: a 56 B margin is thin; if implementation lands over 24 000, ask with bytes." Measure `pernix/agy/agents/pernix-foreman.md` (largest emit). Over 24 000 B -> stop and ask C with the bytes and what would have to be cut; never cut a rule; tighten wording only.
  - `src/pernix/skills/pernix-coordinator/SKILL.src.md`: only the `## Load first` list gains `project` (same text as F), so `pernix skill loaded first` holds for both; nothing else (task 4 owns the rest).
  - `tests/unit/pernix-manuals.test.mjs`: replace needle in `auto approve rule` and `pernix skill loaded first` exactly as design "Changed tests"; new tests `foreman reads project data per item`, `gates read against project rulings and charter`, `standing human ruling defined` (F; task 4 extends it to C), `charter conflict goes to the human`, `rulings recorded by scope`, `context add and rm`, `foreman.md holds only the run id`, `legacy foreman.md lines copied once, never edited`, `human-only actions listed and never run`, `merge read right before gh pr merge`, `auto values read only from item json`, `create and retype refusals stated`, `pending doc picked up by the start sweep`, and the F part of `pernix and pernixd upgraded together` (F exit 4 line; every F line matching `/upgrad/i` names both binaries); role table F rows of design "Role table rows" (`project ruling add`, `project context add`, `project context rm`, `!FM` `project charter edit`, `project ruling retire`, `migrate`, `pr grant-merge`, `pr revoke-merge`, `item edit <x> --type one-off`), `GUARDS` entries with those `who` regexes and an optional `path` (source outside `crates/pernix-rules`, `rolesIn` skipped), `NO_ITEM_RULE` adds `project show`, `project charter`, `project rulings`, `project context`, `project history`. Existing tests stay green: `foreman state file is foreman.md only`, `run id from foreman.md`, `foreman never edits human settings`, `exit codes match exit.rs families` (every line naming an exit code holds a `pernix` command span of that family), `no plan, registry, log, held or old script names`, `required args per form`.
  - Run `node scripts/build.mjs`; commit every `pernix/` file it rewrites (expected: the six emitted files in Files).
  - Gate, from the worktree root, each line as written:
    ```sh
    export PATH="$HOME/.cargo/bin:$PATH"
    export CARGO_TARGET_DIR="$HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-manuals-project-store"
    unset CLAUDE_CONFIG_DIR
    unset ORCA_TERMINAL_HANDLE
    unset ORCA_PANE_KEY
    unset ORCA_WORKTREE_ID
    # one more explicit `unset NAME` line per other ORCA_* name `env` shows
    timeout 120 node scripts/build.mjs
    timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs
    timeout 120 node scripts/build.mjs --check
    timeout 300 cargo clean -p pernix-svc
    caffeinate -i -s timeout 1200 cargo test -p pernix-svc --test tripwire --locked
    ```
  - SAFETY (binding): no change under `crates/`, `web/`, `Cargo.*`, `xtask/`, `scripts/`; `pernix/` written only by `node scripts/build.mjs`; tests read text only, never build or run `pernix`, `orca`, `gh`, `claude`, `agy`, `opencode`; no Monitor, watch script or poll loop in any manual; no `#[ignore]`, skipped or removed test, no needle dropped except the two named above; no writes outside the worktree and a `mktemp` scratch dir; no real user name, home path, private repo name or token-shaped literal in committed files. A `pernix` command, flag or exit code the design needs and the CLI lacks -> stop and ask C. Commit Files only, message `manuals-project-store: foreman reads and records the project store`, no co-author line.

- [x] 4 Coordinator manual: project reads, goal line, never writes, dag override
  - Deps: 3
  - Files: src/pernix/skills/pernix-coordinator/SKILL.src.md, pernix/skills/pernix-coordinator/SKILL.md, pernix/opencode/skills/pernix-coordinator/SKILL.md, pernix/agy/skills/pernix-coordinator/SKILL.md, tests/unit/pernix-manuals.test.mjs
  - Verify: gate in the body passes; `git diff --name-only HEAD~1` shows only Files; emitted coordinator SKILL.md files at most 24 000 B; the coordinator tests named in the body exist and pass; every test name in design "Testing Strategy" (new and changed) now exists in `tests/unit/pernix-manuals.test.mjs` or `tests/unit/pernix-skill.test.mjs`, a missing or renamed one is listed in worker_done
  - Purpose: R1.3, R1.5-R1.8, R2.4, R4.3, R5.3 (C), R8.1, R9.1, R10.4 (C rows); design DD7, DD13, C3; rows F4 (C), F5, F6, F14.
  - `src/pernix/skills/pernix-coordinator/SKILL.src.md` per DD7: `## Start` block gains the two `pernix project rulings` / `pernix project charter` lines after `pernix item show <id> --json`, plus `Read them again before each review: project changes ring no doorbell.`; `## Spec phases` `GOAL_LINE` and step 2 review needle; `## Hard rules` 2 `... or an active project ruling wins.`; `## Foreman` question list adds `a human ruling you learn of`; `## Never` line naming `pernix project ruling add`, `pernix project context add`, `pernix project context rm` (`you write nothing to the project store`); `## Watch lines` `dag` `by the foreman or the human`; `## Reaching the human` product-change lead sentence DD13 (bullets byte-equal). `resume.md` unchanged. No word `default`.
  - `tests/unit/pernix-manuals.test.mjs`: new tests `coordinator reads rulings and charter` (inOrder after `pernix item show <id> --json`), `architect goal names project rulings` (`GOAL_LINE` const), `cap ruling from the project or the item`, `coordinator writes nothing to the project store`, `dag override by foreman or human`; extend `standing human ruling defined` to C; role table C rows `!AS` for `project ruling add`, `project context add`, `project context rm`. Existing needles (`slots and cap`, `coordinator start`, `architect phases`, `verify worker_done and escalation`) unchanged and green.
  - Run `node scripts/build.mjs`; commit every `pernix/` file it rewrites (expected: the three emitted coordinator SKILL.md files).
  - Size rule: emitted foreman or coordinator file over 24 000 B, or `pernix` skill over 16 384 B -> stop and ask C with the bytes and what would have to be cut; never cut a rule.
  - Gate, from the worktree root, each line as written:
    ```sh
    export PATH="$HOME/.cargo/bin:$PATH"
    export CARGO_TARGET_DIR="$HOME/orca/workspaces/pernix-marketplace/.cargo-target/2026-11-29-manuals-project-store"
    unset CLAUDE_CONFIG_DIR
    unset ORCA_TERMINAL_HANDLE
    unset ORCA_PANE_KEY
    unset ORCA_WORKTREE_ID
    # one more explicit `unset NAME` line per other ORCA_* name `env` shows
    timeout 120 node scripts/build.mjs
    timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs
    timeout 120 node scripts/build.mjs --check
    timeout 300 cargo clean -p pernix-svc
    caffeinate -i -s timeout 1200 cargo test -p pernix-svc --test tripwire --locked
    ```
  - SAFETY (binding): no change under `crates/`, `web/`, `Cargo.*`, `xtask/`, `scripts/`; `pernix/` written only by `node scripts/build.mjs`; tests read text only, never build or run `pernix`, `orca`, `gh`, `claude`, `agy`, `opencode`; no Monitor, watch script or poll loop in any manual; no `#[ignore]`, skipped or removed test, no needle dropped; no writes outside the worktree and a `mktemp` scratch dir; no real user name, home path, private repo name or token-shaped literal in committed files. Commit Files only, message `manuals-project-store: coordinator reads the project store`, no co-author line.
