---
status: approved
createdAt: 2026-12-30T09:27:39Z
updatedAt: 2026-12-30T14:32:43Z
approvedAt: 2026-12-30T14:32:43Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: A calm top section of the item page that stays in place

**Spec ID:** 2026-12-30-calm-item-top

## Introduction

Item it_d8bcb6dc79. Top of an item says same fact up to three times: chip, sentence, button. Change: each fact once, at most one main call to action, one rule for capital letters, top stays in place while content under tabs scrolls. Human approves a picture before anything is built.

Built on it_885cf49669 (`2026-12-29-quiet-items`, merged with #311). Its chips, reasons and "i" tooltips are covered here too.

## Terms

- **Top**: everything on item page or in item dialog from item id down to and including tabs.
- **Content**: everything under tabs.
- **Main call to action**: button with primary look.
- **Own fact**: something that no chip text or button of the top says.
- **Chip list**: section "All chips" of the item description (it_d8bcb6dc79).
- **Phone**: phone layout of today, narrower than 640 px. (`web/src/ui/media.ts:4`) All else is desktop.
- **Additional chips**: chips that do not fit in the row on a phone.

## Facts

Checked at `f18828ce5`, with #311.

**What the top shows**

- **F1.** Every flag reason, limit and start request becomes one sentence under title. Only reason explained by notice is left out. (`web/src/item/Header.tsx:560`, `web/src/item/Header.tsx:567`, `web/src/item/Header.tsx:630`)
- **F2.** Sentence texts: `flagReasonText`, dependency: `depSegs`. (`web/src/text/flags.ts:86`, `web/src/text/flags.ts:65`)
- **F3.** Two sentences are no flag reason: what a Draft still needs, and "The pull request is merged. The foreman cleans up and moves the item to Done." (`web/src/item/Header.tsx:635`, `web/src/text/flags.ts:20`)
- **F4.** Gap after item id in dependency sentence: hidden copy button keeps its space. (`web/src/ui/link.css:53`)
- **F5.** Chips: type, status, one per flag kind with age. Own chip text: "Agent stopped", "No agent" (red), "Merge conflict" (only with an agent assigned), "CI not read", "Merge refused" (grey). Other red reasons say "Needs attention". A late "Waiting on foreman" is red. "Waits until" and "Inactive for" come from `standing`. (`web/src/board/Card.tsx:77`, `web/src/board/Card.tsx:96`, `web/src/text/labels.ts:71`, `web/src/text/labels.ts:79`)
- **F6.** Primary buttons, each on its own condition, so several can show: "Review <doc>", "Approve merge", "Open thread", "Open System", "Start", "Request restart", "Choose agent", "Move to Planned". Others: "Move to…", "Edit", "Open PR", "Drop assignment", "Take back merge approval", "Override", "Restore sealed version". (`web/src/item/Header.tsx:433`, `web/src/item/Header.tsx:459`)
- **F7.** `humanActions` does not look at flag kind. A doc that waits for foreman makes "Review Design" a primary button. Since #311 such a doc raises no flag while a thread waits for human, so no button and no chip then. (`web/src/item/Header.tsx:84`, `crates/pernix-rules/src/flags.rs:109`)
- **F8.** An item holds one flag per kind. A reason that others do not handle beats one that they handle (`pr-conflict`, `ci-stalled`, `merge-refused`). Among equals the oldest wins. A waiting doc and a waiting thread are equals: IF both wait for human, top names only the older one. (`crates/pernix-model/src/flag.rs:85`, `crates/pernix-model/src/flag.rs:137`)
- **F9.** "Waiting on you" chip is a link only when its reason is a thread. (`web/src/ui/FlagChip.tsx:6`)
- **F10.** Notice and note about missing experts stand between header and tabs. Notice can hold several lines and own buttons, and can repeat a chip. (`web/src/item/ItemPage.tsx:201`, `web/src/item/Notice.tsx:105`)
- **F11.** Button texts mix two styles: "Open thread", "Request changes" beside "Review Design", "Move to Planned", "Open System", "Open History". (`web/src/item/Header.tsx:440`, `web/src/item/Notice.tsx:94`)

**What scrolls, and what depends on it**

- **F12.** Page: window scrolls, header and tabs with it. Only app bar (52 px) is sticky. (`web/src/shell/shell.css:30`)
- **F13.** Dialog: dialog body scrolls. Item id and close button stand outside it and stay. Board behind is locked. (`web/src/ui/ui.css:371`, `web/src/board/BoardPage.tsx:368`, `web/src/board/board.css:613`)
- **F14.** Reading position and Back: router saves and restores window scroll only. Position in dialog body is not saved. (`web/src/router.ts:54`, `web/src/router.ts:218`)
- **F15.** New path on the page scrolls window to top. Inside dialog the address changes in place, no scroll. (`web/src/router.ts:118`)
- **F16.** Links to doc part and note keys use `scrollIntoView`, which knows no fixed part. (`web/src/docs/DocsTab.tsx:55`, `web/src/annotate/AnnotateView.tsx:236`)
- **F17.** Thread link (`?thread=`) opens the thread in its tab. No scroll of its own. (`web/src/threads/ThreadList.tsx:34`)
- **F18.** Notice that changes height corrects window scroll. (`web/src/item/Notice.tsx:360`)
- **F19.** Note markers load by distance to window. Request bar of doc view is sticky at bottom. (`web/src/annotate/AnnotateView.tsx:139`, `web/src/annotate/annotate.css:213`)
- **F20.** Route change and dialog opening focus the title, which is in the top. Today keys then scroll window or dialog body. (`web/src/router.ts:230`, `web/src/board/BoardPage.tsx:364`)
- **F21.** Popups in dialog place themselves by scroll of dialog body. Text fields stop growing at its end. (`web/src/ui/onScreen.ts:42`, `web/src/ui/media.ts:49`)
- **F22.** Find in page, Page Down, Space, Home and End are the browser's own. No code of ours.

**What the chip list found**

- **F23.** No code raises `proposal` any more. It stays only so that old values parse. A Draft that waits for human's go has no flag. (`crates/pernix-model/src/flag.rs:39`)
- **F24.** Open doc decision raises no flag and no chip. Item view holds which docs (`standing.decisions`), the web does not show it. (`crates/pernix-rules/src/quiet.rs:470`, `web/src/api/Standing.ts`)
- **F25.** Spike report that waits for acceptance shows only as "Waiting on foreman", although human can accept it too. (`crates/pernix-rules/src/flags.rs:229`)
- **F26.** Tooltip opens by click, tap and keyboard focus on the "i". (`web/src/board/tips.ts:174`)

### Flag reasons

All 29 (`web/src/api/FlagReason.ts:10`), the last four came with it_885cf49669. "Own fact" is judged against chip texts of the chip list and buttons, not against tooltip or notice.

| Reason | Own fact? | What no chip or button says |
|---|---|---|
| `dependency` | Yes | Title of the other item, which step waits, or that it was abandoned and what to do |
| `capacity` | Yes | Count |
| `doc-approval`, human | No | Button names the doc. With QA skipped: no approval is needed |
| `doc-approval`, foreman | Yes | Which doc the foreman has to approve |
| `thread-turn` | No | |
| `merge-permission` | No | After a merge: that it is merged |
| `proposal` | No | Never raised (F23) |
| `agent-blocked` | Yes | Which agent, for what, in which terminal |
| `expert-waiting` | Yes | Which expert, in its terminal |
| `pr-verdict` | Yes | Foreman's step is the verdict |
| `round-cap` | Yes | That foreman decides, and whether limit still holds |
| `dag-cap` | Yes | Which tasks, that foreman decides |
| `qa-env` | Yes | QA environment is not ready |
| `spike-review` | Yes | Who can accept report, where, or why not yet (F25) |
| `start-requested` | Yes | Start is requested, foreman's turn |
| `dispatch-failed` | Yes | What happens next |
| `dispatch-lost` | Yes | What happens next |
| `terminal-gone` | Yes | Last sign of life, what stays |
| `no-heartbeat` | Yes | What happens next |
| `agent-unreachable` | Yes | Check terminal |
| `paused` | Part | Chip says paused. Who resumes, last pushed commit |
| `seal-mismatch` | Part | Chip says "Tampered". Files no longer match seal |
| `pr-conflict` | Yes | Agent has to resolve it, or no agent is assigned |
| `merge-refused` | No | |
| `ci-auth` | Yes | Test results are not read |
| `ci-stalled` | Part | Why, and that Pernix tries again |
| `agent-stopped` | Yes | When woken without result, or why never woken |
| `no-agent` | No | Pernix can not know whether a worker still runs |
| `asked` | Yes | Coordinator asked foreman, until when it waits |
| `close` | Yes | Foreman moves the item to Done |

States without a flag reason: "Inactive for 20m" (no own fact), "Waits until 15:00" (own fact: what it waits for), red "Waiting on foreman" (no own fact beyond its step), second red chip, open doc decision (own fact: which docs, that coordinator decides. No chip, F24).

## Goals

- **G1.** One look at the top answers: what is it, where does it stand, does it need me, what do I press.
- **G2.** Top says each fact once and loses none.
- **G3.** Tabs and everything above stay in place, and content still has room.
- **G4.** Human chose the look from pictures before the first line of code.

## Non-goals

- **NG1.** Board cards, content under tabs, wire, CLI, when a flag is raised. Item is about the top. Exceptions: button texts of whole item page (R3), and texts of the red chips on board cards. A red chip shows the same text on the board card and on the item page. Cards keep "Blocked" and "Waiting on foreman" where the chip list says so. No new chip for a Draft that waits for human or for an open doc decision (foreman, 2026-12-30).
- **NG2.** Words and meaning of labels from it_885cf49669, R10.1. Approved there.
- **NG3.** Saving reading position in dialog. Not there today (F14).
- **NG4.** Red reasons that the item view does not hold when they lose the one place per flag kind (F8): `dispatch-failed`, `dispatch-lost`, `no-heartbeat`, `ci-auth`, `ci-stalled`, `agent-unreachable`. Such a reason shows only while it holds that place, as today, and shows when the reason before it is solved. A new field in the item view is a different feature.

## Requirements

### Requirement 1: Each fact once, none lost

1. The top SHALL show no sentence that repeats what a chip or button of the top says. This includes notice, tooltips, and "A thread waits for your reply." beside "Waiting on you".
2. The design SHALL hold a table with every row of "Flag reasons", every state below it and both sentences of F3: where its own fact is shown afterwards, or that it has none.
3. A test SHALL fail when a flag reason has no place, or when its own fact is missing on the item page. `web/src/item/flag-matrix.test.tsx` is extended for this, no second matrix.
4. Every own fact SHALL be reachable by mouse, touch, keyboard and screen reader. Hover alone or colour alone is not enough.
5. WHEN a dependency is shown THEN its item id SHALL be readable without a visible gap in the text (F4), and the item SHALL stay reachable from it, as today.
6. WHILE several reasons hold at once THEN every own fact that the item view holds SHALL stay reachable. This includes all waiting docs and threads (R2.2) and the second red chip of it_885cf49669. Limit: NG4.
7. WHERE the chip list has no place for an own fact THEN the design SHALL show it in the content and name the place. Examples: open doc decision, QA skipped, limit that no longer holds.

### Requirement 2: At most one main call to action

1. The top SHALL show at most one main call to action, notice included, in every state of the item.
2. WHEN several things wait for human, also of one flag kind (F8), THEN the top SHALL show that more than one waits, and each SHALL be reachable from the top.
3. WHILE something waits for human THEN a step of the foreman SHALL not be the main call to action (F7).
4. WHEN nothing is to do for human THEN the top SHALL show no main call to action.
5. Every action of F6 SHALL stay reachable from the item page under the same conditions and rights as today.

### Requirement 3: One rule for capital letters

1. The design SHALL state one rule for button texts. The rule SHALL say how names are written: docs, statuses, tabs, pages.
2. Every button and link with button look on the item page SHALL follow it: top, notice, all tabs, dialogs and menus opened from there, page and board dialog.
3. The pair "Review Design" and "Open thread" SHALL not stay in two styles.
4. WHERE the same text shows outside the item page THEN it SHALL be the same there.

### Requirement 4: The top stays in place

1. WHEN human scrolls content, on page or in dialog, THEN the top SHALL not move, and only content SHALL scroll. Limits: R5.
2. Content SHALL never show through or above the top, in light and dark.
3. WHEN human changes tab THEN the top SHALL stay where it is, and new content SHALL start at its beginning.
4. WHEN a link leads to a thread, note or doc part THEN its start SHALL be visible, not behind the top (F16, F17).
5. WHEN human goes Back or Forward to an item page THEN reading position SHALL be the one he left, as today (F14).
6. WHEN find in page jumps to a match in content THEN the match SHALL be visible, not behind the top.
7. WHEN page or dialog has just opened THEN Page Down, Space, arrow keys, Home and End SHALL scroll content without a click first (F20).
8. WHEN focus moves by keyboard THEN the focused element SHALL be fully visible, or its start if it is taller than content area.
9. WHEN height of the top changes while human reads THEN the line he reads SHALL stay in place, as today for the notice (F18).
10. Doc view and its notes SHALL work as today: markers, note keys, selection, request bar at bottom (F19). Popups, menus and tooltips opened from top or content SHALL not be cut off (F21).

### Requirement 5: Room for the content

1. At rest and scrolled, content SHALL keep at least half of the available height in each of these sizes, with a title of 120 characters and most chips the item can hold:
   - phone 390 × 844
   - window 1280 × 600, page and dialog
   - 200 % zoom of 1280 × 800 (640 × 400 CSS px), page and dialog

   How to measure, in CSS px:
   - Available height, page: window height minus app bar (52 px). App bar does not count.
   - Available height, dialog: outer height of the dialog panel. Its head with item id and close button counts, it is part of the top. Scrim around the panel does not count.
   - Content height: from lower edge of tabs to lower edge of window (page) or panel (dialog).

   Reachable at 640 × 400: page 348 px available, 174 px for the top, tabs take about 44. Dialog panel 360 px, 180 px for the top, head takes 56 and tabs about 44, so about 80 stay for title and chips. More than that shrinks or scrolls (R5.2). (`web/src/shell/shell.css:40`, `web/src/ui/ui.css:342`, `web/src/ui/tabs.css:16`)
2. IF the whole top does not fit R5.1 THEN parts of it SHALL shrink or scroll as the design says. Tabs SHALL stay in place, and every fact and action SHALL stay reachable.
3. WHILE phone keyboard is open THEN the field in use, its caret line and its send or save button SHALL be reachable and not behind the top.
4. At 390 px and 320 px the page SHALL not scroll sideways. Touch targets of the top SHALL be 44 px on touch.

### Requirement 6: Accessibility

1. Heading, tabs, status messages and the names of chips SHALL reach a screen reader in the order they show.
2. Text and control edges SHALL meet WCAG 2.2 AA contrast in light and dark. Existing axe checks SHALL pass on page and dialog.
3. IF the top moves or shrinks with motion THEN reduced motion SHALL switch the motion off.

### Requirement 7: Human approves the look first

1. Before design approval, human SHALL get at least three clearly different proposals in the item's thread, as rendered pictures, each with its trade-offs in one or two lines, and a recommendation.
2. Each proposal SHALL show these cases:
   - nothing waits
   - one thing waits
   - the case of the screenshot: thread, design, dependency
   - red failure
   - Draft with something missing
   - merge to approve
   - Done item
3. Pictures SHALL cover wide window, item dialog over board and phone at 390 px, each light and dark, a long title and scrolled content. Not every case in every view: each view and theme shows at least the screenshot case.
4. The recommended proposal SHALL also show it_885cf49669 states: "Agent stopped", "Waits until 15:00" with "i" closed and open, "Blocked" beside "Inactive for 20m".
5. No design approval and no implementation task SHALL start before human approved one proposal in the thread.

   Chosen on 2026-12-30: "A for Desktop", "Mixture of A & C for Mobile", "Chips look the same in both." Full words: item description, "What the human chose".
6. Before design approval and building, human SHALL also see these pictures in the thread:
   - phone, light and dark, each with 1, 2 and 4 or more chips after type and status
   - phone, open popup of "x More"
   - phone, open tooltip of a chip in the row, and of a chip in the popup
   - desktop top with the final chips
7. IF human changes a chip or tooltip after these pictures THEN the chip list in the item description SHALL be corrected first. R8.1 then binds to the new text.

### Requirement 8: Chips as in the chip list

1. Each chip of the top SHALL show under the condition, with the text, colour, place in the order and tooltip of the chip list. Board cards SHALL follow its "Where" column and its notes for cards.
2. A chip SHALL have an "i" only when its tooltip says something that neither the chip nor a button says. WHEN such a button comes or goes THEN the "i" SHALL follow, as the chip list says.
3. On desktop all chips SHALL be in the top, without "x More".

### Requirement 9: Chips on a phone

1. Chips SHALL have same look, text, colour and tooltip as on desktop.
2. Chips SHALL stand in one row, in the order of the chip list. The row SHALL not wrap and not scroll sideways, and no chip SHALL be cut.
3. IF not all chips fit THEN those last in the order SHALL be left out of the row, and "x More" with a small arrow down SHALL stand at its end. x is the number of additional chips, for example "2 More". "More" has a capital letter: human's word, exception to R3.
4. WHEN all chips fit without "x More" THEN it SHALL not show.
5. WHEN human presses "x More" THEN a popup SHALL show only the additional chips, all of them, in the same order. Pressing again, a tap outside or Escape SHALL close it.
6. WHEN human taps the "i" of a chip, in the row or in the popup, THEN its tooltip SHALL open, whole on screen. In the popup, the popup SHALL stay open. Links in chips SHALL work in both places.
7. By keyboard "x More", every "i" and every link SHALL be reachable in row and popup. Escape SHALL close the tooltip first, then the popup. WHEN the popup closes by Escape or by "x More" THEN focus SHALL be on "x More".
8. A screen reader SHALL hear that "x More" opens more chips, how many, and whether it is open. Each chip SHALL be read once: in the row or in the popup. Tooltip text SHALL be read in both places.
9. WHEN a chip comes, goes or changes its width, or the screen turns, THEN row, x and open popup SHALL show the new state without a reload. IF no additional chip is left THEN popup and "x More" SHALL go away. IF the focused element goes away THEN focus SHALL move to "x More", or to the title when that is gone too.

## Design decisions

Not open questions. Human's choice (R7.5) decided what is marked. The design decides the rest, human approves with the pictures of R7.6.

- **D1.** Look and layout of the top, place of the project link and of secondary actions. **Decided:** A on desktop, R9 on phone. Project link in Details, "Move to…" and "Edit" in the menu with three dots.
- **D2.** Which action is the main one when several wait, and how the others are reached. **Decided:** main button shows the number and opens the list. **Open:** which is first.
- **D3.** Where each own fact goes: chip, "i" tooltip, one line, notice or content. **Decided:** chip and "i" as in the chip list, no sentences. **Open:** place in the content (R1.7).
- **D4.** Whether notice and missing-experts note stay in the top or move under tabs. **Decided:** notice moves under tabs. **Open:** missing-experts note.
- **D5.** What shrinks or scrolls on phone, low window, 200 % zoom and open keyboard. **Decided:** phone R9, low desktop window as in picture 8: title cut with "…", chips in one row that moves sideways. **Open:** open keyboard, and what gives way at 390 and 320 px when type, status, the most urgent chip and "x More" do not fit in one row.
- **D6.** Which rule for capital letters (R3). **Decided:** capital only for the first word and for names of statuses. "x More" is the exception.

## Constraints

- Web only. No fact found needs a daemon or CLI change. F8: the design checks that the item view already holds all waiting docs and threads.
- it_885cf49669 is merged. Its "i" icon and tooltip are reused, no second component. Its step sentences that stay (its design, C7, "No repeated fact") are replaced by R1 here.
- UI text names no internal state (project ruling).
- No test depends on time, sleeps or fixed timeouts. No more tests than needed: extend existing ones first (project ruling).
- Find in page, phone keyboard and real zoom may need a check by hand. Test cases say which.
- Item sections "Rules for this repo" and "Load" bind every task.

## Changelog

- 2026-12-30: first draft.
- 2026-12-30: review: F8 names the real order of flags, R5.1 says what half is measured against.
- 2026-12-30: foreman's decision: R1.6 covers every own fact that the item view holds, NG4 names the red reasons it does not hold. `qa-env`, one of the seven the foreman named, is left out: it is a "Waiting on foreman" reason, not red, and the item view holds its fact (`qa.runs`), so R1.6 covers it. Foreman's ruling: NG1 lets red chip texts change on board cards too, so that one fault has one name.
- 2026-12-30: human chose A for desktop, mixture of A and C for phone: new R1.7, R7.6, R7.7, R8, R9, F23 to F26. Chip list in the item description binds. D1 to D6 marked. Facts, reasons and line numbers brought to #311.
