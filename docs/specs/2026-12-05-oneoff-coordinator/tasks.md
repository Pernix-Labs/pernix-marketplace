---
status: approved
createdAt: 2026-12-05T18:35:02Z
updatedAt: 2026-12-05T20:33:55Z
approvedAt: 2026-12-05T19:11:43Z
completedAt: 2026-12-05T20:33:55Z
---

# Tasks: One-Off items get a coordinator

**Spec ID:** 2026-12-05-oneoff-coordinator
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

Live workers <= 2

Tasks 1-2 done. Tasks 3-4 (RL5, requirements R9, design D7): disjoint write-sets, run in parallel; task 3 depends on done tasks 1-2 (shared files `crates/pernix-rules/tests/transitions.rs`, `src/pernix/agents/pernix-foreman.src.md`), so its deps are already met. Binding for all: LIVE ORCA FORBIDDEN (no real `orca`, `claude`, `agy`, `opencode`, no running pernixd or its socket, no home pernix data dir, home .local/bin, home Library/LaunchAgents or foreman state; fakes only). Writes only inside the worktree and mktemp scratch dirs. No push, no PR (closeout does that). No co-author lines.

- [x] 1 One-Off coordinator start prompt and Rust tests
  - Files: crates/pernix-engine/src/prompt.rs, crates/pernix-engine/tests/prompt.rs, crates/pernix-cli/tests/item_start.rs, crates/pernix-rules/tests/transitions.rs
  - Agent: any
  - Verify: standard
  - Purpose: `pernix item start` on a One-Off without `Skips::ALL` renders a coordinator prompt; report-only One-Off keeps today's prompt; board walk test proves no rule change is needed (design D1, Testing Strategy; requirements R1, R5, R6).
  - Steps:
    1. `crates/pernix-engine/src/prompt.rs` `start_prompt`: split the `ItemType::OneOff` arm on `item.skips.is_all()`. `is_all()` -> today's One-Off text byte for byte. Else -> the exact text of design D1 (9 lines, each ending `\n`, `{id}`, `{title}`, `{agent}`, `{model}` as in the Spec arm). Spec arm and standards fold untouched. Doc comment: One-Off without skips gets the coordinator prompt (this spec R1, supersedes spec-engine R7.2); report-only keeps the assignee prompt.
    2. `crates/pernix-engine/tests/prompt.rs`: rename `one_off_prompt_unchanged` -> `report_only_one_off_prompt_unchanged`, fixture `skips = Skips::ALL`, same expected bytes. Add `one_off_prompt_is_coordinator`: full expected D1 text, standards fold as the Spec test does, assert no `Do the work the description asks`. Spec test unchanged.
    3. `crates/pernix-cli/tests/item_start.rs::worker_start_argv_from_matrix`: expected first line -> `You are the coordinator (assignee) of Pernix One-Off item {id}: Argv check\n`.
    4. `crates/pernix-rules/tests/transitions.rs`: add `one_off_walk_without_docs` (R6.2) reusing existing fixture/helpers from `t7_*`, `t9_*`, `t12_*`, `t14_*` tests (`transitions.rs`, `preconditions.rs`, `tests/support`): One-Off, skips NONE, no docs; Planned -T5 (AS)-> In Progress; RecordBranch, RecordPush (AS); T7 (AS) -> Code Review; T9 (RV) before any report fails `ReportPresent`; review record pass; T9 (RV) -> QA; cases reviewed pass, run on head, all pass; T12 (QA) -> PR; merged recorded, cleanup, assignment ended; T14 (FM) -> Done. Every move must succeed with no change to `crates/pernix-rules/src`. If a move fails on a rule, stop and escalate; never change board rules.
  - Gate (under `caffeinate -i -s`, hard timeouts, scratch HOME, explicit `unset CLAUDE_CONFIG_DIR` and ORCA_* lines): `cargo clean -p pernix-engine -p pernix-cli -p pernix-rules`, then `cargo build -p pernix-orca --features fake --bin fake-orca`, `cargo build -p pernix-store --features fake --bins`, `cargo build -p pernix-cli --bin pernix`; `cargo test -p pernix-engine --test prompt`, `cargo test -p pernix-cli --test item_start`, `cargo test -p pernix-rules`; `cargo fmt --all --check` exit 0; `cargo clippy -p pernix-engine -p pernix-cli -p pernix-rules --all-targets -- -D warnings`.
  - Acceptance: gate green; `git diff --stat` touches only the four Files; one commit.

- [x] 2 Coordinator and foreman manuals, E6 recipe, architecture docs
  - Files: src/pernix/skills/pernix-coordinator/SKILL.src.md, src/pernix/agents/pernix-foreman.src.md, tests/unit/pernix-manuals.test.mjs, pernix/skills/pernix-coordinator/SKILL.md, pernix/opencode/skills/pernix-coordinator/SKILL.md, pernix/agy/skills/pernix-coordinator/SKILL.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md, docs/architecture/assignee-start.md, docs/architecture/spec-engine.md
  - Agent: any
  - Verify: standard
  - Purpose: manuals and docs describe the One-Off coordinator flow; foreman reaches C at `run:<C run>` (E6) (design D2-D6; requirements R2-R4, R7, R8).
  - Steps:
    1. `src/pernix/skills/pernix-coordinator/SKILL.src.md` per design D2: description text exactly as D2; `## Role` covers Spec or One-Off, architect sentence scoped to Spec; `## Start` spec-dir sentence scoped to Spec; new `## One-Off` section after `## Foreman`, before `## Spec phases`, four numbered steps of D2, referencing `## Closeout` step 3 and `## Implementation` worker-failure rules without copying their commands; Closeout step 10 subject `"<spec|one-off> <id> done"`; report-only line unchanged.
    2. `src/pernix/agents/pernix-foreman.src.md` per design D3: Role intro (one C per Spec or One-Off item; report-only One-Off gets a plain assignee); `## C traffic`: define `<C run>` once (first Run in `orca orchestration run-list --json` `.result.runs[]` whose objective equals `"pernix <id>"`); answer wake and mid-run recipes `--to run:<C run>`; drop the `<C dispatch>` definition; no such Run (report-only assignee) -> `--to dispatch:<d>` of its open assignment while `worker-show` reports it active; send fails or nothing to address -> halt rule; C final `worker_done` recognises `spec <id> done` or `one-off <id> done`.
    3. Size (foreman ruling: net-neutral): measure `pernix/agy/agents/pernix-foreman.md` before (24 991 B) and after; after <= before. Offset only within edited lines. Never trim a feature; still over -> stop and ask C with numbers.
    4. `src/pernix/skills/pernix/SKILL.src.md`: grep for text contradicting R1-R5; expected none, no edit (if one is needed, ask C first: not in this task's Files).
    5. `tests/unit/pernix-manuals.test.mjs`: update description pins (around line 126) to D2 phrases; update `dispatch:` pins (around lines 499, 609) to the `run:<C run>` forms and the `<C run>` definition; add: coordinator `## One-Off` names `## Closeout` step 3 and copies no Closeout command line; foreman contains no `--to dispatch:<C`.
    6. Regenerate `pernix/` with `scripts/build.mjs` (node 22); never hand-edit generated files.
    7. `docs/architecture/assignee-start.md` and `docs/architecture/spec-engine.md` per design D5, linking `docs/specs/2026-12-05-oneoff-coordinator/design.md`.
  - Gate (hard timeouts; pnpm per standards: `pnpm_config_store_dir`, `pnpm_config_cache_dir` exported into a mktemp scratch dir, `pnpm_config_verify_deps_before_run=false`, `pnpm store path` prints scratch, stat home Library/pnpm/store/v11/index.db before and after, change -> stop and report; pnpm via corepack's bin/pnpm.mjs with node 22): `node scripts/build.mjs --check` clean; `node --test tests/unit/pernix-manuals.test.mjs` green; `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` green (CI form).
  - Acceptance: gate green; agy foreman emit size <= 24 991 B; `git diff --stat` touches only the listed Files; one commit.

- [x] 3 One-Off Auto Merge: rules, model, store, engine, CLI text, manuals, store doc
  - Deps: 1, 2
  - Files: crates/pernix-model/src/item.rs, crates/pernix-model/src/wire.rs, web/src/api/AutoMergeSetting.ts, crates/pernix-rules/src/fields.rs, crates/pernix-rules/src/transition.rs, crates/pernix-store/src/item_io.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/migrate.rs, crates/pernix-cli/src/cli.rs, crates/pernix-rules/tests/fields.rs, crates/pernix-rules/tests/transitions.rs, crates/pernix-rules/tests/flags.rs, crates/pernix-rules/tests/preconditions.rs, crates/pernix-store/tests/roundtrip.rs, crates/pernix-engine/tests/settings.rs, crates/pernix-engine/tests/migrate.rs, crates/pernix-cli/tests/commands.rs, src/pernix/skills/pernix/SKILL.src.md, src/pernix/agents/pernix-foreman.src.md, tests/unit/pernix-manuals.test.mjs, tests/unit/pernix-skill.test.mjs, pernix/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md, docs/architecture/store.md
  - Agent: any
  - Verify: standard
  - Purpose: Auto Merge resolves, is settable and is stored for a One-Off exactly as for a Spec; Auto Approve stays Spec-only (design D7 rows X1-X8, X12 CLI, X13, X14; requirements R9.1-R9.7, R9.9-R9.12).
  - Steps:
    1. Tests first, per design "D7 tests" Rules, Store, Engine, CLI and Manuals bullets: update the named tests in place and add the One-Off cases; run them and see them fail on today's code.
    2. X1 `item.rs`: drop `ty == Spec` from `auto_merge_resolved` and `follows_default`; doc comments per D7.
    3. X2-X4 `fields.rs`: drop `spec_only` from `SetAutoMerge`; EditType non-H refusal only for own Auto Approve (action `SetAutoApprove`); delete the Auto Merge reset and its event in EditType apply.
    4. X5 `transition.rs`: H-only check for an explicit `auto_merge` on any type (Auto Approve check stays Spec-only); store `cmd.auto_merge` for any type with its `auto-merge` event when set.
    5. X6 `item_io.rs`: legacy rule without the type test. X7 `core.rs`: `auto_merge_setting` when `channel == Channel::Ui`. X8 `migrate.rs`: `auto_merge: None`.
    6. X7 doc comment `wire.rs:162` per D7; regenerate `web/src/api/AutoMergeSetting.ts` with `cargo xtask gen-ts` (no hand edit); `git diff --stat web/src/api` shows only that file.
    7. X12 `cli.rs:506` help text "Spec and One-Off items". X13 manuals: `src/pernix/skills/pernix/SKILL.src.md:34` and `src/pernix/agents/pernix-foreman.src.md:128` name `SetAutoApprove` only and "own Auto Approve value"; update pins in `tests/unit/pernix-manuals.test.mjs:1340-1345` and `tests/unit/pernix-skill.test.mjs:105`; regenerate `pernix/` with `scripts/build.mjs` (node 22), never hand-edit; agy foreman emit size must not grow.
    8. X14 `docs/architecture/store.md:18`, `:20`, `:36` per D7.
    9. Grep `crates/` for `ItemType::Spec` and `ty == ItemType::Spec` near `auto_merge`: none left. If any other test outside Files pins One-Off `autoMerge` false, stop and ask C (not in Files).
  - Gate (task 1 Rust rules plus task 2 node rules: under `caffeinate -i -s`, hard timeouts, scratch HOME, explicit `unset CLAUDE_CONFIG_DIR` and ORCA_* lines, pnpm scratch store and cache with the home index.db stat check, node 22): `cargo clean -p pernix-model -p pernix-rules -p pernix-store -p pernix-engine -p pernix-cli`, then `cargo build -p pernix-orca --features fake --bin fake-orca`, `cargo build -p pernix-store --features fake --bins`, `cargo build -p pernix-cli --bin pernix`; `cargo test -p pernix-model --features ts`, `cargo test -p pernix-rules`, `cargo test -p pernix-store`, `cargo test -p pernix-engine`, `cargo test -p pernix-cli`; `cargo fmt --all --check` exit 0; `cargo clippy -p pernix-model -p pernix-rules -p pernix-store -p pernix-engine -p pernix-cli --all-targets -- -D warnings`; `node scripts/build.mjs --check` clean; `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` green.
  - Acceptance: gate green; step 1 tests failed before the code change and pass after; agy foreman emit size <= its size before the task; `git diff --stat` touches only the listed Files; one commit.

- [x] 4 One-Off Auto Merge: web control, form and fake daemon
  - Files: web/src/item/Details.tsx, web/src/form/SidePanels.tsx, web/src/form/state.ts, web/src/system/AutoMergeDefault.tsx, web/e2e/fake/server.ts, web/src/item/approvals.test.tsx, web/src/form/state.test.ts, web/src/system/AutoMergeDefault.test.tsx, web/e2e/approvals.spec.ts
  - Agent: any
  - Verify: standard
  - Purpose: H sets On, Off or Use default on a One-Off in item detail and the create and edit forms, as for a Spec (design D7 rows X9-X12 web, X15; requirements R9.8, R9.11).
  - Steps:
    1. Tests first: `web/src/item/approvals.test.tsx:123` -> editable One-Off renders the Auto Merge control; `web/src/form/state.test.ts:53`, `:113`, `:309` -> One-Off create body omits `autoMerge` at Use default and sends it when set, edit diff sends `set-auto-merge`, retype keeps the value; `web/src/system/AutoMergeDefault.test.tsx:108`, `:117` -> new text; `web/e2e/approvals.spec.ts:288` -> One-Off item sets Auto Merge through the control. See them fail.
    2. X9 `Details.tsx:143`: `edit` only. X10 `SidePanels.tsx`: default read and Off fallback for any type; Approvals panel for any type with the Auto Approve radio still Spec-only. X11 `state.ts` per D7. X12 `AutoMergeDefault.tsx:27-28` "Spec and One-Off items set to Use default ..." (Auto Approve lines unchanged).
    3. X15 `web/e2e/fake/server.ts`: Auto Merge resolution and `set-auto-merge` for any type; Auto Approve unchanged.
    4. Measure entry chunk bytes before and after (`check-size` output); growth -> stop and ask C with numbers (auto-merge-default RL4).
  - Gate (pnpm only via corepack's bin/pnpm.mjs with node 22; `pnpm_config_store_dir` and `pnpm_config_cache_dir` exported into a mktemp scratch dir, `pnpm_config_verify_deps_before_run=false`, `pnpm store path` prints scratch, stat home Library/pnpm/store/v11/index.db before and after, change -> stop and report; hard timeouts; scratch HOME; explicit `unset CLAUDE_CONFIG_DIR` and ORCA_* lines; Playwright against the in-repo fake server only, never `e2e:daemon`): in `web/`: `pnpm install --frozen-lockfile --offline`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build`, `pnpm e2e` (includes `approvals.spec.ts` and `axe.spec.ts`) green.
  - Acceptance: gate green; step 1 tests failed before the change and pass after; entry chunk size not grown; `git diff --stat` touches only the listed Files; one commit.
