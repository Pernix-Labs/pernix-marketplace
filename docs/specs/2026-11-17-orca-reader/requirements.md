---
status: approved
createdAt: 2026-11-17T16:08:42Z
updatedAt: 2026-11-17T16:12:52Z
approvedAt: 2026-11-17T16:12:52Z
---

# Requirements: Orca reader

**Spec ID:** 2026-11-17-orca-reader
**Author:** architect worker, task_7ad17087663c

## Introduction

Breakdown row P4 of Pernix (`proposal.md` §4). Fills `crates/pernix-orca` with the read side of the Orca integration: discovery of the Orca runtime, NDJSON client over unix socket (macOS, Linux) or named pipe (Windows), frozen read-only method table, shape checks that turn drift into typed errors, tiered change-gated poll cadence from orca-dashboard, `orca` CLI fallback, typed snapshots with change detection, typed connection state for System status (screen 12), fake runtime fed by sanitized recorded fixtures under `tests/fixtures/orca/`. Zero heap allocations per unchanged tick. No writes to Orca. One PR, merges and passes tests alone.

## Alignment with Product Vision

- Charter K18 (Rust, performance, heap allocations): binding zero-allocation tick (proposal §1.8 targets).
- Charter K2, K4: assignee handle and liveness need terminal, agent and dispatch rows. K17: project and repo filter needs Orca projects and repos (ruling Q2 a: project = Orca project).
- Ruling Q4 a: item board only. No Agents tree, no run DAG view, so no `taskList`, `gateList` or T3 loads.
- `proposal.md` §1.8 (Orca reads over the runtime socket, tiered poll, CLI fallback; writes through CLI, not here), §1.9 (watch mail read over the socket; P7 owns it).
- `research/architecture.md` §7 (integration surface, measured costs), §9 (allocation strategy), §11 (fake Orca, fixtures, zero-alloc test), §16 R1 (protocol internal and unversioned).
- orca-dashboard reader as reference (`claude-marketplace` `docs/architecture/orca-dashboard.md` §3.1, §4, §6, §8.1; `src/orca-dashboard/.../daemon/methods.mjs`): allowlist, shape assertions, per-row drops, per-field degrade, `--full`, re-probe, backoff.
- Design screen 12 (System status) notes: Orca card shows reachable or not, last good read, terminal and project counts. "Orca not answering: liveness freezes at its last value and shows its age."
- Screen 8 notes (liveness: working, idle, blocked, gone, heartbeat age): bound the fields the snapshot keeps.
- Merged P1 (`docs/specs/2026-11-17-platform-skeleton/`): `pernix-orca` at L0 with no internal deps (design D2), may spawn processes (D4), `unsafe_code = "deny"` with local `#[allow]` for the counting allocator, test hygiene R5.3, R5.4, pinned `[workspace.dependencies]`. Merged P2: `Observations`, `Liveness`, `DispatchHealth` filled later by P5 and P11 from this crate's rows. Merged P3: store takes repo paths from its caller; P4 supplies them.

## Goals

- **G1.** Pernix reads repos, Orca projects, worktrees, terminals (handle, pane key, pty id), agent rows and active dispatches, plus inbox sequence and runtime version, from a live-shaped runtime over socket or pipe on macOS, Linux and Windows.
- **G2.** Every response is checked against a frozen per-method shape. Drift yields a typed error or a dropped row, never a wrong value.
- **G3.** When the socket fails or a method drifts, the same data arrives through the `orca` CLI. When neither path works, callers get a typed Unavailable or Unsupported state with the last good snapshot and its age.
- **G4.** Callers get typed snapshots and a per-section change signal. An unchanged tick allocates nothing on the heap, proven by a counting-allocator test.
- **G5.** Every test runs against the fake runtime and fake CLI built from sanitized fixtures. No test touches the live Orca socket or any real agent CLI.

## Non-goals

- **NG1.** Orca writes: `worker-start`, `terminal switch`, `terminal send`, `orchestration send|reply|check --ack`. P11. The method table holds reads only.
- **NG2.** Daemon loop, timers, threads that drive ticks, engine projection into P2 `Observations`, actor verification, assignee liveness join and verdict. P5, P11. Reader exposes tick and due-time API with an injected clock.
- **NG3.** Mail lines and the `orchestration.inbox` probe for per-recipient mail. P7. Reader reads `inbox{limit:10}` only as the T1 change gate and exposes its rows as typed data.
- **NG4.** Run DAG reads (`taskList`, `gateList`, run-scoped `workerList`), dispatch catch-up and full dispatch sweep. Ruling Q4 a.
- **NG5.** Watchdog that shifts tiers on own CPU, self-measurement footer, nightly soak. P14.
- **NG6.** System status UI and its API route. W4, P5. Reader exposes the state those render.
- **NG7.** Agent and model listing. Orca has none (architecture §7). Agent matrix is P11.
- **NG8.** `worktree.list`. `worktree.ps` returns every worktree with the same identity fields plus agent rows, so one method covers both (decision D1).

## Definitions

- **Runtime.** The running Orca app process. **Discovery file.** `orca-runtime.json` in Orca's user data dir: `~/Library/Application Support/orca/` (macOS), `%APPDATA%\orca\` (Windows), `$XDG_CONFIG_HOME/orca/` else `~/.config/orca/` (Linux, design.md confirms from Orca source, D6), overridden by `ORCA_USER_DATA_PATH`.
- **Endpoint.** First `unix` or `named-pipe` entry of the discovery file's `transports`. `websocket` entries ignored.
- **Call.** One NDJSON request on one connection: `{id, authToken, method, params}\n`, answered by one result line, possibly after `{"_keepalive":true}` lines.
- **Method table.** Frozen list of allowed read methods with params, tier, timeout, required shape, row-required shape, optional fields, CLI argv, `--full` flag, miss codes.
- **Path.** How a method is read now: `Socket` or `Cli`. **Healthy tick.** Every due method read over `Socket`.
- **Tier.** Group of methods sharing cadence and gate (R6).
- **Snapshot.** Immutable typed value of every section from the last good reads, each section with its read time and path.
- **Unchanged tick.** A healthy tick whose responses hash equal to the current snapshot in every kept field.
- **Fixture.** Recorded and sanitized response (socket result line or CLI stdout) for one method, one Orca version, one scenario.

## Requirements

### Requirement 1: Runtime discovery

**User Story:** As the daemon, I want to find the Orca runtime the way the Orca CLI does, so that reads work under launchd, Task Scheduler and systemd without Orca env vars.

#### Acceptance Criteria

1. WHEN the reader starts THEN it SHALL read the discovery file from the caller-given path, else from `ORCA_USER_DATA_PATH`, else from the platform default (Definitions), using only `HOME` (unix) or `APPDATA` (Windows).
2. WHEN the discovery file parses THEN the reader SHALL take `runtimeId`, `authToken` and the endpoint, and SHALL ignore unknown fields.
3. IF the discovery file is missing, unreadable, fails to parse or has no `unix` or `named-pipe` transport THEN the reader SHALL report `Unavailable { reason: DiscoveryMissing | DiscoveryInvalid | NoLocalTransport }` and SHALL NOT panic.
4. WHEN a call fails to connect, the token is rejected, or a result's `_meta.runtimeId` differs from the known one THEN the reader SHALL re-read the discovery file and retry the call once.
5. WHEN the reader runs on Windows THEN it SHALL connect to the named pipe; on macOS and Linux to the unix socket. One client API SHALL cover both.

### Requirement 2: NDJSON client

**User Story:** As the reader, I want one small framed client, so that every method uses the same transport rules.

#### Acceptance Criteria

1. WHEN a method is called THEN the client SHALL open one connection, write one request line with a fresh numeric `id`, read lines until the first non-keepalive line, and close.
2. WHEN a line is `{"_keepalive":true}` THEN the client SHALL skip it and keep the method's timeout running.
3. IF the response `id` differs from the request `id`, the line is not JSON, or the stream ends first THEN the call SHALL fail with `Protocol { method, reason }`.
4. IF the response carries an error object THEN the call SHALL fail with `Remote { method, code, message }`, code kept verbatim.
5. IF a call exceeds the method's timeout (5 s, `workerList` 10 s) THEN it SHALL fail with `Timeout { method }` and the connection SHALL be dropped.
6. IF a response line exceeds the method's byte cap (design.md states it, at least 4x the largest fixture) THEN the call SHALL fail with `TooLarge { method, cap }` and SHALL NOT keep the oversized buffer.
7. WHEN the client is asked for a method not in the method table THEN it SHALL return `NotAllowed { method }` and SHALL send nothing.

### Requirement 3: Method table

**User Story:** As the human, I want Pernix to call exactly the Orca reads it needs, so that it never writes to Orca and its load on Orca stays known.

#### Acceptance Criteria

1. WHEN the method table is built THEN it SHALL hold exactly these reads, with params, tier and CLI argv:

   | Method | Params | Tier | CLI argv (+ `--json`) | Pernix use |
   |---|---|---|---|---|
   | `status.get` | none | T0, every 5th | `status` | liveness of Orca, `appVersion`, `runtimeId`, re-probe trigger |
   | `terminal.list` | `includeVisualLayouts:false` | T0 | `terminal list` | handle, pane key, pty id, connected, orphaned (actor, liveness) |
   | `orchestration.inbox` | `limit:10` | T0 | `orchestration inbox --limit 10 --full` | newest `sequence` = T1 gate |
   | `worktree.ps` | none | T1 | `worktree ps` | worktrees and agent rows (state, blocked) |
   | `terminal.show` | `terminal` | T1, change-gated | none | `agentWait` when `ps` rows lack it |
   | `orchestration.workerList` | `terminalState:"active"`, paged | T2 | `orchestration worker-list --terminal-state active --full` | active dispatches, assignee handle, dispatch liveness |
   | `orchestration.workerList` (recent) | `limit:100`, first page only | T2, socket path only | none: a CLI-routed `workerList` reads the active list alone (R5.6 budget) | newest dispatches in any terminal state, so failed and lost dispatches stay visible (dispatch-failed, dispatch-lost) |
   | `orchestration.runList` | `limit:100`, paged | T2r | `orchestration run-list --limit 100 --full` | run coordinator handles for foreman resolution (P5) |
   | `repo.list` | none | T2b | `repo list` | repo id, name, path, remote identity (store roots, filter) |
   | `project.list` | none | T2b | `project list` | Orca projects and their repo ids (filter) |

2. WHEN the crate is built THEN no code path SHALL send a method outside the table, and no table method SHALL write Orca state. A test SHALL assert the fake runtime and fake CLI saw only table methods and argv across the whole suite.
3. WHEN design.md defines each method's shape THEN it SHALL list required fields (whole-read), row-required fields (per row), optional fields (per-field degrade), miss codes, and the evidence (fixture file and Orca version) for each.
4. WHEN a call carries a terminal handle THEN the reader SHALL validate it as `term_` plus a UUID before sending it on the socket.
5. WHEN `orchestration.inbox` is read THEN it SHALL be the non-consuming read only. The method table and the CLI fallback SHALL NOT call any method or argv that takes or acknowledges mail (`orchestration.check` and friends, CLI `orchestration check`, any `--ack`). A test SHALL assert that no socket method name and no CLI argv in the table is such a call.

### Requirement 4: Shape checks

**User Story:** As the engine, I want an unexpected response shape to become a typed error, so that the board never shows a wrong value.

#### Acceptance Criteria

1. WHEN a result lacks a required field or has it with a wrong JSON type THEN the read SHALL fail with `Shape { method, path, expected, got }` and SHALL NOT replace the method's last good section.
2. WHEN a row lacks a row-required field THEN that row SHALL be dropped, the other rows kept, and the drop counted per method, field and type; IF a non-empty array has no row left THEN the read SHALL fail with `Shape`.
3. WHEN an optional field is missing, null or of another type THEN that field SHALL read as absent, and the row and the read SHALL stand.
4. WHEN a method fails `Shape` THEN the reader SHALL route it to `Cli` until the next re-probe (R5.3).
5. WHEN `terminal.list` or `worktree.ps` reports `truncated: true` or `hostScope.omittedHostIds` THEN the section SHALL carry `partial { shown, total }` instead of being treated as complete. Per human ruling 2026-12-04 O2, a list is cut short only when `truncated: true` or `totalCount` exceeds the rows shown; `omittedHostIds` alone is not a cut list. For `terminal.list` the omitted hosts are hosts whose terminals Orca did not query; for `worktree.ps` they are hosts without rows.
6. WHEN a known miss code returns (`terminal.show`: `terminal_handle_stale`, `terminal_not_found`) THEN the reader SHALL treat it as the item gone, not drift, and SHALL NOT count it toward routing.
7. WHEN a value that ends up in a snapshot is a string THEN the reader SHALL bound its length (design.md states caps per field) and reject the row on overflow, so a hostile or broken runtime cannot grow memory without limit.

### Requirement 5: CLI fallback

**User Story:** As the human, I want Pernix to keep reading Orca when the socket breaks or drifts, at a known and bounded cost.

#### Acceptance Criteria

1. WHEN a method has `Cli` path THEN the reader SHALL run the `orca` CLI with the table argv, as an argv array, never through a shell; on Windows `orca.exe`, never `orca.cmd`.
2. WHEN the reader resolves the CLI THEN it SHALL use the caller-given path, else scan `PATH` in-process, else on macOS `/Applications/Orca.app/Contents/Resources/bin/orca` and the same under `~/Applications`. IF none exists THEN that method SHALL report `CliNotFound`.
3. WHEN a method fails `Shape`, or fails transport (connect, `Protocol`, `Timeout`) 3 times in a row THEN it SHALL move to `Cli`. Shape routing SHALL hold until the next re-probe; transport routing SHALL retry the socket after 60 s.
4. WHEN CLI stdout parses THEN the reader SHALL apply the same shape checks, row drops and field degrade as on the socket, and SHALL produce the same typed section.
5. IF the CLI rejects `--full` (`Unknown flag --full`, Orca 1.4.224) THEN the reader SHALL re-run that call without it and SHALL omit it for that method until the next re-probe.
6. WHEN CLI reads run THEN at most one CLI child SHALL be in flight reader-wide, each with a 15 s timeout and a stdout byte cap, killed on timeout, and each `Cli` method SHALL be read at most every 20 s watched and 60 s unwatched.
7. WHEN the socket endpoint cannot be reached after the R1.4 retry THEN the reader SHALL probe `orca status --json` at its backoff cadence (R6.6); IF it answers THEN every CLI-capable method SHALL move to `Cli` (state `Degraded`); IF not THEN state `Unavailable`.
8. WHEN the reader is healthy THEN it SHALL spawn zero processes. A test SHALL assert the fake CLI ran 0 times across healthy ticks.
9. WHEN a CLI child runs THEN it SHALL get a fixed env (design.md lists it: `PATH`, `HOME` or `APPDATA` and `SystemRoot`, and `ORCA_USER_DATA_PATH` when the reader uses it), stdin closed, and no console window on Windows.
10. WHEN design.md is written THEN it SHALL state the CLI fallback cost per read (architecture §7: 215-244 ms wall per CLI read on macOS, ~410 ms on Windows, vs 0.2-51 ms on the socket), the worst-case spawn rate and CPU of a fully CLI-routed reader at R5.6 floors, and how that cost is reported.

### Requirement 6: Tiered poll cadence

**User Story:** As the human, I want the reader to poll cheap reads on the clock and expensive reads only on change, so that Pernix stays under its CPU budget and its load on Orca stays small.

#### Acceptance Criteria

1. WHEN the reader is driven THEN it SHALL expose `next_due(now)` and `tick(now)` with a caller-supplied clock, and SHALL own no timer, thread or runtime of its own.
2. WHEN a tick runs THEN only due tiers SHALL be read, and a tier SHALL never overlap itself (single-flight).
3. WHEN tiers are scheduled THEN cadences SHALL be:
   - T0 (`terminal.list`, `inbox`; `status.get` every 5th T0): band of R6.4.
   - T1 (`worktree.ps`, gated `terminal.show`): on a T0 change (newest inbox `sequence` moved, any terminal `lastOutputAt` moved, terminal set changed), else 10 s watched, 60 s unwatched.
   - T2 (`workerList` active, all pages until `hasMore:false`, page cap in design.md; on the socket path, `workerList` recent first, one page, merged by dispatch id, active rows win; a failed recent read is skipped and does not fail the active read): at start and every 60 s. Foreman ruling 2026-12-04 (P104 D3), with the R3.1 recent row: Orca's `active` filter drops dispatches whose worker state is `succeeded`, `failed`, `stopped` or `abandoned` (Orca 1.4.285). Accepted limits: a failed dispatch older than the newest 100 dispatches stays unseen, and so does every failed dispatch while `workerList` is CLI-routed.
   - T2r (`runList`, newest first until a known run id or the end, page cap in design.md): at start and every 60 s.
   - T2b (`repo.list`, `project.list`): at start and every 5 min.
4. WHEN the T0 band is computed THEN it SHALL be: caller sets `watched = false` -> 10 s; watched and any agent row `working` or `waiting`, any blocked agent, or inbox moved within 60 s -> 2 s; otherwise watched -> 5 s. Cadences SHALL sit on rungs `[2, 5, 10, 20, 60, 120]` s and never below 2 s.
5. WHEN `worktree.ps` agent rows lack `agentWait` THEN T1 SHALL call `terminal.show` for an agent terminal only when its `lastOutputAt` moved, its `ps` state changed, or 60 s passed since its last `show`; WHEN rows carry `agentWait` THEN `terminal.show` SHALL NOT be called.
6. WHEN the runtime is `Unavailable` THEN the reader SHALL stop tier reads and retry discovery plus `status.get` on backoff 2, 5, 10, 20, 60, 120 s, capped at 120 s, reset on success.
7. WHEN `status.get` reports a changed `appVersion` or `runtimeId` THEN the reader SHALL re-probe: clear every `Cli` route and `--full` omission, read every method once over the socket, and re-read T2 and T2b at once.
8. WHEN a caller asks for a read now (screen 12 "Retry") THEN the reader SHALL mark every tier due at the next tick, at most once per 2 s; a request inside the 2 s limit SHALL be served when the limit ends, never dropped. Amended 2026-12-05 (v0.0.4 e2e E1: a dropped read-now left a new run unread for minutes).

### Requirement 7: Typed snapshots and change detection

**User Story:** As the engine, I want typed snapshots and a cheap "what changed" signal, so that I recompute liveness and filters only when Orca state moved.

#### Acceptance Criteria

1. WHEN a tick ends THEN the reader SHALL return `Unchanged` or `Changed { sections }`, sections drawn from `status`, `terminals`, `inbox`, `worktrees`, `agents`, `workers`, `runs`, `repos`, `projects`.
2. WHEN a section changed THEN the reader SHALL publish a new immutable snapshot that shares unchanged sections with the previous one (no deep copy), readable by many callers without locks held across calls.
3. WHEN rows are kept THEN they SHALL hold only the fields Pernix uses, as typed values: repo (id, display name, path, git remote identity), project (id, display name, repo ids), worktree (id, repo id, path, branch, parent id, main flag), terminal (handle, tab id, leaf id, pane key `tabId:leafId`, pty id, recorded pane key, worktree id, agent identity, connected, writable, orphaned, last output time), agent (pane key, parent pane key, state, agent type, blocked flag with source `agentWait` or `programStatus.kind == "permission"` or `terminal.show`), worker (dispatch id, task id, run id, terminal handle, terminal state, worktree id, liveness verdict and source, outcome, attention flag, last observed time), run (id, coordinator handle, parent run if present), inbox (newest sequence, rows' id, sequence, type, from, to, run id), status (app version, runtime id, protocol version if present).
4. WHEN rows are kept THEN `preview`, `title`, `prompt`, `toolInput`, `lastAssistantMessage`, `taskTitle`, message bodies and the `authToken` SHALL NOT be kept, so terminal content never enters a snapshot.
5. WHEN a section's read returns the same kept fields as the snapshot (row order normalized as design.md states) THEN that section SHALL count as unchanged.
6. WHEN a field is a timestamp THEN it SHALL be kept as an absolute value, so time passing alone never produces a change.
7. WHEN a section fails to read THEN the snapshot SHALL keep its last good value with its read time and path, and the state (R8) SHALL name the failing method.

### Requirement 8: Orca state for System status

**User Story:** As the human on screen 12, I want to see whether Pernix reaches Orca, by which path, and how old its data is, so that I know whether liveness is current.

#### Acceptance Criteria

1. WHEN the state is read THEN it SHALL be one of:
   - `Connected { app_version, runtime_id, last_read }`: every method on `Socket`.
   - `Degraded { app_version, cli_methods: [(method, reason)], unavailable: [(method, reason)], last_read }`: Orca answers, at least one method on `Cli` or switched off.
   - `Unsupported { app_version, reasons }`: Orca answers but `status.get` or a required method has no working path (socket and CLI both fail shape, or socket fails shape and CLI not found).
   - `Unavailable { reason, since, last_good_read }`: neither socket nor CLI answers.
2. WHEN a method has no CLI path (`terminal.show`) and fails THEN it SHALL be switched off for 60 s, retried, and listed in `unavailable`.
3. WHEN the state changes THEN the tick result SHALL say so, so the caller emits one event per change, not one per tick.
4. WHEN a list is cut short (R4.5) THEN the state SHALL list it with `shown` and `total`. Per human ruling 2026-12-04 O2, hosts Orca left out do not degrade the state: WHEN `terminal.list` omits other hosts and no list is cut short THEN the state SHALL stay `Connected`, SHALL carry the count of hosts whose terminals were not read, and the web System page and `pernix system` SHALL each show one plain line naming it ("Terminals on 2 other hosts were not read"). Omitted `worktree.ps` hosts get no line: they have no rows, so nothing is unknown.
5. WHEN the state or any error is formatted (`Display`, `Debug`) THEN it SHALL hold no `authToken`, no discovery file contents beyond endpoint kind, and no terminal content.
6. WHEN design.md is written THEN it SHALL state what Pernix relies on in the unversioned protocol (discovery fields, framing, method names, required fields), how a protocol change is detected (shape checks, `appVersion` and `runtimeId` re-probe, `runtimeProtocolVersion` when present) and which state each detection yields.

### Requirement 9: Zero allocation per unchanged tick (K18, binding)

**User Story:** As the human (K18), I want the steady-state poll to allocate nothing, so that Pernix's idle cost stays near zero.

#### Acceptance Criteria

1. WHEN 100 unchanged ticks run against the fake runtime after warm-up THEN a counting `GlobalAlloc` test SHALL count 0 heap allocations and 0 reallocations made on the reader's tick path: connect, request write, response read, keepalive skip, parse, shape check, hash compare, schedule.
2. WHEN that test runs THEN it SHALL cover every tier (T0, T1, T2, T2r, T2b, `status.get`, gated `terminal.show`) at least once, and SHALL exclude the fake runtime's own allocations by a means design.md states.
3. WHEN that test runs THEN it SHALL run in CI on macOS, Linux and Windows.
4. WHEN a tick has a change THEN allocations SHALL be bounded by the changed sections' size; design.md SHALL state the bound.
5. WHEN design.md is written THEN it SHALL justify the parse strategy (borrowed typed deserialize, no `serde_json::Value`), buffer reuse (one grown and reused buffer per connection kind, capped by R2.6), hashing and how connect and request write avoid allocation on each platform.
6. WHEN a third-party crate is added THEN it SHALL be pinned with `=x.y.z`, `default-features = false`, in `[workspace.dependencies]` with a one-line reason, and `pernix-model` and `pernix-rules` SHALL gain no dependency (`deny-pure.toml` stays green).

### Requirement 10: Fake runtime and fixtures

**User Story:** As a developer of P4 and later specs, I want a fake Orca that serves recorded shapes on both paths, so that every test runs without the live runtime.

#### Acceptance Criteria

1. WHEN the `fake` feature of `pernix-orca` is on THEN it SHALL provide a fake runtime that writes a discovery file into a temp dir and serves the method table over a real unix socket (macOS, Linux) or named pipe (Windows), from fixtures under `tests/fixtures/orca/`.
2. WHEN a test scripts the fake THEN it SHALL be able to: swap a method's fixture between calls, return an error code, delay past timeout, send keepalive lines, close mid-response, change `runtimeId` or `appVersion`, reject the token, stop answering.
3. WHEN a test needs the CLI path THEN the crate SHALL provide a fake `orca` executable that prints CLI-shaped fixtures for table argv, records each argv, rejects `--full` when told to, and fails non-table argv.
4. WHEN fixtures are committed THEN they SHALL include at least: every table method from one recording on this host's current Orca; drift cases `worktree.ps` without `agentWait`/`programStatus` (1.4.224), concise CLI output without `--full` (1.4.257), `workerList` row with null `dispatchId`, dispatch with `terminalState` and `agentTerminalHandle` null after a host restart, a placeholder `pty:` tab id, `truncated: true`, wrong-type required field, error object, keepalive lines.
5. WHEN the one fixture-recording task runs THEN it SHALL call only table methods (read-only), write raw output outside the repo, sanitize it, and commit only sanitized files. No other task SHALL connect to the live runtime or run the real `orca`.
6. WHEN a fixture is sanitized THEN home paths, user names, repo names and paths, worktree names, branch names, terminal titles, previews, prompts, message subjects and bodies, and any token-like value SHALL be replaced with stable placeholders, consistently across files so joins (pane key, handle, worktree id, repo id) still hold.
7. WHEN the test suite runs THEN a fixture check SHALL fail on any fixture matching a home-path pattern (`/Users/`, `/home/`, `C:\Users\`), the host user name or any `authToken`/token-like pattern design.md lists.
8. WHEN any test runs THEN it SHALL follow P1 R5.3 and R5.4: scratch `HOME` (and `USERPROFILE`), no `CLAUDE_CONFIG_DIR` or `ORCA_*` inherited, never the real `orca`, `claude`, `agy`, `opencode`, no OS auth or permission dialog.

## Non-Functional Requirements

### Code Architecture and Modularity
- `pernix-orca` stays L0: no dependency on any internal crate (P1 design D2). Engine maps its rows to P2 types.
- Pure parts (method table, shape check, scheduling, change detection, state machine) take data in and return data out, testable without I/O. I/O sits in transport, discovery and CLI modules.
- Spawning only in the CLI module (P1 D4).

### Performance
- Zero heap allocation per unchanged tick (R9), all three OSes.
- Healthy mode spawns zero processes (R5.8).
- Reader CPU per unchanged tick: design.md states a measured figure on this host against the fake; target fits the daemon budget of < 0.15 % of a core sustained (proposal §1.8).
- Bounded memory: response byte caps (R2.6), string caps (R4.7), page caps (R6.3).

### Security
- Reads only. No write method reachable (R3.2).
- `authToken` held in memory only, never logged, formatted or kept in a snapshot (R8.5).
- CLI run by argv array, no shell, fixed env (R5.1, R5.9).
- Fixtures sanitized and checked (R10.6, R10.7). No private repo names or file contents in the repo.

### Reliability
- Orca down is a normal state, not an error path that panics or spins (R1.3, R6.6).
- Drift degrades per field, then per row, then per method, never the whole read (R4).
- Last good snapshot survives every failure with its age (R7.7).

### Usability
- State variants map 1:1 to screen 12 Orca card states (R8.1). Each reason is a short enum plus method name, renderable without the reader's internals.

## Decisions

- **D1. `worktree.ps` instead of `worktree.list`.** `ps` returns every worktree with id, repo id, path, branch and parent plus agent rows (orca-dashboard §5.1). Architecture §7 lists both; one call is cheaper. T1 runs `ps` at start, so worktree data is present from the first tick.
- **D2. `runList` kept in P4, bounded.** Resolved (foreman, requirements gate): keep. Foreman resolution (P5 actor `foreman` bit, architecture §7 "foreman_of") needs run coordinator handles. Newest-first paging stops at a known run, so steady state is one page.
- **D3. Inbox read as gate only.** Dashboard proved `inbox` newest `sequence` as the cheapest activity signal. Mail semantics and the per-recipient probe stay in P7 (proposal §4 P7). Non-consuming only, no take or ack call (R3.5, foreman condition at requirements gate).
- **D4. CLI probe when the socket is unreachable.** Resolved (foreman, requirements gate): accepted. Dashboard treated socket-down as Orca-down with no spawns. This spec adds one `orca status --json` per backoff step (at most 1 per 120 s at steady state), so a discovery or transport break that the CLI survives still yields data (R5.7).
- **D5. No join, no liveness verdict.** Reader hands raw typed rows with the pane key derived. Four-identity resolution and working/idle/blocked/gone are P11 (proposal §4 P11), consuming P2 `Liveness`.
- **D6. Linux discovery by fake only.** Resolved (foreman, requirements gate): no Linux probe. The Linux discovery path (Definitions) is covered by the fake runtime only, and design.md confirms it from Orca source.
