---
status: approved
createdAt: 2026-12-10T06:19:03Z
updatedAt: 2026-12-10T06:20:18Z
approvedAt: 2026-12-10T06:20:18Z
---

# Design: Web UI navigation system

**Spec ID:** 2026-12-10-web-nav
**Requirements:** [requirements.md](./requirements.md)
**Audit:** [ux-audit.md](./ux-audit.md)

## Overview

Extend the hand-rolled router (`web/src/router.ts`, `web/src/routes.ts`) instead of adding one. URL holds all view state. Board filters move from localStorage to the `/board` query. Project scope is keyed by Orca key everywhere. Router saves per-entry scroll and page view state in `history.state` and restores it on popstate. Item/form routes take their active nav from the origin entry. Settings split into a lazy `/settings` page. No daemon change, no new dependency.

Code read at `4c776dc1` (same web code as `b58bd25d`).

## Code Reuse Analysis

### Existing Components to Leverage
- **`navigate`, `Link`, `url` store, `useRoute`** (`web/src/router.ts`): already hold pathname+search and re-render on query change. Extended, not replaced.
- **`history.state.from` / `px`** (`router.ts`): already recorded on push. Extended with `nav`, `scroll`, `view`.
- **`back()`** (`web/src/shell/MobileHeader.tsx:15`): in-app `history.back()` else fallback. Moved to router as `goBack(fallback)`, used by mobile and new desktop Back.
- **`lazyPage`** (`web/src/pages/lazy`): `/projects`, `/projects/:key`, `/settings` load lazily like `/system`.
- **`ProjectRow { key, name }`** and **`projectLabel`** (`web/src/text/labels.ts:140`): only source of key/name. Add `projectKey(name, system)` beside it.
- **`Filters`, `applyFilters`, `TYPES`, `FLAGS`, `active`** (`web/src/board/filters.ts`): kept. `load`/`save`/`prune` replaced by URL codec.
- **`noMatchText`, "Clear filters" `EmptyState`** (`web/src/board/BoardPage.tsx`): extended to name the filter.
- **`Breadcrumb`** (`web/src/ui/Breadcrumb.tsx`), **`Tabs`** (`web/src/ui/Tabs.tsx`, scrolls horizontally on overflow), **`Menu`** (avatar menu), **`IconButton`**, **`EmptyState`**: reused as-is.
- **`Limit`, `AutoMergeDefault`, `AutoApproveDefault`** (`web/src/system/`): moved to Settings page unchanged in behaviour. `usePoll` (`web/src/system/SystemPage.tsx:37`) moved to `web/src/system/poll.ts`, shared by System and Settings.
- **`ProjectPage`** (`web/src/project/ProjectPage.tsx`): keeps charter, rulings, context, history, leave guard. Reads key from route param.
- **Fake daemon** (`web/e2e/fake`): `withProjects` (`fixtures.ts:1084`) and server project map gain the three key≠name projects.

### Integration Points
- **Daemon views:** `SystemStatus.projects: ProjectRow[]`, `BoardEntry.project` (name), `RepoRow.project` (name). Unchanged (NG4). Key→name mapping is client-side.
- **localStorage:** `pernix.board.filters` (v1, legacy, read once then removed). New `pernix.board.query` (last board query string, D6).
- **Size check:** `web/scripts/check-size.mjs` `ROUTE_CAPS`/route file map: `/project` renamed `/projects/:key`, add `/projects`, `/settings`.

## Architecture

Single source of truth per state kind:

| State | Owner | Write mode |
|---|---|---|
| Route, project key, project tab `t`, item tab/subselection | URL path+query | `push` (page/project change) |
| Board filters, mobile `status` | `/board` query | `replaceQuery` (no focus, no scroll) |
| Window scroll, board `scrollLeft`, "Show more" expansion | `history.state` of the entry | saved on `push`, restored on `popstate` |
| Active nav for item/form routes | `history.state.nav` | written on `push` |
| Last board query | localStorage `pernix.board.query` | written on every board query change |

```mermaid
graph TD
    U[URL path + query] -->|match| R[routes.ts Route]
    U -->|decode| BF[board/query.ts Filters + status]
    HS[history.state: from, nav, scroll, view] -->|useNav| N[TopBar / TabBar active]
    HS -->|useRemembered| V[Board scrollLeft, expanded cols]
    BF --> B[BoardPage]
    B -->|replaceQuery encode| U
    B -->|remember last query| LS[(localStorage pernix.board.query)]
    LS -->|bare /board: replaceQuery| U
    SYS[SystemStatus.projects key,name] --> PK[projectKey / projectOf]
    PK --> P[ProjectPage /projects/:key]
    PK --> BC[Header / FormPage breadcrumb]
    PK --> B
    NAV[navigate push] -->|snapshot scroll+view into leaving entry| HS
    POP[popstate] -->|no scrollTo 0; restore after render| HS
```

## Components and Interfaces

### C1. Router extensions (`web/src/router.ts`)
- **Purpose:** history-state view restore, origin nav, quiet query writes, Back.
- **Interfaces:**
  - `navigate(to, { replace?, force? })`: on push, first `history.replaceState({ ...state, scroll: [scrollX, scrollY], view: collect() })` on the leaving entry, then `pushState({ px: true, from, nav: currentNav() })`. Push still scrolls to top (R4.5).
  - `replaceQuery(search: string)`: `replaceState` keeping `history.state`, `url.set`; no `focusNext`, no `scrollTo`. Used by filter changes (D5) and redirects that must not move focus.
  - `useRemembered<T>(name, get: () => T): T | undefined`: registers `get` in a module map while mounted; returns `history.state.view?.[name]` on first render when the entry was reached by popstate, else `undefined`.
  - `useNav(route): Route["nav"]`: `route.nav === "origin"` → `history.state?.nav ?? null` (R5.3, R5.4), else `route.nav`.
  - `goBack(fallback: string)`: `history.state?.px` → `history.back()`, else `navigate(fallback)` (R5.6).
  - popstate: skip scroll reset. `useRouteEffects` restores `history.state.scroll` in a `requestAnimationFrame` after the page effect, once (R4.2).
- **Reuses:** existing `here`, guard and `focusNext` logic. Guard re-push keeps `nav`/`view` via `{ ...here }`.

### C2. Routes (`web/src/routes.ts`)
- `Route.nav`: `"board" | "needs-you" | "projects" | "system" | "origin" | null`.
- New: `projects` `/projects`, `project` `/projects/:key`, `project-legacy` `/project`, `settings` `/settings` (nav `null`, header `root`).
- `PARAM.key = /^[A-Za-z0-9._~%-]{1,256}$/` (raw segment). Page decodes with `decodeURIComponent` in a try; a decode error or no exact key match renders not-found (Security NFR).
- Item, item-tab, item-edit, item-new, annotate: `nav: "origin"`.
- Titles: `/system` → `System · Pernix` (R6.4). `/projects/:key` route title `Project · Pernix`. `ProjectPage` sets `<name> · Pernix` in an effect once the row resolves (R2.6).
- `PREFETCH` keys follow the nav rename (`project` → `projects`).

### C3. Board query codec (new `web/src/board/query.ts`, replaces `load`/`save`/`prune` in `filters.ts`)
- **Format:** `/board?project=<key>&project=…&repo=<id>&mine=1&type=<t>&flag=<f>&q=<text>&status=<s>`. Repeated keys for multi-select. Keys and repo ids URI-encoded by `URLSearchParams`.
- **Interfaces:** `decode(search): { f: Filters; status: Status | null }`, `encode(f, status): string` (stable key order, empty values omitted), `lastQuery(): string | null`, `remember(search)`, `migrate(rows): string | null` (legacy v1 → query, R3.6).
- **Filters.projects holds keys.** `applyFilters` gets a `names: Set<string>` built from selected keys via `system.projects`; entry matches when `names.has(e.project)`. Unknown key → empty name set → 0 matches → no-match state (R3.4). No pruning.
- Unknown `type`/`flag`/`repo` values stay in `Filters` (typed `string[]` at the boundary) and match nothing. Unknown `status` falls back to `initialStatus` and the URL is rewritten with `replaceQuery`.
- While `system` is null and a project filter is set, board shows its loading state (no flash of no-match).

### C4. BoardPage (`web/src/board/BoardPage.tsx`, `Column.tsx`, `FilterMenu.tsx`, `FilterSheet.tsx`)
- Filters/status read from `useRoute().url` via `decode`. `change(f)` → `replaceQuery(encode(f, status))` + `remember`. Mobile `setPick` writes `status` the same way (R3.1).
- Bare `/board` mount: stored query → `replaceQuery` before filters render (R3.3). Else legacy v1 present and rows loaded → `migrate` → `replaceQuery`, legacy key removed.
- "Show more": `Column`'s `all` lifted to `BoardPage` as `expanded: Set<Status>`. `useRemembered("board", () => ({ left: scroller.scrollLeft, expanded }))` seeds `expanded` and sets `scrollLeft` in a layout effect once loaded (R4.3, R4.4).
- Project filter options built from `system.projects` (value key, label name, count by name).
- No-match text names the cause: single project filter with 0 items → "No items in <name>" + "Clear filter" (R3.5). Unknown value → "No items match: unknown project <key>" + "Clear filters" (R3.4).

### C5. Project lookup (`web/src/system/model.ts`, `web/src/text/labels.ts`)
- `projectOf(ps, key): ProjectRow | null`: exact key match, no fallback (FA2, NFR).
- `projectKey(name, system): string | null`: key of the only row with that exact name, else `null` (R1.2, R1.3, R2.4).

### C6. Projects pages (`web/src/project/ProjectPage.tsx`, new `ProjectsList.tsx` and `LegacyProject.tsx` in the same chunk)
- `/projects`: list rows by name, each `Link` to `/projects/<encoded key>`, item count by name. Empty: "No Orca projects yet" text (R2.3, R7.5).
- `/projects/:key`: `projectOf(rows, decoded key)`. Null after load → "Project not found" + link to `/projects` (R2.2). Picker `navigate(..., push)` (R2.5). Tab `?t=` kept (R2.7). Leave guard compares `/projects/<key>` path.
- Disabled reason: `why` rendered once as visible `<p>` above the action row on desktop and mobile; `title` kept (R7.2).
- "Open on the board": `items.length === 0` → text "No items in this project yet". Else `Link` to `/board?project=<key>` (R7.4). Drops the `save` import from `filters.ts`.
- `/project?p=v` (`LegacyProject`): after rows load, `replace` to `/projects/<k>` where `k` = row with key `v`, else `projectKey(v)`, else `v` (lands on not-found). `/project` without `p` → `replace` to `/projects` immediately (R2.4).

### C7. Shell nav (`web/src/shell/TabBar.tsx`, `TopBar.tsx`, `Shell.tsx`, `AvatarMenu.tsx`)
- `DESTS`: Projects `/projects` replaces Project (R5.1, RL6).
- `Shell` passes `useNav(route)` as `active` (R5.2–R5.4).
- `AvatarMenu`: new item "Settings" → `navigate("/settings")`. Button gets `aria-current="page"` and active class when route is `settings` (R5.2, R6.3).

### C8. Breadcrumb and Back (`web/src/item/Header.tsx`, `web/src/form/FormPage.tsx`, `web/src/shell/MobileHeader.tsx`)
- Crumbs: `[{ Projects, /projects }, { name, /projects/<key> | no href when projectKey null }, { id | New item }]` (R1.1, R1.6, R5.5). Board crumb removed.
- Desktop: `IconButton` "Back" (labelled) before the breadcrumb, `goBack("/board?project=<key>")`, `/board` when key unknown (R5.6). Mobile `Back` uses the same `goBack`.
- Mobile item header: project name as `Link` to `/projects/<key>` under the title (R5.7).
- `Details.tsx` Project value link (R5.8): separate last PR, starts after the other worker's PR merges (RL3).

### C9. Settings page (new `web/src/system/SettingsPage.tsx`, lazy)
- Renders `Limit`, `AutoMergeDefault`, `AutoApproveDefault` with `usePoll` from `system/poll.ts` (R6.1). `SystemPage` drops them and the limit hint (R6.2).
- `Limit`: when writable and value unchanged, visible hint "Change the value to save" (R7.3).

### C10. Mobile item tabs (`web/src/item/ItemPage.tsx`)
- One tab list for both platforms: Overview, Docs, Threads, Reports, History, Assignments (R8.1). `Tabs` already scrolls horizontally at 390 px.
- Mobile `assignments` uses the lazy `assign` panel (drop `&& !mobile`). Mobile `history` renders `HistoryList`. Overview content unchanged (R8.2).

## Data Models

### history.state (per entry)
```ts
type EntryState = {
  px: true;                          // in-app entry
  from?: string;                     // path+search of the entry pushed from (existing)
  nav?: Route["nav"];                // active nav of the origin page (new)
  scroll?: [number, number];         // window scroll when left (new)
  view?: Record<string, unknown>;    // useRemembered snapshots, e.g. board (new)
};
```

### Board query
```ts
type BoardQuery = { f: Filters /* projects = Orca keys */; status: Status | null };
// localStorage "pernix.board.query": string, the search part without "?"
// legacy "pernix.board.filters": { v: 1, projects: names[], ... } read once by migrate()
```

## Error Handling

1. **Unknown project key** (`/projects/x`): "Project not found" + link to `/projects`. No other project rendered.
2. **Malformed `%` in key:** `decodeURIComponent` throws → same not-found.
3. **Unknown filter value in `/board` query:** filter kept, 0 matches, message names the value, "Clear filters".
4. **Ambiguous or missing name→key** (two rows share a name, or none): breadcrumb crumb is plain text. Legacy `?p=name` lands on not-found.
5. **localStorage unavailable or corrupt:** `try/catch` as today. Bare `/board` shows unfiltered board.
6. **Saved view state stale** (column count changed): restore clamps `scrollLeft` by the browser. Expanded statuses that no longer exist are ignored.
7. **Leave guard on popstate:** re-push keeps the full entry state (`{ ...here }`) so `nav` and `view` survive a cancelled Back.

## Testing Strategy

### Unit (vitest)
- `board/query.test.ts`: encode/decode round trip, multi-values, unknown values kept, unknown status, legacy migrate (name match, no match, ambiguous).
- `router` tests (extend existing): push snapshots scroll/view into leaving entry, popstate skips `scrollTo`, `replaceQuery` keeps state and focus, `useNav` origin/deep-load, `goBack` fallback.
- `projectOf` no fallback, `projectKey` unique-name rule.
- Update `shell/shell.test.tsx`, `board/board.test.tsx`, `board/filterbar.test.tsx`, `system/Limit.test.tsx` for new nav labels, URL filters and the Limit hint.

### E2E (Playwright, headless, fake daemon, RL1)
- Fake: `orca-1`/`pernix-e2e-sandbox`, `orca-2`/`Claude-Forvox-PA` (repo not git), `orca-3`/`zeta-empty` (0 items) committed in `web/e2e/fake` (R9.1).
- One spec per finding, new file `web/e2e/nav.spec.ts` (F1–F7, F9–F11) plus F8 cases added to existing `settings.spec.ts`, desktop 1440x900, mobile 390x844 where the finding is mobile (F2 status column, F9, F10). Each asserts the `b58bd25d` failure mode (R9.2, R9.3).
- Update existing specs that hit `/project` or settings on `/system` (`limit.spec.ts`, `settings.spec.ts`, `project*.spec.ts`, `a11y`, `axe`, `budget`, `fake`, `markdown` specs) (R6.5).
- `axe.spec.ts`: add `/projects`, `/projects/orca-1`, `/projects/nope`, `/settings` (R9.5).

### Size
- `pnpm build` size check per PR. Rename `/project` cap to `/projects/:key`, add `/projects` and `/settings` measured, log in header (RL2).

## Delivery mapping (RL4)

| PR | Components | Findings |
|---|---|---|
| P1 | C5 `projectOf`/`projectKey`, breadcrumb key fix in Header/FormPage (still `/project?p=<key>`), fake data | F1 |
| P2 | C2 project routes, C6, C7 Projects dest | F4 (project side), F6, F7 (project), F11 |
| P3 | C1 (`replaceQuery`, `useRemembered`, scroll), C3, C4 | F2, F4, F5 |
| P4 | C1 (`useNav`, `goBack`), C7 active rule, C8 (not Details) | F3, F10 |
| P5 | C9, avatar Settings | F7 (limit), F8 |
| P6 | C10 | F9 |
| P7 | C8 Details link, after RL3 | F10 (Details) |

## Open questions

1. [ ] **Q1. Entry bytes.** C1, C3, C5 (`projectKey`), C7 sit in the entry static graph (router, routes, board, shell, labels). P3 and P4 will grow the entry; removal of `load`/`save`/`prune` offsets part. Standards require coordinator OK with measured numbers before those commits. No new static import is planned; growth is code in existing entry modules. Confirm that per-PR measured asks are the process, or name a byte ceiling now.
2. [ ] **Q2. P1 interim URL.** P1 fixes F1 on the current `/project?p=<key>` route before P2 adds `/projects/:key`. Alternative: merge P1 and P2. Recommend separate (P1 smallest, R1.5 test retargets in P2).

## Links

- ADRs: none new.
- Related specs: `docs/specs/2026-12-06-p110-web-ui` (router, DS11 project page), `docs/specs/2026-11-25-entry-diet` (entry budget).
- Audit: `docs/specs/2026-12-10-web-nav/ux-audit.md`.
