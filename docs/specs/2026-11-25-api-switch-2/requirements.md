---
status: approved
createdAt: 2026-11-25T14:37:00Z
updatedAt: 2026-11-25T14:46:02Z
approvedAt: 2026-11-25T14:46:02Z
---

# Requirements: API switch 2 (merged pages use api-gaps-2 data)

**Spec ID:** 2026-11-25-api-switch-2
**Author:** architect worker, task_0cf63f48be6c

## Introduction

Plan P62. One PR, `web/` only, never `web/src/api` (generated). Merged pages switch to data spec api-gaps-2 (#24, `docs/specs/2026-11-25-api-gaps-2`) serves, removing the documented deviations of threads-docs-ui, docs-reports-ui and api-switch that name api-gaps / api-gaps-2 / a later Rust spec as owner. Every requirement names the deviation it removes, its source, the seam and the tests that prove removal.

Contracts built on: web-shell (client, router, live, `check-size.mjs`), board-ui (`move/flow.ts`, `text/rules.ts` `ruleText`), threads-docs-ui (`threads/title.ts`, send queue, leave guard, closeout review-fix contract (c)), docs-reports-ui (Reports tab DS15, round-cap banner DS7, Confirm DS9, annotation view DS10-DS11), api-switch (DR1 lazy route modules, `seams.test.ts`, `client/http.test.ts`), entry-diet (caps, closeout section 3), api-gaps-2 (requirements R1-R6, design "Text tables note for the web spec", closeout section 5 and O1).

### Source list (verbatim)

| # | Text (verbatim) | Source |
|---|---|---|
| S1 | "**DV1** No Unread row/post state (D2, Q5a; owner api-gaps)." | `docs/specs/2026-11-23-threads-docs-ui/design.md` "Deviations from designs" |
| S2 | "**DV3** Thread title = first line of first post; New thread has no Title field (D11, Q2; owner api-gaps)." | same |
| S3 | "**DV1** Code Review rows and reports omit finding counts. Owner: api-gaps-2 (seam `reports/model.ts` `roundRow`)." | `docs/specs/2026-11-24-docs-reports-ui/closeout.md` section 3 |
| S4 | "**DV2** Round cap banner ordinal from `rejections`, no cap value. Owner: api-gaps-2 (seam `item/confirm.tsx` `capText`)." | same |
| S5 | "**DV3** QA phase 1 shows overall `caseVerdict` and cases file, no per-case review table. Owner: api-gaps-2 (seam `reports/QaCard.tsx` phase 1)." | same |
| S6 | "**DV7** Gutter numbers per daemon block (`data-l` from-to), not per source line. Owner: api-gaps-2. [...] seam `annotate/blocks.ts` `parseBlocks`" | same |
| S7 | "**DN4** [...] on the board-data drag path (no item read) an invalid-transition target says \"Not from <from>\" instead of \"Only after <previous>\", because `BoardEntry` carries no skips. [...] Owner: later Rust spec, skips on `BoardEntry`" | `docs/specs/2026-11-25-api-switch/closeout.md` section 4 |
| S8 | Section 5 "Web seams for the later UI spec": R1 `titleOf` / `ThreadView.title`; R2 none yet / `ThreadView.unread`, `PostView.unread`, `POST /api/items/{id}/threads/{th}/read`; R3 `roundRow` / `RoundView.findings`; R4 `capText` / `ReviewView.cap`, `QaView.cap`; R5 `QaCard.tsx` phase 1 / `QaView.caseReviews`; R6 `parseBlocks` / "add `data-sl` reading; `data-l` unchanged" | `docs/specs/2026-11-25-api-gaps-2/closeout.md` section 5 |
| S9 | "Mark read: reading an item never marks it. The page posts `{\"upTo\": \"<newest post id shown>\"}` when it shows a thread (Q2 race). [...] `unread` absent = viewer has no marks (agent) [...] Paragraph line numbers (DS10): line `from + k` starts after the k-th line break of the paragraph's rendered text. Safe rule: if (line breaks in its rendered text + 1) != (`to - from + 1`) of its range (inline code span case), show the block range only, never guessed numbers." | `docs/specs/2026-11-25-api-gaps-2/design.md` "Text tables note for the web spec" |
| S10 | "**O1 `BoardEntry.skips`** shipped: always emitted (`[]` when none), so an absent key means an older daemon." | `docs/specs/2026-11-25-api-gaps-2/closeout.md` section 6 |

### Data served (generated types on main 4fc4838)

| api-gaps-2 | Served as | Seam today | Deviation removed |
|---|---|---|---|
| R1 | `ThreadView.title?: string \| null`; `NewPost.title?: string` | `threads/title.ts` `titleOf` (first line of first post) | threads-docs-ui DV3 |
| R2 | `ThreadView.unread?`, `PostView.unread?: boolean` (absent for agents); `POST /api/items/{id}/threads/{th}/read` `MarkRead {upTo?}` -> `ReadMark {item, thread, upTo}` | none | threads-docs-ui DV1 |
| R3 | `RoundView.findings?: number \| null` | `reports/model.ts` `roundRow` | docs-reports-ui DV1 |
| R4 | `ReviewView.cap?`, `QaView.cap?: number` | `reports/cap.ts` `capTitle`, `item/Notice.tsx` `capNotice`, `item/confirm.tsx` and `move/dialogs.tsx` Override | docs-reports-ui DV2 |
| R5 | `QaView.caseReviews?: CaseReview[]` (`case`, `verdict`, `note?`) | `reports/model.ts` `reportRows` `cases`, `reports/ReportsTab.tsx` | docs-reports-ui DV3 |
| R6 | `data-sl="from-to"` on `<li>`, `<tr>`, blockquote child blocks, `<span>` per code line; paragraph break rule (S9) | `annotate/blocks.ts` `parseBlocks` | docs-reports-ui DV7 |
| O1 | `BoardEntry.skips?: Stage[]` | `move/flow.ts` `entryTargets` -> `text/rules.ts` `ruleText` with `item: null` | api-switch DN4 |

## Alignment with Product Vision

- K13: threads named by topic; unread threads and posts marked.
- K5: Code Review rounds show finding counts; round cap shown.
- K6: phase 1 case review shown per case.
- K25: annotation gutter numbers per source line; notes snap to the lines they cover.
- K4, K3: board drag refusal names the real predecessor with the item's skips.
- K18: no item read per drag gesture kept; mark-read is one request per thread open, no polling.
- K22, ruling 2026-11-17 "Approved": designs 2.1 (05 Thread row and Thread post Unread states, New thread Title field; 06 "Round cap 3", "3 findings", Test cases table; 14 per-line numbers) are the visual contract. Rulings > designs > proposal.

## Goals

- **G1.** Every deviation in the table above is removed from the shipped UI and named in closeout.md with the unit and e2e test that prove removal.
- **G2.** Every switched seam keeps today's behaviour when its datum is absent (older daemon, `?:` in generated TS), proven by a unit test per seam.
- **G3.** `pnpm --dir web run typecheck`, `lint`, `test`, `build` (incl. `check-dist.mjs`, `check-size.mjs`) and `e2e` green; `git diff main --name-only -- web/src/api` empty; check-pm green.
- **G4.** Entry chunk ≤ 40 300 B at spec end (hard cap 40 960 B unchanged), no new static import or preload path on the entry without a coordinator ruling.

## Non-goals

- **NG1.** Rust, `crates/`, generated `web/src/api/*.ts`. Spec ci-recorder owns `crates/` in parallel; a missing or wrong type or route -> ask, never hand-edit.
- **NG2.** Assignee and Start controls, project page (11), system status page (12): W4. `DaemonInfo.readMarks` (marks damage) belongs to the system status page; not rendered.
- **NG3.** CI rows: already render (api-switch R3); no change.
- **NG4.** Unread on the board, on the Threads tab label, in watch output or in notifications. api-gaps-2 NG5; design 05 shows Unread on thread rows and posts only.
- **NG5.** QA case title (06 Test cases "Title" column). Not served: api-gaps Q10 "case title stays out of the API". New deviation DN1.
- **NG6.** Other deviations of threads-docs-ui (DV2, DV4-DV7), docs-reports-ui (DV4-DV6, DV8) and api-switch (DN1-DN3, DR1-DR4). Owners unchanged.
- **NG7.** Agent-facing unread (CLI `pernix thread read` exists, api-gaps-2 R2/R7). The web is a human session.
- **NG8.** Item-page `QaCard` (`web/src/item/stages.tsx`): unchanged, keeps the overall "Case verdict" row. Design 06 puts the per-case table on the Reports tab only, and the item group stays free of Reports code.

## Requirements

### Requirement 1: Thread titles (threads-docs-ui DV3; S2, S8 R1)

**User Story:** As the human, I want to name a thread when I open it and see that name, so that the list reads by topic.

#### Acceptance Criteria

1. WHEN `titleOf(t)` runs AND `t.title` is a non-empty string THEN it SHALL return `t.title`; every place that names a thread through `titleOf` (thread row, thread header, Attachments card and image captions naming a thread) SHALL show it.
2. IF `t.title` is `null`, absent or empty THEN `titleOf` SHALL return today's first-line-of-first-post text, else `Thread <id>`.
3. WHEN the New thread card renders (`?thread=new`, desktop and mobile) THEN it SHALL show a text field labelled "Title" with helper "Every new comment starts its own thread." above the composer (design 05 New thread); focus order Title, then body, then Post.
4. WHEN Post is pressed AND the trimmed Title is non-empty THEN `open-thread` SHALL carry `post.title` = trimmed Title; IF the trimmed Title is empty THEN `title` SHALL be omitted and the body SHALL be byte-equal to today's.
5. The Title field SHALL accept at most 120 characters counted as the daemon counts them (`check_title`, Unicode scalar values); design.md states how.
6. IF `open-thread` is refused with a Title text rule (`text` `too-short` / `too-long` / `shape` with field `title`) THEN the refusal text (existing refusal text tables) SHALL show at the Title field; Title and body SHALL be kept.
7. WHILE a failed new-thread post is pending THEN Title SHALL be locked with the card content, and Retry SHALL resend the same title and body with the same key (threads-docs-ui review-fix (c); title is in the daemon fingerprint, api-gaps-2 R1.6).
8. WHEN Title holds text THEN New thread SHALL count as a draft for the leave guard (Discard dialog, `beforeunload`) exactly as body text does.
9. WHEN a reply is sent THEN it SHALL never carry `title`.
10. Thread titles SHALL render as text nodes only, never as HTML.
11. `titleOf` SHALL stay the only reader of `ThreadView.title` (`seams.test.ts`).

### Requirement 2: Unread markers and mark read (threads-docs-ui DV1; S1, S8 R2, S9)

**User Story:** As the human, I want threads and posts I have not read marked, and marked read when I open the thread, so that I see what is new.

#### Acceptance Criteria

The web never computes unread. It shows the served `unread` and changes it only from a daemon answer.

Human viewer only: the condition is `unread` present on the served view. Absent `unread` = agent viewer (S9); R2.3 covers that case. No separate client-side actor check.

Two states, defined once:
- **Session can send** = `useLive().writable` (`web/src/live.ts`: `conn === "ready"`). False (`conn` `starting`, `reconnecting`, `offline`, `session-ended`, `no-data`) blocks mark-read.
- **Item read-only** = `ro` in `web/src/threads/ThreadsTab.tsx` (`status` `done` / `abandoned`, or `!view.writable` = other login). Does not block mark-read: marks live in the daemon data dir, never in repo files (api-gaps-2 R2.8).

**Newest shown** (foreman msg_f95a132680d4) = the newest post the daemon served for that thread at open. Pending local posts are never counted.

1. WHEN a thread row renders AND `t.unread === true` THEN it SHALL show the 05 Thread row Unread state (accent dot) with a text alternative "Unread" (not colour alone).
2. WHEN a post renders AND `p.unread === true` THEN it SHALL show the 05 Thread post Unread state (accent-25 fill) with a text alternative "Unread".
3. IF `unread` is `false` or absent THEN the row and post SHALL render as today; IF `t.unread` is absent THEN no mark-read request SHALL be sent for that thread.
4. WHEN a thread is shown open (row click, keyboard, deep link `?thread=<th>`, mobile thread screen) AND `t.unread === true` AND the session can send (`useLive().writable`) THEN the web SHALL send `POST /api/items/{id}/threads/{th}/read` with `{"upTo": "<id of the newest post shown>"}` once.
5. WHILE a thread is shown open AND a newer served item view adds a post with `unread === true` to that thread THEN the web SHALL send mark-read with `upTo` = that post only once the post is rendered while `document.visibilityState === "visible"`; WHILE the document is hidden no mark-read SHALL be sent; WHEN the document becomes visible (`visibilitychange`) with that post rendered THEN the web SHALL send it. At most one mark-read SHALL be in flight per thread, and a later one SHALL follow only after it settles.
6. WHEN listing threads, reading the item, hovering or focusing a row, or prefetching the Threads chunk THEN no mark-read SHALL be sent.
7. WHEN mark-read answers 200 `ReadMark` THEN the thread row SHALL show Unread only if a post after `ReadMark.upTo` is served `unread === true`; nothing SHALL change before that answer (no optimistic state).
8. WHILE a thread stays open THEN posts served `unread === true` when they were shown SHALL keep the Unread post state until another thread opens, the Threads tab is left or the page reloads; the row marker SHALL clear on the 200 (R2.7) (Q2 ruling O1; design 05 "Open thread, your turn").
9. IF mark-read fails (offline, network, 400, 404, 503) THEN markers SHALL stay as served, with no toast, no error banner and no automatic retry loop; the next open or next served unread view sends again.
10. The web SHALL never send an `upTo` older than one the daemon already confirmed for that thread in this page session (daemon also never moves back, api-gaps-2 R2.15).
11. WHEN the item is read-only (`ro`: Done, Abandoned, other login) AND the session can send THEN markers SHALL still show and mark-read SHALL still be sent as in R2.4.
12. Pending local posts (Sending, Failed) SHALL never show the Unread state.
13. The mark-read route SHALL be one function in a lazy route module beside `client/routes.ts`, imported only by the threads group, pinned in `client/http.test.ts` (api-switch DR1 pattern).
14. `ThreadView.unread` and `PostView.unread` SHALL be read in one threads module design.md names (`seams.test.ts`).

### Requirement 3: Finding counts per Code Review round (docs-reports-ui DV1; S3, S8 R3)

**User Story:** As the human, I want each Code Review round to show its finding count, so that I see why an item moved back.

#### Acceptance Criteria

1. WHEN a Code Review round row renders AND `r.findings` is a number THEN the row SHALL show "<n> findings", "1 finding" for 1, "0 findings" for 0 (design 06 Code Review rounds), on the Reports tab and on every other surface where design 03 or 06 shows round rows with counts (design.md lists them).
2. IF `r.findings` is `null` or absent, or the round is Running (`report` null) THEN no count SHALL show (today).
3. `roundRow` SHALL stay the only reader of `.findings` (`seams.test.ts`).

### Requirement 4: Served round cap (docs-reports-ui DV2; S4, S8 R4)

**User Story:** As the human, I want the round cap shown with the rejection count, so that I know how far a stage is from the foreman.

#### Acceptance Criteria

Q3 ruling (foreman msg_f95a132680d4): shipped sentences are not reworded; a string changes only by number substitution where a literal cap shipped or a design frame shows one. No shipped string carries a literal cap. The only design frame with a cap on a shipped surface is 06 Code Review card meta "Round cap 3". DV2 is removed by that card meta: design 06 "Round cap reached" shows no cap in the banner. Q4 ruling O2 adds the design 03 stage card title (T16). Q5 ruling O1: banner and Override text unchanged (DR5).

Table R4-T (old strings verbatim from `web/src` at 4fc4838; `<…>` = interpolation):

| # | Surface | File | Old | New |
|---|---|---|---|---|
| T1 | Reports tab Code Review card meta | `web/src/reports/ReportsTab.tsx` | none (card header is the title `Code Review` only) | `Round cap <cap>` (design 06 "Round cap 3") |
| T2 | Round-cap banner title | `web/src/reports/cap.ts` `capTitle` via `web/src/item/Notice.tsx` | `` `${ordinal(n)} rejection from ${stageLabel(s)}` `` | unchanged |
| T3 | Round-cap banner body | `web/src/reports/cap.ts` `CAP_BODY` | `The foreman decides: override with a reason, or move the item back to Planned.` | unchanged |
| T4 | Header Override confirm title | `web/src/item/confirm.tsx` | `Override the round cap?` | unchanged |
| T5 | Header Override confirm body | `web/src/item/confirm.tsx` | `` `${named(v)} has ${n} rejections from ${stageLabel(s)}. Override allows one more round${back}. The reason goes to History.` `` | unchanged |
| T6 | Override success announcement | `web/src/item/confirm.tsx` `DONE.override` | `Round cap overridden.` | unchanged |
| T7 | Board Override overlay title | `web/src/move/dialogs.tsx` | `Override the round cap` | unchanged |
| T8 | Board Override overlay summary | `web/src/move/dialogs.tsx` | `` `Lets ${id} enter ${sl} round ${n + 1}.` `` | unchanged |
| T9 | Board Override banner title | `web/src/move/dialogs.tsx` | `Round cap reached` | unchanged |
| T10 | Board Override banner body | `web/src/move/dialogs.tsx` | `` `${sl} rejected it ${n} times. It now waits on the foreman.` `` | unchanged |
| T11 | Flag text | `web/src/text/flags.ts` | `` `${stageLabel(r["round-cap"])} reached its round cap.` `` | unchanged |
| T12 | Refusal text `round-cap-reached` | `web/src/text/rules.ts` | `` `${stageLabel(f["round-cap-reached"].stage)} reached its round cap.` `` | unchanged |
| T13 | Action text `override` | `web/src/text/rules.ts` | `override a cap` | unchanged |
| T14 | Precondition text `round-cap` | `web/src/text/pre.ts` | `Under the round cap` | unchanged |
| T15 | History row `override` | `web/src/text/history.ts` | `` `Override ${typeof of === "object" ? `${stageLabel(of["round-cap"])} round cap` : "running cap"}: ${reason}` `` | unchanged |
| T16 | Item-page Code Review stage card title | `web/src/item/stages.tsx` `ReviewCard` | `Code Review` | `Code Review · round <n> of <cap>` when `review.cap` is served, `<n>` = latest round number (last of `review.rounds`); `Code Review` when absent (design 03 "Code Review · round 2" frame: "Code Review · round 2 of 3") |
| T17 | Item-page QA stage card title | `web/src/item/stages.tsx` `QaCard` | `QA` (meta `phaseText(q.phase)`) | unchanged: no design 03 frame shows a QA round. Checked `design/screens/item/build/p3_detail.py`, all 03 Item detail frames; "QA · cases" shows "QA · phase 1 of 2: test cases", "QA · execution" shows "QA · phase 2 of 2: execution" (phases, not rounds) |

1. WHEN the Reports tab Code Review card renders AND `v.review.cap` is a number THEN its meta SHALL read `Round cap <cap>` (R4-T T1).
2. WHEN the round-cap Warning banner shows (`flags` `round-cap: <stage>`) THEN its title, body and "Open <report>" link SHALL be the R4-T T2-T3 strings, unchanged.
3. WHEN either Override surface opens (header Override confirm in `item/confirm.tsx`, board Override overlay in `move/dialogs.tsx`) THEN its texts SHALL be the R4-T T4-T10 strings, unchanged; T11-T15 and T17 SHALL stay unchanged (Q5 O1, DR5).
4. IF `cap` is absent THEN the Code Review card SHALL show no cap meta (today).
5. The cap SHALL come from the served `cap` (`review.cap`), never a client constant.
6. One module design.md names SHALL be the only reader of `.cap` (`seams.test.ts`); it SHALL be importable by the reports group (T1) and the item group (T16, `item/stages.tsx`) without pulling one group into the other.
7. WHEN the item-page Code Review stage card renders AND `v.review.cap` is a number THEN its title SHALL be `Code Review · round <n> of <cap>`, `<n>` = latest round number (R4-T T16, Q4 O2); IF `review.cap` is absent THEN the title SHALL be `Code Review` (today).

### Requirement 5: Per-case QA review verdicts (docs-reports-ui DV3; S5, S8 R5)

**User Story:** As the human, I want phase 1 case review shown per case, so that I see which cases the reviewer rejected and why.

#### Acceptance Criteria

1. WHEN `v.qa.caseReviews` is non-empty THEN the Reports tab SHALL show a "Test cases · <n>" card (design 06 QA phase 1) with meta "Case review by <reviewer>" (`actorText(qa.caseReviewer)`), one row per case review in served order: Case (file name of `case` without `.md`), Folder (`product` or `feature` from `docs/test-cases/<folder>/`), Case review (verdict chip with existing verdict labels).
2. WHEN a case review has a non-empty `note` THEN a line "<case>: “<note>” <reviewer>, <time>" SHALL follow the table (design 06), time from the latest `qa-case-review` attachment `at`; no time when none is served.
3. WHEN the viewport is mobile THEN rows SHALL stack: case and verdict first, then the note (design 06 Mobile).
4. IF `caseReviews` is empty or absent THEN no Test cases card SHALL show, and the QA phase 1 row (overall `caseVerdict`, cases file) SHALL render as today.
5. WHEN `caseReviews` is non-empty THEN the QA phase 1 row SHALL still render as today.
6. Case paths and notes SHALL render as text nodes only.
7. The Title column of design 06 SHALL be omitted (not served, NG5, DN1).
8. `.caseReviews` SHALL be read only in `reports/model.ts` (`seams.test.ts`).

### Requirement 6: Per-source-line gutter in the annotation view (docs-reports-ui DV7; S6, S8 R6, S9)

**User Story:** As the human annotating a document, I want a line number per source line, so that my note covers exactly the lines I meant.

#### Acceptance Criteria

1. WHEN a rendered depth-0 block holds elements with `data-sl="from-to"` (list item, table row, blockquote child block, code line) THEN the gutter SHALL show one line-number button per marked element, in document order, beside that element (design 14: list items 15, 16, 17 each numbered), `aria-label` "Line <n>" or "Lines <from> to <to>".
2. WHEN a paragraph has range `from-to` AND (count of rendered line breaks in its text, soft `"\n"` and hard `<br>`, + 1) equals (`to - from + 1`) THEN the gutter SHALL show one number per source line, line `from + k` starting after the k-th break, beside the start of that line's text (design.md fixes the layout).
3. IF a paragraph's break count + 1 differs from its range length (inline code span case) THEN the gutter SHALL show the block range only, as today; never guessed numbers.
4. IF a block has no `data-sl` and no paragraph line numbers (heading, rule, older daemon) THEN the gutter SHALL show one button per block, as today.
5. WHEN the human selects text THEN the range SHALL snap to the source lines of the smallest numbered units the selection touches (marked element, paragraph line, else block) (design 14 notes: "The highlight snaps to the whole source lines it covers").
6. WHEN a gutter button is activated by keyboard THEN Enter/Space SHALL set the range to its lines, Shift+ArrowUp/Down SHALL extend by one gutter button, Enter with a range SHALL open Add note (docs-reports-ui keyboard contract kept, finer steps).
7. WHEN a note's saved line range covers part of a block THEN only the gutter buttons and units inside that range SHALL show highlighted; notes saved with block ranges SHALL still highlight their whole block.
8. `data-sl` values SHALL be accepted only when they match `^\d+-\d+$` with `from <= to` inside the block's `data-l` range; any other value SHALL be ignored (treated as absent).
9. `parseBlocks` SHALL keep today's depth-0 `data-l` contract; `annotate/blocks.ts` SHALL be the only reader of `data-sl` (`seams.test.ts`); parsing SHALL stay on the inert `DOMParser` path.

### Requirement 7: Exact board drag refusal text from `BoardEntry.skips` (api-switch DN4; S7, S10)

**User Story:** As the human, I want a refused drag to name the stage the item really needs first, so that the board and the item page say the same thing.

#### Acceptance Criteria

1. WHEN a drag, Move to or mobile sheet target comes from `entry.moves` AND its verdict is `invalid-transition` AND `entry.skips` is present THEN its text SHALL equal the item-path text for the same type, from, to and skips: "Only after <previous>" computed with `entry.skips`, or "Not from <from>" when no previous stage exists.
2. IF `entry.skips` is absent (older daemon) THEN the text SHALL be "Not from <from>" (today).
3. A unit test SHALL check, over every type, from, to and skips combination the fixtures cover, that entry-path text equals item-path text.
4. `.skips` of `BoardEntry` SHALL be read only in `move/flow.ts` (`seams.test.ts`).

### Requirement 8: Fake daemon, compatibility, seams

**User Story:** As the foreman, I want this PR to merge alone and test against the real contract, so that ci-recorder can land beside it.

#### Acceptance Criteria

1. WHEN e2e runs THEN `web/e2e/fake` SHALL serve every datum above with the daemon's shapes, status codes and refusal bodies (api-gaps-2 design "Routes", "Reused refusals", "Text tables note"): thread `title` (stored from `open-thread`, `null` when none, 422 title refusals); human-viewer `unread` by the daemon rule (other actor's post after the viewer's mark; own post marks read); mark-read 200 `ReadMark`, never moving back, 400 `upTo`, 404 item or thread; reading an item never marks it; `findings`; `cap` 3; `caseReviews`; rendered attachments with `data-sl` marks byte-equal to daemon output for the fixture documents; `BoardEntry.skips` always emitted.
2. WHEN fixtures omit every new field THEN every page SHALL behave as before this spec (existing e2e unchanged and green).
3. WHEN `seams.test.ts` runs THEN each datum SHALL be read in its seam only (R1.11, R2.14, R3.3, R4.6, R5.8, R6.9, R7.4), with patterns design.md names.
4. WHEN main gains regenerated types (ci-recorder) THEN this branch SHALL merge main when told and stay green without hand-editing generated files.

### Requirement 9: Bundle budget

**User Story:** As the human, I want the first load to stay small without losing any feature.

#### Acceptance Criteria

1. WHEN the spec ends THEN the entry (index js + css + `theme-boot.js`, gzip 9, `check-size.mjs`) SHALL be ≤ 40 300 B; the 40 960 B cap SHALL not be edited.
2. No new static import or preload path on the entry or on an entry-loaded module SHALL be added without a coordinator ruling asked with numbers first.
3. New code SHALL live in the lazy chunk of the page that uses it: threads group (unread, mark-read), compose group (Title field), reports group (findings, cap meta, Test cases card), annotate group (gutter), item group (banner cap), confirm and dialogs groups (Override cap). Only R7 may touch entry code.
4. WHEN a group or route cap is exceeded by approved feature code or chunking overhead THEN it MAY be set to measured + 128 B, the commit quoting human ruling (a) verbatim; entry, duplication of code across chunks, or eager loading of gesture-only code SHALL be asked first. No requirement SHALL be trimmed for size.
5. No new dependency (no axe engine; existing a11y patterns).

### Requirement 10: Closeout evidence

**User Story:** As the foreman, I want deviation-removal, cap and requirement-to-test tables, so that I can self-approve (ruling c).

#### Acceptance Criteria

1. WHEN the spec closes THEN closeout.md SHALL list each removed deviation (threads-docs-ui DV1, DV3; docs-reports-ui DV1, DV2, DV3, DV7; api-switch DN4) with the unit and e2e test file and name that prove removal.
2. WHEN the spec closes THEN closeout.md SHALL carry a cap table (cap, start, end, final measured, reason) for every `check-size.mjs` cap touched, plus entry bytes at start and end.
3. WHEN the spec closes THEN closeout.md SHALL map every criterion R1.1-R10.4 to test name and file, or say why none.
4. WHEN the spec closes THEN closeout.md SHALL list new deviations (DN1 and any later) and every deviation from requirement text; the verdict ask SHALL carry the requirement-to-test table and an independent review.

Deviation -> proving test (proposed; tasks.md fixes names):

| Deviation | Req | Unit test | E2E test |
|---|---|---|---|
| threads-docs-ui DV3 | R1 | `web/src/threads/model.test.ts` "titleOf uses the served title, first line as fallback"; `web/src/threads/composer.test.tsx` "new thread sends a trimmed title, omits an empty one" | `web/e2e/threads.spec.ts` "new thread with a title shows it in the list and header" |
| threads-docs-ui DV1 | R2 | `web/src/threads/threads.test.tsx` "unread row and post states, none when absent"; `web/src/threads/model.test.ts` "mark read on open with newest post, row clears only on 200"; `web/src/threads/model.test.ts` "post arriving while hidden is marked read only when the tab becomes visible" | `web/e2e/threads.spec.ts` "unread thread marked read on open"; "mark-read failure keeps markers"; "post arriving in a background tab is marked read on return" |
| docs-reports-ui DV1 | R3 | `web/src/reports/model.test.ts` "roundRow finding counts, none when null" | `web/e2e/reports.spec.ts` "Code Review rounds show finding counts and round cap" |
| docs-reports-ui DV2 | R4 | `web/src/reports/reports.test.tsx` "Code Review card meta shows the served round cap, none when absent"; `web/src/item/stages.test.tsx` "Code Review stage title shows round of cap, plain title when cap absent" | `web/e2e/reports.spec.ts` "Code Review card shows the served round cap"; `web/e2e/stages.spec.ts` "03 Code Review · round 2 title shows round 2 of 3" |
| docs-reports-ui DV3 | R5 | `web/src/reports/model.test.ts` "case reviews in served order with folder and note" | `web/e2e/reports.spec.ts` "QA phase 1 shows the per-case review table" |
| docs-reports-ui DV7 | R6 | `web/src/annotate/blocks.test.ts` "data-sl lines and paragraph break rule, block range on mismatch" | `web/e2e/annotate.spec.ts` "gutter numbers each list item and code line; note on one list item" |
| api-switch DN4 | R7 | `web/src/move/flow.test.ts` "entry skips give the item-path refusal text" | `web/e2e/drag.spec.ts` "board drag refusal names the predecessor with skips" |

## Non-Functional Requirements

### Code Architecture and Modularity
- Each datum read in its seam only (R8.3); pages call seams, never the raw field.
- No client rule logic: unread, marks, cap and skips come from the daemon.
- Lazy-only daemon calls in lazy route modules beside `client/routes.ts`, pinned by `client/http.test.ts`.
- Write only `web/` (never `web/src/api`) and this spec dir.

### Performance
- Entry ≤ 40 300 B at end (R9.1); group and route caps per R9.4.
- Mark-read: at most one request per thread open or per served unread change, never on list render, hover or prefetch; no polling.
- Annotation gutter: per-line parsing once per rendered document, not per render pass; design.md states the cost on the 1 MiB fixture (api-gaps-2 measured +82-90 % HTML with marks).
- Drag: `perf.spec.ts` B7 (gesture start -> targets ≤ 180 ms) re-measured and recorded.

### Security
- Thread titles, case paths, notes and refusal texts as text nodes only; daemon HTML stays on the inert `DOMParser` + `MarkdownHtml` path.
- `data-sl` values numeric only (R6.8).
- No real user name, home path, hostname, private repo name or token-shaped literal in fixtures or tests.

### Reliability
- Unread and markers never optimistic (R2.7, R2.9); create and reply paths unchanged apart from `title`.
- Every datum absent -> today's behaviour (G2).

### Usability
- Design strings used exactly where designs 05, 06, 14 give them; otherwise plain one-line sentences.
- Unread state has a text alternative; gutter buttons keyboard reachable with names; no horizontal scroll at 1440/393/320 (`a11y.spec.ts` extended with the existing patterns).

### Test safety and tooling (binding)
- Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never the live Orca socket; never real `orca`, `claude`, `agy`, `opencode`; never human repos, `~/.gitconfig`, gh auth, SSH keys; no push to a real remote; loopback ephemeral ports only.
- Playwright headless only, browsers in a scratch dir inside the worktree; no visible window, the human's browsers or profiles; no desktop driving; no `sudo`, `osascript`, `security`, `sfltool`.
- pnpm only (`pnpm-lock.yaml`, `packageManager` pin; never npm/npx or `package-lock.json`; check-pm green). Web stays Preact.
- One build target dir; stop if free disk < 8 GiB; delete own temp files before worker_done.
- Commits: no co-author line; [comment-verbosity-ok] only per ruling (b).

## Notes for design

- design.md SHALL name the threads unread seam module, how R2.7 applies `ReadMark` (re-read the item or apply the confirmed `upTo`), and the R2.8 highlight lifetime.
- design.md SHALL list the surfaces showing finding counts (R3.1) after checking designs 03 and 06.
- design.md SHALL name the cap seam module (R4.6) and use the R4-T strings verbatim.
- design.md SHALL fix the per-line gutter layout for marked elements and multi-line paragraphs on desktop and mobile (R6.1, R6.2), and how selection maps DOM offsets to paragraph lines (R6.5).
- design.md SHALL give the Title field character count method (R1.5) and the refusal-to-field mapping (R1.6).
- design.md SHALL list each lazy chunk added or grown with its cap, and entry bytes before and after.
- design.md SHALL say how fake `data-sl` fixtures are produced from daemon output (R8.1).

## Deviations from inherited requirement text

- **DR1** api-gaps-2 closeout S8 names seam `reports/QaCard.tsx`; that path does not exist. The item-page `QaCard` lives in `web/src/item/stages.tsx` (tests `web/src/item/stages.test.tsx`). The goal puts per-case verdicts in Reports, so R5 targets `reports/model.ts` `reportRows` and `reports/ReportsTab.tsx`. The item-page `QaCard` is unchanged (NG8).
- **DR2** docs-reports-ui design names cap seam `item/confirm.tsx` `capText`; no `capText` exists and `confirm.tsx` is a gesture chunk, while the banner (`item/Notice.tsx`, item group) and the board Override (`move/dialogs.tsx`) also need the cap. R4.6: one shared cap module design.md names.
- **DR3** api-gaps-2 R2 seam "none yet": this spec adds it (R2.14).
- **DR4** Brief: "avoid editing those seam files" (`move/flow.ts` among them). R7 needs `move/flow.ts` (and its `ruleText` context). Resolved by Q1.
- **DR5** Goal: "the served round cap in the round-cap banner and Override text". Not delivered for the banner and Override text, by ruling Q5 O1: no design frame shows a cap there (R4-T T2-T10 unchanged). DV2 is removed through the Reports Code Review card meta (R4-T T1), plus the design 03 stage card title (T16, Q4 O2).

### New deviations (no design frame)

- **DN1** 06 Test cases "Title" column omitted: case title is not served (api-gaps Q10, NG5).

## Resolved questions

Foreman rulings on approval, msg_f95a132680d4 (verbatim):

1. [x] **Q1 Seam files.** "Q1: yes, move/flow.ts and text/rules.ts for R7 only (the seam line was stale)." DR4 resolved.
2. [x] **Q2 Unread post highlight.** "Q2: O1 (post highlights stay until another thread opens, the tab is left or the page reloads; row marker clears on the 200)." Folded into R2.8.
3. [x] **Q3 Cap strings.** "Q3: do not reword the shipped sentences. Take each existing string as merged in docs-reports-ui and api-switch and only make it use the served cap: where a text already implies the number (for example 'has <n> rejections'), add the cap only if the sentence shipped with a literal cap or the design shows one (06 'Round cap 3' -> 'Round cap <cap>'). If a string has no cap today and no design frame shows one, leave it unchanged. List in requirements exactly which strings change, old -> new; anything beyond number substitution comes back to me." Folded into R4 and table R4-T.
4. [x] **R2 newest shown and visibility.** "Also for R2: 'newest shown' means the newest post the daemon served for that thread at open; a post that arrives while the thread is open is marked read only when it is rendered while the tab is visible (document.visibilityState), not while the tab is in the background: state that as a criterion with a test." Folded into R2 "Newest shown" and R2.5.
5. [x] **Deviations.** "DN1, DR1, DR2 accepted."
6. [x] **Q4 Code Review stage card cap.** Foreman msg_88db1a9c06dd: "Q4: O2, because design 03 shows it: stage card title 'Code Review · round <n> of <cap>' when the cap is served (n = latest round), today's title when it is absent; same for the QA card only if design 03 shows a round there (say which frames)." Folded into R4.7, R4-T T16; T17 unchanged (no QA round in design 03).
7. [x] **Q5 Cap in banner and Override text.** Goal text asked for the served cap in the round-cap banner and Override text. Foreman msg_88db1a9c06dd: "Q5: O1. The cap appears where the designs show it and nowhere else; my goal line was loose and the designs win. Record 'banner and Override text' as not changed because no design frame shows a cap there; DV2 is removed through the Reports meta." Recorded as DR5.
