---
status: approved
createdAt: 2026-11-23T22:37:32Z
updatedAt: 2026-11-23T22:41:50Z
approvedAt: 2026-11-23T22:41:50Z
---

# Design: Docs, approvals, annotation and reports (item page)

**Spec ID:** 2026-11-24-docs-reports-ui
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-23T22:35:08Z, foreman msg_171d5886ee76)

## Overview

W3 part B, one PR, `web/` only, on main ff9a746. Item page gains Docs and Reports tabs, annotation view at `/items/:id/attachments/:at` (inside the item page, 14 frames show item header + tabs + notes side column), Specifying / Code Review / QA stage cards, editable Approvals panel, header Review <doc> / Approve merge / Override. Every new tab, panel and gesture-only dialog is a lazy group with its own cap. No new route, command or type; nothing in browser storage.

## Code Reuse Analysis

### Existing Components to Leverage
- **`item/panels.tsx`** `part()` (memo cleared on rejection, prefetch once, swallow) + `Panel` (skeleton `aria-busy`, "Can't load …" + Retry): every new lazy part (DS1).
- **`item/ItemPage.tsx`**: tab row, `useItem` (`view`, `set`, `fresh`), side column, delegated tab-link prefetch (`warmThreads` pattern generalised).
- **`item/Header.tsx`** `withUi` gesture loader (DS18 Move to pattern: load on gesture, keep gesture for Retry, prefetch on `pointerenter`/`focus`): Approve merge and Override load their dialog this way.
- **`item/Details.tsx`** Approvals panel (`Kv` rows): becomes writable triggers.
- **`item/StageCard.tsx`**: In Progress and PR cards unchanged; dispatches the three new statuses to the stages part.
- **`client/routes.ts`**: `command`, `rendered`, `notes`, `render`, `attachmentUrl`, `action()` (one key per user action, reused by Retry). No new client function, no `CallOpts` change (entry headroom 68 B).
- **`client/http.ts`** `Fail` (`api` / `http` / `network` / `offline`), 401 -> shell session ended.
- **`ui/*`**: `Dialog`, `BottomSheet` (`ModalProps`), `Menu` (`keepOpen` checkbox rows), `Toggle`, `DocPips`, `Banner`, `Button`, `EmptyState`, `ErrorPage`, `Skeleton`, `Tabs`, `toasts.toast`, `media.useMobile`, `MarkdownHtml` (only HTML insertion path), `guard.tsx` (`useLeaveGuard`, `Discard`, `stay`).
- **`editor/MarkdownEditor.tsx`** (shared since PR A): note editor, preview via `/api/render` with `item` = id.
- **`threads/title.ts`** `READ_ONLY`, `RECONNECT`, `domText`; **`attach/display.ts`** `display()`; **`attach/AttachmentsCard.tsx`** activation switch (D16).
- **`text/rules.ts`** `ruleText` (exhaustive), **`text/history.ts`** `actorText`, **`text/labels.ts`** `docLabel`, `stageLabel` (read-only import; seam file not edited), `time.ts` `age`/`useNow`.
- **`e2e/fake/server.ts`** (`onCommand`, `hold`, CSP + console fixture), **`fixtures.ts`** (`rendered`, `notes`): extended per attachment id.

### Integration Points
- **engine-api commands** (`POST .../commands`, `Applied`): `approve-doc {doc, hash, via:"ui", quote:null}`; `set-auto-approve {set}`; `set-auto-merge {on}`; `grant-merge`; `override {reason}`; `add-note {target, lines, body}` (event op `note-added <id>`); `edit-note {note, body}`; `delete-note {note}`; `request-changes {target}` (op `changes-requested {submission, doc}`).
- **Reads**: `GET .../attachments/{at}/rendered` -> `Rendered {html, lines}`; markdown attachments carry `<div data-l="from-to">` per depth-0 block (`crates/pernix-api/src/markdown.rs:15,56`); non-markdown -> `not-markdown`. `GET .../notes` -> `Notes {attachment, file, notes: NoteView[]}`.
- **Rules relied on, not re-implemented (NG7)**: approve-doc gate must be `pending-review`, order (`doc-order`), hash = current attachment hash (`doc-hash-mismatch`), `via_ok(Ui, Ui)`; override needs a held stage (`nothing-held`) and reason (`check_reason`); human role set = H + FM (`crates/pernix-rules/src/roles.rs:24`), so web override passes the FM check.
- **api-gaps-2 seams**: finding counts (`reports/model.ts` `roundRow`), round cap value (`item/confirm.tsx` `capText`), per-case review verdicts (`reports/QaCard.tsx` phase 1). One function each; DV1-DV3 until then.

## Architecture

```mermaid
graph TD
  R[routes.ts: item, item-tab, annotate -> ItemTab -> ItemRoute] --> IP[item/ItemPage.tsx item group]
  IP --> P[item/panels.tsx part, Panel]
  P -. "import()" .-> Docs[docs/DocsTab.tsx docs group]
  P -. "import()" .-> Rep[reports/ReportsTab.tsx reports group]
  P -. "import()" .-> Ann[annotate/AnnotateView.tsx annotate group]
  P -. "import() status specifying, code-review, qa" .-> St[item/stages.tsx stages group]
  IP --> H[item/Header.tsx]
  H -. "import() on gesture" .-> Cf[item/confirm.tsx confirm group: Approve merge, Override]
  IP --> D[item/Details.tsx]
  D -. "import() on gesture" .-> Ap[item/approvals.tsx approvals group]
  Ann -. "import() on Add note / Edit" .-> NE[annotate/NoteEditor.tsx note group]
  NE --> Ed[editor/MarkdownEditor.tsx]
  Docs --> DH[docs/DocHead.tsx switcher, header, Approve confirm]
  Ann --> DH
  Docs --> RC[docs/rendered.ts cache D18]
  Ann --> RC
  Rep --> RC
  Docs --> Html[ui/MarkdownHtml.tsx]
  Ann --> Html
  Rep --> Html
  Ann --> Del[annotate/deletes.ts D8 store]
  DH --> T[text/review.ts R14 switches]
  Rep --> T
  St --> T
```

### Design decisions

- **DS1 Parts and groups (D19, R1.2-R1.4).** `item/panels.tsx` adds `docs` (`import("../docs/DocsTab")`), `reports` (`../reports/ReportsTab`), `annotate` (`../annotate/AnnotateView`), `stages` (`./stages`). `Panel` failure titles: "Can't load this tab" (Docs, Reports, annotation), "Can't load this card" (stages). Gesture groups load through a `withUi`-style loader in their trigger owner: `item/confirm.tsx` (Header), `item/approvals.tsx` (Details), `annotate/NoteEditor.tsx` (annotate group, `part()` owned there, like PR A's composer). Prefetch: Docs and Reports tab links on `pointerover`/`focusin` (one delegated handler on `.px-item__tabs`, matching `href$="/docs"|"/reports"|"/threads"`); header Approve merge / Override and Approvals triggers on `pointerenter`/`focus`; NoteEditor on Selection bar render (the user has started a note gesture). No idle prefetch.
- **DS2 Routes and tabs (R1.1, R1.6, R1.7).** `routes.ts` `ItemTab`: `params.tab !== "assignments"` -> `ItemRoute` (shorter than today's three-way test); `annotate` route `page: ItemTab` (placeholder dropped). Desktop tabs: Overview, Docs (`view.docs` non-null), Threads, Reports (count D15), History. Mobile `size="touch"`: Overview, Docs (Spec), Threads, Reports. Active tab on `/attachments/:at`: Docs when the attachment kind is `spec-doc`, else Overview (14 frames). One-Off `/docs` -> `EmptyState` "This item has no spec docs." + Link "Go to Overview".
- **DS3 Rendered cache (D18, R10.2, R12.1, R13.1).** `docs/rendered.ts`: module `Map<at, Promise<Result<Rendered>>>`; entry deleted on failure; `useRendered(item, at)` -> `{ state: "loading" } | { state: "ok", html, lines } | { state: "failed", retry }`. Shared by docs, annotate, reports (one shared chunk).
- **DS4 Docs tab (R10).** `docs/DocsTab.tsx`. Doc from `?doc=` else `defaultDoc(docs)` (first `pending-review`, else last non-missing, else `requirements`). `docs/DocHead.tsx`: switcher (links `?doc=`, letter + pip from gate, `aria-current`), header state (D14 `docState(v, doc)`) and record line `recordText(v, doc, now)` (`docs/model.ts`, pure), actions. Doc body: `MarkdownHtml` of `useRendered(id, current)`; desktop click on the body (not on a link, no text selected) -> `navigate(/items/<id>/attachments/<current>)` (R10.7). Missing: `EmptyState` per 04 ("<Doc> comes after <previous doc>" + 04 body, Secondary "Open <previous doc>" -> `?doc=`; Requirements "No requirements yet."). R10.8: `current` change re-keys `useRendered`; `?doc` kept.
- **DS5 Approve (D6, D20, R10.4, R10.5, R10.9).** `DocHead` keeps `shown = { doc, at: current, hash: attachments.find(a => a.id === current).hash }` of the version on screen. Approve opens `Confirm` (DS9) with D20 copy built from `shown`. Confirm -> `action(command)` once per opening -> `approve-doc { doc, hash: shown.hash, via: "ui", quote: null }`. 200 -> `set(itemView, events)`, close, live region "<Doc> approved." Refusal `doc-hash-mismatch` -> close, `fresh()`, rendered of the new `current` fetched by DS3 re-key, Error banner in the header: ruleText + " A newer version is shown. Review it before approving."; never resent. Other refusals -> Error banner (`ruleText`), dialog closes. Network / offline / 5xx -> dialog stays, error line "Couldn't approve. Try again." + Retry (same key); `replayed` = success. Doc changing while the dialog is open needs no code: the daemon refuses the old hash (DS5 mismatch path).
- **DS6 Approvals panel (R11.1, R11.6).** `Details` (item group) renders, when writable and not terminal: Auto Approve row as a button "Requirements, Design" (or "None") with `aria-haspopup`, Auto Merge row as `Toggle`. First gesture loads `item/approvals.tsx`: desktop `Menu` with three `keepOpen` checkbox rows; menu close with a changed set sends `set-auto-approve { set }` in `DocKind` order; mobile `BottomSheet` "Auto Approve" with the same rows, Save / Cancel. Toggle activation sends `set-auto-merge { on: !autoMerge }`. Not optimistic (consistent with D20): trigger busy (`aria-busy`), value shown from `view` until `Applied.itemView`; refusal or failure -> Error toast (`ruleText` / "Couldn't save. Try again."), value stays the daemon's. One-Off items: Approvals panel with Auto Merge row only (today: panel hidden for One-Off).
- **DS7 Header actions (R11.2-R11.4).** `Header` gains, from `flags` (read with exhaustive narrowing on `FlagReason`): `doc-approval: d` -> Primary Link "Review <docLabel(d)>" to `/items/<id>/docs?doc=<d>`; `merge-permission` + writable -> Primary "Approve merge"; `round-cap: s` + writable -> Danger "Override". Approve merge / Override load `item/confirm.tsx` on gesture (DS1), then open DS9 with D20 copy. Approve merge sends `grant-merge`; Override sends `override { reason: reason.trim() }`; 200 -> `set`, close, toast Success "Merge approved." / "Round cap overridden."; refusal -> error line in the dialog (Override: under the reason field). Round cap Warning banner (`item/Notice.tsx` slot, item group): "<Ordinal> rejection from <stageLabel(s)>" / "The foreman decides: override with a reason, or move the item back to Planned." + Link "Open <report name>" to `/items/<id>/reports?report=<at>` (latest report of that stage); ordinal from `review.rejections` / `qa.rejections` (`ordinal(n)`: First..Fifth, else "<n>th") (DV2).
- **DS8 Stage cards (R11.5).** `item/stages.tsx` exports `SpecCard` (Specifying: one row per doc: letter pip, `docLabel`, state text; row links `?doc=`), `ReviewCard` (Code Review: "Round <n>", reviewer `actorText`, verdict chip or "Running", report link), `QaCard` (QA: phase text, case author, case reviewer, `caseVerdict`, latest run "Head <7>" + result). `StageCard` renders `<Panel of={stages} …>` for those three statuses; others unchanged.
- **DS9 Confirm (D20, D10, R15.4).** `item/Confirm.tsx` (shared chunk of docs and confirm groups): `Dialog size="sm"` (>= 640 px) or `BottomSheet`; props `{ title, body, confirm, tone: "primary" | "danger", reason?: { label, helper }, busy, error, onConfirm(reason?), onClose }`. Confirm disabled while busy, while shell `writable` false (hint `RECONNECT`), and, with `reason`, while `reason.trim() === ""`. Focus on open: Override -> reason field; Approve and Approve merge -> Cancel. The primary/danger button is never the default focus. Escape and Cancel always close, idle or busy; focus returns to the trigger. Closing while busy leaves the request in flight: the send promise is owned by the trigger owner (`DocHead` / `Header`), not the dialog, so its 200 still applies via `set(itemView)` and announces in the polite live region ("<Doc> approved." / "Merge approved." / "Round cap overridden."); a refusal or failure that lands after close shows as Error toast (`ruleText` / the D20 network line), and `doc-hash-mismatch` also runs the DS5 re-fetch. The key belongs to one opening: never resent automatically; a new opening gets a new key.
- **DS10 Annotation view (R12.1-R12.3, R12.7-R12.10, R15.3).** `annotate/AnnotateView.tsx`. Attachment from `view.attachments` by `params.at`: absent -> `EmptyState` "File not found" + Link to Overview; `media !== "markdown"` -> "This file can't be annotated." + download link (`attachmentUrl`, `download`). Markdown: `useRendered`; blocks = `parseBlocks(html)` (`annotate/blocks.ts`): `DOMParser` (inert document, never executes) over the daemon HTML, each depth-0 `div[data-l]` -> `{ from, to, html: div.innerHTML }`. Rendered as a grid, one row per block: gutter `button` (text = `from`, `aria-label` "Lines <from> to <to>", `aria-pressed` when in range) + block `MarkdownHtml` (same sanitised path as Docs; DOMParser re-serialisation adds nothing). Spec doc: `DocHead` above (switcher, header, Approve; no "Request changes" button, this is the view); custom file: title row "<name>" + "Attachment · added by <actor> · <size>" + Close (Link to Overview). Side column (desktop) / below (mobile): notes panel.
- **DS11 Selection (R12.2, R15.3).** `annotate/range.ts` (pure): `snap(rows, a, b)` -> `{start, end}` = min `from` .. max `to` of rows the DOM selection touches (rows found by `closest("[data-row]")` of anchor and focus nodes). Mouse: `selectionchange` (debounced to `pointerup`/`keyup`) inside the doc -> range. Mobile: native long-press selection, same handler. Keyboard: gutter button Enter/Space sets range to its block; Shift+ArrowUp/Down extends by one block (`extend(range, rows, dir)`); Enter with a range opens Add note. Selection bar (desktop inline after the range, mobile docked bottom): "Lines <s>–<e>" + Primary "Add note"; Escape clears range and DOM selection. Read-only: gutter buttons disabled, no Selection bar.
- **DS12 Notes (R12.3, R12.4, R12.6, D17).** `annotate/notes.ts`: `useNotes(item, at, view)` -> `client.notes`, re-fetched when `view` identity changes (event re-read) and after each own note command 200. Cards: number badge (also on highlighted rows, `aria-describedby` from row to card), `MarkdownHtml` of `bodyHtml`, meta "<actor> · <time>", draft + own + writable -> Edit, Delete; sent -> "Sent". Add note / Edit open `NoteEditor` (note group: `MarkdownEditor` with `item` = id, Save, Cancel); Save -> `add-note { target: at, lines, body }` / `edit-note { note, body }`, one key per Save (`action`), busy; 200 -> close, `fresh()`-free (`set(itemView)`) + notes re-fetch; refusal (`line-range-invalid`, `note-sent`, `unknown-note`, `text`) -> `ruleText` under the editor, text kept; network -> "Couldn't save the note. Try again." + Retry (same key). Unsaved editor text -> `useLeaveGuard(true)` (R9.5).
- **DS13 Delete with Undo (D8, R12.11, R12.12). Mechanism: send after the window.** The API has no restore command (`add-note` makes a new id and number), so `delete-note` is sent only when the 6 s window ends. `annotate/deletes.ts` module store (page session, keyed by item): `hide(note)` adds `{ note, key, timer }`, card hidden, toast "Note deleted" + Undo for 6000 ms: rendered by the annotate view itself with `ui/Toast` (`action` = Undo button) in a `ToastHost`, since the global `toasts.toast` store (entry) has no action and is not changed. Undo -> clear timer, remove entry, card shows again: nothing sent. Timer end -> `flush(note)`: `command(item, {kind:"delete-note", note}, key)`; 200 -> remove, notes re-fetch; refusal or failure -> remove, card shows again, Error toast (`ruleText` / "Couldn't delete the note."). Leaving inside the window: in-app navigation (view unmount, including tab change and Back) flushes every pending entry at once, send not awaited by navigation, result toast on whichever page shows; reload or tab close: pending deletes make the view dirty, so `useLeaveGuard` `beforeunload` asks first; if the human leaves anyway, nothing is sent and the note stays a draft on the daemon. Return: notes come from `.../notes` (D17), so the panel always equals the daemon (deleted after an in-app leave, still a draft after reload/close). No orphan: a hidden note exists only while its timer or flush runs, in this page; nothing persisted. Request changes first flushes and awaits every pending delete of this file, then sends (hidden notes are never sent as change requests); the "<n> notes" count excludes hidden notes.
- **DS14 Request changes (R12.5, R12.6).** Bar shows when writable and `drafts(notes) - hidden > 0`: "<n> notes" + Primary "Request changes". Activation (no confirm: notes are the content and stay drafts on refusal) -> flush deletes (DS13) -> `request-changes { target: at }`, one key, bar "Sending…" (`aria-busy`). 200 -> `set(itemView)`, notes re-fetch, Sent panel: "Changes requested. Agents watching <id> were notified." + `CodeBlock` `pernix item notes <id> <file>` with Copy (`navigator.clipboard.writeText`, copied -> "Copied"). Refusal -> Error banner `ruleText`, notes stay drafts; network -> "Couldn't send. Try again." + Retry (same key).
- **DS15 Reports tab (R13).** `reports/ReportsTab.tsx`. `reports/model.ts` (pure): `reportRows(v)` -> Code Review rows from `review.rounds` (`report` null -> Running), QA phase 1 rows (cases file `qa.cases`, case-review attachment by `kind === "qa-case-review"`, latest), QA phase 2 rows from `qa.runs`; `reportCount(v)` (D15); `defaultReport(v)` = latest by `at` of all report attachments; `runSummary(run)` -> `{pass, fail, blocked, waived}` (waived = has `waiver`, counted only as waived). Selection `?report=<at>`; unknown -> default with `replace`. Right side: report attachment -> `MarkdownHtml` of `useRendered`; QA run (`qa-run` attachment whose id = `run.attachment`) -> "QA run <n> · head <7>", summary line, table Case / Result / Fail class / Note (waiver reason + Link to follow-up item), then the run report rendered below. Mobile: list screen; `?report=` -> report screen with back Link "Reports". Empty -> `EmptyState` per R13.3. Round-cap banner (DS7) above the cards.
- **DS16 Markdown activation (D16, R12.9).** `attach/AttachmentsCard.tsx`: `media === "markdown"` rows become `Link` to `/items/<id>/attachments/<at>`; other activation unchanged (D13). Docs body click (DS4) and the record line "open the notes" link to the same view.
- **DS17 Read-only and connection (R9).** `ro = terminal(view) || !view.writable` hides Approve, Approvals triggers (plain `Kv` rows), Approve merge, Override, gutter selection, Add note, Edit, Delete, Request changes bar; `!view.writable` adds Info `READ_ONLY` above the doc/notes. Shell `writable` false: confirm and send buttons disabled with `RECONNECT`; nothing auto-sent (DS13 timers that end offline fail and restore the card).
- **DS18 Text (R14).** `text/review.ts` (lazy shared chunk; imported only by lazy groups): exhaustive `switch` + `assertNever` for `DocGate` (`gateText`), `Via` (`viaText`), `Approver` (`approverText`), `Verdict` (`verdictText`), `QaPhase` (`phaseText`), `CaseOutcome` (`outcomeText`), `FailClass` (`failText`), `NoteState` (`noteStateText`), `AttachmentKind` (`kindText`). Group-only copy in `docs/text.ts`, `annotate/text.ts`, `reports/text.ts`, `item/confirm.tsx`. Refusals via `ruleText`. Nothing added to `text/labels.ts` or `text/rules.ts`.
- **DS19 Live (R10.8, D17).** All views derive from `view` (+ module stores), so event re-reads keep `?doc`, `?report`, range, editor text, hidden notes, open dialogs.

### D20 confirmation copy (exact)

`<Doc>` = `docLabel`; `<7>` = first 7 chars; `<title>` = item title; `<Stage>` = `stageLabel`.

| Action | Title | Body | Field | Buttons |
|---|---|---|---|---|
| Approve | Approve <Doc>? | You are approving <Doc> version <7>, the version shown. The daemon records it as approved by you in the UI. If the doc changed since it was shown, nothing is approved. | — | Cancel · Primary "Approve <Doc>" |
| Approve merge | Approve merge? | <id> “<title>”: the foreman may merge pull request #<n> once its checks pass. | — | Cancel · Primary "Approve merge" |
| Override (item in held stage) | Override the round cap? | <id> “<title>” has <n> rejections from <Stage>. Override allows one more round and moves the item back to In Progress. The reason goes to History. | Reason (required) · helper "Why one more round. Saved in History." | Cancel · Danger "Override" |
| Override (item elsewhere) | Override the round cap? | <id> “<title>” has <n> rejections from <Stage>. Override allows one more round. The reason goes to History. | same | same |

Busy confirm label: "Approving…" (Approve and Approve merge) / "Overriding…". Network error line: "Couldn't approve. Try again." / "Couldn't approve the merge. Try again." / "Couldn't override. Try again."

## Components and Interfaces

### Files

| Path | Group | Purpose |
|---|---|---|
| `web/src/routes.ts` | entry | DS2 `ItemTab`, annotate page |
| `web/src/item/ItemPage.tsx`, `panels.tsx` | item | tabs, parts, annotate mode (DS1, DS2) |
| `web/src/item/Header.tsx`, `Notice.tsx` | item | DS7 actions + confirm loader, round-cap banner |
| `web/src/item/Details.tsx`, `StageCard.tsx` | item | DS6 triggers, DS8 dispatch |
| `web/src/item/approvals.tsx` | approvals (gesture) | DS6 Menu/BottomSheet, sends |
| `web/src/item/confirm.tsx` | confirm (gesture) | DS7 Approve merge + Override dialogs, sends |
| `web/src/item/Confirm.tsx` | shared (docs, confirm) | DS9 |
| `web/src/item/stages.tsx`, `stages.css` | stages | DS8 |
| `web/src/docs/DocsTab.tsx`, `DocHead.tsx`, `model.ts`, `text.ts`, `docs.css` | docs (`DocHead` shared with annotate) | DS4, DS5, D14 |
| `web/src/docs/rendered.ts` | shared (docs, annotate, reports) | DS3 |
| `web/src/annotate/AnnotateView.tsx`, `Notes.tsx`, `RequestBar.tsx`, `blocks.ts`, `range.ts`, `notes.ts`, `deletes.ts`, `text.ts`, `annotate.css` | annotate | DS10-DS14 |
| `web/src/annotate/NoteEditor.tsx` | note (dynamic entry) | DS12 editor |
| `web/src/reports/ReportsTab.tsx`, `RunTable.tsx`, `model.ts`, `text.ts`, `reports.css` | reports | DS15 |
| `web/src/text/review.ts` | shared lazy | DS18 |
| `web/src/attach/AttachmentsCard.tsx` | attachments | DS16 |
| `web/scripts/check-size.mjs`, `check-size.test.mjs` | build | new caps + routes (Budgets) |
| `web/e2e/fake/server.ts`, `fixtures.ts` | test | per-attachment `rendered`/`notes`, doc/note/review/QA fixtures, command handlers (approve-doc hash check, notes store, request-changes, grant-merge, override, set-auto-*) |
| `web/e2e/docs.spec.ts`, `approvals.spec.ts`, `confirm.spec.ts`, `annotate.spec.ts`, `annotate-delete.spec.ts`, `reports.spec.ts`, `stages.spec.ts`, `docs-lazy.spec.ts`, `review-safety.spec.ts`; `perf.spec.ts`, `budget.spec.ts`, `a11y.spec.ts` extended | test | Testing Strategy |

### Key interfaces

```ts
// item/panels.tsx (existing Part, PartProps)
export const docs: Part; export const reports: Part; export const annotate: Part; export const stages: Part;
// PartProps gains `at?: string` (annotate) — ItemPage passes params.at.

// docs/rendered.ts
export type RenderedState = { state: "loading" } | { state: "ok"; html: string; lines: number } | { state: "failed"; retry(): void };
export function useRendered(item: string, at: string | null): RenderedState;

// docs/model.ts
export type DocView = "draft" | "pending-review" | "approved" | "approved-verbally" | "changed-after-approval" | "changes-requested" | "missing";
export function defaultDoc(docs: readonly [DocState, DocState, DocState]): DocKind;
export function docState(v: ItemView, d: DocKind): DocView;
export function recordText(v: ItemView, d: DocKind, now: number): { text: string; notes?: string /* attachment id for "open the notes" */ } | null;
export function shownHash(v: ItemView, d: DocKind): { at: string; hash: string } | null;

// item/Confirm.tsx
export function Confirm(p: { title: string; body: string; confirm: string; busyLabel: string; tone: "primary" | "danger";
  reason?: { label: string; helper: string }; busy: boolean; error: string | null; onConfirm(reason?: string): void; onClose(): void }): JSX.Element;

// annotate/blocks.ts, range.ts
export type Block = { from: number; to: number; html: string };
export function parseBlocks(html: string): Block[];
export type Range = { start: number; end: number };
export function snap(blocks: Block[], a: number, b: number): Range; // a, b = row indexes
export function extend(r: Range, blocks: Block[], dir: -1 | 1): Range;

// annotate/deletes.ts
export function hide(item: string, note: string): void;   // starts 6 s timer
export function undo(item: string, note: string): void;   // nothing sent
export function flush(item: string, notes?: string[]): Promise<void>; // sends now; awaited by Request changes
export function hidden(item: string): ReadonlySet<string>;
export function pending(item: string): boolean;           // dirty for useLeaveGuard

// reports/model.ts
export function reportCount(v: ItemView): number;
export function defaultReport(v: ItemView): string | null;
export function runSummary(r: RunView): { pass: number; fail: number; blocked: number; waived: number };
```

## Data Models

No new wire model. Browser storage untouched. Local: rendered cache (module, page session), hidden-note store (module, page session), `?doc` / `?report` URL state, gutter range and editor text (component).

## Budgets (K18)

Start (threads-docs-ui closeout, main ff9a746): entry 40 892 / 40 960 (68 B), item group 10 063 / 10 240 (177 B), `/items/:id` 53 336 / 53 607 (271 B).

Rules (human ruling, foreman standing rules msg_204f1dad75b2, msg_ffa621cbf57b): entry cap hard, hit -> ask. Every new group and route line gets a cap at measured + 128 B, set by task 1 from empty shells and re-set by the team at measured + 128 when approved feature code or chunking overhead grows it; each change quoted with the human ruling in its commit and logged for the closeout cap table. Ask only for entry, duplication (one module's code in two groups' own chunks), or eager loading of gesture-only code.

| Part | Contents | Estimate (gzip) | Cap |
|---|---|---|---|
| Entry | `ItemTab` shorter test, annotate page swap (placeholder string removed) | ~±0 | 40 960 (unchanged) |
| Item group | tab links, delegated prefetch, 4 part loaders, header Review/Approve merge/Override + confirm loader, round-cap banner, Approvals triggers + loader, stage dispatch, annotate mode | 10 063 + ~900 | measured + 128 (task 1, existing cap raised under the ruling: approved feature code) |
| Docs group | tab, DocHead, model, Confirm shared, rendered shared, review text shared, CSS | ~3 600 | measured + 128 |
| Annotate group | view, blocks, range, notes, deletes, bar, DocHead + rendered + review text shared, CSS | ~5 200 | measured + 128 |
| Note group | NoteEditor + editor shared chunk (2 709 measured in PR A) | ~3 100 | measured + 128 |
| Reports group | tab, run table, model, rendered + review text shared, CSS | ~3 200 | measured + 128 |
| Stages group | three cards + review text shared | ~1 500 | measured + 128 |
| Approvals group | Menu/BottomSheet use + sends | ~900 | measured + 128 |
| Confirm group | two dialogs + Confirm shared + sends | ~1 200 | measured + 128 |
| Route `/items/:id` | entry + item + attachments | ~54 300 | measured + 128 (raised with item group) |
| Route `/items/:id+stage` (new) | + stages | ~55 800 | measured + 128 |
| Route `/items/:id/docs` (new) | entry + item + docs | ~54 600 | measured + 128 |
| Route `/items/:id/reports` (new) | entry + item + reports | ~54 200 | measured + 128 |
| Route `/items/:id/attachments/:at` (new) | entry + item + annotate | ~56 200 | measured + 128 |
| Route `/items/:id/attachments/:at+note` (new) | + note group | ~59 300 | measured + 128 |
| Existing `/items/:id/threads`, `+compose` | + item group growth | +~900 | measured + 128 (raised with item group) |

`check-size.mjs` `ROUTES` lists each route line's groups; gesture groups (approvals, confirm) on no route are capped alone (DS18 rule). Estimates only; task 1 measures.

| Id | Budget | Local | CI (assert, 6x) | Test |
|---|---|---|---|---|
| B1 | `check-size.mjs`: entry, every group, every route line | caps | same | build |
| B8 | Idle 120 s on `/items/:id/docs`, `/reports`, `/attachments/:at` | 0 `/api/*`; no note/confirm/approvals chunk while only reading | same | `budget.spec.ts` |
| B14 | Warm Docs chunk (prefetched by hover): tab click -> doc header painted (`pernix:docs-click` -> `pernix:docs-paint`, mark after the layout effect that shows `DocHead`; rendered body excluded) | <= 100 ms | <= 600 ms | `perf.spec.ts` |
| B15 | Warm Reports chunk: tab click -> report list painted (`pernix:reports-click` -> `pernix:reports-paint`) | <= 100 ms | <= 600 ms | `perf.spec.ts` |
| B16 | Annotation, 200-block doc: selection end -> Selection bar painted | <= 50 ms | <= 300 ms | `perf.spec.ts` |

## Error Handling

| Scenario | Handling | User impact |
|---|---|---|
| Tab / card / annotate chunk fails | `Panel` error, memo cleared | "Can't load this tab" / "Can't load this card" + Retry |
| Gesture chunk fails (approvals, confirm, note editor) | gesture kept, memo cleared | inline "Couldn't open. Retry" at the trigger; Retry re-runs the gesture |
| `.../rendered` fails | cache entry dropped (DS3) | "Couldn't load this doc." / "Couldn't load this report." + Retry |
| `not-markdown` / unknown attachment | DS10 | "This file can't be annotated." + download / "File not found" |
| Approve `doc-hash-mismatch` | close, `fresh()`, new version rendered, no resend (DS5) | Error banner: rule text + "A newer version is shown. Review it before approving." |
| Approve other refusal (`doc-order`, `doc-gate-invalid`, `human-only`) | close | Error banner, rule text |
| Approve / merge / override network, offline, 5xx | dialog stays, same key | error line + Retry; old state shown |
| Dialog closed (Escape / Cancel) while busy | request stays in flight; owner keeps the promise (DS9) | 200: state applies + live-region announcement; refusal or failure: Error toast; no automatic resend |
| Override empty reason | confirm disabled (client) | helper visible; daemon reason refusal under the field |
| grant-merge / override refusal | dialog stays | rule text in dialog |
| Approvals refusal or failure | value stays the daemon's | Error toast |
| Note save refusal / failure | text kept | rule text / "Couldn't save the note. Try again." + Retry |
| Delete flush fails | card restored | Error toast "Couldn't delete the note." / rule text |
| Request changes refusal (`no-notes`, `human-only`, `note-sent`, `doc-gate-invalid`) | notes stay drafts | Error banner, rule text |
| 401 | shell session ended | editor text and range kept in memory |
| Shell offline | sends disabled, `RECONNECT` | nothing auto-sent |
| Unknown `?doc` / `?report` | default, `replace` | no error |
| Unknown future enum variant | `assertNever` fallback | plain text, `tsc` fails first |

## Testing Strategy

### Unit Testing (Vitest)
- `docs/model.test.ts`: `defaultDoc` (all gate mixes); `docState` incl. approved verbally, changed after approval (`doc-reset` after `doc-approved`; reset by request-changes on approved doc); `recordText` every 04 line + CLI line; `shownHash` = `AttachmentView.hash` of `current`, never the id (R16.5, D6).
- `docs/rendered.test.ts`: one fetch per id, failure not cached, retry refetches.
- `annotate/blocks.test.ts`: `parseBlocks` on daemon fixture (`markdown.rs` test HTML); script/handler payload not executed while parsing (`window` marker unset).
- `annotate/range.test.ts`: `snap` across one, many, reversed rows; `extend` up/down at edges.
- `annotate/deletes.test.ts` (fake timers, fake client): hide -> nothing sent before 6 s; undo -> nothing sent ever; timer -> one `delete-note` with its key; flush on unmount sends at once; `flush` awaited before request-changes; failure restores; `pending` true during window.
- `reports/model.test.ts`: `reportCount` (D15), `defaultReport`, `runSummary` (pass/fail/blocked/waived), Running rows.
- `item/confirm.test.tsx`: Override confirm disabled for "" and "   ", enabled for text; copy per D20 table (both Override variants); open focus: Override -> reason field, Approve / Approve merge -> Cancel, never the primary/danger button; Escape and Cancel close idle and busy; close while busy then 200 -> `set` + announcement, then refusal -> Error toast, one request only (no resend).
- `text/review.test.ts`: every variant of each R14 type.
- `item/item.test.tsx`, `routes.test`: tabs per type and viewport, Reports count, annotate route -> ItemRoute, assignments placeholder kept.
- `scripts/check-size.test.mjs`: new groups and route lines present; uncapped group fails.

### End-to-End Testing (Playwright, headless Chromium, scratch browsers in the worktree, desktop + mobile projects, every test fails on console error or CSP violation)
- `docs.spec.ts`: every 04 state except Tasks live progress (Design waits for you, Requirements approved in the UI, Design approved verbally, Requirements edited after approval, Tasks waits for Design, Changes requested with notes, Design waits for you · Dark); One-Off docs empty; `?doc` reload/back; event changes `current` -> new HTML.
- `confirm.spec.ts` (R16.9, R16.10): Approve: no command before confirm; dialog names doc + hash; fake holds the 200 -> pip and header unchanged until release; request body `via: "ui"`, `hash` = fixture attachment hash. Stale: fake swaps `current` after render and answers `doc-hash-mismatch` -> exactly one approve request, new version HTML shown, banner text, doc not approved. Approve merge and Override: same no-command-before-confirm and held-200 checks; Override confirm disabled for empty/whitespace, daemon refusal under the field; network failure Retry sends the same `Idempotency-Key`.
- `approvals.spec.ts`: 04 Editing Auto Approve desktop Menu and mobile sheet, Auto Merge toggle, refusal reverts with toast, One-Off Auto Merge only.
- `stages.spec.ts`: 03 Specifying, Code Review · round 2, QA · cases, QA · execution, PR · merge waits for you (Approve merge), header Review <doc> link.
- `annotate.spec.ts`: every 14 state (Empty, Selecting a passage, Adding a note, With notes, Editing a note, Sending, Sent + copy, Custom markdown file, Read-only item Done, With notes · Dark); refusals keep text; Attachments card markdown row opens the view; doc body click opens it.
- `annotate-delete.spec.ts` (R16.11): Note deleted + Undo -> no `delete-note` request, card back with number and text; window end -> one request; in-app link inside the window -> one request sent at once, return shows notes equal to the fake's; reload inside the window -> `beforeunload` dialog; accept -> no request, return shows the note as draft; request changes inside the window -> delete sent and completed before `request-changes`.
- `reports.spec.ts`: every 06 state (Code Review rounds, QA phase 1 cases in review, QA phase 2 run report with table, Round cap reached with banner + Override, Code Review rounds · Dark), No reports yet, Running row, mobile stacked rows, unknown `?report`.
- `review-safety.spec.ts` (R16.6): doc body, review report, note `bodyHtml` and note preview (`/api/render`) each carrying `<script>window.__px=1</script>`, `<img src=x onerror="window.__px=2">`, `<a href="javascript:window.__px=3">` -> `window.__px` undefined after render and click, no navigation, no CSP violation.
- `docs-lazy.spec.ts`: held chunk -> skeleton; aborted chunk -> error + Retry for docs, reports, annotate, stages; hover/focus tab -> one fetch; gesture chunks not fetched until gesture.
- `connection` / read-only: offline disables every send with `RECONNECT`; Done and other-login hide actions, keep content.
- `a11y.spec.ts` extended: tab/switcher/report links `aria-current`, keyboard-only annotate (gutter, Shift+Arrow, Enter, save) and approve, live region messages, dialogs return focus; Override opens with focus in the reason field, Approve and Approve merge with focus on Cancel; Escape cancels all three idle and busy (fake holds the command), focus back on the trigger, held 200 released after close still updates the page; no horizontal scroll at 1440/393/320.
- `perf.spec.ts`: B14-B16. `budget.spec.ts`: B8.

### CI
Web job steps unchanged (`pnpm install --frozen-lockfile`, `typecheck`, `lint`, `test`, `build`, `e2e:install`, `e2e`); local run recorded in journal.

### Closeout
`closeout.md`: cap table (cap, start, end, final measured, ruling, reason) and requirement-to-test table (every R1, R9-R16 criterion -> test name + file; none untested without a reason) (R16.8).

## Task outline (for tasks.md, 19)

1. Lazy shells: parts, routes, tabs, empty groups (docs, reports, annotate, note, stages, approvals, confirm), `check-size.mjs` caps + route lines at measured + 128; journal bytes.
2. Fake server + fixtures (per-attachment rendered/notes, command handlers incl. approve hash check).
3. `text/review.ts` + `docs/rendered.ts` + unit tests.
4. Docs tab: switcher, default doc, rendered body, missing / One-Off states.
5. DocHead state + record line (`docs/model.ts`) + tests.
6. `Confirm` + Approve flow (DS5, DS9) + mismatch path.
7. Approvals panel (DS6).
8. Header Review <doc>, Approve merge, Override + round-cap banner (DS7).
9. Stage cards (DS8).
10. Annotation view: blocks, gutter, custom / non-markdown / unknown (DS10).
11. Selection: mouse, long press, keyboard (DS11).
12. Notes panel + NoteEditor add / edit (DS12).
13. Delete with Undo (DS13).
14. Request changes bar + Sent (DS14) + markdown links (DS16).
15. Reports tab: list, selection, rendered report, empty / Running (DS15).
16. QA run table + mobile stacked rows.
17. Read-only, offline, leave guard (DS17) across views.
18. e2e sweep: safety, lazy, a11y, perf B14-B16, budget B8.
19. CI record + closeout (cap table, requirement-to-test table).

## Deviations from designs

- **DV1** Code Review rows and reports omit finding counts (api-gaps-2).
- **DV2** Round cap banner ordinal from `rejections`, no cap value (api-gaps-2).
- **DV3** QA phase 1: overall `caseVerdict` + cases file, no per-case review table (api-gaps-2).
- **DV4** 04 Tasks live progress not built (W4).
- **DV5** "in the CLI" approval record, tab/card loading and error states, note refusal states: no frame.
- **DV6** Approve and Approve merge confirmations: no frame (copy above); Override dialog follows 06 + 07.1.
- **DV7** Gutter numbers per daemon block (`data-l` from-to), not per source line inside a block: the daemon marks depth-0 blocks only (R12.2 snaps to these ranges). api-gaps-2: per-line `data-l` marks from the daemon would allow a per-line gutter (seam: `annotate/blocks.ts` `parseBlocks`).
- **DV8** Approvals changes not optimistic (busy until the daemon answers); 04 shows no in-flight state.

## Risks

- **RK1** Entry headroom 68 B: DS2 must net ~0; over -> ask (hard cap).
- **RK2** Item group grows ~900 B over a 177 B headroom: raise under the ruling (approved feature code); would be an ask only if a gesture-only module lands in it.
- **RK3** DOMParser re-serialisation of daemon block HTML: inert by spec; covered by `blocks.test.ts` and `review-safety.spec.ts`.
- **RK4** Mobile long-press selection differs per engine; Chromium mobile emulation only in CI; keyboard and gutter path is the fallback.
- **RK5** api-gaps regenerates `web/src/api` mid-flight -> exhaustive switches fail `tsc`; extend, rebase, never hand-edit.
- **RK6** `beforeunload` with pending deletes adds a browser prompt on reload/close inside 6 s; accepted cost of "send after window" without a keepalive client option.
- **RK7** Notes re-fetch per item event while the view is open: one GET per event, no polling.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-23-threads-docs-ui/` (design DS1, DS5-DS8, DS16; closeout caps), `docs/specs/2026-11-23-item-form/` (DS1, DS5, DS8, DS9, DS11, DS18), `docs/specs/2026-11-22-board-ui/` (DS8, DS10, DS12, DS16, DS18, DS19, DV7a, DV9, DV10a, DV13a), `docs/specs/2026-11-22-web-shell/`, `docs/specs/2026-11-21-engine-api/`
- Designs: `design/INDEX.md` 03, 04, 06, 14; `design/screens/item/build/p3_detail.py`, `p4_docs.py`, `p6_reports.py`, `p14_annotate.py`, `shell.py`
- Daemon: `crates/pernix-rules/src/docs.rs` (approve rules), `crates/pernix-rules/src/transition.rs` (`check_override`), `crates/pernix-engine/src/verify.rs` (`via_ok`), `crates/pernix-api/src/markdown.rs` (`data-l`)
