---
status: approved
createdAt: 2026-12-10T06:20:00Z
updatedAt: 2026-12-12T20:30:00Z
approvedAt: 2026-12-10T06:16:06Z
---

# Requirements: Web UI navigation system

**Spec ID:** 2026-12-10-web-nav
**Author:** architect worker, task_edcb60abb8d8

## Introduction

One navigation system for the Pernix web UI (`web/`): one place for project scope, URL as the single source of page state, consistent breadcrumbs and active nav, settings split from status, explained empty and disabled states, and a fix plus test for every finding F1-F11 in `ux-audit.md` (same dir). Shipped pages are reworked where needed. Existing routes and components are reused where they fit (audit section 5).

### Facts

Code read at `b58bd25d`.

- **FA1. Routes.** Table `web/src/routes.ts`, matcher and `navigate` `web/src/router.ts`. `navigate` pushes `{ px: true, from }` into `history.state` and always calls `scrollTo(0, 0)`. Item, annotate and form routes hard-code `nav: "board"`.
- **FA2. Project lookup.** `projectOf` (`web/src/system/model.ts:89`) matches `?p=` against `ProjectRow.key` only, else falls back to the first project by name. Item and form breadcrumbs write the project **name** into `?p=` (`web/src/item/Header.tsx:414`, `web/src/form/FormPage.tsx:285`). Root cause of F1.
- **FA3. Board filters** persist in localStorage `pernix.board.filters` (`web/src/board/filters.ts:24,122,150`), project held by name. `prune` drops filters with no entries (F5).
- **FA4. Nav destinations.** `web/src/shell/TabBar.tsx` (mobile) and `web/src/shell/TopBar.tsx` (desktop): Board, Needs you, Project, System.
- **FA5. Theme** already lives in the avatar menu (`web/src/shell/AvatarMenu.tsx`, `web/src/theme.ts`).
- **FA6. Fake data.** `web/e2e/fake` has no project whose key differs from its name. The audit added `orca-1`/`pernix-e2e-sandbox`, `orca-2`/`Claude-Forvox-PA`, `orca-3`/`zeta-empty` locally only; not committed.
- **FA7. Size.** `web/scripts/check-size.mjs`: `ENTRY_BUDGET` 41 737 B gzip, `ROUTE_CAPS` per route (`/project` 57 292, `/system` 53 011). Every raise is logged in that file's header comment.
- **FA8. Details.tsx** (`web/src/item/Details.tsx`) is being changed by another worker.

## Alignment with Product Vision

- The web UI is the human's window onto Pernix work. A link a human shares, bookmarks or returns to must show the same view.
- One mechanism per concept: project scope by key, page state in the URL.

## Rulings

- **RL1 (foreman brief):** headless Playwright only. Tests and fakes only, never the live daemon or Orca.
- **RL2 (foreman brief):** bundle caps raise only to measured size. Raising beyond measured needs human approval. Entry static graph additions need coordinator OK with numbers (standards).
- **RL3 (foreman brief):** work touching `web/src/item/Details.tsx` starts only after the other worker's Details.tsx PR merges.
- **RL4 (foreman brief):** implementation split into self-contained PRs, each green and testable.
- **RL5 (foreman, human delegated the navigation redesign):** IA O2 confirmed: project scope only in the board URL filter and `/projects/:key`, no global switcher.
- **RL6 (foreman):** Settings is not a nav destination on either platform. It lives in the avatar menu on desktop and mobile (R6.3). Nav stays Board, Needs you, Projects, System.

## Decisions

- **D1. IA is audit O2.** Project scope lives in Board URL filters and in the Project page route, both by Orca key. No global project switcher (O3), no project-prefixed board routes (O1).
- **D2. Routes.** `/projects` (list), `/projects/:key` (Project page, tab in `?t=`), `/settings`. `/project` and `/project?p=` stay as redirects (R2.4).
- **D3. Breadcrumb is hierarchy, Back is history.** (Item page: replaced by AM1.) Breadcrumb `Projects > <project name> > <item id>`. A Back control returns to the previous in-app entry.
- **D4. Theme stays in the avatar menu** (FA5): a per-browser preference, not a daemon setting. Settings page holds daemon settings only.
- **D5. Filter changes `replace`, page and project changes `push`** (audit 4.4.3).
- **D6. Last-used board query.** localStorage may hold only the last board query. Landing on bare `/board` with a stored query replaces the URL with `/board?<stored query>`; the URL stays the source of truth.

## Amendments

- **AM1 (2026-12-12, it_9bb2e7d601, P157). Replaces D3 and R5.5 for the item page.** The item page has no breadcrumb. It keeps one Back control with the R5.6 behaviour, on desktop and mobile. The project name shows under the title on both (link rule R1.2, R1.3), and the item id stays in the header. The new-item and edit forms keep the D3 breadcrumb. Human: "The breadcrumbs here make no sense because you can only come to this screen from the "Board" and clicking any of the links in the breadcrumbs loses the breadcrumbs so it's actually confusing to navigate."
- **AM2 (2026-12-14, it_8be5cf067f). Adds to AM1: the header line order.** On desktop the header line is the Back control, the item id, the type badge, the status, then the flag chips. On mobile it is the id, the type badge, the status, then the flag chips; Back stays in the mobile header, one Back in total. The doc indicators leave the header line and sit beside the Docs tab (p110 AM1).

## Goals

- **G1.** `/projects/<key>` renders that project, for every key in the fake data, including `orca-1` (`pernix-e2e-sandbox`) never rendering `Claude-Forvox-PA`.
- **G2.** Reload or opening the copied URL of any page reproduces the view: route, project, board filters, mobile board status column, project tab, item tab and subselection.
- **G3.** Browser Back from an item to the Board restores filters, column scroll and "Show more" expansion.
- **G4.** Active nav and breadcrumbs follow one rule on every page.
- **G5.** System shows health only. Settings live on `/settings`.
- **G6.** No greyed control or empty view appears without visible text saying why.
- **G7.** Each finding F1-F11 has a fix and a Playwright or vitest test that fails before the fix.

## Non-goals

- **NG1.** Global project switcher (audit O3). Rejected by D1.
- **NG2.** Needs you, Not found, Open page rework. Audit section 5: fit.
- **NG3.** Persisting non-view state in the URL: open dialogs, drafts, bulk selection, History panel open state. Drafts already have leave guards.
- **NG4.** New daemon API. Everything needed is in existing views (`ProjectRow.key`, `ProjectRow.name`).
- **NG5.** Visual redesign of pages beyond the navigation elements named here.

## Requirements

### Requirement 1: Project scope by key (F1, F4)

**User Story:** As a human, I want every project link to open the project I clicked, so that I never act on the wrong project.

#### Acceptance Criteria

1. WHEN any page builds a project link THEN it SHALL put the project's Orca key, URI-encoded, in the URL, never the name.
2. WHEN an item or form breadcrumb needs the project key and the item carries only the name THEN the UI SHALL resolve the key from the project rows by exact name match.
3. IF the name matches no project row THEN the breadcrumb SHALL show the name as plain text without a link.
4. WHEN Board, Project page and breadcrumb refer to a project THEN all three SHALL use the same key value in their URLs.
5. WHEN the user opens `/projects/orca-1` with fake data `orca-1` = `pernix-e2e-sandbox` THEN the page SHALL show heading `pernix-e2e-sandbox` and that project's repos and actions.
6. WHEN the user clicks the item breadcrumb project crumb for an item in `pernix-e2e-sandbox` THEN the UI SHALL open `/projects/orca-1`.

### Requirement 2: Project routes, no silent fallback (F1, F6, F11)

**User Story:** As a human, I want project URLs that name the project and say so when it does not exist, so that a link never shows a different project.

#### Acceptance Criteria

1. WHEN the user opens `/projects/:key` and `key` matches a project THEN the UI SHALL render that project.
2. IF `key` matches no project THEN the UI SHALL render "Project not found" with a link to `/projects`, and SHALL NOT render any other project.
3. WHEN the user opens `/projects` THEN the UI SHALL list every project by name, each linking to `/projects/<key>`, with an empty-state text when there are none.
4. WHEN the user opens `/project?p=<value>` THEN the UI SHALL `replace` to `/projects/<key>` if `value` equals a key or exactly one name, else to `/projects/<value>` (not found). WHEN the user opens `/project` with no `p` THEN the UI SHALL `replace` to `/projects`.
5. WHEN the user picks a project in the Project page picker THEN the UI SHALL `push` the new URL, so browser Back returns to the previous project.
6. WHEN a Project page renders THEN the document title SHALL be `<project name> · Pernix`.
7. WHEN the Project tab (`?t=`) is set THEN reload SHALL keep the tab on mobile and desktop where tabs exist.

### Requirement 3: Board state in the URL (F2, F5)

**User Story:** As a human, I want the board URL to hold my filters, so that reload, share and bookmarks show the same board.

#### Acceptance Criteria

1. WHEN the user changes a board filter (project, repo, mine, type, flag, text) or the mobile status column THEN the UI SHALL write it to the `/board` query with `replace`. Project is written as key.
2. WHEN `/board?<query>` loads THEN the UI SHALL apply exactly the filters in the query, ignoring localStorage.
3. WHEN bare `/board` loads and a last-used query is stored THEN the UI SHALL `replace` the URL with `/board?<stored query>` before rendering filters (D6).
4. IF a query value names an unknown project, repo, type or flag THEN the filter SHALL stay applied and the board SHALL show "No items match" naming the filter, with a "Clear filters" button. No silent pruning.
5. WHEN a project filter matches 0 items THEN the board SHALL show "No items in <project name>" with "Clear filter", not the unfiltered board.
6. WHEN a legacy localStorage `pernix.board.filters` value with a project name exists THEN the UI SHALL map it to the key once, or drop it if no project matches.

### Requirement 4: Back restores where you were (F2)

**User Story:** As a human, I want browser Back to return me to the same spot, so that I can open an item and come back without losing my place.

#### Acceptance Criteria

1. WHEN the user navigates forward with `push` THEN the router SHALL save the leaving entry's window scroll and page-registered view state (board column scroll, "Show more" expansion) in that entry's `history.state`.
2. WHEN a popstate lands on an entry with saved state THEN the router SHALL NOT scroll to top and SHALL restore the saved scroll and view state after the page renders.
3. WHEN the user goes Board (desktop, columns scrolled, "Show more" expanded) to an item and Back THEN column `scrollLeft`, visible card count and window scroll SHALL equal their values before leaving.
4. WHEN the same happens on mobile THEN the status column and card count SHALL equal their values before leaving.
5. WHEN a forward navigation (`push`) renders THEN the router SHALL scroll to top as today.

### Requirement 5: Active nav and breadcrumbs (F3, F10)

**User Story:** As a human, I want the nav and breadcrumb to show where I am, so that I can tell which section I'm in and climb up.

#### Acceptance Criteria

1. Nav destinations SHALL be Board, Needs you, Projects, System, on desktop top bar and mobile tab bar (RL6).
2. WHEN the route is `/board*`, `/needs-you`, `/projects*` or `/system` THEN exactly the matching nav item SHALL be active (`aria-current="page"`). WHEN the route is `/settings` THEN no nav item SHALL be active and the avatar button SHALL show `aria-current` or an active style.
3. WHEN an item, annotate or form route was reached by in-app navigation THEN the active nav SHALL be the nav of the origin entry (`history.state.from`).
4. IF an item, annotate or form route is a deep load (no in-app origin) THEN no nav item SHALL be active.
5. (Item page: replaced by AM1.) WHEN an item or form page renders THEN the breadcrumb SHALL be `Projects > <project name> > <item id | New item>`, each crumb linked by key (R1.1). Board SHALL NOT be a crumb.
6. WHEN an item or form page renders on desktop THEN a Back control SHALL be shown. WHEN activated with an in-app previous entry THEN it SHALL call `history.back()`, else go to `/board?project=<key>`. Mobile Back SHALL follow the same rule.
7. WHEN an item page renders on mobile THEN the project name SHALL be a visible link to `/projects/<key>`.
8. WHEN the item Details panel shows the Project value THEN it SHALL link to `/projects/<key>`. Gated by RL3.

### Requirement 6: Settings separate from status (F8, F11)

**User Story:** As a human, I want settings on their own page, so that I find them without reading status cards.

#### Acceptance Criteria

1. WHEN the user opens `/settings` THEN the page SHALL show the in-progress limit, Auto Merge default and Auto Approve default, reusing `web/src/system/Limit.tsx` and `web/src/system/AutoMergeDefault.tsx` unchanged in behaviour.
2. WHEN the user opens `/system` THEN the page SHALL show health only (daemon, Orca, sync, repos, CI, footprint) and no setting controls.
3. WHEN the avatar menu opens THEN it SHALL include a Settings link to `/settings`.
4. WHEN `/system` renders THEN the document title SHALL be `System · Pernix`, matching the nav label.
5. WHEN existing e2e tests reach settings through `/system` THEN they SHALL be updated to `/settings`.

### Requirement 7: Empty and disabled states explained (F5, F7)

**User Story:** As a human, I want to see why I can't use a control, so that I know what to do next.

#### Acceptance Criteria

1. WHEN a control is disabled THEN visible text next to it SHALL state the reason. A `title` tooltip alone SHALL NOT be the only reason.
2. WHEN Project write actions are disabled for `NO_REPO` or a lost connection THEN the Project page SHALL show that reason once, visible near the actions, on desktop and mobile.
3. WHEN "Set limit" is disabled because the value is unchanged THEN the text "Change the value to save" SHALL show.
4. IF a project has 0 items THEN "Open on the board" SHALL be replaced by text "No items in this project yet". WHEN it has items THEN it SHALL link to `/board?project=<key>`.
5. WHEN any list page (Board with filters, Projects, Needs you) has nothing to show THEN it SHALL show text saying why and, where a filter caused it, a way to clear it.

### Requirement 8: Mobile item tabs (F9)

**User Story:** As a human on mobile, I want to reach every item tab, so that links to History or Assignments show an active tab.

#### Acceptance Criteria

1. WHEN an item page renders on mobile THEN History and Assignments SHALL be reachable from the tab bar (direct tab or a "More" menu).
2. WHEN `/items/:id/history` or `/items/:id/assignments` loads on mobile THEN the matching tab (or "More") SHALL be marked active.

### Requirement 9: Tests and fakes

**User Story:** As a maintainer, I want each fix pinned by a test on fake data, so that the bugs stay fixed.

#### Acceptance Criteria

1. WHEN the fake daemon starts THEN it SHALL serve projects whose keys differ from names: `orca-1`/`pernix-e2e-sandbox`, `orca-2`/`Claude-Forvox-PA` (repo not git), `orca-3`/`zeta-empty` (0 items) (FA6).
2. WHEN `pnpm e2e` runs THEN it SHALL include a test per finding F1-F11 that fails on `b58bd25d` behaviour and passes after the fix, at desktop 1440x900 and, where the finding is mobile, 390x844.
3. WHEN the F1 test opens `/projects/orca-1` and follows the item breadcrumb for a `pernix-e2e-sandbox` item THEN it SHALL assert heading `pernix-e2e-sandbox` and absence of `Claude-Forvox-PA`.
4. Tests SHALL run headless Playwright against `web/e2e/fake` or vitest only (RL1).
5. WHEN axe scans run (`web/e2e/axe.spec.ts`) THEN new and changed pages (`/projects`, `/projects/:key`, `/settings`, not-found project) SHALL be included and pass.

## Non-Functional Requirements

### Code Architecture and Modularity
- Extend `web/src/router.ts` and `web/src/routes.ts`. No router library, no new dependency.
- One URL encode/decode module for board query state, replacing the localStorage reader in `web/src/board/filters.ts`.
- `projectOf` returns not-found instead of a fallback. Callers handle it.
- Reuse `Limit.tsx`, `AutoMergeDefault.tsx`, `TopBar.tsx`, `TabBar.tsx`, `MobileHeader.tsx`, `Header.tsx`.

### Performance
- Entry static graph: no new static import without coordinator OK with numbers (standards). `/settings` and `/projects` load as lazy routes like `/system`.
- Caps raise only to measured size, logged in `web/scripts/check-size.mjs`. Any raise beyond measured needs human approval (RL2).

### Security
- Route params and query values are URI-decoded and validated against the known key, tab and filter sets before use. Unknown values render not-found or "no match", never inject markup.

### Reliability
- No silent fallback for any unknown key, id or filter value.
- Every PR keeps `pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` (size check) and `pnpm e2e` green.

### Usability
- Disabled reasons visible on touch devices.
- Keyboard and screen reader: nav `aria-current`, breadcrumb `nav aria-label="Breadcrumb"`, Back control labelled.

### Delivery
- Self-contained PRs (RL4). Suggested cut: P1 F1 fix plus fake data and test (smallest, first). P2 project routes and redirects. P3 board URL state plus Back restore. P4 nav, breadcrumb, Back control. P5 Settings split. P6 disabled/empty states and mobile tabs. R5.8 (Details.tsx link) waits for RL3.

## Open questions

1. [x] **Q1. Confirm IA O2 (D1).** Resolved by RL5: O2 confirmed. Project scope only in Board URL filter and `/projects/:key`, no global switcher. Human's call.
2. [x] **Q2. Five mobile tabs (R5.1).** Resolved by RL6: Settings only in the avatar menu, 4 nav items on both platforms. Adding Settings makes 5 tab bar items at 390 px. Alternative: Settings only in the avatar menu (R6.3), 4 tabs. Recommend avatar menu only on mobile.
