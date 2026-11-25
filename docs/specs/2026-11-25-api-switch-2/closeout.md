# Closeout: 2026-11-25-api-switch-2

Plan P62. Merged pages use api-gaps-2 data: seven deviations removed (threads-docs-ui DV1, DV3; docs-reports-ui DV1, DV2, DV3, DV7; api-switch DN4). `web/` only. Spec head dc52f26. Paths are relative to `web/` unless they start with `docs/`.

Human ruling (a), quoted by every cap commit: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements. Don't bother me with such small decisions. Make them yourself."

## 0. Gate (task 6, on spec head)

Run with a scratch `HOME`, `CLAUDE_CONFIG_DIR` and every `ORCA_*` name unset (explicit `unset` lines), Playwright headless with browsers in `web/.cache/ms-playwright` (deleted after).

| Step | Command | Result |
|---|---|---|
| Typecheck | `pnpm --dir web run typecheck` | exit 0 |
| Lint | `pnpm --dir web run lint` | exit 0 |
| Unit | `pnpm --dir web run test` | exit 0, 79 files, 1 171 tests |
| check-pm | `pnpm --dir web exec vitest run scripts/check-pm.test.mjs` | exit 0, 3 tests |
| Build | `pnpm --dir web run build` (`vite build && node scripts/check-dist.mjs && node scripts/check-size.mjs`) | exit 0, every cap met |
| E2E | `pnpm --dir web run e2e` (desktop and mobile projects) | exit 0, 820 passed, 78 skipped, 0 failed (desktop, mobile and perf projects) |
| Generated types | `git diff main --name-only -- web/src/api` | empty |

## 1. Deviations removed

Every name confirmed by grep at spec head.

| Deviation | Req | Unit test | E2E test |
|---|---|---|---|
| threads-docs-ui DV3 (thread title = first line, no Title field) | R1 | `src/threads/model.test.ts` "titleOf uses the served title, first line as fallback"; `src/threads/composer.test.tsx` "new thread sends a trimmed title, omits an empty one" | `e2e/threads.spec.ts` "new thread with a title shows it in the list and header" |
| threads-docs-ui DV1 (no Unread state) | R2 | `src/threads/threads.test.tsx` "unread row and post states, none when absent"; `src/threads/unread.test.ts` "markTarget: newest served post on open, null when absent, offline, in flight or not later", "arrival while hidden waits for visible" | `e2e/threads.spec.ts` "unread thread marked read on open", "mark-read failure keeps markers", "post arriving in a background tab is marked read on return" |
| docs-reports-ui DV1 (no finding counts) | R3 | `src/reports/model.test.ts` "roundRow finding counts, none when null or running" | `e2e/reports.spec.ts` "Code Review rounds show finding counts and round cap" |
| docs-reports-ui DV2 (no cap value) | R4 | `src/reports/reports.test.tsx` "Code Review card meta shows the served round cap, none when absent"; `src/item/stages.test.tsx` "Code Review stage title shows round of cap, plain title when cap absent" | `e2e/reports.spec.ts` "Code Review rounds show finding counts and round cap" (name drift, section 4 X1); `e2e/stages.spec.ts` "03 Code Review · round 2 title shows round 2 of 3" |
| docs-reports-ui DV3 (no per-case review) | R5 | `src/reports/model.test.ts` "case reviews in served order with folder and note" | `e2e/reports.spec.ts` "QA phase 1 shows the per-case review table" |
| docs-reports-ui DV7 (gutter per daemon block) | R6 | `src/annotate/blocks.test.ts` "data-sl lines and paragraph break rule, block range on mismatch" | `e2e/annotate.spec.ts` "gutter numbers each list item and code line; note on one list item" |
| api-switch DN4 ("Not from" on the board path) | R7 | `src/move/flow.test.ts` "entry skips give the item-path refusal text" | `e2e/drag.spec.ts` "board drag refusal names the predecessor with skips" |

## 2. Bundle

### Entry (index js + css + `theme-boot.js`, gzip 9)

| Commit | Entry |
|---|---|
| 4fc4838 (start) | 39 974 |
| 95499e2 task 2 (R7 skips) | 39 986 |
| 7371652 task 3 | 39 993 (unchanged graph, hash-name gzip noise) |
| 0aae426 task 4 | 39 984 |
| dc52f26 (end) | 39 990 (js 32 362, css 7 481, `theme-boot.js` 147) |

Entry cap 40 960, never edited. Spec limit 40 300: 310 B headroom. No static import or preload path added to the entry graph.

### Group and route caps

Start = value at 4fc4838. Each step = measured + 128 at that commit under ruling (a). Final measured = `pnpm run build` at spec head. The pins in `scripts/check-size.test.mjs` take the same values.

| Cap | Start | End | Step | Final measured | Reason | Ruling |
|---|---|---|---|---|---|---|
| Group `src/threads/ThreadsTab.tsx` | 10 407 | 11 719 | 7371652 | 11 716 | `threads/unread.ts`, `client/threads.ts`, Title field and shared `TextField` chunk, Unread CSS | (a) |
| Route `/items/:id/threads` | 62 743 | 64 089 | 7371652 | 64 084 | follows the threads group | (a) |
| Route `/items/:id/threads+compose` | 67 507 | 68 891 | 7371652 | 68 881 | follows the threads group, `title` in submit | (a) |
| Group `src/reports/ReportsTab.tsx` | 7 265 | 7 792 | 0aae426 | 7 668 | cap meta, finding counts, `CaseTable`, case texts (shared reports text chunk) | (a) |
| Group `src/item/stages.tsx` | 4 343 | 4 677 | 0aae426 | 4 561 | stage title and `found` via the shared reports text chunk (no duplication) | (a) |
| Route `/items/:id/reports` | 59 890 | 60 444 | 0aae426 | 60 332 | follows the reports group | (a) |
| Route `/items/:id+stage` | 61 651 | 62 003 | 0aae426 | 61 899 | follows the stages group | (a) |
| Group `src/annotate/AnnotateView.tsx` | 13 496 | 15 150 | 91b7269 | 15 094 | `parseDoc`, unit gutter, lazy placement, highlight effect, CSS | (a) |
| Route `/items/:id/attachments/:at` | 65 853 | 67 519 | 91b7269 | 67 462 | follows the annotate group | (a) |
| Route `/items/:id/attachments/:at+note` | 70 856 | 72 523 | 91b7269 | 72 465 | follows the annotate group | (a) |

Untouched caps stay green: `src/threads/Composer.tsx` 7 629 / 7 712, `src/annotate/NoteEditor.tsx` 7 352 / 7 469, item group 14 727 / 14 839. Smallest headroom: threads group 3 B, threads route 5 B; review fixes after 7371652 moved them toward the cap without exceeding it.

## 3. Requirement -> test

Unit paths under `src/`, e2e under `e2e/`. "Unchanged" = an existing test file not in the spec diff still pins today's behaviour.

| Criterion | Test (file "name") |
|---|---|
| R1.1 | `threads/model.test.ts` "titleOf uses the served title, first line as fallback"; `e2e/threads.spec.ts` "new thread with a title shows it in the list and header" |
| R1.2 | `threads/model.test.ts` "titleOf uses the served title, first line as fallback" |
| R1.3 | `e2e/a11y.spec.ts` "New thread Title: label, helper and error description; Title before Message" |
| R1.4 | `threads/composer.test.tsx` "new thread sends a trimmed title, omits an empty one" |
| R1.5 | `threads/composer.test.tsx` "title over 120 code points disables Post with the rule text"; `e2e/a11y.spec.ts` "New thread Title: label, helper and error description; Title before Message" |
| R1.6 | `threads/composer.test.tsx` "title refusal shows under Title and keeps the draft"; `e2e/threads.spec.ts` "title refusal under Title" |
| R1.7 | `threads/composer.test.tsx` "retry resends the same title and key" |
| R1.8 | `threads/composer.test.tsx` "title text makes the tab dirty" |
| R1.9 | `threads/send.test.ts` "reply never carries title" |
| R1.10 | No dedicated test. Titles render as JSX text through `titleOf`; no `dangerouslySetInnerHTML` reads a title |
| R1.11 | `seams.test.ts` row `ThreadView.title` |
| R2.1 | `threads/threads.test.tsx` "unread row and post states, none when absent"; `e2e/a11y.spec.ts` "Unread row and posts have an Unread text alternative" |
| R2.2 | same two tests |
| R2.3 | `threads/threads.test.tsx` "unread row and post states, none when absent"; `threads/unread.test.ts` "markTarget: newest served post on open, null when absent, offline, in flight or not later"; `e2e/threads.spec.ts` "agent viewer fixture (no unread) sends nothing" |
| R2.4 | `threads/unread.test.ts` "open sends once, offline sends nothing"; `e2e/threads.spec.ts` "unread thread marked read on open" |
| R2.5 | `threads/unread.test.ts` "arrival while hidden waits for visible", "reopen while in flight sends no second request"; `e2e/threads.spec.ts` "post arriving in a background tab is marked read on return" |
| R2.6 | `e2e/threads.spec.ts` "unread thread marked read on open" (asserts "listing never marks" before the click). Hover, focus and chunk prefetch: no dedicated test; `markRead` is called only from `useMarkRead`, mounted by `Thread` (`client/http.test.ts` "client/threads is imported only by threads/unread.ts") |
| R2.7 | `threads/threads.test.tsx` "row clears only after the 200; post highlight held until remount"; `e2e/threads.spec.ts` "unread thread marked read on open" ("no optimistic state") |
| R2.8 | `threads/threads.test.tsx` "row clears only after the 200; post highlight held until remount"; `e2e/threads.spec.ts` "unread thread marked read on open" |
| R2.9 | `threads/unread.test.ts` "failure does not resend until a new view"; `e2e/threads.spec.ts` "mark-read failure keeps markers" ("no retry loop") |
| R2.10 | `threads/unread.test.ts` "repeat same upTo and raced older upTo keep the later mark", "markTarget: newest served post on open, null when absent, offline, in flight or not later"; `e2e/fake.spec.ts` "mark-read repeat same upTo and raced older upTo return the current mark" |
| R2.11 | No dedicated test. `useMarkRead(item, t, online)` takes no read-only input (`threads/Thread.tsx`), so `ro` cannot block a send |
| R2.12 | `threads/threads.test.tsx` "unread row and post states, none when absent" (a Failed pending row adds no Unread state) |
| R2.13 | `client/http.test.ts` pin `threads.markRead` (`POST /api/items/it%2F1/threads/th%3A1/read`), "threads.markRead body is upTo only", "client/threads is imported only by threads/unread.ts" |
| R2.14 | `seams.test.ts` row `.unread` |
| R3.1 | `reports/model.test.ts` "roundRow finding counts, none when null or running"; `item/stages.test.tsx` "stage rows show finding counts"; `e2e/reports.spec.ts` "Code Review rounds show finding counts and round cap" |
| R3.2 | `reports/model.test.ts` "roundRow finding counts, none when null or running" |
| R3.3 | `seams.test.ts` row `.findings` |
| R4.1 | `reports/reports.test.tsx` "Code Review card meta shows the served round cap, none when absent"; `e2e/reports.spec.ts` "Code Review rounds show finding counts and round cap" |
| R4.2 | Unchanged: `item/confirm.test.tsx`, `e2e/reports.spec.ts` existing round-cap banner tests; `reports/cap.ts` and `item/Notice.tsx` not in the spec diff |
| R4.3 | Unchanged: `item/confirm.test.tsx`, `move/move.test.tsx`, `e2e/confirm.spec.ts`, `e2e/move-mobile.spec.ts`; `item/confirm.tsx`, `move/dialogs.tsx`, `text/flags.ts`, `text/pre.ts`, `text/history.ts` not in the spec diff (`text/rules.ts` changed for R7 only) |
| R4.4 | `reports/reports.test.tsx` "Code Review card meta shows the served round cap, none when absent" |
| R4.5 | `reports/model.test.ts` "reviewCap from review.cap, null when absent" |
| R4.6 | `seams.test.ts` row `cap` (home `reports/model.ts#reviewCap`); build output: `stages` and `ReportsTab` share the `text` chunk, no group imports the other |
| R4.7 | `item/stages.test.tsx` "Code Review stage title shows round of cap, plain title when cap absent"; `e2e/stages.spec.ts` "03 Code Review · round 2 title shows round 2 of 3" |
| R5.1 | `reports/model.test.ts` "case reviews in served order with folder and note"; `reports/reports.test.tsx` "Test cases card for the case review report, stacked on mobile"; `e2e/reports.spec.ts` "QA phase 1 shows the per-case review table" |
| R5.2 | `reports/reports.test.tsx` "Test cases card for the case review report, stacked on mobile"; `e2e/reports.spec.ts` "QA phase 1 shows the per-case review table" (desktop note line) |
| R5.3 | same two tests (mobile stacked) |
| R5.4 | `reports/model.test.ts` "case reviews in served order with folder and note"; `reports/reports.test.tsx` "rows: rounds, Running round without a link, QA phase 1 and run rows" (unchanged) |
| R5.5 | `e2e/reports.spec.ts` "QA phase 1 shows the per-case review table" |
| R5.6 | No dedicated test. Case ids and notes render as JSX text (`reports/RunTable.tsx` `CaseTable`, `reports/ReportsTab.tsx`) |
| R5.7 | `reports/reports.test.tsx` "Test cases card for the case review report, stacked on mobile" (columns Case, Folder, Case review) |
| R5.8 | `seams.test.ts` row `.caseReviews` |
| R6.1 | `annotate/blocks.test.ts` "data-sl lines and paragraph break rule, block range on mismatch", "containers drop, li keeps"; `e2e/annotate.spec.ts` "gutter numbers each list item and code line; note on one list item", "units in view have screen-reader names" |
| R6.2 | `annotate/blocks.test.ts` "data-sl lines and paragraph break rule, block range on mismatch"; `e2e/annotate.spec.ts` "paragraph lines numbered; inline code paragraph keeps its block range" |
| R6.3 | `annotate/blocks.test.ts` "fallback paragraph html byte-identical to parseBlocks"; `e2e/annotate.spec.ts` "inline code paragraph renders as today with its block range" |
| R6.4 | `annotate/blocks.test.ts` "stub elements without children (no DOM) keep one unit per block"; existing block-gutter tests in `e2e/annotate.spec.ts` |
| R6.5 | `annotate/selection.test.tsx` "domRange snaps to line units, block fallback"; `e2e/annotate.spec.ts` "selection in a far block snaps to its line unit" |
| R6.6 | `e2e/a11y.spec.ts` "keyboard-only annotate: gutter, Shift+Arrow, Enter, save; announced"; `e2e/annotate.spec.ts` "keyboard range extension across unplaced units scrolls them in", "Tab moves unit to unit into blocks not yet placed, without skipping" |
| R6.7 | `e2e/annotate.spec.ts` "gutter numbers each list item and code line; note on one list item", "With notes: sent and draft cards, counts, highlights", "a note on an off-screen line shows its marker when scrolled to" |
| R6.8 | `annotate/blocks.test.ts` "malformed or out-of-range data-sl ignored" |
| R6.9 | `seams.test.ts` row `data-sl`; `annotate/blocks.test.ts` "parseDoc is imported only by AnnotateView" |
| R7.1 | `move/flow.test.ts` "entry skips give the item-path refusal text"; `text/rules.test.ts` "ctx.skips"; `e2e/drag.spec.ts` "board drag refusal names the predecessor with skips" |
| R7.2 | `move/flow.test.ts` "no skips keeps Not from" |
| R7.3 | `move/flow.test.ts` "entry skips give the item-path refusal text" |
| R7.4 | `seams.test.ts` row `BoardEntry.skips` |
| R8.1 | `e2e/fake.spec.ts` "mark-read route: 200, never back, 400 upTo, 404", "mark-read empty or unparsable body is 400 body, as the daemon", "mark-read repeat same upTo and raced older upTo return the current mark", "api-gaps-2 fixtures: findings, cap, caseReviews, skips, MIX and BREAKS docs"; `annotate/mix.test.ts` "MIX_TODAY, every per_line_marks fragment and paragraph case appear verbatim", "unmarked(MIX_LINES) is MIX_TODAY; 26 data-sl marks" |
| R8.2 | Full existing e2e green (section 0); changed existing assertions listed as DD5, DD6 |
| R8.3 | `seams.test.ts` seven new rows |
| R8.4 | No test. Process criterion: main has not regenerated `web/src/api` yet; `git diff main --name-only -- web/src/api` empty |
| R9.1 | `scripts/check-size.mjs` in `pnpm run build`: entry 39 990 ≤ 40 300, cap 40 960 unedited |
| R9.2 | No test. Commits 95499e2 to spec head add no static import or preload path on the entry (task 2 commit: "No new import") |
| R9.3 | Build output: new code sits in `ThreadsTab`, `ReportsTab`, `stages`, `AnnotateView` chunks and the shared `text`, `title`, `TextField` chunks (DD1, DD2) |
| R9.4 | `scripts/check-size.test.mjs` cap pins; section 2 table; commits 7371652, 0aae426, 91b7269 quote ruling (a) |
| R9.5 | No test. `web/package.json` dependencies unchanged since 4fc4838 |
| R10.1 | This file, section 1 |
| R10.2 | This file, section 2 |
| R10.3 | This file, section 3 |
| R10.4 | This file, sections 4 and 5; independent review in section 7 |

## 4. Deviations from requirement text

| ID | Text | Shipped | Ruling |
|---|---|---|---|
| DR1 | api-gaps-2 seam `reports/QaCard.tsx` does not exist | Per-case verdicts in `reports/model.ts` `reportRows` and `reports/ReportsTab.tsx`; item-page `QaCard` unchanged (NG8) | foreman msg_f95a132680d4 |
| DR2 | docs-reports-ui cap seam `item/confirm.tsx` `capText` does not exist | One cap seam `reports/model.ts` `reviewCap` | foreman msg_f95a132680d4 |
| DR3 | api-gaps-2 R2 unread seam "none yet" | New seam `threads/unread.ts` | requirements |
| DR4 | Brief "avoid editing those seam files" | `move/flow.ts` and `text/rules.ts` edited for R7 only | Q1, foreman msg_f95a132680d4 |
| DR5 | Goal: served cap in the round-cap banner and Override text | Not changed there (R4-T T2-T10). DV2 removed through Reports card meta T1 and stage card title T16 | Q5 O1, foreman msg_88db1a9c06dd |
| DD1 | R9.3 "compose group (Title field)" | Title field in `threads/NewThread.tsx` (threads group); compose group adds `title` to `submit` only | foreman msg_478afd197ba7 |
| DD2 | R9.3 "item group (banner cap), confirm and dialogs groups (Override cap)" | No change there (DR5) | foreman msg_478afd197ba7 |
| DD3 | R6.2 "beside the start of that line's text" | Annotation view shows each numbered paragraph source line on its own visual line. Conditions met: fallback paragraph byte-identical (`annotate/blocks.test.ts` "fallback paragraph html byte-identical to parseBlocks", `e2e/annotate.spec.ts` "inline code paragraph renders as today with its block range"); Docs tab, posts, reports byte-identical (`annotate/blocks.test.ts` "parseDoc is imported only by AnnotateView", "rendered html passed through unchanged" in `docs/docs.test.tsx`, `threads/threads.test.tsx`, `reports/reports.test.tsx`, `e2e/docs.spec.ts` "Docs tab, post and report html byte-identical to the served html") | foreman msg_478afd197ba7 |
| DD4 | R10 table puts mark-read unit tests in `threads/model.test.ts` | In `threads/unread.test.ts` | foreman msg_478afd197ba7 |
| DD5 | R8.2 "existing e2e unchanged" | Five `docBody` paragraph assertions moved to the per-line gutter: `e2e/a11y.spec.ts` "keyboard-only annotate: gutter, Shift+Arrow, Enter, save; announced", `e2e/annotate.spec.ts` "Selecting a passage: gutter, Shift+Arrow extend, Escape clears", "Adding a note: add-note with target and lines, card numbered", `e2e/docs-lazy.spec.ts` "NoteEditor loads only once a Selection bar shows" | Q1 O1, foreman msg_478afd197ba7 |
| DD6 | R8.2 "existing e2e unchanged" (amendments A4) | Two `.px-annotate__block--note` counts 2 -> 1, each followed by an added `.px-annotate__block [data-note]` count 2: `e2e/annotate.spec.ts` "With notes: sent and draft cards, counts, highlights", "Read-only item Done: notes and highlights show, nothing can be added or sent". The `docBody` note now highlights its line unit | recorded in amendments.md A4 |
| DN1 | Design 06 Test cases "Title" column | Omitted: case title not served (api-gaps Q10) | foreman msg_f95a132680d4 |
| DN2 | Design 03 stage row "3 findings · fixed in 2 commits" | Row shows "3 findings"; "fixed in N commits" not served | foreman msg_478afd197ba7 |
| A1-A5 | design.md DS11, DS12, RK3, Testing Strategy B14, Bundle | Superseded by `amendments.md` (record-only): lazy gutter placement near the viewport (A1), B14 assertion at the 6x CI ceiling and four must-hold tests (A2), actual annotate caps (A3), DD6 (A4), B14 rulings (A5). The line deep-link must-hold item was dropped (A5 Q2 O2) | foreman msg_12332c0aa295, msg_12eda89d593c |
| X1 | R10 table e2e "Code Review card shows the served round cap" | Covered by `e2e/reports.spec.ts` "Code Review rounds show finding counts and round cap" (same assertions, one test) | task 4 journal note |
| X2 | amendments.md A1/DS12: "pick() … only the focused block" | Shipped (5a8e7ad, bd0450c): `snap` and `extend` in `annotate/range.ts` typed over `Unit` (no `pick`); the focused block and its neighbours stay placed (`Math.abs(focused - i) <= 1`) | fix round 1 verifier msg_df4610ce65ad (N2) |
| X3 | Nit N1, not fixed | With `focused = -1`, `Math.abs(focused - i) <= 1` always places block 0. Harmless: block 0 is in view on open | fix round 1 verifier msg_df4610ce65ad |

## 5. Human notice

1. **DD3.** "In the annotation view, a paragraph whose source lines can be numbered now shows each source line on its own line, with its own line number; the Docs tab, threads and reports look as before."
2. **DN1.** The Reports Test cases table has no Title column: the API does not serve case titles.
3. **DN2.** Item-page Code Review stage rows show "3 findings" without "fixed in N commits": not served.
4. **DR5.** The round-cap banner and Override texts do not show the cap: no design frame shows it there. The cap shows as "Round cap <cap>" on the Reports Code Review card and in the stage card title "Code Review · round <n> of <cap>".

## 6. Performance

| Measure | Median | Source |
|---|---|---|
| B7 gesture start -> targets shown | 19.4 ms (16.6 ms moves served) at 95499e2; 23.2 ms (18.2 ms moves served) at spec head | `e2e/perf.spec.ts` B7, budget 180 ms |
| B14 1 MiB parse -> doc text paint | 345.8 ms at spec head; 365.5 ms at 91b7269, 351.5 ms at fix round 1 | `e2e/perf.spec.ts` "B14 annotate 1 MiB with marks: parseDoc + first gutter layout" |
| B14 1 MiB doc paint -> visible gutter | 38.1 ms at spec head; 53.3 ms at 91b7269, 48.4 ms at fix round 1 | budget 200 ms (A5 Q2 budget 2) |
| B14 1 MiB unit buttons in the DOM | 57 at spec head (20 552 units) | < 500 asserted |
| B14 64 KiB paint / gutter | 24.8 / 3.2 ms at spec head; 23.8 / 3.2 ms at 91b7269, 24.4 / 3.2 ms at fix round 1 | common document size |
| B16 selection end -> selection bar | 17.6 ms at spec head; 19.5 ms at 91b7269 | budget 3 unchanged |

Budget 1 (paint within today + 50 ms) evidence, same-session A/B at 91b7269: today 350.8 / 361.3 ms, new 363.8 / 409.5 ms; first session today 313.0 ms. Accepted as met by foreman msg_12eda89d593c. One button per unit measured 786-827 ms and O2 alone 557 ms, so O3 (lazy placement) shipped.

## 7. Review

Assisted review round 1 (msg_3f887bee3e5f) and task 5 verify notes, fixed in a7af356..bd0450c, verified APPROVE (msg_df4610ce65ad).

| ID | Finding | Commit |
|---|---|---|
| F1 | One mark-read in flight per thread across remounts (R2.5, must-fix) | a7af356 |
| F2, F3 | Mark-read route via `itemPath`; `MarkRead` body type | 9c33f65 |
| F4 | `snap` and `extend` typed over `Unit`, casts and `pick` dropped | 5a8e7ad |
| F5 | `Draft.title` a string, `EMPTY.title` empty (DS1) | b7bfa12 |
| F6 | Thread row Unread dot before the meta (DS6) | 6fa1535 |
| F7 | `check-size.mjs` provenance for api-switch-2 caps | 758db55 |
| F8 | Explicit `DocBlock.whole` flag for block units | 28fa7d5 |
| F9 | `recordMark`; gutter re-placement on resize | a7af356, bd0450c |
| F10 | Fake mark-read refuses an empty or unparsable body as 400 `body` | bf30ed6 |
| F11 | Case rows and notes keyed by case path | c4ace5d |
| F12-F14 | Dismissed by the coordinator | none |
| V1 | Layout effect ran `place()` every render; now keyed deps | bd0450c |
| V2 | Tab skipped unplaced line-unit blocks; now reachable | bd0450c |
| V3 | `pernix:gutter-layout` mark ordered after `pernix:doc-paint` | bd0450c |
