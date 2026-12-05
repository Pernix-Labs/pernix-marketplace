---
status: approved
createdAt: 2026-11-17T11:42:58Z
updatedAt: 2026-11-17T12:08:29Z
approvedAt: 2026-11-17T11:48:59Z
---

# Requirements: Store

**Spec ID:** 2026-11-17-store
**Author:** architect worker, task_d6fc20aa5a0e

## Introduction

Breakdown row P3 of Pernix (`proposal.md` §4). Fills `crates/pernix-store`: durable storage of board items as plain files in git. On-disk format for the P2 `pernix-model` types, lossless round trip, orphan branch `pernix` as a linked worktree at `<repo>/.pernix/`, per-developer dir, content seal, debounced commit, push, fetch and merge as callable operations with an injected clock, union merge for JSONL, last-writer-wins (LWW) for one developer on two machines, in-memory index from a cold scan. The store alone creates, commits, pushes, fetches and merges `pernix`. One PR, merges and passes tests alone.

## Alignment with Product Vision

- Charter K8 (Done immutable), K12 (history), K13 (threads), K16 (files per developer in git), K18 (Rust, performance, heap allocations), K24 (post images in attachments), K25 (annotation notes with line ranges).
- Human condition on storage, binding (plan.md P41, verbatim): "D1 I accept it if the platform can manage this branch with the agents' help and we won't be facing many conflicts." Drives R9-R13 and R17.
- Rulings under plan P41: Q3 a (one merged board, both logins shown as the human), Q9 b (push only to repos the developer owns, commit locally elsewhere), Q10 a (data commits unsigned). Foreman rulings on this spec's gaps: see Decisions. Decided by default 12-15: approved Spec docs live only on the item; folder repos without git are off the board; Done items stay in `items/`; attachment size caps (P2 R15.3: images 10 MiB, other files 5 MiB).
- `proposal.md` §1.7 and `research/storage.md` (ST) §2-§10, §12 (E1-E5), §14 (R1-R9). Rulings win over designs, designs over proposal.
- Merged P1 (`docs/specs/2026-11-17-platform-skeleton/`): crate layers, `deny-pure.toml`, pinned `[workspace.dependencies]`, test hygiene R5.3, OQ2 (git spawning decided here). Merged P2 (`docs/specs/2026-11-17-model-rules/`): types to persist; design "Integration Points" hands P3 persistence, content hashes, line counts, seal checks.

## Goals

- **G1.** Every P2 `Item`, with all nested state, saves to files and loads back equal. Property test proves it.
- **G2.** `<repo>/.pernix/` is a linked worktree of orphan branch `pernix`, created on a repo without one and adopted on a repo or remote that has one, invisible to `main` and to every feature branch and worktree.
- **G3.** Commit, fetch, merge and push run without any human or agent touching git. No store operation leaves a git conflict state, a lock or a torn file in `.pernix/`. Every case the store cannot resolve returns a typed error.
- **G4.** Tests prove conflict rarity and automatic resolution for every D1 scenario in R17.
- **G5.** Cold scan of 300 items builds the index in under 200 ms. Allocation bounds hold, verified by tests. `pernix-model` and `pernix-rules` stay pure.

## Non-goals

- **NG1.** Orca reads, repo discovery from `orca repo list`. P4. The store takes repo paths from its caller.
- **NG2.** Engine, API, the daemon loop that schedules commit, push and fetch, file watching (`notify`), event emission to watchers. P5, P7. The store exposes the operations and their due times (R9.1, R10.1, R11.1).
- **NG3.** Resolving which GitHub login a clone belongs to (gh accounts, push access probes). P5. The store persists and reads `pernix.user` (R7) and never runs `gh`.
- **NG4.** CLI commands (`pernix repo init`, `pernix sync`, `pernix item path`, reseal). P6.
- **NG5.** Migration of `docs/specs/*`, plan.md, registry.md. P13.
- **NG6.** Local per-machine state (`~/.pernix/state.db`: watch cursors, bindings, unread). P7.
- **NG7.** Writes into the dir of a login outside the human's own logins. K16 is per developer. Reading every developer's dir is in scope (R14).
- **NG10.** The command that sets `pernix.push`. P6. The store reads the key and exposes the setter (R11.2).
- **NG8.** Product rules (transitions, immutability checks on commands). P2 rules decide; the store persists what the engine hands it and refuses only storage-level violations (R12.3).
- **NG9.** UI rendering of `tampered`, conflict notices, errors. W2-W4.

## Definitions

- **Repo.** A git working copy given by the caller. **Main checkout.** The main worktree of that repo's common git dir.
- **Data branch.** Local branch `pernix`, orphan (no shared history with `main`). **Data worktree.** `<main checkout>/.pernix/`, the linked worktree of the data branch.
- **Login.** Value of git config `pernix.user` of the repo, lowercased. **Own dir.** `.pernix/<login>/`.
- **Own logins.** The set of the human's GitHub logins the caller passes (P5 resolves it), always including the login. Ruling Q3 a, decision DC3.
- **Item dir.** `.pernix/<login>/items/<item id>/`.
- **Store write.** A file change made through the store API. **Foreign edit.** Any change under the data worktree not made by a store write or a store merge.
- **Sync.** Fetch, merge, push of the data branch.
- **Side.** The local or the remote tip of the data branch during a merge.
- **Terminal item.** Status Done or Abandoned (P2 R18).

## Requirements

### Requirement 1: Data branch layout

**User Story:** As the human, I want item data as plain files in one predictable layout, so that agents can read it and git can merge it.

#### Acceptance Criteria

1. WHEN the store writes an item THEN its files SHALL live under the item dir: `item.md`, `history.jsonl`, `assignments.jsonl`, `threads/<thread id>.jsonl`, `attachments/`, plus any further file design.md names for nested state that is neither a flat scalar nor a JSONL record stream.
2. WHEN the data branch is created THEN its root SHALL hold a schema marker file with a schema version and a `.gitattributes` that sets `merge=union` for `*.jsonl` and disables end-of-line conversion for every path.
3. WHEN files are checked out on macOS, Windows or Linux, with any `core.autocrlf` value, THEN their bytes SHALL be identical on all three, so hashes and seals match across machines.
4. WHEN the store derives a path on disk THEN each component SHALL come from ids, the login or fixed names, and SHALL be valid and collision-free on case-insensitive file systems and on Windows (no reserved names, no trailing dot or space, no `\ : * ? " < > |`). The user-supplied attachment file name SHALL be kept in metadata and returned verbatim on load.
5. WHEN a full on-disk path is formed THEN design.md SHALL state the longest relative path under the data worktree and how Windows paths over 260 chars are handled.
6. IF the schema marker names a version newer than the store supports THEN the store SHALL refuse every write to that repo with `SchemaTooNew { found, supported }` and SHALL still serve reads it can parse.

### Requirement 2: `item.md` format

**User Story:** As an agent, I want `item.md` to read like the spec files I know, so that `cat` shows the item.

#### Acceptance Criteria

1. WHEN `item.md` is written THEN it SHALL be a frontmatter block between `---` lines followed by the description markdown, byte-for-byte verbatim (P2 R15.1).
2. WHEN the frontmatter is written THEN it SHALL be flat: one top-level key per line, each value a scalar or a list of scalars, no nesting, anchors, tags or multi-line scalars. design.md SHALL define the exact YAML subset, the quoting rule and the escape set.
3. WHEN a title or any text scalar holds `:`, `#`, quotes, leading or trailing spaces, non-ASCII, or YAML keywords (`null`, `true`, `no`) THEN it SHALL round-trip unchanged.
4. WHEN the same item is saved twice THEN the bytes SHALL be identical (fixed key order, fixed formatting), so commits show only real changes.
5. WHEN the frontmatter is written THEN it SHALL carry a write revision and write time used by LWW (R10.5).
6. WHEN a frontmatter key is unknown THEN load SHALL fail with `Corrupt { path, line, reason }`, not drop it.

### Requirement 3: JSONL record files

**User Story:** As the human, I want history, assignments, threads and notes as append-only lines, so that two machines' appends merge without conflict.

#### Acceptance Criteria

1. WHEN a record is added THEN the store SHALL append exactly one newline-terminated JSON object line and SHALL NOT rewrite earlier lines.
2. WHEN a record changes later (assignment end, pause, push; thread resolve or reopen; note edit or delete) THEN the store SHALL append an update line, and load SHALL fold lines in order into the current value.
3. WHEN a line refers to an actor THEN it SHALL store the full identity (human, system, or agent handle, agent, model, foreman bit), never a per-item intern index (`ActorRef::Agent(u16)`), so lines from two machines stay meaningful after a union merge. The same SHALL hold for any other per-item index in P2 types (assignment index, QA run index): disk uses a stable key design.md names.
4. WHEN a line is written THEN it SHALL carry a unique identity (idempotency key and fingerprint for events, record id plus write time otherwise), so load drops lines duplicated by a merge.
5. WHEN lines from two sides arrive out of time order THEN load SHALL order them by write time with a deterministic tie-break, and SHALL rebuild `History` with `seq` 1..n that passes `History::from_persisted`.
6. WHEN a line fails to parse THEN load SHALL return `Corrupt { path, line, reason }` and SHALL NOT drop the line silently or modify the file.

### Requirement 4: Attachments, post images, notes (K24, K25)

**User Story:** As the human, I want images on posts, markdown docs and annotation notes stored with the item, so that evidence and feedback stay together.

#### Acceptance Criteria

1. WHEN attachment bytes are stored THEN the store SHALL compute size, SHA-256 content hash and, for markdown, line count, and SHALL return them for the P2 `Attachment` record.
2. IF bytes exceed `IMAGE_MAX` for an image or `FILE_MAX` for any other file THEN the store SHALL reject with `TooLarge { limit, size }` and write nothing.
3. WHEN a post carries images THEN each image SHALL be stored once under `attachments/` with origin `{ thread, post }`, and the post line SHALL reference it by attachment id.
4. WHEN a new version of a Spec doc or custom markdown file is stored THEN it SHALL be a new attachment; earlier versions' bytes SHALL stay readable (P2 R16.8).
5. WHEN notes and request-changes submissions are stored THEN each SHALL keep its target attachment id, 1-based inclusive line range, number, body, author, time, draft or sent state and submission id, and load SHALL return them unchanged.
6. WHEN attachment bytes are read THEN the store SHALL stream them from disk and SHALL NOT keep them in memory after the call.

### Requirement 5: Lossless round trip

**User Story:** As the engine, I want `load(save(item)) == item`, so that persistence never changes state.

#### Acceptance Criteria

1. WHEN any `Item` valid under P2 shape rules is saved and loaded THEN the result SHALL equal the original (`==`), including `history`, `actors`, `docs`, `review`, `qa`, `pr`, `assignments`, `attachments`, `threads`, `notes`, `submissions`, `relates_to`, `outcome`.
2. WHEN a property test generates arbitrary valid items and command sequences THEN round trip SHALL hold after every save, incremental appends included.
3. WHEN a loaded item is saved unchanged THEN no file SHALL change (R2.4).
4. IF a P2 type cannot be persisted losslessly as merged THEN the PR SHALL change it minimally, list the change in the PR body, and keep `pernix-model` and `pernix-rules` pure.

### Requirement 6: Data worktree bootstrap and adoption

**User Story:** As the human, I want the store to set up `.pernix/` on any of my repos without me running git, so that the board just works.

#### Acceptance Criteria

1. WHEN bootstrap runs on a repo with no local or remote data branch THEN the store SHALL create orphan branch `pernix` with the schema marker and `.gitattributes`, add the data worktree at `<main checkout>/.pernix/`, and append `.pernix/` to `.git/info/exclude`.
2. WHEN bootstrap is called with a path inside any linked worktree of the repo THEN it SHALL resolve the main checkout and act there, never creating `.pernix/` in a linked worktree.
3. WHEN the remote has a data branch and the local repo has none THEN bootstrap SHALL create the local branch from the remote tip and add the data worktree (adoption).
4. WHEN the local data branch exists but its worktree is missing, moved or pruned THEN bootstrap SHALL repair or re-add it without losing commits.
5. WHEN bootstrap runs again on a set-up repo THEN it SHALL change nothing (idempotent); `.git/info/exclude` SHALL hold `.pernix/` once, with prior content, missing trailing newline or CRLF preserved.
6. IF `.pernix/` exists and is not the data worktree THEN bootstrap SHALL return `PathOccupied { path }` and SHALL NOT delete or move it.
7. IF a branch named `pernix` exists without the schema marker at its root THEN bootstrap SHALL return `ForeignBranch` and SHALL NOT write to it.
8. IF the data branch is checked out in another worktree THEN bootstrap SHALL return `BranchCheckedOutElsewhere { path }`.
9. IF the path is not in a git repo, or the repo is bare THEN bootstrap SHALL return `NotARepo` or `BareRepo` (decided default 13).
10. WHEN bootstrap finishes THEN `git status` in the main checkout SHALL be clean of `.pernix/`, `main` and every feature branch SHALL track 0 files under `.pernix/`, and no linked worktree SHALL contain `.pernix/` (ST E1).

### Requirement 7: Developer identity (`pernix.user`)

**User Story:** As the human with two gh logins, I want each clone bound to one login once, so that `gh auth switch` never moves my board.

#### Acceptance Criteria

1. WHEN bootstrap runs and the repo's git config has `pernix.user` THEN the store SHALL use it and ignore any login the caller passes.
2. WHEN `pernix.user` is unset and the caller passes a login THEN the store SHALL validate it as a GitHub login, store it lowercased in the repo's local git config and use it from then on.
3. IF `pernix.user` is unset and no login is passed THEN the store SHALL return `UserUnset` and write nothing.
4. WHEN the store creates an item THEN it SHALL write it under the own dir.
5. WHEN the store writes an existing item THEN it SHALL write in the dir of the login that holds the item, if that login is in the own logins; concurrent writes from clones bound to different own logins SHALL resolve by LWW (R10.5). IF the holding login is outside the own logins THEN the store SHALL return `NotOwnItem { login }` and write nothing. Branch-root files of R1.2 are the only writes outside login dirs.
6. WHEN the caller passes the own logins THEN the store SHALL validate and lowercase each and SHALL NOT persist the set.
7. WHEN the store reads THEN it SHALL read every login dir on the data branch.
8. The store SHALL NOT run `gh` or read gh config.

### Requirement 8: Writes and durability

**User Story:** As the human, I want every accepted change on disk before the API answers, so that a crash never loses it.

#### Acceptance Criteria

1. WHEN a store write returns success THEN its bytes SHALL be on disk, replaced atomically (no reader ever sees a partial file), and SHALL survive a process kill.
2. WHEN a process is killed at any point of a write, commit, merge or push THEN the next store operation on that repo SHALL recover to a consistent state: every completed store write is present, and uncommitted store writes are committed by the next commit.
3. WHEN the store starts on a repo THEN it SHALL tell uncommitted store writes left by a crash apart from foreign edits (R13), without asking anyone.
4. WHEN two processes try to write the same repo's data branch THEN exactly one SHALL hold the write lock; the other SHALL get `Locked { holder }`. A lock left by a dead process SHALL be reclaimed automatically.

### Requirement 9: Commit

**User Story:** As the human, I want store writes committed automatically, so that git always holds my board.

#### Acceptance Criteria

1. WHEN a store write happens at time `t` (injected clock) THEN the store SHALL report a commit due at `t + 2 s`; each later write before that time SHALL move the due time to its own `t + 2 s`. Commit SHALL be a callable operation; the store SHALL NOT run timers.
2. WHEN commit runs THEN it SHALL commit all pending store writes as one commit on the data branch, staging only paths the store wrote, with message `pernix: <summary> [skip ci]`.
3. WHEN commit runs THEN repo hooks SHALL NOT run, and the commit SHALL NOT be signed, whatever `core.hooksPath`, `commit.gpgSign` or global hooks say (ST E5, Q10 a).
4. WHEN commit runs THEN it SHALL use the repo's configured `user.name` and `user.email`. IF either is unset THEN it SHALL return `IdentityUnset` and keep the writes on disk for the next attempt.
5. WHEN commit runs THEN it SHALL NOT touch `HEAD`, the index or the working tree of the main checkout or any other worktree, and SHALL NOT trigger `git gc` in the foreground.
6. WHEN nothing is pending THEN commit SHALL be a no-op that spawns no process and touches no file.

### Requirement 10: Fetch and merge

**User Story:** As the human with two machines, I want the store to merge my board from the remote by itself, so that I never resolve a conflict.

#### Acceptance Criteria

1. WHEN fetch last ran at `t` THEN the store SHALL report fetch due at `t + 5 min`. Fetch SHALL be a callable operation.
2. WHEN fetch finds the remote data branch ahead or diverged THEN the store SHALL merge it into the local data branch and update the data worktree, without a merge or rebase in progress at any observable point, and SHALL leave no `MERGE_HEAD`, rebase dir, unmerged index entry or conflict marker in `.pernix/` on success, error or kill.
3. WHEN both sides appended to the same JSONL file of a non-sealed item THEN the merge SHALL keep every line of both sides (union), and load SHALL dedupe per R3.4. Files of a sealed item SHALL NOT be union-merged (R10.13).
4. WHEN the sides changed disjoint item dirs or different login dirs THEN the merge SHALL produce no LWW event.
5. WHEN both sides changed the same `item.md` since the merge base THEN the store SHALL resolve by last writer wins: the side with the later write time (R2.5), then the higher revision, then a deterministic tie-break design.md names, wins the whole frontmatter and description.
6. WHEN LWW resolves between two non-terminal sides THEN the store SHALL append a history event holding every losing value with both write times, so nothing is lost (proposal §1.7). If P2's `Op` lacks a variant for it, R5.4 applies.
7. WHEN one side of an LWW is a terminal item and the other is not THEN the terminal side SHALL win regardless of time (K8, P2 R18), the sealed item's files SHALL stay byte-identical to the terminal side, and the other side's data SHALL go to quarantine per R12.6 (DC5).
8. WHEN the remote data branch has no common history with the local one (two machines bootstrapped before either pushed) THEN the merge SHALL combine them like any diverged pair; identical branch-root files SHALL NOT conflict.
9. WHEN other binary or non-JSONL files conflict (same attachment path, different bytes) THEN the store SHALL keep both versions, name the cause in a typed report, and SHALL NOT lose either.
10. WHEN a merge changes files THEN the store SHALL return the ids of items whose files changed and update the index by re-reading only those items.
11. IF the remote has no data branch, or the repo has no remote THEN fetch SHALL succeed as a no-op.
12. IF fetch fails (network, auth, missing remote, host unreachable) THEN it SHALL return a typed error, keep local data untouched, and stay callable on the next due time.
13. WHEN a merge brings any change to a sealed item's dir (other side's edits, late history, thread or assignment lines, attachments) THEN the merged item dir SHALL equal the sealed side byte for byte, and the incoming bytes SHALL go to quarantine per R12.6 (DC5).

### Requirement 11: Push

**User Story:** As the human, I want my board pushed only where I own the repo, so that colleagues never see it on org repos (Q9 b).

#### Acceptance Criteria

1. WHEN a commit lands at `t` and the push policy allows the remote THEN the store SHALL report push due at `t + 60 s`, unless a push is already due earlier. Push SHALL be a callable operation.
2. WHEN push policy is evaluated THEN the default SHALL allow a remote when its GitHub owner equals the login, or when the repo's local git config `pernix.push` is `true`; every other remote SHALL be commit-only. The store SHALL read `pernix.push` and expose a function that sets it in local git config (the command is P6). The policy SHALL be injectable. (DC2.)
   - Amended 2026-12-05 (foreman ruling 2026-12-05, told to the human in the thread, not objected to: `pernix repo push <repo> off` stops pushing at any time, including on a repo the bound login owns; human ruling 2026-12-05, verbatim: "Bind automatically but do not push. Push only on manual `pernix repo login` or `pernix repo push` or when the first item is created for that repo."): `pernix.push = false` SHALL always win: the remote is commit-only whatever its owner. A clone with `pernix.bind = auto` and `pernix.push` unset SHALL be commit-only until a trigger: `pernix repo login` or the first item created in that repo (both record `pernix.bind = manual`, after which the owner match above applies to `origin`), or `pernix repo push <repo> on` (`pernix.push = true`). Fetch stays allowed. Otherwise the default above is unchanged.
3. WHEN push runs THEN it SHALL push only the data branch and SHALL NEVER force-push.
4. WHEN the remote rejects the push as non-fast-forward THEN the store SHALL fetch, merge (R10) and retry, a bounded number of times design.md fixes, then return `PushRaced`.
5. IF the remote rejects the push for any other reason (protected branch, ruleset, permission, auth) THEN the store SHALL return a typed error naming the reason, keep the local commits, and SHALL NOT retry until the next due time.
6. WHEN the policy forbids the remote THEN push SHALL be a no-op success and SHALL NOT contact the remote.

### Requirement 12: Seal and `tampered` (K8)

**User Story:** As the human, I want terminal items sealed, so that a changed Done item is visible.

#### Acceptance Criteria

1. WHEN an item becomes Done or Abandoned THEN the store SHALL compute a seal: SHA-256 over the sorted list of (relative path, content SHA-256) of every file in the item dir, `history.jsonl` included as it stands after the terminal transition, and SHALL record it in the same commit. The seal value SHALL sit outside the hashed set: its own file, or defined as the hash of everything before the seal line; design.md picks one (DC5).
2. WHEN the seal is checked THEN the store SHALL return `SealCheck::Match` or `SealCheck::Mismatch` with the check time, as the P2 observation input for `tampered`.
3. WHEN an item is sealed THEN the store SHALL NEVER append to, rewrite, add or delete any file of that item dir, merges included. A store write that targets it SHALL return `Sealed { item }` and write nothing (K8, K12, DC5).
4. WHEN a seal mismatches THEN the store SHALL NOT revert or rewrite the item's files; the files and git history SHALL stay as they are for a human to inspect.
5. WHEN files of a sealed item are checked out on another OS THEN the seal SHALL match (R1.3).
6. WHEN data for a sealed item arrives after the seal (losing side of terminal-wins LWW, late events, posts, assignment updates or attachments from another clone) THEN the store SHALL commit those bytes to the quarantine area on the data branch, add nothing to the item, and return `LateForSealed { item, paths }`, exactly as DC1 handles foreign edits.
7. WHEN any byte in a sealed item's dir differs from the sealed state (changed, added or deleted file, history included) THEN the seal check SHALL return `Mismatch` (`tampered`).

### Requirement 13: Foreign edits and corrupt files

**User Story:** As the human, I want hand edits and broken files detected and reported, so that nothing is silently lost (D1).

#### Acceptance Criteria

1. WHEN the store scans, commits or merges THEN it SHALL detect foreign edits under the data worktree: modified, added or deleted files and stray git state.
2. WHEN a foreign edit touches a non-terminal item THEN the store SHALL preserve the foreign bytes in a commit on the data branch, restore the item's files to the last store-written version, and return `ForeignEdit { item, paths }`. (DC1.)
3. WHEN a foreign edit touches a sealed item THEN R12.4 and R12.7 SHALL apply and the item SHALL report `Mismatch`.
4. WHEN a file fails to parse (local corruption, or arriving through a merge) THEN load SHALL return `Corrupt { path, line, reason }`; the index SHALL list the item as unreadable with that error; the file SHALL stay unchanged; other items SHALL load.
5. WHEN a foreign edit or corrupt file exists THEN it SHALL NOT block commit, fetch, merge or push of other items.
6. WHEN the data worktree itself is deleted (`rm -rf .pernix`) THEN the next operation SHALL repair it from the data branch (R6.4) and report the uncommitted store writes lost with it, if any, by path.

### Requirement 14: In-memory index

**User Story:** As the engine, I want an in-memory index of every item from a cold scan, so that board queries never touch disk.

#### Acceptance Criteria

1. WHEN the store opens a set of repos THEN it SHALL build the index by a cold scan of every `item.md` frontmatter in every login dir, reading no description, history, thread or attachment bytes, except the seal check of R12.2.
2. WHEN the index is built THEN each entry SHALL hold at least: id, login, repo, project, type, status, status time, title, assignee, agent, model, dependencies with gate point, write time and revision, sealed state, and unreadable error if any.
3. WHEN the engine implements P2's `Board` THEN the index SHALL provide id lookup, dense indices `0..len`, the summary fields and dependency slices without copying. design.md SHALL say where `impl Board` lives without adding a same-layer edge `store -> rules` unless it records the ruling P1 D3 asks for.
4. WHEN a full item is requested THEN the store SHALL load it from disk on demand; the index SHALL NOT hold bodies, history or attachments.
5. WHEN the same item id appears in two repos of one project (two clones on one machine) THEN the index SHALL keep the entry from the repo listed first and report `DuplicateItem { id, repos }`.
6. WHEN a store write or merge changes an item THEN the index SHALL update that entry only.

### Requirement 15: Typed errors

**User Story:** As the daemon, I want every store failure as a typed error, so that the UI can show it and nothing hangs in git.

#### Acceptance Criteria

1. WHEN any store operation fails THEN it SHALL return one `StoreError` enum variant with data fields (path, item, remote, git exit code and stderr excerpt where relevant), never a bare string.
2. WHEN a `StoreError` is displayed THEN it SHALL be one line naming the repo, the path or item, and the next action.
3. WHEN any operation returns, errors included, THEN `.pernix/` SHALL hold no git conflict state, no stale lock the store created and no temp file (R10.2).
4. WHEN a git operation meets a lock held by another live git process THEN the store SHALL retry within a bound design.md fixes, then return `GitBusy` with data kept on disk.

### Requirement 16: Git access

**User Story:** As the human, I want git used the same way my own git runs, without prompts or dialogs.

#### Acceptance Criteria

1. WHEN fetch or push contacts a remote THEN it SHALL use the repo's remote configuration and the user's existing credentials (credential helpers, SSH config and agent).
2. WHEN fetch or push runs THEN it SHALL NEVER prompt for input or raise an OS dialog: missing or rejected credentials SHALL return `AuthFailed { remote }`.
3. WHEN design.md picks a git library or the `git` executable THEN it SHALL justify the choice on performance, heap allocations, binary size and Windows support. IF it spawns `git` THEN design.md SHALL amend P1 rule D4 (spawning only in `pernix-orca`, `pernix-svc`) to add `pernix-store`, and SHALL state the minimum git version.
4. IF the needed git is missing or older than that minimum THEN the store SHALL return `GitUnsupported { found, need }` at bootstrap.
5. WHEN the store reads item data THEN it SHALL read worktree files and SHALL NOT run git.

### Requirement 17: D1 proof tests

**User Story:** As the human, I want tests that prove conflicts are rare and resolve themselves, so that my D1 condition holds.

#### Acceptance Criteria

Each scenario runs against scratch repos and a local bare remote, with the injected clock, and ends with: no unresolved conflict, no git conflict state in any `.pernix/`, every store write of every side present after the final sync, and the expected typed reports only.

1. WHEN two clones of one developer write concurrently to disjoint items for many rounds of write, commit, fetch, merge, push in shuffled order THEN every sync SHALL succeed with zero LWW events.
2. WHEN two clones write to the same non-terminal item between syncs THEN exactly one LWW event per conflicting item SHALL appear, holding the losing values; appended history, thread and assignment lines of both sides SHALL survive.
3. WHEN one clone makes an item terminal and the other edits it (fields, history, posts, assignments, attachments) before syncing THEN after sync the item dir SHALL be byte-identical to the terminal side on both clones, the seal SHALL match on both, the second clone's data SHALL be in quarantine on the data branch, and `LateForSealed` SHALL be reported.
4. WHEN two clones bootstrap independently and then sync THEN the unrelated histories SHALL merge with no conflict.
5. WHEN many linked worktrees with feature branches of the same repo exist and run commits, checkouts, `git worktree add/remove/prune`, `git status`, `git stash -u` and `git clean -fdx` in the main checkout and in linked worktrees, interleaved with store writes, commits and syncs THEN `.pernix/` SHALL survive intact, no feature branch SHALL carry a `.pernix/` path, and every store operation SHALL succeed or return `GitBusy` then succeed on retry.
6. WHEN a store process is killed during write, commit, merge and push (each point exercised) THEN the next operation SHALL recover per R8.2 with no data loss.
7. WHEN the remote is ahead, diverged, or rejected the push once (race) THEN sync SHALL converge with no force-push.
8. WHEN `item.md`, a JSONL line or an attachment is hand-edited, truncated or filled with garbage, locally and arriving through a merge THEN the store SHALL detect it, report the typed error of R13, and keep every version of the bytes reachable in git.
9. WHEN a terminal item's file is hand-edited, `history.jsonl` included, or a file is added to or deleted from its dir THEN the seal check SHALL report `Mismatch` and the store SHALL leave the dir unchanged.
10. WHEN two developers (two logins) push to the same remote data branch THEN their dirs SHALL merge with zero LWW events.
11. WHEN two clones bound to two own logins of the human edit the same item between syncs THEN the item SHALL stay in its creator's dir, one LWW event SHALL record the losing values, and a login outside the own logins SHALL get `NotOwnItem`.

### Requirement 18: Test hygiene

**User Story:** As the human, I want store tests isolated from my machine, so that they never touch my repos or credentials.

#### Acceptance Criteria

1. WHEN a test runs git THEN it SHALL run in scratch repos under a temp dir, with a scratch `HOME` (and `USERPROFILE` on Windows), `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` pointed at empty files, and no `CLAUDE_CONFIG_DIR` or `ORCA_*` in its env (P1 R5.3).
2. WHEN a test needs a remote THEN it SHALL use a local bare repo in its temp dir; no test SHALL contact a network remote or use the human's credentials, SSH keys or gh auth.
3. WHEN tests run THEN they SHALL invoke no `claude`, `agy`, `opencode`, `orca` or `gh`, and raise no OS dialog.
4. WHEN `cargo test --workspace --locked`, clippy `-D warnings`, fmt and both `cargo deny` steps run on macOS, Windows and Linux CI THEN all SHALL pass on the P3 PR alone.

## Non-Functional Requirements

### Code Architecture and Modularity
- `pernix-store` keeps edge `store -> model` only, unless design.md records a ruling (P1 D3). One module per concern: layout and paths, frontmatter codec, JSONL codec, item load and save, attachments, worktree bootstrap, git access, sync (commit, fetch, merge, push), seal, index, errors.
- Sync operations take `now: Millis` and return the next due times. No timers, threads or async runtime inside the store unless design.md justifies one.
- `pernix-model` and `pernix-rules` stay pure: `deny-pure.toml` bans step green. A P2 change is minimal and listed in the PR body (R5.4).

### Performance (K18)
- Cold scan of a 300-item fixture (realistic sizes: 1-3 KB `item.md`, deps, 10 % terminal with attachments) builds the index in under 200 ms, release build, warm file cache, measured on the dev Mac and recorded in the PR. A CI test asserts a regression ceiling design.md fixes.
- Seal checks of every terminal item in that fixture finish in under 500 ms and do not delay index readiness.
- Cold scan reads frontmatter through one reused buffer per scan and borrows `&str` slices from it; per indexed item it allocates at most the bound design.md states (expected: title plus dependency list). A counting-allocator test enforces the bound.
- Index entry size is stated in design.md (target about 128 B plus title).
- Saving an item rewrites only changed files and appends only new lines.
- design.md justifies parser and buffer choices and every third-party crate: exact pin `=x.y.z`, `default-features = false`, entry in `[workspace.dependencies]` with its reason (P1 R2.3).

### Security
- Writes stay inside the data worktree: every path component is validated (R1.4), no `..`, no symlink followed out of the item dir.
- No prompts, no OS dialogs, no credentials handled by the store (R16.2).
- Push policy defaults to commit-only for remotes the developer does not own (R11.2).

### Reliability
- No operation leaves git conflict state, a torn file or a stale store lock (R8, R15.3).
- Every store write survives a kill (R8.1). Every byte of every side survives a merge (R10).
- Fetch and push failures never block local writes or commits.

### Usability
- Agents read items with `cat`: `item.md` frontmatter and JSONL lines are readable text.
- Every typed error names repo, path or item, and the next action (R15.2).

## Decisions

Product gaps raised during drafting, decided by foreman 2026-11-17 (ask msg_9b751d12a32f, answer msg_b452ef953d82; DC5 msg_2596ae24df21). Criteria above cite them.

- **DC1. Foreign edit of a non-terminal item.** The store commits the foreign bytes to a quarantine path on the data branch, restores its own version, and reports `ForeignEdit`. Nothing is lost and P2 rules are never bypassed (R13.2).
- **DC2. Push policy.** A remote is pushed when its GitHub owner equals the login, or when per-clone git config `pernix.push = true`. The store reads the flag and exposes its setter; the command that calls it is P6 (R11.2). Covers org repos the human owns, such as `Pernix-Labs/pernix-marketplace`. Amended 2026-12-05 (foreman ruling 2026-12-05, told to the human in the thread, not objected to: `pernix repo push <repo> off` stops pushing at any time, including on a repo the bound login owns; human ruling 2026-12-05, verbatim: "Bind automatically but do not push. Push only on manual `pernix repo login` or `pernix repo push` or when the first item is created for that repo."): `pernix.push = false` wins over the owner match, and an automatically bound clone (`pernix.bind = auto`, `pernix.push` unset) does not push until a trigger (R11.2 amendment).
- **DC3. Items of the human's other logins.** Ruling Q3 a means the human acts on every item of their own logins from any clone. The caller passes the own logins (P5 resolves; the store never runs `gh`). Each item stays in the dir of the login that created it, new items go under the clone's `pernix.user`, LWW covers concurrency, and logins outside the set stay read-only with `NotOwnItem` (R7.4-R7.6, R17.11).
- **DC4. Settled without a ruling, derivable.** Terminal side wins LWW (K8, R10.7). Store never runs `gh`; the caller passes the login when `pernix.user` is unset (R7). Missing `user.name` or `user.email` returns `IdentityUnset` and keeps writes on disk (R9.4). Git library vs spawning `git` is decided in design.md (R16.3).
- **DC6. R3.5 per-clone order (record-only)** (foreman msg_465977d020b6, at design approval). R3.5 reads: the merge orders new lines deterministically; load keeps file order and derives `seq` 1..n from it; `seq` is a per-clone position, never written to files. Design D5, D17.
- **DC5. Sealed item is byte-frozen, history included** (foreman msg_2596ae24df21, amendment at requirements approval). K8 makes Done immutable and K12 makes history the audit trail, so the seal covers every file of the item dir, `history.jsonl` included as it stands at the terminal transition; the seal value sits outside the hashed set. After sealing the store never appends to or rewrites any file of the item, merges included. Data arriving later for a sealed item (losing side of terminal-wins LWW, late events from another clone) goes to quarantine on the data branch with a typed report, like DC1. Any byte difference is `Mismatch`. Replaces the history-append exception of the earlier draft (R10.3, R10.6, R10.7, R10.13, R12.1, R12.3, R12.6, R12.7, R13.3, R17.3, R17.9).
