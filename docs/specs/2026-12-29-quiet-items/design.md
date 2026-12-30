---
status: approved
createdAt: 2026-12-29T16:10:06Z
updatedAt: 2026-12-29T19:39:15Z
approvedAt: 2026-12-29T19:39:15Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Notice when nobody works on an item, and show who has to act

**Spec ID:** 2026-12-29-quiet-items
**Requirements:** [requirements.md](./requirements.md)

Code facts checked at `aef9a6a56`. Names of new code are proposals.

## Overview

- One pure rule, `pernix-rules/src/quiet.rs`. Input: item, its flags, who works, timers, `now`. Output: timers, labels, at most one message, next check time.
- Engine calls it when Orca or the item changes, and every 30 s while a timer runs. The doorbell loop already sleeps until a due time, so no new thread or task.
- Every wake-up and foreman message is a history line. History lines already become watch events, ring the doorbell and survive a restart. "Already woken" is read from the history, not stored twice.
- Timers live in memory only. After a restart they start at zero, and the history and the item give back what must survive (R3.7). No new file.
- Only the home computer judges an item (R12).
- Doc rule 6 is part of the existing doc commands. No timer involved.

```mermaid
flowchart LR
  O[Orca change] --> J
  C[Command on the item] --> J
  T[30 s check, only while a timer runs] --> J
  J[quiet rule, pure] --> F[Timers, in memory]
  J --> B[Flags and labels: board, item page, CLI]
  J -->|15 min, 30 min| H[History line by Pernix]
  H --> W[Watch event] --> D[Doorbell] --> A[Coordinator or foreman]
```

## Code reuse

- **Flag rules** (`crates/pernix-rules/src/flags.rs:41`): get the new reasons. Body becomes a visitor over all flags. `flags()` keeps one per kind, the quiet rule sees all.
- **Observations** (`crates/pernix-model/src/flag.rs:145`): carries the new facts into the flag rules, as `agent_waiting` does.
- **Orca join** (`crates/pernix-engine/src/core.rs:4449`): call place for the rule on an Orca change. It already ends records by a system command (`core.rs:4507`). Wake-ups use the same way.
- **Helpers** (`crates/pernix-engine/src/pause.rs:246`, `crates/pernix-engine/src/waits.rs:263`): workers of the coordinator's runs plus open expert turns, joined per item for the wait labels today. Same list.
- **Agent row** (`crates/pernix-engine/src/pause.rs:266`), `state` and `state_started_at` (`crates/pernix-orca/src/snapshot.rs:184`): work state and time of stop.
- **60 s output limit**: `WORKING_MS` (`crates/pernix-engine/src/liveness.rs:25`).
- **Doorbell loop** (`crates/pernix-api/src/bell.rs:57`): waits for `bell_due()` (`crates/pernix-engine/src/core.rs:4310`), then calls `bell_job(now)`.
- **Clock** (`crates/pernix-engine/src/clock.rs:7`): injected `now`.
- **Merge check** (`crates/pernix-rules/src/deps.rs:250`): lists every condition of the merge. Used for R3.8.
- **No CI** (`crates/pernix-rules/src/deps.rs:243`): `known_no_ci`. Used for R3.6.
- **Human turn** (`crates/pernix-rules/src/threads.rs:229`): open question to the human. Used for R8.
- **Computer name**: `Slot::machine()` (`crates/pernix-engine/src/core.rs:291`), as experts use it. Item it_4d170cf0e7 uses it too. It exists already, so neither item adds a second one.
- **Newest line by time**: `priority_human_set` (`crates/pernix-model/src/item.rs:85`) already compares time, then file position. C1 makes this order a helper.
- **Foreman runs?** (`crates/pernix-engine/src/watch.rs:2172`): `foreman_state`. Used for R6.6.

## Components and interfaces

### C1. Quiet rule (`crates/pernix-rules/src/quiet.rs`, new)

- **Purpose:** R1 to R6, R9. Pure. No clock, no I/O.
- **Interface:** `judge(item, board, flags, facts, timers, now) -> Judged`. Called on the home computer only (C2a).
  - `facts`: work state, `orca_ok`, `foreman_runs`, `can_wake`, `first` (first check of this item with a readable Orca since pernixd started).
  - `Judged`: new timers, `standing` (C6), red reasons, optional history line by Pernix (`Nudge` or `WaitEnded`), next check time.

**Timers.** A timer exists exactly while its condition holds. Condition ends: timer is deleted, so the next one starts at zero (R3.3, R3.4, R5.4, R6.5).

| Timer | Condition | Limits |
|---|---|---|
| quiet | Coordinator exists, nobody works, no foreman step, no running wait, no pending CI, no excuse | wake at 15 min, red at 30 |
| foreman step, one per reason | Reason raised, no excuse | wake at 15 min, red at 30 |
| no agent | No open assignment, not merged, no accepted Spike report, no excuse | red at 5 min |
| CI | CI pending on this head, repo not `known_no_ci` | ends the excuse at 2 h. New head: new timer |

All only in an active status. Terminal statuses return early, as in `flags()`.

**Excuse (R3.1, R3.8, R3.9).** Any of:
- `Paused` or `WaitingHuman` flag. The latter includes prompts of coordinator and helpers (R2.3).
- Assignee is the human.
- `stopped_by_dependency(item, board)`, new:
  - Specifying: open "until implement" edge, all required docs approved, no open doc decision.
  - PR: `merge_ready` fails on `MergeEdges` alone.
- The `Blocked` flag is never read here, so a Blocked item with work left is treated as any other.

**Counted time (R3.5).**
- Timer = `from` (wall time of the start) and `since`. Counted time = `now - since`.
- Time that must not count moves `since` forward by the same amount. No sum to keep, and the page counts minutes by itself.
- Not counted: Orca not readable at the check, or more than 60 s since the last check. The second covers sleep without asking the OS.
- Error: at most one check per gap, 60 s.

**Read the history by time.** Synced histories are not in time order: a merge appends the other computer's lines.
- One helper in `pernix-model`: `Item::newest(pick) -> Option<&HistoryEntry>`. Newest `at`, then later position. `pick` chooses the kind.
- Every rule below that needs the last board change, wake-up, message, wait or wait end uses it.
- Existing readers of the last line stay as they are (it_cc92ca57b2).

**Points in the history:**

| Point | Meaning |
|---|---|
| Board change | Newest line that is not `Nudge`, `Waits` or `WaitEnded` |
| Full wait end | Newest `until` that was reached: no new wait and no `WaitEnded` before it |
| Early wait end | Newest `WaitEnded` |

**One wake-up (R1.1, R1.5, R1.9, R1.10).**
- `used` = a wake-up line for the coordinator exists after the board change and after the full wait end. An early wait end does not count (R1.9).
- Quiet 15 min and not `used`: wake-up.
- Red: 30 min. If the wake-up is older than the timer's `from`, the agent worked and stopped again, or Pernix restarted: 15 min.
- With red: one foreman message, unless one exists after all three points.
- Foreman step 15 min: one wake-up per step (R6.1). `used` = a line for this step exists after the step began. The begin comes from the item (`raised_at` in `flags.rs`), not from the timer: a timer that starts at zero after an excuse sends no second one.
- Message key = hash of item, target, reason and the point it counts from, as `end_key` does (`crates/pernix-engine/src/liveness.rs:382`). A repeat after a crash replays and writes nothing.

**After a restart (R3.7).** Timers are empty. At the `first` check, from history and item:
- Quiet, and a `agent-stopped` line exists after all three points: red at once, no new message. The chip counts from that line.
- Foreman step still open, and its `late` line is at least 15 min old: red at once. The chip counts from that line.
- CI pending: the 2 h timer starts at `pr.ci_at` (`crates/pernix-model/src/pr.rs:16`), by clock time.
- All else starts at zero.

**Open step (R1.3).** First match, from item data only:

| Item | Step |
|---|---|
| Doc decision open | `decide whether <doc> still fits` |
| Specifying, first required doc not approved | `write`, `submit` or `rework <doc>`, by its gate |
| Specifying, all approved | `move to In Progress` |
| In Progress | `finish the implementation` |
| Code Review | `start the review`, or `fix the review findings` |
| QA | `start the QA run`, or `fix the failed cases` |
| PR | `fix the merge conflict`, `fix CI`, `request the merge`, by the first failing line of `merge_ready` |
| Spike without report | `write the report` |

### C2. Who works (`crates/pernix-engine/src/quiet.rs`, new)

- **Purpose:** R2. Builds `facts`, holds timers, runs the rule.
- Agents: coordinator, running workers of its runs, expert with an open turn. Agents of `pernix role start` are such workers. The foreman is not in the list (R2.5).
- Per agent:

| Orca | Counts as |
|---|---|
| `blocked` | waits for the human, through the existing flag |
| `working` | working |
| Other state, not Antigravity | stopped at `state_started_at` |
| Other state, Antigravity | stopped 60 s after the last output |
| No agent row | stopped 60 s after the last output or worker observation |

- One agent works: item is not quiet. Else quiet starts at the latest stop, never before the last check. At the `first` check: at `now`.
- **No open assignment (R4):** `workers_of` (`crates/pernix-engine/src/pause.rs:246`) reads only the handle of its `Open`. It takes the handle instead, and gets the one of the newest ended record. So it still finds the workers after the coordinator's end.
  - Skipped if that handle has an open assignment on another item: its workers belong there now.
  - It needs Orca to keep the run row with the old coordinator. If not, no worker is found and "No agent" has no icon. The flag itself does not depend on it.
- `can_wake` is false for agent name `codex` (R9). Any other agent that Orca does not reach keeps today's `agent-unreachable` flag.
- Runs after `observe_orca`, after a command on an active item, and in `bell_job(now)`. `bell_due()` returns the earlier of doorbell and next check. No timer: no check.
- A label or red flag that changes re-derives the item (`reflag`, `core.rs:4386`) and sends the existing "item changed" UI event (`log.item_waits`, `core.rs:4463`), so open pages reread.

### C2a. Two computers (R12)

- **Record:** `AssignmentRecord.machine`, new, optional. pernixd fills it from `Slot::machine()` at the three places that add a record: start, restart, dispatch (`crates/pernix-rules/src/assignment.rs`, `crates/pernix-rules/src/restart.rs`).
- **`home(item, here)`**, one function: `machine` of the newest record, open or ended, is `here`. Also true if that record names no computer or the item has no record (R12.5).
- **Not home:**
  - The record is left out of `Core.open` (`crates/pernix-engine/src/core.rs:5343`). That one place feeds liveness, the end of a gone terminal, the waits and the dead-worker line. All fall silent (R12.2, R12.3).
  - `Observations.elsewhere` keeps `no-heartbeat` quiet (`crates/pernix-rules/src/flags.rs:214`).
  - The quiet rule is not run: no timer, `standing`, red, late foreman or line by Pernix. The labels from item data stay (R12.6).
- A command of an agent or the human ends the record on any computer, as today.
- Costs: requirements, Accepted limits.

**Defect F18, its own DAG task, first in the DAG:**
- Holds: `machine` on the record with its store line, the three places, `home`, leaving the record out of `Core.open`, `Observations.elsewhere`. Needs nothing from C1 or C3 to C8.
- Test first, red on main: engine opens an item whose open record was started under another computer name and has no row in the local Orca. Expected: record stays open, no `AssignmentEnded`, no dead-worker line, no flag. Main ends it as `dropped` by `system`. Counter-check: a record of this computer still ends.
- The test must fail by result, not by a missing field. So it makes the record on `mac-a` and syncs it to `mac-b` with the pair of engines that `two_computers` builds (`crates/pernix-engine/tests/consult.rs:1115`).
- May be its own PR, merged before the rest. The DAG plans it that way: nothing in it waits for a later task.
- The later quiet task only adds: not home, no `judge`.

**QA with two data dirs on one Mac: possible.** The case needs:
- One bare repo as shared remote, and **two clones** of it. One clone with two data dirs is no test: the name sits in the clone, so both would be home.
- `git config --local pernix.machine` set in each clone before its first start, two different names. Same `pernix.user`. Push on for both.
- Two `pernixd` with their own `--data-dir`, scratch HOME and `--orca-user-data`, each with its own fake Orca. With one shared Orca both see the terminal, and the case proves nothing.
- Precedent: `two_daemons_one_remote` (`crates/pernix-daemon/tests/sync.rs:76`).

**What QA checks:**
- Two computers: only what shows at once after the sync and the next Orca read. On the second one the assignment stays open, no flag, no message, status and labels from item data show.
- Minutes, here and in every other case: QA points to the engine test with the injected clock. Nobody waits 15 real minutes for a rule.
- One real run of the wake-up on a scratch rig: the evidence that the bell reaches a real agent.

### C3. Wake-up line

- Written only on the home computer.
- New op `Nudge { to: coordinator|foreman, why, step }`, written by `Actor::System`.

| `why` | To | From |
|---|---|---|
| `quiet` | coordinator | R1.1 |
| `agent-stopped` | foreman | R1.4 |
| `cannot-wake` | foreman | R9.1 |
| `late` | foreman | R6.1, R6.7 |

- Watch line: `<item> nudge <key>/<group> by=system <title>: Inactive for 15m (Specifying). Open step: write design | do it, ask the human in a thread, or: pernix item wait <item>`.
- Same words as the board (R10.2): `quiet` says "Inactive for 15m". `agent-stopped` says "Agent stopped (Specifying), woken at 14:00, without a result" or "never woken". `late` says "Waiting on foreman for 15m".
- **Always one line, step included:**
  - `step` is stored as an enum, with a `DocKind` where it names a doc. Text comes from the C1 table, so no free text gets in.
  - Free text in these lines is only the title and `what` of a wait. `what` is refused if it holds a line break (C4). `summary` turns a line break into a space (`crates/pernix-engine/src/kind.rs:415`).
  - `summary` cuts at 200 characters from the end, title first in the line: a long title would cut the step. So these lines shorten the title instead, as `submitted_missing` does (`crates/pernix-engine/src/kind.rs:387`). Its shortening becomes one function for both.
  - The command stands after ` | `, added by the CLI after the cut, as ` | read:` is today (`crates/pernix-cli/src/line.rs:391`).
- A drained agent is rung again because the line is a new unread event. Doorbell code stays as it is.
- **Audience** (`crates/pernix-engine/src/events.rs:153`): new variant `Only(coordinator | foreman)`. Passes that agent and the human's pages. Else the foreman would be woken by each coordinator wake-up.
- No foreman runs: no line, checked again while the step is open (R6.6, R9.3).

### C4. Wait (R5)

- `pernix item wait <id> --for <foreman|text> --until <utc>`. Text: one line, at most 120 B. `foreman` is the exact word.
- Command `Wait { what, until }`, role assignee only. New op `Waits { what, until, again }`.
- Refusals, exit 10:

| Case | Text |
|---|---|
| `--for` empty | `say who or what you wait for` |
| `--for` with a line break, or over 120 B | today's text error (`one_line`, `crates/pernix-model/src/text.rs:370`) |
| Time not in the future | `the time has passed` |
| More than 4 h ahead | `at most 4 hours ahead: <latest time>` |
| Item not active | `the item is <status>` |
| Not the coordinator | today's not-allowed error |

- Running wait = newest `Waits` with `until > now`, no `WaitEnded` and no new assignment after it. A new one replaces it by being the newest.
- **Early end (R5.8, R5.13):** the rule writes op `WaitEnded { why: later-turn | new-coordinator }`, actor `System`, once. No watch line. After a restart the wait stays ended.
  - `new-coordinator`: an assignment started after the wait. From the history.
  - `later-turn`: the coordinator was seen stopped after the wait and works again. One bit in memory. A prompt is "waiting", not "stopped", so an answered prompt does not end it.
  - The bit is lost in a restart and set again at the first check that sees him stopped. If the later turn starts while Pernix is off, the wait runs to its end.
- **Second in a row:** `again` is true if exactly one earlier `Waits` follows the board change (C1). Then the op's audience is the foreman, so the line itself is the message. No extra message.
- **For `foreman`:** raises `WaitingForeman` with reason `asked`. Each wait is a step of its own, its timer starts at zero.

### C5. Docs (`crates/pernix-rules/src/docs.rs:109`)

- `UploadDoc` of doc D, for each later doc in `DocKind::ALL` order:
  - `PendingReview`: gate to `Draft`, op `DocOutdated { doc, by: D, asked: false }`.
  - `Approved`: keep, set `DocState.outdated = { by: D, at }`, op `DocOutdated { .., asked: true }`. An older open decision is replaced (R7.10).
  - Else: nothing.
- Watch line for `asked`: `<item> doc: requirements changed after design was approved | decide: pernix doc decide <item> design --fits|--matters --reason "<why>"`. One line by the rules of C3.
- `pernix doc decide <id> <doc> --fits|--matters --reason <text>`. Exactly one of the two, else exit 2. Role assignee only. Exit 10 without a reason or without an open decision.
  - `--fits`: clears `outdated`. Op `DocDecided { doc, fits, reason }`.
  - `--matters`: the same, plus gate to `Draft` and the approval to the history (`DocReset`). `DocDecided` is pushed before `DocReset`, see below. `current` stays, so the same version can be submitted.
- `outdated` is cleared whenever the doc leaves `Approved` (R7.13).
- **`qa_send_back`** (`crates/pernix-rules/src/docs.rs:331`) lets `tasks` pass without approved test cases if the newest reset came from QA. It reads the line before a `DocReset` of `test-cases`. Two rules keep it right on one computer:
  - R7.8: `DocReset` written first could stand right after a `QaRun` line and look like a reset by QA. `DocDecided` first prevents it.
  - R7.1: a waiting doc has no approval, so its reset writes no `DocReset`. `qa_send_back` gets one more arm: `DocOutdated` of `design` or `test-cases` with `asked: false` gives `false`. Else, after a QA `fail:case`, new requirements would send the new test cases back to draft and `tasks` would still pass.
  - R7.2 (`asked: true`) resets nothing and is not read. The open decision blocks `tasks` by itself.
  - Order by time in this function: it_cc92ca57b2.
- **Block (R7.6):** `RuleError::DocDecisionOpen { doc, by }`, text with the `decide` command. Raised in:
  - `SubmitDoc` and `ApproveDoc` of a doc later than one with an open decision.
  - `check_move` and `check_start` when the target is a later working status.
  - Never for the human, for `via verbal`, or for a move with the human's quote. Uploads, change requests and moves back do not call it.
- Old docs have no `outdated` field: no decision (R7.12). New coordinator: the decision is on the doc, not on an agent (R7.11). He sees it in `item show`, in each refusal and as open step of the wake-up.

### C6. Flags, wire and CLI

- New `FlagReason`: `agent-stopped { woken? }`, `no-agent { worker? }` (kind `attention`), `asked`, `close` (kind `waiting-foreman`).
  - `close`: PR merged and not Done, or Spike report accepted and not Done (R6.4).
  - All four: `others_handle` false.
- R8.2: `DocApproval` raises no `WaitingForeman` while any thread waits for the human. Other foreman reasons stay (R8.4).
- `BoardEntry` and `ItemView` get, all optional:
  - `standing { quietSince?, wait? { until, what }, foremanLate?, red?, decisions? }`. `red` is `agent-stopped` or `no-agent`, also when another red reason holds the one place (R10.4).
    - `woken`: time of the wake-up line after the points of C1. Missing: Pernix can not wake this agent (R9.1).
    - `worker`: true while a worker of the last coordinator works, see C2.
    - `wait` is left out while an agent works. For `foreman` it raises no chip of its own: item page and CLI say "The coordinator asked the foreman and waits until 15:00."
  - `raisedAt` of the four new reasons and of every foreman step is the timer's `since`, after a restart the time C1 names. So the age on a chip is the age the limits use (R11.1, 11:15).
- `pernix item show` and `item list` print the words of the board and the tooltip text in the same line, `--json` the fields (R10.6): `Waits until 15:00: load test`, `Agent stopped 35m: woken at 14:00, without a result`. Local time of the computer.

### C7. Web

Look: see the pictures. Chips of today, tooltip of today (`px-cardtip`, `web/src/board/tips.ts`). No new component.

- Chip text: `flagText(flag)` in `web/src/text/labels.ts` gives "Agent stopped" and "No agent". `sortedFlags` in `web/src/board/Card.tsx` gives a late `waiting-foreman` the red look.
- Grey chip from `standing`: "Inactive for 20m" from 5 min (`age`), or "Waits until 15:00" (`hhmm`), both in `web/src/time.ts`.
- All cards now follow the minute tick, not only cards with flags (`web/src/board/Column.tsx`).

**"i" icon at the end of a chip (R10.8 to R10.10):**

| Chip | Tooltip | Where |
|---|---|---|
| Waits until 15:00 | The agent's explanation, full, plain, wrapped, first letter as a capital | Card, item page |
| Agent stopped | "Woken at 14:00, without a result." or "Never woken: Pernix can't wake Codex." | Card, item page |
| No agent, while a worker of the last coordinator works | "The coordinator is gone, but one of its workers still runs." | Card, item page |
| Waiting on foreman, while the coordinator waits for him | "The coordinator asked the foreman and waits until 15:00." | Item page |

- `FlagChip` gets `info`: a real `button.px-info` with `data-tip`. Name for the screen reader: "Reason: <text>". The spoken card name holds the text too (R10.5).
- Capital: `standingChip` changes the first letter for the screen, in one place for card and item page, with `cap` (`web/src/text/labels.ts:194`). Stored text, wire and CLI keep what the agent wrote.
- `tips.ts` opens tooltips on hover and arrow keys only. New: click, tap and keyboard focus on `.px-info`. It closes on Escape, a press outside, scroll and focus loss, as today.
- `attachTips(root, host)`: `host` is `.px-card` or `.px-ihead`. Without it, an item dialog over the board shows two tooltips.
- Escape on an open "i" tooltip closes only the tooltip, not the dialog around it: capture and `preventDefault`, which the dialogs already respect (`web/src/ui/Dialog.tsx:75`).
- The icon lies above the card link, so a click does not open the item. `movable` in `web/src/board/drag.ts:166` skips it as it skips the copy button, so no drag starts.
- Target: 24 px, 44 px on touch, by an invisible edge. The chip keeps its height.
- **No repeated fact (R10.10):** `agent-stopped` and `no-agent` give no sentence and no "Needs attention" notice (`noticed`, `web/src/item/Notice.tsx:105`). Sentences that name the step, such as "Design waits for approval.", stay.

**Several reasons at once:**

| Hold | Card | Item page and CLI |
|---|---|---|
| `agent-stopped` or `no-agent`, and another red reason | Today's rule: oldest wins. New reason wins: its text. Other wins: "Needs attention" | Both: a second red chip from `standing.red` |
| One of them and a grey reason such as "Merge conflict" | The new red text | Both |
| Red foreman and "Needs attention" | Both chips | Both |
| Several foreman steps | One chip, red if one step is late | Each step |
| Blocked, work can go on | "Blocked" and the other chip | Both |
| "Waiting on you" | No quiet, wait or new red chip | Same |

**Size**, real build in scratch, gzip:

| Part | Before | After | Grows | Against the recorded size |
|---|---|---|---|---|
| entry | 59432 | 59857 | 425 | 1196 over, 1024 allowed |
| `ItemPage.tsx` | 31501 | 31783 | 282 | 980 over, allowed |
| `edit.tsx`, contains ItemPage | 44226 | 44493 | 267 | 754 over, allowed |
| `tips.ts` | 1273 | 1383 | 110 | 110 over, allowed |
| `NeedsPage.tsx` | 11489 | 11494 | 5 | below |

- No new static import, preload or entry module.
- `web/scripts/size-limits.mjs`, in the implementing task. The PR names the numbers:
  - Entry and `ItemPage.tsx`: both lines go to their final measured numbers. Entry had used 771 of its 1024 B before this item. `ItemPage.tsx` is 44 B below its limit, without the parts below.
  - `LAZY_IMPORTS`: `src/item/Header.tsx > src/board/tips.ts`. The item page loads the tooltip only when a chip has an "i".
- Not in the build yet: the decision sentence and the second red chip on the item page (`ItemPage.tsx`), the tooltip of "No agent" and the capital letter (entry).

### C8. Agent manuals (`src/pernix/`)

- `skills/pernix/SKILL.src.md`: both commands with their refusals, and the nudge line under Doorbell.
- `skills/pernix-coordinator/SKILL.src.md`:
  - Watch lines: `nudge` → do the named step, or ask the human in a thread, or record a wait. Nothing else.
  - Watch lines: doc outdated → read both docs, then `pernix doc decide`. When in doubt: `--matters`.
  - Foreman: you ask him and end the turn → `pernix item wait <id> --for foreman --until <utc>`.
  - A background job or CI outside the PR runs on → record a wait before the turn ends.
- `agents/pernix-foreman.src.md`: `nudge` to you → `late`: do the step. `agent-stopped`: look at the terminal, restart or replace the agent. `cannot-wake`: type to the agent. Second wait in a row: check that it is real.
- Role sources change the Rust render goldens. Same task updates them.

## Data and wire changes

- **Item history:** ops `Nudge`, `Waits`, `WaitEnded`, `DocOutdated`, `DocDecided`. No op is changed or removed.
- **Item assignments:** `AssignmentRecord.machine`, optional, left out when empty.
- **Item docs:** `DocState.outdated`, optional, left out when empty, as `cases` is (`crates/pernix-model/src/docs.rs:96`).
- **Local files:** none. Timers, last check and the seen-stopped bit are in memory.
- **Old items:** no new lines, so no decision is open. Timers start at zero at the first check after the update. An item without agent is red 5 min later, once.
- **Old records and docs:** no `machine`: every computer judges, as today. No `outdated`: no decision.
- **Older Pernix** can not read the new ops and fields, as with each earlier new op. All computers on one repo update together, as today.
- **Wire:** optional fields and new enum values. Generated types under `web/src/api/`.

## Requirement map

| Requirement | Where |
|---|---|
| R1.1 to R1.10 | C1, C3 |
| R2.1 to R2.6 | C2 |
| R3.1 to R3.6, R3.8, R3.9 | C1 |
| R3.7 | C1 "After a restart" |
| R4.1, R4.2, R4.4, R4.5 | C1 no-agent timer |
| R4.3 | Unchanged line (`liveness.rs:75`), no `Nudge` |
| R5.1 to R5.10 | C4, timers in C1 |
| R5.11 | Dropped |
| R5.13 | C4 `WaitEnded` |
| R5.12 | C8 |
| R6.1 to R6.7 | C1, C3, `close` and `asked` in C6 |
| R7.1 to R7.13 | C5 |
| R8.1, R8.5 | Unchanged |
| R8.2 to R8.4 | C6 |
| R9.1 to R9.3 | C2 `can_wake`, C3 |
| R10.1 to R10.7 | C6, C7 |
| R11.1 to R11.4 | Unit tests |
| R12.1 to R12.6 | C2a |

## Error handling

| Case | Result |
| --- | --- |
| Orca off or unreadable | Timers stand still. No new label, no message |
| Orca reads, worker list cut | Helpers not known: item counts as working at this check |
| Sleep | Gap over 60 s is not counted |
| Pernix restarted | Timers at zero, except what C1 "After a restart" names |
| Clock goes back | `now` before the last check: gap is zero, `since` never lies after `now` |
| History line refused (repo closed, store error) | One log line. Tried again at the next check, same key |
| Repo opens late after a start | Its items are checked once loaded. Their `first` check is that one |
| Item leaves the active statuses | Its timers are deleted |
| Clone without a valid computer name | Record names no computer: every computer judges it (R12.5) |

## Limits

- **G1.** An excuse that ended without a board change is not in the history. A restart after it can show red up to 30 min early.
- **G2.** A check that newly fails while CI is pending renews `ci_at`. After a restart the 2 h count from there.
- **G3.** "By time" trusts the clocks of both computers. A wrong clock costs one extra or one missing wake-up.
- **"Agent stopped" is not exact** for an agent that never had a turn, for Codex or OpenCode with a command in the background, and for a silent agent without a state from Orca.

## Unit tests

Clock injected. No sleep, no wall clock.

- `crates/pernix-rules/tests/quiet.rs`:
  - The four worked examples as tables of time, event, expected labels and messages (R11).
  - Woken, works, stops again: no second wake-up, red after 15 min, one foreman message (R1.5, R1.10).
  - One table for excuses: each on, off, timer at zero (R3.1 to R3.4), CI 2 h per head, no CI.
  - `stopped_by_dependency`: Specifying with and without open docs, PR with and without other failing conditions.
  - Gap: 10 min counted, 8 h gap, 5 min counted = wake-up (R3.5).
  - Foreman step at 15 and 30 min, without foreman. A second wait for the foreman starts at zero.
  - Wait: full end allows a new wake-up. Early end writes one line, allows none (R1.9, R5.13).
  - One table for the `first` check (R3.7): message before and after each of the three points, `late` line of 14 and 15 min, CI recorded 90 min ago.
  - History with lines out of time order: `newest` gives the newest by time.
- `crates/pernix-rules/tests/docs.rs`: upload against pending and approved later docs, both answers, refusals, human not refused. `tasks` stays refused after QA `fail:case`, new test cases, new requirements. The same after `--matters` on test cases right after a `QaRun`.
- `crates/pernix-rules/tests/flags.rs`: open question hides the doc reason only. `close` and `asked`.
- Wait command: one table of refusals, `again` on the second only.
- `clean_rule` in `crates/pernix-engine/src/kind.rs`, there already, gets rows: title of 120 characters with a line break, for `Nudge`, `DocOutdated` and `Waits` with `what` of 120 B. One line, at most 200 characters, step, doc name and `what` complete.
- Web, `board.test.tsx` and `item.test.tsx`: one table of `standing` against chip texts and spoken name. 4 min shows nothing, 5 min shows the chip. Rows for `worker` and the capital letter.
- `web/e2e/card-tips.spec.ts`, there already, gets one test: tap on the "i" shows the text, item stays closed. In the item dialog one tooltip, and Escape leaves the dialog open.

## Integration tests

- `crates/pernix-engine/tests`: fake snapshot and clock.
  - Stop, 15 min, wake-up: coordinator's key is owed one event, foreman's none. Drained, 15 min: foreman's key is owed one.
  - Helper works while the coordinator is stopped: nothing. Antigravity `done` with fresh output: nothing.
  - F18 test of C2a, in the F18 task. The quiet task extends it by 40 min: no line, no `standing`, no red on the other computer.
  - Engine opened again on the same data dir while red: red at the first check, no second line.
  - Coordinator's record ended, its worker works: "No agent" after 5 min with `worker`. Worker over: without.
- `crates/pernix-cli/tests`: `item wait` and `doc decide` through the command route, exit codes, `--json` of `item show` and `item list`.

## Rulings

By the foreman, 2026-12-29.

- **Q3.** Repo not yet known to have no CI: accepted. The alarm comes about 10 min later on its first PR.
- **K1, K2, K3.** No sum over waits, no file, a later turn ends the wait: requirements, Rulings.
- **Two computers.** Only the computer that started the agent judges it: C2a.
- **G1, G2, G3.** Accepted as limits.
- **Merged histories.** Choose by time, not by file order, with one helper: C1.
- **Approval.** This design is approved only with the human's answer to the new pictures in th_66c7c94103.
- **Names and notice.** Both names stay. "Needs attention" goes away for the two labels. "No agent" says when a worker still runs: C7.
- **Look.** By the human, th_66c7c94103: no "last change", "Inactive for", "i" icon with tooltip, one version. Names "Agent stopped" and "No agent": requirements, P1 to P8.
- **Size.** The implementing task raises entry and item page to their final numbers and adds the lazy import line. The PR names the numbers: C7.

## Changelog

- 2026-12-29: first draft.
- 2026-12-29: two computers (C2a) with one test, one wake-up per foreman step fixed, Q3 and entry size ruled.
- 2026-12-29: requirements revision folded in: no file, restart rules, `WaitEnded`, R12, history by time, F18 as its own task, Q2 closed.
- 2026-12-29: limits G1 to G3, QA checks for two computers, one-line rule for watch lines, F18 as its own PR.
- 2026-12-29: answer of the human to the pictures: C3, C6 and C7 with new words, "i" tooltip, no `lastChange`, new sizes.
- 2026-12-29: tooltip of "No agent", capital first letter, name limits, both size lines. Q1 moved to Rulings.
