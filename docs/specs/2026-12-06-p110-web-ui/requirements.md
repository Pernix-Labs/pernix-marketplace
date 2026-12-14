---
status: approved
createdAt: 2026-12-06T21:02:35Z
updatedAt: 2026-12-07T04:55:16Z
approvedAt: 2026-12-07T04:55:16Z
---

# Requirements: P110 web UI requests (links, docs dialog, markdown, notes "+", board height)

**Spec ID:** 2026-12-06-p110-web-ui
**Author:** architect worker, task_8659126b719e

## Introduction

Human web UI requests 2026-12-05, approved to start 2026-12-06. Five changes: global links on terminal handles and paths, Docs page as dialog, better markdown rendering (finding E12), subtle "+" for note selection, full-height board columns.

### Facts

Code read at `8da55380`.

- **F1. Markdown is rendered by the daemon.** `crates/pernix-api/src/markdown.rs`: pulldown-cmark `=0.13.6`, options `ENABLE_TABLES | FOOTNOTES | STRIKETHROUGH | TASKLISTS`. Raw HTML as text, link allowlist `http`, `https`, `mailto`, no scheme (`allowed`), images only for this item's attachments. One render for UI and CLI (R8.2). Web inserts HTML only through `web/src/ui/MarkdownHtml.tsx` (C2). Callers: docs, annotate, notes, thread posts, composer preview, overview description, reports, project charter and history.
- **F2. E12 frontmatter is fixed for docs.** PR #75 (`1bb8d421`) drops a leading YAML block when `Mode.lines` is true, i.e. markdown attachments (`routes.rs:1226`), which covers every spec doc in the Docs page and annotate view. Tests `frontmatter_dropped_from_docs`, `frontmatter_cases`, `frontmatter_after_bom_dropped`. Not dropped for `lines: false` renders (description, posts, notes, `POST render`). E12's frontmatter part needs no new work, only a regression e2e on the Docs dialog. E12's "looks poor" part remains.
- **F3. Markdown styles live in the item chunk.** `.px-md` rules are in `web/src/item/item.css` (imported only by `item/ItemPage.tsx`): margins zeroed, 12 px block gap, 6 px list gap, borders on table cells, no table header fill, no nested-list markers, no task-list style, no inline-code fill, no `h4`-`h6`, `img`, footnote or `del` rules. The project page charter and history render `MarkdownHtml` without these rules when the item chunk has not loaded.
- **F4. Terminal handles shown today.** Agent `handle` (`term_` + hex/dash, `parse_handle` in `crates/pernix-model/src/text.rs`): Assignments tab open row (`assign/AssignTab.tsx:126`), thread post meta (`threads/Post.tsx:76`), actor text in history and project history (`text/history.ts:21`, `project/text.ts:41`). Inside markdown bodies a handle is plain text or inline code.
- **F5. Paths shown today.** Worktree folder (`assign/AssignTab.tsx:129`), project context `path` (`project/Context.tsx:6`, plain `<code>`), PR changed-file paths (`item/changes.tsx:81`), QA case path/name (`reports/RunTable.tsx`, `CaseResult.case`). Pernix assets: attachment rows and spec docs, already routed in-app (`/items/:id/attachments/:at`, `/items/:id/docs?doc=`).
- **F6. Pernix never writes to Orca from the daemon.** `pernix-orca` method table is frozen read-only (`crates/pernix-orca/src/method.rs`, R3.1, DD9). Orca writes (`worker-start`, DAG task verbs) run only in the CLI (`crates/pernix-cli/src/orca_write.rs`, ruling R-W, R8.1: "pernixd never links this crate"); `crates/pernix-daemon/tests/nospawn.rs` enforces it.
- **F7. Orca can focus a terminal.** Orca 1.4.285 exposes CLI `orca terminal switch --terminal <handle>` ("Ask Orca to show a terminal tab"), which calls socket method `terminal.focus` with `{ terminal, navigation: "host" }` (`out/cli/terminals/terminal.js`). There is no `orca terminal focus` command. Its `orca://` URL scheme serves only access, bot, connector and skill links, no terminal route. A browser cannot focus an Orca terminal by itself.
- **F8. Browsers cannot open local paths** from the `http://127.0.0.1` origin (`file:` navigation blocked). Clipboard: `navigator.clipboard.writeText` is in use (`system/SystemPage.tsx:171`, `annotate/RequestBar.tsx:81`, `pages/Open.tsx`), loopback counts as a secure context.
- **F9. Docs is a tab route.** `/items/:id/docs?doc=<kind>` (`routes.ts` `PARAM.tab`), lazy part `docs/DocsTab.tsx` via `item/panels.tsx`. A body click on desktop navigates to annotate `/items/:id/attachments/:at`. `ui/Overlay` gives Dialog (>= 640 px) or BottomSheet (< 640 px), `ui/Dialog.tsx` `useModal` traps focus and restores it.
- **F10. Note selection bar.** `annotate/Selection.tsx` `SelectionBar`: text "Lines a-b" plus primary Button "Add note"; docked bar on mobile. Gutter keyboard: Enter on a selected row adds (`gutterKey`).
- **F11. Board height.** `board/board.css`: `.px-board__cols` `align-items: flex-start`; `.px-col` `max-height: calc(100vh - 160px)`. Columns end below their last card; the horizontal scrollbar of `.px-board__cols` sits under the tallest column, mid-page when columns are short.
- **F12. Size budget.** `web/scripts/check-size.mjs`: `ENTRY_BUDGET` 41 468 B gzip, per-route `ROUTE_CAPS`. Standards: no new static import into the entry graph without coordinator OK with numbers.

## Alignment with Product Vision

- Pernix is the human's window onto agent work in Orca; a handle or path the human reads should take them to it in one click.
- Spec docs are read in context of the item, not as a separate page.
- One sanitised markdown renderer for UI and CLI stays the single source (F1).

## Rulings

- **RL1 (human 2026-12-05, approved 2026-12-06):** the five requests in the Introduction.
- **RL2 (foreman brief):** decide behaviour where docs allow; no UI text exposing internal switch state. Bundle raises to measured size pre-approved for approved features, each logged in `check-size.mjs`; heavy new code in lazy chunks.
- **RL3 (foreman brief):** live Orca forbidden in tests and gates: no real `orca`, `claude`, `agy`, `opencode`, no running pernixd or its socket, no home Pernix data dir, `~/.local/bin`, `~/Library/LaunchAgents`. Fakes only; headless Playwright only.
- **RL4 (human 2026-12-07, Q1):** O1 via Orca's socket. The daemon sends Orca the same request `orca terminal switch --terminal <handle>` makes, socket method `terminal.focus` with `{ terminal, navigation: "host" }`, as one separate write row in `pernix-orca`, called only from one human-only UI route `POST /api/terminal/focus`. No process is started, so nospawn stays strict.
- **RL5 (foreman, Q2):** "Docs" stays in the item tab bar and opens the dialog (R4.1).

## Decisions

- **D1. No client markdown library.** Keep the daemon renderer (F1): it is already CommonMark plus GFM tables, strikethrough, task lists, footnotes, and it owns sanitisation (C2). "Better renderer" = shared stylesheet plus the small renderer gaps in R3. No new web dependency, no lazy markdown chunk.
- **D2. Non-asset paths copy.** The browser cannot open a local path (F8) and the daemon must not open files on the human's desktop. Every non-asset path click copies the path and shows "Copied". Pernix assets open in-app.
- **D3. Linked text is exact-match only.** Structured fields (F4, F5) always link. Inside markdown, only an inline code span whose whole text is a valid handle (`parse_handle` shape) links; prose is never scanned. Paths inside markdown stay as rendered.
- **D4. Docs dialog keeps its URL.** `/items/:id/docs?doc=<kind>` renders the item page (Overview behind) with the Docs dialog open; deep links and Back keep working. Close goes to `/items/:id` (replace when the dialog was the entry, else Back).
- **D5. Annotate stays a page.** The annotate view (`/items/:id/attachments/:at`) has its own notes panel and selection model; it is not moved into the dialog. Opening it from the dialog closes the dialog.
- **D6. "+" replaces the selection bar** on desktop and mobile; the line range moves into the button's accessible name and tooltip.

## Amendments

- **AM1 (2026-12-14, it_8be5cf067f). Replaces RL5, F9, D4, D5, G3 and Requirement 4.** The Docs view is a page, not a dialog. "Docs" stays in the item tab bar and opens `/items/:id/docs` as a lazy main panel under the tabs, like Threads and Reports, on desktop and on mobile. `?doc=<kind>` selects the doc; a doc switch replaces the entry, so Back leaves the Docs page. Opening Docs moves focus to the item heading, as the other tabs do. Escape, Close, the backdrop and the focus trap no longer apply; Approve confirms stay dialogs. Every other "Docs dialog" in this spec reads "Docs page". Human request 2026-12-14.

## Goals

- **G1.** Every terminal handle in F4 is a control that focuses that terminal in Orca; failure falls back to copy plus "Copied".
- **G2.** Every path in F5 is a control: Pernix assets open in-app, other paths copy plus "Copied".
- **G3.** Docs open as a modal dialog over the item page.
- **G4.** Docs, notes, posts, description, reports and charter render CommonMark/GFM basics (headings, paragraphs, nested ordered/unordered lists, task lists, tables, code fences, inline code, block quotes, links, images, rules, footnotes, strikethrough) with consistent typography and spacing on every route.
- **G5.** Selecting doc text shows only a subtle "+" icon button at the far right of the last selected line; clearing the selection hides it.
- **G6.** Board columns fill the page height; the horizontal scrollbar sits at the bottom of the viewport.

## Non-goals

- **NG1.** Opening files in an editor or Finder. Browser cannot (F8); daemon desktop actions are out of scope (D2).
- **NG2.** Client-side markdown parsing or a markdown dependency (D1).
- **NG3.** Frontmatter handling for non-attachment renders. Descriptions, posts and notes are not spec docs (F2).
- **NG4.** Linking handles or paths found in markdown prose (D3).
- **NG5.** Moving annotate into the dialog (D5).
- **NG6.** Board virtualization or column width changes. Only height (DS15 stands).

## Requirements

### Requirement 1: Terminal handle links

**User Story:** As the human, I want to click a terminal handle in the web UI, so that Orca brings that terminal to the front.

#### Acceptance Criteria

1. WHEN the web UI renders a terminal handle at a site in F4 THEN it SHALL render it as a button with accessible name "Focus terminal <handle>" and the handle as visible text, styled as an inline link.
2. WHEN a markdown inline code span's full text matches the handle shape (`term_` + 1-43 of `[0-9a-f-]`) THEN the web UI SHALL make it the same control (D3).
3. WHEN the human activates a handle control THEN the web UI SHALL request a focus of that handle from the daemon, and the daemon SHALL send Orca socket method `terminal.focus` with `{ terminal: <handle>, navigation: "host" }`, the request `orca terminal switch` makes (RL4).
4. IF the focus request fails, Orca is unavailable, or the handle is unknown to Orca THEN the web UI SHALL copy the handle to the clipboard and show the "Copied" tooltip (R2.4).
5. WHEN the focus succeeds THEN the web UI SHALL show no tooltip and no toast.
6. IF the session is read-only for the caller or the request is not from the UI channel with a valid session THEN the daemon SHALL refuse the focus (no Orca call).
7. The daemon SHALL accept only a value that parses as `Handle`; any other value SHALL be refused before any Orca call.
8. Tests SHALL use the fake Orca only (RL3).

### Requirement 2: Path links and "Copied" tooltip

**User Story:** As the human, I want to click a file or folder path, so that I land on it or have it ready to paste.

#### Acceptance Criteria

1. WHEN the web UI renders a path at a site in F5 that names a Pernix asset (an attachment of the shown item or a spec doc) THEN it SHALL render a link to its in-app route (`/items/:id/attachments/:at` or Docs dialog `?doc=<kind>`).
2. WHEN the web UI renders any other path at a site in F5 THEN it SHALL render a button with the path as visible text and accessible name "Copy path <path>".
3. WHEN the human activates a non-asset path control THEN the web UI SHALL write the exact path to the clipboard.
4. WHEN a clipboard write from R1.4 or R2.3 succeeds THEN the web UI SHALL show a tooltip "Copied" anchored to the control, announced through a polite live region, fading out within 1.5 s; it SHALL NOT move focus or layout.
5. IF the clipboard write fails THEN the web UI SHALL show a tooltip "Copy failed" with the same behaviour.
6. WHEN the same control is activated again while its tooltip shows THEN the web UI SHALL restart the tooltip, not stack a second one.
7. Handle and path controls SHALL be keyboard reachable, activate on Enter and Space, and show the focus ring.
8. IF `prefers-reduced-motion: reduce` THEN the tooltip SHALL appear and disappear without a fade.

### Requirement 3: Markdown rendering (E12)

**User Story:** As the human, I want docs, notes and threads to read like well-set documents, so that review is fast.

#### Acceptance Criteria

1. The web UI SHALL load the `.px-md` rules from one stylesheet imported by `ui/MarkdownHtml.tsx`, so every route that renders markdown gets them (F3), with no new import into the entry's static graph unless the coordinator approves with numbers.
2. WHEN markdown renders THEN the web UI SHALL style: `h1`-`h6` with a distinct size scale and space above larger than below; paragraphs and blocks with one vertical rhythm; nested `ul`/`ol` with level markers (disc, circle, square; decimal, lower-alpha) and indentation per level; task-list items with a checkbox, no bullet; inline `code` with an inset fill and radius; fenced code as a scrollable block that preserves whitespace without wrapping; tables with header fill, cell padding, row borders, horizontal scroll when wider than the container; block quotes; images max-width 100 %; `hr`; footnote references and section; `del`.
3. The web UI SHALL apply the R3.2 rules equally in Docs dialog, annotate, notes, thread posts, composer preview, overview description, reports and project charter (F1 callers).
4. WHEN a spec doc with YAML frontmatter renders in the Docs dialog THEN the frontmatter SHALL not appear (regression e2e over F2; no daemon change).
5. The daemon renderer SHALL stay the only markdown renderer and keep its sanitisation, allowlist and `data-l`/`data-sl` line marks unchanged (D1).
6. WHEN a fenced code block has an info string THEN the daemon output SHALL keep its `language-<lang>` class (pulldown-cmark default); no syntax highlighting is required.
7. A fixture doc covering every R3.2 construct SHALL be pinned in a Playwright test against the fake daemon with layout assertions (computed styles, no horizontal page overflow at 375 px and 1280 px).

### Requirement 4: Docs dialog

**User Story:** As the human, I want spec docs to open in a dialog over the item, so that I keep my place.

#### Acceptance Criteria

1. WHEN the human activates the "Docs" entry, which stays in the item tab bar (RL5), or a doc pip/link to `?doc=<kind>` THEN the web UI SHALL open a modal dialog titled with the doc name over the item page, with the doc switcher, `DocHead` (state, record, actions) and the rendered doc.
2. WHEN the URL is `/items/:id/docs` or `/items/:id/docs?doc=<kind>` on load THEN the web UI SHALL render the item page with the dialog open on that doc (D4); an unknown `doc` SHALL fall back to the default doc as today.
3. WHEN the human presses Escape, activates the close button or clicks the backdrop THEN the dialog SHALL close, the URL SHALL become `/items/:id`, and focus SHALL return to the opener (or the item heading when opened by URL).
4. WHEN the dialog is open THEN focus SHALL be trapped inside it and the page behind SHALL be inert (`useModal`).
5. WHEN the viewport is < 640 px THEN the dialog SHALL be a full-height bottom sheet (`Overlay`).
6. WHEN the human switches docs inside the dialog THEN the URL `?doc=` SHALL update with replace and the dialog SHALL stay open.
7. WHEN the human activates the doc body (desktop) or "Request changes" THEN the web UI SHALL close the dialog and open the annotate view as today (D5).
8. Approve and other `DocHead` actions SHALL behave as on today's Docs page, including confirm dialogs layered above the Docs dialog.
9. The dialog body SHALL scroll independently; the dialog SHALL be at most 960 px wide on desktop.
10. Empty and missing-doc states of today's Docs tab SHALL show inside the dialog unchanged.

### Requirement 5: Note "+" on selection

**User Story:** As the human, I want a quiet "+" next to my selection, so that adding a note does not cover the text.

#### Acceptance Criteria

1. WHEN a non-collapsed selection settles inside an annotatable doc (`useSelection`) THEN the web UI SHALL show one icon button "+" at the far right of the last selected line's row, vertically centred on that line, and no other selection UI.
2. The "+" button SHALL be ghost style (no fill until hover/focus), accessible name and tooltip "Add note on lines a-b" (existing `linesText`), size 24 px desktop and 44 px touch target on mobile.
3. WHEN the human activates "+" THEN the web UI SHALL open the note editor for that range as "Add note" does today.
4. WHEN the selection is cleared (collapsed, Escape, click elsewhere) THEN the web UI SHALL hide "+".
5. WHEN the selection changes THEN "+" SHALL move to the new last line.
6. Keyboard gutter selection and Enter-to-add (`gutterKey`) SHALL keep working; "+" SHALL be reachable by Tab from the selected range.
7. WHEN the view is read-only for the caller THEN "+" SHALL not show, as the bar does not today.

### Requirement 6: Board fills the page height

**User Story:** As the human, I want the board columns to reach the bottom of the window, so that the board scrolls like a board.

#### Acceptance Criteria

1. WHEN the board renders on desktop (>= 640 px) THEN each column's background SHALL extend from below the filter bar to the bottom of the viewport minus the page padding, whatever its card count.
2. WHEN a column's cards exceed its height THEN only that column's card list SHALL scroll vertically.
3. WHEN the columns exceed the page width THEN the horizontal scrollbar SHALL sit at the bottom of the viewport and the page itself SHALL not scroll vertically.
4. Empty, No match and list (mobile) layouts SHALL be unchanged.
5. Card drag, drop targets and auto-scroll SHALL behave as before over the full column height.

## Proposed PR split

Each PR merges alone, each with independent review and a green 10-job Build pipeline.

| PR | Scope | Reqs | Layers |
|---|---|---|---|
| P1 | Board height + notes "+" | R5, R6 | web CSS, `annotate/Selection.tsx` |
| P2 | Markdown stylesheet | R3 | web CSS, `ui/MarkdownHtml.tsx`, e2e fixture |
| P3 | Docs dialog | R4 | web `docs/`, `item/ItemPage.tsx`, e2e |
| P4 | Path links + "Copied" tooltip | R2, R1.4 tooltip primitive | web `ui/`, F5 sites |
| P5 | Handle focus | R1 | daemon route, `pernix-orca` `terminal.focus` (RL4), fake orca, web F4 sites |

Order: P1, P2, P4 independent. P3 after P2 (styles inside dialog). P5 after P4 (reuses copy tooltip).

## Non-Functional Requirements

### Code Architecture and Modularity
- One link control per kind (handle, path) and one tooltip primitive in `web/src/ui/`, used at every F4/F5 site.
- Daemon change limited to the R1 focus route and its Orca call.

### Performance
- No new web dependency. Entry chunk: no new static import without coordinator approval (F12). Route caps raised only to measured size, each logged in `check-size.mjs`.
- Focus request: daemon answers within Orca's 5 s method timeout; web shows no spinner.

### Security
- Focus route: valid session, UI channel, human caller, `Handle`-parsed input; no other Orca write reachable.
- Markdown sanitisation unchanged (R3.5). Clipboard writes only on user activation.

### Reliability
- Focus failure always degrades to copy (R1.4). No timing-dependent tests unless high-value; tooltip fade tested by state, not by timing.

### Usability
- All new controls keyboard operable, focus-visible, axe clean (existing `axe.spec.ts`).
- UI text never exposes internal state (RL2): no "socket", "fallback" or method names.

## Open questions

1. [x] **Q1. Orca write from the daemon.** R1.3 needs one Orca write, which F6 forbids for pernixd (R-W, R8.1, nospawn). Decided O1 via Orca's socket (RL4).
2. [x] **Q2. Docs tab placement.** Decided: the "Docs" entry stays in the item tab bar and opens the dialog instead of switching the tab (RL5).
