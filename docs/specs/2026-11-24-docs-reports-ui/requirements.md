---
status: approved
createdAt: 2026-11-23T22:30:24Z
updatedAt: 2026-11-23T22:35:08Z
approvedAt: 2026-11-23T22:35:08Z
---

# Requirements: Docs, approvals, annotation and reports (item page)

**Spec ID:** 2026-11-24-docs-reports-ui
**Author:** architect worker, task_e65ab93c85a0

## Introduction

Breakdown W3, part B (plan P56; threads-docs-ui gate ruling Q1). `web/` only, one PR, on merged web-shell (#13), board-ui (#15), item-form (#17), threads-docs-ui (#19). Source text: threads-docs-ui `requirements.md` "Deferred to spec docs-reports-ui", kept below with its ids (G3-G6, D6-D10, R1 parts, R10-R13, R14-R16 parts). Changes to that text: D6 hash corrected to the merged API (see D6); R9, D14-D19, DV list added; R16 adds the closeout tables. Every new tab or panel behind `import()` with its own cap. Every state, desktop + mobile, light + dark, keyboard + screen reader.

Contracts built on: web-shell `design.md` (`live.ts`, `client/routes.ts` `item`, `command`, `rendered`, `notes`, `render`, `attachmentUrl`; `ui/*`; router; fake server), board-ui `design.md` (DS8 `text/*` tables, DS10 `useItem`, DS12 toasts, DS16/DS18/DS19 lazy route + prefetch + size check), item-form `design.md` (DS1 lazy pattern, DS5 `Keys`, DS8 leave guard, DS9 error mapping, DS18 caps), threads-docs-ui `design.md` + `closeout.md` (DS1 `part()` and `Panel` in `item/panels.tsx`, DS5 send queue + one key per action + `replayed`, `editor/MarkdownEditor.tsx`, `ui/MarkdownHtml.tsx`, `ui/guard.tsx`, `threads/title.ts`, `attach/display.ts`, D13 sanitised path, cap table and group rules), engine-api (routes, `Error`/`ErrorDetail`, `Applied`), model-rules (docs, notes, review, QA, override rules), generated `web/src/api/*.ts` (read-only).

Merged API used (no new route): `GET /api/items/{id}` (`ItemView`: `docs`, `autoApprove`, `autoMerge`, `review`, `qa`, `notes`, `submissions`, `attachments`, `history`, `flags`, `writable`); `GET .../attachments/{at}/rendered` -> `Rendered { html, lines }` (`not-markdown` for others); `GET .../attachments/{at}/notes` -> `Notes`; `GET .../attachments/{at}` (bytes); `POST /api/render` (note preview); `POST .../commands`: `approve-doc`, `set-auto-approve`, `set-auto-merge`, `grant-merge`, `override`, `add-note`, `edit-note`, `delete-note`, `request-changes`.

Design inputs: `design/INDEX.md` 03 (Specifying, Code Review · round 2, QA · cases, QA · execution, PR · merge waits for you), 04 (all states), 06 (all states), 14 (all states), each with Notes PNG; sources `design/screens/item/build/p3_detail.py`, `p4_docs.py`, `p6_reports.py`, `p14_annotate.py`, `shell.py`; components 03.1 pips, 06.3 Markdown, 06.4 Markdown editor, 06.5 Annotation, 05.2 Tabs, 07.1 dialogs.

## Alignment with Product Vision

- K10: Spec docs Requirements, Design, Tasks rendered as markdown (by the daemon).
- K11: Auto Approve multi-select per Spec item; human approves in the UI (or verbally through the foreman, recorded by the daemon).
- K5, K6: every review report and QA phase/run visible on the item.
- K25: any markdown attachment opens the annotation view; Request changes notifies watchers with the CLI command to read the notes.
- K8: Done/Abandoned freeze approvals, notes, overrides; views stay readable.
- K14: UI uses existing routes and commands only.
- K18: every new tab/panel lazy, entry chunk unchanged beyond route stubs, caps enforced.
- K23: markdown rendered by daemon only, never a client renderer.
- Ruling 2026-11-17 "Approved": designs 2.1 are visual contract. Rulings > designs > proposal.
- Plan P56 note: approvals-identity question is a Candidate, not blocking; web sends what the merged API accepts.

## Goals

Ids continue threads-docs-ui (G1, G2, G10, G11 shipped in PR A).

- **G3.** Docs tab for Spec items: Requirements, Design, Tasks rendered by daemon, doc header with approval record, Approve in UI per 04.
- **G4.** Annotation view `/items/:id/attachments/:at` per 14: highlight lines, draft notes, Request changes, read-only.
- **G5.** Reports tab per 06: review rounds, QA phases, cases, run results, reports rendered.
- **G6.** Overview gains Specifying / Code Review / QA stage cards and editable Approvals panel; header gains Review <doc>, Approve merge, Override (board-ui DV7a docs/reports part, DV9, DV10a stage cards, DV13a closed; threads-docs-ui DV4 closed).
- **G7.** Loading, empty, error, read-only, offline states; desktop + mobile; keyboard + screen reader; light + dark.
- **G8.** Each new tab/panel/dialog is its own lazy group with a cap in `check-size.mjs`; entry <= 40 960 B.
- **G9.** Web CI job steps pass locally (pnpm); every owned state in Playwright (headless, scratch browsers), desktop + mobile.
- **G12.** Closeout holds a cap table (start, end, reason) and a requirement-to-test table covering every criterion here.

## Non-goals

- **NG1.** Assignee and Start controls, liveness, Assignments tab, header More (…), 04 "Tasks live progress" and "Tasks n of m". W4.
- **NG2.** Project page (11), system status (12), Needs you (10). W4.
- **NG3.** P11 agent matrix.
- **NG4.** Rust, `crates/`, `Cargo.*`, hand edits to `web/src/api/*.ts`. Missing or wrong route/type -> open question, never a workaround.
- **NG5.** Fixes owned by api-gaps / api-gaps-2: finding counts, round cap value, per-case QA review verdicts, thread title, unread. Shipped as deviations DV1-DV3. Seam files `text/labels.ts`, `board/filters.ts`, `item/pr.ts`, `item/seal.ts`, `item/lww.ts`, `move/flow.ts`, `form/locks.ts` not edited (read-only imports allowed).
- **NG6.** Client markdown rendering, sanitising or syntax highlighting. Daemon renders (`.../rendered`, `bodyHtml`, `/api/render`).
- **NG7.** Client rule logic: who may approve, override, grant merge or send notes; doc order; gate validity. Daemon decides; UI shows refusals.
- **NG8.** Revoke merge, waive case, upload-doc, submit-doc, record-* commands, verbal approval (`via: "verbal"`, CLI-terminal only). Agent or foreman actions, no human web frame.
- **NG9.** Auto Approve default for new Spec items (04 notes "default decided at implementation"). Create form, item-form scope; not changed here.
- **NG10.** Threads, uploads, Attachments card behaviour other than markdown activation (R12.9). Shipped in PR A.

## Decisions settled here

- **D6. Approve in UI.** `approve-doc { doc, hash, via: "ui", quote: null }` with `hash` = `AttachmentView.hash` of the attachment whose `id` = `DocState.current`. Exactly what the merged API accepts from the web channel (`via_ok(Ui, Ui)`; rules compare `hash` to the current attachment's `hash`, so the deferred text's `hash: DocState.current`, an attachment id, would always be refused with `doc-hash-mismatch`). Approver identity follows the daemon (human ruling). The hash sent is the hash of the version rendered on screen when the confirmation opened (foreman ruling 2026-11-24), never re-read at send time. `doc-hash-mismatch` -> re-fetch item and the new version's rendered doc, show it with the refusal, no auto-retry.
- **D20. Confirm human-only actions (foreman condition 1).** Approve, Approve merge and Override each open a confirmation (Dialog >= 640 px / BottomSheet, 07.1 pattern) that names the document or item and what will happen; the command sends only from its confirm button. None is optimistic: new state shows only from the daemon's 200 (`Applied.itemView`); until then the confirm button is busy and the old state stays. Exact copy in design.md (no frame, DV6).
- **D7. Request changes = annotation view only** (04 notes, 14). Doc header "Request changes" navigates to `/items/<id>/attachments/<doc attachment id>`.
- **D8. Note delete Undo (foreman condition 3).** Delete hides the card and shows toast "Note deleted" + Undo for 6 s. Either `delete-note` is sent only after the window ends, or it is sent at once and Undo reverses it with a command the merged API has; design.md picks one and names the command. Leaving the page inside the window SHALL end in a defined state: no note the human kept (Undo) is lost, and after the window or on return the UI and the daemon agree on every note (no orphan: no note shown deleted that the daemon still holds as a draft, none shown that the daemon deleted).
- **D10. Override reason** in the D20 confirmation (Dialog >= 640 px / BottomSheet, 07.1 pattern of transition dialogs) with a required reason field: confirm disabled while the trimmed reason is empty (client), daemon refusal (e.g. reason text rules) shown under the field.
- **D14. Doc state shown.** Pending review, Approved, Changes requested, Draft from `DocState.gate`; "Approved verbally" when `approval.via === "verbal"`; "Changed after approval" when gate is `draft` or `pending-review` and, among that doc's `doc-approved` and `doc-reset` history ops, the latest is `doc-reset` (history data, no rule; the old approval shows from `doc-reset.previous`).
- **D15. Reports count.** Reports tab count = attachments whose `kind` is `review-report`, `qa-case-review` or `qa-run`.
- **D16. Markdown opens the annotation view.** Attachments with `media === "markdown"` (Attachments card, Docs tab doc click, Reports report link "open notes") link to `/items/<id>/attachments/<at>`; images keep the overlay, every other file keeps download (closes threads-docs-ui D12/DV4 for markdown only; D13 sanitised path unchanged).
- **D17. Notes source.** Annotation view reads `.../notes` for its attachment (NoteView has no version id, so `ItemView.notes` cannot be filtered by version); re-fetched after each own note command and on item events for this item.
- **D18. Rendered cache.** One `.../rendered` per attachment id, cached for the page lifetime (attachments are content-addressed); failure not cached.
- **D19. Lazy parts.** `item/panels.tsx` `part()` gains: Docs tab, Reports tab, stage cards (Specifying / Code Review / QA, one group), Approvals editor (loads on first gesture), Override dialog (loads on first gesture). Annotation view is a lazy route group. Each has its own cap.

## Requirements

### Requirement 1: Tabs and routes (parts deferred from threads-docs-ui R1)

**User Story:** As the human, I want Docs and Reports as item tabs that open fast, so that the item budgets hold.

#### Acceptance Criteria

1. WHEN the item page renders on desktop THEN tabs SHALL be Overview, Docs (Spec items only, `docs` non-null), Threads (count = threads), Reports (count per D15), History, per 03/04/05/06; WHEN mobile THEN a tab row SHALL show Overview, Docs (Spec), Threads, Reports, with History staying at the end of Overview (board-ui DV7a closed).
2. WHEN `/items/:id/docs`, `/items/:id/reports` or `/items/:id/attachments/:at` opens THEN its view and every module only it imports (incl. CSS) SHALL load by `import()` (D19); the entry chunk SHALL gain at most route stubs.
3. WHILE a tab or panel chunk loads THEN it SHALL show its skeleton (`aria-busy`); IF the chunk fails THEN "Can't load this tab" (panels: their own title) + Retry, memo cleared on rejection (threads-docs-ui DS1 `Panel`).
4. WHEN pointer enters or focus lands on the Docs or Reports tab link THEN its chunk SHALL prefetch at most once per session; failed prefetch swallowed. No idle prefetch.
5. WHEN `check-size.mjs` runs THEN each new lazy group SHALL have its own cap and each new route its sum line; a dynamic entry without a cap SHALL fail the check.
6. IF the item is a One-Off THEN `/items/:id/docs` SHALL show "This item has no spec docs." with link to Overview.
7. WHEN `/items/:id/assignments` opens THEN it SHALL keep today's behaviour (W4).

### Requirement 9: Read-only and connection states

**User Story:** As the human, I want frozen items readable and nothing sent by accident, so that approvals and notes stay correct.

#### Acceptance Criteria

1. IF status is Done or Abandoned THEN Approve, Request changes, Approvals editing, Approve merge, Override, note add/edit/delete and Request changes bar SHALL be absent; docs, records, notes, highlights and reports SHALL still render (04 notes "Both lock", 14 Read-only).
2. IF `view.writable` is false THEN the same controls SHALL be absent with Info "This item is on another login's board. It can't be changed here." (threads-docs-ui `READ_ONLY`).
3. WHILE shell `writable` is false THEN send buttons (Approve, Save in Approvals, Approve merge, Override, Save note, Request changes) SHALL be disabled with hint "Reconnect to send." (`RECONNECT`); note drafts SHALL be kept; nothing SHALL send automatically on reconnect.
4. IF a response is 401 THEN the shell session-ended flow SHALL run; unsent note text SHALL stay in memory.
5. IF a note editor holds unsaved text AND the user leaves (link, back, tab change, close) THEN the leave guard (`ui/guard.tsx`) SHALL ask "Discard changes?".

### Requirement 10: Docs tab (04 all states)

**User Story:** As the human, I want to read each spec doc and approve it in the UI, so that the item moves on without the CLI.

#### Acceptance Criteria

1. WHEN Docs opens THEN a doc switcher SHALL show Requirements, Design, Tasks with letter and pip from `docs[i].gate`; default doc SHALL be the first `pending-review` doc, else the last non-missing, else Requirements; choice SHALL live in the URL (`?doc=requirements|design|tasks`).
2. WHEN the chosen doc has a current version THEN the page SHALL fetch `.../attachments/<DocState.current>/rendered` (D18) and insert `html` via `ui/MarkdownHtml.tsx`; loading skeleton; failure "Couldn't load this doc." + Retry.
3. WHEN the doc header renders THEN it SHALL show state (D14: Draft, Pending review, Approved, Approved verbally, Changed after approval, Changes requested) and record line from `DocState` + `approval` + `submissions`: "Submitted by <actor> · <age>", "Approved by you · <time> · in the UI · hash <7>", "Approved by foreman for you · quote: “<quote>” · <time>", "Approved by foreman · auto approve · <time>", "You requested changes with <n> notes · <time> · open the notes" (link to R12 view), per 04; an approval with `via: "cli"` SHALL read "Approved by you · <time> · in the CLI · hash <7>" (no frame, DV5).
4. WHEN state is Pending review AND writable THEN header SHALL show Primary "Approve" and Secondary "Request changes" (D7).
5. WHEN Approve is activated THEN the page SHALL open the D20 confirmation naming the doc, its version (hash <7>) and the effect (doc becomes Approved); WHEN confirmed THEN it SHALL send D6 `approve-doc` with the rendered version's hash and one key per action; on 200 (only) the pip and header SHALL update from `Applied.itemView`; refusals (`doc-order`, `doc-gate-invalid`, `human-only`) SHALL show as Error banner in the header with rule text; network failure keeps the confirmation with Retry (same key); `replayed: true` counts as success.
6. WHEN gate is `missing` THEN the doc area SHALL show an empty state "<Doc> comes after <previous doc>" / 04 body, with Secondary "Open <previous doc>" (Tasks: 04 copy verbatim); Requirements missing: "No requirements yet." without action.
7. WHEN the rendered doc is clicked (desktop) THEN the annotation view for that doc version SHALL open (04 notes, D16).
8. WHEN an item event changes `docs` THEN the switcher, header and doc SHALL update without losing the chosen doc; a new `current` SHALL fetch its own rendered HTML.
9. IF Approve is refused with `doc-hash-mismatch` (doc changed since render) THEN the page SHALL re-fetch the item and the new current version's rendered doc, show it with the refusal text, and SHALL NOT resend; approving the new version needs a new Approve and confirmation.

### Requirement 11: Approvals panel and header actions (04 Editing Auto Approve, 03 PR · merge waits, 06 Round cap)

**User Story:** As the human, I want to change gates and grant merges from the item page, so that I control what waits for me.

#### Acceptance Criteria

1. WHEN a Spec item's side panel renders AND writable THEN Auto Approve SHALL be a multi-select (Menu desktop, BottomSheet with Save/Cancel mobile) and Auto Merge a `Toggle`; changes SHALL send `set-auto-approve { set }` / `set-auto-merge { on }` on Save (menu close on desktop, Save on sheet), one key per action; refusal reverts to the daemon value with Error toast (board-ui DV9 closed). One-Off items SHALL show Auto Merge only.
2. WHEN `flags` has `waiting-human` with `doc-approval: <doc>` THEN header SHALL show Primary "Review <doc>" linking to `/items/<id>/docs?doc=<doc>` (DV13a).
3. WHEN `flags` has reason `merge-permission` AND writable THEN header SHALL show Primary "Approve merge"; activation SHALL open the D20 confirmation naming the item (id, title), the PR (#<n>) and the effect (merge allowed); confirm SHALL send `grant-merge` (one key); on 200 (only) the header SHALL update and toast "Merge approved."; refusal Error text in the confirmation with rule text.
4. WHEN `flags` has reason `round-cap: <stage>` AND writable THEN header SHALL show Danger "Override" opening the D10 confirmation naming the item, the stage and the effect (round cap lifted, one more round; item moves back to In Progress when in that stage); confirm SHALL be disabled while the trimmed reason is empty and SHALL send `override { reason }` (one key); on 200 (only) the header and banner SHALL update; refusal shown under the field; Warning banner "<Ordinal> rejection from <stage>" (ordinal from `review.rejections` / `qa.rejections`, DV2) / "The foreman decides: override with a reason, or move the item back to Planned." with link "Open <report name>" (06) to the latest report of that stage.
5. WHEN Overview renders for status Specifying, Code Review or QA THEN its stage card SHALL show per 03: Spec docs (one row per doc with pip and state), Code Review (round n, reviewer, verdict, link to report), QA (phase, author, reviewer, verdict, latest run head) (DV10a closed); In Progress and PR cards stay as shipped.
6. IF a header action or Approvals change fails by network THEN the control SHALL return to its daemon state with Error toast and allow retry with the same key.

### Requirement 12: Annotation view (14 all states)

**User Story:** As the human, I want to highlight lines of a markdown file and leave notes, so that agents know exactly what to change.

#### Acceptance Criteria

1. WHEN `/items/:id/attachments/:at` opens for a markdown attachment THEN the page SHALL render `.../rendered` (`lines` true, `data-l` spans) with a source line gutter, title = file name, doc pip for spec docs, notes panel from `.../notes` (D17); non-markdown -> "This file can't be annotated." with download link; unknown -> not-found state.
2. WHEN the user selects text (desktop) or long-presses (mobile) THEN the highlight SHALL snap to the whole `data-l` ranges covered and a Selection bar SHALL offer "Add note" (mobile: docked bottom); Escape clears.
3. WHEN "Add note" is activated THEN a note editor (`editor/MarkdownEditor.tsx`, preview with `item` = id) SHALL open; Save SHALL send `add-note { target: <at>, lines, body }`; the note card SHALL show its number on card and highlight.
4. WHEN a draft note card renders (own, `state: "draft"`) THEN Edit SHALL send `edit-note { note, body }`, Delete SHALL follow D8; sent notes SHALL show "Sent" and no actions.
5. WHEN draft notes exist AND writable THEN a Request changes bar SHALL show "<n> notes" and Primary "Request changes"; activation SHALL send `request-changes { target: <at> }` (Sending state); on 200 show Sent: "Changes requested. Agents watching <id> were notified." + CLI line `pernix item notes <id> <file>` (copyable); spec doc pip turns changes requested.
6. IF Request changes is refused (`no-notes`, `human-only`, `note-sent`, `doc-gate-invalid`) THEN banner SHALL show rule text; notes stay drafts. IF a note command is refused (`line-range-invalid`, `note-sent`, `unknown-note`) THEN the editor or card SHALL show the rule text and keep the text.
7. WHEN the file is a custom markdown attachment THEN the view SHALL behave the same without doc pip and doc header actions (14 Custom markdown file).
8. WHEN item is read-only (R9) THEN highlights and notes SHALL show, nothing can be selected for notes, added or sent (14 Read-only).
9. WHEN a markdown attachment is activated in the Attachments card THEN it SHALL open this view (D16); images and other files keep PR A behaviour.
10. WHEN a note body or note preview renders THEN it SHALL come from `bodyHtml` or `/api/render` via `ui/MarkdownHtml.tsx`, the same sanitised path as rendered docs and reports (foreman condition 2).
11. WHEN Delete is activated THEN the card SHALL hide with toast "Note deleted" + Undo for 6 s; Undo inside the window SHALL show the note again as a draft with its number and text; the delete SHALL be sent only after the window ends or reversed by an API command (D8, mechanism in design.md).
12. IF the user leaves the page (link, back, reload, close) inside the 6 s window THEN on return the notes panel SHALL match the daemon's notes and the D8 outcome chosen in design.md: no kept note lost, no orphan.

### Requirement 13: Reports tab (06 all states)

**User Story:** As the human, I want every review and QA report on the item, so that I see why it moved back or forward.

#### Acceptance Criteria

1. WHEN Reports opens THEN desktop SHALL show a left column (480 px) with Code Review card (one row per `review.rounds`: "Round <n>", reviewer, verdict result chip, report name + time) and QA card (phase 1: case author, case reviewer, `caseVerdict`, cases file; phase 2: one row per `qa.runs`: run n, runner, "Head <7>", result), and on the right the selected report rendered (`.../rendered`, D18); default = latest report; selection in URL (`?report=<at>`). Mobile SHALL show the list, then the selected report as its own screen.
2. WHEN a QA run is selected THEN the right side SHALL show "QA run <n> · head <7>" with summary "<p> pass · <f> fail · <b> blocked · <w> waived" (counts of `cases`) and a table Case / Result / Fail class / Note (waiver reason + follow-up cite); mobile SHALL stack rows (id + result first).
3. WHEN no review round and no QA data exist THEN Reports SHALL show "No reports yet" / "Code Review and QA reports show here once agents attach them."
4. WHEN a round has no report yet (`report: null`) THEN its row SHALL show "Running" and no link.
5. WHEN `flags` has `round-cap: <stage>` THEN the R11.4 Warning banner SHALL show above the cards (06 Round cap reached).
6. WHEN a report fails to load THEN the right side SHALL show "Couldn't load this report." + Retry; unknown `?report` SHALL fall back to the default with `replace`.

### Requirement 14: Text tables

**User Story:** As a developer, I want every API value's English in one place, so that new API variants fail the build, not the page.

#### Acceptance Criteria

1. WHEN a `DocGate`, `Via`, `Approver`, `Verdict`, `QaPhase`, `CaseOutcome`, `FailClass`, `NoteState` or `AttachmentKind` value is shown THEN its text SHALL come from an exhaustive `switch` ending in `assertNever`.
2. WHEN refusal text is shown THEN it SHALL come from existing `text/rules.ts` `ruleText`, fallback `Error.message`.
3. WHEN text used only by a lazy group is added THEN it SHALL live in that group, not the entry chunk; design strings used verbatim; `text/labels.ts` (`docLabel`, `stageLabel`) reused read-only.

### Requirement 15: Accessibility

**User Story:** As a keyboard or screen-reader user, I want docs, notes and reports usable without a mouse.

#### Acceptance Criteria

1. WHEN tabs, the doc switcher or report rows render THEN they SHALL be links reachable by Tab with visible focus, `aria-current` on the active one.
2. WHEN state changes (Approve sent, note saved, Request changes Sending/Sent, refusal) THEN it SHALL be announced via a polite live region; errors via `role="alert"`.
3. WHEN annotating by keyboard THEN the gutter line numbers SHALL be focusable buttons; Shift+Arrow SHALL extend a line range; Enter SHALL open "Add note"; note numbers SHALL be linked to their highlights (`aria-describedby`).
4. WHEN an overlay (Auto Approve sheet, Approve, Approve merge and Override confirmations, Discard) closes THEN focus SHALL return to its trigger.
5. WHEN pages render at 1440, 393 and 320 px THEN there SHALL be no horizontal page scroll; wide tables and code blocks scroll inside their box; light and dark SHALL match 04/06/14 Dark frames.

### Requirement 16: Budgets and tests

**User Story:** As the human, I want the cost of each new view measured and every requirement tested, so that K18 holds and I can verify before merge.

#### Acceptance Criteria

1. WHEN the first implementation task lands THEN it SHALL build empty lazy shells for Docs, Reports, annotation view, stage cards, Approvals editor and Override dialog and report measured entry, group and route bytes in the journal before any feature task.
2. WHEN `pnpm run build` runs THEN `check-size.mjs` SHALL pass with entry <= 40 960 B (hard; hit -> ask), each new group and route under its cap; a group or route cap set at measured + 128 B when the cause is approved feature code or chunking overhead; duplication across groups or eager loading of gesture-only code SHALL be asked, never shipped silently; no requirement trimmed for size.
3. WHEN a commit changes a cap THEN its message SHALL quote the human ruling: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements. Don't bother me with such small decisions. Make them yourself."
4. WHEN the Docs or Reports chunk is warm THEN tab click -> panel painted SHALL meet a budget set in design.md (B10 pattern), asserted in `perf.spec.ts`.
5. WHEN unit tests run THEN Vitest SHALL cover: line-range snap from `data-l`, keyboard range extend, report counts and QA run summary, Reports count (D15), doc default choice, D14 state and header record text, D6 hash choice (hash of the rendered version, not `DocState.current`), D8 undo timing, D20 confirm disabled until a non-empty trimmed Override reason, every R14 switch.
6. WHEN e2e runs THEN Playwright (headless, both projects) SHALL cover every state of 04 (except Tasks live progress, NG1), 06, 14, 03 Specifying / Code Review / QA / PR merge waits, header actions, Approvals editing, Override dialog, lazy load + chunk error + Retry, prefetch on intent, offline, read-only (Done, other login), keyboard-only annotate and approve; a script/handler payload (`<script>`, `onerror`/`onload` attributes, `javascript:` link) in a doc body, a report, a note body and a note preview proven inert through the one sanitised path (foreman condition 2); every test fails on console error or CSP violation.
9. WHEN e2e runs THEN Playwright SHALL prove: `approve-doc` request body carries `via: "ui"` and the `AttachmentView.hash` of the rendered current doc; a doc changed on the fake daemon after render is refused with `doc-hash-mismatch`, re-fetched and re-rendered, and not approved (one request only, no auto-retry) (foreman D6 condition).
10. WHEN e2e runs THEN Playwright SHALL prove for Approve, Approve merge and Override: no command before confirm; the confirmation names the doc or item and the effect; the old state stays until the daemon's 200 (fake daemon holds the response); Override confirm disabled with an empty or whitespace reason and a daemon refusal shown under the field (foreman condition 1).
11. WHEN e2e runs THEN Playwright SHALL prove D8: Undo inside 6 s keeps the note (no lost note); leaving the page (in-app link and reload) inside the window, then returning, shows notes equal to the daemon's and the design.md D8 outcome, with no orphan (foreman condition 3).
7. WHEN the PR is ready THEN every web CI job step SHALL pass locally (pnpm), recorded in journal.
8. WHEN closeout is written THEN `closeout.md` SHALL hold a cap table (cap, start, end, final measured, ruling, reason) and a requirement-to-test table (every criterion here -> test name and file; a criterion without a test says why) (foreman condition 4).

## Non-Functional Requirements

### Code Architecture and Modularity
- New dirs `web/src/docs/` (Docs tab, doc header, approve), `web/src/reports/` (Reports tab), `web/src/annotate/` (annotation view, notes); stage cards and Approvals editor under `web/src/item/` as separate lazy modules. Reuse `item/panels.tsx` `part()`/`Panel`, `editor/MarkdownEditor.tsx`, `ui/MarkdownHtml.tsx`, `ui/guard.tsx`, `threads/title.ts` (`READ_ONLY`, `RECONNECT`), `attach/display.ts`; no forks.
- All API access through `client/routes.ts`; `import type` from `../api` only. No edits to seam files (NG5).
- One CSS file per component, `px-` prefix, tokens only. No new runtime dependency.

### Performance
- Headroom at main ff9a746 (threads-docs-ui closeout): entry 68 B (40 892 / 40 960), item group 177 B (10 063 / 10 240), `/items/:id` route 271 B (53 336 / 53 607). Tab links, prefetch, header actions and part loaders must fit or follow the cap rule in R16.2.
- One `.../rendered` per attachment per page lifetime (D18). No polling; no request on idle.
- Note preview debounced 400 ms, single flight (item-form DS11).

### Security
- Only daemon HTML (`.../rendered` `html`, `bodyHtml`, `/api/render`) inserted as HTML, through `ui/MarkdownHtml.tsx` only; line ranges read from `data-l` attributes only; all other strings as text. CSP `default-src 'self'` holds.
- Human-only actions (`approve-doc`, `set-auto-approve`, `set-auto-merge`, `grant-merge`, `override`, `request-changes`) send exactly the merged API shape for the web channel; refusals shown, never worked around.
- Every write carries an idempotency key; writes gated by shell `writable`.

### Reliability
- A failed action never disappears silently: Retry with the same key; `replayed` treated as success.
- Note text never lost on refusal or failure; leave guard while unsaved.
- Unknown future enum variants fail `tsc`, not runtime.

### Usability
- Designs followed exactly; every gap recorded in design.md as a one-line deviation (DV list below).

### Deviations from designs (shipped, owner in brackets)
- **DV1** Code Review rows and reports omit finding counts (threads-docs-ui Q5b; api-gaps-2).
- **DV2** Round cap banner ordinal from `rejections`, no cap value shown (Q5c; api-gaps-2).
- **DV3** QA phase 1 shows overall `caseVerdict` and cases file, no per-case review table (Q5d; api-gaps-2).
- **DV4** 04 "Tasks live progress" not built (NG1; W4).
- **DV5** "in the CLI" approval record, stage card and tab loading/error states, note refusal states: no frame.
- **DV6** Approve and Approve merge confirmations (D20): no frame; Override dialog follows 06 and the 07.1 pattern (foreman condition 1).

### Standing rules (copied into every task in tasks.md)
- Write only under `web/` and this spec dir. No Rust. Never hand-edit `web/src/api/*.ts`. Avoid editing `text/labels.ts`, `board/filters.ts`, `item/pr.ts`, `item/seal.ts`, `item/lww.ts`, `move/flow.ts`, `form/locks.ts` (api-gaps switches them).
- pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green. Preact stays.
- Bundle: entry <= 40 960 B hard; every new tab/panel behind `import()` with its own cap; cap rule R16.2; cap commits quote the human ruling (R16.3).
- Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`; never connect to live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
- Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's installed browsers or profiles; never drive the human's desktop or browser; no command that can raise an OS auth/permission dialog (sudo, osascript, security, sfltool).
- Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push to a real remote.
- Disk: one build target dir; stop if free space < 8 GiB; delete own temp files as soon as unneeded and before worker_done; never touch another project's or a running worker's files.
- No real user name, home path, private repo name or token-shaped literal in committed files. Commits without co-author lines.

## Rulings at the requirements gate (foreman, 2026-11-24)

1. [x] Q1 Split -> O1 one PR (foreman ruling 2026-11-24). 19 tasks close enough; parts are tied.
2. [x] D6 correction accepted: hash = `AttachmentView.hash` of the current doc attachment as rendered; stale doc refused and re-rendered, never silently approved (D6, R10.5, R10.9, R16.9).
3. [x] Condition 1: confirmation for Approve, Approve merge, Override; Override non-empty reason; no optimistic state (D10, D20, R10.5, R11.3, R11.4, R16.10).
4. [x] Condition 2: rendered docs and notes through one sanitised path, payload test in doc body and note (R12.10, R16.6).
5. [x] Condition 3: note delete sent only after the window or undone by an API command, mechanism in design.md; leave-inside-window test (D8, R12.11, R12.12, R16.11).
6. [x] Condition 4: requirement-to-test table at closeout (R16.8).
