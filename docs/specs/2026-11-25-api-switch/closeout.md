# Closeout: 2026-11-25-api-switch

Paths are relative to `web/`. `e2e/*.spec.ts` = Playwright (desktop and mobile projects), `src/**/*.test.ts(x)` and `scripts/*.test.mjs` = Vitest. Final measured = `pnpm run build` at spec branch head 04f3acf (after the review fix commits; no cap changed since 6fe7137). `git diff main --name-only -- web/src/api` is empty.

Foreman rulings referenced: requirements msg_5abe44d9dcd5, design msg_f1ea969a249d, tasks msg_6e72021cfbcc, entry 40 567 msg_77af3bb2f4a4, task 4 O3 msg_1058b9f51460, axe O2 msg_e4fae42deea1.

## 1. Deviation removal

| Deviation | Req | Unit test (file: name) | E2E test (file: name) |
|---|---|---|---|
| board-ui DV2 | R1 | `src/text/labels.test.ts`: "projectLabel uses the Orca project name" | `e2e/filters.spec.ts`: "project menu and chip show Orca names" |
| board-ui DV3 | R2 | `src/board/filters.test.ts`: "text filter uses daemon search hits" | `e2e/filters.spec.ts`: "text filter matches description through search" |
| board-ui DV11 | R3 | `src/item/pr.test.ts`: "per-job checks and URLs" | `e2e/item.spec.ts`: "PR panel checks, Open PR, Open run" |
| board-ui DV12 | R4 | `src/item/seal.test.ts`: "tampered files, actions"; `src/item/changes.test.tsx`: "ShowChanges" | `e2e/item.spec.ts`: "tampered show changes and restore" |
| board-ui DV13d (restore part) | R4.4-R4.9 | `src/item/confirm.test.tsx`: "restore"; `src/item/header-actions.test.tsx`: "Restore sealed version" | `e2e/item.spec.ts`: "tampered show changes and restore", "tampered: offline disables Restore" |
| board-ui DV15 | R5 | `src/item/lww.test.ts`: "notice names fields and machines"; `src/text/history.test.ts`: "lww row: design text, today's text when fields or machine is missing" | `e2e/item.spec.ts`: "two-machine notice names field and machine" |
| board-ui D1 / DS2 | R6 | `src/move/flow.test.ts`: "targets from entry moves, no read" | `e2e/drag.spec.ts`: "drag start sends no item read" |
| board-ui DV19 | R6.4 | `src/move/flow.test.ts`: "needs.assignee is rejected with design text" | `e2e/drag.spec.ts`: "planned to in progress shows needs an assignee"; "mobile sheet" > "planned to in progress shows needs an assignee in the Move to sheet" |
| item-form DV4 | R7 | `src/form/locks.test.ts`: "locks from ItemView.locks"; `src/form/page.test.tsx`: "in progress edit shows locks from first paint and the assigned banner" | `e2e/form-edit.spec.ts`: "in progress edit shows locks and assigned banner" |
| item-form DV7 | R8 | `src/form/submit.test.ts`: "create carries deps and skips in one request" | `e2e/form-create.spec.ts`: "create with deps and skips is one request; refusal creates nothing" |

## 2. Bundle caps (PR notice)

Every cap in `scripts/check-size.mjs` this spec touched or added. Delegation, human ruling (a): "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements. Don't bother me with such small decisions. Make them yourself." Every cap commit quotes it (dd8e3eb, 0e06275, 108bc11, 27874f1, 92727ca, 275ebfb: 6 of 6). Group and route caps follow NFR Performance (measured + 128 B for approved feature code or chunking overhead, tasks approval msg_6e72021cfbcc).

Start = value on main for caps that existed, else the task 1 value (dd8e3eb). Steps = commit -> new cap. 275ebfb is the task 5 merge (merge worker task_c371398ad777): every cap the merged build measured differently from both parents reset to measured + 128 B.

### Entry rulings

| Step | Entry (B) | Ruling |
|---|---|---|
| main before task 1 | 40 170 | hard cap 40 960 (G4) |
| design approval | threshold 40 560 (400 B headroom) | msg_f1ea969a249d (DS13) |
| task 1 (dd8e3eb), search inline or lazy | 40 699 -> 40 560 | C: needItem and dialog wiring to lazy move UI, search state lazy in `board/search.ts` (DS13 lazy path) |
| task 3 (0e06275) | 40 567 | msg_77af3bb2f4a4: +7 B `fieldLabel` export binding accepted; export-binding costs within rule up to hard stop 40 600 B |
| task 4 (108bc11), before O3 | 40 611 | msg_1058b9f51460 (O3): lazy-only routes in lazy route modules `client/seal.ts`, `client/search.ts`, no duplication |
| task 4 (108bc11), after O3 | 40 548 | as above |
| task 4 rework (27874f1) | 40 554 | within rule |
| task 5 merge (275ebfb) | 40 555 | within rule |
| head 4ab1111 | 40 555 | 5 B under 40 560, 405 B under 40 960 |
| review fixes (a6b6e5d, cdaf447, 23bffe7, 04f3acf), head 04f3acf (final) | 40 587 | msg_77af3bb2f4a4: within hard stop 40 600 (13 B under), 373 B under 40 960 |

### Group and route caps

| Cap | Start | End | Steps | Final measured | Ruling | Reason |
|---|---|---|---|---|---|---|
| Entry | 40 960 | 40 960 | none | 40 587 | see Entry rulings | hard cap, never edited |
| Form group `src/form/FormPage.tsx` | 20 042 | 19 820 | 92727ca 19 814, 275ebfb 19 820 | 19 681 | (a) | one-request create, handoff path removed (net smaller); merge chunk shift |
| Item group `src/item/ItemPage.tsx` | 13 537 | 14 312 | 0e06275 13 996, 108bc11 14 283, 27874f1 14 307, 275ebfb 14 312 | 14 178 | (a); msg_77af3bb2f4a4 | PR checks and links, two-machine text (task 3); tampered notice, Show changes gesture, Restore header action (task 4); re-read after restore (rework) |
| Move to `src/move/MoveTo.tsx` | 6 403 | 6 533 | 275ebfb 6 533 | 6 398 | (a) | needItem in lazy move UI (task 1); merge chunk shift |
| Dialogs `src/move/dialogs.tsx` | 3 893 | 3 901 | 275ebfb 3 901 | 3 767 | (a) | merge chunk shift |
| Threads group `src/threads/ThreadsTab.tsx` | 9 887 | 9 895 | 275ebfb 9 895 | 9 759 | (a) | merge chunk shift |
| Compose group `src/threads/Composer.tsx` | 7 412 | 7 424 | 275ebfb 7 424 | 7 290 | (a) | merge chunk shift |
| Attachments group `src/attach/AttachmentsCard.tsx` | 2 761 | 2 802 | 275ebfb 2 802 | 2 669 | (a) | merge chunk shift |
| Upload group `src/attach/upload.tsx` | 2 945 | 2 970 | 275ebfb 2 970 | 2 834 | (a) | merge chunk shift |
| Docs group `src/docs/DocsTab.tsx` | 8 068 | 8 113 | 275ebfb 8 113 | 7 976 | (a) | merge chunk shift |
| Reports group `src/reports/ReportsTab.tsx` | 6 746 | 6 762 | 275ebfb 6 762 | 6 625 | (a) | merge chunk shift |
| Annotate group `src/annotate/AnnotateView.tsx` | 12 856 | 12 979 | dd8e3eb 12 989, 275ebfb 12 979 | 12 842 | (a) | shared chunk shift from task 1 entry code; merge |
| Note editor group `src/annotate/NoteEditor.tsx` | 7 056 | 7 194 | dd8e3eb 7 188, 275ebfb 7 194 | 7 060 | (a) | shared chunk shift from task 1 entry code; merge |
| Stage cards group `src/item/stages.tsx` | 4 301 | 4 343 | 275ebfb 4 343 | 4 212 | (a) | per-job check rows with links (task 3); merge |
| Confirm group `src/item/confirm.tsx` | 2 729 | 3 167 | 108bc11 3 178, 27874f1 3 164, 275ebfb 3 167 | 3 032 | (a) | Restore kind, texts, lost-then-not-tampered (task 4); files prop (rework) |
| Confirm dialog group `src/item/ConfirmDialog.tsx` | 1 755 | 1 764 | 275ebfb 1 764 | 1 633 | (a) | merge chunk shift |
| Search group `src/board/search.ts` (new) | 405 (dd8e3eb) | 440 | 275ebfb 440 | 331 | (a); DS13 lazy path (tasks.md task 1) | board search state, lazy on first non-empty text |
| Changes group `src/item/changes.tsx` (new) | 199 (dd8e3eb) | 1 228 | 108bc11 1 225, 27874f1 1 228 | 1 097 | (a) | Show changes view (task 4); shell in task 1 |
| Route `/board` (new own cap) | 53 248 (`ROUTE_BUDGET`) | 40 995 | dd8e3eb 40 965, 275ebfb 40 995 | 40 918 | (a); DS13 lazy path | entry + search group; own cap below the default budget |
| Route `/items/:id` | 56 522 | 57 251 | 0e06275 56 946, 108bc11 57 213, 27874f1 57 241, 275ebfb 57 251 | 57 144 | (a) | entry + item group raises above |
| Routes `/items/new`, `/items/:id/edit` | 60 184 | 60 375 | dd8e3eb 60 609, 92727ca 60 365, 275ebfb 60 375 | 60 268 | (a) | entry growth (task 1); form group shrink (task 5) |
| Route `/items/:id/threads` | 61 854 | 62 545 | 0e06275 62 241, 108bc11 62 505, 27874f1 62 534, 275ebfb 62 545 | 62 438 | (a) | entry + item group raises |
| Route `/items/:id/threads+compose` | 66 568 | 67 267 | 0e06275 66 956, 108bc11 67 225, 27874f1 67 252, 275ebfb 67 267 | 67 158 | (a) | entry + item group raises |
| Route `/items/:id+stage` | 60 284 | 61 466 | dd8e3eb 60 650, 0e06275 61 160, 108bc11 61 425, 27874f1 61 451, 275ebfb 61 466 | 61 356 | (a) | entry + item + stage cards raises |
| Route `/items/:id/docs` | 59 674 | 60 763 | dd8e3eb 59 959, 0e06275 60 465, 108bc11 60 725, 27874f1 60 755, 275ebfb 60 763 | 60 655 | (a) | entry + item group raises |
| Route `/items/:id/reports` | 58 513 | 59 702 | dd8e3eb 58 897, 0e06275 59 399, 108bc11 59 662, 27874f1 59 693, 275ebfb 59 702 | 59 594 | (a) | entry + item group raises |
| Route `/items/:id/attachments/:at` | 64 412 | 65 629 | dd8e3eb 64 843, 0e06275 65 330, 108bc11 65 593, 27874f1 65 616, 275ebfb 65 629 | 65 521 | (a) | entry + item + annotate raises |
| Route `/items/:id/attachments/:at+note` | 69 348 | 70 606 | dd8e3eb 69 820, 0e06275 70 302, 108bc11 70 567, 27874f1 70 591, 275ebfb 70 606 | 70 495 | (a) | entry + item + annotate + note editor raises |

Not touched: `src/item/approvals.tsx` (1 449, measured 1 317). Total (no cap): 111 187. `scripts/check-size.test.mjs` pins the new rows: "form routes cap at 60375, /items/:id at 57251, /board at 40995", "fails naming a form route over 60375", "api-switch task 1 rows: search on /board, changes capped on no route".

Drag budget B7 (`e2e/perf.spec.ts` "B7 50-event item, moves served: gesture start -> targets shown <= 180 ms"): median 12.2 ms (task 7) / 16.9 ms (verify) with `moves` served; 21-23 ms without; budget 180 ms.

## 3. Requirement to test

| Criterion | Test name | File |
|---|---|---|
| R1.1 | "projectLabel uses the Orca project name" | `src/text/labels.test.ts` |
| R1.2 | "projectLabel uses the Orca project name" (null system, absent `projects`, unknown key -> key) | `src/text/labels.test.ts` |
| R1.3 | "seam: system projects lookup only in text/labels.ts"; "project menu and chip show Orca names" | `src/seams.test.ts`; `e2e/filters.spec.ts` |
| R1.4 | "project menu and chip show Orca names" (URL and state keep the key) | `e2e/filters.spec.ts` |
| R2.1 | "text filter uses daemon search hits"; "text filter matches description through search" | `src/board/filters.test.ts`; `e2e/filters.spec.ts` |
| R2.2 | "answer after clear is dropped; empty text sends nothing (R2.2, R2.3)" | `src/board/filters.test.ts` |
| R2.3 | "one request per debounce window, latest text"; "answer after a newer text is dropped"; "answer after clear is dropped; empty text sends nothing (R2.2, R2.3)"; "a held answer for older text is dropped when newer text answers"; "a held answer is dropped after the text is cleared" | `src/board/filters.test.ts`; `e2e/filters.spec.ts` |
| R2.4 | "board change re-runs the same text (R2.4)" | `src/board/filters.test.ts` |
| R2.5 | "search input accepts at most 200 characters (R2.5)"; "search input holds at most 200 characters; the fake counts code points" | `src/board/filterbar.test.tsx`; `e2e/filters.spec.ts` |
| R2.6 | "failure falls back to local id/title match (R2.6)"; "entry loads search on the first non-empty text, local match until then"; "a failed search chunk load clears pending, local match stays (R2.6)"; "search failure (503 / network) filters by id and title locally, no banner or toast" | `src/board/filters.test.ts`; `e2e/filters.spec.ts` |
| R2.7 | "pending keeps the previous result set (R2.7)"; "same-text re-run keeps pending false so No match does not flicker; new text still pends"; "the first entry search pends while its request is in flight (R2.7)" | `src/board/filters.test.ts` |
| R3.1 | "per-job checks and URLs"; "PR: one row per check, name links only when href"; "PR panel checks, Open PR, Open run" | `src/item/pr.test.ts`; `src/item/item.test.tsx`; `e2e/item.spec.ts` |
| R3.2 | "per-job checks and URLs" (https only); "PR: one row per check, name links only when href" | `src/item/pr.test.ts`; `src/item/item.test.tsx` |
| R3.3 | "no checks: single CI row, no Open run (checks %j)" (absent and empty); "PR panel checks, Open PR, Open run" (both states) | `src/item/pr.test.ts`; `e2e/item.spec.ts` |
| R3.4 | "Open PR" > "present with prUrl (mobile %s), absent without"; "Open PR only for an https prUrl" | `src/item/header-actions.test.tsx`; `src/item/item.test.tsx` |
| R3.5 | "red CI with a failing check: title names it, Open run from runUrl" | `src/item/item.test.tsx` |
| R3.6 | "red CI with a failing check: title names it, Open run from runUrl"; "PR panel checks, Open PR, Open run" | `src/item/item.test.tsx`; `e2e/item.spec.ts` |
| R4.1 | "tampered files, actions"; "tampered notice" > "body names the files; Show changes prefetches, its chunk loads only on the gesture", "no tampered list: no action" | `src/item/seal.test.ts`; `src/item/item.test.tsx` |
| R4.2 | "ShowChanges" > "loading: title, summary and skeleton rows", "requests the item's seal on mount", "error: daemon message or network text, Retry re-requests", "loaded" > "text diff in a code block, change labels", "binary: sizes and short hashes of both sides; missing side omitted", "truncated -> Diff shortened, only on that path"; "tampered show changes and restore" | `src/item/changes.test.tsx`; `e2e/item.spec.ts` |
| R4.3 | "markup payloads in a changed file render as text"; "tampered show changes and restore" (`window.__px` undefined) | `src/item/changes.test.tsx`; `e2e/item.spec.ts` |
| R4.4 | "Restore sealed version" > "on a tampered terminal item, danger; ignores writable", "disabled while the shell is not writable", "absent without tampered"; "tampered: offline disables Restore" | `src/item/header-actions.test.tsx`; `e2e/item.spec.ts` |
| R4.5 | "restore" > "copy names the item and its files", "nothing sent before Confirm; one POST per Confirm, one key per opening"; "Restore: Enter opens with focus inside, Escape closes, focus returns, nothing sent" | `src/item/confirm.test.tsx`; `e2e/a11y.spec.ts` |
| R4.6 | "nothing sent before Confirm; one POST per Confirm, one key per opening"; "200 re-reads the item, toasts and announces; nothing changes before it" | `src/item/confirm.test.tsx`; `src/item/header-actions.test.tsx` |
| R4.7 | "200 re-reads the item, toasts and announces; nothing changes before it"; "tampered show changes and restore" | `src/item/header-actions.test.tsx`; `e2e/item.spec.ts` |
| R4.8 | "human-only -> fixed text; store -> daemon message; network -> retry text"; "refusal or failure keeps the dialog and the view; lost then not-tampered reloads"; "tampered show changes and restore" (`human-only`, `unclean`, `not-tampered`) | `src/item/confirm.test.tsx`; `src/item/header-actions.test.tsx`; `e2e/item.spec.ts` |
| R4.9 | "lost attempt then not-tampered is success"; "refusal or failure keeps the dialog and the view; lost then not-tampered reloads"; "tampered show changes and restore" (destroyed request then retry) | `src/item/confirm.test.tsx`; `src/item/header-actions.test.tsx`; `e2e/item.spec.ts` |
| R4.10 | "body names the files; Show changes prefetches, its chunk loads only on the gesture"; "tampered show changes and restore" (chunk fetched only on gesture) | `src/item/item.test.tsx`; `e2e/item.spec.ts` |
| R5.1 | "notice names fields and machines" > "R5.1 fields and winner", "join forms", "newest lww op is read"; "two-machine notice names field and machine" | `src/item/lww.test.ts`; `e2e/item.spec.ts` |
| R5.2 | "R5.2 both machines" | `src/item/lww.test.ts` |
| R5.3 | "R5.3 no winner machine" | `src/item/lww.test.ts` |
| R5.4 | "R5.4 no fields: today's text" | `src/item/lww.test.ts` |
| R5.5 | "R5.5 machine markup rendered as text" | `src/item/lww.test.ts` |
| R5.6 | "lwwLine"; "lww row: design text, today's text when fields or machine is missing"; "two-machine notice names field and machine" (History row "Title kept from mac-7f3a") | `src/item/lww.test.ts`; `src/text/history.test.ts`; `e2e/item.spec.ts` |
| R6.1 | "targets from entry moves, no read" (refusal text "Not from Planned"); "entry moves never name a stage the item may skip (skips unknown)" (DN4); "entry status behind the gesture's from (optimistic drop): item read, not stale moves"; "invalid-transition names the predecessor after skips" (`item: null` -> "Not from Planned"); "drag start sends no item read" | `src/move/flow.test.ts`; `src/text/rules.test.ts`; `e2e/drag.spec.ts` |
| R6.2 | "entry without moves: one item read (R6.2)"; "entries without moves read the item once per gesture" | `src/move/flow.test.ts`; `e2e/drag.spec.ts` |
| R6.3 | "needItem reads once per gesture; failure ends the gesture"; "hold awaits the item before sending"; "move dialog item (DS8)" > "dialog item is null (Skeleton) until the one read lands", "a failed item read fails the gesture, so the dialog closes"; "MoveTo dialog shows its Skeleton until the gesture's item lands (DS8)"; "Override dialog reads the item when it opens"; "Failed precondition dialog reads the item when it opens"; "Override dialog closes when its item read fails and sends nothing" | `src/move/flow.test.ts`; `src/board/board.test.tsx`; `src/move/move.test.tsx`; `e2e/drag.spec.ts` |
| R6.4 | "needs.assignee is rejected with design text" (board, Move to, item seed); "planned to in progress shows needs an assignee"; "planned to in progress shows needs an assignee in the Move to sheet" | `src/move/flow.test.ts`; `e2e/drag.spec.ts` |
| R6.5 | "board change refreshes targets while open (R6.5); moves gone -> read path" | `src/move/flow.test.ts` |
| R6.6 | "seam: .moves only in move/flow.ts" | `src/seams.test.ts` |
| R7.1 | "locks from ItemView.locks" > "every Field maps to its form key; assignee is ignored" | `src/form/locks.test.ts` |
| R7.2 | "absent or only assignee -> empty set"; "locks absent: fields editable, no assigned banner" | `src/form/locks.test.ts`; `e2e/form-edit.spec.ts` |
| R7.3 | "in progress edit shows locks from first paint and the assigned banner"; "served locks: read-only from first paint, banner, Save skips locked fields"; "served lock merges with a learned field-locked refusal"; "locked fields are named, described by the lock helper; page structure holds" | `src/form/page.test.tsx`; `e2e/form-edit.spec.ts`; `e2e/a11y.spec.ts` |
| R7.4 | "in progress edit shows locks from first paint and the assigned banner"; "served locks: read-only from first paint, banner, Save skips locked fields" | `src/form/page.test.tsx`; `e2e/form-edit.spec.ts` |
| R7.5 | "an unchanged locked field sends no command (R7.5)"; "served locks: read-only from first paint, banner, Save skips locked fields" | `src/form/submit.test.ts`; `e2e/form-edit.spec.ts` |
| R8.1 | "create carries deps and skips in one request"; "Spec body carries approvals, deps, skips and their reason in one body"; "one POST carries deps, skips and skipsReason; no command follows" | `src/form/submit.test.ts`; `src/form/state.test.ts`; `e2e/form-create.spec.ts` |
| R8.2 | "refusal maps to the field; nothing else is sent"; "refusal on a dependency target maps to its row"; "not-found on create: a dependency target goes to its row, other ids to the banner"; "dependency refusal shows on its row, nothing created, page stays on create"; "skip reason refusal shows at Reason, nothing created" | `src/form/submit.test.ts`; `src/form/errors.test.ts`; `e2e/form-create.spec.ts` |
| R8.3 | "One-Off body: planned, no quote, empty -> null, no approvals" (byte-equal `JSON.stringify`); "no deps or skips: body has none of the keys" | `src/form/state.test.ts`; `e2e/form-create.spec.ts` |
| R8.4 | "retry after a network failure reuses the key and the body"; "destroyed create, Retry reuses key and body, replayed Applied is success" | `src/form/submit.test.ts`; `e2e/form-create.spec.ts` |
| R8.5 | "one POST carries deps, skips and skipsReason; no command follows" (navigates to the item). Unreachability of the partial path: the handoff code, its "Created <id>." text and its two e2e tests are deleted (92727ca, 5877e89), so no test can reach it | `e2e/form-create.spec.ts` |
| R8.6 | existing edit `save()` tests, unchanged and green (no edit code changed) | `src/form/submit.test.ts` |
| R9.1 | "search: default matches id, title, description; 422 empty or over 200; onSearch"; "seal: default SealChanges (text, binary, truncated, markup); onSeal"; "restore: default clears tampered; onRestore refusals; recorded with key"; "opt-in builders: projects, entry moves, locks, PR links, tampered, lww" | `e2e/fake.spec.ts` |
| R9.2 | "default fixtures carry no api-switch optional field (R9.2)"; full `pnpm run e2e` green with default fixtures | `e2e/fake.spec.ts` |
| R9.3 | "route pins" > "search.boardSearch: GET …", "seal.sealChanges: GET /api/items/it%2F1/seal", "seal.restoreSeal: POST …"; "every route defined under client/ has a pin" (deviation, section 4) | `src/client/http.test.ts` |
| R9.4 | "seam: system projects lookup only in text/labels.ts", "seam: boardSearch only in board/search.ts", "seam: PR checks and links only in item/pr.ts", "seam: .tampered only in item/seal.ts", "seam: lww won/lost machines only in item/lww.ts", "seam: .moves only in move/flow.ts", "seam: .locks only in form/locks.ts" | `src/seams.test.ts` |
| R9.5 | none: process criterion. No regenerated types from api-gaps-2 on main yet; `git diff main --name-only -- web/src/api` is empty, so no generated file is hand-edited | n/a |
| R10.1 | none: this document, section 1 | `docs/specs/2026-11-25-api-switch/closeout.md` |
| R10.2 | none: this document, section 2; ruling (a) quoted in 6 of 6 cap commits | `docs/specs/2026-11-25-api-switch/closeout.md` |
| R10.3 | none: this table | `docs/specs/2026-11-25-api-switch/closeout.md` |
| R10.4 | none: this document, section 4; verdict ask is C's | `docs/specs/2026-11-25-api-switch/closeout.md` |

## 4. New deviations and deviations from requirement text

### New deviations (no design frame; list for the human notice)

| ID | Req | Shipped |
|---|---|---|
| DN1 | R4.2 | Show changes layout: `Overlay size="md"` (Dialog desktop, BottomSheet mobile), title "Changes since sealing", per path `<h3>` path, change label, `CodeBlock` diff or sizes and short hashes, "Diff shortened". No design frame |
| DN2 | R4.7 | Restore success: toast plus polite announcement "Sealed version restored.". No design frame |
| DN3 | R5.2 | LWW notice second sentence names the losing machine: "The other value, from <lostOn>, is in history." Design 03 names only the winner |
| DN4 | R6.1 | Review R2-F2 (23bffe7): on the board-data drag path (no item read) an invalid-transition target says "Not from <from>" instead of "Only after <previous>", because `BoardEntry` carries no skips. "Only after <previous>" is unchanged wherever the item is known. Owner: later Rust spec, skips on `BoardEntry` (foreman msg_edbdc7a9e96e) |

### Deviations from requirement text

| ID | Req | Requirement text | Shipped | Ruling |
|---|---|---|---|---|
| DR1 | R9.3 | "each SHALL be one function in `web/src/client/routes.ts` (the only route table)" | `boardSearch` in lazy `client/search.ts`, `sealChanges` and `restoreSeal` in lazy `client/seal.ts`, beside `routes.ts`, to keep them off the entry. `http.test.ts` pins every route module plus a source scan that fails on an unpinned route | foreman O3 msg_1058b9f51460 |
| DR2 | NFR Usability | "axe clean in `web/e2e/a11y.spec.ts` for tampered with Show changes open, restore dialog, locked edit page" | No axe engine in the repo. `a11y.spec.ts` checks the new states with the existing a11y patterns (keyboard reach, focus inside, Escape, focus return, names and descriptions). Repo-wide axe is a separate human decision | foreman O2 msg_e4fae42deea1 |
| DR3 | R9.4 | search request home "`board/filters.ts` (or one board search module design.md names)" | home `board/search.ts` (DS13 lazy path); seam row "boardSearch" points there | tasks.md task 1 DS13 lazy path |
| DR4 | R8.5 | partial path "no longer reachable from create" | handoff code, its text and its two e2e tests deleted outright (92727ca, 5877e89) | tasks.md task 5 |

### Files widened by coordinator rulings

| Task | Files added | Ruling |
|---|---|---|
| 1 | `src/board/search.ts` | DS13 lazy path (tasks.md task 1) |
| 4 | `src/client/routes.ts`, `src/client/http.test.ts`, `src/client/seal.ts`, `src/client/search.ts`, `src/board/search.ts`, `src/board/filters.test.ts` | O3 msg_1058b9f51460 |
| 4 rework | `src/item/useItem.ts` and its test | C (R4.7 defect routed from task 8) |
| 6 | `src/form/errors.ts` line 63 comment | C O1 (doc comment hit the `.locks` seam scan) |

### Defects found and fixed in-spec

| ID | Defect | Found by | Fixed |
|---|---|---|---|
| DF1 | R4.7: no item re-read after restore 200 (no `itemView`, no live event) | task 8 e2e | task 4 rework 27874f1 (`fresh(true)`) |
| DF2 | `item/confirm.tsx` read `v.tampered` outside its seam | task 4 verify round 1 | task 4 rework 27874f1 (`files` prop from `sealView`) |

### Out-of-scope findings (for the verdict)

| ID | Finding | Owner |
|---|---|---|
| OS1 | Daemon restore adds no history op or live event, so other open clients do not see a restore until reload | Rust side, not this spec |
| OS2 | Details / approvals Toggle calls `fresh()` on a 200 without `itemView`; same no-re-read gap if no event follows | pre-existing, not this spec |
| OS3 | The corepack pnpm shim cannot launch pnpm 12.18.0 on this machine; gates ran the pinned binary from the corepack cache | local tooling |

Note for the verdict ask (C): list DN1-DN4 for the human notice, attach section 3 and section 5.

## 5. Independent review

| Round | Reviewer | Findings | Fixed (test-first) |
|---|---|---|---|
| 1 | fresh agent, `/developer-common:assisted-review` | F1 (minor): same-text search re-run flickers "No match". 12 other checks rejected | a6b6e5d |
| 2 | another fresh agent | R2-F1: the first entry search did not pend until its answer landed (R2.7) | cdaf447 |
| 2 | | R2-F2: entry-move refusal named a predecessor without knowing skips; now "Not from <from>" when no item is read (DN4) | 23bffe7 |
| 2 | | R2-F3: entry-moves path taken when `entry.status` did not match the gesture's from; now item read | 04f3acf |

Foreman ruling msg_edbdc7a9e96e: no third full round. An independent verifier checks the three round-2 fix commits (cdaf447, 23bffe7, 04f3acf) only.
