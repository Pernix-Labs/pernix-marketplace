---
status: approved
createdAt: 2026-12-29T19:41:48Z
updatedAt: 2026-12-29T19:45:10Z
approvedAt: 2026-12-29T19:45:10Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Notice when nobody works on an item, and show who has to act

**Spec ID:** 2026-12-29-quiet-items

Scope: what a person or agent sees, on built code. TC1-TC9 on fakes, by QA. TC10 is the one real wake-up and needs the foreman's permission. Limits in minutes are proven by engine tests (list at the end). Nobody waits real minutes.

## Preconditions

- After code review, on the PR head. Record its sha.
- Scratch only: `HOME`, data dirs, repos, remotes, `CARGO_TARGET_DIR`, pnpm store. `CLAUDE_CONFIG_DIR` and every `ORCA_*` unset by explicit `unset` lines, except values the rig sets. Never installed pernixd or its data dir, a human repo, desktop, browser extension.
- TC1-TC9: never real `orca` or `claude`.
- Each step waits on a state (CLI read, `fake-orca.log` line, visible element), never on a sleep.
- Headless Playwright. Screenshots in a scratch folder. Look at every one. Report names folder and every difference.

**Rig S (screens):** built `web/dist` on e2e fake server `web/e2e/fake`, page clock `web/e2e/clock.ts`. Formats: desktop 1440x900 dark and light, phone 393x852 dark with touch.

**Rig D (behaviour):** scratch copy of `crates/pernix-daemon/examples/web_host.rs`, never committed. Real pernixd code, embedded web, fake Orca, scratch repo.

- The copy reads commands from a file: move clock, restart pernixd on same data dir, rewrite fake Orca rows. Remove its 15 min stop.
- **Move the clock in steps of 30 s, one quiet check per step.** A gap over 60 s counts as sleep and adds nothing (design C1), so one big jump proves nothing.
- Example host takes every CLI caller for the human (`outside_peer`). The copy must let agents claim, as `crates/pernix-daemon/tests/pause.rs` does. Check: `01` is refused `pernix doc approve`.
- Actors, each with own fake terminal: foreman `00` (board watch), coordinators `01` to `04`, human = web session. `pernix` = built CLI with that data dir and the actor's claim.
- "Stopped" = agent row `state: done`, `state_started_at` = rig clock. "Works" = `working`.
- "Drain" = `pernix watch --drain` as that actor. Drain all before step 1.
- "Read" = `pernix item show <id>`, same `--json`, `pernix item list`, same `--json`. Output goes into the report.

## Cases

### TC1 Record a wait, and get refused

Covers: R5.1-R5.3, R5.5, R5.7-R5.10, R5.13, R10.1, R10.6

Set-up: Rig D, fresh. Task `I`, In Progress, coordinator `01` stopped. Task `J`, Planned.

1. As `01`, one call per row, `--until` in 1 h unless named. History of `I` after each.

| Call | Expected, exit 10 |
|---|---|
| `--for ""` | `say who or what you wait for` |
| `--for` with a line break | text error |
| `--for` of 121 bytes | text error |
| `--until` = now | `the time has passed` |
| `--until` = now + 4 h 1 min | `at most 4 hours ahead: <latest time>` |
| On `I`, as `00` | not allowed |
| On `J` | refused, reason named (status or not its coordinator) |

2. `01`: `pernix item wait I --for "load test" --until <now + 4 h>`. Read. Drain `00`.
3. `01`: `--for "second load test"`, 2 h. Read. Drain `00`.
4. `01`: `--for foreman`, 1 h. Read. Drain `00`.
5. `01` posts in a thread with `--no-reply`, then waits for "nightly build", 1 h. Read. Drain `00`.
6. `01` works, then stops. Read history. Drain `00`, `01`.

Expected:

- 1: as in the table, no new history line.
- 2: exit 0. `Waits until <local time>: load test` in both text reads, `standing.wait` in both `--json`. History names actor, text, end. No line for `00`.
- 3: only the new wait shows. `00` gets one line: item, text, end.
- 4: "Waiting on foreman", no "Waits until", sentence that the coordinator asked and until when. No second-wait line for `00`.
- 5: wait shows. No line for `00`: new row after a board change.
- 6: wait gone. One history line names the later turn. No watch line. Wait stays gone after the stop.

### TC2 A new version of an earlier doc asks for a decision

Covers: R7.1-R7.10, R7.13, R10.6

Set-up: Rig D, fresh. All four docs in Auto Approve. Spec `K` in Specifying, coordinator `01`: requirements and design approved, test-cases submitted. Spec `L` in Specifying, coordinator `02`: all four approved. "New requirements" = changed file uploaded and submitted by the coordinator, approved by `00`.

1. `K`: new requirements. Read `K`, its history. Drain `01`.
2. `01`: submit test-cases of `K`.
3. `pernix doc decide K design`, each with `--reason "x"` unless named: no answer flag, both flags. `--fits` without reason. `--fits` as `00`. `--fits` for `tasks`.
4. `01`: `--fits --reason "Only wording changed"`. Submit test-cases.
5. `K`: new requirements again. `01`: `--matters --reason "New rule"`. Read. Submit design, same version, then `00` approves it.
6. `L`: new requirements, twice, no decision between. Read `L`.
7. `02`: `pernix item move L --to in-progress`.
8. `02`: upload changed design of `L`. Read `L`. Submit it, `00` approves it.
9. `00`: move of step 7 with `--quote "Go on"`.

Expected:

- 1: new requirements accepted while the decision is open. Design approved, one open decision. Test-cases back in draft, history names requirements as cause. `01` gets one line: requirements, design, full `decide` command.
- 2: exit 10, names design decision and command.
- 3: two flag errors exit 2, others exit 10. Decision still open.
- 4: design keeps its approval. Submit passes. History: answer, reason, actor, time.
- 5: asked again, design goes to draft, history as in 4. Same version submitted and approved.
- 6: one open decision each for design, test-cases, tasks, not two.
- 7: exit 10, names an open decision and command. Status unchanged.
- 8: design decision gone with the upload. Design approved again. Test-cases and tasks still have one decision each, for the newest change.
- 9: passes with decisions open: human's word.

### TC3 "Waiting on you" hides "Waiting on foreman" for a doc

Covers: R8.1-R8.5

Set-up: Rig D, fresh. Spec `M` in Specifying, design in Auto Approve, coordinator `01`. Board and item page open.

1. `01` submits design.
2. `01` opens a thread with `--needs-reply`.
3. `01`: `pernix item wait M --for foreman`, 1 h, then stops.
4. Human answers in the web app. `01` works, then stops (ends the wait).
5. `01` asks again in a new thread. Then resolves that thread.

After each step: card, item page, Read.

Expected: same labels on card, item page, CLI.

- 1: "Waiting on foreman" for the doc.
- 2: "Waiting on you" only.
- 3: "Waiting on you", and "Waiting on foreman" for the asked step only. Doc not named as foreman step.
- 4: "Waiting on you" gone, "Waiting on foreman" for the doc back.
- 5: as 2, then as 4.

### TC4 "i" icon by mouse, keyboard and touch

Covers: R10.5, R10.8-R10.10

Set-up: Rig S. Items: `W` waits, explanation of 120 bytes with `<b>x</b>` in it, small first letter. `S1` "Agent stopped", woken. `S2` "Agent stopped", Codex, never woken. `N` "No agent", worker runs. `F` foreman asked by coordinator.

1. Mouse, desktop: hover each icon on the board, then click it. Repeat on each item page.
2. Keyboard, desktop: Tab to the icon of `W`. Escape. Then open `W` as dialog over the board, Tab to its icon, Escape, Escape.
3. Phone: tap the icon of `W` on card and item page. Tap outside. Tap the card beside the icon. Measure tap target and card height, with and without icon.
4. Accessibility snapshot of card and item page of `W` and `S1`.

Expected:

- 1: texts of the design C7 table. `F` has its icon on the item page only. `W`: full, wrapped, capital first letter, `<b>` as plain characters. Click on a card icon opens no item, starts no drag. Never two tooltips.
- 2: focus opens tooltip. First Escape closes only tooltip, dialog stays. Second closes dialog.
- 3: tap opens tooltip, item stays closed, tap outside closes it. Tap beside the icon opens the item. Target 44 px, card heights equal.
- 4: icon has a name with the explanation. Red state in words.

### TC5 Look against the approved pictures

Covers: R10.1, R10.2, R10.4, R10.5, R10.7, R10.10

Set-up: Rig S. Items and states as in the pictures, attachments of th_66c7c94103, post `po_b689a7b676`. Copy them to scratch with read-only commands.

| Picture | Compare with |
|---|---|
| `at_28b61c8b86`, `at_2a74d41b9b` | board desktop, dark, light |
| `at_37cf8f9dd8` | board phone, dark |
| `at_62811efaa9`, `at_be55b8e1c4` | item page dark, desktop, phone, each state |
| `at_93db4759d1`, `at_f38f6bd961` | card with open tooltip, desktop, phone |

1. Bring each screen to the picture's state. Compare side by side.
2. Extra items: quiet for 4 min and 5 min. "Agent stopped" beside an older other red reason. Late foreman beside "Needs attention". Blocked beside "Inactive for 20m". Card and item page, desktop dark.
3. Search all captured page text for "last change", "quiet", "nudge", "standing".

Expected:

- 1: same words, colours, order, icon place. Nothing clipped, overlapping. Known difference, no fault: tooltip of "No agent" came after the pictures. Grey sentences that name a step stay (it_d8bcb6dc79).
- 2: 4 min no label, 5 min "Inactive for 5m". Rest as design C7, "Several reasons at once". No fact twice on an item page.
- 3: no hit from product text.

### TC6 Agent stops: words in CLI and watch lines

Covers: R1.1, R1.3, R1.4, R4.1, R4.3, R6.1, R6.2, R9.1, R9.2, R10.2, R10.6, R10.7, R10.9

Set-up: Rig D, fresh. Foreman runs. One clock run for all four:

| Item | State at 0 min |
|---|---|
| `A` | Spec, Specifying, design not written, `01` (claude) stops |
| `B` | Task, In Progress, `02` (codex) stops |
| `C` | Spec, Specifying, design in Auto Approve just submitted, `03` stops |
| `D` | Task, In Progress, `04`: terminal row gone |

1. Clock to 5.5, 15.5, 30.5 min. At each: Read all four, drain `00` to `03`.
2. `01` works. Read `A`, card of `A`.
3. `01` stops. Clock 15.5 min on. Drain `00`, `01`.

Expected, exact minute left to engine tests:

| At | `A` | `B` | `C` | `D` |
|---|---|---|---|---|
| 5.5 | "Inactive for 5m" | same | "Waiting on foreman" | red "No agent". `00`: today's one line for the closed terminal, no other |
| 15.5 | `01`: one `nudge`, "Inactive for 15m", status, `write design`, command to wait. `00`: none | `02`: none. `00`: one, says Codex can't be woken | `00`: one, names item and step. `03`: none | no new line |
| 30.5 | red "Agent stopped", woken at, no result. `00`: one line, item, status, step | red "Agent stopped", never woken. `00`: one line | "Waiting on foreman" red. No line | no new line |

- Every watch line is one line, command complete. Words equal the board's.
- 2: red gone by itself.
- 3: red again. No second line to `01` or `00`. (R1.5, R1.10: engine test is the proof.)

### TC7 Restart of pernixd

Covers: R3.7, R5.13

Set-up: Rig D, state of TC6 after step 1 (repeat it if needed). Plus Task `E`, coordinator stopped, wait of 3 h runs. Task `G`, its wait ended early by a later turn, coordinator stopped. Read all, drain all.

1. Restart pernixd on same data dir. Clock unchanged. After first Orca read: Read all, drain all.
2. Clock 5.5 min on. Read `D`.

Expected:

- 1: `A` and `B` still "Agent stopped", `C` still red, age counted from the foreman line of each (design C1). `D` without "No agent". `E` still waits, same end. `G` no wait. Nobody gets a second line. History gains nothing.
- 2: `D` red "No agent" again, no line.

### TC8 Two computers on one board

Covers: R12.1-R12.3, R12.6

Set-up, design C2a: one bare scratch remote, **two clones**. `git config --local pernix.machine` `mac-a` and `mac-b` before first start, same `pernix.user`, push on for both. Two built pernixd: own data dir, scratch `HOME`, `--orca-user-data`, **own fake Orca each**. Only `mac-a`'s Orca lists the terminals of `01` and `02`.

1. `mac-a`: start Task `P` with `01`, agent works. Wait until `mac-b` shows `P`.
2. `mac-b`: wait for two more Orca reads in its `fake-orca.log`. Read `P`, board, item page. Drain foreman of `mac-b`.
3. `mac-a`: after next sync, read `P`, its history. `01` runs a `pernix` write on `P`.
4. `mac-a`: `02` submits a doc in Auto Approve on its Spec `Q`. Read `Q` on `mac-b` after sync.
5. `mac-a`: terminal row of `01` gone. Read `P` on both after sync.

Expected:

- 1: assignment names `mac-a`.
- 2: assignment open. No red, no "No agent", no "Inactive for", no "Waits until". No message about a gone agent.
- 3: assignment open, no end line in history, write accepted.
- 4: "Waiting on foreman", not red.
- 5: `mac-a` ends the assignment. `mac-b` shows that end, no line of its own.

Minutes on the second computer: engine test, not here.

### TC9 "No agent" while a worker still runs

Covers: R4.1, R4.2, R10.8

Set-up: Rig D, fresh. Task `R`, coordinator `01`, one worker of its run works. Fake Orca keeps run row and worker after `01` is gone.

1. Terminal row of `01` gone. Clock 5.5 min on. Card, item page, Read. Open tooltip.
2. Worker over. Read, card.
3. Start `R` with a new agent. Read, card.

Expected: 1 red "No agent" with "i", text of the design C7 table, same in CLI. 2 "No agent" stays, no "i". 3 label gone.

**Not proven:** that real Orca keeps the worker in its list after the coordinator's end. If it does not, label stays right, only the "i" is missing (design C2). TC10 step 5 looks at it if permitted.

### TC10 Real run: the wake-up reaches a real agent

Covers: R1.1, R1.2

**Only with the foreman's permission, for exactly this.** STANDARDS forbid workers the real `orca` and `claude`. Foreman names who runs it: himself or QA. No permission: result `blocked`.

Needed from the foreman:

- One new Orca terminal `T` in a test worktree of a test repo, no human repo. In it a real `claude`, cheapest model, existing login. He gives handle and mailbox.
- Permission to read `T` and to send it the one doorbell message.
- Optional, step 5: `T` starts one real worker, then `T` is closed.

Scratch: Rig D, own data dir, repo, `HOME`. Coordinator of Spec `X` (Specifying, design not written) is `T`'s handle. Rig's `orca` = wrapper: forwards **only** `orchestration send --from pernix --to <mailbox of T> --type status …` to the real `orca`, logs it, answers all else from the fakes. Any other target: refuse.

Never touched: installed `pernix`, pernixd, data dir, login service. Orca settings, `~/.claude`, logins. Any other terminal. No scratch pernixd on Orca's real socket: it would see the human's repos. Nobody types in `T` after step 1, except the foreman if `claude` asks permission for the drain command.

1. Prompt `T`: "Reply READY and stop. When a message from pernix arrives, run `<scratch pernix> --data-dir <data> watch --drain` once, print its output, stop." Wait for READY and an idle agent.
2. Fake row of `T`: stopped. Clock to 15.5 min.
3. Read wrapper log and `T`.
4. Clock 5 min on. Read wrapper log.
5. Optional: `T` coordinates a run with one worker that works. Close `T`. List workers of that run. Observation only, no pass or fail. Stop that worker.

Expected:

- 3: exactly one forwarded message. `T` starts a turn by itself, no key pressed. Drain prints one `nudge` line: `X`, status, `write design`. Keep the text of `T` as evidence.
- 4: no second message.
- If only the scratch CLI refuses `T`'s identity: `fail:env`, report the output. The turn itself still counts as seen.

Not shown here: real Orca reporting the stop (`at_5197776475` did), other agents than Claude.

After it: foreman closes `T`, or allows it. Delete scratch by literal path.

## Left to tests and review

QA checks that each named test exists and is green on the PR head. It does not repeat them. File names from the design.

| Requirement | Proof |
|---|---|
| Exact minutes of R1, R4, R6, R1.5-R1.10, R3.1-R3.6, R3.8, R3.9, R5.4, R6.3, R6.5-R6.7, R9.3 | `crates/pernix-rules/tests/quiet.rs` |
| R3.7 boundaries (14 and 15 min, three points, CI time) | `quiet.rs`, table for the `first` check |
| R11.1-R11.4 | `quiet.rs`, four worked examples |
| R2.1, R2.2, R2.4 | `crates/pernix-engine/tests`: stop, helper works, Antigravity |
| R4.5, R6.4 | `crates/pernix-rules/tests/flags.rs`: `close` |
| R2.3, R2.5, R2.6 | `crates/pernix-engine/tests/quiet.rs`: helper at a prompt, idle foreman in the row "helper works", no state from Orca at 59 s and 60 s |
| R4.4 | `crates/pernix-rules/tests/quiet.rs`: "No agent" while a wait runs and CI is pending |
| R7.11 | `crates/pernix-rules/tests/docs.rs`: `--fits` row, coordinator replaced |
| R7.12 | `crates/pernix-rules/tests/docs.rs`: older item without `outdated` |
| R12.4 | `crates/pernix-rules/tests/quiet.rs`: row with lines out of time order. Judging as if alone: review, every test in `crates/pernix-engine/tests/quiet.rs` runs on the home computer |
| R12.5 | `crates/pernix-engine/tests/consult.rs`: record without computer name. Item without any record: review, same branch of `home` |
| Order of `tasks` after QA `fail:case` | `crates/pernix-rules/tests/docs.rs` |
| R12.2, R12.3 over 40 min | engine test of F18, extended |
| R5.6, R5.12 | code review: rule has no such input, manual text |
| R1.8 | code review: no setting |
| R5.11, R10.3 | dropped, TC5 step 3 looks for "last change" |

## Changelog

- 2026-12-29: first draft.
