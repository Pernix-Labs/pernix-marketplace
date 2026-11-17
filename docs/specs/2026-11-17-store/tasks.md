---
status: approved
createdAt: 2026-11-17T12:10:23Z
updatedAt: 2026-11-17T14:57:41Z
approvedAt: 2026-11-17T12:14:39Z
completedAt: 2026-11-17T14:57:41Z
---

# Tasks: Store

**Spec ID:** 2026-11-17-store
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar — parsed by scripts/dag/*.sh in the orca-spec-workflow skill. One task:

  - [ ] <coord> <title>          coord = 1, 2.1, 4.1.2 … unique, dotted numeric
                                 (indented here so the parser never reads this example as a task)
  - Deps: 1, 2.1                 optional; coords this task waits on; absent = root
  - Files: src/a.ts, src/b.ts    declared write-set; tasks sharing a file MUST be dep-ordered
  - Agent: any                   optional, default any = claude:opus:medium; any | claude[:model[:effort]] | codex[:model[:effort]] | cursor[:model] | opencode
                                 opencode uses its configured model; per-task OpenCode models are not supported by worker-start.
                                 Valid combos: scripts/dag/agent-matrix.sh list
  - Verify: standard             optional; standard | none | <custom instruction line>. default standard
  - Isolation: worktree          optional; task runs in fresh child worktree, merged back on done
  - <body: purpose, leverage, acceptance criteria — self-contained; worker sees ONLY this + docs refs>

Checkboxes = plan notation, never ticked. Doc FROZEN once approved; runtime state lives in
orca (task-list) and docs/specs/<id>/journal.md.
-->

Shape: 1 → (2 ∥ 3 ∥ 4) → (5 ∥ 6 ∥ 7) → 8 → (9 ∥ 10) → 11 → 12. Max 3 parallel. Parallel tasks run isolated (own worktree) because they compile the same crates at the same time. Task 1 owns every shared file: `Cargo.toml`, `Cargo.lock`, both store and model manifests, `crates/pernix-store/src/lib.rs` (until task 9), `src/error.rs`, `src/crash.rs`, `src/testutil.rs`, `tests/support/mod.rs`, and a compiling stub of every other module. Later tasks replace their own stubs only. No later task adds a dependency.

Paths below are relative to the repo root; `src/` and `tests/` mean `crates/pernix-store/src/` and `crates/pernix-store/tests/`.

Verify block (named "Gate" below; every task runs it, all commands must exit 0):

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
S=$(mktemp -d); env -i PATH="$HOME/.cargo/bin:/usr/bin:/bin" HOME="$S" USERPROFILE="$S" RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" cargo test --workspace --locked
cargo deny --locked check advisories licenses bans
cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans
cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans
```

`env -i` scrubs the whole environment, including `CLAUDE_CONFIG_DIR` and `ORCA_*`. Tests get a fresh scratch `HOME`. `git` comes from `/usr/bin`. Store tests also isolate git themselves through `src/testutil.rs` (`Scratch`).

- [ ] 1 Pins, P2 change, store skeleton, errors, layout, text, test harness
  - Files: Cargo.toml, Cargo.lock, crates/pernix-model/src/history.rs, crates/pernix-model/src/lib.rs, crates/pernix-store/Cargo.toml, crates/pernix-store/src/lib.rs, crates/pernix-store/src/error.rs, crates/pernix-store/src/crash.rs, crates/pernix-store/src/layout.rs, crates/pernix-store/src/text.rs, crates/pernix-store/src/testutil.rs, crates/pernix-store/src/git.rs, crates/pernix-store/src/frontmatter.rs, crates/pernix-store/src/lines.rs, crates/pernix-store/src/attach.rs, crates/pernix-store/src/seal.rs, crates/pernix-store/src/quarantine.rs, crates/pernix-store/src/merge.rs, crates/pernix-store/src/item_io.rs, crates/pernix-store/src/worktree.rs, crates/pernix-store/src/repo.rs, crates/pernix-store/src/remote.rs, crates/pernix-store/src/index.rs, crates/pernix-store/tests/support/mod.rs
  - Agent: any
  - Verify: standard
  - Purpose: land every new crate, the minimal P2 change and the fixed vocabulary (errors, paths, text forms, crash points, scratch harness), plus compiling stubs so tasks 2-10 own disjoint files.
  - Refs: design.md "Dependencies (K18)", "Amendments to merged specs (record)", D7, D8, D11, D12, D17, D18, "Public API (`lib.rs`)", "Modules", "Branch layout (R1)", "Index entry (R14)" (`SealState`, `Who`, `GitOp`), "Error Handling", "Testing Strategy" (first paragraph: `Scratch`), "Unit (in `src/`)" rows `text`, `layout`; requirements R1.4, R1.5, R5.4, R7.2, R15, R18, DC6. P1 `docs/specs/2026-11-17-platform-skeleton/requirements.md` R2.3 (pin rule). Existing: `crates/pernix-model/src/history.rs` (`Op`, `Event`, `History`), `crates/pernix-store/Cargo.toml` and `src/lib.rs` (P1 stubs), counting allocator pattern in `crates/pernix-rules/tests/alloc.rs`.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Pins: for `serde` (`std`, `derive`), `serde_json` (`std`), `sha2` (no features), take the newest release published ≥ 14 days ago whose `rust-version` ≤ 1.100 (design table names `=1.0.229`, `=1.0.154`, `=0.11.1`; check dates with `curl -s -A pernix-build https://crates.io/api/v1/crates/<name>/<ver>`). Add each to root `[workspace.dependencies]` as `{ version = "=x.y.z", default-features = false, features = [...] }` with a one-line reason comment (design table). Keep `proptest` as is.
    2. `crates/pernix-store/Cargo.toml`: normal deps `serde`, `serde_json`, `sha2` (`workspace = true`); `[dev-dependencies]` `proptest = { workspace = true }`, `pernix-rules = { path = "../pernix-rules" }` with comment `# dev only, ruled D18`. `cargo build --workspace --all-targets` once (no `--locked`) so `Cargo.lock` gains only these crates and their trees. Never `cargo update` or `generate-lockfile`.
    3. P2 change (D8, D17): in `history.rs` add `Op::Lww(Box<LwwLoss>)` and `pub struct LwwLoss { pub won_at: Millis, pub lost_at: Millis, pub item_md: Box<str>, pub state: Box<str> }` (derive `Clone, Debug, PartialEq, Eq`); doc comment on `Event::seq` exactly: "Per-clone position derived from file order at load (1, 2, 3, ...); never an identity and never persisted. Key on the idempotency key and group index instead (P3 D17)." Re-export `LwwLoss` from `crates/pernix-model/src/lib.rs`. `Event` stays ≤ 128 B (existing test). If `pernix-rules` fails to compile because of the new variant, stop and ask (design says rules never match `Op` exhaustively).
    4. `src/error.rs`: `StoreError` exactly per design "Error Handling" plus `Corruption` and `GitOp`; `Display` one line per variant naming repo-relative path or item and next action (R15.2); `impl std::error::Error`. `src/crash.rs`: `#[doc(hidden)] pub enum CrashPoint { AfterTmpWrite, AfterRename, AfterUpdateIndex, AfterCommitTree, AfterMergeUpdateRef, BeforeWorktreeReadTree, PushSpawned }` and `pub(crate) fn hit(armed: Option<CrashPoint>, here: CrashPoint)` calling `std::process::abort()` when equal.
    5. `src/layout.rs`: login validation (`[a-z0-9-]{1,39}`, lowercased input, no leading/trailing `-`; `BadLogin`), path builders for every file of design "Branch layout (R1)", media → ext (`png jpg gif webp md bin`), `LONGEST_REL_PATH = 90` const with a test computing it from the builders, temp-name prefix `.~px`.
    6. `src/text.rs`: time codec (D12: `YYYY-MM-DDTHH:MM:SS.mmmZ` for years 0000-9999, else decimal ms; hand-written civil-date math), actor text (`human` | `system` | `<handle> <agent> <model>[ foreman]`) both ways through P2 `parse_*`, kebab name tables for every P2 enum (`Status`, `ItemType`, `Stage`, `Effort`, `Until`, `Outcome`, `DocKind`, `DocGate`, `Approver`, `Via`, `Verdict`, `QaPhase`, `CaseOutcome`, `FailClass`, `Ci`, `RedCause`, `PrVerdict`, `EndReason`, `AttachmentKind`, `MediaType`, `OverrideOf`, every `Op` variant name), each an exhaustive `match` both ways; lowercase hex encode/decode; 64-bit FNV-1a. Unit tests per design "Unit" row `text`.
    7. `src/testutil.rs` (`#[cfg(test)]` in lib, also included by `tests/support/mod.rs` via `#[path = "../../src/testutil.rs"] mod testutil;`, no crate-internal imports): `Scratch` (temp dir `std::env::temp_dir()/pernix-store-<pid>-<n>`, removed on drop; `env() -> (bool, Vec<(OsString, OsString)>)` = clear flag `true` plus vars (callers wrap it into `GitEnv`, so the file needs no crate import), PATH inherited, SYSTEMROOT/SystemRoot/TEMP/TMP on Windows, HOME and USERPROFILE scratch, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM empty files, GIT_CONFIG_NOSYSTEM=1), `Scratch::git(dir, args) -> Output` running git with that env, `repo(name)` (init, local `user.name`/`user.email`, one commit on `main`), `bare(name)`, `clone(bare, name)`; `Clock` (`Millis` counter, `tick(ms)`); `Rng` (xorshift64, fixed seeds `[1, 0x5052_4e58, 0xdead_beef]`). `GitEnv` itself is defined in `src/git.rs` stub (step 8) per design "Public API".
    8. Stubs: every other file in Files holds its module doc, the public items design "Public API (`lib.rs`)" assigns to it (`Repo`, `RepoOpts`, `GitEnv`, `Staged`, `Due`, `Outcome`, `FetchJob`, `PushJob`, `FetchResult`, `PushResult`, `PushPolicy`, `DefaultPolicy`, `RemoteInfo` in `repo.rs`/`git.rs`/`remote.rs`; `Index`, `Entry`, `SealState`, `Who` in `index.rs`) with `todo!()` bodies, warning-free (unused params as `_x`). `item_io.rs` stub also declares `pub struct Persisted`, `pub fn load_dir(dir: &Path) -> Result<(Item, Persisted), StoreError>` and `pub fn save_dir(dir: &Path, item: &Item, p: &mut Persisted, staging: &Path, now: Millis) -> Result<Vec<PathBuf>, StoreError>`. `src/lib.rs`: module declarations (`#[cfg(test)] mod testutil;`), re-exports per design, and `#[doc(hidden)] pub mod testing { pub use crate::item_io::{load_dir, save_dir, Persisted}; }` for integration tests; no `Store` facade yet (task 9).
    9. `tests/support/mod.rs`: includes `testutil` (step 7); nothing else.
    10. Run the Gate. One commit with all Files.
  - Acceptance: Gate passes. `cargo tree -p pernix-model -e normal` and `-p pernix-rules -e normal` list no third-party crate. `Cargo.lock` diff adds only `serde`, `serde_json`, `sha2` and their trees. worker_done body lists exact pins chosen and their publish dates.

- [ ] 2 git runner
  - Deps: 1
  - Files: crates/pernix-store/src/git.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: the only process spawner in the store: binary resolution, fixed flags and env, timeouts, busy retry, stdin feeding (D1, R16).
  - Refs: design.md D1 (all bullets), D2, "Modules" row `git.rs`, "Unit (in `src/`)" row `git`, "Error scenarios" (git lock); requirements R9.3, R15.4, R16.1-R16.4. `GitEnv`, `GitOp`, `StoreError` exist (task 1). Scratch harness: `src/testutil.rs` (read-only).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `Git::resolve(env: &GitEnv, common_dir: Option<&Path>)`: `git --exec-path`, then `<exec-path>/git[.exe]` if it exists, else `git` from PATH; `version()` parse (`2.54.0 (Apple Git-157)`, `2.47.1.windows.1`), minimum 2.31.0 → `GitUnsupported`; not found → `GitMissing`.
    2. Command builder: fixed `-c` prefix and env edits exactly per D1 (incl. Windows `core.longpaths=true`, `CREATE_NO_WINDOW`, `GIT_SSH_COMMAND` default only when neither env nor `core.sshCommand` set, removal of `GIT_*` except `GIT_SSH`, `GIT_SSH_COMMAND`, `GIT_SSH_VARIANT`, removal of `GIT_ASKPASS`, `SSH_ASKPASS`), then caller `GitEnv` (clear/set/remove). `run(op, dir, args)`, `run_input(op, dir, args, stdin bytes)` (feed from a scoped thread), `cat_batch(dir, oids) -> Vec<(oid, bytes)>`; `GIT_INDEX_FILE` per call option.
    3. Timeouts: local 30 s, network 120 s, `try_wait` every 20 ms, kill → `GitTimeout`. Busy: stderr `Unable to create '...lock'` / `cannot lock ref` → retry 20, 40, 80, 160, 320, 640 ms → `GitBusy`; stale lock rule (only `<common>/worktrees/<data wt id>/*.lock` and `refs/heads/pernix.lock`, older than 10 s) removes and retries once. Non-zero exit → `Git { op, code, stderr (first 512 B) }`.
    4. A spawn counter (`AtomicU64`, read by tests) for R9.6 zero-spawn assertions.
    5. In-module tests (`#[cfg(test)]`, `crate::testutil::Scratch`): argv/env contains every D1 override; version parsing incl. too old; stderr classification; with real git: resolve + version; `run` in a scratch repo; held `index.lock` younger than 10 s → `GitBusy` after the retry ladder; same lock aged > 10 s (set mtime) inside the data-wt admin path → removed and success; a hook in `.git/hooks` writing a marker never runs; timeout via a local command that sleeps (`-c alias.zz='!sleep 5'`, timeout passed as an argument of the internal run function, 1 s in the test).
    6. Run the Gate. One commit with the File.
  - Acceptance: Gate passes. `grep -rn "std::process" crates/pernix-store/src` matches only `git.rs` (and `crash.rs` for `abort`). worker_done body states the measured spawn time of `git rev-parse HEAD` on this machine.

- [ ] 3 Frontmatter codec, attachments, seal
  - Deps: 1
  - Files: crates/pernix-store/src/frontmatter.rs, crates/pernix-store/src/attach.rs, crates/pernix-store/src/seal.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: the pure file-level codecs: `item.md` YAML subset, attachment staging and hashing, seal (R2, R4.1-R4.2, R12, D9).
  - Refs: design.md "`item.md` (R2)" (grammar, key order, example), D9, D12, "Modules" rows `frontmatter.rs`, `attach.rs`, `seal.rs`, "Performance and allocations (K18)" (cold scan borrowing, seal buffers), "Unit (in `src/`)" rows `frontmatter`, `seal`; requirements R2, R4.1, R4.2, R12.1, R12.2, R12.5, R12.7. `text.rs`, `layout.rs`, `error.rs` exist (task 1).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `frontmatter.rs`: `Reader<'a>` over a byte slice yielding `(key, Value<'a>)` with line numbers, `Value` = plain `&str` | quoted (`Cow<'a, str>`, owned only on escapes) | list of those; `Writer` into `&mut Vec<u8>`; exact grammar of design "`item.md` (R2)": fixed key order enforced by the item renderer (task 7), plain-vs-quoted rule, escapes, keywords, CR/BOM/tab/indent/comment/duplicate/unknown → `Corrupt { line, reason }`; `split(bytes) -> (frontmatter, description)` stopping at the closing `---\n`, 64 KiB frontmatter cap. A `scan_head(file, buf)` reading only until the closing line (for the index).
    2. `attach.rs`: `stage(staging_dir, bytes, media) -> Staged` (limits `IMAGE_MAX` for images, `FILE_MAX` otherwise → `TooLarge`; streaming SHA-256; markdown line count = number of `\n`, plus 1 if last byte is not `\n` and len > 0; file at `<staging>/<sha256 hex>` via tmp + rename); `take(staging_dir, hash, dest)` (rename, copy fallback on cross-device); `sweep(staging_dir, older_than)`.
    3. `seal.rs`: `compute(dir, buf) -> [u8; 32]` per D9 (sorted rel paths with `/`, `path\0` + 32-byte sha, excluding `seal`, 64 KiB reused buffer, recursive); `write(dir, value)` (`sha256:<hex>\n`); `check(dir, terminal: bool) -> SealCheck` per D9 rules (missing seal on terminal, seal on non-terminal, any byte, added or removed file → `Mismatch`).
    4. Unit tests per design rows `frontmatter`, `seal`; attach limits at limit and limit+1; line counts (empty, no trailing LF, CRLF counted by LF).
    5. Run the Gate. One commit with all Files.
  - Acceptance: Gate passes. Frontmatter writer output is byte-stable on re-render (test). worker_done body states test count.

- [ ] 4 JSONL line DTOs and Op mapping
  - Deps: 1
  - Files: crates/pernix-store/src/lines.rs, crates/pernix-store/tests/fixtures/lines.jsonl
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: serde DTOs for every line kind and `state.json`, model ↔ DTO conversion with stable keys (R3, R4.5, D5, D7, D13).
  - Refs: design.md "JSONL lines (R3, R4)" (table and `op` payload rule), "`state.json` (D8)", D7, D8 (`lww` line: key `lww-<16 hex>`, actor `system`, fp 0, `at = max(wrote)`), D13, D17; requirements R3, R4.5, DC6. P2 types: `crates/pernix-model/src/*.rs` (read-only). `text.rs` (actor text, enum tables, time) exists (task 1).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. DTO per line kind of the design table (`actors`, `history`, `assignments`, `attachments`, `threads` open/post/state, `notes` note/del/sub, `reviews`, `qa`) and `state.json`; write side borrows from the model, read side `#[serde(borrow)] Cow<'a, str>`; key order exactly as the table; compact writer for lines (one object + `\n`), pretty 2-space writer for `state.json`.
    2. Converters: `Event` ↔ history line for every `Op` variant (kebab tag from `text.rs`, camelCase fields, index fields as stable keys: assignment ops `"d"` dispatch id, `qa-run` and `waiver` `"run"` attachment id), resolving actor text through an actor table builder (`ActorTable`: identity ↔ `u16`, append unknown). Never write `seq` (D17). Every value read is validated through P2 parsers; failures → `Corrupt { path, line, reason }`.
    3. Fold helpers: snapshot fold by key with max `w`, file order on ties; byte-identical line dedupe; history `seq` assignment 1..n in file order after dedupe, then `History::from_persisted`.
    4. `tests/fixtures/lines.jsonl`: one golden line per `Op` variant and per record line kind; unit test parses each, converts to model and back, and asserts byte equality; `lww` line determinism (same loser bytes → same line).
    5. Run the Gate. One commit with both Files.
  - Acceptance: Gate passes. Every `Op` variant appears in the fixture (test enumerates variants via the name table). worker_done body states the fixture line count.

- [ ] 5 Data worktree bootstrap, adopt, repair, exclude
  - Deps: 2
  - Files: crates/pernix-store/src/worktree.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: create, adopt and repair `<main checkout>/.pernix/` and `info/exclude` (R6, R1.2, R1.6, R16.4, D16 worktree part).
  - Refs: design.md "Overview" (measured git behaviours), D1, D16 (worktree check and orphaned-index restore), "Branch layout (R1)" (`pernix.toml`, `.gitattributes` contents), "Modules" row `worktree.rs`; requirements R1.2, R1.6, R6.1-R6.10, R13.6, R7.1-R7.3 (config read/write of `pernix.user`). `git.rs` (task 2), `layout.rs`, `error.rs` exist.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `locate(git, path) -> Paths { main, common, data, data_admin }`: `rev-parse --path-format=absolute --git-common-dir --is-bare-repository`, main = first entry of `worktree list --porcelain -z`; `NotARepo`, `BareRepo`.
    2. `bootstrap(git, paths, login: Option<&str>) -> Boot { login, created|adopted|repaired, reports }`: read config once (`config -z --get-regexp` for `pernix.user`, `pernix.push`, `user.name`, `user.email`, `core.sshCommand`); set `pernix.user` per R7.1-R7.3; local branch / `refs/remotes/origin/pernix` (best-effort `fetch` only if origin exists, failures ignored here) / none; marker check `cat-file -e <ref>:pernix.toml` → `ForeignBranch`; orphan via `hash-object -w --stdin`, `mktree`, `commit-tree` (trailer `Pernix-Store: 1`, message `pernix: init [skip ci]`), `update-ref refs/heads/pernix <c> <zero>`; adopt = `update-ref refs/heads/pernix <remote tip> <zero>`; worktree: registered elsewhere with existing dir → `BranchCheckedOutElsewhere`, `.pernix` exists and is not ours → `PathOccupied`, missing-but-registered → orphaned-index restore (D16) then `worktree add --force`, moved repo → `worktree repair`; `schema` > 1 → `SchemaTooNew` flag for the repo (reads allowed).
    3. `ensure_exclude(common)`: line `.pernix/` once; preserve existing bytes, missing trailing LF, CRLF style; tmp + rename.
    4. In-module tests with `testutil::Scratch` covering design "Repo integration" R6 matrix at function level: fresh, remote-only adopt, branch without worktree, `rm -rf .pernix` with pending index entries restored, `clean -ffdx`, admin dir also gone (`lost_pending`), moved repo, `PathOccupied`, `ForeignBranch`, checked out elsewhere, bare, not a repo, linked-worktree caller, exclude with CRLF and without trailing LF, idempotent rerun (no file or ref changes), main `git status` clean, feature branch tracks no `.pernix/` path, schema 2 marker.
    5. Run the Gate. One commit with the File.
  - Acceptance: Gate passes. worker_done body states test count.

- [ ] 6 Store-side merge and quarantine
  - Deps: 2, 3, 4
  - Files: crates/pernix-store/src/merge.rs, crates/pernix-store/src/quarantine.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: pure merge plan and its plumbing apply, so git never holds conflict state (R10.2-R10.10, R10.13, R12.6, D4, D5, D8, D10, D17).
  - Refs: design.md D4 (all steps), D5 (fast-forward and criss-cross consequences), D8, D10, D16 (merge intent recovery format), D17, "Modules" rows `merge.rs`, `quarantine.rs`, "Unit (in `src/`)" row `merge::plan`, "Error scenarios"; requirements R10.2-R10.10, R10.13, R12.6, R17.2-R17.4, DC5, DC6. `git.rs`, `frontmatter.rs` (read `wrote`, `rev`), `lines.rs` (`lww` line), `seal.rs`, `crash.rs` exist.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `quarantine.rs`: `add(data, login, why, item, rel_path, bytes, src, now) -> rel paths written` per D10 (`<login>/quarantine/<32 hex>.bin`, manifest line in `<login>/quarantine.jsonl`, tmp + rename).
    2. `merge::plan(base, ours, theirs: &Tree, blobs: &dyn Fn(oid) -> &[u8]) -> Plan` pure: sealed pre-pass, per-path table, union (`o` lines then new `t` lines in `t` order, byte-identical dedupe), LWW unit with key (`wrote`, `rev`, unit bytes), `lww` history line, `ForeignCommit` for deletions, `MergeKeptBoth`, `LateForSealed`, changed item ids. `Tree` from `ls-tree -r -z` output.
    3. `merge::apply(git, paths, ours, theirs, now, crash) -> Outcome`: `merge-base` (none → empty), `ls-tree` ×3, one `cat_batch` for both-changed paths, `hash-object -w --stdin` for new blobs, temp index (`<common>/pernix/merge.index`) `read-tree`/`update-index --index-info`/`write-tree`, `commit-tree -p ours -p theirs --no-gpg-sign` with trailer, foreign-commit scan (`log ours..theirs` trailers), merge intent file `<common>/pernix/merge-intent` (`<old> <new>`), `crash::hit(AfterMergeUpdateRef)` after `update-ref` CAS, `crash::hit(BeforeWorktreeReadTree)`, `read-tree -m -u old new` in data worktree, intent removed. Fast-forward when ours is ancestor of theirs: CAS + `read-tree -m -u` only. `pub(crate) fn finish_intent(...)` for D16.
    4. Unit tests (design row `merge::plan`): every (b, o, t) class; sealed one side / both sides / sealed-vs-sealed; deletion; unrelated base; criss-cross; identical `lww` lines from two clones; fast-forward side yields `t` byte for byte with order `[a1,a2,b1,b2]`, no duplicates, command groups adjacent. In-module apply tests with `Scratch`: two branches in one scratch repo merged; worktree status clean, no `MERGE_HEAD`, `ls-files -u` empty; quarantine files and manifest committed.
    5. Run the Gate. One commit with both Files.
  - Acceptance: Gate passes. `grep -n "\"merge\"\|\"rebase\"\|\"pull\"" crates/pernix-store/src/merge.rs` finds no porcelain merge, rebase or pull invocation. worker_done body states test count.

- [ ] 7 Item load and save, format and round-trip tests
  - Deps: 3, 4
  - Files: crates/pernix-store/src/item_io.rs, crates/pernix-store/tests/format.rs, crates/pernix-store/tests/roundtrip.rs, crates/pernix-store/tests/fixtures/item-golden
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: lossless `Item` ↔ item dir without git: load, render, snapshot-diff save, sealing save (R2-R5, R12.1, R12.3, D6, D9).
  - Refs: design.md D5, D6, D7, D8, D9, D17, "`item.md` (R2)", "`state.json` (D8)", "JSONL lines (R3, R4)", "Performance and allocations (K18)" (load, save bullets), "Format and round trip"; requirements R2-R5, R12.1, R12.3, DC5, DC6. `frontmatter.rs`, `lines.rs`, `attach.rs`, `seal.rs`, `layout.rs`, `text.rs` exist. `pernix-rules` is a dev-dependency (D18).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `load_dir(dir, buf) -> (Item, Persisted)`: read every file of the item dir per design layout; thread order = `thread-opened` order in history, others last by `(at, id)`; collections in first-appearance order; `actors` from `actors.jsonl` plus unknown identities appended.
    2. `save_dir(dir, item, &mut Persisted, staging, now, buf, crash) -> Touched { paths }`: render `item.md` (fixed key order, `rev` +1 and `wrote = now` only when the unit changes) and `state.json`; append-only streams by count, snapshot streams by FNV of rendered line (D6); JSONL written as `fs::copy` + append + rename; whole files tmp + rename; `crash::hit(AfterTmpWrite)` and `crash::hit(AfterRename)`; attachments moved from staging (`attach::take`); terminal status without `seal` → write seal last (D9); `seal` present → `Sealed` and write nothing (R12.3). `create_dir` for new items. A public-in-crate `render_unit` reused by merge tests.
    3. `tests/fixtures/item-golden/`: one item dir with every field and collection set (Spec item, all three docs, review rounds, QA run with waiver, PR, assignments with end/pause/fate, threads with images and resolve, notes incl. deleted and sent, submissions, Lww event) as expected bytes. `tests/format.rs`: render == golden bytes; load(golden) == fixture `Item`; re-save changes no file (bytes and mtime); R2.3 adversarial titles; unknown key and CRLF → `Corrupt` with line. Integration tests reach `load_dir`/`save_dir`/`Persisted` through `pernix_store::testing` (declared by task 1); keep their signatures. Do not edit `lib.rs`.
    4. `tests/roundtrip.rs` (proptest, `cases: 256`, `failure_persistence: None`, `rng_seed: RngSeed::Fixed(0x5052_4e58)`): `arb_item()` covering every field with shape-valid values (titles from the R2.3 alphabet, `Millis` over full `i64`); save → load `==`; save again → zero changes. Second property: random valid command sequences through `pernix_rules::create`/`apply` with a test `Board`, save after each, load `==`.
    5. Run the Gate. One commit with all Files.
  - Acceptance: Gate passes. worker_done body states property case counts.

- [ ] 8 Repo: open, lock, recovery, save, foreign scan, commit
  - Deps: 5, 6, 7
  - Files: crates/pernix-store/src/repo.rs, crates/pernix-store/tests/bootstrap.rs, crates/pernix-store/tests/repo.rs
  - Agent: any
  - Verify: standard
  - Purpose: the `Repo` handle tying files to git: open with recovery, journal-by-index saves, foreign-edit quarantine, debounced commit, push opt-in setter (R6-R9, R12-R13, D3, D11, D16).
  - Refs: design.md D3, D10, D11, D15 (`set_push` only), D16, "Public API (`lib.rs`)" (`Repo` methods except fetch/merge/push/sync), "Due rules", "Error scenarios", "Repo integration"; requirements R4.3, R4.6, R6, R7, R8, R9, R12, R13, DC1, DC3, DC5. `worktree.rs`, `merge.rs` (`finish_intent`), `quarantine.rs`, `item_io.rs`, `attach.rs`, `seal.rs`, `git.rs`, `crash.rs` exist.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `Repo::open`: D16 order exactly (store lock `<common>/pernix/lock` via `File::try_lock` → `Locked { holder }`; `Git::resolve`; `worktree::locate` + `bootstrap`; `merge::finish_intent`; save intent `<common>/pernix/intent` completion; delete `.~px*` temp files; staging sweep; foreign scan; pending via `diff-index --cached --name-only -z HEAD`; `commit = now` if pending; `fetch = now`). Own logins validated and lowercased (R7.6), `pernix.user` always included.
    2. `load`, `stage`, `create` (own dir), `save` (holding-login dir if in own logins, else `NotOwnItem`; `SchemaTooNew` blocks writes): intent → `item_io::save_dir` → `update-index --add -z --stdin` → `crash::hit(AfterUpdateIndex)` → intent removed; `commit` due = `now + 2000`. `open_attachment`, `item_dir`, `data_dir`, `login`, `seal_check`, `due`, `set_push`.
    3. Foreign scan (`status --porcelain=v1 -z --untracked-files=all --no-renames --ignored=no` in data worktree): non-sealed paths → quarantine (task 6) + `checkout-index -f` restore or delete added file → `ForeignEdit`; sealed item paths left alone → `Tampered`.
    4. `commit(now)`: nothing pending → return with zero spawns (R9.6); else foreign scan, `write-tree`, `commit-tree -p <head> --no-gpg-sign` (message `pernix: <summary> [skip ci]` + trailer `Pernix-Store: 1`), `crash::hit(AfterCommitTree)`, `update-ref refs/heads/pernix <new> <head>`; `IdentityUnset` when `user.name`/`user.email` missing (keep pending); push due per D15 policy and "Due rules".
    5. `tests/bootstrap.rs` via `Repo::open`: R6 matrix smoke (fresh, adopt, repair, occupied, foreign branch, elsewhere, bare, not a repo, linked-worktree caller, idempotent), R7 (precedence, `UserUnset`, `BadLogin`, own logins, `NotOwnItem`), R8.4 (`Locked` from a second `Repo::open` in the same process and from a child process; reclaimed after the holder exits). `tests/repo.rs`: R9 (debounce due times, hooks with markers in `core.hooksPath` and `.git/hooks`, `commit.gpgSign=true` + failing `gpg.program`, `IdentityUnset`, zero spawns with nothing pending, commit message and trailer), R12 (sealing save, `Sealed`, `seal_check` cases), R13 (hand edit, added file, deleted file, edit inside the 2 s window restored from index, sealed edit left + `Tampered`, temp-file cleanup, save intent completion after simulated kill via leftover intent file).
    6. Run the Gate. One commit with all Files.
  - Acceptance: Gate passes. worker_done body states test counts per file.

- [ ] 9 Fetch, merge, push, sync, Store facade
  - Deps: 8, 6
  - Files: crates/pernix-store/src/remote.rs, crates/pernix-store/src/repo.rs, crates/pernix-store/src/lib.rs, crates/pernix-store/tests/sync.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: network jobs outside the lock, merge fold-back, policy, push race loop, `sync`, and the thin `Store` facade (R10, R11, D2, D15).
  - Refs: design.md D2, D4 (entry steps), D15, "Public API (`lib.rs`)" (fetch/merge/push/sync methods, `Store` facade note), "Due rules", "Error scenarios" (push rows), "Unit (in `src/`)" row `remote`, "Repo integration" (R10-R11); requirements R10.1, R10.10-R10.12, R11, DC2. `merge::apply` (task 6), `Repo` (task 8), `git.rs` exist.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `remote.rs`: `RemoteInfo` (url from `remote get-url origin`, host, owner, login, `pernix.push`), owner parsing for every URL form of D15, `DefaultPolicy`, `FetchJob::run` (`fetch --no-tags --no-recurse-submodules origin +refs/heads/pernix:refs/remotes/origin/pernix`; missing remote ref → no-op result), `PushJob::run` (`push --porcelain --no-verify origin refs/heads/pernix:refs/heads/pernix`, never `--force`; `crash::hit(PushSpawned)` after spawn), stderr/porcelain classification → `AuthFailed`, `Network`, non-fast-forward, `PushRejected { reason }`.
    2. `repo.rs`: `fetch_job`, `merge_fetched` (commit pending, foreign scan, `merge::apply`, `fetch` due = `now + 300000`, changed ids, reports), `push_job` (None when policy denies or local tip == last known remote tip), `record_push`, `sync` (commit → fetch → merge → push; non-ff → fetch/merge/push up to 3 tries → `PushRaced`).
    3. `lib.rs`: thin `Store` facade (`Vec<Repo>` + `Index`) per design note; keep existing re-exports.
    4. `tests/sync.rs`: R10.1 due times, R10.11 no remote / no remote branch no-op, R10.12 unreachable `https://127.0.0.1:1/x` → `Network` with local data untouched, R11 policy (owner == login allowed, other owner commit-only with no remote contact, `pernix.push=true` allows, no `origin`), protected branch via `pre-receive` hook on the bare remote → `PushRejected`, one injected race → converge, remote reflog shows only fast-forwards, unit tests for owner parsing and classification samples.
    5. Run the Gate. One commit with all Files.
  - Acceptance: Gate passes. `grep -n "force" crates/pernix-store/src/remote.rs` shows no force flag in any push argv. worker_done body states test count.

- [ ] 10 In-memory index, perf and allocation tests
  - Deps: 8, 7
  - Files: crates/pernix-store/src/index.rs, crates/pernix-store/tests/index.rs, crates/pernix-store/tests/perf.rs, crates/pernix-store/tests/alloc.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: cold-scan index with Board-shaped access, seal verification after readiness, K18 budgets proven (R14, NFR Performance, D14).
  - Refs: design.md "Index entry (R14)", D14, "Performance and allocations (K18)", "Performance and allocations" under Testing Strategy, "Unit (in `src/`)"; requirements R12.2, R13.4, R14, NFR Performance. `frontmatter::scan_head`, `seal`, `item_io`, `Repo` exist. Counting allocator pattern: `crates/pernix-rules/tests/alloc.rs`.
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `Index::scan(&[&Repo])`: per repo per login `read_dir(<login>/items)`, one reused `PathBuf` and 8 KiB buffer, `scan_head`, copies out only title (exact `Box<str>`) and deps (exact `Box<[_]>`); interned repos, projects, logins, handles, agents, models; unreadable items kept with `error`; `DuplicateItem` for the same id in two repos of one project (first repo wins). `verify_seals`, `refresh`, `put` (from an `Item`, no disk read), `len`, `get`, `index`, `repo_key`. Entry size test ≤ 112 B.
    2. `tests/index.rs`: fields per R14.2, unreadable item listed with `Corrupt`, duplicate across two clones, refresh after a save and after a merge touches only listed ids, `put` without disk read, P5-style `Board` adapter in the test (`counts_toward_cap` from entry fields equals `pernix_rules::counts_toward_cap` on the loaded item).
    3. `tests/perf.rs`: 300-item fixture via `Repo::create` (1-3 KB `item.md`, 0-3 deps, 10 % sealed with 3 attachments); cold scan < 200 ms when `cfg!(not(debug_assertions))`, < 2 s otherwise; `verify_seals` < 500 ms / < 5 s; print both durations.
    4. `tests/alloc.rs`: `#![allow(unsafe_code)]` with a one-line reason (test-only counting allocator); allocations of cold scan over 300 items minus over 0 items, divided by 300, ≤ 4; `Repo::commit` with nothing pending: 0 allocations.
    5. Run the Gate. Then once: `cargo test --release -p pernix-store --test perf -- --nocapture`. One commit with all Files.
  - Acceptance: Gate passes. worker_done body states release cold-scan and seal-verify durations and allocations per item.

- [ ] 11 D1 proof scenarios and crash tests
  - Deps: 9, 10
  - Files: crates/pernix-store/tests/d1.rs, crates/pernix-store/tests/crash.rs, crates/pernix-store/src/repo.rs, crates/pernix-store/src/merge.rs, crates/pernix-store/src/remote.rs, crates/pernix-store/src/worktree.rs, crates/pernix-store/src/item_io.rs, crates/pernix-store/src/quarantine.rs, crates/pernix-store/src/git.rs
  - Agent: any
  - Verify: standard
  - Purpose: prove the human's D1 condition end to end: conflict rarity, automatic resolution, crash recovery, nothing lost (R17, R8.2).
  - Refs: design.md "D1 proof (`tests/d1.rs`, R17)" (scenarios 1-11 and `assert_converged`), D5, D16, D17, "Error scenarios"; requirements R8.2, R17.1-R17.11, DC1-DC6. Whole store API exists (tasks 1-10).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `tests/d1.rs`: `assert_converged` exactly per design; scenarios 1-11 of design "D1 proof", incl. scenario 2's fast-forward side (byte-identical item dirs on both clones, every file, compared as sorted (path, bytes) lists; replay of a B command by idem key via `pernix_rules::apply` returns replay; event identities unchanged) and criss-cross variant. Seeds from `testutil::Rng`; 200 rounds for scenario 1.
    2. `tests/crash.rs`: the test binary re-execs itself (`std::env::current_exe()`, args `--exact crash_child --nocapture`, scenario and `CrashPoint` passed in env vars the test sets on the child only); child runs the scenario with `RepoOpts.crash_at`; parent asserts abort exit, reopens, asserts R8.2 (every completed store write present, pending committed by next commit, no git conflict state, no temp files). One case per `CrashPoint`; `PushSpawned` kills the child git mid-push and verifies the next push converges.
    3. A failing scenario is a defect: fix it minimally in the listed `src/` files, each fix preceded by the failing test, and list every fix (file, cause) in worker_done. A fix that would change a requirement or design decision: stop and ask.
    4. Run the Gate. One commit with all touched Files.
  - Acceptance: Gate passes on this machine. worker_done body lists scenario results, total LWW events in scenario 1 (must be 0), and every src fix.

- [ ] 12 Final gate, coverage audit, push, CI green
  - Deps: 11
  - Files: docs/specs/2026-11-17-store/coverage.md
  - Agent: any
  - Verify: standard
  - Purpose: prove the PR merges and passes alone: full gate, requirement coverage, no stubs, purity, CI green on all legs (G1-G5, R18.4).
  - Refs: requirements.md (all R and DC), design.md "Testing Strategy", "Dependencies (K18)", "Amendments to merged specs (record)"; P1 design "CI" (jobs `check`, `cargo`, `web`, legs ubuntu-24.04, macos-15, windows-2025).
  - Standing rules (verbatim): Rust toolchain is under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). All git tests run in scratch repos under a temp dir with a scratch HOME, GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointed at empty files, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*; never touch the human's real repos, ~/.gitconfig, gh auth or SSH keys, never push to a real remote from a test, never invoke the real claude, agy, opencode or orca. Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog. Commits without co-author lines. No subagents or helper workers. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Run the Gate. Then `cargo test --release -p pernix-store --test perf -- --nocapture` (record both durations).
    2. `grep -rn "todo!\|unimplemented!\|dbg!" crates/pernix-store crates/pernix-model crates/pernix-rules` finds nothing. `grep -rn "unsafe" crates/pernix-store` finds only `tests/alloc.rs`. `grep -rln "std::process::Command" crates/pernix-store/src` = `git.rs` only. `cargo tree -p pernix-model -e normal` and `-p pernix-rules -e normal` show no third-party crate.
    3. Coverage audit: map every acceptance criterion R1.1-R18.4 and DC1-DC6 to at least one test name in `docs/specs/2026-11-17-store/coverage.md`, one line per criterion: `R<n>.<m> — <test file>::<test name>`. A criterion without a test: stop and ask (the fix belongs to the owning task).
    4. Commit `coverage.md`. Push the spec branch, never `main`, no PR (C opens it): `GIT_TERMINAL_PROMPT=0 GIT_SSH_COMMAND="ssh -o BatchMode=yes" git push -u origin HEAD`. If push or `gh` needs credentials or a prompt, stop and ask.
    5. `gh run list --branch <branch> --workflow "Build pipeline"`, then `gh run watch <id> --exit-status`. A red leg: `gh run view <id> --log-failed`, report via `orca orchestration ask` with the failing lines. Do not fix code here.
  - Acceptance: Gate passes locally. Push run on the final commit has all 7 legs green: `check`, `cargo (ubuntu-24.04)`, `cargo (macos-15)`, `cargo (windows-2025)`, `web (ubuntu-24.04)`, `web (macos-15)`, `web (windows-2025)`. worker_done body = run URL + final SHA + count of criteria mapped + release perf numbers (for the PR body) + P2 change note (`Op::Lww`, `LwwLoss`, `Event::seq` doc), with `--report-path docs/specs/2026-11-17-store/coverage.md`.
