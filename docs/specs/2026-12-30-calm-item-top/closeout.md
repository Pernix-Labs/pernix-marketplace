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
- On the item page on a computer the chips and the title stand about 10 px lower than in pictures 11 and 12. Middle of the chip row, from the top of the window: 78 px in picture 11, 90 px in picture 37. The dialog matches picture 11 (75 px from the panel edge). This probably explains part of the higher tops in the heights table. The cause was not traced.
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
