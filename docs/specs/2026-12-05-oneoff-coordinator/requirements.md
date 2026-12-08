---
status: approved
createdAt: 2026-12-05T18:26:28Z
updatedAt: 2026-12-05T19:11:43Z
approvedAt: 2026-12-05T19:11:43Z
---

# Requirements: One-Off items get a coordinator

**Spec ID:** 2026-12-05-oneoff-coordinator
**Author:** architect worker, task_c5c150c0567c

## Introduction

Human ruling 2026-12-05 (verbatim): "one-off items still go to a coordinator. the coordinator sends the one-off worker to the work, then reviewer and QA. the docs (reqs, design, tasks) are skipped".

v0.0.4 end-to-end test findings E4, E7: `pernix item start` on a One-Off spawns the assignee with a prompt that says only "Do the work the description asks". Worker stops with uncommitted edits: no branch, push or PR. Nothing starts Code Review or QA, so the item sticks at code-review (T9 needs `ReportPresent`, `VerdictPass`). E6: foreman manual's mid-run recipe sends `--type question` to `dispatch:<d>`; Orca refuses `dispatch_inactive` once that dispatch finished.

Fix: One-Off runs the Spec coordinator flow minus the three doc phases.

### Facts

Code read at `cc5796c9`.

- **F1. Prompt.** `start_prompt` (`crates/pernix-engine/src/prompt.rs`) has two arms. `ItemType::Spec`: coordinator prompt, `Skill: pernix-coordinator`. `ItemType::OneOff`: "You are the assignee of Pernix item {id} (one-off)", `Skill: pernix`, "Do the work the description asks". Only caller: `plan` in `crates/pernix-api/src/start.rs` (`StartPlan.prompt`). Pinned by `pernix-engine/tests/prompt.rs` (spec-engine R7.2 `one_off_prompt_unchanged`) and `pernix-cli/tests/item_start.rs::worker_start_argv_from_matrix`. Amended 2026-12-07 (v0.0.9 e2e R5-6): the Spec and Task `Skill:` line reads `load the pernix-coordinator skill by name first (Skill tool or /pernix:pernix-coordinator). Never search or read the plugin cache (~/.claude/plugins).` for a Claude assignee; other agents get `load the pernix-coordinator skill by name first, through your agent's own skill loading. Never search or read a plugin or skill cache directory.` (PR #104 review F8).
- **F2. Start stage.** T5 Planned -> In Progress, One-Off only (`crates/pernix-rules/src/table.rs`). One-Off never enters Specifying (model-rules R3.3).
- **F3. Stage rows already typed BOTH.** T7 (In Progress -> next stage), T8, T9, T10, T11, T12, T13, T14, T15 apply to One-Off. T7 pres: `BranchRecorded`, `HeadRecorded`, `DocsApproved`, `DagComplete`, `RoundCap`; `DocsApproved` and `DagComplete` are not checked on a One-Off. `next_stage` honours `skips`.
- **F4. Actors.** T7 actors AS, FM, H. `RecordBranch`, `RecordPush`: AS, FM (`crates/pernix-rules/src/assignment.rs`). AS = agent whose handle is the item's assignee (`crates/pernix-rules/src/roles.rs`). A worker C dispatches holds neither AS nor FM, so it cannot record branch or push, nor move the item to code-review.
- **F5. Auto Merge.** `Item::auto_merge_resolved` returns false for every One-Off (auto-merge-default D5); `SetAutoMerge` is Spec-only. A One-Off PR therefore always waits for `pr.permission` or a human merge. Superseded by RL5; every exclusion site is listed in F8.
- **F6. Report-only.** `Skips::ALL` on a One-Off: In Progress -> Done via T15 (`AllStagesSkipped`, `CleanupDone`, `AssignmentEndedDone`). FM may set skips only to ALL on a One-Off (`crates/pernix-rules/src/fields.rs`).
- **F7. Manuals.** Source under `src/pernix/` (generated per harness into `pernix/`). `src/pernix/skills/pernix-coordinator/SKILL.src.md`: description and Role say Spec only; `## Closeout` steps 3-10 hold the branch, PR, review, QA, verdict and merge flow; last line covers report-only One-Off. `src/pernix/agents/pernix-foreman.src.md`: "the assignees of One-Off items" (`## Role` intro), One-Off in sizing table, `## C traffic` answer wake and mid-run recipe both use `--to dispatch:<d> --type question`.
- **F8. One-Off Auto Merge exclusions (RL5).** Code read at `fdb78476`.
  - **X1** `crates/pernix-model/src/item.rs:67-79`: `auto_merge_resolved` returns false for a One-Off with an own value; `follows_default` is Spec-only. Doc comments `item.rs:40` ("Spec only"), `:67`.
  - **X2** `crates/pernix-rules/src/fields.rs:108-111`: `SetAutoMerge` checks `spec_only` (`SpecOnly { action: SetAutoMerge }`) before `human_only`.
  - **X3** `crates/pernix-rules/src/fields.rs:62-74`: `EditType` Spec -> One-Off by a non-H actor is refused `HumanOnly` when the Spec has an own Auto Merge value (it would be dropped).
  - **X4** `crates/pernix-rules/src/fields.rs:196-201`: `EditType` resets Auto Merge: to Spec unset, to One-Off `Some(false)`, event when an own value changes (auto-merge-default R1.5, DV4).
  - **X5** `crates/pernix-rules/src/transition.rs:65-75`, `:131-147`: create's H-only check for an explicit value runs only for a Spec; a One-Off create ignores `cmd.auto_merge`, stores `Some(false)` and writes no `auto-merge` event (auto-merge-default DV-PRE: `pernix item create --type one-off --auto-merge on` stores false silently).
  - **X6** `crates/pernix-store/src/item_io.rs:639-653`: legacy rule D3 maps a stored `false` without event to unset on a non-terminal Spec only; a One-Off `false` stays Off.
  - **X7** `crates/pernix-engine/src/core.rs:2186-2192`: `ItemView.auto_merge_setting` (own value and default) is sent on the UI listener for a Spec only. Doc comment `crates/pernix-model/src/wire.rs:162`, generated into `web/src/api/AutoMergeSetting.ts`.
  - **X8** `crates/pernix-engine/src/migrate.rs:355`: migrated One-Offs store `Some(false)`, Specs unset.
  - **X9** `web/src/item/Details.tsx:143`: the Auto Merge control renders for a Spec only; a One-Off shows plain text (auto-merge-default R5.4).
  - **X10** `web/src/form/SidePanels.tsx:242-259`, `:349`: the Approvals panel (Auto Merge radio) and the default read are Spec-only.
  - **X11** `web/src/form/state.ts:144-146`, `:175`, `:213-217`: create body forces `autoMerge: false` for a One-Off; edit base and edit diff (`set-auto-merge`) are Spec-only.
  - **X12** `web/src/system/AutoMergeDefault.tsx:27-28`, `crates/pernix-cli/src/cli.rs:506`: default text says "Spec items".
  - **X13** Manuals: `src/pernix/skills/pernix/SKILL.src.md:34` and `src/pernix/agents/pernix-foreman.src.md:128` say `--type one-off` exits 10 naming `SetAutoApprove` or `SetAutoMerge` (X3); pinned by `tests/unit/pernix-manuals.test.mjs:1340-1345`, `tests/unit/pernix-skill.test.mjs:105`.
  - **X14** `docs/architecture/store.md:18`, `:20`, `:36`: a One-Off always writes `autoMerge: false`; legacy rule Spec-only; One-Offs readable by an older daemon.
  - **X15** `web/e2e/fake/server.ts:227-238`, `:392-397`: the Playwright fake daemon resolves Auto Merge and sends `autoMergeSetting` for a Spec only; a One-Off `set-auto-merge` stores a bare bool.
  - Not exclusions: `crates/pernix-rules/src/flags.rs:93` and `deps.rs:266` (T14 `MergePermission`) already call `auto_merge_resolved`; `crates/pernix-cli/src/build.rs:663` and `:776` pass the value for any type; `crates/pernix-api` has no type check (`routes.rs` only serves the default); `web/src/item/approvals.tsx` menu reads `autoMergeSetting` for any type.

## Alignment with Product Vision

- One rule for every code-changing item: independent Code Review and QA before PR, merge per merge permission (ruling RL1 of auto-merge-default: review and requirement check always precede "ready").
- Coordinators coordinate, never write code (coordinator manual Role).
- No new item type, stage or board concept.

## Rulings

- **RL1 (human 2026-12-05, verbatim above):** One-Off goes to a coordinator; coordinator sends worker, then reviewer and QA; docs skipped.
- **RL2 (foreman brief):** LIVE ORCA FORBIDDEN. No test, gate or evidence step calls the real `orca`, `claude`, `agy`, `opencode`, talks to running pernixd or its socket, or touches the home pernix data dir or foreman state. Fakes only.
- **RL3 (foreman brief):** Report-only One-Offs keep current skip rules unless RL1 clearly covers them (Q2).
- **RL4 (foreman brief):** E1-E3, E5, E8, E9, PF10, PF13 and web bugs are fixed elsewhere. Rebase on main as they merge.
- **RL5 (human 2026-12-05, relayed by the foreman, verbatim):** "with Auto Merge on, a One-Off merges by itself after independent review, QA and green checks, like a Spec. This replaces my Q3 O1 ruling and NG2." Supersedes Q3 O1 and NG2; implemented by R9 in PR #76.

## Goals

- **G1.** Starting a One-Off starts a coordinator, not a worker that does the work itself.
- **G2.** A One-Off with no skips reaches PR with a pushed branch, recorded branch and head, an open PR, an independent Code Review report with verdict, and QA cases reviewed and run, with no doc phase.
- **G3.** A One-Off leaves PR and reaches Done the same way a Spec does: CI, foreman verdict, merge per merge permission, cleanup, assignment end.
- **G4.** Product docs, start path, coordinator manual and foreman manual describe the same One-Off flow.
- **G5.** Foreman's mid-run and answer-wake recipes reach C whether or not the dispatch named in the recipe is still active (E6).

## Non-goals

- **NG1.** Other e2e findings E1-E3, E5, E8, E9, PF10, PF13, web bugs. RL4.
- **NG2.** Auto Approve for One-Off (One-Off has no docs). Auto Merge for One-Off is in scope (RL5, R9).
- **NG3.** Doc phases, DAG or `pernix spec materialize` for One-Off. RL1.
- **NG4.** Web UI changes other than R9. Board stages and labels unchanged.
- **NG5.** Changes to the Spec flow, beyond shared manual text.

## Requirements

### Requirement 1: One-Off start prompt is a coordinator prompt

**User Story:** As the foreman, I want `pernix item start` on a One-Off to start a coordinator, so that the work goes through worker, review and QA. (RL1, E4)

#### Acceptance Criteria

1. WHEN `pernix item start` starts a One-Off THEN the prompt SHALL name the coordinator role, the `pernix-coordinator` skill, the item id and title, the doorbell line and the `PERNIX_AGENT`/`PERNIX_MODEL` prefix line.
2. WHEN `pernix item start` starts a One-Off THEN the prompt SHALL state that doc phases (requirements, design, tasks) are skipped and that C never writes code itself.
3. WHEN `pernix item start` starts a One-Off THEN the prompt SHALL NOT contain "Do the work the description asks".
4. WHEN either prompt renders THEN standards SHALL fold as today (spec-engine R7.3).
5. WHEN a Spec item starts THEN its prompt SHALL be byte-identical to today's.
6. WHEN a start is a restart of a One-Off (`--restart`, In Progress) THEN the prompt SHALL be the R1 prompt.
7. spec-engine R7.2 (`one_off_prompt_unchanged`) SHALL be superseded by this requirement; `pernix-engine/tests/prompt.rs` and `pernix-cli/tests/item_start.rs` SHALL pin the new text.

### Requirement 2: Coordinator dispatches the One-Off worker

**User Story:** As C of a One-Off, I want one worker to do the described work and hand back a pushed branch, so that the item can leave In Progress. (RL1, E4)

#### Acceptance Criteria

1. WHEN C of a One-Off starts THEN the coordinator manual SHALL direct it to skip `## Spec phases` and `pernix spec materialize`, and dispatch one implementation worker through Orca orchestration.
2. WHEN C dispatches the One-Off worker THEN the worker brief SHALL carry the item description, the standards, and the steps: work on a branch, commit, push.
3. WHEN the worker reports `worker_done` THEN C SHALL `pernix worker dispose <dispatch>` first, then record the branch (`pernix item branch`) and the pushed head (`pernix item pushed`), open the PR (`gh pr create`), and move the item to code-review, unless Q1 rules the worker does these.
4. IF the item skips Code Review THEN the move SHALL go to the next unskipped stage (`next_stage`), as for a Spec.
5. WHEN the worker fails THEN C SHALL follow the coordinator manual's worker-failure rules (retry, third failure to the foreman).
6. The board SHALL refuse T7 for a One-Off without recorded branch and head, as today.

### Requirement 3: Independent Code Review and QA for One-Off

**User Story:** As the human, I want One-Off code reviewed and QA'd by agents other than the implementer, so that One-Off changes meet the Spec bar. (RL1, E7)

#### Acceptance Criteria

1. WHEN a One-Off enters code-review THEN C SHALL start an independent Code Review agent per coordinator manual `## Closeout` step 5 (`pernix-review` skill, `pernix review record`; the reviewer's own move only on `changes-requested`, C's move after a pass, amended 2026-12-07, v0.0.8 e2e R4-9), started in the same turn as the move to code-review (R4-3).
2. WHEN a One-Off enters qa THEN C SHALL start a case author and a second, different QA agent per `## Closeout` step 6.
3. WHEN review or QA sends the item back to In Progress THEN C SHALL start a rework worker with findings verbatim, push, `pernix item pushed`, and return through Code Review, per `## Closeout` step 7.
4. The reviewer and both QA agents SHALL be neither C nor a worker that implemented the item; the QA runner SHALL not be the case author.
5. WHEN a One-Off's latest review round has a report with verdict pass on the item head THEN T9 SHALL accept C's move (AS, FM or H; amended 2026-12-07, v0.0.8 e2e R4-7, R4-9: the reviewer only records).

### Requirement 4: PR, verdict, merge and Done for One-Off

**User Story:** As the foreman, I want One-Off PRs to close exactly like Spec PRs, so that I run one recipe. (RL1, G3)

#### Acceptance Criteria

1. WHEN a One-Off is in PR THEN C SHALL read checks, ask the foreman for the verdict, and rework on `changes`, per `## Closeout` steps 8-9.
2. WHEN the foreman decides a One-Off merge THEN it SHALL apply the same merge-permission rule as for a Spec, reading `autoMerge` and `pr.permission` from `pernix item show <id> --json`.
3. WHEN a One-Off PR merges THEN C SHALL send its final `worker_done`, and the foreman SHALL run the same cleanup, `pernix item end`, `pernix item move --to done` steps as for a Spec.
4. C's final `worker_done` subject SHALL name the item type correctly (not "spec" for a One-Off).

### Requirement 5: Report-only One-Off

**User Story:** As the foreman, I want report-only One-Offs handled without code review, QA or PR, so that research items stay cheap. (RL3)

#### Acceptance Criteria

1. IF a One-Off has `Skips::ALL` THEN the board SHALL keep T15 (In Progress -> Done) and its pres unchanged.
2. IF a One-Off has `Skips::ALL` THEN its start and manual flow SHALL follow the Q2 ruling: coordinator plus worker with no review, QA or PR (Q2 option a), or today's direct assignee (Q2 option b).

### Requirement 6: Board stage rules

**User Story:** As the implementer of this spec, I want board rules changed only where the One-Off flow needs it, so that nothing else moves.

#### Acceptance Criteria

1. The transition table T1-T18, preconditions and actor sets SHALL stay unchanged unless Q1 rules the worker records branch, push and the T7 move.
2. WHEN a fake-backed test drives a One-Off with no skips through Planned -> In Progress -> Code Review -> QA -> PR -> Done using the actors of R2-R4 THEN every move SHALL succeed, and a T9 attempt before a passing review report SHALL fail `ReportPresent`.

### Requirement 7: Foreman reaches C after a dispatch ends (E6)

**User Story:** As the foreman, I want my answer and mid-run messages to reach C after the dispatch I addressed finished, so that instructions are never refused `dispatch_inactive`.

#### Acceptance Criteria

1. WHEN the foreman sends a mid-run instruction to C THEN the foreman manual recipe SHALL address C in a way Orca accepts while C's terminal is live, whether or not the addressed dispatch is still active.
2. WHEN the foreman wakes C with an answer (`## C traffic`, `FOREMAN: answer <msg_id>`) THEN the recipe SHALL follow R7.1. Superseded 2026-12-08 (v0.0.11 e2e R7-3): the foreman answers with one `orca orchestration reply --id <msg_id>`, which wakes C; no second send.
3. WHEN the recipe's send fails THEN the manual SHALL name the next step (halt rule), never a retry loop.
4. The fix SHALL be shown correct against the Orca CLI's documented addressing, without calling the real `orca` (RL2).

### Requirement 8: Docs and manuals in step

**User Story:** As any agent reading Pernix docs, I want one description of the One-Off flow, so that manuals, prompt and product docs agree.

#### Acceptance Criteria

1. The coordinator manual (`src/pernix/skills/pernix-coordinator/SKILL.src.md`) description, Role and flow SHALL cover Spec and One-Off items; its One-Off path SHALL reuse `## Closeout` steps, not copy them.
2. The foreman manual (`src/pernix/agents/pernix-foreman.src.md`) SHALL describe one coordinator per Spec or One-Off item and drop "the assignees of One-Off items".
3. The `pernix` skill (`src/pernix/skills/pernix/SKILL.src.md`) SHALL say nothing that contradicts R1-R5.
4. Generated harness copies under `pernix/` SHALL be regenerated by the existing build script, never hand-edited; the existing manual checks SHALL stay green.
5. The product requirements and design docs named by Q4 SHALL state the One-Off flow of R1-R5.

### Requirement 9: One-Off Auto Merge

**User Story:** As the human, I want Auto Merge on to let a One-Off merge by itself after independent review, QA and green checks, so that One-Off and Spec PRs close the same way. (RL5)

#### Acceptance Criteria

1. WHEN any actor reads a One-Off THEN `autoMerge` SHALL be the item's own value, else the Auto Merge default, exactly as for a Spec (auto-merge-default R3.1); `Item::auto_merge_resolved` and `follows_default` SHALL not depend on item type (X1).
2. WHEN rules compute the `WaitingHuman/MergePermission` flag or T14 `Pre::MergePermission` for a One-Off THEN they SHALL use the R9.1 value; no other precondition, gate or flag SHALL change (auto-merge-default R4).
3. WHEN H sends `SetAutoMerge` (on, off, Use default) on a One-Off THEN the board SHALL accept it with the stored value and history of auto-merge-default R1.3; IF the actor is not H THEN it SHALL be refused `HumanOnly { action: SetAutoMerge }`; `SpecOnly` SHALL no longer be returned for `SetAutoMerge` (X2).
4. WHEN a One-Off is created without a value THEN it SHALL be stored unset; WHEN created with a value THEN the value SHALL be stored with its `auto-merge` event, and only H may give one, as for a Spec (X5).
5. WHEN `EditType` changes the type THEN the stored Auto Merge value SHALL stay unchanged and no `auto-merge` event SHALL be written; `EditType` SHALL no longer be refused for an own Auto Merge value (X3, X4). Supersedes auto-merge-default R1.5 and DV4.
6. WHEN a non-terminal One-Off stored `autoMerge: false` with no `auto-merge` history event loads THEN it SHALL load unset, the D3 rule extended to One-Off; a One-Off `false` backed by an event, and every sealed or terminal item, SHALL keep Off (X6). Migration SHALL store One-Offs unset (X8).
7. WHEN the UI listener serves a One-Off THEN it SHALL carry `autoMergeSetting` as for a Spec; the CLI listener SHALL carry only `autoMerge` (X7).
8. WHEN H views or edits a One-Off THEN item detail and the create and edit forms SHALL offer On, Off and Use default and send the same commands and create body as for a Spec (auto-merge-default R5.1-R5.3); R5.4 SHALL be superseded (X9-X11, X15).
9. WHEN `pernix item auto-merge <id>` or `pernix item create --type one-off --auto-merge` runs THEN the CLI SHALL behave as for a Spec, with no CLI code change beyond help text (X5, X12).
10. IF a One-Off has `Skips::ALL` THEN R9 SHALL change nothing else for it: it has no PR, T15 is unchanged and T14 never runs (R5).
11. Default and manual text SHALL name Spec and One-Off items (X12, X13); `docs/architecture/store.md` SHALL state the R9 stored forms (X14).
12. Tests SHALL pin R9.1-R9.8 in rules, model, store, engine, CLI and web unit tests, fake-backed (RL2); tests pinning the old One-Off behaviour SHALL be updated, not deleted, so each still pins a rule.

## Non-Functional Requirements

### Code Architecture and Modularity
- Prompt change stays in `start_prompt`. No new item type, stage, command or route.
- Manuals reuse existing sections; no duplicated recipe text.

### Performance
- None beyond today's start path.

### Security
- No new credential use. `gh` use in the manuals unchanged.

### Reliability
- Tests fake-backed only (RL2). Timing-dependent tests only for a high-value signal.
- R9 storage: a One-Off without an own value writes no `autoMerge` key, which an older daemon on another clone cannot read (read-side only, as for a Spec, auto-merge-default design D13a). Same rule as today: upgrade `pernix` and `pernixd` together on every clone. Wire shape unchanged, so no `PROTOCOL` bump.
- Existing Spec start, prompt and closeout tests stay green.

### Usability
- Manual text terse, one step per line, exit codes named, as today.

## Open questions

1. [x] **Q1. Who records branch, push, PR and the code-review move?** Brief: the worker. Board (F4): only AS, FM, H may `RecordBranch`, `RecordPush` and run T7; a C-dispatched worker holds none. O1 (recommended): worker branches, commits, pushes, reports SHA; C records `pernix item branch`/`pushed`, opens PR, moves to code-review, as in Spec `## Closeout` steps 3-4. No board change. O2: give the worker these rights, a board rule change (new role or AS delegation). **Ruling (foreman 2026-12-05): O1.** Worker branches, commits, pushes; C records branch/pushed, opens the PR and moves to code-review, as Spec Closeout steps 3-4; no board change.
2. [x] **Q2. Report-only One-Offs (`Skips::ALL`).** RL1 says "one-off items still go to a coordinator" without exception, but "then reviewer and QA" does not apply when all stages are skipped. O1: coordinator plus one worker, then T15 to Done. O2 (RL3 default): keep today's direct assignee prompt for report-only. **Ruling (foreman 2026-12-05): O2.** Report-only One-Offs keep today's direct prompt; R5 follows option b.
3. [x] **Q3. Auto Merge for One-Off.** Brief: "PR and merge per the Auto Merge setting". F5: One-Off resolves `autoMerge` false always, so every One-Off merge waits for `pr.permission` or the human. O1 (recommended, NG2): keep it. O2: let One-Off follow the Auto Merge default / own value (store, rules, CLI and web change, auto-merge-default R1.5/DV4 revisited). **Ruling (foreman 2026-12-05): O1.** One-Off autoMerge stays false. **Superseded by RL5 (human 2026-12-05): O2, implemented by R9.**
4. [x] **Q4. Which "product requirements and design docs"?** No product-level requirements or design doc is in the repo; the auto-merge-default spec cites charter (foreman plan.md), proposal.md and research/workflow-model.md, which live in foreman state this spec may not touch (RL2). In-repo candidates: `docs/architecture/assignee-start.md`, `docs/architecture/spec-engine.md`, and an amendment note in this spec superseding spec-engine R7.2 and model-rules R6 text. Name the files to update. **Ruling (foreman 2026-12-05):** update `docs/architecture/assignee-start.md` and `docs/architecture/spec-engine.md`, plus a supersede note in this spec (supersedes spec-engine R7.2).
