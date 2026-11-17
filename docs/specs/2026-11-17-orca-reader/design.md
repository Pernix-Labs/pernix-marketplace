---
status: pending-review
createdAt: 2026-11-17T16:19:58Z
updatedAt: 2026-11-17T23:30:00Z
approvedAt: 2026-11-17T20:01:11Z
---

# Design: Orca reader

**Spec ID:** 2026-11-17-orca-reader
**Requirements:** [requirements.md](./requirements.md)

## Overview

`crates/pernix-orca` = read side of Orca. Synchronous library, no async runtime, no own thread or timer. Caller (P5 daemon) owns one OS thread that loops `sleep(next_due) -> tick(now)` and publishes `Arc<Snapshot>` on change. Each tick: due tiers, one NDJSON call per method over unix socket or named pipe, zero-allocation scan of response bytes against a static per-method schema, per-row 64-bit hash, compare with current snapshot. Equal -> `Unchanged`, nothing allocated. Different -> second pass builds owned rows for the changed sections only. Drift -> typed error, row drop, per-method CLI route, typed `OrcaState`.

Evidence read for this design (read-only, no runtime contact): Orca 1.4.259 client source in `/Applications/Orca.app/Contents/Resources/app.asar.unpacked/out/` (`cli/runtime/metadata.js`, `cli/runtime/transport.js`, `shared/runtime-rpc-envelope.js`, `shared/runtime-bootstrap.js`, `shared/local-runtime-rpc-limits.js`, `cli/runtime/client.js`, `cli/runtime/status.js`, `main/chunks/daemon-socket-endpoint-path-*.js`); orca-dashboard `daemon/{rpc,methods,cli}.mjs`, `docs/architecture/orca-dashboard.md` §2-§8, fixtures `tests/fixtures/orca-dashboard/1.4.{224,244}/`; `serde_json-1.0.154/src/de.rs`.

## Code Reuse Analysis

### Existing Components to Leverage
- **orca-dashboard `methods.mjs`**: method table, required/row-required/optional field lists, miss codes, `cliFull`, `cliScopeAll`. Ported as static Rust schemas (Data Models), trimmed to Pernix fields.
- **orca-dashboard `rpc.mjs`**: discovery, framing, keepalive skip, retry-once on unreachable/dropped/auth/`runtimeId` change, token scrub. Ported to `discovery.rs`, `client.rs`.
- **orca-dashboard `cli.mjs`**: PATH scan, macOS app paths, `orca.exe` never `.cmd`, `rejectsFull`, 15 s timeout, output cap, at most one child. Ported to `cli.rs`.
- **orca-dashboard scheduler rules** (arch §6): tiers, gates, bands, rungs, CLI floors. Ported to pure `schedule.rs`.
- **orca-dashboard fixtures + recorder** (`tests/helpers/record-orca-fixtures.mjs`): sanitizer key sets (free text, mapped objects, handle keys), salted-hash denylist, synthesized drift versions. Ported to `src/bin/record-orca-fixtures.rs`. Fixture files are re-recorded on 1.4.259, not copied (no committed fixture of claude-marketplace is reused; drift cases re-derived from the new recording, R10.4).
- **P2 counting allocator** `crates/pernix-rules/tests/alloc.rs` (thread-local counter): copied to `crates/pernix-orca/tests/alloc.rs`. Thread-local count excludes the fake runtime's server thread (R9.2).
- **P1 test hygiene** (`Command::env_clear()` pattern, platform-skeleton design "test helper"): fake CLI spawns use it.

### Integration Points
- **P5 engine/daemon**: owns the reader thread, calls `set_watched` from UI/SSE subscriber state, `read_now` from screen 12 Retry, maps rows to P2 `Observations`, uses `runs` + `workers` for foreman resolution. Reads `state()` for screen 12 and `/healthz`.
- **P3 store**: `repos[].path` (kind `git`) = store roots; folder repos skipped (decided default 13).
- **P11**: liveness join (terminal pane key <-> agent pane key <-> worker handle), verdict, agent matrix; adds write methods in a separate writer module (this table stays read-only).
- **P7**: `inbox` rows typed here; mail semantics there.
- **P14**: `Stats` (CLI spawns, wall, dropped rows) for footer; watchdog shifts rungs.

## Architecture

```mermaid
graph TD
  R[reader.rs Reader] --> S[schedule.rs pure tiers/bands/backoff]
  R --> RT[route.rs pure per-method path + OrcaState]
  R --> C[client.rs NDJSON call]
  R --> CLI[cli.rs only spawner]
  C --> D[discovery.rs orca-runtime.json]
  C --> T[transport: unix.rs / pipe.rs]
  C --> J[json.rs zero-alloc scanner]
  CLI --> J
  R --> SC[schema.rs static shapes: check+hash pass, build pass]
  SC --> J
  SC --> SN[snapshot.rs typed rows, Arc sections]
  M[method.rs Method enum + table] --> R
  M --> CLI
  F[fake/ feature fake: server + script] -.tests.-> T
  FB[bin/fake-orca.rs] -.tests.-> CLI
```

```mermaid
stateDiagram-v2
  [*] --> Unavailable
  Unavailable --> Connected: status.get ok, all methods Socket
  Unavailable --> Degraded: socket down, CLI status reachable
  Connected --> Degraded: method Shape / 3 transport errors / terminal.show off
  Degraded --> Connected: re-probe or 60 s socket retry succeeds
  Connected --> Unsupported: socket Shape and CLI Shape or CliNotFound
  Degraded --> Unsupported: same
  Unsupported --> Connected: appVersion/runtimeId/protocol change re-probe ok
  Connected --> Unavailable: status.get fails after retry, CLI not reachable
  Degraded --> Unavailable: same
  Unsupported --> Unavailable: same
```

### Design decisions

- **DD1 Synchronous, blocking std I/O; no tokio in P4.** Calls are sequential and local (0.2-51 ms). One caller-owned thread is the whole runtime. Tokio would add per-connect registration allocations (mio/ScheduledIo) on the tick path and a runtime this crate does not need. P5 stays free to run the reader on a dedicated thread beside its `current_thread` runtime. Rejected: tokio `UnixStream`/`named_pipe` (alloc per connect, `encode_wide().collect()` per pipe open), async trait (P5 concern).
- **DD2 Own zero-allocation JSON scanner, not serde_json, on the tick path.** `serde_json::Deserializer::new` starts with `scratch: Vec::new()`; `ignore_value` (used for every unknown field and for `RawValue`) pushes nesting frames into `scratch` at depth >= 2 (`de.rs:1103-1156`, `self.scratch.extend(enclosing.take())`). Every Orca result nests unknown objects >= 2 deep (`resource.archive`, `projection.stage`, `linkedPR`), so a fresh deserializer per response allocates every tick. Escaped strings (every Windows path) also go to `scratch`. P1's planned "borrowed serde" row therefore cannot meet R9. `json.rs` (~300 lines) is a pull scanner over `&[u8]`: one `str::from_utf8` validation of the line, fixed `u64` bitset depth stack, tokens as byte spans (strings kept escaped). Owned values are produced only in the build pass (changed sections) by `unescape` (handles `\uXXXX` + surrogates). Accepted by the foreman (design gate, K18) on these conditions, each a test (Testing Strategy `json.rs`): (a) never panics and never reads out of bounds on arbitrary bytes: every index is checked (`get`, slice patterns), no `unsafe`, no `unwrap` on input-derived values, arithmetic on positions is `checked_`/saturating; (b) caps end in `Shape { path, .. }`: nesting depth > 64, a string span over its schema cap (R4.7), a number token over 32 bytes, an array over 10,000 rows; (c) the response byte cap (16 MiB, R2.6) stays `TooLarge`: it is enforced by the transport before any scan, so it is a transport limit, distinct from a shape limit; (d) malformed JSON (bad token, bad escape, lone surrogate, invalid UTF-8, trailing bytes) is `Protocol`. Rejected: serde_json with a long-lived `IoRead` deserializer (needs shared-ownership reader, byte-at-a-time `io::Bytes`, broken stream state after errors), `simd-json` (`&mut` buffer, unsafe, new dep).
- **DD3 Two passes, hash-gated.** Pass 1 (every read): walk result with the method schema, check types, collect kept-field spans into a stack array per object, hash kept spans (`std::hash::DefaultHasher::new()`, fixed keys, deterministic, no dep) into a reused `Vec<u64>` per section, `sort_unstable`, compare to the section's stored sorted hashes. Equal -> unchanged (row order normalized, R7.5). Pass 2 (changed only): same walk, build owned rows. Collision (2^-64 per row compare) would hide one change until the next differing read; accepted.
- **DD4 Buffer reuse.** One response `Vec<u8>` per reader (calls are sequential), initial capacity 1 MiB allocated in `Reader::new`, grows by doubling only past its high-water mark (at most 4 times to the 16 MiB cap, never per tick), compacted in place (`copy_within`) between keepalive lines. One request `Vec<u8>` (256 B initial). One cursor `Vec<u8>` (paging). One `Vec<u64>` hash scratch per section and one `Vec<ShowEntry>` (terminal.show gate state), all `clear()`ed, capacity kept. `TooLarge` truncates the response buffer back to 1 MiB (`shrink_to`), R2.6.
- **DD5 Request without allocation.** `id` = `"p<u64 counter>"` rendered into a 20-byte stack buffer; params are `&'static [u8]` per method (`{"includeVisualLayouts":false}`, `{"limit":10}`, ...); dynamic params (handle, cursor) appended raw: handle pre-validated `term_` + UUID (no escaping possible), cursor is the escaped JSON string span copied verbatim from the previous page. Token pre-escaped once at discovery (`Secret(Box<[u8]>)`). Line written with one `write_all`.
- **DD6 Connect without allocation.** Unix: `std::os::unix::net::UnixStream::connect(&PathBuf)` builds `sockaddr_un` on the stack; `set_read_timeout`/`set_write_timeout` per read with the remaining deadline. Windows: `windows-sys` `CreateFileW` with a NUL-terminated UTF-16 endpoint cached at discovery, `FILE_FLAG_OVERLAPPED`; `ReadFile` + one reused manual-reset event + `WaitForSingleObject(remaining_ms)`; on timeout `CancelIoEx` + `GetOverlappedResult(wait)`; `ERROR_PIPE_BUSY` -> `WaitNamedPipeW(remaining)` once. `windows-sys` accepted by the foreman (design gate). Unsafe confined to `transport/pipe.rs` and `fake/pipe_server.rs`, each file `#![allow(unsafe_code)]` with a reason line (P1 design lint table allows local allow); every `unsafe` block carries a `// SAFETY:` comment stating the invariant it relies on (handle validity, buffer outlives the overlapped I/O, NUL-terminated wide string). No other file allows unsafe. The alloc test proves both on CI (R9.3).
- **DD7 Unix socket trust check (Orca parity).** Orca's CLI refuses a socket under `/tmp/.orca-daemon-<uid>/` unless both parent dirs are directories owned by the user with `mode & 0o077 == 0` (`daemonSocketDirIsTrusted`). Reader applies the same rule at discovery, comparing owner uid with the discovery file's uid (`MetadataExt::uid`, no libc). Fail -> `Unavailable { reason: UntrustedSocketDir }`, token never sent.
- **DD8 CLI probe only when Orca published an endpoint (requirements D4, R5.7).** CLI resolves the same discovery file. Discovery missing, invalid or untrusted -> R1.3 `Unavailable`, no endpoint to probe, no spawn: Orca closed costs 0 spawns. Discovery present but socket failing after the R1.4 retry -> one `orca status --json` per backoff step (2, 5, 10, 20, 60, 120 s, then every 120 s). Stale file left by a crashed Orca: ~1 spawn per 120 s at steady state, ~130 ms CPU on macOS = ~0.1 % of a core, accepted by D4.
- **DD9 `Method` is a closed enum.** Non-table methods are unrepresentable on the tick path (R2.7 by construction). `Method::from_name(&str) -> Result<Method, NotAllowed>` exists for the recorder, which takes names from argv; `NotAllowed` sends nothing.
- **DD10 Per-row validation instead of whole-read failure** (stricter than dashboard's terminal/ps whole-read assertions): every per-row field is row-required; whole-read required = the top array (+ `page.hasMore` for `workerList`). One broken row never blanks a section; all rows broken -> `Shape` (R4.2).

## Components and Interfaces

### Public API (`lib.rs`)

```rust
pub struct Config {
    pub user_data_dir: Option<PathBuf>, // else ORCA_USER_DATA_PATH, else platform default (R1.1)
    pub orca_cli: Option<PathBuf>,      // else PATH scan, else macOS app paths (R5.2)
    pub cli_env: CliEnv,                // fixed child env (R5.9)
    pub timeouts: Timeouts,             // default 5 s, workerList 10 s, CLI 15 s; tests shorten
}
impl Config { pub fn from_env() -> Config }   // reads env once; tests never use it

pub struct Reader { /* buffers, routes, schedule, snapshot */ }
impl Reader {
    pub fn new(cfg: Config) -> Reader;                    // allocates all reusable buffers
    pub fn set_watched(&mut self, watched: bool);         // R6.4
    pub fn read_now(&mut self, now_ms: u64);              // R6.8, rate-limited 2 s
    pub fn next_due(&self, now_ms: u64) -> u64;           // R6.1
    pub fn tick(&mut self, now_ms: u64) -> Tick;          // R6.1-R6.7, R7.1
    pub fn snapshot(&self) -> &Arc<Snapshot>;             // R7.2
    pub fn state(&self) -> &OrcaState;                    // R8
    pub fn stats(&self) -> &Stats;                        // P14 footer
    pub fn ages(&self, now_ms: u64) -> [(Sections, Path, Option<u64>); 9]; // screen 12 data age, no alloc
}
#[derive(Clone, Copy)] pub struct Tick { pub changed: Sections, pub state_changed: bool }
#[derive(Clone, Copy)] pub struct Sections(u16);          // bitset: STATUS TERMINALS INBOX WORKTREES AGENTS WORKERS RUNS REPOS PROJECTS
```

`now_ms` = caller's monotonic ms. Orca timestamps stay Orca wall-clock ms (`i64`), never compared to `now_ms`.

### Modules

| File | Purpose | Spawns / unsafe |
|---|---|---|
| `method.rs` | `Method` enum (9), table rows: socket name, `&'static [u8]` params, tier, timeout, CLI argv, `cli_full`, miss codes, schema ref; `from_name` | no |
| `json.rs` | scanner, `Span`, `JsonType`, `unescape`, `parse_i64` | no |
| `schema.rs` | static schemas, check+hash pass, build pass, string caps | no |
| `discovery.rs` | path resolution, `orca-runtime.json` parse (`transports[]` or legacy `transport`), trust check, `Secret` | no |
| `transport/unix.rs`, `transport/pipe.rs` | connect, write line, read line with deadline | pipe: unsafe (DD6) |
| `client.rs` | request build, envelope parse, keepalive, id/`_meta.runtimeId` check, retry once | no |
| `cli.rs` | resolve, spawn, deadline, stdout cap, `--full` retry, envelope parse | **only spawner** |
| `route.rs` | per-method `Route`, transitions, `OrcaState` derivation (pure) | no |
| `schedule.rs` | tier due times, gates, bands, rungs, backoff, CLI floors (pure) | no |
| `snapshot.rs` | row types, `Section<T>`, `Snapshot` | no |
| `reader.rs` | ties the above; `tick` | no |
| `error.rs` | `ReadError`, `ErrorKind`, `Reason` enums | no |
| `fake/` (feature `fake`) | `FakeRuntime`: discovery file + socket/pipe server thread, `Script` | pipe server: unsafe |
| `bin/fake-orca.rs` (`required-features = ["fake"]`) | fake CLI | — |
| `bin/record-orca-fixtures.rs` (`required-features = ["record"]`) | one-shot live recorder + sanitizer | via `cli.rs` |

Crate stays L0 (no internal dep). Spawning only in `cli.rs` (P1 D4 as amended by P3: orca, svc, store `git.rs`).

### Tick flow

1. `schedule` lists due tiers. Unavailable -> only discovery + `status.get` (+ CLI probe per DD8).
2. T0: `terminal.list`, `inbox`, every 5th T0 `status.get`. Gate = terminals section changed or newest inbox `sequence` moved.
3. T1 when gated or due: `worktree.ps`; if any agent row lacks `agentWait`, `terminal.show` per agent terminal whose `lastOutputAt` moved, `ps` state changed, or 60 s since last show (R6.5). Show results live in `Vec<ShowEntry { handle_hash, blocked: Option<bool>, at }>`, rebuilt only when terminals changed.
4. T2 `workerList` pages (`cursor` from `page.nextCursor`) until `hasMore:false`, cap 20 pages (cap hit with `hasMore` still true -> `Partial`). T2r `runList` newest first; rows hashed until the first id whose hash is in the runs section's sorted id-hash vec (`binary_search`), cap 20 pages for a full re-read (start, re-probe), 1 page after; the cap is checked per page, so a re-probe on a page turns that read into a full one. A full re-read that reaches the last page replaces the section; one the cap stops merges.
5. T2b `repo.list`, `project.list`.
6. Each read: route `Socket` -> `client::call`; `Cli` -> `cli::run` if its floor allows (else section keeps last good). Result -> `schema` pass 1 -> unchanged or pass 2.
7. `status.get` change of `appVersion`, `runtimeId` or `runtimeProtocolVersion` -> re-probe (R6.7).
8. `route::derive` -> `OrcaState`; changed -> `state_changed`.
9. Any changed section -> new `Arc<Snapshot>` sharing untouched `Arc<[Row]>` sections.

## Data Models

### Envelope and discovery (relied on, see Protocol contract)

```text
orca-runtime.json: { runtimeId: str, authToken: str, transports: [{kind: "unix"|"named-pipe"|"websocket", endpoint: str}] }
                   legacy: transport: {kind, endpoint}
request line:      {"id":"p42","authToken":"…","method":"terminal.list","params":{…}}\n
response lines:    {"_keepalive":true}* then
                   {"id":"p42","ok":true,"result":{…},"_meta":{"runtimeId":"…"}}
                 | {"id":"p42","ok":false,"error":{"code":"…","message":"…","data"?:…},"_meta"?:{"runtimeId":str|null}}
CLI stdout:        same success/failure envelope (one JSON document)
```

### Schemas (R3.3; `R` = whole-read required, `W` = row-required, `O` = optional, per-field degrade)

Evidence: `tests/fixtures/orca/1.4.259/<method>.json` (recorded by the fixture-recording task); drift files named below. Types: `str num bool arr obj any(=present, null ok) str?(=str or null)`.

| Method | Fields |
|---|---|
| `status.get` | R `runtimeId:str`, `appVersion:str`; O `runtimeProtocolVersion:num` |
| `status` (CLI) | R `runtime.reachable:bool`; O `runtime.runtimeId:str?`, `runtime.appVersion:str` (shape from `cli/runtime/status.js`) |
| `terminal.list` | R `terminals:arr`; W `handle tabId leafId worktreeId:str`, `connected writable orphaned:bool`; O `ptyId recordedPaneKey agentIdentity:str`, `lastOutputAt:num`, top `truncated:bool totalCount:num hostScope.omittedHostIds:arr` |
| `orchestration.inbox` | R `messages:arr`; W `id type:str`, `sequence:num`; O `run_id from_handle to_handle:str?` |
| `worktree.ps` | R `worktrees:arr`; W `worktreeId repoId path:str`, `agents:arr`; O `branch parentWorktreeId:str?`, `isMainWorktree:bool`; agents W `paneKey state:str`; O `parentPaneKey agentType:str?`, `agentWait:any`, `programStatus.kind:str`; top O as terminal.list |
| `terminal.show` | R `terminal:obj`, `terminal.handle:str`; O `terminal.agentWait:any`; miss `terminal_handle_stale`, `terminal_not_found` |
| `orchestration.workerList` | R `workers:arr`, `page.hasMore:bool`; W `dispatchId:str`; O `taskId runId agentTerminalHandle terminalState dispatchStatus:str?`, `resource.worktreeId:str`, `projection.liveness.verdict projection.liveness.source projection.outcome:str`, `projection.liveness.observedAt:num`, `projection.attention.requiresAction:bool`, `page.nextCursor:str?`; CLI only: `scope.source` present and not `"all"` -> `Shape` (dashboard `cliScopeAll`) |
| `orchestration.runList` | R `runs:arr`; W `id:str`, `coordinator_handle:any` (absent in 1.4.257 concise view -> all rows dropped -> `Shape`, R10.4 drift); O `nextCursor:str?` |
| `repo.list` | R `repos:arr`; W `id displayName path:str`; O `kind:str`, `gitRemoteIdentity.canonicalKey:str` |
| `project.list` | R `projects:arr`; W `id displayName:str`, `sourceRepoIds:arr` (non-`str` elements dropped) |

Unknown keys skipped. Duplicate kept key in one object -> row drop (W) or `Shape` (R). Blocked flag: `agentWait` non-null, else `programStatus.kind == "permission"`, else `terminal.show` `agentWait` non-null, else `None` (unknown), with `BlockedSource`.

String caps (R4.7, bytes of escaped span): ids, keys, enums 256; handle 64; path, worktree id, pty id, `tabId`, `paneKey`, `parentPaneKey`, `recordedPaneKey` 4096 (a placeholder `tabId` embeds a path); version 64; cursor 1024; remote code 128, message 1024 (truncated, not rejected). Over cap -> row drop (W/O-in-row) or `Shape` (R). Top arrays capped at 10,000 rows, number tokens at 32 bytes, nesting at depth 64 (beyond any -> `Shape`, DD2).

### Snapshot (`snapshot.rs`)

```rust
pub struct Snapshot {
    pub status: Section<Status>,  pub terminals: Section<[Terminal]>, pub inbox: Section<Inbox>,
    pub worktrees: Section<[Worktree]>, pub agents: Section<[Agent]>,   pub workers: Section<[Worker]>,
    pub runs: Section<[Run]>,     pub repos: Section<[Repo]>,           pub projects: Section<[Project]>,
}
pub struct Section<T: ?Sized> { pub rows: Arc<T>, pub read_at: Option<u64> /* read time of the data held */, pub path: Path,
                                pub partial: Option<Partial>, hashes: Arc<[u64]> /* sorted */ }
pub struct Partial { pub shown: u32, pub total: Option<u32>, pub omitted_hosts: u32 }
pub enum Path { Socket, Cli }

pub struct Status   { pub app_version: Box<str>, pub runtime_id: Box<str>, pub protocol: Option<u32> }
pub struct Repo     { pub id: Box<str>, pub name: Box<str>, pub path: Box<str>, pub kind: Option<Box<str>>, pub remote: Option<Box<str>> }
pub struct Project  { pub id: Box<str>, pub name: Box<str>, pub repo_ids: Box<[Box<str>]> }
pub struct Worktree { pub id: Box<str>, pub repo_id: Box<str>, pub path: Box<str>, pub branch: Option<Box<str>>, pub parent: Option<Box<str>>, pub main: Option<bool> }
pub struct Terminal { pub handle: Box<str>, pub tab_id: Box<str>, pub leaf_id: Box<str>, pub pane_key: Box<str> /* tabId:leafId */,
                      pub pty_id: Option<Box<str>>, pub recorded_pane_key: Option<Box<str>>, pub worktree_id: Box<str>,
                      pub agent_identity: Option<Box<str>>, pub connected: bool, pub writable: bool, pub orphaned: bool, pub last_output_at: Option<i64> }
pub struct Agent    { pub worktree_id: Box<str>, pub pane_key: Box<str>, pub parent_pane_key: Option<Box<str>>, pub state: Box<str>,
                      pub agent_type: Option<Box<str>>, pub blocked: Option<bool>, pub blocked_source: Option<BlockedSource> }
pub struct Worker   { pub dispatch_id: Box<str>, pub task_id: Option<Box<str>>, pub run_id: Option<Box<str>>, pub terminal_handle: Option<Box<str>>,
                      pub terminal_state: Option<Box<str>>, pub dispatch_status: Option<Box<str>>, pub worktree_id: Option<Box<str>>,
                      pub liveness: Option<Box<str>>, pub liveness_source: Option<Box<str>>, pub observed_at: Option<i64>,
                      pub outcome: Option<Box<str>>, pub requires_action: Option<bool> }
pub struct Run      { pub id: Box<str>, pub coordinator_handle: Option<Box<str>> }
pub struct Inbox    { pub newest: Option<i64>, pub rows: Box<[Message]> }
pub struct Message  { pub id: Box<str>, pub sequence: i64, pub kind: Box<str>, pub from: Option<Box<str>>, pub to: Option<Box<str>>, pub run_id: Option<Box<str>> }
```

Enum-like Orca strings (`state`, `terminalState`, `verdict`) stay strings: P11 maps them; an unknown value is data, not drift. Not kept (R7.4): `preview`, `title`, `prompt`, `toolName`, `toolInput`, `lastAssistantMessage`, `taskTitle`, `displayName` of agents/worktrees, message `subject`/`body`/`payload`, `read`, `programStatus.message`, `authToken`.

### State (`route.rs`)

```rust
pub enum OrcaState {
    Connected   { app_version: Box<str>, runtime_id: Box<str>, protocol: Option<u32>, last_read: u64 },
    Degraded    { app_version: Box<str>, protocol: Option<u32>, cli: Box<[(Method, Reason, u32 /* floor_s */)]>, off: Box<[(Method, Reason)]>, partial: Box<[(Method, Partial)]>, last_read: u64 },
    Unsupported { app_version: Option<Box<str>>, reasons: Box<[(Method, Reason)]> },
    Unavailable { reason: Reason, since: u64, last_good_read: Option<u64> },
}
pub enum Reason { DiscoveryMissing, DiscoveryInvalid, NoLocalTransport, UntrustedSocketDir, Unreachable, Timeout,
                  Protocol, Remote, Shape, TooLarge, CliNotFound, CliFailed, CliTimeout, NotRunning }
struct Route { path: Path, why: Option<Reason>, transport_fails: u8, no_full: bool,
               socket_retry_at: Option<u64>, off_until: Option<u64>, cli_shape_failed: bool, last_cli_at: Option<u64> }
```

`Connected` with a partial section is reported as `Degraded` with empty `cli`/`off`. `Display` of every type prints method names, reason words and versions only (R8.5). `Secret` `Debug` = `"<redacted>"`; `Remote.message` has every token occurrence replaced before storage.

## Protocol contract (R8.6, open point from goal)

Relied on (all evidenced in Orca 1.4.259 client source and dashboard fixtures 1.4.224/1.4.244):

1. Discovery file name and dir (`metadata.js` `getPlatformUserDataPath`): macOS `~/Library/Application Support/orca`, Windows `%APPDATA%\orca` (error if unset), Linux `$XDG_CONFIG_HOME/orca` else `~/.config/orca`; `ORCA_USER_DATA_PATH` overrides (`getDefaultUserDataPath`). Fields `runtimeId`, `authToken`, `transports[]` or legacy `transport` (`runtime-bootstrap.js` `findTransport(meta,'unix','named-pipe')`). Linux confirmed from this source only, covered by fake (requirements D6).
2. Framing (`transport.js`): one request per connection, `id` string echoed, keepalive frame `{_keepalive:true}`, success needs `_meta.runtimeId`, failure `error.code`/`message` (`runtime-rpc-envelope.js`). Request <= 1 MiB (`MAX_LOCAL_RUNTIME_RPC_MESSAGE_BYTES`; ours < 2 KiB).
3. Reads accepted without the orchestration envelope extras (`orchestrationContractVersion`, `expectedRuntimeSource`): proven by orca-dashboard live through 1.4.257; the fixture-recording task proves 1.4.259.
4. Method names, params, required fields of the schema table. Error codes: auth rejection `unauthorized` / `invalid_auth*`; miss codes; CLI `invalid_argument` with `--full` in message.
5. CLI prints the envelope on stdout with `--json`; `--full` flag semantics (1.4.257+); `orca status --json` shape (`status.js`).
6. Socket dir trust rule (DD7).

Not relied on: websocket transport, `capabilities[]`, `minCompatibleRuntimeClientVersion`, field order, any optional field, enum value sets, `terminal.show` beyond `agentWait`, message read state.

Detection and resulting state:

| Signal | Detected by | Effect | State |
|---|---|---|---|
| discovery missing / invalid / no local transport / untrusted dir | `discovery.rs` | backoff, no CLI spawn (DD8) | `Unavailable` |
| socket refused, closed, timeout, after rediscover+retry | `client.rs` | CLI `status` probe (DD8) | reachable -> `Degraded` (all CLI); else `Unavailable` |
| envelope malformed, wrong `id`, non-JSON | `client.rs` `Protocol` | counts as transport failure (3 -> `Cli`) | `Degraded` |
| `Remote` non-miss, non-auth code (e.g. method removed, `orchestration_migration_required`) | `client.rs` | counts (3 -> `Cli`) | `Degraded` |
| required field missing/wrong type, all rows dropped | `schema.rs` `Shape` | method -> `Cli` until re-probe | `Degraded`; CLI also `Shape` or `CliNotFound` -> `Unsupported` |
| `status.get` `Shape` on socket and CLI `status` unusable | `schema.rs` | Orca liveness unknown | `Unsupported` |
| `appVersion`, `runtimeId` or `runtimeProtocolVersion` changed | T0 `status.get` compare | re-probe: clear `Cli` shape routes and `no_full`, read all once on socket | recomputed |
| `_meta.runtimeId` changed mid-call | `client.rs` | rediscover, retry once, schedule re-probe | — |
| row-level drift | `schema.rs` | drop row, `Stats.dropped[method]` +1, `Stats.first_drop[method]` = first `RowDrop { key, expected, got }` (logged by caller) | unchanged |
| `truncated` / omitted hosts; `workerList` page cap | `schema.rs`; `reader.rs` | `Partial` | `Degraded` (partial list) |

Screen 12 mapping (W4 renders, P5 serves): `Connected` -> card "Connected"; `Degraded` -> "Connected" + warning banner listing CLI-routed/off methods and partial sections; `Unsupported` -> "Not supported" with app version and methods; `Unavailable` -> "Not reachable", "No answer since <since>", last good read age, rows from last snapshot (frame `12 System status · Orca disconnected`).

## CLI fallback cost (R5.10)

Per read (architecture §7, dashboard §2): socket 0.2-51 ms wall, ~0 CPU of ours. CLI macOS 215-244 ms wall, ~130 ms CPU, ~94 MB peak RSS in a child; Windows ~410 ms wall, ~320 ms CPU, ~125 MB.

Foreman decision (design gate): a fully CLI-routed reader (every user lands there when an Orca update changes the socket protocol, until Pernix updates) must cost at most 0.5 % of a core sustained on macOS and Windows. Budget = 0.3 s CPU per minute. Windows (~320 ms CPU per read) is binding: <= 0.94 spawns/min. Floors are per method, the same watched or unwatched (watched is the worst case), and apply to every `Cli`-routed method whether one or all are routed. Bands, T1 gates and `read_now` never shorten a floor. A CLI-routed paged read takes one page per floor slot (cursor kept for the next slot).

| CLI-mode floor | Method | spawns/min |
|---|---|---|
| 300 s | `terminal.list`, `worktree.ps`, `orchestration.workerList` | 3 x 0.2 = 0.6 |
| 600 s | `orchestration.inbox` (T1 gate is moot at these floors), `orchestration.runList` | 2 x 0.1 = 0.2 |
| 1800 s | `repo.list`, `project.list`, `status` (CLI liveness while the socket is down; socket itself retried free every 60 s) | 3 x 0.033 = 0.1 |
| | **total, fully CLI-routed** | **0.9** |

| Case | spawns/min | macOS CPU (x 130 ms) | Windows CPU (x 320 ms) |
|---|---|---|---|
| fully CLI-routed (above) | 0.9 | 117 ms/min = 0.20 % of a core | 288 ms/min = 0.48 % |
| Orca crashed, stale discovery file (DD8, socket down, CLI says not reachable) | 0.5 (1 per 120 s) | 0.11 % | 0.27 % |
| Orca closed (no discovery file) | 0 | 0 | 0 |

Accepted staleness while CLI-routed: terminals, agent state (blocked/working) and dispatches up to 5 min old, inbox and runs up to 10 min, repos and projects up to 30 min. Liveness on the board shows that age (screen 8 notes "shows its age"); screen 12 shows it per section (below).

Data age for screen 12: every `Section` carries `read_at` (caller clock of the read its rows came from) and `path`. `Reader::ages(&self, now_ms) -> [(Sections, Path, Option<u64>); 9]` (a `Copy` array, no allocation) gives per-section path and age in ms since the last successful read, unchanged reads included (`None` = never read); P5 serves it beside `OrcaState`, W4 renders "data age" per section on the Orca card when any section is CLI-routed or older than twice its tier cadence. `OrcaState::Degraded.cli` lists each routed method with its reason and floor (`(Method, Reason, floor_s)`), so the card can say "CLI fallback: updates every 5 min".

Measurement: these figures multiply architecture §7 per-read CPU by spawns/min. The implementation measures the real figure on this host (`tests/perf.rs` counts spawns/min of a fully CLI-routed reader against the fake CLI over a scripted clock; the fixture-recording task times the CPU of one real `orca` read per CLI-capable method) and records both as a record-only amendment here. Still far above the 0.15 % daemon budget: degraded mode is visible, never silent. Reported via `OrcaState::Degraded.cli` (screen 12) and `Stats { cli_spawns, cli_wall_ms_total, cli_last: [(Method, wall_ms)] }` (P14 footer). Single-flight is structural: one thread, sequential calls.

CLI child: `Command::new(resolved).args(table argv).env_clear().envs(cli_env).stdin(null).stdout(piped).stderr(null)`, Windows `creation_flags(CREATE_NO_WINDOW)` (`std::os::windows::process::CommandExt`, no windows-sys). `cli_env` default: unix `PATH HOME TMPDIR`; Windows `PATH APPDATA LOCALAPPDATA USERPROFILE SystemRoot TEMP TMP`; plus `ORCA_USER_DATA_PATH` = the user-data dir the reader resolved, always. No caller-identity vars, so `worker-list` never narrows to one run (dashboard AR-7). Stdout read on a `std::thread::scope` thread into a buffer capped at 16 MiB; parent polls `try_wait` every 10 ms to the 15 s deadline, then `kill` + `wait`. Envelope parsed by `json.rs`. Exit status ignored when an envelope parses. `rejectsFull` -> rerun without `--full`, set `no_full` until re-probe. The fixture-recording task verifies `cli_env` suffices for the real macOS CLI.

## Performance and allocations (K18, R9)

Unchanged healthy tick, per call: connect (stack `sockaddr_un` / cached UTF-16 + reused event), request into reused `Vec`, read into reused `Vec`, scanner on spans, `DefaultHasher` on spans, hashes into reused `Vec<u64>`, `sort_unstable`, slice compare, schedule arithmetic: **0 heap allocations**. Changed tick: allocations = new rows of changed sections (one `Box<str>` per kept string, one `Arc<[T]>` and one sorted-hash `Arc<[u64]>` per section, one `Arc<Snapshot>`), plus `OrcaState` rebuild only when the state changes. Bound: `<= 2 + Σ_changed (rows × kept string fields + 1 + 1)`; asserted in `tests/alloc.rs` for one changed terminal row (exact count).

Not zero (documented, not per unchanged tick): `Reader::new`, discovery (file read, token, endpoint), response buffer growth past high-water mark (<= 4 per process), CLI calls, error paths (`ReadError` messages), `Remote` code/message copies.

CPU estimate for an unchanged T0 at fixture sizes (~41 KB scanned + hashed, 2-3 syscalls/call): ~0.1-0.2 ms -> 0.005-0.01 % of a core at the 2 s band. The alloc and perf task measures median tick on this host against the fake (`tests/perf.rs`, prints, not gating) and records the figure in the PR body and a record-only amendment here.

## Error Handling

```rust
pub struct ReadError { pub method: Method, pub path: Path, pub kind: ErrorKind }
pub enum ErrorKind {
    NotAllowed,                                   // from_name only (DD9)
    Discovery(Reason), Connect(io::ErrorKind), Timeout, TooLarge { cap: u32 },
    Protocol(ProtocolReason),                     // NotJson | IdMismatch | Envelope | Eof | Utf8 (malformed bytes)
    Remote { code: Box<str>, message: Box<str> }, // message token-scrubbed, capped
    Shape { path: Box<str>, expected: JsonType, got: JsonType }, // path like "terminals[3].handle"; also depth > 64,
                                                  // string/number/row caps (got = TooDeep | TooLong | TooMany)
    CliNotFound, CliSpawn(io::ErrorKind), CliTimeout, CliTooLarge, CliBadOutput,
}
```

`ReadError` never surfaces as a panic or a `Result` from `tick`; it updates `Route` and `OrcaState` and is kept as `Reader::last_error(method)` for logs. `Shape.path` built only on failure.

### Error scenarios
1. **Orca closed.** Discovery missing -> `Unavailable(DiscoveryMissing)`, backoff 2..120 s, 0 spawns. Board: liveness frozen with age (screen 12 notes).
2. **Orca restarted.** Connect fails or token rejected or `_meta.runtimeId` differs -> rediscover, retry once, re-probe. No state flap when the retry succeeds.
3. **Orca upgrade drops a field.** Row drops (O/W) or `Shape` (R) -> CLI route -> `Degraded`; CLI also drifted -> `Unsupported`. Last good section kept with age (R7.7).
4. **Concise CLI view** (1.4.257 without `--full`): `runList` rows lack `coordinator_handle` -> `Shape` -> evidence the CLI path needs `--full` (always passed; 1.4.224 rejects it -> rerun without).
5. **terminal.show fails** (no CLI path): off 60 s, listed in `Degraded.off`, `blocked` stays from `ps` or `None`.
6. **Hung runtime.** Per-call deadline (5/10 s) -> `Timeout`; 3 in a row -> CLI route; socket retried after 60 s.
7. **Huge or hostile response.** 16 MiB line cap -> `TooLarge` (transport, buffer shrunk); depth > 64, string, number and 10,000-row caps -> `Shape` (method routed like any shape drift); malformed bytes -> `Protocol`. Scanner never panics (DD2).
8. **CLI missing under launchd.** `CliNotFound` -> method `off` (socket shape OK case: irrelevant); with socket shape failure -> `Unsupported`.

## Fixtures and recording (R10)

Layout `tests/fixtures/orca/`:

```text
1.4.259/manifest.json              {appVersion, recordedAt, host_os, params per method, sanitizer version}
1.4.259/<method>.json              sanitized socket `result` (terminal.show: {handle: result})
1.4.259/cli/<method>.json          sanitized CLI stdout envelope, with --full where the table passes it
1.4.259/cli/<method>.concise.json  runList, workerList, inbox without --full (drift)
drift/ps-no-agentwait.json         ps rows stripped of agentWait/programStatus (1.4.224 shape, synthesized from 1.4.259)
drift/worker-null-dispatch.json    one row dispatchId null
drift/worker-after-restart.json    terminalState + agentTerminalHandle + resource null
drift/terminal-placeholder.json    tabId "pty:<id>::<path>@@<hash>", orphaned true, recordedPaneKey
drift/truncated.json               terminal.list truncated:true, totalCount, hostScope.omittedHostIds
drift/wrong-type.json              terminals[0].connected as string; repos as object
drift/error-*.json                 envelope ok:false (method_not_found, unauthorized, terminal_handle_stale)
drift/keepalive.ndjson             two keepalive lines then result
drift/cli-rejects-full.txt         `invalid_argument: Unknown flag --full ...` envelope
denylist.json                      {salt, hashes: hex(sha256(salt+value))} of every real value mapped
```

Recorder `record-orca-fixtures` (fixture-recording task only, human's Mac): resolves discovery like the reader, calls each table method via `Method::from_name` (read-only by DD9; `terminal.show` for up to 5 handles from `terminal.list`; `workerList` all pages; `runList` first page), runs the table CLI argv with and without `--full`, writes raw output only under `$TMPDIR/pernix-orca-raw-<pid>/` (outside repo), sanitizes in memory with `serde_json::Value` (feature `record`), writes sanitized files, deletes the raw dir. Aborts writing if any real value's salted hash survives.

Sanitizer (stable placeholders, one mapping table per run so joins hold):
- Free text replaced wholesale: `conversationName preview title prompt toolName toolInput lastAssistantMessage taskTitle displayName comment objective subject body payload message`.
- Home prefix -> `/h/u` (Windows `X:\h\u`), then each path segment below it -> `seg-N`; repo display names -> `repo-N`; branches -> `refs/heads/branch-N`; composite ids (`<repoId>::<path>`, `<...>@@<hash>`, `endpointIncarnation`) mapped part by part, opaque hash kept.
- Handles (`handle from_handle to_handle agentTerminalHandle terminalHandle coordinator_handle`) -> `term_00000000-0000-4000-8000-<12-hex counter>` (UUID-shaped, passes R3.4).
- Identifying objects (`gitRemoteIdentity linkedPR linkedIssue linkedLinearIssue linkedGitLabMR linkedGitLabIssue upstream repoIcon providerIdentity`) leaf-mapped; `linkedItems` takes the normal walk (it holds `paneKey`); `url` leaves anywhere -> `url-N`; `gitUsername machineName` -> `user-N`, `host-N`; cursors -> `cursor-N` (fake hands them back verbatim).
- `capabilities` arrays emptied (not relied on).
- Token-like (`sanitize::token_like`, one fn shared by recorder and fixture check): any remaining string >= 24 chars of `[A-Za-z0-9_+/=-]` that is not an allowed id shape (UUID, `term_` + UUID, `run_`/`ctx_`/`task_`/`msg_`/`wtr_` + hex), not a lowercase identifier (at least one `_ . -` separator, every piece lowercase letters, `v` + digits, or <= 3 digits) and not a sanitizer placeholder -> `token-N`.
- Kept: random ids (run, dispatch, task, msg, tab/leaf UUIDs), enums, numbers, booleans.

Fixture check `tests/fixtures.rs` (every CI run, R10.7): fails on `/Users/`, `/home/`, `C:\Users\` (case-insensitive), `authToken`, the current `USER`/`USERNAME` (when >= 3 chars) at non-alphanumeric boundaries (`sanitize::user_hits`), any token-like string per `sanitize::token_like` (included via `#[path]`), or any string whose salted hash is in `denylist.json` (dev-dep `sha2`).

## Fake runtime and fake CLI (R10.1-R10.3)

- `FakeRuntime::start(fixtures: &Path) -> FakeRuntime` creates a temp user-data dir, writes `orca-runtime.json` (`runtimeId`, random `authToken`, transport `unix` socket `<tmp>/o.sock` or `named-pipe` `\\.\pipe\pernix-fake-<pid>-<n>`), spawns one server thread. Server parses the request line with `json.rs` (no serde), checks token, answers with the scripted reply or the version's fixture wrapped in an envelope with the current `runtimeId`. Records every `(method, params)` in `calls()`.
- `Script` per method, FIFO, then default fixture: `Fixture(path)`, `Bytes(raw line)`, `Error { code, message }`, `Delay(ms)`, `Keepalives(n)`, `CloseMid`, `WrongId`, `NotJson`. Global: `set_runtime_id`, `set_app_version` (patched into `status.get`), `reject_token`, `stop`/`resume`, `rewrite_discovery`.
- Windows server: `CreateNamedPipeW` (byte mode, `PIPE_UNLIMITED_INSTANCES`, default DACL), blocking `ConnectNamedPipe`/`ReadFile`/`WriteFile` on the server thread; `stop` connects a dummy client to unblock.
- Fake CLI `src/bin/fake-orca.rs`, built for tests via self dev-dependency `pernix-orca = { path = ".", features = ["fake"] }`: tests copy `CARGO_BIN_EXE_fake-orca` into `<tmp>/bin/orca[.exe]` beside `fake-orca.cfg` (lines `argv<TAB>fixture-path<TAB>exit`, `reject-full`, `sleep-ms`); it appends `argv` and env names to `fake-orca.log` and prints the fixture. Unknown argv -> exit 2, logged (R3.2 test reads the log). If `required-features` does not activate through the self dev-dep on some toolchain, drop `required-features` (bin is std-only, ~80 lines).

## Testing Strategy

All tests: scratch `HOME`/`USERPROFILE`, child env cleared, no `ORCA_*`/`CLAUDE_CONFIG_DIR`, never real `orca`/`claude`/`agy`/`opencode`, no live socket (P1 R5.3, R5.4; R10.8). `Config` always explicit; `Config::from_env` tested with a fake env map only.

### Unit Testing (`src/`)
- `json.rs` table: escapes, surrogate pairs, lone surrogates, numbers, depth 64 ok / 65 -> `Shape`, string and number caps -> `Shape`, invalid UTF-8, trailing garbage -> `Protocol`.
- `json.rs` robustness (proptest, DD2 a): arbitrary byte vectors (0-64 KiB) and mutations of every fixture (byte flip, insert, delete, truncate, duplicate a span) through scanner, every schema pass and `unescape`: never panics (test fails on panic), every result is `Ok` or a typed error; runs under `cargo test` on 3 OSes (bounds are checked by safe indexing, so out-of-bounds would panic and fail the test).
- `json.rs` differential vs `serde_json::from_slice::<Value>` (dev-dep, DD2): generated documents with every escape form, surrogate pairs, numbers at the limits (`i64::MIN`, `i64::MAX`, `u64::MAX`, `-0`, exponents, 32-byte tokens), duplicate keys, nesting to 64: accept/reject agreement (inputs past our caps excluded and asserted `Shape`), unescaped string equality, `i64` value equality. Duplicate keys: serde_json `Value` keeps the last; our schema pass rejects a duplicate kept key (row drop or `Shape`) and ignores duplicate unknown keys; the test asserts exactly that.
- `schema.rs`: per method R/W/O cases from fixtures; caps; duplicate keys; order-insensitive section hash; build pass == expected rows.
- `discovery.rs`: platform paths (darwin/win32/linux, `XDG_CONFIG_HOME`, override), missing/invalid/no transport/legacy `transport`, `websocket` ignored, untrusted dir (temp dir chmod 0o755).
- `method.rs`: R3.5/R3.2 — `Method::ALL` socket names == exactly the 9 table names; no name contains `check`, `ack`, `markRead`, `take`; no CLI argv element equals `check` or starts with `--ack`; `from_name("orchestration.check")` -> `NotAllowed`.
- `schedule.rs`: bands, rungs, gates, T1 show gate, backoff sequence, CLI-mode floors (300/600/1800 s, not shortened by band, gate or `read_now`; fully CLI-routed spawns/min <= 0.94 over a simulated hour), `read_now` rate limit, re-probe marks all due.
- `route.rs`: transition table (3 transport failures, shape, 60 s socket retry, re-probe clear, show off 60 s) and every `OrcaState` derivation; `Display`/`Debug` contain no token.
- `cli.rs`: argv per method (+`--full`, `--cursor=`), `rejectsFull`, PATH scan (temp dirs, `orca.exe` only on Windows), macOS app path order.

### Integration Testing (`tests/`, against `FakeRuntime` + fake CLI)
- `reader.rs`: every method on 1.4.259 fixtures -> expected snapshot; keepalive; `Timeout`; `CloseMid`; `WrongId`; `TooLarge` + buffer shrink; token rejected -> rediscover; `runtimeId` change -> re-probe; `appVersion` change -> re-probe; miss codes; partial; drift fixtures -> drops and states.
- `cli.rs`: shape drift -> CLI route -> `Degraded`; CLI shape drift -> `Unsupported`; `--full` rejected -> rerun without; CLI timeout kill (fake `sleep-ms`); output cap; logged env == `cli_env` names only; socket down + CLI reachable -> all CLI; discovery missing -> 0 spawns; stale file -> 1 CLI probe per backoff step (scripted clock); healthy run -> 0 spawns (R5.8).
- `allowlist.rs`: full scripted session; fake `calls()` and fake CLI log contain only table methods/argv (R3.2, R3.5).
- `fixtures.rs`: sanitization check (R10.7).
- `alloc.rs`: counting allocator (thread-local): warm-up 3 ticks, then 100 unchanged ticks covering T0, T1 (ps fixture without `agentWait`, so gated `terminal.show` runs), T2, T2r, T2b, `status.get`: 0 allocs, 0 reallocs (R9.1, R9.2); one changed terminal row: exact bound. Runs on macOS, Linux, Windows CI (R9.3).
- `perf.rs`: median unchanged tick time, printed, not gating.

### End-to-End Testing
- None in CI against live Orca (forbidden). The fixture-recording task is the only live contact: records and also runs one read-only `Reader` session (100 ticks, healthy) against the live runtime, reporting state `Connected`, 0 spawns and the per-tick time, in its task report only.

## Dependencies (K18, R9.6)

| Crate | Version | Features | Kind | Why | Rejected |
|---|---|---|---|---|---|
| `windows-sys` | `=0.61.2` (implementation pins newest 0.61.x, MSRV-checked) | `Win32_Foundation`, `Win32_Storage_FileSystem`, `Win32_System_IO`, `Win32_System_Pipes`, `Win32_System_Threading`; default off | `[target.'cfg(windows)'.dependencies]` | overlapped pipe I/O with deadline, no alloc per connect (DD6); fake pipe server | std `File` (no timeout, UTF-16 alloc per open), tokio `named_pipe` (alloc per open, runtime) |
| `serde_json` | workspace `=1.0.154` | `std` (+ `serde` workspace for `Value`) | optional, feature `record`; dev-dep | recorder sanitizer tree; differential scanner tests | on the tick path (DD2) |
| `sha2` | workspace `=0.11.1` | none | optional (`record`), dev-dep | denylist hashes | — |
| `proptest` | workspace `=1.12.0` | `std` | dev-dep | scanner differential, schema properties | — |

Root `Cargo.toml` `[workspace.dependencies]` gains `windows-sys` with its one-line reason. `pernix-model`, `pernix-rules` untouched; `deny-pure.toml` green. Not used by P4 although P1's informative table listed them: `tokio`, `bytes`, `ahash`/`foldhash` (DD1, DD3, DD4).

## Amendments to merged specs (record)

- **Requirements R2.1** "fresh numeric id": sent as a JSON string `"p<counter>"`; Orca's envelope schema requires `id: string` (`runtime-rpc-envelope.js`). Same intent.
- **Requirements R2.7**: enforced by the `Method` enum; `NotAllowed` only from `Method::from_name` (DD9).
- **Requirements R7.3**: inbox `from`/`to` are Orca `from_handle`/`to_handle`; runs carry no parent field in 1.4.224/1.4.244 rows, so `Run` has none (foreman resolution joins `workers` -> `runs` in P5).
- **Requirements R5.6** (foreman decision, design gate): CLI-routed methods use per-method floors of 300 s (`terminal.list`, `worktree.ps`, `workerList`), 600 s (`inbox`, `runList`) and 1800 s (`repo.list`, `project.list`, CLI `status`), watched and unwatched alike, replacing 20 s watched / 60 s unwatched, so a fully CLI-routed reader costs <= 0.5 % of a core (CLI fallback cost). "At most every" still holds; the R6.3/R6.4 cadences do not apply to `Cli`-routed methods.
- **Requirements R9.6 / P1 informative table**: tick path uses own scanner, not serde (DD2); serde_json only in `record` feature and dev.
- **P1 design D4**: unchanged; `pernix-orca` spawns from `cli.rs` only.
- **Record-only (closeout, shipped contract; no requirement changes):**
  - **R4.7 string caps**: `tabId`, `paneKey`, `parentPaneKey`, `recordedPaneKey` use the 4096 path cap, not 256, because a placeholder `tabId` embeds a path.
  - **R10 sanitizer v2** (`sanitize::VERSION = 2`): token-like = >= 24 chars of `[A-Za-z0-9_+/=-]`, not an allowed id shape, not a lowercase identifier (at least one `_ . -` separator, every piece lowercase letters, `v` + digits, or <= 3 digits), not a sanitizer placeholder; one shared fn `sanitize::token_like` used by the recorder and `tests/fixtures.rs`. The user name matches only at non-alphanumeric boundaries (`sanitize::user_hits`). `capabilities` arrays emptied (not relied on); `conversationName` is free text; `url` leaves are identifying anywhere; `linkedItems` takes the normal walk.
  - **Data age**: `Snapshot::ages` removed. `Reader::ages(now_ms)` returns, per section, its path and its age in ms since the last successful read (advances on unchanged reads, `None` = never read) as a `Copy` array. `Section.read_at` = read time of the data the section holds. `Section.hashes` is `Arc<[u64]>`.
  - **R9 changed-tick bound**: + 1 allocation per changed section for the sorted-hash `Arc`. Measured 164 allocations for one changed terminal row with 22 rows (= bound), plus 4 reallocations from row `Vec` growth.
  - **Measured figures**: unchanged tick 0 allocations, 0 reallocations over 100 ticks covering every tier and the gated `terminal.show`. Release median unchanged tick on the fake 191-262 us (p90 ~1.1-1.4 ms). Fully CLI-routed reader 0.900 spawns/min (54/h). Live Orca 1.4.259 session: `Degraded` (partial: one omitted SSH host), 0 CLI spawns, 0 dropped rows, median forced tick 89.6 ms. Real `orca` CLI per read on this Mac, wall ms / CPU s: `terminal list` 250/0.11, inbox 196/0.10, `worktree ps` 221/0.11, `worker-list` 641/0.11, `run-list` 222/0.09, `repo list` 189/0.10, `project list` 182/0.10, `status` 184/0.21. Fully CLI-routed on macOS: ~0.9 spawns/min x ~0.11 s = ~0.17 % of a core. The Windows estimate (0.48 %) is unchanged and not measured.
  - **CLI spawn**: `Command::spawn` is retried on `ExecutableFileBusy` (Linux ETXTBSY) up to 5 times, 10 ms apart, inside the call deadline. CI runs `cargo test -p pernix-orca --all-features`.
  - **R5.3 socket retry mid CLI cursor**: the 60 s socket retry runs while a paged method is mid CLI cursor. Failure keeps the CLI cursor; success rereads from page 1 on the socket.
  - **R1.3 discovery**: a transport kind for the other platform -> `NoLocalTransport`.
  - **R5.9 CLI child env**: the CLI child always gets `ORCA_USER_DATA_PATH` = the dir the reader resolved, so it reads the same runtime as the socket. `Discovery.via_env` is removed.
  - **R4.2 row drops**: `Stats.first_drop: [Option<RowDrop>; Method::COUNT]` beside `Stats.dropped` holds the first drop per method (`RowDrop { key, expected, got }`: innermost field key, expected and actual JSON type) for the caller's log.
  - **Module visibility**: `cli`, `client` and `discovery` are `pub` only with the `fake` or `record` feature, private otherwise. CI runs `cargo clippy -p pernix-orca --all-targets --all-features` and `cargo clippy -p pernix-orca --lib` (no features, no dev targets) with `-D warnings`.
  - **Tick flow step 4 `runList`**: a full re-read (start, re-probe) replaces the runs section only when it reached the last page, so runs deleted in Orca go; one the 20-page cap stops merges like an incremental read. The page cap is checked per page, so a re-probe raised by a page finishes that read as a full one.
  - **R8.4 `workerList` page cap**: the 20-page cap hit with `hasMore` still true sets `Partial { shown, total: None, omitted_hosts: 0 }` on the workers section, listed in `OrcaState::Degraded.partial` like `terminal.list` and `worktree.ps`.
  - **R3.4 `terminal.show`**: an agent terminal whose handle is not sendable is skipped, like a miss; the method stays on.
  - **R8.2 off methods**: a method switched off is listed in `Degraded.off` only until `off_until`; the expiry raises `state_changed`.
  - **CLI error scrub**: the client keeps the token of the last good discovery, so CLI `Remote` messages stay scrubbed after a failed rediscovery.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-17-platform-skeleton/` (D2, D4, lint table), `docs/specs/2026-11-17-model-rules/` (`Observations`, `Liveness`), `docs/specs/2026-11-17-store/` (repo roots, alloc test pattern)
- Architecture: `claude-marketplace/.orca-spec-foreman/pernix/research/architecture.md` §7, §9, §11, §16 R1; `claude-marketplace/docs/architecture/orca-dashboard.md` §2, §3.1, §4, §6, §8.1
- Design screens: `design/screens/system/` page `12 System status`; `design/screens/item/build/p8_assign.py` liveness notes
