---
status: approved
createdAt: 2026-11-28T10:49:49Z
updatedAt: 2026-11-28T11:00:32Z
approvedAt: 2026-11-28T10:54:56Z
---

# Requirements: manuals-on-board

**Spec ID:** 2026-11-28-manuals-on-board
**Author:** architect worker, task_5dc58b68e14f

## Introduction

Breakdown row M2 (`manuals-on-board`) of foreman proposal.md §4, plan P77. Verbatim scope: "Port the orca-spec-workflow foreman and coordinator manuals onto `pernix` verbs: gates as approvals, threads on items, no plan.md or registry.md. Live cases on Claude, OpenCode and agy." Files: `src/pernix/agents/`, `src/pernix/skills/`, `pernix/` (generated), `tests/unit/`, plus three manual-test files under `docs/test-cases/product/` (R16).

Sources ported (read-only): `spec-workflow-orca` 1.5.0 (claude-marketplace `origin/main` `04f90f9`): agent `orca-spec-foreman` (`agents/orca-spec-foreman.src.md`, `.agy.src.md`) and skill `orca-spec-workflow` (`SKILL.src.md`, `SKILL.agy.src.md`, `references/supervised.md`, `references/resume.md`, `resume.agy.md`). Local claude-marketplace `main` is at 1.4.5; 1.5.0 exists only on `origin/main` and in the installed plugin cache. Design records the sha256 of each source read.

Builds on main `6c96d64` (M1 plugin-skill #35). Contracts used, all merged: M1 `pernix` skill (reach, claim, items, docs, threads, gates, doorbell, exit codes, Never), cli (forms, `--json`, `--key`, exit codes), watch + watch-doorbell (`--drain`, doorbell text, L1-L10), engine-api (foreman derived from Orca runs, D1), assignee-start (`item start` runs `worker-start` in the caller, start requests), spec-engine (`spec render|validate|materialize|event|status`, `worker dispose|sweep|rm-worktree`, coordinator = Spec assignee, RL1), migrate (`foreman run:` and `log.md` not migrated).

BINDING CHANGE (human rulings 2026-11-27): no Monitor, no inbox watcher, no re-arm duty, no checkpoint timer run by the agent, no `run_in_background` watch. Human: "I am keep on moving away from requiring the agent to mount a `Monitor`. Not all agents support it and it has a timeout before which it needs to be re-armed." Agents wake on Orca's native wake per mail message and on the pernixd doorbell, then run `pernix watch --drain`. Every old timer duty hangs off a wake or is dropped (Duty map). Human reads threads only: kept, on Pernix item threads.

Interpretations (reviewer may strike):
- I1. New names `pernix-foreman` (agent) and `pernix-coordinator` (skill), so an install beside `spec-workflow-orca` has no name collision (M1 Q2 precedent).
- I2. Gate questions disappear as threads: a doc gate is the doc's approval state on the item (WM §1.11). Threads carry discussion, product changes and outcomes only.
- I3. `held/` posts are dropped: a failed post is retried at the next wake with the same `--key`. A lost post loses no gate, because gates are board state the human sees in the UI (Needs you).

## Alignment with Product Vision

- Charter end goal: one plugin houses all of orca-spec-workflow, "adjusted where the platform handles things better". The board replaces plan.md and registry.md.
- K1, K12, K13: items, history, threads on the board replace plan, log and dashboard threads.
- K5, K6: Code Review via `pernix-review` + `review record`; QA via `qa *`, by agents other than the implementer.
- K11: Auto Approve docs approved by the foreman after reading; others wait for the human (UI or verbal quote).
- K14, K15: every manual step is a `pernix` or Orca CLI call; watch without terminal send.
- K22: foreman drives implementation without per-step human approval.
- Human 2026-11-27: no Monitor anywhere (BINDING CHANGE).

## Goals

- **G1.** `pernix-foreman` agent and `pernix-coordinator` skill emitted for Claude, OpenCode and agy (R1).
- **G2.** No emitted manual tells an agent to use a Monitor, an inbox watcher, a re-arm, a checkpoint timer, a background watch, sleep or polling (R2).
- **G3.** Both manuals act only on two wakes, Orca mail and the pernix doorbell, plus a human-started turn; every old timer duty sits on a wake or is dropped, per the Duty map (R3, R4).
- **G4.** No manual reads or writes plan.md, registry.md, log.md, `held/`, a spec journal or an old plugin script; board items, history, approvals and threads carry that state (R5, R7, R9).
- **G5.** The human is reached only on item threads; the human-reads-threads contract holds (R6).
- **G6.** Every `pernix` command, flag and exit code a manual names exists in `crates/pernix-cli`, checked by reading sources as text; no manual contradicts the M1 `pernix` skill (R14, R15).
- **G7.** One written manual-test checklist per harness for the human; automated tests use fakes and text only (R16, R17).

## Non-goals

- **NG1.** Any change under `crates/`, `Cargo.*`, `xtask/`, `web/`. A manual need that requires a CLI change stops and asks the coordinator (Q2 is one).
- **NG2.** Cutover, `pernix migrate` run, deletion of plan.md and registry.md. M3.
- **NG3.** Changes to `spec-workflow-orca` or any file in claude-marketplace.
- **NG4.** M1 follow-ups FU2, FU3, "my open items" SessionStart hook, PreCompact hook. Plan Candidates.
- **NG5.** Changes to the M1 `pernix` skill, `pernix-review`, hooks or bootstrap, except where R14 finds a contradiction (then ask).
- **NG6.** Ports of `setup-spec-orca` (becomes `pernix init`, not built), `install-orca-foreman-alias`, `findings-orca-1.4.203.md`, `maintaining.md`. Not in row M2.
- **NG7.** Codex doorbell support. watch-doorbell NG6, L1.
- **NG8.** Running any live case. Workers never run live Orca (R16, R17).
- **NG9.** A project page, charter or standing-rulings route. W4 follow-up (plan Candidates). Q3 covers the gap.

## Definitions

- **Manual.** One emitted file: `pernix/agents/pernix-foreman.md`, `pernix/opencode/agents/pernix-foreman.md`, `pernix/agy/agents/pernix-foreman.md`, and each `pernix-coordinator` skill tree (`pernix/skills/pernix-coordinator/`, `pernix/opencode/skills/pernix-coordinator/`, `pernix/agy/skills/pernix-coordinator/`, all files in it).
- **Foreman (FM).** Root coordinator of an Orca run (engine-api R4.6, D1). Runs `pernix-foreman`.
- **Coordinator (C).** Assignee of a Spec item, started by `pernix item start` (spec-engine RL1). Runs `pernix-coordinator`.
- **Mail wake.** Orca's native wake on an orchestration message (`worker_done`, `question`, `escalation`, `status`). Handled by `orca orchestration check`.
- **Doorbell wake.** An Orca message from `pernix` with the Doorbell text (M1 Definitions). Handled by `pernix watch --drain`.
- **Human-started turn.** Typed input that is neither a mail wake, a doorbell wake, a dispatch preamble nor a `continue` nudge.
- **Wake section.** The `##` section of a manual that lists what to do on each wake.
- **CLI form, Doorbell text.** As M1 Definitions.
- **Exit family.** The exit table in `crates/pernix-cli/src/exit.rs` for a command: global (`Local`, error kinds), `item start` (`Start`), `worker` (`Worker`), `spec` (`Spec`), `migrate`.

## Duty map

Every duty the 1.5.0 manuals ran on a timer, a watcher line or a file. `Wake` names where it now hangs: `mail` (mail wake), `bell` (doorbell wake), `human` (human-started turn), `event` (inside handling of a named message or line), `resume`. `Dropped` says why.

| Id | Old duty (1.5.0) | New | Hangs off / why dropped |
|---|---|---|---|
| D1 | Arm inbox Monitor / agy `orca-inbox-tail` (`inbox-watch.sh --checkpoint 25 --threads both|author`) | none | Dropped: ruling. Mail wakes natively; board events ring the doorbell. |
| D2 | Re-arm Monitor on exit, stop or timeout; "armed test" after compaction | none | Dropped: nothing is armed. |
| D3 | `thread <th> …` watcher lines (C threads, own threads, `gone`) | `pernix watch --drain` lines `thread-open`, `thread-post`, `thread-state` | bell |
| D4 | `checkpoint N` → `task-list --brief --json` | none | Dropped: status is read on demand (`pernix item list`, `pernix spec status`). |
| D5 | `checkpoint N` → dispose sweep | `pernix worker sweep --run <run>` | mail (after `check` is empty, as 1.5.0 already did per wake). Checkpoint copy dropped. |
| D6 | `checkpoint N` / every wake → plan start sweep (HOLD whose `start` is met, NEEDS-GO met) | `pernix item list --json`, `pernix item start <id>` | bell (`status` line of a blocker to Done; start-request line), mail (`worker_done`), resume |
| D7 | `checkpoint N` / `dash ok` / ≥ 60 s → retry `held/` posts and deferred thread opens (`thread-gates.sh pending`) | same `pernix thread …` command, same `--key` | mail or bell: next wake of either kind (I3). `held/` files dropped. |
| D8 | `checkpoint N orca unreachable` (idle outage detection) | `orca status --json` in resume | Dropped as a timer: an outage is found at the next wake (`check` fails) or human-started turn. Limit LM1. |
| D9 | `inbox-watch: dash unavailable` / `dash ok` lines | `pernix daemon status`; on exit 3 `pernix daemon start` once (M1 Reach) | event (any `pernix` call exiting 3) |
| D10 | Supervised C `--asks-file pending-asks` + watcher `answer <msg>` lines | per Q1 | mail (rec O2) |
| D11 | Thread reconciliation after compaction or restart (`thread list --all`, `unseen` replay) | `pernix watch --drain` (cursor replay), `pernix item show <id> --json` | resume |
| D12 | registry.md row per spawn, status flips `pr-open|done|abandoned` | assignment record written by `pernix item start`; item status | event (start receipt); no file |
| D13 | plan.md Queue `NEEDS-GO` / `HOLD`+`start` / `DISPATCHED`, Candidates, Human-owned, `ruling:`, `thread:` | Draft item; Planned + `pernix item dep add --until`; started item; Draft item; `pernix item start <id> --human`; `pernix item ruling`; item thread | event; no file |
| D14 | log.md item lines | item history (written by the daemon) | automatic; non-item lines per Q4 |
| D15 | Notice thread (`foreman: done — …` open then close) | reply on the item's open thread, else `pernix thread open` + `pernix thread resolve`; Done status | event (`worker_done`, merge) |
| D16 | `dispose-worker.sh <d>|sweep|rm-worktree` | `pernix worker dispose|sweep|rm-worktree` | mail (`worker_done`) |
| D17 | Doc gate ask, `gate-create`/`gate-resolve`, `thread-gates.sh open|decide|reopen` | `pernix doc submit`, `pernix doc approve`, doc state on the item | bell (`doc`, `changes-requested` lines) |
| D18 | spec `journal.md` (`journal-append.sh`, `supervised` ids line) | item history; own dispatch and task ids from the assignment record (`pernix item show <id> --json`) | automatic |
| D19 | `render-task-spec.sh`, `validate-dag.sh`, `materialize-dag.sh`, `dag-event.sh`, `dag-map.json` | `pernix spec render|validate|materialize|event|status` | event (A's or worker's `worker_done`) |

Limits recorded (closeout repeats them):
- **LM1.** No timer: an idle agent learns of an Orca restart, lost run binding or dead worker only at its next wake or human-started turn. Dead workers also raise `attention` lines (assignee-start), which ring the doorbell.
- **LM2.** OpenCode and agy take a wake only at turn end (watch-doorbell L4); agy may prompt before running `orca` (L5).
- **LM3.** A post that failed and was not retried before a compaction is lost (I3). Gates are unaffected.

## Requirements

### Requirement 1: Manuals exist on all harnesses

**User Story:** As the human, I want the foreman and coordinator manuals in the `pernix` plugin on Claude, OpenCode and agy, so that the workflow runs from one plugin.

#### Acceptance Criteria

1. WHEN `node scripts/build.mjs` runs THEN it SHALL emit agent `pernix-foreman` from `src/pernix/agents/pernix-foreman.src.md` and skill `pernix-coordinator` from `src/pernix/skills/pernix-coordinator/SKILL.src.md` for `claude`, `opencode` and `agy`, with body-only overrides (`*.agy.src.md`, `*.opencode.src.md`) only where design shows a harness needs different text.
2. WHEN `node scripts/build.mjs --check` runs on the committed tree THEN it SHALL exit 0.
3. The `pernix-foreman` description SHALL say: start directly as a primary agent in Claude Code, OpenCode or Antigravity; never delegate to it.
4. The `pernix-coordinator` description SHALL name its triggers: being the coordinator (assignee) of a Pernix Spec item, the start prompt's first line `You are the coordinator (assignee) of Pernix Spec item`, or driving a Spec item through requirements, design, tasks and implementation. It SHALL be model-invocable. Length 1-1024 chars.
5. Each emitted `SKILL.md` and agent file SHALL be at most 24 000 bytes; longer text SHALL move to reference files beside `SKILL.md`, each named from the skill body.
6. `src/pernix/VERSION` SHALL be one patch above main's `0.0.3`.

### Requirement 2: No Monitor, watcher, re-arm, timer or polling

**User Story:** As the human, I want no agent told to mount a Monitor or keep anything running, so that agents without a Monitor work and nothing times out.

#### Acceptance Criteria

1. WHEN tests run THEN no manual SHALL contain (case-insensitive) `Monitor`, `re-arm`, `rearm`, `arm a watch`, `arm the watch`, `run_in_background`, `persistent: true`, `inbox-watch`, `orca-inbox-tail`, `checkpoint`, `check --wait`, `BypassSandbox` or `WaitMsBeforeAsync`, except one line in each manual's `## Never` section that forbids a Monitor and a background watch.
2. WHEN tests run THEN every `pernix watch` in a manual SHALL carry `--drain` or `--help` in the same command.
3. Each manual SHALL say: between wakes end the turn with nothing running; no sleep, no loop, no polling.
4. Each manual's `## Never` section SHALL forbid running bare `pernix watch` (the stream) and SHALL say why: it blocks the turn and needs re-arming.

### Requirement 3: Wakes

**User Story:** As a foreman or coordinator, I want one rule per wake, so that I act on every event and stay idle otherwise.

#### Acceptance Criteria

1. Each manual SHALL have a wake section with exactly three entries: mail wake, doorbell wake, human-started turn.
2. Mail wake SHALL say: run `orca orchestration check --full --json`, handle every message, run it again until it returns none, then `pernix worker sweep --run <run>` (D5), then retry any failed post (D7), then end the turn. IF `check` fails THEN follow the resume restart procedure (R13).
3. Doorbell wake SHALL say: run `pernix watch --drain`, handle each printed line by its `<kind>`, drop lines whose `<item> <key>/<group>` repeats, stop at `pernix: caught up`; then retry any failed post (D7). The subject it quotes SHALL equal the Doorbell text byte for byte.
4. The foreman manual SHALL name a handling rule for each `<kind>` it acts on: `created`, `status`, `doc`, `changes-requested`, `thread-open`, `thread-post`, `thread-state`, `review`, `qa`, `pr`, `dag`, `attention`; and say other kinds are read and need no action. The coordinator manual SHALL do the same for `doc`, `changes-requested`, `thread-open`, `thread-post`, `thread-state`, `dag`, `override`, `attention`.
5. Human-started turn SHALL be answered in the terminal in plain full sentences; later news SHALL go to an item thread (R6).
6. Each manual SHALL say OpenCode and agy take wakes at turn end (LM2) and Codex gets no doorbell (NG7), with no workaround.
7. Board subscriptions SHALL be stated: the foreman watches by board query, set once with `pernix watch --board --drain` (optionally `--project <key>` or `--repo <key>`); the coordinator is auto-watched on its item (assignee) and adds nothing.

### Requirement 4: Duty map conformance

**User Story:** As the reviewer, I want every old timer duty placed or dropped, so that nothing silently stops happening.

#### Acceptance Criteria

1. Every duty D1-D19 that applies to a role SHALL appear in that role's manual where the Duty map says (its new command in the named wake section or event handler), or SHALL be absent when the map says dropped.
2. WHEN tests run THEN a table-driven test SHALL hold one row per duty with the manual(s), the section and the command string to find (or, for a dropped duty, the old marker words to be absent: R2.1 words, `task-list --brief`, `held/`, `pending-asks`, `thread-gates.sh`, `dispose-worker.sh`).
3. Design SHALL list, per duty, the exact section heading and command string the test pins.

### Requirement 5: Board replaces plan, registry, log and held files

**User Story:** As the human, I want the foreman to keep its state on the board, so that plan.md and registry.md can be deleted in M3.

#### Acceptance Criteria

1. WHEN tests run THEN no manual SHALL contain `plan.md`, `registry.md`, `log.md`, `held/`, `journal.md`, `journal-append`, `dash-call.sh`, `dash.mjs`, `ORCA_SPEC_SCRIPTS`, `ORCA_SPEC_MAX_WORKERS`, `.orca-spec-foreman`, `.claude/orca-spec/runs`, `dag-map.json` or any `*.sh` name of the old `scripts/dag/` tree.
2. The foreman manual SHALL map each plan concept (D13) to its board form: proposal awaiting go = `pernix item create … --status draft` (human-asked work: `--status planned`); hold with a start condition = Planned + `pernix item dep add <id> <target> --until <start|implement|merge>`; dispatched = started item; candidate = Draft item; human-owned = `pernix item start <id> --human`; human ruling = `pernix item ruling <id> --quote "<verbatim>"`; thread field = item thread.
3. The foreman manual SHALL say registry rows are the assignment records `pernix item start` writes (D12), read with `pernix item show <id> --json`; it never copies dispatch ids, handles or timestamps elsewhere.
4. The foreman manual SHALL say item history replaces log lines for items (D14) and SHALL follow Q4 for non-item events.
5. The foreman manual SHALL state where its run id and standing rulings live per Q3; whatever Q3 rules SHALL hold no item, spawn or plan state.
6. The foreman manual SHALL keep the routing table (breakdown first, Spec item, One-Off item, Draft item for later work, answer from the board) with each vehicle named as an item type or action.
7. The foreman manual SHALL keep spec sizing and breakdown: proposals as Draft items with `isBlockedBy` edges; parallel only for disjoint files; dependency order through `pernix item dep add`; one thread on the parent proposal item listing the breakdown.

### Requirement 6: Reaching the human on item threads

**User Story:** As the human, I want to read only item threads, so that I never watch a terminal.

#### Acceptance Criteria

1. Each manual SHALL say: no human reads the terminal, orchestration messages, asks or notifications; the only way to reach the human is an item thread (`pernix thread open`, `pernix thread reply`); built-in question tools (AskUserQuestion, OpenCode `question`) are never used.
2. The foreman manual SHALL say: one topic per thread; before opening, read the item's threads (`pernix item show <id> --json`) and reply in an open thread on the same topic; a topic with no item gets one (Draft One-Off, or `--human` for an action only the human can take: `orca repo add`, a restart, a Windows run).
3. Every opener SHALL start `Background:` (3-5 plain sentences for a reader with no context, no tokens, no data-dir paths); every post SHALL be plain full sentences; `--needs-reply` SHALL be set only on a post that asks the human something.
4. Outcomes (D15) SHALL go to the item's open topic thread, else a new thread opened and resolved in the same turn; progress SHALL NOT be posted (history records it).
5. The coordinator manual SHALL say C opens a human-facing thread only on the foreman's directive (Q1), on its own item, and never relays thread content to another channel.
6. Each manual SHALL define product change verbatim from 1.5.0 (new user-visible command, flag, page or output; dropping or weakening an approved requirement; changing a standing human ruling; new external dependency; scope beyond the goal) and what is not one.
7. A failed post (exit 3 after one `pernix daemon start`, or exit 18) SHALL be retried at the next wake with the same `--key` and `--body-file` (D7, I3); exit 17 SHALL shorten the body; exit 2, 10, 15 SHALL fix the command.

### Requirement 7: Gates as approvals

**User Story:** As the human, I want doc gates to be the doc's approval on the item, so that the foreman cannot approve what I kept for myself.

#### Acceptance Criteria

1. The foreman manual SHALL say: on a `doc` line for a submitted doc, read the doc against the item's description, earlier approved docs and rulings; IF the doc is in the item's Auto Approve set THEN `pernix doc approve <id> <doc> --via auto-approve`, or record its objections as notes (`pernix item note <id> <file> --lines <A-B> --body-file <f>`) and send them with `pernix item request-changes <id> <file>`; IF NOT THEN do nothing (it waits for the human, flag `waiting: human`).
2. The foreman manual SHALL say: a verbal approval from the human in a human-started turn is recorded with `pernix doc approve <id> <doc> --via verbal --quote "<verbatim>"`; never otherwise.
3. The foreman manual SHALL say: only the human edits Auto Approve, Auto Merge and skips on code-changing items (`pernix item auto-approve`, `pernix item auto-merge`, `pernix item skips` are never run by the foreman except skips on report-only One-Offs).
4. The coordinator manual SHALL say: after A's `worker_done`, C reviews the doc itself; fails → new task to A with objections verbatim; passes → `pernix doc upload <id> <doc> <path>` then `pernix doc submit <id> <doc>`; then end the turn; the approval or change request arrives as a `doc` or `changes-requested` line (D17).
5. The coordinator manual SHALL say: on `changes-requested`, run the line's `read:` command (`pernix item notes <id> <file>`) and send the notes verbatim to A; on approval of `tasks`, run `pernix spec materialize <id>`.
6. No manual SHALL contain `gate-create`, `gate-resolve`, `ask --resume` (except per Q1) or a doc status flip by editing frontmatter.
7. Third review or QA rejection and DAG cap (`waiting: foreman`): the foreman manual SHALL name `pernix spec event <id> override` and `pernix item override` with a required reason, used only within its authority, else a thread to the human.

### Requirement 8: Foreman starts and supervises items

**User Story:** As the human, I want the foreman to start ready items and handle their workers, so that work flows without plan sweeps.

#### Acceptance Criteria

1. The foreman manual SHALL start a Spec or One-Off item with `pernix item start <id>` (the CLI runs `worker-start` with placement and records the assignment), and SHALL say: never `orca orchestration worker-start` for an item; never `--worktree current` for an item.
2. The foreman manual SHALL handle `item start` exits 20, 21, 22 as defined in `exit.rs` (`StartFailed`, `StartedNotRecorded`, `LimitReached`), and SHALL say `--force` and `--capacity-override` need a clear human instruction, an urgent request or a blocker.
3. WHEN a start-request line arrives (UI Start) THEN the foreman SHALL run `pernix item start <id>` unless a rule refuses, then reply on the item if refused.
4. WHEN a `status` line moves an item to Done, or a `worker_done` arrives THEN the foreman SHALL list Planned items (`pernix item list --json`) and start those whose blockers are clear and whose start the human approved (D6).
5. On `worker_done` of an item's worker the foreman SHALL, in order: `pernix worker dispose <dispatch>`; read the item (`pernix item show <id> --json`); report the outcome (R6.4); start sweep (R8.4).
6. The foreman manual SHALL keep the halt rule (malformed message, board contradicts Orca, C unresponsive → thread to the human, wait, no takeover) and the mid-run instruction (`orca orchestration send --to dispatch:<d> --type question --subject "FOREMAN: <topic>"`; C replies `ack`).
7. The foreman manual SHALL keep the PR verdict: on a `pr` line or C's verdict question, check the diff against approved docs (`gh pr view`, `gh pr diff`, `gh pr checks`), record `pernix pr verdict <id> <approved|changes>`, merge with `gh pr merge <n> --squash` only when checks are green and merge permission holds per Q7; never `--admin`; never merge with failing or pending checks.
8. The foreman manual SHALL keep "every spawn its own fresh worktree" and "all through the `orca` or `pernix` CLI: no raw `git worktree`, no ad-hoc PTY, no non-Orca subagent".

### Requirement 9: Coordinator spec phases on `pernix` verbs

**User Story:** As a coordinator, I want each phase as `pernix` commands, so that docs, approvals and history live on my item.

#### Acceptance Criteria

1. The coordinator manual SHALL keep the role: C coordinates; architects (A) write docs, workers write code; C never writes code, docs or specs.
2. The coordinator manual SHALL start: `orca status --json`, `orca orchestration run-create`, `orca orchestration run-use`, `pernix item show <id> --json`; no `mkdir` of a spec dir beyond what `pernix spec render --spec-dir` needs, no journal.
3. For each phase in `requirements`, `design`, `dag` the manual SHALL render A's brief with `pernix spec render --phase <phase> --spec-dir <dir> [--goal <text>]` (local, no item id) and dispatch it with `orca orchestration task-create` + `orca orchestration worker-start` (phase 1 `--worktree current --keep-open`; later phases reuse A's terminal with `--terminal <handle>`).
4. Before submitting `tasks`, C SHALL run `pernix spec validate <tasks.md>` and send any error to A.
5. A doc decision that changes an approved doc SHALL take the revision route: new version via A, `pernix doc upload`, `pernix doc submit` (the daemon resets the approval).

### Requirement 10: Coordinator implementation

**User Story:** As a coordinator, I want the DAG run by `pernix spec` commands, so that verify minting, rework and the cap never depend on my judgment.

#### Acceptance Criteria

1. The coordinator manual SHALL fill slots from `orca orchestration task-list --ready --brief --json` up to the live-worker cap; design names the cap's source (replacing `ORCA_SPEC_MAX_WORKERS`).
2. On impl `worker_done`: `pernix worker dispose <d>` first (worktree isolation: merge, then `pernix worker rm-worktree <d>`), then `pernix spec event <id> impl-done --coord <c> --sha <sha>`, then run the printed dispatch command when a slot is free.
3. On verify `worker_done`: dispose, then `pernix spec event <id> verify-done --coord <c> --verdict <approve|reject>` (`--requests-file <f>` with the verifier's requests verbatim on reject); exit 34 (`Escalated`) → the item shows `waiting: foreman`; C waits for an `override` or `dag` line.
4. Worker failure, retry with `--retry-of`, third failure to the foreman: kept from 1.5.0 with `pernix worker` verbs.
5. Loop until `pernix spec status <id>` exits 0; exit 35 (`WorkRemains`) means continue.
6. Standards: human code-craft feedback → `.claude/orca-spec/standards.md` (spec-engine R6.5 reads it); no journal line.

### Requirement 11: Coordinator closeout and stages

**User Story:** As the human, I want each item through Code Review, QA and PR by independent agents, so that K5-K7 hold.

#### Acceptance Criteria

1. After `pernix spec status <id>` exits 0 the manual SHALL dispatch the closeout worker (`pernix spec render --phase closeout --spec-dir <dir>`), then `pernix worker sweep --run <run> --worktrees` clean.
2. The manual SHALL record the branch and push (`pernix item branch`, `pernix item pushed`) and move the item to Code Review (`pernix item move <id> --to code-review`).
3. Code Review and QA agents SHALL be started per Q5, never C itself or a worker that implemented the item; the reviewer runs `pernix-review` then `pernix review record`; QA runs `pernix qa cases`, `pernix qa case-review`, `pernix qa run`, `pernix qa waive` (M1 Gates); `changes-requested` → rework worker, back through Code Review.
4. PR: `gh pr create`, `pernix pr ci` per head, verdict per R8.7 (supervised: the foreman records it), merged state recorded by the daemon (`pr merged` is SYS), then `pernix item cleanup` and `pernix item end`; final `worker_done` to the foreman.
5. Report-only One-Offs SHALL skip Code Review, QA and PR (`skip` set at creation) and go In Progress → Done.

### Requirement 12: Supervised coordinator and the foreman

**User Story:** As a coordinator, I want my questions to reach the foreman and its answers to wake me, so that I never stall without a Monitor.

#### Acceptance Criteria

1. The coordinator manual SHALL send every question outside its authority (escalation, third worker failure, suspected product change, PR verdict) to the foreman by the path Q1 rules, and keep working on unblocked coords.
2. WHEN the foreman answers THEN the answer SHALL reach C by a wake (mail or bell) with no Monitor or watcher; design SHALL show the wake for the Q1 path.
3. A foreman `FOREMAN:` question SHALL be acked with `orca orchestration reply --id <msg> --body "ack"` and acted on.
4. C SHALL not dispatch a coord the pending question blocks, and SHALL name the blocked coords in the question text (replaces gate rows, D17).
5. C SHALL read its own task and dispatch ids from its assignment record (`pernix item show <id> --json`), not from a journal (D18).

### Requirement 13: Resume

**User Story:** As a foreman or coordinator, I want a resume procedure without a watcher, so that compaction or a restart loses nothing.

#### Acceptance Criteria

1. Compaction: `orca orchestration run-use --id <run>` (idempotent), `orca orchestration check --full --json`, `pernix watch --drain`, read own items (`pernix item list --json` foreman, `pernix item show <id> --json` and `pernix spec status <id>` C), `orca orchestration worker-list --run <run> --json`; never re-dispatch a `dispatched` worker.
2. Orca or terminal restart: `orca status --json` (not ready → `orca open --json`), `run-use`, `check`, `worker-list`, nudge each `dispatched` worker with `orca terminal send --terminal <handle> --text "continue" --enter --json`, then `pernix watch --drain`.
3. Reboot: as restart, after the environment the workers need is back.
4. Lost mail: `orca orchestration inbox --terminal run:<run> --limit 50 --full`.
5. Resume SHALL NOT contain any re-arm step (R2.1).
6. The foreman's run id source SHALL be as Q3 rules.

### Requirement 14: Consistency with the M1 `pernix` skill

**User Story:** As an agent, I want the manuals to agree with the `pernix` skill, so that I never get two answers.

#### Acceptance Criteria

1. Each manual SHALL tell the agent to load the `pernix` skill for reach, claim, items, docs, threads, gates, doorbell and exit codes, and SHALL NOT restate those sections beyond the commands each step runs.
2. WHEN a manual names an exit code with a meaning THEN the meaning SHALL match `crates/pernix-cli/src/exit.rs` for that command's exit family; global codes SHALL match the M1 skill's table.
3. No manual SHALL contradict an M1 `## Never` rule (hand edits under `.pernix/`, git in `.pernix/`, claim env, approving own work, Monitor or background watch); a test asserts each manual's `## Never` section holds each M1 rule.
4. The M1 skill, `pernix-review`, hooks and `src/pernix/bin/` SHALL stay byte-identical to main `6c96d64`.

### Requirement 15: Commands, flags and exit codes exist

**User Story:** As a maintainer, I want the manuals checked against the CLI, so that a rename breaks a test instead of an agent.

#### Acceptance Criteria

1. WHEN tests run THEN every `pernix <words…>` in a code span or code block of a manual SHALL match a CLI form (longest word prefix, `tests/helpers/cli-forms.mjs`).
2. WHEN tests run THEN every `--<flag>` on such a command SHALL be a long flag declared in `crates/pernix-cli/src/cli.rs`, global flags included, or `crates/pernix-cli/src/watch.rs` `HELP`. Limit: checked against the set of declared long flags, not per command (M1 R3.2).
3. WHEN tests run THEN every `exit <n>` a manual names next to a `pernix` command SHALL exist in that command's exit family in `crates/pernix-cli/src/exit.rs`.
4. WHEN tests run THEN every `orca <words…>` command in a manual SHALL be in a pinned allowlist in the test (subcommand words only), each entry traced in design to the 1.5.0 manuals or to argv that `pernix` itself prints (spec-engine R8.4); `gh` commands likewise (`pr view|diff|checks|merge|create`).
5. Tests SHALL read sources as text; they SHALL NOT build or run `pernix`, `orca` or `gh`.

### Requirement 16: Manual-test checklists for the human

**User Story:** As the human, I want one checklist per harness, so that I can prove the manuals live without a worker touching Orca.

#### Acceptance Criteria

1. Three files SHALL exist: `docs/test-cases/product/MT-MAN-1-claude.md`, `MT-MAN-2-opencode.md`, `MT-MAN-3-agy.md`, in the format of the existing `MT-*` files, each marked "human only, never run by an agent".
2. Each checklist SHALL hold numbered cases, each with preconditions, exact steps (commands or UI actions) and expected results, covering at least: (a) foreman starts and greets, nothing left running; (b) doorbell wake → `pernix watch --drain` → `pernix: caught up`; (c) mail wake (`worker_done`) → `check`, dispose, sweep; (d) a UI Start → foreman runs `pernix item start`, C loads `pernix-coordinator`; (e) Auto Approve doc approved by the foreman, non-Auto-Approve doc waits, human approves in the UI, C continues on the `doc` line; (f) human thread post → reply in the same thread; (g) C's question → foreman answer wakes C (Q1); (h) compaction and Orca restart resume; (i) 2 h idle with no Monitor and no lost event.
3. OpenCode and agy checklists SHALL state the turn-end wake (LM2) in the expected results and the agy `orca` prompt (L5).
4. Every criterion that only a live run can show (R3.6, R12.2, R16.2 g, i) SHALL name its MT case in the closeout table.

### Requirement 17: Tests and safety

**User Story:** As the human, I want proof with no risk to my machine.

#### Acceptance Criteria

1. Tests SHALL live in `tests/unit/*.test.mjs` (node:test, zero dependencies), use `tests/helpers/isolated-env.mjs` scratch HOME, scrub `CLAUDE_CONFIG_DIR` and `ORCA_*`.
2. No test, gate or evidence step SHALL run the real `orca`, `gh`, `claude`, `agy`, `opencode` or `pernix`, open a network connection, or touch `~/.pernix`, `~/.claude`, real plugin dirs, real repos, foreman state or a service manager.
3. `tests/unit/test-env-isolation.test.mjs`, the M1 tests and `crates/pernix-svc/tests/tripwire.rs` SHALL stay green.
4. Gate (each step under a hard timeout): `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`; `node scripts/build.mjs --check`; `cargo test -p pernix-svc --test tripwire --locked`.
5. No real user name, home path, private repo name or token-shaped literal in committed files.

### Requirement 18: Closeout

#### Acceptance Criteria

1. The closeout SHALL hold a requirement-to-test table (every criterion → test name and file, or MT case and why no automated test), an explicit deviation list from this text, the Duty map with each duty's final section, limits LM1-LM3, and the sha256 of each 1.5.0 source file read.

## Non-Functional Requirements

### Code Architecture and Modularity
- One source per manual; harness overrides body-only and only where text differs.
- Reuse `scripts/build.mjs` and `tests/helpers/cli-forms.mjs`; no generator change unless design shows one is needed.
- No new dependency, tool or action.

### Performance
- Manuals add no running process. An idle agent costs zero CPU between wakes.

### Security
- Manuals never tell an agent to read `cli.token`, set claim env or hand-edit `.pernix/` (M1 Never).
- The foreman never grants itself a gate (R7.3).

### Reliability
- Every write a manual repeats after a failure uses the same `--key`.
- Tests deterministic, no wall-clock sleeps, no network.

### Usability
- Agent-facing text terse; text for the human (thread posts) plain full sentences.
- Exact commands in code spans; one `##` section per topic.

## Open questions

1. [x] **Q1. C's questions to the foreman, and how the answer wakes C.** **Ruled 2026-11-28 (foreman msg_164db3759472): O2.** C keeps `orca orchestration ask`; the foreman answers with `orca orchestration reply`, then sends `orca orchestration send --to dispatch:<C dispatch> --type question --subject "FOREMAN: answer <msg_id>" --body "<answer>"`, which wakes C; C acks. 1.5.0 used `orca orchestration ask` and the watcher's `answer` line, because Orca 1.4.278 sends no answer mail to a C bound to its own Run. With no watcher, a `reply` does not wake C. Options: (O1) C posts the question on its item thread with `--needs-reply`; the foreman (board watch) answers there; C (auto-watched assignee) wakes on the doorbell. Cost: foreman-internal traffic shows in the human's threads and may raise `waiting: human`. (O2) Keep `orca orchestration ask` (wakes the foreman natively); the foreman answers with `orca orchestration reply`, then sends one `orca orchestration send --to dispatch:<C dispatch> --type question --subject "FOREMAN: answer <msg_id>" --body "<answer>"`, which wakes C (1.5.0 MT-05); C acks. Cost: two messages per answer. (O3) Keep `ask`; C checks `ask --resume` for pending asks at every wake. Cost: no wake guaranteed; C may stall. **Rec: O2.** Measured wake, no thread noise. Needs live proof: MT case (g). Amended 2026-12-08 (v0.0.11 e2e R7-3): the reply alone wakes C; the second send left one copy unread, so the foreman sends only `orca orchestration reply`.
2. [x] **Q2. Start prompt contradicts the ruling.** **Ruled 2026-11-28 (foreman msg_164db3759472):** the foreman dispatches a separate one-off Rust change to `crates/pernix-engine/src/prompt.rs` (start prompt says `pernix watch --drain` and names the `pernix-coordinator` skill). M2 does not touch Rust and does not wait for it, but M2's PR merges after that one-off. M2 text forbids bare `pernix watch` either way. R1.4 depends on no new prompt text beyond the first line already present. `crates/pernix-engine/src/prompt.rs` writes `Watch it:  pernix watch` (bare stream, blocks the turn) into every start prompt and names no manual. Fixing it is a Rust change (NG1). Options: (O1) one-off Rust change before M2 merges: `Watch it:  pernix watch --drain` and a line naming the `pernix-coordinator` skill; (O2) M2 text only: R2.4 forbids bare `pernix watch`, R1.4 triggers on the prompt's first line; Rust fix as a follow-up. **Rec: O1, plus O2's text either way.**
3. [x] **Q3. Foreman run id and standing rulings without plan.md and registry.md.** **Ruled 2026-11-28 (foreman msg_164db3759472): O1.** One file `.pernix-foreman/foreman.md` (run id, dated verbatim standing rulings, charter pointer; no item or spawn state), recorded as an interim deviation until a project page exists; a test asserts the manual names no other state file. migrate skips `foreman run:`; no project page or rulings route exists (W4 follow-up). Options: (O1) one file `.pernix-foreman/foreman.md` under the foreman's cwd: `foreman run: <id>`, standing rulings verbatim and dated, charter pointer; no items, spawns or plan state; (O2) run id only in that file; rulings per item with `pernix item ruling`, charter path given by the human; (O3) wait for the project-page Rust spec before M2. **Rec: O1** until the project page lands; M3 or the project-page spec retires it.
4. [x] **Q4. log.md non-item lines** **Ruled 2026-11-28 (foreman msg_164db3759472): O1.** Drop log.md non-item lines. (resume, outages, restart checks). Options: (O1) drop: item history covers item events; (O2) keep `log.md`. **Rec: O1.** Proposal default 18 already leaves log.md unmigrated.
5. [x] **Q5. Who starts the Code Review and QA agents.** **Ruled 2026-11-28 (foreman msg_164db3759472): O1.** C starts the Code Review and QA agents. Options: (O1) C, by `orca orchestration task-create` + `worker-start` with a brief naming `pernix-review` + `pernix review record` (or the `qa` records), as 1.5.0 closeout step 3 ran the review; (O2) the foreman, on the `status` line to Code Review or QA. **Rec: O1.** C already owns the item end to end; rules reject the implementing assignee as reviewer either way.
6. [x] **Q6. Start order without queue position.** **Ruled 2026-11-28 (foreman msg_164db3759472): O1.** Start order is dependencies first, then oldest `createdAt`, unless the human names an order. plan.md order was priority; the board has no rank field. Options: (O1) dependencies first, then oldest `createdAt`, unless the human names an order in a thread; (O2) ask for a rank field (Rust change). **Rec: O1.**
7. [ ] **Q7. Merge permission: standing ruling vs design.** Standing ruling 2026-11-23: the foreman approves and merges after an independent review and its own requirement check. Design (item notes): Auto Merge on → foreman merges once CI is green; off → waits for the human (`pr grant-merge`, H only). Rulings win over designs. Options: (O1) the foreman merges when Auto Merge is on or the human granted the merge; the human sets Auto Merge on items they delegate; (O2) the standing ruling applies to every item regardless of Auto Merge. **Rec: O1**, because the setting is the human's per-item form of the same delegation; needs the human's word since it narrows a standing ruling.
