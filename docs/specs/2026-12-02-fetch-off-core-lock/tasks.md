---
status: approved
createdAt: 2026-12-02T05:06:58Z
updatedAt: 2026-12-02T07:02:45Z
approvedAt: 2026-12-02T05:09:18Z
completedAt: 2026-12-02T07:02:45Z
---

# Tasks: First fetch off the core lock

**Spec ID:** 2026-12-02-fetch-off-core-lock
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar: see the orca-spec-workflow tasks template. Checkboxes = plan notation, never ticked.
Order: 1 store split -> 2 fake + harness + T0 + build.yml -> 3 engine + api -> 4 daemon T1-T4 -> 5 local evidence.
Linear on purpose: all tasks share one worktree (`--worktree current`) and every later task compiles the crates
the earlier one edits (store <- engine <- api <- daemon tests). Same-file pairs ordered by Deps:
crates/pernix-daemon/tests/first_fetch.rs (2, 4), crates/pernix-daemon/tests/support/held.rs (2, 4),
crates/pernix-daemon/tests/support/mod.rs (2, 4).
Foreman rulings folded in: msg_afd4a97ef66b (Q1-Q4, notes a-c), msg_1c7c0906214d (RK1 O1: no early CI proof,
no task waits on CI; task notes 1-3). Coordinator closeout, not a task: PR creation and the PR-head Build pipeline
run on all three platforms (proves T0-T4 on Windows and Linux, RK1). No perf.yml run (design: no K18 budget can move).

Safety block S (binding; every task obeys it verbatim):
LIVE ORCA FORBIDDEN: never call the real orca, claude, agy or opencode, never the live Orca socket, human repos,
~/.pernix, ~/.claude, ~/.local/bin, ~/Library/LaunchAgents, foreman state, ~/.gitconfig, gh auth or SSH keys; never a
real service manager (tripwire crates/pernix-svc/tests/tripwire.rs green); live-built (PERNIX_LIVE_SVC=1) binaries
only ever run --version; fakes only; scratch HOME and scratch data dirs; env scrubbed with explicit
`unset CLAUDE_CONFIG_DIR` and one `unset` line per ORCA_* name (no zsh pattern expansion); listeners on loopback
ephemeral ports only. gh: none in any task (no push, tag, release, PR, workflow run or rerun). No-writes-outside
rule: no write, move or delete outside this worktree and the worker's own mktemp scratch dir; wrappers/shims only in
that scratch dir; check a target is not a symlink before writing; never touch ~/.cache/node/corepack or
~/Library/Caches; nothing under $HOME deleted. `export PATH="$HOME/.cargo/bin:$PATH"`; `export
CARGO_TARGET_DIR="<mktemp scratch>/target"`; `cargo clean -p <member>` per member a gate builds before the gate;
after `cargo clean -p pernix-orca` run `cargo build -p pernix-orca --features fake --bin fake-orca`; after `cargo
clean -p pernix-store` run `cargo build -p pernix-store --features fake --bin fake-gh` (and, from task 2 on,
`--bin fake-upload-pack`) before daemon tests. Every gate under a hard timeout and `caffeinate -i -s`;
`pmset -g batt` per evidence job; stop and ask below 30 % battery or 8 GiB free disk. No pnpm in any task. Docker
only for an optional Linux check: container name starts with `p91-`, image ubuntu:24.04 only, no volumes, no prune,
removed before worker_done, name reported in worker_done. No new dependency. Tests never order events by wall
clock: event waits, injected clock or counts; a hanging fake is released by the test, never by a timeout. Before
every commit touching Rust: `cargo fmt --all`, then `cargo fmt --all --check` exits 0. Commit on the current spec
branch, no push, no co-author line. No real user name, home path, private repo name or token-shaped literal in
committed files. Delete the scratch dir before worker_done. Questions via `orca orchestration ask`.
-->

- [ ] 1 Store: two-phase open (`Repo::begin`, `Opening`)
  - Files: crates/pernix-store/src/worktree.rs, crates/pernix-store/src/repo.rs, crates/pernix-store/src/lib.rs
  - Agent: any
  - Verify: standard
  - Purpose: split `Repo::open` at the first fetch so the network step becomes an owned `FetchJob` (design C1-C3, D2, D4).
  - Safety: Safety block S in docs/specs/2026-12-02-fetch-off-core-lock/tasks.md (header comment) applies verbatim.
  - Read: design.md sections "Binding decisions", "Network-op inventory", C1, C2, C3, "Data Models", E1, E2, E4, E7; requirements R1.6, R1.7, R2, R4.1, R5.2, R5.3.
  - Steps:
    - `worktree.rs`: `prepare` (today's `bootstrap` prefix up to the local-tip probe, same git children), `Prep` + `Prep::needs_fetch`, `complete(git, paths, prep, remote_tip: Option<String>)` (today's remainder; `rev(REMOTE_BRANCH)` when `remote_tip` is `None`; skips the `pernix.user` write when `prep.config.user` is set). `bootstrap` becomes `#[cfg(test)]` = `prepare` + `FetchJob { git, dir: main }.run()` when `needs_fetch` + `complete`. Existing worktree tests unchanged and green.
    - `repo.rs`: `pub enum Begin { Open(Repo, Vec<StoreError>), Fetch(Opening) }`, `Repo::begin`, `pub struct Opening` with `job`, `login`, `machine`, `set_machine`, `finish(self, r: FetchResult, own_logins: &[&str], policy: &dyn PushPolicy, now) -> Result<(Repo, Vec<StoreError>, Option<StoreError>), StoreError>`. Private `assemble` = today's `open` body after bootstrap, verbatim (keeps `due.fetch = now`). `begin` writes `pernix.user` when unset before returning `Fetch`. `Repo::open` = `begin` + inline `job().run()` + `finish`; signature and callers unchanged.
    - `lib.rs`: re-export `Begin`, `Opening`.
  - Unit tests (in `repo.rs` `mod tests`, using `git::spawns` and the crate `testutil::Scratch`):
    - `begin` on a clone with local `pernix` returns `Open` with the same spawn count as `open` on an identical clone (R1.7).
    - `begin` on a clone with `origin` and no local `pernix` returns `Fetch`; no `refs/remotes/origin/pernix` created (no fetch ran); `pernix.user` written when a login was passed (R5.3).
    - `finish(job.run())` against a bare remote with a `pernix` branch adopts: local `pernix` == remote tip, no new commit locally or on the remote (R2.1).
    - `finish` after a failed fetch (remote path removed) creates per ST R6.1 and returns the fetch error as the third field (R4.1).
    - `begin` refusals (`PathOccupied`, `BranchCheckedOutElsewhere`) return the same errors as `open` today (R5.2).
  - Gates: `cargo fmt --all --check`; `cargo clippy -p pernix-store --all-targets --locked -- -D warnings`; `cargo clippy -p pernix-store --all-targets --all-features --locked -- -D warnings`; `cargo test -p pernix-store --locked`.
  - Done: gates green, one commit.

- [ ] 2 Fake remote, harness, T0 smoke test, CI build line
  - Deps: 1
  - Files: crates/pernix-store/src/bin/fake-upload-pack.rs, crates/pernix-store/Cargo.toml, .github/workflows/build.yml, crates/pernix-daemon/tests/support/held.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/first_fetch.rs
  - Agent: any
  - Verify: standard
  - Purpose: hanging fake remote with a started signal and test-side release, Windows-safe and std-only (design C9, C10, D7, "Testing Strategy" Fake + Harness + T0, RK1).
  - Safety: Safety block S in docs/specs/2026-12-02-fetch-off-core-lock/tasks.md (header comment) applies verbatim.
  - Read: design.md C9, C10, "Testing Strategy" (Fake, Harness, T0), "Risks" RK1; requirements R6.1, R6.3, R6.7.
  - Steps:
    - `fake-upload-pack.rs`: std only. Last argv = repo path. No `<repo>/fake-remote.port`: spawn `git upload-pack <args>` with inherited stdio and env, exit with its code. Port file present: `TcpStream::connect(127.0.0.1:<port>)`, write `started\n`, read one line; `go` -> pass-through; `fail`, EOF, read error or refused connect -> `fatal: fake remote refused` on stderr, exit 128. No sleep, no timeout.
    - `Cargo.toml`: `[[bin]] name = "fake-upload-pack" required-features = ["fake"]`; extend the `fake` feature comment.
    - `build.yml`: in the `cargo` job (matrix ubuntu-24.04, macos-15, windows-2025), add `- run: cargo build --locked -p pernix-store --features fake --bin fake-upload-pack` before `cargo test --workspace --all-features --locked`. No line in `embed`, `perf.yml` or `xtask/src/perf.rs`.
    - `support/held.rs` (`pub mod held;` in `support/mod.rs`): `HeldRemote::new(bare)` binds `tokio::net::TcpListener` on `127.0.0.1:0` and writes `<bare>/fake-remote.port`; `async fn started(&self) -> Held` accepts one connection and reads `started\n`, under `tokio::time::timeout(PROC_WAIT, ..)` as failure ceiling only; `HeldRemote::accepted(&self) -> usize` counts connections so far (task 4 asserts single-flight with it); `Held::release(self)` writes `go\n`; `Held::fail(self)` writes `fail\n`; Drop of `Held` and `HeldRemote` closes sockets so the fake exits. `fn uploadpack(clone: &Path)`: `git config remote.origin.uploadpack '<exe>'`, exe found by the `fake_gh_exe` ancestor lookup, path written with `/` separators and single-quoted; panic text names `cargo build -p pernix-store --features fake --bin fake-upload-pack`.
    - `first_fetch.rs`: T0 `held_remote_smoke`, no daemon, plain `git fetch` via `Scratch::git` from a clone wired with `uploadpack`: (a) no port file: fetch succeeds; (b) port file: `started` arrives, `release`, fetch succeeds and `refs/remotes/origin/pernix` == remote tip; (c) `fail`: fetch exits non-zero with `fake remote refused` in stderr.
  - Local proof (RK1 O1): T0 green on macOS. Optional Linux: `docker run --rm --name p91-<tag> ubuntu:24.04 ...` only if the worker chooses to; report the name. Windows is proven by the PR-head Build pipeline (coordinator closeout); do not wait on CI.
  - Gates: `cargo fmt --all --check`; `cargo clippy -p pernix-store -p pernix-daemon --all-targets --all-features --locked -- -D warnings`; `cargo build -p pernix-store --features fake --bin fake-upload-pack --bin fake-gh`; `cargo test -p pernix-daemon --test first_fetch --locked`.
  - Done: gates green, one commit.

- [ ] 3 Engine and api: pending slot, first-fetch job and fold
  - Deps: 2
  - Files: crates/pernix-engine/src/core.rs, crates/pernix-engine/src/status.rs, crates/pernix-engine/src/sched.rs, crates/pernix-engine/tests/core.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/errors.rs
  - Agent: any
  - Verify: standard
  - Purpose: park the `Opening` in the slot, run its `FetchJob` on `pernix-net`, fold under the core lock with local git only (design C4-C8, D1, D2, D5, E1-E7, "Net FIFO bound").
  - Safety: Safety block S in docs/specs/2026-12-02-fetch-off-core-lock/tasks.md (header comment) applies verbatim.
  - Read: design.md "Binding decisions", C4, C5, C6, C7, C8, "Data Models" (job and fold contracts), "Net FIFO bound", "Error Handling"; requirements R1-R5.
  - Steps:
    - `core.rs`: `Slot.opening: Option<Opening>`, `Slot::login`, `Slot::machine`; `CoreError::Pending(Box<str>)` with reason `repo <orca-id>: first fetch pending`; `Core::pending(slot)`; `open_slot` on `Repo::begin` (extract `opened`, `open_state`); `Core::first_jobs`; `Core::fold_first`; extract `fetch_state` from `fold_fetch`; `bind_login` pending path (refuse with `Pending` on an already pending slot; `Opening::set_machine` for a new pending slot; no `rescan`); `set_logins` passes pending slots through `set_roots` unchanged and skips them in the restore loop; `self.pending(slot)?` in `create`, `migrate_slot`, `set_push`. `last.fetch` stays `None` after the first fold.
    - `status.rs`: rows use `Slot::login` / `Slot::machine`.
    - `sched.rs`: test helper `Slot` literal gets `opening: None`.
    - `api/lib.rs` `scheduler`: loop-top `pool` call also returns `c.first_jobs()`; each wrapped like `Op::Fetch` with `fold_first`, sent on `job_tx` before `select!`. No new thread, channel or `select!` branch.
    - `routes.rs`: `login` builds `LoginBound` from `Slot::login` / `Slot::machine`; `repo_sync` check also calls `core.pending`.
    - `errors.rs`: `CoreError::Pending(r)` -> 503, `ErrorKind::Unavailable`, `ErrorDetail::Unavailable { reason: r }`, message `unavailable`. No wire or TS change.
  - Engine tests in `crates/pernix-engine/tests/core.rs` (existing `Env`; local bare remote seeded with a `pernix` branch, no hang needed):
    - Foreman note 1 (E5 re-add at the same key): root `r3` (clone of the bare, `pernix.user` set, no local `pernix`) -> pending; `first_jobs` -> job A; `set_roots` without `r3`, then with `r3` -> new pending; `first_jobs` -> job B; `fold_first(kA, A.run())` opens the new slot (items on the index); `fold_first(kB, B.run())` no-ops (slot unchanged, still open); `slots()[ix].flight.fetch == false` at the end.
    - `first_jobs` called twice returns the job once (R1.5); pending slot state `LocalCommitsOnly`, `repo` `None` (D1).
    - `create` on a pending repo returns `CoreError::Pending` naming the repo (R3.2, D5).
    - Fetch failure fold (remote path removed): slot open, state `FetchFailing` (R4.1).
  - Gates: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`; `cargo test -p pernix-engine --locked`; `cargo test -p pernix-api --locked`; `cargo test -p pernix-daemon --locked` (existing suite incl. `tests/sync.rs` stays green, R6.9).
  - Done: gates green, one commit.

- [ ] 4 Daemon integration tests T1-T4
  - Deps: 3
  - Files: crates/pernix-daemon/tests/first_fetch.rs, crates/pernix-daemon/tests/support/held.rs, crates/pernix-daemon/tests/support/mod.rs
  - Agent: any
  - Verify: standard
  - Purpose: prove the daemon answers while first fetches hang and the result lands after release (requirements R6; design "Testing Strategy" Integration).
  - Safety: Safety block S in docs/specs/2026-12-02-fetch-off-core-lock/tasks.md (header comment) applies verbatim.
  - Read: design.md "Testing Strategy" (Harness, Integration T1-T4), D1, D5, "Net FIFO bound"; requirements R1.4, R1.5, R3.1, R3.2, R3.4, R5.1, R6.
  - Fixture: separate bare remotes for `r2` and `r3` (one `HeldRemote` each, so counts are per repo), each seeded with a `pernix` branch holding one item through a scratch seed clone (`Repo::open` + push). Ceilings `PROC_WAIT` per request and per `started`; CLI `--timeout` default. Post-release state by poll-until (`until` pattern of `tests/sync.rs:56`). No sleep orders events. `held.rs` / `mod.rs` may gain helpers; T0 stays green.
  - Tests:
    - T1 `bind_and_add_hang_daemon_answers`: as design T1 (bind `r2` answers `LoginBound` with requested login and machine before release; add `r3` via fake Orca `repo.list.json` rewrite + read, pattern of `tests/soak.rs:312`; while both held: `GET /api/board`, `GET /api/items/{r1 item}`, `POST /api/items/{id}/commands`, `PUT /api/logins`, in-process `pernix system` via `pernix_cli::run` exit 0; system rows `local-commits-only`, `items: 0`, `lastFetch: null`, login set; `POST /api/items` to `r2` -> 503 `unavailable`, reason contains `r2` and `first fetch pending`; release; poll until items on board, clone `pernix` == remote tip, remote tip unchanged, `in-sync`).
    - T1 single-flight (foreman note 2, R1.5): after release, answer the scheduled fetch each repo makes at `due.fetch = now` (accept via `started`, `release`), poll until that repo's `lastFetch` is non-null, then assert `accepted() == 2` per remote (first fetch + the one scheduled fetch). FIFO argument: a duplicate first-fetch job queued while pending would have run before the scheduled fold. The test clock is not advanced, so no further fetch is due. Count, not timing.
    - T2 `startup_fetch_hang_daemon_ready`: `Daemon::start` on a std thread, result via channel `recv_timeout(PROC_WAIT)`; `started`; ready; `GET /api/board` answers; release; poll until adopted (R6.5, R1.3).
    - T3 `failed_first_fetch_is_fetch_failing`: bind, `started`, `fail`; poll until `fetch-failing`; `POST /api/items` succeeds (R6.6, R4.1).
    - T4 `removed_while_pending_drops_fold`: add `r3`, `started`, remove `r3` from Orca, release; poll until system lists no `r3`; clone has no local `pernix` (R3.4).
  - Drop guards release every held fake on every exit path (R6.7).
  - Gates: `cargo fmt --all --check`; `cargo clippy -p pernix-daemon --all-targets --all-features --locked -- -D warnings`; `cargo test -p pernix-daemon --test first_fetch --locked` green 3 consecutive runs (flake check, no wall-clock ordering).
  - Done: gates green, one commit.

- [ ] 5 Local evidence (macOS) and red-on-main proof
  - Deps: 4
  - Files: docs/specs/2026-12-02-fetch-off-core-lock/evidence.md
  - Agent: any
  - Verify: standard
  - Purpose: produce the local evidence the spec requires; the PR-head Build pipeline on three platforms is coordinator closeout, not this task.
  - Safety: Safety block S in docs/specs/2026-12-02-fetch-off-core-lock/tasks.md (header comment) applies verbatim.
  - Read: requirements G5, R6.7, R6.9; design "Testing Strategy", "Risks" RK1.
  - Steps (record for each: command, exit code, test counts, duration, HEAD sha, `pmset -g batt`):
    - `cargo clean -p` for pernix-store, pernix-engine, pernix-api, pernix-daemon, pernix-orca; rebuild `fake-orca`, `fake-gh`, `fake-upload-pack`.
    - `cargo fmt --all --check`.
    - Clippy as `.github/workflows/build.yml` `cargo` job lines 41-45 run it (including the `PERNIX_LIVE_SVC=1` line, compile only).
    - `cargo test -p pernix-store --locked`, `cargo test -p pernix-engine --locked`, `cargo test -p pernix-daemon --locked` (full suite), each under a hard timeout.
    - New tests by name: T0-T4 in `--test first_fetch`, task 1 store unit tests, task 3 engine tests.
    - Red on `2068e40f` (G5, R6.7): in a mktemp scratch dir, `git clone --no-hardlinks` this repo, `git checkout 2068e40f`, copy in the test-side files only (`crates/pernix-store/src/bin/fake-upload-pack.rs`, the `[[bin]]` entry of `crates/pernix-store/Cargo.toml`, `crates/pernix-daemon/tests/support/held.rs`, the `pub mod held;` line of `support/mod.rs`, `crates/pernix-daemon/tests/first_fetch.rs`). Run T1 and T2 under a hard timeout: each must FAIL via its `PROC_WAIT` ceiling (not hang, not compile error); record the failure lines. T0 passes there. If T1/T2 need product APIs that do not exist on `2068e40f`, record which and ask the coordinator before changing anything.
    - Optional Linux: same daemon suite in `p91-<tag>` (ubuntu:24.04), name reported; skip if not run and say so.
  - Write `evidence.md` (frontmatter not required; plain record). Commit it.
  - Done: every gate green (red-on-main runs fail as required), evidence.md committed, scratch dir and any container removed.
