---
status: approved
createdAt: 2026-11-27T06:03:00Z
updatedAt: 2026-11-27T06:07:44Z
approvedAt: 2026-11-27T06:07:44Z
---

# Design: Spec engine (tasks parser and validator, materialize, prompt render, DAG events, dispose)

**Spec ID:** 2026-11-27-spec-engine
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-27T05:52:32Z)

## Overview

Rust port of the orca-spec-workflow DAG path onto the item. One pure core in `pernix-rules` (parse, validate, render, spec hash, materialize decisions, coord state machine), used by the CLI (offline validate, phase render, materialize decisions) and the engine (check, record, render, T7, submit gate). DAG state lives in the item's `state.json` under a new `dag` key. Every Orca call runs in the `pernix` CLI process; `pernixd` plans and records, as the assignee-start start flow does (check, Orca call in the CLI, record).

```mermaid
sequenceDiagram
    participant C as C (pernix CLI, Orca terminal)
    participant D as pernixd /api/items/{id}/dag
    participant O as orca CLI (child of pernix)
    C->>D: check {op}
    D-->>C: done(applied) | refusal | mint/plan {lease, specs, deps}
    C->>O: task-list --json (materialize, only if prev tasks)
    loop topo order
        C->>O: task-update --status blocked (drift)
        C->>O: task-create --spec-file f [--deps ids] --json
    end
    C->>D: record {lease, key, results}
    D-->>C: applied (history + watch event)
    Note over C,D: Orca error/timeout/SIGINT: record partial, exit 32. Record fails: print tasks, exit 33.
```

## Rulings

Binding, from foreman msg_2fd92bf600ec (requirements gate, 2026-11-27):

- **RG1 (Q1 O1).** New union members get compile-only arms, one per new member, in `web/src/text/history.ts`, `rules.ts`, `flags.ts`, `pre.ts`. No other hand-written web edit. Closeout web seams lists them. (See DQ1: one more file is needed for `FlagReason`.)
- **RG2 (Q2 O1).** T7 for Spec items needs the DAG complete. The T7 refusal text names the unapproved coords. Closeout records it as a user-visible rule.
- **RG3 (Q3 O1).** `Agent: any | <agent>[:<model-id>[:<effort>]]`. `any` = matrix default agent + its default model, effort omitted. At `unavailable`, `any` refuses materialize with the matrix reason.
- **RG4 (Q4 O1).** Tasks progress = DAG state. Closeout states DV6 as a deviation from the approved design note so W4 corrects it.
- **RG5 (Q5 O2).** rm-worktree deletes the local branch only and prints `git push <remote> --delete <branch>`.
- **RG6 (Q6 O1).** `SubmitDoc` / `ApproveDoc` for `tasks` refuse a plan failing R2.1-R2.2.
- **RG7 (Q7 O1).** Override only by FM or H, reason mandatory, recorded in item history, one extra round per override.
- **RG8 (Q8 O1).** CLI names as proposed (`pernix spec …`, `pernix worker …`).
- **RG9 (R2.7).** The test keeps a real bound, generous enough that it cannot flake under load.
  - Amended 2026-12-13: `pure_and_fast` asserts a median of 5 runs under 2 s in every build, not 100 ms (debug median on a 10-core Mac: 20 ms idle, 478 ms highest with 200 busy processes); the 5 ms release target was measured at closeout and is not asserted.
- **RG10.** Design states: exact refusal variants and exit codes per new command (section "Refusals and exit codes"); materialize lease vs start lease (assignee-start L19) and lease expiry (section "Leases"); proof that no `pernixd` path writes to Orca (section "No Orca write from pernixd"). Any command, flag or rule beyond R1-R16 goes to the coordinator first (DQ1-DQ4).
- **RG11.** Orca facts: read only `orca skills get orchestration` (read 2026-11-27; it names `--spec-file` for multiline text in general and `task-create` / `task-list` but gives no receipt fields or task status names). Unknowns stay manual cases (MT-DAG-1..3).

## Design decisions

- **D1. DAG state in `state.json`, key `dag`.** Not a new JSONL file. `state.json` already has last-writer-wins with the losing text kept in `Op::Lww(LwwLoss.state)`, so R4.5 holds with no new merge code. Absent key = not materialized (R4.2). Verifier change requests do not go into state, only into the `Verdict` history event (audit, K12).
- **D2. Check / record route, like the start flow.** `POST /api/items/{id}/dag` (CLI listener only) with phases `check`, `record`, `abort`. A check that needs no Orca call commits at once and returns `done` (Verify none, approve, escalation, replay). A check that needs Orca returns a plan and takes the item's DAG lease.
- **D3. The daemon renders, the CLI writes.** The daemon has the attachment bytes, the matrix and the repo root. It renders every spec and returns the text. The CLI writes it to an owner-only temp file, runs `task-create`, and deletes the file.
- **D4. Materialize decisions run in the CLI, verified in the daemon.** Drift needs Orca task statuses (`task-list`, a CLI call) and dep ids of tasks created earlier in the same run. The CLI runs the pure `pernix_rules::dag::decide` in topo order. On record the daemon recomputes every spec hash from its own render plus the posted dep ids, and refuses a mismatch (`bad-request` field `plan`).
- **D5. One history event per command commit.** Materialize appends one `dag` event with counts (R5.11). A reject that mints rework appends `Verdict` then `Rework`, two events in one commit.
- **D6. Unions: one member each.** `Op::Dag(Box<DagChange>)`, `RuleError::Dag(Box<DagRefusal>)`, `Action::SpecDag` + `Action::SpecDagOverride`, `Pre::DagComplete`, `PreFailure::DagIncomplete { open, total }`, `FlagReason::DagCap`, `EventKind::Dag`, `CommandKind::Dag(Box<DagCommand>)`. `DagChange`, `DagRefusal` and `DagCommand` are new types that web does not switch, so they need no arms (RG1).
- **D7. Override is a plain command.** `CommandKind::Dag(Override)` on `/commands` (channels CLI terminal, CLI, UI), with no Orca call. It clears `escalated` and adds one grant. C then resends `verify-done --verdict reject --requests-file <f>` for the latest round, which mints the rework (DQ4). No new command.
- **D8. The dispatch command line is printed by the CLI, never by engine sources.** The engine returns structured data (task, pick, worktree, name). `pernix-cli` formats `orca orchestration worker-start --task …`. The strict `worker-start` tripwire on engine, api and daemon sources stays green.
- **D9. Spec hash = FNV-1a 64** (`pernix_rules::Fnv`) over the rendered spec bytes, LF, then the compact JSON array of dep task ids. Ticks never change it, because render normalizes every task line to `- [ ]` (R5.6). A pick change alone is not drift (old behaviour).
- **D10. Standards.** Item renders read `<repo root>/.claude/orca-spec/standards.md` in the daemon on each render (repo root = the registered slot path). `--phase` renders read `<git top>/.claude/orca-spec/standards.md` in the CLI, where git top is the first ancestor of the cwd with a `.git` entry (no git spawn). A file that is empty, all-blank, over 64 KiB or not UTF-8 adds nothing. The CLI warns once on stderr; the daemon logs.
- **D11. Archives for rm-worktree** go to `<pernix data dir>/archives/<dispatch>/`, never into a repo (DQ3).
- **D12. Watch lines keep the existing grammar** `<item> dag <key>/<group> by=<actor> <summary>[ | decide: …]`, with the coord leading the summary (DQ2).

## Deviations from requirements text (record-only unless a DQ says otherwise)

- **DD1 (R10.2).** Line `<id> dag <coord> <change> by=<actor>` becomes `<id> dag <key>/<group> by=<actor> <coord> <change>`, the grammar every watch line has (`crates/pernix-cli/src/line.rs:322`). DQ2.
- **DD2 (R8.3).** "A repeat on an already judged latest round SHALL change nothing" has one exception: after an override grant, `verify-done --verdict reject` on the escalating round mints the rework (D7, R11.1). DQ4.
- **DD3 (R13.1).** New Orca calls sit in two pernix-cli modules: `orca_write.rs` (task verbs, beside `worker-start`) and `orca_worker.rs` (dispose verbs). Both are in pernix-cli, both are named by the tripwire.
- **DD4 (R12.6).** Archive location `<data dir>/archives/<dispatch>/` instead of the old `.claude/orca-spec/runs/<run>/worktrees/`. DQ3.

## Code Reuse Analysis

### Existing Components to Leverage
- **Start flow** (`pernix-api/src/start.rs`, `pernix-engine/src/core.rs` `start_check` / `start_record` / `command_leased`): same check / record / abort shape, lease token, record via `apply`.
- **`Leases`** (`pernix-engine/src/lease.rs`): generalized with a duration argument. A second instance holds the DAG leases (section "Leases").
- **`orca_source`, `spawn::run_inherit`, scrub and clip** (`pernix-cli/src/orca_write.rs`, `spawn.rs`, `start.rs` DV33): every new Orca child.
- **`spawn::run(Prog::Git, …)`**: git calls for rm-worktree (cleared env, existing `Prog::Git`).
- **`sig.rs`**: SIGINT / SIGTERM stop flag during materialize, so the partial record runs.
- **`pernix_rules::Fnv`**: spec hash. **`Matrix`** (`pernix-rules/src/matrix.rs`): hint checks and the `any` pick.
- **`Core::attachment`**: Tasks bytes for check, render and the submit gate.
- **History, event log, watch** (`pernix-engine/src/kind.rs`, `events.rs`, `watch.rs`): `Op::Dag` flows through like any op. Replay, cursors, self-exclusion and coalescing are unchanged.
- **`state.json` DTO and LWW** (`pernix-store/src/lines.rs` `StateDto`, `merge.rs`).
- **`fake-orca`** (`pernix-orca/src/bin/fake-orca.rs`), extended. **Fixture leak scan** (`pernix-orca/tests/fixtures.rs`). **Tripwires** `pernix-daemon/tests/nospawn.rs`, `pernix-cli/tests/orca_tripwire.rs`.

### Integration Points
- **T7 row** (`pernix-rules/src/table.rs`): `P::DagComplete` added. It passes for One-Off.
- **Flags** (`pernix-rules/src/flags.rs`): derived `waiting: foreman` reason `dag-cap` while any coord is escalated.
- **Doc commands** (`pernix-engine/src/core.rs` `apply` pre-step): Tasks plan check for `SubmitDoc` and `ApproveDoc` (RG6).
- **Start prompt** (`pernix-engine/src/prompt.rs`): Spec → coordinator prompt plus standards (R7). The start route passes standards in.
- **Item view** (`pernix-engine` item JSON): `ItemView.dag?: DagView`.

## Architecture

```mermaid
graph TD
    subgraph pure[pernix-rules, pure]
      P[tasks.rs parse + validate] --> R[render.rs]
      P --> G[dag.rs decide / spec_hash / coord machine / apply]
    end
    M[pernix-model: dag.rs types, wire views, union members]
    S[pernix-store: state.json dag key]
    E[pernix-engine: dag.rs check/record/render, submit gate, prompt]
    A[pernix-api: dag.rs routes]
    CLI[pernix-cli: spec.rs, worker.rs, orca_write.rs, orca_worker.rs]
    O[(orca CLI)]
    pure --> M
    S --> M
    E --> pure
    E --> S
    A --> E
    CLI --> pure
    CLI -->|HTTP unix socket| A
    CLI -->|spawn, caller env| O
```

`pernix-cli` gains a normal dependency on `pernix-rules` (workspace crate, no external crate).

### Coord state machine (`pernix_rules::dag`)

```mermaid
stateDiagram-v2
    [*] --> AwaitingImpl: materialize create
    AwaitingImpl --> Approved: impl-done, Verify none
    AwaitingImpl --> Verifying: impl-done (verify task minted)
    Verifying --> Verifying: impl-done new sha (new round)
    Verifying --> Approved: verify-done approve
    Verifying --> AwaitingImpl: verify-done reject, rework < 2 + grants (rework minted)
    Verifying --> Escalated: verify-done reject, rework = 2 + grants
    Escalated --> Verifying: override (grant+1); then reject resend mints rework
    Approved --> Approved: impl-done new sha (round kept, old parity)
```

`removed` is orthogonal: set by materialize, cleared on reintroduce. A removed coord refuses every event.

## Components and Interfaces

### C1 Tasks parser — `crates/pernix-rules/src/tasks.rs` (new)
- **Purpose:** R1. Line-based, borrowed from input (no copy of body text).
- **Interfaces:**
  - `pub fn parse(src: &str) -> Parsed<'_>`. Strips one BOM, treats CRLF as LF, skips frontmatter (`---` … `---` at line 1).
  - `pub fn parse_bytes(b: &[u8]) -> Result<Parsed<'_>, Issue>`: invalid UTF-8 gives one `Issue` with the byte offset (R1.5).
  - `Parsed<'a> { tasks: Vec<Task<'a>>, issues: Vec<Issue> }`. `Task<'a> { coord: &'a str, title: &'a str, ticked: bool, line: u32, deps: Vec<&'a str>, files: Vec<&'a str>, agent: Option<&'a str>, verify: Option<&'a str>, isolation: Option<&'a str>, lines: Vec<Line<'a>> }`. `Line` = `Field(name, value)` or `Body(raw)`, in document order, so the task block re-renders verbatim (R1.6, R6.1).
- **Rules:** a top-level `- [` line is a task. Markers `[ ]`, `[x]`, `[X]` are accepted (R1.3); others are a parse error. Coord = first token minus one trailing `.`, `^[0-9]+(\.[0-9]+)*$`, ≤ 32 bytes. Indented `- Deps:|Files:|Agent:|Verify:|Isolation:` are fields (first wins, value trimmed). Other indented lines are body. `## ` or a non-indented line ends the task. Deps and Files split on `[\s,]+`; one trailing `.` is stripped from dep coords. All coord compares are string compares (R1.4).
- **Dependencies:** none. **Reuses:** grammar of `parse-tasks.sh`.

### C2 Validator — `crates/pernix-rules/src/tasks.rs`
- **Interfaces:** `pub fn validate(p: &Parsed<'_>, m: Option<&Matrix>) -> Check`. `Check { tasks: u32, depth: u32, issues: Vec<Issue> }`. `Issue { level: Level::{Error, Warn}, line: Option<u32>, coord: Option<Coord>, msg: Box<str> }`, with the old message texts.
- **Stages (R2.5):** (1) parse errors, no tasks, duplicates, self deps, empty `Verify:`, bad `Isolation:`, unknown deps, then stop on error; (2) cycles (DFS, one coord named), then stop on error; (3) shared `Files` without a dep path (reachability memo); (4) agent hints (R2.6, RG3) per `Matrix.source`: `Orca` → errors with listed values; `Stale` / `AgentsOnly` → agent checked, model and effort warn; `Unavailable` or `None` → syntax only plus one warning. `any` at `Unavailable` is an error carrying `Matrix.reason` (RG3); with `None` (offline) it is a warning. (5) depth > 10 warns.
- `pub fn pick(hint: Option<&str>, m: &Matrix) -> Result<Pick, Issue>`: `any` / absent → default agent (`is_default`, else first) and its default model, effort `None`.

### C3 Render — `crates/pernix-rules/src/render.rs` (new)
- **Interfaces** (all `fn(…, out: &mut String)`, deterministic, R6.6):
  - `impl_spec(t, &Ctx)`, `verify_spec(t, &Ctx, sha, note) -> Result<(), VerifyNone>`, `rework_spec(t, &Ctx, n, requests)`, `phase_spec(Phase, spec_dir, goal, standards)`.
  - `Ctx { item: ItemId, title, requirements: Option<AttachmentId>, design: Option<AttachmentId>, standards: Option<&str> }`.
  - `task_block(t, out)`: the task line as `- [ ] <coord> <title>`, then `lines` verbatim.
- **Texts:** `render-task-spec.sh` at claude-marketplace `b4650fd`, with DV1 and DV8 applied:
  - "Spec: $spec_rel ({requirements,design}.md …)" → `Spec: Pernix item <id> (<title>). Docs: pernix item download <id> <at> (Requirements), <at> (Design).`
  - "No $spec_rel doc edits" → `No Spec doc edits.`
  - dag phase: "Grammar template: <path>" and "Agent matrix … agent-matrix.sh list" → the grammar inline (fields, `Agent: any | <agent>[:<model-id>[:<effort>]]`, valid values from `pernix agents`), and "MUST pass before pending-review flip: pernix spec validate <spec-dir>/tasks.md".
  - All phases add `Never run pernix doc commands: the coordinator uploads and submits.`
  - Standards: `\nSTANDARDS (human feedback — binding):\n` + the file (R6.5).
- Golden files: `crates/pernix-rules/tests/fixtures/render/{impl,verify,verify-custom,rework,phase-requirements,phase-design,phase-dag,phase-closeout}.txt`.

### C4 DAG core — `crates/pernix-rules/src/dag.rs` (new)
- **Interfaces:**
  - `spec_hash(spec: &str, dep_tasks: &[TaskId]) -> u64` (D9).
  - `topo(p: &Parsed) -> Vec<usize>`: Kahn, ties in document order.
  - `decide(prev: Option<&DagCoord>, hash: u64, status: Option<&str>) -> Decision` = `Unchanged | Create | Reintroduce | Replace | WarnCompleted | WarnDispatched`. `decide_orphan(status) -> Orphan` = `Block | KeptCompleted | WarnDispatched`. Status `completed` and `dispatched` keep and warn. Any other known status (`pending`, `ready`, `blocked`) replaces. An unknown string or a missing status keeps and warns (RK4: never replace possibly live work).
  - `check(item, &DagCommand, by, ctx) -> Result<Plan, RuleError>` and `apply` arms, called from `pernix_rules::apply` for `CommandKind::Dag`.
  - `dag_complete(item) -> Result<(), PreFailure>` for T7.
  - `escalated_since(item) -> Option<Millis>` for flags.
- **Rules (checked in `check`):** Spec only (`SpecOnly{SpecDag}`); status In Progress (`WrongStage{SpecDag, status}`); role AS or FM for `SpecDag`, FM or H for `SpecDagOverride` (`ActorNotAllowed`); state rules → `RuleError::Dag(DagRefusal)` (section "Refusals").

### C5 Model — `crates/pernix-model/src/dag.rs` (new), `history.rs`, `error.rs`, `command.rs`, `flag.rs`, `wire.rs`, `item.rs`
- Types in "Data Models". `Item.dag: Option<Box<Dag>>` (8 B on items without a DAG).

### C6 Store — `crates/pernix-store/src/lines.rs`, `text.rs`
- `StateDto.dag: Option<DagDto>` (skip if none). `Op::Dag` line names in the `text.rs` op table. No new file, no new JSONL slot, no backfill (R4.2).

### C7 Engine — `crates/pernix-engine/src/dag.rs` (new), `core.rs`, `lease.rs`, `prompt.rs`, `kind.rs`
- `Core::dag_check(id, op, actor) -> Result<DagStep, CoreError>`, `dag_record(id, lease, key, rec, actor, render, out)`, `dag_abort(id, lease, reason)`, `dag_spec(id, coord, verify: Option<(GitSha, Option<Box<str>>)>) -> Result<String, CoreError>`, `standards(slot) -> Option<Box<str>>`.
- Check flow: load item; `pernix_rules::dag::check` (actor, status, type); the start lease gate (refuse `RestartPending` while the start lease is live); the DAG lease gate (`Busy`); for materialize, read the approved Tasks attachment bytes, require `hash == approval.hash` (`DocHashMismatch{Tasks}`), parse, validate with the core matrix (errors → `Dag(TasksInvalid)`), render all specs; take the DAG lease and stamp the pending op on it.
- Submit gate: in `apply`, before rules, for `SubmitDoc{Tasks}` / `ApproveDoc{Tasks}`: read the current Tasks attachment, parse, validate with `m = None`, and refuse on any `Error` issue (warnings pass) with `Dag(TasksInvalid)` (RG6).
- `prompt.rs`: `start_prompt(item, standards: Option<&str>)`. Spec → coordinator text (below). One-Off → the old text unchanged, then standards (R7.2, R7.3).
- `kind.rs`: `Op::Dag(_) => EventKind::Dag`, plus summaries (section "Events").

Coordinator start prompt (R7.1). No `worker-start` literal (strict tripwire):

```
You are the coordinator (assignee) of Pernix Spec item {id}: {title}
Read it:   pernix item show {id}
Watch it:  pernix watch
Prefix every pernix call with: PERNIX_AGENT={agent} PERNIX_MODEL={model}
Role: coordinate. Start architects and workers through Orca orchestration, review their work, attach and submit the docs they write (pernix doc upload, pernix doc submit). Never write Requirements, Design or Tasks yourself.
Architect brief:  pernix spec render --phase requirements|design|dag|closeout --spec-dir <dir> [--goal <text>]
Plan check:       pernix spec validate <tasks.md>
Tasks approved:   pernix spec materialize {id}
Worker reported:  pernix worker dispose <dispatch>, then pernix spec event {id} impl-done|verify-done ...
Progress:         pernix spec status {id}
Leaked terminals: pernix worker sweep
Record progress through pernix commands, never by editing .pernix/.
```

### C8 API — `crates/pernix-api/src/dag.rs` (new), `routes.rs`, `errors.rs`
- `POST /api/items/{id}/dag`: CLI listener only (`only(&c, Listener::Cli)`), verified agent caller (`NotVerified` otherwise, as start). Body `DagRequest`. Response `DagStep` (check), `Applied` (record), 204 (abort).
- `GET /api/items/{id}/dag/spec?coord=<c>[&sha=<sha>[&note=<line>]]`: CLI listener only; `text/plain` spec.
- `errors.rs`: `RuleError::Dag(_)` → 409, except `TasksInvalid` → 422.
- Wire types for these routes live in `pernix-model/src/wire.rs` without the `ts` export (as `StartPlan`).

### C9 CLI `spec` — `crates/pernix-cli/src/spec.rs` (new), `cli.rs`, `out.rs`, `exit.rs`, `build.rs`
- `pernix spec validate <file> [--json]`: read the file (≤ 5 MiB attachment cap), `GET /api/agents` (on transport failure, `m = None` and the offline warning), validate, print, exit. No write, no Orca (R3.4).
- `pernix spec materialize <id> [--dry-run]`: check, then for each plan coord in topo order (statuses from one `task-list` when any coord has a previous task, else none): `decide`, then `task_update_blocked` / `task_create`; then record. SIGINT, SIGTERM or an Orca failure stops the loop after the current call; the record carries what succeeded (`interrupted` / `failed`). Output: one line per action (`create 2.1 -> task_…`, `replace …`, `WARN: …`), then the old summary line `materialize: N created, N replaced, N orphaned, N unchanged, N warning(s).`
- `pernix spec event <id> impl-done --coord <c> --sha <sha> [--note <line>]`, `… verify-done --coord <c> --verdict approve|reject [--requests-file <f>]` (≤ 16 KiB; larger → `too-large`, exit 17), `… override --coord <c> --reason <text>` (posts `CommandKind::Dag(Override)` to `/commands`; output adds `next: pernix spec event <id> verify-done --coord <c> --verdict reject --requests-file <file>`).
- `pernix spec render <id> <coord> [--verify --sha <sha>] [--note <line>]` (GET spec route) and `pernix spec render --phase <p> --spec-dir <dir> [--goal <text>]` (local, D10).
- `pernix spec status <id> [--json]`: `GET /api/items/{id}`, prints rows from `ItemView.dag` (R9.1). `--json` prints the `DagView` (R9.2).
- Dispatch hints after a mint (D8, R8.4): verify `orca orchestration worker-start --task <t> --worktree current --agent <a>[ --model <m>[ --effort <e>]] --json`; rework the same with the coord pick, or `--worktree new-child --name spec-<c>-rework<n>` when `Isolation: worktree`.
- `item move` refusal (RG2): when the primary failure is `dag-incomplete`, `out::refusal` reads `GET /api/items/{id}` and prints `rule: <id> cannot move to Code Review: DAG tasks not approved: <c1>, <c2> (<open> of <total>); see pernix spec status <id>`. With no DAG: `rule: <id> cannot move to Code Review: no DAG yet; run pernix spec materialize <id>`. Then the usual `  failed:` lines. Exit 10.

### C10 CLI Orca calls — `crates/pernix-cli/src/orca_write.rs` (extended), `orca_worker.rs` (new)
- `orca_write.rs` (+): `task_create(exe, spec_file, deps: &[TaskId]) -> Result<TaskId, OrcaCallError>` runs `orchestration task-create --spec-file <f> [--deps <json>] --json`. The id ladder is the old one: `.result.taskId // .result.task.id // .task.id // .result.id // .id`, parsed as `TaskId`. `ok: false`, a non-zero exit or no id → `Failed`. `task_update_blocked(exe, task)` runs `orchestration task-update --id <t> --status blocked --json`. `task_list(exe) -> Result<HashMap<TaskId, Box<str>>, …>` runs `orchestration task-list --json` and collects every object with `id` and `status`, as the old jq.
- `orca_worker.rs` (new): `worker_show`, `worker_list` (paged, `--full` with concise fallback), `worker_release`, `terminal_list`, `terminal_close`, `worktree_rm`. Same field ladders as `dispose-worker.sh` `b4650fd`.
- Every call: `spawn::run_inherit`, stdin null, `ORCA_CALL_KILL = 30 s`, stdout ≤ 16 MiB, Orca text scrubbed and clipped before print (R13.4).

### C11 CLI `worker` — `crates/pernix-cli/src/worker.rs` (new)
- Port of `dispose-worker.sh` `b4650fd`: modes `dispose <dispatch> [--wait-settle <s>] [--dry-run]`, `sweep [--run <id>] [--worktrees] [--dry-run]`, `rm-worktree <dispatch> [--abandoned] [--dry-run]`.
- Kept: settled set `completed|failed|circuit_broken|succeeded|abandoned`; ground truth = `terminal list` (`connected || writable`, else listed = live); `worker-list` paging; release before close; close re-checks liveness 5 × 1 s; the worst-exit rule; output lines (`closed`, `REFUSED: …`, `STILL ALIVE …`, `archive: … read: orca orchestration worker-read --dispatch <d>`, worktree reminder `orca worktree rm --worktree "id:<wt>"`); the occupancy check only for `created*` worktrees; own terminal = `ORCA_TERMINAL_HANDLE`; option conflicts exit 2.
- rm-worktree: git via `spawn::run(Prog::Git, …)` from the cwd checkout: merged check `merge-base --is-ancestor`; uncommitted edits → `add -A` + `diff --cached --binary HEAD` archived first; under `--abandoned`, unmerged commits → `format-patch` archived; then `orca worktree rm` (`--force` when dirty) and `git branch -D`. If `refs/remotes/<remote>/<branch>` exists, print `remote branch kept: git push <remote> --delete <branch>` (RG5). Archives: `<data dir>/archives/<dispatch>/` (D11), owner-only.
- No daemon call, no item change (R12.7).

### C12 Fake orca — `crates/pernix-orca/src/bin/fake-orca.rs`
- New cfg line `seq <argv>\t<fixture1>,<fixture2>,…\t<code>`: the n-th matching call prints the n-th fixture (counter file `fake-orca.seq`, one line per key). The last fixture repeats.
- Every `--spec-file <p>` is also copied to `fake-orca.spec.<n>` (n = call number), so tests read each rendered spec.
- New fixtures dir `crates/pernix-orca/tests/fixtures/dag/`: `task-create-{1,2,3}.json`, `task-create-failed.json`, `task-list.json` (statuses `pending`, `ready`, `dispatched`, `completed`), `task-update.json`, `worker-show-{settled,dispatched,created-worktree}.json`, `worker-list.json`, `worker-release.json`, `terminal-list-{live,closed}.json`, `terminal-close.json`, `worktree-rm.json`. All synthetic (`task_0000000001`, `ctx_000000000001`, `term_00000000-…`, `/scratch/…`), covered by the existing leak scan (R14.3).

## Data Models

```rust
// pernix-model/src/dag.rs
pub type Coord = InlineStr<32>;                    // ^[0-9]+(\.[0-9]+)*$, string compare
pub struct Dag {
    pub from: AttachmentId,                        // Tasks version materialized from (R6.6 pin)
    pub hash: ContentHash,                         // its approval hash
    pub at: Millis,
    pub coords: Vec<DagCoord>,                     // document order of the last materialize; removed kept
}
pub struct DagCoord {
    pub coord: Coord,
    pub title: Box<str>,
    pub task: TaskId,
    pub replaced: Box<[TaskId]>,
    pub pick: Pick,
    pub verify: VerifyMode,                        // Standard | None | Custom(Box<str>)
    pub isolation: bool,                           // Isolation: worktree
    pub spec_hash: u64,
    pub removed: bool,
    pub rounds: Vec<Round>,
    pub rework: u8,
    pub rework_task: Option<TaskId>,
    pub approved: bool,
    pub escalated: Option<Millis>,
    pub grants: u8,                                // overrides; cap = 2 + grants
}
pub struct Pick { pub agent: AgentName, pub model: Option<ModelName>, pub effort: Option<Effort> }
pub struct Round { pub sha: GitSha, pub verify_task: Option<TaskId>, pub verdict: Option<DagVerdict>, pub at: Millis }
pub enum DagVerdict { Approve, Reject }

// history.rs: Op::Dag(Box<DagChange>)
pub enum DagChange {
    Materialized { from: AttachmentId, created: u16, replaced: u16, orphaned: u16, unchanged: u16, warned: u16 },
    Round { coord: Coord, round: u16, sha: GitSha, verify_task: Option<TaskId> },  // None = Verify none, approved
    Verdict { coord: Coord, round: u16, verdict: DagVerdict, requests: Option<Box<str>> },
    Rework { coord: Coord, n: u8, task: TaskId },
    Escalated { coord: Coord, rejects: u8 },
    Override { coord: Coord, reason: Box<str> },
}

// command.rs: CommandKind::Dag(Box<DagCommand>)
pub enum DagCommand {
    Materialize(Box<MaterializeResult>),           // record phase only (lease-gated)
    Round { coord: Coord, sha: GitSha, verify_task: Option<TaskId> },
    Verdict { coord: Coord, verdict: DagVerdict, requests: Option<Box<str>>, rework_task: Option<TaskId> },
    Override { coord: Coord, reason: Box<str> },
}

// error.rs
RuleError::Dag(Box<DagRefusal>);  Action::SpecDag;  Action::SpecDagOverride;
Pre::DagComplete;  PreFailure::DagIncomplete { open: u16, total: u16 };
// flag.rs
FlagReason::DagCap;               // waiting: foreman while any coord escalated; raised_at = earliest
// wire.rs
EventKind::Dag;
```

### Wire views (TS-exported, additive; `ItemView.dag?`)

```ts
DagView      { from: AttachmentId, at: Millis, approved: number, total: number, coords: DagCoordView[] }  // total excludes removed
DagCoordView { coord: string, title: string, state: DagState, round: number, verdict: DagVerdict | null,
               rework: number, task: TaskId, reworkTask: TaskId | null, removed: boolean, escalatedAt: Millis | null }
DagState     = "awaiting-impl" | "verifying" | "approved" | "escalated"
DagVerdict   = "approve" | "reject"
TasksCheck   { tasks: number, depth: number, issues: TaskIssue[] }          // spec validate --json (R3.2)
TaskIssue    { level: "error" | "warn", line: number | null, coord: string | null, message: string }
DagChange, DagRefusal                                                        // via Op / RuleError
```

New generated files: about 9 (`DagView`, `DagCoordView`, `DagState`, `DagVerdict`, `DagChange`, `DagRefusal`, `TasksCheck`, `TaskIssue`, `Coord` if aliased). They are split over two commits of 8 or fewer (standards).

### Route bodies (not TS-exported)

```rust
pub struct DagRequest { pub phase: DagPhase }
pub enum DagPhase {
    Check { op: DagOp },
    Record { lease: Box<str>, key: IdemKey, rec: DagRecord },
    Abort { lease: Box<str>, reason: Box<str> },
}
pub enum DagOp {
    Materialize { dry_run: bool },
    ImplDone { coord: Coord, sha: GitSha, note: Option<Box<str>> },
    VerifyDone { coord: Coord, verdict: DagVerdict, requests: Option<Box<str>> },
}
pub enum DagStep {
    Done { applied: Applied, outcome: DagOutcome },   // committed in check, or replay
    Plan(MaterializePlan),                            // lease None when dry_run
    Mint { lease: Box<str>, kind: MintKind, coord: Coord, round: u16, spec: Box<str>,
           pick: Pick, isolation: bool },
}
pub enum DagOutcome { Approved, ReplayVerify { task: TaskId }, ReplayVerdict { verdict: DagVerdict }, Escalated { rejects: u8 } }
pub struct MaterializePlan { pub lease: Option<Box<str>>, pub from: AttachmentId,
    pub coords: Vec<PlanCoord>, pub orphans: Vec<(Coord, TaskId)>, pub lease_until: Option<Millis> }
pub struct PlanCoord { pub coord: Coord, pub title: Box<str>, pub spec: Box<str>, pub deps: Box<[Coord]>,
    pub pick: Pick, pub verify: VerifyMode, pub isolation: bool, pub prev: Option<Prev> }
pub struct Prev { pub task: TaskId, pub spec_hash: u64, pub removed: bool }
pub enum DagRecord {
    Materialize { results: Vec<CoordResult>, orphans: Vec<OrphanResult>, failed: Option<(Coord, Box<str>)>, interrupted: bool },
    Mint { task: TaskId },
}
pub struct CoordResult { pub coord: Coord, pub action: Decision, pub task: Option<TaskId>, pub deps: Box<[TaskId]>, pub blocked: Option<TaskId> }
```

The plan is at most 1 MiB (`JSON_MAX`). A plan over it refuses with `too-large` naming the coord count (about 300 tasks of 3 KiB).

### `state.json` key

```json
"dag": {"from":"at_…","hash":"…","at":"2026-…Z","coords":[{"coord":"2.1","title":"…","task":"task_…","replaced":[],
  "agent":"claude","model":"…","effort":"high","verify":"standard","isolation":false,"specHash":"0123456789abcdef",
  "removed":false,"rounds":[{"sha":"…","verifyTask":"task_…","verdict":"reject","at":"…"}],"rework":1,
  "reworkTask":"task_…","approved":false,"escalated":null,"grants":0}]}
```

Optional fields are skipped when none, false or empty, so older keys stay byte-identical (R4.2). `deny_unknown_fields` means an older build fails to decode a newer item (forward skew, same class as assignee-start L4).

## Leases

- **Two maps, one type.** `Leases` gains `dur: Duration` per take: `take(id, holder, token, now, dur) -> Result<(), Held { until }>`. The caller maps `Held` to its refusal. `Core.leases` (start, unchanged: `START_LEASE` 180 s, refusal `AssignmentOpen`) and `Core.dag_leases` (new, refusal `Dag(Busy{until})`).
- **Durations.** `ORCA_CALL_KILL = 30 s` per Orca child. Event mint lease `DAG_MINT_LEASE` = 1 call + 30 s margin = 60 s. Materialize lease = (1 + 2 × plan coords + orphans) × 30 s + 30 s. That is the worst case of one `task-list` plus one block and one create per coord. It is stamped as `lease_until` and printed in `Busy` refusals. Expiry is lazy, as the start lease.
- **Release.** On record (commit or refusal, like `command_leased`), on abort, or on expiry. A daemon restart drops every lease (memory only).
- **Gate.** Every DAG mutation (check commits, records, override) passes `dag_gate`: refused `Busy` when another caller holds the item's DAG lease. A record passes only with its own live lease, or with no live lease when its idempotency key is already applied (transport retry after commit replays, R5.10). Otherwise `LeaseLost`.
- **Relation to the start lease.**
  - The DAG lease never counts toward the in-progress limit (`lease_only` reads `Core.leases` only) and never blocks a start or restart.
  - A live start lease on the item (a restart in flight on an In Progress item) refuses every DAG check with `Dag(RestartPending)`.
  - A restart that commits while a DAG lease is held does not clear it. The old C's record is then refused (`ActorNotAllowed`, role no longer AS) and prints its created tasks with exit 33 (limit LS3).
- **L19 analog.** Orca may create a task after the 30 s kill. The CLI then reports that coord `outcome unknown`, records the rest without it, prints `check: orca orchestration task-list --json; block a stray task with orca orchestration task-update --id <t> --status blocked`, and exits 32. A rerun creates the coord again, so a stray Orca task may exist (limit LS2, manual case MT-DAG-4).
- **L1 analog.** A daemon restart between check and record drops the DAG lease, so a second caller may plan the same coords. The first record then finds its lease gone (`LeaseLost`) and prints its tasks (exit 33). A duplicate Orca task is possible (LS1).

## Refusals and exit codes

### New refusal variants (`RuleError::Dag(DagRefusal)`, exit 10 unless noted)

| Variant | When | CLI text |
|---|---|---|
| `Busy { until }` | another caller holds the item's DAG lease | `rule: DAG of <id> busy: another pernix spec command holds it (retry after it finishes or after <UTC>)` |
| `RestartPending` | start lease live on the item | `rule: <id> restart in progress; rerun after it records` |
| `NotMaterialized` | event, override, render or status before materialize | `rule: <id> has no DAG yet; run pernix spec materialize <id>` |
| `UnknownCoord { coord }` | coord not in the DAG | `rule: <id> has no coord <c>` |
| `CoordRemoved { coord }` | coord removed by a Tasks revision | `rule: coord <c> of <id> was removed from Tasks` |
| `CoordEscalated { coord }` | event on an escalated coord | `rule: coord <c> of <id> is escalated; the foreman decides: pernix spec event <id> override --coord <c> --reason "<text>"` |
| `NotEscalated { coord }` | override on a coord not escalated | `rule: coord <c> of <id> is not escalated` |
| `NoRound { coord }` | verify-done before impl-done | `rule: coord <c> of <id> has no verify round; run impl-done first` |
| `RequestsMissing` | reject without requests, or empty requests | `rule: a reject needs the verifier's change requests (--requests-file)` |
| `VerifyNone { coord }` | `render --verify` on `Verify: none` | `rule: coord <c> of <id> has Verify: none; nothing to verify` |
| `TasksInvalid { errors: u16, first: Box<[TaskIssue]> }` | materialize, submit or approve of an invalid plan (first 20 issues) | `rule: Tasks of <id> is not a valid DAG (<n> errors)` + `  ERROR: …` lines |
| `LeaseLost` | record without its live lease | record phase only, see exit 33 |
| `PlanChanged` | approved Tasks changed between check and record | record phase only, see exit 33 |

Reused variants: `SpecOnly{action: SpecDag}`, `WrongStage{action: SpecDag, status}` (`rule: pernix spec needs <id> In Progress (now <status>)`), `ActorNotAllowed{role, action: SpecDag | SpecDagOverride}` (`rule: only the assignee or the foreman runs pernix spec on <id>` / `rule: only the foreman or you may override`), `DocNotApproved{doc: Tasks}`, `DocHashMismatch{doc: Tasks}`, `Preconditions` with `DagIncomplete` (T7, C9 text). `bad-request` field `plan` (exit 15). `too-large` (exit 17).

### Exit codes (`crates/pernix-cli/src/exit.rs`, new `Spec` and `Worker` enums)

| Command | 0 | Codes |
|---|---|---|
| `spec validate` | valid (warnings allowed) | 30 invalid · 2 usage · 5 file unreadable |
| `spec materialize` | all recorded, no warning | 31 warnings remain (drift needs a decision; dry-run with warnings too) · 32 Orca call failed or timed out, or interrupted (successes recorded) · 33 Orca tasks created, not recorded (task ids printed) · 10-18 daemon refusal at check · 3 daemon unreachable · 5 `orca` not found |
| `spec event impl-done` / `verify-done` | committed or replay | 34 escalated (third reject) · 32 · 33 · 10-18 · 3 · 5 |
| `spec event override` | committed | 10-18 · 3 |
| `spec status` | all non-removed coords approved | 35 work remains (incl. not materialized) · 3 · 16 |
| `spec render` | printed | 10 (`VerifyNone`, `NotMaterialized`, `UnknownCoord`) · 16 · 3 |
| `worker dispose` / `sweep` / `rm-worktree` | done or nothing to do | 2 usage or environment (incl. `orca` not found) · 3 own terminal · 4 live dispatch · 5 still alive after close · 6 created worktree occupied · 7 branch not merged (worktree kept); worst code wins (R12.8) |
| `item move` (T7) | — | 10 with RG2 text |

Codes 30-35 are unused today (1-6, 10-18, 20-22, 75 in use). Worker codes 3-7 keep the old script meanings (R12.8). Worker commands never call the daemon, so 3-6 cannot collide with `Unreachable`, `Protocol`, `Local` or `Replaced` there. Every code is listed in each command's `--help`.

## Events

| `DagChange` | Summary (watch line after `by=<actor> `) |
|---|---|
| `Materialized` | `DAG materialized: <c> created, <r> replaced, <o> orphaned, <u> unchanged, <w> warning(s)` |
| `Round` (task) | `<coord> impl done at <sha7>: verify round <n> minted` |
| `Round` (none) | `<coord> impl done at <sha7>: approved (Verify none)` |
| `Verdict` | `<coord> round <n> approve` / `<coord> round <n> reject` |
| `Rework` | `<coord> rework <n> minted` |
| `Escalated` | `<coord> escalated after <n> rejects \| decide: pernix spec event <item> override --coord <coord> --reason "<text>"` |
| `Override` | `<coord> override: one more round (<reason>)` |

Only `crates/pernix-cli/src/line.rs` changes (the `decide:` suffix, like `run:` for start requests). `pernix-api/src/watch.rs` and `pernix-cli/src/watch.rs` are untouched (R10.3, RL3).

## No Orca write from pernixd (proof)

1. **Dependency graph.** `pernix-daemon/tests/nospawn.rs::daemon_dependency_graph_excludes_writer` (existing) walks the normal-dependency closure of daemon, api and engine and fails if it reaches `pernix-cli`. Every Orca write of this spec (`task-create`, `task-update`, `worker-release`, `terminal close`, `worktree rm`) and the `worker-start` writer live in `pernix-cli` (`orca_write.rs`, `orca_worker.rs`), so `pernixd` cannot link them.
2. **Source names.** New `pernix-daemon/tests/nospawn.rs::daemon_sources_never_name_orca_writes`. It fails if any closure source names `orca_write`, `orca_worker`, `task_create(`, `task_update_blocked(`, `worker_release(`, `terminal_close(` or `worktree_rm(`. Engine, api and daemon sources also fail on the strings `task-create`, `task-update`, `worker-release`, `terminal close` and `worktree rm`. `daemon_sources_never_name_worker_start` (existing) stays green unchanged, so the coordinator prompt (C7) and the dispatch hints (D8) never name `worker-start` in engine sources.
3. **No spawn.** `engine_and_api_spawn_nothing` (existing) fails on any process spawn in engine or api. The daemon reads `standards.md` and attachment bytes with `std::fs` only.
4. **Orca reader.** `pernix-orca` (in the closure) spawns `orca` only for allowlisted read methods: `pernix-orca/tests/allowlist.rs::scripted_session_uses_only_table_methods_and_argv` (existing). No write verb is added to `pernix-orca/src`, and the source-name test covers it.
5. **Spawn tripwire.** `crates/pernix-svc/tests/tripwire.rs` unchanged.

## Web compile-only arms (RG1; listed again in closeout)

| File | Switch | New arm |
|---|---|---|
| `web/src/text/history.ts` | `opText` object chain | `if ("dag" in op) return "DAG updated";` |
| `web/src/text/rules.ts` | `actionText` | `case "spec-dag": return "run the spec DAG";` · `case "spec-dag-override": return "override a DAG cap";` |
| `web/src/text/rules.ts` | `ruleText` object chain | `if ("dag" in e) return fallback;` |
| `web/src/text/rules.ts` | `preFailureText` | `dag-incomplete`: `"Every DAG task approved"` |
| `web/src/text/pre.ts` | `preText` | `case "dag-complete": return "Every DAG task approved";` |
| `web/src/text/flags.ts` | `flagReasonText` string switch | `case "dag-cap": return "A DAG task hit its rework cap.";` |
| `web/src/item/Header.tsx` | `humanActions` string switch | `case "dag-cap":` in the no-action list. **Not granted, DQ1.** |

W4 owns the real texts. `EventKind`, `CommandKind`, `DagChange`, `DagRefusal` and `DagState` need no arm.

## Error Handling

### Error Scenarios
1. **Orca `task-create` fails or times out mid-materialize.**
   - **Handling:** stop the loop. Record what succeeded (`failed: (coord, error)`). Release the lease.
   - **User Impact:** `failed at <coord>: <scrubbed Orca error>`, the summary line, exit 32. A rerun creates only the rest.
2. **Record refused or daemon unreachable after creates.**
   - **Handling:** retry with the same key (existing CLI rule). Then print every `coord -> task` created.
   - **User Impact:** `Orca tasks created, not recorded: …` plus `block or reuse them; rerun pernix spec materialize <id>`, exit 33.
3. **SIGINT or SIGTERM during materialize.**
   - **Handling:** finish the running Orca call, then record with `interrupted: true`.
   - **User Impact:** exit 32. SIGKILL loses the record (LS4).
4. **Drift on completed or dispatched work.**
   - **Handling:** keep the coord and warn (old texts). Record everything else.
   - **User Impact:** exit 31.
5. **Approved Tasks changed between check and record.**
   - **Handling:** `PlanChanged`.
   - **User Impact:** exit 33 with the created tasks.
6. **Tasks attachment fails the plan check at submit or approve.**
   - **Handling:** `TasksInvalid` with the first 20 issues.
   - **User Impact:** `rule: …` plus `ERROR:` lines. Nothing changes.
7. **Matrix unavailable.**
   - **Handling:** `any` → `TasksInvalid` issue `agent any needs the agent matrix: <reason>`. Explicit agents are syntax-checked only, with a warning.
8. **Unknown Orca task status.**
   - **Handling:** keep and warn (RK4).

## Testing Strategy

### Unit Testing
- `pernix-rules/tests/`:
  - `tasks_parse.rs` (R1.1-R1.5, R1.7: every `docs/specs/*/tasks.md` of this repo).
  - `tasks_props.rs` (R1.6: proptest, inputs up to 64 KiB in the property run, the 5 MiB cap in one fixed case).
  - `tasks_validate.rs` (R2.1-R2.7). R2.7 bound per RG9: median of 5 parse + validate runs of a generated 200-task plan < 100 ms in the test profile (the 5 ms target is checked once in a release build at closeout and recorded).
  - `tasks_render.rs` (R5.6, R6.1-R6.4, R6.6; golden files).
  - `dag.rs` (decide table, coord machine, cap + grants, T7, flag).
  - `docs.rs::invalid_tasks_refused_at_submit` (R3.5).
  - `preconditions.rs::t7_spec_needs_dag_complete` (R9.4).
- CLI unit tests in `spec.rs`, `worker.rs` and `orca_write.rs` for argv, id ladder, status map and scrub.

### Integration Testing
- `pernix-engine/tests/dag.rs`: R4.3, R4.4, R5.1, R5.11, R8.1, R8.3, R8.5, R8.7, R8.8, R11.1, R11.2. Lease: busy, restart pending, expiry, record replay without lease.
- `pernix-engine/tests/prompt.rs`: R7.1, R7.2.
- `pernix-engine/tests/watch.rs`: R10.1, R10.2 (extended).
- `pernix-store/tests/dag.rs` (R4.1, R4.5: two-machine LWW, loser in `Lww` history) and `compat.rs::dag_keys_absent_and_round_trip` (R4.2).
- CLI tests use the fake orca via `PERNIX_TEST_ORCA` and the daemon harness (`crates/pernix-cli/tests/common`), scratch HOME and data dirs, scratch git repos and bare remotes:
  - `spec_validate.rs` (R3.1-R3.4)
  - `spec_materialize.rs` (R5.2-R5.5, R5.7-R5.10, R13.1, R13.3, R13.4)
  - `spec_event.rs` (R8.2, R8.4, R8.6)
  - `spec_status.rs` (R9.1-R9.3)
  - `spec_render.rs` (R6.5, R6.7)
  - `item_start.rs::start_prompt_folds_standards` (R7.3)
  - `worker_dispose.rs` (R12.1-R12.8)
- Tripwires: `nospawn.rs::daemon_sources_never_name_orca_writes` (R13.2); `orca_tripwire.rs` existing tests extended to `spec materialize` and `worker dispose` (R14.1, R14.2).

### End-to-End Testing
- No web e2e change. CI `web` job green with the compile-only arms (R15.3).
- Manual cases, human only, never run by an agent (R14.5). Commands only; Pernix data in a scratch Orca repo the human picks:
  - **MT-DAG-1:** `orca orchestration task-create --help` (read-only): `--spec-file` and `--deps` accepted, and the receipt id field. Then `pernix spec materialize <scratch item>` and `orca orchestration task-list --json`: tasks exist with deps.
  - **MT-DAG-2:** `orca orchestration task-list --json` on a run with a completed, a dispatched and a ready task: status strings match `completed`, `dispatched`, `ready` (RK4).
  - **MT-DAG-3:** `orca orchestration task-update --help`: `--id`, `--status blocked`.
  - **MT-DAG-4:** a timeout leaves no stray task. `orca orchestration task-list --json` after an interrupted materialize.
  - **MT-DISP-1:** `pernix worker dispose <dispatch of a finished worker>`: `closed` and `archive:` lines; then `orca terminal list --json` shows the handle not connected.

### Requirement to test (closeout confirms each name by grep)

| Req | Test |
|---|---|
| R1.1-R1.5, R1.7 | `pernix-rules/tests/tasks_parse.rs::{fields_body_and_order, coord_rules_and_line_numbers, ticked_boxes_accepted, coords_compare_as_strings, crlf_bom_utf8, repo_plans_parse}` |
| R1.6 | `pernix-rules/tests/tasks_props.rs::parse_never_panics_and_round_trips` |
| R2.1-R2.7 | `pernix-rules/tests/tasks_validate.rs::{structural_errors_all_listed, shared_file_needs_dep_path, deep_chain_warns, ok_summary, stages_stop_on_broken_graph, agent_hints_against_matrix, pure_and_fast}` |
| R3.1-R3.4 | `pernix-cli/tests/spec_validate.rs::{plain_output_and_exit, json_decodes, offline_still_validates, read_only}` |
| R3.5 | `pernix-rules/tests/docs.rs::invalid_tasks_refused_at_submit` + `pernix-engine/tests/dag.rs::submit_and_approve_check_tasks` |
| R4.1, R4.5 | `pernix-store/tests/dag.rs::{dag_state_round_trip, dag_lww_losers_in_history}` |
| R4.2 | `pernix-store/tests/compat.rs::dag_keys_absent_and_round_trip` |
| R4.3, R4.4 | `pernix-engine/tests/dag.rs::{every_change_has_history, item_view_carries_dag}` |
| R5.1, R5.11 | `pernix-engine/tests/dag.rs::{materialize_preconditions, materialize_history_counts}` |
| R5.2-R5.5, R5.7-R5.10 | `pernix-cli/tests/spec_materialize.rs::{concurrent_materialize_one_writer, new_coords_created_in_topo_order, unchanged_rerun_writes_nothing, drift_replace_orphan_reintroduce, warnings_exit_code, dry_run_writes_nothing, partial_failure_records_created, created_not_recorded_exit}` |
| R5.6 | `pernix-rules/tests/tasks_render.rs::ticks_do_not_drift` |
| R6.1-R6.4, R6.6 | `pernix-rules/tests/tasks_render.rs::{impl_spec_golden, verify_spec_golden, rework_spec_golden, phase_specs_golden, deterministic_and_pinned_version}` |
| R6.5, R6.7 | `pernix-cli/tests/spec_render.rs::{standards_folded, render_prints_only}` |
| R7.1, R7.2 | `pernix-engine/tests/prompt.rs::{spec_start_prompt_is_coordinator, one_off_prompt_unchanged}` |
| R7.3 | `pernix-cli/tests/item_start.rs::start_prompt_folds_standards` |
| R8.1, R8.3, R8.5, R8.7, R8.8 | `pernix-engine/tests/dag.rs::{impl_done_mints_verify_or_approves, verify_done_approve_reject_replay, third_reject_escalates, event_refusals, event_actor_and_status}` |
| R8.2, R8.4, R8.6 | `pernix-cli/tests/spec_event.rs::{impl_done_replay_noop, dispatch_command_printed, one_task_per_round_under_race}` |
| R9.1-R9.3 | `pernix-cli/tests/spec_status.rs::{table_and_exit, json_decodes, not_materialized}` |
| R9.4 | `pernix-rules/tests/preconditions.rs::t7_spec_needs_dag_complete` + `pernix-cli/tests/spec_status.rs::t7_refusal_names_coords` (RG2 text) |
| R10.1, R10.2 | `pernix-engine/tests/watch.rs::{dag_events_published_and_replayed, dag_lines_and_self_exclusion}` + `pernix-cli/src/line.rs` unit `dag_escalation_line` |
| R10.3 | review item: diff of `pernix-cli/src/watch.rs` and `pernix-api/src/watch.rs` empty |
| R11.1, R11.2 | `pernix-engine/tests/dag.rs::{override_grants_one_round, override_idempotent}` |
| R12.1-R12.8 | `pernix-cli/tests/worker_dispose.rs::{dispose_one_closes_terminal, refuses_own_and_live, created_worktree_occupancy, still_alive_exit, sweep_scoped, rm_worktree_archives_first, no_item_change, exit_codes_documented}` |
| R13.1, R13.3, R13.4 | `pernix-cli/tests/spec_materialize.rs::{child_env_inherited_and_timeout, orca_missing_changes_nothing, orca_text_scrubbed}` |
| R13.2 | `pernix-daemon/tests/nospawn.rs::daemon_sources_never_name_orca_writes` (+ existing `daemon_dependency_graph_excludes_writer`, `engine_and_api_spawn_nothing`) |
| R14.1, R14.2 | `pernix-cli/tests/orca_tripwire.rs::{injection_ignored_without_test_feature, test_env_resolves_no_orca}` (extended) |
| R14.3 | `pernix-orca/tests/fixtures.rs` (existing scan, `fixtures/dag/` included) |
| R14.4-R14.6, R15.6, R15.7, R16.1 | no test: harness or merge procedure, review or document check |
| R15.1-R15.3 | CI `gen-ts` and `web` jobs |
| R15.4 | `pernix-api/src/lib.rs::protocol_stays_2` |
| R15.5 | `pernix-cli/tests/parity.rs` (extended: `/dag`, `/dag/spec`; local `spec validate`, `spec render --phase`, `worker *`) |

`closeout.md` carries this table with each name confirmed by grep at the closeout head, plus the RG2 user-visible rule, the RG4 / DV6 design-note deviation, the web arms list, limits LS1-LS6 and CI evidence.

## Compatibility
- Wire additive: `ItemView.dag?`, new types, union members per RG1. `PROTOCOL` stays 2. Same-version CLI and embedded web decode everything. An old CLI meeting a new `Op` / `RuleError` member fails decode, which is the known forward skew (assignee-start L4); the release bootstrap upgrades both together.
- Store additive: optional `dag` key. Sealed main-era items check `Match`.
- `Pre::ALL` grows to 36 (`PreSet` is `u64`).

## Limits (planned, closeout keeps)
- **LS1.** A daemon restart between check and record drops the DAG lease. A duplicate plan is possible, and the late record exits 33 (L1 analog).
- **LS2.** Orca may create a task after the 30 s kill. A rerun can leave a stray Orca task, which the human or C blocks with the printed command (L19 analog, MT-DAG-4).
- **LS3.** A restart of C during a materialize orphans the old C's created tasks (record refused, exit 33 lists them).
- **LS4.** SIGKILL of the CLI during materialize loses the record of tasks already created.
- **LS5.** Orca task status names and the `task-create` receipt id field are unconfirmed (MT-DAG-1, MT-DAG-2). The id ladder and the keep-and-warn fallback bound the damage.
- **LS6.** Orca now closes finished worker terminals itself (`orca skills get orchestration`: "Finished workers close on their own"). Dispose mostly confirms and releases; kept for the archive receipt, leaked and kept-open terminals.

## Open questions

1. [ ] **DQ1 `FlagReason::DagCap` and `web/src/item/Header.tsx`.** `humanActions` switches `FlagReason` exhaustively (`Header.tsx:72`), so a new member fails `tsc` there too. RG1 grants only `history.ts`, `rules.ts`, `flags.ts`, `pre.ts`. Options: (O1) extend the grant by one arm in `Header.tsx` (`case "dag-cap":` in the no-action list); (O2) no new `FlagReason`: an escalation shows in history, the watch line and `pernix spec status` only, with no `waiting: foreman` flag (R8.5 "flag raised" unmet; requirements amendment). **Rec: O1.**
2. [ ] **DQ2 Watch line grammar (DD1).** R10.2 text `<id> dag <coord> <change> by=<actor>` vs the grammar every watch line has, `<id> <kind> <key>/<group> by=<actor> <summary>`. **Rec:** existing grammar, coord first in the summary; record-only amendment.
3. [ ] **DQ3 rm-worktree archive location (DD4).** (O1) `<pernix data dir>/archives/<dispatch>/`; (O2) old `<git top>/.claude/orca-spec/runs/<run>/worktrees/`. **Rec: O1** (outside every repo, survives worktree removal).
4. [ ] **DQ4 Rework after override (D7, DD2).** Override records a grant only (no Orca call, so H can grant from the UI later). C then resends `verify-done --verdict reject --requests-file <f>` for the escalating round to mint the rework. Alternative: override mints the rework itself (Orca call from the override caller, needs the requests stored in state, and H at a plain terminal may have no Orca run). **Rec:** as designed.

## Links

- Related specs: [assignee-start](../2026-11-26-assignee-start/design.md) (start flow, leases, writer placement, L1, L19), [model-rules](../2026-11-17-model-rules/design.md) (T7, flags), [store](../2026-11-17-store/design.md) (`state.json`, LWW), [watch](../2026-11-22-watch/design.md) (line grammar), [cli](../2026-11-22-cli/design.md) (exit codes, parity).
- Old scripts: claude-marketplace `src/spec-workflow-orca/skills/orca-spec-workflow/scripts/dag/` at `b4650fd`.
