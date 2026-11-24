Record of shipped amendments to [design.md](./design.md) (approved, frozen); where they differ, this file describes the shipped state.

# Closeout: 2026-11-24-docs-reports-ui

## 1. Bundle caps (PR notice)

Every cap in `web/scripts/check-size.mjs` this spec touched or added. Delegation: human "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements. Don't bother me with such small decisions. Make them yourself." Every cap commit quotes it (R16.3; 18 of 18 commits checked). Rulings are the foreman's under that delegation, or C's under the foreman's cap process (tasks gate msg_e2700bd5b6cf: measured + 128 for approved feature code or chunking overhead, R16.2). C rulings name the worker question they answered.

Start = value on main before task 1 for caps that existed, else the task 1 value (426bb3b). Steps = commit -> new cap. Final measured = `pnpm --dir web run build` at the spec branch head 20b86b5 (this commit changes no app code).

Foreman rulings referenced: requirements msg_171d5886ee76, design msg_810a92f71a67, tasks and cap process msg_e2700bd5b6cf, Toggle O3 msg_e89e430dc536, Toggle P1 and entry preload rule msg_ec9f94e04634, entry E3 msg_d2fd85881c0d.

| Cap | Start | End | Steps | Final measured | Ruling | Reason |
|---|---|---|---|---|---|---|
| Entry | 40 960 | 40 960 | none | 40 170 (790 B headroom) | msg_ec9f94e04634, msg_d2fd85881c0d | hard cap. Head reached 40 965 at 3f12d7b (Toggle preload paths); E3 moved pre-condition text to `text/pre.ts` (f72006e, -823 B). Foreman asked >= 600 B headroom at closeout: met |
| Item group `src/item/ItemPage.tsx` | 10 240 | 13 537 | 426bb3b 10 992, 145367a 11 713, c470c59 13 216, 76e8e8b 13 406, 9a3d013 13 537 | 13 408 | task 1 (C1); C (coord 5); msg_ec9f94e04634 (P1); C (F1-F4); C (review round 1) | tab links, prefetch, part loaders; header actions and round-cap banner (Notice); Toggle shared chunk; RECONNECT import and exhaustive FlagReason narrowing; review round 1 fixes (RV4 fresh to Details) |
| Form group `src/form/FormPage.tsx` | 18 318 | 20 042 | 9dc7188 18 453, c470c59 18 815, f72006e 20 042 | 19 946 | C (coord 11, chunk-hash noise); msg_ec9f94e04634; msg_d2fd85881c0d (E3) | Toggle shared chunk; E3 relocated `text/pre.ts` into form groups |
| Move to `src/move/MoveTo.tsx` | 5 073 | 6 403 | f72006e 6 403 | 6 282 | msg_d2fd85881c0d (E3) | relocated pre-condition text |
| Dialogs `src/move/dialogs.tsx` | 2 668 | 3 893 | f72006e 3 893 | 3 772 | msg_d2fd85881c0d (E3) | relocated pre-condition text |
| Threads group `src/threads/ThreadsTab.tsx` | 8 881 | 9 887 | 760c342 9 162, c470c59 9 887 | 9 764 | C (Q msg_e2cc584f8854); msg_ec9f94e04634 | shared `docs/rendered` chunk; Toggle preload overhead |
| Compose group `src/threads/Composer.tsx` | 6 576 | 7 412 | 8551f89 6 734, c470c59 7 412 | 7 279 | C (O1, Q msg_63b5fabc3d4a); msg_ec9f94e04634 | `READ_ONLY` import split `threads/title.ts` (no fork); Toggle chunk |
| Attachments group `src/attach/AttachmentsCard.tsx` | 2 621 | 2 761 | 760c342 2 761 | 2 668 | C (Q msg_e2cc584f8854) | markdown rows link to the annotation view; shared chunk |
| Upload group `src/attach/upload.tsx` | 2 745 | 2 945 | 760c342 2 945 | 2 831 | C (Q msg_e2cc584f8854) | shared `attach/text` chunk overhead |
| Docs group `src/docs/DocsTab.tsx` (new) | 292 | 8 068 | 8551f89 4 893, 760c342 5 244, f9c900b 5 728, dcd2f6f 7 000, c470c59 7 707, 4c7d536 8 068 | 7 968 | C (O1, Q msg_63b5fabc3d4a); C (Q msg_e2cc584f8854); C (ruling A, Q msg_7cf8efa04f97); C (Q msg_ce69d5c61660); msg_ec9f94e04634; C (O3, Q msg_382bd02eba63) | Docs tab feature code; shared rendered / review text chunks; DocHead Approve |
| Reports group `src/reports/ReportsTab.tsx` (new) | 295 | 6 746 | f9c900b 5 338, dcd2f6f 5 540, c470c59 6 256, 4c7d536 6 746 | 6 625 | C (ruling A, Q msg_7cf8efa04f97); C (Q msg_ce69d5c61660); msg_ec9f94e04634; C (O3, Q msg_382bd02eba63) | Reports tab feature code; shared review text and `reports/model` chunks |
| Annotate group `src/annotate/AnnotateView.tsx` (new) | 634 | 12 856 | 760c342 6 283, f9c900b 6 767, 9dc7188 7 961, dcd2f6f 9 213, 6be19c4 10 243, c470c59 10 965, 163eab2 11 796, 4c7d536 12 130, f5881c7 12 856 | 12 825 | C (Q msg_e2cc584f8854); C (ruling A); C (coord 11); C (Q msg_ce69d5c61660); C (coord 12); msg_ec9f94e04634; C (coord 13); C (O3); C (coord 14) | annotation view, selection, notes panel, delete with Undo, Request changes bar; shared chunks |
| Note editor group `src/annotate/NoteEditor.tsx` (new) | 4 774 | 7 056 | 6be19c4 6 338, c470c59 7 056 | 7 053 | C (coord 12); msg_ec9f94e04634 | note editor feature code; Toggle chunk |
| Stage cards group `src/item/stages.tsx` (new) | 291 | 4 301 | 4c7d536 4 301 | 4 212 | C (O3, Q msg_382bd02eba63) | stage cards; `item/kv.tsx` shared Panel and Kv |
| Approvals group `src/item/approvals.tsx` (new) | 262 | 1 449 | c470c59 1 449 | 1 312 | msg_e89e430dc536 (O3), msg_ec9f94e04634 (P1) | Approvals editor feature code |
| Confirm group `src/item/confirm.tsx` (new) | 256 | 2 729 | 145367a 2 256, dcd2f6f 2 421, 76e8e8b 2 729 | 2 608 | C (coord 5); C (Q msg_ce69d5c61660); C (F1-F4) | Approve merge and Override dialogs, shared Textarea/TextField chunks; F2 stage captured at open |
| Confirm dialog group `src/item/ConfirmDialog.tsx` (new) | 1 446 (dcd2f6f) | 1 755 | 76e8e8b 1 755 | 1 632 | C (b, Q msg_ce69d5c61660); C (F1-F4) | Approve confirmation loaded on gesture from DocHead (own lazy group); F1 RECONNECT import |
| Route `/items/:id` | 53 607 | 56 522 | 426bb3b 54 254, 8551f89 54 386, 145367a 55 111, 760c342 55 324, c470c59 56 522 | 55 956 | task 1 (C1); C (O1); C (coord 5); C (Q msg_e2cc584f8854); msg_ec9f94e04634 | entry + item group raises above |
| Routes `/items/new`, `/items/:id/edit` | 59 210 | 60 184 | 145367a 59 348, c470c59 59 780, f72006e 60 184 | 60 116 | C (Textarea/TextField split); msg_ec9f94e04634; msg_d2fd85881c0d (E3) | form group raises above |
| Route `/items/:id/threads` | 59 018 | 61 854 | 426bb3b 59 581, 145367a 60 441, 760c342 60 654, c470c59 61 854 | 61 262 | task 1 (C1); C (coord 5); C (Q msg_e2cc584f8854); msg_ec9f94e04634 | entry + item + threads raises |
| Route `/items/:id/threads+compose` | 63 444 | 66 568 | 426bb3b 64 265, 8551f89 64 402, 145367a 65 139, 760c342 65 372, c470c59 66 568 | 65 977 | task 1 (C1); C (O1); C (coord 5); C (Q msg_e2cc584f8854); msg_ec9f94e04634 | read path + compose raises |
| Route `/items/:id+stage` (new) | 54 417 | 60 284 | 8551f89 54 546, 145367a 55 273, 760c342 55 484, c470c59 56 684, 4c7d536 59 981, b8c7df2 60 153, 9a3d013 60 284 | 60 168 | task 1 (C1); C (O1); C (coord 5); C (Q msg_e2cc584f8854); msg_ec9f94e04634; C (O3); C (F6-F8); C (review round 1) | item + attachments + stage cards; review round 1 fixes |
| Route `/items/:id/docs` (new) | 52 028 | 59 674 | 8551f89 55 609, 145367a 56 323, 760c342 56 736, f9c900b 57 266, dcd2f6f 58 550, c470c59 59 674 | 59 466 | as Docs group | entry + item + docs |
| Route `/items/:id/reports` (new) | 52 031 | 58 513 | 145367a 52 801, f9c900b 56 876, dcd2f6f 57 090, c470c59 58 513 | 58 413 | as Reports group | entry + item + reports |
| Route `/items/:id/attachments/:at` (new) | 52 370 | 64 412 | 145367a 53 135, 760c342 57 775, f9c900b 58 305, 9dc7188 59 494, dcd2f6f 60 763, 6be19c4 61 815, c470c59 62 932, 4c7d536 63 372, f5881c7 64 110, 6182149 64 245, 9a3d013 64 412 | 64 323 | as Annotate group; C (coord 8 rework, chunk noise); C (review round 1) | entry + item + annotate; review round 1 fixes (RV2, RV3 note key and reset) |
| Route `/items/:id/attachments/:at+note` (new) | 55 941 | 69 348 | 145367a 56 700, 760c342 61 340, f9c900b 61 870, 9dc7188 63 060, dcd2f6f 64 329, 6be19c4 66 659, c470c59 67 774, 4c7d536 68 296, f5881c7 69 041, d9b3cbd 69 194, 9a3d013 69 348 | 69 296 | as Annotate and Note editor groups; C (F9); C (review round 1) | annotate route + note editor; review round 1 fixes (RV2, RV3 note key and reset) |

Not touched: route `/board` (53 248, measured 40 170). Total (no cap): 108 454.

## 2. Requirement to test

Paths are relative to `web/`. `e2e/*.spec.ts` = Playwright (desktop and mobile projects), `src/**/*.test.ts(x)` and `scripts/*.test.mjs` = Vitest.

| Criterion | Test name | File |
|---|---|---|
| R1.1 | "desktop tabs: Overview, Threads, Reports, History for One-Off; Docs for Spec; counts"; "mobile tabs: Overview, Docs (Spec), Threads, Reports; no History tab" | `src/item/item.test.tsx` |
| | "tab row: Docs only for Spec, Reports always; mobile has no History tab, History ends Overview" | `e2e/threads-lazy.spec.ts` |
| R1.2 | "tab routes: Threads, Docs and Reports show their lazy panel, not Overview"; "annotation view: lazy main; Docs active for a spec doc, else Overview" | `src/item/item.test.tsx` |
| | "a held ${name} chunk shows the skeleton, then the content" (Docs, Reports, annotation, stages) | `e2e/docs-lazy.spec.ts` |
| | "docs-reports-ui lines: new caps, each route sums entry + item + its parts, annotate skips the item chunk it imports" | `scripts/check-size.test.mjs` |
| R1.3 | "a held ${name} chunk shows the skeleton, then the content"; "an aborted ${name} chunk shows ${failed}; Retry renders it" | `e2e/docs-lazy.spec.ts` |
| | "load is memoised, a rejection clears the memo, prefetch runs once and swallows failure" | `src/item/item.test.tsx` |
| R1.4 | "${gesture} on the ${Docs/Reports} tab starts exactly one chunk fetch" (pointerover, focus) | `e2e/docs-lazy.spec.ts` |
| | "load is memoised, a rejection clears the memo, prefetch runs once and swallows failure" | `src/item/item.test.tsx` |
| | "B8 idle docs / reports / annotation: no /api/* requests, one stream and no approvals, confirm or note chunk over 120 s" (no idle prefetch) | `e2e/budget.spec.ts` |
| R1.5 | "fails naming a dynamic entry with no cap"; "docs-reports-ui lines: new caps, each route sums entry + item + its parts, ..." | `scripts/check-size.test.mjs` |
| R1.6 | "One-Off: no spec docs, link to Overview" | `src/docs/docs.test.tsx` |
| | "One-Off item: no Docs tab, /docs shows the empty state" | `e2e/docs.spec.ts` |
| R1.7 | "every item tab but Assignments and the annotation view share one page component, ..." | `src/router.test.ts` |
| | "every R2.1 path loads directly into shell + its page + title" (incl. `/items/:id/assignments`) | `e2e/routes.spec.ts` |
| R9.1 | "${Done item} is read-only and keeps the doc" | `e2e/docs.spec.ts` |
| | "Read-only item Done: notes and highlights show, nothing can be added or sent" | `e2e/annotate.spec.ts` |
| | "read-only (terminal or other login) hides Approve merge and Override" | `src/item/header-actions.test.tsx` |
| | "${name}: plain rows" (Approvals for terminal and read-only) | `src/item/approvals.test.tsx` |
| | "read-only: terminal, other login, no set/fresh, or older version on screen -> no Approve" | `src/docs/approve.test.tsx` |
| | "read-only: gutter buttons disabled, no Add note" | `src/annotate/view.test.tsx` |
| R9.2 | "${another login's item} is read-only and keeps the doc" (Info banner) | `e2e/docs.spec.ts` |
| | "read-only hides Request changes and shows the Info banner" | `src/docs/docs.test.tsx` |
| | "read-only (terminal or other login) hides Approve merge and Override" | `src/item/header-actions.test.tsx` |
| R9.3 | "offline disables Approve with the reconnect hint" | `e2e/docs.spec.ts` |
| | "offline: Approve disabled with the reconnect hint" | `src/docs/approve.test.tsx` |
| | "busy or shell offline disables; offline shows the hint" | `src/item/confirm.test.tsx` |
| | "shell offline: disabled with Reconnect hint" | `src/item/approvals.test.tsx` |
| | "offline: disabled with Reconnect to send." (Request changes) | `src/annotate/request.test.tsx` |
| R9.4 | "refusal returns rule text; network and 401 return null so the editor offers Retry" (note text stays) | `src/annotate/notes.test.tsx` |
| | Session-ended flow itself is the shell's, covered by web-shell tests; no new test here. | |
| R9.5 | "leave guard: unsaved note text asks Discard changes?" | `e2e/annotate.spec.ts` |
| | "switching the editor target with unsaved text asks first"; "beforeunload guard armed during the window only" | `src/annotate/undo.test.tsx` |
| R10.1 | "defaultDoc: first pending-review, else last non-missing, else requirements (R10.1)" | `src/docs/model.test.ts` |
| | "switcher: letters, gate pips, aria-current on the default doc (first pending review)"; "?doc picks the doc; unknown falls back to the default" | `src/docs/docs.test.tsx` |
| | "?doc survives reload and Back returns to the previous doc" | `e2e/docs.spec.ts` |
| R10.2 | "body: skeleton, html, failure with Retry" | `src/docs/docs.test.tsx` |
| | "fetches each attachment id once for the page session (D18)"; "a failure is not cached: the next load fetches again" | `src/docs/rendered.test.ts` |
| R10.3 | "every record line renders" | `src/docs/docs.test.tsx` |
| | "docState follows the gate (D14)"; "docState: verbal approval ..."; "docState: changed after approval ..."; "recordText: ..." (7 tests) | `src/docs/model.test.ts` |
| | 04 states: "Design waits for you", "Requirements approved in the UI", "Design approved verbally", "Requirements edited after approval", "Changes requested with notes" | `e2e/docs.spec.ts` |
| R10.4 | "pending review and writable: Request changes links to the annotation view, Approve slot disabled" | `src/docs/docs.test.tsx` |
| | "Design waits for you"; "Requirements edited after approval" (Approve and Request changes show, Approve applies; RV1) | `e2e/docs.spec.ts` |
| | "changed after approval and resubmitted: Approve and Request changes show (R10.4)" (RV1) | `src/docs/approve.test.tsx` |
| R10.5 | "confirm copy names the doc and the shown hash; nothing sent before confirm"; "body carries AttachmentView.hash, via ui, quote null; state unchanged until 200"; "replayed counts as success; closed while busy still applies"; "refusal after close -> Error toast"; "network failure keeps the dialog; Retry reuses the key" | `src/docs/approve.test.tsx` |
| | "names doc and hash, sends nothing before confirm, held 200 keeps the old state"; "network failure: Retry sends the same Idempotency-Key" (Approve doc) | `e2e/confirm.spec.ts` |
| R10.6 | "missing doc: comes-after empty state with Open previous; Requirements has no action" | `src/docs/docs.test.tsx` |
| | "Tasks waits for Design"; "No requirements yet" | `e2e/docs.spec.ts` |
| R10.7 | "Docs body click opens the view" | `e2e/annotate.spec.ts` |
| R10.8 | "an event with a new current version shows its HTML and keeps ?doc" | `e2e/docs.spec.ts` |
| R10.9 | "stale doc: one request, new version shown with the banner, not approved" | `e2e/confirm.spec.ts` |
| | "doc-hash-mismatch: one request, item GET applied with set, banner, dialog closed"; "doc-hash-mismatch + failing item GET: load-failed copy, no newer-version claim, one request"; "doc-hash-mismatch after close: Error toast and re-fetch, no banner" | `src/docs/approve.test.tsx` |
| R11.1 | "Escape closes the Menu and sends the changed set once, in doc order"; "clicking the trigger with a changed set closes and sends once"; "closing with an unchanged set sends nothing"; "Cancel sends nothing; Save sends the set once"; "Auto Merge toggle sends set-auto-merge and shows the daemon value"; "refusal keeps the daemon value and shows an Error toast"; "One-Off item: Approvals shows Auto Merge only" | `e2e/approvals.spec.ts` |
| | "rows per type and state", "Auto Approve set" and "sends" describes (18 listed by `vitest list`), incl. "every Approvals row is a dt/dd pair, the Auto Merge switch too" (RV5) and "Toggle: a 200 with itemView null re-reads the item with fresh()" (RV4) | `src/item/approvals.test.tsx` |
| | "ItemPage Toggle: a 200 with itemView null re-reads the item with fresh()" (RV4) | `src/item/item.test.tsx` |
| R11.2 | "header Review <doc> links to that doc" | `e2e/stages.spec.ts` |
| | "Review <doc> link, Approve merge, Override" | `src/item/header-actions.test.tsx` |
| R11.3 | "names item and PR, nothing before confirm, held 200 keeps the header"; "network failure: Retry sends the same Idempotency-Key" (Approve merge) | `e2e/confirm.spec.ts` |
| | "03 PR · merge waits for you: Approve merge in the header" | `e2e/stages.spec.ts` |
| | "D20 copy: Approve merge"; "refusal -> rule text; 5xx -> network line" | `src/item/confirm.test.tsx` |
| | "closed while busy: 200 applies, toasts and announces; one request"; "open: refusal shows in the dialog, nothing applied" | `src/item/header-actions.test.tsx` |
| R11.4 | "reason required, nothing before confirm, held 200 keeps the header and banner"; "item outside the held stage: no move-back sentence"; "daemon refusal shows under the reason field"; "the stage stays the one captured at open when the flag changes" | `e2e/confirm.spec.ts` |
| | "Round cap reached: banner above the cards with the report link, Override" | `e2e/reports.spec.ts` |
| | "D20 copy: Override, item in the held stage / elsewhere"; "empty and whitespace reason disabled, text enabled" | `src/item/confirm.test.tsx` |
| | "ordinal: First..Fifth, else <n>th"; "ordinal: English suffix past Fifth" (RV9) | `src/reports/cap.test.ts` |
| R11.5 | "03 Specifying: ..."; "03 Code Review · round 2: ..."; "03 QA · cases: ..."; "03 QA · execution: ..." | `e2e/stages.spec.ts` |
| | "SpecCard: ..."; "ReviewCard: ..."; "QaCard ..." (7 tests) | `src/item/stages.test.tsx` |
| | "Specifying, Code Review, QA: the stages part (skeleton until its chunk loads)" | `src/item/item.test.tsx` |
| R11.6 | "network failure: Retry sends the same Idempotency-Key" (Approve merge, Override) | `e2e/confirm.spec.ts` |
| | "network failure: generic toast, retry of the same change reuses the key" | `src/item/approvals.test.tsx` |
| | "one key per opening, reused by retries; override reason trimmed" | `src/item/confirm.test.tsx` |
| R12.1 | "unknown attachment: File not found + link to Overview, nothing fetched"; "non-markdown: can't be annotated + download link"; "markdown: one gutter button per fixture block"; "spec doc: DocHead above the blocks, no custom title row" | `src/annotate/view.test.tsx` |
| | "keeps depth-0 div[data-l] blocks in order with their inner HTML" | `src/annotate/blocks.test.ts` |
| | "With notes: sent and draft cards, counts, highlights"; "B shows only its own notes; selection and drafts do not carry over"; "B's notes read failing never shows A's cards" (RV3) | `e2e/annotate.spec.ts` |
| | "useNotes: a new attachment starts loading and a failed read never shows the old cards" (RV3) | `src/annotate/notes.test.tsx` |
| R12.2 | "covers whole blocks of one row"; "spans rows in either order"; "covers the first and last rows" | `src/annotate/range.test.ts` |
| | "DOM selection snaps to the rows of anchor and focus inside the doc"; "Escape clears the range and the DOM selection; ..."; "bar text: Lines <s>–<e> + Primary Add note" | `src/annotate/selection.test.tsx` |
| | "Selecting a passage: gutter, Shift+Arrow extend, Escape clears" (mobile project: docked bar) | `e2e/annotate.spec.ts` |
| R12.3 | "Adding a note: add-note with target and lines, card numbered" | `e2e/annotate.spec.ts` |
| | "add and edit send the DS12 bodies with the Save's key"; "after a network failure the next Save resends the same key until a reply arrives" (RV2); "lost reply then Save with the same text resends the same key"; "lost reply then edit and Save sends a new key, so no idempotency-conflict"; "add editor moved to another range after a lost reply sends a new key" (RV13) | `src/annotate/notes.test.tsx` |
| R12.4 | "Editing a note: edit-note with the new body" | `e2e/annotate.spec.ts` |
| | "cards: Edit only on own drafts while writable; sent shows Sent" | `src/annotate/notes.test.tsx` |
| R12.5 | "Sending (held), then Sent with copyable CLI line" | `e2e/annotate.spec.ts` |
| | "200: set(itemView), Sent copy with the CLI line and Copy"; "hidden notes are not counted" | `src/annotate/request.test.tsx` |
| R12.6 | "add-note line-range-invalid: rule text under the editor, text kept"; "edit-note note-sent: rule text, text kept"; "request-changes no-notes: error banner, notes stay drafts" | `e2e/annotate.spec.ts` |
| | "refusal: Error banner with rule text, nothing applied" | `src/annotate/request.test.tsx` |
| | "a refusal restores the note with its rule text" | `src/annotate/deletes.test.ts` |
| R12.7 | "Custom markdown file: file header, no doc pip, same notes flow" | `e2e/annotate.spec.ts` |
| | "custom file: title row with name, detail and Close" | `src/annotate/view.test.tsx` |
| R12.8 | "Read-only item Done: notes and highlights show, nothing can be added or sent" | `e2e/annotate.spec.ts` |
| | "read-only: no Selection bar, nothing pressed" | `src/annotate/selection.test.tsx` |
| R12.9 | "Attachments card markdown row opens the view" | `e2e/annotate.spec.ts` |
| | "other files are download links; markdown opens the annotation view" | `e2e/attachments.spec.ts` |
| | "image is a thumb button, markdown opens the annotation view, other files download" | `src/attach/card.test.tsx` |
| R12.10 | "note bodyHtml"; "note preview (/api/render)" | `e2e/review-safety.spec.ts` |
| R12.11 | "Undo inside 6 s: no delete-note, card back with number and text"; "window end: exactly one delete-note" | `e2e/annotate-delete.spec.ts` |
| | "undo inside the window: card back, nothing sent"; "window end sends one delete-note, then notes re-fetch"; "window end 200 with item view: set(view, []), no fresh()" | `src/annotate/undo.test.tsx` |
| | "sends nothing before the window ends, then exactly one delete-note with its key"; "undo inside the window never sends" | `src/annotate/deletes.test.ts` |
| R12.12 | "in-app link inside the window: one request at once, return equals the fake"; "reload inside the window: beforeunload, accept -> nothing sent, note still a draft"; "Request changes inside the window: delete completes before request-changes" | `e2e/annotate-delete.spec.ts` |
| | "unmount flushes every pending delete at once" | `src/annotate/undo.test.tsx` |
| R13.1 | "Code Review rounds: default latest report, Running row has no link"; "QA phase 1: cases in review"; "mobile: list first, report as its own screen with stacked run rows and back link" | `e2e/reports.spec.ts` |
| | "rows: rounds, Running round without a link, QA phase 1 and run rows"; "default selection: latest report, aria-current, rendered body" | `src/reports/reports.test.tsx` |
| | "reportRows: ..." (3 tests); "defaultReport is the latest report attachment by at" | `src/reports/model.test.ts` |
| R13.2 | "QA phase 2: run report with summary and table" | `e2e/reports.spec.ts` |
| | "selected run: title, summary, table with waiver note and follow-up link" | `src/reports/reports.test.tsx` |
| | "runSummary counts a waived case only as waived (R13.2)" | `src/reports/model.test.ts` |
| R13.3 | "No reports yet" | `e2e/reports.spec.ts` |
| | "empty: No reports yet" | `src/reports/reports.test.tsx` |
| | "reportRows: no data -> no rows (R13.3)" | `src/reports/model.test.ts` |
| R13.4 | "Code Review rounds: default latest report, Running row has no link" | `e2e/reports.spec.ts` |
| | "reportRows: rounds with their report, Running when report is null" | `src/reports/model.test.ts` |
| R13.5 | "Round cap reached: banner above the cards with the report link, Override" | `e2e/reports.spec.ts` |
| R13.6 | "a report that fails to load shows Couldn't load this report.; Retry renders it"; "unknown ?report falls back with replace (desktop: default report, mobile: list)" | `e2e/reports.spec.ts` |
| | "selected round report: no run table; load failure shows Retry"; "unknown ?report renders the default (replace runs in an effect)" | `src/reports/reports.test.tsx` |
| R14.1 | "gateText covers every DocGate"; "viaText and approverText give 04 record parts"; "verdictText and phaseText give 06 chips and rows"; "outcomeText and failText give 06 run table values"; "noteStateText covers every NoteState"; "kindText covers every AttachmentKind"; "an unknown value falls back instead of throwing" | `src/text/review.test.ts` |
| | "cards: state words come from noteStateText (R14.1)" (RV14, the notes panel uses the table) | `src/annotate/notes.test.tsx` |
| | Exhaustiveness (`assertNever`) is proven by `pnpm run typecheck`. `kindText` is tested but has no call site. | |
| R14.2 | "every variant maps to non-empty text"; "unknown variant falls back to the refusal's Error.message when given" | `src/text/rules.test.ts` |
| | "refusal -> rule text; 5xx -> network line" | `src/item/confirm.test.tsx` |
| R14.3 | No test: placement is enforced by the entry cap in `check-size.mjs` (entry 40 170 / 40 960) and by the E3 ruling; "routes.ts has no static import of the item page (DS18)" guards the entry graph | `src/router.test.ts` |
| R15.1 | "aria-current on tabs, doc switcher and report rows" | `e2e/a11y.spec.ts` |
| R15.2 | "keyboard-only annotate: gutter, Shift+Arrow, Enter, save; announced"; "keyboard-only approve; announced"; "Request changes: Sending is disabled, Sent is a status" | `e2e/a11y.spec.ts` |
| | "closed while busy: 200 applies, toasts and announces; one request" | `src/item/header-actions.test.tsx` |
| R15.3 | "keyboard-only annotate: gutter, Shift+Arrow, Enter, save; announced" | `e2e/a11y.spec.ts` |
| | "keyboard: Enter/Space select the block, Shift+Arrow extends, Enter in range adds" | `src/annotate/selection.test.tsx` |
| | "grows by one block down and up"; "clamps at the document edges" | `src/annotate/range.test.ts` |
| R15.4 | "${Approve / Approve merge / Override}: open focus, Escape idle and busy returns focus, held 200 still updates" | `e2e/a11y.spec.ts` |
| | "busy after close: focus on the trigger, value from the daemon on 200"; "Save while busy: focus back on the trigger" | `e2e/approvals.spec.ts` |
| | "focus on open" and "close" describes | `src/item/confirm.test.tsx` |
| R15.5 | "no horizontal scroll at 1440, 393 and 320"; "dark frames: docs, reports and annotation use the dark palette" (docs, reports and annotation describe) | `e2e/a11y.spec.ts` |
| | "Design waits for you · Dark" | `e2e/docs.spec.ts` |
| | "Code Review rounds · Dark" | `e2e/reports.spec.ts` |
| | "With notes · Dark" | `e2e/annotate.spec.ts` |
| R16.1 | No test: process step. Task 1 (426bb3b) reported entry, group and route bytes in journal.md before any feature task. | |
| R16.2 | "docs-reports-ui lines: ..."; "fails naming a group over its cap"; "fails naming a route over its cap"; "exits 1 naming entry over budget" | `scripts/check-size.test.mjs` |
| | `pnpm run build` exit 0 at the head (section 1 final numbers). | |
| R16.3 | No test: commit-message rule. All 18 cap commits quote the human ruling (`git log -- web/scripts/check-size.mjs`). | |
| R16.4 | "B14 warm Docs chunk: tab click -> doc header painted <= 600 ms"; "B15 warm Reports chunk: tab click -> report list painted <= 600 ms" (also B16 Selection bar <= 300 ms) | `e2e/perf.spec.ts` |
| R16.5 | range snap: `src/annotate/range.test.ts` "snap"; keyboard extend: "extend" (same file) and `src/annotate/selection.test.tsx`; report counts and run summary: `src/reports/model.test.ts`; Reports count: "counts review reports, QA case reviews and QA runs only (D15)" `src/reports/count.test.ts` and "reportOf: review reports -> review, QA case reviews and runs -> qa, else null (D15)" `src/reports/cap.test.ts`; default doc, D14 state, record text, D6 hash: `src/docs/model.test.ts` ("shownHash returns the current attachment's hash, never its id (D6)"); D8 timing: `src/annotate/deletes.test.ts`, `src/annotate/undo.test.tsx`; Override reason: "empty and whitespace reason disabled, text enabled" `src/item/confirm.test.tsx`; R14 switches: `src/text/review.test.ts` | Vitest |
| R16.6 | 04: `e2e/docs.spec.ts`; 06: `e2e/reports.spec.ts`; 14: `e2e/annotate.spec.ts`, `e2e/annotate-delete.spec.ts`; 03 stages and merge waits: `e2e/stages.spec.ts`; header actions and Override: `e2e/confirm.spec.ts`; Approvals: `e2e/approvals.spec.ts`; lazy, chunk error, Retry, prefetch: `e2e/docs-lazy.spec.ts`; offline and read-only: `e2e/docs.spec.ts`, `e2e/annotate.spec.ts`; keyboard: `e2e/a11y.spec.ts`; payloads "doc body", "review report", "note bodyHtml", "note preview (/api/render)": `e2e/review-safety.spec.ts`. Console and CSP failure: shared fixture; `review-safety.spec.ts` allows exactly the two blocked-payload CSP reports (amendment A16) | Playwright |
| R16.7 | No test: CI record. All seven web CI steps exit 0 on the spec branch head; command, exit code and duration in the task 19 worker_done and journal.md | |
| R16.8 | This file. | |
| R16.9 | "names doc and hash, sends nothing before confirm, held 200 keeps the old state"; "stale doc: one request, new version shown with the banner, not approved" | `e2e/confirm.spec.ts` |
| | "approve-doc: gate, hash mismatch after swapDoc, via ui, replay by key" (fake daemon) | `e2e/fake.spec.ts` |
| R16.10 | Approve doc, Approve merge and Override describes (held 200, nothing before confirm, reason required, refusal under the field) | `e2e/confirm.spec.ts` |
| R16.11 | all five tests | `e2e/annotate-delete.spec.ts` |

## 3. Shipped amendments and deviations

### Amendments vs design.md

- **A1** `item/Confirm.tsx` (design.md) shipped as `src/item/ConfirmDialog.tsx`: the planned name clashes with `src/item/confirm.tsx` on a case-insensitive file system.
- **A2** `annotate/Notes.tsx` shipped as `src/annotate/NotesPanel.tsx`: clash with `notes.ts` (coord 12, Q msg_24250f2f9f93).
- **A3** ConfirmDialog is its own lazy gesture group with its own cap; DocHead loads it on the Approve gesture, not with the docs group (DS5 / Budgets; C ruling (b), Q msg_ce69d5c61660).
- **A4** `src/item/kv.tsx` holds `Panel` and `Kv`, shared by `HistoryList.tsx`, `Details.tsx` and `stages.tsx` (task 9 O3, Q msg_382bd02eba63).
- **A5** `src/reports/cap.ts` is the single home of `ordinal`, `capTitle`, `CAP_BODY`, `openReport` and `reportOf`, the one is-report predicate used by `reports/count.ts`, `reports/model.ts` and `item/Notice.tsx` (ruling A, Q msg_7cf8efa04f97; RV11).
- **A6** `src/text/pre.ts` holds the pre-condition text moved out of `text/rules.ts` and the entry (E3, msg_d2fd85881c0d).
- **A7** `src/ui/Toggle.tsx` and `src/ui/toggle.css` split from `ui/controls.css` (O3 msg_e89e430dc536, P1 msg_ec9f94e04634).
- **A8** DS5 `doc-hash-mismatch` path does an item GET + `set(view, [])` instead of `fresh()`; MISMATCH copy only when that GET applied, else LOAD_FAILED (F9, F10).
- **A9** Delete-note 200 item view is applied with `set(view, [])` (F11).
- **A10** D1: leave guard during the delete window is a `beforeunload` listener, not `useLeaveGuard` (one router guard slot).
- **A11** D2: the Discard dialog lives inside the lazy `NoteEditor`.
- **A12** CSS hides the DocHead "Request changes" link inside the annotation view (`annotate.css`).
- **A13** Mobile Request changes bar docks at the bottom of the notes panel, not under the focused note.
- **A14** Approvals busy controls use `aria-disabled` / `aria-readonly` instead of `disabled`, so focus stays on the trigger (task 8 rework).
- **A15** Blocked run tone is one rule in `item.css`; `runTone` lives in `src/reports/model.ts` (F6, F7). No Code Review panel without rounds, since 03 has no empty copy (F8).
- **A17** `KINDS` (doc order) is exported from `src/board/Card.tsx` and is the doc order this spec uses in `docs/DocHead.tsx`, `docs/DocsTab.tsx`, `docs/model.ts`, `item/approvals.tsx`, `item/stages.tsx`, `item/Details.tsx`, `item/Header.tsx` and `text/pre.ts`. The entry already holds the array, so lazy chunks import it and the entry gains only the export (+4 B) (RV12, RV16).
- **A18** Note Save keys by command body: the same body reuses its key until a reply, a changed body or line range gets a new key (RV2, RV13). `useNotes` resets per attachment and Panel is keyed by part name and attachment, so notes, selection, editor and drafts never carry over (RV3).
- **A19** Approvals Toggle falls back to `fresh()` on a 200 with `itemView` null; ItemPage passes `fresh` to both Details uses (RV4). The Auto Merge row is a dt/dd pair (RV5).
- **A20** DocHead shows Approve and Request changes whenever the gate is pending-review, including changed-after-approval (RV1). Notes panel state words come from `noteStateText` and note times use `useNow` (RV14, RV18). Reports tab case reviewers render through `actorText` (RV15).
- **A16** `e2e/review-safety.spec.ts` allows exactly the two blocked-payload CSP reports (`script-src-attr`, `script-src-elem`), as `threads.spec.ts` does; design.md:255 and tasks.md:275 say "no CSP violation". The fake serves unsanitised HTML so CSP is proven as the second wall (C ruling, coord 18).

### Files widenings (accepted by C)

- Task 15: `src/item/Notice.tsx`, `src/reports/model.ts`, `src/reports/cap.ts` + tests.
- Task 7: `src/docs/DocsTab.tsx`.
- Task 8: `src/item/ItemPage.tsx`, `src/item/item.test.tsx`, `src/ui/Toggle.tsx`, `src/ui/toggle.css`, `src/ui/controls.css`.
- Task 9: `src/item/kv.tsx`, `src/item/HistoryList.tsx`, `src/item/Details.tsx`.
- Task 13: `src/annotate/NoteEditor.tsx`, `src/annotate/text.ts`, `src/annotate/view.test.tsx`, `src/annotate/notes.test.tsx`.
- Task 14: `src/annotate/deletes.ts`, `src/annotate/deletes.test.ts`.
- F11: `src/annotate/NotesPanel.tsx`, `src/annotate/AnnotateView.tsx`.
- Task 17: `e2e/attachments.spec.ts` (markdown row now links to the annotation view).
- Review round 1 (a9b0f47): `src/board/Card.tsx` (`KINDS` export), `src/item/Header.tsx`.

### Deviations (owner)

- **DV1** Code Review rows and reports omit finding counts. Owner: api-gaps-2 (seam `reports/model.ts` `roundRow`).
- **DV2** Round cap banner ordinal from `rejections`, no cap value. Owner: api-gaps-2 (seam `item/confirm.tsx` `capText`).
- **DV3** QA phase 1 shows overall `caseVerdict` and cases file, no per-case review table. Owner: api-gaps-2 (seam `reports/QaCard.tsx` phase 1).
- **DV4** 04 Tasks live progress not built. Owner: W4.
- **DV5** "in the CLI" approval record, tab and card loading and error states, note refusal states have no frame. Owner: this spec; accepted at the design gate (msg_810a92f71a67).
- **DV6** Approve and Approve merge confirmations have no frame; Override follows 06 and 07.1. Owner: this spec; foreman condition 1 (msg_171d5886ee76).
- **DV7** Gutter numbers per daemon block (`data-l` from-to), not per source line. Owner: api-gaps-2. Note for api-gaps-2: the daemon marks depth-0 blocks only; per-line `data-l` marks would allow a per-line gutter; seam `annotate/blocks.ts` `parseBlocks` (accepted msg_810a92f71a67).
- **DV8** Approvals changes are not optimistic (busy until the daemon answers); 04 shows no in-flight state. Owner: this spec; accepted at the design gate (msg_810a92f71a67).

## 4. Review

Two independent assisted-review rounds on `git diff main...HEAD` for `web/`. Round 2 fixes had no third review (limit two rounds).

- **Round 1** RV1-RV12. Fixed: RV2, RV3 (80a8804), RV1, RV4-RV7, RV9, RV11, RV12 (a9b0f47), RV4 ItemPage wiring (d87e6ae), caps 9a3d013. RV8 was a false positive: `PARAM.tab` already makes `/items/X/foo` not-found, and `src/router.test.ts` now pins it.
- **Round 2** verified the round 1 fixes and found RV13-RV18. Fixed: RV13-RV16, RV18 (dae0429), no cap change.

Not fixed:

- **RV10** The refusal check and the ask/confirm state machine are duplicated across 5 modules. Fixing it is a refactor of tested working code, out of scope.
- **RV17** Panel keyed by attachment remounts and flashes a skeleton on attachment change. The remount is what resets selection, editor and drafts.
- `kindText` in `src/text/review.ts` is tested but unused. No call site in scope.
