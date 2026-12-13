---
status: approved
createdAt: 2026-11-28T00:45:30Z
updatedAt: 2026-11-28T00:52:30Z
approvedAt: 2026-11-28T00:58:29Z
---

# Design: Assignee UI (start, liveness, assignments, Tasks progress, Needs you, project, system status)

**Spec ID:** 2026-11-28-assignee-ui
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-28T00:36:02Z; gate rulings foreman msg_2c17350e97e7, folded as record-only amendment: Q1 O1, Q2 O1 + DV2, Q3 O1, Q4 O1 + no-internal-state rule, Q5 O1, Q6 O1, Q7 (a) O1 (b) yes, Q8 O1)

## Overview

W4 = web only, base main `465dbd5`. Three root pages (`/needs-you`, `/project`, `/system`) and the Assignments tab become real lazy chunks. Start is a request (`request-start`). Pickers read `GET /api/agents`. Limit lives on the System page. Tasks progress reads `ItemView.dag`. Seam texts replace the generic arms. No new route, no new dependency, no `web/src/api` edit.

Entry rule: only five entry-graph edits (DS1 loaders + nav prefetch, DS7 `rules.ts` texts, DS8 move request-start, DS5 liveness dot, Placeholder removal). Every other line lands in a lazy group. Task 1 measures them and asks C with numbers before commit (R16.1).

## Code Reuse Analysis

### Existing Components to Leverage
- **`item/lazy.tsx` / `form/lazy.tsx`**: duplicate memo + prefetch + route shell. Merged into one `lazyPage()` (DS1) before any new loader is added (dedupe first, R16.2). New pages use it.
- **`item/panels.tsx` `part()` / `Panel` / `useGesture`**: Assignments tab (`assign`) and gesture-loaded dialogs.
- **`client/http.ts` `call` + `client/routes.ts` `command`, `system`, `sync`, `readNow`, `action`**: all writes. New lazy-only routes go in a new `client/assign.ts` (precedent `client/threads.ts`, `client/seal.ts`, `client/create.ts`), so `client/routes.ts` (entry) does not grow.
- **`live.ts`**: `board`, `system`, `writable`, `needsYou` (badge, already = items with a `waiting-human` flag = D7 set), `subscribe`.
- **`item/useItem.ts`**: re-reads the item on any event for it (`dag`, `assign`, `attention` included). Tasks count and start banner stay live without new code.
- **`move/flow.ts` `fromMoves` / `choose`, `move/needs.ts` `commandFor`**: board drop and Move to send `request-start` (DS8). `MoveTo` with `to: "planned"` = Drop assignment.
- **`item/ConfirmDialog.tsx` `Confirm`** (D20): Set limit and Approve merges confirms. Gains optional `children` (item list in 10 Confirm).
- **`ui/*`**: `Select` (avatar, groups, bottom sheet on mobile), `Assignee`, `Banner`, `Button`, `Checkbox`, `CountBadge`, `EmptyState`, `ErrorPage`, `Skeleton`, `StatusChip`, `FlagChip`, `Toast`, `CodeBlock`, `TextField`, `Tabs`.
- **`item/kv.tsx` `Kv`, `item/HistoryList.tsx` `Panel`, `dayTimeText`, `time.ts` `age`, `useNow`**: cards, rows, ages.
- **`text/*`**: `rules.ts`, `pre.ts`, `flags.ts`, `labels.ts` (`statusLabel`, `effortLabel`, `projectLabel`, `repoLabel`), `history.ts` `actorText`.
- **`board/filters.ts` `save` / `EMPTY`**: Project "Open on the board" writes `{ ...EMPTY, projects: [key] }`.
- **`pages/Open.tsx` `copyStore`**: Copy report toast.
- **`e2e/fake/server.ts`, `e2e/test.ts`** (console + CSP fail), **`e2e/a11y.spec.ts`** patterns.

### Removed (duplication first)
- `pages/Placeholder.tsx`, `itemPlaceholder` in `routes.ts` (R1.2).
- `form/agents.ts` (board-derived suggestions), `Suggest` and `EFFORTS` in `form/SidePanels.tsx` (D2).
- `ItemRoute` / `FormRoute` / `loadItem` / `loadForm` bodies, replaced by `lazyPage()` instances (same exported names kept for callers).

### Integration Points
- **Daemon routes (merged, no new)**: `GET /api/agents`, `GET`/`PUT /api/limit`, `GET /api/system` (`agents?`, `inProgress?`, `projects?`, `RepoRow.ci?`), `GET /api/board` (`inProgress?`, `BoardEntry.liveness?`), `GET /api/items/{id}` (`startRequest?`, `dag?`, `AssignmentView.liveness?`), `POST /api/items/{id}/commands` (`request-start`, `cancel-start-request`, `edit-agent-model`, `edit-effort`, `move`, `grant-merge`, `revoke-merge`), `POST /api/repos/sync`, `POST /api/orca/read-now`, SSE `/api/events`.
- **Not used (CLI listener only)**: `POST /api/items/{id}/start`, `POST /api/items/{id}/dag`, `GET .../dag/spec` (NG5, DV2).
- **Owned by the migrate spec (P13, parallel; design gate ruling foreman msg_39d118980d89)**: the switch arms it adds in `web/src/text/review.ts`, `web/src/docs/model.ts`, `web/src/text/history.ts` (approver `system`, via `migrated`) and the regenerated `web/src/api/Via.ts`, `web/src/api/Approver.ts`. W4 never touches those arms. Whichever spec merges second merges main and reruns gen-ts.

## Architecture

Pages own their reads; pure model files hold every rule-free derivation (grouping, texts, lists) so Vitest covers them without DOM. Daemon decides every rule (NG8); UI shows refusals.

```mermaid
graph TD
  subgraph entry["entry (cap 40 960 B, hard)"]
    routes["routes.ts + pages/lazy.tsx lazyPage()"]
    nav["shell TopBar / TabBar: prefetch on intent"]
    rules["text/rules.ts seam texts"]
    flow["move/flow.ts + needs.ts: needs.assignee -> request-start"]
    asg["ui/Assignee.tsx: liveness dot"]
    card["board/Card.tsx"]
    live["live.ts board / system / needsYou"]
  end
  routes -.lazy.-> NP["needs/NeedsPage.tsx"]
  routes -.lazy.-> PP["project/ProjectPage.tsx"]
  routes -.lazy.-> SP["system/SystemPage.tsx"]
  routes -.lazy.-> IP["item/ItemPage.tsx group"]
  routes -.lazy.-> FP["form/FormPage.tsx group"]
  IP --> HD["Header: Start / Request restart / Drop assignment"]
  IP --> NT["Notice: start requested, terminal gone, dag-cap"]
  IP -.part.-> AT["assign/AssignTab.tsx: Start card, Current, History, You hold"]
  IP -.part.-> DT["docs/DocsTab.tsx: Tasks n of m done"]
  AT --> MX["assign/matrix.ts + Pickers.tsx (shared chunk)"]
  FP --> MX
  MX --> CA["client/assign.ts: agents(), limit(), setLimit()"]
  SP --> CA
  NP -.gesture.-> CD["item/ConfirmDialog.tsx"]
  SP -.gesture.-> CD
  NP --> live
  PP --> live
  card --> asg
  CA --> D[("pernixd: /api/agents, /api/limit")]
  flow --> E[("POST /api/items/{id}/commands")]
```

### Design decisions

- **DS1 Lazy pages (R1).** New `web/src/pages/lazy.tsx` (entry) exports `lazyPage<M>(imp, pick, opts)` -> `{ load, prefetch, Route }`: memoised import, memo cleared on rejection, prefetch once and swallowed, `Route` renders skeleton / `ItemLoadError` with Retry / page. `item/lazy.tsx` and `form/lazy.tsx` become instances (`loadItem`, `prefetchItem`, `ItemRoute`, `loadForm`, `prefetchForm`, `FormRoute` keep names; `ItemSkeleton`, `ItemLoadError`, `takeSkeletonFocus` stay). Root pages get `PageSkeleton` (sr-only h1 + 3 skeleton blocks, `aria-busy`) and error title "Can't load this page" (existing form text). `routes.ts`: `/needs-you`, `/project`, `/system` use `needs.Route`, `project.Route`, `system.Route`; `ItemTab` drops the Assignments placeholder (assignments goes to `ItemRoute`); `Placeholder.tsx` deleted. Nav prefetch (R1.4): `NavItem` gains `onIntent`; `TopBar` / `TabBar` pass a `PREFETCH: Record<nav, () => void>` exported from `routes.ts` (board -> nothing, item group untouched).
- **DS2 Matrix pickers (R2, D2).** `assign/matrix.ts` (pure): `lists(m, agent, model, saved)` -> `{ agents, models, efforts, agentOnly, notice }`. Agents = `m.agents` order, `SelectOption { value: name, label }`, Select `avatar` = agent name (K26, H1 keeps the name in pickers). Models = chosen agent's `models` in Orca order, `{ value: id, label }`; `recommended` adds `helper: CL1` only (no reorder, no default, no filter, D13/D16). Efforts = chosen model's `efforts` raw (`effortLabel`), plus the existing "no effort" option; empty list -> CL3. `models: []` -> `agentOnly` (CL2), model/effort sent as `null`. Agent change resets model + effort to `""`; model change resets effort when not in the new list. A saved value missing from the lists is prepended as one option with `helper` CL4 (R2.6). `notice(source, reason)`: `orca` -> `null`; else CL5 (R2.5: never the mode name). `assign/Pickers.tsx` (`MatrixPickers`): three `Select`s + notice banner + read error (CL6) with Retry; `useMatrix()` reads `client/assign.ts agents()` once per mount (R2.1, NFR no polling). Form `Where` panel and the Start card both render `MatrixPickers`; `ui/Select` renders `helper` on enabled options too (one condition) so the recommended line is in the accessible name (R14.1).
- **DS3 Start controls (R3, D1).** `item/Header.tsx` (ItemPage group) `startAction(v)` (pure, exported): `"start"` when `v.status === "planned"`, `v.writable`, `assignee !== "human"`, no open assignment; `"restart"` when the open assignment's `liveness.state === "gone"` or a flag `attention` `terminal-gone`; else `null`. Start = Primary, first in the actions row, shown busy (`aria-busy`, disabled) while `startRequest` is set (08 Start requested frame). Request restart = Primary; Drop assignment = Secondary, opens existing Move to with `to: "planned"` (09 Move back confirm). Send: `client.action(client.command)` key per gesture, `{ kind: "request-start" }`; one retry on network loss (same key); 200 -> `set(itemView)`; refusal -> toast + polite announcement with `ruleText`. Existing Move to… and Edit stay (DV8).
- **DS4 Notice arms (R3.3, R3.6, R8.5).** `noticeFor` order: seal > terminal gone > other attention > paused > round cap > dag cap > start request > lww > PR > done/abandoned. Terminal gone: Error "<agent>'s terminal is gone" / "No heartbeat since <HH:MM>. The branch and its pushed commits stay." (`liveness.heartbeat ?? liveness.since`; no assignment liveness -> flag `raisedAt`) + Link "Open History". Start request: Info "Start requested" / "Restart requested" / "Waiting for the foreman to start <agent> · <model>." (CL7 when no model) + Button "Cancel request" (`NoticeAction` gains `{ label, cancel: true }`) -> `{ kind: "cancel-start-request", reason: null }`, busy until the daemon answers, banner clears from the returned view only (R3.4). DAG cap: Warning CL19/CL20.
- **DS5 Liveness (R4).** `ui/Assignee.tsx` gains `live?: LivenessState`: `working` / `idle` / `blocked` / `gone` -> dot overlaid bottom-right of the avatar (tokens `positive-600`, `ink-3`, `caution-600`, `negative-600`, design system 03.2) + sr-only state word; `unknown` / absent -> no dot (DV11). Board `Card` passes `e.liveness`; Details passes the open assignment's state and the liveness line as `detail`. `assign/model.ts` `livenessLine(a, now)`: `<handle short> · <word> · <age since>`; `observedAgeMs` adds CL12; `unknown` -> CL11. Handle short = first 11 chars (`term_` + 6). Blocked: existing `waiting-human` `agent-blocked` flag chip with age (R4.3), no new code.
- **DS6 Assignments tab (R4.2, R5, R6).** `assign/AssignTab.tsx` via `part("AssignTab")`. Desktop: tab "Assignments" after History, count = `assignments.length` (08 frames); `warm` selector adds `/assignments`. Mobile: no tab; ItemPage mobile stack renders the same `Panel` after Overview (08 mobile frames on Overview). Cards (08): human assignee -> "You hold this item" (Assignee human, detail `system.sync.ownLogins.join(", ")`, body CL44), no Start card; Planned + not human + no open assignment -> Start card (`MatrixPickers` Md/Touch, read-only when `startRequest` or `!writable` or `v.locks` holds the field (R2.7), caption "Start asks the foreman to start the worker in its own Orca terminal. The item moves to <Specifying|In Progress> once the worker is running.", CL10 when `blocked` `capacity`); edits send `edit-agent-model` / `edit-effort` on change, not optimistic. Open assignment -> Current assignment (meta "Attempt #<n>", Assignee full + live dot + line, Kv Handle, Worktree, Dispatch, Task, Started `dayTimeText`, Heartbeat `age` or CL13, Last push `<sha7> · <age>` or "—"). Any assignments -> Assignment history (meta "<n> attempts", newest first; desktop table `#`, Agent, Started, Ended, End reason, Last push; mobile stacked rows). None -> EmptyState "No runs yet" / "Each start adds an attempt here with its agent, terminal and end reason.", no action. Attempt # = index in `assignments` (oldest = 1). End reason text CL45. Done/Abandoned: read-only, history shown (R5.4).
- **DS7 Text tables (R12, D4, D5).** `text/rules.ts` (entry): `assignment-open` -> "Already assigned"; `nothing-held` -> "No start request to cancel"; `actor-not-allowed` `start` -> role `H` "Only the foreman starts workers", other roles "Only you can request a start"; `actor-not-allowed` `override` with `ctx.limit` -> "Only you or the foreman can change the limit" (`RuleCtx` gains `limit?: true`); `capacity-full` -> "In-progress item limit reached (<running>/<cap>)."; `dag-incomplete` with `ctx.item?.dag` -> CL21, else the existing text; `agent-missing` / `model-missing` -> "Agent and model must come from the Pernix agent matrix"; `targetHint` for an `assignee` need -> CL9. `text/pre.ts` (lazy): `agent-set` "An agent from the Pernix agent matrix", `model-set` "A model from the Pernix agent matrix", `capacity` "A free slot under the in-progress item limit". `text/flags.ts` (lazy): `flagReasonText(r, ctx?: { dag?, inProgress? })`: `capacity` -> "In-progress item limit reached (<count>/<limit>)." (no data: "In-progress item limit reached."), `dag-cap` -> CL19. Every arm exhaustive (`assertNever`, R12.5).
- **DS8 Board drop = start request (R3.5).** `fromMoves`: `needs.assignee` -> `allowed` with hint CL9 (was rejected `NEEDS_ASSIGNEE`). `commandFor`: `n.assignee` -> `{ kind: "request-start" }`. `choose`: no optimistic paint for it (card stays Planned), success announcement CL9. `NEEDS_ASSIGNEE` stays for `assignee-required` preconditions.
- **DS9 Tasks progress (R8.1-8.4, D3, Q5 O1).** `docs/DocHead.tsx`: Tasks record ends with " · <approved> of <total> done" when `view.dag`; no `dag` -> no count. Ticks ignored; rendered markdown unchanged; `lost` / `escalated` add nothing to the Tasks view (Q5 O1; escalation surfaces as DS4 dag-cap banner).
- **DS10 Needs you (R9, D7, D8, Q6).** `needs/model.ts` (pure): `needsGroups(entries)`: entries with a `waiting-human` flag; reason per entry = oldest `waiting-human` flag; `group(reason)` exhaustive over `FlagReason`: `merge-permission` -> merge, `doc-approval` -> doc, `proposal` -> proposal, `thread-turn` -> thread, `agent-blocked` -> blocked; every other reason -> `null` (never `waiting-human` today, `crates/pernix-rules/src/flags.rs`; a test pins badge = listed count). Groups by oldest row, rows oldest first. Row href: merge -> `/items/<id>`; doc -> `/items/<id>/docs?doc=<d>`; proposal -> `/items/<id>`; thread -> `/items/<id>/threads?thread=<t>`; blocked -> `/items/<id>/assignments`. `needs/NeedsPage.tsx`: title + `CountBadge` Alert = listed count, subtitle "Everything waiting on you, oldest first."; Section header per group (10 titles/notes; blocked CL36); desktop Table rows (Status chip, Assignee, Flag chip "Waiting on you" + age), mobile List rows. Merge group: checkboxes, header tri-state, all selected on first data (R9.2), later arrivals unselected (DV7). "Approve <n> merge(s)" (desktop section header, mobile under the list) -> `Confirm` (10 Confirm: title "Approve <n> merges?", body "The foreman merges each PR once its checks are green.", children = selected rows (Item cite + title) + "Your permission is recorded in each item's history. Undo stays open for 5 s.", confirm "Approve <n> merges") -> `bulk.ts` sends one `grant-merge` per id in parallel, own key each, one network retry; outcome per id. Toast (page-local `Toast` in a polite region): "<k> merge(s) approved. The foreman merges when checks are green." + "Undo" for 5 s (`setTimeout`, cleared on unmount, DV7) -> `revoke-merge` for applied ids only (CL38). Failures -> CL37, failed ids stay selected (R9.5). Doc/proposal/thread/blocked rows are links, never act in place (R9.6). Empty -> "Nothing needs you" / "Approvals, thread turns and merges that wait on you land here." + Ghost Link "Open the board" (R9.7). Live via `useLive().board` (R9.8).
- **DS11 Project page (R10, Q1 O1).** `project/ProjectPage.tsx` reads `live.system.projects` + `live.board` + `live.system.repos` only (no route, no poll). Project = `?p=` else first project by name; Select "Project" (Menu meta = item count from board) navigates `/project?p=<key>` with `replace` (R10.2: board filters untouched). Header: eyebrow "Project", title = project name, meta CL40. Cards: Repos (rows of `RepoRow` with `project === key`: repo name mono + state word from `system/model.ts` `repoText`; `in-sync` reads "Synced <age> ago" from the newer of `lastPush` / `lastFetch`), Items by status (Status chip + count per status with count > 0, CL41 when 0) + Ghost "Open on the board" (`save({ ...EMPTY, projects: [key] })`, navigate `/board`). One column (DV1). Loading (no board or system) -> skeleton cards, no spinner. No projects -> CL42. Offline -> readable; the page has no write control.
- **DS12 System status (R11, D6, D9, Q3, Q4).** `system/SystemPage.tsx` polls `client.system()` every 5 s only while mounted, `document.visibilityState === "visible"` and the tab is focused (`document.hasFocus()`); stopped on hide (`visibilitychange` to hidden) and on `blur`, resumed on visible + `focus` (R11.1, design gate ruling foreman msg_39d118980d89; pinned by a test in `system.spec.ts`); last good value kept on failure (CL34). Header: eyebrow "System", title "pernixd" (DV5), meta "Checked <age> ago · refreshes every 5 s" / "Checking…", Secondary "Copy report". Banners (Warning): per `push-failing` repo "Push to <repo name> is failing" / "<reason>. Items are saved and committed here; your other machine sees them after the next push." + "Retry push" (`sync({ repo })`); Orca `unavailable` -> "Orca is not answering" / "The board and the CLI keep working. Liveness shows the last known state and start requests wait until Orca is back." + "Retry" (`readNow()`); CI `auth-failed` / `gh-missing` -> CL29. Cards: Daemon (state "Healthy", Version "<version> · <build>", Up since "<dayTime> · <duration>", Web UI `uiAddr`, CLI socket, Starts at login CL32), Orca (CL30/CL31, Last read / Last good read, Terminals count (DV5), Projects count, Agent list row only when degraded CL5), Sync ("Up to date" / "<n> repo(s) failing"; Repos scanned "<scanned> of <total> · <k> skipped", Last push, Last fetch, Waiting to push "<n> commits", Your logins), In-progress limit card (CL15-CL18, `inProgress` absent -> card absent), Repos (desktop table, mobile list; State cell = `repoText` word + detail line incl. CI line CL28). Daemon unreachable: shell `offline` / `no-data` -> `ErrorPage` (12 frame). Copy report: `reportText(status, now)` plain text of the shown values only (no token, cookie, session, `orcaInstallDir`, journal damage, `web`) -> `navigator.clipboard.writeText`, toast via `copyStore` "Report copied." / "Couldn't copy the report." (R11.6). Nothing names `MatrixSource`, `UiState`, `WebState`, `OrcaStateView` variant names (NG7, Q4 rule).
- **DS13 Limit control (R7, D10, Q3 O1).** System page card "In-progress limit": Kv "In progress" "<count> of <limit> items"; `TextField` "Limit" (`inputmode="numeric"`, value = limit), helper CL15; Secondary "Set limit" enabled when writable, valid and changed. `limitValue(s)`: `/^\d{1,2}$/` and 1..=99 else CL17 under the field, no send (R7.2). Confirm CL16 (gesture-loaded `ConfirmDialog`, D10: no command before confirm, old value until 200) -> `setLimit({ inProgressLimit })` with one `action` key -> shows returned `InProgressView`, toast + announce "In-progress limit set to <n>."; refusal `actor-not-allowed` `override` -> `ruleText(e, { limit: true })`; `bad-request` -> CL17 under the field (R7.3).
- **DS14 Read-only and retry (R13).** Every W4 write control: `disabled` when `!live.writable` or `!view.writable`, reason = existing `RECONNECT` text (`threads/title.ts`) / item read-only text. Writes use `action()` keys; `network` loss retries once with the same key; failure keeps the control with Retry (same key); `replayed` = success (R13.2). Page reads: error + Retry, last data kept (R13.3).
- **DS15 Accessibility (R14).** Labelled selects; recommended + liveness in accessible names; announcements through the existing `announcement` store on item pages and a page-local polite region on Needs you / System; errors `role="alert"`; confirm / sheet focus returns to the trigger (`Overlay` behaviour); tables scroll inside their own box (`overflow-x: auto`) at 320 px; dark via tokens only.

## Components and Interfaces

| File | Group | Exports |
|---|---|---|
| `src/pages/lazy.tsx` (new, entry) | entry | `lazyPage(imp, pick, { skeleton?, failed? })`, `PageSkeleton` |
| `src/routes.ts`, `src/shell/{TopBar,TabBar}.tsx`, `src/ui/NavItem.tsx` | entry | `PREFETCH`, `onIntent` |
| `src/client/assign.ts` (new) | lazy, shared | `agents()`, `limit()`, `setLimit(b, key)` |
| `src/assign/matrix.ts` (new) | lazy, shared | `lists`, `notice`, `useMatrix` |
| `src/assign/Pickers.tsx` (new) | lazy, shared | `MatrixPickers` |
| `src/assign/model.ts` (new) | AssignTab | `livenessLine`, `endText`, `attempts` |
| `src/assign/AssignTab.tsx` (new) | AssignTab | `AssignTab` (PartProps) |
| `src/item/{Header,Notice,ItemPage,Details,panels}.tsx` | ItemPage | `startAction`, notice arms, Assignments tab, `assign` part |
| `src/ui/Assignee.tsx`, `src/board/Card.tsx` | entry | `live` prop |
| `src/move/{flow,needs}.ts`, `src/text/rules.ts` | entry | DS7, DS8 |
| `src/text/{pre,flags}.ts`, `src/docs/DocHead.tsx` | lazy | DS7, DS9 |
| `src/form/SidePanels.tsx` | FormPage | `Where` uses `MatrixPickers` |
| `src/item/ConfirmDialog.tsx` | ConfirmDialog | `Confirm` + `children` |
| `src/ui/Select.tsx` | lazy (not in the entry graph) | enabled-option `helper` |
| `src/needs/{model.ts,bulk.ts,NeedsPage.tsx,needs.css}` (new) | NeedsPage | `needsGroups`, `grantAll`, `revokeAll`, `NeedsPage` |
| `src/project/{ProjectPage.tsx,project.css}` (new) | ProjectPage | `ProjectPage`, `projectOf` |
| `src/system/{model.ts,SystemPage.tsx,Limit.tsx,system.css}` (new) | SystemPage | `repoText`, `ciText`, `orcaText`, `reportText`, `limitValue`, `SystemPage` |


## Data Models

Client-only, derived from generated types (`import type` from `../api`):

```ts
type Lists = { agents: SelectOption[]; models: SelectOption[]; efforts: SelectOption[];
               agentOnly: boolean; notice: { tone: "info" | "warning"; title: string; body: string } | null };
type NeedsKey = "merge" | "doc" | "proposal" | "thread" | "blocked";
type NeedsRow = { entry: BoardEntry; reason: FlagReason; at: Millis; href: string };
type NeedsGroup = { key: NeedsKey; title: string; note: string; rows: NeedsRow[] };
type Outcome = { id: string; ok: true } | { id: string; ok: false; text: string };
type RepoText = { word: string; tone: "positive" | "info" | "caution" | "negative" | "muted";
                  detail: string | null; command: string | null };
type StartAction = "start" | "restart" | null;
```

## No-frame copy list (Q4; each a deviation, DV4)

Rule applied to every line: says what the user can see or do; never names an internal state. Seam/CLI texts reused verbatim where they exist (marked "seam").

| Code | Where | Text |
|---|---|---|
| CL1 | Model option secondary line | "Recommended for orchestration" |
| CL2 | Model + effort, agent without models | "Agent only, no model/effort choice" (seam); helper "Orca lists no models for <agent>." |
| CL3 | Effort, model without efforts | value "None offered"; helper "Orca lists no effort levels for <model>." |
| CL4 | Saved agent/model/effort not listed | option = saved value; helper "Orca no longer lists this. Pick another before starting." |
| CL5 | Pickers banner + System Orca card row "Agent list", degraded only | models missing for some agents (Info): "Orca did not list models for every agent" / "Those agents start without a model or effort choice. Details: <reason>" · last list kept (Warning): "Showing the agent list from the last Orca read" / "Orca is not answering. Start requests wait until it answers. Details: <reason>" · nothing read (Warning): "No agent list from Orca yet" / "You can save the item without an agent and pick one once Orca answers. Details: <reason>". Read from Orca normally: nothing shown. `<reason>` = daemon `reason` verbatim (seam, assignee-start D22). |
| CL6 | Pickers, `GET /api/agents` failed | Error "Can't load the agent list" + Retry; selects keep the saved values read-only |
| CL7 | Start request banner, no model | "Waiting for the foreman to start <agent>." |
| CL8 | Start / cancel / restart outcome | announce "Start requested." · "Restart requested." · "Start request cancelled."; failure toast = `ruleText` or "Couldn't send the start request. Try again." / "Couldn't cancel the start request. Try again." |
| CL9 | Move to hint + drop result | hint "Asks the foreman to start it"; announce "Start requested for <id>." |
| CL10 | Start card, item `blocked` `capacity` | "In-progress item limit reached (<count>/<limit>). Your request waits until an item leaves In Progress." |
| CL11 | Liveness line, state unknown | "<handle> · no recent status" (no dot) |
| CL12 | Liveness line, Orca not answering | suffix " · as of <age> ago" |
| CL13 | Heartbeat row, none | "None yet" |
| CL15 | Limit card | title "In-progress limit"; "In progress" "<count> of <limit> items"; field "Limit", helper "1 to 99. The foreman starts items only while fewer are in progress."; button "Set limit" |
| CL16 | Limit confirm | "Set the in-progress limit to <n>?" / "The foreman starts new items only while fewer than <n> are in progress. Items already in progress keep running." / "Set limit" / busy "Setting…"; done "In-progress limit set to <n>." |
| CL17 | Limit field error (local check + `bad-request`) | "Enter a whole number from 1 to 99." |
| CL18 | Limit refusal | "Only you or the foreman can change the limit" (seam) |
| CL19 | `dag-cap` flag text / banner title | one: "DAG task <c> hit its rework cap." · several: "DAG tasks <c1>, <c2> hit their rework cap." (coords with `escalatedAt`, document order) |
| CL20 | `dag-cap` banner body | "The foreman decides whether it gets another round." |
| CL21 | `dag-incomplete` failure | "DAG tasks not approved: <c1>, <c2> (<open> of <total>)." (CLI mirror) |
| CL23 | Repo `push-needs-credentials` | "Push needs your login" + detail "Run this in a terminal:" + command |
| CL24 | Repo `fetch-failing` | "Fetch failing" + detail "<reason>. You don't see changes from your other machine." |
| CL25 | Repo `fetch-needs-credentials` | "Fetch needs your login" + detail "Run this in a terminal:" + command |
| CL26 | Repo `needs-login` | "Not on the board" + detail "Bind a GitHub login: pernix repo login <repo>" (amended 2026-12-12: on the System page a Log in action replaces the detail; Copy report and the project page keep it) |
| CL27 | Repo `unreadable` | "Can't read this repo" + detail "<reason>" |
| CL28 | Repo row CI line | "CI <word> · <n> items · last read <age ago\|never> · next <in>"; word: checking · GitHub not reachable · paused by GitHub until <HH:MM> · can't sign in · GitHub CLI missing · some PRs not visible · unreadable answer from GitHub |
| CL29 | CI banner (`auth-failed` / `gh-missing`), one per command, repos listed | "CI checks can't be read for <repo>[, <repo>]" / "Items keep their last CI result. To fix it:" + `command` (CodeBlock) |
| CL30 | Orca card state | connected or partly limited: "Connected" (same as healthy) · version too old: "Needs an update" + caption "Orca <version> lacks what Pernix reads. Update Orca; the board and the CLI keep working." · not answering: "Not reachable" (12 frame) |
| CL31 | Orca Runtime socket row | answering: "Answering" · not answering: "No answer since <HH:MM>" (12 frame wording) (DV10, Q1) |
| CL32 | Starts at login | "No" · "Yes · launchd" (frame) · "Yes · systemd" · "Yes · Task Scheduler" · "Yes · at sign-in" |
| CL33 | Copy report | toasts "Report copied." / "Couldn't copy the report." |
| CL34 | System read failed, data kept | Error "Can't refresh system status" / "Showing the check from <age> ago." + Retry |
| CL35 | Retry push / Retry | toasts "Sync started for <repo>." / "Orca read requested."; failure "Couldn't start the sync. Try again." / "Couldn't ask Orca now. Try again." |
| CL36 | Needs you blocked group | "Agent blocked on you" / "The agent waits for your input in its terminal." |
| CL37 | Bulk approve partial failure | Error "<f> of <n> merges not approved" + one line per item "<id>: <refusal text>" |
| CL38 | Undo outcome | "Merge approvals taken back." · partial: "Couldn't take back <ids>." |
| CL40 | Project meta | "Orca project · <r> repos · <n> items" |
| CL41 | Project, no items | "No items in this project yet." |
| CL42 | No Orca projects | "No Orca projects yet" / "Projects you add in Orca show here with their repos and items." |
| CL44 | You hold this item body | "No agent starts this item while you hold it. Steps that need your machine stay with you." + "Skips Code Review, QA and PR, so Move to Done closes it." when all three skipped |
| CL45 | End reason | "Running" · "Done" · "Dropped" · "Failed: <cause>" / "Failed" · "Superseded" |

Designed texts used as-is (frames 04, 08, 10, 11, 12): not listed.

## Budgets (K18, R16)

Base main `465dbd5`: entry 40 041 B (spec-engine closeout; brief ~40 027; task 1 measures). Headroom ≤ 919 B.

| Change | Entry | Lazy |
|---|---|---|
| DS1 `lazyPage` + 3 loaders + nav prefetch, minus Placeholder, minus item/form loader duplication | + (measured) | 3 new groups |
| DS7 `rules.ts` texts + dag coords | + (some arms shorter) | — |
| DS8 request-start in `flow.ts` / `needs.ts` | + | — |
| DS5 liveness dot + CSS | + | — |
| DS2, DS3, DS4, DS6, DS9-DS13 | 0 | ItemPage, FormPage, DocsTab, ConfirmDialog, new groups |

New `CAPS`: `src/needs/NeedsPage.tsx`, `src/project/ProjectPage.tsx`, `src/system/SystemPage.tsx`, `src/assign/AssignTab.tsx`. New `ROUTES`: `/needs-you`, `/project`, `/system`, `/items/:id/assignments` (ItemPage + AssignTab). Caps set from task 1 empty shells, raised per task by measured remainder after dedupe, before/after logged in the journal and closeout cap table; commit messages quote the ruling (R16.3). Expected raises: ItemPage group, FormPage group (net of `agents.ts` + `Suggest` removal), DocsTab, ConfirmDialog, `/items/:id*`, `/items/new`, `/items/:id/edit`. `assign/matrix.ts` + `Pickers.tsx` become one shared chunk walked into both FormPage and AssignTab groups (not a dynamic entry, so no `skips`).

## Error Handling

1. **Start / cancel refused.** Rule text (DS7) toast + announce; button returns; view unchanged.
2. **Network loss on any write.** One retry, same key; then "Couldn't …" + Retry (same key) (R13.2).
3. **Matrix read fails.** CL6; form keeps typed values (R2.8).
4. **Matrix degraded.** CL5; selects still offer what the daemon returned.
5. **Saved model not listed / unlisted model refused.** CL4; refusal = "Agent and model must come from the Pernix agent matrix" (R2.6, R12.1).
6. **Limit invalid / refused.** CL17 under the field; CL18 (R7.3).
7. **Bulk approve partial.** Per-item outcome, CL37; applied stay applied (R9.5).
8. **Undo after 5 s or page left.** No Undo in the UI (Q2); `revoke-merge` stays reachable from the CLI (K14).
9. **System read fails.** CL34, last data kept; daemon down -> shell error page.
10. **Lazy chunk fails.** `ItemLoadError` / `Panel` error with Retry (R1.3).
11. **SSE drop.** Shell read-only; W4 writes disabled with the reconnect reason (R13.1).
12. **Clipboard denied.** CL33 failure toast.

## Testing Strategy

### Unit (Vitest, node + preact-render-to-string)
- `assign/matrix.test.ts`: agent change resets; models = agent's in Orca order; efforts = model's list exactly; empty efforts; `models: []` agent-only sends nulls; recommended adds helper only (order/default/selection unchanged); saved value prepended; `notice` null for `orca`, CL5 for each degraded source with `reason` verbatim, no output contains `agents-only` / `stale` / `unavailable` / `orca` as a word.
- `assign/model.test.ts`: `livenessLine` per state, frozen suffix, unknown; `endText` per `EndReason` + cause; attempt numbering.
- `item/header-actions.test.tsx` (extend): `startAction` cases; start busy while requested.
- `item/item.test.tsx` (extend, `noticeFor`): terminal gone, start/restart requested, CL7, dag-cap, order.
- `text/rules.test.ts`, `flags.test.ts` (extend), `text/pre.test.ts` (new): every changed arm (R12), CL21, capacity texts, `limit` ctx.
- `move/flow.test.ts` (extend): `needs.assignee` -> allowed + hint; `choose` sends `request-start`, no optimistic paint.
- `needs/model.test.ts`: grouping, oldest reason, group/row order, hrefs, badge = listed count over fixtures; `needs/bulk.test.ts`: one grant per id with distinct keys, Undo revokes applied only, 5 s expiry (fake timers).
- `system/model.test.ts`: `repoText` every `RepoState`, `ciText` every `CiRecState`, `orcaText` every variant, `reportText` holds no token-shaped string, cookie, session, install dir; `limitValue` 0, 1, 99, 100, "1.5", "", "07".
- `docs/docs.test.tsx` (extend): Tasks count from `dag`, none without `dag`, ticks ignored.
- `pages/pages.test.tsx` (extend): no placeholder text; `lazyPage` memo cleared on rejection.

### End-to-end (Playwright headless, desktop + mobile projects, scratch browsers in the worktree)
- Fake server (`e2e/fake/server.ts`, generated types only): `GET /api/agents` per source (orca, agents-only, stale, unavailable, failure), `GET`/`PUT /api/limit` (+ refusals), `request-start`, `cancel-start-request`, `grant-merge`, `revoke-merge` (per-id refusal switch), `SystemStatus` with `agents`, `inProgress`, `projects`, `RepoRow.ci`, every `RepoState`, Orca states; `ItemView.dag`, `startRequest`, `AssignmentView.liveness`; `BoardEntry.liveness`; SSE events to change them.
- Specs: `assign.spec.ts` (08 every state, Start -> request, cancel, restart, Drop assignment confirm), `pickers.spec.ts` (07 + Start card per source, reset rules, recommended, saved value), `drag-start.spec.ts` (board drop + mobile Move to -> `request-start`), `tasks-progress.spec.ts` (04 count live on `dag` event, dag-incomplete names coords, dag-cap banner), `needs.spec.ts` (10 every state, confirm, Undo 5 s, partial failure, badge = list, live rows), `project.spec.ts` (11 Normal / Switch / Loading / no items / no projects), `system.spec.ts` (12 every state, 5 s refresh only while visible and focused, no read after hide or blur, Retry push / Retry, CI rows + banner, matrix row only when degraded, Copy report content), `limit.spec.ts` (range, D10 no command before confirm, refusals), `w4-lazy.spec.ts` (chunk error + Retry per new page/panel, prefetch on nav intent), `a11y.spec.ts` (extend: W4 pages focus, names, 320 px no page scroll, dark). Offline / read-only cases inside each spec. Every test fails on console error or CSP violation (`e2e/test.ts`).

### Requirement-to-test plan (closeout table source; names fixed in tasks.md)

| Criteria | Unit | E2E |
|---|---|---|
| R1.1-1.4 | `pages/pages.test.tsx` | `w4-lazy.spec.ts`, `routes.spec.ts` |
| R2.1-2.8 | `matrix.test.ts` | `pickers.spec.ts` |
| R3.1-3.8 | `header-actions.test.tsx`, `item.test.tsx`, `flow.test.ts`, `rules.test.ts` | `assign.spec.ts`, `drag-start.spec.ts` |
| R4.1-4.5 | `assign/model.test.ts` | `assign.spec.ts`, `board.spec.ts` (dot) |
| R5.1-5.4, R6.1 | `assign/model.test.ts` | `assign.spec.ts` |
| R6.2 | no test: not built (Q8, DV5) | — |
| R7.1-7.5 | `system/model.test.ts`, `rules.test.ts`, `flags.test.ts`, `pre.test.ts` | `limit.spec.ts`, `system.spec.ts` |
| R8.1-8.6 | `docs.test.tsx`, `rules.test.ts`, `flags.test.ts`, `item.test.tsx` | `tasks-progress.spec.ts` |
| R8.7 | no test: not built (Q2, DV2) | — |
| R9.1-9.8 | `needs/model.test.ts`, `needs/bulk.test.ts` | `needs.spec.ts`, `badge.spec.ts` |
| R10.1-10.2, 10.4 | `projectOf` in `system/model.test.ts` | `project.spec.ts` |
| R10.3 | no test: not built (Q1, DV1) | — |
| R11.1-11.7 | `system/model.test.ts` | `system.spec.ts` |
| R11.8 | no test: not built (Q8, DV5) | — |
| R12.1-12.5 | text tests; `tsc` (exhaustive arms) | — |
| R13.1-13.3 | per-module retry tests | each spec's offline case |
| R14.1-14.5 | — | `a11y.spec.ts` |
| R15.1-15.3 | no test: design note sources (grep in closeout) | — |
| R16.1-16.8 | `scripts/check-size.test.mjs` (extend: new caps and routes) | `budget.spec.ts`; journal + closeout tables |

## Task outline (for tasks.md)

1. Lazy shells: `lazyPage` dedupe, 3 root pages + AssignTab empty, `client/assign.ts`, nav prefetch, Placeholder removed; measure entry / groups / routes; ask C with numbers before commit (R16.1).
2. Text tables + move request-start (DS7, DS8) + liveness dot (DS5): entry edits, measured.
3. Matrix module + pickers in the form (DS2); remove `agents.ts`, `Suggest`, `EFFORTS`.
4. Item: Header start controls, Notice arms, Assignments tab (DS3, DS4, DS6).
5. Tasks progress + dag texts (DS9, CL19-21).
6. Needs you (DS10).
7. Project page (DS11).
8. System status + limit + CI (DS12, DS13).
9. Design note fixes (R15, Q7): note sources only.
10. Fake server + e2e + a11y sweep; caps final; local web CI steps (ask C "evidence slot?" first).
11. Closeout: requirement-to-test table, cap table, deviations, "Designed but not built, and what it needs".

## Design note fixes (R15, Q7 (a) O1 + (b) yes; `.py` sources only)

| File:line | New text |
|---|---|
| `design/screens/item/build/p4_docs.py:28` | "Live progress from the recorded DAG state: a task counts once its verify round is approved. Ticked boxes are ignored." (DV6) |
| `design/screens/item/build/p4_docs.py:71` | "Tasks shows live progress from the recorded DAG state while the item is In Progress: approved tasks of all tasks, removed tasks left out." |
| `design/screens/item/build/p4_docs.py:58` | "Architects write Tasks once Design is approved. Approval goes Requirements, then Design, then Tasks." (spec-engine DV1) |
| `design/screens/board/build/notes.py:7` | "Specifying (Spec only): the assignee coordinates and architects write Requirements, Design and Tasks. A One-Off never enters it." (spec-engine DV1) |
| `design/screens/board/build/notes.py:37` | "Blocked: a dependency has not reached its gate point, or the in-progress item limit (one limit for all repos, set by you or the foreman) is reached." (assignee-start L18) |
| `design/screens/board/build/notes.py:114` | "Agent and model: from the agent list Orca reports. Effort: the levels Orca lists for the chosen model. Models recommended for orchestration carry a marker. The " (continues unchanged; assignee-start L18) |
| `design/screens/board/build/notes.py:118-119` | "Dependencies: other items, each with a gate point. An edge resolves when the other item is Done. The gate point picks which of this item's moves waits for it: Start waits to start, Implement waits to enter In Progress, Merge waits to merge." (plan.md Candidates, P44 Q1) |

## Deviations from designs

- **DV1** 11 Project: Charter, Standing rulings, Context cards, Edit charter, Add ruling, Add context, mobile Charter/Rulings/Context tabs and the empty-charter state not built (Q1 O1). Remaining cards in one column.
- **DV2** DAG cap override action not built (Q2 O1). Missing route: UI-listener DAG cap override (human/foreman, reason mandatory); `POST /api/items/{id}/dag` is `On::Cli`, agent-only. CLI path exists (K14).
- **DV3** In-progress limit: System page card only (Q3 O1); no frame (copy CL15-CL18).
- **DV4** No-frame copy CL1-CL45 above (Q4 O1).
- **DV5** 12 footprint footer, "N with Pernix items" terminal count (count only), host name in the title ("pernixd"); 08 "Steps" checklist (Q8 O1).
- **DV6** Tasks progress from recorded DAG state, ticks ignored (spec-engine DV6; `p4_docs.py:28` corrected).
- **DV7** Needs you: Undo toast lives on the page, so leaving the page within 5 s ends Undo; merge rows that arrive after the page opened start unselected.
- **DV8** Planned header keeps the existing Move to… (03) beside Start and Edit; 08 Ready to start shows Start and Edit only.
- **DV9** "You hold this item" body: the frame's example sentence ("such as orca repo add on Windows") generalised (CL44).
- **DV10** Orca Runtime socket row shows whether it answers, not the socket path: `OrcaView` has no path field (Q1).
- **DV11** Liveness `unknown`: no dot (design system 03.2 defines four dot states).

## Designed but not built (draft of the closeout section)

| Designed | Screen | Needs |
|---|---|---|
| Charter card, Edit charter, charter editor, empty charter | 11 | project charter read/write route with history |
| Standing rulings card, Add ruling, retire | 11 | project rulings list + add route (`record-ruling` is per item) |
| Context card, add/remove | 11 | project context route |
| Mobile Charter/Rulings/Context tabs | 11 | the three routes above |
| DAG cap Override action and dialog | 09 / 04 | UI-listener DAG cap override route (H/FM, mandatory reason) |
| Footprint footer | 12 | `SystemStatus` footprint fields (P14) |
| "N with Pernix items" | 12 | `OrcaView` count of terminals holding items |
| Host name in "pernixd on <host>" | 12 | `DaemonInfo` host field |
| Runtime socket path | 12 | `OrcaView` socket path field (if Q1 O1) |
| Steps checklist on Assigned to you | 08 | steps data on the item + route |
| Item revoke control (take back a merge approval after Undo expires) | 10 notes | control and frame only; route exists: `POST /api/items/{id}/commands` `revoke-merge` (Q2 O1) |

## Risks

- **RK1 Entry headroom.** Five entry edits against ≤ 919 B. Task 1/2 measure and ask C before commit; no feature trimmed (ruling). Smallest forms first: shorter seam texts offset longer ones, Placeholder and loader duplication removed.
- **RK2 Real Orca in agent-only fallback** until MT-MATRIX-1: pickers show CL5 on real machines; tests cover every source.
- **RK3 Bulk approve fan-out.** N parallel commands; daemon serialises; per-item outcome kept.
- **RK4 System poll cost.** 5 s only while visible and mounted; one route.

## Gate rulings

Design gate, foreman msg_39d118980d89 (record-only amendment).

1. [x] **Q1 Orca runtime socket path.** 12 frame shows the socket path; `OrcaView` has no path field. O1 show whether it answers ("Answering" / "No answer since <HH:MM>") and add the path to "Designed but not built" (rec). O2 omit the row. **Ruling: O1.**
2. [x] **Q2 Taking a merge approval back after Undo expires.** 10 notes: "After that, take a merge back from the item." The item page has no revoke control (only Approve merge, `item/confirm.tsx`) and no frame shows one; `revoke-merge` exists as a command (CLI path, K14). O1 W4 builds no item revoke control; the Undo toast stays the only UI path; add "Take back a merge approval on the item" to "Designed but not built" (needs a frame; route exists) (rec). O2 add a Secondary "Take back merge approval" to the item header while a grant is recorded (new control, no frame). **Ruling: O1. No item revoke control in W4; listed under "Designed but not built" with the existing `revoke-merge` route named (only the control is missing).**

## Links

- Requirements: [requirements.md](./requirements.md)
- Seams: `docs/specs/2026-11-26-assignee-start/closeout.md` §2, `docs/specs/2026-11-27-spec-engine/closeout.md` §3-5 + Bundle caps, `docs/specs/2026-11-27-watch-doorbell/closeout.md` (no web seam), `docs/specs/2026-11-25-ci-recorder/closeout.md` FU4 + design Error Handling
- Contracts: `docs/specs/2026-11-22-web-shell/`, `2026-11-22-board-ui/`, `2026-11-23-item-form/`, `2026-11-23-threads-docs-ui/`, `2026-11-24-docs-reports-ui/` design.md
- Designs: `design/INDEX.md` 04, 07, 08, 09, 10, 11, 12; `design/screens/item/build/p8_assign.py`, `p4_docs.py`; `design/screens/board/build/notes.py`, `screens.py`; `design/screens/system/build.py`; `design/build/sheets_b.py` (liveness tokens)
