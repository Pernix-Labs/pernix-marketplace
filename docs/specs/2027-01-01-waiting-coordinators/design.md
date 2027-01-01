---
status: approved
createdAt: 2027-01-01T14:30:00Z
updatedAt: 2027-01-01T17:00:00Z
approvedAt: 2027-01-01T17:00:00Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Waiting coordinators show as "Agent stopped" because they never learn to record the wait

**Spec ID:** 2027-01-01-waiting-coordinators
**Requirements:** [requirements.md](./requirements.md)

## Overview

- **R1:** pernixd writes the whole wake-up line: wait command first, title last.
- **R3:** when a later turn ended a wait and everybody stopped, coordinator gets one line with the command. Decided from history.
- **R4:** Blocked by an open dependency mutes wake-up and red, not the quiet timer. Card shows chip "Blocked by", as the item page does.
- **R7:** after an upgrade each running foreman and coordinator gets one watch line with the new rules in it.
- **R2, R5, R6:** manual text only.

## Reproduction on unfixed code

Code: `f93691270` (code same as `4277a793c`), scratch copy, scratch HOME, fake Orca rows, injected clock. Temporary tests on the rig of `crates/pernix-engine/tests/quiet.rs`, not committed.

```text
cargo test -j4 -p pernix-engine --all-features --test quiet repro_ -- --nocapture --test-threads=1
cargo test -j4 -p pernix-cli --lib repro_cut -- --nocapture
```

Output below is shortened to the fields that matter. Times count from the moment the coordinator first stopped (`STOP`).

**Case 1, reproduced.** Title of 108 chars, line of 304 chars, printed by the CLI's own code and cut at 200:

```text
it_0100000077 nudge nudge-cdba2c4eebe71874/0 by=system Import projects from the old planning tool and keep every id, label and attachment as it was before the move: Inactive for 15m (InProgress). Open
STOP+15m32s  quietSince, owed(coordinator,foreman)=(1, 0)
STOP+31m00s  red agent-stopped, owed=(0, 1)
```

**Case 4, reproduced.** Wait recorded, turn over, another turn without any board change, turn over:

```text
STOP+16m05s  wait recorded, turn over      standing.wait set
STOP+16m11s  a later turn starts           standing=null
STOP+16m20s  that turn is over             quietSince, owed(coordinator,foreman)=(0, 0)
STOP+33m00s  17 minutes after the wait     red agent-stopped, owed=(0, 1)
history (s): 900 nudge quiet | 960 waits | 971 wait-ended later-turn | 1880 nudge agent-stopped
```

Control, same minutes without that turn: `standing.wait` still set at `STOP+33m`, no red, no `wait-ended`.

**Cause of case 4, proven:** a later turn ends the wait, also one that changes nothing, and nobody tells the coordinator. `early_end` is the only code that writes `later-turn` (`crates/pernix-rules/src/quiet.rs:443`). It reads only Orca's working and stopped, never what started the turn. So mail is enough, and so is anything else. This is the mechanism the human called likely. Red came after 15 minutes, not 30, because the coordinator had been woken before (`quiet.rs`, `quiet()`: `w.at < x.from` gives limit `WAKE`). That fits 19:43:56 to 19:59 in the item.

**Case 5, reproduced.** In Progress, open dependency `until: merge`:

```text
STOP+15m32s  flag blocked, quietSince, coordinator woken
STOP+31m00s  flags attention(agent-stopped) + blocked, foreman told
```

## Code reuse

- **Wake-up text** (`crates/pernix-engine/src/kind.rs`, `nudge`, `titled`): order turned round.
- **Quiet rule** (`crates/pernix-rules/src/quiet.rs`, `judge`, `Points`, `command`): one more line, one more mute.
- **Audience** (`crates/pernix-engine/src/events.rs:184`): `NudgeTo::Coordinator` already goes to the coordinator only.
- **Pause lines** (`crates/pernix-engine/src/watch.rs`, `set_pauses`, `owe_pauses`; `crates/pernix-cli/src/watch.rs`, frame `pause`): model for the upgrade line.
- **"Blocked by" with linked tooltip** (`web/src/item/LinkTip.tsx`, `depInfo` in `web/src/item/chips.ts`): used by the card as it is.

## R1: Wake-up line

`kind.rs` builds the whole text in the event summary, command included. The CLI suffix `| do it, ask the human in a thread, or: pernix item wait <id>` and its field `woken` go (`crates/pernix-cli/src/line.rs:435`).

`<cmd>` = `pernix item wait <id> --for "<foreman|what>" --until <YYYY-MM-DDTHH:MM:SSZ>`, always 84 chars. Both value forms are those of `pernix item wait --help`.

| `why` | Text, title last |
| --- | --- |
| `quiet` | `Waiting for anything? <cmd>. Else: <step> (<status>, inactive 15m). <title>` |
| `quiet`, blocked by an abandoned item | `Waiting for anything? <cmd>. Its dependency was abandoned: ask the foreman to remove or replace it (<status>). <title>` |
| `late` | `Do this step: <step>. Waiting on foreman for 15m (<status>). <title>` |
| `cannot-wake` | `Type to the agent in its terminal, Pernix can't wake it. Open step: <step>. Inactive for 15m (<status>). <title>` |
| `agent-stopped` | `Does the agent hold on purpose? If not, restart or replace it. Agent stopped (<status>), woken at 14:00 UTC, without a result. Open step: <step>. <title>` |
| `wait-ended` (new, R3) | `Your wait ended. Still waiting? <cmd> It was for: <what>` |

Longest `quiet` line, longest step and status, title cut to what is left:

```text
it_0100000077 nudge nudge-cdba2c4eebe71874/0 by=system Waiting for anything? pernix item wait it_0100000077 --for "<foreman|what>" --until <YYYY-MM-DDTHH:MM:SSZ>. Else: decide whether requirements still fits (Specifying, inactive 15m). Import projects fro
```

Same for an item blocked by an abandoned one. Same start, so the command ends at char 161 here too:

```text
it_0100000077 nudge nudge-cdba2c4eebe71874/0 by=system Waiting for anything? pernix item wait it_0100000077 --for "<foreman|what>" --until <YYYY-MM-DDTHH:MM:SSZ>. Its dependency was abandoned: ask the foreman to remove or replace it (Specifying). Import p
```

Why R1.2 and R1.3 hold:

1. Prefix is always 55 chars: item id 13, `nudge` 5, key `nudge-` plus 16 hex plus `/0` 24, `by=system` 9, four spaces.
2. `Waiting for anything? ` is 22 chars, `<cmd>` 84. The command ends at char 161, before the cut at 200.
3. Title, status and step all stand after it, so none of them can move it.

Text after the prefix stays within `SUMMARY_MAX` (200). Longest text without title: 181, so the title keeps at least 19 chars. With an abandoned dependency: 192 and 8. The id names the item in any case.

**Abandoned dependency** is a new `OpenStep::AbandonedDependency`. `open_step` returns it before every other step when an abandoned item blocks this one and no open item does. In lines to the foreman it reads `Open step: remove or replace the abandoned dependency`. With it, `agent-stopped` has 184 chars without title, `cannot-wake` 143: both whole.

`Waiting for anything?` covers every reason (R2.4). "Ask the human in a thread" leaves this line for lack of room. It stays in the manuals (R6) and in the upgrade line (R7).

`Op::Waits { again: true }` tells the foreman a fact and holds no instruction: unchanged.

## R3: The agent learns that its wait ended

`early_end` stays. It ends the wait when the later turn starts. Ending it only when that turn stops was rejected: "Waiting on foreman" and its wake-up would go on while the coordinator already works with the answer.

New `NudgeWhy::WaitEnded`, to the coordinator. `judge` writes it when all of these hold, all read from history and this check:

1. Newest wait was cut by `WaitEnded { LaterTurn }`, and its `until` is not over yet.
2. No `WaitEnded` nudge stands after that cut.
3. Nobody works on the item (`t.idle`), and Orca can be read.
4. Item is not paused, and Pernix can wake the coordinator.

No newer wait can exist under 1: the newest one counts. The key hashes the wait's time, so a repeat after a crash replays the same line.

`until` is over: no message. Nobody believes in a wait past its own end, and the normal wake-up follows.

| Requirement | How |
| --- | --- |
| R3.1 | Line holds "ended", the full command, and what it was for. `<what>` is cut to the 71 chars left |
| R3.2 | Sent at the first check after everybody stopped. Red needs 15 more minutes at least |
| R3.3 | Conditions 1 and 2 |
| R3.4 | It is an `Op::Nudge`: `board_change` leaves it out, and `Points.woken` reads only `quiet` and `cannot-wake`. So no board change and no new wake-up |

```mermaid
sequenceDiagram
  participant F as Foreman
  participant P as pernixd
  participant C as Coordinator
  C->>P: wait W1, turn stops
  F->>C: mail starts turn T1
  P->>P: T1 works: W1 ends (later-turn)
  alt T1 records W2
    C->>P: wait W2, turn stops
    Note over P: newest wait runs: no message
  else T1 records nothing
    C-->>P: turn stops
    P->>C: message X: wait ended, command
    Note over C: turn T2 reads X
    alt T2 records W2
      C->>P: wait W2, turn stops
      Note over P: nothing pending, W2 stays
    else T2 only reads and stops
      C-->>P: turn stops
      Note over P: X stands after the cut: no second message
    end
  end
```

**It ends, step by step:**

1. X is written only while nobody works and no wait runs.
2. X starts at most one turn, T2. No wait runs when T2 starts, so T2 can not end one.
3. T2 records W2: W2 is newer than T2's start. Only a turn after T2 can end it, and X is read, so Pernix starts none for X.
4. T2 only reads and stops: no wait runs, so `early_end` writes nothing. X already stands after the cut, so condition 2 stops a second X. Then the normal limits run: red 15 or 30 minutes later, as for any agent that does nothing.
5. T2 does not even drain: the doorbell sends at most twice per mailbox until a drain (`watch.rs`, `eligible`). The re-ring comes after 30 minutes. If it ends a wait that T2 recorded without reading, one more X is owed in the same undrained cycle, and that cycle has no send left.
6. Race: foreman mail starts T2 within the 2 seconds before X rings, and T2 records W2 without reading X. X then starts T3, which ends W2. T3 reads X. It records again: no message. It does not: one X for W2, and its turn starts without a running wait, as in step 2.

So every X needs a wait ended by a turn that X did not start, except once in step 5 or 6. Messages can not feed themselves.

**Price:** one short turn when a coordinator stops after an ended wait without recording one, also if it is done waiting.

## R4: Blocked items

### Judgement

`excused` is not widened: that would also hide "No agent" and "Inactive for". `stopped_by_dependency` gets narrower: it counts open targets only, no abandoned ones.

```text
blocked = some flag is Blocked with reason Dependency { abandoned: false }
```

- Quiet timer runs as today, so `quiet_since` and "Inactive for 20m" stay (R4.5).
- While `blocked`, `judge` does not call `quiet()`: no wake-up, no message to the foreman, no "Agent stopped" (R4.1).
- `t.no_agent` is not touched: red "No agent" as today (R4.2).
- New `Timers.blocked` holds the answer of the last check. Was true, is now false: quiet timer starts at `now` (R4.6).
- `first` check after a pernixd restart: the timer starts at `now` already.
- Full limits after that: adding a dependency is a board change, so a wake-up from before it no longer counts. Wake-up after 15 minutes, red after 30.
- Foreman steps that are open too long (`late`) stay: they are not about a quiet coordinator.
- R3's message stays too: it is about a wait, not about quiet.

When the open dependency is all that is left, `excused` holds and neither "Inactive for" nor "No agent" shows: as today.

**Limit of item count** (`Capacity`) also shows "Blocked": not muted, the requirement speaks of dependencies only.

**Abandoned target:** not muted, because it never gets Done and somebody has to act (Q1).

- Holds also when that dependency is all that is left: then "Inactive for" and "No agent" show too. Today `stopped_by_dependency` (`crates/pernix-rules/src/deps.rs:320`) excuses it like an open one.
- Target is abandoned while the item was muted: `blocked` turns false, quiet time starts at zero. Wake-up after 15 minutes names the step (R1), red after 30.
- An open and an abandoned target together: muted until the open one is Done (R4.1), then as above.

### Card: option A

Choice A came from the foreman with the coordinator's agreement. The human's answer is still to come, and nothing of this section is built before it (R4.4). Pictures are on the item: A and B, light and dark, computer and phone.

- Chip "Blocked by 2h" with the "i", tooltip as on the item page: linked id, title, "Merge waits until it is Done."
- Text from `depInfo`, one source for page and card. Title comes from the board entries. Unknown title: the variants that `depInfo` has today.
- "Blocked" stays for the item limit.
- Chip stands outside the card's own link, as "Waiting on you" does.
- The card's spoken name says "Blocked by", age, id and title.
- **Chips in one row are aligned.** In the first drawing "Blocked by" stood about 2 px higher than "Inactive for". Cause: it was a direct child of `.px-card__flags`, the other chips stand in a `<span>`. In the same `<span>`, both tops are equal (measured at phone width: 413 and 413, 559 and 559). Build it so.

Option B (title in the chip) was dropped: twice as wide, cuts long titles, differs from the item page.

**Size.** `LinkTip`, its styles and the text move from the item page to the entry. Measured on a build: entry 60592 before, 61303 after, +711 bytes, without `depInfo`. Recorded limit is 60210. `web/src/item/LinkTip.tsx` is a new module in the entry list of `web/scripts/size-limits.mjs`. Foreman allowed both (Q2):

- Recorded `entry` is raised to the measured value of the finished build, not to the estimate above.
- `LinkTip.tsx` joins `ENTRY_MODULES`. No function is cut for size.
- Measured again after main is merged in: it_d91e4d3f3a and it_d67ccd24cc change the same number. So the task that sets it measures last.

**CLI.** `pernix item show` and `item list` print "Blocked by it_4c1a90be27 2h" instead of "Blocked 2h" (`crates/pernix-cli/src/out.rs:763`). Item limit: "Blocked", as today.

### Closeout note of it_885cf49669

`docs/specs/2026-12-29-quiet-items/closeout.md`, section "Where the code differs from the approved documents", gets one line. it_739c2ce8d2 replaces three things: R3.9, worked example 4, and the decision that an abandoned dependency excuses like an open one (its `requirements.md:285`). An item blocked by an open dependency is neither woken nor red, one blocked by an abandoned item only can be both. Its approved documents stay untouched.

## R7: Running sessions learn after an upgrade

A running session keeps its old manual and old hooks. The binaries are replaced in place, so its next `pernix` call runs the new CLI. Old manuals of all three programs know the doorbell: mail from `pernix`, then `pernix watch --drain`.

| Way | Claude, old session sees | OpenCode, old session sees | Antigravity, old session sees | Verdict |
| --- | --- | --- | --- | --- |
| **W-A. Upgrade line with the rules in it** | Orca mail `pernix: 1 new watch events; run pernix watch --drain`, which wakes it. Drain prints the line | Same mail, taken at turn end. Drain prints the same line | Same as OpenCode | **Chosen.** Reaches all three with what they already know |
| **W-B. Only self-contained lines (R1, R3)** | The wait command, once it was quiet for 15 minutes | Same | Same | Not enough alone: a foreman never learns to add a dependency. Kept as a second net |
| **W-C. Line that says "read the manual again"** | Mail, then a path. New files lie in a new version folder that the session does not know | Mail, then a path. Its files change only when its own plugin is updated | Same as OpenCode | Rejected: about 25 to 31 KB to read again, other path per program, perhaps still the old text |
| **W-D. Session hook** | Nothing: hooks were loaded from the old version | Nothing from the new version | Nothing from the new version | Rejected: does not reach the sessions in question |

### Upgrade line

Constant table in pernixd: number, role, text. A release without news adds no row, so nobody is told (R7.3). Rows of this release:

```text
pernix upgrade: You end a turn while waiting for anything? pernix item wait <id> --for "<foreman|what>" --until <YYYY-MM-DDTHH:MM:SSZ> (max 4h). Any later turn ends it, also this one: record it again. The human must act? Open a thread with --needs-reply instead.
pernix upgrade: You tell an agent to hold for another item? pernix item dep add <id> <target> --until <implement|merge>. On "Agent stopped", first check if it holds on purpose: then do not restart it, see that the wait is recorded.
```

First row for coordinators, second for foremen. In both, the command ends within 200 chars.

- **Who:** foremen that run, by `foreman()`. Coordinators: owners of an open assignment, as for pause lines, but of every project.
- **When:** pernixd stores the time of its first start with each row in `settings.json`, `upgradeNews`, beside `projectPauses`. Only keys created before that time are told. Later sessions read the new manual.
- **Once:** identity `up<n>` on `NO_ITEM`, like `pz<n>` of pauses. The journal keeps these acks, so restarts repeat nothing.
- **Several releases skipped:** one line per row missed.
- **Wire:** new frame `news`. A CLI that does not know it ignores it, and the doorbell stops after its two sends.
- **It wakes, so it ends a running wait.** The row says so and asks to record it again. If the agent does not, R3's message follows once.

**Not reached:** Codex, which can not read the mail (`can_wake`, as today). Also a session that starts after the upgrade from a plugin that was not updated: pernixd does not know a session's plugin version. W-B still covers its wait.

## R2, R5, R6: Manuals

| Source | Change |
| --- | --- |
| `src/pernix/skills/pernix-coordinator/SKILL.src.md`, `## Wakes` | See text below. Replaces the line on a job or CI outside the PR |
| same, `## Watch lines`, `nudge` | `Your wait ended`: record it again if it still holds, else go on |
| `src/pernix/agents/pernix-foreman.src.md:86` | `Agent stopped`: first check if the agent holds on purpose. It does: no restart, no replacement, see that its wait, dependency or question to the human is recorded. Else as today |
| same line | `Agent stopped` on an item blocked by an abandoned one: remove the dependency (`pernix item dep rm <id> <target>`) or replace it (then also `pernix item dep add <id> <new target> --until <kind>`), then tell the agent |
| same, `:146` and `## C traffic` | Order to hold until another item is done or merged: in the same turn `pernix item dep add <id> <target>`, also for a started item. `--until start` before the start, `implement` while Specifying, `merge` after that |
| same, `nudge` `Waits until` | "Other text": also a hold you ordered or a pause by the human |
| same, threads to the human | Human must act first: an open `--needs-reply` question stands in a thread of the item, else open one |
| `src/pernix/skills/pernix/SKILL.src.md`, `## Doorbell` | One line: `pernix upgrade:` holds new rules, follow them from now on |

Coordinator text:

```text
Before a turn ends while you wait for anything, whatever the reason: `pernix item wait <id> --for <foreman|text> --until <utc>` (`YYYY-MM-DDTHH:MM:SSZ`, max 4 h ahead). For example a job or CI outside the PR, an open question to the foreman, a hold the foreman ordered until another item merges, an item the human paused. Any later turn ends the wait, also one started by mail: record it again before that turn ends if it still holds. Holds longer: record it again when it ends. The human must act first: no wait, an open `--needs-reply` question in a thread of your item, open one if none stands.
```

The kind in `--until` follows `gates_next` (`crates/pernix-rules/src/flags.rs`): it is the edge that stops the next gated step (R5.2).

R6.2 needs no code: "Waiting on you" with its link is there (requirements F9).

**Rendered files**, by `node scripts/build.mjs`, checked by `--check`:

- `pernix/skills/pernix-coordinator/SKILL.md`, `pernix/opencode/skills/pernix-coordinator/SKILL.md`, `pernix/agy/skills/pernix-coordinator/SKILL.md`
- `pernix/skills/pernix/SKILL.md`, `pernix/opencode/skills/pernix/SKILL.md`, `pernix/agy/skills/pernix/SKILL.md`
- `pernix/agents/pernix-foreman.md`, `pernix/opencode/agents/pernix-foreman.md`, `pernix/agy/agents/pernix-foreman.md`

**Rust render goldens:** `crates/pernix-rules/src/render.rs:245` embeds the role sources of product, architect, qa and teamlead only. This design changes none of them, so `crates/pernix-rules/tests/fixtures/render/phase-*.txt` stay. If a task touches one of the four after all, its golden changes in the same commit. `crates/pernix-cli/src/role.rs:29` embeds the rendered OpenCode agent files of the five started roles: also unchanged.

`src/pernix/skills/pernix/SKILL.src.md` is shared with it_d91e4d3f3a: one line only.

## Data and wire changes

- `NudgeWhy` gets `wait-ended`: history line, `crates/pernix-store/src/text.rs` name table, `fixtures/lines.jsonl`, generated `web/src/api/Nudge.ts`, text in `web/src/text/history.ts`: "Pernix told the coordinator that its wait ended."
- `OpenStep` gets `abandoned-dependency`: same name table and fixture, generated `web/src/api/OpenStep.ts`.
- An older pernixd does not know the two names and refuses the history line. Two computers on one repo upgrade together, as for it_885cf49669.
- `settings.json` gets `upgradeNews`.
- Watch stream gets frame `news`.
- `PROTOCOL` (now 17, `crates/pernix-api/src/lib.rs:59`, `crates/pernix-cli/src/conn.rs:13`) goes up by one. it_d91e4d3f3a may take the same number: who merges second takes main in and the next one.

## Error handling

| Case | Result |
| --- | --- |
| Orca can not be read | No line, no end of a wait, as today |
| pernixd restarts between the end of a wait and X | X is decided from history: sent at the next check |
| pernixd restarts after X | X stands in history: no second one |
| Coordinator replaced | `new-coordinator` ends the wait: no message to the new one |
| Item paused | X waits until the pause ends |
| `settings.json` can not be written | Start goes on, no upgrade line, retried at the next start |
| Title of the blocking item unknown | Tooltip without title, link stays |

## Unit tests

Existing tests are changed where one fits. No new timing: the clock is a value in all of them.

- **V1** `kind.rs`, `quiet_lines_shorten_the_title`: for every `NudgeWhy` and every `OpenStep`, with the longest title and longest status, `AbandonedDependency` included: prefix of 55 plus text cut at 200 holds the whole command (R8.4, R1.5).
- **V2** `crates/pernix-rules/tests/quiet.rs`, `blocked_but_work_can_go_on`: rows change to "Blocked" and "Inactive for" only, no nudge. Then the dependency closes: zero, wake-up after 15 minutes. One row without an agent: "No agent" (R4). One more end: the target is abandoned instead of Done, wake-up after 15 minutes with the step `AbandonedDependency`, red after 30. `stopped_by_a_dependency` in the same file: one assertion that an abandoned target does not excuse (Q1).
- **V3** same file, `a_wait_ends`: X once after the later turn. A turn that only reads X and stops gets no second X. A wait recorded in the later turn gets none (R3.3).
- **V4** `crates/pernix-cli/src/line.rs` and `out.rs`: existing line tests follow the new text, the upgrade line and "Blocked by".
- **V5** `web/src/board/board.test.tsx`: card of a dependency shows "Blocked by" with link and title, item limit shows "Blocked".

## Integration tests

On the rig of `crates/pernix-engine/tests/quiet.rs`, fakes and injected clock. V6 and V7 are the reproductions above, turned round. They must be red on unfixed code.

- **V6** Cases 1 and 4 in one run: coordinator is woken, runs the command from the line cut at 200, later turn changes nothing, X is owed to the coordinator and not to the foreman, it records again, 31 minutes later: `standing.wait`, no red (R8.1, R8.2).
- **V7** Case 5: no nudge, no red, flag names the target (R8.3).
- **V8** `crates/pernix-engine/tests/bell.rs`: key from before the first start with a row gets one line, a later key none, a restart repeats none (R7).

Alignment of the chips: one assertion in an existing card test in Playwright, equal tops of two chips in one row on the phone.

## What stays unverified

- **What started the turn in it_a31332baae on 31 Dec.** The mechanism is proven. That it was the foreman's mail is not: the item belongs to another project, and our foreman has no access to that mail. The design does not depend on it.
- Real Claude, OpenCode and Antigravity sessions of an older version. What they see is read from the code and the manuals. Tests use fakes.
- Whether an agent follows the upgrade line once its context was compacted. W-B remains then.
- Option A on a real phone, and with `depInfo` in the entry: final size is known after the build.
- The loop argument is checked against the code. V3 covers steps 1 to 4. Steps 5 and 6 have no test of their own.

## Rulings

- **Q1.** Foreman, 2027-01-01: O1, blocked by an abandoned item is not muted. It never gets Done, so somebody has to act. Wake-up line and foreman manual say what to do. R1, R4, manuals.
- **Q2.** Foreman, 2027-01-01: O1, raise the recorded entry size to the measured value of the finished build and add the module. Never cut a function for size. R4, "Size".

## Changelog

- 2027-01-01: first draft.
- 2027-01-01: Q1 and Q2 ruled. Abandoned dependency: wake-up text, `stopped_by_dependency`, foreman manual, closeout note, tests. Entry size is measured last.
