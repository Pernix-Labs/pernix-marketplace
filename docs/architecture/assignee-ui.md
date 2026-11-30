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
| DAG override, revoke | `item/Header.tsx`, `item/confirm.tsx`, `item/ConfirmDialog.tsx` | Header actions from `humanActions`: `dag` (Override, danger) on a writable in-progress spec item at the DAG cap, `revoke` (Take back merge approval, secondary) while `pr.permission` is set and `pr.merged` is null. Gesture-loaded confirm kinds `dag` (reason plus one radio per escalated live coord, sends the DAG override, refusals through `dagText`) and `revoke` (sends `revoke-merge`, refusals through `ruleText`). One Idempotency-Key per opening. |
| Board drop | `move/flow.ts`, `move/needs.ts` | A move whose `needs.assignee` is set sends `request-start` and leaves the card in Planned. |
| Liveness | `ui/Assignee.tsx`, `assign/model.ts` | Dot and sr-only word for `working`, `idle`, `blocked`, `gone`. No dot for `unknown`. `livenessLine`, `endText`, `attempts`. `assigneeName` is the visible name, also used by board `cardName`. Avatar initial and `ui/DocPips.tsx` R/D/T letters are CSS `::before` from `data-i`, not DOM text. |
| Assignments | `assign/AssignTab.tsx` | Start card, You hold this item, Current assignment, Assignment history, empty state. Desktop tab, mobile panel after Overview. Last push shows the sha plus age from `pushedAt` when present. |
| Tasks progress | `docs/DocHead.tsx` | " · <approved> of <total> done" from `view.dag`. Ticked boxes are ignored. |
| Needs you | `needs/model.ts`, `needs/bulk.ts`, `needs/NeedsPage.tsx` | `needsGroups` over `waiting-human` flags, oldest first. Bulk `grant-merge` per id with page-local 5 s Undo (`revoke-merge`). Confirm chunk loads on the gesture through `loader`. |
| Project | `project/ProjectPage.tsx`, `project/useProject.ts`, `project/api.ts`, `project/{Charter,Rulings,Context}.tsx`, `project/text.ts` | Repos and Items by status from `live.system` and `live.board`. Charter, rulings and context from `GET /api/project?project=<name>` (`useProject`); writes through `POST /api/project/commands` with one Idempotency-Key per opening, then reread. `client/stream.ts` turns the `event: project` frame into a window `px-project` event; `useProject` rereads on a frame for its own name and on resync, latest read wins. `?p=` picks the project. Desktop columns, mobile tabs. Writes disabled when offline or no member repo is open. |
| Project lazy parts | `project/CharterEditor.tsx`, `project/dialogs.tsx`, `project/History.tsx`, `item/ConfirmDialog.tsx` | Loaded on the gesture through `loader`. `CharterEditor`: Write/Preview, Save sends `base` and `resolves`, stale save keeps the draft beside the current version, a new conflict blocks Save. `dialogs`: `AddRuling`, `AddContext`. `History` pages `GET /api/project/history` with `before`, rereads the first page on a frame only while no more page is loaded, else offers Reload history. Retire ruling and remove context use `ConfirmDialog`. |
| System status | `system/model.ts`, `system/SystemPage.tsx`, `system/Limit.tsx`, `system/AutoMergeDefault.tsx`, `system/FootprintFooter.tsx`, `system/footprint.ts` | Polls `GET /api/system` every 5 s while visible and focused. Daemon (with `daemon.host`), Orca (with `socket` and `terminalsWithItems` when present), Sync, In-progress limit, Auto Merge default, Auto Approve default, Repos (with the CI line) cards, banners, Copy report. `Limit` sets `PUT /api/limit` after a gesture-loaded confirm. `AutoMergeDefault` reads and sets `GET`/`PUT /api/settings/auto-merge` (H only). `AutoApproveDefault` (same file, same card) reads and sets `GET`/`PUT /api/settings/auto-approve` (H only). `FootprintFooter` (text in `system/footprint.ts`, same chunk) renders `SystemStatus.footprint` below the repos: CPU, Memory, Idle tick, In memory rows against the served limits, caution colour plus "Over target" text, one slowed or restored rate line, lines appended to Copy report. Absent `footprint` renders nothing. |
| Text | `text/rules.ts` (entry), `text/pre.ts`, `text/flags.ts` | Refusal, precondition and flag texts for start, limit, matrix and DAG cap. |

## Chunks and entry budget

`web/scripts/check-size.mjs` caps gzip size of the entry (`ENTRY_BUDGET` 41085), each lazy group (`CAPS`) and each route (`ROUTE_CAPS`, default `ROUTE_BUDGET` 53248). The entry measured 41076 B of 41085 after docs/specs/2026-11-29-footprint-soak, 9 B under budget. Steps per commit in the web-w5 [closeout](../specs/2026-11-29-web-w5/closeout.md) section 2 and the footprint-soak [closeout](../specs/2026-11-29-footprint-soak/closeout.md) section 2.

- **Entry graph.** `pages/lazy.tsx`, `routes.ts`, `text/rules.ts`, `move/flow.ts`, `client/stream.ts`, `ui/Assignee.tsx` and the nav are on the entry. A new static import from any entry-loaded module grows the entry.
- **Dep lists.** Each lazy `import()` in an entry module compiles to a `__vite__mapDeps` list of chunk names in the entry. A new shared chunk split under a lazy page adds names to that list and costs entry bytes even though no code moves. This spec paid 329 B this way.
- **Shared chunks.** Rollup splits modules used by more than one lazy page into shared chunks: `assign/Pickers.tsx` with `assign/matrix.ts` (`FormPage`, `AssignTab`), `client/assign.ts`, `ui/Select.tsx`, `system/model.ts`.
- **Known duplication kept for size.** The matrix notice copy is duplicated in `system/model.ts` instead of importing `assign/matrix.ts`, pinned equal by `system/model.test.ts`. `NeedsPage` keeps the literal "Couldn't open." instead of importing `docs/text.ts`. `NeedsPage` `Check` forks `ui/Checkbox.tsx` to add `indeterminate` and a hidden label (DV21). Two day-time formatters, `assign/model.ts` `dayTimeText` and a local copy in `system/model.ts` (DV22). The item Auto Merge menu rows in `item/approvals.tsx` repeat the form's `mergeOptions` (`form/text.ts`), pinned equal by `item/approvals.test.tsx` (auto-merge-default F8). `project/text.ts` `whoText` and `dayTime` copy `actorText` and `dayTimeText`, pinned by a vitest (web-w5 DV14).

## Seams

`web/src/seams.test.ts` holds each piece of logic in one module. Entry changed here: "system projects lookup" (home `text/labels.ts`) allows `project/ProjectPage.tsx` for the project switcher. The "agent/model suggestions from board entries" seam is gone with `form/agents.ts`.

## Limits

- No UI for the Steps checklist (no route) or charter image upload (no project attachment route).
- Project page shows own-login data only. After an Orca project rename the new name shows no project data until written there ([project store](project-store.md) limits).
- A losing charter conflict that lands between the pre-save read and the POST is not caught (web-w5 DV2, FU1).
- Needs you Undo ends when the page unmounts.
- The System page is the only In-progress limit control.
