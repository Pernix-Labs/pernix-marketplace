---
status: approved
createdAt: 2026-11-28T00:54:28Z
updatedAt: 2026-11-28T05:11:33Z
approvedAt: 2026-11-28T01:00:44Z
completedAt: 2026-11-28T05:11:33Z
---

# Tasks: Assignee UI (start, liveness, assignments, Tasks progress, Needs you, project, system status)

**Spec ID:** 2026-11-28-assignee-ui
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar (orca-spec-workflow templates/tasks.md). Fields: Deps, Files, Agent, Verify, Isolation.
Shape: tasks 1-7 and 9 form one chain. Every one of them writes web/scripts/check-size.mjs (caps) and
web/e2e/fake/{server,fixtures}.ts, so the grammar forces Deps order. Task 8 (design note .py sources) is the
only parallel branch. Tasks 1-9 run in their own child worktree (Isolation: worktree) because task 8 can run beside
any of them and every web task writes web/dist, web/node_modules/.vite and Playwright output.
Task 11 (closeout) runs in the spec checkout after everything else. The CI evidence run is the coordinator's
one-off on the PR head after closeout and the independent review; it is not a DAG task.
Design gate rulings (foreman msg_39d118980d89), quoted in task bodies:
  entry bytes per edit before the task 1 commit; 40 960 B entry cap hard;
  DS12 poll only while the System page is visible and the tab is focused, stopped on hide, with a test;
  migrate spec owns the arms it adds in web/src/text/review.ts, web/src/docs/model.ts, web/src/text/history.ts
  and regenerated web/src/api/Via.ts, Approver.ts; second to merge merges main and reruns gen-ts.
Fact found while drafting: web/src/text/flags.ts is imported by web/src/board/Card.tsx, so it is entry code
(design.md table lists it lazy). Task 1 measures it inside edit E2.
Bytes logging: workers put before/after bytes in commit messages (git log is the closeout source) and in worker_done; C journals.
-->

- [x] 1 Entry graph: lazy shells, nav prefetch, Placeholder removal, text tables, board drop request-start, liveness dot
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/pages/lazy.tsx, web/src/pages/Placeholder.tsx, web/src/pages/pages.test.tsx, web/src/routes.ts, web/src/item/lazy.tsx, web/src/form/lazy.tsx, web/src/shell/TopBar.tsx, web/src/shell/TabBar.tsx, web/src/shell/shell.test.tsx, web/src/ui/NavItem.tsx, web/src/needs/NeedsPage.tsx, web/src/project/ProjectPage.tsx, web/src/system/SystemPage.tsx, web/src/assign/AssignTab.tsx, web/src/item/panels.tsx, web/src/item/ItemPage.tsx, web/src/client/assign.ts, web/src/text/rules.ts, web/src/text/rules.test.ts, web/src/text/pre.ts, web/src/text/pre.test.ts, web/src/text/flags.ts, web/src/text/flags.test.ts, web/src/move/flow.ts, web/src/move/flow.test.ts, web/src/move/needs.ts, web/src/move/needs.test.ts, web/src/move/move.test.tsx, web/src/ui/Assignee.tsx, web/src/ui/atoms.css, web/src/ui/atoms.test.tsx, web/src/board/Card.tsx, web/src/board/board.test.tsx, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs, web/e2e/w4-lazy.spec.ts, web/e2e/drag-start.spec.ts, web/e2e/routes.spec.ts, web/e2e/board.spec.ts, web/e2e/drag.spec.ts, web/e2e/move-mobile.spec.ts, web/e2e/move-keyboard.spec.ts, web/e2e/live.spec.ts, web/e2e/fake.spec.ts, web/e2e/fake/fixtures.ts, web/e2e/fake/server.ts
  - Purpose: every entry-graph edit of W4 in one task, each measured, plus empty lazy shells for the 3 root pages and the Assignments panel (R1, R16.1). Design: design.md DS1, DS5, DS7, DS8, "Budgets".
  - Prelude: unset CLAUDE_CONFIG_DIR, then one explicit `unset <NAME>` line per ORCA_* name `env` shows (never zsh pattern expansion). `export SCRATCH="$PWD/web/.cache/task-1"; mkdir -p "$SCRATCH/home"`. Free disk >= 8 GiB (`df -g .`) else stop and ask C. `timeout 600 pnpm -C web install --frozen-lockfile`; `timeout 900 pnpm -C web run e2e:install` (browsers land in web/.cache inside the worktree). When `command -v timeout` fails use `perl -e 'alarm shift; exec @ARGV' <s> <cmd>`. Before worker_done, also when failing: `rm -rf "$SCRATCH"`.
  - Baseline first: on the untouched base run `timeout 900 pnpm -C web run build`; record entry, every group and every route gzip byte count check-size prints (base main 465dbd5, expected entry ~40 027-40 041 B).
  - Five entry edits, applied and measured one at a time in this order (rebuild after each; record entry, group, route bytes and the delta of that edit):
    - E5 Placeholder removal: delete web/src/pages/Placeholder.tsx and `itemPlaceholder` in web/src/routes.ts (R1.2); pages.test.tsx asserts no route renders placeholder text.
    - E1 DS1: new web/src/pages/lazy.tsx `lazyPage(imp, pick, { skeleton?, failed? })` -> `{ load, prefetch, Route }` (memoised import, memo cleared on rejection, prefetch once and swallowed, Route renders skeleton / `ItemLoadError` with Retry / page) and `PageSkeleton` (sr-only h1 + 3 skeleton blocks, `aria-busy`, error title "Can't load this page"). web/src/item/lazy.tsx and web/src/form/lazy.tsx become `lazyPage` instances keeping the exported names (`loadItem`, `prefetchItem`, `ItemRoute`, `loadForm`, `prefetchForm`, `FormRoute`; `ItemSkeleton`, `ItemLoadError`, `takeSkeletonFocus` stay). routes.ts: `/needs-you`, `/project`, `/system` render `lazyPage` Routes of the new shells; `/items/:id/assignments` goes to `ItemRoute`. Nav prefetch on hover/focus (R1.4): `NavItem` gains `onIntent`; `TopBar` / `TabBar` pass `PREFETCH: Record<nav, () => void>` exported from routes.ts (board -> nothing).
    - E2 DS7 text tables, exact texts from design.md DS7 and copy list CL9, CL19, CL21: web/src/text/rules.ts (`assignment-open`, `nothing-held`, `actor-not-allowed` `start` by role, `actor-not-allowed` `override` with `ctx.limit` (`RuleCtx` gains `limit?: true`), `capacity-full`, `dag-incomplete` naming open coords when `ctx.item?.dag`, `agent-missing` / `model-missing`, `targetHint` for an `assignee` need); web/src/text/pre.ts (`agent-set`, `model-set`, `capacity`); web/src/text/flags.ts (`flagReasonText(r, ctx?: { dag?, inProgress? })`: `capacity`, `dag-cap` CL19). Never "running cap for this repo"; never the CLI `--force` sentence (NG5). Every arm exhaustive (`assertNever`, R12.5). flags.ts is entry code (imported by web/src/board/Card.tsx).
    - E3 DS8: web/src/move/flow.ts `fromMoves`: `needs.assignee` -> allowed with hint CL9 (was rejected `NEEDS_ASSIGNEE`); web/src/move/needs.ts `commandFor`: `n.assignee` -> `{ kind: "request-start" }`; `choose`: no optimistic paint for it, success announcement "Start requested for <id>.". `NEEDS_ASSIGNEE` stays for `assignee-required` preconditions. Update the existing move specs that expected the rejection.
    - E4 DS5: web/src/ui/Assignee.tsx gains `live?: LivenessState`: `working` / `idle` / `blocked` / `gone` -> dot bottom-right of the avatar (tokens `positive-600`, `ink-3`, `caution-600`, `negative-600`) + sr-only state word; `unknown` / absent -> no dot (DV11). web/src/board/Card.tsx passes `e.liveness`. Board layout otherwise unchanged (NG9).
  - Lazy shells (zero entry cost expected, measured with E1): web/src/needs/NeedsPage.tsx, web/src/project/ProjectPage.tsx, web/src/system/SystemPage.tsx render their route title and an empty body (no placeholder text); web/src/assign/AssignTab.tsx (`PartProps`) loaded through `part("AssignTab")` in web/src/item/panels.tsx, Assignments tab after History on desktop (count = `assignments.length`), same panel after Overview on mobile (web/src/item/ItemPage.tsx). web/src/client/assign.ts (lazy only, precedent client/threads.ts): `agents()` -> `GET /api/agents`, `limit()` -> `GET /api/limit`, `setLimit(body, key)` -> `PUT /api/limit` via `client/http.ts` `call`; web/src/client/routes.ts does not grow.
  - Caps: add `CAPS` for src/needs/NeedsPage.tsx, src/project/ProjectPage.tsx, src/system/SystemPage.tsx, src/assign/AssignTab.tsx and `ROUTES` `/needs-you`, `/project`, `/system`, `/items/:id/assignments` (ItemPage + AssignTab) in web/scripts/check-size.mjs at the measured shell sizes; extend web/scripts/check-size.test.mjs. A raised cap's commit message lists cap, before, after and quotes the ruling (below).
  - Tests: pages.test.tsx (`lazyPage` memo cleared on rejection, no placeholder text); shell.test.tsx (`onIntent` prefetch); rules.test.ts, flags.test.ts, new pre.test.ts (every changed arm, CL21 coords in document order excluding approved and removed, capacity texts, `limit` ctx); flow.test.ts, needs.test.ts, move.test.tsx (assignee need -> allowed + hint, `request-start` sent, no optimistic paint); atoms.test.tsx (dot per state, none for unknown, state word in accessible name); e2e: w4-lazy.spec.ts (chunk error + Retry for each new page and the Assignments panel, prefetch on nav hover/focus), drag-start.spec.ts (desktop drop Planned -> In Progress / Specifying and mobile Move to send `request-start`, card stays Planned, announcement), routes.spec.ts (titles + nav highlight of the 4 routes), board.spec.ts (dot per liveness state). Fake: add `liveness` to board entries via fixtures only from generated types.
  - STOP before the commit (design gate ruling, binding): `orca orchestration ask` C with: baseline and final entry, group and route bytes; the delta of each of E1-E5; the preload list of web/dist/index.html before/after. Commit only on C's answer. Entry cap 40 960 B is hard; never trim a feature for size; remove duplication first.
  - Gate (hard timeouts; report each exit code in worker_done): `timeout 600 pnpm -C web run typecheck`; `timeout 600 pnpm -C web run lint`; `HOME="$SCRATCH/home" timeout 900 pnpm -C web test`; `timeout 900 pnpm -C web run build`; `timeout 1800 pnpm -C web run e2e`.
  - Migrate arms (design gate ruling): never touch the switch arms the migrate spec adds in web/src/text/review.ts, web/src/docs/model.ts, web/src/text/history.ts, nor web/src/api/Via.ts, web/src/api/Approver.ts.
  - Standing rules (requirements.md, verbatim):
    - Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
    - Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
    - Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
    - Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
    - Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
    - Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
    - No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.
  - Cap ruling quote for commit messages: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements."

- [x] 2 Agent matrix pickers in the form (07)
  - Deps: 1
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/assign/matrix.ts, web/src/assign/matrix.test.ts, web/src/assign/Pickers.tsx, web/src/assign/pickers.css, web/src/form/SidePanels.tsx, web/src/form/agents.ts, web/src/form/agents.test.ts, web/src/form/page.test.tsx, web/src/form/state.ts, web/src/form/state.test.ts, web/src/form/submit.ts, web/src/form/submit.test.ts, web/src/ui/Select.tsx, web/src/ui/controls.test.tsx, web/e2e/pickers.spec.ts, web/e2e/form-create.spec.ts, web/e2e/form-edit.spec.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Purpose: agent, model, effort pickers read `GET /api/agents` (R2, D2, carried requirement 2). Design: design.md DS2, copy CL1-CL6.
  - Prelude: unset CLAUDE_CONFIG_DIR, then one explicit `unset <NAME>` line per ORCA_* name `env` shows (never zsh pattern expansion). `export SCRATCH="$PWD/web/.cache/task-2"; mkdir -p "$SCRATCH/home"`. Free disk >= 8 GiB (`df -g .`) else stop and ask C. `timeout 600 pnpm -C web install --frozen-lockfile`; `timeout 900 pnpm -C web run e2e:install`. When `command -v timeout` fails use `perl -e 'alarm shift; exec @ARGV' <s> <cmd>`. Before worker_done, also when failing: `rm -rf "$SCRATCH"`.
  - web/src/assign/matrix.ts (pure, lazy, shared by FormPage and AssignTab groups): `lists(m, agent, model, saved)` -> `{ agents, models, efforts, agentOnly, notice }`. Agents in `m.agents` order, Select `avatar` = agent name (K26, H1 keeps the name). Models = chosen agent's `models` in Orca order; `recommended` adds `helper` "Recommended for orchestration" only (no reorder, no default, no filter, never preselected). Efforts = chosen model's `efforts` exactly (`effortLabel`) plus the existing "no effort" option; empty -> CL3. `models: []` -> agent-only (CL2), model/effort sent as `null`. Agent change resets model + effort; model change resets effort when not in the new list. Saved value missing from the lists -> prepended option with helper CL4. `notice(source, reason)`: read from Orca normally -> `null`; each degraded source -> CL5 text with daemon `reason` verbatim. No UI text names the source mode or any internal state (Q4 rule). `useMatrix()` reads `client/assign.ts` `agents()` once per mount (no polling).
  - web/src/assign/Pickers.tsx `MatrixPickers`: three `Select`s + notice `Banner` + read error CL6 with Retry (selects keep saved values read-only; form keeps typed values, R2.8). web/src/ui/Select.tsx renders `helper` on enabled options too (one condition) so the recommended line is in the accessible name (R14.1).
  - Form: `Where` panel in web/src/form/SidePanels.tsx renders `MatrixPickers`; remove web/src/form/agents.ts, web/src/form/agents.test.ts, `Suggest` and `EFFORTS` (dedupe first). Agent-only sends `null` model/effort (form state/submit).
  - Fake: `GET /api/agents` hook (`onAgents`) serving `AgentMatrixView` per source (read normally, agent-only fallback, last list kept, nothing read, request failure), generated types only.
  - Tests: matrix.test.ts per design.md "Testing Strategy" (agent change resets; models in Orca order; efforts = model's list exactly; empty efforts; agent-only nulls; recommended adds helper only; saved value prepended; `notice` null when read normally, CL5 per degraded source with reason verbatim; no output contains `agents-only`, `stale`, `unavailable` or `orca` as a word). controls.test.tsx (enabled-option helper). e2e pickers.spec.ts (07 per source, reset rules, recommended marker, saved value, read error + Retry, desktop + mobile); update form-create/form-edit specs that used board-derived suggestions.
  - Entry: FormPage group is lazy. Before committing, compare check-size entry bytes and web/dist/index.html preload list with this task's base; if either grew, stop and `orca orchestration ask` C with before/after entry, group, route bytes and the cause; commit only on the answer.
  - Caps: FormPage group / `/items/new` / `/items/:id/edit` raised only by the measured remainder after removing agents.ts + Suggest + EFFORTS; commit message lists cap, before, after and quotes: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements." Extend check-size.test.mjs.
  - Gate (hard timeouts; report each exit code in worker_done): `timeout 600 pnpm -C web run typecheck`; `timeout 600 pnpm -C web run lint`; `HOME="$SCRATCH/home" timeout 900 pnpm -C web test`; `timeout 900 pnpm -C web run build`; `timeout 1800 pnpm -C web run e2e`.
  - Migrate arms (design gate ruling): never touch the switch arms the migrate spec adds in web/src/text/review.ts, web/src/docs/model.ts, web/src/text/history.ts, nor web/src/api/Via.ts, web/src/api/Approver.ts.
  - Standing rules (requirements.md, verbatim):
    - Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
    - Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
    - Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
    - Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
    - Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
    - Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
    - No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.

- [x] 3 Item: start controls, notice arms, Assignments tab, liveness on Details (08)
  - Deps: 2
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/item/Header.tsx, web/src/item/Notice.tsx, web/src/item/ItemPage.tsx, web/src/item/Details.tsx, web/src/item/panels.tsx, web/src/item/item.css, web/src/item/header-actions.test.tsx, web/src/item/item.test.tsx, web/src/assign/AssignTab.tsx, web/src/assign/model.ts, web/src/assign/model.test.ts, web/src/assign/assign.css, web/e2e/assign.spec.ts, web/e2e/item.spec.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Purpose: R3, R4, R5, R6.1, R13 for the item. Design: design.md DS3, DS4, DS5 (Details), DS6, DS14, copy CL7-CL13, CL44, CL45.
  - Prelude: unset CLAUDE_CONFIG_DIR, then one explicit `unset <NAME>` line per ORCA_* name `env` shows (never zsh pattern expansion). `export SCRATCH="$PWD/web/.cache/task-3"; mkdir -p "$SCRATCH/home"`. Free disk >= 8 GiB (`df -g .`) else stop and ask C. `timeout 600 pnpm -C web install --frozen-lockfile`; `timeout 900 pnpm -C web run e2e:install`. When `command -v timeout` fails use `perl -e 'alarm shift; exec @ARGV' <s> <cmd>`. Before worker_done, also when failing: `rm -rf "$SCRATCH"`.
  - web/src/item/Header.tsx `startAction(v)` (pure, exported): "start" when Planned, writable, assignee not human, no open assignment; "restart" when the open assignment's `liveness.state === "gone"` or an `attention` `terminal-gone` flag; else null. Start = Primary, first, busy + disabled while `startRequest` is set. Request restart = Primary; Drop assignment = Secondary opening the existing Move to with `to: "planned"` (09 Move back confirm). Existing Move to… and Edit stay (DV8). Sends `{ kind: "request-start" }` through `client.action(client.command)`, one key per gesture, one retry on network loss with the same key; 200 -> set item view; refusal -> toast + polite announcement with `ruleText`; outcome texts CL8.
  - web/src/item/Notice.tsx `noticeFor` order: seal > terminal gone > other attention > paused > round cap > dag cap > start request > lww > PR > done/abandoned. Terminal gone Error banner + "Open History" link; Start/Restart requested Info banner with CL7 when no model and "Cancel request" (`NoticeAction` gains `{ label, cancel: true }`) -> `{ kind: "cancel-start-request", reason: null }`, busy until the daemon answers, banner clears from the returned view only (R3.4); dag-cap Warning CL19/CL20. No DAG cap override control (DV2).
  - web/src/assign/AssignTab.tsx + web/src/assign/model.ts (`livenessLine`, `endText`, `attempts`): You hold this item (CL44, `system.sync.ownLogins`), Start card (`MatrixPickers` from task 2; read-only when `startRequest`, `!writable` or `v.locks` holds the field; edits send `edit-agent-model` / `edit-effort`, not optimistic; caption text from DS6; CL10 when `blocked` `capacity`), Current assignment card (attempt #, Assignee + live dot + liveness line, Kv rows per DS6, CL13), Assignment history (newest first, desktop table, mobile stacked rows, end reason CL45), empty "No runs yet" state, Done/Abandoned read-only with history. Details passes the open assignment's state to `Assignee live` and the liveness line as `detail`. No Steps checklist (DV5).
  - Fake: item fixtures with `startRequest`, `assignments` (+ `liveness`, frozen `observedAgeMs`), `attention` `terminal-gone`, `dag-cap` flag; `request-start` / `cancel-start-request` / `edit-*` replies and refusals (`nothing-held`, `assignment-open`, `actor-not-allowed`) via `onCommand`; SSE events to change them. Generated types only.
  - Tests: header-actions.test.tsx (`startAction` cases, busy while requested); item.test.tsx (`noticeFor` arms and order, CL7); assign/model.test.ts (`livenessLine` per state, frozen suffix CL12, unknown CL11, `endText` per `EndReason` + cause, attempt numbering); e2e assign.spec.ts (08 every state: Ready to start, Start requested, Working, Agent blocked on you, Terminal gone, You hold this item, history, empty; Start -> request, Cancel request, Request restart, Drop assignment confirm; refusal texts; offline/read-only disables every control with the existing reason; SSE updates without reload; desktop + mobile).
  - Entry: ItemPage group is lazy but its static imports can add preload paths. Before committing, compare check-size entry bytes and web/dist/index.html preload list with this task's base; if either grew, stop and `orca orchestration ask` C with before/after entry, group, route bytes and the cause; commit only on the answer.
  - Caps: ItemPage group, AssignTab, `/items/:id*` routes raised only by the measured remainder after dedupe; commit message lists cap, before, after and quotes: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements." Extend check-size.test.mjs.
  - Gate (hard timeouts; report each exit code in worker_done): `timeout 600 pnpm -C web run typecheck`; `timeout 600 pnpm -C web run lint`; `HOME="$SCRATCH/home" timeout 900 pnpm -C web test`; `timeout 900 pnpm -C web run build`; `timeout 1800 pnpm -C web run e2e`.
  - Migrate arms (design gate ruling): never touch the switch arms the migrate spec adds in web/src/text/review.ts, web/src/docs/model.ts, web/src/text/history.ts, nor web/src/api/Via.ts, web/src/api/Approver.ts.
  - Standing rules (requirements.md, verbatim):
    - Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
    - Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
    - Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
    - Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
    - Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
    - Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
    - No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.

- [x] 4 Tasks live progress from DAG state (04)
  - Deps: 3
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/docs/DocHead.tsx, web/src/docs/docs.test.tsx, web/e2e/tasks-progress.spec.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Purpose: R8.1-R8.6, D3, carried requirement 3 (DV6). Design: design.md DS9 (Q5 O1).
  - Prelude: unset CLAUDE_CONFIG_DIR, then one explicit `unset <NAME>` line per ORCA_* name `env` shows (never zsh pattern expansion). `export SCRATCH="$PWD/web/.cache/task-4"; mkdir -p "$SCRATCH/home"`. Free disk >= 8 GiB (`df -g .`) else stop and ask C. `timeout 600 pnpm -C web install --frozen-lockfile`; `timeout 900 pnpm -C web run e2e:install`. When `command -v timeout` fails use `perl -e 'alarm shift; exec @ARGV' <s> <cmd>`. Before worker_done, also when failing: `rm -rf "$SCRATCH"`.
  - web/src/docs/DocHead.tsx: the Tasks record ends with " · <approved> of <total> done" from `view.dag` (`dag.approved` of `dag.total`, removed coords excluded); no `dag` -> no count. Ticked boxes never count; rendered markdown unchanged; `lost` / `escalated` add nothing here (escalation shows as the dag-cap banner from task 3).
  - Fake: Spec item fixtures with `dag` (some approved, some open, one removed, one escalated) and a `dag` SSE event that changes `approved`; a move to Code Review refused with `dag-incomplete`.
  - Tests: docs.test.tsx (count from `dag`, none without `dag`, ticks ignored); e2e tasks-progress.spec.ts (04 count shows and updates live on a `dag` event; move to Code Review refused names the open coords per CL21; dag-cap banner names escalated coords per CL19 with CL20 body and no override control; desktop + mobile).
  - Entry: before committing, compare check-size entry bytes and web/dist/index.html preload list with this task's base; if either grew, stop and `orca orchestration ask` C with before/after entry, group, route bytes and the cause; commit only on the answer.
  - Caps: DocsTab group / `/items/:id/docs` raised only by the measured remainder; commit message lists cap, before, after and quotes: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements."
  - Gate (hard timeouts; report each exit code in worker_done): `timeout 600 pnpm -C web run typecheck`; `timeout 600 pnpm -C web run lint`; `HOME="$SCRATCH/home" timeout 900 pnpm -C web test`; `timeout 900 pnpm -C web run build`; `timeout 1800 pnpm -C web run e2e`.
  - Migrate arms (design gate ruling): never touch the switch arms the migrate spec adds in web/src/text/review.ts, web/src/docs/model.ts, web/src/text/history.ts, nor web/src/api/Via.ts, web/src/api/Approver.ts. This task does not edit web/src/docs/model.ts.
  - Standing rules (requirements.md, verbatim):
    - Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
    - Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
    - Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
    - Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
    - Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
    - Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
    - No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.

- [x] 5 Needs you page with bulk Approve merges and Undo (10)
  - Deps: 4
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/needs/model.ts, web/src/needs/model.test.ts, web/src/needs/bulk.ts, web/src/needs/bulk.test.ts, web/src/needs/NeedsPage.tsx, web/src/needs/needs.css, web/src/item/ConfirmDialog.tsx, web/src/item/confirm.test.tsx, web/e2e/needs.spec.ts, web/e2e/badge.spec.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Purpose: R9, D7, D8, Q6 O1 (agent-blocked own group, badge = list). Design: design.md DS10, copy CL36-CL38.
  - Prelude: unset CLAUDE_CONFIG_DIR, then one explicit `unset <NAME>` line per ORCA_* name `env` shows (never zsh pattern expansion). `export SCRATCH="$PWD/web/.cache/task-5"; mkdir -p "$SCRATCH/home"`. Free disk >= 8 GiB (`df -g .`) else stop and ask C. `timeout 600 pnpm -C web install --frozen-lockfile`; `timeout 900 pnpm -C web run e2e:install`. When `command -v timeout` fails use `perl -e 'alarm shift; exec @ARGV' <s> <cmd>`. Before worker_done, also when failing: `rm -rf "$SCRATCH"`.
  - web/src/needs/model.ts (pure) `needsGroups(entries)`: entries with a `waiting-human` flag, each once under its oldest `waiting-human` reason; exhaustive `group(reason)` over `FlagReason` (`merge-permission` merge, `doc-approval` doc, `proposal` proposal, `thread-turn` thread, `agent-blocked` blocked, others null); groups by oldest row, rows oldest first; hrefs per DS10.
  - web/src/needs/NeedsPage.tsx (reads `useLive().board` only, no route): title + `CountBadge` = listed count, subtitle and group titles/notes from frame 10 (blocked CL36); desktop Table, mobile List; merge rows with checkboxes, header tri-state, all selected on first data, later arrivals unselected (DV7); "Approve <n> merge(s)" -> `Confirm` with selected rows as `children` (web/src/item/ConfirmDialog.tsx gains optional `children`) -> web/src/needs/bulk.ts one `grant-merge` per id in parallel, own key each, one network retry; per-id outcome; toast with Undo for 5 s (page-local, cleared on unmount) -> `revoke-merge` for applied ids only (CL38); failures CL37, failed ids stay selected. Doc, proposal, thread, blocked rows are links, never act in place. Empty state "Nothing needs you" + Ghost link to the board. No item revoke control (Q2 O1, design gate). Writes disabled when not writable (R13.1).
  - Fake: board fixtures with every `waiting-human` reason and ages; `grant-merge` / `revoke-merge` replies with a per-id refusal switch.
  - Tests: needs/model.test.ts (grouping, oldest reason, group/row order, hrefs, badge = listed count); needs/bulk.test.ts (one grant per id with distinct keys, Undo revokes applied only, 5 s expiry with fake timers); confirm.test.tsx (`children` rendered); e2e needs.spec.ts (10 every state: Normal, Partial selection, Confirm, Approved + Undo, Undo after 5 s gone, partial failure, Empty, live rows on SSE, offline; D10 no command before confirm; desktop + mobile); badge.spec.ts (badge count = listed count, incl. agent-blocked).
  - Entry: before committing, compare check-size entry bytes and web/dist/index.html preload list with this task's base; if either grew, stop and `orca orchestration ask` C with before/after entry, group, route bytes and the cause; commit only on the answer.
  - Caps: NeedsPage group, ConfirmDialog, `/needs-you` raised only by the measured remainder; commit message lists cap, before, after and quotes: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements."
  - Gate (hard timeouts; report each exit code in worker_done): `timeout 600 pnpm -C web run typecheck`; `timeout 600 pnpm -C web run lint`; `HOME="$SCRATCH/home" timeout 900 pnpm -C web test`; `timeout 900 pnpm -C web run build`; `timeout 1800 pnpm -C web run e2e`.
  - Migrate arms (design gate ruling): never touch the switch arms the migrate spec adds in web/src/text/review.ts, web/src/docs/model.ts, web/src/text/history.ts, nor web/src/api/Via.ts, web/src/api/Approver.ts.
  - Standing rules (requirements.md, verbatim):
    - Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
    - Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
    - Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
    - Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
    - Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
    - Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
    - No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.

- [x] 6 System status page with CI recorder, degraded agent list and in-progress limit (12)
  - Deps: 5
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/system/model.ts, web/src/system/model.test.ts, web/src/system/SystemPage.tsx, web/src/system/Limit.tsx, web/src/system/system.css, web/src/client/assign.ts, web/e2e/system.spec.ts, web/e2e/limit.spec.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Purpose: R7, R11, D6, D9, D10, carried requirements 1 and 5, Q3 O1 (limit on this page only), Q4 rule. Design: design.md DS12, DS13, copy CL5, CL15-CL18, CL23-CL35.
  - Prelude: unset CLAUDE_CONFIG_DIR, then one explicit `unset <NAME>` line per ORCA_* name `env` shows (never zsh pattern expansion). `export SCRATCH="$PWD/web/.cache/task-6"; mkdir -p "$SCRATCH/home"`. Free disk >= 8 GiB (`df -g .`) else stop and ask C. `timeout 600 pnpm -C web install --frozen-lockfile`; `timeout 900 pnpm -C web run e2e:install`. When `command -v timeout` fails use `perl -e 'alarm shift; exec @ARGV' <s> <cmd>`. Before worker_done, also when failing: `rm -rf "$SCRATCH"`.
  - Poll (design gate ruling, binding): `client.system()` every 5 s only while the page is mounted, `document.visibilityState === "visible"` and the tab is focused (`document.hasFocus()`); stopped on hide (`visibilitychange` to hidden) and on `blur`, resumed on visible + `focus`; never in the background. Last good value kept on failure (CL34).
  - web/src/system/model.ts (pure): `repoText` every `RepoState` (CL23-CL27 + framed states), `ciText` every `CiRecState` (CL28), `orcaText` every Orca variant (CL30, CL31), `reportText(status, now)` (shown values only; no token, cookie, session, `orcaInstallDir`, journal damage, `web`), `limitValue(s)` (`/^\d{1,2}$/` and 1..=99 else CL17).
  - web/src/system/SystemPage.tsx: header "System" / "pernixd" / "Checked <age> ago · refreshes every 5 s" + Copy report (clipboard, toasts CL33); banners per `push-failing` repo with Retry push (`POST /api/repos/sync { repo }`), Orca not answering with Retry (`POST /api/orca/read-now`), CI `auth-failed` / `gh-missing` CL29 one per command with `CodeBlock`; cards Daemon, Orca (Agent list row only when degraded, CL5 with daemon `reason` verbatim; nothing when read normally), Sync, In-progress limit (absent when `inProgress` absent), Repos (desktop table, mobile list, CI line CL28). Daemon unreachable -> shell `ErrorPage`; loading -> skeleton cards. No footprint footer, no "with Pernix items" count, no host name (DV5). Nothing names `MatrixSource`, `UiState`, `WebState`, `OrcaStateView` variant names.
  - web/src/system/Limit.tsx: Kv "In progress" "<count> of <limit> items", `TextField` "Limit" (`inputmode="numeric"`), helper CL15, Secondary "Set limit" enabled when writable, valid and changed; gesture-loaded `ConfirmDialog` CL16; no command before confirm; old value until 200; `setLimit({ inProgressLimit }, key)` from web/src/client/assign.ts; returned `InProgressView` shown; toast + announce "In-progress limit set to <n>."; refusal `actor-not-allowed` `override` -> `ruleText(e, { limit: true })` (CL18); `bad-request` -> CL17 under the field. No capacity override or `--force` UI (NG5).
  - Fake: `GET`/`PUT /api/limit` hook with refusals; `SystemStatus` fixtures with `agents` per source, `inProgress`, `projects`, `RepoRow.ci` every `CiRecState`, every `RepoState`, every Orca state; reply count per route for the poll test.
  - Tests: system/model.test.ts (every arm above; `reportText` holds no token-shaped string, cookie, session or install dir; `limitValue` for 0, 1, 99, 100, "1.5", "", "07"); e2e system.spec.ts (12 every state; poll test: reads every 5 s while visible and focused, no read after the page is hidden or the window blurs, resumes on return; Retry push / Retry; CI rows + banner; agent list row only when degraded and never a mode name; Copy report content); limit.spec.ts (range errors, D10 no PUT before confirm, refusals, read-only disables Set limit); desktop + mobile.
  - Entry: before committing, compare check-size entry bytes and web/dist/index.html preload list with this task's base; if either grew, stop and `orca orchestration ask` C with before/after entry, group, route bytes and the cause; commit only on the answer.
  - Caps: SystemPage group, `/system` raised only by the measured remainder; commit message lists cap, before, after and quotes: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements."
  - Gate (hard timeouts; report each exit code in worker_done): `timeout 600 pnpm -C web run typecheck`; `timeout 600 pnpm -C web run lint`; `HOME="$SCRATCH/home" timeout 900 pnpm -C web test`; `timeout 900 pnpm -C web run build`; `timeout 1800 pnpm -C web run e2e`.
  - Migrate arms (design gate ruling): never touch the switch arms the migrate spec adds in web/src/text/review.ts, web/src/docs/model.ts, web/src/text/history.ts, nor web/src/api/Via.ts, web/src/api/Approver.ts.
  - Standing rules (requirements.md, verbatim):
    - Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
    - Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
    - Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
    - Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
    - Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
    - Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
    - No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.

- [x] 7 Project page (11)
  - Deps: 6
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/project/ProjectPage.tsx, web/src/project/project.css, web/src/system/model.ts, web/src/system/model.test.ts, web/e2e/project.spec.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Purpose: R10.1, R10.2, R10.4, Q1 O1 (no Charter, Rulings, Context cards). Design: design.md DS11, copy CL40-CL42.
  - Prelude: unset CLAUDE_CONFIG_DIR, then one explicit `unset <NAME>` line per ORCA_* name `env` shows (never zsh pattern expansion). `export SCRATCH="$PWD/web/.cache/task-7"; mkdir -p "$SCRATCH/home"`. Free disk >= 8 GiB (`df -g .`) else stop and ask C. `timeout 600 pnpm -C web install --frozen-lockfile`; `timeout 900 pnpm -C web run e2e:install`. When `command -v timeout` fails use `perl -e 'alarm shift; exec @ARGV' <s> <cmd>`. Before worker_done, also when failing: `rm -rf "$SCRATCH"`.
  - web/src/project/ProjectPage.tsx reads `live.system.projects`, `live.board`, `live.system.repos` only (no route, no poll). `projectOf` (in web/src/system/model.ts, reusing `repoText`): `?p=` else first project by name. Select "Project" (menu meta = item count from the board) navigates `/project?p=<key>` with `replace`; board filters untouched. Header eyebrow "Project", title = project name, meta CL40. Cards: Repos (rows with `project === key`, state word from `repoText`, `in-sync` "Synced <age> ago" from the newer of `lastPush` / `lastFetch`), Items by status (Status chip + count for counts > 0, CL41 when none) + Ghost "Open on the board" (`board/filters.ts` `save({ ...EMPTY, projects: [key] })`, navigate `/board`). One column (DV1). Loading -> skeleton cards, no spinner. No projects -> CL42. Offline readable; the page has no write control.
  - Tests: system/model.test.ts (`projectOf` default, `?p=`, unknown key); e2e project.spec.ts (11 Normal, Switch project keeps board filters, Loading, no items, no projects, offline; Open on the board filters to the project; desktop + mobile).
  - Entry: before committing, compare check-size entry bytes and web/dist/index.html preload list with this task's base; if either grew, stop and `orca orchestration ask` C with before/after entry, group, route bytes and the cause; commit only on the answer.
  - Caps: ProjectPage group, `/project` raised only by the measured remainder; commit message lists cap, before, after and quotes: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements."
  - Gate (hard timeouts; report each exit code in worker_done): `timeout 600 pnpm -C web run typecheck`; `timeout 600 pnpm -C web run lint`; `HOME="$SCRATCH/home" timeout 900 pnpm -C web test`; `timeout 900 pnpm -C web run build`; `timeout 1800 pnpm -C web run e2e`.
  - Migrate arms (design gate ruling): never touch the switch arms the migrate spec adds in web/src/text/review.ts, web/src/docs/model.ts, web/src/text/history.ts, nor web/src/api/Via.ts, web/src/api/Approver.ts.
  - Standing rules (requirements.md, verbatim):
    - Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
    - Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
    - Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
    - Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
    - Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
    - Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
    - No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.

- [x] 8 Design note fixes (note sources only)
  - Isolation: worktree
  - Agent: any
  - Verify: grep each new text from design.md "Design note fixes" in its file; `git diff --stat` of the task commit lists only design/screens/item/build/p4_docs.py and design/screens/board/build/notes.py; no .figcraft, PNG or other file changed; `python3 -m py_compile` passes on both files.
  - Files: design/screens/item/build/p4_docs.py, design/screens/board/build/notes.py
  - Purpose: R15.1, R15.2, carried requirements 3 (DV6) and 6, Q7 (a) O1 (no rebuild, no export) and (b) yes.
  - Replace exactly the lines in design.md "Design note fixes" with the new texts listed there: p4_docs.py:28 (DV6), :71, :58 (spec-engine DV1); notes.py:7 (spec-engine DV1), :37 (one in-progress item limit for all repos), :114 (matrix from Orca, efforts per model, recommended marker; rest of the string unchanged), :118-119 (dependency gate wording, plan.md Candidates, P44 Q1). Line numbers are at base main 465dbd5; match the old text, not only the number. Keep Python string syntax valid; change nothing else.
  - Prelude: if free disk < 8 GiB (`df -g .`) stop and ask C. No web build needed. `timeout 60 python3 -m py_compile design/screens/item/build/p4_docs.py design/screens/board/build/notes.py`, then delete the `__pycache__` dirs it created.
  - Standing rules (requirements.md, verbatim):
    - Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
    - Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
    - Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
    - Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
    - Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
    - Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
    - No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.

- [x] 9 Accessibility sweep and final budget check over every W4 page
  - Deps: 7
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/e2e/a11y.spec.ts, web/e2e/budget.spec.ts, web/src/needs/needs.css, web/src/project/project.css, web/src/system/system.css, web/src/assign/assign.css, web/src/assign/pickers.css, web/src/item/item.css, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Purpose: R14.1-R14.5 (existing a11y patterns only, no axe-core, NG4) and R16.2 final caps.
  - Prelude: unset CLAUDE_CONFIG_DIR, then one explicit `unset <NAME>` line per ORCA_* name `env` shows (never zsh pattern expansion). `export SCRATCH="$PWD/web/.cache/task-9"; mkdir -p "$SCRATCH/home"`. Free disk >= 8 GiB (`df -g .`) else stop and ask C. `timeout 600 pnpm -C web install --frozen-lockfile`; `timeout 900 pnpm -C web run e2e:install`. When `command -v timeout` fails use `perl -e 'alarm shift; exec @ARGV' <s> <cmd>`. Before worker_done, also when failing: `rm -rf "$SCRATCH"`.
  - Extend web/e2e/a11y.spec.ts with the existing checks for `/needs-you`, `/project`, `/system`, `/items/:id/assignments` and the Start card / pickers: Tab reachability with visible focus, labelled selects, recommended marker and liveness state in accessible names, polite announcements for start request, cancel, limit change, bulk approve, Undo and refusals, errors as `role="alert"`, focus back to the trigger after confirm and bottom sheet, no horizontal page scroll at 1440, 393 and 320 px (tables scroll in their own box), dark theme via tokens. Extend web/e2e/budget.spec.ts for the new routes if it lists routes.
  - Fixes allowed only in the CSS files listed in this task. A failure needing a change in any other file: stop and `orca orchestration ask` C (name the file and the failure).
  - Final budget: run `timeout 900 pnpm -C web run build`; record entry, every group and route bytes against the task 1 baseline. Lower any W4 cap set above its measured size back to the measured size (smallest bundle that meets requirements); commit message lists cap, before, after and quotes: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements." If entry bytes or the web/dist/index.html preload list grew against this task's base, stop and ask C with numbers before committing.
  - Gate (hard timeouts; report each exit code in worker_done): `timeout 600 pnpm -C web run typecheck`; `timeout 600 pnpm -C web run lint`; `HOME="$SCRATCH/home" timeout 900 pnpm -C web test`; `timeout 900 pnpm -C web run build`; `timeout 1800 pnpm -C web run e2e`.
  - Migrate arms (design gate ruling): never touch the switch arms the migrate spec adds in web/src/text/review.ts, web/src/docs/model.ts, web/src/text/history.ts, nor web/src/api/Via.ts, web/src/api/Approver.ts.
  - Standing rules (requirements.md, verbatim):
    - Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
    - Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
    - Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
    - Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
    - Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
    - Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
    - No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.

- [x] 11 Closeout
  - Deps: 8, 9
  - Agent: any
  - Verify: every requirement criterion R1.1-R16.8 has a row; every test name in the table is found with `grep -n` in its file at the closeout head; every cap row matches web/scripts/check-size.mjs at head; "Designed but not built, and what it needs" holds every row of design.md "Designed but not built" incl. the item revoke control.
  - Files: docs/specs/2026-11-28-assignee-ui/closeout.md
  - Purpose: R16.8 and the requirements gate ruling (one "Designed but not built, and what it needs" section). Runs in the spec checkout.
  - Sources: requirements.md, design.md (Testing Strategy "Requirement-to-test plan", Deviations DV1-DV11, Designed but not built, Gate rulings), `git log` of the spec branch (commit messages carry cap before/after bytes and the task 1 entry measurements), web/scripts/check-size.mjs at head.
  - closeout.md sections: (1) Requirement-to-test table: every criterion -> test name and file; a criterion without a test says why (R6.2, R8.7, R10.3, R11.8 not built per Q8/Q2/Q1; R15 design note sources checked by grep; R16.7 says "evidence: coordinator one-off at PR head, ci-evidence.md"). (2) Cap table: cap, before (base 465dbd5), after, reason, for entry and every group and route touched, plus the five entry edit costs from task 1. (3) Deviations DV1-DV11 incl. DV2 (missing route: UI-listener DAG cap override, human/foreman, mandatory reason; `POST /api/items/{id}/dag` is CLI listener only) and DV6 against `design/screens/item/build/p4_docs.py:28`. (4) "Designed but not built, and what it needs": each omitted card, control or footer from Q1, Q2 and Q8 with the route or data it lacks, and the item revoke control (route exists: `revoke-merge`; only the control and a frame are missing). (5) Merge note: the migrate spec owns the arms it adds in web/src/text/review.ts, web/src/docs/model.ts, web/src/text/history.ts and regenerated web/src/api/Via.ts, Approver.ts; whichever spec merges second merges main and reruns gen-ts. (6) CI evidence: the coordinator's one-off at PR head, ci-evidence.md (not run in this task). (7) Open follow-ups for C: Rust follow-up spec (routes above) and web follow-up (controls above).
  - No code change in this task.
  - Standing rules (requirements.md, verbatim):
    - Write only under `web/`, this spec dir, and the design note files Q7 allows. No Rust. Never hand-edit `web/src/api/*.ts`.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin); never npm/npx, never `package-lock.json`; check-pm test green; never commit a lockfile change. Preact stays.
    - Bundle: entry <= 40 960 B hard; ask the coordinator with numbers before any entry-graph import or preload path (R16.1); cap rule R16.2-3.
    - Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines); never connect to the live Orca socket; never invoke real orca, claude, agy, opencode; listeners on loopback ephemeral ports only.
    - Playwright headless only, browsers in a scratch dir inside the worktree; no visible window; never the human's browsers or profiles; never drive the desktop or browser; no sudo, osascript, security, sfltool.
    - Never touch the human's real repos, `~/.gitconfig`, gh auth, SSH keys; never push.
    - Disk: stop if free space < 8 GiB; delete own temp files before worker_done. Battery: record `pmset -g batt` per evidence job, stop below 30 %.
    - No real user name, home path, private repo name or token-shaped literal in committed files (fixtures use neutral names). Commits without co-author lines.
