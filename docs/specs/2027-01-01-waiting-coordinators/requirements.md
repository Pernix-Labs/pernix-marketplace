---
status: approved
createdAt: 2027-01-01T13:00:00Z
updatedAt: 2027-01-01T14:00:00Z
approvedAt: 2027-01-01T14:00:00Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Waiting coordinators show as "Agent stopped" because they never learn to record the wait

**Spec ID:** 2027-01-01-waiting-coordinators

## Introduction

Item it_739c2ce8d2, written by the human: source of truth. Healthy coordinator that holds on purpose turns red ("Agent stopped. Woken at ..., without a result."). Human can not see what it waits for. Change: wake-up line leads with the full command, a coordinator records every wait and learns when one ended, the foreman records holds as dependencies, running sessions learn new commands and rules after an upgrade.

Builds on it_3288ccb3b7 (`docs/specs/2026-12-26-wait-permission`, cited WP) and it_885cf49669 (`docs/specs/2026-12-29-quiet-items`, cited QI). Terms as in QI.

**Hold**: coordinator stops on purpose because something else must happen first.

## Facts

Read in code at `4277a793c`. Nothing reproduced yet.

- **F1.** Wake-up text puts title first, then state, then open step. Title is shortened so that this part has at most 200 chars. (`crates/pernix-engine/src/kind.rs:504`, `crates/pernix-engine/src/kind.rs:12`)
- **F2.** CLI adds item id, line kind and key before that text, and the instruction after it. With a long title a cut at 200 chars loses the instruction (case 1). (`crates/pernix-cli/src/line.rs:435`)
- **F3.** Instruction ends at `pernix item wait <id>`. It lacks `--for` and `--until`, so it is not the full command. (`crates/pernix-cli/src/line.rs:438`)
- **F4.** A wait ends as `later-turn` when Orca showed the coordinator stopped after the wait was recorded, then working. Cause of that turn is not looked at. (`crates/pernix-rules/src/quiet.rs:443`)
- **F5.** An early end of a wait reaches only the human's pages. Coordinator gets no line. (`crates/pernix-engine/src/events.rs:184`)
- **F6.** Blocked shows while an open dependency gates a later move. Wake-up and red pause only when the dependency is all that is left to wait for. So Blocked and "Agent stopped" can stand together, as QI R3.9 decided (case 5). (`crates/pernix-rules/src/flags.rs:274`, `crates/pernix-rules/src/deps.rs:320`)
- **F7.** Card shows "Blocked" and its age. It does not name the other item. (`web/src/board/Card.tsx:231`, `web/src/text/labels.ts:61`)
- **F8.** Card shows a wait as "Waits until 15:00". What it waits for stands behind the "i" icon, by the human's decision QI P3. (`web/src/board/Card.tsx:97`)
- **F9.** An agent question in a thread already shows "Waiting on you" on the card. The label links to the thread if that question is the oldest wait for the human. (`web/src/ui/FlagChip.tsx:6`)
- **F10.** Coordinator manual names a wait for a job or CI outside the PR, and for an open question to the foreman. No other hold. (`src/pernix/skills/pernix-coordinator/SKILL.src.md:57`, `src/pernix/skills/pernix-coordinator/SKILL.src.md:121`)
- **F11.** Foreman manual on "Agent stopped": look at terminal, then restart or replace. Its dependency rule for a hold covers Planned items only. (`src/pernix/agents/pernix-foreman.src.md:86`, `src/pernix/agents/pernix-foreman.src.md:146`)

**Not proven.** Human states the cause of case 4 (a foreman mail started another turn) as "likely". F4 fits it but does not prove it. It must be proven on unfixed code, with the fakes, before the design relies on it (R3.5).

## Goals

- **G1.** A coordinator that holds on purpose and follows its instructions is never red, and the card names what is awaited.
- **G2.** One wake-up line, also cut to 200 chars, is enough to record a wait, without any manual.
- **G3.** No coordinator believes in a wait that has ended.

## Non-goals

- **NG1.** New limits for wake-up, red or wait. 15 minutes, 30 minutes and 4 hours stay (QI R1.8, R5.2).
- **NG2.** A turn that changes nothing keeps the wait. Item allows this or telling the agent. Telling is chosen: the other way reverses QI R5.8 and ruling K3.
- **NG3.** Explanation of a wait in plain sight on the card. Human put it behind the icon (QI P3).

## Requirements

Each requirement names the "Wanted" point (W1 to W7, in the item's order) and whose behaviour changes.

### Requirement 1: Instruction first (W1)

Changes: daemon's nudge text, CLI watch line.

1. WHEN Pernix wakes a coordinator for quiet THEN the line SHALL give the instruction before the item title. Title SHALL come last or on its own line.
2. WHEN that line, as `pernix watch --drain` prints it, is cut to its first 200 characters THEN it SHALL still show the full wait command: item id, `--for` and `--until`, with the form of their values.
3. R1.2 SHALL hold for every title length, item status and open step.
4. The line SHALL still name item, status and open step (QI R1.2).
5. WHEN any other nudge line asks its reader to act THEN what to do SHALL also stand before the title and within the first 200 characters.

### Requirement 2: Every hold is recorded (W2)

Changes: coordinator manual, daemon's nudge text.

1. WHEN a coordinator ends its turn while it waits for anything THEN the manual SHALL have it record who or what it waits for, whatever the reason.
2. The manual SHALL name at least: a job or CI outside the PR, an open question to the foreman, a hold ordered by the foreman until another item merges, an item the human paused.
3. IF the hold lasts longer than one wait may run THEN the manual SHALL have the coordinator record the wait again when it ends.
4. The wake-up line SHALL say that a wait is for any reason to hold, so an agent with an older manual can follow it.
5. IF the human must act first THEN R6 SHALL hold instead of a wait.

### Requirement 3: The agent learns that its wait ended (W3)

Changes: daemon's messages to the coordinator, coordinator manual.

1. WHEN a later turn of the coordinator ends its wait early THEN Pernix SHALL tell that coordinator: the wait ended, what it was for, and the full command to record it again if it still holds.
2. That message SHALL reach the coordinator before its item can turn red for that stop.
3. One ended wait SHALL cause at most one message. IF a new wait already runs THEN no message SHALL be sent. The message SHALL start no chain of ended waits and messages.
4. The message SHALL be no board change and SHALL allow no new wake-up (QI R1.9, R5.13).
5. Before the design relies on the cause of case 4, it SHALL be proven on unfixed code. IF the cause is another one THEN R3 SHALL come back to the foreman.
6. The manual SHALL say: a later turn ends the wait, also one started by mail. Record it again before the turn ends if it still holds.

### Requirement 4: Blocked items (W4)

Changes: daemon's judgement, card and item page.

1. WHILE an item shows Blocked by an open dependency THEN Pernix SHALL send no nudge because its coordinator is quiet, neither to the coordinator nor to the foreman, and SHALL not show "Agent stopped", also when work is left (Q1).
2. A terminal that is gone is no quiet agent: on a Blocked item the red "No agent" SHALL stay as today when an agent should be there.
3. WHILE an item is Blocked by an open dependency THEN the card SHALL name the item it waits for, in words such as "Blocked" with "Waits for: Import old projects".
4. Before R4.3 is built, a picture of it SHALL go to the foreman for the human's approval: light and dark, computer and phone.
5. WHILE a Blocked item with work left stands still THEN the grey "Inactive for 20m" SHALL stay beside "Blocked", as today.
6. WHEN the last open dependency that blocks the item closes THEN quiet time SHALL start at zero.
7. The approved documents of it_885cf49669 SHALL not be edited. A note in its `closeout.md` SHALL say that QI R3.9 and worked example 4 are replaced by this item.

### Requirement 5: The foreman holds an item behind another one (W5)

Changes: foreman manual.

1. WHEN the foreman tells a coordinator to hold until another item is done or merged THEN the manual SHALL have it add that dependency in the same turn, also for an item that has already started.
2. The manual SHALL have the foreman choose the kind of dependency that stops the item's next gated step.
3. WHEN "Agent stopped" arrives THEN the manual SHALL first have the foreman check whether the agent holds on purpose. IF it does THEN the foreman SHALL not restart or replace it, but see that the wait, dependency or question to the human is recorded.

### Requirement 6: The human must act first (W6)

Changes: coordinator manual, foreman manual. Card stays as it is (F9).

1. WHEN work can not go on before the human acts THEN the manuals SHALL have the agent that holds the item make sure that an open question to the human stands in a thread of the item, and open one if none does.
2. WHILE that question is open THEN the card SHALL show "Waiting on you", and the label SHALL link to that thread. IF an older wait for the human exists THEN today's order holds (WP R1.4).
3. IF the design needs a visible change for R6.2 THEN R4.4 SHALL hold for it too.

### Requirement 7: Running sessions learn after an upgrade (W7)

Changes: daemon's messages to running agents.

1. WHEN Pernix is upgraded and brings commands or rules that a running foreman or coordinator has to know THEN that session SHALL learn them without a restart and without the human.
2. R7.1 SHALL hold for Claude, OpenCode and Antigravity, also for sessions started with an older version.
3. Each session SHALL be told at most once per upgrade, and not when nothing it has to know changed.
4. The design SHALL compare at least two ways for all three agent programs.

### Requirement 8: Acceptance

Each SHALL hold as a test with the fakes and an injected clock. Cases 1, 4 and 5 are first reproduced on unfixed code.

1. **Case 1.** Long title, coordinator reads its wake-up cut to 200 characters and runs the command it shows. Expected: no red card, and the card names what is awaited, as in F8.
2. **Case 4.** Wait recorded, foreman mail starts a later turn that changes nothing, wait ends, coordinator is told and records it again. Expected: no red card, and the card names what is awaited.
3. **Case 5.** Item already Blocked by an open dependency, work is left, coordinator stops. Expected: no nudge, no red card, and the card names the item it waits for.
4. **Cut line.** R1.2 with the longest title and every open step.

## Constraints

- No decision of it_3288ccb3b7 or it_885cf49669 is reversed without the foreman's word. Ruled so far: QI R3.9 and worked example 4 are replaced (Q1).
- Running sessions of older versions see only what the service sends them.
- Manual changes reach every agent program.
- What the web app shows, the CLI shows too (project ruling).
- Texts for the human: short, plain, no internal states (project ruling).
- it_d91e4d3f3a runs in parallel: changes to shared manuals, protocol and size limits stay small.
- No test depends on wall clock, sleeps or fixed timeouts. No more tests than needed (project ruling).
- Foreman brief, "Rules for this repo", binds every task.

## Rulings

- **Q1.** Foreman, 2027-01-01: O1, Blocked by an open dependency means no nudge and no "Agent stopped", also when work is left. The human wrote the item, the opposite rule was the foreman's own change request. R4.1, R4.2, R4.5, R4.6.

## Changelog

- 2027-01-01: first draft.
- 2027-01-01: Q1 ruled (O1) into R4, closeout note for it_885cf49669 added (R4.7), case 5 updated (R8.3).
