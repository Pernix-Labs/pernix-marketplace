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
- The item page grew more than the estimate of 3.5 to 4.5 KB gzip. Measured: `src/item/ItemPage.tsx` 37286 B (+5051), `src/item/edit.tsx` 49977 B (+5033), entry 60339 B (+129). The foreman allowed up to 6.5 KB for the first two and 0.3 KB for the entry.
- Step 2 of TC3 in `test-cases.md` must run on a Task. A Spec with QA skipped hides its test cases.

## PR body

### What was wrong

The item page had two rows of text under the title. Each reason of the item had its own sentence, and several primary buttons stood in the header. The top scrolled away with the page, so the status and the actions were lost while reading.

### Screenshot case, before and after

The case and the steps are in "Before and after" above. Before is `24e59905b`.

### Cause on `24e59905b`

- The sentences that wait sit in `web/src/item/Header.tsx:630` to `:635`, as `px-ihead__waits` paragraphs built from `said` (about `:577`).
- The primary buttons sit in `web/src/item/Header.tsx:433` to `:458` (`resolving`, class `px-btn--primary`), and join the actions at `:460`.

### The change

- One chip for each reason, in one order, with a short "i" tooltip where a chip is not enough.
- The top stays in place while the page scrolls. Its height follows the app bar.
- One main button. All other actions are in a "⋯" menu.
- On a phone, one row of chips, the rest behind "x More".
- The notice under the tabs keeps only the facts that no chip says. Each limit has its own banner.
- Red texts and capital letters follow one rule (task 1 and task 4).

### Heights

Measured at rest and scrolled by 700 px, in light and dark. The table is in "Heights (R5.1)" above. Every size stays inside R5.1.

### Tests that were red before

The new checks cover the old behaviour: a sticky top, one primary button, no sentence in the header, "x More", and limits behind an urgent notice. Task 9 did not run the new tests on the old code, so this list is not measured again here.

Two existing tests fail with the change and were adapted, not weakened:

- `web/e2e/copy.spec.ts` F4 used the paused notice, which is gone. It now uses the notice of a replaced item, whose sentence holds the id. The locator is the same, with `.first()` for the id in the title.
- `web/e2e/needs.spec.ts` D6a 5a now reads the wait from the "i" of the chip "Waiting on you" in the item top. The last check looks for that chip, not for an old sentence.

Both adapted tests were proven to fail:

- F4, with `vertical-align: top` on `.px-copyable` in `web/src/ui/link.css`: the baseline check fails (245 expected, 246 received). Restored, the test passes on both projects.
- D6a, with the expert still waiting at the end: the chip is still there and the check fails on both projects. Restored, the test passes.

### Size numbers

| Part | Recorded | Measured (gzip) | Growth |
|---|---|---|---|
| `src/item/ItemPage.tsx` | 37286 | 37286 | +5051 from 32235 |
| `src/item/edit.tsx` | 49977 | 49977 | +5033 from 44944 |
| entry | 60339 | 60339 | +129 from 60210 |

The foreman allowed up to +6.5 KB on each item line and +0.3 KB on the entry. `src/shell/HeaderSlot.tsx` left `ENTRY_MODULES`. `web/scripts/size-limits.mjs` changes only these three lines.

### Gates

- Typecheck: exit 0.
- Lint: exit 0, 5 warnings and 2 infos. Not compared with `main`.
- Unit tests: exit 0, 129 files, 4560 tests passed.
- Build with size check: exit 0 after the three size lines.
- Full Playwright run before the test fix: 2138 passed, 269 skipped, 4 failed in 2 tests, on desktop and on phone. Both tests were then adapted, as above.
- `copy.spec.ts` and `needs.spec.ts` after the fix: 50 passed, 4 skipped, 0 failed, on desktop and on phone. The full run was not repeated, because only these two files changed.

### Not verified

- H1 to H3 of `test-cases.md`. The human checks them after the merge, on the released version.
- Real phones, Safari, and real 200 % zoom.
- VoiceOver on the row, "x More", the popup, and the link in the tooltip.
- Keyboard of iPhone and Android.
- Find in page with the search bar.

### Checks that could pass for a removed text

Negative checks on buttons that moved into the menu. They pass whether the button is hidden or in the menu. Not changed in task 9:

- `web/e2e/item.spec.ts:148` and `:166`: "Move to Planned" has count 0.
- `web/e2e/confirm.spec.ts:190` and `web/e2e/a11y.spec.ts:792`: "Approve merge" has count 0 after the action.
