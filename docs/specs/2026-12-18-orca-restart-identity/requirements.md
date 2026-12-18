---
status: approved
createdAt: 2026-12-18T19:11:03Z
updatedAt: 2026-12-18T19:35:42Z
approvedAt: 2026-12-18T19:35:42Z
---

# Requirements: Agents keep working after an Orca restart

**Spec ID:** 2026-12-18-orca-restart-identity

## Introduction

Orca app restart can give a live agent's terminal a new handle. Agent process keeps old one in its environment. Pernix then refuses every command of that agent, reads included, and sends it no doorbell. Happened to foreman 2026-12-18 (Spike it_7ddbec08a5, `report.md`).

This spec: same agent goes on working in same session, same roles, subscriptions, doorbells. Self-review and self-QA stay blocked across change. No proof of same agent -> refusal that says why and what next.

States what must hold. Choice among report ways P1-P8, M1-M5 belongs to design.md.

## Definitions

- **Agent.** One running agent process (claude, opencode, agy) plus its children. Agent ended and started again, also with its old conversation, is another agent.
- **Handle change.** Terminal of a running agent gets new Orca handle. Pane key, worktree id and terminal process stay. Agent's environment keeps old handle.
- **Changed agent.** Agent after a handle change.
- **Known agent.** Agent with at least one Pernix command accepted before the handle change.
- **Later agent.** Any agent that starts in a pane after an earlier agent there ended, in a new terminal process or in the same shell. Exception: one with its own accepted Pernix command before the handle change is a known agent. It goes on by R1.1 and counts as one agent with earlier one by NG6.
- **Proof.** Evidence that caller itself used old handle in an accepted Pernix command before the change: its own recorded process. Pane key, worktree id and same terminal process (`incarnationId`), alone or together, are not proof: two agents run one after the other in one shell share all three.

## Facts

Today's behaviour, read at 38fd16da.

- **F1.** CLI claim = handle, pane key, worktree id, straight from environment (`crates/pernix-cli/src/build.rs:417`).
- **F2.** `verify_claim` looks up row by handle first. No row -> `no-row`, pane key never read (`crates/pernix-engine/src/verify.rs:124`). One forced fresh read, same lookup (`crates/pernix-api/src/routes.rs:605`).
- **F3.** Only `POST /api/watch/acks` falls back to handle of pane's current row (`crates/pernix-api/src/routes.rs:518-561`). Checks pane key and worktree, not the agent.
- **F4.** Assignee, reviewer, QA roles compare handles (`crates/pernix-rules/src/roles.rs:35`). So do independence checks: implementer, pushed head, case author (`crates/pernix-rules/src/review.rs:52-58`, `:137-164`). Accepting new handle alone loses roles and unblocks self-review.
- **F5.** Case author's push and waiver rights compare whole stored actor, handle included (`crates/pernix-rules/src/assignment.rs:47`, `crates/pernix-rules/src/qa.rs:69`).
- **F6.** Foreman = coordinator handle of an Orca Run, not worker of an unsettled dispatch (`crates/pernix-engine/src/verify.rs:86-110`).
- **F7.** Doorbell needs a joined handle of watcher that still has a row (`crates/pernix-engine/src/watch.rs:508-523`). After change: none -> no ring.
- **F8.** Watcher key matches by pane key, then pty id, then handle (`crates/pernix-engine/src/watch.rs:625`). Verified call with new handle joins same watcher, keeps subscriptions. So does a later agent in same pane. Approved in `docs/specs/2026-11-22-watch/requirements.md` R2.2.
- **F9.** `pernix item start` passes environment handle as `--from` (`crates/pernix-cli/src/start.rs:319-333`). Daemon picks worktree placement by caller handle's row, none -> `new-top-level` (`crates/pernix-api/src/start.rs:197-217`).
- **F10.** `pernix worker` finds default Run and refuses closing caller's own terminal by environment handle (`crates/pernix-cli/src/worker.rs:163`, `:303`). With old handle, own-terminal guard does not match.
- **F11.** `no-row` refusal prints `actor not verified`, `reason: no-row`, data age. Exit 13. No cause, no next step (`crates/pernix-api/src/errors.rs:214-225`, `crates/pernix-cli/src/out.rs:1303-1325`).
- **F12.** Orca row has `incarnationId` (report Q6, observed). Pernix `Terminal` does not keep it (`crates/pernix-orca/src/snapshot.rs`).
- **F13.** Most stored item lines refuse unknown fields (`crates/pernix-store/src/lines.rs`). Older pernixd treats item it cannot parse as `Corrupt`, read-side only, schema stays 1 (`docs/architecture/store.md` Upgrade). Notes shipped reader one release before writer (`docs/architecture/project-store.md:60`).
- **F14.** Restart steps of both manuals run `run-use`, `orca orchestration check`, `pernix watch --drain`; neither covers a replaced handle (`src/pernix/agents/pernix-foreman.src.md` Resume, `src/pernix/skills/pernix-coordinator/resume.md` Restart). Shared skill: exit 13 = stop and report.
- **F15.** From report, Orca code, not run: with old handle, `orca orchestration check` without `--terminal` fails for a terminal without active dispatch, `run-use` works, `check` of a worker with active dispatch recovers.
- **F16.** Peer rules state: verification guards against mistakes, not against a same-user impersonator (`crates/pernix-api/src/peer/mod.rs:8-9`).

## Goals

- **G1.** Known foreman, coordinator and worker go on with Pernix after handle change, same session, no human.
- **G2.** Roles, subscriptions, doorbells go on.
- **G3.** Self-review and self-QA stay blocked across change.
- **G4.** Later agent never gets earlier agent's identity. No proof -> refusal with cause and next step.
- **G5.** Foreman and coordinator manuals match, `orca orchestration check` included.

## Non-goals

- **NG1.** Change, issue or PR to Orca. Human's separate decision.
- **NG2.** Protection against same-user impersonator who forges claim or process data. Unchanged (F16).
- **NG3.** Keeping agents alive across reboot or terminal daemon restart. Process dies, new one gets fresh environment.
- **NG4.** Human in a plain Orca terminal whose handle changed. Refused as today; new terminal, outside terminal or web UI work.
- **NG5.** Wider rework of identity or authentication.
- **NG6.** Unchanged handle: two agents run one after the other in one shell send same valid handle and count as one agent, as today. If both A and B had an accepted Pernix command before a handle change, they stay one agent after it, as before it. This spec separates from them only an agent whose first Pernix command comes after the change (R5.2).

## Requirements

### Requirement 1: Commands go on after a handle change

1. WHEN a known changed agent runs a `pernix` command, read or write, THEN Pernix SHALL treat it as same agent as before the change and give same result as without the change.
2. R1.1 SHALL hold for a foreman, a coordinator and a worker, also a worker with no Pernix role on any item.
3. R1.1 SHALL need no human act, no new session and no change to claim variables by the agent.
4. WHEN handle changes again, any number of times, THEN R1.1 SHALL still hold.
5. WHEN agent's handle did not change THEN result, roles and refusal reasons SHALL be as today.
6. WHEN a known changed agent runs `pernix item start` THEN start SHALL succeed with caller's current terminal as origin and same worktree placement as before the change.
7. WHEN a known changed agent runs `pernix worker` THEN default Run SHALL be that of its own dispatch and closing its own terminal SHALL stay refused.
8. WHILE Orca is down, or its terminal data stale or cut, Pernix SHALL refuse as today and SHALL NOT decide that a handle changed.
9. WHEN an agent not known runs its first command with old handle after its handle changed THEN Pernix SHALL refuse it per R5.

### Requirement 2: Roles

1. WHEN an assignee, reviewer, QA agent or case author is a known changed agent THEN it SHALL keep every right it had on every item, in records written before and after the change.
2. WHEN a known changed foreman's Run is bound to its current terminal THEN it SHALL have foreman role. At the latest after `orca orchestration run-use --id <run>` from its own session.
3. IF foreman's Run is bound to another agent's terminal THEN changed agent SHALL NOT have foreman role, whatever handle it sends.
4. IF item was linked to another assignee THEN changed agent SHALL NOT have assignee role.
5. Handle change SHALL NOT add a role or right agent did not have before.
6. Board, item page and `pernix item show` SHALL show changed agent as one agent, not as two unrelated ones, or show link between both handles. History lines written before the change SHALL stay unchanged.
7. IF Pernix stores a link between old and new handle THEN item or daemon record SHALL show when it was made and both handles.

### Requirement 3: Self-review and self-QA

1. WHEN an agent implemented an item before its handle changed THEN its review report and its QA run on that item SHALL be refused `NotIndependent` after the change.
2. WHEN an agent pushed a round's head before the change THEN its review of that head SHALL be refused after the change.
3. WHEN an agent wrote or uploaded test cases before the change THEN its QA run SHALL be refused after the change.
4. R3.1-R3.3 SHALL hold too when act came after the change and check runs after a further change, or command carries new handle instead of old one.
5. WHEN a different agent in another terminal reviews or runs QA THEN it SHALL be accepted as today. Handle change of either agent SHALL NOT merge them.
6. WHEN agents A and B ran one after the other in one shell and both had an accepted Pernix command before the change THEN R3.1-R3.4 SHALL treat them as one agent after the change, as before it: what A did blocks B, what B did blocks A.

### Requirement 4: Watch subscriptions and doorbells

1. WHEN a known agent's handle changes THEN its item, thread and board subscriptions and its delivered state SHALL stay.
2. WHEN an event it subscribes to arrives after the change THEN it SHALL get a doorbell at its current mailbox, under today's settle, spacing and cap rules, also before its first command after the change.
3. Events that arrived between change and its next `pernix watch --drain` SHALL be printed by that drain once, none lost, none printed twice.
4. Its own events, written under old or new handle, SHALL NOT ring it or be printed to it.
5. Events already acknowledged before the change SHALL NOT come again.
6. Pernix SHALL NOT ring a changed agent's mailbox once that agent is replaced by a later agent in pane, except for subscriptions later agent took over by R4.7.
7. WHEN a later agent in same pane sends its own valid handle THEN it SHALL take over pane's watch subscriptions, as approved in watch spec R2.2 (F8). They SHALL give it no role and no right.

### Requirement 5: Later agent and refusal

1. WHEN a later agent in a new terminal process of same pane, with no accepted Pernix command before the change, sends earlier agent's old handle after a handle change THEN Pernix SHALL refuse it.
2. WHEN a later agent in same shell, with no accepted Pernix command before the change, sends earlier agent's old handle after a handle change THEN Pernix SHALL tell it apart from earlier agent and refuse it. A later agent that had one SHALL go on per R1.1, recognised by proof of its own process, never by pane, worktree or shell. IF Pernix cannot tell the two apart THEN it SHALL refuse the claim, whichever of them sent it.
3. WHEN a later agent sends its own valid handle, one that earlier agent did not have, THEN it SHALL be accepted as itself, as today, without roles, rights or independence record of earlier agent. Same unchanged handle: NG6. Subscriptions: R4.7.
4. IF proof is missing, unreadable or ambiguous THEN Pernix SHALL refuse. Never accept on pane key, worktree id and same terminal process alone.
5. R5.1-R5.4 SHALL hold for every CLI route that takes a claim, watch acknowledgements included.
6. Refusal SHALL apply nothing, change no record, subscription or link, and exit 13.
7. WHEN pane of a refused claim has a row with another handle THEN message SHALL say: Orca gave this terminal a new handle, probably at an Orca restart; Pernix cannot prove that caller is agent that used old one.
8. WHEN no row has claimed handle nor pane THEN message SHALL say that Orca no longer lists this terminal.
9. R5.7 and R5.8 messages SHALL name next step: worker or coordinator -> tell whoever started it, with `orca orchestration send`; foreman -> tell human, who starts a new session in a new terminal (old shell keeps old handle in its environment, so an agent started there is refused again). They SHALL say never to change claim variables.
10. R5.7-R5.9 text SHALL show on reads, writes and `pernix watch`, also in output of an agent that reads only stderr.

### Requirement 6: pernixd restart

1. WHEN pernixd stops and starts between handle change and agent's next command THEN R1-R5 SHALL hold with no difference.
2. WHEN pernixd is down while Orca restarts and starts after it THEN R1-R5 SHALL hold for agents known before pernixd stopped.
3. WHEN pernixd stops in the middle of storing identity data THEN next start SHALL either have it whole or treat agent as not known. Never a wrong link.
4. IF stored identity data is damaged or missing THEN Pernix SHALL refuse per R5, keep serving other agents and log one line.

### Requirement 7: Stored data and older pernixd

1. design.md SHALL list each new record, field or file, say if it is shared through `pernix` branch or local to machine, and what an older pernixd does with it.
2. An older pernixd on another machine SHALL NOT lose, rewrite or quarantine an item because of this change.
3. IF shared item data gets a form older pernixd cannot read THEN reader SHALL ship one release before writer.
4. Items, history and watch journal written before this change SHALL load unchanged.
5. Process ids, terminal process ids and other data valid only on one machine SHALL NOT be used on another machine as proof.

### Requirement 8: Manuals

1. Restart steps of foreman and coordinator manuals SHALL work, in order and as written, for an agent with replaced handle and for one with kept handle.
2. They SHALL say how to find current handle: row of `orca terminal list --json` whose `tabId:leafId` equals `ORCA_PANE_KEY` exactly. No row or several -> stop and report, never guess.
3. They SHALL say how to read Orca mail with replaced handle: `orca orchestration check` with that handle in `--terminal`, also for later mail wakes in same session, not only at resume.
4. They SHALL say what to do when Pernix still refuses (R5.7): no retry as another identity, no change to claim variables, next step of R5.9.
5. Foreman manual SHALL give fallback of a new session in a new terminal that takes over Run, as in R5.9.
6. Shared `pernix` skill text on claim and exit 13 SHALL agree with R1 and R5, so a worker without a role manual knows same next step.
7. Source under `src/pernix` and every generated copy (Claude, OpenCode, Antigravity) SHALL carry same text; `scripts/build.mjs --check` SHALL be clean.

### Requirement 9: Checks

1. Automated tests SHALL cover R1-R7 with repo's fakes: fake Orca gives same pane a new handle, scripted process data, scratch data dir. No real Orca, no wall-clock time, sleep or fixed timeout.
2. Defect SHALL be reproduced on unfixed code with fakes first: read and write of a changed agent refused `no-row`.
3. test-cases.md SHALL mark these as **checked by the human by hand**, since only a real Orca restart shows them:
   - **H1.** Real restart replaces handle of a visible agent pane; `incarnationId` stays (report T1).
   - **H2.** Changed foreman or coordinator follows its manual: `run-use`, `check --terminal <handle>`, `pernix watch --drain`, one read, one write, all work (report T2, with new expected result).
   - **H3.** That agent gets a doorbell for a new event after restart.
   - **H4.** Agent ended, new agent started in same shell after restart: refused with R5.7 message.
   - **H5.** Sleep and window reload change no handle (report T3).
4. No worker or agent SHALL run H1-H5. Until human ran them, PR body lists them as unverified.

## Constraints

- Orca 1.4.314 as is. Never restart, quit, update or reload real Orca; never put Mac to sleep.
- Never touch installed pernixd, its service or its data dir. Scratch data dir and repo fakes only.
- No new claim variable that agent must set. "Never set, change or unset the claim variables" stays.
- Human rule unchanged: nothing here makes a caller `Human` (`docs/specs/2026-12-02-agent-terminal-identity/requirements.md`).
- Pernix reads Orca only through its reader; no extra write to Orca except today's doorbell and starts.
- macOS, Linux, Windows builds stay green. Where an OS cannot give proof: refuse per R5. design.md says which.
- No more tests than necessary.

## Changelog

- 2026-12-18: first draft.
- 2026-12-18: foreman rulings on goal 4. Q1-keep: later agent takes over pane's subscriptions, no role, no right (R4.6, R4.7). Q2-no: agents separated only after a handle change (NG6, R5.1, R5.3); then same terminal process alone is not proof (Proof, R5.2, R5.4). Open questions closed.
- 2026-12-18: foreman ruling Q3-accept, found in design review. Later agent with own accepted command before the change goes on, recognised by its own process; stays one agent with earlier one, self-review and self-QA blocked for both (Later agent, Proof, NG6, R3.6, R5.1, R5.2). First command after the change: refused (R1.9). New session means new terminal (R5.9).
