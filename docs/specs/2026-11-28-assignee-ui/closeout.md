Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-28-assignee-ui

Spec branch head at closeout: `7bae0a1` (tasks 1-9 merged, coord 5 rework 1 merged). Base: main `465dbd5`. Sources: requirements.md, design.md (Testing Strategy "Requirement-to-test plan", Deviations DV1-DV11, Designed but not built, Gate rulings), [journal.md](./journal.md), `git log 465dbd5..7bae0a1`, `web/scripts/check-size.mjs` at `7bae0a1`, and the coordinator's closeout inputs (msg_4535d0f0a25a).

Review round 1 rework (review-1.md F1-F30, coordinator ruling) is folded into every section below; its test names were found with `grep -nF` at the rework commit. Entry after the rework: 40819 B (section 2.1).

Review round 2 rework (review-2.md F1-F15, coordinator ruling, final round) is folded in the same way; its test names were found with `grep -nF` at the round 2 commit. Entry after round 2: 40822 B (section 2.6).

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
| R2.3 | `src/assign/matrix.test.ts`: "an agent without models is agent-only and the create body sends null model and effort"; `src/form/state.test.ts`: "agent-only agent (DS2) -> edit-agent-model with a null model, then the effort clear (F1)"; `e2e/pickers.spec.ts`: "agent-only agent: model and effort fixed, create sends null" |
| R2.4 | `src/assign/matrix.test.ts`: "recommended adds the helper only: order, default and selection unchanged"; `e2e/pickers.spec.ts`: "recommended marker: in the option's name only, never preselected" |
| R2.5 | `src/assign/matrix.test.ts`: "nothing when read from Orca normally", "each degraded source says what still works, with the daemon reason verbatim", "no output names the source mode"; `e2e/pickers.spec.ts`: "plain reason with the daemon's text, no mode name" |
| R2.6 | `src/assign/matrix.test.ts`: "a saved value Orca no longer lists is prepended with the CL4 helper"; `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)"; `e2e/pickers.spec.ts`: "saved values Orca no longer lists stay current with CL4"; `src/assign/matrix.test.ts`: "unlisted saved agent or model: never clear first (the daemon refuses it)"; `e2e/assign.spec.ts`: "Start card agent change away from an unlisted saved agent with an effort (review 2 F1)" |
| R2.7 | `e2e/assign.spec.ts`: "Start card edits send edit-agent-model and edit-effort (R2.7)", "Start -> request-start; banner, busy Start and locked pickers come from the daemon's view", "Start card model change clears the effort before edit-agent-model (F1)"; `src/assign/matrix.test.ts`: "model change under a listed agent and model: clear first, then the model", "agent change: agent with no model first, then the clear", "unlisted saved agent or model: never clear first (the daemon refuses it)", "no stored effort: model then effort; effort alone; nothing changed"; `src/form/state.test.ts`: "every field changed: DS5 order and contents"; `e2e/fake.spec.ts`: "edit-agent-model and edit-effort check the stored effort like matrix.rs (F1)"; `e2e/assign.spec.ts`: "Start card agent change away from an unlisted saved agent with an effort (review 2 F1)". The fake's `edit-agent-model` and `edit-effort` run the whole `Matrix::check` (agent-missing, model-missing, effort; review 2 F5). |
| R2.8 | `src/form/page.test.tsx`: "before the agent list is read, Agent, Model and Effort show the saved values read-only (DS2)"; `e2e/pickers.spec.ts`: "read error: Retry, saved values read-only meanwhile, typed values kept" (503 with the daemon body `detail.unavailable.reason`, review 2 F7) |
| R3.1 | `src/item/header-actions.test.tsx`: "startAction cases", "Start is the first Primary; Move to… and Edit stay (DV8)"; `e2e/assign.spec.ts`: "Ready to start: Start first Primary, Start card with pickers and caption, empty history" |
| R3.2 | `src/item/header-actions.test.tsx`: "Start sends request-start; network loss retries once with the same key; 200 sets the view"; `e2e/fake.spec.ts`: "request-start follows start.rs check_request: status and startRequest branches (F13)"; `e2e/assign.spec.ts`: "Start -> request-start; banner, busy Start and locked pickers come from the daemon's view"; `src/assign/model.test.ts`: "200: the daemon's view, else a re-read, then the done text", "failure: toast and the error text; no view applied" (`sendApplied`, review 2 F8), "Planned, not held by you, no open assignment" (`canStart`, review 2 F10) |
| R3.3 | `src/item/item.test.tsx`: "start request: Info, agent · model, Cancel request", "CL7: no model names the agent only"; `src/item/header-actions.test.tsx`: "busy and disabled while a start request is set"; `e2e/assign.spec.ts`: "CL7: no model, the banner names the agent only" |
| R3.4 | `e2e/assign.spec.ts`: "Cancel request sends cancel-start-request; the banner clears from the answer"; `src/assign/model.test.ts`: "200: the daemon's view, else a re-read, then the done text" (Notice cancel through `sendApplied`, review 2 F8) |
| R3.5 | `src/move/flow.test.ts`: "needs.assignee is allowed with the start hint on every targets path (DS8)", "choosing an assignee-needing target sends request-start without optimistic paint", "a failed start request says so, not a move (F22)"; `src/move/needs.test.ts`: "an assignee need sends request-start and opens no dialog (DS8)"; `src/move/move.test.tsx`: "an assignee-needing target is an allowed row with the start hint (DS8)"; `e2e/drag-start.spec.ts`: " sends request-start; the card stays Planned", "Move to: the In Progress row shows the start hint and sends request-start" |
| R3.6 | `src/item/header-actions.test.tsx`: "startAction cases" (restart only in Specifying and In Progress, F4), "terminal gone: Request restart (Primary) and Drop assignment (Secondary)", "Request restart sends request-start; announces CL8"; `src/item/item.test.tsx`: "terminal gone: Error, agent name, heartbeat time, Open History", "liveness gone without the flag, and the flag without liveness, both raise it"; `e2e/assign.spec.ts`: "Terminal gone: Error banner, Request restart sends request-start", "Drop assignment opens the Move back to Planned confirm"; `src/item/header-actions.test.tsx`: "review 2 F11: terminal gone and a doc to review: Request restart is Secondary" |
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
| R7.2 | `src/system/model.test.ts`: "limitValue: 1..=99 whole numbers only (R7.2, CL17)"; `e2e/limit.spec.ts`: "field: numeric input, helper, range errors keep Set limit off (R7.2, CL15, CL17)", "D10: no PUT before confirm, old value until the 200, then the returned view", "review 2 F3: a dropped reply retries once with the same key" |
| R7.3 | `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)"; `e2e/limit.spec.ts`: "refusal actor-not-allowed override reads as the limit seam text (CL18)", "refusal bad-request shows the range error under the field (R7.3)" |
| R7.4 | `src/text/flags.test.ts`: "capacity names the in-progress limit, with count/limit when known (D5)"; `src/text/pre.test.ts`: "matrix and limit precondition texts (R12.1, R12.3)"; `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)"; `e2e/assign.spec.ts`: "CL10: a capacity-blocked Start card names the in-progress limit (R7.4)" |
| R7.5 | `e2e/system.spec.ts`: "poll (design gate ruling): every 5 s while visible and focused; none after hide or blur; resumes on return", "R7.5: the limit card shows each read's count and limit (F11)"; `e2e/assign.spec.ts`: "CL10: the Start card caption follows each board read's count/limit (R7.5, F2, F11)" |
| R8.1 | `src/docs/docs.test.tsx`: "Tasks record ends with the DAG count; none without dag; other docs never count"; `e2e/tasks-progress.spec.ts`: "04: Tasks record shows the DAG count and updates live on a dag event" |
| R8.2 | `e2e/tasks-progress.spec.ts`: "04: Tasks record shows the DAG count and updates live on a dag event" |
| R8.3 | `src/docs/docs.test.tsx`: "Tasks record ends with the DAG count; none without dag; other docs never count" |
| R8.4 | `src/docs/docs.test.tsx`: "ticked boxes never count and the rendered markdown is unchanged" (Q5 O1: nothing added for `lost` / `escalated`; escalation surfaces as the dag-cap banner, R8.5) |
| R8.5 | `src/text/flags.test.ts`: "dag-cap names escalated coords in document order (CL19)"; `src/item/item.test.tsx`: "dag cap: Warning naming escalated coords (CL19, CL20)"; `e2e/tasks-progress.spec.ts`: "dag-cap banner names the escalated coord with the foreman body and no override" |
| R8.6 | `src/text/rules.test.ts`: "dag-incomplete names open coords in document order, approved and removed left out (CL21)" (a view listing no open coord falls back to the count text, F21); `src/text/pre.test.ts`: "matrix and limit precondition texts (R12.1, R12.3)" (`dag-complete` text); `e2e/tasks-progress.spec.ts`: "move to Code Review refused with dag-incomplete names the open coords" |
| R8.7 | No test: not built (Q2 O1, DV2). See section 4. |
| R9.1 | `src/needs/model.test.ts`: "the five waiting-human reasons", "each item once, under its oldest waiting-human reason", "groups by oldest row, rows oldest first", "a reason unknown at runtime has no group, so the page never indexes TITLES with it (F19)"; `e2e/needs.spec.ts`: "10 Normal: groups oldest first, merges all selected, ages, links, no command", "10 desktop table header is the shared Table header (F8)" |
| R9.2 | `e2e/needs.spec.ts`: "10 Normal: groups oldest first, merges all selected, ages, links, no command", "10 Partial selection: unselect one, the count and header follow", "10 desktop table header is the shared Table header (F8)" (Updated column, `<age> ago` from `statusSince`, review 2 F4) |
| R9.3 | `src/needs/bulk.test.ts`: "one grant per id, each with its own key"; `e2e/needs.spec.ts`: "10 Confirm: names the count and rows; Cancel sends nothing (D10)", "10 Approved + Undo: one grant per item with its own key, Undo revokes them", "DS1: the confirm chunk loads on the Approve press, the dialog opens after it, no command before confirm" |
| R9.4 | `src/needs/bulk.test.ts`: "Undo revokes the applied ids only", "expires after 5 s", "close ends Undo without the expiry callback"; `e2e/needs.spec.ts`: "10 Approved: Undo is gone after 5 s", "alerts with Retry; Retry resends the failed revoke with its key (DS14, R14.2)" |
| R9.5 | `src/needs/bulk.test.ts`: "per-id outcome with the refusal text"; `e2e/needs.spec.ts`: "names each refused item, keeps it selected; Undo revokes applied only" |
| R9.6 | `src/needs/model.test.ts`: "hrefs per group"; `e2e/needs.spec.ts`: "10 Normal: groups oldest first, merges all selected, ages, links, no command" |
| R9.7 | `e2e/needs.spec.ts`: "10 Empty: Nothing needs you with a link to the board" |
| R9.8 | `src/needs/model.test.ts`: "badge count equals the listed count, agent-blocked included"; `e2e/needs.spec.ts`: "live rows on SSE: new merge arrives unselected, a cleared one leaves"; `e2e/badge.spec.ts`: "badge count equals the Needs you listed count, agent-blocked included" |
| R10.1 | `src/system/model.test.ts`: "defaults to the first project by name", "syncWord: in-sync reads Synced from the newer of push and fetch, else repoText"; `e2e/project.spec.ts`: "11 Normal: first project by name, header, Repos with sync state, Items by status", "Open on the board filters the board to the project", "no items: CL41 and zero counts", "no projects: CL42", "Synced <age> follows the clock with no poll (F5)" |
| R10.2 | `src/system/model.test.ts`: "?p= picks that project", "an unknown key falls back to the default"; `e2e/project.spec.ts`: "Switch project: replaces the URL, keeps board filters" |
| R10.3 | No test: not built (Q1 O1, DV1). See section 4. |
| R10.4 | `e2e/project.spec.ts`: "11 Loading: skeleton cards, no spinner", "offline: the page stays readable and has no write control" |
| R11.1 | `src/system/model.test.ts`: "12 Healthy cards", "starts at login per service manager (CL32)", "Up since matches assign/model dayTimeText (F15: Sept, not Sep)"; `e2e/system.spec.ts`: "12 Healthy: header, cards, limit card, repos, no banner and no Agent list row", "poll (design gate ruling): every 5 s while visible and focused; none after hide or blur; resumes on return", "Checked <age> keeps counting while the poll is paused (F5)" |
| R11.2 | `src/system/model.test.ts`: "every RepoState (CL23-CL27 and framed states)", "unavailable: not reachable, no answer since HH:MM, terminals unknown"; `e2e/system.spec.ts`: "12 Degraded: push banner + Retry push, every repo state, CI rows and one CI banner per command", "12 Orca disconnected: banner + Retry, Not reachable, no answer since, terminals unknown", "Orca too old: Needs an update with its caption", "12 mobile repo rows: Never pushed, Push failed <age> (F9)"; `src/system/model.test.ts`: "repoCells: project name, missing values, CI line" (F9 push text) |
| R11.3 | `src/system/model.test.ts`: "every CiRecState (CL28)", "repoCells: project name, missing values, CI line", "ciBanners: one per command for auth-failed / gh-missing, repos listed (CL29)"; `e2e/system.spec.ts`: "12 Degraded: push banner + Retry push, every repo state, CI rows and one CI banner per command" |
| R11.4 | `src/system/model.test.ts`: "Agent list row only when degraded, daemon reason verbatim, never a mode name (CL5)", "the CL5 copy matches the pickers' notice for every source"; `e2e/system.spec.ts`: "Agent list row when the matrix is " |
| R11.5 | `e2e/system.spec.ts`: "12 Healthy: header, cards, limit card, repos, no banner and no Agent list row", "in-progress limit card absent without inProgress" |
| R11.6 | `src/system/model.test.ts`: "holds the shown values", "holds no token, cookie, session, install dir, journal damage, web state or repo path", "drops the credentials command and its lead-in; keeps the state word (F16)"; `e2e/system.spec.ts`: "Copy report copies the shown values only", "Copy report failure toast" |
| R11.7 | `e2e/system.spec.ts`: "12 Daemon unreachable: shell error page", "12 Loading: skeleton cards and Checking…" |
| R11.8 | No test: not built (Q8 O1, DV5). See section 4. |
| R12.1 | `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)"; `src/text/pre.test.ts`: "matrix and limit precondition texts (R12.1, R12.3)"; `e2e/assign.spec.ts`: "Start with no model: the R12.1 matrix text (review 2 F6)" (the fake's Planned `request-start` refuses with `preconditions` agent-set/model-set like `check_request`) |
| R12.2 | `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)" |
| R12.3 | `src/text/flags.test.ts`: "capacity names the in-progress limit, with count/limit when known (D5)"; `src/text/history.test.ts`: "capacity override names the in-progress item limit (D5, F10)"; `src/text/pre.test.ts`: "matrix and limit precondition texts (R12.1, R12.3)"; `src/text/rules.test.ts`: "start, limit and matrix seam texts (R3.7, R7.3, R12.1-12.3)" |
| R12.4 | `src/text/flags.test.ts`: "dag-cap names escalated coords in document order (CL19)"; `src/text/rules.test.ts`: "dag-incomplete names open coords in document order, approved and removed left out (CL21)" |
| R12.5 | `src/system/model.test.ts`: "the CL5 copy matches the pickers' notice for every source" walks a `Record<MatrixSource, true>`, so a new source fails `tsc` there. `pnpm -C web typecheck` (`tsc`) fails on a missing arm: `src/system/model.ts` `notice()` has no default arm (TS2366), `src/assign/matrix.ts` `notice()` likewise; other new switches end in `assertNever` (`src/system/model.ts` `repoText`/`ciWord`/`orcaText`/`starts`, `src/assign/model.ts`, `src/text/{rules,flags,pre}.ts`) or `r satisfies never; return null` (`src/needs/model.ts`, F19). |
| R13.1 | `src/item/header-actions.test.tsx`: "offline: disabled with the reconnect reason"; `e2e/assign.spec.ts`: "offline disables Start, Cancel request, pickers, Request restart and Drop assignment", "another login's item: no Start; Cancel request and pickers read-only with the reason"; `e2e/limit.spec.ts`: "read-only disables Set limit with the reconnect reason (R13.1)"; `e2e/needs.spec.ts`: "offline: Approve disabled with the reconnect reason"; `e2e/project.spec.ts`: "offline: the page stays readable and has no write control" |
| R13.2 | `src/assign/model.test.ts`: "a failed press keeps its key for the next press; a new key only after success", "keys are per item and body", "replayed with no itemView is a success (R13.2, F12)", "review 2 F2: a held key survives only while the item is unchanged"; `src/item/header-actions.test.tsx`: "Start sends request-start; network loss retries once with the same key; 200 sets the view", "a failed press keeps its key for the next press; a new key only after success (DS14)", "replayed with no itemView re-reads the item and announces (R13.2, F12)"; `src/needs/bulk.test.ts`: "network loss retries once with the same key", "network loss twice reports a retry text", "a failed id keeps its key for the next send; a new key only after success", "replayed with no itemView counts as applied, so Undo covers it (F12)"; `e2e/needs.spec.ts`: "alerts with Retry; Retry resends the failed revoke with its key (DS14, R14.2)". `e2e/limit.spec.ts`: "review 2 F3: a dropped reply retries once with the same key"; `e2e/system.spec.ts`: "review 2 F3: Retry push and Retry (Orca) retry once with the same key on a dropped reply". `sendCommand` holds one key per item and body until a 200 (Start, Request restart, Cancel request, Start card edits, Approve merges, Undo) and drops an item's keys on any live event for it or a resync (review 2 F2); SystemPage `write` uses the same `Keys` class (`client/assign.ts`, review 2 F9). `sendCommand`, Set limit, Retry push and Retry (Orca) retry once on a network failure with the same key (review 2 F3). |
| R13.3 | `e2e/system.spec.ts`: "read failure keeps the last check with Retry (CL34)"; `e2e/pickers.spec.ts`: "read error: Retry, saved values read-only meanwhile, typed values kept" |
| R14.1 | `e2e/a11y.spec.ts`: ": named controls, labelled fields, every Tab stop in main shows focus", "key W4 controls are reached by Tab", "recommended marker and liveness state are in the accessible name, not colour alone"; `src/ui/controls.test.tsx`: "an enabled option's helper is part of its accessible name (R14.1)" |
| R14.2 | `e2e/a11y.spec.ts`: "polite announcements: start request, cancel, refusal", "polite announcements: limit change, bulk approve and Undo; refusal as an alert", "errors are alerts: limit refusal in the confirm, chunk failure with Retry"; `e2e/needs.spec.ts`: "alerts with Retry; Retry resends the failed revoke with its key (DS14, R14.2)" (Undo failure is `role="alert"`) |
| R14.3 | `e2e/a11y.spec.ts`: "focus returns to the trigger after a confirm or bottom sheet closes", "a confirmed success moves focus to the card heading or the page h1 (R14.3, F3)" |
| R14.4 | `e2e/a11y.spec.ts`: "no horizontal page scroll at 1440, 393 and 320; tables scroll in their own box", "dark theme: W4 surfaces follow the tokens" |
| R14.5 | `e2e/a11y.spec.ts`: "W4 pages: Needs you, Project, System, Assignments" (describe block, existing patterns only, NG4) |
| R15.1 | No test: design note sources, checked by grep at `7bae0a1`. `design/screens/item/build/p4_docs.py:28` holds "Live progress from the recorded DAG state: a task counts once its verify round is approved. Ticked boxes are ignored."; `:71` holds "Tasks shows live progress from the recorded DAG state while the item is In Progress". Also folded (Q7 b): `p4_docs.py:58`, `design/screens/board/build/notes.py:7`, `:37`, `:114`. Commit `10a4023`. |
| R15.2 | No test: grep at `7bae0a1`, `design/screens/board/build/notes.py:118-119` holds "An edge resolves when the other item is Done. The gate point picks which of this item's moves waits for it". |
| R15.3 | This file, section 3, DV6. |
| R16.1 | `scripts/check-size.test.mjs`: "assignee-ui rows: three root page groups on their own routes, AssignTab with the item page". Journal gate lines for task 1 (foreman msg_164da8080d37) and every later entry ask (section 2). |
| R16.2 | `scripts/check-size.test.mjs`: "assignee-ui task 2 caps: FormPage with the matrix pickers, form routes, chunk-hash noise raises", "assignee-ui task 3 caps: Start controls in ItemPage, AssignTab with the shared pickers chunk", "assignee-ui task 4 caps: Tasks DAG count in the shared DocHead", "assignee-ui task 6 caps: System status page with the limit card, confirm loaded on the gesture", "assignee-ui rework of task 5: Needs you loads the confirm on the gesture, chunk-hash noise raises", "assignee-ui task 7 caps: Project page with the shared Select, system model and StatusChip chunks", "assignee-ui task 9 caps: Needs you lowered to measured, gone Heartbeat in AssignTab, chunk-hash noise raises", "form routes cap at 64400, /items/:id at 60736, /board at 41150", "assignee-ui review rounds 1-2 caps: shared assign/model chunk (sendCommand in Needs you), round 1 F1-F26, round 2 F1-F15 (Keys in client/assign, Updated column)", "assignee-ui fix r2 caps: own-event key filter in the shared assign/model chunk, chunk-hash noise raises"; `pnpm -C web build` runs `check-size.mjs`. |
| R16.3 | No test: every cap-changing commit (`0f391ee`, `3df9579`, `743ffbf`, `e30f871`, `3c159c6`, `841a450`, `8c1cd58`, `3a0a7f8`, `cf9daf7`, `19dc04b`) quotes the ruling (`git log 465dbd5..7bae0a1 --grep "Do not sacrifice functionality"`); so does the review round 1 cap commit (section 2.5). |
| R16.4 | Unit files above: `src/assign/matrix.test.ts` (D2), `src/docs/docs.test.tsx` (D3), `src/text/rules.test.ts` (D4), `src/text/{rules,flags,pre}.test.ts` (D5, R12), `src/needs/model.test.ts` (D7), `src/needs/bulk.test.ts` (D8), `src/system/model.test.ts` (R7.2), `src/assign/model.test.ts` (R5, liveness line). |
| R16.5 | E2E specs above, desktop + mobile projects; `e2e/test.ts` fails every test on a console error, page error or CSP violation; `e2e/budget.spec.ts`: ": no /api/* requests, one stream and no confirm chunk over 120 s" (B8 idle for `/needs-you`, `/project`, `/items/:id/assignments`). |
| R16.6 | `e2e/fake.spec.ts`: "withLiveness gives every agent entry a state and covers every LivenessState"; the fake serves `GET /api/agents` (`onAgents`), `GET`/`PUT /api/limit` (`onLimit`), the start, cancel, edit, grant and revoke commands (request-start per `start.rs` `check_request`, F13; edit-agent-model / edit-effort check the stored effort per `matrix.rs`, F1), `SystemStatus` with `agents`, `inProgress`, `projects`, `RepoRow.ci`, and `ItemView.dag`, from generated types only. |
| R16.7 | Evidence: coordinator one-off at PR head, ci-evidence.md. |
| R16.8 | This file. |

## 2. Bundle caps

All values gzip bytes, from `web/scripts/check-size.mjs` at `465dbd5` (before) and `7bae0a1` (after). Every cap was set to the measured size after duplication was removed (R16.2); per-commit before/after lines are in each commit message.

### 2.1 Entry

| Cap | Before | After | Reason |
|---|---|---|---|
| entry (`ENTRY_BUDGET`) | 40960 (measured 40041) | 40960 (measured 40822 after review round 2; 40819 after review round 1; 40775 at `19dc04b`) | Budget unchanged. Measured +781 B (+44 in review round 1, section 2.5; +3 in review round 2, section 2.6). |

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
| `src/form/FormPage.tsx` | 20138 | 23578 | Matrix pickers in the form (task 2, net of `form/agents.ts`, `Suggest`, `EFFORTS` removal); shared Pickers chunk split overhead (task 3, +1781 B over the task 2 cap 20920 -> 22742, see below); StatusChip split (task 5), `client/assign` shared chunk (task 6), Select split (task 7), hash noise. Review rounds 1 and 2 (sections 2.5, 2.6). |
| `src/item/ItemPage.tsx` | 14860 | 17304 | Assignments tab and `assign` part (task 1); Start controls, notice arms, Details liveness (task 3); StatusChip split (task 5); hash noise. Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `src/needs/NeedsPage.tsx` | none | 6282 | New page (task 5); gesture-loaded confirm with Retry (task 5 rework, 4630 -> 4897); lowered to measured (task 9). Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `src/project/ProjectPage.tsx` | none | 7233 | New page (task 7). |
| `src/system/SystemPage.tsx` | none | 7788 | New page with limit card, CI rows and banners (task 6); hash noise. Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `src/assign/AssignTab.tsx` | none | 9376 | New panel (task 3); `client/assign` shared chunk (task 6); Select split (task 7); gone Heartbeat text (task 9). Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `src/item/ConfirmDialog.tsx` | 1764 | 1764 | Touched (optional `children`, task 5); measured 1622 -> 1635, under cap. |
| `src/docs/DocsTab.tsx` | 8617 | 8617 | Touched through `docs/DocHead.tsx` (task 4); the cost lands on the routes below, group under cap. |

FormPage +1781 split overhead (task 3, foreman msg_63adf4c7d32c), no-duplication proof from the `e30f871` commit message (sourcemap build into scratch): base FormPage chunk held form/text, errors, locks, ui/Radio, MainPanel, ui/Select, client/assign, assign/matrix, assign/Pickers, Deps, state, SidePanels, client/create, submit, FormPage. After: FormPage chunk = form/errors, ui/Radio, MainPanel, Deps, state, SidePanels, client/create, submit, FormPage; Pickers chunk = form/locks, form/text, ui/Select, client/assign, assign/matrix, assign/Pickers; AssignTab chunk = AssignTab only. No module in two chunks. CSS: FormPage 99 rules -> FormPage 58 + Pickers 41, 0 in both, 0 lost, 0 new. The raise is import/export linkage of about 50 bindings across the split, not duplicated code.

### 2.3 Routes (`ROUTE_CAPS`, default `ROUTE_BUDGET` 53248)

| Route | Before | After | Reason |
|---|---|---|---|
| `/board` | 40995 | 41150 | Entry growth (liveness dot, dep lists) and hash noise. Review rounds 1 and 2 (sections 2.5, 2.6). |
| `/items/:id` | 57529 | 60745 | Entry growth plus ItemPage group growth. Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `/items/new` | 60375 | 64400 | Entry growth plus FormPage group growth (pickers). Review rounds 1 and 2 (sections 2.5, 2.6). |
| `/items/:id/edit` | 60375 | 64400 | Same as `/items/new`. Review rounds 1 and 2 (sections 2.5, 2.6). |
| `/items/:id/threads` | 64275 | 67418 | Entry plus ItemPage growth. Review rounds 1 and 2 (sections 2.5, 2.6). |
| `/items/:id/threads+compose` | 69077 | 72222 | Entry plus ItemPage growth. Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `/items/:id+stage` | 62089 | 65263 | Entry plus ItemPage growth. Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `/items/:id/docs` | 61044 | 64284 | Entry plus ItemPage growth; DocHead DAG count (task 4, +30). Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `/items/:id/reports` | 60518 | 63708 | Entry plus ItemPage growth. Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `/items/:id/attachments/:at` | 67656 | 70920 | Entry plus ItemPage growth; DocHead shared with AnnotateView (task 4, +28). Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `/items/:id/attachments/:at+note` | 72661 | 75924 | Same as above (task 4, +18). Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `/needs-you` | none (53248) | 47095 | New route; ConfirmDialog no longer walked after the task 5 rework (46665 -> 45565). Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |
| `/project` | none (53248) | 48049 | New route (task 7). Review round 2 (section 2.6). |
| `/system` | none (53248) | 48609 | New route (task 6). Review rounds 1 and 2 (sections 2.5, 2.6). |
| `/items/:id/assignments` | none (53248) | 65866 | New route: ItemPage + AssignTab. Review rounds 1 and 2 (sections 2.5, 2.6). Fix r2 (section 2.7). |

Out of scope: 16 pre-W4 caps sit above their measured size (journal, coord 9 note); W4 did not lower them.

### 2.4 Size choices recorded

- CL5 copy is duplicated as text in `web/src/system/model.ts` instead of importing `assign/matrix.ts` (importing it split a new shared chunk: entry about 40784 B, over the 40760 line of foreman msg_5ff939849eaf). The two copies are pinned equal by `src/system/model.test.ts`: "the CL5 copy matches the pickers' notice for every source". Listed as DV16.
- NeedsPage keeps the literal "Couldn't open." instead of `OPEN_FAILED` from `web/src/docs/text.ts`: the import pulls `docs/text` into the Needs group (+1141 B). Listed as DV17.

### 2.5 Review round 1 rework

Caps set to measured (gzip bytes) after the F1-F26 fixes. Ruling quoted in the commit message: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements." Columns: cap at `465dbd5`, cap before the rework (`50af087`), cap after.

| Cap | 465dbd5 | Before | After | Delta | Reason |
|---|---|---|---|---|---|
| `src/form/FormPage.tsx` | 20138 | 23348 | 23402 | +54 | `modelSends` in `assign/matrix` (F1), shared by the form diff |
| `src/item/ItemPage.tsx` | 14860 | 16523 | 16896 | +373 | split of the shared `assign/model` chunk (needs it too); F26 helpers, F4, F14 `hhmm` sites |
| `src/needs/NeedsPage.tsx` | none | 4892 | 5798 | +906 | `bulk.ts` uses `sendCommand` (F26): the shared `assign/model` chunk (+832) joins the group; Undo Retry (F6), table header (F8), focus (F3) |
| `src/system/SystemPage.tsx` | none | 7632 | 7636 | +4 | `useNow` (F5), push text (F9), local day text (F15), focus (F3) |
| `src/assign/AssignTab.tsx` | none | 8210 | 9055 | +845 | shared `assign/model` chunk now counted beside ItemPage; `modelSends` (F1), `flagReasonText` (F20) |
| `/board` | 40995 | 41106 | 41148 | +42 | entry growth (section 2.1) |
| `/items/:id` | 57529 | 59924 | 60343 | +419 | ItemPage group growth (shared `assign/model` chunk) plus entry |
| `/items/:id/threads` | 64275 | 66664 | 67022 | +358 | ItemPage group growth (shared `assign/model` chunk) plus entry |
| `/items/:id/threads+compose` | 69077 | 71465 | 71823 | +358 | ItemPage group growth (shared `assign/model` chunk) plus entry |
| `/items/:id+stage` | 62089 | 64485 | 64865 | +380 | ItemPage group growth (shared `assign/model` chunk) plus entry |
| `/items/:id/docs` | 61044 | 63510 | 63890 | +380 | ItemPage group growth (shared `assign/model` chunk) plus entry |
| `/items/:id/reports` | 60518 | 62920 | 63312 | +392 | ItemPage group growth (shared `assign/model` chunk) plus entry |
| `/items/:id/attachments/:at` | 67656 | 70108 | 70527 | +419 | ItemPage group growth (shared `assign/model` chunk) plus entry |
| `/items/:id/attachments/:at+note` | 72661 | 75114 | 75535 | +421 | ItemPage group growth (shared `assign/model` chunk) plus entry |
| `/items/new` | 60375 | 64123 | 64221 | +98 | FormPage group growth plus entry |
| `/items/:id/edit` | 60375 | 64123 | 64221 | +98 | FormPage group growth plus entry |
| `/needs-you` | none (53248) | 45667 | 46617 | +950 | NeedsPage group growth plus entry |
| `/system` | none (53248) | 48407 | 48451 | +44 | SystemPage group growth plus entry |
| `/items/:id/assignments` | none (53248) | 65212 | 65574 | +362 | ItemPage group growth (shared `assign/model` chunk) plus entry |

Entry 40775 -> 40819 (+44, coordinator ruling O2, msg_5782acd735a8): preload dep-list name for the shared `assign/model` chunk +17; F21 and F22 text branches in `text/rules.ts` and `move/flow.ts` +20; F10 history text +5; `useNow` re-render in SystemPage and ProjectPage +4 (hash and dep-list noise); `hhmm` moved from `shell/OfflineBanner.tsx` into `time.ts` with the import reorder, the rest. `dayTimeText` stays off the entry (+43 B in `time.ts`), see DV22. Measured variants before the ruling: all fixes with `dayTimeText` in `time.ts` 40869; with it in `item/HistoryList` the item chunk split into `history` and `kv` chunks (+1000 B on every item route), so it lives in `assign/model`.

### 2.6 Review round 2 rework

Caps set to measured (gzip bytes) after the F1-F15 fixes. Ruling quoted in the commit message: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements." Columns: cap at `465dbd5`, cap before round 2 (`c226f91`, the current caps then), cap after.

| Cap | 465dbd5 | Before | After | Delta | Reason |
|---|---|---|---|---|---|
| `src/form/FormPage.tsx` | 20138 | 23402 | 23578 | +176 | `Keys` moved into the shared `client/assign` chunk (F9); `modelSends` null-model order and matrix cache in `assign/matrix` (F1) |
| `src/item/ItemPage.tsx` | 14860 | 16896 | 17285 | +389 | the shared `client/assign` chunk (278 B, now holding `Keys`) joins the item graph through `assign/model` (F9); `sendApplied` and the live-event key drop (F2, F8), `canStart` (F10), one Primary (F11) |
| `src/needs/NeedsPage.tsx` | none | 5798 | 6258 | +460 | Updated column and its CSS (F4); `client/assign` chunk through `assign/model` (F9); `assign/model` growth (F2, F8, F10) |
| `src/system/SystemPage.tsx` | none | 7636 | 7787 | +151 | `Keys` from `client/assign` and `retryOnce` for Retry push, Retry (Orca) and Set limit (F3, F9) |
| `src/assign/AssignTab.tsx` | none | 9055 | 9357 | +302 | `assign/model` growth (F2, F8, F10) and `modelSends` (F1), counted beside ItemPage |
| `/board` | 40995 | 41148 | 41150 | +2 | entry +3 (dep-list indices, section 2.6) |
| `/items/:id` | 57529 | 60343 | 60736 | +393 | ItemPage group growth (`client/assign` chunk through `assign/model`) plus entry |
| `/items/:id/threads` | 64275 | 67022 | 67418 | +396 | ItemPage group growth (`client/assign` chunk through `assign/model`) plus entry |
| `/items/:id/threads+compose` | 69077 | 71823 | 72219 | +396 | ItemPage group growth (`client/assign` chunk through `assign/model`) plus entry |
| `/items/:id+stage` | 62089 | 64865 | 65254 | +389 | ItemPage group growth (`client/assign` chunk through `assign/model`) plus entry |
| `/items/:id/docs` | 61044 | 63890 | 64275 | +385 | ItemPage group growth (`client/assign` chunk through `assign/model`) plus entry |
| `/items/:id/reports` | 60518 | 63312 | 63704 | +392 | ItemPage group growth (`client/assign` chunk through `assign/model`) plus entry |
| `/items/:id/attachments/:at` | 67656 | 70527 | 70913 | +386 | ItemPage group growth (`client/assign` chunk through `assign/model`) plus entry |
| `/items/:id/attachments/:at+note` | 72661 | 75535 | 75920 | +385 | ItemPage group growth (`client/assign` chunk through `assign/model`) plus entry |
| `/items/new` | 60375 | 64221 | 64400 | +179 | FormPage group growth plus entry |
| `/items/:id/edit` | 60375 | 64221 | 64400 | +179 | FormPage group growth plus entry |
| `/needs-you` | none (53248) | 46617 | 47080 | +463 | NeedsPage group growth plus entry |
| `/project` | none (53248) | 48008 | 48049 | +41 | `retryOnce` in the shared `system/model` chunk (F3) plus entry |
| `/system` | none (53248) | 48451 | 48609 | +158 | SystemPage group growth plus entry |
| `/items/:id/assignments` | none (53248) | 65574 | 65861 | +287 | ItemPage group growth (`client/assign` chunk through `assign/model`) plus entry |

Entry 40819 -> 40822 (+3, within the coordinator's 40830 line for preload dep-list growth). A diff of the entry against a `c226f91` build, with chunk hashes masked, shows only `__vite__mapDeps` changes: the `client/assign` chunk name moves in the list and joins the item route lists. No entry module changed.

Measured variants: `Keys` imported from `form/submit.ts` pulled the form modules into the item, Needs and System groups (+6.4 KB, +6.5 KB, +6.2 KB); `Keys` in its own `client/keys.ts` split a new shared chunk whose name put the entry at 40838, over the 40830 line. `Keys` lives in `client/assign.ts`, a chunk FormPage, SystemPage and AssignTab already load.

### 2.7 Fix r2 (own-event key filter)

Caps set to measured (gzip bytes) after the DV26 own-event exception in `assign/model.ts`. Ruling quoted in the commit message: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements." Columns: cap before (`c09134c`), cap after. Caps not listed measured at or under their cap.

| Cap | Before | After | Delta | Reason |
|---|---|---|---|---|
| `src/item/ItemPage.tsx` | 17285 | 17304 | +19 | `assign/model` own-event key filter (DV26) |
| `src/needs/NeedsPage.tsx` | 6258 | 6282 | +24 | `assign/model` own-event key filter (DV26) |
| `src/system/SystemPage.tsx` | 7787 | 7788 | +1 | chunk-hash noise |
| `src/assign/AssignTab.tsx` | 9357 | 9376 | +19 | `assign/model` own-event key filter (DV26) |
| `/items/:id` | 60736 | 60745 | +9 | group growth plus chunk-hash noise |
| `/items/:id/threads+compose` | 72219 | 72222 | +3 | group growth plus chunk-hash noise |
| `/items/:id+stage` | 65254 | 65263 | +9 | group growth plus chunk-hash noise |
| `/items/:id/docs` | 64275 | 64284 | +9 | group growth plus chunk-hash noise |
| `/items/:id/reports` | 63704 | 63708 | +4 | group growth plus chunk-hash noise |
| `/items/:id/attachments/:at` | 70913 | 70920 | +7 | group growth plus chunk-hash noise |
| `/items/:id/attachments/:at+note` | 75920 | 75924 | +4 | group growth plus chunk-hash noise |
| `/needs-you` | 47080 | 47095 | +15 | group growth plus chunk-hash noise |
| `/items/:id/assignments` | 65861 | 65866 | +5 | group growth plus chunk-hash noise |

Entry 40822 -> 40813 (-9, chunk-name hash only, no entry module changed).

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
- **DV17** NeedsPage and the limit card keep the literal "Couldn't open." instead of `OPEN_FAILED` from `docs/text.ts` (section 2.4) (task 9; review round 1 F24 made the limit card's text the same).
- **DV18** Needs you loads its confirm chunk through `pages/lazy` `loader()`, not `item/panels.tsx` `part()`: importing `panels` moved the entry to 40766 B, over the 40760 line. Same loader `part()` wraps; gesture load and intent prefetch as designed (task 5 rework). The ConfirmDialog gesture load itself is as designed and is not a deviation (foreman msg_7bc156fa4e66).
- **DV19** DS12 h1 is "pernixd" (12 header); route title stays "System status" (skeleton heading). `routes.spec.ts`, `w4-lazy.spec.ts`, `pages.test.tsx` expect it (task 6).

Review round 1 (review-1.md, coordinator ruling):

- **DV20** CL15 and CL16 read "In-progress item limit": card title, confirm "Set the in-progress item limit to <n>?" and done "In-progress item limit set to <n>." (design: "In-progress limit"). One name with flags, preconditions, refusals, CL10 and `notes.py` (F25).
- **DV21** NeedsPage `Check` forks `ui/Checkbox.tsx` to add `indeterminate` and a hidden label, against the NFR "reuse ui/*, no forks" (F18, recorded, not fixed).
- **DV22** Two day-time formatters: `assign/model.ts` `dayTimeText` (AssignTab, Details) and a local copy in `system/model.ts`, both `toLocaleDateString("en-GB")` plus `time.ts` `hhmm`, so both read "Sept" (F15). One in `time.ts` adds 43 B to the entry; importing `assign/model` pulls `text/rules` into the System chunk; `item/HistoryList` splits the item chunk (section 2.5, coordinator ruling O2 msg_5782acd735a8).
- **DV23** A board start request whose reply is lost twice reads "Couldn't confirm the start request for <id>." (no-frame text); other failures read "Couldn't send the start request for <id>. Nothing changed." (F22).
- **DV24** Undo failure shows "Couldn't take back <ids>." with Retry in a `role="alert"` toast that stays until Retry or leaving the page (F6, R14.2).
- **DV25** Agent, model and effort send order (review 2 F1): the effort clear goes first only for a model change under an agent and model the matrix lists. When a stored effort changes together with an agent change, or with a saved agent or model the matrix no longer lists, `edit-agent-model` with a null model goes first (it passes `Matrix::check` with any stored effort), then the clear, then the new model and effort. The design sent the clear first.
- **DV26** A held idempotency key is dropped when the stream resyncs or a live event for its item arrives, except an event one of the web's own keys produced, so a key never replays across another actor's change and a lost reply still replays (review 2 F2, fix r2). DS14 held it until a 200 only.
- **DV27** Needs you, System and Project page padding keeps the literal `40px` bottom: no spacing token equals 40px (`ui/tokens.css` has 32 and 48). The 32px sides use `var(--space-8)` (review 2 F14).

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
| Review round 1 | `web/src/item/header-actions.test.tsx` ("each press is a new gesture with a new key" replaced, F6), `web/src/form/state.test.ts` (F1 order), `web/src/move/flow.test.ts` (`NEEDS_ASSIGNEE` arm removed with the unused export), `web/src/shell/shell.test.tsx` and `web/src/item/item.test.tsx` (`hhmm` / `dayTimeText` import paths), `web/e2e/limit.spec.ts`, `web/e2e/system.spec.ts`, `web/e2e/a11y.spec.ts` (CL15/CL16 names, DV20; credentials command fixture, F16), `web/scripts/check-size.test.mjs` (caps, section 2.5) |
| Review round 2 | `web/src/assign/matrix.test.ts` (`modelSends` cases replaced, F1), `web/src/form/state.test.ts` (agent change sends `edit-agent-model` first, F1), `web/src/client/http.test.ts` (`assign.limit` row removed with the function, F12), `web/src/form/submit.test.ts` (`Keys` import path, F9), `web/e2e/pickers.spec.ts` (503 body shape, F7), `web/e2e/needs.spec.ts` and `web/e2e/fake/fixtures.ts` (Updated column, `needsRow` `statusSince`, F4), `web/scripts/check-size.test.mjs` (caps, filler 24200 -> 24400 for the form route over-cap case, section 2.6) |

## 7. Environment

The corepack `pnpm` 12.18.0 shim is broken on the development Mac. Workers ran the pinned pnpm binary through a scratch `PATH` entry. `pnpm-lock.yaml` is untouched by this spec.

## 8. CI evidence

Evidence: the coordinator's one-off at PR head, recorded in ci-evidence.md. Not run in this task.

## 9. Open follow-ups for C

- **FU1 Rust follow-up spec (routes).** UI-listener DAG cap override (human/foreman, mandatory reason); project charter, rulings and context routes; `SystemStatus` footprint fields; `OrcaView` terminals-with-items count and socket path; `DaemonInfo` host; push time on `AssignmentView`; steps data for Assigned to you.
- **FU2 Web follow-up (controls).** DAG cap Override dialog, Project Charter / Rulings / Context cards and edit controls, System footprint footer, host name, terminal count and socket path, Steps checklist, Last push time, once FU1 lands; item revoke control once a frame exists (route exists).
- **FU3 Done in review round 1.** One `hhmm` in `web/src/time.ts` serves every W4 site and the older copies (F14); day-time text per DV22.
- **FU4 Size.** 16 pre-W4 caps above measured stay as they are.
- **FU5 Closed in review round 1.** R7.5 tests in section 1 (F11).
- **FU6 Structure (F27).** `sendCommand` lives in `assign/model.ts`, so `item` and `assign` import each other; `assign/Pickers.tsx` and `assign/matrix.ts` import `form`, `form/SidePanels.tsx` imports `assign`; `pages/lazy.tsx` `PageSkeleton`/`ItemLoadError` use `.px-item` classes styled only in `item/lazy.css`; rename `ItemLoadError` to `PageLoadError`.
- **FU7 CSS duplication (F28).** Project and System card, eyebrow and tone CSS are copies that already differ (`project/project.css:9-71`, `system/system.css:19-103`); System key-value rows re-implement `item/kv`.
- **FU8 Naming (F29).** `Tone` (system/model vs item/Notice), two `Sent` types vs `threads/send.ts`, `Saved` for unsaved values, `RuleCtx.limit`/`.cancel`, `failing` counts any object `RepoState`, NeedsPage `Note` vs `api/Note`, `[limit, setLimit]` shadows the client `setLimit`.
- **FU9 Open-closed (F30).** A new lazy item tab needs three edits in `item/ItemPage.tsx`; `PREFETCH` is a second registry beside `routes` (`routes.ts:60-65`).
- **FU10 Rust follow-up (matrix check on an effort clear, review 2 F1).** `crates/pernix-rules/src/fields.rs:54-57` runs `in_matrix` with the stored agent and model on every `edit-effort`, so clearing the effort alone while the stored model is one Orca no longer lists is refused with `model-missing`, and with `agent-missing` when the stored agent is the unlisted one. The web never gets stuck (DV25 routes through a null model when a stored effort changes with an agent change or an unlisted saved value), but the clear alone stays refused. Fix: skip the matrix check for `EditEffort { effort: None }`; DV25's extra `edit-agent-model` then becomes unnecessary.

## 10. Later change (2026-12-28, it_81d044b115)

Requirement 11, criterion 1 (requirements.md line 217, "version · build") is refined. The Daemon card shows the version once. The build label appears only when it says more than `v` plus the version: a release shows `0.0.30`, a source build shows `0.0.30 · dev`. "Up since" is the time of the read minus `uptimeMs`. It stays fixed while the page is open, and the duration grows with the clock. Copy report and the `pernix` system text output follow the same rule. requirements.md is unchanged.
