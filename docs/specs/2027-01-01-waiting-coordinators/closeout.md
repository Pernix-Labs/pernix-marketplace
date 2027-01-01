# Closeout: Waiting coordinators

## Differences

- **R1.2 exception, abandoned dependency.** The abandoned-dependency row carries no wait command. Its line is `Its dependency was abandoned: ask the foreman to remove or replace it (<status>).` with the title last. On such an item the right action is to ask the foreman, not to record a wait. Foreman ruling, task 2 rework.
- **Character count.** The design counted the abandoned row's text without the 55-char prefix, so the instruction was cut before `ask the foreman`. The measure is prefix plus text.
- **Upgrade line location.** The upgrade line is not in the shared pernix manual. The foreman ruled it into `## Watch lines` of the coordinator and foreman manuals, because only those two roles receive it. `src/pernix/skills/pernix/SKILL.src.md` and its three rendered copies stay untouched at their 16384 B limit.
- **Coordinator manual test cap.** The coordinator manual test cap was raised to 26100.
- **Chip-top check.** The chip-top check is a new test in `web/e2e/card-tips.spec.ts`, not an assertion added to an existing test as tasks.md asked. Its `beforeEach` changed how that file's tests skip, and every existing result is unchanged.
- **Merged item on the card.** The card cannot see merged state or closing(v) from `web/src/text/flags.ts`. On a merged item the card reads "Merge waits until it is Done." where the item page reads "X is not Done." This is the documented shortcut at `web/src/board/Card.tsx:282`.

## Known gaps

- **Known gap, it_228d5c8130 (early end).** `early_end` needs one check that sees the coordinator Stopped after the wait and a later one that sees Working. Agent states come from Orca `worktree.ps`, read every 60 s, or every 10 s while the item is watched, so a stop between two reads is never seen and no "Your wait ended" is sent. A pernixd restart between the two checks loses it too, and the wait then runs to its own end, at most 4 h: no false red and no message loop.
- **Doorbell budget after unconfirmed sends.** The two-send limit per mailbox per cycle holds only for sends Orca confirmed. After an unconfirmed send the doorbell retries until a drain and a new event resets its budget (`crates/pernix-engine/src/watch.rs`). This code is older and unchanged here, and the design's loop argument does not mention it.
