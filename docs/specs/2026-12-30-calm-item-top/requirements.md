---
status: approved
createdAt: 2026-12-30T09:27:39Z
updatedAt: 2026-12-30T09:47:01Z
approvedAt: 2026-12-30T09:47:01Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: A calm top section of the item page that stays in place

**Spec ID:** 2026-12-30-calm-item-top

## Introduction

Item it_d8bcb6dc79. Top of an item says same fact up to three times: chip, sentence, button. Change: each fact once, at most one main call to action, one rule for capital letters, top stays in place while content under tabs scrolls. Human approves a picture before anything is built.

Built after it_885cf49669 (`2026-12-29-quiet-items`). Its new chips, reasons and "i" tooltips are covered here too.

## Terms

- **Top**: everything on item page or in item dialog from item id down to and including tabs.
- **Content**: everything under tabs.
- **Main call to action**: button with primary look.
- **Own fact**: something that no chip or button of the top says.

## Facts

Checked at `aef9a6a56`.

**What the top shows**

- **F1.** Every flag reason, limit and start request becomes one sentence under title. Only reason explained by notice is left out. (`web/src/item/Header.tsx:512`, `web/src/item/Header.tsx:523`, `web/src/item/Header.tsx:532`)
- **F2.** Sentence texts: `flagReasonText`, dependency: `depSegs`. (`web/src/text/flags.ts:86`, `web/src/text/flags.ts:65`)
- **F3.** Two sentences are no flag reason: what a Draft still needs, and "The pull request is merged. The foreman cleans up and moves the item to Done." (`web/src/item/Header.tsx:588`, `web/src/text/flags.ts:20`)
- **F4.** Gap after item id in dependency sentence: hidden copy button keeps its space. (`web/src/ui/link.css:53`)
- **F5.** Chips: type, status, one per flag kind with age. Three red reasons have own chip text: "Merge conflict" (only with an agent assigned), "CI not read", "Merge refused". (`web/src/board/Card.tsx:73`, `web/src/text/labels.ts:70`)
- **F6.** Primary buttons, each on its own condition, so several can show: "Review <doc>", "Approve merge", "Open thread", "Open System", "Start", "Request restart", "Choose agent", "Move to Planned". Others: "Move to…", "Edit", "Open PR", "Drop assignment", "Take back merge approval", "Override", "Restore sealed version". (`web/src/item/Header.tsx:417`, `web/src/item/Header.tsx:445`, `web/src/item/Header.tsx:483`)
- **F7.** `humanActions` does not look at flag kind. In the screenshot only the thread waits for human. Design waits for foreman, yet "Review Design" is a primary button. (`web/src/item/Header.tsx:82`)
- **F8.** An item holds one flag per kind. A reason that others do not handle beats one that they handle (`pr-conflict`, `ci-stalled`, `merge-refused`). Among equals the oldest wins. A waiting doc and a waiting thread are equals: IF both wait for human, top names only the older one. (`crates/pernix-model/src/flag.rs:72`, `crates/pernix-model/src/flag.rs:120`)
- **F9.** "Waiting on you" chip is a link only when its reason is a thread. (`web/src/ui/FlagChip.tsx:5`)
- **F10.** Notice and note about missing experts stand between header and tabs. Notice can hold several lines and own buttons, and can repeat a chip. (`web/src/item/ItemPage.tsx:201`, `web/src/item/Notice.tsx:105`)
- **F11.** Button texts mix two styles: "Open thread", "Request changes" beside "Review Design", "Move to Planned", "Open System", "Open History". (`web/src/item/Header.tsx:417`, `web/src/item/Notice.tsx:94`)

**What scrolls, and what depends on it**

- **F12.** Page: window scrolls, header and tabs with it. Only app bar (52 px) is sticky. (`web/src/shell/shell.css:30`)
- **F13.** Dialog: dialog body scrolls. Item id and close button stand outside it and stay. Board behind is locked. (`web/src/ui/ui.css:371`, `web/src/board/BoardPage.tsx:368`, `web/src/board/board.css:613`)
- **F14.** Reading position and Back: router saves and restores window scroll only. Position in dialog body is not saved. (`web/src/router.ts:54`, `web/src/router.ts:218`)
- **F15.** New path on the page scrolls window to top. Inside dialog the address changes in place, no scroll. (`web/src/router.ts:118`)
- **F16.** Links to doc part and note keys use `scrollIntoView`, which knows no fixed part. (`web/src/docs/DocsTab.tsx:55`, `web/src/annotate/AnnotateView.tsx:236`)
- **F17.** Thread link (`?thread=`) opens the thread in its tab. No scroll of its own. (`web/src/threads/ThreadList.tsx:34`)
- **F18.** Notice that changes height corrects window scroll. (`web/src/item/Notice.tsx:359`)
- **F19.** Note markers load by distance to window. Request bar of doc view is sticky at bottom. (`web/src/annotate/AnnotateView.tsx:139`, `web/src/annotate/annotate.css:213`)
- **F20.** Route change and dialog opening focus the title, which is in the top. Today keys then scroll window or dialog body. (`web/src/router.ts:230`, `web/src/board/BoardPage.tsx:364`)
- **F21.** Popups in dialog place themselves by scroll of dialog body. Text fields stop growing at its end. (`web/src/ui/onScreen.ts:42`, `web/src/ui/media.ts:49`)
- **F22.** Find in page, Page Down, Space, Home and End are the browser's own. No code of ours.

### Flag reasons

All 25 of today (`web/src/api/FlagReason.ts:9`) and the new ones of it_885cf49669 (its design, C6 and C7). "Own fact" is judged against chips and buttons, not against notice.

| Reason | Own fact? | What no chip or button says |
|---|---|---|
| `dependency` | Yes | Which item, which step waits, or that it was abandoned and what to do |
| `capacity` | Yes | Limit is reached, with count |
| `doc-approval`, human | No | Button names the doc. With QA skipped: no approval is needed |
| `doc-approval`, foreman | Yes | Which doc the foreman has to approve |
| `thread-turn` | No | |
| `merge-permission` | No | After a merge: that it is merged |
| `proposal` | Part | Draft waits for human's go. "Move to Planned" says it only when it shows |
| `agent-blocked` | Yes | Which agent, for what, in which terminal |
| `expert-waiting` | Yes | Which expert, in its terminal |
| `pr-verdict` | Yes | Foreman's step is the verdict |
| `round-cap` | Yes | Which stage, and whether limit still holds |
| `dag-cap` | Yes | Which DAG tasks |
| `qa-env` | Yes | QA environment is not ready |
| `spike-review` | Yes | Who can accept report, where, or why not yet |
| `start-requested` | Yes | Start is requested, foreman's turn |
| `dispatch-failed` | Yes | Run failed, what happens next |
| `dispatch-lost` | Yes | Run was lost, what happens next |
| `terminal-gone` | Yes | Terminal is gone, since when, what stays |
| `no-heartbeat` | Yes | No sign of life since start, what happens next |
| `agent-unreachable` | Yes | Messages do not arrive, check terminal |
| `paused` | Part | Chip says paused. Who resumes, last pushed commit |
| `seal-mismatch` | Part | Chip says "Tampered". Files no longer match seal |
| `pr-conflict` | Part | Agent has to resolve it. Without an agent the chip does not name the conflict |
| `merge-refused` | Part | Chip says it. GitHub is the one that refused |
| `ci-auth` | Yes | GitHub sign-in fails, CI is not read |
| `ci-stalled` | Part | Chip says "CI not read". Why, and that Pernix tries again |
| New: `agent-stopped` | Yes | When woken without result, or why never woken ("i") |
| New: `no-agent` | Part | A worker still runs ("i"), only when it does |
| New: `asked` | Yes | Coordinator asked foreman, until when it waits ("i") |
| New: `close` | Yes | Merged, or Spike report accepted, foreman closes the item |

New states without a flag reason: "Inactive for 20m" (no own fact), "Waits until 15:00" (own fact: explanation, "i"), red "Waiting on foreman" (no own fact beyond its step), second red chip, open doc decision (own fact: which docs, who decides).

## Goals

- **G1.** One look at the top answers: what is it, where does it stand, does it need me, what do I press.
- **G2.** Top says each fact once and loses none.
- **G3.** Tabs and everything above stay in place, and content still has room.
- **G4.** Human chose the look from pictures before the first line of code.

## Non-goals

- **NG1.** Board cards, content under tabs, wire, CLI, when a flag is raised. Item is about the top. Exceptions: button texts of whole item page (R3), and texts of the red chips on board cards. A red chip shows the same text on the board card and on the item page.
- **NG2.** Words and meaning of labels from it_885cf49669, R10.1. Approved there.
- **NG3.** Saving reading position in dialog. Not there today (F14).
- **NG4.** Red reasons that the item view does not hold when they lose the one place per flag kind (F8): `dispatch-failed`, `dispatch-lost`, `no-heartbeat`, `ci-auth`, `ci-stalled`, `agent-unreachable`. Such a reason shows only while it holds that place, as today, and shows when the reason before it is solved. A new field in the item view is a different feature.

## Requirements

### Requirement 1: Each fact once, none lost

1. The top SHALL show no sentence that repeats what a chip or button of the top says. This includes notice, tooltips, and "A thread waits for your reply." beside "Waiting on you".
2. The design SHALL hold a table with every row of "Flag reasons", every new state below it and both sentences of F3: where its own fact is shown afterwards, or that it has none.
3. A test SHALL fail when a flag reason has no place, or when its own fact is missing on the item page. `web/src/item/flag-matrix.test.tsx` is extended for this, no second matrix.
4. Every own fact SHALL be reachable by mouse, touch, keyboard and screen reader. Hover alone or colour alone is not enough.
5. WHEN a dependency is shown THEN its item id SHALL be readable without a visible gap in the text (F4), and the item SHALL stay reachable from it, as today.
6. WHILE several reasons hold at once THEN every own fact that the item view holds SHALL stay reachable. This includes all waiting docs and threads (R2.2) and the second red chip of it_885cf49669. Limit: NG4.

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

## Design decisions

Not open questions. The design decides them, human approves with the picture.

- **D1.** Look and layout of the top, place of the project link and of secondary actions.
- **D2.** Which action is the main one when several wait, and how the others are reached.
- **D3.** Where each own fact goes: chip, "i" tooltip, one line, notice or content.
- **D4.** Whether notice and missing-experts note stay in the top or move under tabs.
- **D5.** What shrinks or scrolls on phone, low window, 200 % zoom and open keyboard.
- **D6.** Which rule for capital letters (R3).

## Constraints

- Web only. No fact found needs a daemon or CLI change. F8: the design checks that the item view already holds all waiting docs and threads.
- Implementation waits for it_885cf49669. Its "i" icon and tooltip are reused, no second component. Its step sentences that stay (its design, C7, "No repeated fact") are replaced by R1 here.
- UI text names no internal state (project ruling).
- No test depends on time, sleeps or fixed timeouts. No more tests than needed: extend existing ones first (project ruling).
- Find in page, phone keyboard and real zoom may need a check by hand. Test cases say which.
- Item sections "Rules for this repo" and "Load" bind every task.

## Changelog

- 2026-12-30: first draft.
- 2026-12-30: review: F8 names the real order of flags, R5.1 says what half is measured against.
- 2026-12-30: foreman's decision: R1.6 covers every own fact that the item view holds, NG4 names the red reasons it does not hold. `qa-env`, one of the seven the foreman named, is left out: it is a "Waiting on foreman" reason, not red, and the item view holds its fact (`qa.runs`), so R1.6 covers it. Foreman's ruling: NG1 lets red chip texts change on board cards too, so that one fault has one name.
