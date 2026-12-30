# Assignee start

How an item gets a worker: the agent matrix read from Orca, the start request, `pernix item start` running `orca orchestration worker-start` in the caller, the daemon's start lease, the in-progress item limit, and liveness of open assignments.

Spec: [2026-11-26-assignee-start](../specs/2026-11-26-assignee-start/requirements.md), shipped state in its [closeout](../specs/2026-11-26-assignee-start/closeout.md). Web side: [assignee UI](assignee-ui.md).

## Components

| Component | Where | Role |
|---|---|---|
| Catalog rows | `crates/pernix-orca/src/method.rs`, `schema.rs`, `reader.rs` | Read-only `Method::AgentsInstalled` (socket `preflight.installedAgents`, CLI fallback `orca agent installed --json`) and `Method::ModelCatalog` (socket `agentSession.modelCatalog` with `savedOnly`, one call per installed agent, at most 16). Tier T2b. Strict parsers, row drops counted, per-agent `CatalogMiss` (`Refused`, `Shape`, `Incomplete`, `Unreachable`). Unchanged answers publish nothing. |
| `Matrix` | `crates/pernix-rules/src/matrix.rs` | Pure data and checks: `source` (`orca`, `agents-only`, `stale`, `unavailable`), agents, per-model `efforts` and display-only `recommended`. `Matrix::check` gates create, edit and start through `P::AgentSet` / `P::ModelSet`. Rules read it via `Board::matrix()`. Own-model agents (OpenCode, Codex, Antigravity; `crates/pernix-model/src/own_model.rs`) take any name their pattern accepts, listed or not: `own_model::check` runs in their place and `ModelMissing` never applies to them ([custom-models](../specs/2026-12-27-custom-models/design.md) R5, D14). |
| Engine matrix | `crates/pernix-engine/src/catalog.rs` | Builds `Core.matrix` from the catalog section on change and on Orca up/down, with the D22 reason. Saves `<data>/agents.json` on changed `orca` builds, loads it as `stale` at start, renames a bad file `.bad-<ms>`. Saved own-model names (`ownModels`) join the agent view at read time, never `agents.json`. UI streams get a `resync` when the agent names change or the source becomes or stops being `unavailable`, so board cards reread their next agent. |
| Start rules | `crates/pernix-rules/src/start.rs`, `restart.rs` | `may_spawn` (foreman only), request and cancel (H and FM), `check_ready`, restart (end open record `failed`, new record, status kept). Any status change clears a pending request. |
| Start lease | `crates/pernix-engine/src/lease.rs` | In-memory per-item lease, 180 s (`START_LEASE`), token or holder, lazy expiry. Gates `Start` and `Restart` on every route. Empty after a daemon start. |
| Limit | `crates/pernix-engine/src/settings.rs` | In-progress item limit, `<data>/settings.json` key `inProgressLimit` (the file also holds `cardsPerColumn`, 7 by default, range 1..=99, [board UI](../specs/2026-11-22-board-ui/design.md) note 2026-12-12; `ownModels` and `modelNames`, [custom-models](../specs/2026-12-27-custom-models/design.md) D7; `autoMergeDefault`, [auto-merge-default](../specs/2026-11-28-auto-merge-default/design.md) D7, and `autoApproveDefault`, [auto-approve-default](../specs/2026-11-29-auto-approve-default/design.md) D7), default 3, range 1..=99. Count = items in Specifying or In Progress with an open agent assignment, daemon-wide, plus live leases of other items. It is the model-rules running cap (`Pre::Capacity`, `CapacityFull`, `blocked (capacity)`). |
| Start route | `crates/pernix-api/src/start.rs` | `POST /api/items/{id}/start`, CLI listener only, phases `check` (rules + lease, returns `StartPlan`), `record` (receipt -> `Start` / `Restart` under the lease), `abort` (CLI failure report, frees the lease). |
| Matrix and limit routes | `crates/pernix-api/src/routes.rs`, `limit.rs` | `GET /api/agents` (cached JSON per matrix build), `GET`/`PUT /api/limit`, `GET`/`PUT /api/settings/cards-per-column`, `GET`/`PUT /api/settings/auto-merge` (Auto Merge default), `GET`/`PUT /api/settings/auto-approve` (Auto Approve default), `GET`/`POST`/`DELETE /api/settings/models` (saved own-model names). `GET /api/system` carries `agents?` and `inProgress?`. |
| Writer | `crates/pernix-cli/src/orca_write.rs` | The only `worker-start` caller. Builds the argv, runs it through `spawn::run_inherit` (caller env inherited, stdin null, 150 s kill), checks the receipt shape. `pernixd` cannot link it: no daemon-side crate depends on `pernix-cli` (`crates/pernix-daemon/tests/nospawn.rs`). |
| CLI start flow | `crates/pernix-cli/src/start.rs` | `pernix item start <id>`: check, prompt file (0600, deleted after), spawn, record or abort. Prompt by type: Spec and Task -> coordinator prompt (`pernix-coordinator`), Spike -> assignee prompt (`pernix`, report with `pernix spike report`, no coordinator) ([p119-types-cases](../specs/2026-12-06-p119-types-cases/design.md) P1). A Task with no QA declaration (`needsQa`) is refused at check (exit 10, `QaUndeclared`). Exit 10 refusal, 20 start failed, 21 started not recorded, 22 limit reached, 5 orca not found. |
| CLI role start | `crates/pernix-cli/src/start.rs` (`run_role`) | `pernix role start <id> <role> --spec-file <f>`: the item's Coordinator starts Product, Architect, TeamLead or QA with its role, through the two-step role start, in its own worktree and Run. `POST /api/items/{id}/role-start` checks the caller and the role (on a Task only `qa`, its only doc is the test cases) and returns the role's agent, the worktree and the caller's current Orca handle (`RoleStartPlan.from`, passed as `--from`); no lease, no assignment. A failed start closes the terminal and blocks the task, never touches the worktree. Exception: after a `worker-start` without an answer nothing is closed or blocked, because the agent may run; the error names the terminal and the task, so check `orca orchestration worker-list` before a second start. `<data>/role-starts/<terminal>`, written before `worker-start`, makes `pernix worker sweep` keep the terminal until a dispose. `--use-agent` is one start only and goes into the item's history after the start. Exit 20 start failed, 21 started but that history line missing, 5 orca not found. |
| Liveness | `crates/pernix-engine/src/liveness.rs` | `LiveTracker` joins open agent assignments to Orca worker, terminal and agent rows, fills `Observations` (`waiting: human`, `attention` flags) and serves `liveness` on views. Skips an assignment that another computer started ([quiet items](quiet-items.md#home-computer)). Writes no item, history line or commit. One attention notice per (dispatch, reason), journaled per watcher key as a `note`, replayed on drain and rung by the [doorbell](watch-doorbell.md). Agent waits ([wait-permission](../specs/2026-12-26-wait-permission/design.md)), in `crates/pernix-engine/src/waits.rs`, memory only: on each liveness join, per item, the agents whose `worktree.ps` row has `agentWait` (reason, since) or `programStatus.kind` `permission`, kind `trust`, `permission`, `sign-in` or `other` (`pernix_orca::wait_kind`). Members (D5): the open assignment's terminal, workers of runs whose `coordinator_handle` is one of its handles and not over (`pause::workers_of`), open expert consultations. Not shown (D6): a worker started by another worker, a role or worker whose coordinator's assignment ended, chat workers without a terminal, the foreman's own terminals. A run worker's role comes from the line `<item id> <role>` in `<data>/role-starts/<terminal>` (D7), else `worker`. The oldest non-expert wait raises `waiting-human` `agent-blocked`; the view carries `ItemView.waits` and `BoardEntry.wait`. A change of an item's waits sends `EventLog::item_waits`: an item `ev` frame of kind `item-waits` to UI streams only, on which open pages reread the board and the item; unlike the foreman's `wait` event it has no `Meta`, so `pernix watch` and the doorbell never see it. A new question (key `wt-` of item, dispatch or consultation, since) gives one `wait` note to foreman keys only, journaled, dropped at ring or drain once answered (D17, D18). A dispatch that fails after it was seen waiting, or a `pernix item start` abort with Orca's `blockedReason`, appends one keyed line to `items/<id>/starts.jsonl` (D14), shown as `start-blocked` in History and sent once as an item event to the assignee and the foreman. |

## Start flow

```mermaid
sequenceDiagram
  participant F as foreman (pernix CLI)
  participant D as pernixd
  participant O as orca CLI
  F->>D: POST /api/items/{id}/start {phase: check, capacityOverride?}
  D->>D: may_spawn, rules (status, preconditions, matrix, limit incl. leases), take lease
  D-->>F: StartPlan (lease, agent, model?, effort?, repo root, placement, from, prompt) or refusal (exit 10 / 22)
  F->>O: orchestration worker-start --spec-file f --agent a [--model m] [--effort e] ... --json
  O-->>F: receipt {ok, result{dispatchId, taskId, state, terminal}}
  alt orca missing, failed, timed out, bad receipt
    F->>D: {phase: abort} -> lease released; exit 5 / 20
  end
  F->>D: {phase: record, lease, receipt} key start-<ctx>
  D->>D: Start or Restart under the lease, lease released
  D-->>F: Applied (exit 0) | refused or unreachable -> exit 21 + record command
```

1. **Request.** H (UI or CLI) or FM records `request-start` on a Planned item. The item shows `waiting: foreman` / `start-requested`, and each watcher gets a line ending `| run: pernix item start <id>`. Requests are never blocked by the limit.
2. **Check.** Only the foreman spawns. The daemon evaluates the T4/T5 row and the matrix, counts the limit including other items' leases, and takes the lease. A second check while the lease is live is refused `AssignmentOpen` ("Start already in progress"), so two concurrent starts give one `worker-start`. A paused project refuses first, `ProjectPaused` (exit 10), before any other check, for item and role starts ([pause events](watch-doorbell.md#pause-events)). `request-start` is still recorded.
3. **Spawn.** The CLI runs `worker-start` with the caller's env and `--from` = the caller's current Orca handle, sent by the daemon in the plan. `--model` only when the agent offers models; `--effort` only with `--model` and only when Orca lists it for that model. An own-model agent always passes its model, and its effort when in its set, listed or not (`worker_args`). An OpenCode start with a model takes the `role_start` terminal path instead: `opencode models --standalone` is checked first, and a start that cannot keep the model fails rather than drop it.
4. **Record.** The daemon resolves the worktree from the Orca reads (3 s read-now wait) and commits `Start` (Planned -> Specifying or In Progress) with one assignment record. `starting` and `outcome_unknown` receipts are recorded with a warning; `outcome_unknown` raises `attention` at once.

## Matrix modes

| Source | When | Start |
|---|---|---|
| `orca` | agents and every agent's catalog fresh | unlisted model or effort refused with the edit fix, exit 10; own-model agents take any name their pattern accepts |
| `agents-only` | agents read, at least one agent without catalog | that agent starts with `--agent` only |
| `stale` | Orca down, or last-good file before the first read | stored model passed as-is, no unlisted refusal; own-model agents as in `orca` |
| `unavailable` | nothing read and no last-good file | any parseable agent passes, `--agent` only |

No matrix state blocks a start. The mode and its reason show in `pernix system`, `pernix agents` and `GET /api/system`. The web pickers and System page show a notice text instead of the mode name ([assignee UI](assignee-ui.md)). Until a human runs MT-MATRIX-1 on real Orca the model list may be in `agents-only`.

## In-progress limit

- Read by everyone (`pernix limit`, `GET /api/limit`, `Board.inProgress`, `SystemStatus.inProgress`). Set by H (UI or CLI) and FM (CLI) with `pernix limit set <n>` or `PUT /api/limit`. Setting writes no item history, only a daemon log line.
- `pernix item start` at or above the limit exits 22 and spawns nothing. `--force [--reason <text>]` starts anyway and records `override` of `capacity` with the caller as actor. `--restart` of a counted item is never blocked.
- The record phase re-checks with its own lease excluded. Refused at the limit there (limit lowered after the check) -> exit 21 with the retry command plus `--force`.

## Limits

- A daemon restart between check and record drops the lease, so a second worker is possible; the later record exits 21.
- Lease expiry is lazy, so an expired lease can leave a stale `blocked (capacity)` on Planned items until the next rederive.
- Leases and the `outcome_unknown` mark live in daemon memory only.
- An older pernixd never reads `items/<id>/starts.jsonl`, so a machine on it shows no `start-blocked` lines.
- Agent waits and the last wait per dispatch live in daemon memory only: a daemon restart between a wait and its dispatch's failure writes no `start-blocked` line, and a wait without Orca's `since` may send its foreman line once more after a restart. A run worker missing from a cut (`partial`) Orca worker list keeps its last state, so its failure is not seen and no `start-blocked` line is written.
