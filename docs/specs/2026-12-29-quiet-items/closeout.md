# Closeout: quiet-items

The approved documents stay as they are. Where they differ from the code, this file says what the code does. Checked at `4f8430495`.

## Where the code differs from the approved documents

- 2026-12-30 (it_885cf49669): design C2, C6 and C7, their tests, test case TC9 and step 5 of TC10 say that "No agent" has an "i" icon that tells you when a worker of the last coordinator still runs, and that the flag carries a `worker` field. The code has neither. Orca forgets who coordinated a run when that terminal closes, so Pernix can not find the workers afterwards. The foreman checked this on the real Orca. The red "No agent" label itself works as designed.
- 2026-12-30: requirement R7.6 and design C5 say that an open decision about an outdated document holds back every move to the next working status. The start from Planned to Specifying is not held back, because the new coordinator is the one who has to answer the decision. All later moves are held back (`starts_work` in `crates/pernix-rules/src/docs.rs`).
- 2026-12-30: design C7 plans a sentence about open decisions on the item page. It was left out because no requirement asks for it on the page, the pictures that the human approved do not show it, and he wants fewer such sentences there. `pernix item show` and `pernix item list` name the open decisions, and `pernix item show` also gives the command that answers them.
- 2026-12-30: design C8 wants both new commands with all their refusals, and the wake-up line, in the general agent manual. The manual has one line for both commands, which ends with "Exit 10 names the reason", and no text about the wake-up line. It may hold 16384 bytes and now holds 16383. The manuals of the coordinator and of the foreman do explain the wake-up line.
- 2026-12-30: the table of open steps in design C1 has no row for a pull request with the verdict "changes". The code names the step "fix the review findings" for it. A merge conflict and failed checks are named first.
- 2026-12-30: the documents do not name two commands that the code needed: `RecordNudge` writes a wake-up into the history and `RecordWaitEnd` writes the early end of a wait. Only Pernix itself may use them. Agents and people are refused.
- 2027-01-01 (it_739c2ce8d2): replaces R3.9, worked example 4, and the rule that an abandoned dependency excuses an item like an open one. An item blocked by an open dependency is neither woken nor red. An item blocked by an abandoned item only can be both.
- 2027-01-01 (it_739c2ce8d2): the design puts the `pernix upgrade:` line in `## Doorbell` of the shared manual. It is in `## Watch lines` of the coordinator and foreman manuals instead, and the shared manual keeps its 16383 bytes. The coordinator manual cap is 26100 B, not 25500 B, for the wait text.
- 2027-01-02 (it_1952032671), D1: a card with the red "No agent" shows the icon of the last agent faded with a dashed edge, as in the picture that the human approved. Until then it showed in full colour. The spoken name and the tooltip do not say "planned" or "not started yet".
- 2027-01-02 (it_1952032671), D2: an item that waits for the human while its coordinator waits for the foreman now also says until when he waits, on the item page and in the CLI (R10.1). "Waiting on you" still hides a wait for anything else.

## Known limits

- **G1 of the design:** if an excuse ended and nothing else changed on the item, the history does not show it. After a restart of Pernix, the red label can then come up to 30 minutes too early.
- **G2 of the design:** if a check fails while other checks still run, the stored time of the checks is renewed. After a restart of Pernix, the 2 hours for running checks count from that later time.
- **G3 of the design:** Pernix orders the history by time and trusts the clocks of both computers. A wrong clock costs one wake-up too many or one too few.
- **QA switched off and on again:** if QA is skipped, the requirements then change, and QA is switched on again, Pernix does not ask whether the approved test cases still fit.
- **The message to the foreman can be late or never come.** Each change that others make to the item allows a new wake-up of the coordinator, and the 15 minutes before the foreman's message start again. If such changes come every few minutes, he gets no message. Once the item has been quiet for 30 minutes, the red label shows all that time.
- **"Request the merge" can be out of date.** The open step says this also when the merge is already requested.
- **Some time is not counted.** If two checks are more than 60 seconds apart, the time between them adds nothing to any limit. This is meant for a sleeping computer. It also happens after repeated faults of the doorbell lane, when something holds the core lock for more than 30 seconds, and while an item file can not be read.
- **A clock that is set back pauses the checks** until it reaches the time of the next planned check again. A change of the item or of its agents starts a check earlier.
- **Older than this item:** a coordinator that has not read its events for 30 days loses its subscription to the item when `pernixd` restarts. Its next command on the item brings the subscription back. Until then no wake-up reaches it.
- **Coordinator after an Orca restart:** Pernix does not find him only if his terminal got a new handle, pane and pty and no `pernix` command of his was recorded before the restart. Orca keeps the pane in a restart, so this is not expected in practice. Pernix keeps pane and pty in memory only: if `pernixd` restarts too, a new handle is enough. The item then shows "Inactive for" while he works, later the red "Agent stopped". If Orca no longer lists him as an active worker, Pernix ends his assignment and the item shows the red "No agent" instead. His own commands do not help, Pernix refuses them. Put it right: the foreman starts a coordinator in a new terminal. In Specifying or In Progress with an open assignment: `pernix item start <id> --restart --cause "<text>"`. Otherwise he starts the worker in Orca and links it with `pernix item dispatched <id>`.
- **Expert on a prompt whose agent row vanishes:** while his terminal stays open, the item keeps "Waiting on you" although he may have left the prompt. Put it right: close his terminal in Orca; the turn then ends as closed and the item follows the quiet rule again.
- **Helper older than the newest 100 dispatches:** a retained helper (dispatched into a terminal that was already open) older than the newest 100 dispatches is not seen, so Pernix can wake the coordinator and turn the item red while the helper works. Read in the code, not tried. Put it right: a person can do nothing. The red label goes away when Pernix sees the coordinator or another helper work again.
- **Cut worker list:** above 2000 active workers at the same time, Orca's list is cut. While it is cut, items with an agent show no quiet time and no label, and nobody is woken. Put it right: finish or stop workers in Orca until at most 2000 are active; the next Orca read then restores the list.

## Not tried

- A real screen reader, a real phone and a real Windows computer.
- A running Antigravity agent. The installed Orca calls it `antigravity`, which is the name our code uses.
- A computer that sleeps during a wait. Tests with a set clock cover the rule.

## What the run of 35 minutes showed

The run compared the old code with the new code side by side, in real time, with a coordinator that stops while nothing else happens. A stand-in took the place of Orca.

1. The first run proved nothing, because the test setup was wrong.
2. The second run found a real fault. The wake-up came after 29 minutes instead of 15, and the foreman got no message within the 35 minutes. When nothing else happened, nothing started the checks. Commit `4f8430495` fixed this.
3. The third run, with the fix, was right. The coordinator was woken once after 15 minutes, and the foreman was told once after 30 minutes. Nothing came twice. The old code did nothing in the same time.

The third run does not prove that a message appears in a real terminal, that a real agent acts on it, or what happens when `pernixd` restarts in between.
