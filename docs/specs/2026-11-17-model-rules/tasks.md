---
status: approved
createdAt: 2026-11-17T08:55:00Z
updatedAt: 2026-11-17T10:30:04Z
approvedAt: 2026-11-17T08:58:10Z
completedAt: 2026-11-17T10:30:04Z
---

# Tasks: Model and rules

**Spec ID:** 2026-11-17-model-rules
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

Shape: 1 → 2 → 3 → (4 ∥ 5 ∥ 6 ∥ 7) → 8 → 9. Max 4 parallel. Tasks 4-7 each run isolated (own worktree) because they compile the same crates at the same time. Each one owns disjoint module and test files. Shared file `crates/pernix-rules/tests/support/mod.rs` is owned by task 3 only. Tasks 4-7 put extra helpers in their own test file.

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

`env -i` scrubs the whole environment, including `CLAUDE_CONFIG_DIR` and `ORCA_*`. Tests get a fresh scratch `HOME`.

- [ ] 1 Pin proptest, value types in pernix-model
  - Files: Cargo.toml, Cargo.lock, crates/pernix-rules/Cargo.toml, crates/pernix-model/src/lib.rs, crates/pernix-model/src/id.rs, crates/pernix-model/src/text.rs, crates/pernix-model/src/time.rs, crates/pernix-model/src/actor.rs, crates/pernix-model/src/status.rs
  - Agent: any
  - Verify: standard
  - Purpose: land the only new crate and the leaf value types every later task uses (R1, R3.1, R4.1, R6.1).
  - Refs: design.md "Dependencies (K18)", D4, D5, "Value types (model)", "pernix-model modules" (rows id, text, time, actor, status), "Unit Testing"; requirements R1, R3.1, R4.1, R6.1, NFR Performance. P1 design `docs/specs/2026-11-17-platform-skeleton/design.md` "Workspace manifest", "cargo deny configs" (`deny-pure.toml` excludes dev deps).
  - Standing rules (verbatim): Rust toolchain is installed under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog; tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoking the real claude, agy, opencode or orca or touching live config. gh account avataraps; commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Root `Cargo.toml`: replace the P1 comment "`[workspace.dependencies]` absent in P1" with a `[workspace.dependencies]` table holding exactly `proptest = { version = "=1.12.0", default-features = false, features = ["std"] }` plus a one-line reason comment (shrinking property tests in pure crates, dev only). No other change to `Cargo.toml`.
    2. `crates/pernix-rules/Cargo.toml`: add `[dev-dependencies] proptest = { workspace = true }`. Run `cargo build --workspace --all-targets` once (no `--locked`) so `Cargo.lock` gains proptest and its deps only. Never run `cargo generate-lockfile` or a bare `cargo update`.
    3. `crates/pernix-model/src/lib.rs`: crate doc, `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing))]`, `pub mod` for the five modules of this task, re-exports. Keep the P1 `crate_name` test.
    4. `id.rs`: `Id<K>` (5 raw bytes, `PhantomData<fn() -> K>`, `Copy`, `Eq`, `Ord`, `Hash`, `Debug`), kinds and prefixes `it th po at nt rc`, `Id::from_raw([u8; 5])`, `parse(&str) -> Result<Id<K>, IdError>` (exactly `<prefix>_<10 lowercase hex>`), `Display` writing to the formatter with no `String`.
    5. `text.rs`: `InlineStr<const N: usize>` (`{ len: u8, buf: [u8; N] }`, `Copy`, ASCII validated on construction, `as_str()` without unsafe and without panic). Type aliases and shape validators from design "Value types (model)": `Handle`, `AgentName`, `ModelName`, `DispatchId`, `TaskId`, `RepoKey`, `ProjectKey`, `IdemKey`. Limit validators: title 1-120 chars after trim, reason 1-2048 B, quote 1-8192 B, markdown body 0-65536 B, branch 1-255 B (no space, no `..`, no leading `-`, no trailing `/` or `.lock`), worktree path 1-1024 B, QA case path (relative, `/` only, no `..` segment, prefix `docs/test-cases/product/` or `docs/test-cases/feature/`), file name 1-255 B without `/` or `\`. `TextError` enum names the field and the broken limit. `GitSha` (20 or 32 raw bytes, parse from 40/64 lowercase hex), `ContentHash([u8; 32])` (`Display` = first 7 hex).
    6. `time.rs`: `Millis(pub i64)` with `Ord` and `saturating_sub`. `actor.rs`: `Actor`, `AgentActor`, `ActorRef` (`Human | System | Agent(u16)`), `Role` (`H FM AS RV QA AG SYS`), `RoleSet` (`u8` bitset). `status.rs`: `Status` (9 variants, `#[repr(u8)]`), `StatusSet` (`u16` bitset), `ItemType`, `Stage`, `Skips` (`u8` bitset over code-review, qa, pr), `Status::is_terminal`, `is_active`.
    7. Unit tests in each file: id round-trip and every reject (wrong prefix, 9 or 11 hex, uppercase, non-hex), every validator at boundary and boundary+1, `InlineStr` overflow, `GitSha` both lengths. `size_of` asserts: `Id<_>` = 5, `ActorRef` <= 4, `Status` = 1.
    8. Run the Gate. Root `cargo deny --locked check advisories licenses bans` proves proptest's transitive licences pass `deny.toml`. If a licence or advisory fails, stop and ask (do not edit `deny.toml`).
    9. One commit with all Files.
  - Acceptance: Gate passes. `Cargo.lock` diff adds only proptest and its dependency tree. `cargo tree -p pernix-model -e normal` and `cargo tree -p pernix-rules -e normal` list no third-party crate. worker_done body lists the crates proptest added to `Cargo.lock`.

- [ ] 2 Item state, commands, events, errors, flags in pernix-model
  - Deps: 1
  - Files: crates/pernix-model/src/lib.rs, crates/pernix-model/src/item.rs, crates/pernix-model/src/docs.rs, crates/pernix-model/src/review.rs, crates/pernix-model/src/qa.rs, crates/pernix-model/src/pr.rs, crates/pernix-model/src/assignment.rs, crates/pernix-model/src/thread.rs, crates/pernix-model/src/attachment.rs, crates/pernix-model/src/note.rs, crates/pernix-model/src/history.rs, crates/pernix-model/src/command.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/flag.rs
  - Agent: any
  - Verify: standard
  - Purpose: complete the model so rules tasks have every type (R2, R7-R19 types). Types only, no rule logic beyond shape validation.
  - Refs: design.md D1, D3, D6, D7, D8, D9, "pernix-model modules", "Item", "Sub-states", "Threads, attachments, notes", "Flags", "Error Handling", "Command actors" (command list); requirements R2, R7-R19. Value types exist from task 1 (`id.rs`, `text.rs`, `time.rs`, `actor.rs`, `status.rs`).
  - Standing rules (verbatim): Rust toolchain is installed under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog; tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoking the real claude, agy, opencode or orca or touching live config. gh account avataraps; commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. One file per design table row: `item.rs` (`Item`, `Assignee`, `Effort`, `Dependency`, `Until`, `Outcome`), `docs.rs` (`DocKind`, `DocSet`, `DocGate`, `DocState`, `Approval`, `Approver`, `Via`), `review.rs`, `qa.rs`, `pr.rs`, `assignment.rs`, `thread.rs`, `attachment.rs`, `note.rs`, `flag.rs` (`FlagKind` in severity order Tampered, Attention, WaitingHuman, WaitingForeman, Blocked, Paused; `FlagReason`; `Flag`; `FlagSet([Option<Flag>; 6])` with severity-ordered iterator; `Observations`; `Liveness`, `DispatchHealth`, `SealCheck`). Fields exactly as design "Data Models". Owned text = `Box<str>`, owned lists = `Box<[T]>` or `Vec<T>` as design shows. `Item`, sub-states and `Event` derive `Clone, Debug, PartialEq, Eq`.
    2. `history.rs`: `History` with private `Vec<Event>`. Public API only `append(&mut self, at, actor, key, fingerprint, op) -> u32` (sets `seq = last + 1`, first = 1), `as_slice`, `len`, `reserve`, `from_persisted(Vec<Event>) -> Result<History, HistoryError>` (rejects first seq != 1 and gaps). No remove, truncate, `&mut` access or `DerefMut`. `Event` and `Op` per design (one `Op` variant per command effect, edit variants carry `from` and `to`).
    3. `command.rs`: `Command { key: IdemKey, kind: CommandKind }`, `CreateItem`, and one `CommandKind` variant per command in design "Command actors" plus `Move(MoveArgs { to, reason, quote, superseded_by, pr })`, `Start(StartArgs { assignee: StartAssignee::Agent(AssignmentStart) | Human, capacity_override: Option<Box<str>> })`, `Override { reason }`. Payloads owned (`Box<str>`, `Box<[T]>`), no `String`, no `Vec` in commands (design D3).
    4. `error.rs`: `RuleError` exactly per design "Error Handling", `RowId` (`T1`..`T18`), `Pre` (one variant per precondition named in requirements R3 table and R5), `PreSet` (`u32` bitset), `PreFailure` (specific typed failure: `AssigneeRequired`, `DependencyUnresolved { target, until }`, `CapacityFull { repo, cap }`, `RoundCapReached { stage }`, `DocNotApproved { doc }`, `ReportMissing`, and the others the rows need), `PreconditionReport { row, checked, failed, primary }`, `Field`, `Action`, `ImageReject`. `Display` for `RuleError`: one English line, no allocation beyond the formatter.
    5. `lib.rs`: add the modules and re-exports.
    6. Unit tests: `History::append` numbering, `from_persisted` rejects gap and bad start, `FlagSet` iterates in severity order. `size_of` asserts with headroom so growth shows in review: `Event` <= 128 B, `Flag` <= 32 B, `PreconditionReport` <= 32 B, `RuleError` <= 40 B (box the cycle path).
    7. Run the Gate. One commit with all Files.
  - Acceptance: Gate passes. Every type named in design "Data Models" and "Error Handling" exists with the listed fields. `grep -n "String\b" crates/pernix-model/src/command.rs` finds nothing. worker_done body lists the `size_of` values of `Item`, `Event`, `Command`, `RuleError`.

- [ ] 3 Rules core: dispatch, roles, transition table, start, override, deps, idempotency
  - Deps: 2
  - Files: crates/pernix-rules/src/lib.rs, crates/pernix-rules/src/board.rs, crates/pernix-rules/src/roles.rs, crates/pernix-rules/src/table.rs, crates/pernix-rules/src/transition.rs, crates/pernix-rules/src/deps.rs, crates/pernix-rules/src/idem.rs, crates/pernix-rules/src/fields.rs, crates/pernix-rules/src/attachments.rs, crates/pernix-rules/src/threads.rs, crates/pernix-rules/src/docs.rs, crates/pernix-rules/src/notes.rs, crates/pernix-rules/src/review.rs, crates/pernix-rules/src/qa.rs, crates/pernix-rules/src/pr.rs, crates/pernix-rules/src/assignment.rs, crates/pernix-rules/src/flags.rs, crates/pernix-rules/tests/support/mod.rs, crates/pernix-rules/tests/transitions.rs, crates/pernix-rules/tests/preconditions.rs, crates/pernix-rules/tests/deps.rs, crates/pernix-rules/tests/idempotency.rs
  - Agent: any
  - Verify: standard
  - Purpose: the apply pipeline and the full transition table T1-T18 with actors and preconditions, dependency gates and cycle check, idempotent replay. Stub module files for tasks 4-7 so they can run in parallel (R3, R4, R5, R6, R7, R17.1-17.2, R18, R19).
  - Refs: design.md D1, D2, D5, D8, D9, D10, D11, D12, DD3, "pernix-rules interface", "pernix-rules modules", "Command actors", "Table tests", "Error Scenarios"; requirements R3 (table T1-T18), R4, R5, R6, R7, R17, R18, R19 and Decisions D1-D9.
  - Standing rules (verbatim): Rust toolchain is installed under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog; tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoking the real claude, agy, opencode or orca or touching live config. gh account avataraps; commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `lib.rs`: crate doc, same `cfg_attr(not(test), deny(...))` lint line as `pernix-model`, `create`, `apply`, `moves`, `merge_ready`, `counts_toward_cap` per design interface. `apply` order: terminal guard (`ItemTerminal` for every actor incl. SYS, R18.1) → idempotency lookup → roles → `check_x` → `commit_x`. Every handler is a `check_x(&Item, &Args, RoleSet, &Ctx) -> Result<PlanX, RuleError>` plus an infallible `commit_x(&mut Item, PlanX, Args)` with no `?` and no early return (design D1). Every accepted command appends >= 1 event with key and fingerprint (R17.1).
    2. `board.rs`: `Board` trait, `Summary`, `Ctx`, id minting (5 bytes per id from `ctx.entropy` in order, `EntropyExhausted` when short, `IdCollision` against board or item). `roles.rs`: actor → `RoleSet` per design (AS = handle equal to the current assignee, RV = reviewer of the current round, QA = recorder of the current case review or run; H inherits every FM permission, R4.3; human assignee blocks agent AS moves, R4.5).
    3. `table.rs`: `TRANSITIONS: [Row; 18]` exactly requirements R3 rows, `NextStage` targets via skips (R6.3), DD3 (next stage Done needs T15 preconditions, outcome `report`). It evaluates all preconditions of the row and fills `checked`/`failed` (R5.7). `moves()` returns `[MoveOption; 9]` with required inputs (`REASON`, `QUOTE`, `OVERRIDE`, `CONFIRM_DROP`, `SUPERSEDED_BY`, `PR_REF`).
    4. `transition.rs`: `Move`, `Start` (assignment record + actor interning, assignee set, `AssignmentOpen` if a record is still open (R12.4), capacity check with `CapacityFull { repo, cap }` and `capacity_override` by H/FM recorded as `Override` event, R5.8, R5.9), `Override` on held round cap (design D11, applies the held backward move, `NothingHeld` otherwise). Effects: `status_since = now`, T16/T17/T18 end the open assignment `dropped`, T18 outcome `dropped` or `superseded`, T7/T11 entering Code Review opens a round from the last reviewed SHA, entering PR records `PrState` from `MoveArgs.pr`, entering QA sets phase `cases`. `create` for T1/T2 (actors, `human_go`, Spec defaults Auto Approve all three and Auto Merge off, R2.2).
    5. `deps.rs`: gate resolution (edge resolved iff target Done, D1; Abandoned target stays unresolved and is named, D8), `AddDependency` and `RemoveDependency` handlers (target exists, not self, default `start`, lock after gate point, R7.6), cycle BFS with one `Vec<u32>` scratch of 2V and `DependencyCycle { path }`. The item under mutation is read from `&Item`, not from the board (design D10). `merge_ready`.
    6. `idem.rs` (foreman note at design approval, binding): **the idempotency fingerprint must depend only on the command's own field values, never on memory layout or pointer values.** Implement a `Fingerprint` trait with explicit field-by-field writes into a hand-written FNV-1a 64 hasher. Each enum writes a fixed `u8` tag constant per variant (never `mem::discriminant`, never `derive(Hash)`). Integers go little-endian. Text goes as `u32` length + bytes. `Option` gets a tag byte. Slices get a length + elements. Implement it for `CommandKind` and every arg type. Replay: a backward scan of history for the key. Same fingerprint returns the original `Applied { replayed: true }` with no change. Otherwise `IdempotencyConflict`.
    7. Stub files for tasks 4-7: `fields.rs`, `attachments.rs`, `threads.rs`, `docs.rs`, `notes.rs`, `review.rs`, `qa.rs`, `pr.rs`, `assignment.rs`, `flags.rs`, each with the final public function signatures `apply` dispatches to and a `todo!("task N")` body. Exception: put the real `turn(&Thread) -> Turn` in `threads.rs` now (R14.4: last non-system post decides; human + needsReply → agents; agent + needsReply → human; no-reply → nobody), because `flags.rs` (task 7) needs it.
    8. `tests/support/mod.rs`: `VecBoard` implementing `Board`, actor constants, fixed entropy, `fixture(ty, status)` building an item that satisfies every precondition for leaving `status` (fields set directly).
    9. `tests/transitions.rs`: a hand-written `EXPECTED[ty][from][to]: Option<RowId>` matrix from requirements R3, independent of `TRANSITIONS`. Loop 2 x 9 x 9 plus creation rows. Allowed pairs are tried with every role and pass iff the role is in the row (H inherits FM). Every other pair expects `InvalidTransition`. Assert a One-Off never reaches Specifying. `tests/preconditions.rs`: one case per (row, precondition), breaking one fact and asserting the `PreFailure` and that exactly that bit is in `failed`. Include `AssigneeRequired`, `CapacityFull` plus override, `RoundCapReached` plus `Override`, `DocNotApproved` for T6 and for T7/T9/T12/T14 (requirements D6), FM abandon only for FM-created items never given a human go. `tests/deps.rs`: cycle rejects incl. 3-cycle path, self edge, unknown target, gate per `until`, lock after gate, abandoned target. `tests/idempotency.rs`: replay no-op, conflict, pinned known-vector fingerprints for 3 commands (constants in the test, so any change to encoding fails).
    10. Run the Gate (the `todo!` stubs are not reached by these tests). One commit with all Files.
  - Acceptance: Gate passes. `transitions.rs` covers all 162 pairs plus creation rows. A rejected command leaves `item == before` in every negative test (assert it). worker_done body states the test count per test file.

- [ ] 4 Field edits, attachments, threads
  - Deps: 3
  - Files: crates/pernix-rules/src/fields.rs, crates/pernix-rules/src/attachments.rs, crates/pernix-rules/src/threads.rs, crates/pernix-rules/tests/fields.rs, crates/pernix-rules/tests/attachments.rs, crates/pernix-rules/tests/threads.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: R2 edits under the lock table, R15 attachments incl. post images, R14 threads (K23, K24), ruling events (R17.4).
  - Refs: design.md D1, D3, DD1, "Command actors" (rows `Edit*`, `SetSkips`, `SetAutoApprove`, `SetAutoMerge`, `AddAttachment`, `OpenThread`, `Reply`, `ReopenThread`, `ResolveThread`, `RecordRuling`), "Threads, attachments, notes"; requirements R2, R6.1, R6.2, R6.4, R14, R15, R17.4. Dispatch and stubs exist from task 3: replace the `todo!` bodies in your three files only. Use `tests/support/mod.rs` read-only; put extra helpers in your own test files.
  - Standing rules (verbatim): Rust toolchain is installed under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog; tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoking the real claude, agy, opencode or orca or touching live config. gh account avataraps; commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `fields.rs`: lock table R2.3 checked before actors (DD1). Actors per design table. H-only Auto Approve / Auto Merge (`HumanOnly`). Auto Approve entry locks once that doc is approved. Skips: FM only on One-Off with all three (R6.2), entry locks once its stage started or passed. Edits move the old value into the event (`from`, `to`, design D3). `RecordRuling`: H, or FM with quote.
    2. `attachments.rs`: shape (file name, size, media), image rule PNG/JPEG/GIF/WebP <= 10 485 760 B (`ImageRejected`), others <= 5 242 880 B (`AttachmentTooLarge`), markdown needs `lines`. Origin `Item`.
    3. `threads.rs` (keep `turn` from task 3): `OpenThread` creates thread + first post. `Reply` only in an open thread (`ThreadResolved`). Images in a post become item attachments with origin `{ thread, post }` in the same apply (R15.4). Cites must exist (`UnknownItem`). Any actor may post (requirements D9). Resolve by H or thread author with optional note. Reopen by any actor. Body limit `BodyTooLarge`.
    4. Tests: lock table row by row (allowed status and first locked status per field), each actor rule, image accepts and rejects at the byte limits, post images listed in `item.attachments` with origin, turn table (H/agent × needsReply × system posts), resolved-thread reject. Assert `item == before` on every reject.
    5. Run the Gate. One commit with all Files.
  - Acceptance: Gate passes. No `todo!` left in the three source files. worker_done body states the test counts.

- [ ] 5 Spec doc gates and annotation notes
  - Deps: 3
  - Files: crates/pernix-rules/src/docs.rs, crates/pernix-rules/src/notes.rs, crates/pernix-rules/tests/docs.rs, crates/pernix-rules/tests/notes.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: R8 doc states, sequential approval with hash, reset on edit, Auto Approve gate; R16 line-anchored notes and request-changes submissions (K25).
  - Refs: design.md D1, D3, "Sub-states" (`DocState`, `Approval`), "Threads, attachments, notes" (`Note`, `LineRange`, `Submission`), "Command actors" (rows `UploadDoc`, `SubmitDoc`, `ApproveDoc`, `AddNote`, `EditNote`, `DeleteNote`, `RequestChanges`); requirements R8, R16 and Decisions D7. Dispatch and stubs exist from task 3: replace the `todo!` bodies in your two files only. Use `tests/support/mod.rs` read-only.
  - Standing rules (verbatim): Rust toolchain is installed under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog; tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoking the real claude, agy, opencode or orca or touching live config. gh account avataraps; commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `docs.rs`: `UploadDoc` adds a `SpecDoc(kind)` attachment and sets the gate to `draft`. An approved doc reset moves the approval into a `DocReset` event and keeps status (R8.4). `SubmitDoc`: `draft`, or `changes-requested` with a new version since the request → `pending-review`, `submitted_at = now`. `ApproveDoc`: hash must equal current (`DocHashMismatch`), order R → D → T (`DocOrder`), FM only for docs in Auto Approve (`via: AutoApprove`) or with quote (`via: Verbal`, `by: Human`), H any doc (`via: Ui | Cli | Verbal`).
    2. `notes.rs`: target must be markdown (`NotMarkdown`), range 1-based inclusive within `lines` (`LineRangeInvalid`), draft notes numbered per target, edit/delete by author only while draft (`NoteSent`). `RequestChanges` sends all of the submitter's drafts on that target in one `Submission` (`NoNotes` if none). On a Spec doc in `pending-review` or `approved` → `changes-requested`, approval to history (D7). Actor must be the doc's approver (H, or FM for Auto Approve docs). Custom file: any actor, no state change.
    3. Tests: full doc state machine, order rejects, hash mismatch, FM outside Auto Approve → `HumanOnly`, verbal quote record, edit-after-approval reset, note range bounds (0, `lines+1`, start > end), draft visibility fields, submission grouping, sent notes stay on the old version after a new upload (R16.8). Assert `item == before` on every reject.
    4. Run the Gate. One commit with all Files.
  - Acceptance: Gate passes. No `todo!` left in the two source files. worker_done body states the test counts.

- [ ] 6 Code Review, QA, PR, assignments
  - Deps: 3
  - Files: crates/pernix-rules/src/review.rs, crates/pernix-rules/src/qa.rs, crates/pernix-rules/src/pr.rs, crates/pernix-rules/src/assignment.rs, crates/pernix-rules/tests/review.rs, crates/pernix-rules/tests/qa.rs, crates/pernix-rules/tests/pr.rs, crates/pernix-rules/tests/assignment.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: stage facts that drive T8-T15: review rounds and cap, QA phases and FAIL classes, PR sub-states and merge permission, assignment records (R9-R12, R5.2-R5.4).
  - Refs: design.md D6, D11, "Sub-states", "Command actors" (rows `RecordBranch`, `RecordPush`, `RecordReview`, `RecordQaCases`, `RecordCaseReview`, `RecordRun`, `WaiveCase`, `RecordCi`, `RecordConflict`, `RecordVerdict`, `GrantMerge`, `RevokeMerge`, `RecordMerged`, `RecordCleanup`, `EndAssignment`, `Pause`, `Resume`); requirements R5.2-R5.5, R9-R12 and Decisions D2, D4, D5. Dispatch and stubs exist from task 3: replace the `todo!` bodies in your four files only. Use `tests/support/mod.rs` read-only.
  - Standing rules (verbatim): Rust toolchain is installed under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog; tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoking the real claude, agy, opencode or orca or touching live config. gh account avataraps; commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Independence (R5.2, D5): recorder of a review report, QA cases, case review or run must not be in the implementer set (every agent with an assignment record on the item). Case reviewer and executor must not be the case author (R5.3). Error `NotIndependent { role }`.
    2. `review.rs`: one report per round (`ReportExists`), attachment `review-<n>.md` kind `ReviewReport(n)`, verdict, finding counts, SHA range, reviewer. `changes-requested` increments `rejections` and holds at `ROUND_CAP + overrides` (design D11).
    3. `qa.rs`: case paths validated (`CasePathInvalid`). Spec needs Design approved, One-Off needs In Progress or later (R8.12, R10.8). A case review `pass` moves the phase to `execution`. Run report: every FAIL classed (`FailUnclassified`). `case` only → phase `cases`. `code` → rejection count and hold rule. `env` → stays (flag in task 7). `WaiveCase` needs reason and existing follow-up item (`WaiverInvalid`).
    4. `pr.rs`: CI per head SHA (new head resets to pending), conflict, verdict (FM, H), merge permission grant and revoke (H only), merged fact (SYS, accepted on any PR item, R11.6), cleanup with worktree fates for every assignment record (R11.7).
    5. `assignment.rs`: branch and head, push updates `last_pushed`, end once with reason `done | dropped | failed(cause) | superseded`, pause with SHA and note, resume. Records append-only (R12.5).
    6. Tests: each command allowed and rejected per actor, independence rejects (current and past assignee), round cap at the 3rd rejection then override then 4th round, QA FAIL routing per class, waiver rules, CI reset on new head, merge permission revoke, end-once rule. Assert `item == before` on every reject.
    7. Run the Gate. One commit with all Files.
  - Acceptance: Gate passes. No `todo!` left in the four source files. worker_done body states the test counts.

- [ ] 7 Derived flags
  - Deps: 3
  - Files: crates/pernix-rules/src/flags.rs, crates/pernix-rules/tests/flags.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: `flags()` with reason and raise time per flag, zero allocation, deterministic (R13).
  - Refs: design.md D7, "Flags" (raise-time table and severity order); requirements R13 and Decisions D3, D4, D8. `turn()` exists in `threads.rs` (task 3), `merge_ready` and gate resolution in `deps.rs` (task 3). Replace the `todo!` body in `flags.rs` only. Use `tests/support/mod.rs` read-only. Build test items by setting fields directly. Do not depend on tasks 4-6 handlers.
  - Standing rules (verbatim): Rust toolchain is installed under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog; tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoking the real claude, agy, opencode or orca or touching live config. gh account avataraps; commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Implement `flags(item, board, obs, cap, now) -> FlagSet` per design table. One flag per kind, keeping the reason with the oldest `raised_at`. Blocked: dependency (next gated move, abandoned target named) and capacity (Planned, `board.running(repo) >= cap`). WaitingHuman: doc outside Auto Approve pending, thread turn human (open threads only), merge permission (ci green, verdict approved, QA passed or skipped, Auto Merge off, no permission), FM-created Draft without human go, observed liveness blocked. WaitingForeman: doc in Auto Approve pending, PR ci green + verdict pending, held round cap, QA `env` FAIL on the current run. Attention: dispatch failed or lost, terminal gone, no heartbeat 5 min after start of the open assignment (`raised_at = start + 300 000`). Paused. Tampered (seal mismatch on a terminal item). No heap allocation.
    2. Tests: one case per reason with exact `raised_at`, oldest-reason rule, severity order of `FlagSet` iteration, terminal item yields only Tampered, no-heartbeat boundary at 299 999 / 300 000 ms, determinism (two calls equal).
    3. Run the Gate. One commit with both Files.
  - Acceptance: Gate passes. No `todo!` left in `flags.rs`. worker_done body states the test count.

- [ ] 8 Property tests and allocation tests
  - Deps: 4, 5, 6, 7
  - Files: crates/pernix-rules/tests/props.rs, crates/pernix-rules/tests/alloc.rs
  - Agent: any
  - Verify: standard
  - Purpose: prove invariants over random command sequences and the K18 allocation budget (R20.3, NFR Performance).
  - Refs: design.md "Property tests (R20.3)", "Allocation tests", D7, D10, DD2; requirements R17.5, R18.1, R19.2, R19.7, R20.3, R20.4, NFR Performance and Security. All handlers are implemented (tasks 3-7). Use `tests/support/mod.rs` read-only.
  - Standing rules (verbatim): Rust toolchain is installed under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog; tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoking the real claude, agy, opencode or orca or touching live config. gh account avataraps; commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. `props.rs` with proptest. Config `cases: 256`, `failure_persistence: None`, `rng_seed: RngSeed::Fixed(0x5052_4e58)`, so no regression files are written. Strategies: item type, reachable status via random allowed path, bounded random `Command` over every `CommandKind`, actor from the role pool. Properties P1-P6 per design: rejected leaves `item == before`; terminal item rejects every command by every actor incl. SYS with `ItemTerminal` and history unchanged; history prefix-preserving with `seq` +1 from 1; random `AddDependency` over a 12-item `VecBoard` stays acyclic (independent DFS in the test); same command twice == once; determinism on clones.
    2. `alloc.rs`: `#![allow(unsafe_code)]` in this file only, with a one-line reason comment (test-only counting allocator, requirements NFR Security). `CountingAlloc` wraps `std::alloc::System` with a `const`-initialised thread-local counter read via `try_with`. Assert 0 allocations for `moves`, `flags`, `merge_ready`, `counts_toward_cap`, `turn` on a full fixture. Assert 0 for `apply` of `RecordCi`, `GrantMerge` and a T8 `Move` with history capacity reserved. Assert 0 for a rejected command (not `DependencyCycle`). Assert <= 1 for an accepted `AddDependency` cycle check.
    3. If a property or allocation assertion fails, the defect is in a handler outside Files: stop and report it via `orca orchestration ask` with the failing case. Do not edit other files.
    4. Run the Gate. One commit with both Files.
  - Acceptance: Gate passes. Both files run in CI on all three OSes (no OS gating). worker_done body states the property count and allocation counts measured.

- [ ] 9 Final gate, coverage audit, push, CI green
  - Deps: 8
  - Files: docs/specs/2026-11-17-model-rules/coverage.md
  - Agent: any
  - Verify: standard
  - Purpose: prove the PR merges and passes alone: full local gate, requirement coverage, no stubs, CI green on all legs (G1-G5, R20.5).
  - Refs: requirements.md (all R), design.md "Testing Strategy", "Dependencies (K18)"; P1 design "CI" (jobs `check`, `cargo`, `web`, legs ubuntu-24.04, macos-15, windows-2025).
  - Standing rules (verbatim): Rust toolchain is installed under ~/.cargo/bin (not on PATH by default; export PATH="$HOME/.cargo/bin:$PATH"). Never drive the human's desktop or browser (no Claude-in-Chrome, no computer-use, no visible windows); no command that can raise an OS auth or permission dialog; tests run with a scratch HOME and env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, never invoking the real claude, agy, opencode or orca or touching live config. gh account avataraps; commits without co-author lines. Write only files in Files. Blocked or need human input: `orca orchestration ask`, never guess.
  - Steps:
    1. Run the Gate.
    2. `grep -rn "todo!\|unimplemented!\|dbg!" crates/pernix-model crates/pernix-rules` finds nothing. `grep -rn "unsafe" crates/pernix-model crates/pernix-rules` finds only `crates/pernix-rules/tests/alloc.rs`. `cargo tree -p pernix-model -e normal` and `-p pernix-rules -e normal` show no third-party crate.
    3. Coverage audit: map every acceptance criterion R1.1-R20.5 to at least one test name. Write the map to `docs/specs/2026-11-17-model-rules/coverage.md`, one line per criterion: `R<n>.<m> — <test file>::<test name>`. A criterion without a test: stop and ask (the fix belongs to the owning task, not here).
    4. Commit `coverage.md`. Push the spec branch, never `main`, no PR (C opens it): `GIT_TERMINAL_PROMPT=0 GIT_SSH_COMMAND="ssh -o BatchMode=yes" git push -u origin HEAD`. If push or `gh` needs credentials or a prompt, stop and ask.
    5. `gh run list --branch <branch> --workflow "Build pipeline"`, then `gh run watch <id> --exit-status`. A red leg: `gh run view <id> --log-failed`, report it via `orca orchestration ask` with the failing log lines. Do not fix code here.
  - Acceptance: Gate passes locally. Push run on the final commit has all 7 legs green: `check`, `cargo (ubuntu-24.04)`, `cargo (macos-15)`, `cargo (windows-2025)`, `web (ubuntu-24.04)`, `web (macos-15)`, `web (windows-2025)`. worker_done body = run URL + final SHA + count of criteria mapped, with `--report-path docs/specs/2026-11-17-model-rules/coverage.md`.
