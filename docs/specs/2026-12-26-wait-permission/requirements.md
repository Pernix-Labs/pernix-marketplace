---
status: approved
createdAt: 2026-12-26T21:35:09Z
updatedAt: 2026-12-26T21:35:09Z
approvedAt: 2026-12-26T21:35:50Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Show on the board when an agent waits for your permission

**Spec ID:** 2026-12-26-wait-permission

## Introduction

Item it_3288ccb3b7. Agent of an item stops in its terminal on trust, permission or sign-in question. Orca knows, board shows nothing (incident it_bf0215b1fb, thread Results, step 2: trust prompt 10 min, then Orca failed start; two "Run this command?" prompts later; no flag, history or watch line). Change: one computed wait state from what Orca already reports, shown where item already shows it waits for the person. No new page. Pernix never answers.

## Facts

- **F1.** `waiting-human` flag with reason `agent-blocked` exists. Raised from liveness `BlockedOnInput` of item's one open assignment. (`crates/pernix-rules/src/flags.rs:157`)
- **F2.** Liveness joins only open agent assignments: one record without end per item (coordinator/assignee). (`crates/pernix-engine/src/liveness.rs:157`, `crates/pernix-engine/src/core.rs:619`)
- **F3.** Role starts (`pernix role start`) create no assignment. CLI keeps `<data>/role-starts/<terminal>` only for sweep. (`docs/architecture/assignee-start.md:21`, `crates/pernix-cli/src/worker.rs:852`)
- **F4.** Workers a coordinator starts with `orca orchestration worker-start` have no Pernix record. Orca worker rows carry `run_id`; Orca runs carry `coordinator_handle`. (`crates/pernix-orca/src/snapshot.rs:205`, `crates/pernix-orca/src/snapshot.rs:221`)
- **F5.** Expert open turn waiting in its terminal raises `waiting-human` reason `expert-waiting`. (`crates/pernix-engine/src/consult.rs:250`, `crates/pernix-rules/src/flags.rs:161`)
- **F6.** Reader takes agent blocked from `worktree.ps` `agentWait`, `programStatus.kind == "permission"`, or `terminal.show` `agentWait`. Contents of `agentWait` (kind of question) ignored. Worker `attention.requiresAction` read; Orca `waitingOnHuman` not read. (`crates/pernix-orca/src/schema.rs:1286`, `crates/pernix-orca/src/schema.rs:2012`, `crates/pernix-orca/src/schema.rs:509`)
- **F7.** `pernix role start` already prints `agent waits on a prompt in terminal <h> (<kind>)` at start time; records nothing. (`crates/pernix-cli/src/start.rs:992`)
- **F8.** Watch lines for dead workers (`terminal-gone`, `dispatch-failed`, `dispatch-lost`) go once per (dispatch, reason), only for open assignment. Failed role or worker start: no line, no history. (`crates/pernix-engine/src/liveness.rs:75`, `crates/pernix-engine/src/liveness.rs:263`)
- **F9.** Item text for `agent-blocked`: "The agent waits for your input in its terminal." No role, since or kind. (`web/src/text/flags.ts:134`)
- **F10.** "Needs you" groups every `waiting-human` flag; `agent-blocked` in group "Agent blocked on you", row links to item `assignments` tab. (`web/src/needs/waits.ts:11`, `web/src/needs/model.ts:15`)
- **F11.** "Waiting on you" chip and filter "mine" take any `waiting-human` flag; nav badge counts them. (`web/src/ui/FlagChip.tsx:4`, `web/src/board/filters.ts:37`, `web/src/live.ts:215`)
- **F12.** Terminal open from web: `TermLink` over `POST /api/terminal/focus`. (`web/src/item/Details.tsx:611`, `crates/pernix-api/src/routes.rs:251`)
- **F13.** One flag per kind per item; oldest wins among equals. (`crates/pernix-rules/src/flags.rs:42`)
- **F14.** it_f17ac7dd39: red only when human really needed; `waiting-human` kept as it was. (it_f17ac7dd39 description, Goal 1)

## Goals

- **G1.** Item shows each agent of it that waits for person: role, since, kind (trust, permission, sign-in), as far as Orca says. "Waiting on you" and "Needs you" include it. Terminal opens from there.
- **G2.** Wait disappears by itself when answered or agent ends.
- **G3.** Start failed for no answer: recorded on item with reason; assignee and foreman get watch line.
- **G4.** Covers coordinator, product, architect, teamlead, qa, experts, workers of item, for every agent Orca reports it for. CLI shows same.
- **G5.** Pernix never answers such question.
- **G6.** No repeated notice for same question.

## Non-goals

- **NG1.** Answering, dismissing or auto-trusting prompts. G5.
- **NG2.** New page, new view or new flag kind. Foreman rule: show where item already shows waits.
- **NG3.** Waits Orca does not report. Pernix reads no screen text itself.
- **NG4.** Notices outside Pernix (OS, push, mail).
- **NG5.** Changing loud/quiet table of it_f17ac7dd39 for other reasons.
- **NG6.** Chat workers without terminal (existing NG9 of liveness).

## Requirements

### Requirement 1: Wait state on item

1. WHEN Orca reports an agent of an item waiting on a person THEN pernixd SHALL show `waiting-human` on that item with role, since and kind.
2. WHEN Orca names question kind THEN pernixd SHALL map it to `trust`, `permission` or `sign-in`, else `other`.
3. IF Orca reports wait without kind THEN item SHALL show wait with kind `other` and no invented kind.
4. WHILE several agents of one item wait THEN item page SHALL list each with role, since, kind; card and chip SHALL show one, oldest first.
5. "since" SHALL be time Orca reports wait start, else time pernixd first saw it.
6. Wait state SHALL be computed from Orca reads only; pernixd SHALL write no item, history line or commit for it.

### Requirement 2: Where it shows

1. WHEN item has agent wait THEN "Waiting on you" chip, filter "mine", nav badge count and "Needs you" SHALL include item, as for other `waiting-human` reasons.
2. "Needs you" row and item page SHALL name role and kind.
3. WHEN person picks wait on item page or "Needs you" row THEN web SHALL offer opening that agent's terminal with existing terminal open action.
4. IF terminal cannot be opened (no Orca, not writable) THEN web SHALL show terminal handle and say why, as `TermLink` does today.
5. Text SHALL reach screen reader in words, not colour only.

### Requirement 3: Clear by itself

1. WHEN Orca no longer reports agent waiting THEN wait SHALL leave item, chip, filter, badge and "Needs you" at next Orca change.
2. WHEN waiting agent ends (terminal gone, dispatch closed, released, disposed) THEN its wait SHALL leave all views.
3. WHILE Orca unavailable THEN pernixd SHALL keep last known state and change nothing (existing liveness rule).

### Requirement 4: Failed start recorded

1. WHEN Orca fails start of agent of item while waiting on person (agent never ready) THEN pernixd SHALL add history line to item: role, agent, dispatch, Orca reason, question kind.
2. WHEN that history line is added THEN item assignee and foreman SHALL each get one watch line.
3. IF assignee is the failed agent itself THEN only foreman SHALL get watch line.
4. Watch line SHALL name item, role, reason and terminal handle.
5. One history line and one watch line per watcher per failed dispatch, also after pernixd or Orca restart.

### Requirement 5: Which agents

1. R1 to R4 SHALL hold for item's coordinator (open assignment), each role started with `pernix role start`, each expert consult, each worker Orca links to item.
2. R1 to R4 SHALL hold for each agent (claude, codex, opencode, antigravity, other) Orca reports wait for.
3. IF Orca reports no wait for an agent THEN Pernix SHALL show none for it.
4. Expert waits SHALL keep existing `expert-waiting` reason and gain role, since and kind under R1.

### Requirement 6: CLI parity

1. `pernix item show <id>` and `pernix item show <id> --json` SHALL show each wait with role, since, kind and terminal handle.
2. `pernix item list --json` and board JSON SHALL carry the same `waiting-human` flag as web.
3. R4 history line SHALL appear in `pernix item show` history like other lines.

### Requirement 7: Never answer

1. pernixd, `pernix` CLI and web SHALL send no input, key or choice to waiting agent's terminal.
2. Feature SHALL add no command or button that answers, dismisses or trusts.

### Requirement 8: No repeated notice

1. WHILE same question waits THEN pernixd SHALL send no second notice for it.
2. Same question re-read after Orca or pernixd restart, or after a terminal handle change, SHALL count as same.
3. WHEN agent answers and later asks new question THEN it SHALL count as new.

### Requirement 9: Wait-start watch line to foreman

1. WHEN an agent of an item starts waiting on a new question (R8) THEN pernixd SHALL send one watch line to the foreman.
2. Line SHALL name item, role, kind and terminal handle, and say the person answers in the terminal.
3. pernixd SHALL send no second line for the same question (R8), and no line when it is answered.
4. Line SHALL go to the foreman only; it SHALL ask no reply and open no thread.
5. IF Orca data already shows the question answered when pernixd would send the line, without a new timer, THEN pernixd SHALL send no line. Design states whether Orca data allows this; if not, R9.5 drops.

## Constraints

- Source: data pernixd already reads from Orca, or one more read only if design shows need. No new polling loop, no faster tick.
- Red or not: design decides under it_f17ac7dd39 (red only when person really needed).
- Small: one computed state, no new page, no new flag kind.
- Everything web shows, CLI shows (project ruling).
- No more tests than needed (project ruling). No test depending on wall clock, sleeps or fixed timeouts (item rule).
- Never trade function for size (project ruling).
- Design shows rendered pictures of card, item page, "Needs you": desktop light and dark, phone.
- Item Rules for this repo bind every task.
- Design decides which Orca workers count as "of item" (R5.1): start from Orca run coordinator = item assignment handle, plus role terminals where Orca links them; design confirms from Orca data.

## Open questions

1. **Q1.** Ruled (foreman): O1, one watch line per question to the foreman, never repeated, none when answered; foreman knows why agent is silent. See R9.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: dates fixed; Q1 ruled by foreman (O1) into R9; Q2 moved to Constraints as design decision.
