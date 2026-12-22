---
status: approved
createdAt: 2026-12-22T20:48:32Z
updatedAt: 2026-12-22T20:50:22Z
approvedAt: 2026-12-22T20:53:28Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Board: open an item in a large dialog over the board

**Spec ID:** 2026-12-22-board-item-dialog
**Requirements:** [requirements.md](./requirements.md)

## Overview

Dialog state lives only in board address: `/board?<board query>&item=<id>[&tab=<tab>][&doc|thread|report=…]`. `BoardPage` reads `item`, renders `Overlay size="lg"` with `ItemRoute` inside. No new route, no copied item UI.

One router hook does all link work: while on `/board`, `navigate` maps item paths to board dialog addresses before writing history.

- `/items/<id>` with no dialog open (card plain click, Enter) -> push `…&item=<id>` (D1).
- `/items/<open id>[/<tab>][?doc|thread|report=]` with dialog open (tabs, header actions, attachment thread link, Docs/Threads/Reports own redirects) -> replace (D2).
- Anything else (edit, attachments, other item, project, System) -> unmapped, normal push (D4).

Mapped navigations run "in place": no `scrollTo(0,0)`, no route focus. Board stays mounted (same route component), so column scroll, "Show N more", filters, window scroll survive by staying alive, not by restore.

Card markup unchanged: `href` stays `/items/<id>`, `Link` already leaves modifier and middle clicks to browser (F2), drag already blocks click (`blockClick`, `web/src/board/drag.ts:192-205`), copy button already outside link (F1). So R1.3-R1.6 need no card change.

```mermaid
sequenceDiagram
  participant C as Card Link
  participant R as router.navigate
  participant Q as query.dialogHref
  participant B as BoardPage
  participant D as Overlay lg + ItemRoute
  C->>R: plain click /items/X
  R->>R: guard(to) (unchanged)
  R->>Q: on /board: map /items/X
  Q-->>R: /board?…&item=X, push
  R->>R: pushState, no scroll, no focus
  R->>B: url store -> render
  B->>D: item=X -> mount dialog, focus item h1
  D->>R: tab link /items/X/threads?thread=t
  R->>Q: map (dialog open, same id)
  Q-->>R: /board?…&item=X&tab=threads&thread=t, replace
  Note over D: Close / Escape / scrim
  D->>B: close()
  B->>R: history.state.px ? history.back() : navigate(board, replace, inPlace)
  R->>R: popstate -> guard (Discard if dirty) -> sync
  B->>B: item gone -> unmount dialog, focus card link or board h1
```

## Code reuse

- **`navigate`, `Link`, guard, `useRouteEffects`** (`web/src/router.ts:70-105`, `:173-200`, `:209-223`): extended with in-place option and dialog mapping. Guard keeps working: it is asked with original item path, so Threads `stay` (`web/src/threads/ThreadsTab.tsx:50`) still lets thread switches pass. Close goes through history, so popstate guard opens "Discard changes?" for free (R5.4).
- **`ItemRoute` / `ItemSkeleton` / `prefetchItem`** (`web/src/item/lazy.tsx:27-32`): rendered in dialog as is. Skeleton shows at once while chunk loads (R1.7). Card hover/focus already prefetches item chunk (`web/src/board/drag.ts:42-43`).
- **`ItemPage`** (`web/src/item/ItemPage.tsx:51-233`): unchanged. Reads `params.tab`, phone/desktop layout by `useMobile`, not-found and load error states (R2.1, R2.7, R7.2).
- **Docs/Threads/Reports tabs** (`web/src/docs/DocsTab.tsx:17-25`, `web/src/threads/ThreadsTab.tsx:23-32`, `web/src/reports/ReportsTab.tsx:72-86`): unchanged. They read `doc|thread|report` from `useRoute().url` query, which board address carries. Their `navigate(base…, {replace})` gets mapped.
- **`Overlay` / `Dialog` / `BottomSheet` / `useModal`** (`web/src/ui/Overlay.tsx:5-11`, `web/src/ui/Dialog.tsx:38-139`, `web/src/ui/BottomSheet.tsx`): `size="lg"` (desktop `min(960px,100%)` x `min(100%,90vh)`, body scrolls; phone `BottomSheet full`). 960 px fits item two columns (main 400 + side 300 + gaps + paddings ~ 830 px). Inert, Tab trap, topmost-only Escape, `closeOnOutside`, `heading` + `aria-label` all reused (R5.1, R7.1-R7.3, R7.5, R7.7).
- **`Copyable`** (`web/src/ui/Copyable.tsx:4`): wraps id link in dialog head (R3.3).
- **board query** (`web/src/board/query.ts`): `decode` already ignores unknown keys. Gains dialog helpers.
- **Image view, confirm, menus** (F9, `web/src/item/ConfirmDialog.tsx`): already stack over any `useModal` dialog and return focus to opener (R7.7). No change.

Entry graph check (static walk from `web/src/main.tsx`): `router.ts`, `board/BoardPage.tsx`, `board/query.ts`, `item/lazy.tsx`, `ui/Overlay.tsx`, `ui/Dialog.tsx`, `ui/BottomSheet.tsx`, `ui/Copyable.tsx`, `pages/lazy.tsx` are all already entry modules. Design adds import edges only between them: no new entry module, no new preload path. `item/Header.tsx` stays in item chunk. Entry grows by new code only (estimate under 1 KB gzip, not measured). Worker runs `web/scripts/check-size.mjs`. Beyond slack in `web/scripts/size-limits.mjs`: ask coordinator with numbers.

## Components and interfaces

### `board/query.ts` (entry, existing)

- **Purpose:** split board query from dialog params, map item paths to dialog addresses.
- **Interfaces:**
  - `DIALOG_KEYS = ["item", "tab", "doc", "thread", "report"]`.
  - `splitDialog(search: string): { board: string; item: string | null; tab: string | null; dialog: string }`. `board` = search minus `DIALOG_KEYS`, key order kept. `dialog` = dialog params as query string. `item` valid only if `PARAM.id`-shaped (`/^it_[0-9a-f]{10}$/`), `tab` only if in `docs|threads|reports|history|assignments`, else `null`.
  - `dialogHref(to: string, search: string): { href: string; replace: boolean } | null`. `to` path must match `/^\/items\/(it_[0-9a-f]{10})(?:\/(docs|threads|reports|history|assignments))?$/`.
    - no `item` in `search`, no tab in `to` -> `{ href: /board?<board>&item=<id>, replace: false }`.
    - `item` in `search` === id -> `{ href: /board?<board>&item=<id>[&tab=][&doc|thread|report from to query], replace: true }`.
    - else -> `null`.
  - Tab and sub-tab regexes inlined, not imported from `routes.ts` (`routes.ts` imports `BoardPage`, which imports `query.ts`: avoid cycle).

### `router.ts` (entry, existing)

- **Purpose:** in-place navigation and dialog mapping.
- **Interfaces:**
  - `navigate(to, { replace?, force?, inPlace? })`. After guard check: `const d = location.pathname === "/board" ? dialogHref(to, location.search) : null`. If `d`: `next = d.href`, `replace = d.replace`, `inPlace = true`. `inPlace` skips `focusNext = true` and `scrollTo`/`scrollIntoView`. Push branch otherwise identical (snapshot, `px`, `from`, `nav`, `key`), so Back after a D4 leave restores board view.
  - `useRouteEffects`: after `focusNext = false`, `if (was === p && p === "/board") return`. Popstate between two board entries (dialog Back/Forward) leaves focus to dialog code. Board filters use `replaceQuery`, never popstate, so no other board case changes.
- Guard asked with original `to` (item path). Popstate guard sees board address, not `stay` -> Discard (R5.4).

### `board/BoardPage.tsx` (entry, existing)

- **Purpose:** read dialog params, render dialog, close, restore focus.
- **Changes:**
  - `const { board: boardSearch, item, tab, dialog } = splitDialog(search)`. `decode(boardSearch)`. `remember(boardSearch)` (R4.7). `set(q)` writes `q` plus current `dialog` part, so `bad`-status fix keeps dialog.
  - Invalid param cleanup (R4.6): effect when raw `item` present but `item === null` -> `replaceQuery(boardSearch)`. Raw `tab` present but `tab === null` -> `replaceQuery` without `tab`.
  - Render when `item`: local `ItemDialog` function in same file (no new module):

    ```tsx
    <InDialog.Provider value={true}>
      <Overlay size="lg" closeOnOutside title={`${item} ${entry?.title ?? ""}`.trim()}
        heading={<Copyable text={item}><a class="px-ihead__id" href={`/items/${item}`}
          target="_blank" rel="noopener" aria-label={`${item}, open item page in a new tab`}>{item}</a></Copyable>}
        onClose={close}>
        <div class="px-item-dlg"><ItemRoute key={item} params={tab ? { id: item, tab } : { id: item }} /></div>
      </Overlay>
    </InDialog.Provider>
    ```

    `entry` = `board?.entries.find(e => e.id === item)` (all entries, not filtered, so R6.3 keeps name). Title updates live with board (R6.1).
  - `close = () => history.state?.px ? history.back() : navigate(boardHref, { replace: true, inPlace: true })` (R4.8). `boardHref = "/board" + (boardSearch ? "?" + boardSearch : "")`.
  - Focus on open (R7.4): `ItemDialog` layout effect (runs after `useModal` focused first control) focuses `[role=dialog] h1[tabindex="-1"]` (item h1 or skeleton h1). Skeleton -> page handoff already moves focus (`takeSkeletonFocus`, `web/src/item/ItemPage.tsx:77-80`).
  - Opener: when `item` turns non-null, layout effect records `from = document.activeElement?.closest(".px-card__link") ? item : null`.
  - Focus on close (R5.3): layout effect when `item` turns null: focus `[data-id="<last item>"] .px-card__link` if `from` set and found (re-query, card may have remounted in another column), else board `h1`. Runs after `useModal` cleanup, so it wins.

### `item/lazy.tsx` (entry, existing)

- `export const InDialog = createContext(false)`. Lives here: entry module both board and item chunk already import.

### `item/Header.tsx` (item chunk)

- `const dialog = useContext(InDialog)`.
- `dialog`: no Back `IconButton` (R2.2, D6), no id `Copyable` (dialog head shows id link + copy, R3.1-R3.3).
- `dialog && mobile`: More button rendered inline at end of `px-ihead__meta` instead of `createPortal` into `HEADER_SLOT` (slot sits in inert shell header behind sheet). `setSlot` effect skipped.
- Item page (`InDialog` default `false`) unchanged (NG3).

### `ui/guard.tsx` + `router.ts` leave path (entry, existing)

- **Purpose:** Discard finishes close as close asked: replace and in place on deep-loaded dialog (R4.8, Q1).
- **Interfaces:**
  - `setLeaveGuard(g: ((to: string, opts?: NavOpts) => boolean) | null)`. `NavOpts = { replace?: boolean; inPlace?: boolean }`. `navigate` calls `guard(to, opts)`. Popstate calls `guard(to)` as today.
  - `arm(open: (to, opts?) => void, stay?)`: passes `opts` to `open`.
  - `useLeaveGuard`: target state `{ to, opts } | null`. Discard -> `leave(target.to, target.opts)`.
  - `leave(to, opts?)`: `to === undone` -> `history.back()` (unchanged), else `navigate(to, { ...opts, force: true })`.
- Other `setLeaveGuard`/`leave` callers pass no opts: behaviour unchanged.

### `board/board.css` (entry, existing)

- `:root:has(.px-item-dlg) { overflow: hidden; }`: page behind does not scroll, scroll position kept (R7.1).
- `.px-item-dlg .px-item { padding: 0; }`: dialog body already pads.

## Data and wire changes

None on wire or store. Address: new board query keys `item`, `tab`, `doc`, `thread`, `report` (never stored in `pernix.board.query`).

## Error handling

| Case | Result |
| --- | --- |
| `item` not `it_`+10 hex | ignored, removed from address by `replaceQuery` (R4.6) |
| `tab` not valid | Overview, `tab` removed (R4.6) |
| `doc`/`thread`/`report` unknown | tab's own redirect (`navigate(base, replace)`) mapped to dialog address, param dropped |
| item 404 | `ItemPage` "Item not found". Its "Go to board" -> bare `/board` -> stored query, dialog gone |
| item load error | `ItemLoadError` with Retry inside dialog |
| item chunk load fails | `lazyPage` "Can't load this item" + Retry inside dialog |
| dirty composer/note, any close | popstate or `navigate` guard -> "Discard changes?" over dialog. Keep editing: guard re-pushes, dialog stays |
| item moved/filtered out while open | dialog stays (keyed by address). Close focuses board `h1` if card gone |
| D4 leave (edit, attachment, other item, project, System) | normal push. Back: board remounts with dialog, view/scroll restored from snapshot |
| Escape with confirm/menu/image over dialog | topmost closes only (`open` stack) |
| board not loaded yet on deep load | dialog opens, `aria-label` = id until board arrives |

## Unit tests

Minimal (project ruling pe_1ddfadf6eb).

- `web/src/board/query.test.ts`: `splitDialog` strips dialog keys, keeps board order, nulls invalid `item`/`tab`. `dialogHref`: card push, tab replace with `doc`/`thread`, other item -> null, `/edit` and `/attachments/…` -> null, tab with no dialog open -> null.
- `web/src/router.test.ts` (`describe("navigate")`, has `scrollTo` stub): on `/board`, `navigate("/items/<id>")` pushes `/board?…&item=<id>` without `scrollTo`. With dialog open, `navigate("/items/<id>/threads?thread=x")` replaces. Guard receives original item path.
- `web/src/router.test.ts` (`describe("Discard after a guarded Back")`): guarded `navigate(to, { replace: true, inPlace: true })` refused, then `leave(to, opts)` replaces entry (history length unchanged) without `scrollTo`.

## Integration tests

None beyond unit and QA e2e: dialog behaviour is browser history, focus and layout. QA's test-cases.md covers e2e and axe (R7.6), following `web/e2e/board.spec.ts`, `web/e2e/a11y.spec.ts`.

## Rulings

- **Q1.** Deep-loaded dialog, unsaved text, Close + Discard: O2, guard and `leave` carry navigate opts so Discard replaces (coordinator: R4.8 approved, O1 would weaken it).

## Changelog

- 2026-12-22: first draft.
- 2026-12-22: Q1 ruled O2: `ui/guard.tsx` and `leave` carry replace/inPlace opts, one router test.
