---
status: approved
createdAt: 2026-12-29T15:56:52Z
updatedAt: 2026-12-29T18:45:26Z
approvedAt: 2026-12-29T18:45:26Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Notice when nobody works on an item, and show who has to act

**Spec ID:** 2026-12-29-quiet-items

## Introduction

Item it_885cf49669. An agent stopped in the middle of a design on 2026-12-29 at 11:50. Nobody noticed until 16:11. The board said only "Waiting on foreman", for a design that was out of date. Change: Pernix notices by itself that nobody works on an active item, wakes the right agent once, and shows on the board who has to act.

## Terms

- **Active item**: status Specifying, In Progress, Code Review, QA or PR. All item types.
- **Coordinator**: agent of the item's open assignment.
- **Helper**: a worker of a run the coordinator coordinates, an agent started with `pernix role start`, or an expert with an open question of the item. One level: helpers of helpers are not seen (F6).
- **Quiet**: active item with a coordinator, neither coordinator nor any helper works (R2), and no excuse holds (R3). Inner term: the board says "Inactive for" (R10.2).
- **Stopped by a dependency**: an open dependency really stops the item's next step (R3.8). The Blocked label alone does not mean this (F16).
- **Foreman step**: anything that raises `waiting-foreman` on an active item today (F3), a merged item that is not Done, a Spike with an accepted report that is not Done, or a running wait for the foreman (R5.7).
- **Board change**: a new history line of the item, except lines Pernix writes for a wake-up, a wait, the early end of a wait (R5.13) or a flag. A thread post counts.
- **Explanation**: the agent's own words for who or what a wait is for (R5.1).
- **Waits in a row**: waits of one item with no board change between recording one and recording the next. It does not matter how the earlier wait ended, or whom each wait is for.
- **Counted time**: time in which the computer was awake and Pernix could read Orca (R3.5). Every limit in minutes or hours below is counted time. Clock times are only: the end time of a recorded wait and, after a restart of Pernix, the two ages in R3.7.
- **Home computer**: the computer named in the item's newest assignment, open or ended (R12.1).
- **Red**: the look of today's "Needs attention".

## Facts

Checked at `aef9a6a56`.

- **F1.** `no-heartbeat` is raised only if no sign of life came since the assignment started. One sign silences it for good. (`crates/pernix-rules/src/flags.rs:214`)
- **F2.** Idle and working both reach the flag rules as `Working`. Idle is computed for the view only. (`crates/pernix-engine/src/liveness.rs:90`, `crates/pernix-engine/src/liveness.rs:346`)
- **F3.** `waiting-foreman` reasons: doc approval in the Auto Approve set, PR verdict, round cap, DAG cap, QA environment, Spike report, start request. The doc reason follows the Auto Approve set only. (`crates/pernix-rules/src/flags.rs:83`, `crates/pernix-rules/src/flags.rs:133`, `crates/pernix-rules/src/flags.rs:170`, `crates/pernix-rules/src/flags.rs:197`, `crates/pernix-rules/src/flags.rs:210`)
- **F4.** Approved, green and permitted, but no merge request: no flag. (`crates/pernix-rules/src/flags.rs:152`)
- **F5.** A gone terminal ends the assignment record. Observations are read for an open record only, so the red flag leaves with it. (`crates/pernix-engine/src/core.rs:4507`, `crates/pernix-engine/src/core.rs:605`)
- **F6.** Pernix finds running workers of the coordinator's runs, one level. (`crates/pernix-engine/src/pause.rs:246`)
- **F7.** Pernix reads each agent's `state` and `state_started_at` from Orca. (`crates/pernix-orca/src/snapshot.rs:184`)
- **F8.** Terminal gone, dispatch failed and dispatch lost send one watch line each. (`crates/pernix-engine/src/liveness.rs:75`)
- **F9.** The doorbell rings for unread events only. A drained agent is not rung again. (`crates/pernix-engine/src/watch.rs:437`)
- **F10.** An upload resets its own doc only. Doc order: requirements, design, test-cases, tasks. (`crates/pernix-rules/src/docs.rs:109`, `crates/pernix-model/src/docs.rs:14`)
- **F11.** An open agent question raises `waiting-human`, until the human posts or the thread is resolved. A question has no link to a doc. (`crates/pernix-rules/src/flags.rs:103`, `crates/pernix-rules/src/threads.rs:229`)
- **F12.** An item holds one flag per kind. Several red reasons share one place. (`crates/pernix-model/src/flag.rs:110`)
- **F13.** Dropped: only R10.3 needed it.
- **F14.** CI and conflicts are read for a linked PR from In Progress through PR. (`crates/pernix-rules/src/table.rs:743`)
- **F15.** Orca's `state` was right for Claude, Codex and OpenCode. Codex and OpenCode show `done` while a background command runs. Antigravity `done` is unproven. A message starts a Codex turn, but Codex can not read the mail. (it_885cf49669 `at_5197776475`, a report, not code)
- **F16.** Blocked is raised by status, not by what is left to do. An open "until implement" dependency raises it for the whole of Specifying, an open "until merge" one from In Progress through PR. "Until start" raises it in Draft and Planned only. (`crates/pernix-rules/src/flags.rs:67`, `crates/pernix-rules/src/flags.rs:235`)
- **F17.** "Until implement" stops only the move from Specifying to In Progress, which also needs all required docs approved. "Until merge" stops only the merge. The merge can be requested while that dependency is open. (`crates/pernix-rules/src/table.rs:203`, `crates/pernix-rules/src/deps.rs:250`, `crates/pernix-rules/src/pr.rs:91`)
- **F18.** Defect: a second computer ends the assignment of an agent that still works. Every open assignment is watched, whichever computer started it. An agent without a terminal and worker in the local Orca counts as gone, and Pernix then ends its assignment. (`crates/pernix-engine/src/core.rs:635`, `crates/pernix-engine/src/liveness.rs:231`, `crates/pernix-engine/src/core.rs:4507`)
- **F19.** An assignment names no computer. The start line of an expert does, and only that computer watches the expert. The name is the one of the repo clone. (`crates/pernix-model/src/assignment.rs:12`, `crates/pernix-model/src/consult.rs:101`, `crates/pernix-engine/src/consult.rs:214`, `crates/pernix-store/src/repo.rs:452`)
- **F20.** The item stores when its CI state was last recorded. A new head sets it again. (`crates/pernix-model/src/pr.rs:16`, `crates/pernix-rules/src/pr.rs:220`, `crates/pernix-rules/src/assignment.rs:306`)

## Goals

- **G1.** No active item stands still for more than 30 counted minutes without a red flag, unless an excuse in R3 or R5 holds. An open dependency is an excuse only when it stops the next step. Limits: a restart of Pernix (R3.7) and a second computer (R12).
- **G2.** The agent that has to act is woken first, once.
- **G3.** The board names who has to act. An outdated doc never waits for approval.
- **G4.** No agent has to remember anything for G1 to work.

## Non-goals

- **NG1.** Finding an agent that works in circles, automatic restarts, phone messages, own time limits per project. Left out by the item.
- **NG2.** Alarm for an agent that works for hours without a board change. Human: Q4 "no".
- **NG3.** "Proposal" step or designs built into Spec items. Human: "skip this for now".
- **NG4.** Command or setting for "human first". Rule 7: a thread post is enough.
- **NG5.** Judging what an agent wrote.

## Requirements

### Requirement 1: Nobody works (rules 1 and 2)

1. WHEN an item has been quiet for 15 minutes THEN Pernix SHALL wake the coordinator once.
2. The wake-up SHALL start a turn in an idle agent that can be woken, and SHALL name the item, its status and the open step.
3. The open step SHALL come from the item's own data. Examples: the doc to write or submit, the doc decision to give (R7), the review or QA run to start, the merge to request.
4. IF the item is still quiet 15 minutes after the wake-up THEN Pernix SHALL raise a red flag "Agent stopped" and send the foreman one message that names item, status and open step.
5. IF the woken agent works and stops again, and R1.9 allows no new wake-up, THEN Pernix SHALL send no second wake-up, and the red flag SHALL come 15 minutes after it stopped again.
6. WHEN the coordinator or a helper works again, or an excuse in R3 or R5 starts, THEN the red flag SHALL go away by itself.
7. WHILE a foreman step is open THEN Pernix SHALL not wake the coordinator for quiet. R6 holds instead.
8. Limits of 15 and 30 minutes SHALL be the same for all projects. No setting changes them.
9. WHEN a board change happens or a wait reaches its end time (R5.4) THEN one new wake-up SHALL be allowed. A wait that ends early (R5.8) SHALL allow none: a used wake-up stays used, and R1.5 holds.
10. IF the red flag comes again without a board change and without an ended wait (R5.4, R5.8) since the last foreman message of R1.4 THEN Pernix SHALL send no second message.

### Requirement 2: Who counts as working

1. WHILE Orca reports `working` for the coordinator or for any helper THEN the item SHALL not be quiet, for any length of time and with no board change.
2. WHEN Orca reports that the last working agent's turn ended THEN quiet time SHALL start at the time of that end.
3. WHILE the coordinator or a helper waits on a prompt for a person THEN the item SHALL count as waiting for the human, not as quiet.
4. IF the agent is Antigravity THEN `done` alone SHALL not count as stopped. It SHALL also have shown no terminal output for 60 seconds.
5. An idle foreman SHALL never be a sign that an item is quiet.
6. IF Orca reports no state for an agent THEN it SHALL count as working while its terminal shows output, and as stopped after 60 seconds without output.

### Requirement 3: Excuses

1. WHILE an item is paused, is stopped by a dependency (R3.8), is done by a human, or shows "Waiting on you" THEN R1, R4 and R6 SHALL raise nothing for it.
2. WHILE CI is pending on the current head of the linked PR THEN the item SHALL not be quiet, for at most 2 hours per head.
3. WHEN CI finishes, or the 2 hours end, THEN quiet time SHALL start at zero.
4. WHEN any other excuse of R3.1 ends THEN quiet time and the age of open foreman steps SHALL start at zero.
5. Time in which the computer sleeps, Orca is off or Orca can not be read SHALL add nothing to any limit. Time counted before SHALL stay.
6. IF the project has no CI THEN R3.2 SHALL never hold, and all other rules SHALL work the same.
7. WHEN Pernix itself restarts THEN every timer SHALL start at zero: quiet time, age of open foreman steps, and the 5 minutes of R4.1. That costs at most 30 minutes once. For a restart this goes before R3.5 and R4.2. What the history or the item holds SHALL stay:
   - Used wake-ups, sent foreman messages, waits and ended waits. IF the wake-up of R1.1 is used THEN red SHALL come after 15 minutes of new quiet time.
   - IF a foreman message of R1.4 stands after the last board change and after the last wait end (R5.4, R5.8), and the item is still quiet, THEN the red flag of R1.4 SHALL show at once, with no new message (R1.10).
   - IF the wake-up line of R6.1 for a foreman step that is still open is at least 15 minutes old THEN "Waiting on foreman" SHALL be red at once.
   - The 2 hours of R3.2 SHALL count from the time that the item stores for its CI state (F20). Sleep then counts too, which can cost one early wake-up.
8. An item SHALL count as stopped by a dependency only in these cases:
   - "Until implement": the item is in Specifying, all its required docs are approved, and no doc decision (R7) is open.
   - "Until merge": the item is in PR, and every other condition for the merge holds, the merge request included.
   - "Until start": before the start only. The item is not active then, so no rule holds anyway.
9. WHILE an item shows Blocked but R3.8 does not hold THEN R1, R4 and R6 SHALL hold as without the dependency.

### Requirement 4: No agent at all (rule 5)

1. WHEN an active item has had no open assignment for 5 minutes THEN Pernix SHALL raise a red flag "No agent".
2. The flag SHALL stay until a new agent starts, the item leaves the active statuses, or an excuse of R3.1 starts.
3. WHEN a terminal closes THEN the foreman SHALL get today's message at once (F8). The flag SHALL send no further message.
4. A recorded wait (R5) or pending CI SHALL not hide this flag.
5. IF the PR is merged, or the item is a Spike with an accepted report, THEN this flag SHALL not be raised. R6.4 holds instead.

### Requirement 5: A wait with an end (rule 3)

1. The CLI SHALL let the coordinator record a wait at any time while the item is active, also without a wake-up. It takes: item, who or what is waited for, and until when. Who or what is `foreman` or free words. One command for both.
2. The CLI SHALL refuse, and name the reason, when: who or what is empty, the time is not in the future, the time is more than 4 hours ahead, the item is not active, or the caller is not the item's coordinator.
3. WHILE a wait runs and the item has a coordinator THEN the item SHALL not be quiet.
4. WHEN the end time passes THEN the wait SHALL end by itself, and quiet time SHALL start at zero: wake-up after 15 minutes, red after 30.
5. A wait SHALL be in the history: who recorded it, who or what for, until when.
6. A woken agent that does the step or asks the human in a thread SHALL need no wait.
7. WHILE a wait for `foreman` runs THEN it SHALL be a foreman step (R6), open since the wait was recorded. It excuses the coordinator, never the foreman.
8. WHEN the coordinator starts a later turn than the one that recorded the wait, or a new coordinator starts, THEN the wait SHALL end at once. A prompt answered inside the same turn is no later turn. A helper's turn does not end it. No agent has to clear a wait.
9. WHEN the coordinator records a new wait THEN it SHALL replace the running one.
10. WHEN a second wait in a row is recorded THEN Pernix SHALL accept it and send the foreman one message that names the item, who or what is waited for, and until when. Further waits in the same row SHALL send no message. After a board change a new row starts.
11. Dropped: rare case, high cost (K1). Each wait for `foreman` is a foreman step of its own, and its age starts at zero (R5.7).
12. The coordinator manual SHALL say: when you ask the foreman and end your turn, record a wait for `foreman`. Pernix does not read Orca questions.
13. WHEN a wait ends early (R5.8) THEN Pernix SHALL write one history line that names why: a later turn of the coordinator, or a new coordinator. The line is no board change: a used wake-up stays used. The ended wait SHALL not come back after a restart.

### Requirement 6: The foreman is late (rule 4)

1. WHEN a foreman step has been open for 15 minutes THEN Pernix SHALL wake the foreman once for that step and name item and step.
2. WHEN the step has been open for 30 minutes THEN "Waiting on foreman" SHALL turn red.
3. R6.1 and R6.2 SHALL hold whether the foreman is idle or works on something else.
4. WHEN an item's PR is merged and the item is not Done THEN closing it SHALL be a foreman step, open since the merge. The same holds for a Spike since its report was accepted.
5. WHEN the step is done THEN its label SHALL go away, and quiet time of the item SHALL start at zero.
6. IF no foreman runs THEN Pernix SHALL skip the wake-up. R6.2 SHALL still hold.
7. For a wait for `foreman` the wake-up SHALL name the step "answer the coordinator". Its age counts from the start of that wait (R5.7).

### Requirement 7: An outdated doc stops waiting (rule 6)

1. WHEN a doc gets a new version THEN every later doc (order in F10) that waits for approval SHALL go back to draft, with a history line that names the cause.
2. WHEN a doc gets a new version THEN every later approved doc SHALL stay approved, and Pernix SHALL ask the coordinator for one decision per such doc: "still fits" or "it matters".
3. The request SHALL reach the coordinator as a watch line that names the changed doc, the later doc and the command to answer.
4. The CLI SHALL take the decision as: item, doc, one of the two answers, and a short reason.
5. The CLI SHALL refuse an answer without a reason, for a doc with no open decision, or from anyone but the item's coordinator.
6. WHILE a decision is open THEN Pernix SHALL refuse to submit or approve a doc later than the one in question, and SHALL refuse every move of the item to its next working status. The refusal SHALL name the open decision and the command that answers it. Limits:
   - It SHALL never refuse a new version of an earlier doc, a change request, or a move back.
   - It SHALL never refuse the human, also when the foreman records his word.
7. WHEN the answer is "still fits" THEN the approval SHALL stay.
8. WHEN the answer is "it matters" THEN the doc SHALL go back to draft and need a new approval by the item's normal approval route. The same version may be submitted again.
9. Decision, reason, actor and time SHALL be in the history.
10. IF the earlier doc gets another version WHILE a decision is open THEN one decision SHALL stay open, for the newest version. IF it was already answered THEN Pernix SHALL ask again.
11. IF the coordinator is replaced THEN the open decision SHALL pass to the new coordinator.
12. Docs that were out of date before this feature was installed SHALL raise no decision.
13. IF the doc in question itself leaves approved, by a new version or a change request, THEN its open decision SHALL end. It needs a new approval anyway.

### Requirement 8: You are asked in a thread (rule 7)

1. WHEN an agent posts a question to the human in a thread THEN the item SHALL show "Waiting on you", as today.
2. WHILE any agent question to the human that needs a reply is open on the item THEN the item SHALL not show "Waiting on foreman" for a doc.
3. WHEN the human answers or the thread is resolved THEN "Waiting on foreman" SHALL come back if a doc still waits for approval.
4. Other foreman steps SHALL keep their label while the question is open.
5. No new command, mark or setting SHALL be needed.

### Requirement 9: Agents that can not be woken

1. IF the coordinator can not be woken, such as Codex, THEN Pernix SHALL send it no wake-up and SHALL tell the foreman after 15 minutes instead, with the reason.
2. IF the item is still quiet at 30 minutes THEN R1.4 SHALL hold.
3. IF the foreman can not be woken THEN R6.6 SHALL hold.

### Requirement 10: Board, item page and CLI

1. The board card and the item page SHALL show:

| Case | Shown |
|---|---|
| Coordinator or helper works | As today, no new label |
| Quiet for less than 5 minutes | As today, no new label |
| Quiet for 5 minutes or more, no red flag yet | Grey "Inactive for 20m", with the real time |
| Red flag of R1 | Red "Agent stopped", with what happened (R10.9) |
| Wait for something else runs, nobody works | "Waits until 15:00" with an "i" icon (R10.8), in the viewer's local time. The explanation, such as "load test", stands behind the icon only. The CLI prints it in the line |
| Foreman step open, under 30 minutes | "Waiting on foreman", as today |
| Foreman step open, from 30 minutes | "Waiting on foreman" in red |
| Wait for `foreman` runs | The two rows above, by its age (R5.7). No "Waits until". Item page and CLI also say that the coordinator asked, and until when it waits (R10.10) |
| Red flag of R4 | Red "No agent" |
| Human has to act | "Waiting on you", no "Inactive for" |
| Blocked, and stopped by the dependency (R3.8) | "Blocked" as today, no label of R1, R4 or R6 |
| Blocked, but work can go on (R3.9) | "Blocked" as today, and beside it the label of the row above that holds |

2. "Inactive for" SHALL show from 5 minutes. The time SHALL count from the start of quiet time, so the first label is "Inactive for 5m". It SHALL be written with "m" and "h", as in the other labels. CLI and messages SHALL use the same words as the board for every label of R10.1.
3. Dropped: the human removed "last change x ago" (P1). It shows on no card, no item page and not in the CLI. No new field carries the time to the web app or CLI unless something else reads it.
4. IF another red reason holds at the same time THEN the item page and the CLI SHALL still show the R1 or R4 reason (F12).
5. State SHALL reach a screen reader in words, not by colour only. The "i" icon SHALL have a name, and the text of its tooltip SHALL be read out.
6. `pernix item show`, `pernix item list` and their `--json` SHALL carry every state of R10.1, the explanation of a running wait as text, and open decisions of R7 (charter K14).
7. Text SHALL name no internal switch or state (project ruling).
8. WHEN the viewer hovers, focuses, clicks or taps the "i" icon of "Waits until" THEN a tooltip SHALL show the explanation, on the card and on the item page. Limits:
   - The text is full, wrapped and plain.
   - A click or tap on the icon of a card SHALL not open the item.
   - On the phone the target SHALL be 44 px, and the card SHALL not get taller by it.
   - It SHALL use the popover or tooltip component that exists.
9. WHILE "Agent stopped" shows THEN its tooltip or the item page, and the CLI, SHALL say what happened: woken without result, or never woken because the agent can not be woken, such as Codex (R9.1).
10. The item page SHALL not repeat a label as a sentence. A sentence SHALL only give a fact that the label does not hold, preferably in the tooltip of that label. No fact SHALL show twice.

### Requirement 11: Worked examples

Each SHALL hold as a test with an injected clock.

1. **Day of the example.** Design in the Auto Approve set.

| Time | Event | Expected | From |
|---|---|---|---|
| 11:06 | Design submitted | "Waiting on foreman" | F3 |
| 11:09 | Pictures posted with a question | "Waiting on you" only | R8.1, R8.2 |
| 11:15 | Human answers | "Waiting on you" gone. "Waiting on foreman" back, age from zero | R8.3, R3.4 |
| 11:17 | New requirements uploaded | Design back to draft | R7.1 |
| 11:18 | Requirements approved, agent works | No label | R2.1 |
| 11:50 | Agent stops | Quiet time starts | R2.2 |
| 12:05 | Still quiet | One wake-up to the coordinator | R1.1 |
| 12:20 | Still quiet | Red, message to the foreman | R1.4 |

2. **Crash at night.** 22:00 terminal closes: foreman message (R4.3). 22:05: red "No agent" until a new agent starts (R4.1, R4.2).
3. **Forgotten merge.** 13:20 CI pending: no alarm (R3.2). 14:00 green and approved, merge permitted, not requested: quiet time starts at zero (R3.3). 14:15: coordinator woken, step "request the merge" (R1.1, R1.3). 14:30: red (R1.4).
4. **Blocked, but work can go on.** Spec item in Specifying with an open "until implement" dependency. Requirements approved, design not written yet.

| Time | Event | Expected | From |
|---|---|---|---|
| 10:00 | Agent writes the design | "Blocked" only | R2.1, R10.1 |
| 10:20 | Agent stops in the middle | "Blocked" only, quiet time starts | R2.2, R3.9 |
| 10:25 | Still quiet | "Blocked" and "Inactive for 5m" | R10.2 |
| 10:35 | Still quiet | One wake-up to the coordinator, step "write the design" | R1.1, R1.3 |
| 10:50 | Still quiet | "Blocked" and red "Agent stopped", message to the foreman | R1.4 |

   Later on the same item:

| Time | Event | Expected | From |
|---|---|---|---|
| 13:00 | All docs approved, agent stops, dependency still open | "Blocked" only, no wake-up, no red | R3.1, R3.8 |
| 15:00 | Dependency is Done | "Blocked" gone, quiet time starts at zero | R3.4 |
| 15:15 | Nobody moved the item | One wake-up, step "move to In Progress" | R1.1, R1.3 |

### Requirement 12: Two computers on one board

Only the computer that started an agent judges it. An agent that this computer can not see is never "quiet" and never "no agent" here.

1. WHEN an assignment is recorded THEN Pernix SHALL store in it the name of the computer that started the agent. It SHALL be the computer name that experts already use (F19). No second way to name a computer.
2. WHILE another computer is the item's home computer THEN this one SHALL not judge the item: no quiet time, no wake-up, no foreman message, no red flag of R1 or R4, no late foreman (R6), and no flag or message that the agent is gone or gave no sign of life (F1, F8).
3. WHILE another computer is the item's home computer THEN this one SHALL not end the assignment because it can not see the agent (F18). A command of an agent or the human can end it on any computer, as today.
4. The home computer SHALL judge by R1 to R9 as if it were the only one. A board change that comes from another computer SHALL count as a board change.
5. IF the newest assignment names no computer (older records) THEN every computer SHALL judge the item, and end the assignment, as today. IF the item has no assignment THEN every computer SHALL judge it.
6. A computer that does not judge the item SHALL still show what the item itself says: status, "Waiting on foreman" without red for its age, "Waiting on you" and "Blocked". It SHALL show no "Inactive for" and no "Waits until".

## Constraints

- **Gate for the design:** after these requirements the human sees pictures of the new board states, before the design is approved and before anything is built. No approval of the design before he has answered in a thread.
  - Views: list card, item page, phone. Each in light and dark.
  - States: agent woken ("Inactive for 20m"), agent waits ("Waits until 15:00" with the "i" icon, explanation closed and open), red "Agent stopped" with what happened (R10.9), foreman late, red "No agent", waiting on you, and Blocked beside "Inactive for 20m" (R3.9).
  - He answered the first pictures on 2026-12-29 (P1 to P3). He gets new pictures: board dark and light, phone, item page dark, one tooltip open on a card and one on the phone. No fact shows twice, and the gate stays closed until he has answered those.
  - Pictures and the draft post go to the foreman first.
- The design says which text the card shows when several red reasons hold (F12).
- The rules use item data and Orca's agent state only. Never language, build tool or UI of a project.
- No test depends on wall clock, sleeps or fixed timeouts. No more tests than needed (project ruling).
- Pernix restarts, stops and answers no agent.
- Later docs: the defect F18 is its own DAG task, first a test that fails on main, then the fix. Two computers get one QA case with two data dirs on one shared repo, if that is possible without a second Mac. If not, the test cases say so.
- The agent manuals say what to do on a wake-up, how to record a wait (R5.12) and how to answer a decision.
- Item section "Rules for this repo" binds every task.

## Accepted limits

- A helper of a helper is not seen. One spare wake-up is possible.
- A Codex or OpenCode background command looks quiet. The woken agent records a wait.
- An abandoned dependency that stops the next step (R3.8) excuses like an open one. "Blocked" already says to remove or replace it.
- An unrelated open question to the human also hides "Waiting on foreman" for a doc. The board then says "Waiting on you", which is still true.
- Pernix does not read Orca questions. A coordinator that asks the foreman, ends its turn and records no wait looks quiet and is woken.
- Any later coordinator turn ends a wait, also one started by other mail. The agent records the wait again if it still holds.
- If Orca shows no new turn, for example when an agent stays `working` across two turns, a wait can run to its end time.
- An agent that posts on the board at every wake-up is woken again each time.
- With restarts of Pernix more often than every 15 minutes, no wake-up and no red come (H5).
- Two computers (C2): a foreman on another computer than the agent gets no wake-up line. While the agent's computer is off, the others show no alarm. Assignments from before the update, items without an assignment, and computers with the same name can cause one extra message. A computer renamed while its agent runs can miss an alarm.
- Usage limits, crashes other than a closed terminal, and lost network were not tested with Orca.

## Rulings

By the foreman, 2026-12-29.

- **Q1.** Any open question to the human hides the foreman label for a doc: threads have no link to a doc. R8.2.
- **Q2.** Every history line is a board change, except Pernix's own for wake-up, wait and flag: a reply is progress. Terms, R1.9.
- **Q3.** Only the coordinator records a wait, at any time: saves a spare wake-up. R5.1, R5.2.
- **Q4.** Fresh start after a wait. Second wait in a row gives one foreman message: no dead item hides for a day. R5.4, R5.10.
- **Q5.** Red 15 minutes after the woken agent stopped again, one foreman message. R1.5, R1.10.
- **Q6.** Merged item or accepted Spike: foreman step only, its agent is gone on purpose. R4.5, R6.4.
- **Q7.** No state from Orca: use terminal output, 60 seconds. R2.6.
- **Q8.** Replaced by K2.
- **Q9.** Orca questions are not read. A wait for `foreman` keeps rule 4 running. One command. R5.1, R5.7, R5.12.
- **R7.6.** Confirmed with three limits, in R7.6.
- **Change request 1.** Blocked excuses only when the dependency stops the next step: else the item that stood still would never raise an alarm. R3.1, R3.8, R3.9.
- **Change request 2.** "Inactive for" from 5 minutes: a label that comes and goes teaches people to ignore it. R10.2.

Revision after the first design draft:

- **K1.** Dropped, each wait for the foreman starts at zero: rare case, high cost. R5.11, R6.7, R10.1.
- **K2.** Timers start at zero after a restart, no file: costs at most 30 minutes once, what must survive is in the history. R3.7.
- **K3.** Kept: a later turn ends the wait. R5.8.
- **H1.** An early end writes one history line with the reason. No board change, does not reset the one wake-up. R5.13, R1.9.
- **H2.** After a restart the CI excuse counts from the stored CI time. R3.7.
- **H3.** After a restart a foreman step is red at once if its wake-up line is at least 15 minutes old. R3.7.
- **H4.** "Red at once" needs a message after the last board change and after the last wait end. R3.7.
- **H5.** Restarts more often than every 15 minutes: accepted limit.
- **C1.** The assignment names the computer, by the name experts use. Only that computer judges the item or ends the assignment for a gone agent. R12.
- **C2.** Costs of two computers: accepted limit.

By the human, 2026-12-29, answer to the pictures (th_66c7c94103):

- **P1.** "Remove the "Last change x ago" from all cards", item page too. Newer than the item text line "The card only shows the time since the last change", so it goes before it. "Board change" stays as a term for the wake-up rules. R10.3, R10.6, R5.13, R12.6.
- **P2.** "Quiet for 20m" is now "Inactive for 20m". R10.1, R10.2.
- **P3.** "Waits until 15:00" gets an "i" icon. Hovering or clicking it shows the agent's explanation. R10.1, R10.5, R10.6, R10.8.

By the foreman, 2026-12-29, details of that answer:

- **P4.** "Last change" leaves the CLI too. No new field for the time of the last change if nothing else reads it. R10.3.
- **P5.** One version of the wait label, without the reason, so no card gets taller. R10.8.
- **P6.** The red labels say "Agent stopped" (R1) and "No agent" (R4): the human found the old names too similar. The item text has the old names. R1.4, R4.1, R10.1.
- **P7.** "Agent stopped" says what happened: woken without result, or never woken. R10.9.
- **P8.** A label at the top is enough, no second sentence (human, ms_1d6ef71f78). it_d8bcb6dc79 redesigns the top section after this item. R10.10.

## Changelog

- 2026-12-29: first draft.
- 2026-12-29: foreman rulings Q1 to Q9 and R7.6 folded in, early end of a wait added, picture gate named in full, open questions closed.
- 2026-12-29: change requests 1 (Blocked) and 2 ("Quiet for" from 5 minutes) applied, worked example 4 added.
- 2026-12-29: revision after the first design draft: K1 dropped, restart starts timers at zero (K2), early end of a wait in the history (H1), Requirement 12 for two computers, F18 to F20 added.
- 2026-12-29: answer of the human to the pictures: "last change" dropped (R10.3), "Inactive for 20m" (R10.2), "i" icon with the explanation (R10.8), red labels "Agent stopped" and "No agent" (R1.4, R4.1), what happened (R10.9), no repeated sentence (R10.10).
