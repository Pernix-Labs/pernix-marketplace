# Closeout: 2026-11-25-entry-diet (one-off P61)

Goal: bring the first-load entry (index js + css + `theme-boot.js`, gzip 9, `web/scripts/check-size.mjs`) to 40 000 B or less with no behaviour change, so the next web spec has room. The hard cap stays 40 960 B and no requirement is trimmed. One-off: no requirements, design or tasks files. PR #23. Paths are relative to `web/`.

Human ruling quoted by every cap commit: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements. Don't bother me with such small decisions. Make them yourself."

## 1. Entry

| Commit | index js | index css | theme-boot.js | Entry |
|---|---|---|---|---|
| main 6792941 | 32 624 | 7 745 | 218 | 40 587 |
| af70f17 lazy-only API routes | | | | 40 469 |
| eedbdbd history-only labels | | | | 40 309 |
| f54e43f status, tabs, breadcrumb CSS | 32 336 | 7 481 | 218 | 40 035 |
| 699f2f7 theme-boot comment | 32 336 | 7 481 | 147 | 39 964 |
| c86a1bb review nits (`itemPath` export) | 32 346 | 7 481 | 147 | 39 974 |

Entry cap 40 960, never edited. Headroom to the 40 000 B goal: 26 B. Headroom to the cap: 986 B.

## 2. Moved modules

| Commit | Moved | From (entry) | To (lazy) | Entry saving |
|---|---|---|---|---|
| af70f17 | API routes `createItem`, `upload`, `attachmentUrl`, `rendered`, `notes`, `render` | `src/client/routes.ts` | lazy route modules `src/client/create.ts`, `src/client/files.ts` (renamed `src/client/attachments.ts` in c86a1bb), `src/client/render.ts` | 118 B |
| eedbdbd | `verdictLabel`, `prVerdictLabel`, `ciLabel`, `redCauseText` | `src/text/labels.ts` | `src/text/history.ts` (DS8 deviation, section 4) | 160 B |
| f54e43f | CSS rules `px-status*` (10), `px-tabs*` (8), `px-crumbs*` (4) | `src/ui/atoms.css` | `src/ui/status.css`, `src/ui/tabs.css`, `src/ui/crumbs.css`, each imported by its component | 274 B |
| 699f2f7 | `theme-boot.js` source comment (shipped unminified) | `public/theme-boot.js` | `getTheme` doc comment in `src/theme.ts` | 71 B |

Receiving chunks at c86a1bb: new `attachments-*.js` 227 B, `ItemPage-*.css` 1 157 -> 1 314 B, shared form/item `Toggle-*.css` 497 -> 751 B. Not moved: E1 and E2 (Vite modulePreload options; Safari 16.4 in Vite 8's default build target lacks `modulepreload`); `px-field` CSS (equal-specificity overrides in `src/ui/controls.css`, editor and composer CSS); tokens used only by lazy CSS (`src/ui/drift.test.ts` pins every token to `tokens.css`).

## 3. Group and route caps

Start = value on main 6792941. Steps = commit -> new cap, each measured + 128 at that commit. Final measured = `pnpm run build` at c86a1bb. The pins in `scripts/check-size.test.mjs` that mirror these caps take the same values.

| Cap | Start | End | Steps | Final measured | Reason |
|---|---|---|---|---|---|
| Route `/items/:id` | 57 251 | 57 440 | af70f17 57 440 | 57 310 | moved routes + shared attachments chunk |
| Route `/items/:id/threads` | 62 545 | 62 743 | af70f17 62 743 | 62 616 | moved routes + shared attachments chunk |
| Route `/items/:id/threads+compose` | 67 267 | 67 507 | af70f17 67 507 | 67 383 | moved routes + shared attachments chunk |
| Route `/items/:id+stage` | 61 466 | 61 651 | af70f17 61 651 | 61 523 | moved routes + shared attachments chunk |
| Route `/items/:id/docs` | 60 763 | 60 951 | af70f17 60 951 | 60 821 | moved routes + shared attachments chunk |
| Route `/items/:id/reports` | 59 702 | 59 890 | af70f17 59 890 | 59 762 | moved routes + shared attachments chunk |
| Route `/items/:id/attachments/:at` | 65 629 | 65 853 | af70f17 65 853 | 65 694 | moved routes + shared attachments chunk |
| Route `/items/:id/attachments/:at+note` | 70 606 | 70 856 | af70f17 70 856 | 70 696 | moved routes + shared attachments chunk |
| Group `src/form/FormPage.tsx` | 19 820 | 20 138 | f54e43f 20 138 | 20 037 | moved status/tabs/crumbs CSS |
| Group `src/item/ItemPage.tsx` | 14 312 | 14 839 | f54e43f 14 839 | 14 711 | moved status/tabs/crumbs CSS |
| Group `src/threads/ThreadsTab.tsx` | 9 895 | 10 407 | af70f17 10 159, f54e43f 10 407 | 10 276 | moved routes + shared attachments chunk; moved status/tabs/crumbs CSS |
| Group `src/threads/Composer.tsx` | 7 424 | 7 712 | f54e43f 7 712 | 7 596 | moved status/tabs/crumbs CSS |
| Group `src/attach/AttachmentsCard.tsx` | 2 802 | 3 056 | af70f17 3 056 | 2 915 | moved routes + shared attachments chunk |
| Group `src/attach/upload.tsx` | 2 970 | 3 221 | af70f17 3 221 | 3 077 | moved routes + shared attachments chunk |
| Group `src/docs/DocsTab.tsx` | 8 113 | 8 617 | af70f17 8 367, f54e43f 8 617 | 8 481 | moved routes + shared attachments chunk; moved status/tabs/crumbs CSS |
| Group `src/reports/ReportsTab.tsx` | 6 762 | 7 265 | af70f17 7 016, f54e43f 7 265 | 7 132 | moved routes + shared attachments chunk; moved status/tabs/crumbs CSS |
| Group `src/annotate/AnnotateView.tsx` | 12 979 | 13 496 | af70f17 13 269, f54e43f 13 496 | 13 354 | moved routes + shared attachments chunk; moved status/tabs/crumbs CSS |
| Group `src/annotate/NoteEditor.tsx` | 7 194 | 7 469 | f54e43f 7 469 | 7 347 | moved status/tabs/crumbs CSS |


Route totals, main -> c86a1bb (gzip B). Item routes grow because the moved bytes land in chunks they already load, plus the attachments chunk's fixed overhead and the moved CSS compressing worse outside the entry file.

| Route | main | c86a1bb | Delta |
|---|---|---|---|
| `/board` | 40 918 | 40 303 | -615 |
| `/items/:id` | 57 144 | 57 310 | +166 |
| `/items/:id/threads` | 62 438 | 62 616 | +178 |
| `/items/:id/threads+compose` | 67 158 | 67 383 | +225 |
| `/items/:id+stage` | 61 356 | 61 523 | +167 |
| `/items/:id/docs` | 60 655 | 60 821 | +166 |
| `/items/:id/reports` | 59 594 | 59 762 | +168 |
| `/items/:id/attachments/:at` | 65 521 | 65 694 | +173 |
| `/items/:id/attachments/:at+note` | 70 495 | 70 696 | +201 |
| `/items/new` | 60 268 | 60 011 | -257 |
| `/items/:id/edit` | 60 268 | 60 011 | -257 |

## 4. Deviations

| ID | Source | Text | Shipped | Ruling |
|---|---|---|---|---|
| DR1 (extended) | api-switch R9.3, DR1 | "each SHALL be one function in `web/src/client/routes.ts` (the only route table)" | Three more lazy route modules beside `routes.ts`, same pattern as `client/seal.ts` and `client/search.ts`: `client/attachments.ts` (`upload`, `attachmentUrl`, `rendered`, `notes`), `client/render.ts` (`render`), `client/create.ts` (`createItem`). Only lazy chunks import them. `client/http.test.ts` pins every route under its module, and its source scan fails on an unpinned route | P61 brief; coordinator review ruling on #23 |
| DS8 | board-ui design DS8 | "`labels.ts` (statuses, flags, types, pips, stages, gates, efforts, verdicts)" | `verdictLabel`, `prVerdictLabel`, `ciLabel` and `redCauseText` live in `text/history.ts`, their only importer besides `item/Notice.tsx`. `text/review.ts` (DS18) was measured as the home at 699f2f7: `history.ts` would import it, so the item chunk that every item page loads would carry it. Cost: `/items/:id` +479 B, `/items/:id/threads` +480 B, item group +456 B, entry +25 B. Kept in `history.ts` | coordinator review ruling on #23 |

## 5. Tests

No snapshot or assertion loosened. Test edits: route pins renamed to their modules (`create.createItem`, `attachments.upload`, `attachments.rendered`, `attachments.notes`, `render.render`); `vi.mock` targets follow the moved routes; `src/text/labels.test.ts` imports the moved labels from `./history`; cap pins in `scripts/check-size.test.mjs` take the new caps. `src/seams.test.ts` unchanged: no seam's home file moved.
