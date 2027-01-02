# Spec engine

How a Spec item's approved Tasks doc becomes Orca tasks and how each coord moves to approved: the tasks parser and validator, `pernix spec materialize`, prompt render, DAG events on item history, and `pernix worker` dispose.

Spec: [2026-11-27-spec-engine](../specs/2026-11-27-spec-engine/requirements.md), shipped state in its [closeout](../specs/2026-11-27-spec-engine/closeout.md). Start flow and leases it builds on: [assignee-start](assignee-start.md).

## Components

| Component | Where | Role |
|---|---|---|
| Parser and validator | `crates/pernix-rules/src/tasks.rs` | Pure. `parse` / `parse_bytes` (ticked boxes accepted, string coord compare), staged `validate(p, Option<&Matrix>)`, `pick` for `Agent:` hints, `plan_check` for the Tasks submit and approve gate. |
| Render | `crates/pernix-rules/src/render.rs` | Pure, deterministic. Impl, verify, rework, doc author and closeout specs. Task block normalized to `- [ ]`. Standards appended when given. |
| DAG core | `crates/pernix-rules/src/dag.rs` | Pure. `spec_hash` (FNV-1a over spec bytes and dep task ids), `topo`, `decide` / `decide_orphan`, coord state machine (cap = 2 + grants), `check` / `apply` for `CommandKind::Dag`, `dag_complete` (T7), `escalated_since` (`dag-cap` flag). |
| Model | `crates/pernix-model/src/dag.rs` | `Dag`, `DagCoord`, `Round`, `DagChange` (history), `DagCommand`, `DagRefusal`, wire views (`DagView`, `TasksCheck`). `Item.dag: Option<Box<Dag>>`. |
| Store | `crates/pernix-store/src/lines.rs` | Optional `dag` key in `state.json`. Last-writer-wins as for every key. `lost_dag_tasks` reads Orca task ids out of `Op::Lww` loser texts. |
| Engine | `crates/pernix-engine/src/dag.rs`, `core.rs`, `lease.rs`, `prompt.rs`, `kind.rs` | `dag_check` / `dag_record` / `dag_abort` / `dag_spec`. Reads the approved Tasks bytes at the approval hash, renders every spec with repo standards, plans, holds the DAG lease, recomputes spec hashes on record. Start prompt arms (`prompt.rs`): Spec and Task -> coordinator prompt, Spike -> assignee prompt with the `pernix spike report` step ([p119-types-cases](../specs/2026-12-06-p119-types-cases/design.md) P1; supersedes [oneoff-coordinator](../specs/2026-12-05-oneoff-coordinator/design.md) and R7.2). Event summaries. |
| API | `crates/pernix-api/src/dag.rs` | `POST /api/items/{id}/dag` (phases `check`, `record`, `abort`) and `GET /api/items/{id}/dag/spec`, CLI listener only. |
| CLI `spec` | `crates/pernix-cli/src/spec.rs` | `validate`, `materialize`, `event impl-done`, `verify-done`, `override`, `render`, `status`. Runs the Orca calls, prints dispatch commands, maps exit codes 30-35. |
| CLI `worker` | `crates/pernix-cli/src/worker.rs` | `dispose` (releases every dispatch that ran in the terminal, then closes it; after a revision the newest one owns the session, so its archive holds the text of all), `sweep` (leaves a terminal that Orca marks as kept open and names its dispose: `terminalResource.retainedReason` is `user_requested`, only in `worker-show --json --full`; Orca sets it for `--keep-open` and for workers started in a new worktree; also leaves a terminal with a `<data dir>/role-starts/<terminal>` record, written by `pernix role start`, since Orca calls it external), `rm-worktree`. Orca and git only, no daemon call. Archives in `<data dir>/archives/<dispatch>/`. |
| Orca writers | `crates/pernix-cli/src/orca_write.rs`, `orca_worker.rs` | `task-create`, `task-update --status blocked`, `task-list` beside `worker-start`. `worker-show`, `worker-list`, `worker-release`, `terminal list`, `terminal close`, `worktree rm`. Each child: caller env, stdin null, 30 s kill, output scrubbed and clipped. |

## Materialize flow

```mermaid
sequenceDiagram
    participant C as C (pernix CLI)
    participant D as pernixd
    participant O as orca CLI
    C->>D: POST /dag {check, materialize}
    D->>D: rules (Spec, In Progress, AS or FM), Tasks approved at hash, validate, render, take DAG lease
    D-->>C: MaterializePlan (specs, deps, prev tasks) or refusal (exit 10)
    C->>O: task-list --json (only when a coord has a previous task)
    loop topo order
        C->>C: decide(prev, hash, status)
        C->>O: task-update --status blocked (drift)
        C->>O: task-create --spec-file f [--deps ids] --json
    end
    C->>D: POST /dag {record, lease, results}
    D->>D: recompute hashes, apply, one dag history event, release lease
    D-->>C: Applied
```

1. **Decide.** An unchanged coord is skipped. Drift on a `completed` or `dispatched` task, or an unknown status, keeps the coord and warns (exit 31). Any other status blocks the old task and creates a new one. A removed coord is blocked unless completed or dispatched.
2. **Failure.** An Orca error, timeout or SIGINT stops the loop after the current call. The record carries what succeeded, exit 32. A refused or unreachable record prints every created task, exit 33.
3. **Events.** `pernix spec event` uses the same check and record route. `impl-done` mints a verify task (or approves on `Verify: none`). A reject mints rework until the cap, then escalates (exit 34, flag `waiting: foreman`). FM or H override adds one grant. C then resends the reject.

Each commit appends one `Op::Dag` history event. It reaches watchers as `<id> dag <key>/<group> by=<actor> <coord> <change>`.

## Leases

- `Core.dag_leases` is a second `Leases` map, separate from the start lease. Mint lease 60 s. Materialize lease `(1 + 2 × coords + orphans) × 30 s + 30 s`. Expiry is lazy. A daemon restart drops every lease.
- Any live DAG lease on the item, the caller's own included, gives a lease-taking check `Busy { until }`. A live start lease on the item gives `RestartPending`.
- A record passes only with its own live lease, or with none when its idempotency key is already applied (replay). Otherwise `LeaseLost`.
- The DAG lease never counts toward the in-progress limit and never blocks a start.

## Docs and QA

From [p119-types-cases](../specs/2026-12-06-p119-types-cases/design.md) (P2, R3, R5, R6).

- **Four docs:** `DocKind` is `requirements`, `design`, `test-cases`, `tasks`. A Spec has all four slots, a Task the `test-cases` slot only, a Spike none. `test-cases` is refused on a Spec with QA skipped and on a Task with QA declared no (`NoTestCases`).
- **Gate order:** `before()` decides it, not enum order. On a Spec, `test-cases` and `tasks` each need Design approved, so the coordinator dispatches both phases in the same step after design (`pernix spec render --phase test-cases`). With QA not skipped, `cases_first` also holds `tasks` submit and approve until `test-cases` is approved (R4-2). A Task's `test-cases` has no predecessor.
- **Authors:** each doc has its own author agent in its own terminal (`pernix spec render --phase <phase>`, then `pernix role start <id> <role> --spec-file <f>`). The terminal stays open until its doc is approved, objections and change requests go there as a new task, then the coordinator disposes it. A doc that must change after its approval gets a new author. An author takes a live-worker slot only while its dispatch runs.
- **Outdated docs:** an upload sends each later doc that waits for approval back to `draft`. A later approved doc stays approved, gets `DocState.outdated` and one open decision (`outdate_later`). The coordinator answers with `pernix doc decide <id> <doc> --fits|--matters --reason <text>`. `--matters` sends the doc back to `draft`. Until then `DocDecisionOpen` refuses submit and approve of later docs and each move to a later working status, except the start from Planned. Never refused: the human, a verbal approval, a move with the human's quote.
- **Required docs:** `DocsApproved` (T6, T7, T9, T12, T14) checks `required_docs(item)`: a Spec's three docs plus `test-cases` unless QA is skipped; a Task's `test-cases` when QA is declared yes.
- **Case ids:** `parse_case_ids` (`crates/pernix-rules/src/cases.rs`, pure) reads `### TC<n> <title>` headings, each with a `Covers:` line, ids unique, fenced code skipped. The engine runs it on an uploaded `test-cases` version and stores the ids in `DocState.cases`. A parse error refuses the upload `CasesInvalid { line }`.
- **QA flow:** one QA runner runs the approved cases. `pernix qa run` names every approved id once (`CaseMismatch` otherwise). `fail:case` sends `test-cases` back to `changes-requested` on the current version and moves the approval to history; QA runs again after a new version is approved. `fail:code` and `fail:env` route as before. `pernix qa cases`, `pernix qa case-review` and the `git cat-file` case-path check (PF10) are gone.
- **Legacy QA (Q4):** an item with recorded `qa.cases` and no approved `test-cases` (`legacy_qa`) finishes under the old case-review checks (`CasesReviewedPass`). Once a `test-cases` version is approved it takes the new path. History `qa-cases` and `qa-case-review` lines still load and render.

## Orca-write placement

`pernixd` writes four things to Orca: the watch doorbell (`orchestration send --from pernix`, [watch-doorbell](watch-doorbell.md)), the socket call `terminal.focus` from the UI-only route `POST /api/terminal/focus` ([assignee UI](assignee-ui.md#terminal-focus)), the socket call `terminal.close` for a recorded terminal of an expert ([experts](experts.md)) or of Help, and the terminals and the folder entry of Help ([help chats](help-chats.md), [ADR 0001](../adr/0001-service-starts-help-terminals.md)). Every other Orca write lives in `pernix-cli` and runs in the caller's process. No daemon-side crate depends on `pernix-cli`. `crates/pernix-daemon/tests/nospawn.rs` enforces it: `daemon_dependency_graph_excludes_writer`, `engine_and_api_spawn_nothing`, `daemon_sources_never_name_worker_start`, `daemon_sources_never_name_orca_writes` (fails if engine, api, daemon or `pernix-orca` sources name the writer modules, functions or verbs; `"send"` allowed only in `crates/pernix-orca/src/bell.rs` and `help.rs`, the other verbs of Help only in `help.rs`), `only_bell_and_help_write_to_orca`, `only_the_help_lane_calls_help_writes` and `ring_only_from_lane`.

## Limits

See closeout section 6 (LS1-LS13). The main ones: a daemon restart between check and record, or Orca creating a task after the kill, can leave a duplicate or stray Orca task, and SIGKILL during materialize loses the record.
