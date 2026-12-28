---
status: approved
createdAt: 2026-12-26T10:39:24Z
updatedAt: 2026-12-28T13:18:41Z
approvedAt: 2026-12-26T11:14:59Z
completedAt: 2026-12-27T09:44:20Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Experts with Codex, OpenCode and Antigravity

**Spec ID:** 2026-12-26-expert-agents
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) **Item:** it_4dffe2cdb3

## DAG shape

```
1 ──> 2 ══ merges ══> 3 ──> 5 ──> 6
                      4 ────────> 6
                      4 ──> 7
```

- Live workers <= 2. 1, 2 one after the other. Then pairs 3 + 4, 5 + 7, then 6.
- **Merge gate (M):** 1 and 2 start on approval, they touch no file of the other items. 3, 4, 5, 6, 7 start only after PRs of both it_6ecb454421 and it_0554371ed7 are merged and coordinator has merged `origin/main` into spec branch. Both items change `wire.rs` and `crates/pernix-cli/src/expert.rs`, so nothing can start after it_6ecb454421 alone.
- Until 6, no step offers a new agent: names go into `EXPERT_AGENTS` last.

## All tasks

- Read first: design sections named in task, this section, STANDARDS block of dispatch. Code contradicts task or design: `orca orchestration ask`, never guess.
- Write only files on Files line. Compiler or failing test names another file: ask first.
- One code path for all agents. What differs is a field of the agent's entry, not a branch on its name.
- Tests: only those task names, one per defect. No sleeps, wall clock or fixed waits: block on a file, pipe, process exit or logged fake call.
- Never run real `orca`, `claude`, `codex`, `agy`, `opencode`. Fakes, scratch HOME, scratch data dir, scratch repo only.
- Load: heavy commands `caffeinate -i -s timeout 1800 nice -n 15 <command>`, one at a time, `CARGO_BUILD_JOBS=4`, `--test-threads=4`. Vitest `--maxWorkers=2`, Playwright `--workers=2`, headless. Full suites: coordinator, once before each push (`cargo test --workspace --all-features --locked --no-fail-fast`, whole Playwright).
- `CARGO_TARGET_DIR` in own `mktemp -d` scratch dir. Delete scratch by literal path before `worker_done`.
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag.
- **Rust gate**, each its own command: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; same with `--all-features`; `cargo test -p <crate> --all-features --locked <targets on Gate line> -- --test-threads=4`.
- **Web gate** in `web/`, pnpm only, store and cache in scratch: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest on named files, `pnpm run build`, `pnpm run e2e --workers=2 <named specs>`.
- `PROTOCOL` stays 13. Generated `web/src/api/*.ts` come from `write_ts` only.
- Limits: a line of `web/scripts/size-limits.mjs` may rise for this design's texts and screens (entry up to 57900). Bound of `clap_parse_largest_form` (`crates/pernix-cli/tests/alloc.rs`): measured value plus at most 50. Ask before editing either, with numbers.
- Agents: clear tasks `claude-haiku-5-5` high. Only 2 is `claude-opus-5-5` medium, reason in task. Haiku failing verification twice: `claude-opus-5-5` medium.

## Tasks

- [x] 1 A turn that ends without text is failed: no-answer
  - Files: crates/pernix-model/src/consult.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-rules/src/consult.rs, crates/pernix-rules/tests/consult.rs, crates/pernix-engine/src/consult.rs, crates/pernix-engine/tests/consult.rs, crates/pernix-cli/src/expert_ask.rs, crates/pernix-cli/tests/expert_ask.rs, web/src/api/ConsultTurnView.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: never record an empty answer, for any agent, claude too (R2.6). Read design D8, "Texts", "Error handling".
  - Steps:
    1. `FailReason::NoAnswer`, wire name `no-answer`. Regenerate TS.
    2. `turn_end` (rules) returns answered or no-answer. Text blank after trim = no-answer. When a turn ends stays as is: `done`, `stateStartedAt` after send.
    3. Both callers use it: `follow` in `expert_ask.rs` and `answered` in engine `consult.rs`. Neither checks for blank text itself.
    4. No second read of the row. Appendix A.5 of the [experts design](../2026-12-24-experts/design.md) was checked for claude: in C2 and C3 the first `done` row after a send already holds the text. The only empty `done` rows are boot rows (C2, C9), and in our flow those start before the send. If you find code or a fixture where claude shows `done` after a send without text and the text comes later: stop and ask. Foreman's rule is then one more read of the row, no clock.
    5. CLI prints "\<Agent> ended without an answer. Look at its terminal.", exit 53. Shown names: Claude, Codex, OpenCode, Antigravity. Get agent from what `ask` and `wait` already read. If `wait` can't know it before `expertAgent` exists (task 4), print "The expert ended without an answer. Look at its terminal." there and say so in `worker_done`.
    6. Terminal stays open, a follow-up goes to it.
  - Tests: rules: blank gives no-answer, text gives answered. Engine: `done` row without text records `failed: no-answer`, no close. CLI: `ask` with blank `done` row exits 53 with text, no terminal close call.
  - Gate: Rust gate, `pernix-model`, `pernix-rules` (`--test consult`), `pernix-engine` (`--test consult`), `pernix-cli` (`--test expert_ask`). Web: typecheck.

- [x] 2 Start table with claude, opencode and agy, agy's file, lost first question
  - Deps: 1
  - Files: crates/pernix-model/src/consult.rs, crates/pernix-cli/src/role.rs, crates/pernix-cli/src/expert_ask.rs, crates/pernix-cli/tests/expert_ask.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: one entry per agent holds all that differs (R1.3, R1.8, R2.1, R2.4, R2.5, R2.9, R5.4). A question that got lost ends the turn and is never sent twice (R4.3, R4.4). Opus: instructions file must go on every way out of `ask`, and quoting must survive the shell. Read design D1, D2, D3, D5, D6, D7, D9a, D13 and the two tables.
  - State: steps 1-6 and their tests are in 5a707bb41 and b3aad4d3d. Rework builds only steps 7-10 and test `first_question_lost` on top, changes nothing else of 1-6.
  - Steps:
    1. `EXPERT_LAUNCH` in `role.rs`, entry: `name`, `start`, optional own sign-in check, optional model fallback. `Start` = command plus text of agy's file or none. claude's command stays byte for byte, with its `opus` fallback and `signed_in` check as fields of its entry.
    2. opencode and agy commands of D2, permission flags of the design table. Effort without model on opencode: today's `RoleError::Value`. Windows: refused as today.
    3. agy's file: frame plus instructions as body, header `name: pernix-expert`, `description: Pernix expert`, `tools`. Copy the `tools:` line of `pernix/agy/agents/pernix-qa.md` through `include_str!`. No tool list in Rust.
    4. `ask` writes `<data>/expert-run/<cs>.<ask pid>/.agents/agents/pernix-expert.md`, folder 0700, file 0600, before terminal opens. Can't write: exit 5, no terminal. It deletes the folder `<cs>.<ask pid>` once agent is idle and before the question, and on each way out where the terminal closes or never opened. Prompt still open at `--wait` end or asker gone: file stays, next ask deletes it in `close_unrecorded` with the terminal.
    5. `ask`: model fallback, sign-in and permission come from the expert's own agent (`agent_permission(cfg, <stored name>)`). No model and no fallback: no model flag. Entry without own check: read `GET /api/experts/availability`. Only `signed-out` refuses, with "<agent> is signed out on this computer. The human must sign in again.". Agent missing in reply, `unknown` or failed read: go on.
    6. `EXPERT_AGENTS` stays `claude`. codex entry comes in 3.
    7. (D9a) Entry field `settle: Duration` in `ExpertAgent`: 2 s for opencode, zero for claude and antigravity. Comment at the field says why: idle and boot row both come before opencode's input box takes text. `open_terminal` waits it after idle and after agy's file is deleted, before it returns the handle, in `caller.sleep()` steps. Asker gone: exit 50, nothing sent. `fake` builds skip it. Follow-up into a live terminal: no pause.
    8. (D9a) Lost-turn rule in `follow`, so `ask` and `wait` both have it, same for all agents and every turn. Check only when the row just read is still `done` with `stateStartedAt` <= `sent_at`. Lost when all hold, in this order: more than 10 s since `sent_at`, compared in ms; `terminal_wait` says idle without `blockedReason` (timeout bounded by `--wait` as in `open_terminal`); row read again after that is still such an old `done`. A `blockedReason`: report `waiting` as D9 does. Wait timed out or failed, row missing or unread, any other row: go on with the loop, never lost.
    9. (D9a) Lost: record `failed: not-sent` through `end_turn`, then close the terminal, also one from an earlier turn. Record first, so pernixd doesn't record `closed`. Close even if the record fails. Text and exit 53 of `not-sent` exist, reuse them. No second send anywhere. `fail_turn` (send itself failed) stays as is.
    10. Comment on `FailReason::NotSent` in `crates/pernix-model/src/consult.rs`: after a failed `terminal send` a live terminal stays, after a lost question (D9a) it is closed. Comment only.
  - Tests (steps 7-10): one, `first_question_lost` in `tests/expert_ask.rs`, with claude. Fake send returns ok, every `ps` row stays `done` before `SENT`, idle wait satisfied. Expect exit 53 with the not-sent text, exactly one `terminal send`, turn recorded `not-sent`, `terminal close` after the re-read row. `SENT` lies in 1970, so 10 s are over at once, no wait. Existing tests with an old `done` row right after the send see one idle wait more: adapt only their fake rules or call lists, no weaker expectation. Pause itself has no test (`fake` skips it), verifier reads the code.
  - Tests (steps 1-6, there already): `role.rs`: each entry's command with and without model and effort, per permission choice; shell round trip for opencode of quotes, `$`, backticks, backslashes, line breaks; every `EXPERT_AGENTS` name has an entry; `tools:` line is there and has `run_command`. Existing claude tests stay green unchanged. Runs of `ask` with agy: task 6.
  - Gate: Rust gate, `pernix-cli` (`--lib --test expert_ask --test role --test role_start`).

- [x] 3 Codex entry, one TOML quoting function
  - Deps: 2
  - Files: Cargo.lock, crates/pernix-model/src/lib.rs, crates/pernix-model/src/toml.rs, crates/pernix-store/src/assist.rs, crates/pernix-cli/src/role.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: codex starts with expert's instructions unchanged (R2.1, R2.4, R2.5). Waits for M. Read design D2, permission table.
  - Steps:
    1. Move `toml_string` with its test from `crates/pernix-store/src/assist.rs` to `crates/pernix-model/src/toml.rs`. Store and CLI call that one. Design D2 names `pernix-rules`, but store may use that crate in tests only (`crates/pernix-store/Cargo.toml:31`), and `pernix-rules` has no `serde_json`. `pernix-model` has it only as a dev-dependency, so `toml.rs` writes the TOML escape by hand; both depend on `pernix-model`. No `Cargo.toml` change, `Cargo.lock` only if cargo rewrites it.
    2. codex entry: command of D2, `developer_instructions` value from `toml_string`, whole argument through `word()`. `-m`, `-c model_reasoning_effort=` only when set. Permission flags of the design table, `flags` extended, roles unchanged.
  - Tests: `role.rs`: codex command with and without model and effort, per permission choice; shell round trip as in 2, then the TOML value decodes to the same text.
  - Gate: Rust gate, `pernix-model`, `pernix-store` (`--lib --test assist`), `pernix-cli` (`--lib --test role`).

- [x] 4 Wire fields, CLI names and model checks, exit 52 text
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/catalog.rs, crates/pernix-engine/src/consult.rs, crates/pernix-engine/tests/consult.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/expert_ask.rs, crates/pernix-cli/tests/expert.rs, web/src/api/AgentEntryView.ts, web/src/api/ConsultSessionView.ts, web/src/system/foreman.test.tsx, web/src/assign/matrix.test.ts, web/e2e/fake/fixtures.ts, web/e2e/foreman.spec.ts, web/e2e/role-agents.spec.ts, src/pernix/skills/pernix/experts.md, pernix/skills/pernix/experts.md, pernix/agy/skills/pernix/experts.md, pernix/opencode/skills/pernix/experts.md
  - Deps: 2
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: CLI and web learn an expert's real agent, CLI checks each agent by its own models (R1.2-R1.6, R2.8, R7.1). Waits for M. Read design D4, D5, D10, D11, "Texts".
  - Steps:
    1. `AgentEntryView.expert: bool`, set in `catalog.rs` from `EXPERT_AGENTS`. Old cached matrix without the field still reads (`serde(default)`). `ConsultSessionView.expertAgent` from the `started` line. Regenerate TS, fix literals in listed web files.
    2. `expert add` and `edit`: `agy` becomes `antigravity` before any check. Refuse opencode effort without model there too.
    3. `check_agent`: no models listed = any model passes, models listed = must be one. Unknown agent: "Experts can't run on <agent>. Use claude, codex, opencode or antigravity." List in text is built from `EXPERT_AGENTS`.
    4. `expert log` shows agent and model, no model set = agent only. No-answer text of task 1 uses `expertAgent` everywhere, also in `wait`.
    5. Exit 52 line of `experts.md`, source and three copies: "keep or undo the changed files. `wait` lists every file changed since the question, your own changes too." Rest of the line stays. Make copies with `node scripts/build.mjs`, then `--check`.
  - Tests: `check_agent` unit: no models listed, unknown agent. Engine: session has `expertAgent`. `agy` stored as `antigravity`: task 6, once the name is allowed.
  - Gate: Rust gate, `pernix-model`, `pernix-engine` (`--lib --test consult`), `pernix-cli` (`--lib --test expert --test expert_ask --test agents`). `node scripts/build.mjs --check`. Web: typecheck, lint, vitest `src/system/foreman.test.tsx src/assign/matrix.test.ts`.

- [x] 5 pernixd: sign-in per agent, Fill in, leftover files of agy
  - Deps: 3
  - Files: crates/pernix-store/src/assist.rs, crates/pernix-store/src/bin/fake-claude.rs, crates/pernix-api/src/assist.rs, crates/pernix-api/src/lib.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/expert_run.rs, crates/pernix-engine/src/core.rs, crates/pernix-daemon/tests/assist.rs, crates/pernix-svc/src/capture.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: each agent judged by its own sign-in, Fill in suggests only installed agents, no instructions left on disk after a crash (R2.9, R3.1-R3.6, R6.1, R6.2). Waits for M. Read design D3, D6, D12.
  - Steps:
    1. Availability loops over `EXPERT_AGENTS`, each with its own check and the cache per agent of it_0554371ed7. codex: that item's check, no second one. antigravity: `agy login --status`, exit 0 yes, exit 1 no, else unknown. Output is never shown, logged or stored: it names the account. opencode: no check, unknown. Program not found: unknown, never signed out. Agent not in Orca's list: `not-installed`, as today.
    2. agy's sign-in entry must not enter `AI_HELP_AGENTS`. `TOOLS` in `capture.rs` gains `"agy"`, so pernixd finds it, if it isn't there yet.
    3. Fill in: `schema()` and `check()` take expert agents that are in Orca's list. List unread: `claude` only. Agent without models: model and effort empty.
    4. `expert_run.rs`: delete a folder `<data>/expert-run/<cs>.<pid>` when its pid no longer runs and no live terminal is noted for `<cs>` in `<data>/expert-chats`. Run it at start and on each good terminal list, the same `good` rule as `Consults::observe`. At start without a good list yet: delete nothing. Names of another shape stay. No clock, no terminal closed.
  - Tests: `pernix-api` `assist.rs`: signed-out agy does not mark claude and the other way round; schema holds only installed agents. `expert_run.rs`: dead pid without terminal deleted, live pid kept, live terminal kept.
  - Gate: Rust gate, `pernix-store` (`--lib --test assist`), `pernix-api` (`--lib`), `pernix-engine` (`--lib`), `pernix-svc` (`--lib`), `pernix-daemon` (`--test assist --test nospawn`).

- [x] 6 Offer the three agents, runs with the fake Orca, architecture doc
  - Deps: 3, 4, 5
  - Files: crates/pernix-model/src/expert.rs, crates/pernix-rules/tests/project.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/expert_ask.rs, crates/pernix-cli/src/expert_ask.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/role.rs, crates/pernix-daemon/tests/assist.rs, crates/pernix-daemon/tests/project.rs, docs/architecture/experts.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: switch the new agents on and prove the whole way with fakes (R1.1, R1.6, R1.7, R2.1-R2.3, R2.7, R2.9, R3.2, R4.1-R4.5, R5.4). Read design D1, D3, D9, "Integration tests", "Error handling".
  - Steps:
    1. `EXPERT_AGENTS` = `claude, codex, opencode, antigravity`. Remove its "adds the others" comment. Default agent of a new expert stays claude. Fix tests that used one of these names as an agent experts refuse: use a name outside the list.
    2. Runs in `expert_ask.rs` tests with `fake-orca`, no agent program started. Source files only for a defect a test shows, name it in `worker_done`.
    3. `docs/architecture/experts.md`: agents, agy's file and who deletes it, `no-answer`, limits (Windows, no sign-in check for opencode).
  - Tests: ask and follow-up, one table over the three agents; trust prompt, then the same ask answers and sends once; codex signed out: refused, no terminal, nothing recorded; agy's file: modes 0700 and 0600 while terminal starts, gone before the question is sent. Once (foreman): `ask` for agy killed while fake holds the idle wait, then its folder is removed. `expert.rs`: `--agent agy` is stored and shown as `antigravity`.
  - Note: `fake` builds never read Orca's settings, so the permission id is proven by unit tests of 2 and 3, not here.
  - Gate: Rust gate, `pernix-model`, `pernix-rules` (`--test project`), `pernix-cli` (`--lib --test expert --test expert_ask --test agents`), `pernix-daemon` (`--test assist --test project`).

- [x] 7 Web: agent list, locked fields that fit, chats with the real agent
  - Deps: 4
  - Files: web/src/system/ExpertForm.tsx, web/src/system/expertFields.ts, web/src/system/expertFields.test.ts, web/src/system/experts.css, web/src/assign/Pickers.tsx, web/src/item/ExpertChats.tsx, web/src/item/ExpertChats.test.tsx, web/src/item/expert-chats.css, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/experts.spec.ts, web/e2e/expert-chats.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: Standard, plus: open every screenshot named in worker_done and compare it with its design picture P1-P4 before the verdict.
  - Isolation: worktree
  - Purpose: web app offers and shows the new agents (R1.1, R1.2, R1.4, R2.6, R2.8, R5.4). Waits for M. Read design D8, D10, D11, D11a, "Texts", "Screens that change".
  - Steps:
    1. `ExpertForm.tsx`: remove its `EXPERT_AGENTS`. Offer matrix entries with `expert: true`, also for the default agent check.
    2. Agent without models: Model and Effort locked with today's text, saved without both. `MatrixPickers` marks the two locked fields, one `:has()` rule in `experts.css` puts Agent, Model, Effort one below the other at full width, phone and desktop. Claude keeps its layout, other users of `MatrixPickers` look as before.
    3. `ExpertChats.tsx`: logo and model label from `expertAgent`. No model: only "Expert".
    4. `no-answer`: "\<Agent> ended without an answer. Look at its terminal.". Open terminal button stays while last turn has no answer and its terminal is open.
    5. Fake server: `expert` flag on the four agents, a Codex chat, an OpenCode chat without an answer.
    6. Screenshots of P1, P2, P3, P4, each light, dark, phone. Compare with design pictures, fix differences. Keep them outside the repo, delete them only after the verdict, list their paths in `worker_done`.
  - Tests: vitest: failed text names the agent. Playwright: list has the four agents, codex saved without model, locked text not cut on phone and desktop, codex logo in chat, failed chat keeps the button. axe as today.
  - Gate: Web gate (vitest `src/system/expertFields.test.ts src/item/ExpertChats.test.tsx`; Playwright `experts.spec.ts expert-chats.spec.ts role-agents.spec.ts axe.spec.ts`).

## After the tasks

Coordinator: full suites, push, review. Then foreman's real runs, before merge (R5.1, R5.2), one per new agent, steps in design "Real runs before merge". OpenCode's run (TC6) uses the human's default model and runs on the reviewed head like TC5 and TC7, it waits for nobody. A failing agent: tell foreman, never drop it (R5.3).

## Changelog

- 2026-12-26: first draft. Foreman notes folded: D8 checked for claude (task 1 step 4), killed ask tested once (task 6), 1 and 2 start on approval.
- 2026-12-26: design D9a folded into task 2 as steps 7-10 with test `first_question_lost`, `consult.rs` (model) added to its Files. OpenCode's real run no longer waits for the human.
