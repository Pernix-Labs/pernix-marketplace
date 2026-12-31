# Closeout: calm-item-top

The approved documents stay as they are. Where they differ from the code, this file says what the code does. Pictures and heights: task 8, checked at `37360cfc6` with the built page and the fake server, headless Chromium.

## Heights (R5.1)

Title of 120 characters, type, status and seven chips. CSS px. Every number is the same at rest and scrolled by 700 px, in light and dark. No size scrolls sideways.

| Size | Top | Limit | Content | Available | Top in the design |
|---|---|---|---|---|---|
| Phone 390 × 844 | 201 | 396 | 591 | 792 | 201 |
| 1280 × 600 page | 174 | 274 | 374 | 548 | 154 |
| 1280 × 600 dialog | 207 | 270 | 333 | 540 | 199 |
| 640 × 400 page | 144 | 174 | 204 | 348 | 128 |
| 640 × 400 dialog | 177 | 180 | 183 | 360 | 173 |
| Phone 320 × 700 | 201 | 324 (no limit in R5.1) | 447 | 648 | 201 |

- Every size keeps at least half of its height for the content.
- The dialog at 640 × 400 has 3 px left, not 7 px as in the design. More height there breaks R5.1.
- Four tops are 4 to 20 px higher than in the design. The reason was not traced. At 1280 × 600 the last chip, "Waits until", stands in a second row.

## Differences from pictures 09 to 12

- "Blocked by" has no item id. The id is a link in the tooltip. Pictures 09 to 11 show the old chip, picture 12 and the chip list the new one.
- When two things wait, the main button has a second part "2" with an arrow. It opens the list of both. The pictures show only "Open thread". Design C5 asks for the number.
- On a phone without a main button, "⋯" stands to the right of the title. Picture 12 shows it on a line of its own. Design C2 asks for the place beside the title.
- The tooltip of "Blocked by" opens below the chip. Picture 11 shows it above, over the app bar. Design C4 and picture 12 have it below.
- The age in a chip of the item top has more contrast: darker in light, lighter in dark.
- On a phone the chips and the title stand about 4 to 5 px lower than in the pictures, and the main button stands about 4 px higher. The gap between title and button is about 10 px, not 18 px as in picture 09. The tabs end at the same height.
- On the item page on a computer the chips and the title stand about 10 px lower than in pictures 11 and 12. Middle of the chip row, from the top of the window: 78 px in picture 11, 90 px in the built page. The dialog matches picture 11 (75 px from the panel edge). This probably explains part of the higher tops in the heights table. The cause was not traced.
- Not in these pictures: a pending start request and each limit have their own notice under the tabs.
- Not in these pictures: a Done item shows "New follow-up" as a secondary button and no "⋯". On a phone the button has the full width.
- Only test data: number at "Needs you", number of reports, state of the docs, headings in the description. The title fits in one line at 1440 px, the pictures have a narrower window.

## Before and after

Same data on both: a Spec in Specifying. A thread and the design wait for the human. Another item blocks this one. Before is `24e59905b`.

Steps:

1. Open the item page at 1440 × 900.
2. Read everything from the item id down to the tabs.
3. Scroll the content.

| | Before | After |
|---|---|---|
| Chips | Spec, Specifying, Waiting on you 2h, Blocked 2h | Spec, Specifying, Waiting on you 2h, Blocked by 2h with "i" |
| Sentences | "A thread waits for your reply." "In Progress waits until it_4c1a90be27 is Done.", with a visible gap after the id | None. Tooltip of "Blocked by": "it_4c1a90be27: Shared column picker. In Progress waits until it is Done." |
| Buttons | Open thread, Move to…, Edit | Open thread with "2", "⋯" |
| Project link | In the top | In Details |
| Design that waits | Only the "D" beside "Docs" shows it | In the list behind "2" |
| Scroll | Top and tabs scroll away | Top and tabs stay in place |

The screenshot of the human also had "Design waits for approval.", "Review Design" and "Waiting on foreman". Those came from a flag for the foreman. This test data has no such flag.

## Where the code differs from the approved documents

- Design C1 puts the top 52 px plus the safe area below the edge of the window. The code uses the measured height of the app bar, so the top also follows the offline banner.
- Design C1 names two scrollers, the window and the dialog body. A dialog on a phone has a third one, the body of the sheet.
- The dialogs that the top opens are children of the item, not of the top. So they lie over the app bar.
- Each limit and the start request have their own notice, also beside an urgent one.
- The item page grew more than the estimate of 3.5 to 4.5 KB gzip. Measured after the merge of `main` with #314: `src/item/ItemPage.tsx` 38106 B (+5871), `src/item/edit.tsx` 50860 B (+5916), entry 60592 B (+382). Of that the merge brought +174, +233 and -8 B. The foreman allowed up to 6.5 KB for the first two and 0.3 KB for the entry, later 0.4 KB: at most 60620 B.
- Step 2 of TC3 in `test-cases.md` must run on a Task. A Spec with QA skipped hides its test cases.

## PR body

### What was wrong

The top of the item page printed one paragraph under the title for each reason why the item waits or is blocked. Several primary buttons could stand side by side. The top scrolled away with the page, so the status and the actions were out of sight while reading.

### How to see it

Take a Spec in Specifying with a thread and a design that wait for you, and with another item that blocks it. "Before" is commit `24e59905b`.

1. Open the item page at 1440 × 900.
2. Read everything from the item id down to the tabs.
3. Scroll the content.

| | Before | After |
|---|---|---|
| Chips | Spec, Specifying, Waiting on you 2h, Blocked 2h | Spec, Specifying, Waiting on you 2h, Blocked by 2h with an "i" |
| Sentences under the title | "A thread waits for your reply." and "In Progress waits until it_4c1a90be27 is Done." | None. The "i" of "Blocked by" says "it_4c1a90be27: Shared column picker. In Progress waits until it is Done." The id is a link. |
| Buttons | Open thread, Move to…, Edit | Open thread, with a "2" that opens the list of both waiting things, and "⋯" |
| Design that waits | Only the "D" beside the Docs tab shows it | In the list behind the "2" |
| Project link | In the top | In Details |
| Scroll | Top and tabs scroll away | Top and tabs stay in place |

### Cause

Lines of `web/src/item/Header.tsx` on `24e59905b`:

- `:560` to `:577` collect one sentence per reason in `waits`. `:630` to `:635` print each as an own paragraph.
- `:433` to `:458` build `resolving`: one primary button for each doc, merge, thread and system problem that waits. `:460` puts all of them into the header.

### The change

- The top has no sentences any more. Chips say why the item waits or is blocked. A chip has an "i" with a tooltip only when there is more to say.
- A red chip for a failure names it, for example "Run failed" instead of "Needs attention". This also changes the cards on the board.
- One main button: the oldest waiting thing that has an action in Pernix, else the next step, if there is one. An agent that waits in its terminal has no action in Pernix. When two or more things wait, a button with their number opens the list of all.
- The other actions are in the "⋯" menu. Only "New follow-up" on a Done item has its own button.
- The top and the tabs stay in place while the content scrolls. On the item page they stand directly under the app bar and move down when the offline banner makes it higher. On a touch device the top scrolls with the page while someone types in the content.
- Dialogs, menus and lists that open from the top lie over the app bar. The tooltip of "Blocked by" opens below its chip.
- On a phone the chips stand in one row. Those that do not fit are behind "x More".
- The notice under the tabs no longer repeats most chips. It stays where it adds a fact or an action, for example for a tampered item, a gone terminal, a waiting agent, a review, QA or task limit and a pending start request. Each of these limits and the start request have their own notice.
- The age in most chips of the top has more contrast. In "Waiting on you" it is unchanged.
- Every tab is at least 44 px wide on a phone. The Windows run found "Docs" at 41 px with the narrower font there. The touch areas and the room for "x More" no longer depend on the font.
- On a phone, the item id in the head of the dialog and the copy button beside the id have a touch area of 44 px. They look the same as before.
- In the item dialog on a phone, a tap hits the "i" of a chip, the link chip and "x More" on 44 px. Before, the sheet cut their areas off at 36 px. In the list of waiting things, the link to a terminal and its copy button have 44 px too, before 20 and 24. Nothing looks different.
- A title that is cut takes taps on 46 px, closed, and on its whole length, open. The areas of the chips lie over its first pixels, so its own area goes on 6 px below it, in the free gap. In low windows see Known limits.
- Back returns to the line the reader left, also on a phone when panels above it load late. The page holds the place until its late parts are loaded or have failed, 5 seconds at most. A key, click, touch or scroll of the reader ends the hold at once. If the page is now shorter, the reader stands at the nearest place that still exists.
- Back also holds the place when the code of a page loads late. The page then took over the focus from its skeleton and jumped to its heading. Changed on the item page, "Needs you", the project list, a project, System, Settings and the form. The heading still gets the focus. No page with this call is left out: all seven lost the place in the test.
- With Shift+Tab, a text taller than the content shows its start under the tabs.
- Some button texts lost a capital letter, for example "Review design" and "Open system".

### Heights

Rule: the content keeps at least half of the visible height. Measured with a title of 120 characters and nine chips, in CSS px. The numbers are the same at rest and scrolled by 700 px, in light and dark.

| Window | Visible height | Top with tabs | Left for the content | Half |
|---|---|---|---|---|
| Phone 390 × 844 | 792 | 201 | 591 | 396 |
| Phone 320 × 700 | 648 | 201 | 447 | 324 |
| 1280 × 600, page | 548 | 174 | 374 | 274 |
| 1280 × 600, dialog | 540 | 207 | 333 | 270 |
| 640 × 400, page | 348 | 144 | 204 | 174 |
| 640 × 400, dialog | 360 | 177 | 183 | 180 |

No size scrolls sideways.

### Tests that were red before

Each was seen red on the code before its part of the change, by the agent that wrote it. Reviewers repeated part of these runs.

| Test file | What it shows |
|---|---|
| `web/e2e/item-top.spec.ts` | The top stays in place while the content scrolls. On a phone, the number in "x More" is the number of chips in the popup, and no chip is cut. |
| `web/e2e/item-top.spec.ts` | On a phone, page and dialog, the touch areas of the id link and the copy button are 44 px and do not lie over each other, Back or Close. |
| `web/e2e/item-top.spec.ts` | On a phone, page and dialog, at rest and scrolled, a tap hits every target of the top and of its popups on at least 44 px, a cut title too, closed and open. Measured in whole and in half pixels by what a tap hits, no longer by the size of `::after`. Red before for the chips, the id link and the copy button in the dialog, and for the cut title and the terminal links in the list on both. |
| `web/src/item/flag-matrix.test.tsx` | The header has no sentence for any reason or state, and at most one primary button. |
| `web/src/item/item.test.tsx` | A failed GitHub sign-in alone shows no notice, because its chip says it. A review limit together with a task limit shows two notices. |
| `web/e2e/nav.spec.ts` | On a phone, Back returns to the same line when "Spec docs", "Attachments" or "Experts" loads late above it. |
| `web/e2e/nav.spec.ts` | After Back to a page that is now shorter, a notice above or text at the end no longer moves the line. |
| `web/e2e/nav.spec.ts` | Back holds the place when a part above grows and one below shrinks in the same frame. |
| `web/e2e/nav.spec.ts` | Back holds the place on a page that is still short when the address bar of a phone is hidden from the start, and when it hides meanwhile. The bar is simulated. The code of the page now always loads after the page is long enough to scroll, as in the red run on Windows. |
| `web/e2e/nav.spec.ts` | On seven pages, Back holds the place when the code of the page loads late, and the heading has the focus. |
| `web/e2e/assign.spec.ts` | Limits show below a more urgent notice, with a gap. A pending start request has an own notice beside them. |

Two older tests read texts that are gone and were adapted. Each was then shown to fail on a deliberate fault:

- `web/e2e/copy.spec.ts`, an id in a sentence stands on the baseline of the words around it, now uses the notice of a replaced item.
- `web/e2e/needs.spec.ts`, an expert that waits in its terminal, now reads the chip "Waiting on you" and its tooltip.

`web/e2e/item.spec.ts` now also checks that a Draft without an agent has no "Move to Planned" in the "⋯" menu. With that entry added on purpose, the check fails.

### Sizes

Gzip, in bytes. "Now" is after the merge of `main` with #314 (`b80f523e5`). "By the merge" is the part of the growth that came with #314 and not from this item.

| Part | Before | Now | Growth | By the merge |
|---|---|---|---|---|
| `src/item/ItemPage.tsx` | 32235 | 38106 | +5871 | +174 |
| `src/item/edit.tsx`, includes the item page | 44944 | 50860 | +5916 | +233 |
| Entry | 60210 | 60592 | +382 | -8 |

`src/system/Experts.tsx` (35530) and `src/system/ExpertForm.tsx` (47711) and their lines in `web/scripts/size-limits.mjs` (35434 and 47516) come from #314. This item does not change these two files.

`web/scripts/size-limits.mjs` changes in three lines: the limit of `ItemPage.tsx`, the limit of `edit.tsx`, and `src/shell/HeaderSlot.tsx`, which leaves `ENTRY_MODULES` because the file is gone. The lines say 37286 and 49977, the sizes before the review. The growth since then, with the merge, is 820 and 883 B, inside the slack of 1024 B of the size check. The limit of the entry stays 60210, its growth of 0.4 KB is allowed by the foreman and inside the slack too.

### Gates

After the merge of `main` with #314 (`b80f523e5`):

- Typecheck: exit 0.
- Lint: exit 0, 8 warnings and 2 infos. The head before the merge had 5 warnings and 2 infos, `main` with #314 has 6 and 3.
- Unit tests: 130 files, 4738 tests passed. The head before the merge had 129 files and the same number of tests: #314 adds one file and removes as many tests as it adds.
- Build with size check: exit 0.
- Playwright: `item-top` 266 passed, 4 skipped. `nav` 57 passed, 21 skipped. `experts` 154 passed. `ai-help` 20 passed. All four on desktop and phone. `item-experts` 11 passed, on desktop only, because `web/playwright.config.ts` does not select it for the phone. 0 failed. `experts` and `ai-help` test the pages of #314, not of this item.
- The other Playwright files were not run after the merge. They are left to CI.

Before the merge, not repeated after it:

- Full Playwright run, desktop and phone: 2212 passed, 281 skipped, 0 failed. It was made before the last CSS change, the areas of the cut title and of the id and copy button in the dialog. After it, on the last code before the merge: `item-top`, `item`, `copy`, `copy-popup`, `tabs-fit`, `nav`, `board`, `board-height`, `item-move-lazy`, `item-experts` and `nested`, desktop and phone: 535 passed, 39 skipped, 0 failed.
- The runs below with other fonts, the 10 repeats and the slow CPU were made before the last code changes: a few lines in `web/src/router.ts` for a hidden address bar, the touch areas at the id, the touch areas of the chips and the waiting list, and the focus after a skeleton. After the first: `nav.spec.ts` and the 24 positions at normal speed, with and without scroll anchoring. After the second: the tests of the 44 px touch areas with Arial Narrow and Verdana. After the third: a hit test of every target at 390 and 320 px in the own font, Arial Narrow and Verdana. After the fourth: the changed tests of `nav.spec.ts` at normal speed. After the last CSS change: the hit test of every target again, in whole and half pixels, all at least 44 × 44 at 390 and 320 × 844.
- `item-top.spec.ts` also with a narrower font (Arial Narrow) and a wider one (Verdana), `nav.spec.ts` with the narrower one, on a Mac: all passed. The fonts of the CI runners were not tested there.
- Back at 24 even positions on each of two items: 48 of 48 exact on a phone, 48 of 48 on a desktop. The same with a CPU slowed down 6 times, and without scroll anchoring.
- `nav.spec.ts` and `item-top.spec.ts` 10 times each, at normal speed and with a CPU slowed down 6 times: all passed.

### Known limits

R5.4 asks for 44 px for each touch target of the top. Two cases stay below it:

- A closed cut title in a window up to 640 px high, on touch. It has one line there, as in the approved design, so that the content keeps its room. A tap hits it on 24 px at 320 × 568 and 390 × 640, on 28 px at 844 × 390, page and dialog. The full title can still be opened there.
- From 640 px width on, a touch device gets the desktop layout with its sizes, as in the approved design. Measured at 844 × 390, heights a tap hits: main button, number, "New follow-up", "⋯", Back and Close 28 px, entries of the "⋯" menu 32, tabs 40 (the narrowest 35 wide), doc marks 24, copy button at the id 24, id link in the dialog 17, link chip 18, "i" 44 on the page and 39 in the dialog. A build of `main` before #314, measured at the same size, has the same heights for buttons, Back, Close, tabs, doc marks, copy button and id link. The number, the "⋯" menu and the link chip of the top were not measured there. Touch from 640 px width on becomes an item of its own for the whole app.

### Not verified

- The copy button is still 24 × 24 px on touch outside the top, for example on cards and in Details. This change does not touch them.
- Back within a few milliseconds after a reload, before the app has set the tab title: the heading then does not get the focus. Seen in a test run, not changed here.
- Real iPhone with Safari and VoiceOver: scroll, chips, "x More", the link in a tooltip, reply in a thread with the real keyboard.
- Real Android phone with Chrome: reply in a thread with the real keyboard.
- Real iPhone with Safari and real Android phone with Chrome: Back with the address bar hidden. Tested only with a simulated bar.
- Back on a page that was already zoomed with two fingers before Back. Only thought through, not tested.
- Back while the keyboard of a phone is open. Only thought through, not tested.
- Back while the reader drags a real scrollbar. Tested only as a scroll without an input event.
- Computer: real zoom of 200 %, and the browser's own search for a word far down in the page.

A human checks these after the merge, on the released version.
