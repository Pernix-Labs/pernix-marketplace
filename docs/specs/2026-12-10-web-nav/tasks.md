---
status: approved
createdAt: 2026-12-10T06:30:00Z
updatedAt: 2026-12-10T09:24:07Z
approvedAt: 2026-12-10T06:24:05Z
completedAt: 2026-12-10T09:24:07Z
---

# Tasks: Web UI navigation system

**Spec ID:** 2026-12-10-web-nav
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)
**Audit:** [ux-audit.md](./ux-audit.md)

## Rulings (foreman, design gate 2026-12-10T06:20:18Z)

- **TR1 (design Q1).** Each PR raises size caps in `web/scripts/check-size.mjs` only to the measured size, logs the raise in that file's header comment, and lists every raised cap with old and new bytes in the PR body. Any raise beyond measured goes to the foreman (ask the coordinator).
- **TR2 (design Q2).** P1 and P2 stay separate PRs.
- **TR3 (delivery).** One coord per design PR P1-P7. Each is a self-contained PR, green and testable, on its own branch (`Isolation: worktree`).
- **TR4 (concurrency).** At most two coords run at a time, only where Files are disjoint. Same-file pairs are ordered through Deps.
- **TR5 (P7 gate).** Coord 7 waits on an external gate: the other worker's Details.tsx PR #P146 merging. The coordinator does not dispatch 7 until it unblocks it, even when 6 is done.

## DAG shape

Serial chain 1 → 2 → 3 → 4 → 5 → 6 → 7. Every PR writes `web/scripts/check-size.mjs` (cap rename/add or measured raise; every past web PR moved route sizes by chunk-hash churn) and `web/e2e/nav.spec.ts`. Most pairs also share `web/src/routes.ts`, `web/src/router.ts`, `web/src/form/FormPage.tsx` or `web/src/item/Header.tsx`. No two coords have disjoint Files, so TR4 yields no parallel pair. Each coord measures sizes on the tree that already holds its predecessor.

## Gates every coord runs (in `web/`, each under a hard timeout)

`pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` (runs the size check), and headless `pnpm e2e` for the specs named in the coord against the fake daemon (`web/e2e/fake`). Tests and fakes only, never the live daemon or Orca (RL1).

- [x] 1 P1: F1 project key fix, projectKey, fake key≠name projects
  - Files: web/src/system/model.ts, web/src/system/model.test.ts, web/src/text/labels.ts, web/src/text/labels.test.ts, web/src/project/ProjectPage.tsx, web/src/item/Header.tsx, web/src/item/item.test.tsx, web/src/form/FormPage.tsx, web/src/form/page.test.tsx, web/e2e/fake/fixtures.ts, web/e2e/fake/server.ts, web/e2e/fake.spec.ts, web/e2e/nav.spec.ts, web/scripts/check-size.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: fix F1 (wrong project opens) on the current route `/project?p=<key>`. Design C5, C8 (crumb key only), delivery row P1. Requirements R1.1-R1.3, R2.1-R2.2 (on `/project?p=`), R9.1, R9.3.
  - `projectOf(ps, key)` in `web/src/system/model.ts`: exact key match, return `null` on no match. Remove the first-by-name fallback. `ProjectPage` handles `null` after rows load: "Project not found" + link to `/project` (P2 retargets to `/projects`).
  - Add `projectKey(name, system): string | null` beside `projectLabel` in `web/src/text/labels.ts`: key of the only row with that exact name, else `null`.
  - Item `Header.tsx` and `FormPage.tsx` breadcrumb project crumb: href `/project?p=<encoded key>` via `projectKey`. `null` → crumb is plain text, no href. Board crumb stays in P1 (P4 removes it).
  - Fake daemon: commit projects `orca-1`/`pernix-e2e-sandbox`, `orca-2`/`Claude-Forvox-PA` (repo not git), `orca-3`/`zeta-empty` (0 items) in `withProjects` (`fixtures.ts`) and the server project map. Keep every existing fake spec green; update `fake.spec.ts` only where it counts projects.
  - Tests: vitest for `projectOf` (no fallback) and `projectKey` (unique, ambiguous, missing). New `web/e2e/nav.spec.ts` with the F1 case at 1440x900: open a `pernix-e2e-sandbox` item, click the project crumb, assert heading `pernix-e2e-sandbox` and absence of `Claude-Forvox-PA`. It must fail on `b58bd25d` behaviour.
  - Acceptance: `pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` (size check) in `web/`, each under a hard timeout; headless `pnpm e2e` against fake daemon `web/e2e/fake` (never live daemon or Orca) for `nav.spec.ts`, `project.spec.ts`, `project-charter.spec.ts`, `project-history.spec.ts`, `fake.spec.ts`, `item.spec.ts`, `form-create.spec.ts`, `form-edit.spec.ts`. `labels.ts` and `model.ts` are entry modules: no new import in them. Size: caps raise only to measured size, logged in `web/scripts/check-size.mjs` header, old and new bytes in the PR body; any raise beyond measured → ask coordinator (foreman call). Ask with numbers before any entry raise.

- [x] 2 P2: project routes /projects, /projects/:key, redirects, Projects nav
  - Deps: 1
  - Files: web/src/routes.ts, web/src/router.test.ts, web/src/pages/pages.test.tsx, web/src/project/ProjectPage.tsx, web/src/project/ProjectsList.tsx, web/src/project/LegacyProject.tsx, web/src/project/project.css, web/src/shell/TabBar.tsx, web/src/shell/TopBar.tsx, web/src/shell/shell.test.tsx, web/src/item/Header.tsx, web/src/item/item.test.tsx, web/src/form/FormPage.tsx, web/src/form/page.test.tsx, web/src/ui/atoms.test.tsx, web/e2e/nav.spec.ts, web/e2e/project.spec.ts, web/e2e/project-charter.spec.ts, web/e2e/project-history.spec.ts, web/e2e/routes.spec.ts, web/e2e/a11y.spec.ts, web/e2e/axe.spec.ts, web/e2e/budget.spec.ts, web/e2e/fake.spec.ts, web/e2e/markdown.spec.ts, web/e2e/w4-lazy.spec.ts, web/e2e/w5-lazy.spec.ts, web/scripts/check-size.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: key-named project URLs with explicit not-found. Design C2, C6, C7 (Projects dest only), delivery row P2. Findings F4 (project side), F6, F7 (project), F11. Requirements R1.4-R1.6, R2, R5.1, R7.2, R7.4, R7.5 (Projects list), R9.5.
  - Routes (`routes.ts`): `projects` `/projects`, `project` `/projects/:key`, `project-legacy` `/project`. `PARAM.key = /^[A-Za-z0-9._~%-]{1,256}$/`. `Route.nav` value `project` → `projects`, `PREFETCH` keys follow. `/projects` and `/projects/:key` load lazily via `lazyPage`; `ProjectsList.tsx` and `LegacyProject.tsx` live in the project chunk.
  - `ProjectPage`: key from route param, `decodeURIComponent` in try; decode error or no exact match → "Project not found" + link to `/projects`. Picker `navigate(..., push)`. `?t=` tab kept on reload. Title `<name> · Pernix` set in an effect once the row resolves. Leave guard compares `/projects/<key>`. Disabled `why` shown once as visible `<p>` above the action row on desktop and mobile, `title` kept. "Open on the board": 0 items → text "No items in this project yet", else `Link` to `/board?project=<key>`. Drop the `save` import from `board/filters`.
  - `ProjectsList`: rows by name, `Link` to `/projects/<encoded key>`, item count by name, empty text "No Orca projects yet".
  - `LegacyProject`: `/project` without `p` → `replace` `/projects` immediately. `/project?p=v` after rows load → `replace` `/projects/<k>`, `k` = row with key `v`, else `projectKey(v)`, else `v` (not found).
  - Nav `DESTS` in `TabBar.tsx`/`TopBar.tsx`: Projects `/projects` replaces Project.
  - Crumbs in `Header.tsx`/`FormPage.tsx` retarget to `/projects/<key>`.
  - `check-size.mjs`: rename `/project` cap and route file map to `/projects/:key`, add `/projects`, both at measured size; caps raise only to measured size, logged in `web/scripts/check-size.mjs` header, old and new bytes in the PR body; any raise beyond measured → ask coordinator (foreman call).
  - Tests: update unit and e2e specs in Files that hit `/project` or the Project nav label. Add to `nav.spec.ts`: F1 retargeted to `/projects/orca-1`, F4 (project), F6 (`/projects/nope` not found, `/project?p=` redirects), F7 (project disabled reason visible on `orca-2`, `zeta-empty` empty text), F11 (title). `axe.spec.ts`: add `/projects`, `/projects/orca-1`, `/projects/nope`. Each new case fails on `b58bd25d` behaviour.
  - Acceptance: `pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` (size check) in `web/`, each under a hard timeout; headless `pnpm e2e` against fake daemon `web/e2e/fake` (never live daemon or Orca) for every e2e spec in Files.

- [x] 3 P3: board state in the URL, Back restores scroll and view
  - Deps: 2
  - Files: web/src/router.ts, web/src/router.test.ts, web/src/board/query.ts, web/src/board/query.test.ts, web/src/board/filters.ts, web/src/board/filters.test.ts, web/src/board/BoardPage.tsx, web/src/board/Column.tsx, web/src/board/FilterMenu.tsx, web/src/board/FilterSheet.tsx, web/src/board/FilterBar.tsx, web/src/board/board.test.tsx, web/src/board/filterbar.test.tsx, web/src/form/FormPage.tsx, web/src/form/page.test.tsx, web/e2e/nav.spec.ts, web/e2e/filters.spec.ts, web/e2e/board.spec.ts, web/scripts/check-size.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: URL is the source of board filters; Back restores where you were. Design C1 (`replaceQuery`, `useRemembered`, scroll save/restore), C3, C4, data model `history.state` and Board query, delivery row P3. Findings F2, F4 (board), F5. Requirements R3, R4, R7.5 (board).
  - Router (`router.ts`): on push, `replaceState` the leaving entry with `scroll: [scrollX, scrollY]` and `view` from registered getters, then push (still scrolls to top). `replaceQuery(search)`: `replaceState` keeping state, `url.set`, no focus move, no scroll. `useRemembered(name, get)`. popstate skips `scrollTo(0,0)` and restores saved scroll once in `requestAnimationFrame` after the page effect. Guard re-push keeps `{ ...here }`.
  - New `board/query.ts`: `decode`, `encode` (stable key order, empty omitted, repeated keys), `lastQuery`, `remember` (localStorage `pernix.board.query`), `migrate` (legacy `pernix.board.filters` v1 names → keys once, then remove; drop when no match). Remove `load`/`save`/`prune` from `filters.ts`; `FormPage.tsx` stops importing `load` (read the board query instead, same purpose). `Filters.projects` holds keys; `applyFilters` matches by names resolved from keys via `system.projects`.
  - `BoardPage`: filters/status from `useRoute().url`; changes and mobile status → `replaceQuery(encode(...))` + `remember`. Bare `/board`: stored query → `replaceQuery` before filters render, else legacy migrate. Unknown values stay applied, 0 matches, message names the value + "Clear filters". Single project with 0 items → "No items in <name>" + "Clear filter". Loading state while `system` is null with a project filter. `Column` "Show more" lifted to `expanded: Set<Status>`, remembered with `scrollLeft` via `useRemembered("board", ...)`.
  - Tests: `query.test.ts` (round trip, multi-values, unknown kept, unknown status, migrate name/no match/ambiguous), router tests (snapshot on push, popstate no scrollTo, `replaceQuery` keeps state and focus), board/filterbar tests for URL filters. `nav.spec.ts`: F2 desktop and mobile 390x844 (status column, card count, `scrollLeft`, window scroll after Back), F4 board key, F5 (unknown filter named, no pruning). Each fails on `b58bd25d` behaviour.
  - Size: `router.ts` and board modules are entry. No new static import into the entry graph (`query.ts` is new: ask the coordinator with numbers before adding it to the entry graph, or before any entry raise). Removal of `load`/`save`/`prune` offsets part. Size: caps raise only to measured size, logged in `web/scripts/check-size.mjs` header, old and new bytes in the PR body; any raise beyond measured → ask coordinator (foreman call).
  - Acceptance: `pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` (size check) in `web/`, each under a hard timeout; headless `pnpm e2e` against fake daemon `web/e2e/fake` (never live daemon or Orca) for `nav.spec.ts`, `filters.spec.ts`, `board.spec.ts`, `board-height.spec.ts`, `drag.spec.ts`, `form-create.spec.ts`.

- [x] 4 P4: active nav by origin, breadcrumb hierarchy, Back control
  - Deps: 3
  - Files: web/src/router.ts, web/src/router.test.ts, web/src/routes.ts, web/src/shell/Shell.tsx, web/src/shell/TabBar.tsx, web/src/shell/TopBar.tsx, web/src/shell/MobileHeader.tsx, web/src/shell/shell.test.tsx, web/src/item/Header.tsx, web/src/item/item.test.tsx, web/src/form/FormPage.tsx, web/src/form/page.test.tsx, web/e2e/nav.spec.ts, web/scripts/check-size.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: one rule for active nav and breadcrumbs. Design C1 (`useNav`, `goBack`, `nav` in pushed state), C2 (`nav: "origin"`), C7 active rule, C8 except `Details.tsx`, delivery row P4. Findings F3, F10. Requirements R5.2-R5.7.
  - Router: push writes `nav: currentNav()` into the new entry. `useNav(route)`: `"origin"` → `history.state?.nav ?? null`, else `route.nav`. `goBack(fallback)`: `history.state?.px` → `history.back()`, else `navigate(fallback)`; replaces `back()` in `MobileHeader.tsx`.
  - Routes: item, item-tab, item-edit, item-new, annotate get `nav: "origin"`.
  - `Shell` passes `useNav(route)` as `active` to `TopBar` and `TabBar`. Deep load of an item/form route → no nav active.
  - Crumbs (`Header.tsx`, `FormPage.tsx`): `Projects` `/projects` > project name `/projects/<key>` (plain text when `projectKey` null) > item id | "New item". Board crumb removed. Desktop: labelled `IconButton` "Back" before the breadcrumb, `goBack("/board?project=<key>")`, `/board` when key unknown. Mobile Back same rule. Mobile item header: project name as `Link` to `/projects/<key>` under the title. Do not touch `web/src/item/Details.tsx` (coord 7).
  - Tests: router tests (`useNav` origin and deep load, `goBack` fallback), shell tests (exactly one `aria-current="page"`), item/form crumb tests. `nav.spec.ts`: F3 (item from Needs you keeps Needs you active; deep load none active), F10 (crumbs, desktop Back, mobile project link at 390x844). Each fails on `b58bd25d` behaviour.
  - Size: router, routes, shell, `Header.tsx` are entry or item-route modules. No new static import. Size: caps raise only to measured size, logged in `web/scripts/check-size.mjs` header, old and new bytes in the PR body; any raise beyond measured → ask coordinator (foreman call). Ask with numbers before an entry raise.
  - Acceptance: `pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` (size check) in `web/`, each under a hard timeout; headless `pnpm e2e` against fake daemon `web/e2e/fake` (never live daemon or Orca) for `nav.spec.ts`, `item.spec.ts`, `needs.spec.ts`, `form-create.spec.ts`, `form-edit.spec.ts`, `form-guard.spec.ts`, `a11y.spec.ts`, `axe.spec.ts`.

- [x] 5 P5: Settings page, avatar Settings, System health only
  - Deps: 4
  - Files: web/src/system/SettingsPage.tsx, web/src/system/poll.ts, web/src/system/SystemPage.tsx, web/src/system/Limit.tsx, web/src/system/Limit.test.tsx, web/src/system/system.css, web/src/routes.ts, web/src/router.test.ts, web/src/pages/pages.test.tsx, web/src/shell/AvatarMenu.tsx, web/src/shell/shell.test.tsx, web/e2e/nav.spec.ts, web/e2e/settings.spec.ts, web/e2e/limit.spec.ts, web/e2e/system.spec.ts, web/e2e/a11y.spec.ts, web/e2e/axe.spec.ts, web/e2e/budget.spec.ts, web/e2e/fake.spec.ts, web/e2e/form-create.spec.ts, web/scripts/check-size.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: settings off the status page. Design C9, C7 (avatar Settings item and active state), C2 (`settings` route, System title), delivery row P5. Findings F7 (limit), F8, F11 (System title). Requirements R5.2 (settings), R6, R7.3.
  - New lazy route `settings` `/settings` (nav `null`, header `root`) rendering `Limit`, `AutoMergeDefault`, `AutoApproveDefault` unchanged in behaviour. Move `usePoll` from `SystemPage.tsx` to `system/poll.ts`, shared by both pages. `SystemPage` drops the setting controls and limit hint. `/system` title `System · Pernix`.
  - `Limit`: writable and value unchanged → visible hint "Change the value to save".
  - `AvatarMenu`: item "Settings" → `navigate("/settings")`; avatar button `aria-current="page"` and active class on route `settings`.
  - `check-size.mjs`: add `/settings` cap at measured size, `/system` to measured; caps raise only to measured size, logged in `web/scripts/check-size.mjs` header, old and new bytes in the PR body; any raise beyond measured → ask coordinator (foreman call).
  - Tests: `Limit.test.tsx` hint, shell avatar test, route/page tests. Move setting cases in e2e specs from `/system` to `/settings`. F8 cases in `settings.spec.ts`, F7 limit and F11 title cases in `nav.spec.ts`. `axe.spec.ts`: add `/settings`. Each new case fails on `b58bd25d` behaviour.
  - Acceptance: `pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` (size check) in `web/`, each under a hard timeout; headless `pnpm e2e` against fake daemon `web/e2e/fake` (never live daemon or Orca) for every e2e spec in Files plus `theme.spec.ts`.

- [x] 6 P6: mobile item tabs History and Assignments
  - Deps: 5
  - Files: web/src/item/ItemPage.tsx, web/src/item/item.test.tsx, web/e2e/nav.spec.ts, web/scripts/check-size.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: every item tab reachable on mobile. Design C10, delivery row P6. Finding F9. Requirements R8.
  - One tab list for both platforms: Overview, Docs, Threads, Reports, History, Assignments (`Tabs` scrolls horizontally at 390 px). Mobile `assignments` uses the lazy assign panel (drop `&& !mobile`). Mobile `history` renders the already-imported `HistoryList`. Overview content unchanged.
  - Tests: item test for the mobile tab list. `nav.spec.ts` F9 at 390x844: `/items/:id/history` and `/items/:id/assignments` show the matching tab active and its panel. Fails on `b58bd25d` behaviour.
  - Size: `ItemPage.tsx` is entry-loaded (standards). No new static import. Size: caps raise only to measured size, logged in `web/scripts/check-size.mjs` header, old and new bytes in the PR body; any raise beyond measured → ask coordinator (foreman call). Ask with numbers before an entry raise.
  - Acceptance: `pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` (size check) in `web/`, each under a hard timeout; headless `pnpm e2e` against fake daemon `web/e2e/fake` (never live daemon or Orca) for `nav.spec.ts`, `item.spec.ts`, `assign.spec.ts`, `move-mobile.spec.ts`.

- [x] 7 P7: Details Project link (GATED: external, Details.tsx PR #P146)
  - Deps: 6
  - Files: web/src/item/Details.tsx, web/src/item/item.test.tsx, web/e2e/nav.spec.ts, web/scripts/check-size.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - GATE (RL3, foreman ruling): coordinator dispatches only after the other worker's Details.tsx PR #P146 has merged and the coordinator unblocks this coord. Worker: before editing, confirm `web/src/item/Details.tsx` on your base contains the #P146 change; if not, stop and ask.
  - Purpose: Details panel Project value links to the project. Design C8 (Details), delivery row P7. Finding F10 (Details). Requirement R5.8.
  - Project value in `Details.tsx` → `Link` to `/projects/<encoded key>` via `projectKey`; plain text when key is `null`.
  - Tests: item unit test for the link and the plain-text case. `nav.spec.ts` F10 Details case at 1440x900: click the Project value of a `pernix-e2e-sandbox` item, land on `/projects/orca-1` with heading `pernix-e2e-sandbox`. Fails on `b58bd25d` behaviour.
  - Size: item route module. No new static import. Size: caps raise only to measured size, logged in `web/scripts/check-size.mjs` header, old and new bytes in the PR body; any raise beyond measured → ask coordinator (foreman call).
  - Acceptance: `pnpm typecheck`, `pnpm lint`, `pnpm test`, `pnpm build` (size check) in `web/`, each under a hard timeout; headless `pnpm e2e` against fake daemon `web/e2e/fake` (never live daemon or Orca) for `nav.spec.ts`, `item.spec.ts`.
