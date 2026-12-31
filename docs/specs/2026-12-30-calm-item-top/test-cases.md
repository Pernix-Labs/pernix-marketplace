---
status: approved
createdAt: 2026-12-30T14:49:57Z
updatedAt: 2026-12-31T00:59:42Z
approvedAt: 2026-12-31T01:00:27Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Test cases: A calm top section of the item page that stays in place

**Spec ID:** 2026-12-30-calm-item-top

## Preconditions

- After code review, on PR head. Record sha. Scratch only: `HOME`, stores, screenshots. `CLAUDE_CONFIG_DIR` and `ORCA_*` unset. No real `orca`, `claude`, pernixd, desktop, browser extension.
- Headless Playwright (Chromium). Wait on a state, never on time. Look at every screenshot. Report names every difference.
- **Rig S** (all but TC10): built `web/dist` on fake server `web/e2e/fake`. States: `setItem`, `setBoard`, `setConsults`, `setPauses`, `setSystem`. Page clock fixed, moved only by `web/e2e/clock.ts`. Ages = `raisedAt` before that clock.
- **Rig D** (TC10): scratch copy of `crates/pernix-daemon/examples/web_host.rs`: real daemon code, fake Orca, scratch repo. Copy lets agents claim (as `crates/pernix-daemon/tests/pause.rs`), no 15 min stop. Never committed.
- Formats: desktop 1440 x 900, low 1280 x 600, zoom 640 x 400, phone 390 x 844 and 320 x 700 with touch. "Dialog" = item opened from the board on desktop.
- **Long item**: title of 120 characters, description and design doc of many screens, 25 threads, notes on the design.
- **Full item**: Long item, In Progress, flags `dispatch-failed` 12m, `thread-turn` 2h, `asked` 5m, `dependency` 2h, `paused` 1h, `standing.red` `agent-stopped`, `standing.wait` until 15:00. No restart as main button: the wait is main.
- "Chip list" = "All chips" in the item description. Its newest text wins over this file (R7.7) and over pictures: `at_eac7abd281`, `at_112a9a8f16`, `at_e5f43acd44` still show the id in chip "Blocked by" and a tooltip without it.

## Cases

### TC1 One look at the top in each state

Covers: R1.1, R1.6, R2.1-R2.5, R8.3

Rig S, page, desktop. Per row: read top, open "⋯", press each entry until its request, dialog or target shows, go back.

| State | Chips after type, status | Main button | Also in top or "⋯" |
|---|---|---|---|
| a. Screenshot: thread 2h, newer design for human, dependency 2h | "Waiting on you 2h", "Blocked by 2h" | "Open thread" + "2" | List: "Open thread", "Review design". Move to…, Edit |
| b. As a, design older than thread | same chips | "Review design" + "2" | List: design first |
| c. Two threads wait | "Waiting on you" once | "Open thread" + "2" | List names both threads by title |
| d. Thread for human, design for foreman | no chip for the design | "Open thread", no number | no "Review design" in "⋯" while the thread asks the human (R2.5, F7), the design is on tab Docs |
| e. Only design for foreman | "Waiting on foreman" | none | "Review design" in "⋯" |
| f. Nothing waits, In Progress | none | none | Move to…, Edit |
| g. Run failed, nothing waits | "Run failed 12m", no "i" | "Request restart" | Drop assignment |
| h. Run failed, thread waits | "Run failed 12m" with "i", "Waiting on you" | "Open thread" | "Request restart" first in "⋯" |
| i. Draft without agent and model | "i" beside "Draft" | "Choose agent" | Edit. Move to… as today |
| j. Draft complete / Planned | none | "Move to Planned" / "Start" | |
| k. Planned, start blocked by dependency | "Blocked by 2h" | none | "Start" off, reason readable |
| l. Merge waits | "Waiting on you" | "Approve merge" | "Open PR". After approval: "Take back merge approval" |
| m. GitHub sign-in fails | "GitHub sign-in fails" | "Open system" | |
| n. Review limit / task limit holds | "Review limit reached" / "Task limit reached" | none | "Override" |
| o. Done | none | none, "New follow-up" secondary | "Restore sealed version" once tampered |
| p. Agent waits in its terminal 3h, thread 2h | "Waiting on you" once | "Open thread" + "2" | List: agent with terminal link first, then "Open thread" |

Expected: as table. No sentence between title and tabs. Never two primary buttons, notice included. Number opens a list, oldest first, every entry works. Page of another login (`writable: false`), rows a and l: no action that today's rights refuse. Missing against F6 = fail.

### TC2 Chips and tooltips against the chip list

Covers: R1.4, R1.5, R8.1, R8.2, R4.10

Rig S, desktop, item page and board card of same item. One item per row. Open "i" by click, close, then by Tab, close by Escape. "-" = no "i".

| Chip | Tooltip on item page |
|---|---|
| Draft, agent and model missing | "Missing before Planned: agent and model." |
| Tampered | "The files no longer match the sealed version." |
| Run failed, Run lost (wait is main) | "The agent needs a restart." |
| Run failed, status Code Review | -. "Drop assignment" in "⋯" says what to do |
| Terminal gone: Task / Spike | "The branch and its pushed commits stay." / - |
| No sign of life (wait is main) | "The agent may need a restart." |
| Agent not reachable | "Messages do not arrive. Check the agent's terminal." |
| GitHub sign-in fails | "Test results of the pull request are not read." |
| Merge conflict, red, no agent assigned | "No agent is assigned to resolve it." |
| Merge conflict, grey, agent assigned | "The agent has to resolve it." |
| CI not read, grey | "GitHub did not answer in time. Pernix tries again by itself." |
| Merge refused, grey | - |
| Agent stopped: woken / never | "Woken at 14:00, without a result." / "Never woken: Pernix can't wake OpenCode." |
| No agent | - |
| Waiting on you: thread, doc, merge | - |
| Waiting on you: agent in terminal | "Architect waits for your permission." |
| Waiting on foreman: doc | "The foreman has to approve the design." |
| … start | "The foreman has to start the agent." |
| … pull request | "The foreman has to review the pull request." |
| … coordinator asked | "The coordinator asked the foreman and waits until 15:00." |
| … QA | "The QA environment is not ready. The foreman has to fix it." |
| … Spike report, In Progress / not | "You or the foreman can accept the report on the Overview tab." / "The Spike report can be accepted once the Spike is In Progress." |
| … merged, with chip "Merged" (no age, no "i") | "The foreman has to move the item to Done." |
| Waiting on foreman, red (`foremanLate`) | same as blue |
| Blocked by, no id in the chip | "it_4c1a90be27: Shared column picker. In Progress waits until it is Done." Abandoned: "it_4c1a90be27: Shared column picker was abandoned. Remove or replace this dependency." Until merge, pull request merged: "it_4c1a90be27: Shared column picker is not Done." Title not known: id and step, no title |
| Item limit reached | "3 of 3 items are in progress." |
| Review limit reached, QA limit reached | "The foreman has to decide how it continues." |
| Task limit reached | "Task 3 was reworked too often. The foreman has to decide how it continues." |
| Paused, with pushed commit | "Ask the foreman to resume it. Last pushed: 2b3c4d5." |
| Item of another login (`writable: false`): Blocked by, abandoned / Paused, with pushed commit / Paused, without | "it_4c1a90be27: Shared column picker was abandoned." / "Last pushed: 2b3c4d5." / - |
| Waits until 15:00 | "Load test on the test server" |
| Inactive for 20m | - |

Then: two foreman steps at once (design and start). Then Full item: order of chips. Then links:

1. Click the thread chip. Back.
2. Click chip "Blocked by" beside its "i".
3. Mouse: open its "i", move the pointer slowly to the id, click it. Back.
4. Keyboard: Tab to its "i", then to the id, Enter. Back. Again to the id, Escape.
5. Steps 3 and 4 in the dialog, with a second Escape.

Expected:

- Item page: text, colour, age as chip list. Tooltip whole on screen. No "Needs attention" chip anywhere.
- Card: same red texts. Limits and dependency keep "Blocked" or "Waiting on foreman". "i" only on "Agent stopped" and "Waits until". No "Merged". Two failures: card shows only the one of order 4.
- Two steps: tooltip names both.
- Full item: "Run failed", "Agent stopped", "Waiting on you", "Waiting on foreman", "Blocked by", "Paused", "Waits until 15:00".
- Thread chip opens the thread. Chip "Blocked by" opens nothing. Tooltip stays open on the way to the id. Only the id is a link, seen as one, no visible gap around it. Click and Enter open the other item. Escape closes only the tooltip, second Escape the dialog.

### TC3 Facts that moved out of the top

Covers: R1.6, R1.7, R2.1

Rig S, page and phone 390.

1. `standing.decisions` holds design. Open that doc, then requirements.
2. QA skipped, test cases `pending-review`. Open test cases.
3. Review limit and task limit, stages skipped so that neither holds.
4. Two agents wait in terminals. Terminal gone. Start requested. Done. Replaced. Required expert has not answered. One after another, on Overview and on Threads.

Expected:

- 1: design head: "An earlier doc changed. The coordinator decides whether this doc still fits." Not on requirements.
- 2: "QA is skipped, so the test cases need no approval." No "Review test cases" as main button.
- 3: one notice per limit with "This limit no longer holds the item."
- 4: notice or note under the tabs on both tabs, scrolls away. Terminal links, time of last sign of life, cancel, link to the other item still work. No second "New follow-up".

### TC4 The top stays in place

Covers: R4.1-R4.3, R4.5, R4.7, R6.3

Rig S, Long item. Page desktop, dialog, phone 390. Light and dark. Then once with reduced motion.

1. Open. Without a click: Page Down, Space, arrows, End, Home (not on phone).
2. Scroll down in small steps by wheel or touch. Screenshot at rest, middle, end.
3. Scrolled: change tab.
4. Page and phone: scroll to a noted line, open another item by link, Back, Forward, Back.

Expected: content scrolls each time, box of top identical at rest and scrolled. Nothing shows through, above or beside the top. Board behind dialog does not move. New tab starts at its beginning. Back shows the noted line at the same place. No animation of the top.

### TC5 Links and keyboard focus are not hidden

Covers: R4.4, R4.6, R4.8, R4.10

Rig S, Long item, page, dialog, phone 390.

1. Open link to last thread (`?thread=`). In the dialog also click it in the list.
2. Link to a doc part. Note keys, forward and back. Select text, open note form, menus and pickers near the top.
3. From the end: Shift+Tab up to the tabs, then Tab down (desktop, dialog).
4. Page only: `window.find()` for a word far down, then one above.

Expected: start of thread, part, note directly under the tabs or lower. Every focused element fully visible, or its start. Request bar stays at the bottom. No popup cut off or behind the top. Match visible.

### TC6 Height changes while reading

Covers: R4.9, R5.2

Rig S, Long item, scrolled to a noted line. Page and dialog.

1. Push views: chips that need a second line, then without them. Then a notice that grows.
2. Press the cut title. Press again. Same with Enter.
3. Repeat 1 with `overflow-anchor` switched off: `CSS.supports` returns false for it and injected style `* { overflow-anchor: none }`, both before load.

Expected: noted line does not move in 1 and 3. Title shows all 120 characters, then cut with "…". Expanded state readable in accessibility snapshot, whole title always.

### TC7 Room for the content

Covers: R5.1, R5.2, R5.4, R8.3

Rig S, Full item, at rest and scrolled. Measure lower edge of tabs.

| Format | Top at most, CSS px |
|---|---|
| Phone 390 x 844 | 396 below app bar |
| Low 1280 x 600, page / dialog | 274 below app bar / 270 from panel edge |
| Zoom 640 x 400, page / dialog | 174 below app bar / 180 from panel edge |

Then at 640 x 400: move the chip row sideways to its last chip, open its "i", use "⋯" and each tab. At 390 and 320: compare `scrollWidth` with window width, measure touch targets of the top.

Expected: limits kept. No "x More" on desktop formats. Every chip, action, tab reachable. No sideways page scroll. Targets 44 px.

### TC8 Chips on a phone

Covers: R9.1-R9.9, R5.4, R6.1

Rig S, phone 390, then 320. Light and dark.

1. Item with one chip, two that fit, two that do not, then Full item. Compare with attachment `at_eac7abd281`.
2. Full item: tap "x More". Tap again. Open, tap outside. Compare open state with `at_112a9a8f16`.
3. Tap "i" in row. Open popup, tap each "i" in it. Tap thread chip, come back. Tap chip "Blocked by" beside its "i", then its "i", then the id in the tooltip. Same with an item whose "Blocked by" stands in the row.
4. Keyboard: Tab to "x More", Enter, Tab and Shift+Tab through popup. On the id in the tooltip of "Blocked by": Escape, Escape. Open again, Enter on the id.
5. Popup open, push views one by one: chip added, chip removed, age changes from "59m" to "1h", focused chip removed, all additional chips removed. Repeat last step after focus is in the popup and title is all that is left.
6. Popup open: turn to 844 x 390 and back.
7. Accessibility snapshot, popup closed and open.

Expected:

- One row, nothing cut, no sideways scroll. x = number of chips in popup. Row + popup = desktop chips, same order. First chip always whole. No "x More" when all fit. At 320 type icon, then status give way as design C3, status is then first in popup.
- Popup stays open while a tooltip opens. Tooltip whole on screen. Links go to thread and, from the tooltip, to the other item. Chip "Blocked by" itself opens nothing.
- First Escape closes only the tooltip, second the popup, focus on "x More".
- 5: row, x, popup follow without reload and without closing. Nothing left: both gone. Focus on "x More", else on title.
- 6: desktop layout shows all chips without "x More", back: row as before.
- 7: "3 More chips", button, collapsed or expanded. Each chip once. Tooltip text present. Order: chips, title, buttons, tabs.

### TC9 Typing on a phone

Covers: R5.3

Rig S, Long item, phone 390. Keyboard = window shrunk to 390 x 450 while field has focus.

1. Open last thread, tap reply field, type 15 lines, move caret to first and last line.
2. Tap "Reply" once.
3. Same with a note on the design and its save button.
4. Leave the field, tap elsewhere, window back to 844.

Expected: field, caret line, button visible or reachable by scrolling, never behind the top. One tap sends one request. Afterwards top stays in place again.

### TC10 Real data from the daemon

Covers: R1.6, R1.7, R2.2, R2.3, R2.5

Rig D. Spec in Specifying, item page open the whole time, desktop. Agents use built CLI.

1. Coordinator submits requirements (not in Auto Approve). Coordinator opens a thread with `--needs-reply`.
2. Human opens the list, replies in the thread. Then approves requirements by the main button.
3. Coordinator submits design (in Auto Approve). Foreman approves it.
4. Coordinator uploads and submits changed requirements, human approves. Open design.

Expected, without reload: 1 "Review requirements" + "2", both in list. 2 number goes, then main button goes. 3 "Waiting on foreman", "The foreman has to approve the design.", no main button. 4 notice of TC3 step 1 on the design.

### TC11 Capital letters on the whole item page

Covers: R3.1-R3.4

Rig S, page and dialog. Items: Draft, Specifying with all docs, PR, Done, tampered. Collect text and accessible name of every button, button-like link and menu entry: top, notice, all tabs, every dialog, menu and popup opened from them. Same texts on board, Needs you, project page.

Expected: rule of design C8. At least: "Review design", "Open thread", "Open system", "Open history", "Open design", "Approve design", title "Approve design?", "Go to overview", "All in history", "Move to Planned". Only exception "x More". Same text elsewhere written the same.

### TC12 Look, contrast, screen reader order

Covers: R6.1, R6.2, R4.2

Rig S, light and dark: page, dialog, phone, with states a, g, i, l, o of TC1 and Full item.

1. Compare with `at_e5f43acd44` (desktop), `at_79c64b9acf` (small windows).
2. axe on page and dialog, scrolled, with open popup, list, tooltip, "⋯".
3. Accessibility snapshot of page and dialog.

Expected: same layout, colours, order. Nothing clipped or overlapping. No axe violation. Snapshot order = shown order.

## Checks only the human can do

Not cases, no `pernix qa run` result. Three checks, about one test item with long content.

| Check | Runner has checked before | Human does |
|---|---|---|
| **H1** iPhone, Safari with VoiceOver | TC6 step 3, TC8, TC9 | Scroll, reply in a thread with the real keyboard: field and "Reply" stay visible, one tap sends. Then VoiceOver: swipe over chips, open "x More", hear count, open or closed, each chip once |
| **H2** Android phone, Chrome | TC9 | Reply in a thread with the real keyboard, as H1 |
| **H3** Computer, Safari or Chrome | TC5 step 4, TC7 | Page, then item dialog: zoom 200 %, scroll, search a word far down with the browser's own search bar: match not behind the top |

## Left to tests and review

- R1.2: design fact table, review. R1.3: `web/src/item/flag-matrix.test.tsx`, QA checks that it is green.
- R7.1-R7.7: human's word in thread `th_b5ac744d3a`, before building.

## Changelog

- 2026-12-30: first draft.
- 2026-12-30: review: TC1 row p (agent waits longest), TC2 dependency after merge and item of another login.
- 2026-12-30: human's change: chip "Blocked by" without id, id is a link in its tooltip. TC1, TC2, TC8, preconditions.
- 2026-12-31: QA run 1, TC1 `fail:case`: row d expected "Review design" in "⋯", but a doc for the foreman raises no flag while a thread asks the human (R2.5, F7).
