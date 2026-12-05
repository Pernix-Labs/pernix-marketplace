---
status: approved
createdAt: 2026-11-17T12:01:43Z
updatedAt: 2026-11-17T12:08:50Z
approvedAt: 2026-11-17T12:08:50Z
---

# Design: Store

**Spec ID:** 2026-11-17-store
**Requirements:** [requirements.md](./requirements.md)

## Overview

`crates/pernix-store` persists P2 `Item`s as plain files on orphan branch `pernix`, checked out at `<main checkout>/.pernix/`. Synchronous library, no async runtime, no timers. Reads use `std::fs` only. Every git touch goes through one module, `git.rs`, which spawns the real `git` binary (D1). Three ideas carry the D1 condition:

1. **The data worktree's git index is the write journal (D3).** Every save updates that index in the same call. Index ≠ HEAD means pending store writes. Worktree ≠ index means a foreign edit. No extra journal format, nothing to reconcile after a kill.
2. **The store merges, git never does (D4).** Fetch only moves `refs/remotes/origin/pernix`. A pure Rust plan resolves every path of base, ours and theirs (union, LWW, sealed freeze, quarantine). Plumbing writes the result tree and commit, then fast-forwards the worktree. Git never sees a conflict, so `.pernix/` never holds conflict state.
3. **Nothing is deleted, only quarantined (D10).** Foreign bytes, late data for sealed items and both-sides binary clashes go to a content-addressed quarantine on the data branch with a typed report.

Measured on the dev Mac (scratch repos, isolated HOME and git config, git 2.54): orphan branch via `hash-object` + `mktree` + `commit-tree` + `update-ref`; nested worktree at `.pernix` leaves main `git status` clean and is absent from linked worktrees; `git clean -fdx` and `git stash -u|--all` in main leave `.pernix` intact; `git clean -ffdx` deletes it (R13.6 repair, D16); `core.hooksPath=<missing dir>` suppresses `reference-transaction` and `post-checkout`; `commit-tree` does not sign even with `commit.gpgSign=true`; in-tree `* -filter` beats a global `core.attributesFile` filter; a missing-but-registered worktree needs `worktree add --force`; `read-tree -m -u` + `update-ref` fast-forwards the worktree with clean status. Spawn cost: `/usr/bin/git` shim 12.6 ms, `$(git --exec-path)/git` 7.1 ms, shell baseline 2.3 ms per call.

## Code Reuse Analysis

### Existing Components to Leverage
- **P2 `pernix-model`**: every persisted type, `History::from_persisted` (seq continuity), `Id::from_raw`/`Display`, `parse_*` text validators, `GitSha::parse`, `ContentHash`, `IMAGE_MAX`/`FILE_MAX`, `SealCheck`. The store re-validates every value it reads through these, so a hand edit can never produce an invalid `Item`.
- **P2 `pernix-rules`** (dev-dependency only, D14): `apply`/`create` drive command sequences in the round-trip property test (R5.2). `counts_toward_cap` defines what P5's `Board` adapter computes from index entries.
- **P2 test patterns**: counting allocator of `crates/pernix-rules/tests/alloc.rs` (copied, test-only `#![allow(unsafe_code)]`); `proptest` from `[workspace.dependencies]`.
- **P1**: workspace lints, `deny-pure.toml` (unchanged), CI legs on 3 OSes (unchanged), test hygiene helper shape of `crates/pernix-daemon/tests/version.rs` (temp HOME).
- **Storage research** (`research/storage.md` §2-§10, E1-E5): layout, flat frontmatter, union JSONL, seal, in-memory index.

### Integration Points
- **P5 engine**: owns the clock, entropy and the loop. Calls `Repo::save` after `apply`, `Repo::due` to schedule, `commit`/`fetch`/`merge_fetched`/`push`/`record_push` when due. Implements `pernix_rules::Board` over `store::Index` (D14). Resolves the own logins and passes them in (DC3). Shows `StoreError`s and reports.
- **P6 CLI**: `pernix repo init` = `Repo::open`; `pernix sync` = `Repo::sync`; push opt-in = `Repo::set_push` (DC2); `pernix item path` = `Repo::item_dir`.
- **P7 watch**: consumes the changed item ids `merge_fetched` returns; adds `notify` itself.
- **P8 service**: runs `pernixd` as a GUI-subsystem exe on Windows; `git.rs` already sets `CREATE_NO_WINDOW` so no console flashes.

## Architecture

```mermaid
graph TD
  subgraph pernix-store
    lib[lib.rs: Store facade, re-exports]
    repo[repo.rs: Repo, lock, intents, recovery, foreign scan, commit, due]
    wt[worktree.rs: bootstrap, adopt, repair, exclude]
    itemio[item_io.rs: load, save, Persisted cache]
    fm[frontmatter.rs: YAML subset codec]
    lines[lines.rs: JSONL DTOs, Op mapping]
    text[text.rs: time, actor, enum names]
    att[attach.rs: staging, sha256, lines]
    seal[seal.rs]
    q[quarantine.rs]
    merge[merge.rs: pure plan + apply]
    remote[remote.rs: fetch, push, policy, owner]
    index[index.rs: cold scan, Entry]
    layout[layout.rs: paths, names, login]
    git[git.rs: the only spawner]
    err[error.rs: StoreError]
  end
  lib --> repo & index
  repo --> wt & itemio & merge & remote & q & seal & git
  itemio --> fm & lines & att & seal & layout
  lines --> text
  fm --> text
  index --> fm & seal & layout
  merge --> lines & fm & q & git
  remote --> git
  wt --> git
  pernix-store --> model[pernix-model]
```

Commit and sync (one repo, injected `now`):

```mermaid
sequenceDiagram
  participant E as engine (P5)
  participant R as Repo
  participant G as git (child)
  E->>R: save(item, now) [lock held: &mut]
  R->>R: render changed files, tmp + rename, write intent
  R->>G: update-index --add -z --stdin (paths)
  R-->>E: Ok, commit due now+2s
  E->>R: commit(now) when due
  R->>G: status (foreign scan) -> quarantine if any
  R->>G: write-tree, commit-tree --no-gpg-sign, update-ref CAS
  E->>R: fetch_job() -> FetchJob (owned, no lock)
  E->>G: FetchJob::run(): fetch origin +refs/heads/pernix:refs/remotes/origin/pernix
  E->>R: merge_fetched(result, now)
  R->>G: commit pending, status, merge-base, ls-tree x3, cat-file --batch
  R->>R: merge::plan(base, ours, theirs) (pure)
  R->>G: hash-object -w, read-tree/update-index/write-tree (tmp index), commit-tree, update-ref CAS
  R->>G: read-tree -m -u old new (worktree fast-forward)
  R-->>E: Outcome { changed ids, reports }
  E->>G: PushJob::run(): push --porcelain origin pernix:pernix (no force)
  E->>R: record_push(result, now)
```

### Design decisions

- **D1 Spawn the `git` executable; amend P1 D4.** Compared for this workload (commit at most every 2 s, fetch every 5 min, push every 60 s, reads never touch git):

  | | `git2` (libgit2) | `gix` | `git` executable (chosen) |
  |---|---|---|---|
  | Push | yes | not implemented | yes |
  | Credentials | own path; helpers via `Cred::credential_helper`, no GCM UI policy, libssh2 ignores most of `~/.ssh/config` | partial | exactly the user's: helpers, GCM, ssh config and agent |
  | Merge driver / attrs | yes | partial | not needed (D4) |
  | Binary size (stripped) | +1.5-3 MB, C build, OpenSSL on Linux | +4-8 MB, ~100 crates | +0 |
  | Daemon heap / RSS | odb caches, pack mmaps in `pernixd` | same | out of process, freed on exit |
  | Windows | C toolchain, schannel | ok | Git for Windows, already required by Orca |
  | Cost per call | µs | µs | 5-15 ms mac/linux, 15-40 ms Windows (est.) |

  Spawn cost is paid at most 4-6 times per 2 s commit window and once per save; it buys credential parity, zero binary growth and no daemon heap. P1 D4 becomes: "Process spawning only in `pernix-orca`, `pernix-svc` and `pernix-store` (`git` only, only from `git.rs`), and `xtask`." P1 crate table row `pernix-store`: May spawn processes **yes (git)**; Async **no** (sync API, D2). Recorded here per requirements R16.3; P1 files are not edited.
  - **Binary.** Resolved once per `Repo::open`: `git --exec-path` then `<exec-path>/git[.exe]` if it exists, else `git` from PATH. Skips the macOS `xcrun` shim (12.6 → 7.1 ms) and the Windows `cmd\git.exe` launcher.
  - **Minimum git 2.31.0** (`rev-parse --path-format=absolute`; `worktree repair` is 2.30). Parsed from `git version` (`2.54.0 (Apple Git-157)`, `2.47.1.windows.1`). Older or missing: `GitUnsupported { found, need }` / `GitMissing`.
  - **Fixed argv prefix** on every call: `-c core.hooksPath=<common>/pernix/no-hooks` (never created), `-c gc.auto=0`, `-c maintenance.auto=false`, `-c core.autocrlf=false`, `-c core.safecrlf=false`, `-c core.fsmonitor=false`, `-c commit.gpgSign=false`, `-c user.useConfigOnly=true`, `-c core.askPass=`, `-c credential.interactive=never`, `-c advice.detachedHead=false`; Windows adds `-c core.longpaths=true`. Push adds `--no-verify`, commit-tree adds `--no-gpg-sign`.
  - **Env**: inherit the user's env (ssh agent, helpers need it), then remove every `GIT_*` except `GIT_SSH`, `GIT_SSH_COMMAND`, `GIT_SSH_VARIANT`; remove `GIT_ASKPASS`, `SSH_ASKPASS`; set `GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never`, `SSH_ASKPASS_REQUIRE=never`, `LC_ALL=C`, `LANGUAGE=`. If neither `GIT_SSH_COMMAND` nor `core.sshCommand` is set, set `GIT_SSH_COMMAND=ssh -o BatchMode=yes -o ConnectTimeout=15`. Plus `GitEnv` overrides from the caller (tests).
  - **Process**: stdin null unless fed, stdout/stderr piped, Windows `creation_flags(CREATE_NO_WINDOW)`. Timeout: local ops 30 s, fetch/push 120 s, polled with `try_wait` every 20 ms, then kill and `GitTimeout`. Big stdin feeds (`cat-file --batch`) write from a scoped thread to avoid pipe deadlock.
  - **Busy**: stderr `Unable to create '*.lock'` or `cannot lock ref` → retry after 20, 40, 80, 160, 320, 640 ms (≈1.3 s), then `GitBusy { op }` (R15.4). A lock under `<common>/worktrees/<data wt id>/` or `refs/heads/pernix.lock` older than 10 s while the store lock is held is a leftover of a killed child: removed, one retry.
- **D2 Sync API, network outside `&mut`.** All `Repo` methods are blocking and take `&mut self`; P5 calls them from its blocking pool. Fetch and push are owned `FetchJob`/`PushJob` values (paths + env, `Send`) that run without borrowing `Repo`, so a 120 s network stall never blocks saves. Their results are folded back by `merge_fetched`/`record_push`. P1 table said store "Async/I/O: yes"; async buys nothing here (files are KBs, git is a child process), so no `tokio` edge.
- **D3 Data worktree index as journal.** `save` writes files (tmp + rename), then one `git update-index --add -z --stdin` for the touched paths: blobs land in the object db and the index in the same call. Consequences:
  - pending = `index ≠ HEAD` (`diff-index --cached --name-only -z HEAD`, at open); in memory afterwards.
  - foreign edit = `worktree ≠ index` or untracked (`status --porcelain=v1 -z --untracked-files=all --no-renames --ignored=no`).
  - a kill between rename and update-index is closed by the **save intent** `<common>/pernix/intent`: NUL-separated paths written before the first rename, removed after update-index. At open, listed paths with worktree ≠ index get `update-index` (completed write), not quarantine (R8.3).
  - restore source for foreign edits is the index blob (`checkout-index -f --`), which already holds uncommitted store writes, so nothing the store wrote is lost even when a hand edit lands inside the 2 s window.
  - commit = `write-tree`, `commit-tree -p <head>`, `update-ref refs/heads/pernix <new> <head>`: atomic by CAS; a kill anywhere before the ref update leaves only dangling objects.
- **D4 Store-side merge.** `merge_fetched`: commit pending; foreign scan; `merge-base ours theirs` (none → empty base, R10.8; criss-cross → first base, safe because JSONL union ignores base and LWW is a total order); `ls-tree -r -z` of base, ours, theirs; `merge::plan` (pure, below); blobs for "both changed" paths via one `cat-file --batch`; new blobs via `hash-object -w --stdin`; result tree via a temp index (`GIT_INDEX_FILE=<common>/pernix/merge.index`: `read-tree ours`, `update-index --index-info`, `write-tree`); `commit-tree -p ours -p theirs`; merge intent; `update-ref` CAS; `read-tree -m -u ours new` in `.pernix`; intent removed. Git's own merge, rebase and union driver are never invoked, so there is no `MERGE_HEAD`, rebase dir, unmerged entry or marker at any point (R10.2). `.gitattributes merge=union` stays for R1.2 and for git tools that read it.
  - `plan(base, ours, theirs) -> Plan { entries, quarantine, reports, lww_events, changed_items }`, per item dir first, then per path:
    1. **Sealed pre-pass** (DC5, R10.7, R10.13). Item sealed on a side = `<dir>/seal` exists in that tree. Sealed on one side only: that side's dir wins byte for byte; every path of the other side under the dir that differs goes to quarantine, report `LateForSealed`. Sealed on both and different: winner by LWW key (step 3) on the sealed sides, loser's differing paths to quarantine.
    2. **Per path** (`b`, `o`, `t` = oid or absent): `o == t` keep; `t == b` keep `o`; `o == b` take `t`, except `t` absent (a deletion only a foreign commit can make): keep `o`, report `ForeignCommit`. Both changed: `*.jsonl` → union (D5); `item.md`/`state.json` → LWW unit (step 3); anything else → keep `o`, `t` bytes to quarantine, report `MergeKeptBoth { path }` (R10.9).
    3. **LWW unit** = `item.md` + `state.json` of one item (D8). If both sides changed the unit and the units differ: key = (`wrote`, `rev`, unit bytes) compared lexicographically, larger wins (bytes tie-break is identical on every machine). Winner's two files kept; one `lww` history line appended to the merged `history.jsonl` holding the loser's two files verbatim (R10.6). Disjoint items and other login dirs never reach this step (R10.4).
  - Commits in `ours..theirs` without trailer `Pernix-Store: 1` (`log --format=%H%x00%(trailers:key=Pernix-Store,valueonly)%x00` one spawn) → `ForeignCommit { sha, paths }`; their content is accepted as merged history (already reachable), then caught by parse (`Corrupt`) or seal (`Mismatch`) like any file (R17.8).
- **D5 JSONL order fixed by the merging clone, load keeps file order.** Union result = all `o` lines in order, then `t` lines not byte-equal to an `o` line, in `t` order. Load assigns `seq` 1..n in file order after dropping byte-identical duplicates (R3.4) and calls `History::from_persisted`. `seq` is never written into any file, so item dirs and seals converge byte-identical across clones (D17). Consequences, per clone:
  - **Merging clone** (runs `merge::plan`, both sides changed the file): its own lines keep their positions; the other side's new lines land after them. Its `seq` stays a prefix (P2 R17.5).
  - **Fast-forwarding clone** (fetches a merge commit that descends from its tip, so per path `o == b`, take `t`): takes the merged file as is. Its own lines that the merging clone placed after its lines move back: `seq` shifts. Example: A `[a1,a2]`, B `[b1,b2]`; A merges and pushes `[a1,a2,b1,b2]`; B fast-forwards and `b1` goes from `seq` 1 to 3.
  - **When a shift can happen**: only on a clone that fast-forwards to a merge made by another clone of the same item's same JSONL file, i.e. both clones appended to one item between syncs (R17.2 case; disjoint items never). Criss-cross (both clones merge before either pushes): each keeps its own prefix for that round; the next sync makes one side fast-forward and shift.
  - **Convergence**: once a merge commit is shared by both clones the file bytes are identical, so order and `seq` agree from then on until the next concurrent append.
  - **What must not key on `seq`**: idempotency already keys on the idem key (`k` + fingerprint, P2 D9 backward scan), so replay is unaffected by position. Stable event identity for P5/P7 = (`k`, index of the event within that key's group in file order); groups are never split by the merge (lines of one command are written in one save and stay adjacent in both union branches). P7 watch cursors and unread markers must key on that identity (or on a per-item set of seen identities), never on `seq`. UI and CLI order history for display by `at`, file order as tie-break, not by `seq`. `seq` remains a per-clone position for `History::from_persisted` only.
  This is how R3.5 is met (DC6 in requirements.md, D17).
- **D6 Save by snapshot diff.** `Repo` keeps `Persisted` per touched item (filled by `load`, `create`, `save`): line counts of append-only streams (history, actors, attachments, submissions, posts per thread) and a 64-bit FNV-1a of the last rendered snapshot of each mutable record (assignment by dispatch id, thread state, note, review round, QA run, `item.md`, `state.json`). `save` renders each record into one reused `Vec<u8>`, hashes, and appends only what differs. No coupling to which `Op` touched what; the round-trip property test with real rules sequences proves completeness. Missing cache (item not loaded in this process) → one load to rebuild it.
- **D7 Stable identities on disk** (R3.3). Actor = text `human` | `system` | `<handle> <agent> <model|_>[ foreman]` (all validated ASCII without spaces; `_` marks no model and is outside the model grammar, so a v0.0.5 line `<handle> <agent> foreman` still names model `foreman`; amended 2026-12-05, v0.0.4 e2e E2). `Item.actors` order lives in `actors.jsonl` (append-only), so single-writer round trip is exact; lines from another side resolve by text, unknown identities are appended to the table at load. Per-item indices become keys: assignment index → dispatch id; QA run index → run attachment id; waiver case index stays (immutable within a run); review round `n` is already a key.
- **D8 LWW unit and P2 change.** Mutable non-record state (doc gates and approvals, review and QA counters and holds, PR state) lives in `state.json` beside `item.md`; records live in JSONL (union). `item.md` carries `rev` (+1 per rewrite of the unit) and `wrote` (save `now`). P2 change, minimal: `Op::Lww(Box<LwwLoss>)` with `pub struct LwwLoss { pub won_at: Millis, pub lost_at: Millis, pub item_md: Box<str>, pub state: Box<str> }` in `history.rs`, re-exported. Rules never construct or match it (verified: rules only construct `Op`s, no exhaustive match), so no rules change. Event: actor `System`, key `lww-<16 hex of sha256(loser unit)>`, fingerprint 0, `at = max(wrote)`: identical bytes when two clones resolve the same pair, so the union dedupes it. Losing commands' own history lines stay (union): the audit shows them, the `lww` line shows they lost.
- **D9 Seal file outside the hashed set** (DC5). `<item dir>/seal` = `sha256:<64 hex>\n`. Value = SHA-256 over, for every file in the dir except `seal`, sorted by relative path bytes (`/` separators): `path` bytes, `0x00`, 32-byte content SHA-256. `history.jsonl` included as written by the terminal save. Written in the save whose item status is terminal and `seal` absent; same `update-index`, same commit. Sealed = `seal` exists. Check = recompute from the worktree: `Match` iff equal and status terminal; any differing, added or removed file, `seal` missing on a terminal item, or `seal` present on a non-terminal item → `Mismatch` (R12.7). Afterwards every save of that item → `Sealed { item }`; the merge freezes it (D4 step 1).
- **D10 Content-addressed quarantine.** Bytes at `<own login>/quarantine/<32 hex of sha256>.bin`, manifest `<own login>/quarantine.jsonl`: `{"at","why","item","path","blob","src"}` (`why`: `foreign-edit | late-for-sealed | kept-both | foreign-delete`; `src`: `worktree` or commit sha). Identical bytes from two clones share one file. Written as ordinary store writes (D3), committed with the next commit. Restored files come from the index (D3). Every quarantine yields a report naming item and paths.
- **D11 Store lock.** `<common>/pernix/lock`, `std::fs::File::try_lock` (stable since 1.89, toolchain 1.100), held for the `Repo` lifetime; content `pid=<n> at=<rfc3339>` for `Locked { holder }`. The OS drops it when the process dies (R8.4).
- **D12 Text encodings.** Time: `YYYY-MM-DDTHH:MM:SS.mmmZ` for years 0000-9999, decimal ms otherwise (lossless for every `i64`, readable in practice; hand-written civil-date math, no crate). Ids: model `Display`/`parse`. Hashes: `sha256:<hex>`. Enums: kebab names from fixed tables in `text.rs` (`in-progress`, `code-review`, `one-off`, ...), exhaustive `match` both ways, so a new P2 variant fails to compile here.
- **D13 serde DTOs in the store, model untouched.** `lines.rs` defines `#[derive(Serialize, Deserialize)]` line structs borrowing from the model on write and from the read buffer on read (`#[serde(borrow)] Cow<'a, str>`; owned only when JSON escapes exist). Converters map DTO ↔ model and validate through P2 parsers. Keeps serde and actor/key mapping out of `pernix-model` (P2 design's "P3 adds serde derives" is dropped: derives on model types cannot express D7).
- **D14 `impl Board` lives in P5.** `Index` exposes dense `0..len`, id lookup, entries with `status`, `ty`, `skips`, `assignee`, `repo` and `deps: &[Dependency]` (borrowed, no copy). P5 implements `Board` over it and computes `counts_toward_cap` from those fields (same predicate as `pernix_rules::counts_toward_cap`). No `store -> rules` normal edge. Tests take `pernix-rules` as a **dev-dependency** (same-layer, dev only; ruled D18).
- **D15 Push policy.** `trait PushPolicy { fn allows(&self, r: &RemoteInfo<'_>) -> bool }`; `DefaultPolicy`: `pernix.push == true`, or host `github.com`/`ssh.github.com` and owner equals the login, case-insensitive (DC2). Remote = `origin` only, URL from `git remote get-url origin` (applies `insteadOf`); forms `git@host:O/R(.git)`, `ssh://[user@]host[:port]/O/R`, `https://[user@]host/O/R`. No `origin` → commit-only, fetch no-op (R10.11). `Repo::set_push(bool)` writes `pernix.push` to local config (`git config --local`). Amended 2026-12-05 (foreman ruling 2026-12-05, told to the human in the thread, not objected to: `pernix repo push <repo> off` stops pushing at any time, including on a repo the bound login owns; human ruling 2026-12-05, verbatim: "Bind automatically but do not push. Push only on manual `pernix repo login` or `pernix repo push` or when the first item is created for that repo."): `Repo` decides before the policy: `pernix.push = false` → no push; `pernix.bind = auto` with `pernix.push` unset → held, no push; else `DefaultPolicy`. `Repo::mark_bind` records `pernix.bind` (`auto` before an automatic bind, `manual` on `pernix repo login`); `Repo::release_hold` (first item created) records `pernix.bind = manual` without setting `pernix.push`, so the owner match applies to `origin` (R11.2 amendment).
- **D16 Recovery at open** (R8.2, R13.6), in order: take store lock; resolve git; worktree check (missing dir but admin dir present: read pending entries from the orphaned `<common>/worktrees/<id>/index` via `GIT_INDEX_FILE` + `diff-index --cached HEAD`, `worktree add --force`, put them back with `update-index --index-info` + `checkout-index`, report `WorktreeRepaired { restored }`; admin dir gone too: re-add, report `WorktreeRepaired { lost_pending: true }`); finish a merge intent (`HEAD == old`: CAS + `read-tree -m -u`; `HEAD == new`: `read-tree --reset -u new`); finish a save intent; delete `.~px*` temp files; clear stale git locks (D1); foreign scan; pending = `diff-index`; commit due = now if pending.
- **D17 `seq` is a per-clone position** (foreman msg_465977d020b6, ruling on O1). `seq` is derived from file order at load, never an identity, never written into any file; files and seals converge byte-identical across clones after a shared merge. Later specs key watch cursors and unread markers on event identity (`k`, group index) and order history for display by `at` with file order as tie-break (D5). R3.5 amended record-only as requirements DC6.
- **D18 Dev-only edge `pernix-store -> pernix-rules`** (foreman msg_465977d020b6, ruling on O2, P1 D3). `[dev-dependencies]` only, for R5.2 command-sequence round trips; no normal edge, no effect on any binary.

## Components and Interfaces

### Public API (`lib.rs`)

```rust
pub struct RepoOpts<'a> {
    pub path: &'a Path,                       // any path inside any worktree of the repo
    pub login: Option<&'a str>,               // used only when pernix.user is unset (R7.2)
    pub own_logins: &'a [&'a str],            // DC3; pernix.user always added
    pub policy: &'a dyn PushPolicy,
    pub git: GitEnv,                          // env overrides; tests inject scratch HOME etc.
    #[doc(hidden)] pub crash_at: Option<CrashPoint>, // test fault injection (abort at point)
}
pub struct GitEnv { pub clear: bool, pub set: Vec<(OsString, OsString)>, pub remove: Vec<OsString> }

pub struct Repo { /* paths, login, own, git, lock, head, pending, due, persisted, buf */ }
impl Repo {
    pub fn open(o: &RepoOpts<'_>, now: Millis) -> Result<(Repo, Vec<StoreError>), StoreError>; // R6, R7, D16
    pub fn login(&self) -> &str;
    pub fn data_dir(&self) -> &Path;                                    // <main>/.pernix
    pub fn item_dir(&self, id: ItemId) -> Option<PathBuf>;
    pub fn load(&mut self, id: ItemId) -> Result<Item, StoreError>;     // R5; fills Persisted
    pub fn stage(&mut self, bytes: &[u8], media: &MediaType) -> Result<Staged, StoreError>; // R4.1-4.2
    pub fn create(&mut self, item: &Item, now: Millis) -> Result<(), StoreError>;           // own dir (R7.4)
    pub fn save(&mut self, item: &Item, now: Millis) -> Result<(), StoreError>;             // R7.5, R8, R12.3
    pub fn open_attachment(&self, item: ItemId, at: AttachmentId) -> Result<File, StoreError>; // R4.6
    pub fn seal_check(&self, id: ItemId, now: Millis) -> Result<(SealCheck, Millis), StoreError>;
    pub fn due(&self) -> Due;                                           // R9.1, R10.1, R11.1
    pub fn commit(&mut self, now: Millis) -> Result<Outcome, StoreError>;
    pub fn fetch_job(&self) -> Option<FetchJob>;                        // None: no origin
    pub fn merge_fetched(&mut self, r: FetchResult, now: Millis) -> Result<Outcome, StoreError>;
    pub fn push_job(&self) -> Option<PushJob>;                          // None: policy no / nothing ahead
    pub fn record_push(&mut self, r: PushResult, now: Millis) -> Result<Outcome, StoreError>;
    pub fn sync(&mut self, now: Millis) -> Result<Outcome, StoreError>; // commit+fetch+merge+push, ≤3 race retries
    pub fn set_push(&mut self, on: bool) -> Result<(), StoreError>;     // DC2
}
pub struct Staged { pub size: u64, pub hash: ContentHash, pub lines: Option<u32> } // feeds NewAttachment
pub struct Due { pub commit: Option<Millis>, pub push: Option<Millis>, pub fetch: Millis }
pub struct Outcome { pub changed: Vec<ItemId>, pub reports: Vec<StoreError> }
impl FetchJob { pub fn run(&self) -> FetchResult }   // no &Repo borrow (D2)
impl PushJob  { pub fn run(&self) -> PushResult }

pub struct Index { /* entries, by_id, repos, logins, interned strings */ }
impl Index {
    pub fn scan(repos: &[&Repo]) -> (Index, Vec<StoreError>);          // R14.1, R14.5
    pub fn verify_seals(&mut self, repos: &[&Repo], now: Millis);      // after readiness (NFR)
    pub fn refresh(&mut self, repo: &Repo, ids: &[ItemId]);            // R14.6
    pub fn put(&mut self, repo: &Repo, item: &Item);                   // after save, no disk read
    pub fn len(&self) -> u32; pub fn get(&self, ix: u32) -> &Entry; pub fn index(&self, id: ItemId) -> Option<u32>;
    pub fn repo_key(&self, e: &Entry) -> &RepoKey;
}
```

`Store` facade (`Vec<Repo>` + `Index`) is a thin convenience for P5; nothing in it is required by tests.

Due rules: save at `t` → `commit = Some(t + 2000)` (each save moves it, R9.1). Commit landing at `t` with policy allowing → `push = Some(min(push, t + 60000))`. Fetch run at `t` → `fetch = t + 300000`; at open `fetch = now`. Failed fetch/push keeps the next interval (R10.12, R11.5).

### Modules

| File | Purpose | Notes |
|---|---|---|
| `git.rs` | `Git` (binary, prefix, env), `run`, `run_input`, `batch_cat`, version, busy retry, timeout | only `std::process` user in the workspace's runtime crates besides orca/svc |
| `worktree.rs` | resolve main checkout (`worktree list --porcelain -z`, first entry), common dir, bootstrap, adopt, repair, `info/exclude` | R6 |
| `repo.rs` | `Repo`, lock, intents, recovery, foreign scan, commit, due, push records | R8, R9, R13, D3, D16 |
| `item_io.rs` | load (all files of one item dir), save (D6), create | R2-R5, R7 |
| `frontmatter.rs` | YAML subset reader (borrowed slices) and writer | R2 |
| `lines.rs` | serde DTOs per line kind, `Op` ↔ JSON mapping, fold rules | R3, R4.5 |
| `text.rs` | time, actor text, enum name tables, hex | D7, D12 |
| `attach.rs` | staging (`<common>/pernix/staging/<sha256>`), limits, SHA-256 streaming, markdown line count, disk names | R4 |
| `seal.rs` | seal compute and check | D9 |
| `quarantine.rs` | add entry (bytes + manifest line) | D10 |
| `merge.rs` | pure `plan`, `union`, `lww`; `apply` via `git.rs` | D4, D5, D8 |
| `remote.rs` | `FetchJob`, `PushJob`, results, stderr classification, URL owner, `PushPolicy` | R10-R11, D15 |
| `index.rs` | `Index`, `Entry`, cold scan, refresh | R14 |
| `layout.rs` | path builders, login validation, name safety | R1.4-1.5 |
| `error.rs` | `StoreError`, `Display` | R15 |

## Data Models

### Branch layout (R1)

```
.pernix/                                  data worktree of orphan branch `pernix`
  pernix.toml                             "schema = 1\n"
  .gitattributes                          "* -text -filter -ident -working-tree-encoding\n*.jsonl merge=union\n"
  <login>/                                lowercase GitHub login, [a-z0-9-]{1,39}
    items/<it_xxxxxxxxxx>/
      item.md                             frontmatter + description (LWW unit)
      state.json                          docs, review, qa, pr scalars (LWW unit)
      actors.jsonl                        Item.actors in order
      history.jsonl                       events
      assignments.jsonl                   assignment snapshots, key dispatch id
      attachments.jsonl                   attachment metadata, key attachment id
      attachments/<at_xxxxxxxxxx>.<ext>   bytes; ext png|jpg|gif|webp|md|bin from MediaType
      threads/<th_xxxxxxxxxx>.jsonl       open, posts, state lines
      notes.jsonl                         note snapshots, deletions, submissions
      reviews.jsonl                       review round snapshots, key n
      qa.jsonl                            QA run snapshots, key run attachment id
      seal                                terminal items only (D9)
    quarantine/<32 hex>.bin               D10
    quarantine.jsonl
```

Files absent when empty (no record yet). Original attachment name only in `attachments.jsonl` (R1.4). Every component is an id, a login, a fixed name or hex: no reserved names, no case clash, no forbidden chars. Longest relative path: `<39>/items/it_x{10}/attachments/at_x{10}.webp` = 90 bytes (quarantine 87). Windows: absolute path ≤ 260 when the main checkout path is ≤ 161 bytes; beyond that Rust `std::fs` switches to `\\?\` paths itself and git runs with `core.longpaths=true` (R1.5). Schema: `pernix.toml` must be exactly `schema = <u32>\n`; `> 1` → `SchemaTooNew` on every write, reads continue (R1.6).

### `item.md` (R2)

```markdown
---
id: it_3f9a01c2d4
type: spec
status: in-progress
statusSince: 2026-11-17T08:40:02.113Z
title: "Agents declare: when a thread needs the human"
project: github:avataraps/claude-marketplace
repo: github:avataraps/claude-marketplace
agent: claude
model: claude-opus-5-5
effort: medium
assignee: term_8ca9cfc5-1b2c-4d5e-8f90-a1b2c3d4e5f6 claude claude-opus-5-5
blockedBy: [it_77d0cf6943 start 2026-11-16T10:00:00.000Z]
skips: []
autoApprove: [requirements, design, tasks]
autoMerge: false
branch: avataraps/spec-x
head: 9f2c0d4e1a7b5c3d2e1f0a9b8c7d6e5f4a3b2c1d
createdBy: human
humanGo: true
relatesTo: []
rev: 14
wrote: 2026-11-17T08:40:02.113Z
---
Description markdown, verbatim to EOF.
```

Grammar (writer emits exactly this; reader accepts exactly this, else `Corrupt { path, line, reason }`):
- Line 1 `---\n`; then `key: value\n` lines; then `---\n`; rest of file = description bytes (may be empty). LF only; CR, BOM, tabs, comments, indentation, duplicate or unknown keys → `Corrupt`.
- Key order fixed as above; `None` fields omitted (`agent`, `model`, `effort`, `branch`, `head`, `outcome`); lists always written (possibly `[]`). `assignee` omitted = `Assignee::None`; `human`; or actor text. `outcome`: `merged | report | dropped | superseded it_x`.
- Scalar: **plain** iff it matches `[A-Za-z0-9_][A-Za-z0-9_./@+:-]*`, does not end with `:`, and is not (case-insensitive) `true false yes no on off null ~ y n`; else **double-quoted** with escapes `\\ \" \n \r \t` and `\u00XX` for other C0, DEL; non-ASCII raw UTF-8. Booleans `true`/`false` only for bool keys; integers decimal only for `rev`.
- List: `[a, b]` on one line, elements are scalars (same plain/quoted rule; plain elements may contain spaces only where the element grammar defines tokens: `blockedBy` = `<item id> <until> <time>`).
- Reader borrows `&str` from the read buffer; unescapes into the owned target only for quoted values.

### `state.json` (D8)

Pretty JSON (2-space, fixed key order, trailing LF), keys omitted when default:
`{"docs":[{"kind":"requirements","gate":"approved","current":"at_…","submittedAt":…,"approval":{"by":"human","via":"ui","quote":…,"at":…,"hash":"sha256:…"},"changesOn":…},…3],"review":{"rejections":0,"overrides":0,"heldSince":…,"lastReviewed":"<sha>"},"qa":{"phase":"cases","caseAuthor":"<actor>","cases":"at_…","caseReview":["<actor>","pass"],"rejections":0,"overrides":0,"heldSince":…},"pr":{"number":12,"head":"<sha>","ci":"red-flake","ciAt":…,"conflict":false,"verdict":"pending","verdictAt":…,"permission":…,"merged":…,"cleanupDone":false}}`. `docs` absent ⇔ `Item.docs == None`.

### JSONL lines (R3, R4)

One object per line, LF-terminated, keys in fixed order, written by `serde_json` (compact). `w` = save time of a snapshot line. Fold: snapshot streams keep the line with max `w` per key, file order breaks ties; collection order = first appearance of the key.

| File | Line | Key / fold |
|---|---|---|
| `actors.jsonl` | `{"a":"<actor>"}` | order = `Item.actors`; dedupe by text |
| `history.jsonl` | `{"k":"<idem>","fp":"<16 hex>","at":…,"a":"<actor>","op":"<kebab variant>",…fields}` | append-only, `seq` = position (D5) |
| `assignments.jsonl` | `{"d":"ctx_…","t":"task_…","wt":"…","a":"<actor>","started":…,"end":{"at","reason","cause"}?,"pushed":"<sha>"?,"pause":{…}?,"fate":"removed"|{"kept":"…"}?,"w":…}` | snapshot by `d` |
| `attachments.jsonl` | `{"id":"at_…","name":"…","media":"png"|{"other":"…"},"size":…,"hash":"sha256:…","lines":…?,"kind":"spec-doc-design"|"review-report-2"|…,"origin":"item"|{"thread":"th_…","post":"po_…"},"by":"<actor>","at":…}` | append-only |
| `threads/<th>.jsonl` | `{"t":"open","by":"<actor>","at":…}` first; `{"t":"post","id":"po_…","by":…,"at":…,"body":"…","needsReply":true,"images":["at_…"],"cites":["it_…"]}`; `{"t":"state","open":true}` or `{"t":"state","by":…,"at":…,"note":…}` + `"w"` | posts append-only; state snapshot (max `w`); thread order = `thread-opened` order in history, unknown last by `(at, id)` |
| `notes.jsonl` | `{"t":"note","id":"nt_…","target":"at_…","n":3,"from":12,"to":18,"body":"…","by":…,"at":…,"sent":"rc_…"?,"w":…}`; `{"t":"del","id":"nt_…","w":…}`; `{"t":"sub","id":"rc_…","by":…,"at":…,"target":"at_…","notes":["nt_…"]}` | note snapshot by id (del wins if max `w`); subs append-only |
| `reviews.jsonl` | `{"n":2,"from":"<sha>"?,"to":"<sha>","report":"at_…"?,"by":"<actor>"?,"verdict":"pass"?,"w":…}` | snapshot by `n` |
| `qa.jsonl` | `{"run":"at_…","by":…,"head":"<sha>","at":…,"cases":[{"case":"docs/test-cases/…","outcome":"fail-code","waiver":{"reason":"…","followUp":"it_…"}?}],"w":…}` | snapshot by `run` |

`op` payloads: variant name kebab-cased (`status`, `agent-model`, `doc-approved`, `thread-opened`, `qa-run`, `lww`, …), fields camelCase as in P2; `Box<Approval>`, `Box<Note>`, `Box<Waiver>`, `[DocState; 3]` embed the same objects as `state.json`/`notes.jsonl`; index fields per D7 (`"d"` for assignment ops, `"run"` for `qa-run` and `waiver`). Every variant has a golden line in `tests/fixtures/lines.jsonl`.

### Index entry (R14)

```rust
pub struct Entry {
    pub id: ItemId,                 // 5
    pub repo: u16, pub project: u16, pub login: u16,
    pub ty: ItemType, pub status: Status, pub skips: Skips, pub seal: SealState, // u8 each
    pub assignee: Who,              // None | Human | Agent(u32 interned handle)
    pub agent: Option<u32>, pub model: Option<u32>, // interned
    pub status_since: Millis, pub wrote: Millis, pub rev: u32,
    pub title: Box<str>,            // 16 + heap
    pub deps: Box<[Dependency]>,    // 16 + heap (empty: no alloc)
    pub error: Option<Box<StoreError>>, // unreadable (R13.4)
}
```

`SealState`: `Open` (non-terminal, no `seal`), `Unchecked` (sealed, not yet verified), `Checked(SealCheck, Millis)`. `Who` mirrors `Assignee` with an interned handle. `GitOp` names the git step (`Bootstrap`, `Save`, `Commit`, `Fetch`, `Merge`, `Push`, `Config`).

About 96 B + title + deps; size asserted ≤ 112 B in a unit test. Interned tables are `Vec`s with linear lookup (a handful of distinct repos, logins, agents, models; handles tens). `by_id: HashMap<ItemId, u32>` reserved to the dir count.

## Performance and allocations (K18)

- **Cold scan**: per repo, `read_dir(<login>/items)` per login; one reused `PathBuf` (push/pop) and one reused 8 KiB `Vec<u8>`; `File::open` (std's on-stack CString for paths < 384 B: no alloc) + `read` until the closing `---\n` (frontmatter > 64 KiB → `Corrupt`); description never read. Parse borrows slices; copies out only `title` (one exact-size `Box<str>`) and `deps` (count `,` first, exact `Box<[_]>`). Per item: ≤ 3 heap allocations (std `DirEntry` name, title, deps), ≤ 4 with a first-seen interned string; enforced by `tests/alloc.rs` (300-item fixture minus empty fixture, divided by 300).
- Estimate: 300 × (open + 8 KiB read + close ≈ 20-30 µs) ≈ 10 ms. Budget 200 ms release (NFR), regression ceiling in CI 2 s debug.
- **Seal checks**: separate `verify_seals` after readiness; 64 KiB reused read buffer, streaming SHA-256 (sha2 uses SHA-NI / ARMv8 SHA via runtime detection); per-dir path list reused across items. Budget 500 ms for 30 terminal items with attachments.
- **Load**: one item dir; each file read into the reused buffer, lines parsed with `serde_json::from_slice` into borrowed DTOs; allocations = the `Item`'s own heap only.
- **Save**: renders into the reused buffer; unchanged snapshots skip (D6); `fs::copy` of JSONL then append then rename (clonefile/reflink on APFS/btrfs, in-kernel copy elsewhere) keeps R8.1 atomic replace without user-space copy; one `update-index` spawn per save.
- **Commit window**: ≤ 5 spawns (`status`, `write-tree`, `commit-tree`, `update-ref`, optional quarantine `checkout-index`).
- No `fsync`: R8.1 requires surviving a process kill, which the page cache does; power-loss durability equals git's default.

## Error Handling

```rust
pub enum StoreError {
    // setup (R6, R7, R16)
    NotARepo { path: PathBuf }, BareRepo { path: PathBuf }, GitMissing,
    GitUnsupported { found: Box<str>, need: &'static str },
    PathOccupied { path: PathBuf }, ForeignBranch, BranchCheckedOutElsewhere { path: PathBuf },
    SchemaTooNew { found: u32, supported: u32 }, UserUnset, BadLogin { login: Box<str> },
    // writes (R4, R7, R8, R9, R12)
    Locked { holder: Box<str> }, NotOwnItem { login: Box<str> }, Sealed { item: ItemId },
    TooLarge { limit: u64, size: u64 }, IdentityUnset, NotFound { item: ItemId },
    // data (R2, R3, R13, R14)
    Corrupt { path: PathBuf, line: u32, reason: Corruption },
    DuplicateItem { id: ItemId, repos: Box<[u16]> },
    // reports inside Outcome (operation succeeded)
    ForeignEdit { item: Option<ItemId>, paths: Box<[PathBuf]> },
    LateForSealed { item: ItemId, paths: Box<[PathBuf]> },
    ForeignCommit { sha: GitSha, paths: Box<[PathBuf]> },
    MergeKeptBoth { path: PathBuf }, Lww { item: ItemId, won_at: Millis, lost_at: Millis },
    WorktreeRepaired { restored: u32, lost_pending: bool }, Tampered { item: ItemId },
    // git and network (R10-R11, R15, R16)
    GitBusy { op: GitOp }, GitTimeout { op: GitOp },
    Git { op: GitOp, code: Option<i32>, stderr: Box<str> }, // stderr: first 512 B
    AuthFailed { remote: Box<str> }, Network { remote: Box<str>, detail: Box<str> },
    PushRaced { tries: u8 }, PushRejected { remote: Box<str>, reason: Box<str> },
    Io { path: PathBuf, kind: std::io::ErrorKind },
}
```

`Display`: one line, `<repo>: <what> <path|item> — <next action>` (R15.2), e.g. `pernix-marketplace: push rejected by origin (protected branch) — local commits kept; allow the branch or set pernix.push=false`. `Corruption` is a small enum (`Frontmatter(kind)`, `Json`, `Value(TextError)`, `Seq(HistoryError)`, `Schema`).

### Error scenarios

| Scenario | Handling | User impact |
|---|---|---|
| Hand edit of `item.md` of an open item | foreign scan: bytes → quarantine, index blob restored, `ForeignEdit` | board unchanged, notice with paths |
| Hand edit or added file in a sealed item | left in place, `Tampered`/`Mismatch` | `tampered` flag (P2) |
| Other clone edited an item this clone finished | merge pre-pass: sealed dir kept, their bytes → quarantine, `LateForSealed` | item unchanged, notice |
| Same item edited on two clones | LWW unit, `lww` history line, `Lww` report | later edit shows; loser in history |
| Two clones bootstrapped separately | empty base merge, identical root files equal oids | none |
| Remote rejected push (race) | fetch, merge, push, ≤ 3 tries, then `PushRaced` | retried next interval |
| Protected branch, auth, network | typed error, commits kept, retry at next due | notice |
| Killed mid save / commit / merge | D16 recovery at next open | none |
| `.pernix` deleted (`rm -rf`, `clean -ffdx`) | D16 repair, pending restored from orphaned index | `WorktreeRepaired` |
| Truncated JSONL line arriving by merge | item unreadable in index, file untouched, others load | notice with path and line |
| git lock held by user's git | retry ≤ 1.3 s, `GitBusy`, data on disk | transient notice |
| No `user.name`/`user.email` | `IdentityUnset`, pending kept | notice: set git identity |

## Testing Strategy

All tests that spawn git use `tests/support/mod.rs::Scratch`: temp dir `std::env::temp_dir()/pernix-store-<pid>-<n>`, `GitEnv { clear: true, set: PATH (inherited), SYSTEMROOT/SystemRoot/TEMP/TMP on Windows, HOME and USERPROFILE = scratch, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM = empty files, GIT_CONFIG_NOSYSTEM=1 }`; no `CLAUDE_CONFIG_DIR`, no `ORCA_*`. Remotes are local bare repos (`file://` paths). Repo-local `user.name`/`user.email` set per scratch repo. No network, no `gh`, `claude`, `agy`, `opencode`, `orca`, no dialogs (R18). Clock: `Millis` counter. Randomness: seeded xorshift in support (fixed seeds list).

### Unit (in `src/`)
- `frontmatter`: every escape, keyword, `:`/`#`/quote/space/non-ASCII title, CR/BOM/tab/unknown key/duplicate key → `Corrupt` with line; writer idempotent.
- `text`: time round trip at bounds (`i64::MIN`, year 0000, 9999, 10000), actor text, every enum table both ways.
- `merge::plan` / `union` / `lww`: table of (b, o, t) cases incl. sealed one/both sides, deletion, unrelated base, criss-cross, identical LWW lines from two clones; fast-forward case (`o == b`, `t` = other clone's union) yields `t` byte for byte with the documented order `[a1,a2,b1,b2]` and no duplicates; command groups stay adjacent after union.
- `seal`: added, removed, changed file, `history.jsonl` change, missing `seal`.
- `remote`: owner parsing for every URL form and hosts; stderr classification samples (auth, network, non-ff, protected, missing ref) with `LC_ALL=C` texts.
- `git`: argv/env builder contains every override of D1; version parsing.
- `layout`: login validation, longest path constant.

### Format and round trip (`tests/format.rs`, `tests/roundtrip.rs`)
- Golden fixture item (every field set, every `Op` variant line) → byte-exact files; load → `==`.
- Proptest (R5.1-5.3): `arb_item()` covering every field and collection with shape-valid values (titles from the R2.3 adversarial alphabet, times over full `i64`); save → load `==`; save again → zero file changes (mtime and bytes).
- Proptest (R5.2): random valid command sequences through `pernix_rules::create`/`apply` (dev-dependency), save after each, load `==`.

### Repo integration (`tests/bootstrap.rs`, `tests/sync.rs`)
R6 matrix (fresh, remote-only adopt, branch without worktree, pruned, moved repo, `PathOccupied`, `ForeignBranch`, checked out elsewhere, bare, not a repo, linked-worktree caller, exclude with CRLF and no trailing LF, idempotent rerun); R7 (pernix.user precedence, `UserUnset`, own logins, `NotOwnItem`); R9 (debounce due times, hooks with marker files in `core.hooksPath` and `.git/hooks`, `commit.gpgSign=true` + failing `gpg.program`, `IdentityUnset`, no-op spawns zero processes: `Git` call counter); R10-R11 (no-op fetch, policy, `pernix.push`, protected-branch `pre-receive` hook on the bare remote → `PushRejected`, unreachable `https://127.0.0.1:1/x` → `Network`).

### D1 proof (`tests/d1.rs`, R17)
Each scenario ends with `assert_converged`: every `.pernix` has `git status` clean except allowed sealed foreign files, no `MERGE_HEAD`, no `rebase-*`, `ls-files -u` empty, no `<<<<<<<` in any file, every store write of every side present (tracked expected-line sets per item), only expected reports.
1. R17.1 two clones, disjoint items, 200 rounds of shuffled write/commit/fetch/merge/push, 3 seeds: zero `Lww`.
2. R17.2 same item both sides between syncs: exactly one `lww` line per item, union lines intact. Then the fast-forward side: A merges and pushes, B fetches; B's item dir is byte-identical to A's, every file included (`item.md`, `state.json`, every JSONL file, attachments; compared as sorted (path, bytes) lists), each line appears once, the shifted `seq` of B's own events matches D5, replaying one of B's commands by its idem key through `pernix_rules::apply` returns replay (no new event), and event identities (`k`, group index) are unchanged. Criss-cross variant: both clones merge before either pushes; after one more sync round both clones' item dirs are byte-identical with no duplicate line.
3. R17.3 clone A finishes item, clone B edits fields, history, posts, assignments, attachments: item dir byte-identical to A on both, seal `Match` on both, B's data in quarantine, `LateForSealed`.
4. R17.4 independent bootstraps then sync.
5. R17.5 main + 8 linked worktrees with feature branches; interleaved commits, checkouts, `worktree add/remove/prune`, `status`, `stash -u`, `clean -fdx` in main and linked trees, plus a held `refs/heads/pernix.lock` from a child: store ops succeed or `GitBusy` then succeed; feature branches track no `.pernix/` path.
6. R17.6 crash (`tests/crash.rs`): the test binary re-execs itself (`current_exe`, `--exact crash_child`) with a `CrashPoint` per run; the child calls `std::process::abort()` at: after tmp write, after rename, after update-index, after commit-tree, after merge update-ref, before worktree read-tree, push spawned (kill child git). Parent reopens and asserts R8.2.
7. R17.7 remote ahead, diverged, one injected race (second clone pushes between our fetch and push): converge, no force push (`reflog` of remote shows only fast-forwards).
8. R17.8 hand edits, truncation, garbage in `item.md`, JSONL and attachment, locally and via a foreign commit on the remote: typed reports, every version reachable (`cat-file -e` on recorded oids).
9. R17.9 sealed item: edit `history.jsonl`, add file, delete file: `Mismatch`, dir untouched.
10. R17.10 two logins push to one remote: zero `Lww`.
11. R17.11 two own logins edit one item: stays in creator dir, one `lww`; outside login `NotOwnItem`.

### Performance and allocations
- `tests/perf.rs`: 300-item fixture (1-3 KB `item.md`, 0-3 deps, 10 % sealed with 3 attachments). Asserts cold scan < 200 ms when `cfg!(not(debug_assertions))`, < 2 s otherwise; seal verify < 500 ms / < 5 s. Prints both; release numbers on the dev Mac go into the PR body (`cargo test --release -p pernix-store --test perf -- --nocapture`).
- `tests/alloc.rs`: counting allocator (copied from P2, `#![allow(unsafe_code)]` with reason): ≤ 4 allocations per item for cold scan; `commit` with nothing pending: 0 allocations, 0 spawns.

## Dependencies (K18)

Pinned exactly, `default-features = false`, added to `[workspace.dependencies]` with reason. Versions are the newest at drafting; the implementer pins the newest release ≥ 14 days old whose `rust-version` ≤ 1.100 and records it.

| Crate | Pin | Features | Kind | Reason | Rejected |
|---|---|---|---|---|---|
| `serde` | `=1.0.229` | `std`, `derive` | normal (store) | borrowed DTOs for JSONL and `state.json` (D13) | hand JSON parser (escape and UTF-16 surrogate handling is where bugs live) |
| `serde_json` | `=1.0.154` | `std` | normal (store) | `from_slice` borrowed, compact and pretty writers; no `preserve_order`, no `arbitrary_precision` | `simd-json` (`&mut` buffer, unsafe, no gain at KB sizes) |
| `sha2` | `=0.11.1` | none (no `alloc`, no `oid`) | normal (store) | content hashes, seal (R4.1, D9); runtime SHA-NI / ARMv8 | `ring` (C/asm build), `git` hashing (wrong algorithm, spawn) |
| `proptest` | existing `=1.12.0` | `std` | dev (store) | R5 property tests | — |
| `pernix-rules` | path | — | dev (store) | real command sequences (R5.2), D18 | — |

No YAML crate (P1 table), no `tempfile` (std temp dir as P1), no `notify` (P7), no `git2`/`gix` (D1). `deny-pure.toml` unchanged; `pernix-model` gains no dependency.

## Amendments to merged specs (record)

- **P1 D4 / crate table** (accepted, msg_465977d020b6): spawn rule reads "pernix-orca, pernix-svc and pernix-store (git.rs only)" (D1); store API is synchronous (D2).
- **P2 model**: `Op::Lww(Box<LwwLoss>)`, `LwwLoss` (D8). Doc comment on `Event::seq` in `crates/pernix-model/src/history.rs`: "Per-clone position derived from file order at load (1, 2, 3, ...); never an identity and never persisted. Key on the idempotency key and group index instead (P3 D17)." Listed in the PR body (R5.4). P2 design's "P3 adds serde derives" and "P3 implements `Board`" are superseded by D13 and D14.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-17-platform-skeleton/` (P1 D3, D4, R5.3), `docs/specs/2026-11-17-model-rules/` (types, D6 actor table, D9 idempotency)
- Research: claude-marketplace `.orca-spec-foreman/pernix/research/storage.md` §2-§10, E1-E5; `proposal.md` §1.7, §4 P3
