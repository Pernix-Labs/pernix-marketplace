---
status: approved
createdAt: 2026-11-28T00:31:55Z
updatedAt: 2026-11-28T00:36:59Z
approvedAt: 2026-11-28T00:36:02Z
---

# Requirements: Assignee UI (start, liveness, assignments, Tasks progress, Needs you, project, system status)

**Spec ID:** 2026-11-28-assignee-ui
**Author:** architect worker, task_fd4ac8613f86

## Introduction

Breakdown row W4 (plan P72). One PR, `web/` only (never `web/src/api`), base main `465dbd5`. Replaces the three root placeholders (`/needs-you`, `/project`, `/system`) and the Assignments tab placeholder, wires the agent matrix into the pickers, shows the in-progress limit, and replaces the compile-only arms and generic refusal texts the Rust specs left for W4.

Contracts built on: web-shell, board-ui, item-form, threads-docs-ui, docs-reports-ui `design.md` (`live.ts`, `client/routes.ts` `call`/`action`, `item/panels.tsx` `part()`, `move/flow.ts`, `text/*` tables, `ui/*`, toasts, lazy route + prefetch + `check-size.mjs` rules, D20 confirm pattern); engine-api, assignee-start, spec-engine, ci-recorder, watch-doorbell closeouts.

Seams read (binding):
- assignee-start `closeout.md` section 2: `GET /api/agents` (`AgentMatrixView`), `GET`/`PUT /api/limit` (`InProgressView`, `SetLimit` 1..=99), `request-start`, `cancel-start-request`, `ItemView.startRequest`, `AssignmentView.liveness`, `BoardEntry.liveness`, `SystemStatus.agents` / `.inProgress`, `Board.inProgress`, refusal texts, CLI texts, matrix mode reason texts. `POST /api/items/{id}/start` is CLI listener only.
- spec-engine `closeout.md` sections 3-5: `ItemView.dag` (`DagView`), `Pre` `dag-complete`, `PreFailure` `dag-incomplete { open, total }`, `FlagReason` `dag-cap`, history op `dag`, DV6 (progress from DAG state), DV1 note texts, compile-only web arms ("W4 owns the web texts"). `POST /api/items/{id}/dag` and `GET .../dag/spec` are CLI listener only (`crates/pernix-api/src/dag.rs`).
- watch-doorbell `closeout.md`: no web seam (no hand-written `web/` change, `MailView` deleted, no UI-facing field added).
- ci-recorder `closeout.md` FU4 + gate ruling Q3 (a): `RepoRow.ci?: CiStatusView` shown as repo row detail, banner only for `auth-failed` / `gh-missing` naming `command`.

Merged API used (no new route): `GET /api/board`, `GET /api/items/{id}`, `POST /api/items/{id}/commands` (`request-start`, `cancel-start-request`, `edit-agent-model`, `edit-effort`, `move`, `grant-merge`, `revoke-merge`), `GET /api/agents`, `GET`/`PUT /api/limit`, `GET /api/system`, `POST /api/repos/sync`, `POST /api/orca/read-now`, `GET /api/events` (SSE, existing).

Design inputs: `design/INDEX.md` 07 (pickers), 08 (all states), 04 "Tasks live progress", 09 (Move back for Drop assignment), 10 (all states), 11 (all states), 12 (all states), 00 shell; notes in `design/screens/item/build/p8_assign.py`, `p4_docs.py`, `design/screens/board/build/notes.py`, `design/screens/system/build.py`; system 2.1 components.

## Alignment with Product Vision

- K2, K26: agent + model (and effort) picked from what Orca lists; assignee shows agent logo, name dropped beside it (H1: pickers keep the agent name).
- K4: start only through the foreman (start request); assignee shown with liveness.
- K9, K10 + decided-by-default 7: DAG tasks are not board items; the Tasks attachment shows live progress.
- K12: assignment records and history shown.
- K14: every control uses a merged route; the route parity test guarantees a CLI command for each mutating route. No route, no control.
- K17: Project page uses Orca projects (Q2 a).
- K18: every new page/panel lazy; entry cap hard.
- Human ruling 2026-11-26: in-progress limit "into the product and make it adjustable from the UI and by the foreman".
- Human ruling (assignee-start R-3): matrix read from Orca, no restrictions, "claude opus or fable being recommended for orchestration roles".
- Rulings > designs > proposal. Designs 2.1 approved 2026-11-17 are the visual contract.

## Goals

- **G1.** Start controls (08 Ready to start, Start requested): Start sends `request-start`; Start requested / Restart requested banner with Cancel request; Request restart when the terminal is gone; Drop assignment through the existing Move back confirm. Board drop on Specifying / In Progress records a start request (01 notes).
- **G2.** Liveness on board cards and the Current assignment card (08 Working, Agent blocked on you, Terminal gone).
- **G3.** Assignment history (08) on the Assignments tab, desktop table and mobile stacked rows, empty "No runs yet".
- **G4.** Agent, model and effort pickers (07 form, 08 Start card) read `GET /api/agents`: models of the chosen agent, efforts exactly as Orca lists them for the chosen model, recommended marker, agent-only mode.
- **G5.** In-progress limit shown as count/limit, adjustable by the human through `PUT /api/limit`; limit-reached texts shown.
- **G6.** Tasks doc shows progress from `ItemView.dag`, not from ticked boxes; DAG texts (dag-cap flag, dag-incomplete naming open coords); DAG cap override per Q2.
- **G7.** Needs you page (10, all states) with bulk Approve merges and Undo.
- **G8.** Project page (11) within merged data (Q1).
- **G9.** System status page (12, all states) plus CI recorder status (FU4), matrix source mode and the in-progress limit.
- **G10.** Generic refusal, precondition and flag texts replaced by the seam texts (assignee-start section 2, spec-engine section 3/5).
- **G11.** Design note fixes: DV6 (`design/screens/item/build/p4_docs.py:28`) and screen 07 dependency gate wording (`design/screens/board/build/notes.py:118-119`), scope per Q7.
- **G12.** Entry <= 40 960 B; each new page/panel its own lazy chunk with a cap; caps measured before/after.
- **G13.** Web CI steps pass locally (pnpm); every owned state in Playwright headless, desktop + mobile; closeout holds a requirement-to-test table and a cap table.

## Non-goals

- **NG1.** Rust, `crates/`, `Cargo.*`, hand edits to `web/src/api/*.ts`. A missing or wrong route or type is an open question.
- **NG2.** `pernix migrate` (P13, parallel in crates), plugin manuals and hooks (M1/M2). Other specs.
- **NG3.** A mute, or any watch subscription UI. Not in designs; watch-doorbell ruling "no mute".
- **NG4.** New dependencies, incl. `@axe-core/playwright` (pending human thread th_ab167504e6). Existing a11y test patterns (`web/e2e/a11y.spec.ts`) only.
- **NG5.** Any UI for `--force` / `capacityOverride` / `restart` / `POST .../start`. Start route is CLI listener only; the UI Start is a request never blocked by the limit (assignee-start R13.7); approved designs show no capacity override control.
- **NG6.** Push policy, login binding and own-logins controls (`/api/repos/push-policy`, `/api/repos/login`, `/api/logins`). Routes exist, no design frame.
- **NG7.** Showing internal switch state as UI text (e.g. `DaemonInfo.web` placeholder/embedded, journal damage records). Not in screen 12.
- **NG8.** Client rule logic: who may start, cancel, change the limit, grant merge, which moves are legal, liveness derivation. Daemon decides; UI shows refusals.
- **NG9.** Board card layout changes beyond the liveness dot and capacity texts. Board is on the entry chunk.
- **NG10.** Proposal §1.1 Specifying wording (spec-engine DV1). File lives outside this repo.

## Decisions settled here (from sources, not new product)

- **D1. Start is a request.** Start, Request restart and board drops on Specifying / In Progress send `{ kind: "request-start" }`; Cancel request sends `{ kind: "cancel-start-request", reason: null }` (assignee-start section 2, Q7 b1). The UI never calls `/start` and never sends a capacity override (NG5).
- **D2. Matrix use.** Agents from `AgentMatrixView.agents`; models = chosen agent's `models` (`id` value, `label` shown); efforts = chosen model's `efforts` in Orca order, raw value shown (`effortLabel`); `models: []` shows "agent only, no model/effort choice". `recommended` only marks; never preselects, defaults or filters (assignee-start D13, D16). The hardcoded `EFFORTS` in `web/src/form/SidePanels.tsx` and the board-derived `web/src/form/agents.ts` suggestions are removed.
- **D3. Tasks progress = DAG state.** Count = `dag.approved` of `dag.total` (removed coords excluded). Ticked boxes are ignored for progress (spec-engine RG4, DV6). No `dag` = no progress count.
- **D4. dag-incomplete text names open coords.** Web mirrors the CLI text: open coords = `dag.coords` with `state !== "approved"` and `!removed`, document order, from the item view the move flow already holds; without `dag` the existing `${open} of ${total} DAG tasks are not approved yet.` text stays.
- **D5. Limit texts mirror the CLI.** `capacity-full { running, cap }` and the `capacity` flag read as the in-progress limit (global, assignee-start FD7/FD9), e.g. "In-progress item limit reached (<count>/<limit>)", never "running cap for this repo". The CLI's `--force` sentence is not shown (NG5).
- **D6. CI recorder placement.** ci-recorder Q3 (a): per repo row detail; banner only for `auth-failed` / `gh-missing` with `CiStatusView.command`.
- **D7. Needs you data.** Live board entries with a `waiting-human` flag (`live.ts`, same set the nav badge counts). Each item listed once, under its oldest `waiting-human` reason. No extra route.
- **D8. Bulk approve.** One `grant-merge` per selected item, each with its own idempotency key; Undo within 5 s sends `revoke-merge` for each item whose grant applied.
- **D9. System refresh.** `GET /api/system` every 5 s while the System page is open and visible, never in the background (12 notes). Retry push = `POST /api/repos/sync { repo }`; Retry (Orca) = `POST /api/orca/read-now`.
- **D10. Confirm before human-only writes.** Bulk Approve merges and Set limit go through the D20 confirm pattern (docs-reports-ui): no command before confirm, not optimistic, old state until the 200.

## Requirements

### Requirement 1: Routes and lazy pages

**User Story:** As the human, I want Needs you, Project, System and Assignments to open as real pages, so that no placeholder remains.

#### Acceptance Criteria

1. WHEN `/needs-you`, `/project`, `/system` or `/items/:id/assignments` is opened THEN the web app SHALL render its W4 page from a lazy chunk, with the existing route titles and nav highlight.
2. WHEN the last placeholder use is replaced THEN `web/src/pages/Placeholder.tsx` SHALL be deleted and no route SHALL render "placeholder" text.
3. WHEN a lazy page chunk fails to load THEN the web app SHALL show the existing chunk error with Retry (board-ui lazy pattern).
4. WHEN a nav destination gets hover or focus THEN its chunk SHALL be prefetched (existing prefetch-on-intent pattern).

### Requirement 2: Agent matrix pickers (07, 08 Start card)

**User Story:** As the human, I want to pick agent, model and effort from what Orca lists, so that a start never fails on a choice the agent does not accept.

#### Acceptance Criteria

1. WHEN the create/edit form or the Start card opens THEN the web app SHALL read `GET /api/agents` and offer its agents (logo + name, H1), the chosen agent's models and the chosen model's efforts only (D2).
2. WHEN the agent changes THEN the model and effort choices SHALL reset to the new agent's lists; WHEN the model changes THEN the effort choices SHALL be exactly that model's `efforts`, none when empty.
3. IF the chosen agent has `models: []` THEN model and effort SHALL show "agent only, no model/effort choice" and send no model or effort.
4. WHEN a model has `recommended: true` THEN its option SHALL show the recommended marker; the marker SHALL never change the default, the selection or the order.
5. WHEN the matrix is read from Orca normally THEN the pickers SHALL show nothing about where it came from; IF it is degraded (agent-only fallback, Orca unreachable, read refused) THEN the pickers SHALL show a plain user-facing reason, reusing the daemon's `reason` text, and what still works (copy per Q4). The matrix source mode SHALL never be shown as a mode.
6. IF the item's saved model or effort is not in the current lists THEN the picker SHALL show the saved value as current (copy per Q4) and a daemon refusal SHALL show the seam text "Agent and model must come from the Pernix agent matrix".
7. WHEN the human changes agent/model or effort on the Start card THEN the web app SHALL send `edit-agent-model` / `edit-effort`; IF the item is in a status where these fields lock THEN the selects SHALL be read-only (08 Start requested, 07 lock table).
8. WHEN `GET /api/agents` fails THEN the pickers SHALL show the error with Retry and the form SHALL keep typed values.

### Requirement 3: Start and start request (08 Ready to start, Start requested; 01 drop)

**User Story:** As the human, I want to ask the foreman to start an item and see the request, so that I know the item is queued.

#### Acceptance Criteria

1. WHEN a Planned, writable item has no `startRequest` THEN the item header SHALL show Start as its only Primary action and the Assignments tab (desktop) / Overview (mobile) SHALL show the Start card (08 Ready to start).
2. WHEN the human presses Start THEN the web app SHALL send `request-start` (D1) and show the button loading until the daemon answers.
3. WHEN `ItemView.startRequest` is set THEN the web app SHALL show the Info banner "Start requested" (or "Restart requested" when `restart`) with "Waiting for the foreman to start <agent> · <model>." and Cancel request, and lock the Start card selects.
4. WHEN the human presses Cancel request THEN the web app SHALL send `cancel-start-request` with `reason: null`; the banner SHALL clear from the daemon's answer, not optimistically.
5. WHEN a Planned card is dropped on Specifying or In Progress (desktop) or chosen in Move to (mobile) and the move needs an assignee THEN the web app SHALL send `request-start` instead of rejecting with `NEEDS_ASSIGNEE` (01 notes "Dropping a Planned item ... records a start request").
6. WHEN the open assignment's liveness is `gone` or the item carries `attention` `terminal-gone` THEN the header SHALL show Request restart (Primary, sends `request-start`) and Drop assignment (Secondary, opens the existing Move back to Planned confirm), and the Error banner "<agent>'s terminal is gone" with "No heartbeat since <time>. The branch and its pushed commits stay." and Open History.
7. WHEN a start command is refused THEN the web app SHALL show the seam text: `nothing-held` "No start request to cancel", `assignment-open` "Already assigned", `actor-not-allowed` `start` "Only you can request a start" / "Only the foreman starts workers".
8. WHEN the item changes on the daemon (SSE) THEN banner, buttons and card SHALL update without reload.

### Requirement 4: Liveness and current assignment (08 Working, Agent blocked on you, Terminal gone)

**User Story:** As the human, I want to see whether the assigned agent is working, idle, blocked or gone, so that I act only when needed.

#### Acceptance Criteria

1. WHEN a board entry has `liveness` THEN its card SHALL show the liveness dot for that state.
2. WHEN the item has an open assignment THEN the Assignments tab SHALL show the Current assignment card: attempt number, agent (logo, model), handle, worktree, dispatch, task, started, heartbeat (`liveness.heartbeat` age), last push (`lastPushed` · age), and the liveness line `<handle short> · <state> · <age since liveness.since>`.
3. IF `liveness.state` is `blocked` THEN the item SHALL show the existing Waiting on you flag (`agent-blocked`) with its age.
4. IF `observedAgeMs` is set (Orca not answering) THEN the liveness line SHALL show the last value with its age (12 notes "Liveness freezes at its last value and shows its age").
5. IF `liveness.state` is `unknown` or `liveness` is absent THEN the card SHALL show the assignment without a state word (copy per Q4).

### Requirement 5: Assignment history (08)

**User Story:** As the human, I want every dispatch attempt listed with its end reason, so that I can audit restarts (K12).

#### Acceptance Criteria

1. WHEN the item has assignments THEN the Assignments tab SHALL list every `AssignmentView`, newest first, with #, agent, started, ended, end reason, last push (desktop table; mobile stacked rows).
2. WHEN an assignment is open THEN its end reason cell SHALL read "Running"; WHEN ended THEN it SHALL read the end reason (`done`, `dropped`, `failed: <cause>`, `superseded`).
3. IF the item has no assignments THEN the tab SHALL show the empty state "No runs yet" / "Each start adds an attempt here with its agent, terminal and end reason." without an action.
4. WHEN the item is Done or Abandoned THEN history SHALL stay readable (records survive Done).

### Requirement 6: Assigned to you (08)

**User Story:** As the human, I want an item I hold to say so, so that I do not wait for an agent.

#### Acceptance Criteria

1. IF `assignee` is `human` THEN the Assignments tab SHALL show the "You hold this item" card with the human assignee, `SyncView.ownLogins`, and the 08 body text, and SHALL show no Start card.
2. The designed "Steps" checklist SHALL be built only per Q8.

### Requirement 7: In-progress limit

**User Story:** As the human, I want to see how many items are in progress against the limit and change the limit, so that I control concurrency (ruling 2026-11-26).

#### Acceptance Criteria

1. WHEN the limit view renders (placement per Q3) THEN it SHALL show `count` and `limit` from `InProgressView` (`SystemStatus.inProgress`, or `GET /api/limit`).
2. WHEN the human sets a new limit THEN the web app SHALL accept integers 1..=99 only, confirm (D10), send `PUT /api/limit { inProgressLimit }`, and show the returned `InProgressView`.
3. WHEN `PUT /api/limit` is refused THEN the web app SHALL show `actor-not-allowed` `override` as "Only you or the foreman can change the limit" and `bad-request` as the 1..=99 range error under the field.
4. WHEN a Planned item carries `blocked` `capacity`, or a move fails with `capacity-full` THEN the flag and the failed-precondition text SHALL name the in-progress limit with count/limit (D5); the `capacity` precondition text SHALL name the in-progress limit.
5. WHEN the limit or count changes on the daemon THEN the shown values SHALL update on the next system/board read without reload.

### Requirement 8: Tasks progress and DAG texts (04 Tasks live progress)

**User Story:** As the human, I want Tasks to show real DAG progress, so that I do not trust stale ticks.

#### Acceptance Criteria

1. WHEN the Tasks doc of a Spec item with `dag` renders THEN the doc header record SHALL end with "<approved> of <total> done" from `dag` (D3), never from checkbox state.
2. WHEN a `dag` event or item change arrives THEN the count SHALL update live.
3. IF the item has no `dag` THEN no progress count SHALL show.
4. IF `dag.lost` is non-empty or a coord is `escalated` THEN the Tasks view SHALL show it per Q5 (no per-coord UI beyond Q5's ruling).
5. WHEN the item carries `waiting-foreman` `dag-cap` THEN the flag text SHALL name the escalated coord(s) from `dag.coords` (`escalatedAt` set) (copy per Q4).
6. WHEN a move to Code Review fails with `dag-incomplete` THEN the failed-precondition dialog SHALL name the open coords (D4); the `dag-complete` precondition text stays "Every DAG task approved".
7. The DAG cap override action SHALL be built only per Q2.

### Requirement 9: Needs you (10, all states)

**User Story:** As the human, I want one list of everything waiting on me, so that I clear it oldest first.

#### Acceptance Criteria

1. WHEN `/needs-you` opens THEN it SHALL list items per D7, grouped Merge permission, Doc approval, Proposal, Your turn in a thread (and agent-blocked per Q6), groups ordered by oldest item, items oldest first, each with its flag age.
2. WHEN the page opens THEN every Merge permission row SHALL be selected; the human SHALL be able to change the selection (10 Partial selection).
3. WHEN the human presses Approve merges THEN a confirmation SHALL name the count (10 Confirm); on confirm the web app SHALL send D8 and show 10 Approved with a toast offering Undo for 5 s.
4. WHEN Undo is pressed within 5 s THEN the web app SHALL send `revoke-merge` for each applied grant; after 5 s no Undo SHALL show.
5. IF some grants are refused or fail THEN the web app SHALL name each failed item with its refusal and keep it selected; applied grants stay applied.
6. WHEN a Doc approval, Proposal or thread row is activated THEN it SHALL open the item (doc tab, item, or thread), never act in place.
7. IF nothing waits THEN the page SHALL show "Nothing needs you" with a link to the board (10 Empty).
8. WHEN the board changes (SSE) THEN rows SHALL appear and leave live; the nav badge count SHALL equal the listed item count.

### Requirement 10: Project page (11)

**User Story:** As the human, I want one page per Orca project, so that plan.md's header can go.

#### Acceptance Criteria

1. WHEN `/project` opens THEN it SHALL show the project switcher from `SystemStatus.projects` (item counts from the board), the Repos card (`RepoRow` of that project, sync state) and Items by status with Open on the board (board filtered to that project).
2. WHEN the human switches project THEN only this page SHALL change; board filters SHALL stay (11 notes).
3. Charter, Standing rulings and Context cards, and their Edit charter, Add ruling and Add controls, SHALL be built only per Q1.
4. WHEN loading THEN skeleton blocks SHALL show, no spinner; WHEN offline THEN the page SHALL stay readable with edits off.

### Requirement 11: System status (12, all states) with CI recorder, matrix mode and limit

**User Story:** As the human, I want daemon, Orca, sync, repos, CI recorder and agent matrix health on one page, so that I know what a failure means for the board.

#### Acceptance Criteria

1. WHEN `/system` opens THEN it SHALL show Daemon (version · build, up since, web UI address, CLI socket, starts at login), Orca (state, runtime socket answer, last read, terminals, projects), Sync (repos scanned of total · skipped, last push, last fetch, commits waiting, logins) and Repos (one row per `RepoRow`: repo, project, data user, last push, last fetch, items, state), refreshed per D9 with "Checked <age> ago · refreshes every 5 s".
2. WHEN a repo is `push-failing` THEN the Warning banner SHALL name the repo and reason with Retry push (D9); WHEN Orca is `unavailable` THEN the Warning banner "Orca is not answering" SHALL show with Retry (D9).
3. WHEN a `RepoRow` has `ci` THEN its row SHALL show recorder state, items polled, last good poll and next poll; IF state is `auth-failed` or `gh-missing` THEN a banner SHALL name the repo and show `command` (D6).
4. WHEN `SystemStatus.agents` reports the matrix read from Orca normally THEN the page SHALL show nothing about it; IF it is degraded (agent-only fallback, Orca unreachable, read refused) THEN the page SHALL show a plain user-facing reason, reusing the daemon's `reason` text (assignee-start D22 texts), and what still works (copy per Q4). The matrix source mode SHALL never be shown as a mode.
5. WHEN `SystemStatus.inProgress` is present THEN the page SHALL show the in-progress count/limit per R7 (placement per Q3).
6. WHEN Copy report is pressed THEN the page text SHALL be copied with no token, cookie or session value.
7. IF the daemon is unreachable THEN the shared error page SHALL show (12 Daemon unreachable); WHEN loading THEN skeleton cards SHALL show (12 Loading).
8. Designed fields with no merged data (footprint footer, "with Pernix items" terminal count, host name in the title) SHALL be built only per Q8.

### Requirement 12: Text tables

**User Story:** As the human, I want every refusal and flag to say what happened in product words, so that I never see a generic fallback for a known case.

#### Acceptance Criteria

1. WHEN a `preconditions` refusal fails `agent-set` / `model-set` THEN the text SHALL be "Agent and model must come from the Pernix agent matrix".
2. WHEN `assignment-open`, `nothing-held` or `actor-not-allowed` (`start`, `override` on limit) is rendered THEN `web/src/text/rules.ts` SHALL return the R3.7 / R7.3 seam texts instead of the generic arms.
3. WHEN `capacity` (flag, pre) or `capacity-full` renders THEN `web/src/text/flags.ts`, `pre.ts`, `rules.ts` SHALL use the in-progress limit wording (D5).
4. WHEN `dag-cap` or `dag-incomplete` renders THEN texts SHALL follow R8.5 / R8.6.
5. Every new union arm SHALL be exhaustive (`assertNever`); unknown future variants fail `tsc`.

### Requirement 13: Read-only, offline and error states

**User Story:** As the human, I want the new pages to behave like the rest of the app when the daemon or connection fails.

#### Acceptance Criteria

1. IF the shell is not `writable` (offline, reconnecting, other login, Done/Abandoned item) THEN every W4 write control (Start, Cancel request, Request restart, Drop assignment, pickers, Set limit, Approve merges, Undo, Retry push, Retry) SHALL be disabled with the existing read-only reason.
2. WHEN a write fails THEN the action SHALL offer Retry with the same idempotency key; `replayed` SHALL count as success.
3. WHEN a page read fails THEN it SHALL show the error with Retry, keeping last data when present.

### Requirement 14: Accessibility

**User Story:** As a keyboard or screen-reader user, I want every W4 view usable without a mouse.

#### Acceptance Criteria

1. WHEN W4 controls render THEN they SHALL be reachable by Tab with visible focus; selects SHALL be labelled; the recommended marker and liveness state SHALL be in the accessible name, not colour alone.
2. WHEN a start request, cancel, limit change, bulk approve, Undo or refusal happens THEN it SHALL be announced in a polite live region; errors via `role="alert"`.
3. WHEN a confirm or bottom sheet closes THEN focus SHALL return to its trigger.
4. WHEN pages render at 1440, 393 and 320 px THEN there SHALL be no horizontal page scroll; tables scroll inside their box; light and dark SHALL match the 08/10/11/12 Dark frames.
5. WHEN e2e runs THEN W4 pages SHALL pass the existing `web/e2e/a11y.spec.ts` checks (NG4).

### Requirement 15: Design note fixes

**User Story:** As a reader of the designs, I want the notes to match what shipped.

#### Acceptance Criteria

1. WHEN W4 merges THEN `design/screens/item/build/p4_docs.py:28` and its notes (`:71`) SHALL say Tasks progress comes from the recorded DAG state and ticks are ignored (DV6), scope per Q7.
2. WHEN W4 merges THEN `design/screens/board/build/notes.py:118-119` SHALL say an edge resolves when its target is Done and the gate point picks which of this item's moves waits (plan.md Candidates, P44 Q1), scope per Q7.
3. The closeout SHALL record DV6 as a deviation from the approved design `p4_docs.py:28`.

### Requirement 16: Budgets and tests

**User Story:** As the human, I want each view's cost measured and every requirement tested, so that K18 holds and the foreman can verify each criterion.

#### Acceptance Criteria

1. WHEN the first implementation task lands THEN it SHALL build empty lazy shells for every new page and panel, and report measured entry, group and route bytes in the journal; any new dynamic import site or preload path in the entry graph SHALL be asked of the coordinator with numbers before commit.
2. WHEN `pnpm -C web build` runs THEN `check-size.mjs` SHALL pass with entry <= 40 960 B (hard); new groups and routes SHALL have their own caps in `CAPS` / `ROUTE_CAPS` / `ROUTES`; duplication SHALL be removed first; a cap that required functionality still exceeds SHALL be raised by the measured remainder, logged with before/after bytes; no requirement trimmed for size.
3. WHEN a commit changes a cap THEN its message SHALL quote the human ruling "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements."
4. WHEN unit tests run THEN Vitest SHALL cover D2 picker lists (agent change reset, effort = model's list, empty list, recommended never preselected), D3 count, D4 open coord list, D5/R12 every new text arm, D7 grouping and oldest-reason choice, D8 send and Undo timing, R7.2 range check, R5 end reason text, liveness line.
5. WHEN e2e runs THEN Playwright (headless, desktop + mobile projects, scratch browsers in the worktree) SHALL cover every state of 08, 10, 11 (per Q1), 12, 04 Tasks live progress, the 07 pickers per matrix source, board drop -> `request-start`, the limit control and its refusals, D10 no-command-before-confirm, offline/read-only, lazy chunk error + Retry; every test fails on console error or CSP violation.
6. WHEN the fake server (`web/e2e/fake`) serves W4 THEN it SHALL model `GET /api/agents`, `GET`/`PUT /api/limit`, `request-start`, `cancel-start-request`, `grant-merge`, `revoke-merge`, `SystemStatus` with `agents`, `inProgress`, `RepoRow.ci`, and `ItemView.dag`, from generated types only.
7. WHEN the PR is ready THEN every web CI job step SHALL pass locally (pnpm), recorded in the journal.
8. WHEN closeout is written THEN `closeout.md` SHALL hold a requirement-to-test table (every criterion -> test name and file; a criterion without a test says why) and a cap table (cap, before, after, reason), and one section "Designed but not built, and what it needs" listing each omitted card, control or footer from Q1, Q2 and Q8 with the route or data each lacks.

## Non-Functional Requirements

### Code Architecture and Modularity
- New dirs per page: `web/src/needs/`, `web/src/project/`, `web/src/system/`, `web/src/assign/` (Assignments tab, Start card, liveness). Matrix picker shared by form and Start card in one module. Reuse `item/panels.tsx` `part()`, `ui/*`, `move/flow.ts`, `item/confirm.tsx` pattern; no forks.
- All API access through `web/src/client/routes.ts`; `import type` from `../api` only.
- One CSS file per component, `px-` prefix, tokens only. No new runtime or dev dependency.

### Performance
- Entry at main `465dbd5`: 40 041 / 40 960 B (spec-engine closeout). No new static import on the entry graph; `routes.ts` and `board/*` are entry code.
- No polling except D9 (System page open and visible). Matrix read once per form/Start card open; Needs you reads no route.

### Security
- No daemon HTML added; all W4 strings render as text. CSP `default-src 'self'` holds.
- Copy report holds no secret (R11.6). Writes carry idempotency keys and are gated by `writable`.

### Reliability
- A failed write never disappears silently (R13.2). Bulk approve reports per-item outcome (R9.5).
- Unknown enum variants fail `tsc`, not runtime.

### Usability
- Designs followed exactly; every no-frame state listed as a deviation in design.md (per Q4).

### Standing rules (copied into every task in tasks.md)
- Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
- pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
- Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
- Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
- Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
- Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
- Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
- No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.

## Deviations (record-only, gate rulings)

- **DV2 DAG cap override not in W4 (Q2 O1).** Carried requirement (4) and R8.7: no UI action to override a DAG rework cap. Missing route: a UI-listener DAG cap override (human/foreman, mandatory reason). `POST /api/items/{id}/dag` is `On::Cli`, agent-only (`crates/pernix-api/src/dag.rs`). The CLI path exists (K14 holds). W4 ships the dag-cap flag text only.

## Open questions

1. [x] **Q1 Project page data.** No route for charter, standing rulings or context (route list in `crates/pernix-api/src/routes.rs:209-245`; `record-ruling` is a per-item command with no project list). O1 build switcher, Repos, Items by status and Open on the board now; omit Charter, Rulings, Context cards and their edit/add controls until a Rust spec adds routes (rec). O2 keep the `/project` placeholder until those routes exist. O3 show the designed empty states ("No charter yet") (misleading: the feature does not exist). **Ruling (foreman msg_2c17350e97e7): O1.**
2. [x] **Q2 DAG cap override.** Carried requirement (4) asks for the override action with mandatory reason, but `POST /api/items/{id}/dag` is CLI listener only (`crates/pernix-api/src/dag.rs:27`), and the generic `override` command covers round caps only. O1 W4 ships the dag-cap flag text naming the coord; a Rust follow-up opens a UI path (H only, reason mandatory); the 09 Override dialog for DAG caps lands after it (rec). O2 W4 shows the CLI command `pernix spec event <id> override --coord <c> --reason "<text>"` as text for the human to run (new text, no frame). O3 drop the UI action. **Ruling: O1. The cap override action does not ship in W4 (CLI path exists, K14 holds); recorded as deviation DV2 below.**
3. [x] **Q3 Limit control placement.** No frame shows the limit. O1 System status page only (lazy chunk, entry untouched) (rec). O2 also on the board (board is entry code, ~919 B entry headroom). O3 also in the item header when `blocked capacity`. **Ruling: O1 (System status page only, entry untouched).**
4. [x] **Q4 Copy for no-frame states in scope.** Recommended marker, limit view and Set limit confirm, matrix mode row and non-`orca` picker state, saved model/effort outside the current lists, liveness `unknown`, dag-cap flag naming coords, CI recorder row detail and banner, repo states without a frame (`push-needs-credentials`, `fetch-failing`, `fetch-needs-credentials`, `needs-login`, `unreadable`), bulk approve partial failure, Needs-you group for agent-blocked (Q6). O1 architect writes copy in design.md, reusing closeout/CLI texts verbatim where they exist, each listed as a no-frame deviation for the design gate (precedent docs-reports-ui DV5/DV6) (rec). O2 human words each. **Ruling: O1, with the rule "settle behaviour ourselves; no UI text showing internal switch state": the matrix source mode is not shown as a mode; read from Orca normally shows nothing; degraded (agent-only fallback, unreachable, refused) shows a plain user-facing reason reusing the daemon reason text and what still works. Every no-frame text says what the user can see or do, never the name of an internal state. Full copy list at the design gate as no-frame deviations.**
5. [x] **Q5 Tasks view vs rendered ticks.** The rendered Tasks markdown keeps the doc's checkboxes, which can disagree with the DAG count. O1 count from `dag` in the doc header only, doc rendered as-is, note fix says ticks are ignored (rec, matches 04 frame). O2 add a per-coord state list (awaiting impl, verifying, approved, escalated, removed, lost) under the header (new UI, no frame). **Ruling: O1.**
6. [x] **Q6 Needs you and agent-blocked.** `agent-blocked` raises `waiting-human` (`crates/pernix-rules/src/flags.rs:110`), so the nav badge counts it, but screen 10 lists four groups without it. O1 own group, row opens the item (badge = list) (rec). O2 exclude it from the list and from the badge count. O3 exclude from the list only (badge != list). **Ruling: O1 (own group; badge equals the list).**
7. [x] **Q7 Design note fix scope.** Brief scopes the PR to `web/`, yet carried requirements (3) and (6) edit `design/`. The brief's path `design/item/build/p4_docs.py:28` is `design/screens/item/build/p4_docs.py:28`. (a) O1 edit the `.py` note sources only, no `.figcraft` rebuild or PNG re-export (rec; precedent assignee-start L18). O2 also rebuild and re-export the Notes PNGs (figcraft-cli, not a web tool). (b) Also fold spec-engine DV1 texts (`notes.py:7`, `p4_docs.py:58`) and assignee-start L18 stale notes (`notes.py:37` running cap 2 per repo, `:114` shipped matrix and low/medium/high): yes (rec, same files) / no. **Ruling: (a) O1 note sources only, no rebuild or export; (b) yes.**
8. [x] **Q8 Designed content with no data.** Screen 12 footprint footer (P14 not merged, no `SystemStatus` field), "N with Pernix items" terminal count, host name in "pernixd on <host>"; screen 08 "Steps" checklist on Assigned to you. O1 omit each until a field exists, listed as deviations (rec). O2 keep the slot with a placeholder text (new text). **Ruling: O1.**
