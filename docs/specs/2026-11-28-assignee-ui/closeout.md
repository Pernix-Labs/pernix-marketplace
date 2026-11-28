Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-28-assignee-ui

Spec branch head at closeout: `7bae0a1` (tasks 1-9 merged, coord 5 rework 1 merged). Base: main `465dbd5`. Sources: requirements.md, design.md (Testing Strategy "Requirement-to-test plan", Deviations DV1-DV11, Designed but not built, Gate rulings), [journal.md](./journal.md), `git log 465dbd5..7bae0a1`, `web/scripts/check-size.mjs` at `7bae0a1`, and the coordinator's closeout inputs (msg_4535d0f0a25a).

## 1. Requirement to test

Every test name below was found with `grep -nF '<name>' <file>` at `7bae0a1`. Names built from a template literal or `test.each` are quoted by their fixed text. Paths are relative to `web/`.

| Criterion | Tests (file: name) |
|---|---|
| R1.1 | `src/pages/pages.test.tsx`: "root page shells show their title and no placeholder text"; `e2e/routes.spec.ts`: "every R2.1 path loads directly into shell + its page + title"; `e2e/w4-lazy.spec.ts`: ": a held chunk shows the skeleton with the page title" |
| R1.2 | `src/pages/pages.test.tsx`: "no route renders placeholder text; root pages start as their skeleton (R1.2)" |
| R1.3 | `e2e/w4-lazy.spec.ts`: ": a failed chunk shows Can't load this page; Retry renders it", "Assignments panel: a failed chunk shows its error; Retry renders the panel"; `src/pages/pages.test.tsx`: "memoises the import; a rejection clears the memo so the next load fetches again" |
| R1.4 | `src/shell/shell.test.tsx`: "mobile=%s: each destination link prefetches its page", "NavItem wires onIntent to pointerenter and focus"; `e2e/w4-lazy.spec.ts`: " nav link prefetches its chunk once"; `src/pages/pages.test.tsx`: "prefetch loads once and swallows failure" |
| R2.1 | `src/assign/matrix.test.ts`: "agents and models in Orca order, labels from Orca"; `e2e/pickers.spec.ts`: "read normally: Orca order, no notice, resets on agent and model change" |
| R2.2 | `src/assign/matrix.test.ts`: "agent change resets model and effort", "model change keeps the effort only when the new model lists it", "efforts are the chosen model's list exactly, after the no-effort option", "a model without efforts offers none" |
| R2.3 | `src/assign/matrix.test.ts`: "an agent without models is agent-only and the create body sends null model and effort"; `src/form/state.test.ts`: "agent-only agent (DS2) -> edit-agent-model with a null model, effort cleared"; `e2e/pickers.spec.ts`: "agent-only agent: model and effort fixed, create sends null" |
| R2.4 | `src/assign/matrix.test.ts`: "recommended adds the helper only: order, default and selection unchanged"; `e2e/pickers.spec.ts`: "recommended marker: in the option's name only, never preselected" |
| R2.5 | `src/assign/matrix.test.ts`: "nothing when read from Orca normally", "each degraded source says what still works, with the daemon reason verbatim", "no output names the source mode"; `e2e/pickers.spec.ts`: "plain reason with the daemon's text, no mode name" |
| R2.6 | `src/assign/matrix.test.ts`: "a saved value Orca no longer lists is prepended with the CL4 helper"; `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)"; `e2e/pickers.spec.ts`: "saved values Orca no longer lists stay current with CL4" |
| R2.7 | `e2e/assign.spec.ts`: "Start card edits send edit-agent-model and edit-effort (R2.7)", "Start -> request-start; banner, busy Start and locked pickers come from the daemon's view" |
| R2.8 | `src/form/page.test.tsx`: "before the agent list is read, Agent, Model and Effort show the saved values read-only (DS2)"; `e2e/pickers.spec.ts`: "read error: Retry, saved values read-only meanwhile, typed values kept" |
| R3.1 | `src/item/header-actions.test.tsx`: "startAction cases", "Start is the first Primary; Move to… and Edit stay (DV8)"; `e2e/assign.spec.ts`: "Ready to start: Start first Primary, Start card with pickers and caption, empty history" |
| R3.2 | `src/item/header-actions.test.tsx`: "Start sends request-start; network loss retries once with the same key; 200 sets the view"; `e2e/assign.spec.ts`: "Start -> request-start; banner, busy Start and locked pickers come from the daemon's view" |
| R3.3 | `src/item/item.test.tsx`: "start request: Info, agent · model, Cancel request", "CL7: no model names the agent only"; `src/item/header-actions.test.tsx`: "busy and disabled while a start request is set"; `e2e/assign.spec.ts`: "CL7: no model, the banner names the agent only" |
| R3.4 | `e2e/assign.spec.ts`: "Cancel request sends cancel-start-request; the banner clears from the answer" |
| R3.5 | `src/move/flow.test.ts`: "needs.assignee is allowed with the start hint on every targets path (DS8)", "choosing an assignee-needing target sends request-start without optimistic paint"; `src/move/needs.test.ts`: "an assignee need sends request-start and opens no dialog (DS8)"; `src/move/move.test.tsx`: "an assignee-needing target is an allowed row with the start hint (DS8)"; `e2e/drag-start.spec.ts`: " sends request-start; the card stays Planned", "Move to: the In Progress row shows the start hint and sends request-start" |
| R3.6 | `src/item/header-actions.test.tsx`: "terminal gone: Request restart (Primary) and Drop assignment (Secondary)", "Request restart sends request-start; announces CL8"; `src/item/item.test.tsx`: "terminal gone: Error, agent name, heartbeat time, Open History", "liveness gone without the flag, and the flag without liveness, both raise it"; `e2e/assign.spec.ts`: "Terminal gone: Error banner, Request restart sends request-start", "Drop assignment opens the Move back to Planned confirm" |
| R3.7 | `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)"; `src/item/header-actions.test.tsx`: "refusal: toast and announcement with the seam text, view unchanged"; `e2e/assign.spec.ts`: "nothing-held: No start request to cancel; the banner stays" |
| R3.8 | `e2e/assign.spec.ts`: "SSE updates banner, buttons and cards without reload" |
| R4.1 | `src/ui/atoms.test.tsx`: ": dot on the avatar and the state word for screen readers", "live unknown or absent: no dot, no state word (DV11)", "dot colours come from the design tokens"; `src/board/board.test.tsx`: "liveness dot per state on the card assignee; none when unknown or absent (R4.1)"; `e2e/board.spec.ts`: "liveness dot per state on agent cards; none for unknown (R4.1, DV11)" |
| R4.2 | `src/assign/model.test.ts`: ": short handle, state word, age since"; `src/item/item.test.tsx`: "open assignment: live dot state and liveness line"; `e2e/assign.spec.ts`: "Working: current assignment card and history, newest first", "Heartbeat: gone reads <HH:MM>, <age> ago as in the 08 frame; working shows the age" |
| R4.3 | `e2e/assign.spec.ts`: "Agent blocked on you: Waiting on you flag and blocked liveness", "Agent blocked on you: the Waiting on you flag shows its age (R4.3)" |
| R4.4 | `src/assign/model.test.ts`: "Orca not answering: last value plus CL12 suffix"; `e2e/assign.spec.ts`: "Orca not answering: the line keeps the last value with its age" |
| R4.5 | `src/assign/model.test.ts`: "unknown or absent: CL11, no state word"; `src/item/item.test.tsx`: "no open assignment: no line, no dot" |
| R5.1 | `src/assign/model.test.ts`: "numbered oldest = 1, listed newest first"; `e2e/assign.spec.ts`: "Working: current assignment card and history, newest first" |
| R5.2 | `src/assign/model.test.ts`: "CL45 per end reason" |
| R5.3 | `e2e/assign.spec.ts`: "Ready to start: Start first Primary, Start card with pickers and caption, empty history" |
| R5.4 | `e2e/assign.spec.ts`: "Done: read-only, history stays" |
| R6.1 | `e2e/assign.spec.ts`: "You hold this item: card with logins and body, no Start card" |
| R6.2 | No test: not built (Q8 O1, DV5). See section 4. |
| R7.1 | `src/system/model.test.ts`: "12 Healthy cards"; `e2e/system.spec.ts`: "12 Healthy: header, cards, limit card, repos, no banner and no Agent list row" |
| R7.2 | `src/system/model.test.ts`: "limitValue: 1..=99 whole numbers only (R7.2, CL17)"; `e2e/limit.spec.ts`: "field: numeric input, helper, range errors keep Set limit off (R7.2, CL15, CL17)", "D10: no PUT before confirm, old value until the 200, then the returned view" |
| R7.3 | `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)"; `e2e/limit.spec.ts`: "refusal actor-not-allowed override reads as the limit seam text (CL18)", "refusal bad-request shows the range error under the field (R7.3)" |
| R7.4 | `src/text/flags.test.ts`: "capacity names the in-progress limit, with count/limit when known (D5)"; `src/text/pre.test.ts`: "matrix and limit precondition texts (R12.1, R12.3)"; `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)"; `e2e/assign.spec.ts`: "CL10: a capacity-blocked Start card names the in-progress limit (R7.4)" |
| R7.5 | `e2e/system.spec.ts`: "poll (design gate ruling): every 5 s while visible and focused; none after hide or blur; resumes on return". Gap: no test changes `inProgress` between two reads and asserts the new count/limit; the card renders each read's `SystemStatus.inProgress` (see section 7, FU5). |
| R8.1 | `src/docs/docs.test.tsx`: "Tasks record ends with the DAG count; none without dag; other docs never count"; `e2e/tasks-progress.spec.ts`: "04: Tasks record shows the DAG count and updates live on a dag event" |
| R8.2 | `e2e/tasks-progress.spec.ts`: "04: Tasks record shows the DAG count and updates live on a dag event" |
| R8.3 | `src/docs/docs.test.tsx`: "Tasks record ends with the DAG count; none without dag; other docs never count" |
| R8.4 | `src/docs/docs.test.tsx`: "ticked boxes never count and the rendered markdown is unchanged" (Q5 O1: nothing added for `lost` / `escalated`; escalation surfaces as the dag-cap banner, R8.5) |
| R8.5 | `src/text/flags.test.ts`: "dag-cap names escalated coords in document order (CL19)"; `src/item/item.test.tsx`: "dag cap: Warning naming escalated coords (CL19, CL20)"; `e2e/tasks-progress.spec.ts`: "dag-cap banner names the escalated coord with the foreman body and no override" |
| R8.6 | `src/text/rules.test.ts`: "dag-incomplete names open coords in document order, approved and removed left out (CL21)"; `src/text/pre.test.ts`: "matrix and limit precondition texts (R12.1, R12.3)" (`dag-complete` text); `e2e/tasks-progress.spec.ts`: "move to Code Review refused with dag-incomplete names the open coords" |
| R8.7 | No test: not built (Q2 O1, DV2). See section 4. |
| R9.1 | `src/needs/model.test.ts`: "the five waiting-human reasons", "each item once, under its oldest waiting-human reason", "groups by oldest row, rows oldest first"; `e2e/needs.spec.ts`: "10 Normal: groups oldest first, merges all selected, ages, links, no command" |
| R9.2 | `e2e/needs.spec.ts`: "10 Normal: groups oldest first, merges all selected, ages, links, no command", "10 Partial selection: unselect one, the count and header follow" |
| R9.3 | `src/needs/bulk.test.ts`: "one grant per id, each with its own key"; `e2e/needs.spec.ts`: "10 Confirm: names the count and rows; Cancel sends nothing (D10)", "10 Approved + Undo: one grant per item with its own key, Undo revokes them", "DS1: the confirm chunk loads on the Approve press, the dialog opens after it, no command before confirm" |
| R9.4 | `src/needs/bulk.test.ts`: "Undo revokes the applied ids only", "expires after 5 s", "close ends Undo without the expiry callback"; `e2e/needs.spec.ts`: "10 Approved: Undo is gone after 5 s" |
| R9.5 | `src/needs/bulk.test.ts`: "per-id outcome with the refusal text"; `e2e/needs.spec.ts`: "names each refused item, keeps it selected; Undo revokes applied only" |
| R9.6 | `src/needs/model.test.ts`: "hrefs per group"; `e2e/needs.spec.ts`: "10 Normal: groups oldest first, merges all selected, ages, links, no command" |
| R9.7 | `e2e/needs.spec.ts`: "10 Empty: Nothing needs you with a link to the board" |
| R9.8 | `src/needs/model.test.ts`: "badge count equals the listed count, agent-blocked included"; `e2e/needs.spec.ts`: "live rows on SSE: new merge arrives unselected, a cleared one leaves"; `e2e/badge.spec.ts`: "badge count equals the Needs you listed count, agent-blocked included" |
| R10.1 | `src/system/model.test.ts`: "defaults to the first project by name", "syncWord: in-sync reads Synced from the newer of push and fetch, else repoText"; `e2e/project.spec.ts`: "11 Normal: first project by name, header, Repos with sync state, Items by status", "Open on the board filters the board to the project", "no items: CL41 and zero counts", "no projects: CL42" |
| R10.2 | `src/system/model.test.ts`: "?p= picks that project", "an unknown key falls back to the default"; `e2e/project.spec.ts`: "Switch project: replaces the URL, keeps board filters" |
| R10.3 | No test: not built (Q1 O1, DV1). See section 4. |
| R10.4 | `e2e/project.spec.ts`: "11 Loading: skeleton cards, no spinner", "offline: the page stays readable and has no write control" |
| R11.1 | `src/system/model.test.ts`: "12 Healthy cards", "starts at login per service manager (CL32)"; `e2e/system.spec.ts`: "12 Healthy: header, cards, limit card, repos, no banner and no Agent list row", "poll (design gate ruling): every 5 s while visible and focused; none after hide or blur; resumes on return" |
| R11.2 | `src/system/model.test.ts`: "every RepoState (CL23-CL27 and framed states)", "unavailable: not reachable, no answer since HH:MM, terminals unknown"; `e2e/system.spec.ts`: "12 Degraded: push banner + Retry push, every repo state, CI rows and one CI banner per command", "12 Orca disconnected: banner + Retry, Not reachable, no answer since, terminals unknown", "Orca too old: Needs an update with its caption" |
| R11.3 | `src/system/model.test.ts`: "every CiRecState (CL28)", "repoCells: project name, missing values, CI line", "ciBanners: one per command for auth-failed / gh-missing, repos listed (CL29)"; `e2e/system.spec.ts`: "12 Degraded: push banner + Retry push, every repo state, CI rows and one CI banner per command" |
| R11.4 | `src/system/model.test.ts`: "Agent list row only when degraded, daemon reason verbatim, never a mode name (CL5)", "the CL5 copy matches the pickers' notice for every source"; `e2e/system.spec.ts`: "Agent list row when the matrix is " |
| R11.5 | `e2e/system.spec.ts`: "12 Healthy: header, cards, limit card, repos, no banner and no Agent list row", "in-progress limit card absent without inProgress" |
| R11.6 | `src/system/model.test.ts`: "holds the shown values", "holds no token, cookie, session, install dir, journal damage, web state or repo path"; `e2e/system.spec.ts`: "Copy report copies the shown values only", "Copy report failure toast" |
| R11.7 | `e2e/system.spec.ts`: "12 Daemon unreachable: shell error page", "12 Loading: skeleton cards and Checking…" |
| R11.8 | No test: not built (Q8 O1, DV5). See section 4. |
| R12.1 | `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)"; `src/text/pre.test.ts`: "matrix and limit precondition texts (R12.1, R12.3)" |
| R12.2 | `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)" |
| R12.3 | `src/text/flags.test.ts`: "capacity names the in-progress limit, with count/limit when known (D5)"; `src/text/pre.test.ts`: "matrix and limit precondition texts (R12.1, R12.3)"; `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)" |
| R12.4 | `src/text/flags.test.ts`: "dag-cap names escalated coords in document order (CL19)"; `src/text/rules.test.ts`: "dag-incomplete names open coords in document order, approved and removed left out (CL21)" |
| R12.5 | No named test: `pnpm -C web typecheck` (`tsc`) fails on a missing arm; new switches end in `assertNever` (`src/system/model.ts`, `src/assign/model.ts`, `src/text/{rules,flags,pre}.ts`) or `satisfies never` (`src/needs/model.ts`). |
| R13.1 | `src/item/header-actions.test.tsx`: "offline: disabled with the reconnect reason"; `e2e/assign.spec.ts`: "offline disables Start, Cancel request, pickers, Request restart and Drop assignment", "another login's item: no Start; Cancel request and pickers read-only with the reason"; `e2e/limit.spec.ts`: "read-only disables Set limit with the reconnect reason (R13.1)"; `e2e/needs.spec.ts`: "offline: Approve disabled with the reconnect reason"; `e2e/project.spec.ts`: "offline: the page stays readable and has no write control" |
| R13.2 | `src/item/header-actions.test.tsx`: "Start sends request-start; network loss retries once with the same key; 200 sets the view", "each press is a new gesture with a new key"; `src/needs/bulk.test.ts`: "network loss retries once with the same key", "network loss twice reports a retry text". `replayed` is a 200 `Applied` body; no W4 code branches on it (shared path pinned by pre-W4 `src/move/flow.test.ts`: "network failure retries once with the same key; a 200 on retry keeps the move"). |
| R13.3 | `e2e/system.spec.ts`: "read failure keeps the last check with Retry (CL34)"; `e2e/pickers.spec.ts`: "read error: Retry, saved values read-only meanwhile, typed values kept" |
| R14.1 | `e2e/a11y.spec.ts`: ": named controls, labelled fields, every Tab stop in main shows focus", "key W4 controls are reached by Tab", "recommended marker and liveness state are in the accessible name, not colour alone"; `src/ui/controls.test.tsx`: "an enabled option's helper is part of its accessible name (R14.1)" |
| R14.2 | `e2e/a11y.spec.ts`: "polite announcements: start request, cancel, refusal", "polite announcements: limit change, bulk approve and Undo; refusal as an alert", "errors are alerts: limit refusal in the confirm, chunk failure with Retry" |
| R14.3 | `e2e/a11y.spec.ts`: "focus returns to the trigger after a confirm or bottom sheet closes" |
| R14.4 | `e2e/a11y.spec.ts`: "no horizontal page scroll at 1440, 393 and 320; tables scroll in their own box", "dark theme: W4 surfaces follow the tokens" |
| R14.5 | `e2e/a11y.spec.ts`: "W4 pages: Needs you, Project, System, Assignments" (describe block, existing patterns only, NG4) |
| R15.1 | No test: design note sources, checked by grep at `7bae0a1`. `design/screens/item/build/p4_docs.py:28` holds "Live progress from the recorded DAG state: a task counts once its verify round is approved. Ticked boxes are ignored."; `:71` holds "Tasks shows live progress from the recorded DAG state while the item is In Progress". Also folded (Q7 b): `p4_docs.py:58`, `design/screens/board/build/notes.py:7`, `:37`, `:114`. Commit `10a4023`. |
| R15.2 | No test: grep at `7bae0a1`, `design/screens/board/build/notes.py:118-119` holds "An edge resolves when the other item is Done. The gate point picks which of this item's moves waits for it". |
| R15.3 | This file, section 3, DV6. |
| R16.1 | `scripts/check-size.test.mjs`: "assignee-ui rows: three root page groups on their own routes, AssignTab with the item page". Journal gate lines for task 1 (foreman msg_164da8080d37) and every later entry ask (section 2). |
| R16.2 | `scripts/check-size.test.mjs`: "assignee-ui task 2 caps: FormPage with the matrix pickers, form routes, chunk-hash noise raises", "assignee-ui task 3 caps: Start controls in ItemPage, AssignTab with the shared pickers chunk", "assignee-ui task 4 caps: Tasks DAG count in the shared DocHead", "assignee-ui task 6 caps: System status page with the limit card, confirm loaded on the gesture", "assignee-ui rework of task 5: Needs you loads the confirm on the gesture, chunk-hash noise raises", "assignee-ui task 7 caps: Project page with the shared Select, system model and StatusChip chunks", "assignee-ui task 9 caps: Needs you lowered to measured, gone Heartbeat in AssignTab, chunk-hash noise raises", "form routes cap at 64123, /items/:id at 59924, /board at 41106"; `pnpm -C web build` runs `check-size.mjs`. |
| R16.3 | No test: every cap-changing commit (`0f391ee`, `3df9579`, `743ffbf`, `e30f871`, `3c159c6`, `841a450`, `8c1cd58`, `3a0a7f8`, `cf9daf7`, `19dc04b`) quotes the ruling (`git log 465dbd5..7bae0a1 --grep "Do not sacrifice functionality"`). |
| R16.4 | Unit files above: `src/assign/matrix.test.ts` (D2), `src/docs/docs.test.tsx` (D3), `src/text/rules.test.ts` (D4), `src/text/{rules,flags,pre}.test.ts` (D5, R12), `src/needs/model.test.ts` (D7), `src/needs/bulk.test.ts` (D8), `src/system/model.test.ts` (R7.2), `src/assign/model.test.ts` (R5, liveness line). |
| R16.5 | E2E specs above, desktop + mobile projects; `e2e/test.ts` fails every test on a console error, page error or CSP violation; `e2e/budget.spec.ts`: ": no /api/* requests, one stream and no confirm chunk over 120 s" (B8 idle for `/needs-you`, `/project`, `/items/:id/assignments`). |
| R16.6 | `e2e/fake.spec.ts`: "withLiveness gives every agent entry a state and covers every LivenessState"; the fake serves `GET /api/agents` (`onAgents`), `GET`/`PUT /api/limit` (`onLimit`), the start, cancel, edit, grant and revoke commands, `SystemStatus` with `agents`, `inProgress`, `projects`, `RepoRow.ci`, and `ItemView.dag`, from generated types only. |
| R16.7 | Evidence: coordinator one-off at PR head, ci-evidence.md. |
| R16.8 | This file. |

## 2. Bundle caps

All values gzip bytes, from `web/scripts/check-size.mjs` at `465dbd5` (before) and `7bae0a1` (after). Every cap was set to the measured size after duplication was removed (R16.2); per-commit before/after lines are in each commit message.

### 2.1 Entry

| Cap | Before | After | Reason |
|---|---|---|---|
| entry (`ENTRY_BUDGET`) | 40960 (measured 40041) | 40960 (measured 40775 at `19dc04b`) | Budget unchanged. Measured +734 B. |

Entry path, measured per commit: 40041 -> 40422 (`0f391ee`) -> 40455 (`3df9579`) -> 40453 (`743ffbf`) -> 40487 (`e30f871`) -> 40480 (`3c159c6`) -> 40599 (`841a450`) -> 40692 (`8c1cd58`) -> 40668 (`3a0a7f8`) -> 40772 (`cf9daf7`) -> 40775 (`19dc04b`).

The five entry-graph edits of task 1 (measured before commit, foreman msg_164da8080d37):

| Edit | Cost |
|---|---|
| E5 Placeholder and `itemPlaceholder` removed | -105 |
| E1 `pages/lazy.tsx` `lazyPage()` / `loader()` / `PageSkeleton`, three root loaders, nav prefetch | +199 |
| E2 seam texts in `text/rules.ts` | +161 |
| E3 `needs.assignee` -> `request-start` in `move/flow.ts` / `needs.ts` | +18 |
| E4 liveness dot in `ui/Assignee.tsx`, `board/Card.tsx` | +108 |
| Total (40041 -> 40422) | +381 |

Task 1 rework 1 added +33 (liveness word in the card name, `ctx.cancel` scope). Code edits on the entry total +405 B (381 + 33 - 2 - 7 from tasks 2 and 4 hash shifts).

Entry preload dep lists (`__vite__mapDeps` names for lazy imports; the `index.html` modulepreload list stayed empty throughout): +329 B in total. Task 3 +34 (FormPage list +2 names for the shared Pickers chunk), task 5 +119 (NeedsPage list +5 names incl. the StatusChip split, plus the `CountBadge` export), task 6 +93 (SystemPage css, TextField, title and `client/assign` chunks), task 5 rework -24 (ConfirmDialog left the NeedsPage list), task 7 +104 (three shared splits: `ui/Select`, `system/model.ts`, StatusChip/css/filters), task 9 +3 (chunk-name hash).

Entry headroom left at 40775: 185 B (40960 - 40775). Foreman ruling msg_dfaf846aef34 recorded 189 B at 40771; task 7 measured 40772 and task 9 40775, both chunk-name hash only.

### 2.2 Groups (`CAPS`)

| Group | Before | After | Reason |
|---|---|---|---|
| `src/form/FormPage.tsx` | 20138 | 23348 | Matrix pickers in the form (task 2, net of `form/agents.ts`, `Suggest`, `EFFORTS` removal); shared Pickers chunk split overhead (task 3, +1781 B over the task 2 cap 20920 -> 22742, see below); StatusChip split (task 5), `client/assign` shared chunk (task 6), Select split (task 7), hash noise. |
| `src/item/ItemPage.tsx` | 14860 | 16523 | Assignments tab and `assign` part (task 1); Start controls, notice arms, Details liveness (task 3); StatusChip split (task 5); hash noise. |
| `src/needs/NeedsPage.tsx` | none | 4892 | New page (task 5); gesture-loaded confirm with Retry (task 5 rework, 4630 -> 4897); lowered to measured (task 9). |
| `src/project/ProjectPage.tsx` | none | 7233 | New page (task 7). |
| `src/system/SystemPage.tsx` | none | 7632 | New page with limit card, CI rows and banners (task 6); hash noise. |
| `src/assign/AssignTab.tsx` | none | 8210 | New panel (task 3); `client/assign` shared chunk (task 6); Select split (task 7); gone Heartbeat text (task 9). |
| `src/item/ConfirmDialog.tsx` | 1764 | 1764 | Touched (optional `children`, task 5); measured 1622 -> 1635, under cap. |
| `src/docs/DocsTab.tsx` | 8617 | 8617 | Touched through `docs/DocHead.tsx` (task 4); the cost lands on the routes below, group under cap. |

FormPage +1781 split overhead (task 3, foreman msg_63adf4c7d32c), no-duplication proof from the `e30f871` commit message (sourcemap build into scratch): base FormPage chunk held form/text, errors, locks, ui/Radio, MainPanel, ui/Select, client/assign, assign/matrix, assign/Pickers, Deps, state, SidePanels, client/create, submit, FormPage. After: FormPage chunk = form/errors, ui/Radio, MainPanel, Deps, state, SidePanels, client/create, submit, FormPage; Pickers chunk = form/locks, form/text, ui/Select, client/assign, assign/matrix, assign/Pickers; AssignTab chunk = AssignTab only. No module in two chunks. CSS: FormPage 99 rules -> FormPage 58 + Pickers 41, 0 in both, 0 lost, 0 new. The raise is import/export linkage of about 50 bindings across the split, not duplicated code.

### 2.3 Routes (`ROUTE_CAPS`, default `ROUTE_BUDGET` 53248)

| Route | Before | After | Reason |
|---|---|---|---|
| `/board` | 40995 | 41106 | Entry growth (liveness dot, dep lists) and hash noise. |
| `/items/:id` | 57529 | 59924 | Entry growth plus ItemPage group growth. |
| `/items/new` | 60375 | 64123 | Entry growth plus FormPage group growth (pickers). |
| `/items/:id/edit` | 60375 | 64123 | Same as `/items/new`. |
| `/items/:id/threads` | 64275 | 66664 | Entry plus ItemPage growth. |
| `/items/:id/threads+compose` | 69077 | 71465 | Entry plus ItemPage growth. |
| `/items/:id+stage` | 62089 | 64485 | Entry plus ItemPage growth. |
| `/items/:id/docs` | 61044 | 63510 | Entry plus ItemPage growth; DocHead DAG count (task 4, +30). |
| `/items/:id/reports` | 60518 | 62920 | Entry plus ItemPage growth. |
| `/items/:id/attachments/:at` | 67656 | 70108 | Entry plus ItemPage growth; DocHead shared with AnnotateView (task 4, +28). |
| `/items/:id/attachments/:at+note` | 72661 | 75114 | Same as above (task 4, +18). |
| `/needs-you` | none (53248) | 45667 | New route; ConfirmDialog no longer walked after the task 5 rework (46665 -> 45565). |
| `/project` | none (53248) | 48008 | New route (task 7). |
| `/system` | none (53248) | 48407 | New route (task 6). |
| `/items/:id/assignments` | none (53248) | 65212 | New route: ItemPage + AssignTab. |

Out of scope: 16 pre-W4 caps sit above their measured size (journal, coord 9 note); W4 did not lower them.

### 2.4 Size choices recorded

- CL5 copy is duplicated as text in `web/src/system/model.ts` instead of importing `assign/matrix.ts` (importing it split a new shared chunk: entry about 40784 B, over the 40760 line of foreman msg_5ff939849eaf). The two copies are pinned equal by `src/system/model.test.ts`: "the CL5 copy matches the pickers' notice for every source". Listed as DV16.
- NeedsPage keeps the literal "Couldn't open." instead of `OPEN_FAILED` from `web/src/docs/text.ts`: the import pulls `docs/text` into the Needs group (+1141 B). Listed as DV17.

## 3. Deviations from design.md

From design.md "Deviations from designs":

- **DV1** 11 Project: Charter, Standing rulings, Context cards, Edit charter, Add ruling, Add context, mobile Charter/Rulings/Context tabs and the empty-charter state not built (Q1 O1). Remaining cards in one column.
- **DV2** DAG cap override action not built (Q2 O1). Missing route: a UI-listener DAG cap override (human/foreman, mandatory reason). `POST /api/items/{id}/dag` is CLI listener only (`On::Cli`, agent-only, `crates/pernix-api/src/dag.rs`). The CLI path exists (K14). W4 ships the dag-cap flag text and banner only.
- **DV3** In-progress limit on the System page card only (Q3 O1); no frame (copy CL15-CL18).
- **DV4** No-frame copy CL1-CL45 (Q4 O1), as listed in design.md.
- **DV5** 12 footprint footer, "N with Pernix items" terminal count (count only shown), host name in the title (h1 reads "pernixd"); 08 "Steps" checklist (Q8 O1).
- **DV6** Tasks progress from recorded DAG state, ticks ignored (spec-engine DV6). Deviation from the approved design note `design/screens/item/build/p4_docs.py:28`, which now reads "Live progress from the recorded DAG state: a task counts once its verify round is approved. Ticked boxes are ignored." (R15.3, commit `10a4023`).
- **DV7** Needs you: the Undo toast lives on the page, so leaving the page within 5 s ends Undo; merge rows that arrive after the page opened start unselected.
- **DV8** Planned header keeps the existing Move to… beside Start and Edit; 08 Ready to start shows Start and Edit only.
- **DV9** "You hold this item" body generalises the frame's example sentence (CL44).
- **DV10** Orca Runtime socket row shows whether it answers, not the socket path (`OrcaView` has no path field, design gate Q1).
- **DV11** Liveness `unknown`: no dot.

Found during implementation (journal carry-to-closeout notes):

- **DV12** Pickers render in the form's Who panel, as the 07 frames place them; DS2 text says Where (task 2).
- **DV13** The liveness line and the human's logins render as a sibling span beside `ui/Assignee`; DS5/DS6 planned them as an Assignee `detail` prop, which does not exist (task 3).
- **DV14** Last push shows `<sha7>` only; DS6 said `<sha7> · <age>`. `AssignmentView` has no push time (task 3). Also in section 4.
- **DV15** Copy report toasts through `toast()`, not `pages/Open.tsx` `copyStore` (DS12); the user text is the same ("Report copied." / "Couldn't copy the report.") (task 6).
- **DV16** CL5 copy duplicated in `web/src/system/model.ts`, pinned equal by `src/system/model.test.ts` (section 2.4) (task 6).
- **DV17** NeedsPage keeps the literal "Couldn't open." instead of `OPEN_FAILED` (section 2.4) (task 9).
- **DV18** Needs you loads its confirm chunk through `pages/lazy` `loader()`, not `item/panels.tsx` `part()`: importing `panels` moved the entry to 40766 B, over the 40760 line. Same loader `part()` wraps; gesture load and intent prefetch as designed (task 5 rework). The ConfirmDialog gesture load itself is as designed and is not a deviation (foreman msg_7bc156fa4e66).
- **DV19** DS12 h1 is "pernixd" (12 header); route title stays "System status" (skeleton heading). `routes.spec.ts`, `w4-lazy.spec.ts`, `pages.test.tsx` expect it (task 6).

## 4. Designed but not built, and what it needs

| Designed | Screen | What it needs |
|---|---|---|
| Charter card, Edit charter, charter editor, empty charter state (Q1) | 11 | Project charter read/write route with history |
| Standing rulings card, Add ruling, retire (Q1) | 11 | Project rulings list and add route (`record-ruling` is a per-item command) |
| Context card, add/remove (Q1) | 11 | Project context route |
| Mobile Charter / Rulings / Context tabs (Q1) | 11 | The three routes above |
| DAG cap Override action and dialog (Q2, DV2) | 09 / 04 | UI-listener DAG cap override route (human/foreman, mandatory reason); `POST /api/items/{id}/dag` is CLI listener only |
| Footprint footer (Q8) | 12 | `SystemStatus` footprint fields (P14) |
| "N with Pernix items" terminal count (Q8) | 12 | `OrcaView` count of terminals holding items |
| Host name in "pernixd on <host>" (Q8) | 12 | `DaemonInfo` host field |
| Orca runtime socket path (design gate Q1, DV10) | 12 | `OrcaView` socket path field |
| Steps checklist on Assigned to you (Q8, R6.2) | 08 | Steps data on the item and a route |
| Last push time in Current assignment and history (DV14) | 08 | Push time on `AssignmentView` |
| Item revoke control: take back a merge approval after Undo expires (design gate Q2) | 10 notes | Control and a frame only. Route exists: `POST /api/items/{id}/commands` `revoke-merge` |

## 5. Merge note

The migrate spec (P13, parallel) owns the switch arms it adds in `web/src/text/review.ts`, `web/src/docs/model.ts`, `web/src/text/history.ts` (approver `system`, via `migrated`) and the regenerated `web/src/api/Via.ts`, `web/src/api/Approver.ts` (design gate ruling foreman msg_39d118980d89). W4 did not touch those arms. Whichever spec merges second merges main and reruns gen-ts.

## 6. Tests edited outside task file lists

| Task | Existing tests edited |
|---|---|
| 1 | `web/src/client/http.test.ts`, `web/src/router.test.ts`, `web/src/form/errors.test.ts`, `web/src/item/item.test.tsx`, `web/e2e/approvals.spec.ts`, `web/e2e/confirm.spec.ts` (both restored to the base text by rework 1), `web/e2e/threads-lazy.spec.ts` |
| 2 | `web/src/seams.test.ts` (for the `form/agents.ts` deletion; `web/src/form/agents.test.ts` deleted with it) |
| 6 | `web/e2e/routes.spec.ts`, `web/e2e/w4-lazy.spec.ts`, `web/src/pages/pages.test.tsx` (h1 "pernixd", DV19) |
| 7 | `web/src/seams.test.ts` (allow entry for ProjectPage listing Orca projects) |

## 7. Environment

The corepack `pnpm` 12.18.0 shim is broken on the development Mac. Workers ran the pinned pnpm binary through a scratch `PATH` entry. `pnpm-lock.yaml` is untouched by this spec.

## 8. CI evidence

Evidence: the coordinator's one-off at PR head, recorded in ci-evidence.md. Not run in this task.

## 9. Open follow-ups for C

- **FU1 Rust follow-up spec (routes).** UI-listener DAG cap override (human/foreman, mandatory reason); project charter, rulings and context routes; `SystemStatus` footprint fields; `OrcaView` terminals-with-items count and socket path; `DaemonInfo` host; push time on `AssignmentView`; steps data for Assigned to you.
- **FU2 Web follow-up (controls).** DAG cap Override dialog, Project Charter / Rulings / Context cards and edit controls, System footprint footer, host name, terminal count and socket path, Steps checklist, Last push time, once FU1 lands; item revoke control once a frame exists (route exists).
- **FU3 Review round dedupe candidate.** `web/src/assign/AssignTab.tsx:101` is a third HH:MM formatter; `web/src/shell/OfflineBanner.tsx:7` `hhmm` exists in the entry (coord 9 note).
- **FU4 Size.** 16 pre-W4 caps above measured stay as they are.
- **FU5 Test gap.** R7.5 has no test that changes `inProgress` between two System reads (section 1).
