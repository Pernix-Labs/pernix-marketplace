---
status: approved
createdAt: 2026-11-22T15:00:00Z
updatedAt: 2026-11-22T15:03:53Z
approvedAt: 2026-11-22T15:03:53Z
---

# Requirements: Board UI

**Spec ID:** 2026-11-22-board-ui
**Author:** architect worker, task_e10c226bb44c

## Introduction

Breakdown row W2 of Pernix (`proposal.md` §4). One PR under `web/` only, on top of merged web shell (W1). Replaces W1 placeholders for `/board` and `/items/:id` (Overview, History): kanban board, cards, flags, K17 filter bar, drag moves + keyboard equivalent, transition dialogs, optimistic move with rollback, item detail with daemon-rendered description, item history. Live through shell event stream. Every design state, desktop + mobile, light + dark. Bundle and 300-item budgets tested.

Contracts built on: web-shell `design.md` (`live.ts`, `useBoard`, `subscribe`, `onResync`, `client/routes.ts`, `client.action`, `ui/*`, Shell states, fake server, budgets), engine-api `design.md` (`Board`, `BoardEntry`, `ItemView` incl. `moves: [MoveView; 9]`, `descriptionHtml`, `history` ordered `(at, file order)`, `command` route, `Error`/`RuleError`), model-rules (transition table T1-T18, `Needs`, `PreconditionReport`, flags severity order), generated types `web/src/api/*.ts` (read-only here).

Design inputs: `design/INDEX.md` 01 Board, 02 Filter bar, 03 Item detail, 09 Transition dialogs; notes `design/screens/board/build/notes.py`, `design/screens/item/build/p3_detail.py`; components `design/exports/03.1`, `04.1`, `04.2`, `05.2`, `05.3`, `07.*`, `08.*`. Read for boundaries only: 04-08, 10-14.

## Alignment with Product Vision

- K1, K17: board for humans and agents; project/repo filter on top.
- K3, K8: transitions only as daemon allows; Done/Abandoned read-only.
- K12: history with timestamp of every transition, shown as API returns.
- K14: UI uses existing routes only; adds no write path CLI lacks.
- K18: bundle + 300-item render/scroll budgets, measured and tested.
- K23: description markdown rendered by daemon, never in client.
- K26: assignee logo, letter fallback, model only beside logo; status chips distinct from flag chips.
- Ruling 2026-11-17 "Approved": designs 2.1 are visual contract. Rulings > designs > proposal.

## Goals

- **G1.** `/board` renders design-01 board: nine status columns, cards with all badges and flags, rail, every 01 state, desktop + mobile.
- **G2.** Design-02 filter bar: project, repo, mine, type, flag, text; combined filtering; saved per viewer on device; desktop popovers, mobile sheets.
- **G3.** Desktop drag and keyboard/mobile Move to: allowed targets, rejections and required inputs come only from API `moves`; design-09 dialogs collect inputs; optimistic move, rollback on refusal.
- **G4.** `/items/:id` renders design-03 header, single notice, Overview and History for every status state W2 owns; description = `descriptionHtml`.
- **G5.** Board and item page update live from shell event stream; read-only while not writable.
- **G6.** Bundle within 40 KiB gzip or new budget justified in design.md; 300-item board render and scroll budgets stated in design.md and asserted by tests.
- **G7.** Web CI job steps pass locally (pnpm); every design state covered by Playwright (headless, scratch browsers) on desktop + mobile.
- **G8.** Small carry-overs: npm leftovers in platform-skeleton docs recorded; web tsconfig `include` gap closed in W2 design.md.

## Non-goals

- **NG1.** Threads, attachments list, Spec docs tab, doc approvals, Auto Approve / Auto Merge editing, merge permission, review and QA reports, annotation (04, 05, 06, 14). W3.
- **NG2.** Start, start request, liveness, assignment history tab, live Tasks progress, project page, system status (08, 11, 12). W4 (P11 matrix + start path).
- **NG3.** Rust, `crates/`, `Cargo.*`, cargo jobs. P7 runs in parallel and owns them. Route or type defect -> question to coordinator.
- **NG4.** Hand edits to `web/src/api/*.ts`. Generated; P7 may regenerate.
- **NG5.** Client re-implementation of transition rules, flag derivation, dependency resolution or markdown rendering. Daemon owns them.
- **NG6.** New API routes or fields. W2 works with merged routes (see D1-D3).
- **NG7.** Create/edit item (07) and Needs you page (10): see Q1, Q2. Until resolved, their routes keep W1 placeholders.

## Decisions settled here

- **D1. Drag targets from item read.** `BoardEntry` has no `moves`. On drag start (desktop) or Move to open, UI reads `GET /api/items/{id}` and uses its `moves`. No client rule table. Alternative (add `moves` to `BoardEntry`) needs Rust: rejected (NG3).
- **D2. Presentation text tables.** `MoveView`, `RuleError`, `Pre`, `PreFailure`, `FlagReason`, `Op` carry data, not English. Client maps each variant to design wording. Text only, no decision logic; exhaustive `switch` so `tsc` fails when P7 adds a variant. Refusal responses use `Error.message` when no table entry fits.
- **D3. All filtering client-side.** One unfiltered board snapshot (`useBoard()`, shell DS9) filtered in memory. `BoardQuery` (single project, single repo) cannot express multi-select.
- **D4. History order.** API order `(at, file order)` kept; display newest first = API list reversed. Never re-sorted by timestamp.

## Requirements

### Requirement 1: Board layout (design 01)

**User Story:** As the human, I want every item in its status column with its state visible at a glance, so that I see where all work stands.

#### Acceptance Criteria

1. WHEN `/board` renders on desktop (>= 640 px) THEN it SHALL show nine columns in lifecycle order Draft, Planned, Specifying, In Progress, Code Review, QA, PR, Done, Abandoned, each with status dot, upper-case name, count = total matching entries, per design 04.2.
2. WHEN columns exceed viewport THEN board SHALL scroll sideways (Shift + wheel included) and each column SHALL scroll vertically on its own.
3. WHEN board renders on desktop THEN the Columns rail SHALL list all nine statuses with counts, mark columns in view, and scroll to a column on click; prev/next buttons SHALL scroll by column; hint "Shift + scroll moves sideways" SHALL show.
4. WHEN a column holds more cards than its first-page size (design.md fixes N) THEN it SHALL show first N cards and "Show n more"; activating it SHALL reveal the rest.
5. WHEN a column has no entries AND no filter applies THEN it SHALL show dashed "No items" state; WHEN filters apply THEN empty columns SHALL stay blank.
6. WHEN viewport < 640 px THEN board SHALL show one status at a time with the status switcher (prev, name + count + menu, next); first open SHALL select status of entry with greatest `statusSince`.
7. WHEN board renders THEN a total count SHALL show ("38 items", or "35 of 38 items" when filtered).
8. WHEN cards are ordered in a column THEN order SHALL be deterministic (key fixed in design.md); a card whose fields change SHALL keep its slot until next sort (page entry, filter change, or card leaving/entering the column).

### Requirement 2: Cards (design 04.1, 03.1, 03.2)

**User Story:** As the human, I want each card to show id, type, title, assignee, flags and doc gates, so that I spot what needs action.

#### Acceptance Criteria

1. WHEN a card renders THEN it SHALL show `id` (mono), type chip (One-Off / Spec), title, flags, assignee row, and for Spec the R D T pips from `gates` (missing, draft, pending-review, approved, changes-requested styles per 03.1).
2. WHEN entry has flags THEN card SHALL show every flag, most severe first (order of `FlagKind`), label per design (Tampered, Needs attention, Waiting on you, Waiting on foreman, Blocked, Paused) and age since `raisedAt` in m/h/d.
3. WHEN assignee is `agent` THEN card SHALL show agent logo + model only (K26); WHEN no logo exists for that agent THEN letter avatar + "agent · model". WHEN `human` THEN "You" with human avatar. WHEN `none` THEN "Unassigned" with empty avatar.
4. WHEN flag ages change with time THEN labels SHALL update without any request (timer only).
5. WHEN a card is activated (click, Enter) THEN app SHALL navigate to `/items/:id`.
6. WHEN entry has `error` THEN card SHALL show it as unreadable per design.md (no design frame: deviation recorded) and SHALL NOT be draggable.
7. Status chips SHALL differ from flag chips (less rounded, no dot) per K26 and 03.1.

### Requirement 3: Filter bar (design 02, K17)

**User Story:** As the human, I want to narrow the board by project, repo, mine, type, flag and text, so that I see only what matters now.

#### Acceptance Criteria

1. WHEN filter bar renders on desktop THEN it SHALL show Search (with `/` hint), Project, Repo, Type, Flag chips with value summary ("All", "<first> +n"), Mine toggle, count, and "Clear filters" only while a filter applies.
2. WHEN `/` is pressed outside a text field THEN Search SHALL take focus.
3. WHEN Project menu opens THEN it SHALL list projects from board entries with item counts, filter field, multi-select checkboxes, Clear and Done; changes SHALL apply live; Done or Escape SHALL close.
4. WHEN Repo menu opens THEN it SHALL list only repos of chosen projects (all when none chosen), label = Orca repo name from `system().repos[].name`, falling back to repo id; WHEN a project is unchosen THEN its repos SHALL drop out of the repo selection.
5. WHEN Mine is on THEN only entries with assignee `human` or a `waiting-human` flag SHALL show.
6. WHEN Type or Flag values are chosen THEN entries SHALL match any chosen value (Flag over six kinds).
7. WHEN text is typed THEN entries SHALL match case-insensitively on id and title as the user types.
8. WHEN several dimensions apply THEN they SHALL combine with AND; values in one dimension with OR.
9. WHEN filters match nothing THEN board SHALL show design "No match" state naming how many filters hide how many items, with Clear filters.
10. WHEN filters change THEN they SHALL be saved per viewer on this device (`localStorage`, try/catch) and restored on next visit; no on-screen text SHALL say so. Stored values no longer present SHALL be dropped silently.
11. WHEN viewport < 640 px THEN Search + Filters button (badge = applied dimensions) SHALL show; Filters SHALL open the filter sheet; Project, Repo, Flag SHALL open a select sheet replacing it (never stacked), Done returning to it; applied filters SHALL show as chips under Search, each with its own clear.

### Requirement 4: Moving items (design 01, 09)

**User Story:** As the human, I want to drag a card or use Move to, with the daemon deciding what is allowed, so that I move work without breaking rules.

#### Acceptance Criteria

1. WHEN a desktop pointer drag starts on a card that is writable (entry `writable`, shell `writable`, status not Done/Abandoned) THEN UI SHALL read the item (D1) and, from its `moves`: mark every `allowed` column accent with hint ("Drop to move to <status>"); show the rule text on a `rejected` column only while it is under the pointer; leave `unreachable` columns unchanged.
2. WHEN `moves` are not yet loaded during drag THEN no column SHALL show accept or reject; a drop SHALL wait for them, then follow 4.3-4.6.
3. WHEN a card is dropped on its own column, an `unreachable` column, or a `rejected` column THEN the card SHALL return with no request sent.
4. WHEN a card is dropped on an `allowed` column with no `needs` set THEN card SHALL move at once (optimistic) and `command(id, {kind:"move", to, ...})` SHALL be sent with one idempotency key per user action (shell DS10).
5. IF the move needs input THEN the matching design-09 dialog SHALL open instead of moving: target Abandoned (`reason`, `supersededBy`) -> Abandon (reason required, optional superseding item id); `confirmDrop` or `reason` on any other target -> Move back (reason field when `reason`); `override` -> Override (sends `{kind:"override", reason}`, primary disabled until reason typed). Needs without a design dialog (`quote`, `prRef`) SHALL use the Move back layout with one field (deviation recorded). Confirm sends the command optimistically; Cancel, Escape or close changes nothing.
6. WHEN the daemon refuses (`Error` kind `rule`) THEN the card SHALL return to its column; `preconditions` SHALL open Failed precondition dialog ("Can't move to <status>", "The daemon rejected the move. Nothing changed.", every `checked` precondition with pass or fail, "Got it"); any other rule error SHALL show an Error toast with its text (D2).
7. WHEN the request fails without a response (network, offline) THEN card SHALL return and an Error toast SHALL say the move was not saved.
8. WHEN the command succeeds THEN the card SHALL stay in the target column until a board read confirms or contradicts it; a later board read SHALL win.
9. WHEN a card has focus on desktop THEN a keyboard key (fixed in design.md, announced in the card's accessible description) SHALL open the Move to menu: every status the item's type can reach (not `unreachable`), `allowed` enabled, `rejected` locked with rule text, current status marked; choosing follows 4.4-4.7.
10. WHEN viewport < 640 px THEN there SHALL be no drag; long-press on a card or More on the item page SHALL open the Move to bottom sheet with the content of 4.9.
11. WHEN a move completes or is refused THEN result SHALL be announced in a polite live region.
12. Dialogs SHALL never stack; mobile SHALL render each as a bottom sheet with stacked Touch buttons, primary first (09 rules).

### Requirement 5: Item detail (design 03)

**User Story:** As the human, I want one page per item with its fields, state, dependencies and recent history, so that I understand an item without the CLI.

#### Acceptance Criteria

1. WHEN `/items/:id` loads THEN it SHALL read `GET /api/items/{id}` and render: breadcrumb (Board > project > id, desktop), type chip, id, status chip, R D T pips (Spec), flags with age, title, header actions.
2. WHEN header actions render THEN: Draft SHALL offer Primary "Move to Planned" when that move is `allowed`; every other non-terminal status SHALL offer "Move to…" (desktop button, mobile More) opening R4.9/4.10; Done and Abandoned SHALL offer none. Actions owned by W3/W4 (Start, Review <doc>, Approve merge, Edit, Restore sealed version) SHALL NOT render.
3. WHEN item has a notice THEN at most one SHALL show, most severe first: Tampered (`seal` mismatch, Error), then Needs attention or Paused flag, then Edited on two machines (an `lww` history event, Info, "View history" to History). Text uses only fields the API returns (deviation recorded where design text names data absent from API).
4. WHEN status is Done THEN Sealed banner "Done · sealed <date>" + read-only text SHALL show; WHEN Abandoned THEN "Abandoned by <actor> · <date>" with the history reason quoted and, for outcome `superseded`, a link to the superseding item.
5. WHEN Overview renders THEN it SHALL show description card with `descriptionHtml` as returned (no client markdown library in `web/package.json`), Dependencies card, Recent history card (newest 3 per D4, "All in History"), Details panel.
6. WHEN status is In Progress THEN Implementation card SHALL show last push (`head` + age of latest `push` event) and next stage per `skips`. WHEN status is PR THEN Pull request card SHALL show number, CI state (`pending` / `green` / `red` with cause), conflict, merged SHA and cleanup from `pr`. Specifying, Code Review and QA stage cards are W3.
7. WHEN dependencies render THEN each row SHALL show target id (link), target title and status from board snapshot, "until <gate>", and a lock icon WHEN a `blocked` flag with `dependency` reason names that target, else a check WHEN target is Done.
8. WHEN Details panel renders THEN it SHALL show assignee (no liveness, NG2), agent · model · effort, project, repo name, branch (mono), skips ("None" when empty), created by + date; for Spec, Auto Approve set and Auto Merge as read-only values (editing W3).
9. WHEN desktop tabs render THEN Overview and History SHALL show; Docs, Threads, Reports, Assignments SHALL NOT render until W3/W4 (their routes keep W1 placeholders). WHEN mobile THEN History SHALL sit at end of Overview.
10. WHEN History renders THEN every `history` entry SHALL show in D4 order with time, actor line (you · in the UI / agent · model · handle / foreman · handle / system, channel per `channel`) and op text (D2), status moves as "<from> → <to>" with reason.
11. WHEN item is not writable (`writable` false, or shell not writable) THEN no move control SHALL be enabled.
12. WHEN item read returns `not-found` THEN page SHALL show Empty state "Item not found" with "Go to board" (deviation: no frame). WHEN it fails otherwise while connected THEN Error state with Retry (08.2).
13. WHEN item read is in flight THEN page SHALL show Skeleton per 08.2 Loading.
14. WHEN mobile THEN layout SHALL follow 03 mobile frames: Detail header with id and More, stacked cards, details inline.

### Requirement 6: Live updates

**User Story:** As the human, I want the board and item page to follow changes made by agents and the CLI, so that I never act on stale state.

#### Acceptance Criteria

1. WHEN shell board snapshot changes (event debounce, resync) THEN board SHALL re-render from it with no extra board read.
2. WHEN an event for the open item arrives (`subscribe`, `id.item`) or `onResync` fires THEN item page SHALL re-read the item, debounced (design.md fixes delay), at most one read in flight.
3. WHEN a drag or Move to is open AND the item changes THEN `moves` SHALL be re-read before a drop is sent.
4. Subscribers SHALL never throw (shell R6.7); e2e SHALL fail on any console error.
5. WHILE shell is `ready` AND nothing changes THEN board and item pages SHALL send no request (shell idle budget holds).

### Requirement 7: Data and connection states

**User Story:** As the human, I want clear loading, empty, error and read-only states, so that I know when data is live and writes are possible.

#### Acceptance Criteria

1. WHEN board data is not yet loaded THEN `/board` SHALL show design 01 Loading (skeleton columns) inside the shell.
2. WHEN board has zero entries THEN design 01 Empty state SHALL show.
3. WHEN shell is offline with last data THEN cards SHALL dim, drag and Move to SHALL be off, shell banner SHALL show (01 Daemon unavailable).
4. WHEN shell is `no-data` THEN shell error page SHALL show (01 Daemon unavailable, no data); board page adds nothing.
5. WHEN session ended THEN board and item pages SHALL stay visible and read-only under the shell dialog.
6. WHEN reconnecting THEN writes SHALL be off; an optimistic move in flight SHALL roll back if its request fails.
7. No UI text SHALL name internal switch state (feature switches, spec or task ids, W-numbers, "not available yet" for W3/W4 controls).

### Requirement 8: Themes, layout, accessibility

**User Story:** As the human, I want board and item pages to work in both themes, both widths, and by keyboard, so that they are usable everywhere.

#### Acceptance Criteria

1. WHEN theme is dark THEN board and item SHALL match 01 and 03 Dark frames using shell tokens only.
2. WHEN width is 1440, 393 or 320 THEN page SHALL have no horizontal page scroll (board scroller excepted on desktop).
3. WHEN a page loads THEN it SHALL have one `h1` (`tabindex=-1`, shell focus contract); columns SHALL be labelled lists; cards SHALL be focusable links with accessible name = id + title + status + flags.
4. WHEN popovers, menus, dialogs, sheets open THEN focus trap, Escape and focus return SHALL follow shell `Menu`, `Dialog`, `BottomSheet`.
5. WHEN `prefers-reduced-motion` THEN drag and scroll animations SHALL be off.

### Requirement 9: Performance (K18)

**User Story:** As the human, I want the board fast at real sizes, so that it stays usable as the board grows.

#### Acceptance Criteria

1. WHEN `pnpm run build` runs THEN `check-size.mjs` SHALL pass at 40 960 B gzip, or design.md SHALL state a new number with reason and the script SHALL enforce it.
2. WHEN board holds 300 entries (fixture across all statuses, flags, both types) THEN time from board data to first painted board SHALL meet a budget stated in design.md, measured on the dev Mac, asserted by e2e with a CI ceiling (shell pattern: median of 5, local figure recorded).
3. WHEN that board is scrolled sideways and every column vertically by script THEN no long task over a threshold stated in design.md SHALL occur (`PerformanceObserver` `longtask`), asserted by e2e.
4. WHEN a drag moves over columns on that board THEN pointer feedback SHALL stay within the same long-task threshold.
5. WHEN one event changes one entry on that board THEN re-render SHALL meet a budget stated in design.md.

### Requirement 10: Tests and CI

**User Story:** As the maintainer, I want every state covered and the web job green locally, so that the PR merges alone.

#### Acceptance Criteria

1. WHEN `pnpm test` runs THEN Vitest SHALL cover: filter combination and persistence, repo list narrowing, card order and slot keeping, move menu built from `moves`, needs-to-dialog mapping, optimistic apply and rollback, text tables exhaustive over every variant (D2), history order (D4), flag age format.
2. WHEN `pnpm run e2e` runs THEN Playwright (headless Chromium, browsers in `web/.cache/ms-playwright`, scratch HOME, scrubbed env, shell runner) SHALL cover on desktop and mobile every 01, 02, 03 (W2-owned) and 09 design state, drag allowed / rejected / needs-input / refused-by-daemon / network-fail, keyboard Move to, live update, read-only states, budgets of R9.
3. WHEN the fake server serves items and commands THEN fixtures SHALL be typed with `satisfies` against generated types; command route SHALL answer `Applied` or a typed `Error`.
4. WHEN web CI job steps run locally (`pnpm install --frozen-lockfile`, `typecheck`, `lint`, `test`, `build`, `e2e:install`, `e2e`) THEN each SHALL exit 0; results recorded as PR evidence (GitHub macOS jobs refused for billing).
5. `web/scripts/check-pm.test.mjs` SHALL stay green: pnpm only, no `package-lock.json`, no npm/npx invocation.

### Requirement 11: Carry-overs

**User Story:** As the maintainer, I want small doc gaps from earlier specs closed, so that the record is accurate.

#### Acceptance Criteria

1. WHEN platform-skeleton docs (`docs/specs/2026-11-17-platform-skeleton/`) stay `approved` (frozen) THEN W2 journal SHALL record a record-only note mapping their npm mentions to pnpm (same mapping as web-shell AM9), files unchanged.
2. WHEN W2 design.md lists Dependencies THEN it SHALL state full `web/tsconfig.json` `include` (`src`, `e2e`, `scripts`, `vite.config.ts`, `playwright.config.ts`), closing the gap in web-shell design.md Dependencies (omitted `scripts`).

## Non-Functional Requirements

### Code Architecture and Modularity
- Pages under `web/src/pages/` (board, item), board parts in their own folder; one CSS file per component, `px-` prefix, tokens only (shell DS4).
- All API access through `client/routes.ts`; no `fetch` in pages. Types `import type` from `../api` only.
- No new runtime dependency unless design.md justifies it against the bundle budget; any dev dependency pinned exact via pnpm, >= 14 days old.

### Performance
- R9. No polling. Timers only for flag ages and debounce.

### Security
- Only daemon-sanitised HTML (`descriptionHtml`) is inserted as HTML; every other string as text. CSP `default-src 'self'` holds (no inline style attributes; CSSOM for drag position).
- Writes carry idempotency keys; mutations gated by shell `writable`.

### Reliability
- Optimistic state never outlives a contradicting board read. Refusal or network failure always restores the card.
- Unknown future enum variants from P7 regen fail `tsc`, not runtime.

### Usability
- Designs followed exactly; every settled gap recorded in design.md as one-line deviation.

### Standing rules (copied into every task in tasks.md)
- Write only under `web/` and this spec dir. No Rust. Never hand-edit `web/src/api/*.ts`.
- pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green. Preact stays.
- Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`; never connect to live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
- Playwright headless only, browsers in scratch dir inside worktree; no visible window; never human's installed browsers or profiles; never drive human's desktop or browser; no command that can raise an OS auth/permission dialog (sudo, osascript, security, sfltool).
- Never touch human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push to a real remote.
- Disk: one build target dir; stop if free space < 8 GiB; delete own temp files when done; never touch another project's or worker's files.
- No real user name, home path, private repo name or token-shaped literal in committed files. Commits without co-author lines. Rust toolchain under `~/.cargo/bin` (not on PATH) if ever needed for type regen checks.

## Open questions

1. [ ] **Q1 Create and edit item (design 07).** W1 NG1 assigned 07 to W2; W2 goal and proposal §4 W2 row omit it. Its agent/model pickers need the P11 agent matrix; its image paste needs W3 attachments. Recommended: (a) move 07 to W4 (after P11), routes keep W1 placeholders, New item stays a placeholder page. Alternative: (b) W2 builds 07 without images, agent/model as free text until P11.
2. [ ] **Q2 Needs you page (design 10).** Designs place it as its own destination page, not on the board; proposal §4 puts it in W4; bulk "approve merges" is a merge permission (W3/W4). Recommended: (a) out of W2, W4 builds it; board shows Waiting on you flags only. Alternative: (b) W2 builds the list without bulk approve.
