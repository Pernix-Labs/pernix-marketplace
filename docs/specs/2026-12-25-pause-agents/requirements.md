---
status: approved
createdAt: 2026-12-25T09:34:38Z
updatedAt: 2026-12-26T19:00:00Z
approvedAt: 2026-12-25T09:44:10Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Pause agents per project, with a reason

**Spec ID:** 2026-12-25-pause-agents

## Introduction

Item it_5e6c8e4d04. Human (ms_420ba9eb0f) wants one signal that pauses agents of chosen projects, optional reason, suggestions "Orca Restart" and "Machine Restart", and a resume. UX approved by human ("I approve", thread th_4247252362): screens `design/screens/pause/exports/*.png` and `design/screens/pause/ux-notes.md` at commit 15529265. These requirements match those screens, plus the restart-safe sentence and busy Resume button the human added on thread th_d713941a56 (R9). Anything else that would change them is an open question.

Pause = per-project state stored by the local pernixd plus one message to the project's agents. Not a kill: no terminal closed, no process stopped.

## Facts

- **F1.** `FlagKind::Paused` exists, least severe of six kinds (`crates/pernix-model/src/flag.rs:22`). `FlagReason::Paused` exists (`crates/pernix-model/src/flag.rs:48`). `FlagSet` holds one flag per kind, oldest `raised_at` wins (`crates/pernix-model/src/flag.rs:84`).
- **F2.** Only source of Paused today: an open assignment's `pause` record (`crates/pernix-rules/src/flags.rs:218`). Set by `pernix item pause <id> [--sha] [--note]`, cleared by `pernix item resume <id>` (`crates/pernix-cli/src/forms.rs:351`), foreman only (`crates/pernix-rules/src/assignment.rs:34`). It records state only: sends no message, refuses no start. No manual uses it.
- **F3.** Item page notice shows the Paused flag as "Paused … Resume from the foreman" (`web/src/item/Notice.tsx:98`). Board card shows every flag with age, most severe first (`web/src/board/Card.tsx:35`). Flag filter has Paused (`web/src/board/FilterMenu.tsx:27`). Paused is no Needs you group (`web/src/needs/waits.ts:36`).
- **F4.** Only daemon-to-agent path: the watch doorbell, one Orca message telling the agent to run `pernix watch --drain`, which replays lines. Foreman messages already ride it as their own line kind (`docs/architecture/watch-doorbell.md`, "Message events").
- **F5.** Local daemon settings live in `<data>/settings.json`. Changes the foreman makes on the human's word are kept there with actor, time and quote, oldest first (`roleAgents`, `cardsPerColumnChanges`, `crates/pernix-engine/src/settings.rs:33`). The project store (`pernix` branch) syncs between machines. This spec does not use it.
- **F6.** Foreman writes a project setting on the human's word with `--quote`, else exit 10 `HumanWordRequired` (`crates/pernix-rules/src/project.rs:247`).
- **F7.** Agents start through `pernix item start` (foreman, start sweep `pernix/agents/pernix-foreman.md:196`) and `pernix role start` (coordinator, `pernix/skills/pernix-coordinator/SKILL.md:136`). Coordinators start implementation workers with `orca orchestration worker-start`, which Pernix does not see (`pernix/skills/pernix-coordinator/SKILL.md:125`).
- **F8.** App `Banner` puts a mobile action under the text (`design/screens/pause/ux-notes.md`, "Paused state").
- **F9.** A human's start in the app records `start_request`. It raises `waiting-foreman` `start-requested`. The card shows Waiting on foreman and the item header shows "Waits for the foreman to start the agent.". The foreman then starts it (`crates/pernix-rules/src/flags.rs:227`, `web/src/text/flags.ts:147`).
- **F10.** Liveness per open agent assignment: `LivenessState` `working`, `idle`, `blocked`, `gone`, `unknown` from the Orca agent row (`crates/pernix-model/src/wire.rs:1183`, `crates/pernix-engine/src/liveness.rs:63`). Coordinators' Orca workers and the foreman are no assignments and have no liveness.
- **F11.** App has no visual loading indicator for buttons. A busy button today is `disabled` plus `aria-busy` plus a text label change (`web/src/message/MessageDialog.tsx:158`, `web/src/form/FormPage.tsx:289`). Only animation: `px-pulse` on skeletons (`web/src/ui/ui.css:585`). An icon-only button has no label to change.

## Goals

- **G1.** Human pauses agents of chosen projects from web app, with optional reason. Agents get the reason in their message.
- **G2.** Paused agents finish the current step safely, start nothing new, wait. Nothing killed.
- **G3.** Pause survives restart of Orca, pernixd and the Mac.
- **G4.** Paused state visible on board, item page and top bar, as drawn. Resume ends it with one message.
- **G5.** Foreman can pause and resume from the CLI on the human's word.
- **G6.** Human sees when every agent of a paused project has stopped, so a restart of Orca or the Mac is safe.

## Non-goals

- **NG1.** Stopping processes, closing terminals, killing turns. Human asked for a signal.
- **NG2.** Resume starting or restarting agents. Gone terminals stay Needs attention as today.
- **NG3.** Scheduled or timed pause and resume. Not asked.
- **NG4.** Pausing single items from the web app. `pernix item pause` stays as is.
- **NG5.** Pausing the daemon's own reads of CI, PRs and fetches.

## Requirements

### Requirement 1: Pause control and dialog

1. THE web app SHALL show the Pause control on every page: desktop top bar Secondary Md icon button between connection and New item, phone header Ghost Touch icon button beside +, icon `pause`, accessible name and tooltip "Pause agents".
2. WHEN every project the page shows is paused THEN the control SHALL be the `play` icon button "Resume agents" and open the Resume dialog (R5), with the busy state, name and tooltip of the board banner's Resume button (R9.7). WHILE at least one shown project is not paused it SHALL stay "Pause agents". The shown projects: the board's project filter; without one, the projects of the board's repo filter (each repo's project, all projects of several repos, an unknown repo dropped); an item page's project; a project page's project. A page without its own project (board without a project or repo filter, Needs you, System, Settings) shows all projects. The control SHALL follow a change of filter, page or pause without a reload. To pause another project from a page whose projects are all paused, the human clears the filter or opens a page that shows that project.
3. WHEN human activates "Pause agents" THEN web app SHALL open dialog "Pause agents" with summary "Agents in the chosen projects get a message to pause. Their work and branches stay.", a bottom sheet on a phone.
4. THE Projects field SHALL be the app's multi-select listing every project of the Projects page. Each row SHALL show "<n> agents working" or "No agents working", n = items of the project with an open agent assignment.
5. WHEN dialog opens THEN projects with at least one working agent and not paused SHALL be chosen.
6. IF a project is already paused THEN its row SHALL be listed, disabled, with helper "Paused · <reason>".
7. THE dialog SHALL have field "Reason (optional)", placeholder "Why are you pausing?", helper "Shared with the agents in the pause message.", and chips "Orca Restart" and "Machine Restart" in a group named "Suggested reasons".
8. WHEN human clicks a chip THEN reason field SHALL hold the chip text and stay editable.
9. THE confirm button SHALL read "Pause <n> project" (n = 1) or "Pause <n> projects", and SHALL be disabled WHILE no project is chosen. Cancel SHALL close with no change.
10. IF reason exceeds the body limit (65536 B, `check_body`) THEN pause SHALL be refused with the field error. Blank reason SHALL be stored as none.

### Requirement 2: Pause state

1. WHEN human confirms THEN daemon SHALL store, per chosen project, paused state with reason (or none), actor and time.
2. THE pause state SHALL be stored in the local pernixd data dir and SHALL survive restart of Orca, pernixd and the machine.
3. IF a project is already paused THEN a second pause of it SHALL be refused and change nothing.
4. THE local record SHALL keep each pause and resume with actor, time, reason and quote when given, as the role agent settings do (F5). Project history SHALL NOT record it.

### Requirement 3: Signal to agents

1. WHEN a project is paused THEN daemon SHALL send the pause message through the existing doorbell path (F4) to the foreman and to the agent assignee of every item of that project with an open agent assignment (Spec and Task coordinators, Spike assignees). No second delivery path.
2. IF an agent's terminal is gone or it cannot be rung THEN the stored pause SHALL still count for it, and R3.7 SHALL tell it at its next `pernix` command.
3. THE pause message SHALL name the project, the reason when given, who paused and when, and SHALL say: finish the current step, commit finished work, leave no half-written file, start nothing new, end the turn and wait for resume.
4. WHEN a coordinator gets the pause message THEN it SHALL pass it to each running worker by Orca message and start no worker, no role agent and no review or QA run until resume. Coordinator manual (`pernix/skills/pernix-coordinator/SKILL.md`) SHALL say so.
5. WHEN foreman gets the pause message THEN it SHALL start, dispatch and advance nothing for items of the paused project until resume, and go on with other projects. Foreman manual (`pernix/agents/pernix-foreman.md`) SHALL say so, start sweep included.
6. WHILE paused an agent SHALL still read and answer the human: threads, foreman messages, questions it already asked. A question an agent sends during pause SHALL reach the human as today.
7. WHEN an agent of a paused project runs any `pernix` command (start or wake during a pause included) THEN CLI SHALL print one stderr line naming the pause and its reason. Exit code unchanged.
8. THE pause SHALL NOT close a terminal, stop a process or end an assignment.

### Requirement 4: Refusals while paused

1. WHILE a project is paused, `pernix item start <id>` that starts an agent on an item of that project SHALL be refused, exit 10, plain text "Agents are paused in <project>: <reason>. Resume the project first." (no reason: without ": <reason>"). Start sweep is covered by this refusal.
2. WHILE a project is paused, `pernix role start` for an item of that project SHALL be refused the same way.
3. A human start of an item assigned to the human (`pernix item start <id> --human`) SHALL NOT be refused.
4. WHEN the human asks in the app to start an item of a paused project THEN its start request SHALL be recorded as today and SHALL NOT be refused or lost. It SHALL show as the card's Waiting on foreman flag and the item header line "Waits for the foreman to start the agent." (F9), under the project banner (R6.4). WHEN the project is resumed THEN the foreman SHALL start it in its start sweep.
5. WHILE a project is paused the daemon SHALL go on fetching, reading CI and PRs, ringing doorbells and recording events. Queued watch lines SHALL wait for the agent's drain as today.
6. WHILE a project is paused the daemon SHALL still merge a requested merge (`pernix pr merge`) once approved, CI green and permitted. Follow-up agent work (closeout, Done) SHALL wait for resume.
7. WHILE a project is paused, every refusal SHALL leave the item and its assignment unchanged.

### Requirement 5: Resume

1. THE paused-state banner action (R6.2, R6.4) SHALL be the `play` icon button "Resume agents". It and R1.2 SHALL open one dialog "Resume agents" for all paused projects, listing paused projects only, all chosen except R9.8, helper "Paused projects you leave out stay paused.", each row helper "Paused · <reason>".
2. THE confirm button SHALL read "Resume <n> project" / "Resume <n> projects", disabled WHILE none chosen. Cancel closes with no change.
3. WHEN human confirms THEN daemon SHALL clear the pause of each chosen project and send one resume message per agent through the doorbell path to the same set as R3.1 (foreman plus open-assignment assignees of the project at resume time).
4. THE resume message SHALL say to drain watch lines and go on from where it stopped. A coordinator SHALL pass it to its paused workers.
5. Resume SHALL NOT start an agent. An agent whose terminal is gone SHALL show `attention` `terminal-gone` as today.
6. IF a project is not paused THEN its resume SHALL be refused and change nothing.

### Requirement 6: Visible paused state

1. WHILE a project is paused, every item of it with an open agent assignment (same set as R3.1) SHALL carry flag `paused`, reason `paused` (`FlagReason::Paused`, F1), raised at the pause time, unless an assignment pause is older (F1, oldest wins). Other items of the project SHALL carry no `paused` flag. The banner covers them.
2. WHILE any project is paused, the board SHALL show a warning banner above the columns: title "Agents paused in <projects>" (names joined "a and b", "a, b and c"), body "Reason: <reason> · paused by <actor> <age> ago", `play` icon button "Resume agents" at the right.
3. THE paused flag SHALL be added to an item's flags and never replace one. Every other flag SHALL show as today. Needs you SHALL keep its count.
4. WHILE the item's project is paused, the item page SHALL show the project banner: title "Agents paused in <project>", body "Reason: <reason> · paused by <actor> <age> ago. The agent on this item waits until you resume.", Resume icon button at the right. It SHALL replace the item's own "Paused" notice: the page never shows two.
5. THE banner's icon-only action SHALL sit at the right at every size, touch size on a phone, text wrapping beside it (F8).
6. Actor SHALL read "you" for the human and "the foreman" for the foreman.
7. IF a pause has no reason THEN banner body SHALL read "Paused by <actor> <age> ago" (item page: plus the R6.4 sentence) and dialog row helper SHALL read "Paused".
8. IF paused projects differ in reason or actor THEN board banner SHALL show one line per project.

### Requirement 7: CLI for foreman

1. THE CLI SHALL offer pause and resume of one or more projects with optional reason, same rules as R2, R3, R5 (e.g. `pernix project pause --project <key>... [--reason <text>] --quote "<verbatim>"`, `pernix project resume --project <key>... --quote "<verbatim>"`).
2. IF foreman runs them without `--quote` THEN exit 10 `HumanWordRequired`.
3. IF any other agent (coordinator, worker, role agent, Spike assignee) runs them THEN exit 10, refused, nothing changed.
4. THE human SHALL run them without a quote.
5. THE CLI SHALL show paused state, reason, actor and time per project in `pernix project show` and its `--json`.
6. THE CLI resume SHALL work at any time, also WHILE agents are still stopping (R9). It is the way out when an agent takes long.

### Requirement 8: Several computers

1. A pause SHALL hold only on the computer where it was set. Other computers are not paused.

### Requirement 9: Safe to restart

How agents are counted (foreman's O2 or O4) and how the indicator looks are design. These requirements say what must be true.

1. An agent SHALL count as stopping for a paused project WHILE Orca shows it in a turn of work for that project after the pause, also IF it could not be rung. Counted agents: agent assignees of R3.1, every running Orca worker of those coordinators, and the foreman. The foreman's work on other projects SHALL NOT count. A turn ends at some time, so nothing locks for ever. No clock and no timeout decide it.
2. An agent whose terminal is gone, or that waits at a prompt, SHALL NOT count as stopping.
3. IF Pernix cannot see an agent's state (Orca not reachable, no Orca row) THEN it SHALL NOT count as stopping, and the banner SHALL NOT say "You can restart now." but "Pernix can't see what <who> is doing."
4. IF an agent waits at a prompt and a restart would lose its open question THEN the banner SHALL say "<who> waits for an answer. A restart loses it." and SHALL NOT say "You can restart now." <who> = "The agent on <item title>", "A worker on <item title>" or "The foreman".
5. A restart hits every agent on this computer. WHEN the paused projects have stopped but an agent of another project still works THEN the banner SHALL say "All agents in <projects> are waiting. <n> agents still work in other projects." (n = 1: "1 agent still works in other projects."). <projects> joined as R6.2. "You can restart now." SHALL follow only WHEN no agent on this computer works. Resume button follows only the paused projects (R9.7).
6. THE board banner and item page banner SHALL add one status sentence beside the title, at most two short lines with the R6 body. Several applying: show the first of stopping "<n> agents are still finishing their step." (n = 1: "1 agent is still finishing its step."), waits for an answer (R9.4), not visible (R9.3), other projects (R9.5), safe "All agents are waiting. You can restart now." Board: over all paused projects shown. Item page: over the item's project.
7. WHILE no project a Resume icon button would resume has fully stopped (board banner, item page banner, top bar of R1.2), that button SHALL be disabled, `aria-busy`, and show a loading indicator. Accessible name and tooltip SHALL say why: "Resume agents, <n> agents are still stopping" (n = 1: "1 agent is still stopping"). The indicator SHALL NOT rely on colour or motion only and SHALL NOT animate under `prefers-reduced-motion: reduce`. App has none yet (F11): design adds one.
8. IF several projects are paused and at least one has fully stopped THEN the Resume button SHALL be enabled. The dialog SHALL list every paused project. A row still stopping SHALL be disabled and not chosen, helper "Paused · <reason> · <n> agents are still stopping". A fully stopped project SHALL never wait for another.
9. WHEN the stopping count or any R9.6 sentence changes THEN banners and buttons SHALL update without reload.

## Constraints

- Screens and texts as approved (commit 15529265). A change to them is an open question for the human.
- Reuse `FlagKind::Paused`, `FlagReason::Paused`, the doorbell path, the local settings record and the `--quote` pattern (F1, F4, F5, F6).
- No store `SCHEMA` change.
- New icons `pause` and `play` in `web/src/ui/icons.ts`, 16 grid, 1.5 stroke.
- No UI text that exposes internal switch state (project ruling pe_8457194c34).
- Tests: scratch data dir, repo fakes, no wall-clock timing (item rules). No more tests than needed (pe_1ddfadf6eb).

## Open questions

1. **Q1.** Ruled (foreman): O2, local pernixd data. Orca and Machine Restart concern one computer.
2. **Q2.** Ruled (foreman): O1, daemon still merges (R4.6).
3. **Q3.** Ruled (foreman): texts as proposed (R6.6 to R6.8).
4. **Q4.** Ruled (human, th_d713941a56): add the sentence, Resume button disabled with loading indicator while agents stop (R9). Counting method (O2 or O4) left to design.
5. **Q5.** Ruled (foreman): new R9 texts as proposed. Human sees them on the design pictures.

## Changelog

- 2026-12-25: first draft.
- 2026-12-25: foreman change request: pause is local (R2, R8), daemon still merges (R4.6), Q3 texts (R6.7, R6.8), Paused flag only on open agent assignments (R6.1), start request kept during pause (R4.4), unreachable agents (R3.2), Q4 added.
- 2026-12-25: Q4 ruled by human: restart-safe sentence and busy Resume button (R9, R1.2, R5.1, R7.6, F11, G6).
- 2026-12-25: foreman change request: restart safe only when no agent on this computer works (R9.5), count by Orca turn state, unknown state blocks safe sentence (R9.1 to R9.3), one status sentence by priority (R9.6), Q5 ruled.
- 2026-12-26: item it_afe9727a8e: the top bar control follows the projects the page shows, not every project (R1.2).
