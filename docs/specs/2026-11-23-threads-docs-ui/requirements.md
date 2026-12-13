---
status: approved
createdAt: 2026-11-23T14:16:51Z
updatedAt: 2026-11-23T14:23:05Z
approvedAt: 2026-11-23T14:23:05Z
---

# Requirements: Threads and attachments (item page)

**Spec ID:** 2026-11-23-threads-docs-ui
**Author:** architect worker, task_dd5287a0e710; revision task_47f956c0b26c

## Introduction

Breakdown W3, part A (gate ruling Q1: two spec runs). `web/` only, on merged web-shell (#13), board-ui (#15), item-form (#17). Builds the item page parts for threads and attachments: Threads tab (05), Attachments card and uploads (03), description images on the edit form (07, item-form DV1). Docs, approvals, annotation and reports move to spec docs-reports-ui (section "Deferred to spec docs-reports-ui"), dispatched after this PR merges. Every new tab or panel loads behind `import()` with its own cap. Every state, desktop + mobile, light + dark, keyboard + screen reader.

Contracts built on: web-shell `design.md` (`live.ts`, `client/routes.ts` incl. `upload`, `attachmentUrl`, `render`, `command`, `action`; `ui/*`; router; fake server), board-ui `design.md` (DS8 `text/*` tables, DS10 `useItem`, DS12 toasts, DS16/DS18/DS19 lazy route + prefetch + size check, DV7a, DV10a), item-form `design.md` (DS1 lazy pattern, DS5 `Keys`, DS8 leave guard, DS9 error mapping, DS11 `MarkdownEditor` + `ui/MarkdownHtml.tsx` single HTML path, DS18 per-group and per-route caps), engine-api (routes below, `Error`/`ErrorDetail`, `Applied`), model-rules (threads, attachments, rule errors), generated `web/src/api/*.ts` (read-only).

Merged API used (no new route): `GET /api/items/{id}` (`ItemView`: `threads`, `attachments`, `flags`, `writable`); `POST /api/items/{id}/uploads` -> `Staged` (type and size limits enforced by the daemon); `GET .../attachments/{at}` (bytes, cookie auth, same origin; images inline, other types `Content-Disposition: attachment`); `POST .../commands`: `open-thread`, `reply`, `resolve-thread`, `reopen-thread`, `add-attachment`, `edit-description`.

Design inputs: `design/INDEX.md` 03 (Attachments), 05 (all states), 07 (Description image states), each with Notes PNG; sources `design/screens/item/build/p3_detail.py`, `p5_threads.py`, `shell.py`, `design/screens/board/build/screens.py` (`FORMS`); components 06.2 Thread, 06.3 Markdown, 06.4 Markdown editor, 05.2 Tabs, 07.*, 08.*.

## Alignment with Product Vision

- K2, K13: threads on an item; a new comment opens a thread, replies stay in it.
- K8: Done/Abandoned freeze threads and uploads; views stay readable.
- K14: UI uses existing routes and commands only.
- K18: every new tab/panel lazy, entry chunk unchanged beyond route stubs, caps enforced.
- K23: posts and replies are markdown; rendering by daemon only, never a client markdown renderer.
- K24: image paste/drop/button on posts and description; images under the posting message and in Attachments.
- K26: post authors show agent logo, name dropped beside it.
- K25 (annotation), K5/K6 (reports), K10/K11 (docs, approvals): spec docs-reports-ui.
- Ruling 2026-11-17 "Approved": designs 2.1 are visual contract. Rulings > designs > proposal.

## Goals

- **G1.** Threads tab: list, open thread, new thread, reply, resolve, reopen per 05, every state.
- **G2.** Uploads: images on new thread and reply (paste, drop, button), files and images on Attachments card, images in description on the edit form (07 DV1 closed on edit; create per Q3 ruling).
- **G7.** Loading, empty, error, read-only, offline states; desktop + mobile; keyboard + screen reader; light + dark.
- **G8.** Each new tab/panel is its own lazy group with a cap in `check-size.mjs`; entry <= 40 960 B, existing caps unchanged.
- **G9.** Web CI job steps pass locally (pnpm); every owned state in Playwright (headless, scratch browsers), desktop + mobile.
- **G10.** Overview gains the Attachments card (attachments part of board-ui DV10a closed).
- **G11.** No uploaded file can run script in the page: display only through the sanitised path, proven by test.

## Non-goals

- **NG1.** Assignee and Start controls, liveness, Assignments tab, header More (…), "Tasks n of m" and Tasks live progress (08, DV7b, DV8, DV10b, DV13b, DV13d). W4.
- **NG2.** Project page (11), system status (12), Needs you (10). W4.
- **NG3.** P11 agent matrix.
- **NG4.** Rust, `crates/`, `Cargo.*`, hand edits to `web/src/api/*.ts`. Missing or wrong route/type -> open question, never a workaround.
- **NG5.** board-ui / item-form waiting-on-API deviations (DV2, DV3, DV11, DV12, DV15, D1, form DV3, DV4, DV7). api-gaps (P53) fixes them. Seam files `text/labels.ts`, `board/filters.ts`, `item/pr.ts`, `item/seal.ts`, `item/lww.ts`, `move/flow.ts`, `form/locks.ts` not edited.
- **NG6.** Client markdown rendering, sanitising or syntax highlighting. Daemon renders (`/api/render`, `bodyHtml`, `descriptionHtml`).
- **NG7.** Client rule logic: who may post or resolve; file type and size limits; media types. Daemon decides; UI shows refusals.
- **NG8.** Revoke merge, waive case, upload-doc/submit-doc, record-* commands (agent or foreman actions; no design frame for a human UI).
- **NG9.** Item cite picker in the composer: 05 shows cites only on posted messages. Composer sends `cites: []`.
- **NG10.** Raising any existing bundle cap.
- **NG11.** Docs tab, doc approvals, Approvals panel editing, annotation view, Reports tab, Specifying / Code Review / QA stage cards, header Review <doc> / Approve merge / Override (04, 06, 14; board-ui DV7a docs/reports part, DV9, DV10a stage cards, DV13a). Spec docs-reports-ui, text kept in the deferred section.

## Decisions settled here

- **D1. Thread turn from data only.** "Your turn" + Waiting on you chip from `flags` with reason `thread-turn: <thread id>`. "<agent>'s turn" when the latest non-system post is the human's with `needsReply: true` (a read of post data, no rule). Otherwise no turn label.
- **D2. No unread state.** API has no read tracking; 05 "Unread" row and post styles not built (deviation, Q5a).
- **D3. One upload path.** Uploads go through `client.upload` (fetch). Fetch reports no upload progress, so the strip shows "Uploading · <size>" with an indeterminate progress state, not "64% of 212 KB" (deviation, Q5e). Pasted images show name + size, no local thumbnail (CSP `default-src 'self'` blocks `blob:`).
- **D4. Image in a post.** Upload -> `Staged`; post sends `images: NewAttachment[]` (`name` = file name, `Staged` hash/size/lines/media). Images render under the post from `PostView.images` via `attachmentUrl`. Body markdown is not changed (attachment id unknown until the post applies).
- **D5. Image in description (edit only, Q3 ruling).** Upload -> `add-attachment` at once -> `Applied.itemView` -> attachment with that hash -> insert `![<name>](<attachment id>)` at the cursor. The attachment stays on the item even if the form is then discarded (stated in helper text).
- **D9. Thread in URL.** Open thread = `/items/<id>/threads?thread=<thread id>`; new thread = `?thread=new`. Reload and back restore it. Mobile list and open thread are separate screens (05 Mobile).
- **D11. Thread title (Q2 ruling).** Title = first line of the first post's text (text content of `bodyHtml`, CSS-truncated). New thread has no Title field (deviation).
- **D12. Attachment activation in PR A.** Image -> full-size overlay (R6.4). Markdown and every other file -> download (`<a href={attachmentUrl} download={name}>`); the annotation view comes with docs-reports-ui. `/items/:id/attachments/:at` keeps its W1 placeholder and nothing in PR A links to it.
- **D13. Sanitised display path.** Uploaded content reaches the page only as: `<img src={attachmentUrl}>` for attachments whose `media` is png, jpeg, gif or webp; a download link for every other attachment; daemon HTML through `ui/MarkdownHtml.tsx`. Never `innerHTML` of bytes, `iframe`, `object`, `embed`, `data:` or `blob:` URLs, or a link that navigates to a non-image attachment.

## Requirements

### Requirement 1: Tabs, routes, lazy groups

**User Story:** As the human, I want Threads as an item tab that opens fast, so that the board and item budgets hold.

#### Acceptance Criteria

1. WHEN the item page renders on desktop THEN tabs SHALL be Overview, Threads (count = threads), History, per 03/05; WHEN mobile THEN a tab row SHALL show Overview and Threads, with History staying at the end of Overview (threads part of board-ui DV7a closed).
2. WHEN the tab shell renders THEN Docs and Reports tabs SHALL be absent (no link, no empty placeholder tab) until spec docs-reports-ui; direct URLs `/items/:id/docs|reports|assignments` and `/items/:id/attachments/:at` SHALL keep today's behaviour.
3. WHEN `/items/:id/threads` opens THEN the Threads view and every module only it imports (incl. CSS) SHALL load by `import()`; the Attachments card and the upload module SHALL each load by `import()`; the entry chunk SHALL gain only route stubs.
4. WHILE the Threads chunk loads THEN the tab panel SHALL show its skeleton (`aria-busy`) under the loaded item header; IF the chunk fails THEN "Can't load this tab" + Retry, memo cleared on rejection (item-form DS1 pattern). The Attachments card SHALL follow the same pattern inside its card.
5. WHEN pointer enters or focus lands on the Threads tab link THEN its chunk SHALL prefetch at most once per session; failed prefetch swallowed. No idle prefetch (B8 unchanged).
6. WHEN `check-size.mjs` runs THEN each new lazy group SHALL have its own cap and `/items/:id/threads` its route sum line (Q4 ruling); a dynamic entry without a cap SHALL fail the check.

### Requirement 2: Thread list (05 Thread list, No threads yet)

**User Story:** As the human, I want every topic on an item as its own thread, so that discussions stay apart.

#### Acceptance Criteria

1. WHEN Threads opens AND threads exist THEN desktop SHALL show the list (left, 440 px) and on the right the open thread or "Pick a thread" empty state; mobile SHALL show the list alone.
2. WHEN a row renders THEN it SHALL show title (D11), excerpt "<author>: <latest post text>", post count, and turn chip per D1; rows SHALL sort by latest post `at` descending, then thread id.
3. WHEN resolved threads render THEN they SHALL show the Resolved state and sort after open threads.
4. WHEN no threads exist THEN the page SHALL show "No threads yet" / "Ask a question or leave a decision here. Each comment starts its own thread and the assignee is notified." (mobile: shorter body per 05) with Primary "Start a thread", hidden when read-only (R9).
5. WHEN "New thread" or "Start a thread" is activated THEN the URL SHALL become `?thread=new` (D9).

### Requirement 3: Open thread and reply (05 Open thread, Agent's turn, Reply failed, formatting, preview)

**User Story:** As the human, I want to read a thread and reply in markdown, so that agents get my answer.

#### Acceptance Criteria

1. WHEN a thread opens THEN header SHALL show title, "<n> posts", turn per D1, Resolve action (R5); posts SHALL render in `at` order: Human ("You"), Agent (avatar/logo per K26, "<agent> · <model>", desktop meta "<handle> · <time>", mobile time only), System (meta "<time> · daemon"); body via `ui/MarkdownHtml.tsx` from `bodyHtml`; "No reply needed" mark when an agent post has `needsReply: false`; Item cite links for `cites`; images per R6.4.
2. WHEN the composer renders THEN it SHALL reuse the item-form markdown editor (Write/Preview, toolbar, `POST /api/render` preview with `item` = id), a "No reply needed" checkbox (sends `needsReply: !checked`), and Primary "Reply" disabled while empty or an upload is in flight.
3. WHEN Reply is activated THEN the page SHALL append the post at once in Sending state, clear the composer, and send `reply { thread, post }` with one idempotency key per Reply action.
4. WHEN the daemon answers 200 THEN the post SHALL leave Sending and the thread SHALL take `Applied.itemView` (DS10 `set`).
5. IF the reply fails by network, offline or 5xx THEN the post SHALL stay in place in Failed state with "Couldn't send. Retry"; Retry SHALL resend with the same key; a `replayed: true` 200 SHALL count as success.
6. IF the reply is refused by a rule THEN the post SHALL leave the list, the composer SHALL get its text back, and the refusal text (`text/rules.ts`, fallback `Error.message`) SHALL show above the composer.
7. WHEN an event for the item arrives THEN posts SHALL update (DS10) without losing the composer draft, scroll position, or Sending/Failed posts.
8. WHEN the user switches threads THEN each thread's unsent draft SHALL be kept for the page lifetime.

### Requirement 4: New thread (05 New thread)

**User Story:** As the human, I want to start a thread with my first message, so that a new topic gets its own place.

#### Acceptance Criteria

1. WHEN `?thread=new` renders THEN it SHALL show the New thread card with the composer, helper "Every new comment starts its own thread.", no Title field (D11), and Primary "Post".
2. WHEN Post is activated THEN the page SHALL send `open-thread` (`NewPost`) with one key per action, Post busy; on 200 the URL SHALL become `?thread=<new thread id>` (thread whose first post matches, from `Applied.itemView`).
3. IF Post fails THEN the card SHALL keep its content, show the error (R3.5/R3.6 mapping) and Retry with the same key.

### Requirement 5: Resolve and reopen (05 Resolved, item Done)

**User Story:** As the human, I want to close a settled thread and reopen it if needed, so that open questions stand out.

#### Acceptance Criteria

1. WHEN an open thread renders AND the page is writable (R9) THEN header SHALL show "Resolve"; activation SHALL send `resolve-thread { thread, note: null }`.
2. WHEN a thread is resolved THEN header SHALL show Resolved with "Resolved by <actor> · <time>" and the composer SHALL be read-only (amended 2026-12-12, it_9bb2e7d601, P156: a resolved thread shows no composer; an unsent reply is kept and shown again after Reopen); WHEN writable THEN "Reopen" SHALL send `reopen-thread`.
3. IF resolve or reopen is refused (e.g. `actor-not-allowed`, `thread-resolved`) THEN an Error toast SHALL show the rule text; the thread SHALL stay as the daemon reports.

### Requirement 6: Uploads in the composer (05 Image pasted, upload failed, posted with an image)

**User Story:** As the human, I want to paste or drop a screenshot into a reply, so that agents see what I see.

#### Acceptance Criteria

1. WHEN an image is pasted, dropped, or chosen with the toolbar image button THEN the composer SHALL upload it at once (`POST /uploads`, `Content-Type` from the file) and show an Image upload row "Uploading · <size>" with an indeterminate progress state (D3).
2. IF the upload fails THEN the row SHALL show Failed with the daemon reason ("<size> · limit is <limit>" from `too-large {limit}`, `image-rejected` text, or "Couldn't upload.") and Retry + Remove; composer text SHALL stay.
3. WHEN an upload succeeds THEN the row SHALL show done; Reply/Post SHALL send it in `images` (D4); Remove SHALL drop it before sending.
4. WHEN a post has `images` THEN each SHALL show as an Image thumb (`<img src={attachmentUrl}>`, `alt` = attachment name) with caption "<name> · <size>"; activation SHALL open it full size in an overlay (Escape closes, focus returns).
5. WHEN the composer is read-only THEN paste and drop SHALL do nothing.
6. WHEN any file is chosen, pasted or dropped THEN the client SHALL send it without checking type, extension or size; every limit SHALL come only from the daemon's refusal (`too-large`, `image-rejected`, `attachment-too-large`, `bad-request`), shown with its numbers from the response.

### Requirement 7: Attachments card (03 Attachments)

**User Story:** As the human, I want every file and image of an item in one list, so that I find a report or screenshot fast.

#### Acceptance Criteria

1. WHEN Overview renders AND `attachments` is non-empty THEN an Attachments card SHALL list each: icon by `media`, name, size, author, time, and origin ("from thread <title>" link to `?thread=<id>` when `origin.post`), newest first.
2. WHEN an attachment is activated THEN it SHALL follow D12: image -> full-size overlay (R6.4); markdown and any other file -> download from `attachmentUrl`.
3. WHEN "Add file" is activated (writable only) THEN a file chooser SHALL upload the file then send `add-attachment` (`Staged` + file name), with the R6.1/R6.2/R6.6 row states inside the card.
4. WHEN `attachments` is empty THEN the card SHALL show "No attachments yet." with "Add file" when writable.
5. WHEN an attachment or image is displayed anywhere (card, post, overlay, description) THEN it SHALL go only through the D13 sanitised path.

### Requirement 8: Description images on the edit form (07 Description · image pasted, uploading / upload failed)

**User Story:** As the human, I want to paste a screenshot into an item description, so that the agent sees it with the task.

#### Acceptance Criteria

1. WHEN the item-form editor runs on `/items/:id/edit` THEN image button, paste and drop SHALL upload per R6.1/R6.2/R6.6 and, on success, add the attachment and insert its markdown at the cursor (D5); helper SHALL read "Markdown. Paste or drop images." (07).
2. WHEN the editor runs on `/items/new` THEN the image button SHALL be disabled with helper "Add images after the item is created." from the form text table (`form/text.ts`), and paste/drop of files SHALL leave the text unchanged (Q3 ruling).
3. WHEN upload code is first needed THEN it SHALL load by `import()`; the form group SHALL gain only the trigger and the create helper (form group headroom 630 B: 15 754 of 16 384).

### Requirement 9: Read-only and connection states

**User Story:** As the human, I want frozen items to stay readable and offline input kept, so that nothing is lost or changed by mistake.

#### Acceptance Criteria

1. IF status is Done or Abandoned THEN threads, composer, Resolve/Reopen, uploads and "Add file" SHALL be read-only, with no action buttons; threads and attachments SHALL still render (05 Resolved, item Done).
2. IF `view.writable` is false THEN the same controls SHALL be read-only with Info "This item is on another login's board. It can't be changed here."
3. WHILE shell `writable` is false THEN send buttons (Reply, Post, Add file, Resolve, Reopen) SHALL be disabled with hint "Reconnect to send."; drafts and selected files SHALL be kept; nothing SHALL send automatically on reconnect.
4. IF the response is 401 THEN shell session-ended flow SHALL run; drafts SHALL stay in memory.
5. IF a composer or new-thread card holds unsent text AND the user leaves (link, back, tab change, close) THEN the item-form leave guard (DS8) SHALL ask "Discard changes?".

### Requirement 14: Text tables

**User Story:** As a developer, I want every API value's English in one place, so that new API variants fail the build, not the page.

#### Acceptance Criteria

1. WHEN a `MediaType`, `ThreadStateView` or `ActorView` value is shown THEN its text SHALL come from an exhaustive `switch` ending in `assertNever`.
2. WHEN refusal text is shown THEN it SHALL come from existing `text/rules.ts` `ruleText` (already exhaustive), fallback `Error.message`.
3. WHEN text used only by a lazy group is added THEN it SHALL live in that group, not the entry chunk; design strings used verbatim.

### Requirement 15: Accessibility

**User Story:** As a keyboard or screen-reader user, I want threads and attachments usable without a mouse.

#### Acceptance Criteria

1. WHEN tabs render THEN they SHALL be links with `aria-current="page"` on the active tab; thread list rows SHALL be reachable by Tab with visible focus.
2. WHEN a thread renders THEN posts SHALL be a list of `article`s labelled "<author>, <time>"; Sending/Failed SHALL be announced via a polite live region; new posts from events SHALL be announced politely only for the open thread.
4. WHEN an overlay (image, Discard) closes THEN focus SHALL return to its trigger.
5. WHEN images render THEN `alt` SHALL be the attachment name; upload rows SHALL expose progress with `role="progressbar"` (indeterminate) and failures with `role="alert"`.
6. WHEN pages render at 1440, 393 and 320 px THEN there SHALL be no horizontal page scroll (code blocks scroll inside their box); light and dark SHALL match 05 Dark frames.

### Requirement 16: Budgets and tests

**User Story:** As the human, I want the cost of each new view measured, so that K18 holds.

#### Acceptance Criteria

1. WHEN the first implementation task lands THEN it SHALL build empty lazy shells for the Threads tab, the Attachments card and the upload module and report measured entry, group and route bytes in the journal before any feature task.
2. WHEN `pnpm run build` runs THEN `check-size.mjs` SHALL pass with entry <= 40 960 B, item group <= 9 630 B, form group <= 16 384 B, `/board` and `/items/:id` <= 53 248 B, form routes <= 57 344 B, each new group and `/items/:id/threads` under the cap ruled at the design gate.
3. WHEN the Threads chunk is warm THEN tab click -> panel painted SHALL meet a budget set in design.md (B10 pattern), asserted in `perf.spec.ts`.
4. WHEN unit tests run THEN Vitest SHALL cover: D1 turn, D11 title, thread sort, upload state machine, refusal -> row text mapping, D13 display choice per `MediaType`.
5. WHEN e2e runs THEN Playwright (headless, both projects) SHALL cover every 05 state (except Unread styling, D2), 07 Description image states on edit and the disabled image button on create, 03 Attachments card, lazy load + chunk error + Retry, prefetch on intent, offline, read-only (Done, other login), keyboard-only reply; a script/handler payload in a post body proven inert; every test fails on console error or CSP violation.
6. WHEN e2e runs THEN a test SHALL upload an SVG containing `<script>` and `onload` handlers and an HTML file containing `<script>`, both as post image and as Attachments file, and SHALL prove that no script runs in the page (`window` marker unset, no CSP violation from page origin script, no navigation): each shows as a refusal, an `<img>` thumb, or a download link only.
7. WHEN the PR is ready THEN every web CI job step SHALL pass locally (pnpm), recorded in journal.

## Non-Functional Requirements

### Code Architecture and Modularity
- New dirs `web/src/threads/` (Threads tab) and `web/src/attach/` (upload module, Attachments card, image overlay), each a lazy group; shared editor and HTML insertion reused from `form/MarkdownEditor.tsx` and `ui/MarkdownHtml.tsx` (moved to shared, not forked).
- All API access through `client/routes.ts`; `import type` from `../api` only. No edits to seam files listed in NG5.
- One CSS file per component, `px-` prefix, tokens only. No new runtime dependency.

### Performance
- Headroom today: entry 196 B (40 764 / 40 960), item group 375 B (9 255 / 9 630), `/items/:id` route 3 229 B (50 019 / 53 248), form group 630 B (15 754 / 16 384). Tab link, Threads loader and Attachments card loader must fit these; new caps proposed with measured numbers at the design gate (Q4 ruling).
- No polling; no request on idle.
- Preview render debounced 400 ms, single flight (item-form DS11).

### Security
- Only daemon HTML (`bodyHtml`, `descriptionHtml`, `/api/render`) inserted as HTML, through `ui/MarkdownHtml.tsx` only; all other strings as text. CSP `default-src 'self'` holds (no `blob:`, no `data:`).
- Uploaded files displayed only through D13; SVG/HTML upload test (R16.6).
- No client type, extension or size check (R6.6).
- Every write carries an idempotency key; writes gated by shell `writable`.

### Reliability
- A failed or refused post never disappears silently: Failed stays with Retry, refusal returns text to the composer.
- Retry never posts twice (same key; `replayed` treated as success).
- Unknown future enum variants fail `tsc`, not runtime.

### Usability
- Designs followed exactly; every gap recorded in design.md as a one-line deviation (D2, D3, D11, D12, Q3 create helper).

### Standing rules (copied into every task in tasks.md)
- Write only under `web/` and this spec dir. No Rust. Never hand-edit `web/src/api/*.ts`. Avoid editing `text/labels.ts`, `board/filters.ts`, `item/pr.ts`, `item/seal.ts`, `item/lww.ts`, `move/flow.ts`, `form/locks.ts` (api-gaps switches them).
- pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green. Preact stays.
- Bundle: entry <= 40 960 B (nothing new beyond route stubs); `/board`, `/items/:id` <= 53 248 B; form group 16 384 B; every new tab/panel behind `import()` with its own cap (measured + margin, set after the design gate). Raising an existing cap is a human decision asked with measured numbers and options; never edit an existing cap without the human ruling quoted in the commit.
- Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`; never connect to live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
- Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's installed browsers or profiles; never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use); no command that can raise an OS auth/permission dialog (sudo, osascript, security, sfltool).
- Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push to a real remote.
- Disk: one build target dir; stop if free space < 8 GiB; delete own temp files (scratch dirs, /tmp dirs, containers, volumes) as soon as unneeded and before worker_done; never touch another project's or a running worker's files.
- No real user name, home path, private repo name or token-shaped literal in committed files. Commits without co-author lines.

## Rulings at the requirements gate (foreman, 2026-11-23)

1. [x] **Q1 Split -> two spec runs.** This run = PR A only: R1 (tab shell + Threads tab + attachments route as PR A needs it), R2-R9, and their parts of R14-R16. R10-R13 moved to "Deferred to spec docs-reports-ui"; foreman dispatches that run after PR A merges. Docs and Reports tabs absent until then, not placeholders.
2. [x] **Q2 Thread title -> O1.** Title = first line of first post (D11), deviation. Foreman adds thread title to api-gaps.
3. [x] **Q3 Description images on create -> O1.** Edit form only; on create the image button is disabled with helper text from a text table (R8.2).
4. [x] **Q4 Budget accounting -> O1.** New routes and groups get caps proposed with measured numbers at the design gate; no existing cap raised.
5. [x] **Q5 API gaps -> O1.** a (unread), b (finding count), c (round cap value), d (per-case review verdicts) go to the api-gaps backlog (b-d apply to docs-reports-ui). e (upload progress) stays a deviation with an indeterminate progress state (D3).
6. [x] **Uploads (added at gate).** File type and size limits come only from the daemon's refusal (R6.6); attachment and image display only through the sanitised path (D13, R7.5); a test proves an SVG or HTML upload cannot run script in the page (R16.6).

## Deferred to spec docs-reports-ui

Kept verbatim from the gate draft for the next run. Ids are that draft's; the next run renumbers as it needs.

### Goals

- **G3.** Docs tab for Spec items: Requirements, Design, Tasks rendered by daemon, doc header with approval record, Approve in UI per 04.
- **G4.** Annotation view `/items/:id/attachments/:at` per 14: highlight lines, draft notes, Request changes, read-only.
- **G5.** Reports tab per 06: review rounds, QA phases, cases, run results, reports rendered.
- **G6.** Overview gains Attachments card, Specifying / Code Review / QA stage cards, editable Approvals panel; header gains Review <doc>, Approve merge, Override (board-ui DV7a, DV9, DV10a, DV13a closed). (PR A delivers the Attachments card part as G10.)

### Decisions

- **D6. Approve in UI.** `approve-doc { doc, hash: DocState.current, via: "ui", quote: null }`. Exactly what the merged API accepts from the web channel (`via_ok(Ui, Ui)`); approver identity follows the daemon (human ruling).
- **D7. Request changes = annotation view only** (04 notes, 14). Doc header "Request changes" navigates to `/items/<id>/attachments/<doc attachment id>`.
- **D8. Note delete Undo.** Delete hides the card and shows toast "Note deleted" + Undo for 6 s; `delete-note` sends when the toast ends or the page is left; Undo sends nothing.
- **D10. Override reason** in a Dialog (>= 640 px) / BottomSheet with required-by-daemon reason field (07.1 pattern of transition dialogs); refusal shown under the field.

### Requirement 1 parts

1. WHEN the item page renders on desktop THEN tabs SHALL be Overview, Docs (Spec items only, `docs` non-null), Threads (count = threads), Reports (count = review reports + QA reports), History, per 03/04/05/06; WHEN mobile THEN a tab row SHALL show Overview, Docs (Spec), Threads, Reports, with History staying at the end of Overview (board-ui DV7a closed).
6. IF the item is a One-Off THEN `/items/:id/docs` SHALL show "This item has no spec docs." with link to Overview.

### Requirement 10: Docs tab (04 all states)

**User Story:** As the human, I want to read each spec doc and approve it in the UI, so that the item moves on without the CLI.

#### Acceptance Criteria

1. WHEN Docs opens THEN a doc switcher SHALL show Requirements, Design, Tasks with letter and pip from `docs[i].gate`; default doc SHALL be the first `pending-review` doc, else the last non-missing, else Requirements; choice SHALL live in the URL (`?doc=requirements|design|tasks`).
2. WHEN the chosen doc has a current version THEN the page SHALL fetch `.../attachments/<spec-doc attachment whose hash = current>/rendered` and insert `html` via `ui/MarkdownHtml.tsx`; loading skeleton; failure "Couldn't load this doc." + Retry.
3. WHEN the doc header renders THEN it SHALL show state (Draft, Pending review, Approved, Approved verbally, Changed after approval, Changes requested) and record line from `DocState` + `approval` + `submissions`: "Submitted by <actor> · <age>", "Approved by you · <time> · in the UI · hash <7>", "Approved by foreman for you · quote: “<quote>” · <time>", "Approved by foreman · auto approve · <time>", "You requested changes with <n> notes · <time> · open the notes" (link to R12 view), per 04.
4. WHEN state is Pending review AND writable THEN header SHALL show Primary "Approve" and Secondary "Request changes" (D7).
5. WHEN Approve is activated THEN the page SHALL send D6 `approve-doc` with one key per action; on 200 the pip and header SHALL update from `Applied.itemView`; refusals (`doc-hash-mismatch`, `doc-order`, `human-only`) SHALL show as Error banner in the header with rule text; network failure keeps Approve with Retry (same key).
6. WHEN gate is `missing` THEN the doc area SHALL show an empty state "<Doc> comes after <previous doc>" / 04 body, with Secondary "Open <previous doc>" (Tasks: 04 copy verbatim); Requirements missing: "No requirements yet." without action.
7. WHEN the rendered doc is clicked (desktop) THEN the annotation view for that doc version SHALL open (04 notes).

### Requirement 11: Approvals panel and header actions (04 Editing Auto Approve, 03 PR · merge waits, 06 Round cap)

**User Story:** As the human, I want to change gates and grant merges from the item page, so that I control what waits for me.

#### Acceptance Criteria

1. WHEN a Spec item's side panel renders AND writable THEN Auto Approve SHALL be a multi-select (Menu desktop, BottomSheet with Save/Cancel mobile) and Auto Merge a `Toggle`; changes SHALL send `set-auto-approve` / `set-auto-merge` on Save (menu close on desktop, Save on sheet), one key per action; refusal reverts to the daemon value with Error toast (board-ui DV9 closed).
2. WHEN `flags` has `waiting-human` with `doc-approval: <doc>` THEN header SHALL show Primary "Review <doc>" linking to `/items/<id>/docs?doc=<doc>` (DV13a).
3. WHEN `flags` has reason `merge-permission` AND writable THEN header SHALL show Primary "Approve merge"; activation SHALL send `grant-merge` (one key); success toast "Merge approved."; refusal Error toast.
4. WHEN `flags` has reason `round-cap: <stage>` AND writable THEN header SHALL show Danger "Override" opening D10; Warning banner "Third rejection from <stage>" / "The foreman decides: override with a reason, or move the item back to Planned." with link "Open <report name>" (06).
5. WHEN Overview renders for status Specifying, Code Review or QA THEN its stage card SHALL show per 03: Spec docs (one row per doc with pip and state), Code Review (round n, reviewer, verdict, link to report), QA (phase, author, reviewer, verdict, latest run head) (DV10a).

### Requirement 12: Annotation view (14 all states)

**User Story:** As the human, I want to highlight lines of a markdown file and leave notes, so that agents know exactly what to change.

#### Acceptance Criteria

1. WHEN `/items/:id/attachments/:at` opens for a markdown attachment THEN the page SHALL render `.../rendered` (`lines` true, `data-l` spans) with a source line gutter, title = file name, doc pip for spec docs, notes panel from `.../notes`; non-markdown -> "This file can't be annotated." with download link; unknown -> not-found state.
2. WHEN the user selects text (desktop) or long-presses (mobile) THEN the highlight SHALL snap to the whole `data-l` ranges covered and a Selection bar SHALL offer "Add note" (mobile: docked bottom); Escape clears.
3. WHEN "Add note" is activated THEN a note editor (markdown editor, R3.2 reuse) SHALL open; Save SHALL send `add-note { target, lines, body }`; the note card SHALL show its number on card and highlight.
4. WHEN a draft note card renders (own, `state: "draft"`) THEN Edit SHALL send `edit-note`, Delete SHALL follow D8; sent notes SHALL show "Sent" and no actions.
5. WHEN draft notes exist AND writable THEN a Request changes bar SHALL show "<n> notes" and Primary "Request changes"; activation SHALL send `request-changes { target }` (Sending state); on 200 show Sent: "Changes requested. Agents watching <id> were notified." + CLI line `pernix item notes <id> <file>` (copyable); spec doc pip turns changes requested.
6. IF Request changes is refused (`no-notes`, `human-only`, `note-sent`) THEN banner SHALL show rule text; notes stay drafts.
7. WHEN the file is a custom markdown attachment THEN the view SHALL behave the same without doc pip and header actions (14 Custom markdown file).
8. WHEN item is read-only (R9) THEN highlights and notes SHALL show, nothing can be selected for notes, added or sent (14 Read-only).

### Requirement 13: Reports tab (06 all states)

**User Story:** As the human, I want every review and QA report on the item, so that I see why it moved back or forward.

#### Acceptance Criteria

1. WHEN Reports opens THEN desktop SHALL show a left column (480 px) with Code Review card (one row per `review.rounds`: "Round <n>", reviewer, verdict result chip, report name + time) and QA card (phase 1: case author, case reviewer, `caseVerdict`, cases file; phase 2: one row per `qa.runs`: run n, runner, "Head <7>", result), and on the right the selected report rendered (`.../rendered`); default = latest report; selection in URL (`?report=<at>`).
2. WHEN a QA run is selected THEN the right side SHALL show "QA run <n> · head <7>" with summary "<p> pass · <f> fail · <b> blocked · <w> waived" (counts of `cases`) and a table Case / Result / Fail class / Note (waiver reason + follow-up cite); mobile SHALL stack rows (id + result first).
3. WHEN no review round and no QA data exist THEN Reports SHALL show "No reports yet" / "Code Review and QA reports show here once agents attach them."
4. WHEN a round has no report yet (`report: null`) THEN its row SHALL show "Running" and no link.

### Requirement 14-16 parts

- R14.1 values: `DocGate`, `Via`, `Approver`, `Verdict`, `QaPhase`, `CaseOutcome`, `FailClass`, `NoteState`.
- R15.1: doc switcher reachable by Tab with visible focus.
- R15.3: WHEN annotating by keyboard THEN the gutter line numbers SHALL be focusable buttons; Shift+Arrow SHALL extend a line range; Enter SHALL open "Add note"; note numbers SHALL be linked to their highlights (`aria-describedby`).
- R15.4: overlays Auto Approve sheet, Override return focus to their trigger.
- R15.6: wide tables scroll inside their box; light and dark match 04/06/14 Dark frames.
- R16.1: lazy shells for Docs, Reports, annotation view, overview panels.
- R16.4: unit tests for line-range snap from `data-l`, report counts, doc default choice and header record text, D8 undo.
- R16.5: e2e for every state of 04, 06, 14, 03 stage cards and header actions, keyboard-only annotate; script/handler payload in a doc and note proven inert.
- Performance: one `.../rendered` per doc/report view, cached per attachment id for the page lifetime (attachments are content-addressed).
- Q5 b-d deviations (finding count, round cap meta, per-case review table) apply here.
