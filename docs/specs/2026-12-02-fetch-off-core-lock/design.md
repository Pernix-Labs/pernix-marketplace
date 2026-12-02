---
status: approved
createdAt: 2026-12-02T04:59:49Z
updatedAt: 2026-12-02T05:06:03Z
approvedAt: 2026-12-02T05:06:03Z
---

# Design: First fetch off the core lock

**Spec ID:** 2026-12-02-fetch-off-core-lock
**Requirements:** [requirements.md](./requirements.md)
**Author:** architect worker, task_1c5cff4fc4d7. Code read at `2068e40f`.

## Overview

`Repo::open` splits at the one network step. `Repo::begin` runs everything up to the first fetch (locate, store lock, login, refusals, local branch probe). If the clone needs a first fetch, `begin` returns an owned `Opening` instead of a `Repo`. The engine parks the `Opening` in the slot, hands its `FetchJob` to the existing `pernix-net` FIFO, and folds the `FetchResult` back under the core lock with `Opening::finish` (local git only). Every other clone opens exactly as today.

No new dependency, thread, wire event kind, wire error kind, sync state or TS type. One new test-only fake binary.

## Binding decisions (foreman msg_afd4a97ef66b)

- **D1 (Q1 O2).** Pending slot state = `RepoState::LocalCommitsOnly`.
- **D2 (Q2 O1).** Bind answers success once `begin` passes. Post-fetch open errors become `unreadable { reason }` + store report. `pernix.user` is written by `begin` and stays written.
- **D3 (Q3 O2).** Partial-clone lazy fetch (F7) out of scope, own spec. F7 stays a recorded candidate.
- **D4 (Q4 O1).** First fetch is a `FetchJob`: credential filter (`helper_args`), `--no-recurse-submodules`, `classify` + `needs_credentials`. Restores ST R13.2.
- **D5 (note a).** R3.2 refusal = existing `unavailable` kind, `ErrorDetail::Unavailable { reason }` with reason text `repo <orca-id>: first fetch pending`.
- **D6 (note b).** FIFO delay stated in "Net FIFO bound" below. No redesign.
- **D7 (note c).** Hanging fake uses a loopback TCP socket, std only. No FIFO, signal or other POSIX-only mechanism.

## Network-op inventory (scope sweep)

Every git child with `NETWORK_TIMEOUT` (`git.rs:270-275`: `GitOp::Fetch | GitOp::Push`):

| Site | Thread today | After |
|---|---|---|
| `FetchJob::run` (`remote.rs:23`) | `pernix-net` | unchanged |
| `PushJob::run` (`remote.rs:60`) | `pernix-net` | unchanged |
| `worktree::bootstrap` fetch (`worktree.rs:149-161`) via P1-P4 | caller of `open_slot` (core lock or pre-listen) | removed. Replaced by `FetchJob` on `pernix-net` |
| `Repo::sync` (`repo.rs:751`) | store tests only (NG3) | unchanged |
| `git.rs:728,751` | store unit tests | unchanged |

No `ls-remote`, `clone` or other remote op in any crate (F1). `gh` out (NG4). Lazy fetch out (D3).

## Code Reuse Analysis

### Existing Components to Leverage
- **`FetchJob` / `FetchResult`** (`crates/pernix-store/src/remote.rs`): the first-fetch job, unchanged. Constructed with `dir = paths.main` (data worktree does not exist yet).
- **`pernix-net` FIFO + `NetJob` / `Fold` closures** (`crates/pernix-api/src/lib.rs:726-826`): carries the job and its fold. No new channel.
- **`Flight.fetch`** (`crates/pernix-engine/src/sched.rs:26`): single-flight for the first fetch (R1.5). `sched::next` already skips slots with `repo: None`, so no scheduled fetch or push for a pending slot.
- **`SlotKey` + `Core::slot_at`** (`core.rs:2305`): fold routing; removed slot drops its fold (R3.4).
- **`fold_fetch` error mapping** (`core.rs:2350-2361`): `CredentialsNeeded` -> `FetchNeedsCredentials { command }`, else `FetchFailing { reason }`. Extracted, reused by the first fold.
- **`open_slot` error mapping and default machine** (`core.rs:404-429`): extracted, reused by the first fold.
- **`Core::rescan`**: the same signal today's bind and repo-add opens emit (R2.4).
- **`c.app.wake`**: `login` and `logins` routes already call `wake.notify_one()` (`routes.rs:1341,1365`). Wakes the scheduler loop.
- **Test harness** (`crates/pernix-daemon/tests/support`): `Daemon`, `Scratch::{bare, clone}`, `world::orca_world`, `RepoRow`, `PROC_WAIT`, in-process `pernix_cli::run` + `Env` (pattern of `tests/soak.rs:389`), fake bin lookup of `fake_gh_exe`.

### Integration Points
- **Store -> engine**: new `Repo::begin`, `Begin`, `Opening`. `Repo::open` stays (store, engine and daemon tests call it) and becomes `begin` + inline job + `finish`.
- **Engine -> api**: new `Core::first_jobs`, `Core::fold_first`, `CoreError::Pending`. Scheduler loop calls `first_jobs` in its existing loop-top `pool` call.
- **Wire**: none. `GET /api/system` row fields unchanged. `LoginBound` unchanged.

## Architecture

```mermaid
sequenceDiagram
  participant R as route / set_roots (pool, core lock)
  participant C as Core
  participant S as scheduler loop
  participant N as pernix-net
  R->>C: open_slot -> Repo::begin (local git only)
  C-->>R: Begin::Fetch(Opening): slot.opening = Some, state LocalCommitsOnly
  R->>S: wake.notify_one (P3, P4) / loop continues (P1, P2)
  S->>C: pool: sched::next + first_jobs()
  C-->>S: [(FetchJob, SlotKey)], flight.fetch = true
  S->>N: job_tx.send(NetJob)
  Note over N: git fetch origin (<=120 s), no lock held
  N-->>S: done_tx: Fold
  S->>C: pool: fold_first(key, FetchResult)
  C->>C: Opening::finish (local git) -> slot.repo, state, rescan
```

```mermaid
stateDiagram-v2
  [*] --> Pending: begin = Fetch
  [*] --> Open: begin = Open (local pernix exists, or no origin)
  Pending --> Open_InSync: fetch ok, finish ok
  Pending --> Open_FetchFailing: fetch err, finish ok (create)
  Pending --> Open_FetchNeedsCredentials: CredentialsNeeded, finish ok
  Pending --> Unreadable: finish err
  Pending --> [*]: slot removed (fold dropped)
```

Pending = `repo: None`, `opening: Some`, `flight.fetch: true`, `state: LocalCommitsOnly`, `last.fetch: None`, no index entries.

## Components and Interfaces

### C1. `crates/pernix-store/src/worktree.rs`
- **Purpose:** split `bootstrap` at the fetch.
- **Interfaces:**
  - `pub(crate) struct Prep { config: Config, login: Box<str>, list: Vec<Wt>, live: Option<usize>, exists: bool, local: Option<String> }`: results of today's lines 121-147 (config read, login, worktree list, `BranchCheckedOutElsewhere`, `PathOccupied`, local tip + `marker`).
  - `pub(crate) fn prepare(git, paths, login) -> Result<Prep, StoreError>`: today's prefix, same git children.
  - `impl Prep { pub(crate) fn needs_fetch(&self) -> bool }` = `local.is_none() && config.origin.is_some()`.
  - `pub(crate) fn complete(git, paths: &mut Paths, prep: Prep, remote_tip: Option<String>) -> Result<Boot, StoreError>`: today's lines 162-239. Uses `remote_tip` when `Some`, else `rev(REMOTE_BRANCH)` as today (keeps adoption of a ref left by an earlier fetch). The `pernix.user` write is skipped when `prep.config.user` is `Some`.
  - `bootstrap` becomes `#[cfg(test)]`: `prepare` + (if `needs_fetch`) `FetchJob { git, dir: main }.run()` + `complete`. Worktree unit tests keep calling it.
- **Reuses:** every existing helper (`read_config`, `worktrees`, `rev`, `marker`, `orphan`, `ensure_exclude`, `pending`, `put_back`).

### C2. `crates/pernix-store/src/repo.rs`
- **Purpose:** owned two-phase open.
- **Interfaces:**
  - `pub enum Begin { Open(Repo, Vec<StoreError>), Fetch(Opening) }`
  - `Repo::begin(o: &RepoOpts<'_>, now) -> Result<Begin, StoreError>`: today's `open` lines 128-136 with `prepare` in place of `bootstrap`. Validates `own_logins` (same error as today). If `!prep.needs_fetch()`: `complete(.., None)` + `assemble` -> `Begin::Open` (same children as today, R1.7). Else: writes `pernix.user` when unset (R5.3, D2), sets `prep.config.user`, returns `Begin::Fetch`.
  - `pub struct Opening { git: Git, paths: Paths, lock: File, prep: Prep, crash: Option<CrashPoint>, machine: Option<MachineName> }`. Holds the store lock while pending (a second pernixd still gets `LockHeld` before any fetch).
  - `Opening::job(&self) -> FetchJob` = `FetchJob { git: self.git.clone(), dir: self.paths.main.clone() }`.
  - `Opening::login(&self) -> &str`, `Opening::machine(&self) -> Option<MachineName>`.
  - `Opening::set_machine(&mut self, m: &MachineName) -> Result<(), StoreError>`: `git config --local pernix.machine` in `paths.main` (same child as `Repo::set_machine`), records `machine`.
  - `Opening::finish(self, r: FetchResult, own_logins: &[&str], policy: &dyn PushPolicy, now) -> Result<(Repo, Vec<StoreError>, Option<StoreError>), StoreError>`: `remote_tip` = `Ok(Some(tip))` -> `Some(tip)`, else `None`. Then `complete` + `assemble`. Third tuple field = the fetch error (`Err` of `r`), `None` when the fetch succeeded or the remote has no data branch.
  - Private `fn assemble(git, paths, lock, boot, own, policy, crash, now) -> Result<(Repo, Vec<StoreError>), StoreError>`: today's `open` lines 137-246 verbatim (`data_wt`, `finish_intent`, head, push verdicts, `remote_tip`, `read_machine`, struct, `count_ahead`, sweep, restore, scan, redo merge, `diff-index`). `due.fetch = now` as today (R2.5).
  - `Repo::open` = `begin`; on `Fetch(op)`: `let r = op.job().run(); op.finish(r, o.own_logins, o.policy, now)` dropping the third field. Callers unchanged.
- **Reuses:** `take_lock`, `Git::resolve`, `validate_login`, `FetchJob`.

### C3. `crates/pernix-store/src/lib.rs`
- Re-export `Begin`, `Opening`.

### C4. `crates/pernix-engine/src/core.rs`
- **`Slot`**: new field `pub opening: Option<Opening>`. New `Slot::login(&self) -> Option<&str>` and `Slot::machine(&self) -> Option<MachineName>`: `repo` first, else `opening`.
- **`CoreError::Pending(Box<str>)`**: preformatted reason `repo <orca-id>: first fetch pending`. Helper `Core::pending(&self, slot: usize) -> Result<(), CoreError>` returns it when `opening.is_some()`.
- **`open_slot`**: calls `Repo::begin`. `Open` -> today's success arm (extracted as `fn opened(cfg, slot, repo, reports)`: reports + default `ensure_machine`). `Fetch(op)` -> `slot.opening = Some(op)`, `state = LocalCommitsOnly`. `Err` -> today's arm (extracted as `fn open_state(&StoreError) -> RepoState`).
- **`Core::first_jobs(&mut self) -> Vec<(FetchJob, SlotKey)>`**: for each slot with `opening.is_some() && !flight.fetch`: set `flight.fetch = true`, return `(op.job(), key)`. Shape of `fetch_job`.
- **`Core::fold_first(&mut self, key: &SlotKey, r: FetchResult, now)`**:
  1. `slot_at(key)` else return (removed, R3.4).
  2. `flight.fetch = false`. `opening.take()` else return (already folded, see E5).
  3. `op.finish(r, own, &DefaultPolicy, now)` with own = current `self.logins.own()`.
  4. `Ok((repo, reports, fetch_err))`: `opened(..)`. State = `fetch_err.map(|e| fetch_state(&repo, &e))` (push e to reports) else `InSync`. `slot.repo = Some(repo)`. Then `self.rescan()` (R2.4, same as `bind_login`).
  5. `Err(e)`: `state = open_state(&e)`, push fetch error (if any) and `e` to reports (R4.4).
  - `last.fetch` stays `None` as after today's open (G3). The open-time `due.fetch = now` then runs the scheduled fetch, as today.
- **`fn fetch_state(repo: &Repo, e: &StoreError) -> RepoState`**: extracted from `fold_fetch` Err arm, used by both folds.
- **`bind_login`**: slot with `opening` -> `Err(Pending)`. After `open_slot`, a pending slot applies `machine` through `Opening::set_machine` (R5.3) and returns `Ok(())` without `rescan` (no items yet). Open and refused paths unchanged (R5.2).
- **`set_logins`**: moves pending slots through unchanged. `take` only non-pending slots; pending stay in `self.repos` so `set_roots` keeps them by key. The flight/state restore loop skips slots with `opening`. No reopen, no second job (R1.4, R1.5). Fold reads logins current at fold time.
- **`create` (`:1165`), `migrate_slot` (`:1266`), `set_push` (`:2254`)**: call `self.pending(slot)?` before the existing `Unavailable("repo")` check (R3.2).
- **`set_roots`**: unchanged. A kept pending slot keeps its `Opening`. A removed one drops it (store lock released). A new root opens via `open_slot` (local only, R1.2).

### C5. `crates/pernix-engine/src/status.rs`
- `:45` and `:75`: `s.machine()` and `s.login()` instead of `s.repo.as_ref()...`. Pending row: `state: local-commits-only`, `items: 0`, `lastFetch: null`, login from `Opening` (R3.1).

### C6. `crates/pernix-api/src/lib.rs` (`scheduler`)
- Loop-top `pool` call returns `(sched::next(..), c.ci_due(), c.first_jobs())`. Each first job is wrapped like `Op::Fetch`: `Box::new(move || { let r = j.run(); Box::new(move |c, now| c.fold_first(&k, r, now)) })` and sent on `job_tx` before the `select!`. No extra lock round, no new branch in `select!`.
- P1: first loop iteration. P2: `repos_changed` branch loops back to the top. P3, P4: existing `wake.notify_one()` in the routes.

### C7. `crates/pernix-api/src/routes.rs`
- `login` (`:1316`): `LoginBound.login` / `.machine` from `Slot::login` / `Slot::machine` (R5.1: requested login and machine for a pending slot).
- `repo_sync` (`:1288`): the `with_core` check also calls `core.pending(ix)` (R3.2).

### C8. `crates/pernix-api/src/errors.rs`
- `CoreError::Pending(r)` -> status 503 (arm at `:116`), `(ErrorKind::Unavailable, ErrorDetail::Unavailable { reason: r }, "unavailable")` (arm at `:229`). No wire change (D5).

### C9. `crates/pernix-store/src/bin/fake-upload-pack.rs` (test fake, feature `fake`)
- See Testing Strategy. `crates/pernix-store/Cargo.toml`: `[[bin]] name = "fake-upload-pack" required-features = ["fake"]`, feature comment updated. std only.

### C10. `.github/workflows/build.yml` (CI build of the fake)
- Facts: `build.yml:125-126` (`fake-orca`, `fake-gh` build lines) sit in the `embed` job, which runs web e2e. The `cargo` job (matrix `ubuntu-24.04`, `macos-15`, `windows-2025`) runs `cargo test --workspace --all-features --locked` (`:48`). Cargo builds a package's bins when that package's integration tests are selected, so `fake-gh` gets built there implicitly.
- Change: add `- run: cargo build --locked -p pernix-store --features fake --bin fake-upload-pack` to the `cargo` job before `:48`. It runs on all three matrix OSes, so the daemon tests' dependency on the bin is explicit and does not rest on cargo's implicit bin build.
- `embed` job: no line. Web e2e does not use the fake.
- `.github/workflows/perf.yml:44-45` and `xtask/src/perf.rs:16-17`: no line. No perf test (`tests/perf.rs`, `bell_perf.rs`, `watch_perf.rs`) uses the fake.

## Data Models

```rust
// pernix-store
pub enum Begin { Open(Repo, Vec<StoreError>), Fetch(Opening) }
pub struct Opening { git: Git, paths: Paths, lock: File, prep: Prep,
                     crash: Option<CrashPoint>, machine: Option<MachineName> }
// pernix-engine
pub struct Slot { /* existing fields */ pub opening: Option<Opening> }
pub enum CoreError { /* existing */ Pending(Box<str>) }
```

Job contract: `FetchJob` owned, no `Repo` borrow (P3 D2). Runs only on `pernix-net`. Spawns: helper config read (filter on), `git fetch ... origin +refs/heads/pernix:refs/remotes/origin/pernix`, `rev-parse refs/remotes/origin/pernix` on success.

Fold contract: `fold_first` runs on the blocking pool under `Mutex<Core>`. Spawns local git only (`GitOp::Bootstrap`, `Config`, `Status` etc. under `LOCAL_TIMEOUT`). Never `GitOp::Fetch | Push` (R1.2, R1.6).

Spawn delta vs today: clones with local `pernix`: 0 (R1.7). First-fetch clones: +1 (`helper_args` config read, D4). Job `rev-parse` replaces `complete`'s `rev` on success. Fetch and `rev` on failure as today.

## Net FIFO bound (note b)

`pernix-net` runs one job at a time in send order (today's behaviour, unchanged). A hung first fetch of repo A holds the thread until its fetch child is killed at `NETWORK_TIMEOUT` (120 s). A's job also runs two local children (helper read under 30 s, `rev-parse` only on success). Every job queued behind it, including repo B's scheduled `FetchJob` / `PushJob` and Retry, starts at most ~120 s late per hung job ahead of it. With N first fetches queued at startup, B waits at most N x 120 s. Today's startup is the same: every open repo has `due.fetch = now`, so N scheduled fetches already queue FIFO at boot. Requests and the core lock are never delayed (G1, G2). B's row keeps its last state and times until its job runs.

## Error Handling

### Error Scenarios
1. **E1. Refusal before fetch** (invalid login or machine, unknown repo, `NotARepo`, `BareRepo`, `PathOccupied`, `BranchCheckedOutElsewhere`, local `ForeignBranch`, `LockHeld`, `UserUnset`).
   - **Handling:** `Repo::begin` returns `Err` before any fetch. `bind_login` returns it as today. `open_slot` maps it via `open_state`.
   - **User Impact:** same error or state as today (R5.2).
2. **E2. Fetch fails** (offline, timeout, git error).
   - **Handling:** `finish` creates per ST R6.1 (or adopts a ref an earlier fetch left). State `fetch-failing { reason }`. The next scheduled fetch runs at `due.fetch = now`, then ST R10.1. Retry works.
   - **User Impact:** `Fetch failing` row, repo writable (R4.1, R4.3).
3. **E3. Fetch needs credentials** (`CredentialsNeeded` after filter, D4).
   - **Handling:** state `fetch-needs-credentials { command }` via `fetch_state`.
   - **User Impact:** same as scheduled fetches (R4.2).
4. **E4. Open fails after fetch** (`IdentityUnset`, remote `ForeignBranch`, worktree add error).
   - **Handling:** `open_state` -> `unreadable { reason }`, reports pushed. `pernix.user` stays (D2).
   - **User Impact:** `Unreadable` row with report. Bind already answered success (R4.4, R5.4).
5. **E5. Slot removed, or removed and re-added, while the job runs.**
   - **Handling:** removed: `slot_at` = `None`, fold dropped, `Opening` dropped with the slot (R3.4). Re-added at the same key: the new slot queues its own job. The first fold to arrive finishes the new `Opening`. The later one finds `opening: None` and returns. No generation counter: both results come from the same clone and remote.
6. **E6. Write to a pending repo** (create, migrate, set push, rebind, sync).
   - **Handling:** `CoreError::Pending` -> 503 `unavailable`, reason `repo <id>: first fetch pending`. Never waits (R3.2).
7. **E7. Daemon stops mid-fetch.**
   - **Handling:** scheduler abort drops `job_tx`. The net thread is not joined (today). `commit_due` skips `repo: None`. Lock released on exit. Next start: no local `pernix` -> `begin` returns `Fetch` again. At most `refs/remotes/origin/pernix` moved (R3.5).

## Testing Strategy

### Fake: `fake-upload-pack` (C9)
- Wired per clone: `git config remote.origin.uploadpack '<exe>'`. Git runs it for the local-path remote through `sh -c '<exe> '<repo path>''` on every OS (Git for Windows ships the `sh` it uses). Path written with `/` separators, single-quoted.
- Last argv = bare repo path. If `<repo>/fake-remote.port` is absent: spawn `git upload-pack <args>` with inherited stdio and env (`GIT_PROTOCOL`), exit with its code (pass-through).
- If present: `TcpStream::connect(127.0.0.1:<port>)`, write `started\n`, block on reading one line. `go` -> pass-through. `fail`, EOF, read error or refused connect -> `fatal: fake remote refused` on stderr, exit 128 (classified `Network` -> `fetch-failing`).
- Windows-safe (D7): std TCP on loopback, ephemeral port. No FIFO, no signal, no sleep, no timeout inside the fake.

### Harness: `crates/pernix-daemon/tests/support/held.rs`
- `HeldRemote::new(bare: &Path)`: binds `tokio::net::TcpListener` on `127.0.0.1:0`, writes `<bare>/fake-remote.port`.
- `async fn started(&self) -> Held`: accepts one connection and reads `started\n`. This is the started signal. `tokio::time::timeout(PROC_WAIT, ..)` is a failure ceiling only.
- `Held::release(self)` writes `go\n`. `Held::fail(self)` writes `fail\n`.
- Drop (`Held` and `HeldRemote`): sockets close, the fake sees EOF or a refused connect and exits 128. The fake is released on every exit path, including panics on today's main (R6.7).
- `fn uploadpack(clone: &Path)`: sets the config above with the exe from the `fake_gh_exe` ancestor lookup. Panic text names `cargo build -p pernix-store --features fake --bin fake-upload-pack`.

### Integration: `crates/pernix-daemon/tests/first_fetch.rs`
Fixture per test: bare `remote.git` seeded with a `pernix` branch holding one item (seed clone opened through `Repo::open` + push, scratch only). Ceilings: `PROC_WAIT` per request and per started signal, CLI `--timeout` default. No sleep orders events. State after release is observed by poll-until (`until` pattern of `tests/sync.rs:56`).

0. **T0 `held_remote_smoke`** (proves RK1, lands with C9, C10 and the harness in the first task). No daemon. Plain `git fetch` through `Scratch::git` from a clone wired with `uploadpack`: (a) no port file: fetch succeeds (pass-through). (b) port file: `started` arrives, `release`, fetch succeeds. (c) `fail`: fetch exits non-zero with `fake remote refused` in stderr. Runs locally first (no early CI proof, RK1); proven on all three OSes in the Build pipeline at PR time, together with T1-T4.
1. **T1 `bind_and_add_hang_daemon_answers`** (R6.2, R6.4, R1.4, R3.1, R3.2, R5.1). Repos: `r1` open (local `pernix`, one item), `r2` unbound clone of the held remote, `r3` not yet in Orca, clone of the held remote with `pernix.user`.
   - `POST /api/repos/login {repo: r2}` must answer `LoginBound` with the requested login and machine before release. Await `started` #1.
   - Rewrite fake Orca `repo.list.json` to add `r3` and trigger a read (pattern of `tests/soak.rs:312`). Await `started` #2.
   - While both are held: `GET /api/board`, `GET /api/items/{r1 item}`, `POST /api/items/{id}/commands`, `PUT /api/logins`, in-process `pernix system` (`pernix_cli::run`, exit 0) all succeed. `GET /api/system` shows `r2` and `r3` as `local-commits-only`, `items: 0`, `lastFetch: null`, login set. `POST /api/items` to `r2` answers 503 `unavailable`, reason contains `r2` and `first fetch pending`.
   - Release both. Poll until `r2` and `r3` show the seeded item on the board. Clone `refs/heads/pernix` == remote tip. Remote `pernix` tip unchanged. State `in-sync`.
2. **T2 `startup_fetch_hang_daemon_ready`** (R6.5, R1.3). Bound clone without local `pernix`. `Daemon::start` runs on a std thread, result via channel with `recv_timeout(PROC_WAIT)`. Await `started`. Ready, then `GET /api/board` answers. Release, poll until adopted.
3. **T3 `failed_first_fetch_is_fetch_failing`** (R6.6, R4.1). Bind, `started`, `fail`. Poll until `fetch-failing`. `POST /api/items` succeeds (create per ST R6.1).
4. **T4 `removed_while_pending_drops_fold`** (R3.4). Add `r3`, `started`, remove `r3` from Orca, release. Poll until the system lists no `r3`. The clone has no local `pernix` branch.

Red on `2068e40f`: T1 bind and T2 start block on the core lock or `Core::open`, so the first ceiling fails. The drop guard releases the fake and teardown completes (R6.7).

### Unit
- `crates/pernix-store/src/worktree.rs` tests: existing cases through `#[cfg(test)] bootstrap` (adoption, create, refusals unchanged).
- `crates/pernix-store/src/repo.rs` or `tests/`: `begin` on a clone with local `pernix` returns `Open` with the same spawn count as `open` (`git::spawns`, R1.7). `begin` on a clone needing a fetch returns `Fetch` with zero `GitOp::Fetch` children and `pernix.user` written. `finish(Err)` creates. `finish(Ok(Some))` adopts with no new commit.
- `crates/pernix-engine/src/sched.rs` existing test helper builds `Slot` (`:140`): add `opening: None`.

### Regression
- `cargo test -p pernix-daemon` green, including `tests/sync.rs` adoption and failure cases (R6.9). `cargo test -p pernix-store` green.
- Build pipeline on macOS, Linux, Windows (R6.8). The `cargo` job builds the new bin through the explicit C10 line.
- Perf: no K18 budget can move (R1.7 path identical, the first-fetch path changes only on the Net thread). No `perf.yml` run.

## Risks

1. **RK1. The fake's Windows path is unproven.** T1-T4 need git to start `remote.origin.uploadpack` for a local-path remote on Windows too.
   - **Mechanism relied on (git source, read but not run on Windows):** `connect.c` `git_connect()` handles a local-path remote (`PROTO_LOCAL`) by building one command string, `<uploadpack> <sq-quoted path>`, and setting `conn->use_shell = 1`. `run-command.c` `prepare_shell_cmd()` then runs any command containing shell metacharacters (a space or quote is enough) as `sh -c '<cmd> "$@"'`. Git for Windows resolves `sh` to its bundled `sh.exe`. The exe path is written with `/` separators and single-quoted, so `sh` sees one word with no `\` escapes.
   - **Proof and timing:** C9 (fake), C10 (CI line), the harness and T0 land together in the first task. No early CI proof exists: `build.yml` runs only on `pull_request` and push to `main` (foreman msg_1c7c0906214d, RK1 O1). T0 runs locally on macOS, and on Linux if a worker checks it in a `p91-*` Docker container. It is proven on all three platforms in the Build pipeline at PR time, together with T1-T4. If Windows rejects the `sh` path, the GIT_SSH fallback below lands as rework on the PR, and the PR verdict ask states which mechanism Windows ran.
   - **Fallback if Windows rejects it** (std-only, fakes-only, D7 kept, no new dependency): the same binary also runs as `GIT_SSH`. The test clone's remote becomes `ssh://fake-host/<bare path>`. `GIT_SSH` and `GIT_SSH_VARIANT=simple` go into the test daemon's `GitEnv.set`. `child_env` already keeps both vars (`git.rs`). Git runs `GIT_SSH` directly, not through `sh`, as `<exe> fake-host "git-upload-pack '<path>'"`. The fake takes the path from that last argument and keeps the same port-file, TCP gate and pass-through logic. Cost: one harness switch, plus a `Daemon` field so a test can add env to `GitEnv`. Production code is unchanged in both variants.

## Open questions

None. Q1-Q4 ruled (D1-D4). Notes a-c applied (D5-D7).

## Links

- Related specs: `docs/specs/2026-11-21-engine-api/design.md` (four contexts, Net FIFO), `docs/specs/2026-11-17-store/requirements.md` (R6, R10, R13).
- Candidate spec: partial-clone lazy fetch (requirements F7, D3).
