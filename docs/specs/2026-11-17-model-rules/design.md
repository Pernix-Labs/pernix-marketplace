---
status: approved
createdAt: 2026-11-17T08:50:00Z
updatedAt: 2026-11-17T14:00:00Z
approvedAt: 2026-11-17T11:15:02Z
---

# Design: Model and rules

**Spec ID:** 2026-11-17-model-rules
**Requirements:** [requirements.md](./requirements.md)

## Overview

Two pure crates. `pernix-model` (L0): value types, item state, commands, events, errors, flags. These are the wire vocabulary (P1 D1: CLI links `model`, never `rules`). `pernix-rules` (L1): one check-then-commit apply per command, a data-driven transition table, flag derivation, cycle check, move query. No I/O, no async, no clock, no RNG, no third-party normal dependency. Only new crate: `proptest` (dev).

Caller (P5 engine) owns state. Rules get `&mut Item` plus a read-only `Board` view and `Ctx` (`now`, entropy, cap). Every command is fully checked against an immutable borrow first. Mutation starts only after all checks pass and cannot fail, so a rejected command leaves the item bit-identical (R17.2).

## Code Reuse Analysis

### Existing Components to Leverage
- **P1 workspace** (`Cargo.toml`, `[workspace.lints]`, `clippy.toml`, `deny-pure.toml`): crates, lint set and pure gate exist. P2 adds no lint and no normal dependency. `deny-pure.toml` stays unchanged.
- **P1 crate stubs** `crates/pernix-model/src/lib.rs`, `crates/pernix-rules/src/lib.rs`: replaced. The edge `rules -> model` already exists in `crates/pernix-rules/Cargo.toml`.
- **Design notes** `design/screens/board/build/notes.py`, `design/screens/item/build/p3_detail.py`, `p4_docs.py`, `p5_threads.py`, `p6_reports.py`, `p8_assign.py`, `p14_annotate.py`: source text of the product rules. Tests cite them by page.
- **std only** at runtime: `Box<str>`, `Vec`, fixed arrays, `core::fmt`. No crate is needed for the model. P1's informative row `compact_str` is rejected below (D4).

### Integration Points
- **P3 store** implements `Board` over its in-memory index, persists `Item` and `Event`, computes content hashes, line counts and seal checks, and adds serde derives (NG1). `History::from_persisted` validates `seq` continuity on load.
- **P4 / P11** fill `Observations` (liveness, dispatch health, heartbeat) and the agent matrix check (NG5).
- **P5 engine** verifies actors, resolves agent identity to a canonical handle, mints entropy, calls `apply`, retries on `IdCollision`, maps `RuleError` to responses. **P6** renders errors and `PreconditionReport` without linking `rules`.

## Architecture

```mermaid
graph TD
  subgraph pernix-rules L1
    apply[apply / create] --> roles[roles: actor -> RoleSet]
    apply --> table[table: TRANSITIONS const]
    apply --> h[handlers: fields, deps, docs, review, qa, pr, assign, threads, attach, notes]
    h --> deps[deps: gate + cycle check]
    apply --> idem[idem: key + fingerprint]
    moves[moves query] --> table
    flags[flags] --> deps
    merge[merge_ready] --> deps
  end
  subgraph pernix-model L0
    types[id, text, time, actor, status, item, docs, review, qa, pr, assignment, thread, attachment, note]
    cmd[command]
    ev[history: History, Event, Op]
    err[error: RuleError, PreconditionReport]
    fl[flag: FlagSet, Observations]
  end
  pernix-rules --> pernix-model
```

Apply flow for one command:

```mermaid
sequenceDiagram
  participant E as engine (P5)
  participant R as rules::apply
  participant I as &mut Item
  E->>R: apply(item, Command{key, kind}, actor, ctx)
  R->>I: read: key already in history? (replay or IdempotencyConflict, AM11)
  R->>I: read: terminal? (R18.1 ItemTerminal)
  R->>R: roles(actor, item)
  R->>R: check_<kind>(&item, &args, roles, ctx) -> Plan | RuleError
  Note over R,I: no mutation before this point
  R->>I: commit_<kind>(item, plan, args): move owned data in, push events
  R-->>E: Ok(Applied { first_seq, count }) | Err(RuleError)
```

Status machine (rows from requirements R3):

```mermaid
stateDiagram-v2
  [*] --> Draft: T1
  [*] --> Planned: T2
  Draft --> Planned: T3
  Planned --> Specifying: T4 Spec
  Planned --> InProgress: T5 One-Off
  Specifying --> InProgress: T6
  InProgress --> CodeReview: T7
  InProgress --> QA: T7 skip CR
  InProgress --> PR: T7 skip CR+QA
  InProgress --> Done: T15 all skipped
  CodeReview --> InProgress: T8
  CodeReview --> QA: T9
  QA --> InProgress: T10
  QA --> CodeReview: T11
  QA --> PR: T12
  PR --> InProgress: T13
  PR --> Done: T14
  Done --> [*]
  Abandoned --> [*]
```

Not drawn: T9/T12 to later stages under skips, T16 active -> Planned, T17 Planned/active -> Draft, T18 non-terminal -> Abandoned.

### Design decisions

- **D1 In-place check-then-commit, not `state -> new state`.** A value-returning apply clones the whole item (history, threads, attachments) per command. `apply(&mut Item, ..)` with a two-phase handler gives the same observable contract: rejected = untouched, accepted = new state + appended events. Each handler is `check_x(&Item, &Args, ..) -> Result<PlanX, RuleError>` then `commit_x(&mut Item, PlanX, Args)`. `commit_x` returns `()` and has no `?`. Review rule, plus property test P1 (rejected command leaves `item == before`).
- **D2 Data-driven transition table.** `TRANSITIONS: [Row; 18]` in `pernix-rules/src/table.rs`. A `Row` holds row id, from-set (`StatusSet`, `u16` bitmask), target (`Status` or `NextStage`), type mask, actor `RoleSet` (`u8` bitmask), `&'static [Pre]` and required inputs. `apply(Move)`, `moves()` and the exhaustive table test read the same rows, so rules and query cannot drift.
- **D3 Commands carry owned payload as `Box<str>` / `Box<[T]>`.** P5 deserializes straight into them (serde supports both). Commit moves them into the item. No clone, no shrink-realloc. Old values replaced by an edit move into the history event, so audit `from`/`to` costs no copy (R17.1).
- **D4 Own `InlineStr<N>` instead of `compact_str`.** Short bounded fields (handle, agent, model, dispatch id, task id, repo, project, idempotency key) have known maxima. A `Copy` `{ len: u8, buf: [u8; N] }` holding validated ASCII is 0 heap, `Copy`, no unsafe and about 40 lines. `compact_str` is rejected: its 24 B inline limit is shorter than an Orca handle (`term_` + 36-char UUID = 41 B), so handles would spill to heap. It is also not `Copy` and adds a dependency for what a fixed array does.
- **D5 Ids are 5 random bytes.** `Id<K> { raw: [u8; 5], PhantomData<K> }` is 5 B, `Copy`. `Display` writes `<prefix>_<10 hex>` straight to the formatter, with no `String`. Caller supplies entropy in `Ctx`. Rules mint ids from it and check uniqueness: item ids against `Board`, scoped ids within the item. A collision returns `IdCollision`, and the engine retries with fresh bytes. 40 bits over a board of <10^4 items gives collision odds of about 5·10^-5 per board lifetime.
- **D6 Per-item actor table.** `Item.actors: Vec<AgentActor>` interns every agent identity that acted on the item (a handful). Events, posts, notes and records store `ActorRef` (4 B: `Human | System | Agent(u16)`) instead of a 100 B `AgentActor`. History of 10^4 events saves about 1 MB. Independence (R5.2, D5 ruling) compares interned handles.
- **D7 Fixed-capacity outputs for queries.** `moves()` returns `[MoveOption; 9]`, `flags()` returns `FlagSet` (`[Option<Flag>; 6]`), and `PreconditionReport` uses `u64` bitsets plus a `Copy` detail. `MoveVerdict::Rejected` carries a full `RuleError`, whose `DependencyCycle` variant owns a `Box<[ItemId]>`. `moves()` never runs the cycle check, so it never yields that variant and stays heap-free in practice. All three run with zero heap allocations (alloc test).
- **D8 Specific error plus full list.** A failed row returns `RuleError::Preconditions(PreconditionReport)`. `report.primary` is the specific typed failure (`AssigneeRequired`, `DependencyUnresolved { target, until }`, `CapacityFull { running, cap }`, `RoundCapReached { stage }`, `DocNotApproved { doc }`, ...). `CapacityFull` names no repo: the repo is always `item.repo`, and a `RepoKey` would push the report past 32 B. `checked` and `failed` list every precondition of the row (R5.7). Non-row rules (actor, lock, shape, terminal) return their own variants.
- **D9 Idempotency via history.** Every event stores the command's `IdemKey` and a 64-bit FNV-1a fingerprint of the command. The fingerprint is written by an explicit field-by-field `Fingerprint` trait into the `Fnv` hasher (`pernix-rules/src/idem.rs`): a fixed `u8` tag per enum variant, little-endian integers, `u32` length plus bytes for text and slices, a tag byte for `Option`. It never uses `derive(Hash)` or `mem::discriminant`, so it depends only on command field values and is stable across rustc versions (foreman note at design approval). Replay detection is a backward scan over history for the key: O(events), 0 alloc, no extra table. Same key and same fingerprint returns the original `Applied` with no change. Same key and other fingerprint returns `IdempotencyConflict` (R19.2). The replay lookup runs before the terminal guard (AM11), so both outcomes also hold on a Done or Abandoned item. A new key on a terminal item is `ItemTerminal`.
- **D10 Board view with dense index.** `Board` exposes `u32` indices so the cycle check uses one `Vec<u32>` scratch of 2V (parent half + BFS queue half): one allocation, O(V+E) (NFR). The item under mutation is read from `&Item`, not from the board's stale copy.
- **D11 Round cap arithmetic.** `ROUND_CAP = 3`. Per stage: `rejections: u8`, `overrides: u8`. Recording a rejection (review `changes-requested`, or a QA run with a `code` FAIL) increments `rejections`. If `rejections >= ROUND_CAP + overrides` the stage is `held_since = Some(now)`. While held, T8/T10 fail with `RoundCapReached`. T7 and T9 also carry `Pre::RoundCap` and check the hold of the stage they enter (Code Review or QA), so a held stage cannot be re-entered. A hold survives T16/T17, so `Override { reason }` (H, FM) is accepted in any non-terminal status that has a held stage (the current stage's hold first, else Code Review, else QA, else `NothingHeld`). It increments that stage's `overrides` and clears its hold. It applies the held backward move (T8 or T10 to In Progress) only when the item is in that stage (R5.4, R5.5, D2 ruling).
- **D12 Next stage reaching Done.** Under partial skips, T9 or T12 may compute `Done` as next stage (PR skipped). Done then needs T15's preconditions (cleanup done, agent assignment ended `done`) and outcome `report`. T7 never targets Done: In Progress -> Done is T15 only (all three skipped). This reading of R6.3 is foreman decision DD3.

## Components and Interfaces

### pernix-model modules

| File | Holds |
|---|---|
| `id.rs` | `Id<K>`, kinds `ItemK, ThreadK, PostK, AttachmentK, NoteK, SubmissionK`; prefixes `it th po at nt rc`; `parse`, `Display`, `IdError` (R1.1, R1.2) |
| `text.rs` | `InlineStr<N>`, validators and limits (table below), `TextError` (R1.4-1.6, R15.1) |
| `time.rs` | `Millis(i64)` UTC ms (R1.3) |
| `actor.rs` | `Actor`, `AgentActor`, `ActorRef`, `Role`, `RoleSet` (R4) |
| `status.rs` | `Status`, `StatusSet`, `ItemType`, `Stage`, `Skips` (R3, R6) |
| `item.rs` | `Item`, `Assignee`, `Effort`, `Dependency`, `Until`, `Outcome` (R2, R7) |
| `docs.rs` | `DocKind`, `DocSet`, `DocGate`, `DocState`, `Approval`, `Via` (R8) |
| `review.rs`, `qa.rs`, `pr.rs` | stage sub-states (R9-R11) |
| `assignment.rs` | `AssignmentRecord`, `EndReason`, `Pause`, `WorktreeFate` (R12) |
| `thread.rs`, `attachment.rs`, `note.rs` | R14-R16 |
| `history.rs` | `History` (append-only), `Event`, `Op`, `IdemKey` (R17) |
| `command.rs` | `Command`, `CommandKind`, arg structs, `CreateItem` (R19) |
| `error.rs` | `RuleError`, `Pre`, `PreSet`, `PreFailure`, `PreconditionReport` (R19.5) |
| `flag.rs` | `FlagKind`, `FlagReason`, `Flag`, `FlagSet`, `Observations` (R13) |

### pernix-rules interface

```rust
pub trait Board {
    fn len(&self) -> u32;
    fn index(&self, id: ItemId) -> Option<u32>;
    fn summary(&self, ix: u32) -> Summary;           // Copy: id, ty, status, repo, counts_toward_cap
    fn deps(&self, ix: u32) -> &[Dependency];
    fn running(&self, repo: &RepoKey) -> u16;        // engine counts with counts_toward_cap()
}

pub struct Ctx<'a, B: Board> {
    pub now: Millis,
    pub entropy: &'a [u8],                           // 5 B per minted id, consumed in order
    pub board: &'a B,
    pub cap: u16,                                    // running cap, config, default 2 (D3 ruling)
}

pub fn create<B: Board>(cmd: CreateItem, key: IdemKey, actor: &Actor, ctx: &Ctx<'_, B>) -> Result<Item, RuleError>;
pub fn apply<B: Board>(item: &mut Item, cmd: Command, actor: &Actor, ctx: &Ctx<'_, B>) -> Result<Applied, RuleError>;
pub fn moves<B: Board>(item: &Item, actor: &Actor, board: &B, cap: u16) -> [MoveOption; 9];
pub fn flags<B: Board>(item: &Item, board: &B, obs: &Observations, cap: u16, now: Millis) -> FlagSet;
pub fn merge_ready<B: Board>(item: &Item, board: &B) -> Result<(), PreconditionReport>;
pub fn counts_toward_cap(item: &Item) -> bool;       // active, not report-only, not human-assigned (R5.8)
pub fn turn(thread: &Thread) -> Turn;                // Nobody | Human | Agents (R14.4)

pub struct Applied { pub first_seq: u32, pub count: u16, pub replayed: bool }
pub struct MoveOption { pub to: Status, pub verdict: MoveVerdict }
pub enum MoveVerdict { Unreachable, Allowed { needs: Inputs }, Rejected { error: RuleError, needs: Inputs } }
```

`Rejected.error` is the error `apply(Move)` would return with all caller inputs given: `Preconditions(report)` for a failed row, else the actor variant. `needs` gains `OVERRIDE` when the primary failure is `CapacityFull` or `RoundCapReached`.

`Inputs` is a bitset: `REASON`, `QUOTE`, `OVERRIDE`, `CONFIRM_DROP`, `SUPERSEDED_BY`, `PR_REF` (design 01, 09).

### pernix-rules modules

| File | Does |
|---|---|
| `lib.rs` | `create`, `apply` dispatch (terminal guard, idempotency, roles, check, commit) |
| `board.rs` | `Board`, `Ctx`, `Summary`, id minting from entropy |
| `roles.rs` | `RoleSet` for actor on item: H, SYS, FM, AG, AS (handle == assignee), RV (recorded current round), QA (recorded current case review or run) |
| `table.rs` | `TRANSITIONS`, `Pre` evaluation, `moves` |
| `transition.rs` | `Move`, `Start`, `Override` check/commit, effects (end assignment, outcome, open round, open PR) |
| `fields.rs` | edits and lock table (R2.3) |
| `deps.rs` | gate resolution, cycle BFS, `merge_ready` |
| `docs.rs`, `review.rs`, `qa.rs`, `pr.rs`, `assignment.rs`, `threads.rs`, `attachments.rs`, `notes.rs` | one handler pair per command |
| `idem.rs` | `Fnv`, `Fingerprint` impls for every command type, replay lookup |
| `flags.rs` | `flags`, severity order |

### Command actors

Rows T1-T18 carry actors in requirements R3. T18 amended 2026-12-15 (it_0487f805ef, human decision): FM abandons any non-terminal item with the human's quote (`--quote`), stored in the move's `Op::Status`; a blank quote is `TextError::TooShort`; without a quote FM abandons only an item it created that never got a human go. `moves()` then lists `quote` in `needs`. Non-move commands:

| Command | Actors | Notes |
|---|---|---|
| `EditTitle`, `EditDescription` | H, FM, AS | lock table R2.3 |
| `EditAgentModel`, `EditEffort`, `EditType` | H, FM | Draft, Planned |
| `AddDependency`, `RemoveDependency` | H, FM | R7 |
| `SetSkips` | H; FM only One-Off with all three (R6.2) | reason |
| `SetAutoApprove`, `SetAutoMerge` | H | R2.1, R2.4. On a One-Off: `SpecOnly { action }` for every actor, before the H-only rule |
| `GrantMerge`, `RevokeMerge` | H | R11.4. After the PR merged: `AlreadyMerged` |
| `AddAttachment` | any | R15 |
| `UploadDoc`, `SubmitDoc` | AS, FM, H | R8.2, R8.3. On a One-Off: `SpecOnly { action }` for every actor. Submit needs gate Draft, or ChangesRequested with a new version (`DocGateInvalid`) |
| `ApproveDoc` | H any doc; FM doc in Auto Approve (`via: AutoApprove`) or with quote (`via: Verbal`) | R8.5-8.8. On a One-Off: `SpecOnly { action }` for every actor. Needs gate PendingReview (`DocGateInvalid`). `Verbal` needs a quote (`QuoteRequired`). `AutoApprove` takes none (`QuoteNotAllowed`) |
| `AddNote`, `EditNote`, `DeleteNote` | any (edit/delete: author) | R16 |
| `RequestChanges` | Spec doc: approver of that doc; custom file: any | R8.9, R16.5 |
| `OpenThread`, `Reply`, `ReopenThread` | any (D9 ruling) | R14 |
| `ResolveThread` | H, thread author | R14.3 |
| `RecordBranch` | AS, FM | R12.7, T7 |
| `RecordPush` | AS, FM, RV, QA, QA case author | R12.7, T7. Amended 2026-12-05 (v0.0.4 e2e PF13, foreman ruling Q4): AS and FM at any stage; RV in Code Review, QA and the QA case author in QA (their own stage only) |
| `RecordDispatch` | AS, FM | Added 2026-12-05 (v0.0.4 e2e E5, ruling Q2 O1): Specifying to PR; ends the open record `superseded`, if any, and opens one for the new dispatch; status unchanged; `DuplicateDispatch` for a known dispatch. Amended 2026-12-15 (it_d9424794d6): from FM without AS the dispatched terminal becomes the assignee (`Op::Assignee` when it changes), a human assignee stays; from AS, with or without FM, the assignee stays. The terminal is stored with `foreman: false` |
| `RecordPr` | AS, FM, SYS | Added 2026-12-05 (v0.0.4 e2e E8): In Progress to PR with branch and head, no PR yet; sets `pr` (`PrOpened`); the move to PR then needs no `pr` input |
| `RecordReview` | AG not in implementer set | R9, R5.2 |
| `RecordQaCases` | AG not in implementer set (becomes case author) | R10.2 |
| `RecordCaseReview`, `RecordRun` | AG not in implementer set, not case author | R10.3, R10.4, R5.3 |
| `WaiveCase` | QA, FM, H | R10.7. Unknown run or case: `UnknownCase`. Passed case: `CasePassed` |
| `RecordCi`, `RecordConflict`, `RecordMerged` | SYS | R11.2, R11.6 |
| `RecordVerdict` | FM, H | R11.3 |
| `RecordCleanup` | SYS, FM | R11.7. Cleanup done is `table::cleanup_done` (PR flag, else every record has a fate): then `CleanupRecorded`. One fate per record without one (`FatesMismatch`); older fates stay (R12.5) |
| `EndAssignment` | FM, H, SYS | R12.3 |
| `Pause`, `Resume` | FM, H | R12.6 |
| `Override` | FM, H | round cap (R5.5). Capacity override rides on `Start` (R5.9) |
| `RecordRuling` | H; FM with quote | R17.4 |

H may also do everything FM may (R4.3). The R2.3 field lock table is checked before this actor table and wins: a locked field is `FieldLocked` whoever the actor. Per approved R2.3, title and description stay editable in every non-terminal status. Foreman decision DD1.

## Data Models

Sizes are on 64-bit and are asserted in unit tests (`size_of`) so growth is visible in review.

### Value types (model)

```rust
pub struct Id<K> { raw: [u8; 5], _k: PhantomData<fn() -> K> }   // 5 B, Copy
pub type ItemId = Id<ItemK>;  // "it_3f9a01c2d4"; ThreadId th_, PostId po_, AttachmentId at_, NoteId nt_, SubmissionId rc_

pub struct InlineStr<const N: usize> { len: u8, buf: [u8; N] }  // Copy, ASCII validated on construction
pub type Handle = InlineStr<48>;      // "term_" + [0-9a-f-]{1,43}
pub type AgentName = InlineStr<24>;   // [a-z0-9-]{1,24}
pub type ModelName = InlineStr<32>;   // [a-z0-9.-]{1,32}
pub type DispatchId = InlineStr<16>;  // "ctx_" + 12 hex
pub type TaskId = InlineStr<17>;      // "task_" + 12 hex
pub type RepoKey = InlineStr<64>;     // Orca repo id, [A-Za-z0-9._:/-]{1,64}
pub type ProjectKey = InlineStr<64>;
pub type IdemKey = InlineStr<36>;     // [A-Za-z0-9_-]{1,36} (UUID fits)

pub struct Millis(pub i64);                              // 8 B
pub struct GitSha { len: u8, raw: [u8; 32] }             // SHA-1 (20) or SHA-256 (32), 33 B Copy
pub struct ContentHash(pub [u8; 32]);                    // sha-256 from P3; Display 7 hex

pub enum Actor { Human, System, Agent(AgentActor) }
pub struct AgentActor { pub handle: Handle, pub agent: AgentName, pub model: ModelName, pub foreman: bool }
pub enum ActorRef { Human, System, Agent(u16) }          // 4 B, index into Item.actors
```

Text limits (`text.rs`): title 1-120 chars after trim (R1.4). Reason 1-2048 B (R1.6). Quote 1-8192 B. Markdown body (description, post, note) 0-65536 B, stored verbatim, UTF-8 by `Box<str>` type (R15.1). Branch 1-255 B, git ref rules subset. Worktree path 1-1024 B. QA case path: relative, `/` separators, no `..`, prefix `docs/test-cases/product/` or `docs/test-cases/feature/` (R10.2). File name 1-255 B, no `/` or `\`.

### Item

```rust
pub struct Item {
    pub id: ItemId,
    pub ty: ItemType,                      // OneOff | Spec, 1 B
    pub status: Status, pub status_since: Millis,
    pub title: Box<str>, pub description: Box<str>,
    pub project: ProjectKey, pub repo: RepoKey,
    pub agent: Option<AgentName>, pub model: Option<ModelName>, pub effort: Option<Effort>,
    pub assignee: Assignee,                // None | Human | Agent(u16)
    pub deps: Vec<Dependency>,             // { target: ItemId, until: Until, added_at: Millis }
    pub skips: Skips,                      // u8 bitset { code-review, qa, pr }
    pub auto_approve: DocSet,              // u8 bitset; Spec only
    pub auto_merge: bool,
    pub docs: Option<Box<[DocState; 3]>>,  // Spec only; boxed so One-Off pays 8 B
    pub branch: Option<Box<str>>, pub head: Option<GitSha>,
    pub review: ReviewState, pub qa: QaState, pub pr: Option<PrState>,
    pub assignments: Vec<AssignmentRecord>,
    pub attachments: Vec<Attachment>,
    pub threads: Vec<Thread>,
    pub notes: Vec<Note>, pub submissions: Vec<Submission>,
    pub actors: Vec<AgentActor>,           // D6 intern table, append-only
    pub created_by: ActorRef, pub human_go: bool,
    pub relates_to: Box<[ItemId]>,
    pub outcome: Option<Outcome>,          // Merged | Report | Dropped | Superseded(ItemId)
    pub history: History,
}
```

Lookup by id inside `Vec`s is linear. Per-item counts are tens. A `HashMap` costs a heap table per collection and non-deterministic iteration. Ids are appended in time order, so `Vec` order is history order.

`History` wraps a private `Vec<Event>` with `append(&mut self, at, actor, key, fingerprint, op)` (assigns `seq = last + 1` itself, so callers cannot break the sequence), `as_slice`, `reserve`, `from_persisted(Vec<Event>) -> Result<History, HistoryError>` (rejects gaps and non-1 start). No remove, truncate or `&mut` slice API exists, so append-only holds by type (R17.5).

```rust
pub struct Event {
    pub seq: u32, pub at: Millis, pub actor: ActorRef,
    pub key: IdemKey, pub fingerprint: u64,
    pub op: Op,                            // enum, one variant per command effect
}
// Op examples (each edit carries the value it overwrote, R17.1):
// Created { status, quote }, Status { from, to, reason: Option<Box<str>>, quote: Option<Box<str>> },
// Title { from: Box<str>, to: Box<str> }, Description { from, to }, AgentModel(Box<AgentModelChange>),
// Type { from, to, docs: Option<Box<[DocState; 3]>> },   // docs a change to One-Off drops (R2.2)
// AutoApprove { from, to }, AutoMerge { from, to },      // also emitted by EditType when it resets them
// DependencyAdded(Dependency), DependencyRemoved(Dependency),
// DocApproved { doc, approval: Box<Approval> }, DocReset { doc, previous: Box<Approval> }, Post { thread, post },
// ThreadResolved { thread, note: Option<Box<str>> }, NoteDeleted(Box<Note>),
// AssignmentStarted { index }, AssignmentEnded { index, reason },
// Paused { index, sha: Option<GitSha>, note: Option<Box<str>> }, Resumed { index },
// Waiver { run, case, previous: Option<Box<Waiver>> },   // previous = the waiver this one replaced
// Override { of: OverrideOf /* RoundCap(stage) | Capacity */, reason }, Ruling { quote },
// QaCases { attachment, paths: Box<[Box<str>]> },     // case file paths moved from RecordQaCases (R10.2)
// PrOpened { number, head }, PrCi { head, ci }, Merged(GitSha), Cleanup, ...
```

`EditType` that changes the type emits `Type`, then `AutoApprove` and `AutoMerge` when those flags reset to their create defaults. `Event` is 120 B (asserted <= 128 B). `Op` large payloads (texts, old docs, approvals, waivers) are `Box`ed and moved from the command or the item (D3).

### Sub-states

```rust
pub struct DocState { pub gate: DocGate,           // Missing | Draft | PendingReview | Approved | ChangesRequested
    pub current: Option<AttachmentId>, pub submitted_at: Option<Millis>,
    pub approval: Option<Approval>, pub changes_on: Option<AttachmentId> }
pub struct Approval { pub by: Approver, pub via: Via, pub quote: Option<Box<str>>, pub at: Millis, pub hash: ContentHash }
// Approver: Human | Foreman; Via: Ui | Cli | Verbal | AutoApprove

pub struct ReviewState { pub rounds: Vec<ReviewRound>, pub rejections: u8, pub overrides: u8, pub held_since: Option<Millis>,
    pub last_reviewed: Option<GitSha> }
pub struct ReviewRound { pub n: u16, pub from: Option<GitSha>, pub to: GitSha, pub report: Option<AttachmentId>,
    pub reviewer: Option<ActorRef>, pub verdict: Option<Verdict> }

pub struct QaState { pub phase: QaPhase,           // Cases | Execution
    pub case_author: Option<ActorRef>, pub cases: Option<AttachmentId>, pub case_review: Option<(ActorRef, Verdict)>,
    pub runs: Vec<RunReport>, pub rejections: u8, pub overrides: u8, pub held_since: Option<Millis> }
pub struct RunReport { pub attachment: AttachmentId, pub by: ActorRef, pub head: GitSha, pub at: Millis,
    pub cases: Box<[CaseResult]> }
pub struct CaseResult { pub case: Box<str>, pub outcome: CaseOutcome, pub waiver: Option<Waiver> }
// CaseOutcome: Pass | Fail(FailClass) | Blocked;  FailClass: Code | Case | Env
// Waiver { reason: Box<str>, follow_up: ItemId }

pub struct PrState { pub number: u32, pub head: GitSha, pub ci: Ci, pub ci_at: Millis, pub conflict: bool,
    pub verdict: PrVerdict, pub verdict_at: Option<Millis>, pub permission: Option<Millis>,
    pub merged: Option<GitSha>, pub cleanup_done: bool }
// Ci: Pending | Green | Red(RedCause);  RedCause: Own | Infra | Flake;  PrVerdict: Pending | Changes | Approved

pub struct AssignmentRecord { pub dispatch: DispatchId, pub task: TaskId, pub worktree: Box<str>,
    pub actor: u16, pub started: Millis, pub end: Option<AssignmentEnd>, pub last_pushed: Option<GitSha>,
    pub pause: Option<Pause>, pub worktree_fate: Option<WorktreeFate> }
// AssignmentEnd { at, reason: EndReason (Done | Dropped | Failed | Superseded), cause: Option<Box<str>> }
// Pause { at, sha: Option<GitSha>, note: Option<Box<str>> };  WorktreeFate: Removed | Kept(Box<str>)
```

### Threads, attachments, notes

```rust
pub struct Thread { pub id: ThreadId, pub opened_by: ActorRef, pub at: Millis,
    pub state: ThreadState, pub posts: Vec<Post> }       // Open | Resolved { by, at, note: Option<Box<str>> }
pub struct Post { pub id: PostId, pub author: ActorRef, pub at: Millis, pub body: Box<str>,
    pub needs_reply: bool, pub images: Box<[AttachmentId]>, pub cites: Box<[ItemId]> }

pub struct Attachment { pub id: AttachmentId, pub name: Box<str>, pub media: MediaType, pub size: u64,
    pub hash: ContentHash, pub lines: Option<u32>,      // Some for markdown (P3 counts)
    pub kind: AttachmentKind, pub origin: Origin, pub by: ActorRef, pub at: Millis }
// MediaType: Png | Jpeg | Gif | Webp | Markdown | Other(Box<str>)
// AttachmentKind: File | Image | SpecDoc(DocKind) | ReviewReport(u16) | QaCases | QaCaseReview | QaRun
// Origin: Item | Post { thread: ThreadId, post: PostId }

pub struct Note { pub id: NoteId, pub target: AttachmentId, pub number: u16, pub lines: LineRange,
    pub body: Box<str>, pub author: ActorRef, pub at: Millis, pub sent: Option<SubmissionId> }
pub struct LineRange { pub start: u32, pub end: u32 }   // 1-based inclusive, start <= end <= lines
pub struct Submission { pub id: SubmissionId, pub by: ActorRef, pub at: Millis, pub target: AttachmentId,
    pub notes: Box<[NoteId]> }
```

Image rules (R15.3): `Png | Jpeg | Gif | Webp`, size <= 10 MiB (10 485 760 B; design 07 "10 MB"). Other files <= 5 MiB (5 242 880 B). A note's version is its `target` attachment id: each upload is a new attachment, so sent notes stay on the old version by construction (R16.8).

### Flags

```rust
pub enum FlagKind { Tampered, Attention, WaitingHuman, WaitingForeman, Blocked, Paused }  // severity order (R13.8)
pub struct Flag { pub kind: FlagKind, pub reason: FlagReason, pub raised_at: Millis }   // Copy
pub struct FlagSet([Option<Flag>; 6]);                                                   // iter in severity order
pub struct Observations { pub liveness: Option<(Liveness, Millis)>, pub dispatch: Option<(DispatchHealth, Millis)>,
    pub last_heartbeat: Option<Millis>, pub seal: Option<(SealCheck, Millis)> }          // Copy
```

One flag per kind. When several reasons hold, the one with the oldest `raised_at` is kept (Needs-you shows the oldest reason, design 10). Raise times:

| Flag | Reason | raised_at |
|---|---|---|
| Blocked | `Dependency { target, until, abandoned }` | max(status_since, edge.added_at) |
| Blocked | `Capacity` | status_since (Planned) |
| WaitingHuman | `DocApproval(doc)` / `ThreadTurn(thread)` / `MergePermission` / `Proposal` / `AgentBlocked` | doc.submitted_at / last post at / max(ci_at, verdict_at) / created at / observation time |
| WaitingForeman | `DocApproval(doc)` / `PrVerdict` / `RoundCap(stage)` / `QaEnv` | doc.submitted_at / ci_at / held_since / run at |
| Attention | `DispatchFailed` / `DispatchLost` / `TerminalGone` / `NoHeartbeat` | observation time / start + 5 min |
| Paused | `Paused` | pause.at |
| Tampered | `SealMismatch` | observation time |

`flags()` reads `Observations` only. It never fetches (R13.6).

## Error Handling

```rust
pub enum RuleError {
    ItemTerminal,                                   // R18.1, every actor incl. SYS
    InvalidTransition { ty: ItemType, from: Status, to: Status },
    ActorNotAllowed { role: Role, action: Action },
    HumanOnly { action: Action },
    FieldLocked { field: Field, status: Status },
    Preconditions(PreconditionReport),              // D8: primary + checked/failed lists
    NotIndependent { role: IndependenceRole },      // Implementer | CaseAuthor
    DependencyCycle { path: Box<[ItemId]> },        // only heap-carrying variant
    DocHashMismatch { doc: DocKind }, DocOrder { doc: DocKind, needs: DocKind },
    ReportExists { round: u16 }, CasePathInvalid, FailUnclassified, WaiverInvalid,
    AssignmentOpen, ThreadResolved, NoteSent, NoNotes, LineRangeInvalid, NotMarkdown, NothingHeld,
    BodyTooLarge { limit: u32 }, ImageRejected { reason: ImageReject }, AttachmentTooLarge { limit: u32 },
    Text(TextError), Id(IdError),                   // shape failures (R1)
    UnknownItem(ItemId), UnknownThread(ThreadId), UnknownNote(NoteId), UnknownAttachment(AttachmentId),
    IdempotencyConflict, IdCollision, EntropyExhausted,
    // Added during implementation:
    DocNotApproved { doc: DocKind },                // QA cases on a Spec before the doc is approved (R8.12)
    WrongStage { action: Action, status: Status },  // stage-bound command outside its stage or state
    NoOpenAssignment { action: Action },
    StaleHead { head: GitSha },                     // CI result for a head other than the item's (R11.2)
    CleanupRecorded,                                // worktree fates already recorded (R12.5)
    FatesMismatch { expected: u32, got: u32 },      // one fate per record without one (R11.7)
    UnknownDependency(ItemId),                      // RemoveDependency with no such edge (R7.6)
    AlreadyPaused, NotPaused,                       // Pause / Resume
    AlreadyMerged { action: Action },               // GrantMerge / RevokeMerge after merge
    DocGateInvalid { doc: DocKind, gate: DocGate }, // Submit / Approve in a gate that forbids it (R8)
    QuoteRequired, QuoteNotAllowed,                 // Verbal needs a quote, AutoApprove takes none (R8.7)
    LineCountRequired,                              // markdown attachment without its line count (R15.3, R16)
    UnknownCase, CasePassed,                        // WaiveCase: no such run or case / case passed (R10.7)
    SpecOnly { action: Action },                    // UploadDoc, SubmitDoc, ApproveDoc, SetAutoApprove, SetAutoMerge on a One-Off (R2.1)
}
pub struct PreconditionReport { pub row: RowId, pub checked: PreSet, pub failed: PreSet, pub primary: PreFailure }
pub struct PreSet(u64);                             // bitset over Pre (35 variants)
```

`Pre` and `PreFailure` added during implementation:

| Pre | PreFailure | Where |
|---|---|---|
| `PrRef` | `PrRefMissing` | every move that enters PR (R11.1) |
| `CiGreen` | `CiNotGreen` | `merge_ready` (R11.5) |
| `NoConflict` | `Conflict` | `merge_ready` |
| `VerdictApproved` | `VerdictNotApproved` | `merge_ready` |
| `MergePermission` | `MergePermissionMissing` | `merge_ready` (Auto Merge or H grant) |
| `MergeEdges` | `DependencyUnresolved { target, until: Merge }` | `merge_ready` |

`merge_ready` reports against row T14. The five merge-readiness `Pre` are never evaluated inside a row. `RoundCap` is also on T9 (D11). `PreFailure::CapacityFull` is `{ running: u16, cap: u16 }` (D8).

Every variant is data, with no free-text-only content (R19.5). `Display` impls render one English line for CLI and logs. P6 owns wording.

### Error Scenarios
1. **Invalid move** (e.g. One-Off -> Specifying). **Handling:** `InvalidTransition`. **User impact:** drag rejected, card returns, rule shown (design 01).
2. **Row preconditions fail** (e.g. Start with unresolved `start` edge and full cap). **Handling:** `Preconditions` with primary `DependencyUnresolved` and both failures in `failed`. **User impact:** design 09 failed-precondition dialog lists each pass and fail.
3. **Retry of an accepted command.** **Handling:** same key and fingerprint return the original `Applied { replayed: true }` with no new events. **User impact:** no duplicate post (design 05).
4. **Engine bug: entropy too short or colliding id.** **Handling:** `EntropyExhausted` / `IdCollision`, nothing changed. The engine retries with fresh bytes.
5. **Bad shape from a caller** (malformed SHA, path with `..`). **Handling:** typed `Text`/`Id`/`CasePathInvalid`, never a panic. Clippy `-D warnings` plus no `unwrap`/`expect`/indexing in non-test code (`clippy::unwrap_used`, `expect_used`, `indexing_slicing` set to `deny` at crate level in both `lib.rs`).

## Testing Strategy

All tests are pure in-process. No process spawn, no file I/O, no env reads by test code, on all three CI OSes (R20.4). Test support lives in `crates/pernix-rules/tests/support/mod.rs`: `VecBoard` (implements `Board`), `fixture(ty, status)` building an item that satisfies every precondition for leaving `status`, actor constants (`H`, `FM`, `AS`, `RV`, `QA`, `AG`, `SYS`), fixed entropy.

### Unit Testing
- `pernix-model` in-file tests: id parse/display round-trip and rejects (prefix, length, case), `InlineStr` bounds, every text validator boundary, `size_of` assertions (below).
- `pernix-rules` in-file tests: `Fnv` known vectors, next-stage computation over all 8 skip sets, round-cap arithmetic.

Measured `size_of` on 64-bit at HEAD:

| Type | Size | Assertion |
|---|---|---|
| `Item` | 792 B | printed only |
| `Event` | 120 B | <= 128 |
| `Command` | 216 B | printed only |
| `RuleError` | 40 B | <= 40 (at cap) |
| `PreconditionReport` | 24 B | <= 32 |
| `MoveOption` | 56 B | none |
| `Flag` | 16 B | <= 32 |
| `Id<K>` / `ActorRef` | 5 B / <= 4 B | exact / bound |

### Table tests (R20.1, R20.2)
- `tests/transitions.rs`: loops `ty x from x to` (2 x 9 x 9) plus creation rows. A const `EXPECTED[ty][from][to]: Option<RowId>` matrix written by hand from requirements R3, independent of `TRANSITIONS`, so a table typo fails. Allowed pairs run for every role. They pass iff the role is in the row's actors (H inherits FM). Other pairs expect `InvalidTransition`.
- `tests/preconditions.rs`: one row per (T-row, precondition). It takes the passing fixture, breaks one fact and expects the named `PreFailure` with exactly that bit in `failed`.
- Scenario tables per area: `deps.rs`, `docs.rs`, `review.rs`, `qa.rs`, `pr.rs`, `assignment.rs`, `threads.rs`, `attachments.rs`, `notes.rs`, `fields.rs` (lock table), `flags.rs` (each flag reason and raise time, severity order).

### Property tests (R20.3), `tests/props.rs`
Strategy: random `ItemType`, random reachable status built by applying a random allowed path, random command from a bounded generator (all `CommandKind` variants, small text, ids from a pool of 8), random actor from the role pool.
- P1 rejected command: `item_after == item_before` (`Item: Clone + PartialEq`).
- P2 terminal: for Done or Abandoned, any command with a new key by any actor is `ItemTerminal` and the item is unchanged, history included (R18.1).
- P3 append-only: after any sequence, the old history is a prefix of the new one. `seq` goes up by 1 from 1 (R17.5).
- P4 cycle freedom: any sequence of `AddDependency` over a 12-item board leaves the graph acyclic (checked by an independent DFS in the test).
- P5 idempotent retry: applying the same `Command` twice equals applying it once (R19.2).
- P6 determinism: same inputs on two clones give equal outputs and states (R19.7).

Config: `ProptestConfig { cases: 256, failure_persistence: None, rng_seed: RngSeed::Fixed(0x5052_4e58), .. }`. Fixed seed keeps CI reproducible. No regression files are written (R20.4).

### Allocation tests (NFR Performance), `tests/alloc.rs`
Own test binary. `#![allow(unsafe_code)]` here only: a 20-line `CountingAlloc` wrapping `std::alloc::System` with a thread-local counter (`const` init, `try_with`). This is the only `unsafe` in P2 (requirements NFR Security). It asserts:
- Queries: `moves()`, `flags()`, `merge_ready()`, `counts_toward_cap()`, `turn()` = 0 allocations on a full fixture.
- Payload-free applies (`RecordCi`, `GrantMerge`, `Move` T8) with `history` capacity reserved = 0 allocations.
- Rejected command other than `DependencyCycle` = 0 allocations.
- Accepted `AddDependency` = at most 1 allocation (the cycle-check scratch, D10).
- Rejected `AddDependency` (`DependencyCycle`) = at most 2 allocations: the scratch and the exact-capacity boxed path.

### Integration / End-to-End Testing
None in P2. Crates have no I/O. P3 (store round-trip) and P5 (engine through API) exercise these types end to end.

## Dependencies (K18)

| Crate | Version | Kind | Features | Why | Rejected |
|---|---|---|---|---|---|
| `proptest` | `=1.12.0` (2026-10-10, MSRV 1.88 <= 1.100.0, MIT OR Apache-2.0) | dev of `pernix-rules` | `default-features = false`, `features = ["std"]` | shrinking property tests (R20.3). `std` needed for `ProptestConfig` / runner. `fork`, `timeout`, `bit-set` off: no subprocess, no tempfile. | `quickcheck` (weaker shrinking); hand-rolled xorshift loop (no shrinking, failing cases unreadable) |

Added to `[workspace.dependencies]` with a reason comment. `pernix-rules/Cargo.toml` takes `proptest = { workspace = true }` under `[dev-dependencies]`. `deny-pure.toml` has `exclude-dev = true`, so the pure gate is unaffected. Its transitive deps (`rand`, `rand_xorshift`, `getrandom`, `regex-syntax`, `num-traits`, `bitflags`, `unarray`) must pass root `deny.toml` licenses. The implementing task runs `cargo deny` and records the result. No normal dependency is added to either crate.

## Decisions

Open points raised during drafting, decided by foreman 2026-11-17 (msg_ef4ebcbc45a7). The sections above apply them.

- **DD1 Non-move command actors.** The "Command actors" table is accepted. It applies on top of the R2.3 lock table: locks are checked first and win.
- **DD2 proptest env reads.** proptest's own `PROPTEST_*` lookup at config build is accepted as compliant with R20.4. Test code reads no env, the seed is fixed, and CI sets no `PROPTEST_*`.
- **DD3 Partial skips reaching Done.** When PR is skipped, T9/T12 may move to Done with T15 preconditions (cleanup done, agent assignment ended `done`) and outcome `report` (D12).

### Amendments (2026-11-17, PR review)

PR #9 review finding 5: the shipped contract had drifted from this design, with the changes recorded only in `journal.md`. The sections above now match the code at HEAD of `avataraps/spec-model-rules`. No behaviour or requirement changes.

- **AM1 `MoveVerdict`.** `Rejected { error: RuleError, needs }` replaces `Rejected(RuleErrorKind, PreconditionReport)`. Heap-free in practice because `moves()` never yields `DependencyCycle` (D7).
- **AM2 `CapacityFull { running, cap }`.** Repo is `item.repo`, which keeps `PreconditionReport` <= 32 B (D8).
- **AM3 New `Pre` / `PreFailure`.** `PrRef` / `PrRefMissing` on every move into PR. Merge readiness `CiGreen`, `NoConflict`, `VerdictApproved`, `MergePermission`, `MergeEdges`. `PreSet` widened to `u64` (35 variants). `Pre::RoundCap` added to T9 (Error Handling).
- **AM4 New `RuleError` variants.** `DocNotApproved`, `WrongStage`, `NoOpenAssignment`, `StaleHead`, `CleanupRecorded`, `FatesMismatch`, `UnknownDependency`, `AlreadyPaused`, `NotPaused`, `AlreadyMerged`, `DocGateInvalid`, `QuoteRequired`, `QuoteNotAllowed` (Error Handling).
- **AM5 `Op` payloads.** `ThreadResolved { thread, note }`, `Paused { index, sha, note }`, `Waiver { .., previous }`, `Type { .., docs }`. `EditType` also emits `AutoApprove` / `AutoMerge` (Event).
- **AM6 Fingerprint.** Explicit field-by-field `Fingerprint` trait into `Fnv`, not `derive(Hash)`. The rustc-upgrade shortcut is removed (D9).
- **AM7 Round cap.** `Override` works in any status with a held stage and applies the backward move only in that stage. T7/T9 check the hold of the stage being entered (D11).
- **AM8 Sizes and allocations.** Measured `size_of` table. Allocation bounds: queries 0, payload-free applies 0, rejected command 0, accepted `AddDependency` <= 1, rejected cycle <= 2 (Testing Strategy).
- **AM9 Command actors.** `SetAutoApprove` / `SetAutoMerge` on a One-Off is `FieldLocked`. `ApproveDoc` needs PendingReview. `Verbal` needs a quote, `AutoApprove` takes none (Command actors).
- **AM10 Re-review.** New `RuleError` variants `LineCountRequired` (was `Text(Shape { field: FileName })`), `UnknownCase` and `CasePassed` (were `WaiverInvalid`), `SpecOnly { action }` for the five Spec-only commands on a One-Off (was `WrongStage` / `FieldLocked`, supersedes AM9's One-Off rule). `Op::QaCases { attachment, paths }` keeps the case file paths in history. Cleanup done has one definition, `table::cleanup_done`: `RecordCleanup` rejects with `CleanupRecorded` when it holds and otherwise takes one fate per record without one, so a PR re-entered after T13 can be cleaned up and reach Done via T14 (Error Handling, Event, Command actors).
- **AM11 Replay before the terminal guard.** `apply` runs the idempotency replay lookup before the terminal guard. The lookup only reads history, so terminal immutability holds. On a Done or Abandoned item: a retry with the key of an applied command and the same fingerprint returns the original `Applied { replayed: true }` with no change, so a lost response to T14, T15 or T18 still reports success. The same key with another fingerprint returns `IdempotencyConflict`. A new key is `ItemTerminal` for every actor incl. SYS (Apply flow, D9, P2, P5).

## Links

- Requirements: [requirements.md](./requirements.md) (approved 2026-11-17, R18 amendment).
- Related specs: [P1 platform-skeleton design](../2026-11-17-platform-skeleton/design.md) (crate graph D1-D4, lints, `deny-pure.toml`, planned deps table).
- Inputs: `.orca-spec-foreman/pernix/proposal.md` §1, §4 P2; `pernix/research/workflow-model.md` §1; `pernix/research/architecture.md` §3, §9, §11; `design/INDEX.md` notes pages 01, 03-10, 14.
