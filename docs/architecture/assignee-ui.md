# Assignee UI

Web side of [assignee start](assignee-start.md): agent matrix pickers, start controls, liveness, the Assignments panel, Tasks progress from DAG state, and the Needs you, Project and System status pages. All under `web/src/`. Every read and write goes through existing daemon routes. This spec added no route.

Spec: [2026-11-28-assignee-ui](../specs/2026-11-28-assignee-ui/requirements.md), shipped state in its [closeout](../specs/2026-11-28-assignee-ui/closeout.md).

## Components

| Component | Where | Role |
|---|---|---|
| Lazy pages | `pages/lazy.tsx` (entry) | `loader(imp)` -> `{ load, prefetch }`: memoised import, memo cleared on rejection, prefetch once, failure swallowed. `lazyPage(imp, pick, { skeleton, failed })` adds `Route`: skeleton, `ItemLoadError` with Retry, or the page. `PageSkeleton`, `useSkeletonFocus`, `takeSkeletonFocus`. |
| Page loaders | `routes.ts`, `item/lazy.tsx`, `form/lazy.tsx` | `lazyPage` instances: `/needs-you`, `/project`, `/system`, `ItemRoute`, `FormRoute`. `PREFETCH` per nav key runs on pointerenter and focus of a nav link (`TopBar` through `NavItem` `onIntent`, `TabBar` directly). |
| Item parts | `item/panels.tsx` | `part(name, imp)` = `loader` plus a name. `assign` part loads `assign/AssignTab.tsx`. `useGesture` loads a part on the gesture. |
| Matrix | `assign/matrix.ts`, `assign/Pickers.tsx`, `client/assign.ts` | Pure `lists`, `notice`, `agentChange`, `modelChange` over `AgentMatrixView`. `MatrixPickers` (agent, model, effort `Select`s, notice, read error with Retry). `useMatrix` reads `GET /api/agents` once per mount. Rendered by the form Who panel and the Assignments Start card. |
| Start controls | `item/Header.tsx`, `item/Notice.tsx` | `startAction(v)` -> `start`, `restart` or `null`. Sends `request-start`. Notice arms for terminal gone, start request (Cancel request -> `cancel-start-request`), DAG cap. |
| Board drop | `move/flow.ts`, `move/needs.ts` | A move whose `needs.assignee` is set sends `request-start` and leaves the card in Planned. |
| Liveness | `ui/Assignee.tsx`, `assign/model.ts` | Dot and sr-only word for `working`, `idle`, `blocked`, `gone`. No dot for `unknown`. `livenessLine`, `endText`, `attempts`. |
| Assignments | `assign/AssignTab.tsx` | Start card, You hold this item, Current assignment, Assignment history, empty state. Desktop tab, mobile panel after Overview. |
| Tasks progress | `docs/DocHead.tsx` | " · <approved> of <total> done" from `view.dag`. Ticked boxes are ignored. |
| Needs you | `needs/model.ts`, `needs/bulk.ts`, `needs/NeedsPage.tsx` | `needsGroups` over `waiting-human` flags, oldest first. Bulk `grant-merge` per id with page-local 5 s Undo (`revoke-merge`). Confirm chunk loads on the gesture through `loader`. |
| Project | `project/ProjectPage.tsx` | Reads `live.system` and `live.board` only. Repos and Items by status cards. `?p=` picks the project. |
| System status | `system/model.ts`, `system/SystemPage.tsx`, `system/Limit.tsx`, `system/AutoMergeDefault.tsx` | Polls `GET /api/system` every 5 s while visible and focused. Daemon, Orca, Sync, In-progress limit, Auto Merge default, Auto Approve default, Repos (with the CI line) cards, banners, Copy report. `Limit` sets `PUT /api/limit` after a gesture-loaded confirm. `AutoMergeDefault` reads and sets `GET`/`PUT /api/settings/auto-merge` (H only). `AutoApproveDefault` (same file, same card) reads and sets `GET`/`PUT /api/settings/auto-approve` (H only). |
| Text | `text/rules.ts` (entry), `text/pre.ts`, `text/flags.ts` | Refusal, precondition and flag texts for start, limit, matrix and DAG cap. |

## Chunks and entry budget

`web/scripts/check-size.mjs` caps gzip size of the entry (`ENTRY_BUDGET` 40960), each lazy group (`CAPS`) and each route (`ROUTE_CAPS`, default `ROUTE_BUDGET` 53248). The entry measured 40926 B of 40960 after docs/specs/2026-11-29-auto-approve-default, 34 B under budget (foreman msg_1ee970d7f15e).

- **Entry graph.** `pages/lazy.tsx`, `routes.ts`, `text/rules.ts`, `move/flow.ts`, `ui/Assignee.tsx` and the nav are on the entry. A new static import from any entry-loaded module grows the entry.
- **Dep lists.** Each lazy `import()` in an entry module compiles to a `__vite__mapDeps` list of chunk names in the entry. A new shared chunk split under a lazy page adds names to that list and costs entry bytes even though no code moves. This spec paid 329 B this way.
- **Shared chunks.** Rollup splits modules used by more than one lazy page into shared chunks: `assign/Pickers.tsx` with `assign/matrix.ts` (`FormPage`, `AssignTab`), `client/assign.ts`, `ui/Select.tsx`, `system/model.ts`.
- **Known duplication kept for size.** The matrix notice copy is duplicated in `system/model.ts` instead of importing `assign/matrix.ts`, pinned equal by `system/model.test.ts`. `NeedsPage` keeps the literal "Couldn't open." instead of importing `docs/text.ts`. `NeedsPage` `Check` forks `ui/Checkbox.tsx` to add `indeterminate` and a hidden label (DV21). Two day-time formatters, `assign/model.ts` `dayTimeText` and a local copy in `system/model.ts` (DV22). The item Auto Merge menu rows in `item/approvals.tsx` repeat the form's `mergeOptions` (`form/text.ts`), pinned equal by `item/approvals.test.tsx` (auto-merge-default F8).

## Seams

`web/src/seams.test.ts` holds each piece of logic in one module. Entry changed here: "system projects lookup" (home `text/labels.ts`) allows `project/ProjectPage.tsx` for the project switcher. The "agent/model suggestions from board entries" seam is gone with `form/agents.ts`.

## Limits

- No UI yet for project charter, rulings and context, the DAG cap override, host name, terminal count, socket path or push time. Their routes and fields exist ([project store](project-store.md)), the UI is W5. Footprint and steps have no route. List in the project-store closeout, sections 4 and 9.
- Needs you Undo ends when the page unmounts.
- The System page is the only In-progress limit control.
