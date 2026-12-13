---
status: approved
createdAt: 2026-11-22T15:05:00Z
updatedAt: 2026-11-22T16:36:40Z
approvedAt: 2026-11-22T16:36:40Z
---

# Design: Board UI

**Spec ID:** 2026-11-22-board-ui
**Requirements:** [requirements.md](./requirements.md)

## Overview

Two pages on W1 shell, `web/` only, no new dependency. `BoardPage` renders shell board snapshot (`useBoard()`) through pure modules: filter -> order -> optimistic overlay -> columns. `ItemPage` reads `GET /api/items/{id}`, re-reads on events for that item. One move flow (`move/`) serves desktop drag, keyboard Move to, mobile sheet and item header: read item `moves` -> dialog when `needs` -> optimistic command -> confirm or roll back. All English for API data lives in `text/` (exhaustive switches, no rule logic). `ItemPage` loads behind `import()`; the board prefetches it. Budgets: entry chunk <= 40 960 B gzip, total <= 57 344 B gzip (B1); 300-item render, scroll, drag, update and warm card -> item budgets asserted in `e2e/perf.spec.ts`.

## Rulings recorded at requirements approval (foreman, 2026-11-22)

- **Q1 -> out.** Create/edit item (07) not built in W2. `/items/new`, `/items/:id/edit` keep W1 placeholders. Entry points stay wired to `/items/new` as designs show: top bar New item (W1), mobile header New (W1), board Empty state Primary "New item", Done banner "New follow-up". Screen 07 becomes its own web spec after W2 merges.
- **Q2 -> out.** Needs you page (10) is W4. W1 nav badge unchanged.
- **D1 accepted.** Cost stated in DS2. Backlog candidate for a Rust spec: **`BoardEntry` carries `moves`** (removes the per-drag read, lets columns light up at pointerdown).

## Ruling recorded at the B1 re-gate (foreman, 2026-11-22)

- **O1 accepted.** Entry chunk (what the board's first load needs) <= 40 960 B gzip; total <= 57 344 B gzip; item page behind `import()`; `check-size.mjs` enforces both and prints both (DS16, B1). Conditions: the lazy item page shows the designed loading state while its chunk loads and a retryable error state when the chunk fails to load (offline), both e2e-tested (DS18); card -> item navigation feels instant on a warm cache, so the item chunk is prefetched on card hover/focus and when the board is idle, with a budget (DS19, B9). Measured at the re-gate: 30 184 B gzip before task 12; 43 896 B with task 12's item page (item page code +7 170 B; move UI first bundled +6 542 B, which task 10's board drag also needs, so the move UI belongs in the entry chunk).

## Code Reuse Analysis

### Existing Components to Leverage
- **`live.ts`**: `useBoard()` (unfiltered snapshot, re-read 500 ms after `ev`, on resync), `useLive()` (`conn`, `writable`, `lastDataAt`), `subscribe(fn, kinds)`, `onResync(fn)`. Extended once: keep the `system()` result it already reads (DS9).
- **`client/routes.ts`**: `item(id)`, `command(id, b, key)`, `action(f)` (DS10 idempotency key per user action). No new route.
- **`client/http.ts`**: `Result`/`Fail`; offline gate (`{type:"offline"}`, nothing sent); 401 -> session ended.
- **`router.ts`**: `Link`, `navigate`, `useRoute`; `routes.ts` table (replace `placeholder(...)` for `board`, `item`, `item-tab` when `tab=history`; `item` and `item-tab` take the lazy `ItemRoute`, DS18).
- **`ui/*`**: `Button`, `IconButton`, `Icon`, `Avatar`, `CountBadge`, `Menu` (popover focus/keys), `Dialog`, `BottomSheet`, `Overlay` (Dialog >= 640, Sheet < 640), `Toast`/`ToastHost`, `Banner`, `EmptyState`, `ErrorPage`, `Skeleton`, `media.useMobile()`, `tokens.css`, `base.css`, `icons.ts`.
- **`shell/HeaderSlot`**: item page fills mobile Detail header More.
- **`e2e/fake/server.ts`, `fixtures.ts`, `test.ts`, `clock.ts`, `scripts/e2e.mjs`, `check-size.mjs`, `check-dist.mjs`, `check-pm.test.mjs`, `drift.test.ts`**: extended, not replaced.
- **Design sources** (strings verbatim, layout, tokens): `design/screens/board/build/app.py`, `screens.py`, `notes.py`; `design/screens/item/build/p3_detail.py`, `shell.py`, `kit.py`; `design/build/core.py` (`AGENT` tile colours), `sheets_a.py` (`ICONS`), `sheets_b.py` (status chip, flag chip, pips, avatar, card, column, tabs, filter bar), `sheets_c.py` (dialogs, sheets, banners, empty/loading/error); `design/assets/agents/`.

### Integration Points
- **engine-api**: `Board`/`BoardEntry` (no `moves`), `ItemView` (`moves: [MoveView; 9]`, `descriptionHtml`, `history` in `(at, file order)`, `writable`), `POST /api/items/{id}/commands` -> `Applied` | `Error{kind:"rule", detail:{rule}}`.
- **model-rules**: T1-T18; T4/T5 are `start` (W4), so Planned -> Specifying/In Progress drags show the daemon's `assignee-required` rejection, as design 01 Drag rejected does.
- **P7 (parallel)** may regenerate `web/src/api/*.ts`. New enum variants break `tsc` in `text/` switches (intended); fix tables, never the types.
- **P10** embeds `dist/` incl. `public/agents/*`.

## Architecture

```mermaid
graph TD
  Routes[routes.ts] --> BoardPage & Lazy[item/lazy.tsx ItemRoute: Skeleton / chunk error]
  Lazy -. "import()" .-> ItemPage
  BoardPage & Card -- idle / hover, focus --> Prefetch[item/lazy.tsx prefetchItem]
  BoardPage --> useBoard[live.useBoard / useLive]
  BoardPage --> F[board/filters.ts pure]
  BoardPage --> O[board/order.ts pure]
  BoardPage --> P[move/optimistic.ts store]
  BoardPage --> UI1[FilterBar, Rail, Column, Card, StatusSwitcher]
  UI1 --> Drag[board/drag.ts pointer controller]
  Drag --> Flow[move/flow.ts]
  Card -- key M / long-press --> MoveTo[move/MoveTo.tsx menu or sheet]
  ItemPage --> useItem[item/useItem.ts: client.item + subscribe + onResync]
  ItemPage --> UI2[Header, Notice, Overview, History, Details]
  UI2 --> MoveTo
  MoveTo --> Flow
  Flow --> Client[client.item, client.command, action]
  Flow --> Dialogs[move/dialogs.tsx: Abandon, MoveBack, Override, Failed]
  Flow --> P
  Flow --> Toast[ui/toast.ts]
  UI1 & UI2 & Dialogs --> Text[text/*.ts exhaustive tables]
```

### Move flow

```mermaid
sequenceDiagram
  participant U as User
  participant C as Card/MoveTo
  participant M as move/flow.ts
  participant A as API
  participant B as Board (optimistic)
  U->>C: pointerdown (desktop) / M key / long-press / Move to…
  C->>M: begin(id)
  M->>A: GET /api/items/{id}
  Note over C: drag: card follows pointer, columns neutral, cursor progress<br/>menu/sheet: rows as Skeleton
  A-->>M: ItemView.moves
  M-->>C: targets (allowed / rejected+text / unreachable hidden)
  U->>C: drop or choose target
  alt rejected / unreachable / same column
    C->>B: card returns, no request
  else allowed, needs input
    M->>U: Abandon / MoveBack / Override dialog
    U->>M: confirm (reason…)
  end
  M->>B: overlay id -> to (optimistic)
  M->>A: POST commands {kind:"move"|"override"} + Idempotency-Key
  alt 200 Applied
    M->>B: after = live.boardReads() (reads started so far)
    B->>B: keep overlay until a snapshot with boardSeq > after
  else Error rule
    B->>B: drop overlay; Failed precondition dialog or Error toast
  else network / offline
    B->>B: drop overlay; Error toast
  end
```

### Design decisions

- **DS1 Client-side filter and order over one snapshot (D3).** `useBoard()` is already re-read on every change; filtering 300 entries is < 1 ms. No `BoardQuery` use.
- **DS2 D1 cost.** One `GET /api/items/{id}` per drag start, Move to open, or sheet open; prefetched at `pointerdown` (before the 4 px drag threshold) so most of it overlaps the gesture. Loopback; payload is the full `ItemView` (description, threads, history), measured in `perf.spec.ts` on a 50-event item. In flight: desktop drag keeps every column neutral, card follows the pointer, `cursor: progress`; a drop waits for the read, then resolves as usual; read failure -> card returns + Error toast "Couldn't check where <id> can move. Nothing changed." Keyboard Move to menu and mobile sheet open at once with Skeleton rows, then fill. Result is used for that gesture only (no cache). An `ev` for that item during the gesture triggers a re-read; a drop waits for it (R6.3). **API gap seam (moves on `BoardEntry`): `web/src/move/flow.ts` is the only module that reads `moves`:** `targetsOf(item)` maps an `ItemView` to targets; `loadTargets(id, from)` reads the item and calls it. Board gestures (drag, `m` menu, mobile sheet) call `loadTargets`. The item page already holds a fresh `ItemView` (DS10), so its gestures (header Primary, Move to…, mobile More) pass it as `beginMove(id, from, seed)` and send no GET; the Draft "Move to Planned" check calls `targetsOf(view)` and keeps no gesture open. When the page's view changes while its Move to is open, the page closes that gesture and begins a new one from the new view (no request), so the item page does one item read per change. When `BoardEntry` carries `moves`, only `loadTargets` changes (return the entry's moves synchronously, keep the item read as the R6.3 refresh).
- **DS3 Optimistic overlay, one clock domain.** `move/optimistic.ts`: `store<Map<id, {to: Status; after: number | null}>>` (`after = null` while the command is in flight). Board view = snapshot entries with overlay `status` applied. Ordering uses a client-side sequence, never a clock: `live.ts` counts board reads at the moment each read *starts* (`boardReads()`), and stamps the snapshot it stores with that read's number (`LiveState.boardSeq`). On 200 `Applied`, `after = boardReads()` at response arrival. Overlay removed: on refusal or network failure (rollback, at once); on success, at the first snapshot with `boardSeq > after`, i.e. a read that started after the daemon had applied the move (snapshot wins, R4.8). A read already in flight when the response arrives has `boardSeq <= after` and is ignored. The success emits an `ev`, so the shell's debounced re-read (or a resync after a drop) always follows. `Board.at` and `Applied.events[].at` are daemon-domain and not compared with client time. `Applied.events` are not applied locally.
- **DS4 Slot keeping (R1.8).** `order.ts` keeps `Map<Status, string[]>`. New snapshot: per column, keep previous ids in previous order minus gone ones; any id new to the column triggers a full sort of that column. Full sort also on page mount and filter change. Sort key: `statusSince` ascending, then `id` (design silent: DV16).
- **DS5 Pointer drag, not HTML5 DnD.** `board/drag.ts`: `pointerdown` on card -> prefetch (DS2); move > 4 px -> drag (`setPointerCapture`, ghost clone positioned by CSSOM `el.style.transform`, CSP-safe); column rects cached at start and on scroll; edge auto-scroll 24 px band; `Escape` cancels; click suppressed after drag; `draggable=false` on card link. Highlight state is one `store` the columns read (no per-card re-render on pointermove). Mobile (`useMobile()`): no drag; long-press 500 ms, < 8 px movement, opens sheet; `contextmenu` prevented on cards.
- **DS6 Keyboard equivalent.** Focused card: `m` (and `ContextMenu` key, Shift+F10) opens Move to `Menu` anchored to the card; Enter opens item. Card `aria-describedby` hidden text "Press M to move". Menu rows: status dot + name + hint or rule text; rejected rows `aria-disabled` with lock icon; current status shown checked and disabled.
- **DS7 Needs -> dialog** (`move/needs.ts`, pure). `to === "abandoned"` -> Abandon (Reason required, optional "Superseded by" id, Danger "Abandon item"). `needs.override` -> Override ("Override the round cap", "Lets <id> enter <stage> round <n+1>.", Reason, Danger "Override"; sends `{kind:"override", reason}`). `needs.confirmDrop` or `needs.reason` -> Move back ("Move <id> back to <status>?", "This drops the current assignment." when `confirmDrop`, Reason when `reason`, Primary "Move to <status>"). `needs.quote` / `needs.prRef` add one field to the Move back layout (DV6). No needs -> direct.
- **DS8 Text tables (`text/`).** `labels.ts` (statuses, flags, types, pips, stages, gates, efforts, verdicts), `rules.ts` (`RuleError`, `Pre`, `PreFailure`, `MoveView` hints), `history.ts` (`Op`, actors, channels), `flags.ts` (`FlagReason` for notices). Each a `switch` ending in `assertNever`. Wording: design strings where they exist (e.g. `assignee-required` on In Progress -> "Needs an assignee. Assign it first, or ask the foreman to start it."; `invalid-transition` -> "Only after <previous status>"); else plain one-liners; fallback for refusal = `Error.message`.
- **DS9 Repo names via shell.** `live.ts` keeps the `system()` result it already fetches for `login` as `LiveState.system: SystemStatus | null`. No extra request (idle budget holds). Repo label = `repos[].name`, else repo id. Both labels come only from `web/src/text/labels.ts` `projectLabel(key, system)` and `repoLabel(id, system)`; filter menus, chips, breadcrumb and Details call them (DV2 seam).
- **DS10 Item live.** `useItem(id)`: read on mount; `subscribe` filtered by `e.id.item === id` and `onResync` -> trailing 300 ms debounce, single flight, pending coalesces. `Applied.itemView` from a command replaces the view at once: item page gestures carry `seed.onApplied = useItem().set`, and `choose()` calls it with `Applied.itemView` on 200 when non-null (board gestures pass no seed and ignore it).
- **DS11 Loading during `starting`.** Shell renders route page while `starting` when `route.loads` is true (new optional `Route` field, set for `board`, `item`, `item-tab`); board shows 01 Loading skeleton ("Loading items"), item shows Skeleton. Top bar stays W1 bare (DV4).
- **DS12 Toast store.** `ui/toast.ts`: `toast(tone, text, ms = 6000)`; `shell/Toasts.tsx` renders the latest one beside existing ones. Error toasts for move failures.
- **DS13 Ages without requests.** `time.ts`: `age(ms, now)` -> `m`/`h`/`d` ("now" under 1 min); `useNow()` one shared 60 s interval, started only while a page with ages is mounted. No request.
- **DS14 Card memo.** `Card` is `memo`ed on a per-entry signature (`JSON.stringify(entry)` computed once per snapshot), overlay status, `now` minute, writable. A live change re-renders one card.
- **DS15 No virtualization.** First page N = 4 cards per column (01 Many items) bounds the default DOM to <= 36 cards; "Show n more" reveals the rest of that column. Since 2026-12-12 N is the stored `cardsPerColumn` (7 by default, so <= 63 cards; see the note under Board page). 300 expanded cards measured within B3/B4. Rejected: virtual lists (breaks find-in-page, focus order, drag hit-tests; more code than the budget allows).
- **DS16 Bundle budget: entry chunk and total (ruling O1).** **Entry chunk** = every JS and CSS file the board route loads on first paint: the files `dist/index.html` references through `<script src>` (incl. `/theme-boot.js`), `<link rel="stylesheet">` and `<link rel="modulepreload">` (Vite emits a modulepreload link for every static dependency of the entry; `vite.config.ts` stays unchanged, `build.modulePreload` default). **Total** = every JS and CSS file in `dist/` (all chunks). Budgets: **entry <= 40 960 B gzip, total <= 57 344 B gzip** (level 9, as today). `web/scripts/check-size.mjs` prints each file with an `entry` or `lazy` marker, then both sums with their budgets, and exits 1 naming each budget passed; it fails too when `index.html` has no module script (entry set unreadable). Everything the board needs (board, filter bar, move core, Move to and dialogs, drag) stays in the entry: the move UI is shared by board drag and the item page. Only the item page (`item/ItemPage.tsx` and what only it imports, incl. `item.css`) goes behind `import()` (DS18). If a task measures over either budget, stop and ask; never raise a budget.
- **DS18 Lazy item route.** `web/src/item/lazy.tsx` (entry chunk; imports nothing from the item page modules) exports `loadItem()` (memoised `import("./ItemPage")`; the memo is cleared when the promise rejects, so the next call fetches again), `prefetchItem()` (DS19), `ItemSkeleton` and `ItemLoadError` (the item page's Loading and "Can't load this item" markup, moved here from `ItemPage.tsx`, which now imports them), and `ItemRoute({ params })`. `ItemRoute` renders `ItemSkeleton` (designed item Loading state, `aria-busy`, visually hidden `h1` = id) while the chunk loads, then the page; on rejection it renders `ItemLoadError` ("Can't load this item" + Retry, the item page's own failure state, DV18), and Retry calls `loadItem()` again. `routes.ts`: `item` page -> `ItemRoute`; `ItemTab` -> `h(ItemRoute, { params })` when `tab === "history"`, else the W1 placeholder; `loads: true` stays (DS11). `routes.ts` no longer imports `item/ItemPage`. Styles the skeleton and error need (`.px-item`, `.px-item--center`, `.px-item__skel`, `.px-item__skelcard`, `.px-panel`) move from `item.css` to `web/src/item/lazy.css`, imported by `lazy.tsx`, so they ship in the entry. CSP stays `default-src 'self'`: Vite chunks and the `<link>` elements its preload helper adds are same-origin.
- **DS19 Item chunk prefetch.** `prefetchItem()` starts `loadItem()` at most once per session (first trigger wins; a failed prefetch is swallowed and leaves the memo clear, so navigation still fetches and shows DS18 states). Triggers: `Card` `onPointerEnter` and `onFocus` (module-level handlers, no re-render, no effect on the DS14 memo); `BoardPage` after its first `pernix:board-paint`: `requestIdleCallback(prefetchItem, { timeout: 2000 })`, fallback `setTimeout(prefetchItem, 2000)` where `requestIdleCallback` is missing, cancelled on unmount. Cost: one fetch of the item chunk (JS + its CSS, the `lazy` part of B1 total) per session, never before the board's first paint, never under `/api/*` (B8 unaffected). Budget B9.
- **DS20 Sealed banner tone.** `ui/Banner` gains tone `sealed` (wash `--surface-inset`, ink `--ink-2`, icon `seal`) and, at `size="mobile"`, renders `action` under the text, both per `design/build/sheets_c.py` 08.1. The item `Notice` uses `Banner` for every tone; local banner styles leave `item.css` and `Notice.tsx`. `shell/OfflineBanner.tsx` passes its Retry `action` on desktop only, keeping the W1 design 00 mobile frame (no Retry).

## Components and Interfaces

### Files

| Path | Purpose |
|---|---|
| `web/src/routes.ts` | `board` -> `BoardPage`; `item` -> `ItemRoute`; `item-tab` -> `ItemRoute` when `tab === "history"`, else W1 placeholder; `loads: true` on these three (DS11); no static import of `item/ItemPage` (DS18) |
| `web/src/item/lazy.tsx`, `web/src/item/lazy.css` | DS18 `loadItem`, `ItemRoute`, `ItemSkeleton`, `ItemLoadError`; DS19 `prefetchItem` (entry chunk) |
| `web/scripts/check-size.mjs`, `check-size.test.mjs` | DS16 entry and total (B1) |
| `web/src/ui/Banner.tsx`, `web/src/ui/ui.css`, `web/src/shell/OfflineBanner.tsx` | DS20 |
| `web/src/shell/Shell.tsx` | DS11 (`starting` + `route.loads` renders page) |
| `web/src/shell/Toasts.tsx`, `web/src/ui/toast.ts` | DS12 |
| `web/src/live.ts` | `LiveState.system` (DS9); `LiveState.boardSeq` + `boardReads()` (DS3) |
| `web/src/time.ts` | DS13 |
| `web/src/board/BoardPage.tsx` | composes bar, rail, columns or switcher; states (loading, empty, no match, offline dim) |
| `web/src/board/filters.ts` | `Filters`, `applyFilters`, `projectsOf`, `reposOf(projects)`, `load()`/`save()` (DS1, R3) |
| `web/src/board/order.ts` | `columns(entries, prev) -> Map<Status, string[]>` (DS4) |
| `web/src/board/FilterBar.tsx`, `FilterMenu.tsx`, `FilterSheet.tsx` | 02 desktop popovers, mobile sheets |
| `web/src/board/Rail.tsx`, `Column.tsx`, `Card.tsx`, `StatusSwitcher.tsx` | 01, 04.1, 04.2 |
| `web/src/board/drag.ts` | DS5; `Card.tsx` and `BoardPage.tsx` call `prefetchItem` (DS19) |
| `web/src/board/board.css` | layout, scrollers, drag states |
| `web/src/move/flow.ts` | `targetsOf`, `loadTargets`, `beginMove(id, from, seed?)`, `choose` (sequence above; DS2 seed, DS10 `onApplied`) |
| `web/src/move/optimistic.ts` | DS3 |
| `web/src/move/needs.ts` | DS7 pure mapping |
| `web/src/move/MoveTo.tsx` | Menu (desktop) / BottomSheet (mobile) list of targets |
| `web/src/move/dialogs.tsx` | Abandon, MoveBack, Override, FailedPrecondition (09) on `Overlay` |
| `web/src/item/ItemPage.tsx`, `useItem.ts` | page (lazy chunk, DS18; `pernix:item-paint` mark, B9), DS10 |
| `web/src/item/Header.tsx`, `Notice.tsx`, `Overview.tsx`, `StageCard.tsx`, `Dependencies.tsx`, `Details.tsx`, `HistoryList.tsx`, `item.css` | 03 parts |
| `web/src/item/pr.ts` | `prView(view)`: PR checks rows, PR URL, run URL (DV11 seam) |
| `web/src/item/seal.ts` | `sealView(view)`: tampered notice text, file list, Show changes, Restore action (DV12 seam) |
| `web/src/item/lww.ts` | `lwwNotice(view)`: when the two-machine notice shows and its text (DV15 seam) |
| `web/src/text/labels.ts`, `rules.ts`, `history.ts`, `flags.ts`, `never.ts` | DS8; `labels.ts` also `projectLabel`, `repoLabel` (DS9, DV2 seam) |
| `web/src/ui/StatusChip.tsx`, `FlagChip.tsx`, `DocPips.tsx`, `TypeChip.tsx`, `Assignee.tsx`, `Tabs.tsx`, `Breadcrumb.tsx`, `Checkbox.tsx`, `TextField.tsx`, `Textarea.tsx`, `Popover.tsx` | design-system atoms 02.2, 02.4, 03.1, 03.2, 05.2 not in W1 |
| `web/src/ui/Avatar.tsx` | gains agent logo / letter tile variants (03.2, K26) |
| `web/src/ui/icons.ts` | adds `chevron-down`, `chevron-right`, `search`, `filter`, `lock`, `seal`, `history`, `arrow-right` from `sheets_a.py` |
| `web/src/ui/tokens.css` | adds `--agent-claude|opencode|antigravity|codex` from `core.py` `AGENT` |
| `web/public/agents/claude.png`, `opencode.svg`, `antigravity.png` | copied from `design/assets/agents/` |
| `web/e2e/fake/server.ts`, `fixtures.ts` | DS17 test channel |
| `web/e2e/*.spec.ts` | below |

### Key interfaces

```ts
// board/filters.ts
export type Filters = { projects: string[]; repos: string[]; mine: boolean;
  types: ItemType[]; flags: FlagKind[]; text: string };
export const EMPTY: Filters;
export function applyFilters(es: BoardEntry[], f: Filters): BoardEntry[];  // AND across, OR within
export function matchesText(e: BoardEntry, text: string): boolean;        // id + title, case-insensitive; only caller applyFilters (DV3 seam)
export function reposOf(es: BoardEntry[], projects: string[]): string[];   // all repos when projects empty
export function prune(f: Filters, es: BoardEntry[]): Filters;              // drops values no longer present, repos of unchosen projects
export function load(): Filters; export function save(f: Filters): void;    // localStorage "pernix.board.filters" {v:1,...}, try/catch
export function active(f: Filters): number;                                // applied dimensions (mobile badge, No match text)

// move/flow.ts
export type Target = { to: Status; kind: "allowed"; needs: Needs; hint: string }
  | { to: Status; kind: "rejected"; text: string };
export type Gesture = { id: string; from: Status; targets: Target[] | null /* null = loading */; close(): void };
export function targetsOf(item: ItemView): Target[];                       // only reader of moves (DS2 seam); unreachable dropped
export function loadTargets(id: string, from: Status): Promise<{ item: ItemView; targets: Target[] } | null>; // GET + targetsOf; null = read failed
export type Seed = { item: ItemView; onApplied(v: ItemView): void };        // item page: no GET, no own subscription (DS2, DS10)
export function beginMove(id: string, from: Status, seed?: Seed): Gesture;  // no seed: loadTargets + re-read on ev for id
export function choose(g: Gesture, to: Status, input?: MoveInput): Promise<{ failed: PreconditionReport } | undefined>; // DS7 dialog, DS3 overlay, command, rollback; 200 -> seed.onApplied(Applied.itemView) when non-null

// item/lazy.tsx (entry chunk, DS18, DS19)
export function loadItem(): Promise<typeof import("./ItemPage")>;          // memoised; memo cleared on rejection
export function prefetchItem(): void;                                       // once per session, errors swallowed
export function ItemRoute(p: { params: Params }): JSX.Element;              // ItemSkeleton -> ItemPage | ItemLoadError + Retry

// move/needs.ts
export type DialogKind = "none" | "abandon" | "override" | "move-back";
export function dialogFor(to: Status, n: Needs): DialogKind;
export function commandFor(to: Status, n: Needs, input: { reason?: string; supersededBy?: string; quote?: string; pr?: number }): CommandKind;

// item/pr.ts, item/seal.ts, item/lww.ts (API gap seams; pure, unit-tested)
export type PrView = { checks: { name: string; result: "PASS" | "FAIL" | "Running"; age: Millis | null }[]; prUrl: string | null; runUrl: string | null };
export function prView(v: ItemView): PrView | null;        // today: one CI row, both URLs null
export type SealView = { title: string; body: string; files: string[]; showChanges: string | null; restore: boolean };
export function sealView(v: ItemView): SealView | null;    // today: files [], showChanges null, restore false
export function lwwNotice(v: ItemView): { title: string; body: string } | null;

// item/useItem.ts
export function useItem(id: string): { view: ItemView | null; fail: Fail | null; loading: boolean; retry(): void; set(v: ItemView): void };
```

### Board page (01)
- Desktop: filter bar row; Columns rail (status dot, name, count; `IntersectionObserver` marks in-view; click -> `scrollIntoView({inline:"start"})`; prev/next by one column; "Shift + scroll moves sideways"); board scroller `overflow-x: auto`, columns 272 px with own `overflow-y`. Column header: dot, upper-case name, total count. Column body `<ol aria-label="<Status>, <n> items">`.
- First page N = 4; "Show <n> more" (Ghost) reveals all for that column until filter change or remount.
  - **Note, 2026-12-12.** The human asked on 2026-12-12: "Only 4 items are shown per column by default. Make it 7 by default and make it configurable by setting where the rest of the settings live." N is now the stored `cardsPerColumn` (Settings "Cards per column", `GET`/`PUT /api/settings/cards-per-column`, 1 to 99), 7 when unset or damaged. An open board takes a change without a reload (the daemon sends `resync`). A column the human expanded stays expanded when the value changes, and after Back.
- Empty column, no filter: Empty state Column "No items" / "Nothing in <Status>." Filtered: blank.
- Board empty (zero entries): Empty state Page "Empty" frame text + Primary "New item" -> `/items/new`.
- No match: Empty state "No items match", "<k> filters hide all <n> items." (or "hide <h> of <n> items"), Secondary "Clear filters".
- Offline with data (`conn` offline/reconnecting/session-ended): `.px-board--dim`, drag and Move to off; shell banner/dialog already shown.
- Mobile: Search + Filters (badge = `active(f)`), status switcher (prev, dot+name+count+chevron opens status `Menu`/sheet, next), one column of cards, tab bar (shell). Initial status = entry with max `statusSince` among filtered entries; kept until user switches.

### Card (04.1)
`<a href="/items/<id>" class="px-card">`: row 1 id (`mono-12`) + seal icon when Done/Abandoned with `seal === "match"` + type chip; title (`label-15-strong`, 2-line clamp); flags row (`FlagChip`, order of `FlagKind`, age); bottom row `Assignee` compact + `DocPips` (Spec). Accessible name "<id>, <title>, <Status>, <flags…>". `error !== null`: id + "Can't read this item" + error text (mono), not draggable (DV5). Not writable (`entry.writable` false, terminal status, or shell not writable): no drag cursor, `m` opens nothing.

### Assignee and Avatar (03.2, K26)
`agent` with logo (`claude`, `opencode`, `antigravity` -> `/agents/*`) -> logo + model. Other agents -> letter tile (`--agent-codex` for codex, neutral for others) + "<agent> · <model>". `human` -> Human avatar + "You". `none` -> dashed avatar + "Unassigned".

### Filter bar (02)
Desktop chips open `Popover` (anchored, Clear + Done, filter field for Project/Repo, `Checkbox` rows with counts). Live apply; Done/Escape close; focus returns to chip. `/` focuses Search when focus is not in a text field. Count right: "<n> items" or "<m> of <n> items", "Clear filters" link when `active(f) > 0`. Mobile: `FilterSheet` (BottomSheet) with rows Project, Repo, Type, Flag, Mine; Project/Repo/Flag replace it with a select sheet (Done returns); applied chips under Search with per-chip clear. `save()` on every change; `prune()` on every snapshot.

### Item page (03)
- Header: breadcrumb (desktop; Board > project link `/project?p=<key>` > id), type chip, id, status chip, pips (Spec), flags, `h1` title. Actions: Draft + `planned` allowed -> Primary "Move to Planned" (direct flow, DS7 still applies); other non-terminal -> Secondary "Move to…"; terminal -> none. Mobile: actions under title full width ("Move to…" Touch), header More (HeaderSlot) opens Move to sheet.
- Notice (one, R5.3 order; always `ui/Banner`, DS20): Tampered (Error, from `sealView`: "Tampered after sealing", "This item's files no longer match its seal.") > Needs attention (Error, reason text from `flags.ts`) or Paused (Warning, "Paused", last pushed SHA from the open assignment's `pause`) > Edited on two machines (Info, from `lwwNotice`: "Edited on two machines", "The newer change won. The other value is in History.", "View history") > status banner: PR red CI (Warning, "CI failed", cause text; "Open run" only when `prView().runUrl`), PR merged (Success, "Merged", "PR #<n> merged. Cleanup is running."), Done (Sealed, "Done · sealed <date>", "This item is read-only. Start a follow-up item to continue.", "New follow-up" -> `/items/new`), Abandoned (Sealed, "Abandoned by <actor> · <date>", quoted reason, "Open <id>" when `outcome.superseded`).
- Tabs (desktop): Overview, History (`/items/:id/history`). Mobile: no tab row; History list at end of Overview (DV7a).
- Overview: description card (`dangerouslySetInnerHTML={{__html: descriptionHtml}}` in `.px-md`; markdown styles from 06.3); StageCard (In Progress: "Implementation", Last push `<head 7>` · age of latest `push` op, Next stage text from `skips` and agent; PR: "Pull request #<n>", rows from `prView().checks` (today one CI row: PASS/FAIL/Running chip + age of `ciAt`), Conflict when true, Merged `<sha>`, Cleanup done/running; Header "Open PR" only when `prView().prUrl`); Dependencies ("Gate point decides what waits"; row: id link, title + status chip from board snapshot (id only when absent), "until <gate>", lock when a `blocked` flag with `dependency.target === target`, check when target Done); Recent history (3 newest, "All in History" -> tab; mobile: full History at end); Details panel (Assignee, Agent and model "<agent> · <model> · effort <e>", Project, Repo name, Branch mono, Skips or "None", Created "by <actor> · <date>"); Approvals panel (Spec): Auto Approve chips and Auto Merge state, read-only (DV9).
- History: `<ol>` of `history.slice().reverse()` (D4); row: time (`HH:MM` today, else `D Mon`), op text (`history.ts`), actor line.
- Not found (`api` `not-found` or 404): Empty state "Item not found", "There is no item <id> on this board.", Secondary "Go to board" (DV14). Other failure while connected: `ErrorPage`-styled card "Can't load this item", Retry. Loading: Skeleton header + cards. `ItemSkeleton` and `ItemLoadError` are shared with the lazy route (DS18): the same Loading shows while the chunk loads and then while the item reads; the same error shows when the chunk fails (DV18).
- Header actions: the Draft "Move to Planned" check uses `targetsOf(view)`; Move to… and the mobile More sheet use `beginMove(id, status, { item: view, onApplied: set })` (DS2, DS10).
- Perf mark `pernix:item-paint`: first render with a non-null `view`, `requestAnimationFrame` -> `setTimeout 0` after the layout effect (B9).

### `e2e/fake` additions (DS17)
`setItem(v: ItemView)` (served by `GET /api/items/:id`, default `fx.item(id)` as today); `onCommand(fn: (id, body) => {status: number; body: unknown})` (default 200 `fx.applied(id)` with `itemView`); `hold(pathPrefix): () => void` keeps matching requests pending until the returned release runs (in-flight states); fixtures `boardOf(n, seed)` (deterministic entries across statuses, flags, types, assignees, projects, repos; `satisfies Board`), `itemOf(entry, opts)` (`moves` per scenario, `satisfies ItemView`), `ruleError(rule)`.

## Data Models

No new wire model. Local: `Filters` (above; persisted `{"v":1,...}` under `pernix.board.filters`), overlay map (DS3), slot map (DS4), `Gesture`/`Target` (flow), `DialogKind`. `LiveState` gains `system: SystemStatus | null` and `boardSeq: number` (number of the read that produced `board`); `live.boardReads(): number` returns reads started so far. `Route` gains optional `loads?: boolean`.

## Budgets (K18, R9)

Machine for local figures: dev Mac, desktop project, built `dist/`, fake server. Median of 5 runs. Local figure recorded in journal as record-only amendment; CI ceiling = 6x (W1 pattern). Marks: `pernix:board-data` (first `BoardPage` render with a non-empty snapshot), `pernix:board-paint` (`requestAnimationFrame` -> `setTimeout 0` after the layout effect), `pernix:board-update` measure (snapshot change -> layout effect), `pernix:item-paint` (first `ItemPage` render with a view, `requestAnimationFrame` -> `setTimeout 0` after the layout effect), `pernix:item-click` (set by the test in a capture-phase `click` listener on the card, test-only).

| Id | Budget | Local target | CI assert | Test |
|---|---|---|---|---|
| B1 | Bundle gzip, level 9 (`check-size.mjs`, DS16): entry chunk (board first paint, incl. `theme-boot.js`) and total (all chunks) | entry <= 40 960 B; total <= 57 344 B | same | build |
| B2 | 300 entries, default view (N = 7): data -> paint | <= 50 ms | <= 300 ms | `perf.spec.ts` |
| B3 | 300 entries, every column expanded: data -> paint | <= 150 ms | <= 900 ms | `perf.spec.ts` |
| B4 | Expanded board: scroll sideways full width in 10 steps and each column top->bottom in 10 steps, one rAF per step | 0 long tasks (> 50 ms) | 0 | `PerformanceObserver({type:"longtask", buffered:true})` |
| B5 | Expanded board: drag across all 9 columns in 30 pointer moves (moves loaded) | 0 long tasks | 0 | same |
| B6 | Expanded board: one `ev` + snapshot changing one entry -> commit | <= 8 ms | <= 50 ms | `perf.spec.ts` |
| B7 | D1 item read for a 50-event item, request -> targets shown | <= 30 ms | <= 180 ms | `perf.spec.ts` |
| B8 | Idle on `/board` and `/items/:id`, 120 s | 0 `/api/*` requests; exactly 1 item-chunk fetch per session (DS19) | same | extend `budget.spec.ts` |
| B9 | Warm cache (item chunk already fetched by DS19 prefetch): card click -> item `h1` painted, `pernix:item-click` -> `pernix:item-paint`, incl. the item read from the fake server; no chunk request after the click | <= 100 ms | <= 600 ms | `perf.spec.ts` |

## Error Handling

| Scenario | Handling | User impact |
|---|---|---|
| Moves read fails (drag/menu) | gesture ends | card returns; Error toast "Couldn't check where <id> can move. Nothing changed." |
| Drop on rejected / unreachable / same column | no request | card returns; rejected column shows rule text while hovered |
| Command `rule` `preconditions` | rollback | Failed precondition dialog: every `checked` Pre, pass (check) or fail (x, negative ink), "Got it" |
| Command other `rule` | rollback | Error toast with `rules.ts` text (fallback `Error.message`) |
| Command network / offline / 5xx / non-rule error | rollback | Error toast "Couldn't move <id>. Nothing changed." |
| Command 401 | shell session ended; rollback | Session ended dialog |
| Connection drops mid-gesture | gesture cancelled when `writable` turns false | card returns; shell toast/banner |
| Snapshot contradicts success | overlay dropped at first snapshot whose read started after the 200 arrived (`boardSeq > after`, DS3); no clock compared | card shows daemon's status from that snapshot on; device clock skew has no effect |
| Item read 404 / `not-found` | page state | "Item not found" |
| Item read other failure | page state | "Can't load this item" + Retry |
| Item chunk fails to load (offline, daemon gone, network) | `ItemRoute` error state; memo cleared (DS18) | "Can't load this item" + Retry; Retry fetches the chunk again |
| Item chunk prefetch fails | swallowed, memo cleared (DS19) | none; the next navigation fetches and shows DS18 states |
| `localStorage` throws / corrupt filters | `EMPTY` | default filters |
| Unknown flag/rule variant at runtime (older bundle, newer daemon) | `assertNever` returns generic text, logs nothing | plain text "Not allowed" / flag name; no crash |
| Subscriber throws | must not (shell R6.7); `useItem` wraps in try | none |

## Testing Strategy

### Unit Testing (Vitest, node env)
- `board/filters.test.ts`: AND/OR combination, mine (human or waiting-human), text on id+title, repo narrowing and pruning, persistence round trip, throwing storage, `active()`.
- `board/order.test.ts`: sort key, slot keeping on field change, re-sort on enter/leave, filter change resets.
- `move/needs.test.ts`: every `Needs` combination x target -> dialog and command body.
- `move/optimistic.test.ts`: overlay apply; rollback on rule/network; kept while `after` is null; snapshot from a read started before the response (`boardSeq <= after`) keeps it; first snapshot with `boardSeq > after` removes it, whatever `Board.at` holds (fake skewed daemon times both ahead and behind). `live.test.ts` extended: `boardSeq` = number of the read that started, not the one that finished last, with overlapping reads.
- `move/flow.test.ts` (fake client + subscribe): read once, re-read on ev, drop waits, failure paths, one idempotency key per action reused on retry; seeded gesture sends no GET and does not subscribe; `onApplied` receives `Applied.itemView` on 200 and is not called when it is null.
- `scripts/check-size.test.mjs`: entry set from a fixture `index.html` (`<script src>` incl. `theme-boot.js`, `<link rel="stylesheet">`, `<link rel="modulepreload">`), lazy files excluded from entry and included in total, both sums printed with both budgets, exit 1 naming the entry budget, exit 1 naming the total budget, exit 1 when `index.html` has no module script.
- `router.test.ts`: `item` and `item-tab` (history) pages are `ItemRoute`; other tabs the placeholder; `routes.ts` source has no static import of `item/ItemPage`.
- `ui/ui.test.tsx`: Banner `sealed` tone classes and icon; mobile size renders `action` under the text.
- `text/*.test.ts`: every variant list (literal arrays typed `satisfies readonly X[]` so a missing variant fails `tsc`) maps to non-empty text; design strings exact for those the designs show.
- Seams (`item/pr.test.ts`, `item/seal.test.ts`, `item/lww.test.ts`, `text/labels.test.ts`, `matchesText` and `loadTargets` cases above): today's output per gap; `seams.test.ts` scans non-test `src/**` files and fails if `ciAt`, `"mismatch"`, `lww` op matching, `.moves` or `repos` name lookup appear outside their seam file (pages and cards consume the seam only).
- `time.test.ts`: age format edges (59 s, 60 s, 59 m, 24 h).
- `item/*.test.tsx` (`preact-render-to-string`): notice precedence, header actions per status, history reversed and not re-sorted (equal `at`), dependency lock/check, Details values, StageCard per status.
- `board/*.test.tsx`: Card variants (agent logo, letter tile, human, none, flags order, pips, error entry, seal icon), Column states.
- Existing `drift.test.ts` extended: `--agent-*` vs `core.py` `AGENT`; new icon paths vs `sheets_a.py`.

### End-to-End Testing (Playwright, headless Chromium, `scripts/e2e.mjs`)
Both projects unless noted; every test fails on console error or CSP violation (W1 fixture).
- `board.spec.ts`: Normal, Many items (Show n more), Empty, Loading (`hold("/api/board")` before first read), Filtered, dark theme, rail scroll + in-view marks, mobile switcher initial status, no horizontal page scroll at 1440/393/320; entry only: no item-chunk request (`/assets/ItemPage-*.js`) before `pernix:board-paint`, then exactly one after it from the idle prefetch.
- `filters.spec.ts`: each dimension, combinations, Project -> Repo narrowing, No match + Clear, persistence across reload, `/` focus (desktop), mobile filter sheet, select sheet swap, chips clear.
- `drag.spec.ts` (desktop): allowed accent + hint; rejected text under pointer; in-flight neutral columns (`hold` item read) then drop resolves; drop rejected returns with no request; optimistic move then `Applied`; refusal `preconditions` -> Failed precondition dialog + rollback; other rule -> toast; network failure (`onCommand` destroys socket) -> rollback; Abandon dialog (reason missing disables, then sends reason + supersededBy); Move back confirm; Override; Escape cancels drag; not draggable when offline / not writable / Done.
- `move-keyboard.spec.ts` (desktop): Tab to card, `m` opens menu, arrow + Enter choose, locked rows skip, focus return; live-region announcement.
- `move-mobile.spec.ts` (mobile): long-press opens sheet (Drag rejected frame rows), item More opens sheet, dialogs as sheets.
- `item.spec.ts`: each W2 03 state from fixtures (Draft, Planned blocked, In Progress, PR CI running, CI failed, merged, Done sealed, Abandoned, Tampered, Edited on two machines, dark), description HTML inserted as returned, History tab order, mobile History at end, not found, error + Retry, Loading; lazy route: direct load of `/items/:id` with the item chunk held (`page.route` delays `/assets/ItemPage-*.js`) shows the item Skeleton, then the page; chunk aborted (offline) shows "Can't load this item" + Retry, unblocked Retry renders the page; card `pointerenter` and card focus each start the chunk fetch (fresh context each), once per session.
- `live.spec.ts`: `emit` + new board moves a card; field change keeps slot; item page re-reads on its event only; resync re-reads; event during drag re-reads moves.
- `states.spec.ts`: offline with data dims + no drag; session ended read-only; reconnecting rolls back a failing in-flight move.
- `perf.spec.ts` (desktop): B2-B7, B9. `budget.spec.ts` extended for B8.

### CI
Web job steps unchanged (`pnpm install --frozen-lockfile`, `pnpm run typecheck`, `lint`, `test`, `build`, `e2e:install`, `e2e`). Evidence: local Mac run of every step, recorded in journal (GitHub macOS legs refused for billing).

## Dependencies

No new runtime or dev dependency (`preact` only at runtime). Copied static assets: 3 agent logos into `web/public/agents/` (not counted by B1, which sums JS + CSS). `web/tsconfig.json` `include` is, in full: `src`, `e2e`, `scripts`, `vite.config.ts`, `playwright.config.ts` (unchanged here; closes the web-shell design.md Dependencies gap, which listed `e2e` and `playwright.config.ts` but omitted `scripts`). pnpm only; `check-pm.test.mjs` stays green.

## Carry-overs (R11)

- Journal record-only note: `docs/specs/2026-11-17-platform-skeleton/` (requirements, design, tasks; `approved`, frozen) read npm as pnpm with web-shell AM9 mapping (`npm ci` -> `pnpm install --frozen-lockfile`, `npm install` -> `pnpm install`, `npm run <x>` -> `pnpm run <x>`, `npm test` -> `pnpm test`, `npx <x>` -> `pnpm exec <x>`, `web/package-lock.json` -> `web/pnpm-lock.yaml`, `cache: npm` -> `cache: pnpm`); files unchanged.
- tsconfig `include` gap: closed by "Dependencies" above, plus a journal record-only note against web-shell design.md.

## Deviations from designs

### Settled

- **DV1** Column header More (…) omitted: notes give it no behaviour.
- **DV4** Board Loading under W1 bare top bar: session state is unknown until the stream opens.
- **DV5** Unreadable entry card ("Can't read this item" + error): no frame.
- **DV6** `quote` / `prRef` inputs use Move back layout with one field: no frame.
- **DV14** Item not found and item load error states: no frame.
- **DV16** Card order `statusSince` ascending, then id: designs silent.
- **DV17** Mobile Move to allowed-row hints derived from `needs` ("Asks for a reason", "Asks to confirm", "Reopens scope" for Draft).
- **DV18** Item chunk load failure reuses the DV14 item error state ("Can't load this item" + Retry): no frame.

### Deferred to W3/W4

- **DV7a** Item tabs Docs, Threads, Reports not rendered; mobile tab row hidden while Overview is the only mobile tab (owner: W3 threads-docs-ui).
- **DV7b** Item tab Assignments not rendered (owner: W4).
- **DV8** Assignee liveness omitted (owner: W4).
- **DV9** Approvals panel (Auto Approve, Auto Merge) read-only (owner: W3 threads-docs-ui).
- **DV10a** Attachments card and Specifying / Code Review / QA stage cards omitted (owner: W3 threads-docs-ui).
- **DV10b** "Tasks n of m" on the Implementation card omitted (owner: W4).
- **DV13a** Header actions Review <doc> and Approve merge not rendered (owner: W3 threads-docs-ui).
- **DV13b** Header Start not rendered; Planned shows "Move to…" until Start exists (owner: W4).
- **DV13c** Header Edit not rendered (owner: screen 07 create-edit web spec after W2, foreman ruling Q1).
- **DV13d** Desktop header More (…) omitted; it holds assignment actions (Request restart, Drop assignment, screen 08) (owner: W4). Restore sealed version: see DV12.

### Waiting on API

Each gap's UI change lands in one file and symbol; no other code derives that data.

- **DV2** Project shown as its Orca project key: API carries no project display name. API gap; fix lands in `web/src/text/labels.ts` `projectLabel`.
- **DV3** Text filter matches id and title only: `BoardEntry` has no description. API gap; fix lands in `web/src/board/filters.ts` `matchesText`.
- **DV11** PR card shows one CI row (API has CI state, not per-job checks); Open PR and Open run omitted (no PR or run URL in API). API gap; fix lands in `web/src/item/pr.ts` `prView`.
- **DV12** Tampered notice without file list, Show changes, Restore sealed version: no route (plan backlog "reseal has no route"). API gap; fix lands in `web/src/item/seal.ts` `sealView`.
- **DV15** Edited on two machines shows while the newest `lww` event is newer than the newest `status` event; text omits machine name and field (`LwwLoss` has neither). API gap; fix lands in `web/src/item/lww.ts` `lwwNotice`.
- **D1 / DS2** Allowed moves read per gesture: `BoardEntry` has no `moves`. API gap; fix lands in `web/src/move/flow.ts` `loadTargets`.

## Risks

- **RK1** Entry chunk over 40 960 B or total over 57 344 B -> stop and ask (B1 ruling O1). Estimate after task 10: entry ~39-40.5 KiB (30 184 B board + 6 542 B move UI + drag + `lazy.tsx`), total ~47 KiB; entry headroom is about 1 KiB. Mitigation: no dependency, shared atoms, `check-size.mjs` prints both numbers on every build. Fallback to put in the ask if entry passes: the four dialogs (`move/dialogs.tsx`) behind `import()`, loaded at drop/choose time.
- **RK6** A failed dynamic `import()` may stay cached in the browser's module map, so Retry would fail again after the network returns. The `item.spec.ts` abort-then-Retry test detects it; if it fails for that reason, Retry falls back to `location.reload()` (the URL holds all page state), recorded as a one-line amendment.
- **RK2** P7 regenerates `web/src/api` with new variants mid-flight -> `tsc` fails in `text/`; extend tables, rebase. Never edit types.
- **RK3** D1 read latency on large items (many threads) -> B7 bounds it; backlog `BoardEntry` carries `moves`.
- **RK4** Pointer drag on `<a>` (text selection, click after drag, touch emulation in mobile project) -> `user-select: none` during drag, click suppression, tests in both projects.
- **RK5** Optimistic overlay vs fast second move on same card -> second gesture reads fresh `moves`; overlay map keyed by id, newest wins.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-22-web-shell/` (shell contract), `docs/specs/2026-11-21-engine-api/` (wire types, command route), `docs/specs/2026-11-17-model-rules/` (T1-T18, `moves`, `Needs`), `docs/specs/2026-11-17-platform-skeleton/` (carry-over note)
- Designs: `design/INDEX.md` 01, 02, 03, 09; `design/screens/board/build/*.py`; `design/screens/item/build/p3_detail.py`, `shell.py`, `kit.py`; `design/build/core.py`, `sheets_a.py`, `sheets_b.py`, `sheets_c.py`; `design/assets/agents/`
- Research: claude-marketplace `.orca-spec-foreman/pernix/proposal.md` §1.1, §1.2, §3, §4
