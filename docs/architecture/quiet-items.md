# Quiet items

How Pernix notices that nobody works on an active item, wakes who has to act, and shows it: one pure rule, timers in memory, run by the doorbell lane. Also: coordinator's recorded wait, decision on outdated docs, home computer of an item.

Spec: [2026-12-29-quiet-items](../specs/2026-12-29-quiet-items/requirements.md), differences to the design and limits in its [closeout](../specs/2026-12-29-quiet-items/closeout.md). Ring and drain: [watch doorbell](watch-doorbell.md).

## Components

| Component | Where | Role |
|---|---|---|
| Quiet rule | `crates/pernix-rules/src/quiet.rs` | Pure `judge(item, board, flags, facts, timers, now) -> Judged { timers, standing, line, next }`. Limits: `WAKE` 15 min, `RED` 30 min, `NO_AGENT` 5 min, `CI_WAIT` 2 h per head, `GAP` 60 s, `TICK` 30 s. `open_step` names the next step from item data. |
| Wait | `crates/pernix-rules/src/wait.rs` | Check and commit of `Wait` (assignee only, at most 4 h), `RecordNudge`, `RecordWaitEnd` (both `System` only). `running`, `full_end`, `board_change` read waits from history. |
| Flags | `crates/pernix-rules/src/flags.rs` | `each_flag` visits every reason, `flags` keeps one per kind. `asked` and `close` raise `waiting-foreman`. An open question to the human hides `waiting-foreman` for docs. |
| Outdated docs | `crates/pernix-rules/src/docs.rs` | `outdate_later`, `check_decisions`, `starts_work`. See [spec engine](spec-engine.md#docs-and-qa). |
| Who works | `crates/pernix-engine/src/quiet.rs` | `agents` joins coordinator, workers of its runs and open expert turns with Orca. `Quiet` holds timers, last standing and next check per item, memory only. |
| `Core` glue | `crates/pernix-engine/src/core.rs` | `mark`, `judge_due`, `judge`, `standing`, `age_flags`. |
| History | `crates/pernix-model/src/history.rs` | Ops `nudge`, `waits`, `wait-ended`, `doc-outdated`, `doc-decided`. `Item::newest` picks by event time, then position: a merge appends the other computer's lines. |
| Wire | `crates/pernix-model/src/wire.rs` | `standing` on `BoardEntry` and `ItemView`: `quietSince`, `wait`, `foremanLate`, `red`, `decisions`. Absent when nothing to show. |
| CLI | `crates/pernix-cli/src/out.rs`, `line.rs` | `pernix item wait`, `pernix doc decide`. `item show` and `item list` print the states in the board's words. Watch lines carry their command after ` \| `. |
| Web | `web/src/board/Card.tsx`, `web/src/item/Header.tsx`, `web/src/item/chips.ts` | Chips and "i" tooltip, see [assignee UI](assignee-ui.md#components). |

## Flow

```mermaid
flowchart LR
  O[Orca change] --> M[item marked]
  C[command on the item] --> M
  T[next check due] --> L
  M -->|bell_wake| L[bell lane: bell_job]
  L --> J[Core::judge, quiet rule]
  J --> S[standing and flags: board, item page, CLI]
  J -->|15 min, 30 min| H[history line by System]
  H --> D[doorbell: coordinator or foreman]
```

1. **Trigger.** A saved command, a flag change or a change of who works marks the item. The caller usually checks it at once. `Quiet::mark` also wakes the lane, because the check can plan a next one while the lane sleeps without a due time. `bell_due` is the earlier of doorbell and next check. No timer: no check.
2. **Who works.** Orca `working`: works. `blocked`: prompt, does not count as working. The flag "Waiting on you" excuses the item (step 4), so a prompt whose terminal is not found turns it red. Other state: stopped at `state_started_at`. Antigravity, or no agent row: stopped 60 s after the last output. A cut worker list counts as working. `TermIndex::find` finds the terminal of a helper for this rule, the waits and the expert watch: by handle, after an Orca restart by its terminal process (`incarnationId`): from the worker row, for an expert from the last terminal list that had him. No such row: stopped.
3. **Timers.** Quiet, one per foreman step, no agent, CI. A timer lives while its condition holds, the next one starts at zero. Time while Orca is unreadable, or between checks more than 60 s apart, is not counted.
4. **Excuses.** Paused, waiting for the human, done by a human, or `stopped_by_dependency` (open targets only). A running wait or pending CI excuses quiet, not "No agent". A `Blocked` flag by an open dependency mutes the wake-up and the red, not the quiet time, which starts again at zero when the dependency closes. An abandoned dependency mutes nothing ([waiting coordinators](../specs/2027-01-01-waiting-coordinators/design.md#r4-blocked-items)).
5. **Quiet.** 15 min: one `quiet` nudge to the coordinator. 30 min: red `agent-stopped` and one nudge to the foreman. A board change or a wait that ran to its end allows a new wake-up. Codex can not be woken: the foreman gets `cannot-wake` instead.
6. **Foreman step.** 15 min: one `late` nudge per step, only while a foreman runs. 30 min: red.
7. **No agent.** 5 min without an open assignment: red `no-agent`, no nudge. Not while only the foreman has to close the item (merged PR or accepted Spike).
8. **Wait.** Ends at its time, or early: a later turn of the coordinator (`later-turn`), a new coordinator, or for a wait for the foreman his answer (doc approved or changes requested, PR verdict, override, merge). After a `later-turn` end, once per wait and only while nobody works and no wait runs, a `wait-ended` nudge tells the coordinator that its wait ended. Second wait in a row goes to the foreman.
9. **Restart.** Timers start at zero. History and item give back used wake-ups, sent messages, waits, red that was told, and the start of CI (`pr.ci_at`).

Line keys are `nudge-<hash>` of item, line and the time it counts from: a repeat after a crash replays and writes nothing.

## Home computer

- `AssignmentRecord.machine` = `pernix.machine` of the clone, set by `Core::command` on each record it adds ([store](store.md)).
- `Item::home(here)`: newest record names `here` or no computer, or the item has no record.
- Not home: record stays out of `Core.open`, so liveness, waits and the end of a gone terminal skip it. `Observations.elsewhere` silences `no-heartbeat`. No `judge`, no `standing`.

## Limits

See the [closeout](../specs/2026-12-29-quiet-items/closeout.md) for the known limits, and the [accepted limits](../specs/2026-12-29-quiet-items/requirements.md#accepted-limits) of the requirements for the main ones: helpers of helpers are not seen, a Codex or OpenCode background command looks quiet, and restarts of `pernixd` more often than every 15 min allow no wake-up and no red.
