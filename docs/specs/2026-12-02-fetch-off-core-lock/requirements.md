---
status: approved
createdAt: 2026-12-02T04:50:53Z
updatedAt: 2026-12-02T04:53:30Z
approvedAt: 2026-12-02T04:53:30Z
---

# Requirements: First fetch off the core lock

**Spec ID:** 2026-12-02-fetch-off-core-lock
**Author:** architect worker, task_ea359c98692b.

## Introduction

pernixd runs `git fetch origin` (120 s `NETWORK_TIMEOUT`) inside `Repo::open` when a clone has `origin` and no local `pernix` branch. Every path that reaches it holds `Mutex<Core>` and a blocking-pool thread, or runs before the daemon serves at all. A slow or unreachable remote stalls every request up to 120 s per repo. Breaks approved engine-api design (`docs/specs/2026-11-21-engine-api/design.md:19-20`): "A 120 s network stall never holds the core lock or a pool thread". Human ruling 2026-12-02 (thread th_7ac07f8ef5, O1): move first fetch onto existing Net thread, prove daemon keeps answering while fetch hangs.

### Facts

Code read at `2068e40f`.

- **F1. Only network git ops.** `timeout()` (`crates/pernix-store/src/git.rs:270-275`) gives `NETWORK_TIMEOUT` to `GitOp::Fetch | GitOp::Push` only. Spawn sites: `FetchJob::run`, `PushJob::run` (`crates/pernix-store/src/remote.rs:23-47`, `60-102`), and bootstrap fetch (`crates/pernix-store/src/worktree.rs:149-161`). No `ls-remote`, `clone` or other remote op in any crate.
- **F2. Bootstrap fetch.** `worktree::bootstrap` fetches `+refs/heads/pernix:refs/remotes/origin/pernix` when local `pernix` is absent and `origin` set, result ignored (`let _ =`), then adopts remote tip (store R6.3) or creates orphan (store R6.1). Called from `Repo::open` (`crates/pernix-store/src/repo.rs:136`). Only engine caller of `Repo::open`: `open_slot` (`crates/pernix-engine/src/core.rs:379-430`).
- **F3. Paths reaching `open_slot`:**
  - **P1 startup.** `Core::open` -> `set_roots` (`crates/pernix-api/src/lib.rs:167`, `crates/pernix-engine/src/core.rs:478`). Runs before mutex and listeners exist: daemon not ready until every first fetch returns.
  - **P2 repository added.** Orca repos-section change -> scheduler `pool(&core, set_roots)` (`crates/pernix-api/src/lib.rs:830-833`) -> `open_slot` for new roots (`core.rs:501`). Holds core lock, a pool thread and the scheduler loop.
  - **P3 first bind.** `POST /api/repos/login` -> `with_core` (`crates/pernix-api/src/routes.rs:1324`) -> `Core::bind_login` -> `open_slot` (`core.rs:2191`).
  - **P4 logins replaced.** `PUT /api/logins` -> `with_core` (`routes.rs:1358`) -> `Core::set_logins` -> `set_roots` reopens every slot (`core.rs:2234`). Fetch re-runs for each bound clone still without local `pernix` (e.g. a prior open failed after fetch with `IdentityUnset`), serially: N x 120 s.
- **F4. Scheduled sync already correct.** `Op::Fetch`, `Op::Push`, retry route (`sync_job`) build owned jobs under the lock, run them on thread `pernix-net` FIFO, fold back under the lock (`crates/pernix-api/src/lib.rs:726-826`). Folds key slots by `SlotKey` (orca id, path); a removed slot drops its fold (`core.rs:2304-2309`). Single-flight per slot via `Flight`.
- **F5. `Repo::sync`** (`repo.rs:751-774`) runs fetch and push inline on `&mut self`. Callers: store tests only. No engine or api caller.
- **F6. Credential filter gap.** Daemon sets `GitEnv::credential_filter: true` (`crates/pernix-daemon/src/main.rs:143`). `FetchJob`/`PushJob` apply it via `helper_args` (drops `PROMPTING` helpers, R13.2). Bootstrap fetch calls `git.run` directly: no filter, no `--no-recurse-submodules`, no `needs_credentials` classification. A prompting helper (`osxkeychain`, `libsecret`, `gnome-keyring`) can run during first fetch.
- **F7. Partial clone (code reading, unverified).** No store code handles promisor remotes. In a `--filter=blob:none` clone, data-branch blobs can be missing; local ops (`worktree add`, `cat-file` in `merge::apply`) then lazy-fetch from `origin` under `LOCAL_TIMEOUT` (30 s) while holding the core lock. See Q3.
- **F8. Existing sync states** (`crates/pernix-model/src/wire.rs:1916-1926`, words in `web/src/system/model.ts:51-86`): `in-sync`, `local-commits-only`, `push-failing`, `push-needs-credentials`, `fetch-failing`, `fetch-needs-credentials`, `needs-login`, `skipped-not-git`, `unreadable`. No "pending" state. `RepoRow.lastFetch: null` renders "Last fetch: Never".
- **F9. Unrelated histories merge** already supported (store R10.8, `crates/pernix-store/src/merge.rs:541-545`). Today's offline first bind = create orphan, later fetch merges unrelated history.
- **F10. Budgets.** K18 per-op times (`docs/specs/2026-11-21-engine-api/design.md:349-375`) are asserted by `perf.rs`, not request-level limits. Request limits that exist: CLI `--timeout` default 30 s (`crates/pernix-cli/src/cli.rs:36-38`), daemon test `Client` per-request limit.

Source keys: **ST** = store spec `docs/specs/2026-11-17-store/requirements.md`, **EA** = engine-api spec.

## Alignment with Product Vision

Board must answer instantly regardless of network. Restores the approved EA four-context model: network work only on the Net thread.

## Goals

- **G1.** No git network op (`GitOp::Fetch`, `GitOp::Push`) runs while `Mutex<Core>` or a blocking-pool thread is held, on every path P1-P4.
- **G2.** Daemon serves board, item reads, commands and CLI status while any first fetch hangs.
- **G3.** On fetch success, end state identical to today (adopt or create, same refs, same commits, same reports).
- **G4.** Pending and failed first fetch visible through an existing repo state.
- **G5.** Integration test with hanging fake remote, released by the test, red on `2068e40f`, green after.

## Non-goals

- **NG1.** Git timeout values. Brief excludes.
- **NG2.** Other perf work, new features, UI redesign. Brief excludes.
- **NG3.** `Repo::sync` (F5). Not on any daemon path; store tests use it.
- **NG4.** `gh` calls. Not git; CI recorder runs on its own lane, logins resolve in the CLI process (EA ruling Q1 b).
- **NG5.** Partial-clone lazy fetch (F7), unless Q3 says O1.
- **NG6.** New dependency, new thread, new wire event kind. Existing Net thread FIFO and events suffice.

## Requirements

### Requirement 1: No network git under the core lock

**User Story:** As the human, I want every daemon request answered while a remote is slow, so that one unreachable remote never freezes my board.

#### Acceptance Criteria

1. WHEN pernixd opens a slot whose clone has `origin` and no local `pernix` branch (paths P1-P4, F3) THEN it SHALL NOT spawn the first fetch on the calling thread, and SHALL queue it as a job on the existing `pernix-net` FIFO.
2. WHILE `Mutex<Core>` or a blocking-pool thread is held THEN pernixd SHALL spawn no git child with `GitOp::Fetch` or `GitOp::Push`.
3. WHEN pernixd starts with such a slot (P1) THEN it SHALL bind listeners and report ready without waiting for that slot's first fetch.
4. WHEN `PUT /api/logins` reopens N slots needing a first fetch (P4) THEN the route SHALL answer without waiting for any of the N fetches.
5. IF a slot's first fetch is queued or running THEN pernixd SHALL NOT queue a second first fetch or a scheduled `FetchJob` for that slot (existing `Flight` single-flight).
6. WHEN the first fetch job finishes THEN pernixd SHALL fold its result under the core lock with local git ops only (bootstrap adopt or create, rescan), as existing `FetchJob` folds do.
7. WHEN a clone already has a local `pernix` branch THEN opening it SHALL spawn the same git children as today and queue no first-fetch job.

### Requirement 2: Success behaviour unchanged

**User Story:** As the human, I want adoption to work exactly as before, so that moving the fetch changes nothing I can see once it succeeds.

#### Acceptance Criteria

1. WHEN the first fetch finds a remote `pernix` branch THEN the store SHALL adopt it per ST R6.3: local `pernix` at the remote tip, data worktree added, no extra commit, no merge commit.
2. WHEN the first fetch reports no remote data branch ("couldn't find remote ref") THEN the store SHALL create per ST R6.1.
3. WHEN the fold completes THEN `pernix.user`, `pernix.machine`, own logins, push verdicts, `.git/info/exclude`, store reports and slot state SHALL equal what today's synchronous open produces for the same clone and remote.
4. WHEN the fold completes THEN the repo's items SHALL reach the board and clients SHALL learn of them through the same signals as today's bind or repo-add open; no new event kind.
5. WHEN the fold completes THEN later fetch and push due times SHALL follow ST R10.1 and R11.1 as after today's open.

### Requirement 3: Pending first fetch

**User Story:** As the human, I want to see that a repo is still waiting for its first fetch, so that an empty board for it is not a surprise.

#### Acceptance Criteria

1. WHILE a slot's first fetch is pending THEN `GET /api/system` SHALL list the repo with the state Q1 selects, `items: 0`, `lastFetch: null`, and its bound login.
2. WHILE a slot's first fetch is pending THEN every request naming that repo for a write SHALL fail with the existing `unavailable` error, and SHALL NOT wait for the fetch.
3. WHILE a slot's first fetch is pending THEN reads and writes of every other repo SHALL behave as when no fetch is pending.
4. WHEN the repo is removed from Orca, or rebound, while its first fetch runs THEN pernixd SHALL drop the stale fold (existing `SlotKey` rule) and SHALL NOT open the removed slot.
5. WHEN pernixd stops while a first fetch runs THEN shutdown SHALL NOT wait for it, and the next start SHALL redo the first fetch from scratch with no partial state left in the clone.

### Requirement 4: Failed first fetch

**User Story:** As the human, I want a repo whose first fetch fails to stay usable from local state, so that I can work offline as today.

#### Acceptance Criteria

1. IF the first fetch fails (offline, timeout, git error) THEN pernixd SHALL complete the open from local state as today's failed bootstrap fetch does (create per ST R6.1), and the slot state SHALL be `fetch-failing { reason }`.
2. IF the first fetch fails for credentials THEN the slot state SHALL be `fetch-needs-credentials { command }`, as for scheduled fetches.
3. WHEN a failed first fetch is folded THEN the next fetch SHALL follow ST R10.1, and `POST /api/repos/sync` SHALL retry it as for any fetch; later success SHALL merge per ST R10.8 and clear the failure state as today.
4. IF the open fails after the fetch (e.g. `IdentityUnset`, `ForeignBranch` on the remote tip, worktree add error) THEN the slot state SHALL be `unreadable { reason }` with the store report, as `set_roots` does today.

### Requirement 5: Bind and logins routes

**User Story:** As the human running `pernix repo login`, I want the bind to answer at once, so that a hanging remote never hangs my CLI.

#### Acceptance Criteria

1. WHEN `POST /api/repos/login` binds a clone that needs a first fetch THEN the route SHALL answer without waiting for the fetch, with `LoginBound` carrying the requested `login`, current `ownLogins` and the requested `machine`.
2. IF a refusal is detectable before the fetch (invalid login or machine, unknown repo, `NotARepo`, `BareRepo`, `PathOccupied`, `BranchCheckedOutElsewhere`, `ForeignBranch` on a local branch, store lock held) THEN the route SHALL return the same error as today.
3. WHEN the route answers success THEN the binding (`pernix.user`, requested `pernix.machine`) SHALL survive a daemon restart before the fetch lands.
4. IF the open fails after the fetch THEN the failure SHALL appear per R4.4, not as a route error (see Q2).

### Requirement 6: Proof

**User Story:** As the reviewer, I want a test that hangs the remote and shows the daemon still answers, so that the regression cannot return unseen.

#### Acceptance Criteria

1. WHEN the test runs THEN it SHALL use a fake remote that blocks every fetch until the test releases it, signals the test when a fetch has started, and runs only scratch HOME, scratch data dir, fake Orca and fake gh; no real remote, no real orca, claude, agy or opencode.
2. WHILE the first-bind fetch (P3, via `POST /api/repos/login`) and the add-repository fetch (P2, via a fake Orca repos change) are both held THEN `GET /api/board`, `GET /api/items/{id}` of an item in an open repo, a `POST /api/items/{id}/commands` post, and `pernix system` SHALL each answer success before the test releases the fake.
3. WHEN the test checks R6.2 THEN ordering SHALL come from the fake's started signal and the test's own release; existing request limits (daemon test `Client` limit, CLI `--timeout` default 30 s) SHALL serve only as failure ceilings; no sleep orders events.
4. WHEN the test releases the fake THEN the bound and added repos SHALL reach the state of R2 (items on board, remote tip adopted, no new commit on the remote), observed by event or poll-until, not by a fixed wait.
5. WHILE the startup first fetch (P1) is held THEN the daemon SHALL report ready and `GET /api/board` SHALL answer.
6. WHEN the fake fails the first fetch THEN the repo SHALL show `fetch-failing` and accept a create (R4.1).
7. WHEN the test runs on `2068e40f` THEN it SHALL fail via a ceiling of R6.3, not hang; the test SHALL release the fake on every exit path (drop guard).
8. WHEN the Build pipeline runs THEN the test SHALL run and pass on macOS, Linux and Windows.
9. WHEN `cargo test -p pernix-daemon` runs THEN the existing daemon suite SHALL stay green, including `crates/pernix-daemon/tests/sync.rs` adoption and failure cases.

## Non-Functional Requirements

### Code Architecture and Modularity
- Store keeps the P3 D2 shape: an owned job with no `Repo` borrow, folded back by the engine. No new thread, crate edge or dependency.

### Performance
- Repos with a local `pernix` branch: open adds 0 git spawns (R1.7).
- First fetch: same git spawn count as today, moved threads.
- K18 budgets and `perf.rs` unchanged; perf workflow run only if design shows a budget can move.

### Security
- First-fetch job runs with the same `GitEnv` as scheduled fetches; credential filter per Q4.

### Reliability
- Crash or stop mid-fetch leaves the clone as before the fetch, or with only `refs/remotes/origin/pernix` moved (R3.5).

### Usability
- No new user-visible text or state beyond Q1's pick of an existing state.

## Decisions taken (review)

- **D1.** P1 startup in scope: not under the mutex, but daemon serves nothing until fetch returns. Same symptom.
- **D2.** "Within existing budgets" read as F10 request limits used as ceilings, ordering proved by events (human ruling 2026-12-01 on timing tests). K18 times stay in `perf.rs`.
- **D3.** Writes to a pending repo refused with existing `unavailable` (R3.2). Creating an orphan before the fetch would break R2.1 (extra root commit, unrelated merge).

## Open questions

1. [ ] **Q1 Pending state.** Which existing state does a slot show while its first fetch is pending?
   - O1 `in-sync`, `lastFetch: null`. System reads "In sync", "Last fetch: Never". No change, but "In sync" is false.
   - O2 `local-commits-only` (info tone). Reads "Local commits only": true in effect (nothing from remote yet), not its literal meaning (commits waiting to push).
   - O3 `fetch-failing { reason: "first fetch running" }`. Wrong tone ("bad") and detail text for a fetch that has not failed.
   - O4 new state `fetching`: wire variant, generated TS type, UI word. User-visible change, needs approval.
   - **Recommended: O2.** Visible, existing, info tone, closest meaning.
2. [ ] **Q2 Post-fetch errors on bind.** Today `POST /api/repos/login` returns `IdentityUnset`, remote `ForeignBranch` or worktree errors synchronously. After the move they arrive after the route answered.
   - O1 Route answers success; error shows as `unreadable { reason }` + report (R4.4, R5.4). `pernix.user` stays written when the later open fails (today it is not).
   - O2 Check identity (`user.name`, `user.email`) before the fetch and refuse up front. Refuses clones that would adopt fine without identity: success behaviour change.
   - **Recommended: O1.**
3. [ ] **Q3 Partial-clone lazy fetch (F7).** In scope?
   - O1 Yes: local git children never lazy-fetch, and fetch jobs bring complete data-branch objects. Not a move to the Net thread; touches git version floor (2.31.0).
   - O2 No: own spec. F7 recorded.
   - **Recommended: O2.**
4. [ ] **Q4 Credential filter on first fetch (F6).** Today the first fetch runs every credential helper; all later fetches drop `PROMPTING` helpers (R13.2).
   - O1 Apply the `FetchJob` filter and classification. A clone whose only helper prompts then shows `fetch-needs-credentials` and creates locally instead of adopting (its later fetches already fail today).
   - O2 Keep first fetch unfiltered. Success unchanged, but a Net-thread job can raise an OS dialog (breaks R13.2).
   - **Recommended: O1.**
