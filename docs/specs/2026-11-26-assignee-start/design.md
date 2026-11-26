---
status: approved
createdAt: 2026-11-26T13:09:28Z
updatedAt: 2026-11-26T17:34:34Z
approvedAt: 2026-11-26T17:34:34Z
---

# Design: Assignee start (agent matrix, liveness join, start request, `pernix item start`)

**Spec ID:** 2026-11-26-assignee-start
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-26T13:00:47Z)

## Overview

Four parts, one PR, crates + regenerated `web/src/api` + granted compile-only web arms:

1. **Matrix** (`pernix-rules/src/matrix.rs`): const table, checks on create / edit / start / request; read by `GET /api/agents` + `pernix agents`.
2. **Start request** (rules + model + engine): `request-start`, `cancel-start-request` commands; pending request on the item; `waiting: foreman` flag; watch line naming `pernix item start <id>`.
3. **Start flow** (`pernix-cli` incl. its own writer + new CLI-only route `POST /api/items/{id}/start`): daemon checks, takes a start lease and plans, CLI spawns `orca orchestration worker-start`, daemon records the receipt. Daemon never spawns it.
4. **Liveness** (`pernix-engine/src/liveness.rs`): joins open assignments to Orca rows on Orca change, fills `Observations`, serves `liveness` on views. Nothing written to items.

Isolated provisional units (Q1, Q4, Q5) are tagged **PROVISIONAL Qn** wherever they appear; each lives in one small unit (table "Provisional units"). Q2, Q7, Q12 are ruled (revision 2, R-2).

## Rulings

Foreman, 2026-11-26 (verbatim quote in the task brief). Effect on this design:

| Q | Ruling | Effect |
|---|---|---|
| Q3 | Rec: const in `pernix-rules`, `GET /api/agents` + `pernix agents [--json]` | `matrix.rs` const `MATRIX`; route `On::Both`; CLI command `agents`; parity test covers it. |
| Q6 | O1: compile-only hand-written web change granted (history text + flag label arms only); PROTOCOL stays 2 | New `Op` members `start-requested`, `start-request-cancelled`; new `FlagReason` member `start-requested`; web arms in `web/src/text/history.ts`, `web/src/text/flags.ts` (2 switches), `web/src/item/Header.tsx`. Matrix, stage and request refusals reuse `RuleError::Preconditions` (`AgentSet` / `ModelSet`) and `ActorNotAllowed { action: Start }`: no new `RuleError`, `Action`, `Pre`, `PreFailure` member. `PROTOCOL = 2`. |
| Q8 | No throwaway start, no human probe. Receipt: `ok`, `result.dispatchId` (`ctx_…`), `result.taskId` (`task_…`), `result.state` (`ready`), `result.terminal` (`term_<uuid>`), `error` on failure. Strict shape check on those, tolerate unknown extra fields, synthetic fixtures, manual case. Placement as recommended + `--base-branch` with `new-child` | Writer parses exactly those fields (D3). Argv per D2 from `orca-help/worker-start.txt` (Orca 1.4.267). Fixtures `tests/fixtures/orca/worker-start/`. Manual case MT-START-1 in tasks.md. |
| Q9 | Rec: fixed template, P12 replaces | `pernix-engine/src/prompt.rs` `start_prompt()` (D6). |
| Q10 | Rec (O3): daemon fills agent/model from the open assignment record (authoritative); prompt also tells the worker to set the env | `Core::assignee_identity(handle)` in actor verification (C7); prompt line with `PERNIX_AGENT` / `PERNIX_MODEL`. |
| Q11 | Rec (O1): print receipt + exact record command, leave worker, distinct exit | Exit 21 + printed `pernix item start <id> --dispatch … --task … --handle …` (D8). |
| R-W | msg_ca56c6e6427b: writer in `pernix-cli` (or a crate only it depends on); tripwire asserts the dependency graph plus source scan | Writer = `pernix-cli/src/orca_write.rs`; `pernix-orca` gets no write code and no `write` feature; C12 walks manifests (requirements R8.1, R8.2 amended). |
| Q2 (R-2) | msg_9c97b43c985f, human: "Ideally I want no restrictions. Just claude opus or fable being recommended for orchestration roles"; foreman: no stage gate at all | Stage gate removed: `AgentEntry.stages`, `AgentEntryView.stages`, `stage_allowed` dropped, `P::AgentSet` checks membership only (D1). Display-only marker D13. |
| Q7 (R-2) | msg_9c97b43c985f: rec a2 + b1 confirmed | C3 restart, C5 `attention_events` no longer provisional. |
| Q12 (R-2) | msg_9c97b43c985f: names as proposed | C11 names final (`agents`, `item request-start`, `item cancel-start`, `item start --restart --cause`). Actors of request/cancel stay PROVISIONAL Q4/Q5. |
| R-L | msg_ca56c6e6427b: in-memory per-item start lease from check phase; released by record or CLI failure report; expires after kill bound + margin; second check refused, exit 10, no spawn; exit 21 only for spawned-but-record-failed | D12; C8 phases `check` / `record` / `abort`; refusal reuses `RuleError::AssignmentOpen` (requirements R5.3-R5.10). |

## Provisional units (pending human answers)

Foreman asks the human in a thread. Each answer changes only its unit (+ its tests). Tasks for these units wait for the relayed answer.

| Q | Provisional choice (rec) | Unit (only place it lives) |
|---|---|---|
| Q1 matrix content | O1: claude, codex, opencode, antigravity (D1). Investigation running (R-2): Orca may expose agent/model lists, so the matrix may become read-from-Orca or hybrid | `pernix-rules/src/matrix.rs` `const MATRIX` |
| Q4 who spawns | O1: foreman only | `pernix-rules/src/start.rs` `fn may_spawn(roles) -> bool` |
| Q5 request rules | (a) H requests, (b) H + FM cancel, (c) `waiting: foreman` | `pernix-rules/src/start.rs` `REQUEST_BY`, `CANCEL_BY`; `pernix-rules/src/flags.rs` `fn start_request_flag()` |

## Code Reuse Analysis

### Existing Components to Leverage
- **`CommandKind::Start` / `check_start` / `commit_start`** (`pernix-rules/src/transition.rs`): record phase builds a `Start` from the receipt; preconditions, capacity, duplicate dispatch, `AssignmentOpen` unchanged.
- **`table.rs` `evaluate` + T4/T5 rows**: start check (dry run) and request check evaluate the same row; `P::AgentSet` / `P::ModelSet` gain the matrix test.
- **`flags.rs`** liveness / dispatch / heartbeat arms (R13.5, `HEARTBEAT_GRACE`): already raise `waiting: human` and `attention` once `Observations` are filled.
- **`orca.rs` `Published` + `TermIndex`** (`verify.rs`): liveness index rebuilt with the same change gate (`TERMINALS | RUNS | WORKERS`, + `AGENTS`).
- **`Core::watch_orca`** call site (`pernix-api/src/watch.rs:256`): `Core::observe_orca` called beside it.
- **`verify_claim` / `TermIndex::is_foreman`**: caller role for `may_spawn`; caller terminal row for placement.
- **`pernix-orca/src/cli.rs` `resolve` / `scan_path`**: made public as `pernix_orca::resolve_cli(path, home)` (pure, no spawn) for the CLI writer's normal-build resolution.
- **`pernix-cli/src/spawn.rs`** (the CLI's only `std::process` user, AM3): drain threads and deadline kill reused by a new `run_inherit` (no `env_clear`).
- **`fake-orca`** (`pernix-orca/src/bin/fake-orca.rs`) + `support::fake_orca`: extended (D9), not replaced.
- **`pernix-cli` harness** (`tests/common`): cleared env, `PATH` = fakes only, scratch HOME.
- **`tests/fixtures/orca/` + `pernix-orca/tests/fixtures.rs`**: scans every file under the dir with the recorder's `leaks` rules; new fixtures covered for free.
- **CLI line renderer** (`pernix-cli/src/line.rs`): changes-requested `| read:` suffix pattern reused as `| run:`.
- **Exit table** (`pernix-cli/src/exit.rs`), `Local` codes.
- **Store `state.json` LWW unit** (`item_io.rs`, `lines.rs` `write_state`): one new optional key.

### Integration Points
- **API**: two routes (`GET /api/agents`, `POST /api/items/{id}/start`); command route gains 3 command kinds.
- **Engine**: `Entry` gets observations; `derive()` unchanged signature; view builders add optional fields.
- **Store**: `state.json` key `startRequest`; history ops `start-requested`, `start-request-cancelled`.
- **Orca**: one write verb, in `pernix-cli` only; `pernixd`'s dependency graph cannot reach it (R-W).

## Architecture

```mermaid
graph TD
  subgraph CLI process [pernix CLI, caller's process]
    CMD[item start flow<br/>pernix-cli/src/start.rs] --> W[pernix-cli/src/orca_write.rs<br/>worker_start]
    W -->|spawn, caller env| ORCA[(orca CLI)]
  end
  subgraph pernixd [pernixd: never spawns worker-start]
    R1[GET /api/agents] --> M[pernix-rules::matrix]
    R2[POST /api/items/id/start<br/>On::Cli: check, record, abort] --> CORE[Core + start leases]
    R3[POST /api/items/id/commands<br/>request-start, cancel, restart] --> CORE
    CORE --> RULES[pernix-rules<br/>start.rs, restart.rs, matrix.rs]
    RD[orca reader thread] --> PUB[Published + LiveIndex]
    PUB --> OBS[Core::observe_orca<br/>liveness.rs]
    OBS --> CORE
  end
  CMD -->|1 check: take lease| R2
  CMD -->|3 record receipt or abort: release lease| R2
  UI[web UI W4] --> R3
  CORE --> WATCH[watch lines<br/>start-requested, attention]
```

Start flow:

```mermaid
sequenceDiagram
  participant F as foreman (CLI)
  participant D as pernixd
  participant O as orca CLI
  F->>D: POST /api/items/{id}/start {key, phase: check}
  D->>D: rules check + take lease (180 s)
  D-->>F: StartPlan (lease, argv inputs, prompt) or refusal (lease held / rules: exit 10, no spawn)
  F->>F: write prompt file 0600
  F->>O: orchestration worker-start ... --spec-file f --json (timeout 150 s)
  O-->>F: receipt {ok, result{dispatchId, taskId, state, terminal}}
  F->>F: delete prompt file; strict shape check
  alt spawn failed, timeout, bad receipt
    F->>D: {phase: abort, lease, reason} -> lease released; exit 20
  end
  F->>D: POST /api/items/{id}/start {key=start-<ctx>, phase: record, lease, receipt}
  D->>D: read-now, resolve worktree, Start (or Restart) command
  D-->>F: Applied, lease released (exit 0) | refusal after state change / unreachable -> exit 21 + record command
```

### Modular Design Principles
- One concern per new file: `matrix.rs`, `start.rs`, `restart.rs` (rules); `liveness.rs`, `prompt.rs`, `lease.rs` (engine); `start.rs` (api route); `start.rs`, `orca_write.rs` (cli).
- Provisional decisions confined to the units above.

## Components and Interfaces

### C1 Matrix — `pernix-rules/src/matrix.rs` (new)
- **Purpose:** R1, R2 data and checks.
- **Interfaces:**
  ```rust
  pub struct ModelEntry { pub name: &'static str, pub worker_start: Option<&'static str>,
                         pub recommended: bool }      // D13, display only
  pub struct AgentEntry {
      pub name: &'static str,
      pub models: &'static [ModelEntry],
      pub efforts: &'static [Effort],   // empty = item effort must be None
      pub pass_effort: bool,            // `--effort` passed (Orca: requires `--model`)
  }
  pub const MATRIX: &[AgentEntry];      // PROVISIONAL Q1 (D1)
  pub fn agent(name: &str) -> Option<&'static AgentEntry>;
  pub fn check(agent: Option<&str>, model: Option<&str>, effort: Option<Effort>) -> Result<(), PreFailure>;
  ```
- **Wiring:** `table.rs` `P::AgentSet` passes iff agent set and in `MATRIX` (no stage gate, Q2 R-2); `P::ModelSet` passes iff model set and listed for the agent and effort allowed. `transition.rs` create (T1 has no `AgentSet` pre: values that are set are still checked). `fields.rs` `EditAgentModel` / `EditEffort`: when the new value fails, refuse `RuleError::Preconditions` with `row` = the item type's start row (T4 Spec, T5 One-Off), `checked = {AgentSet, ModelSet}`, `failed` = the failing one, `primary` = `PreFailure::AgentMissing` / `ModelMissing` (existing members, Q6).
- **Reuses:** `Effort`, `PreFailure`. No rule reads `recommended`.

### C2 Start rules — `pernix-rules/src/start.rs` (new)
- **Purpose:** R3 request/cancel; start check (dry run); spawn-caller check.
- **Interfaces:**
  ```rust
  pub const REQUEST_BY: RoleSet = RoleSet::of(Role::H);                  // PROVISIONAL Q5a
  pub const CANCEL_BY: RoleSet = RoleSet::of(Role::H).with(Role::FM);    // PROVISIONAL Q5b
  pub fn may_spawn(roles: RoleSet) -> bool { roles.contains(Role::FM) } // PROVISIONAL Q4
  pub fn check_ready(item, by, ctx, restart: bool) -> Result<StartTarget, RuleError>; // Start minus receipt checks
  pub fn check_request(item, by, ctx) -> Result<RequestPlan, RuleError>;
  pub fn commit_request(item, plan, st);
  pub fn check_cancel(item, by, reason) -> Result<(), RuleError>;
  pub fn commit_cancel(item, reason, st);
  ```
- **Rules:** request: actor in `REQUEST_BY` else `ActorNotAllowed { action: Start }`; Planned + T4/T5 `evaluate` with `assignee = Some(Agent)` and capacity ignored (R3.1, R3.3); or, Q7 b1, Specifying / In Progress with an open assignment = restart request. Refused (R3.2): request already pending or open assignment on a non-restart request -> `AssignmentOpen` (existing; text "Already assigned or requested"); failing precondition -> `Preconditions` from the T4/T5 `evaluate`; wrong status -> `InvalidTransition` (existing). Cancel: actor in `CANCEL_BY`; none pending -> `RuleError::NothingHeld` (existing). Any status change clears a pending request (R3.5, R3.6): one line in `commit_move`, `commit_start`, `commit_restart`.
- **Dependencies:** C1, `table.rs`.

### C3 Restart — `pernix-rules/src/restart.rs` (new) — Q7 b1 (ruled R-2)
- `CommandKind::Restart(RestartArgs { cause: Box<str>, start: AssignmentStart })`. Actors H, FM (`Action::Start`). Status Specifying or In Progress, open assignment required (`NoOpenAssignment` else), `check_reason(cause)`, duplicate dispatch check, matrix check. Commit: end open record `Failed` with cause (`Op::AssignmentEnded`), push new record (`Op::AssignmentStarted`), status unchanged, request cleared. No new `Op`.

### C4 Flags — `pernix-rules/src/flags.rs` (edit)
- `fn start_request_flag(item) -> Option<(FlagKind, FlagReason, Millis)>` returns `(WaitingForeman, StartRequested, req.at)` — PROVISIONAL Q5c. Called from `flags()`.

### C5 Liveness — `pernix-engine/src/liveness.rs` (new)
- **Purpose:** R6, R7.1, Q7 a2.
- **Interfaces:**
  ```rust
  pub struct LiveTracker { rows: HashMap<DispatchId, Track> }   // engine memory only
  struct Track { pane: Option<Box<str>>, pty: Option<Box<str>>, state: LiveState, since: Millis,
                 heartbeat: Option<Millis>, dispatch: Option<(DispatchHealth, Millis)>, raised: u8 }
  impl LiveTracker {
      pub fn update(&mut self, p: &Published, open: &[(ItemId, DispatchId, &Handle)], now: Millis) -> Changed;
      pub fn obs(&self, d: &DispatchId) -> Observations;            // liveness, dispatch, last_heartbeat
      pub fn view(&self, d: &DispatchId, now: Millis) -> Option<LivenessView>;
      pub fn attention_events(&mut self, changed: &Changed) -> impl Iterator<Item = (ItemId, FlagReason, DispatchId)>; // Q7 a2 (R-2)
  }
  ```
- **Join (R6.1):** dispatch id -> `Worker` row; terminal by `worker.terminal_handle`, else remembered pane key / pty id (four-identity resolver order: pane key, pty id, handle), else record actor handle via `TermIndex::row`; terminal `pane_key` -> `Agent` row (`worktree.ps`). Pane key / pty id remembered on first resolve (in memory; restart falls back to handle).
- **Mapping (R6.2, R6.5), D5 table below.**
- **Cost (R6.8, R6.9):** `Core::observe_orca(p)` runs only when the publish changed `TERMINALS | WORKERS | AGENTS`; iterates open assignments (index `open: Vec<(ItemId, DispatchId, Handle)>` kept by `Core` on load/commit); recomputes `Derived` only for items whose `obs` changed. Unchanged tick: not called, zero allocation.
- **No writes (R6.6):** updates `Entry.obs` and `Derived` only; no store call, no history, no commit.

### C6 Prompt — `pernix-engine/src/prompt.rs` (new, Q9; P12 replaces)
```text
You are the assignee of Pernix item {id} ({type}): {title}
Read it:   pernix item show {id}
Watch it:  pernix watch
Prefix every pernix call with: PERNIX_AGENT={agent} PERNIX_MODEL={model}
Do the work the description asks. Record progress through pernix commands, never by editing .pernix/.
```
`pub fn start_prompt(item: &Item) -> String`. Title is item data: written as-is into a file, never into argv.

### C7 Identity fill — `pernix-engine/src/core.rs` + `pernix-api/src/auth.rs` (Q10)
- `Core::assignee_identity(handle: &str) -> Option<(AgentName, ModelName)>` from `open` index (C5). After `verify_claim`, the api `Who` uses it when it returns `Some` (record authoritative), else `X-Pernix-Agent`, else today's `unknown`.

### C8 Routes — `pernix-api/src/routes.rs` + `pernix-api/src/start.rs` (new)
- `GET /api/agents` (`On::Both`) -> `AgentMatrixView` (built once, `Arc<[u8]>` cached JSON).
- `POST /api/items/{id}/start` (`On::Cli`) body `StartFlowRequest { key, capacityOverride?, restartCause?, phase }`:
  - `phase: check`: `may_spawn(roles)` (PROVISIONAL Q4) else `ActorNotAllowed { action: Start }`; caller verified terminal required (`NotVerified` else); `check_ready`; then `Core::lease_take(id, holder = caller handle)` (D12): lease held and not expired -> `RuleError::AssignmentOpen`. Returns `StartPlan` (lease token, D2 inputs, prompt). No item mutation, no idempotency record.
  - `phase: abort { lease, reason }`: CLI failure report (R5.7). `Core::lease_release(id, token or holder)`; unknown or expired lease = no-op. Returns `204`. `reason` (`orca-missing | failed | timeout | bad-receipt | prompt-file`) goes to the daemon log only.
  - `phase: record { lease?, receipt }`: Sets `read_now` + unpark, waits up to 3 s (50 ms steps) for the dispatch's worker row or the receipt terminal in `Published`; worktree path from `Worktree.path` by id, else the part after `::` of the worktree id; unresolved -> `ApiError` `Unavailable` (existing kind). Builds `Start` (or `Restart` when `restartCause` set) with `actor = { handle: receipt.terminal, agent: item.agent, model: item.model, foreman: false }`, key from request, runs `Core::command_leased(id, cmd, actor, lease)`: passes the lease gate when the token matches, or the caller is the lease holder (retry command after exit 21 carries no token), or no live lease exists (expired, or dropped by a daemon restart, R5.10). Lease released after the command, commit or refusal (R5.6). Another holder's live lease -> `AssignmentOpen` -> CLI exit 21. Returns `Applied`.
- Command route: `request-start`, `cancel-start-request` channels UI + CLI; `restart` CLI only (`channels.rs` rows).

### C9 Orca writer — `pernix-cli/src/orca_write.rs` (new; ruling R-W)
- **Purpose:** R4.4-R4.5, R5.1-R5.2, R8.1. Lives in `pernix-cli`; no workspace crate depends on `pernix-cli` through normal dependencies (`pernix-daemon` has it as a dev-dependency only, for svc tests), so `pernixd` cannot contain it.
- **Interfaces:**
  ```rust
  pub struct WorkerStart<'a> { pub agent: &'a str, pub model: Option<&'a str>, pub effort: Option<&'a str>,
      pub from: &'a str, pub repo_path: &'a str, pub placement: Placement, pub base_branch: Option<&'a str>,
      pub name: &'a str, pub task_title: &'a str, pub spec_file: &'a Path }
  pub struct Receipt { pub dispatch: DispatchId, pub task: TaskId, pub state: Box<str>, pub terminal: Handle }
  pub enum StartError { NotFound, Spawn(io::Error), Timeout, Failed { code: Option<i32>, error: Box<str> /* token-scrubbed JSON */ }, BadReceipt(Box<str>) }
  pub fn worker_start(exe: &Path, args: &WorkerStart, timeout: Duration) -> Result<Receipt, StartError>;
  ```
- Spawn through `spawn::run_inherit(exe, args, timeout)`: **no `env_clear`** (inherits caller env, R4.5), stdin null, stdout (cap 16 MiB, as `pernix_orca::cli::MAX_STDOUT`) and stderr drained on threads, killed at deadline.
- Receipt parsed with `serde_json` (already a `pernix-cli` dependency) into a private struct with `#[serde(deny_unknown_fields)]` off (extra fields tolerated); ids parsed with the model parsers (D3).
- Normal-build resolution: `pernix_orca::resolve_cli(PATH, HOME)` (the reader's `resolve`, now public, pure).

### C10 CLI start flow — `pernix-cli/src/start.rs` (new) + `cli.rs` / `build.rs` (edit)
- `pernix item start <id>` (no receipt flags, no `--human`): check (takes lease) -> spawn -> record, or abort on any failure after the check (sequence above). Lease token kept in memory only. `--capacity-override <reason>` kept. `--restart --cause <text>` (Q7 b1, Q12, ruled R-2).
- Receipt flags all given (`--dispatch --task --worktree --handle --agent --model`): record only via command route (today). `--dispatch --task --handle` without `--worktree`: record via start route record phase, no lease token (D8 retry form; accepted as lease holder or when no live lease exists).
- Orca exe (D7): build with feature `fake` -> `PERNIX_TEST_ORCA` only; else `pernix_orca::resolve_cli(PATH, HOME)`. Orca not found after the check -> abort (`orca-missing`), exit 5.
- Check refused `AssignmentOpen`: CLI reads `GET /api/items/{id}`; no open assignment -> prints "Start already in progress for <id> (another `pernix item start` holds it; retry after it finishes or in 3 min)", else "<id> is already assigned". Exit 10 either way.
- `--from` = `ORCA_TERMINAL_HANDLE` of the caller (same value the daemon verified).
- Prompt file: `temp_dir()/pernix-start-<16 hex>.md`, `create_new`, mode 0600 (unix `OpenOptionsExt`), deleted after the child exits (also on error paths).

### C11 CLI commands and lines — `pernix-cli/src/cli.rs`, `out.rs`, `line.rs` (edit) — names ruled (Q12 O1, R-2)
- `pernix agents [--json]` -> `GET /api/agents`; plain: `claude  models: opus-5.5 sonnet-5.5 …  efforts: low medium high  recommended for orchestration: opus-5.5 fable-5.2` (last segment only when the agent has a recommended model).
- `pernix item request-start <id>`; `pernix item cancel-start <id> [--reason <text>]`.
- Watch line suffix for `start-requested`: ` | run: pernix item start <id>` (restart: ` --restart --cause "<text>"`).

### C12 Tripwires
- `pernix-daemon/tests/nospawn.rs`, two new tests (ruling R-W):
  - `daemon_dependency_graph_excludes_writer` (R8.1): starts at `pernix-daemon`, `pernix-api`, `pernix-engine`; reads each `crates/<name>/Cargo.toml`, collects `pernix-*` keys under `[dependencies]`, `[build-dependencies]` and `[target.'…'.dependencies]` (not `[dev-dependencies]`: dev deps never link into `pernixd`); walks breadth-first; fails if `pernix-cli` is reached. Line-based section parse (manifests use one `name = { path = … }` per line); no process, no `cargo metadata`, no new crate. Self-check asserts the walk reaches `pernix-orca`, `pernix-store`, `pernix-model` (proves the parser works).
  - `daemon_sources_never_name_worker_start` (R8.2): scans `src/` of every crate in that closure (incl. `pernix-orca`) for `worker-start`, `worker_start`, `orca_write`. `fake-orca` (in `pernix-orca/src/bin`) stays argv-generic (D9 keys on `--spec-file`, never on the verb), so it passes the scan.
- `pernix-cli/tests/orca_tripwire.rs`: `test_env_resolves_no_orca` (harness `PATH` dirs hold no `orca[.exe]`; test-built `pernix item start` without `PERNIX_TEST_ORCA` exits 5 "orca not found" and fake log stays empty — fake-feature builds never consult `PATH` or `/Applications/Orca.app`, which exists on dev Macs); `orca_source_needs_fake_feature` (pure fn `orca_source(fake: bool, env)` both branches; renames R10.1's `injection_ignored_without_test_feature`).

## Data Models

```rust
// pernix-model/src/item.rs
pub struct Item { /* … */ pub start_request: Option<StartRequest> }
pub struct StartRequest { pub by: ActorRef, pub at: Millis, pub restart: bool } // restart: Q7 b1

// pernix-model/src/command.rs
CommandKind::RequestStart
CommandKind::CancelStartRequest { reason: Option<Box<str>> }
CommandKind::Restart(RestartArgs)                       // Q7 b1
pub struct RestartArgs { pub cause: Box<str>, pub start: AssignmentStart }

// pernix-model/src/history.rs
Op::StartRequested { agent: AgentName, model: ModelName, restart: bool }
Op::StartRequestCancelled { reason: Option<Box<str>> }

// pernix-model/src/flag.rs
FlagReason::StartRequested                              // PROVISIONAL Q5c

// pernix-model/src/wire.rs
pub enum LiveState { Working, Idle, Blocked, Gone, Unknown }
pub struct LivenessView { state: LiveState, since: Millis, heartbeat: Option<Millis>, observed_age_ms: Option<u64> }
pub struct StartRequestView<'a> { by: ActorView<'a>, at: Millis, restart: bool }
pub struct AgentMatrixView<'a> { agents: Vec<AgentEntryView<'a>> }
pub struct AgentEntryView<'a> { name: &'a str, models: Vec<ModelEntryView<'a>>, efforts: Vec<Effort>, pass_effort: bool }   // stages dropped (R-2)
pub struct ModelEntryView<'a> { name: &'a str, worker_start: Option<&'a str>, recommended: bool }                       // D13
// CLI-only route types (no ts export):
pub struct StartFlowRequest { key: IdemKey, capacity_override: Option<Box<str>>, restart_cause: Option<Box<str>>, phase: StartPhase }
pub enum StartPhase { Check, Record { lease: Option<Box<str>>, receipt: StartReceipt }, Abort { lease: Box<str>, reason: StartAbort } }  // serde tag "phase"
pub enum StartAbort { OrcaMissing, Failed, Timeout, BadReceipt, PromptFile }
pub struct StartReceipt { dispatch: DispatchId, task: TaskId, terminal: Handle, state: Box<str> }
pub struct StartPlan { item: ItemId, lease: Box<str>, agent: Box<str>, model: Box<str>, worker_model: Option<Box<str>>, effort: Option<Effort>,
    pass_effort: bool, repo_path: Box<str>, placement: Placement, base_branch: Option<Box<str>>, name: Box<str>,
    task_title: Box<str>, prompt: Box<str>, restart: bool }
pub enum Placement { NewChild, NewTopLevel }
```

Store: `state.json` key `startRequest: {"by":…, "at":…, "restart":…}`; absent = none; written only when set; no backfill (R9.4). History lines `start-requested`, `start-request-cancelled`.

## Decisions

- **D1 Matrix content — PROVISIONAL Q1 (O1); no stage column (Q2, R-2); `recommended` ruled (R-2, D13).**

  | agent | models (display -> `--model`) | recommended | efforts | pass effort |
  |---|---|---|---|---|
  | claude | opus-5.5 -> claude-opus-5-5; sonnet-5.5 -> claude-sonnet-5-5; haiku-5.5 -> claude-haiku-5-5; fable-5.2 -> claude-fable-5-2 | opus-5.5, fable-5.2 | low medium high | yes |
  | codex | gpt-5.6-sol, gpt-5.6-terra, gpt-5.6-luna, gpt-5.5 (same value) | none | low medium high | yes |
  | opencode | default (no `--model`: Orca needs an existing worktree) | none | none | no |
  | antigravity | default (no `--model`) | none | none | no |

  Invariant test: `pass_effort` implies every model has `worker_start` (`--effort requires --model`).
- **D2 `worker-start` argv** (Orca 1.4.267 help):
  `orca orchestration worker-start --spec-file <f> --agent <a> [--model <m>] [--effort <e>] --worktree <new-child|new-top-level> [--base-branch <b>] --repo path:<repo root> --name <id>-<n> --task-title "<id> <title>" --from <caller handle> --timeout-ms 120000 --json`.
  - `--model` only when `worker_model` is `Some`; `--effort` only when `pass_effort` and the item has an effort (and `--model` present).
  - Placement: caller terminal's worktree repo id == item slot's Orca repo id -> `new-child` + `--base-branch <branch of that repo's main worktree, refs/heads/ stripped>`; base branch unknown or other repo -> `new-top-level` (no `--base-branch`).
  - `--name <item id>-<attempt n>` (n = records + 1): unique per attempt, readable in Orca.
  - Concise `--json` (no `--full`: `--full` exits 1 for a start whose turn is not yet observed).
- **D3 Receipt shape check.** Exit 0 and top-level `ok: true` and `result` object with string `dispatchId` (parses `DispatchId`, `ctx_` prefix), `taskId` (`TaskId`, `task_`), `state` (any string), `terminal` (`Handle`, `term_`); unknown fields ignored. `state == "ready"`: success. Other `state`: still recorded (the dispatch exists), plus warning line "worker started, first turn not seen yet". Non-zero exit or `ok: false`: failure; print `error`, `stage` / `failedStage`, `effects`, `residualResources` when present.
- **D4 Timeout.** `--timeout-ms 120000` to Orca; CLI hard kill at **150 s** (Orca's own wait + 30 s). Kill = exit 20 with "worker-start timed out; it may have started: check `orca orchestration worker-list`".
- **D5 Liveness mapping** (Orca strings stay strings; unknown string = no observation):

  | Input | Result |
  |---|---|
  | `Agent.blocked == Some(true)` | `blocked` -> `Liveness::BlockedOnInput` |
  | no terminal resolved on a fresh terminals read (section path not stale, Orca not `Unavailable`) AND worker row absent or `terminalState` ∉ {`active`} | `gone` -> `Liveness::TerminalGone` |
  | heartbeat = max(`Terminal.last_output_at`, `Worker.observed_at`) within 60 s, or `Agent.state == "working"` | `working` -> `Liveness::Working` |
  | alive otherwise | `idle` -> `Liveness::Working` (flags only distinguish blocked / gone) |
  | never read, Orca down at first observation, no terminal handle (chat worker) | `unknown` -> no liveness |
  | Orca `Unavailable` or section stale after a value | keep last value and `since` (R6.3) |
  | `Worker.dispatch_status` `failed` or `outcome` `failed` | `DispatchHealth::Failed` |
  | `dispatch_status` `abandoned` / `lost` | `DispatchHealth::Lost` |
  | other / worker row absent | no dispatch observation (finished workers are released by Orca) |

  `failed`, `abandoned`, `lost`, non-`active` terminal states come from the foreman log (WM §1.1), not fixtures (fixtures hold `dispatched`, `active`, `in_progress`); MT-START-2 checks them. `working` vs `idle` is computed at read time from `heartbeat` (R6.7).
- **D6 Prompt** per C6 (Q9).
- **D7 Test injection.** Env `PERNIX_TEST_ORCA=<abs path>` honoured only in a `pernix` built with `pernix-cli` feature `fake` (the existing test feature; the self dev-dependency turns it on for `cargo test`, `cargo xtask dist` builds without it). Fake builds never read `PATH` or app paths for `orca`.
- **D8 Exit codes** (new, `pernix-cli/src/exit.rs`): **20** `StartFailed` — worker-start failed, timed out or bad receipt; nothing recorded; lease released by abort. **21** `StartedNotRecorded` — only for a spawned worker whose record phase failed (daemon unreachable after retries, or refused after a state change since the check, or D10); board not updated; prints receipt and `pernix item start <id> --dispatch <ctx> --task <task> --handle <term>` (record phase retry; daemon resolves worktree, agent, model). Unchanged: refusal 10, unreachable 3, orca not found 5 (`Local::Local`), usage 2.
- **D9 fake-orca extension.** When argv holds `--spec-file <p>`: copy the file to `fake-orca.spec`, append `\tmode=<octal>` (unix) to the log line, and match rules with `<p>` replaced by `@SPEC`. New rule `exit-after-ms <n>` for the timeout test is not needed: existing `sleep-ms` covers it.
- **D10 Worktree resolution** in the record phase (C8): worker row by dispatch, else terminal row by handle; 3 s bound; unresolved -> lease released, exit 21 with `--worktree <path>` hint.
- **D11b Lease refusal = `RuleError::AssignmentOpen`** (existing; meaning widened to "an assignment is open or being opened"). No new `RuleError` member, web untouched. CLI text per C10. Rejected: `IdempotencyConflict` (different meaning), new variant (web `assertNever` arms beyond the Q6 grant).
- **D12 Start lease** (`pernix-engine/src/lease.rs`, owned by `Core`; ruling R-L).
  ```rust
  pub struct Lease { token: [u8; 8], holder: Handle, until: Millis }
  pub struct Leases { map: HashMap<ItemId, Lease> }   // in memory; empty after daemon start (R5.10)
  Core::lease_take(&mut self, id, holder: &Handle) -> Result<LeaseToken, CoreError>   // live lease -> Rule(AssignmentOpen)
  Core::lease_release(&mut self, id, by: LeaseRef)                                  // token or holder; no-op if absent/expired
  Core::command_leased(&mut self, id, cmd, actor, lease: Option<LeaseToken>, …)     // gate, run, release
  ```
  - Duration **180 s** = CLI kill bound 150 s (D4) + 30 s margin (3 s read-now wait, record retries). `Config.start_lease: Duration` (default 180 s) so engine tests use the fake clock.
  - Expiry lazy: checked against `cfg.clock.now()` on every take / gate / release; expired entries removed then. No timer, no work while idle.
  - Gate: `Core::command` refuses `Start` and `Restart` (commands route, record-only CLI form) with `AssignmentOpen` while another holder's lease is live; `request-start` and other commands are not gated.
  - Token: 8 random bytes (existing entropy source), hex in `StartPlan.lease`; never persisted, never in history.
  - Residual: a daemon restart between check and record drops the lease; a second caller may then start a second worker, and the later record is refused (exit 21). Needs a daemon restart inside a 180 s window; accepted (R5.10 "drops leases safely": no stuck item, no lost record).
- **D13 Orchestration recommendation marker (R-2, R1.8).** `ModelEntry.recommended: bool` -> `ModelEntryView.recommended: boolean` (always present). True for claude `opus-5.5` and `fable-5.2`, false elsewhere. Display only: no rule, check, default, preselect or start argv reads it; served by `GET /api/agents` and `pernix agents` (plain segment per C11, `--json` field).
  - Why per-model bool: the human named models (Opus, Fable), not agents, so it sits on the model entry; one bool needs no new type, enum or union member, so 0 new generated files. Rejected: per-model `roles: Vec<Role>` hint (new role enum = new generated file and union for a single value "orchestration"; no consumer for other roles); per-agent marker (would also mark sonnet and haiku).
  - Wire: `ModelEntryView` gains `recommended`; `AgentEntryView` loses `stages`. Both types are new in this spec (absent on main `445f39f`) and no hand-written `web/` file imports them, so both edits are additive vs main and `PROTOCOL` stays 2.
  - Generated TS: `web/src/api/ModelEntryView.ts` (adds `recommended: boolean`), `web/src/api/AgentEntryView.ts` (drops `stages`, drops the `Status` import). 0 new files, entry chunk unchanged (types only).
  - Q1 coupling: the placeholder matrix holds no `fable-5.2` yet; the Q1 content task sets `recommended` on `fable-5.2` when it adds it. If Q1 makes the matrix read-from-Orca, the marker becomes a name match on the served model list; re-planned with Q1.
- **D11 Commits of generated TS.** New exported files: `LiveState`, `LivenessView`, `StartRequestView`, `RestartArgs`, `AgentMatrixView`, `AgentEntryView`, `ModelEntryView` (7, + edited `Op`, `FlagReason`, `CommandKind`, `CmdTag`, `ItemView`, `AssignmentView`, `BoardEntry`). Start-route types are not exported (CLI-only). Two commits by task boundary (matrix 3; request/restart/liveness 4), each <= 8. Revision 2 (D13): edits only, 0 new files.

## Wire changes (all additive; PROTOCOL stays 2)

- New command kinds `request-start`, `cancel-start-request`, `restart` (+ `CmdTag` members). Not switched by web.
- New `Op` members `start-requested`, `start-request-cancelled`; new `FlagReason` member `start-requested`: switched by web, covered by granted arms (Q6).
- New optional fields: `ItemView.startRequest?`, `AssignmentView.liveness?` (open record only), `BoardEntry.liveness?: LiveState`.
- Revision 2 (D13): `AgentEntryView.stages` removed, `ModelEntryView.recommended` added; both types new vs main, so still additive.
- New types: listed in D11; start-route types not exported.
- New routes: `GET /api/agents`, `POST /api/items/{id}/start` (CLI listener; phases `check`, `record`, `abort`). Lease and failure report add only CLI-only, non-exported types (`StartPhase`, `StartAbort`, `StartPlan.lease`); nothing new in `web/src/api`.
- Refusals reuse `Preconditions`, `ActorNotAllowed { action: Start }`, `AssignmentOpen` (also the lease refusal, D11b), `NoOpenAssignment`, `NothingHeld`, `DuplicateDispatch`, `NotVerified`, `Unavailable`.
- Old CLI vs new daemon: an old CLI decoding a history line with a new `Op` fails like any version skew; the existing `PROTOCOL` check does not catch it, the release bootstrap upgrades both binaries together. Stated, accepted (same as api-gaps Q3).

### Compile-only web arms (Q6 grant; no other `web/` change)
- `web/src/text/history.ts`: `"start-requested" in op` -> `Start requested by {who} for {agent} · {model}` (restart: `Restart requested …`); `"start-request-cancelled" in op` -> `Start request cancelled` (+ `: {reason}`).
- `web/src/text/flags.ts` (both switches): `case "start-requested":` -> `Start requested`.
- `web/src/item/Header.tsx`: `case "start-requested":` arm beside existing reasons.
- Entry cap (standards: ~17 B left): arms add bytes, no import. Task measures the entry chunk; over 40 960 B -> stop and ask the coordinator with numbers.

## Error Handling

1. **Precheck refused** (status, preconditions, matrix, caller not foreman, start lease held): refusal printed as other commands (lease: "Start already in progress"), exit 10, no spawn, no file written.
2. **`orca` not found:** abort reported (lease released), exit 5, nothing changed.
3. **worker-start non-zero / `ok:false` / bad receipt / timeout:** abort reported (lease released), exit 20, item unchanged, request kept, Orca error fields printed (token-scrubbed). Abort itself unreachable: lease expires after 180 s.
4. **Started, record failed** (daemon unreachable after retries; refusal after a state change since the check, e.g. item edited or moved, or another holder after a daemon restart; worktree unresolved): exit 21, receipt + retry command printed, worker left running (Q11). Concurrent starts no longer reach this path (lease, R5.4).
4b. **CLI killed between check and record:** no abort; lease expires after 180 s; item unchanged (R5.9). If the worker was spawned, it is unrecorded: the foreman sees it in Orca; retry command form `--dispatch --task --handle` records it.
5. **Orca down:** liveness frozen with age; start flow still runs (CLI talks to `orca` directly); record phase may hit D10 -> exit 21.
6. **Handle churn:** resolver follows pane key / pty id; no `gone`.
7. **Dead worker:** flag + one watch line per (dispatch, reason) (Q7 a2, R-2); status kept.

## Web seams (closeout copies into tasks.md, R11)

- `GET /api/agents` -> `AgentMatrixView` (replace `web/src/form/agents.ts` suggestions). `ModelEntryView.recommended`: mark as "recommended for orchestration"; never preselect or filter by it (D13).
- Start button = command `{kind: "request-start"}` on `POST /api/items/{id}/commands`; Cancel = `{kind: "cancel-start-request", reason?}`; Request restart = `request-start` on an item with an open assignment (Q7 b1).
- `ItemView.startRequest?` (`by`, `at`, `restart`) -> "Start requested" banner; `AssignmentView.liveness?` -> Current assignment card; `BoardEntry.liveness?` -> card dot.
- Flag `waiting-foreman` reason `start-requested` (age = `at`).
- Refusal texts the UI shows: `preconditions` with `agent-set` / `model-set` failing = "Agent and model must come from the Pernix agent matrix" (CLI wording; web `pre.ts` keeps "An agent" / "A model" until W4); `actor-not-allowed` action `start` = "Only you can request a start" / "Only the foreman starts workers"; `nothing-held` on cancel = "No start request to cancel"; `assignment-open` = "Already assigned".
- Watch line: `<id> assign <key>/<n> by=<actor> start-requested <agent>·<model> | run: pernix item start <id>`.

## Testing Strategy

### Unit
- Rules: matrix invariants and each D1 row; no stage gate (every agent, both start rows); `recommended` read by no rule; request / cancel / restart tables; flag reason; clear-on-status-change.
- Engine: liveness mapping table (D5) row by row with synthetic `Published`; churn; freeze; observations write nothing (store call counter = 0); identity fill.
- CLI writer (`pernix-cli/src/orca_write.rs` unit tests): receipt shape (D3) over fixtures; envelope failure fields; timeout kill.
- Engine leases: take / refuse / release by token or holder / lazy expiry / gate on `Start` and `Restart`, fake clock.

### Integration (scratch HOME, cleared env, fake runtime + `fake-orca`, loopback)
- Daemon tests: `/api/agents`, start route check / record / abort, lease release on record, daemon restart drops leases, read-now wait, worktree resolution, liveness on item view, alloc test with open assignments.
- CLI tests: full start flow through `pernix` + test daemon + `fake-orca` (argv golden, env names logged, spec file mode 0600 and deleted), every failure exit, failure report releases the lease, two concurrent `pernix item start` processes (fake-orca `sleep-ms` holds the first spawn open) -> exactly one `worker-start` line in `fake-orca.log`, the other exit 10; plain and `--json` output, tripwires.

### Manual (human only, written into tasks.md; never run by an agent)
- **MT-START-1:** `pernix item start <id>` on a real Planned item from the foreman terminal; check receipt recorded, Orca worker started in the expected worktree (`new-child` same repo), `--base-branch` honoured.
- **MT-START-2:** kill the worker's terminal; board shows `gone` and `attention` within one Orca tick; check the real Orca `dispatchStatus` / `terminalState` strings against D5.

### Fixtures
- `tests/fixtures/orca/worker-start/{ready,turn-unobserved,failed,bad-shape,extra-fields}.json`: synthetic ids (`ctx_000000000001`, `task_000000000001`, `term_00000000-0000-4000-8000-000000000001`), no paths; covered by `pernix-orca/tests/fixtures.rs`.

### Requirement-to-test table

| AC | Test |
|---|---|
| R1.1 | `crates/pernix-rules/tests/matrix.rs::matrix_content_matches_ruling` |
| R1.2 | `crates/pernix-rules/tests/matrix.rs::matrix_entries_are_valid_names` |
| R1.3 | `crates/pernix-rules/tests/matrix.rs::create_and_edit_refuse_pair_outside_matrix` |
| R1.4 | `crates/pernix-rules/tests/matrix.rs::effort_outside_agent_refused` |
| R1.5 | `crates/pernix-rules/tests/matrix.rs::start_refuses_item_outside_matrix` |
| R1.6 | `crates/pernix-store/tests/compat.rs::pre_matrix_items_load_unchanged` |
| R1.7 | `crates/pernix-rules/tests/matrix.rs::every_agent_allowed_every_start_stage` (renamed from `stage_not_allowed_for_agent_refused`, R-2) |
| R1.8 | `crates/pernix-rules/tests/matrix.rs::recommended_marker_display_only` (+ field asserted in `matrix_read_returns_all_entries`, `agents_plain_and_json`) |
| R2.1 | `crates/pernix-daemon/tests/agents.rs::matrix_read_returns_all_entries` |
| R2.2 | `crates/pernix-cli/tests/agents.rs::agents_plain_and_json` |
| R2.3 | `crates/pernix-cli/tests/parity.rs` (existing, `agents` row) |
| R3.1 | `crates/pernix-rules/tests/start_request.rs::request_recorded_with_history` |
| R3.2 | `crates/pernix-rules/tests/start_request.rs::request_refusals` |
| R3.3 | `crates/pernix-rules/tests/start_request.rs::request_under_full_capacity_recorded` |
| R3.4 | `crates/pernix-rules/tests/start_request.rs::cancel_clears_and_refuses_when_none` |
| R3.5 | `crates/pernix-rules/tests/start_request.rs::start_clears_request` |
| R3.6 | `crates/pernix-rules/tests/start_request.rs::leaving_planned_clears_request` |
| R3.7 | `crates/pernix-engine/tests/watch.rs::start_request_line_names_command` (+ golden in `crates/pernix-cli/src/line.rs` tests) |
| R3.8 | `crates/pernix-engine/tests/core.rs::pending_request_in_view_and_flags` |
| R3.9 | `crates/pernix-rules/tests/start_request.rs::request_idempotent` |
| R3.10 | `crates/pernix-cli/tests/parity.rs` (existing, new command rows) |
| R4.1 | `crates/pernix-cli/tests/item_start.rs::receipt_flags_keep_record_only` |
| R4.2 | `crates/pernix-cli/tests/item_start.rs::caller_not_allowed_no_spawn` |
| R4.3 | `crates/pernix-cli/tests/item_start.rs::precheck_refusal_spawns_nothing` |
| R4.4 | `crates/pernix-cli/tests/item_start.rs::worker_start_argv_from_matrix` |
| R4.5 | `crates/pernix-cli/tests/item_start.rs::child_env_inherited_and_timeout` |
| R4.6 | `crates/pernix-cli/tests/item_start.rs::receipt_posted_as_start` |
| R4.7 | `crates/pernix-daemon/tests/start_flow.rs::start_moves_item_and_records_assignment` |
| R4.8 | `crates/pernix-cli/tests/item_start.rs::success_output_plain_and_json` |
| R4.9 | `crates/pernix-cli/tests/item_start.rs::post_retry_same_key_replays` |
| R4.10 | `crates/pernix-cli/tests/item_start.rs::orca_missing_changes_nothing` |
| R5.1 | `crates/pernix-cli/tests/item_start.rs::worker_start_failure_records_nothing` |
| R5.2 | `crates/pernix-cli/tests/item_start.rs::bad_receipt_records_nothing` |
| R5.3 | `crates/pernix-cli/tests/item_start.rs::started_not_recorded_exit` |
| R5.4 | `crates/pernix-cli/tests/item_start.rs::concurrent_starts_one_worker_start` |
| R5.5 | `crates/pernix-engine/tests/core.rs::start_lease_blocks_second_start` |
| R5.6 | `crates/pernix-daemon/tests/start_flow.rs::record_releases_lease` |
| R5.7 | `crates/pernix-cli/tests/item_start.rs::failure_report_releases_lease` |
| R5.8 | `crates/pernix-engine/tests/core.rs::start_lease_expires` |
| R5.9 | `crates/pernix-engine/tests/core.rs::lease_freed_after_holder_crash` |
| R5.10 | `crates/pernix-daemon/tests/start_flow.rs::daemon_restart_drops_leases` |
| R6.1 | `crates/pernix-engine/tests/liveness.rs::join_by_dispatch_and_resolver` |
| R6.2 | `crates/pernix-engine/tests/liveness.rs::states_table` |
| R6.3 | `crates/pernix-engine/tests/liveness.rs::orca_down_freezes_not_gone` |
| R6.4 | `crates/pernix-engine/tests/liveness.rs::handle_churn_not_gone` |
| R6.5 | `crates/pernix-engine/tests/liveness.rs::observations_raise_flags` |
| R6.6 | `crates/pernix-engine/tests/liveness.rs::observations_write_nothing` |
| R6.7 | `crates/pernix-daemon/tests/start_flow.rs::liveness_in_item_view` |
| R6.8 | `crates/pernix-daemon/tests/alloc.rs::unchanged_orca_steps_and_healthz_allocate_nothing` (existing, open-assignment fixture added) |
| R6.9 | `crates/pernix-engine/tests/liveness.rs::join_only_open_assignments` |
| R7.1 | `crates/pernix-engine/tests/liveness.rs::dead_worker_keeps_status` |
| R7.2 | `crates/pernix-rules/tests/start_request.rs::restart_per_ruling` |
| R7.3 | `crates/pernix-rules/tests/transitions.rs` (existing T14 rows) |
| R8.1 | `crates/pernix-daemon/tests/nospawn.rs::daemon_dependency_graph_excludes_writer` |
| R8.2 | `crates/pernix-daemon/tests/nospawn.rs::daemon_sources_never_name_worker_start` |
| R8.3 | `crates/pernix-daemon/tests/nospawn.rs::engine_and_api_spawn_nothing`, `crates/pernix-svc/tests/tripwire.rs` (existing) |
| R9.1 | CI `cargo xtask gen-ts` diff check (existing job) |
| R9.2 | CI `cargo xtask gen-ts` diff check; commit split D11 (review) |
| R9.3 | CI `web` job (typecheck, lint, unit, build, e2e) |
| R9.4 | `crates/pernix-store/tests/compat.rs::request_key_absent_and_round_trip` |
| R9.5 | `crates/pernix-cli/tests/version.rs` (existing protocol check; `PROTOCOL` stays 2) |
| R9.6 | none: dependency list reviewed (no new crate) |
| R9.7 | none: merge procedure |
| R10.1 | `crates/pernix-cli/tests/orca_tripwire.rs::orca_source_needs_fake_feature` (renamed from `injection_ignored_without_test_feature`) |
| R10.2 | `crates/pernix-cli/tests/orca_tripwire.rs::test_env_resolves_no_orca` |
| R10.3 | `crates/pernix-orca/tests/fixtures.rs` (existing scan; new files under `tests/fixtures/orca/worker-start/`) |
| R10.4 | none: harness rule, reviewed in `crates/pernix-cli/tests/common` |
| R10.5 | none: manual cases MT-START-1, MT-START-2 |
| R10.6 | none: gate procedure |
| R11.1 | none: closeout document check |

## Performance

- Unchanged Orca tick: `observe_orca` not called (change gate), 0 allocations (R6.8).
- Changed publish: O(open assignments) lookups, `HashMap` per dispatch; `Derived` recompute only for changed items.
- `/api/agents`: JSON built once at startup.
- Start flow: 1 `orca` spawn, 2 HTTP calls, <= 3 s read-now wait in the record phase.

## Risks

- **RK1** Receipt fields beyond the four ruled ones unknown; strict check + MT-START-1.
- **RK2** D5 Orca strings for failed / lost / dead terminals not in fixtures; unknown strings map to no observation (no false flag); MT-START-2.
- **RK3** Concurrent starts: resolved by the start lease (D12, R5.4); a second worker remains possible only if the daemon restarts between a check and its record (D12 residual).
- **RK4** Web arms may exceed the entry cap; stop and ask (standards).
- **RK5** Resolved by ruling R-W: writer in `pernix-cli`, which no daemon-side crate depends on; dependency-graph tripwire plus source scan (C12).

## Pending product answers

Not design questions: the foreman asks the human (Q1, Q4, Q5; Q2, Q7, Q12 ruled R-2). Units listed in "Provisional units". Implementation tasks for those units wait for the relayed answers.

## Links

- Related specs: model-rules, store, orca-reader, engine-api, cli, watch, api-gaps (R12 compat), ci-recorder (R8), embed-web.
- Research: claude-marketplace `.orca-spec-foreman/pernix/proposal.md` §1.3, §1.8, §4 P11; `research/architecture.md` §7, §8, §15; `research/workflow-model.md` §1.2, §1.3, A4; `orca-help/worker-start.txt`, `task-create.txt` (Orca 1.4.267).
- Designs: screens 01, 07, 08, 09, 12 notes.
