---
status: approved
createdAt: 2026-12-25T10:05:00Z
updatedAt: 2026-12-25T11:00:00Z
approvedAt: 2026-12-25T09:57:11Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Pause agents per project, with a reason

**Spec ID:** 2026-12-25-pause-agents
**Requirements:** [requirements.md](./requirements.md) (approved 2026-12-25T09:44:10Z, commit b3e01102, with R9)
**UX:** `design/screens/pause/exports/*.png`, `design/screens/pause/ux-notes.md` (commit 15529265)

## Overview

Pause = list of quoted changes in `<data>/settings.json` (key `projectPauses`), same pattern as `roleAgents`. Paused state of a project = its last change. Four readers of that state:

1. Start checks refuse agent starts of the project (R4).
2. `Core::flags` adds `paused` to items with an open agent assignment (R6.1).
3. Watch owes one `pause` / `resume` line per change to foreman keys and assignee keys, through the existing doorbell cycle, exactly as foreman messages ride it (R3, R5). Rebuilt from settings at start, so a crash between store and ring still rings.
4. Board wire carries `pauses` (banner, top bar, dialogs) and `restart`, the Orca state of every agent on this computer that is not idle (R9), computed from the Orca snapshot the daemon already reads (O2).

CLI: `pernix project pause|resume` on one new route. Agents of a paused project get one stderr line per `pernix` command from a response header. Manuals tell coordinator and foreman what to do. No store `SCHEMA` change, no project-store write, no new delivery path.

```mermaid
flowchart LR
  UI[Web dialog] -->|POST /api/pauses| C[Core::pause]
  CLI[pernix project pause] -->|POST /api/pauses| C
  C -->|write_atomic| S[(settings.json projectPauses)]
  C --> W[Watch.pauses]
  C --> R[log.resync -> board]
  W -->|owe| B[bell lane] -->|orca send| A[foreman / coordinators]
  A -->|pernix watch --drain| W
  A -->|orca send| K[workers]
  O[Orca snapshot] --> P[pause::stopping] --> R
  C -.->|refuse| ST[item start / role start]
```

## Code reuse

- **`FlagKind::Paused`, `FlagReason::Paused`** (`crates/pernix-model/src/flag.rs:22`, `:48`): project pause raises them. `FlagSet` keeps oldest, so an older assignment pause wins (R6.1).
- **Settings change list** (`crates/pernix-engine/src/settings.rs:33`, `Core::set_role_agent_global` `crates/pernix-engine/src/core.rs:2830`): actor check, `HumanWordRequired`, `check_quote`, append, `save_settings`, `log.resync()`. Pause copies it line for line.
- **Foreman message events** (`crates/pernix-engine/src/watch.rs:1700-1760`, `message_frame` `:643`): `NO_ITEM` identity, owe on store, owe again on every Orca change, replay on drain, `is_delivered`. Pause lines are a second set beside `Watch.messages` with a wider audience.
- **Doorbell lane, mailbox choice** (`crates/pernix-api/src/bell.rs`, `watch.rs` `mailbox_with`): unchanged. A coordinator key rings `run:<id>`, so a coordinator waiting for workers wakes like on worker mail.
- **`Core::flags` read-time flags** (`crates/pernix-engine/src/core.rs:3870`): add the project paused flag next to `agent-unreachable`.
- **Start checks** (`Core::start_may_spawn` `core.rs:1288`, `Core::role_start_check` `core.rs:1295`): first check, before any terminal check. `--human` starts never call them (`crates/pernix-cli/src/start.rs:43`), so R4.3 holds without code.
- **Liveness join** (`crates/pernix-engine/src/liveness.rs:156`, `resolve` `:137`): terminal -> agent row -> `state == "working"`, `blocked == Some(true)`. Stopping count uses the same join for assignees and extends it to run workers.
- **`SETTLED`** (`crates/pernix-engine/src/watch.rs:62`): which worker rows still run.
- **`TermIndex::is_foreman`, `foreman(k, terms)`** (`crates/pernix-engine/src/verify.rs:152`, `watch.rs:659`): foreman audience and foreman terminal.
- **Web:** `Banner`, `Overlay`/`BottomSheet`, `Select multiple` with disabled rows and helper (`web/src/ui/Select.tsx:14`), filter-bar chip `px-fb-chip`, `IconButton`, `px-edit__spin` (`web/src/item/edit.css:50`, used in buttons at `web/src/item/edit.tsx:194`), global reduced-motion rule (`web/src/ui/base.css:80`). The render code in `design/screens/pause/render/mock.tsx` is the layout reference, not product code.

## Components and interfaces

### C1. Pause record (`crates/pernix-engine/src/settings.rs`)

- **Purpose:** durable local state, every change kept (R2.1, R2.2, R2.4, R8).
- **Interfaces:** `Settings.pauses: Vec<ProjectPauseChange>`, key `projectPauses`, parsed with `list(..)` like `roleAgents` (unreadable entries dropped, daemon log line). Written by `save` only when non-empty. `fn paused(&self) -> impl Iterator<(&str, &ProjectPauseChange)>`: last change per project with `paused: true`.
- Index of a change in the list = its stable id (append only).

### C2. Pause and resume (`crates/pernix-engine/src/core.rs`, new `crates/pernix-engine/src/pause.rs`)

- **Purpose:** validate, store, notify (R2.1, R2.3, R5.3, R5.6, R7.1-R7.4, R7.6).
- **Interfaces:** `Core::pause(req: wire::PauseRequest, actor) -> Result<wire::Pauses, CoreError>`, `Core::resume(req: wire::ResumeRequest, actor) -> Result<wire::Pauses, CoreError>`.
- Order: actor (human; foreman needs `quote`, else `HumanWordRequired`; other agent `HumanOnly { action: Action::PauseAgents }`) -> `check_quote` -> reason `check_body`, trimmed blank -> `None` -> pause: every project known to Orca (`snap.projects`, same list as `ProjectRow`), resume: no Orca lookup, the stored pause alone -> none already paused (pause) / all paused (resume) -> one append per project, one `save_settings` -> `watch.pauses_changed(..)` -> `log.resync()`. All or nothing: any refusal changes nothing.
- Resume has no stopping check: it works at any time (R7.6).
- `Core::project_pause(project) -> Option<&ProjectPauseChange>` for C3, C4, C6, C7.

### C3. Start refusal (`crates/pernix-engine/src/core.rs`, `crates/pernix-model/src/error.rs`)

- **Purpose:** R4.1, R4.2, R4.7.
- `start_may_spawn` and `role_start_check` call `self.refuse_paused(&item)?` first: item project paused -> `RuleError::ProjectPaused { project: name, reason }`, exit 10. `Display`: `Agents are paused in <project>: <reason>. Resume the project first.`, without `: <reason>` when none. Nothing is written, no lease taken.
- App start request (`start_request`) untouched: recorded as today, flag `waiting-foreman` `start-requested` stays (R4.4). Merge path untouched (R4.6). Fetch, CI, bells untouched (R4.5).

### C4. Paused flag (`Core::flags`, `core.rs:3870`)

- Item has an open agent assignment (`self.open`) and `self.index.project(e)` is paused -> `f.insert(Flag { kind: Paused, reason: Paused, raised_at: change.at })`. Added to other flags, never replaces (R6.1, R6.3). Needs you unchanged: Paused is no Needs you group (`web/src/needs/waits.ts:36`).
- Board recompute after pause/resume: `log.resync()` (C2).

### C5. Pause watch lines (`crates/pernix-engine/src/watch.rs`, `crates/pernix-model/src/wire.rs`, `crates/pernix-cli/src/line.rs`)

- **Purpose:** R3.1-R3.3, R5.3, R5.4 on the doorbell path.
- **Identity:** `EventIdent { item: NO_ITEM, key: "pz<i>", group: 0 }`, `i` = index in `projectPauses`. Fits `parse_idem_key`; never collides with `ms_` keys.
- **Frame:** `event: pause`, `WatchLine::Pause { pause: PauseEvent }`.
- **Live set:** `Watch.pauses: Vec<PauseLine>` (`got: Got3`, `project`, `after: Option<Box<[(bool, EventIdent)]>>`), the last change of each project only. For a resume, `after` holds the earlier changes of its project, newest first, each with its `paused`. A pause line drops when its project is resumed (as `message_done`).
- **Audience** (`Watch.pause_audience: HashMap<ProjectKey, Vec<Handle>>`, set by Core whenever `open` or pauses change): foreman keys (`foreman(k, terms)`) plus keys whose `handles` hold an open assignment handle of that project. A resume line is owed only to a key whose last delivered change of the project (the first delivered entry of `after`) is a pause: an agent that never heard the pause, or already heard a later resume, hears no resume. Starts are refused while paused, so this equals R5.3's set minus agents never reached.
- **Owe:** `Watch::pause(ev)` on store (like `message`); `owe_pauses(now)` on every `Watch::orca` next to `owe_messages`. Drain replays undelivered lines of the key in `at` order with messages. No new journal op: `delivered` for `NO_ITEM` is kept at rewrite.
- **Line** (`line::pause`, fixed text in the CLI, data from the frame):
  - `<project> pause by <you|the foreman> at <utc>: <reason>. Finish the current step, commit finished work, leave no half-written file, start nothing new, end the turn and wait for resume.` (no reason: no `: <reason>`)
  - `<project> resume by <you|the foreman> at <utc>. Drain your watch lines and go on from where you stopped.`

### C6. Stderr line for agents of a paused project (`crates/pernix-api/src/routes.rs`, `crates/pernix-cli/src/http.rs`, `crates/pernix-cli/src/run.rs`)

- **Purpose:** R3.2, R3.7.
- Daemon: `App.paused_lines: Mutex<Arc<HashMap<Handle, Box<str>>>>`, first handle of each open assignee in a paused project -> `Agents are paused in <project>: <reason>. Wait for resume.` Rebuilt by Core with the C5 audience. A layer on the CLI listener adds header `Pernix-Paused: <line>` when the caller's first handle (`TermIndex::first`) is in the map. Empty map: no lookup.
- CLI: `http::parse_head` keeps the header in `Head`; the first one seen goes to a process static; `run` writes it once to stderr before exit. Exit code unchanged.

### C7. Wire and routes (`crates/pernix-model/src/wire.rs`, `crates/pernix-api/src/routes.rs`)

- `POST /api/pauses` body `PauseRequest { projects: Vec<String>, reason?: String, quote?: String }`. `POST /api/pauses/resume` body `ResumeRequest { projects, quote? }`. Both `On::Both`, answer `Pauses`.
- `PauseView { project, name, reason?, by: "human" | "foreman", at }`.
- `AgentSeen { project?: String, who: "agent" | "worker" | "foreman" | "other", title?: String, state: "working" | "waiting" | "unseen" }` (C9).
- `Board.pauses?: Vec<PauseView>`, `Board.restart?: Vec<AgentSeen>` (both absent when no project is paused), all viewers. `ProjectView.pause?: PauseView` for `pernix project show` and `--json` (R7.5).
- `PROTOCOL` 10 -> 11: new watch frame and line; an older CLI does not know them (precedent: foreman-messages).

### C8. CLI forms (`crates/pernix-cli/src/forms.rs`)

- `pernix project pause --project <key>... [--reason <text>] [--quote <verbatim>]`, `pernix project resume --project <key>... [--quote <verbatim>]`. `--project` repeats. Route C7. Refusals print the daemon text, exit 10 / 16 as the error table.

### C9. Restart view (`crates/pernix-engine/src/pause.rs`, R9)

- **Purpose:** R9.1-R9.6, R9.9. Method: O2 (see "Counting method").
- **Interface:** `fn seen(p: &Published, open: &[Open], titles, project_of, paused: &[ProjectKey], clear: &ForemanClear, bells: &HashMap<Handle, LineBell>) -> Vec<AgentSeen>`. Pure, unit-testable on a fake `Published`. Only agents that are not idle are listed: `AgentSeen { project: Option<ProjectKey>, who: Who, title: Option<String>, state: Working | Waiting | Unseen }`. `project` = the paused project it counts for (R9.1), `None` = any other agent on this computer (R9.5).
- Runs on every Orca publish while any project is paused (next to `LiveTracker::update`), on pause/resume, after `fold_bell` and after a drain ack. Result differs from the last -> `log.resync()` (R9.9). No project paused: not called, `Board.restart` absent.
- **State per agent**, by its terminal row (`resolve`) and agent row (`pane_key`), Orca's view only (R9.1):

| Orca shows | State | Counted as |
| --- | --- | --- |
| `LineBell::Owed` or `LineBell::Rung` (below), not blocked | `Working` | stopping, before Orca shows the turn |
| agent row `state == "working"`, not blocked | `Working` | stopping, also when unreachable (R9.1) |
| `blocked == Some(true)` | `Waiting` | not stopping, named (R9.2, R9.4) |
| idle (`"done"` on Orca today) or other state | not listed | - |
| no terminal row, worker `terminal_state` not `active` (gone, as `liveness.rs:233`) | not listed | - (R9.2) |
| Orca `Unavailable`/`Unsupported`, terminal row without agent row, chat worker | `Unseen` | not stopping, named (R9.3) |

- **Blocked** = `Agent.blocked == Some(true)` (`crates/pernix-orca/src/snapshot.rs:190`), set by the reader from `worktree.ps` agent row `agentWait` non-null, else `programStatus.kind == "permission"`, else `terminal.show` `terminal.agentWait` non-null (`crates/pernix-orca/src/schema.rs:1272`, `:186`, `reader.rs:311`). Blocked wins over any `state` string, so the state Orca shows at a prompt does not matter.
- **Line bell** (`LineBell`, from `Watch::pause_bells()`, R9.1 "not too early"). Per audience key K of a paused project's live pause line L (C5), no clock:
  - L delivered to K (drained) -> none: Orca's row decides.
  - L owed, no send Orca accepted or held at or after L's time (`Bell.sent_at`, `Bell.out`), and a mailbox resolves (`mailbox_with` gives `Some`), and the doorbell will still send (`Bell.sends < 2`, no `failing`, no `NotFound` for it) -> `Owed`: counts as stopping. Covers the seconds between click and first bell.
  - L owed, a send accepted or held at or after L's time -> `Rung`: counts as stopping until Orca shows the agent row working, blocked or gone once after that send (`Woke` set in `pause.rs`, memory, per key and line), or L is delivered. Covers bell -> first `"working"` row. Then Orca's row decides.
  - L owed and no send can come (no mailbox, failing run, `NotFound`, both sends used) -> none: Orca's row decides.
  - Bound: `Rung` ends at the next row change or drain. An agent that never wakes holds it until the doorbell's own re-ring is used up (`sends == 2`), then none. C9 adds no timer.
  - Applies to foreman and assignee keys only. Workers get the line from their coordinator, not a bell (Limits).
- **Agents of paused project P** (`project: Some(P)`):
  1. Assignee of each open agent assignment on items of P (`self.open`, R3.1). `who: Agent`, title = item title.
  2. Running workers of each such coordinator: `snap.runs` rows with `coordinator_handle` among the assignee's handles (its `TermIndex` identity), then `snap.workers` rows with that `run_id` and `dispatch_status`/`terminal_state` not in `SETTLED`, `terminal_handle` -> terminal row -> agent row. `who: Worker`, title = item title.
  3. The foreman while `ForemanClear[P]` is false. `ForemanClear[P]` (engine memory) turns true at the first snapshot after the pause where the pause line of P is delivered to every foreman key and no foreman agent row is working. After that its turns are other projects' work (R3.5 manual), so they count under `None` (R9.1, R9.5). Daemon restart: same rule again; a working foreman counts for P until its turn ends once.
- **Every other agent on this computer** (`project: None`, R9.5 and the foreman's note on R9.3, R9.4): open assignees of other projects and their run workers (same joins, `who` and title as above), the foreman once cleared (`who: Foreman`), and any other `snap.agents` row not matched above (`who: Other`). Orca unreachable: every open assignee and the foreman are `Unseen` (workers cannot be known).
- Web picks the sentence (C10). Stopping count of P = `Working` entries with `project == Some(P)`.

### C10. Web (`web/src/`)

- **Icons** `pause`, `play` in `web/src/ui/icons.ts` (paths from `mock.tsx:15`).
- **`IconButton busy?: boolean`** (`web/src/ui/IconButton.tsx`): no native `disabled`, so keyboard users reach it and hear the name and see the tooltip. `aria-disabled="true"`, `aria-busy="true"`, `onClick` and Enter/Space do nothing, disabled look via `.px-iconbtn[aria-disabled="true"]` added to the `.px-iconbtn:disabled` rules in `web/src/ui/ui.css:96-102`, hover excluded too. Icon swapped for `<span class="px-edit__spin" aria-hidden="true">`. The ring is the non-colour cue, the label carries the reason (R9.7). Reduced motion: the global rule stops the spin; the static three-quarter ring still differs from the `play` icon. `.px-edit__spin` moves to `web/src/ui/controls.css` so the shell does not import `item/edit.css`.
- **Top bar** (`web/src/shell/TopBar.tsx`, `MobileHeader.tsx`): Pause icon button between `Connection` and New item / beside +. Every Orca project (`system.projects`) in `board.pauses` -> `play` "Resume agents" (R1.2), busy when every paused project has a `working` entry in `board.restart`.
- **Dialogs** `web/src/pause/PauseDialog.tsx`, `ResumeDialog.tsx`, loaded lazily on first open (no new static import in the entry graph, size rule). Pause dialog: rows from `system.projects`, count per project = board entries with `liveness` set (open agent assignment, `core.rs:1955`). Resume dialog (R5.1, R9.8): one dialog for all paused projects; a row with `working` entries is disabled, not chosen, helper `Paused · <reason> · <n> agents are still stopping`. Submit -> C7; error under Reason on `bad-request` body (R1.10).
- **Banner** (`web/src/ui/Banner.tsx`): prop `iconAction` puts an icon-only action at the right at every size (R6.5, F8). Board banner `web/src/board/PausedBanner.tsx` above the columns (R6.2, R6.6-R6.8).
- **Status sentence** (`web/src/text/pause.ts` `restartSentence(restart, scope)`, R9.6): one sentence, first that applies: (1) `working` in scope -> "<n> agents are still finishing their step."; (2) any `waiting` on this computer -> "<who> waits for an answer. A restart loses it." (first one); (3) any `unseen` -> "Pernix can't see what <who> is doing." (first one); (4) `working` outside scope -> "All agents in <projects> are waiting. <n> agents still work in other projects."; (5) else "All agents are waiting. You can restart now." Scope: board = all paused projects, item page = the item's project. <who>: agent -> "The agent on <title>", worker -> "A worker on <title>", foreman -> "The foreman", other -> "An agent in Orca". Sentence and R6 body stay within two short lines (R9.6); the sentence goes after the body text. Item page: `noticeFor` (`web/src/item/Notice.tsx:87`) returns the project banner when the item's project is in `board.pauses`, before the `paused` branch, so one notice only (R6.4).
- **Texts** in `web/src/text/pause.ts`: names joined "a and b" / "a, b and c", actor "you" / "the foreman", age via `web/src/time.ts`, R9 sentences with n = 1 forms. Only texts of requirements; no internal state words (pe_8457194c34).
- **Live:** `board.pauses` and `board.restart` arrive with each board load after `resync` (R9.9).

### C11. Manuals (`pernix/skills/pernix-coordinator/SKILL.md`, `pernix/agents/pernix-foreman.md`)

- Coordinator, on a `pause` line: `orca orchestration send` the line verbatim to each running worker (status, its dispatch), start no worker, no `pernix role start`, no review or QA; handle arriving `worker_done` (read, `pernix worker dispose`) but dispatch nothing next; answer threads and the human; end the turn. On `resume`: send the line to each worker it paused, go on (R3.4, R5.4).
- Foreman, on a `pause` line: start, dispatch, advance nothing for items of P, start sweep skips P (also covered by C3 refusal), other projects as usual; Done moves and closeout for P wait (R3.5, R4.6). On `resume`: start sweep (R4.4).
- Both: an `Agents are paused` stderr line means the same as the `pause` line.
- Generated outputs of these sources (render goldens, `lessons: links-md`) are rebuilt in the same change.

## Counting method (R9): O2 chosen over O4

| | O2: daemon reads Orca rows | O4: coordinator confirms with one pernix call |
| --- | --- | --- |
| Source of truth | Orca agent row per terminal, same join as liveness today | Agent's claim |
| Coordinator mid-wait, compacted or crashed | Counted by its row, no action needed | Never confirms: needs O2 rows for gone / blocked anyway |
| Other projects, agents Pernix did not start (R9.5) | Same rows: every `snap.agents` row | Not covered: no confirm from agents outside paused projects |
| Workers | Run rows -> worker rows -> agent rows | Coordinator must ask Orca for the same rows, then report |
| Foreman | Agent row + `ForemanClear` | One more confirm call, plus the same row check for "other projects" |
| New code | `pause.rs` pure function, no wire for agents | New command, route, stored confirms, reset on resume, manual steps |
| Risk | Orca agent rows for worker terminals must exist: by-hand check M1 | Confirmation sent before a worker's turn ends is false |

O2 needs no agent cooperation and reads facts the daemon already holds.

## Coordinator in the middle of a wait for a worker

- A coordinator waiting for `worker_done` has ended its turn. The pause bell goes to its run mailbox (`run:<id>`), Orca wakes it, it drains, forwards, ends the turn (C11).
- A coordinator mid-turn in a blocking command: the bell waits in Orca mail. It handles it at its next `check` (`SKILL.md:66`). C9 counts it as stopping until its turn ends, so the banner never says "restart now" early.
- A `worker_done` that arrives during the pause: handled (dispose), nothing new dispatched. The freed slot stays empty until resume.
- A worker blocked at a permission prompt: not stopping, named "A worker on <item title> waits for an answer. A restart loses it." (R9.4).
- A coordinator that could not be rung but is in a turn: stopping until the turn ends (R9.1). Its pause line waits for its next drain; the stderr line (C6) tells it at its next `pernix` call.

## pernixd restarts between storing the pause and ringing

```mermaid
sequenceDiagram
  participant C as Core
  participant S as settings.json
  participant W as Watch
  participant L as bell lane
  C->>S: write_atomic (projectPauses += change)
  Note over C,L: crash here
  C->>S: load at start
  C->>W: set_pauses(last change per project), audience from open
  W->>W: first Orca change: owe_pauses -> owe to undelivered keys
  L->>L: ring 2 s later
```

- Write first, ring after. `write_atomic`: the file holds the old or the new list, never half.
- Crash before the write: the request failed, nothing paused; the UI shows the error, a retry pauses.
- Crash after the write, before the answer: paused; a retry is refused "already paused" (R2.3) and the reload shows the banner.
- Start: `set_pauses` rebuilds `Watch.pauses` like `set_messages`. First Orca change owes every undelivered line (`owe_pauses`). Keys that drained before the crash have it in `delivered` (journal): no second line. A cycle open at the crash is `blind`: at most one extra ring (known limit of the doorbell).
- Refusals (C3) and flags (C4) read settings at start: they hold before any ring.
- Orca down at start: no owe until Orca is up (as messages). Pause still refuses starts.

## Data and wire changes

- `<data>/settings.json` key `projectPauses`: `[{"project": "<orca project id>", "paused": true, "reason": "Orca Restart", "at": 1798190000000, "by": <Actor>, "quote": "<verbatim>"}]`, oldest first. Absent when empty. Older daemons keep unknown keys (`settings.rs` header). No store `SCHEMA` change, no project-store event.
- Routes `POST /api/pauses`, `POST /api/pauses/resume`.
- `Board.pauses`, `Board.restart`, `ProjectView.pause`, `PauseView`, `AgentSeen`, `PauseEvent`, `WatchLine::Pause` (ts-rs: new `web/src/api/*.ts` files, under 8 per commit).
- Response header `Pernix-Paused` (CLI listener).
- `RuleError::ProjectPaused`, `AlreadyPaused { project }`, `NotPaused { project }`; `Action::PauseAgents`.
- `PROTOCOL` 11.

## Error handling

| Case | Result |
| --- | --- |
| Other agent pauses or resumes | exit 10 `HumanOnly`, nothing changed (R7.3) |
| Foreman without `--quote` | exit 10 `HumanWordRequired` (R7.2) |
| Reason over 65536 B | `bad-request` body, field error in dialog (R1.10) |
| Unknown project key | exit 16, nothing changed |
| One project already paused / not paused | exit 10 `AlreadyPaused` / `NotPaused`, whole request refused (R2.3, R5.6) |
| `pernix item start` / `pernix role start` on paused project | exit 10 `ProjectPaused` text, item and assignment unchanged (R4.1, R4.2, R4.7) |
| `pernix item start --human` | allowed (R4.3) |
| settings.json write fails | `StoreError::Io`, nothing paused, no line owed |
| Assignee terminal gone / unreachable | pause stays stored, stderr line at next `pernix` call (R3.2) |
| Orca down | refusals and flags hold; bells wait for Orca; assignees and foreman `unseen`, Resume enabled, no safe sentence (R9.3) |
| Agent never drains | stays owed; Resume via CLI or app at any time (R7.6) |

## Unit tests

- `settings.rs`: `projectPauses` round trip, unreadable entry dropped, other keys kept.
- `pause.rs` `seen`: one table test over a fake `Published`: assignee working / idle / blocked / gone / no agent row, unreachable but working, run worker working and settled, other project's assignee, unmatched agent row, foreman before and after `ForemanClear`, Orca unavailable -> unseen; line bell: idle + `Owed` -> stopping, idle + `Rung` -> stopping, `Rung` then row working then idle -> not listed, delivered + idle -> not listed, no mailbox / failing / both sends used + idle -> not listed.
- `core.rs`: pause/resume actor matrix (human, foreman with and without quote, coordinator), all-or-nothing on one already paused project, blank reason -> none.
- `core.rs`: start refusal text with and without reason; `--human` path not refused.
- `core.rs` `flags`: paused flag only with open assignment; older assignment pause wins.
- `watch.rs`: pause owed to foreman and assignee keys only; resume only to keys with the pause delivered; `set_pauses` + Orca change owes after a simulated restart; delivered key not owed again.
- `line.rs`: both line texts, no-reason form.
- Web (vitest): banner texts (R6.2, R6.7, R6.8), `restartSentence` priority order over one table (R9.3-R9.6, n = 1 forms), busy `IconButton` focusable with `aria-disabled`, click does nothing, name and `aria-busy`, Resume dialog disabled stopping row, item notice replaced.

## Integration tests

- `crates/pernix-daemon/tests/`: fake-orca, scratch data dir: human pauses project -> foreman and coordinator mailboxes rung once each, drain prints the pause line; `pernix item start` refused exit 10; daemon restarted between `POST /api/pauses` and the Orca change -> ring still sent; resume -> resume line, start allowed again; agent CLI call shows the stderr line.
- Tripwires `crates/pernix-daemon/tests/nospawn.rs` stay green: no new Orca write (bell only).

## Manual checks (real Orca, by the human or QA)

- **M1.** Real Orca, `orca worktree ps`: worker agent rows `state` `"working"` in a turn and `"done"` idle (checked by the foreman). Left: a worker at a permission prompt shows `agentWait` non-null or `programStatus.kind == "permission"` on its `worktree.ps` agent row (fields read, C9). No recorded real answer with either field is committed; reader fixtures are synthetic (`schema.rs:1865`).
- **M2.** Pause every project with a working coordinator and worker: banner goes from "2 agents are still finishing their step." to "All agents are waiting. You can restart now." without reload; Resume busy, then enabled.
- **M3.** Pause one project while another works: banner ends at "All agents in <project> are waiting. <n> agents still work in other projects."; Resume enabled.

## Limits

- Chat workers (no terminal) are `unseen`: while one runs the safe sentence never shows.
- A worker gets the pause line from its coordinator by Orca mail, which Pernix does not see. Between that send and the worker's first `"working"` row, only the coordinator's own turn covers it.
- `ForemanClear` is memory only: after a daemon restart a working foreman counts until its turn ends once.
- A pause line not yet drained by a key that ignores two bells waits for its next drain (doorbell limit).

## Decided questions

1. **Q1.** Ruled (foreman): <who> for an agent Pernix cannot tie to an item or the foreman = "An agent in Orca".
2. **Q2.** Ruled (foreman): busy Resume icon button = `px-edit__spin` ring replaces the `play` icon.

## Changelog

- 2026-12-25: first draft.
- 2026-12-25: approved R9 correction: Orca turn state only, unseen agents, other projects, one sentence by priority (C9, C10).
- 2026-12-25: foreman change request: line bell counts owed and just-rung agents as stopping (C9), busy button aria-disabled not disabled (C10), M1 fields named, Q1 and Q2 ruled.
- 2026-12-25: ruled by the foreman (code review round 1): resume works on the stored pause alone, no Orca lookup (C2).
- 2026-12-28: C5 matched to the code: `PauseLine.after` type, resume owed to a key whose last delivered change of the project is a pause; ruled Q1 and Q2 moved word for word from "Open questions" to a new "Decided questions" section, "Open questions" removed (it_07c4c879c4).
