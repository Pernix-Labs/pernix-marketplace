---
status: approved
createdAt: 2026-12-06T09:44:23Z
updatedAt: 2026-12-06T09:46:03Z
approvedAt: 2026-12-06T09:45:18Z
---

# Design: Item types Spec, Task, Spike; test cases as a doc; daemon merges

**Spec ID:** 2026-12-06-p119-types-cases
**Requirements:** [requirements.md](./requirements.md)

## Overview

Four PRs. P1 (types), P3 (daemon merge) and P4 (templates, All tasks) start in parallel from `origin/main`. P2 (test cases) starts after P1.

```mermaid
graph LR
  main[origin/main] --> P1[P1 types]
  main --> P3[P3 daemon merge]
  main --> P4[P4 templates + All tasks]
  P1 --> P2[P2 test cases]
```

| PR | Branch | Cut from |
| --- | --- | --- |
| P1 | `avataraps/p119-p1-types` | `origin/main` |
| P2 | `avataraps/p119-p2-test-cases` | P1's branch; once P1 merges, merge `origin/main` in (never rebase a pushed branch) |
| P3 | `avataraps/p119-p3-daemon-merge` | `origin/main` |
| P4 | `avataraps/p119-p4-templates` | `origin/main` |

Every PR merges `origin/main` in before opening and again before its final evidence run. Never force-push.

### Reconciliations with requirements

- **RC1. R5.7 vs Q4.** R5.7 removes `QaPhase`, `RecordQaCases`, `RecordCaseReview` and the CLI commands. Q4 keeps legacy items on the old checks, read-only. Design: the two commands, their CLI verbs and every write path are removed. `QaState.phase`, `cases`, `case_author`, `case_review`, `case_reviews` stay as stored and wire fields so legacy items load and the old T12 checks can read them. Nothing new writes them. A legacy item leaves the legacy path when its test-cases doc is approved (P2 "Legacy QA").
- **RC2. R2.4 link check.** `Index::Entry` is capped at 112 B (`crates/pernix-store/src/index.rs:550`). The follow-up link is read from a side table on `Index`, not a new `Entry` field.

## Code reuse

- **Doc gates** (`crates/pernix-rules/src/docs.rs`): test cases reuse `UploadDoc`, `SubmitDoc`, `ApproveDoc`, `RequestChanges`, `may_approve`, `Approve::of`, hash-bound approval and `Op::DocUploaded|DocSubmitted|DocApproved|DocReset`. No new doc command.
- **Skips** (`status.rs:101-120`, `table.rs:336-351`): the Task QA declaration sets the QA skip bit, so `next_stage` and every stage row stay unchanged.
- **Transition table** (`table.rs:135-332`): type masks gain a Spike bit; T15 changes pres only. No new row.
- **Report attachments** (`review::attach`, `AttachmentKind`): the Spike report is one more `AttachmentKind`.
- **Create `relates_to`** (`command.rs:55`, `transition.rs:52`): the follow-up link. No new link field.
- **CI lane** (`crates/pernix-api/src/lib.rs:478-500`, `CiJob`/`CiDone`, `core.rs:283-300`, `:3084-3135`): the merge job runs on the same thread and port (`GitHub::round`), so there is no new process boundary, token path or fake.
- **`merged_key`** (`ci/mod.rs:16-28`): the merge record shares the poller's idempotency key, so a crash between merge and record is closed by the next poll.
- **`deps::merge_ready`** (`deps.rs:243-282`): the merge condition, extended, not copied.
- **Fake GitHub**: `crates/pernix-engine/src/ci/testing.rs` (fake port), `crates/pernix-store/src/bin/fake-gh.rs` (fake `gh`).
- **Guard** (`src/pernix/hooks/bin/no-hand-edits.sh`): its lexer already splits Bash stages and words. The push rule is one more `deny`.
- **Build script** (`scripts/build.mjs:181`): copies every non-`SKILL.src.md` file of a skill dir recursively, so `templates/` ships with no build change.
- **Render** (`crates/pernix-rules/src/render.rs`): `Ctx`, `standards()`, `phase_spec` are extended in place.

---

## P1: Item types (R1, R2, R4, R10)

### Components and interfaces

**Model** (`crates/pernix-model`)
- `ItemType { Spec, Task, Spike }`, wire `spec|task|spike`. `OneOff` is removed. Every match on `ItemType` (rules, engine, store, cli, api) is updated. The compiler finds them.
- `Item.needs_qa: Option<bool>`: Task only. `None` = undeclared. Always `None` on Spec and Spike.
- `Item.spike: Option<Box<SpikeState>>`: Spike only, boxed (8 B on the others).
  ```rust
  pub struct SpikeState { pub report: Option<AttachmentId>, pub accepted: Option<SpikeAccept> }
  pub struct SpikeAccept { pub by: ActorRef, pub at: Millis, pub no_follow_up: Option<Box<str>> }
  ```
- `AttachmentKind::SpikeReport`.
- `CommandKind::DeclareQa { needs: bool }`, `RecordSpikeReport { report: NewAttachment }`, `AcceptSpike { no_follow_up: Option<Box<str>> }`. `CreateItem.needs_qa: Option<bool>` (serde default, optional).
- `Op::QaDeclared { from: Option<bool>, to: bool }`, `Op::SpikeReport(AttachmentId)`, `Op::SpikeAccepted(Box<SpikeAccept>)`. Boxed so `Event` stays <= 128 B.
- `Action::{DeclareQa, RecordSpikeReport, AcceptSpike}`. `Pre::{QaDeclared, SpikeReport, SpikeAccepted, FollowUp}`, `PreFailure::{QaUndeclared, SpikeReportMissing, SpikeNotAccepted, FollowUpMissing}`. `FlagReason::SpikeReview`. `CmdTag` and `wire.rs` tables gain the three commands.

**Rules** (`crates/pernix-rules`)
- `table.rs`: masks `TASK = 1 << Task`, `SPEC`, `SPIKE`. T5 `TASK | SPIKE`. T7-T14 `SPEC | TASK`. T15 `SPIKE`, pres `[SpikeReport, SpikeAccepted, FollowUp, CleanupDone, AssignmentEndedDone]`. T5 pres gain `QaDeclared` (`None` = not applicable unless Task). T1-T3, T16-T18 apply to all three. `AllStagesSkipped` is unused by any row and is removed with its failure.
- `check_pre`: `QaDeclared` -> Task: `needs_qa.is_some()`. `SpikeReport` -> `spike.report.is_some()`. `SpikeAccepted` -> `accepted.is_some()`. `FollowUp` -> `accepted.no_follow_up.is_some() || board.related_to(item.id)`.
- `Board::related_to(&self, target: ItemId) -> bool`: default `false`. The engine `IndexBoard` and `SnapBoard` and the test `VecBoard` implement it.
- `fields.rs`:
  - `DeclareQa`: Task only, else `SpecOnly`-style refusal `TaskOnly { action }` (new `RuleError` variant). Actors H, FM. Locked once QA started (`started(item, Stage::Qa)`, `fields.rs:273`) -> `locked(item, Field::Skip(Qa))`. Refused if `!needs && skips` already skip Code Review and PR (R4.4). Commit: `needs_qa = Some(needs)`, skip bit Qa = `!needs`, push `Op::QaDeclared`, plus `Op::Skips` when the bit changed.
  - `SetSkips`: Spike -> refused `locked(item, Field::Skip(_))` (R1.6). Task: a change to the Qa bit -> new `RuleError::QaByDeclaration` (R4.4). A Task ending all-skipped -> `QaByDeclaration` too, message "use a Spike". The FM "report-only" exception (`fields.rs:82`) is removed. Report-only is a Spike now.
  - `EditType`: target defaults are `needs_qa = None` and `spike = None`. To Spike: `spike = Some(default)`, `skips = Skips::ALL`. From Spike: `skips = NONE`. Spec docs as today. Auto Approve: Task and Spike store own `DocSet::NONE` (today's One-Off rule, P2 widens Task).
- New `spike.rs`, same shape as `qa.rs`:
  - `RecordSpikeReport`: AS or FM, Spike in In Progress, `check_new(file, false)`. Commit: attach as `SpikeReport`, `report = Some(id)`, `accepted = None` (a new report voids acceptance), `Op::SpikeReport`.
  - `AcceptSpike`: FM or H (`ActorNotAllowed` otherwise), Spike in In Progress, report present, else `wrong(Action::AcceptSpike, item)` (`review.rs`), `no_follow_up` -> `check_reason`. Commit: `accepted = Some(..)`, `Op::SpikeAccepted`.
- `transition.rs` create: Spike stores `skips = Skips::ALL`, `spike = Some(default)`. Task stores `needs_qa = cmd.needs_qa`; with `needs_qa = Some(false)` the Qa skip bit is set. `needs_qa` on a non-Task create is refused `TaskOnly`. Start target: Task and Spike -> In Progress (`transition.rs:346-347`).
- `flags.rs`: Spike with report and no acceptance -> `WaitingForeman/SpikeReview`.
- `idem.rs`: new fingerprint tags 49 `DeclareQa`, 50 `RecordSpikeReport`, 51 `AcceptSpike`, and `CreateItem.needs_qa` appended to the create fingerprint.

**Store** (`crates/pernix-store`)
- `text.rs:208`: names `task`, `spike`, `spec`. `parse_item_type` also accepts `one-off` and returns `Task`. One mapping fn, used by `item_io` and the index loader:
  ```rust
  pub fn legacy_one_off(skips: Skips, status: Status) -> (ItemType, Option<bool>)
  // skips.is_all() -> (Spike, None); Draft|Planned -> (Task, None); else (Task, Some(!skips.contains(Qa)))
  ```
- `item_io.rs`: the reader records that the stored type token was `one-off`, then applies `legacy_one_off` after load (next to `legacy_auto_merge`, `:617`). Spike from legacy gets `spike = Some(default)`. Writers always write the new name. `needsQa` key: absent = undeclared. `spike` object `{report, accepted: {by, at, noFollowUp}}`, absent on non-Spike.
- History lines: `Op::Type` tokens `one-off` load as `task`. New ops get line forms in `lines.rs` beside `QaCases`.
- `index.rs`: `Entry.ty` via the same mapping. New `Index.related: Vec<(ItemId, ItemId)>` (target, source), sorted, rebuilt with the index and updated on item write. `Entry` size unchanged (RC2).
- `merge.rs` Field tables: `type` test fixtures `one-off` -> `task`. LWW on `needsQa` is a new `Field::NeedsQa`.

**Engine** (`crates/pernix-engine`)
- `prompt.rs`: arm `Spec` unchanged. Arm `Task` = today's non-report-only One-Off text with "Task" for "One-Off", plus one line when `needs_qa == Some(true)`: `Case author: start one in parallel with the worker; it writes test-cases.md (P2).` That line ships in P2, not P1. Arm `Spike` = today's report-only text with "(spike)" and the steps `pernix spike report {id} <file>`, then tell the foreman, then after acceptance `pernix item move {id} --to done` once cleanup is recorded. The prompt pin tests move with it.
- `board.rs`: `related_to` on `IndexBoard` (binary search on `Index.related`) and on `SnapBoard`.
- `migrate.rs:355`: legacy migrated One-Offs map through `legacy_one_off`.
- `core.rs:2186-2192`: `ItemView` gains `needsQa` and `spike`. `autoMergeSetting` is sent for Spec and Task, not Spike.

**CLI** (`crates/pernix-cli`)
- `--type spec|task|spike` (`cli.rs`). `--type one-off` exits 2 with "one-off is now task or spike".
- `pernix item create --qa yes|no`. `pernix item qa <id> yes|no` -> `DeclareQa`.
- `pernix spike report <id> <file>` (upload + `RecordSpikeReport`, same plan shape as `pernix review record`). `pernix spike accept <id> [--no-follow-up <reason>]`.
- `forms.rs` routes and `CmdTag`s for the three commands. Exit codes reuse the table (10 = refused).

**Web** (`web/src`)
- Generated `ItemType.ts`, `CommandKind.ts`, `Op.ts`, `ItemView.ts`, `Pre*.ts`, `FlagReason.ts`, `AttachmentKind.ts`, `Action.ts` change. New files: `SpikeState.ts`, `SpikeAccept.ts` (2 <= 8).
- `form/MainPanel.tsx:31` `TYPES = ["task", "spec", "spike"]`. `text/labels.ts` labels Task, Spike. `board/Card.tsx`, `board/filters.ts`, `item/Header.tsx`, `item/Details.tsx`, `ui/atoms.css` (type chip colour for `spike`).
- Task QA control: tri-state radio in `form/SidePanels.tsx` (create, edit) and `item/Details.tsx` (Undeclared, Needs QA, No QA) -> `create.needsQa` / `declare-qa`. Spike report and acceptance rows in `item/Details.tsx`, plus an Accept button for H (DQ2). It is shown only while the Spike has a report and no acceptance. It has an optional "No follow-up" reason field and sends `accept-spike` with `noFollowUp`, using the existing command-post helper the Details controls already use. Refusals are shown like other command errors. Lazy item-route chunk only: no new import in an entry-loaded module. The worker checks `web/scripts/check-size.mjs` and that the entry size is unchanged.
- Entry chunk: label and type-list changes touch entry modules (`board/Card.tsx`, `text/labels.ts`). The worker measures `web/scripts/check-size.mjs` before committing. Any entry growth -> ask the coordinator with numbers first (standards). The new QA control lives in `form/` and `item/Details.tsx`, both lazy.

**Manuals and docs**
- `src/pernix/skills/pernix-coordinator/SKILL.src.md`: description, Role, `## One-Off` -> `## Task`, Mail wake entry, Closeout subject `<spec|task>`. The "Report-only One-Off" line (`:206`) is deleted. Spike gets no coordinator.
- `src/pernix/agents/pernix-foreman.src.md`: routing table (One-Off row -> Task; new Spike row "research, report only"), Board state (`--qa yes|no` required on every Task before `pernix item start`, R4.7), Spike accept and follow-up recipe (`pernix spike accept`, `pernix item create --relates-to <spike>`), `item edit --type` lines.
- `src/pernix/skills/pernix/SKILL.src.md`: Items (`--type`, `--qa`), new Spike section.
- Generated `pernix/` via `node scripts/build.mjs`. `tests/unit/pernix-manuals.test.mjs`, `pernix-skill.test.mjs` pins updated, same rules.
- `docs/architecture/store.md` (type names, `needsQa`, `spike`, legacy mapping), `docs/architecture/assignee-start.md`, `docs/architecture/spec-engine.md` (prompt arms).

### Wire and storage

- `PROTOCOL` +1 (`pernix-api/src/lib.rs:49`, `:894`; `pernix-cli/src/conn.rs:12`). `crates/pernix-model/tests/ts.rs` removal table gains `one-off`.
- Item file: `type: task|spike`, `needsQa`, `spike`. Older daemons cannot read these (constraints: upgrade together). Loads accept every legacy form.

### Error handling

| Case | Result |
| --- | --- |
| Start a Task with `needs_qa` None | T5 precondition report, primary `QaUndeclared`, exit 10 |
| `DeclareQa` on Spec or Spike | `TaskOnly { DeclareQa }` |
| `DeclareQa` or Qa skip change after QA started | `FieldLocked` (existing `locked`) |
| Task skip set ending all-skipped, or a Qa bit change via `SetSkips` | `QaByDeclaration` |
| Skips on a Spike | `FieldLocked` |
| `AcceptSpike` by AS, RV, QA, AG | `ActorNotAllowed` |
| `AcceptSpike` with no report | `wrong(Action::AcceptSpike, item)` |
| Spike T15 with no follow-up and no `no_follow_up` | precondition `FollowUpMissing` |
| Stored `one-off` | loads as Task or Spike, never an error |
| CLI `--type one-off` | exit 2, message names `task` and `spike` |

### Unit tests

- `pernix-model`: wire round trip of new types and ops (`tests/wire_roundtrip.rs`). `ItemType` kebab names. `Event` size <= 128.
- `pernix-rules` (`tests/` with `VecBoard`): each new command x each actor role x each type. T5 refused undeclared, accepted declared. Declaration sets and clears the Qa skip bit. Locked after QA started. All-skipped Task refused. Spike T15: each missing pre fails alone; `no_follow_up` path; `related_to` path. New report voids acceptance. Create defaults per type. `EditType` Task <-> Spike <-> Spec defaults. Matrix of rows x types (`Row::applies`).
- `pernix-store`: `legacy_one_off` table (skips all, Draft, Planned, In Progress with and without Qa skip). Load of a `one-off` fixture writes `task`/`spike` on next write. `Index.related` rebuild and update. Field LWW `needsQa`.
- `pernix-engine`: prompt pins for Task (with and without QA) and Spike. `related_to` on both boards.
- `pernix-cli`: argv parse of `--type`, `--qa`, `spike report|accept`, `item qa`. `one-off` exit 2.
- Web (vitest): labels, type list, QA tri-state create body and edit command, Spike rows.

### Integration tests

- `crates/pernix-daemon/tests` (scratch data dir, fake-orca, fake-gh only): Task start refused undeclared, then declared, start, worker flow to code-review. Spike create -> start -> `spike report` -> `spike accept` -> follow-up created with `--relates-to` -> cleanup -> end -> Done. Spike with `--no-follow-up`. A data dir seeded with `one-off` items (one report-only, one in QA, one Planned) loads with the R1.9/R1.10 mapping.
- `tests/unit/pernix-manuals.test.mjs`, `pernix-skill.test.mjs`, `build.test.mjs` green after `node scripts/build.mjs`.

---

## P2: Test cases doc (R3, R5, R6, R7.1)

Branch from P1 (needs `Task`, `needs_qa`).

### Components and interfaces

**Model**
- `DocKind { Requirements, Design, TestCases, Tasks }`, wire `test-cases`. Gate order is not enum order: `before()` decides it. `DocKind::ALL` has four entries. `DocSet::ALL = 0b1111`. New `DocSet::LEGACY_ALL` (the three old docs) is used only by the legacy Auto Approve load rule.
- `Item.docs: Option<Box<[DocState; 4]>>`, indexed by `DocKind`. Spec and Task have `Some`, Spike `None`.
- `DocState.cases: Option<Box<[Box<str>]>>`: case ids of `current`, test-cases slot only (serde default, skip when None).
- `CommandKind::UploadDoc` gains `cases: Option<Box<[Box<str>]>>` (serde default). The engine fills it from the staged bytes. A client value is overwritten, as for `lines`. It is left out of the idem fingerprint: it is a function of `file.hash`.
- `CommandKind::RecordQaCases` and `RecordCaseReview`, their `Action`s, `CmdTag`s and `wire.rs` entries are removed. The `Op::QaCases`, `Op::QaCaseReview` variants stay (history loads, RC1). `QaPhase`/`QaState` fields stay (RC1).
- `RuleError::CasesInvalid { line: u32 }` (upload parse), `RuleError::CaseMismatch { case: Box<str> }` (run names an unknown id or misses one). `PreFailure::DocNotApproved { doc: TestCases }` reuses the existing failure.

**Case id grammar** (`crates/pernix-rules/src/cases.rs`, pure)
```rust
pub fn parse_case_ids(md: &str) -> Result<Vec<&str>, u32 /* 1-based line */>
```
- Case heading: a line matching `^### (TC[1-9][0-9]{0,2}) \S`. The id is `TC<n>`.
- Each case needs a line `Covers: R<n>.<n>` (list or ranges, `,` separated, e.g. `Covers: R1.1-R1.3, R2.4`) before the next `##`/`###` heading or EOF.
- Ids are unique. At least one case. Lines outside cases (shared preconditions) are free.
- Fenced code blocks are skipped (headings inside fences do not count).

**Rules**
- `docs.rs`:
  - `allowed(item, doc)`: Spec all four, except `TestCases` when `skips.contains(Qa)` (R3.4). Task `TestCases` only, and only when `needs_qa == Some(true)` (R3.5). Spike none. Otherwise `SpecOnly` (Spec doc on a Task) or new `RuleError::NoTestCases` (QA skipped or not needed).
  - `before(TestCases) = Some(Design)` on a Spec, `None` on a Task. `before(Tasks) = Some(Design)` unchanged.
  - `UploadDoc` of `TestCases`: `cases` must be `Some` and non-empty (the engine sets it). Commit stores `DocState.cases`.
- `table.rs` `DocsApproved` -> iterate `required_docs(item)`: Spec: Req, Design, Tasks, plus TestCases unless QA skipped or `legacy_qa(item)`. Task: TestCases when `needs_qa == Some(true)` and not `legacy_qa`. This one change gives R3.3 (T6), R3.5 (T7) and R5.2 (T9, T12, T14 already list `DocsApproved`).
- `CasesReviewedPass` stays a T12 pre. It is evaluated only when `legacy_qa(item)` (`None` otherwise), so new items are checked by `DocsApproved` instead (R5.5).
- `qa.rs`:
  - `legacy_qa(item) = item.qa.cases.is_some() && test_cases_gate(item) != Approved` (Q4).
  - `RecordRun`: legacy -> today's check (phase Execution, free names). New -> test-cases Approved, else `DocNotApproved { TestCases }`; result names == approved `DocState.cases` as a set, each once, else `CaseMismatch` naming the first unknown, duplicate or missing id (R5.3).
  - Commit, new path, `fail:case`: test-cases slot -> `gate = ChangesRequested`, `changes_on = current`, approval moved out with `Op::DocReset` (R5.4). `fail:code`, `fail:env` as today.
  - `WaiveCase` unchanged: reason + existing follow-up item (Q3). The case name is the id.
- `fields.rs` `SetAutoApprove`: Spec any subset of four. Task subset of `{TestCases}`, else new `RuleError::DocNotAllowed { doc }`. Spike `SpecOnly`. H only, as today. `Item::auto_approve_resolved`: Task -> own, else default On -> `{TestCases}`, Off -> none. `approve_follows_default` covers Task.
- `notes.rs` `RequestChanges` on a test-cases attachment: same as other docs (`may_approve`).
- `render.rs`: `Phase::TestCases` (`--phase test-cases`). Deliver: `{spec_dir}/test-cases.md. Input: approved requirements.md + design.md. Grammar: ### TC<n> <title>, Covers: R-ids, one case per user-visible flow, shared preconditions once, no restated AC text.` The template path line is P4's. P2 uses the existing `Templates:` line. Fixture `tests/fixtures/render/phase-test-cases.txt`.

**Store**
- `lines.rs:282-316`: `docs_dto` writes the slots the type allows (Spec 4, Task 1). `docs_model` accepts Spec 3 (legacy: TestCases `missing`) or 4, and Task 1 (`test-cases`). Any other shape is `Corruption::Name`. `DocDto.cases` optional list.
- `item_io.rs:654-660` legacy Auto Approve: compares to `DocSet::LEGACY_ALL` (R3.7, no widening).
- History line forms for `QaCases`/`QaCaseReview` kept.

**Engine**
- Upload staging (`core.rs` near `:2268`, where `lines` is set): for `UploadDoc { doc: TestCases }` run `parse_case_ids` on the staged UTF-8. `Err(line)` -> refuse `CasesInvalid { line }` before the rules run. `Ok(ids)` -> set `cases`.
- `prompt.rs` Task arm: the case-author line (P1 section) when `needs_qa == Some(true)`.

**CLI**
- Remove `qa cases`, `qa case-review` (`forms.rs:278-279`, `build.rs:1061`, `:1147`). `pernix doc upload|submit|approve` accept `test-cases`.
- R6: remove `Plan.cases_at_head` (`build.rs:153-155`, `:198`, `:1065`), `Run::cases_at_head` and its call (`run.rs:335-362`, `:372`), `svc.rs:855`. `check_qa_case_path` and `TextField::QaCasePath` are removed when no caller remains (`text.rs:247-260`, `lines.rs:1167`, `:2340` legacy load: keep as a plain string read).
- `pernix spec render --phase test-cases`.

**Web**
- Generated `DocKind.ts`, `DocState.ts`, `CommandKind.ts`, `RuleError.ts`, `Action.ts`, `CmdTag.ts`. No new files.
- `board/Card.tsx:25` `KINDS` and `form/SidePanels.tsx:45` `DOCS` gain `test-cases` (in gate order Requirements, Design, Test cases, Tasks). `docs/text.ts`, `docs/model.ts`, `docs/DocsTab.tsx`, `item/approvals.tsx`: label "Test cases". Task Auto Approve control shows the one entry.
- `reports/` QA views: case rows show ids. Case-review rendering stays for legacy history.
- Entry chunk: `board/Card.tsx` is on the entry. Measure, then ask the coordinator with numbers (standards).

**Manuals**
- Coordinator `## Spec phases`: phases `requirements`, `design`, `test-cases`, `dag`. `test-cases` and `dag` may run in parallel after design approval (both need only Design). `## Task`: case author started in parallel with the worker when QA is declared; C uploads and submits `test-cases`. `## Closeout` step 6: one QA agent runs approved cases (`pernix qa run`, `pernix qa waive`). `fail:case` -> new test-cases version via the case author, resubmit. Step 7 case-review branch deleted.
- `pernix` skill QA commands: `qa run`, `qa waive` only, `--case TC<n>=...`.
- Foreman manual: Auto Approve includes `test-cases`.
- `src/pernix/skills/pernix-coordinator/templates/test-cases.md` (R7.1 rules). P4 adds the other templates. Whichever merges second rebuilds `pernix/`.
- `docs/architecture/spec-engine.md`, `store.md`: four docs, legacy shapes, QA flow.

### Wire and storage

- `PROTOCOL` +1. `DocKind` value added, two commands removed. ts.rs removal table: `qa-cases`, `case-review` command tags.
- Spec item files write four doc entries, Task files one. Legacy 3-entry Specs load.

### Error handling

| Case | Result |
| --- | --- |
| Upload test-cases with bad grammar | `CasesInvalid { line }`, exit 10, CLI prints the line |
| Test-cases command on Spec with QA skipped, Task with no QA, Spike | `NoTestCases` / `SpecOnly` |
| Approve test-cases before Design (Spec) | `DocOrder { doc: TestCases, needs: Design }` |
| T6/T7/T9/T12/T14 with test cases unapproved | precondition `DocNotApproved { TestCases }` |
| Run before approval | `DocNotApproved { TestCases }` |
| Run with unknown, duplicate or missing id | `CaseMismatch { case }` |
| `SetAutoApprove` on Task with a non-test-cases doc | `DocNotAllowed { doc }` |
| Stored 2- or 5-entry docs | `Corruption::Name` (as today) |

### Unit tests

- `cases.rs`: valid file, missing `Covers`, duplicate id, `TC0`/`TC1000`, heading in fence, preconditions before first case, empty file. Property: ids returned in file order.
- Rules: `allowed` matrix (type x doc x QA). Gate order on Spec and Task. `required_docs` for T6, T7, T9, T12, T14 per type and QA. `legacy_qa` both ways. Run set-equality. `fail:case` resets the gate and moves the approval to history. Waiver unchanged (Q3). Auto Approve resolve and set on Task. Legacy `LEGACY_ALL` load does not widen.
- Store: 3-entry Spec loads with TestCases missing. 4-entry and 1-entry round trip. `cases` round trip.
- Render: `phase-test-cases.txt` fixture.
- CLI: `qa cases`/`case-review` unknown verb exit 2. No `git` spawn on any `qa` plan (assert on the plan's steps).
- Web: doc lists in gate order, labels, Task Auto Approve.

### Integration tests

- Daemon (fakes): Spec through requirements -> design -> test-cases + tasks in parallel -> approvals -> In Progress. Task with QA: test-cases upload with bad grammar refused, good one approved, T7 refused before approval, QA run with ids, `fail:case` -> resubmit -> rerun -> PR. Task without QA: test-cases upload refused, T9 goes to PR.
- Legacy: seeded item in QA with `qa.cases` and case review pass runs under old checks, then (second fixture) uploads a test-cases doc and switches to the new path once approved.

---

## P3: Daemon merge (R8, R9)

Branch from `origin/main`. P1 and P2 are not needed.

### Components and interfaces

**Model**
- `PrState` gains (serde default, skip when None):
  - `verdict_head: Option<GitSha>`: `item.head` when the verdict was recorded.
  - `merge_request: Option<MergeRequest>`, where `MergeRequest { by: ActorRef, at: Millis }`.
  - `merge_refused: Option<Box<MergeRefusal>>`, where `MergeRefusal { at: Millis, head: GitSha, message: Box<str> }`.
- `CommandKind::RequestMerge`, `CommandKind::RecordMergeRefused { head: GitSha, message: Box<str> }` (SYS only).
- `Op::MergeRequested`, `Op::MergeRefused(Box<MergeRefusal>)`.
- `Action::{RequestMerge, RecordMergeRefused}`. `Pre::{VerdictOnHead, MergeRequested}`, `PreFailure::{VerdictStale, MergeNotRequested}`. `FlagReason::MergeRefused`.

**Rules**
- `pr.rs`:
  - `RequestMerge`: AS or FM (Q7), else `ActorNotAllowed`. Needs a live PR, else today's `wrong(..)`. Already merged -> `AlreadyMerged`. Commit sets `merge_request`, clears `merge_refused`, `Op::MergeRequested`.
  - `RecordVerdict` commit sets `verdict_head = item.head`.
  - `RecordMergeRefused`: SYS. Message passes `check_reason` after trimming to 512 B and replacing control chars (done by the engine). Commit sets `merge_refused`.
  - Clearing: `RecordPush` (in `assignment.rs:193`), `RecordCi`, `RecordVerdict`, `GrantMerge`, `RevokeMerge`, `RequestMerge`, `RecordConflict` set `merge_refused = None`. These are the R8.7 inputs.
- `deps.rs::merge_ready` gains `VerdictOnHead` (`verdict_head == Some(pr.head) && Some(pr.head) == item.head`) and `MergeRequested`. CI green is already per recorded head (`RecordPush` resets CI to pending, `assignment.rs:197-202`). Existing callers (flags) read the extended report. `flags.rs`: `merge_refused` set -> `Attention/MergeRefused`. `WaitingHuman/MergePermission` is unchanged.
- `idem.rs`: tags 52 `RequestMerge`, 53 `RecordMergeRefused`.

**Engine: merge executor** (`crates/pernix-engine/src/ci/merge.rs`, pure map, plus `core.rs` glue)

```mermaid
sequenceDiagram
  participant A as Agent (AS/FM)
  participant C as Core
  participant L as CI lane thread
  participant G as GitHub port (gh)
  A->>C: pernix pr merge <id> (RequestMerge)
  Note over C: after every committed command on a PR item and after fold_ci:<br/>wanted = merge_ready ok && merge_refused None && not in flight
  C->>L: GhJob::Merge(MergeJob)
  L->>G: round 1: repository.pullRequest(number){id state headRefOid}
  L->>G: round 2: mergePullRequest(id, expectedHeadOid=head, SQUASH), no commitHeadline/commitBody (DQ1)
  L->>C: MergeDone
  alt merged
    C->>C: RecordMerged{sha} key=merged_key
  else refused / auth / gh missing / head moved
    C->>C: RecordMergeRefused{head, message}
  else offline / rate limited / token stall / cancelled
    C->>C: requeue at the CI lane's backoff for that login
  end
```

- `Core.merges: Vec<ItemId>` (wanted, FIFO) and `merge_flight: Option<ItemId>`. `Core::note_merge(id)` runs at the end of `command()` for items in Pr, and in `fold_ci`. It evaluates `pernix_rules::merge_ready(item, board)` plus `merge_refused.is_none()`.
- `Core::merge_job(now) -> Option<MergeJob>`: pops one wanted id. Login is the repo's bound login (the same source as `Target.login` for CI). Owner and repo come from `github_slug(remote)`. Missing login or non-GitHub remote -> `RecordMergeRefused` with a fixed message, no job (R8.8).
- `MergeJob { id, login, owner, repo, number, head, github }`. `run` does round 1 (`query_id`), checks `state == OPEN` and `headRefOid == head` (else outcome `HeadMoved`), then round 2 (`mutation`). Bodies carry only owner, repo, number, node id and head (as `ci/map.rs`).
- `merge::parse(body) -> Outcome { Merged(GitSha) | Refused(Box<str>) | HeadMoved | Bad }`. GraphQL `errors[].message` -> `Refused` (first message, sanitized). `data.mergePullRequest.pullRequest.mergeCommit.oid` -> `Merged`.
- `Core::fold_merge(done, now)`: `Merged` -> `RecordMerged` through `command` as System with `merged_key`. `Refused`, `HeadMoved` (message "head moved"), `Fail::Auth`, `Fail::GhMissing`, `Bad` -> `RecordMergeRefused`. `Offline`, `RateLimited`, `TokenStall`, `Cancelled` -> back on `merges` and retried when the CI lane's login state allows (`LoginState.wait_until`). No flag for these: they are transient, and the CI status already shows them.
- Lane (`crates/pernix-api/src/lib.rs:478-500`, `:760-830`): the channel carries `enum GhJob { Ci(CiJob), Merge(MergeJob) }` and the done side `enum GhDone`. Merge jobs go first when both are due. One job in flight per lane, as today. Panic handling is unchanged (`Merge` panics fold as `Bad` -> refusal).
- `RecordMerged` duplicates (poller and executor) collapse on `merged_key` (R8.6).

**CLI**
- `pernix pr merge <id>` -> `RequestMerge` (`forms.rs` beside `pr grant-merge`). Prints "merge requested; the daemon merges when ready" and the failing merge pres from the response, if any.

**Web**
- Generated `PrState.ts`, `CommandKind.ts`, `Op.ts`, `FlagReason.ts`, `Pre*.ts`, `Action.ts`. New `MergeRequest.ts`, `MergeRefusal.ts` (2 <= 8).
- PR panel (lazy item route): "Merge requested by <actor>" row, and the refusal message under the Attention flag text (`text/rules.ts` flag label). Grant merge button unchanged: granting now triggers the merge.

**Guard (R9.3, Q6)**: `src/pernix/hooks/bin/no-hand-edits.sh`
- New deny on a Bash stage whose words are `git [-C <dir>] push ...` with any refspec word equal to `pernix`, `refs/heads/pernix`, or ending `:pernix` / `:refs/heads/pernix`, or a `--all`/`--mirror` flag. Reason: `pushes to the pernix branch go through pernixd`. `+pernix` is covered via the strip of a leading `+`.
- Same seat-belt caveat as `.pernix/`. The daemon's own pushes (`pernix-store`) do not pass through the hook.

**Docs (R9.1, R9.2)**: `docs/architecture/store.md` new section "Protecting the pernix branch":
- Ruleset JSON: `target: branch`, `enforcement: active`, `conditions.ref_name.include: ["refs/heads/pernix"]`, `rules: [{type: deletion}, {type: non_fast_forward}]`, and no bypass actors. Then `gh api repos/<owner>/<repo>/rulesets --method POST --input ruleset.json` for a human to run (example only).
- The local guard description.

**Manuals**
- Foreman `## PR verdict` (`pernix-foreman.src.md:213-226`): delete the `gh pr merge` bullet. Record the verdict. With approved, the foreman tells C (or runs `pernix pr merge <id>` itself when C is gone). Auto Merge off -> the human grants and the daemon merges. Add "Never run `gh pr merge`." to `## Never`.
- Coordinator `## Closeout` 9-10: verdict approved -> `pernix pr merge <id>`, end turn, the merge arrives as a `pr` line. An `attention` line with `merge-refused` -> read the message, then rework or ask the foreman. `## Never`: "Never run `gh pr merge`."
- `pernix` skill PR commands: `pernix pr merge <id>`.
- `tests/unit/pernix-manuals.test.mjs`: a check that no manual contains `gh pr merge` except in a "Never" line. Guard tests in `tests/unit/pernix-guard.test.mjs` and `pernix-guard-adapters.test.mjs`.
- `docs/architecture/` (ci-recorder doc if present, `store.md`): merge executor.

### Wire and storage

- `PROTOCOL` +1. `PrState` gains three optional keys, absent when unset. An older daemon on another clone may not read an item that has them: upgrade together (constraint).

### Error handling

| Case | Result |
| --- | --- |
| `pr merge` by RV, QA, AG | `ActorNotAllowed`. H holds FM (R4.3), so H may |
| `pr merge` not in PR / merged | wrong-state / `AlreadyMerged` |
| Push after verdict | The push resets the verdict to pending (amended 2026-12-08, v0.0.11 e2e R7-2): `VerdictOnHead` fails, no merge, `WaitingForeman/PrVerdict` once CI is green on the new head. The foreman judges the new head, or moves the item to In Progress (T13) when the push changes more than a main merge and its conflict fixes |
| GitHub refuses (protection, conflict, checks) | `Attention/MergeRefused` with GitHub's message, no retry until an input changes |
| No bound login, non-GitHub remote, `gh` missing, token read fails | same Attention, fixed message |
| Head moved at GitHub | refusal "head moved". The next push or CI record clears it |
| Offline, rate limit, token stall | silent requeue with the lane backoff |
| Daemon stops mid-merge | `Cancelled` -> requeue. If GitHub had merged, the poller records it with `merged_key` |
| Lane gone | merges stop with CI (`ci_off`), Attention not raised (CI status shows off) |

### Unit tests

- Rules: `RequestMerge` actor matrix and states. `verdict_head` set. Every clearing command clears `merge_refused`. `merge_ready` with stale verdict, missing request, each pre alone. Flags for `MergeRefused`.
- `ci/merge.rs`: query and mutation bodies (only allowed fields), parse of success, GraphQL error, null data, garbage, head mismatch, closed PR.
- Core (engine tests with `ci/testing.rs` fake port, no threads): request -> job, with outcome `Merged` -> one `RecordMerged`. With Auto Merge off -> no job until `GrantMerge`, then a job (R8.5). `Refused` -> flag, no second job until `RecordCi`/push/verdict/grant/request. Transient fails requeue. Poller and executor merging the same sha -> one history `Merged` line.
- Guard: allow `git push origin main`, `git push origin feat:main`. Deny `git push origin pernix`, `HEAD:pernix`, `+pernix`, `refs/heads/pernix`, `--all`, `--mirror`, `git -C d push origin pernix`, and chained stages.

### Integration tests

- Daemon with `fake-gh` (scratch HOME, scratch data dir, `fake-gh` answering the two GraphQL rounds from a script file): item in PR, green CI, verdict, request, Auto Merge on -> merged recorded. Auto Merge off -> grant -> merged. Fake answer `errors` -> Attention, no repeat call (fake-gh call log). New push clears it.
- No test runs the real `gh`.

---

## P4: Templates and All tasks (R7.2-R7.7, Q5)

Branch from `origin/main`.

### Components and interfaces

**Templates** in `src/pernix/skills/pernix-coordinator/templates/`: `requirements.md`, `design.md`, `tasks.md`, plus `test-cases.md` (P2 adds it if it merges first, else P4 adds it from the R7.1 rules and P2 keeps it).
- `requirements.md`: frontmatter (`status`, `createdAt`, `updatedAt`, `approvedAt`), Introduction, Facts (`file:line`), Goals, Non-goals, Requirements (EARS, `R<n>.<m>`, no user story), Constraints (one list, no "none" lines), Open questions (options; a ruled question collapses to one line), Changelog.
- `design.md`: Overview, Code reuse, Components and interfaces, Data and wire changes, Error handling, Unit tests, Integration tests, Open questions, Changelog. No task outline. "End-to-end tests" only when the item has no QA.
- `tasks.md`: frontmatter, `## All tasks` (spec-wide gate and environment rules), then the DAG grammar. A `Gate:` body line only where it differs.
- Fold-history rule text (R7.2) in each template header comment.
- This repo's `docs/specs/_templates/` is left as is: other tools own it (NG6).

**Render** (`crates/pernix-rules/src/render.rs`)
- `phase_spec(.., templates: Option<&str>, ..)`: `Templates: {templates}` when given, else today's `docs/specs/_templates/` line (back-compatible output, existing fixtures unchanged).
- `Ctx.all_tasks: Option<&'a str>`. `impl_spec`, `verify_spec`, `rework_spec` write `ALL TASKS (spec-wide, binding):\n{text}` after the task block and before `standards()` (R7.5). Blank or absent -> nothing.

**Tasks parser** (`crates/pernix-rules/src/tasks.rs`)
- `Parsed.all_tasks: Option<&'a str>`: the body between a line `## All tasks` and the next `## ` heading or first task line, trimmed. Allowed only before the first task. A second section or one after a task is `Issue` "All tasks section must come once, before the first task". `validate` passes it through. `plan_check` unchanged.

**CLI / engine**
- `pernix spec render --templates <dir>` (optional). The `--phase` paths pass it to `phase_spec`.
- Every `Ctx` builder (`crates/pernix-cli/src/spec.rs`, engine DAG materialize/rework paths that render task specs) sets `all_tasks` from the parsed approved `tasks.md`.

**Manuals**
- Coordinator `## Spec phases`: `pernix spec render --phase <phase> --spec-dir <dir> --templates <skill dir>/templates --goal ...`. `<skill dir>` is defined as in `## Resume`.
- Generated `pernix/` rebuilt. Manual tests: the `--templates` flag is present in the render line.

### Wire and storage

None. No `PROTOCOL` bump.

### Error handling

| Case | Result |
| --- | --- |
| `## All tasks` twice or after a task | validate issue, exit 30 |
| `--templates` dir missing | render prints the path as given. The architect reports it missing (no filesystem check in a pure render) |
| Empty All tasks section | nothing folded |

### Unit tests

- Parser: section before tasks, none, twice, after a task, with nested `###`, trailing blank lines.
- Render: fixtures `impl-all-tasks.txt`, `verify-all-tasks.txt`, `rework-all-tasks.txt`, `phase-requirements-templates.txt`. Existing fixtures byte-identical.
- Templates: a node unit test asserts each template has the required headings and none of the dropped ones (user story, Alignment with Product Vision, Modular Design Principles, Task outline).

### Integration tests

- `pernix spec validate` on a tasks.md with All tasks (CLI test, scratch dir). `pernix spec render --phase design --templates <tmp>` output.
- Build: `node scripts/build.mjs` emits `templates/` for every harness (`tests/unit/build.test.mjs`, golden).

---

## Parallel-PR conflicts

| Shared file | PRs | Resolution |
| --- | --- | --- |
| `PROTOCOL` (`pernix-api/src/lib.rs:49`, `:894`, `pernix-cli/src/conn.rs:12`) | P1, P2, P3 | Each PR bumps main's value +1. The later PR merges `origin/main`, takes main's value, and bumps +1 again. ts.rs removal tables are appended, not reordered |
| `web/src/api/*.ts` | P1, P2, P3 | Never hand-merge. After merging main, run `cargo xtask gen-ts` and commit the result. `no_drift` test proves it |
| `idem.rs` tags | P1 (49-51), P3 (52-53) | Tags fixed here, disjoint. P2 adds none |
| `Action`, `Pre`, `PreFailure`, `FlagReason`, `CmdTag`, `RuleError` enums | P1, P2, P3 | Append-only. On conflict keep both blocks, main's first |
| `pernix-coordinator/SKILL.src.md` | P1 (renames, `## Task`), P2 (phases, Closeout 6-7), P3 (Closeout 9-10, Never), P4 (render line) | Each PR edits only its sections. P1 renames whole-file. Later PRs re-apply the One-Off -> Task rename to their own lines on merge. Then `node scripts/build.mjs` regenerates `pernix/`, and manual tests run |
| `pernix-foreman.src.md` | P1 (routing, Board state), P2 (Auto Approve), P3 (PR verdict, Never) | Disjoint sections. Same rebuild |
| `pernix/SKILL.src.md` | P1 (Items, Spike), P2 (QA), P3 (PR) | Disjoint sections |
| Generated `pernix/**` | all | Never hand-merge. Rebuild |
| `tests/unit/pernix-manuals.test.mjs` | all | Append-only checks |
| `render.rs`, `tests/fixtures/render/` | P2 (`Phase::TestCases`), P4 (`templates`, `all_tasks`) | P2 merges main after P4: the `phase_spec` signature takes P4's `templates` arg. P2's fixture is regenerated with it |
| `templates/test-cases.md` | P2, P4 | The first to merge adds it. The second keeps main's copy |
| `item.rs`, `lines.rs`, `item_io.rs` | P1, P2 (P3: `pr.rs` only) | P2 is built on P1. No parallel conflict |
| `web/scripts/check-size.mjs` caps | P1, P2, P3 | Any cap change needs the coordinator's prior OK. The later PR re-measures after merging main |
| `docs/architecture/store.md` | P1, P2, P3 | Disjoint sections |
| Round-2 e2e PR series | any | Merge `origin/main` in. Never touch their branches |

## Constraints

As requirements.md Constraints. Per PR evidence: green Build pipeline (10 jobs) on the PR head. All integration tests use scratch HOME and data dirs, `fake-orca`, `fake-gh` and the fake GitHub port. No test calls the real `orca`, `claude`, `agy`, `opencode`, `gh` or the running `pernixd`.

## Rulings

Human via foreman, 2026-12-06.

1. **DQ1. O1:** omit `commitHeadline`/`commitBody`, so GitHub's default squash message is used, the same as `gh pr merge --squash`.
2. **DQ2. O2:** a Spike Accept button in the lazy item route, because the human works in the web UI. CLI `pernix spike accept` stays.

## Changelog

- 2026-12-06: first draft.
- 2026-12-06: DQ1, DQ2 ruled. P1 Web gains the Spike Accept button (lazy chunk only).
