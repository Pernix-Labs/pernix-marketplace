---
status: approved
createdAt: 2026-12-05T18:35:02Z
updatedAt: 2026-12-05T18:46:20Z
approvedAt: 2026-12-05T18:35:43Z
completedAt: 2026-12-05T18:46:20Z
---

# Tasks: One-Off items get a coordinator

**Spec ID:** 2026-12-05-oneoff-coordinator
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

Live workers <= 2

Two roots, disjoint write-sets, run in parallel. Binding for both: LIVE ORCA FORBIDDEN (no real `orca`, `claude`, `agy`, `opencode`, no running pernixd or its socket, no home pernix data dir, home .local/bin, home Library/LaunchAgents or foreman state; fakes only). Writes only inside the worktree and mktemp scratch dirs. No push, no PR (closeout does that). No co-author lines.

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
