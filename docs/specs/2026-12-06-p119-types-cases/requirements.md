---
status: approved
createdAt: 2026-12-06T09:29:27Z
updatedAt: 2026-12-06T09:38:31Z
approvedAt: 2026-12-06T09:38:04Z
---

# Requirements: Item types Spec, Task, Spike; test cases as a doc; daemon merges

**Spec ID:** 2026-12-06-p119-types-cases
**Author:** architect worker, task_a197f0ab124b

## Introduction

Human-agreed design, dashboard thread th_eaa4b3d6a4 (2026-12-06), relayed by the coordinator as D1-D7. Three item types (Spec, Task, Spike) replace Spec and One-Off. Test cases become a gated item doc on the pernix branch, written before code. The daemon, not an agent, merges PRs. Spec doc templates shrink (R1-R5 of D7).

This doc follows D7 already: no user-story lines, no "Alignment with Product Vision", one constraints list.

### Human rulings (verbatim)

- **HR1 (D2):** "I'm ok with having the test cases only in the pernix branch at this phase"
- **HR2 (D3):** "On the Task item, the foreman or human declare if the item needs QA or not. It cannot be skipped, there is no default."
- **HR3 (D5):** "The agent must explicitly give its PR merge request through the pernix cli. If auto-merge is on the daemon merges it immediately. [If it is off], it is merged immediately after my approval."

D1, D4, D6, D7 come from the same thread as coordinator summaries; the human approved D7 R1-R5.

### Facts

Code read at `b545f213`.

- **F1. Types.** `ItemType { OneOff, Spec }`, `#[repr(u8)]`, kebab wire `one-off`/`spec` (`crates/pernix-model/src/status.rs:79-82`). Store names `crates/pernix-store/src/text.rs:208-211`. Table type mask `ONE_OFF = 1`, `SPEC = 2`, `Row::applies` = `1 << ty` (`crates/pernix-rules/src/table.rs:47-49`, `:66-68`). 144 files mention One-Off (`grep -rl "one-off\|One-Off\|OneOff" crates web/src src docs/architecture`).
- **F2. Start rows.** T4 Planned -> Specifying Spec only; T5 Planned -> In Progress One-Off only (`table.rs:163-193`). Create sets status by type (`crates/pernix-rules/src/transition.rs:346-347`).
- **F3. Report-only.** `Skips::ALL` (`status.rs:101-120`); T15 In Progress -> Done needs `AllStagesSkipped`, `CleanupDone`, `AssignmentEndedDone` (`table.rs:296-304`). FM may set skips only to ALL on a One-Off (`crates/pernix-rules/src/fields.rs:73-88`). Report-only One-Off gets the direct assignee prompt "Do the work the description asks" (`crates/pernix-engine/src/prompt.rs:43-50`); other One-Offs the coordinator prompt (`prompt.rs:32-42`).
- **F4. Docs.** `DocKind { Requirements, Design, Tasks }`, `DocSet` `u8` bitset, `ALL = 0b111` (`crates/pernix-model/src/docs.rs:14-45`). `Item.docs: Option<Box<[DocState; 3]>>`, Spec only (`crates/pernix-model/src/item.rs:42-43`). Doc commands refuse non-Spec `SpecOnly` (`crates/pernix-rules/src/docs.rs:29-36`). Gate order `before()`: Design needs Requirements, Tasks needs Design (`docs.rs:240-247`). Store requires exactly three doc entries in `DocKind` order, else `Corruption::Name` (`crates/pernix-store/src/lines.rs:282-316`). Docs are attachments (`AttachmentKind::SpecDoc(DocKind)`, `crates/pernix-model/src/attachment.rs:55-63`) stored on the pernix branch with versions and approval history (`Op::DocUploaded`, `DocReset`, `DocApproved`, `docs.rs:102-169`).
- **F5. Auto Approve.** `auto_approve_resolved` returns `DocSet::NONE` for a One-Off (`item.rs:77-85`); `SetAutoApprove` is `spec_only` (`fields.rs:89-104`, `:131-137`). `EditType` to One-Off stores own `DocSet::NONE` (`fields.rs:174-191`). Legacy all-three rule Spec only (`crates/pernix-store/src/item_io.rs:654-660`).
- **F6. QA today.** `QaPhase { Cases, Execution }` (`crates/pernix-model/src/qa.rs:14-18`). `RecordQaCases` (case author, paths under `docs/test-cases/{product,feature}/`, Spec needs Design approved, `crates/pernix-rules/src/qa.rs:35-58`, path rule `crates/pernix-model/src/text.rs:247-260`); `RecordCaseReview` moves `Cases -> Execution` on pass (`qa.rs:59-73`, `:185-200`); `RecordRun` only in `Execution` (`qa.rs:74-85`); a `fail:case` run returns to `Cases` (`qa.rs:221-229`). Waiver needs reason and an existing follow-up item (`qa.rs:155-165`, `Waiver` `qa.rs:77-84`). T12 QA -> next needs `CasesReviewedPass`, `RunOnHead`, `CasesPassOrWaived` (`table.rs:259-272`, `:575-590`). Case names are free strings (`CaseResult.case`, `qa.rs:52-56`).
- **F7. PF10 (D4).** `qa cases --path` checks each path with `git cat-file -e <head>:<path>` before sending (`crates/pernix-cli/src/run.rs:335-362`, called `:372`; plan field `crates/pernix-cli/src/build.rs:153-155`, set `:1065`; `crates/pernix-cli/src/svc.rs:855`).
- **F8. Merge today.** The foreman runs `gh pr merge <n> --squash` (`src/pernix/agents/pernix-foreman.src.md:218`). The daemon only records merges it observes: CI poller GraphQL `pullRequest{state headRefOid mergeCommit{oid}}` (`crates/pernix-engine/src/ci/map.rs:29`), `RecordMerged` by SYS (`crates/pernix-rules/src/pr.rs:28`, `crates/pernix-engine/src/core.rs:3120`). `merge_ready` (CI green, no conflict, verdict approved, merge permission, merge edges) exists but drives only flags (`crates/pernix-rules/src/deps.rs:243-282`, `crates/pernix-rules/src/flags.rs:98`). `PrState.verdict` has no head (`crates/pernix-model/src/pr.rs:11-29`); `RecordPush` resets CI but not the verdict (`crates/pernix-rules/src/assignment.rs:193-207`). GitHub boundary: `GitHub::round(login, body)` = `gh auth token --user <login>` then one GraphQL body (`crates/pernix-engine/src/ci/port.rs:7-10`, `crates/pernix-store/src/gh.rs:152-158`). Logins: union of repo logins and `<data>/logins` (`crates/pernix-engine/src/logins.rs:8-14`). `GrantMerge`/`RevokeMerge` H only (`pr.rs:30-31`). `FlagKind::Attention` exists (`crates/pernix-model/src/flag.rs:16-23`).
- **F9. Guard.** `no-hand-edits` pre-tool hook denies edits and Bash writes under `.pernix/` (`src/pernix/hooks/bin/no-hand-edits.sh:2`, `src/pernix/hooks/hooks.src.yaml`). It has no rule for `git push` to `pernix`.
- **F10. Briefs and templates.** Architect phase brief names `Templates: docs/specs/_templates/` (`crates/pernix-rules/src/render.rs:182`); phases `requirements|design|dag|closeout` (`render.rs:27-32`). Pernix ships no template; this repo's `docs/specs/_templates/` holds `requirements.md` (user story per requirement, "Alignment with Product Vision", five fixed NFR subsections) and `design.md` (modular principles boilerplate, Data Models, End-to-End Testing). Worker briefs `impl_spec`, `verify_spec`, `rework_spec` (`render.rs:91`, `:109`, `:148`) fold only the task block and repo standards (`.claude/orca-spec/standards.md`, `render.rs:63-68`, `crates/pernix-cli/src/spec.rs:1120-1125`). tasks.md fields `Deps, Files, Agent, Verify, Isolation` (`crates/pernix-rules/src/tasks.rs:21`).
- **F11. Manuals.** Coordinator `## One-Off` and `## Closeout` steps 3-10, QA in two tasks with `pernix qa cases`/`case-review` (`src/pernix/skills/pernix-coordinator/SKILL.src.md:109-114`, `:186-206`); `pernix` skill QA commands (`src/pernix/skills/pernix/SKILL.src.md:73-77`); foreman `## PR verdict` (`pernix-foreman.src.md:213-226`) and routing table One-Off row (`:112`).
- **F12. Wire.** `PROTOCOL = 5` (`crates/pernix-api/src/lib.rs:49`, `crates/pernix-cli/src/conn.rs:12`). Generated TS under `web/src/api/` (`ItemType.ts`, `DocKind.ts`, `QaPhase.ts`, ...).

## Goals

- **G1.** Three item types, each with one fixed flow: Spec, Task, Spike. No One-Off remains in code, wire, CLI, web or manuals.
- **G2.** Test cases are a gated item doc on the pernix branch, approved before QA, and QA records results against them.
- **G3.** Every Task declares QA yes or no before it starts.
- **G4.** No agent merges a PR. The daemon merges on an agent's merge request when every merge condition holds.
- **G5.** Spec docs are shorter: templates and worker briefs follow D7 R1-R5.
- **G6.** A written recommendation protects the `pernix` branch.

## Non-goals

- **NG1.** Test cases on the code branch. HR1.
- **NG2.** New stages or statuses. Spike reuses In Progress -> Done.
- **NG3.** Changing review round caps, CI recording, conflict detection or merge edges.
- **NG4.** Applying the GitHub ruleset to any repo. D6 asks for a written recommendation only.
- **NG5.** Round-2 e2e fixes (parallel PR series). Merge `origin/main` in, never touch their branches.
- **NG6.** Rewriting existing specs to the new templates.

## Requirements

### Requirement 1: Item types

1. The model SHALL have exactly three item types: `spec`, `task`, `spike`.
2. WHEN a Spec runs THEN its flow SHALL be today's: requirements, design, test cases (R3), tasks, implementation, Code Review, QA, PR.
3. WHEN a Task runs THEN its flow SHALL be today's non-report-only One-Off flow (coordinator, worker, Code Review, QA when declared, PR; no requirements, design or tasks doc), plus the test-cases doc when QA is declared (R4).
4. WHEN a Spike runs THEN it SHALL go Planned -> In Progress -> Done with no branch, PR, Code Review or QA, and no coordinator: its start prompt SHALL be today's report-only prompt (`prompt.rs:43-50`) naming the type Spike and the report and follow-up steps of R2.
5. The start row T5 SHALL apply to Task and Spike; T4 and T6 SHALL stay Spec only; rows T7-T14 SHALL apply to Spec and Task only; T15 SHALL apply to Spike only.
6. IF a command sets skips on a Spike THEN it SHALL be refused; a Spike's stages are fixed.
7. WHEN `EditType` changes the type in Draft or Planned THEN type-only fields SHALL take their create defaults as today (`fields.rs:174-191`): docs per R3.1, QA declaration unset (R4), Auto Approve per R3.6.
8. CLI `--type` SHALL accept `spec`, `task`, `spike`; web create and edit forms, type chips and filters SHALL show Spec, Task, Spike.
9. WHEN a stored item of type `one-off` loads THEN it SHALL load as Spike if its skips are ALL, else as Task; WHEN that item is next written THEN it SHALL store the new name. No `one-off` input SHALL be accepted from a client.
10. Migrated Task QA declaration: IF the legacy item is Draft or Planned THEN undeclared; ELSE yes when QA is not skipped, no when it is.

### Requirement 2: Spike report and follow-up

1. WHEN a Spike's assignee attaches its report THEN the board SHALL record it as the Spike report (one current report; a new one replaces it, history kept).
2. WHEN FM or H accepts the Spike report THEN the board SHALL record who accepted it and when; IF any other actor tries THEN it SHALL be refused `ActorNotAllowed`.
3. WHEN a Spike moves to Done THEN T15 SHALL require: report present, report accepted, the follow-up rule of Q1, `CleanupDone`, `AssignmentEndedDone`.
4. The follow-up item SHALL link back to the Spike (`relates_to` holds the Spike id).
5. A Spike SHALL have no docs, no Auto Approve, no Auto Merge, no QA declaration, no PR state.

### Requirement 3: Test cases doc

1. `DocKind` SHALL gain `test-cases`. A Spec SHALL hold four doc slots. A Task SHALL hold the test-cases slot only. A Spike SHALL hold none.
2. Test-cases versions, notes, submit, request-changes and approval SHALL use the same commands, gates, hash-bound approval and history as the other docs (`pernix doc upload|submit|approve`, `docs.rs`), stored only on the pernix branch (HR1).
3. Gate order on a Spec: test cases SHALL need Design approved; Tasks SHALL need Design approved, as today. `DocsApproved` SHALL cover all four docs on a Spec.
4. WHEN a Spec has QA skipped THEN its test-cases slot SHALL not be required by `DocsApproved` and test-cases commands SHALL be refused.
5. WHEN a Task has QA declared yes THEN T7 (leave In Progress) SHALL require the test-cases doc approved; WHEN declared no THEN test-cases commands SHALL be refused.
6. Auto Approve SHALL gain `test-cases`: `DocSet::ALL` SHALL be all four on a Spec; on a Task the resolved set SHALL be `test-cases` or none, following the Auto Approve default and own value as a Spec does; `SetAutoApprove` SHALL be accepted on a Task with a set of `test-cases` or empty, H only, and refused `SpecOnly` on a Spike only.
7. WHEN a stored Spec with three doc entries loads THEN it SHALL load with `test-cases` `missing`. WHEN a stored Spec's own Auto Approve is all three legacy docs and the legacy rule (`item_io.rs:654-660`) keeps it own THEN `test-cases` SHALL stay out of the set (no silent widening).
8. The architect phase brief SHALL gain `--phase test-cases` (`pernix spec render`); its Deliver line SHALL name `test-cases.md`, the approved requirements and design as input, and the R7.1 rules.
9. The Task case author brief (coordinator manual) SHALL be the item description, the QA declaration and the R7.1 rules; the case author SHALL start in parallel with the worker and SHALL be neither the worker nor C.

### Requirement 4: Task QA declaration (HR2)

1. A Task SHALL carry a QA declaration: undeclared, yes, or no. Create SHALL store undeclared unless the create names a value.
2. WHEN FM or H declares QA on a Task THEN the board SHALL store it with a history event; IF any other actor tries THEN it SHALL be refused `ActorNotAllowed`.
3. IF a Task's QA declaration is undeclared THEN T5 (start) SHALL be refused with a new precondition failure naming the missing declaration.
4. The declaration SHALL decide the Task's QA stage: yes = QA not skipped, no = QA skipped. IF a `SetSkips` changes the QA bit of a Task THEN it SHALL be refused; Code Review and PR skips SHALL keep today's rules. IF a skip change or declaration would leave a Task with all three stages skipped THEN it SHALL be refused (that work is a Spike).
5. WHEN QA has started on a Task (`started()`, `fields.rs:273`) THEN changing the declaration SHALL be refused, as for skips.
6. CLI `pernix item create --type task --qa <yes|no>` and `pernix item qa <id> <yes|no>` SHALL send the declaration; `pernix item show --json` SHALL carry it; web item detail and forms SHALL show and set it for H.
7. The foreman manual SHALL require a declaration on every Task before `pernix item start`.

### Requirement 5: QA runs approved cases

1. Each case in an approved test-cases doc SHALL have an id of the R7.1 grammar (Q2). The board SHALL read the ids from the approved version.
2. WHEN an item enters QA THEN its test-cases doc SHALL be approved; T9 to QA SHALL check it.
3. WHEN QA records a run THEN every case result SHALL name a case id of the approved doc, and every id SHALL appear once; else refused with a new `RuleError` naming the first bad or missing id.
4. A `fail:case` run SHALL send the test-cases doc back to `changes-requested` on the current version; the item SHALL stay in QA until a new version is approved, then QA SHALL run again.
5. `fail:code` and `fail:env` SHALL keep today's routes (`qa.rs:221-229`); T10 and T12 pres SHALL stay, with `CasesReviewedPass` replaced by test-cases approved.
6. Waive SHALL need a reason, as today; the follow-up item rule SHALL follow Q3.
7. `QaPhase`, `RecordQaCases`, `RecordCaseReview`, `pernix qa cases` and `pernix qa case-review` SHALL be removed; stored history ops of those kinds SHALL still load and render.
8. The QA runner SHALL be neither the case author, nor C, nor an implementer, as today (`review::independent`).
9. In-flight items at upgrade SHALL follow the Q4 ruling.

### Requirement 6: Drop PF10 (D4)

1. `pernix qa` SHALL run no `git cat-file` check; `Plan.cases_at_head` and `Run::cases_at_head` SHALL be removed (`run.rs:335-362`, `build.rs:153-155`, `:1065`, `svc.rs:855`).
2. `check_qa_case_path` and the `docs/test-cases/` path rule SHALL be removed with R5.7 unless another caller remains.

### Requirement 7: Doc templates (D7)

1. **Test cases (R1).** The test-cases template SHALL require: one case per user-visible flow; each case an id and a `Covers:` line of acceptance-criteria ids (`Covers: R1.1-R1.3`); shared preconditions once per file; no restated acceptance-criteria text.
2. **Fold history (R2).** Every template SHALL state: a ruled open question collapses to one line (ruling + short reason); a revision is applied in place with a one-line changelog entry; superseded text is deleted.
3. **Drop (R3).** Templates SHALL drop per-requirement user story lines, "Alignment with Product Vision", the design's end-to-end test section when the item has QA, and the design's task outline.
4. **Trim (R4).** Templates SHALL drop boilerplate agents never copy (design "Modular Design Principles", placeholder Data Models); fixed NFR subsections SHALL become one constraints list with no "none" lines.
5. **Shared rules (R5).** Repo-wide gate and environment rules SHALL live in the repo standards file (already folded into every worker brief, `render.rs:63-68`). tasks.md SHALL accept one `## All tasks` section before the first task; `pernix spec validate` SHALL accept it; `impl_spec`, `verify_spec` and `rework_spec` SHALL fold it into every worker brief of that spec, after the task block and before the standards. A task SHALL list a `Gate` only for what differs.
6. **Keep.** Templates SHALL keep: goals and non-goals, EARS acceptance criteria with R-ids, the facts block with `file:line` refs, code reuse, components and interfaces, error handling, unit and integration test plans, unresolved open questions with options, the tasks.md grammar.
7. Template location per Q5.

### Requirement 8: Merge request and daemon merge (D5, HR3)

1. Agents SHALL never run `gh pr merge`. The coordinator and foreman manuals SHALL say so, and SHALL drop every `gh pr merge` step (`pernix-foreman.src.md:218`).
2. `pernix pr merge <id>` SHALL record a merge request. AS or FM MAY send it; IF any other actor sends it THEN refused `ActorNotAllowed`. IF the item is not in PR THEN refused as today's wrong-stage error.
3. `RecordVerdict` SHALL record the head it judged. WHEN a new head is pushed after the verdict THEN the verdict SHALL no longer count as approved for merge.
4. WHEN a merge request exists AND the item is in PR AND verdict approved on the current head AND board CI green on the current head AND no conflict AND merge edges resolved AND (resolved Auto Merge on OR `pr.permission` set) THEN the daemon SHALL merge the PR at once, squash, with the repo's bound login, pinned to the current head (GitHub refuses if the head moved).
5. WHEN Auto Merge is off AND every other R8.4 condition holds THEN the daemon SHALL merge immediately after H's `GrantMerge`, with no further agent step.
6. WHEN the merge succeeds THEN the daemon SHALL record `RecordMerged` with the merge commit, once, with the same idempotency key as the CI poller (`merged_key`, `crates/pernix-engine/src/ci/mod.rs:16-28`).
7. WHEN GitHub refuses the merge THEN the daemon SHALL raise `Attention` with a new merge-refused reason carrying GitHub's message, and SHALL not retry until an input to R8.4 changes (new head, CI, verdict, permission, request).
8. IF no bound login, `gh` missing, or the token read fails THEN the daemon SHALL raise the same `Attention` reason and not merge.
9. The merge SHALL run on the existing GitHub port (`GitHub::round`, one GraphQL mutation); tests SHALL use the fake port and fake `gh`, never GitHub.
10. Coordinator manual Closeout step 9-10 SHALL read: verdict approved -> `pernix pr merge <id>`; the merge arrives as a `pr` line.

### Requirement 9: Protect the pernix branch (D6)

1. `docs/architecture/store.md` SHALL recommend a GitHub ruleset on each repo that blocks force pushes and deletion of `pernix`, with the exact ruleset fields and a `gh api` example a human runs.
2. The same doc SHALL describe Pernix's local guard: agent commands that write to `.pernix/` or push to `pernix` directly are refused, and the guard is a seat belt, not a security boundary.
3. The guard change SHALL follow Q6.

### Requirement 10: Docs, manuals, generated code

1. Coordinator, foreman, `pernix` and `pernix-review` manuals SHALL describe Spec, Task, Spike, the test-cases doc, Task QA declaration and the merge request; generated harness copies SHALL be regenerated by the build script, never hand-edited; manual tests SHALL stay green.
2. `docs/architecture/` docs naming One-Off, QA cases phase or the foreman merge SHALL be updated by each PR's closeout.
3. Generated `web/src/api/*.ts` SHALL be regenerated; each commit SHALL add at most 8 new generated files.
4. Wire changes SHALL bump `PROTOCOL` once per PR that changes the wire, in both `pernix-api` and `pernix-cli`.

## Constraints

- LIVE ORCA FORBIDDEN: no test, gate or evidence step calls the real `orca`, `claude`, `agy`, `opencode`, talks to running `pernixd` or its socket, or touches `~/.pernix`, `~/.local/bin`, `~/Library/LaunchAgents` or foreman state. Fakes only.
- `gh` only to read Actions runs and logs, push this spec's branches and create its PRs. The daemon merge (R8) is tested against fakes only.
- Web entry chunk cap 40 960 B (~17 B left): no new static import on the entry graph; new web UI lazy-loaded or inside existing lazy chunks. Ask the coordinator with numbers first.
- Storage: new names (`task`, `spike`, `test-cases`, four doc entries) are unreadable by an older daemon on another clone; same rule as before: upgrade `pernix` and `pernixd` together on every clone. Loads accept every legacy form (R1.9, R3.7).
- Timing-dependent tests only for a high-value signal.
- Evidence per PR: green Build pipeline (10 jobs) on the PR head.

## PR split

Each PR merges and passes tests alone.

| PR | Scope | Requirements | Depends on |
| --- | --- | --- | --- |
| **P1** Types | `ItemType { Spec, Task, Spike }`, load mapping, table masks, Spike report, accept, follow-up and T15, Task QA declaration and start gate, start prompts, CLI `--type`/`--qa`, web type UI, manuals, store doc | R1, R2, R4, R10 | - |
| **P2** Test cases | `DocKind::TestCases`, four-slot docs, gate order, Auto Approve set, `--phase test-cases`, QA against case ids, remove QA cases phase and PF10, template for test cases, manuals | R3, R5, R6, R7.1, R10 | P1 (Task slot, declaration) |
| **P3** Daemon merge | `pernix pr merge`, verdict head, merge executor on the GitHub port, `Attention` reason, manuals drop `gh pr merge`, pernix-branch recommendation | R8, R9, R10 | - |
| **P4** Templates and All tasks | template trims R2-R4, `## All tasks` in tasks parser, validate and worker briefs | R7.2-R7.7 | - |

P1, P3 and P4 run in parallel; P2 starts after P1. Each merges `origin/main` before its PR.

## Rulings

Human via foreman, 2026-12-06. Each was an open question.

1. **Q1. O2:** Spike follow-up item required unless FM or H records "no follow-up" with a reason on accept; a spike that finds nothing can close.
2. **Q2. O1:** each case is a `### TC<n> <title>` heading with a `Covers:` line; the board parses ids from the approved version; ids are machine-checkable.
3. **Q3. O1:** waiver needs a reason and an existing follow-up item (today's rule); no weakening.
4. **Q4. O1:** legacy in-flight items with recorded `qa.cases` finish under the old checks, read-only; no item is stranded.
5. **Q5. O1:** `requirements.md`, `design.md`, `test-cases.md`, `tasks.md` templates ship in the `pernix-coordinator` skill dir and the architect brief names that path; every repo gets them.
6. **Q6. O1:** `no-hand-edits` also denies a Bash `git push` to `pernix`, plus docs; cheap seat belt.
7. **Q7. O1:** AS (coordinator) and FM may send `pernix pr merge`; foreman can merge an item whose C is gone.
8. Inferred rules R4.4 (all-skipped Task refused) and R8.4 (merge edges resolved) accepted.
9. Human: "whatever can run in parallel runs in parallel": P3 and P4 run in parallel with P1; P2 after P1.

## Changelog

- 2026-12-06: Q1-Q7 ruled and folded; PR order per the parallel ruling; R9.1 stray Q5 reference dropped.
