---
status: approved
createdAt: 2026-11-21T15:47:16Z
updatedAt: 2026-11-21T19:43:05Z
approvedAt: 2026-11-21T15:57:33Z
---

# Design: Engine and API

**Spec ID:** 2026-11-21-engine-api
**Requirements:** [requirements.md](./requirements.md)

## Overview

`pernixd` = one process, four execution contexts:

1. **Async runtime**: tokio `current_thread`. Accept loops for UI (TCP) and CLI (unix socket / named pipe), hyper HTTP/1.1, axum `Router`, SSE bodies, schedule timer. Never blocks on git or disk beyond small reads.
2. **Blocking pool**: `max_blocking_threads(2)`. Runs every `Core` operation (command path, board/item reads, uploads, commit, merge fold-back) under one `std::sync::Mutex<Core>`.
3. **Net thread**: one OS thread, FIFO of `FetchJob` / `PushJob` (owned, no `Repo` borrow, P3 D2). A 120 s network stall never holds the core lock or a pool thread.
4. **Orca thread**: one OS thread owns `pernix_orca::Reader`, loops `park_timeout(next_due - now) -> tick(now)`, publishes `Arc<Published>` only on change.

`Core` (in `pernix-engine`) owns open `Repo`s, the `Index`, per-item derived data, the event log, own logins and config. Every write = verify actor -> channel table -> load -> `pernix_rules::apply|create` -> `Repo::save|create` -> `Index::put` -> events. `Core` holds no `Item` cache: a failed save drops the loaded `Item`, so memory equals disk by construction (R1.5).

Wire types (requests, responses, events, errors) live in `pernix-model::wire` with serde derives (P1 D1 crate table: model holds wire DTOs). TS types are generated from them by `ts-rs` behind model feature `ts`, enabled only by a test.

## Code Reuse Analysis

### Existing Components to Leverage
- **P2 `pernix-rules`**: `apply`, `create`, `Board`, `Ctx`, `Stamp`, `moves`, `flags`, `counts_toward_cap`, `turn`, `roles`. Engine adds no rule. `RuleError` / `PreconditionReport` returned as data.
- **P2 `pernix-model`**: every command and value type; `Via` (`Ui | Cli | Verbal | AutoApprove`) maps from channel; `IMAGE_MAX`, `FILE_MAX`, `MediaType`, `Note`, `Submission`, `LineRange`.
- **P3 `pernix-store`**: `Repo::{open, load, stage, create, save, open_attachment, seal_check, due, commit, fetch_job, merge_fetched, push_job, record_push, set_push}`, `Index::{scan, verify_seals, refresh, put, get, index, repo_key, project, name}`, `Outcome`, `StoreError` (reports and errors), `DefaultPolicy`, `GitEnv`, `tests/support::Scratch` pattern, counting allocator `tests/alloc.rs`.
- **P4 `pernix-orca`**: `Reader::{new, set_watched, read_now, next_due, tick, snapshot, state, ages, stats}`, `Snapshot` sections (`terminals`, `runs`, `workers`, `repos`, `projects`), `OrcaState`, `Sections`, `Path`, `fake::FakeRuntime`, `bin/fake-orca`.
- **P1**: crate layers and edges (no new edge), lint table (`unsafe_code = "deny"`, local `#![allow]` with reason), `deny-pure.toml`, test hygiene helper of `crates/pernix-daemon/tests/version.rs`, CI legs on 3 OSes.
- **orca-dashboard** (claude-marketplace `docs/architecture/orca-dashboard.md`): §9.1 identity set, §9.2 `foreman_of`, §9.3 rules a/b, §11 page token + `HttpOnly; SameSite=Strict` cookie + Host check. Ported as rules, not code.
- **tokio** `UnixStream::peer_cred()`: peer pid (`SO_PEERCRED` Linux, `LOCAL_PEEREPID` macOS in tokio 1.54) with no own unsafe on unix sockets.

### Integration Points
- **P6 CLI**: links `pernix-model` (`wire`, commands) only (P1 D1). Sends `X-Pernix-Token`, `Idempotency-Key`, optional `X-Pernix-Terminal` claim; maps the route table below 1:1; resolves logins with `gh` in its own process and calls the login routes (ruling Q1 b).
- **P7 watch**: consumes `wire::Event` (identity, channel), the `seen` identity sets, adds a CLI-listener stream and durable cursors. Draft-note audience rule (R3.9) carries over.
- **P8 svc**: may replace `DataDir::default()` with platform paths and set `startsAtLogin`.
- **P10**: mounts the SPA under the same UI listener; P5 headers already set CSP.
- **P11**: fills `Observations` liveness/dispatch from the published snapshot; reuses `TermIndex` (below).
- **W1-W4**: consume `web/src/api/*.ts`, `/api/events` SSE, `/api/session` exchange.

## Architecture

```mermaid
graph TD
  subgraph pernixd [pernix-daemon: main, wiring]
    RT[tokio current_thread]
    BP[blocking pool x2]
    NT[net thread]
    OT[orca thread]
  end
  subgraph api [pernix-api]
    L[listen.rs: TCP, unix, pipe accept loops]
    A[auth.rs: cli token, open token, sessions, Host/Origin]
    P[peer/: pid -> ancestry classify]
    R[routes.rs: axum Router]
    S[sse.rs]
    M[markdown.rs: pulldown-cmark + sanitize + line spans + cache]
    U[upload.rs: caps, magic bytes]
  end
  subgraph engine [pernix-engine]
    C[core.rs: Core, command path]
    B[board.rs: IndexBoard impl Board]
    V[verify.rs: TermIndex, rules a/b, foreman]
    CH[channels.rs: CHANNELS table]
    E[events.rs: EventLog ring + broadcast]
    K[kind.rs: Op -> EventKind]
    D[derived.rs: flags, gates, seen ids]
    SC[sched.rs: per-repo due, pure]
    ST[status.rs: System status]
    LG[logins.rs, roots.rs: data-dir files]
  end
  RT --> L --> A --> R
  L --> P
  R --> S & M & U
  R -->|spawn_blocking| C
  C --> B & V & CH & E & D & LG
  C --> store[pernix-store]
  C --> rules[pernix-rules]
  OT --> orca[pernix-orca Reader] -->|Arc Published| V & ST
  RT --> SC -->|due| BP & NT
  NT -->|FetchResult/PushResult| C
```

Command path (one mutating request):

```mermaid
sequenceDiagram
  participant H as hyper conn (runtime)
  participant A as auth + peer
  participant C as Core (blocking pool, lock)
  participant R as pernix-rules
  participant S as Repo
  participant E as EventLog
  H->>A: headers, ConnInfo{listener, peer pid}
  A->>A: session | cli token; actor + channel (verify.rs / peer/)
  H->>C: spawn_blocking(cmd, actor, channel, key)
  C->>C: CHANNELS[tag].contains(channel) else ChannelNotAllowed
  C->>S: load(id)
  C->>R: apply(&mut item, cmd, actor, Ctx{now, entropy, board, cap, channel})
  R-->>C: Applied | RuleError (item untouched)
  C->>S: save(&item, now) (update-index journal)
  S-->>C: Ok | StoreError (drop item)
  C->>C: Index::put, derived refresh, seen ids
  C->>E: append events (encode once)
  C-->>H: wire::Applied JSON
```

### Design decisions

- **DE1 One core lock, blocking pool of 2.** All store and index work is serialized by `Mutex<Core>`. Commands on different repos may not run concurrently (R1.7 "MAY"): one index spans all repos and a save is ~7-15 ms (one `update-index` spawn, P3), so a lock per repo buys little and costs index sharding. Merge fold-back (`merge_fetched`, several git spawns) holds the lock; the network part does not (net thread). Reads take the lock too: board read is ~1 ms (below), no reader starves.
- **DE2 No item cache.** `Repo::load` per command (one item dir, KBs; store keeps `Persisted` hashes, D6). Rejected: in-memory `Item` map (~10 MB at 10^3 items with histories, and R1.5 would need rollback logic).
- **DE3 Warm pass before readiness.** After `Index::scan`, `Core` loads every readable item once (sequential, buffers reused by the store) to build: `Derived { gates: Option<[DocGate; 3]>, flags: FlagSet, seen: Box<[u64]> }` per item and `creates: HashMap<IdemKey, ItemId>` (key of each item's `Created` event). Then listeners answer; `verify_seals` runs after (P3 NFR). Needed because `pernix_rules::flags` takes `&Item` (board entries need flags, R2.5), merge-arrived events need the set of known identities (R3.1), and create retries need the key map across restarts (R1.6; P2 replay scan covers only existing items). Budget: 300 items < 300 ms release, measured by `perf.rs`.
- **DE4 Derived refresh rules.** On save or merge of item X: recompute X. On X status change: recompute items whose `deps` name X (reverse scan of index `deps`, borrowed) and, when `counts_toward_cap` changed, every Planned item of X's repo (Blocked: Capacity). On `verify_seals` or seal change: recompute that item's Tampered flag. Each recompute = one `Repo::load` + `flags()`. Rejected: computing flags on every board read (300 loads per read).
- **DE5 Event identity hash.** `seen` holds `fnv64(item id ‖ k ‖ group index)` sorted per item. Merge: `Outcome.changed` -> load -> walk history in file order, compute identities, emit events for hashes not in `seen`, then replace `seen`. History `seq` is never used (P3 D17). Collision (2^-64) would drop one live event; P7 durable cursors key on the full identity, not this hash.
- **DE6 Peer classification by environment ancestry, fail closed.** See Components `peer/`. The rule does not need the Orca terminal list to decide (env presence alone is "inside"); the list only names the terminal in the refusal reason. So it holds while Orca is unavailable (R4.8). Amended by `docs/specs/2026-12-02-agent-terminal-identity` R3: in-Orca `Human` now needs fresh Orca agent rows, so "does not need the Orca terminal list" holds only for refusals.
- **DE7 Channel through rules.** `Ctx` gains `channel: Channel`; `Stamp` copies it; `History::append` takes it. Fingerprint excludes it (P2 D9 is over command fields), so a retry from another channel replays. Store-made `lww` events use `Channel::System`.
- **DE8 Own accept loops, hyper `http1` + axum `Router` as service.** axum's `serve` does not cover named pipes and hides per-connection peer data. One generic loop per listener: accept -> build `ConnInfo { listener: Listener::Ui | Cli, peer: Option<u32> }` -> `hyper::server::conn::http1::Builder::serve_connection(TokioIo::new(io), router.with_state(conn))`. Rejected: `tower` `ServiceBuilder` per connection (alloc per layer per connection, same result).
- **DE9 Generic command route.** `POST /api/items/{id}/commands` with body = `CommandKind` (internally tagged `"kind"`), `POST /api/items` with `CreateItem`. Every `CommandKind` reachable by construction (R6.1); P6 parity test enumerates `CmdTag`. Rejected: one route per kind (60 handlers, same semantics).
- **DE10 Credential helpers: reset and re-add (ruling Q3 b).** Store network jobs append `-c credential.helper=` (git clears the helper list on an empty value; command-line config is read last, so every configured helper, URL-scoped included, is cleared), then `-c credential.<ctx>.helper=<h>` for each configured helper `h` not in `PROMPTING`, in config order. Details under Components `pernix-store` amendments.
- **DE11 Markdown: pulldown-cmark, no sanitizer crate** (P1 pin row). Raw HTML events become text events; trusted wrapper `Html` events are injected after sanitizing to carry line spans. Rejected: `ammonia` (html5ever tree, heavy alloc, needed only if raw HTML had to pass).
- **DE12 Session store as a file, key-bound.** `sessions` file holds `sha256(session_key ‖ session_id)` + last-used day. Replacing `session.key` invalidates all (R5.8). Restart keeps sessions. Rejected: in-memory only (design 13 "restart keeps sessions"), SQLite (P7 decides `state.db`).

## Components and Interfaces

### `pernix-model` (P5 amendments)

- `serde` normal dependency (workspace pin `=1.0.229`), `ts-rs` optional (feature `ts`). Amends P2 design "no third-party normal dependency" per P1 D1 (wire DTOs in model). `deny-pure.toml` unchanged (serde not banned).
- `Serialize`/`Deserialize` on command and value types (`Command*`, `CreateItem`, `MoveArgs`, `StartArgs`, `NewAttachment`, `NewPost`, enums, `LineRange`, `Waiver`, `CaseResult`, `Via`, `DocKind`, `Status`, ...). Hand impls (string form via existing `Display`/`parse`): `Id<K>`, `InlineStr<N>`, `GitSha`, `ContentHash` (`sha256:<hex>`), `Millis` (i64 ms number). Deserialize validates through P2 parsers; failures are `bad-request` with the `TextError`/`IdError`.
- `Serialize` on `RuleError`, `PreconditionReport`, `PreFailure`, `Pre`, `PreSet` (as list of names), `FlagSet` (array), `MoveOption`.
- `history.rs`: `pub enum Channel { Ui, CliHuman, CliTerminal, System, Unknown }` (1 B, kebab names `ui cli-human cli-terminal system unknown`); `Event.channel: Channel`; `History::append(at, actor, channel, key, fp, op)`. `size_of::<Event>() <= 128` stays asserted.
- `wire.rs` (new): DTOs below. All `#[derive(Serialize)]` (responses) or `Deserialize` (requests), `#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export_to = "web/src/api/"))]`. Views borrow (`&'a str`, `&'a [T]`) so responses serialize without copies.

### `pernix-rules` (P5 amendment)

`Ctx.channel: Channel`; `Stamp.channel`; `Stamp::push` and `transition.rs` call `History::append` with it. No rule reads it (channel policy is engine-side, R4.14). Tests: existing suites pass with `Channel::Ui` in their `Ctx` helper.

### `pernix-store` (P5 amendments)

| Change | Why |
|---|---|
| `history.jsonl` line gains `"ch":"<kebab>"` after `"a"`; missing `ch` loads as `Channel::Unknown`, never written | R4.12; pre-P5 lines exist only in fixtures, `Unknown` keeps them readable; golden fixtures regenerated |
| `lww` event written with `Channel::System` | R4.12 |
| `Index::source(ix) -> u16` (scan position of the holding repo) | engine maps item -> `Repo` slot |
| `Repo::sweep_staging(older_than: SystemTime) -> Result<usize, StoreError>` (wraps existing `attach::sweep`) | R9.4 periodic sweep; today only at open. Engine calls it hourly with `older_than = now - 24 h`: an upload stays usable for 24 h (a composer left open over a working day); a command that names a swept hash fails with `bad-request: upload-expired` and the client uploads again |
| `GitEnv` gains `credential_filter: bool` (default `true` in `RepoOpts` built by the engine) | DE10, R13.2 |
| `FetchJob::run` / `PushJob::run`: when the filter is on, first `git config --null --get-regexp '^credential\.(.+\.)?helper$'` (one spawn in the job thread), then the network command with the reset + re-add argv | DE10 |
| `StoreError::CredentialsNeeded { remote: Box<str>, op: GitOp, filtered: Box<[Box<str>]> }` returned instead of `AuthFailed` when auth failed and ≥ 1 helper was filtered | R13.3 typed state |

`PROMPTING` (`remote.rs`): one constant table, `pub const PROMPTING: &[Prompting]` with `struct Prompting { name: &'static str, matches: fn(&HelperCmd) -> bool }` (no `Bypass`, no `EnvSet`: human ruling th_45d54511f7 = O2, see Rulings). `HelperCmd` = the configured value parsed once: program basename (after stripping `git-credential-` and `.exe`; for `!` shell helpers the first shell word, quotes removed, basename taken) plus the remaining words. A helper matching an entry is dropped from the re-add list. Entries:

| `name` | Matches | Why |
|---|---|---|
| `osxkeychain` | basename `osxkeychain` | macOS Keychain access-control prompt when the item's ACL lacks the calling binary (e.g. after a git update) |
| `libsecret` | basename `libsecret` | keyring unlock dialog on Linux desktops |
| `gnome-keyring` | basename `gnome-keyring` | same |

`gh auth git-credential` is not prompting and is not listed: the daemon re-adds and uses it (human ruling th_45d54511f7 = O2). The residual risk that `gh` reading its token from the macOS Keychain raises a keychain dialog is accepted by the human. The filter reads the daemon's own environment only: no keychain access, no `gh` spawn, no gh config read (P3 R7.8). Not prompting under P3 env, so never listed: `store`, `cache`, `wincred` (no UI), `manager` / `manager-core` / `git-credential-manager` (honour `GCM_INTERACTIVE=never`). Unknown helpers are re-added (ruling Q3: disable helpers *known* to prompt); residual risk stated in Security.

Re-add keeps URL scoping: each configured entry `credential.<ctx>.helper=<h>` is re-emitted with the same `<ctx>` (empty ctx = `credential.helper`), so git's own urlmatch decides applicability; the store does not reimplement urlmatch. A config test on the CI git proves `-c credential.helper=` clears a URL-scoped helper set in a scratch global config (evidence for DE10); if a git version does not clear it, the job instead emits `-c credential.<ctx>.helper=` for every configured `<ctx>` before re-adding (same test covers both forms).

### `pernix-engine`

| File | Purpose |
|---|---|
| `core.rs` | `Core { repos: Vec<Slot>, index: Index, derived: HashMap<ItemId, Derived>, creates, log: EventLog, logins: Logins, cfg: Config }`; `Slot { repo: Option<Repo>, orca_id: Box<str>, path: PathBuf, state: RepoState, last: LastOps, reports: Ring<StoreError, 16> }`; `command`, `create`, `board`, `item`, `notes`, `stage`, `attachment`, `bind_login`, `set_logins`, `set_push`, `due`, `fold_fetch`, `fold_push`, `commit_due`, `sweep` |
| `board.rs` | `IndexBoard<'a> { index: &'a Index }` impl `pernix_rules::Board`; `running(repo)` counts entries with `repo == *repo && counts(e)` where `counts(e)` = active status, not report-only skips, `Who != Human` (same predicate as `counts_toward_cap`, checked by a property test against it on random items) |
| `verify.rs` | `TermIndex` (built once per terminals-section `Arc` change: handle -> row, pane key -> row or dup, recorded key -> row or dup); `verify_claim(&Claim, &Published, now: u64) -> Result<AgentActor, NotVerified>`; `roots: Box<[u64]>` = sorted hashes of run `coordinator_handle`s minus worker `agentTerminalHandle`s (per runs/workers change) |
| `channels.rs` | `CmdTag` (one per `CommandKind` variant + `Create`, exhaustive `fn tag(&CommandKind)`), `ChannelSet(u8)`, `pub const CHANNELS: [ChannelSet; CmdTag::COUNT] = [ChannelSet::ALL; ..]`; `check(table: &[ChannelSet], tag, ch) -> Result<(), ChannelNotAllowed>` |
| `events.rs` | `EventLog { boot: u64, next: u64, ring: VecDeque<Ev> (cap 2048), tx: broadcast::Sender<Ev> }`, `Ev { pos: u64, frame: Bytes, audience: Audience }` (`Audience::All | Author(ActorKey)`); `append(&Item, &Event, &Actor)`; `since(boot, pos) -> Replay | Resync` |
| `kind.rs` | `Op -> EventKind` table (below), summary writer (≤ 200 chars, CR/LF/TAB -> space, written into the frame) |
| `derived.rs` | DE3/DE4: `Derived`, warm pass, refresh triggers, `seen` merge diff (DE5) |
| `sched.rs` | pure: `next(&[Slot], now) -> Option<(Millis, SlotIx, Op)>` over `Repo::due` + staging sweep hourly (`older_than = now - 24 h`); single-flight flags per slot |
| `status.rs` | `SystemStatus` builder from `Core` + `Published` + daemon info (R15) |
| `logins.rs` | own-login set = union of open repos' `login()` + `<data>/logins` (one lowercase login per line, tmp + rename) |
| `roots.rs` | `<data>/repos`: last known `(orca repo id, path, kind)` lines (missing kind = `git`); used when Orca is not answering at start (R12.2) |
| `orca.rs` | `Published { snap: Arc<Snapshot>, state: OrcaState, paths: [(Sections, Path); 9], fresh: Arc<[AtomicU64; 9]>, terms: Arc<TermIndex>, at: u64 }`; `Shared { cur: RwLock<Arc<Published>>, watched: AtomicBool, read_now: AtomicBool, thread: Thread }`; `step(&mut Reader, &Shared, now) -> u64` (next wake) |
| `clock.rs` | `trait Clock { fn now(&self) -> Millis; fn mono_ms(&self) -> u64 }`, `trait Entropy { fn fill(&self, &mut [u8]) }`; real impls use `SystemTime`/`Instant` and `getrandom` |

Engine never spawns (P1 D4): no `std::process` import; enforced by a `grep`-style test over `crates/pernix-engine/src` and `crates/pernix-api/src` (fails on `std::process::Command`).

### `pernix-api`

| File | Purpose |
|---|---|
| `listen.rs` | `bind_ui(addr)`, `bind_cli(&DataDir)`, accept loops (DE8), UI rebind retry every 10 s on `AddrInUse` (R5.2) |
| `auth.rs` | `CliToken`, `OpenTokens` (in memory, ≤ 16 live, 60 s, one use), `Sessions` (DE12), Host/Origin checks, constant-time compare (`subtle`-free: xor fold over fixed 32 B) |
| `peer/mod.rs`, `peer/{macos,linux,windows}.rs` | `trait ProcInfo { fn uid(&self, pid) -> io::Result<u32>; fn parent(&self, pid) -> io::Result<Option<u32>>; fn orca_env(&self, pid) -> io::Result<Option<Box<str>>>; fn session_leader(&self, pid) -> io::Result<Option<u32>>; fn image(&self, pid) -> io::Result<Image> }` (`Image { basename, path: Option<Box<str>> }`); `classify(pid, me, &dyn ProcInfo, &OrcaHint { install_dir, running }, &TermIndex) -> PeerClass` |
| `routes.rs` | `Router` (table below), extractors `Who` (actor + channel), `Idem` |
| `sse.rs` | `/api/events` body: replay from ring, then `broadcast::Receiver`; keepalive `:\n\n` every 15 s; `Lagged` -> `event: resync` and close |
| `markdown.rs` | `render(src: &str, mode: Mode{ lines: bool, item: ItemId }) -> Arc<str>`; `Cache` (LRU by `sha256(src) ‖ mode`, cap 4 MiB of HTML) |
| `upload.rs` | body cap read, media from `Content-Type`, magic-byte check, `Core::stage` |
| `errors.rs` | `ApiError` -> status + `wire::Error` |
| `headers.rs` | CSP, nosniff, Referrer-Policy, X-Frame-Options, Cache-Control on every UI response (R5.10) |

#### Peer classification (R4.7-R4.11)

Peer pid: unix `tokio::net::UnixStream::peer_cred()?.pid()` (Linux `SO_PEERCRED`; macOS tokio uses `LOCAL_PEEREPID`, the effective pid, equal to `LOCAL_PEERPID` for every non-delegated socket; a delegated socket is an XPC case Pernix never uses). Windows: `GetNamedPipeClientProcessId(pipe handle)`. Missing pid -> `peer-unknown`.

Let `me` = the daemon's uid (Windows: the pipe's owner-only DACL already limits clients to the user). `classify(pid)`:

1. **Peer.** `uid(peer)` must equal `me` (tokio `peer_cred().uid()`; a root peer, e.g. `sudo pernix`, is refused), and the peer's own record and environment must be readable. Any failure on the peer itself -> `Unknown`.
2. **Walk.** `p = parent(peer), parent(p), ...`, at most 64 hops, stop at `p <= 1`. For each `p`: read `uid(p)` first (readable for every process: macOS `sysctl {CTL_KERN, KERN_PROC, KERN_PROC_PID, p}` (`kinfo_proc`), Linux real uid from `/proc/p/status`).
   - `uid(p) != me`, or `uid(p)` itself unreadable (`EPERM`) -> **boundary**: `p` is not evidence of either side. Linux: the walk ends. macOS: `p` is skipped (env never read) and the walk goes on. Typical: `/usr/bin/login` (root, setuid) between a Terminal.app / iTerm / Ghostty shell and the app.
   - `uid(p) == me` -> apply the Inside rules below to `p`. A same-uid `p` whose environment cannot be read (`EPERM` on a same-uid process) or vanishes mid-walk (`ESRCH`) -> `Unknown` (fail closed: same-uid processes are normally readable, so an unreadable one is not explained by the chain shape).
3. **Session leader** (unix, only when the walk ended at `p <= 1` without a match, i.e. re-parented): `s = getsid(peer)` (macOS `getsid`, Linux `/proc/peer/stat` field 6). `uid(s) != me` -> skip (boundary, same rule; `login` is often the leader); `uid(s) == me` -> Inside rules on `s`, read failures -> `Unknown`.
4. No Inside match -> `Outside`.

| OS | Inside rule for a same-uid `p` | Reads (no spawn) |
|---|---|---|
| macOS | `ORCA_TERMINAL_HANDLE` in its environment, or its executable path inside an `Orca.app` or `Orca Agents.app` bundle, or (path unreadable) `p_comm` exactly `Orca` or `Orca Agents` | `sysctl {CTL_KERN, KERN_PROC, KERN_PROC_PID, p}` (ppid, uid, `p_comm`); `proc_pidpath` (exec path); `sysctl {CTL_KERN, KERN_PROCARGS2, p}` (env); `getsid` |
| Linux | same env rule, or `/proc/p/exe` inside the Orca install dir when one is known (below); env rule alone decides otherwise | `/proc/p/stat` (ppid, session), `/proc/p/status` (real uid), `/proc/p/environ`, `/proc/p/exe` |
| Windows | image basename `Orca.exe` (case-insensitive; Electron helpers and Orca's pty host run under the same image), or image path under the Orca install dir | `CreateToolhelp32Snapshot` + `Process32*W` (ppid, exe basename, for every process, no open needed), `QueryFullProcessImageNameW` (full path; failure = path unknown, basename rule still applies); env of other processes is not read (PEB read rejected as invasive) |

Windows has no uid walk: the basename rule applies to every Toolhelp entry up the ppid chain, so a foreign-owned ancestor never hides an `Orca.exe` above it; a failed full-path read only disables the install-dir rule for that entry.

**Orca install dir** (Windows, Linux). Resolved once at start, no spawn, first hit wins: (1) `pernixd run --orca-install-dir <dir>`; (2) the directory chain of the `orca` CLI the reader resolves (`Config.orca_cli`, else the P4 PATH scan rule, reading `PATH` only): walk up from the CLI's dir to the first ancestor holding `Orca.exe` (Windows) or `orca` app binary (Linux); (3) known per-user / machine paths: Windows `%LOCALAPPDATA%\Programs\Orca`, `%ProgramFiles%\Orca`; Linux `/opt/Orca`, `$HOME/.local/share/Orca`, kept only if the Orca executable exists there. Not found: Linux relies on the env rule (complete on its own). Windows relies on the basename rule, and when `Published.state` says Orca is running (any state except `Unavailable { reason: DiscoveryMissing | DiscoveryInvalid }`) and no rule matched, the result is `Unknown` instead of `Outside` (fail closed: Orca runs but cannot be recognised); with Orca not running, `Outside`. The resolved dir (or "none") is shown in System status `daemon` block.

Result: `Outside` -> `Human` + `cli-human`; `Inside { handle }` -> `NotVerified(InOrcaTerminalWithoutClaim { handle })`, `handle` named when it is in `TermIndex`; `Unknown` -> `NotVerified(PeerUnknown)`. Never promoted to `Human` (R4.10). The terminal list is never needed to decide, only to name the handle, so the rule holds while Orca is unavailable (R4.8). Cost: ~3-8 hops x 2-3 syscalls, < 0.5 ms, only on claim-less CLI requests (human use), not a hot path. `unsafe` only in `peer/macos.rs` and `peer/windows.rs` (file-level `#![allow(unsafe_code)]` with reason, `// SAFETY:` per block, P1 lint table, as P4 DD6). New deps: `libc` (macOS FFI), `windows-sys` features `Win32_System_Diagnostics_ToolHelp`, `Win32_System_ProcessStatus`.

**Why the boundary rule does not let an agent pass.** Orca terminals and everything an agent runs in them have uid `me`. To put a foreign-uid process into its own chain an agent needs a setuid program that drops back to the user and execs a child: `login -f` needs root, `su` and `sudo` need a password (and `sudo pernix` makes the peer root, refused in step 1). Without privilege the chain from an agent's `pernix` up to Orca stays same-uid and readable, so the env rule sees `ORCA_TERMINAL_HANDLE` on the agent's shell even if the agent stripped it from its own process.

Residual risk (R4.11, stated in the doc comment of `classify`): a process that detaches from its terminal (double fork + `setsid`, env cleared) or that an agent has another service start outside its chain (launchd/`launchctl`, `at`/cron, a Terminal.app window via AppleScript; each yields a foreign-uid boundary or a launchd parent and a clean env) passes as `Human`; so does a process Orca starts outside a terminal; on Windows also a process whose ancestors exited (ppid reused) or an Orca build under another image name and install dir. Verification guards mistakes, not a same-user impersonator (architecture §5, orca-dashboard §9.3). Consequence of the ruling: the human typing `pernix` inside an Orca terminal is that terminal's agent actor (`cli-terminal`), not `Human`; human-only actions go through the UI or a non-Orca terminal.

#### Actor resolution (R4)

| Listener | Input | Actor | Channel |
|---|---|---|---|
| UI | valid session cookie | `Human` | `ui` |
| CLI | valid CLI token + complete claim header `X-Pernix-Terminal: <handle> <paneKey> <worktreeId>` (+ `X-Pernix-Agent: <agent> <model>`) | `Agent(AgentActor)` after rules a/b | `cli-terminal` |
| CLI | token, no or partial claim | peer `classify` | `cli-human` or refused |

Claim verification (`verify.rs`): row by handle; (a) `row.pane_key == claim.pane` and no other row has that `pane_key`, or (b) `row.recorded_pane_key == claim.pane` and no other row records it. Row's `worktree_id` must equal the claim's. Miss -> one `read_now` request (atomic flag + unpark, P4 rate limit 2 s), wait up to 2.5 s for a new `Published` on the terminals section, re-check once; still missing -> `NotVerified { reason, data_age_ms }` with reasons `no-row | pane-mismatch | ambiguous-key | tab-not-open (placeholder tab id) | worktree-mismatch | orca-unavailable | stale | agent-state-unknown` (`stale` when the terminals section is CLI-routed, R4.4, with its age; `agent-state-unknown` when the handle is missing from a cut terminals list, orca-reader R4.5, P104 D1). `agent` = `row.agent_identity` parsed as `AgentName` when present, else claim agent, else `unknown`; `model` = claim model as `ModelName`, else `unknown` (R4.5). `foreman` = `fnv64(handle) ∈ roots` (R4.6); claim bits ignored.

`Via` consistency (engine, before rules): `ApproveDoc.via` must be `Ui` on channel `ui`, `Cli` on `cli-human`, `Verbal | AutoApprove` on `cli-terminal`; mismatch -> `bad-request`. Rules then check roles (P2 R8.7).

### Routes (both listeners unless noted; all `/api/*` need auth)

| Method, path | Body -> response | Notes |
|---|---|---|
| `GET /healthz` | `{app, version, protocol, pid, boot, ui}` | no auth; `ui` = `ok` or typed listener error; pre-encoded `Bytes` |
| `POST /api/session/token` | — -> `{url, expiresAt}` | CLI only, Human only |
| `POST /api/session` | `{token}` -> 204 + `Set-Cookie` | UI only; any failure = one `auth` error `link-invalid` |
| `DELETE /api/session` | — -> `{revoked: n}` | CLI only, Human only, revokes all |
| `GET /api/board?project=&repo=` | -> `wire::Board` | R2.5, R2.6 |
| `POST /api/items` | `CreateItem` -> `wire::Applied` | `Idempotency-Key` |
| `POST /api/items/{id}/commands` | `CommandKind` -> `wire::Applied` | every kind, `Idempotency-Key` (DE9) |
| `GET /api/items/{id}` | -> `wire::ItemView` | R6.2 |
| `POST /api/items/{id}/uploads` | raw bytes, `Content-Type` -> `wire::Staged` | R9.1-R9.2 |
| `GET /api/items/{id}/attachments/{at}` | -> bytes | R9.6 |
| `GET /api/items/{id}/attachments/{at}/rendered` | -> `{html, lines}` | markdown only, line spans |
| `GET /api/items/{id}/attachments/{at}/notes` | -> `wire::Notes` | R10.2, drafts author-only |
| `POST /api/render` | `{markdown, item?}` -> `{html}` | composer Preview (design 05), same renderer |
| `GET /api/events` | SSE | UI only (P7 adds CLI stream) |
| `GET /api/system` | -> `wire::SystemStatus` | R15 |
| `POST /api/repos/push-policy` | `{repo, on}` -> `{repo, push}` | `Human` only, `Repo::set_push` (R6.3) |
| `POST /api/repos/sync` | `{repo}` -> 202 | screen 12 Retry push (R6.4) |
| `POST /api/orca/read-now` | — -> 202 | screen 12 Retry |
| `POST /api/repos/login` | `{repo, login}` -> `{repo, login, ownLogins}` | `Human` only; binds unbound clone (R6.7) |
| `PUT /api/logins` | `{logins}` -> `{ownLogins}` | `Human` only (R6.7) |

`{repo}` is the Orca repo id in the body (ids may hold `/` and `:`, unsafe in a path segment). `protocol` starts at `1`; bumps when a route, field or meaning is removed or changed; additive changes keep it (R7.2). Body caps: JSON 1 MiB, uploads `IMAGE_MAX` (images) / `FILE_MAX` (others) + 1 byte to detect overflow, `/api/render` 64 KiB (P2 body limit).

Error mapping (R6.5): `rule` 409 (transition, preconditions, gates, terminal, idempotency conflict), 403 (`ActorNotAllowed`, `HumanOnly`, `NotIndependent`), 422 (shape: `Text`, `Id`, `BodyTooLarge`, `ImageRejected`, `AttachmentTooLarge`, `LineRangeInvalid`); `store` 409 (`Sealed`, `NotOwnItem`), 503 (`Locked`, `GitBusy`, `Io`), 500 (`Corrupt`); `auth` 401; `not-verified` 403; `channel-not-allowed` 403; `bad-request` 400; `not-found` 404; `too-large` 413; `unavailable` 503. Host mismatch 421 with no body.

### Daemon (`pernix-daemon`)

`pernixd run [--data-dir P] [--ui-addr 127.0.0.1:4417] [--cap N] [--orca-user-data P] [--orca-cli P] [--orca-install-dir P]`; `--version` unchanged. Data dir default `$HOME/.pernix` (`%USERPROFILE%\.pernix`), created 0700 (owner-only DACL on Windows); P8 may move it. Files: `cli.token`, `session.key`, `sessions`, `logins`, `repos`, `run/pernixd.sock` (unix, dir 0700) or pipe `\\.\pipe\pernix-<16 hex of sha256(data dir)>` written to `run/pipe` (Windows, owner-only DACL `D:P(A;;GA;;;<user SID>)`, `reject_remote_clients(true)`). Stale socket: connect probe; refused -> unlink and bind; accepted -> exit "already running".

Start order: data dir -> tokens -> Orca thread (start `Reader`, first `tick`) -> repo set from first `repos` section within 2 s, else `<data>/repos` -> `Repo::open` each -> `Index::scan` -> warm pass (DE3) -> listeners -> `verify_seals` on the pool -> scheduler. Repo section changes later -> open/close slots, rescan index (cheap, P3 cold scan 5.8 ms / 300 items), warm pass for new slot items only.

Scheduler task (`sched.rs`): sleeps until the earliest of every slot's `Repo::due` (commit, push, fetch) and the hourly staging sweep (files older than 24 h); on wake runs commit on the pool, enqueues `fetch_job()` / `push_job()` on the net thread (single-flight per slot); net thread result -> pool `merge_fetched` / `record_push` -> `Index::refresh(changed)` -> derived + events (DE5) -> slot `state`. Push after merge follows `Repo::due`. Shutdown (SIGTERM/SIGINT, Windows ctrl handler): stop accept, drain in-flight (5 s cap), `commit` each slot once, exit; net jobs abandoned (P3 D16 recovers).

`RepoState` (screen 12 row, R15.2): `in-sync | local-commits-only | push-failing{reason} | push-needs-credentials{command} | fetch-failing{reason} | fetch-needs-credentials{command} | needs-login | skipped-not-git | unreadable{reason}`, from the last `StoreError` of the slot's push/fetch/open. `command` = `git -C <main checkout>/.pernix push origin pernix` (fetch: `git -C <main checkout>/.pernix fetch origin pernix`), run by the human in a terminal where helpers may prompt.

Orca thread (`orca.rs::step`): `if watched changed -> set_watched`; `if read_now flag -> read_now(now)`; `t = reader.tick(now)`; `if t.changed != empty || t.state_changed -> publish Arc<Published>`; return `reader.next_due(now)`. Unchanged: no publish, no allocation; every `step` still writes the section read times into the shared `fresh` array, so ages advance without a republish (R14.5). `watched` = SSE subscriber count > 0 (R14.2).

## Data Models

### Wire (`pernix-model::wire`)

```rust
pub struct Applied<'a> { pub item: ItemId, pub replayed: bool, pub events: &'a [EventView<'a>], pub item_view: Option<ItemView<'a>> }
pub struct Board<'a> { pub entries: Vec<BoardEntry<'a>>, pub at: Millis }          // body built straight from Index (see Perf)
pub struct BoardEntry<'a> { pub id: ItemId, pub ty: ItemType, pub title: &'a str, pub status: Status, pub status_since: Millis,
    pub assignee: AssigneeView<'a>, pub agent: Option<&'a str>, pub model: Option<&'a str>, pub repo: &'a str, pub project: &'a str,
    pub login: &'a str, pub gates: Option<[DocGate; 3]>, pub seal: SealView, pub flags: FlagSet, pub writable: bool, pub error: Option<&'a str> }
pub struct ItemView<'a> { /* every Item field resolved (ActorRef -> ActorView), description_html: &'a str, threads with post html,
    history: Vec<HistoryView<'a>> ordered by (at, file order), notes visible to caller, moves: [MoveOption; 9], flags, writable */ }
pub struct HistoryView<'a> { pub id: EventId<'a>, pub at: Millis, pub actor: ActorView<'a>, pub channel: Channel, pub op: &'a Op }
pub struct EventId<'a> { pub item: ItemId, pub key: &'a str, pub group: u16 }        // identity; no seq anywhere
pub struct EventView<'a> { pub id: EventId<'a>, pub pos: u64, pub boot: u64, pub at: Millis, pub actor: ActorView<'a>,
    pub channel: Channel, pub kind: EventKind, pub summary: &'a str, pub detail: &'a Op }
pub enum ActorView<'a> { Human, System, Agent { handle: &'a str, agent: &'a str, model: &'a str, foreman: bool } }
pub struct Staged { pub hash: ContentHash, pub size: u64, pub lines: Option<u32>, pub media: MediaType }
pub struct NoteView<'a> { pub id: NoteId, pub number: u16, pub file: &'a str, pub lines: LineRange, pub excerpt: &'a str,
    pub author: ActorView<'a>, pub at: Millis, pub body: &'a str, pub body_html: &'a str, pub state: NoteState, pub submission: Option<SubmissionId> }
pub struct SystemStatus<'a> { pub daemon: DaemonInfo<'a>, pub orca: OrcaView<'a>, pub sync: SyncView<'a>, pub repos: Vec<RepoRow<'a>> }
pub struct Error<'a> { pub kind: ErrorKind, pub detail: ErrorDetail<'a>, pub message: &'a str }
pub enum ErrorDetail<'a> { Rule(&'a RuleError), Store(StoreErrorView<'a>), NotVerified { reason: VerifyReason, data_age_ms: Option<u64> },
    ChannelNotAllowed { kind: CmdTag, channel: Channel }, BadRequest { field: &'a str }, NotFound { id: &'a str }, TooLarge { limit: u64 }, Auth(AuthReason) }
```

`StoreErrorView` mirrors `StoreError` as data (model cannot depend on store, P1 layers); engine converts. `OrcaView` mirrors `OrcaState` + ages + counts (model cannot depend on orca). ts-rs exports with `#[ts(export_to = "web/src/api/")]` relative to the workspace root; one file per top-level type plus `index.ts`.

### Event kinds (`kind.rs`, R3.2)

| Kind | Ops |
|---|---|
| `created` | `Created` |
| `status` | `Status`, `Outcome` |
| `field` | `Title`, `Description`, `AgentModel`, `Effort`, `Type`, `Skips`, `AutoApprove`, `AutoMerge`, `DependencyAdded`, `DependencyRemoved`, `Branch`, `Push` |
| `assign` | `Assignee`, `AssignmentStarted`, `AssignmentEnded`, `Paused`, `Resumed` |
| `attach` | `AttachmentAdded`, `DocUploaded` |
| `doc` | `DocSubmitted`, `DocApproved`, `DocReset` |
| `changes-requested` | `ChangesRequested` (detail adds attachment, file, submission, note count, `read: "pernix item notes <id> <file>"`) |
| `note` | `NoteAdded`, `NoteEdited`, `NoteDeleted` (audience: author only while draft, R3.9) |
| `thread-open`, `thread-post`, `thread-state` | `ThreadOpened`, `Post`, `ThreadResolved` / `ThreadReopened` |
| `review`, `qa`, `pr` | `ReviewOpened`, `ReviewReport` / `QaCases`, `QaCaseReview`, `QaRun`, `Waiver` / `PrOpened`, `PrCi`, `PrConflict`, `PrVerdict`, `MergeGranted`, `MergeRevoked`, `Merged`, `Cleanup` |
| `override`, `ruling`, `lww` | `Override`, `Ruling`, `Lww` |
| `report` | item-scoped store reports (`ForeignEdit`, `LateForSealed`, `Tampered`, `MergeKeptBoth`) (R12.5), not history |

Exhaustive `match` over `Op`: a new P2 variant fails to compile here.

### SSE frame

```
id: <boot hex>-<pos>\nevent: ev\ndata: <EventView JSON>\n\n
event: resync\ndata: {}\n\n
:\n\n                                   (keepalive, 15 s)
```

`Last-Event-ID` (EventSource reconnect) or `?since=<boot>-<pos>`: same boot and `pos >= ring.front().pos - 1` -> replay; else `resync` first (R3.5, R3.6). `Audience::Author(Human)` frames go to every UI stream (UI is always `Human`); `Author(agent)` draft frames to none (no agent streams in P5).

### Markdown output

`pulldown_cmark::Options::{ENABLE_TABLES, ENABLE_FOOTNOTES, ENABLE_STRIKETHROUGH, ENABLE_TASKLISTS}`; CommonMark autolinks `<https://…>` are core syntax. Event filter over `into_offset_iter()`:
- `Html`, `InlineHtml` -> `Text` (escaped by the writer).
- `Start(Link{dest})` / `End(Link)`: dest scheme in `http https mailto` or no scheme (relative) -> keep; else drop both tags, keep inner text.
- `Start(Image{dest})`: dest `at_<10 hex>` of this item, or `/api/items/<this>/attachments/<at>` -> rewritten to the route; else rendered as a link with the alt text (R8.4).
- Line spans (`Mode.lines`, markdown attachments only): a precomputed line-start table maps each depth-0 block's byte range to `[from, to]` (1-based inclusive); the filter injects trusted `Html("<div data-l=\"from-to\">")` before and `Html("</div>")` after each depth-0 block. Injection happens after the raw-HTML conversion, so only these strings are raw.
- One `pulldown_cmark::html::push_html` call per render (footnote numbering stays consistent).

Same function for UI and CLI requests: output bytes identical by construction; test asserts it (R8.2).

## Performance and allocations (K18, R16)

Counted = heap allocations made by our code in the operation (counting `GlobalAlloc`, thread-local, as P2/P3/P4 `tests/alloc.rs`); hyper/axum per-request overhead is measured and printed, not asserted (third-party, version-dependent).

| Operation | Allocations | Why | Budget (release, dev Mac) |
|---|---|---|---|
| Event append (per history event) | ≤ 2: frame `Vec<u8>` turned into `Bytes` without copy; `seen` growth (amortized, `Vec<u64>`) | summary and detail serialized straight into the frame; ring `VecDeque` preallocated to 2048; `broadcast` slots preallocated; old frame drop frees | ≤ 20 µs |
| SSE fan-out to N subscribers | 0 per subscriber per event | `Bytes` clone = refcount; hyper `Frame::data(Bytes)` written from its reused write buffer | total allocations independent of N (N = 1, 8, 32) |
| Board read, 300 items | ≤ 2: body `Vec<u8>` reserved at last body length (+1 on growth) | entries serialized from `Index` entries borrowed (`&str` from interned names and titles), `Derived` is `Copy` | ≤ 2 ms (≈ 60 KB JSON) |
| Item read (warm cache) | store `load` (the `Item`'s own heap) + 1 body + 1 `Vec<HistoryView>` + 1 per markdown cache miss | rendered html `Arc<str>` cached by hash | ≤ 5 ms for a 200-event item |
| `/healthz` | 0 | pre-encoded `Bytes`, rebuilt only when `ui` state changes | ≤ 50 µs |
| Unchanged Orca tick, daemon side | 0 | no publish on `Tick { changed: empty, state_changed: false }`; P4 reader tick is 0 (P4 R9) | — |
| Command (apply + save, no commit) | store load + rules (P2 bounds) + save (P3) + event append | one `update-index` spawn dominates | ≤ 50 ms (P3: 7.1 ms git spawn on macOS) |
| Warm pass, 300 items | one `Item` at a time, buffers reused | DE3 | ≤ 300 ms |

Measured inputs now: P3 cold scan 5.8 ms / 300 items (P3 PR), P3 git spawn 7.1 ms. Implementation measures each row on this host (`cargo test --release -p pernix-daemon --test perf -- --nocapture`), records the figures as a record-only amendment here and in the PR body, as P4 did. CI asserts debug ceilings at 10x.

### Measured figures (record-only, 2026-11-21)

This host: dev Mac, release, `cargo test --release -p pernix-daemon --test perf -- --nocapture` and `--test alloc`. Changes no requirement.

| Operation | Allocations (measured) | Time (measured) |
|---|---|---|
| Event append (per history event) | 2.00 / event (128 allocs, 0 reallocs over 64 events; same with ring full) | 0.75 µs (mean of 1000, 201-event item) |
| SSE fan-out to N subscribers | 192 allocs, 0 reallocs for 64 events at N = 1, 8, 32 (flat) | — |
| Board read, 300 items | 2 allocs, 0 reallocs (body 83910 B; entries `Vec` presized) | 0.12 ms |
| Item read (warm cache) | 830 allocs, 25 reallocs, 203 events (bound 838 = load 836 + 2) | 0.34 ms (201 events) |
| `/healthz` | 0 allocs, 0 reallocs over 100 bodies | 13 ns (mean of 1000, lock + clone) |
| Unchanged Orca tick, daemon side | 0 allocs, 0 reallocs over 100 `orca::step` | — |
| Command (apply + save, no commit) | 1010 allocs, 100 reallocs (printed) | 12.2 ms (mean of 200) |
| Warm pass, 300 items | — | 190 ms (`Core::open` incl. repo open and scan) |

Idle (R16.4): runtime parks on the scheduler sleep (earliest due), accept futures and SSE keepalive timers (only while a stream is open); Orca thread parks on `next_due`. No polling of repos or files.

## Error Handling

### Error Scenarios

| Scenario | Handling | User impact |
|---|---|---|
| Rule rejects | `rule` error with `PreconditionReport`; item untouched (P2 D1) | UI/CLI show the specific failure |
| Save fails (`Sealed`, `NotOwnItem`, `Io`) | drop loaded item, no index or event change (R1.5) | typed error, board unchanged |
| `IdCollision` | retry with fresh entropy, 4 tries, then error (R1.2) | none in practice |
| Create retried after restart | `creates` map from warm pass returns the original `Applied` (DE3) | no duplicate item |
| Claim not verified | `not-verified` + reason + data age | agent sees why; degraded Orca: wait for next floor read (D3 of requirements) |
| Claim-less peer inside Orca terminal | `not-verified: in-orca-terminal-without-claim` | agent re-runs with env intact |
| Channel not allowed | `channel-not-allowed` before rules | names kind and channel |
| UI port taken | CLI listener up, `/healthz.ui = addr-in-use`, retry 10 s | System status shows listener error |
| Open token wrong/used/expired | one `link-invalid` error | design 13 "This link no longer works" |
| Session missing/expired | 401 `session-ended` | design 13 Session ended |
| SSE subscriber lags | `resync`, stream closed; client reconnects | board re-read |
| Push auth fails after filtering | `CredentialsNeeded` -> `push-needs-credentials` + manual command; commits local; retry at next due | screen 12 row |
| Push rejected / raced / network | P3 typed errors -> `push-failing{reason}` | screen 12 row |
| Repo `UserUnset` | slot `needs-login`, items off board | screen 12 row; `pernix repo init` (P6) binds |
| Orca unavailable at start | open `<data>/repos` roots | board works, liveness frozen |
| Upload over cap or wrong magic | 413 / `ImageRejected` before staging | composer shows why |
| Markdown attachment notes on old version | served by attachment id | sent notes stay readable |

## Testing Strategy

All integration tests use a `support::Daemon` helper: scratch dir under `std::env::temp_dir()`, `GitEnv` as P3 `Scratch` (scratch HOME/USERPROFILE, empty global/system config), env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`, P4 `FakeRuntime` + `bin/fake-orca` on a scratch path, UI listener `127.0.0.1:0`, CLI socket/pipe under the scratch dir, local bare remotes (`file://`), injected `Clock` and `Entropy`. HTTP client: hyper client over TCP / unix socket / pipe (dev-dependency), no `reqwest`. No real `orca`, `gh`, `claude`, `agy`, `opencode`, no browser, no dialog.

### Unit Testing
- `channels.rs`: `CHANNELS.len() == CmdTag::COUNT`, every tag maps to `ALL`; `tag()` exhaustive; a test-only table restricting `ApproveDoc` to `ui` rejects `cli-human` with `ChannelNotAllowed` (R4.14).
- `verify.rs`: rules a, b, ambiguous key, placeholder tab, worktree mismatch, stale CLI-routed section, foreman roots (root coordinator true, dispatched coordinator false, claimed bit ignored).
- `peer/mod.rs`: `classify` with a scripted `ProcInfo` (pure, runs on every OS): env on grandparent -> Inside; Orca exe ancestor -> Inside; macOS-shaped chain `pernix -> zsh -> login (uid 0) -> Terminal -> launchd` -> Outside (walk ends at `login`, Terminal never read); same chain with `ORCA_TERMINAL_HANDLE` on `zsh` -> Inside; root-owned session leader on a re-parented peer -> session check skipped -> Outside; same-uid session leader with Orca env -> Inside; unreadable peer (record or env) -> Unknown; peer uid 0 -> Unknown; same-uid ancestor with unreadable env -> Unknown; ancestor `ESRCH` mid-walk -> Unknown; ancestor whose `uid()` is `EPERM` -> boundary -> Outside; 64-hop cap. Windows rules: basename `Orca.exe` ancestor (above a foreign-owned one) -> Inside; path under install dir -> Inside; install dir none + Orca running + no match -> Unknown; install dir none + Orca not running -> Outside.
- Ruling cases (injected process table, all must exist by these names): `plain_shell_root_login_unreadable_is_human` (`pernix -> zsh -> login` uid 0 with env and `uid` reads `EPERM` above it -> `Outside` -> `Human`); `orca_terminal_orca_env_stripped_is_refused` (peer and its parent without `ORCA_*`, grandparent shell with `ORCA_TERMINAL_HANDLE` -> `Inside` -> `NotVerified`); `foreign_uid_boundary_ends_walk` (uid 501 chain, uid 0 ancestor, uid 501 process above it with Orca env -> `Outside`, the process above the boundary is never read); `unreadable_is_refused` (peer env `EPERM` -> `Unknown`; same-uid ancestor env `EPERM` -> `Unknown`).
- Peer live checks (`crates/pernix-api/tests/peer_live.rs`, `#[ignore]` test `peer_live_chain`: classifies its own process, prints the walked chain as pid, uid, basename, verdict):
  - **MT-PEER-1** (manual, human): case file `docs/test-cases/product/MT-PEER-1-human-terminal-cli.md`, written by the implementation, marked "human, at first daemon run": from Terminal.app or iTerm (chain through root-owned `/usr/bin/login`) run `cargo test -p pernix-api --test peer_live -- --ignored --exact peer_live_chain --nocapture`, expected verdict `Outside`; not run and not waived by workers.
  - **MT-PEER-2** (recorded, run for real by the implementing worker from its Orca terminal): same command; the test hygiene scrub removes `ORCA_*` from the test process, so this is "Orca terminal, `ORCA_*` stripped in the child"; expected verdict `Inside` (`NotVerified`); the printed chain and verdict go into the PR body. Recorded check, not CI: CI runners are not Orca terminals.
- install-dir resolution (pure over a scratch dir tree): flag wins; CLI-path walk finds the dir holding the Orca exe; known path used only when the exe exists; none -> `None`.
- `kind.rs`: every `Op` variant mapped; summary cap and CR/LF/TAB rule.
- `markdown.rs`: sanitizer corpus (`<script>`, `<img onerror>`, `javascript:`/`data:`/`vbscript:` links and images, HTML in tables and footnotes, entity-encoded `javascript&#58;`), no output contains `<script`, ` on*=`, or a non-allowlisted URL; line spans for headings, lists, tables, fenced code, footnotes; UI/CLI equality; cache cap eviction.
- `upload.rs`: magic bytes per type, mismatch, SVG, cap +1.
- `auth.rs`: token one-use, 60 s expiry (injected clock), constant-time compare, session idle 30 d, key replacement invalidates, Host/Origin table.
- `board.rs`: property test `running()` == count of `counts_toward_cap` over random items.
- `sched.rs`: due ordering, single-flight, sweep hourly with `older_than = now - 24 h`; `attachments.rs` covers a 25 h old staged hash -> `upload-expired`, 23 h -> accepted (injected clock, file mtimes set by the test).

### Integration Testing (`crates/pernix-daemon/tests/*.rs`, 3 OSes)
- `commands.rs`: every `CmdTag` happy path and one rejection through `POST /api/items/{id}/commands`; idempotent retry and `IdempotencyConflict`; create retry across daemon restart; save failure (sealed item, foreign-login item) leaves board, history, events unchanged.
- `auth.rs`: R5 matrix over real listeners; socket mode 0600 / dir 0700 (unix), pipe rejects a second-user DACL check by reading the descriptor (Windows); restart keeps session.
- `actors.rs`: claim verified via fake runtime terminals; `read_now` path; degraded fake (CLI-routed) -> `stale`; peer classification on the real OS: the test binary re-execs itself as a child client (`current_exe`, `--exact peer_child`) with `ORCA_TERMINAL_HANDLE=term_<fake uuid>` set on an intermediate parent -> `NotVerified` (Inside holds wherever the suite runs); the real readers (`uid`, `parent`, `orca_env`, `session_leader`, `image`) return consistent data for the test's own pid. No automated real-OS case expects `Human`: workers run the suite inside Orca terminals, where the true verdict is Inside, so Outside is covered by the injected-table unit cases and MT-PEER-1; partial claim from inside -> `NotVerified`, never `Human`; channel recorded on history lines (`history.jsonl` `ch`) and on SSE events for `ui`, `cli-human`, `cli-terminal`.
- `events.rs`: SSE replay by `Last-Event-ID`, other boot -> `resync`, ring overflow -> `resync`, slow subscriber does not delay commands (bounded latency with a stalled reader), draft-note events absent for agent drafts, present for human drafts.
- `attachments.rs`: upload at and over caps, post with images -> attachments with origin, serving headers, foreign-login read.
- `notes.rs`: add/edit/delete, drafts author-only, excerpt lines, Request Changes on Spec doc (gate change) and custom file (no change), `changes-requested` event detail with read command, terminal item refusal.
- `sync.rs`: two clones, two daemons (scratch HOMEs) on one bare remote: write on A appears on B with one event per merged history event (no duplicates on fast-forward shift), `needs-login` then bind route, own-login route, push-policy route, retry route.
- `credentials.rs` (R13.4): scratch PATH prepends a dir holding the `fake-credential-helper` bin (pernix-store `[[bin]]`, `required-features = ["fake"]`) copied as `git-credential-osxkeychain[.exe]` and `git-credential-pernixtest[.exe]`; scratch global config sets both helpers (one URL-scoped) for an `http://127.0.0.1:<port>/` remote served by a test HTTP stub answering 401. Asserts: osxkeychain copy never invoked (no record file), pernixtest invoked with `GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never`; job ends before the git timeout; slot reaches `push-needs-credentials` with the manual command. A git-behaviour test proves `-c credential.helper=` clears the URL-scoped helper (DE10 evidence). Table-driven `prompting_table` test, one row per `PROMPTING` entry plus control rows not listed (`pernixtest`, and `gh[.exe]` configured as `!gh auth git-credential` and as `!'<abs path>/gh' auth git-credential`), each through the fake helper copied under the matching name (`git-credential-osxkeychain`, `git-credential-libsecret`, `git-credential-gnome-keyring`): listed entry -> never invoked, slot `push-needs-credentials`; control rows, `gh` included, -> invoked (ruling th_45d54511f7 = O2). A unit test asserts every `PROMPTING` entry has a test row (names compared), so a new entry without a test fails.
- `ts.rs` (`pernix-model`, feature `ts`): generates every wire type into a temp dir and compares with `web/src/api/`; diff -> fail naming the file (R11.2). `#[ignore] write_ts` writes them; `cargo xtask gen-ts` runs it. Web CI job type-checks the files (R11.3).
- `nospawn.rs`: no `std::process` in engine/api sources.

### Performance tests
- `alloc.rs` (`pernix-daemon`, counting allocator, `#![allow(unsafe_code)]` with reason): rows of the Perf table with exact bounds; unchanged Orca tick through `orca::step` 100x = 0; fan-out N = 1/8/32 equal counts.
- `perf.rs`: 300-item store fixture (P3 generator): board read, item read, command latency, warm pass; prints, asserts release ceilings when `cfg!(not(debug_assertions))`, 10x in debug.

### End-to-End Testing
UI flows are W1-W4 (Playwright against this daemon). P6 parity test enumerates `CmdTag` against the route table.

## Dependencies (K18)

Pinned `=x.y.z`, `default-features = false`, in `[workspace.dependencies]` with reason; implementer pins the newest release ≥ 14 days old with `rust-version <= 1.100` and records it (P3 rule).

| Crate | Features | Kind | Reason | Rejected |
|---|---|---|---|---|
| `tokio` | `rt`, `net`, `io-util`, `time`, `sync`, `macros`, `signal` | normal (api, daemon, engine `sync` only) | `current_thread`, unix sockets with `peer_cred`, named pipes, broadcast | multi-thread runtime (P1 row) |
| `hyper` | `http1`, `server` (+ `client` dev) | normal (api) | HTTP/1.1 conns on own accept loops (DE8) | axum `serve` (no pipes, no peer data) |
| `hyper-util` | `tokio` | normal (api) | `TokioIo` adaptor | own adaptor |
| `axum` | `json`, `query`; no `default` | normal (api) | routing, extractors | `actix-web`, `warp` (P1 row) |
| `bytes` | `std` | normal (engine, api) | encode once, share frames (arch §9.5) | `Vec` clones |
| `http-body-util` | — | normal (api) | `StreamBody` for SSE frames | axum `Sse` (allocates per event) |
| `pulldown-cmark` | `html` | normal (api) | renderer (P1 row) | `comrak` |
| `getrandom` | `std` | normal (engine, api) | entropy for ids, tokens, session ids, boot id | `rand` (larger) |
| `libc` | — | normal (api, macOS only) | `sysctl` (`KERN_PROC_PID`, `KERN_PROCARGS2`), `proc_pidpath`, `getsid` | hand FFI decls |
| `windows-sys` | add `Win32_System_Diagnostics_ToolHelp`, `Win32_System_ProcessStatus`, `Win32_Security_Authorization` | normal (api, Windows only) | pipe client pid, ancestry, DACL | `windows` crate |
| `serde`, `serde_json` | existing pins | normal (model gains `serde`) | wire DTOs (P1 D1) | — |
| `sha2` | existing pin | normal (api) | session hashes, render cache keys | — |
| `ts-rs` | `serde-compat` | optional (model feature `ts`), enabled only by the `ts` test | TS generation; never in a shipped binary | `specta` (fewer serde attribute mappings) |

`deny-pure.toml` unchanged; `pernix-model` gains `serde` (not banned) and optional `ts-rs`; `pernix-rules` gains nothing.

## Amendments to merged specs (record, P5 changes)

- **P1 D4 / crate table**: unchanged (engine, api, daemon spawn nothing).
- **P2 model**: `serde` normal dependency and derives (P1 D1 wire DTOs; P2 design "no third-party normal dependency" superseded for `serde`), `wire.rs`, `Channel`, `Event.channel`, `History::append` signature. **P2 rules**: `Ctx.channel`, `Stamp.channel`.
- **P3 store**: `ch` history field (missing -> `Unknown`), `lww` channel `System`, `Index::source`, `Repo::sweep_staging`, `GitEnv.credential_filter`, network-job helper reset/re-add, `PROMPTING` table, `StoreError::CredentialsNeeded`, `fake-credential-helper` bin behind feature `fake`.
- P2 and P3 amendments accepted by the foreman at design approval; the PR body lists each one.
- **K18 figures**: the measured numbers of the Performance table (`perf.rs`, `alloc.rs`, this host, release) are recorded here as a record-only amendment at implementation and in the PR body (accepted at design approval).

Shipped-contract amendments (record-only, 2026-11-21, task 14). None changes a requirement.

- **A1 Credential helpers**: human ruling th_45d54511f7 = O2. `PROMPTING` is `osxkeychain`, `libsecret`, `gnome-keyring`; `gh auth git-credential` is not prompting and the daemon uses it; no `Bypass` / `EnvSet`; residual keychain-dialog risk accepted by the human. Applied in the `PROMPTING` table, the `credentials.rs` test paragraph and the O1 ruling.
- **A2 Peer classification as shipped** (commit b878244): macOS reads ppid, uid and `p_comm` via `sysctl {CTL_KERN, KERN_PROC, KERN_PROC_PID, p}` (`kinfo_proc`), not `proc_pidinfo`. The macOS walk passes foreign-uid ancestors (never reads their env) instead of ending at them. Inside also when an ancestor's path is inside `Orca.app` or `Orca Agents.app` (Orca's terminal host), or, only when that path is unreadable, its `p_comm` is `Orca` or `Orca Agents`. Linux reads the real uid from `/proc/p/status`. Residual: `KERN_PROCARGS2` hides the env of Apple platform binaries.
- **A3 `CmdTag`** lives in `pernix-model::wire`; `pernix-engine` re-exports it.
- **A4 Store `Repo::ahead()`**: unpushed commit count, recounted at open, commit, merge and push, feeds `commitsWaiting`. `Published.fresh` carries per-section read times.
- **A5 Uploads**: a staged upload naming a swept hash -> 400 `upload-expired`.
- **A6 Session tokens**: mint and revoke are Human-only in addition to CLI-listener-only (the Routes table said CLI only). An agent cannot mint itself a Human UI session.
- **A7 `Running::issue_open_token`** is a `#[doc(hidden)]` in-process test hook.
- **A8 Repos file**: gains a third `kind` column (missing = `git`). Folder-kind Orca repos are recorded with their kind and never opened.

## Rulings

Foreman, design approval 2026-11-21.

- **O1 -> human ruling th_45d54511f7 = O2 (record-only amendment, changes no requirement).** `PROMPTING` is `osxkeychain`, `libsecret`, `gnome-keyring`. `gh auth git-credential` is not prompting and the daemon uses it. No `Bypass` / `EnvSet`. The residual keychain-dialog risk is accepted by the human. Supersedes the foreman's interim option c.
- **MT-PEER-1** is a manual product case for the human at first daemon run, neither waived nor run by workers; the ancestry walk is covered by injected-table unit cases; MT-PEER-2 is run for real by the implementing worker and recorded.
- P2/P3 amendments accepted as listed; K18 measured figures as a record-only amendment accepted.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-17-platform-skeleton/` (P1 D1, D3, D4, pin rows), `docs/specs/2026-11-17-model-rules/` (`apply`, `Ctx`, D1, D9), `docs/specs/2026-11-17-store/` (D1-D5, D14, D17, DC2, DC3), `docs/specs/2026-11-17-orca-reader/` (public API, screen 12 mapping, CLI floors)
- Research: claude-marketplace `.orca-spec-foreman/pernix/research/architecture.md` §2-§5, §9, §11; `proposal.md` §1.6-§1.9; orca-dashboard `docs/architecture/orca-dashboard.md` §9.1-§9.3, §11
- Designs: `design/screens/system/build.py` (00, 12, 13 notes), `design/screens/item/build/{p3_detail,p4_docs,p5_threads,p14_annotate}.py`
