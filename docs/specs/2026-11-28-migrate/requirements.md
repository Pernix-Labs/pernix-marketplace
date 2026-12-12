---
status: approved
createdAt: 2026-11-28T00:31:46Z
updatedAt: 2026-11-28T00:38:00Z
approvedAt: 2026-11-28T00:38:00Z
---

# Requirements: Migrate (docs/specs, foreman plan.md and registry.md into Pernix items)

**Spec ID:** 2026-11-28-migrate
**Author:** architect worker, task_fcea50b7dd26

## Introduction

Plan P73 = breakdown row P13 (proposal §4): `pernix migrate` imports `docs/specs/*` (requirements, design, tasks, journals), a foreman plan.md and registry.md into Pernix items, idempotently, with dry-run. Crates `pernix-cli`, `pernix-store` + `pernix-engine`, `pernix-api` (Q1 O1, DV8), fixtures `tests/fixtures/migrate/`. One PR, merges and passes tests alone. Builds on main `465dbd5` (assignee-start #29, spec-engine #30, watch-doorbell #31).

Today (main `465dbd5`):
- `pernix` talks only to `pernixd` over the CLI listener (cli design DC1). No migrate command. `pernix-store` is a CLI dependency only for `validate_login`.
- `pernixd` holds the store lock of every open repo for the `Repo` lifetime (store D11). `Repo::create` writes a given `Item` with its history `at` values as is and seals a terminal item in the same save (store D9).
- Item repo key = Orca repo id: engine create resolves the slot by `orca_id` (`crates/pernix-engine/src/core.rs`, `CoreError::NoRepo`).
- Item ids `it_` + 10 hex (model `ItemId`). Idempotency keys `[A-Za-z0-9_-]{1,36}`.
- One tasks.md parser: `pernix_rules::tasks::parse` (spec-engine C1).
- Doc gate `DocGate { missing, draft, pending-review, approved, changes-requested }`; `Approval { by: human|foreman, via: ui|cli|verbal|auto-approve, quote, at, hash }` (`crates/pernix-model/src/docs.rs`). Web switches `Via` and `Op` exhaustively (`web/src/docs/model.ts`, `web/src/text/never.ts`): a new member needs a hand-written web arm.
- No `ruling`, `journal` or `label` field or op. No project page store or route (`crates/pernix-api/src/routes.rs`).
- Assignment record needs dispatch id, task id, worktree, agent actor (handle, agent, model), start time (`crates/pernix-model/src/assignment.rs`).
- Source shapes: spec dir frontmatter (`docs/specs/README.md`: `status`, `createdAt`, `updatedAt`, `approvedAt`, tasks `completedAt`); journal lines `- <UTC ts> <kind> — <text>`; foreman plan.md (header, charter, standing rulings, `## Queue` with `### <PlanId> <name> — NEEDS-GO|HOLD|DISPATCHED` plus `- key: value` lines, `## Candidates` bullets, `## Human-owned` bullets); foreman registry.md (`foreman run:` header, table `repo | worktree | task | plan | status`).

Source keys: **PR** = proposal.md, **AR** = research/architecture.md, **WM** = research/workflow-model.md, **ST** = research/storage.md, **K** = charter (foreman plan.md), **SE-n** = spec-engine requirement n.

## Alignment with Product Vision

- K1: one board item per planned item. A spec dir, its plan Queue entry and its registry rows become one item.
- K8: Done and Abandoned items are written sealed and never modified by a later run.
- K9, K10: Spec items carry Requirements, Design and Tasks as markdown attachments with gates.
- K12: history keeps source timestamps; events without one are marked migrated.
- K14: `pernix migrate` is the CLI form of any route it adds (parity test).
- Charter end goal: the board replaces foreman plan.md and registry.md. AR C16, ST §11, WM §2.
- PR "Decided by default" 18: `log.md` and `archive/` are not migrated.

## Rulings and deviations

### Binding rulings

- **RL1 (foreman brief):** LIVE ORCA FORBIDDEN. Migrate spawns no `orca`. No test reaches a real `orca` or the Orca socket (R12).
- **RL2 (foreman brief):** source files are read only. The real foreman plan.md and registry.md and real repos are never read by any test. Fixtures are synthetic.
- **RL3 (human 2026-11-16, P41 D1):** "daemon alone creates, commits, pushes, fetches and merges the `pernix` branch; agents never hand-edit it". Conflicts with a CLI that writes the store directly (Q1).
- **RL4 (foreman brief):** no hand-written `web/` file. No new dependency without asking.
- **RL5 (standing):** max two independent review rounds; record-only amendments need no gate; closeout carries a requirement-to-test table (R13).
- **RL6 (foreman brief):** any user-visible command, flag or rule beyond `pernix migrate` with dry-run is asked before building (Q2).

### Deviations from proposal and research

- **DV1.** ST §11 "`journal.md` lines become `history.jsonl` events with `ev:"journal"`". No journal op exists, and a new `Op` member needs a web arm (RL4). `journal.md` is attached verbatim. Status and approval events take their times from frontmatter (R4, R9).
- **DV2.** ST §11 "The rest keep their phase". Specifying needs an assignee (K4), and sources name none. A spec dir that is not complete becomes Planned (R4.4).
- **DV3.** WM §2 "DISPATCHED + task → Specifying / In Progress + assignment record". No source holds the handle, agent and model an assignment record needs. DISPATCHED becomes Planned, and the task, dispatch and worktree go into the description (R5.2, Q3).
- **DV4.** ST §11 "rows already covered by a migrated spec are linked, not duplicated". They are merged into that one item instead, because K1 allows one item per planned item (R7.2).
- **DV5.** WM §2 "plan.md header → project page". No project page store exists. Header, charter, standing rulings and NEXT lines are skipped and reported (R6.3). M3 cannot delete plan.md until a project page exists.
- **DV6.** WM §2 `ruling:` → history `ruling` event; `thread:` → item threads; Candidates → label `candidate`. No ruling op, label field or thread source (orca-dashboard `threads.db` is out of scope). These lines are kept verbatim in the description (R5.4, R6.1).
- **DV7.** ST §11 `pernix migrate --from-marketplace <path>`. Surface per Q2: `--foreman <dir>` in its place.
- **DV8.** Breakdown crates `pernix-cli`, `pernix-store`. Q1 O1 also touches `pernix-engine` and `pernix-api`. Accepted (foreman, Q1).

## Goals

- **G1.** One `pernix migrate` run turns a repo's `docs/specs/*` and, optionally, a foreman plan.md and registry.md into Pernix items on that repo's board.
- **G2.** A second run on unchanged sources changes nothing. A run on a partly migrated repo creates only what is missing and never modifies an existing item.
- **G3.** `--dry-run` prints the full report and writes nothing.
- **G4.** Sources are never modified. Every row, section or file that is not migrated is reported with its location and reason.
- **G5.** Done and Abandoned items are sealed (K8). History keeps source timestamps and marks the rest as migrated (K12).
- **G6.** No `orca` spawn, no real service manager, no real `~/.pernix`, repo or foreman state in any test. Existing tripwires stay green.

## Non-goals

- **NG1.** Hand-written `web/` files (W4 runs in parallel under `web/` only).
- **NG2.** Plugin manuals and hooks (M1, M2), release changes, watch and doorbell changes.
- **NG3.** Running migrate on a real repository or the real foreman state (M3 does that).
- **NG4.** `log.md`, `archive/`, `held/`, `HANDOFF.md`, goal and spec text files in the foreman dir, and orca-dashboard threads (PR default 18, DV6).
- **NG5.** A project page store (DV5).
- **NG6.** Updating an existing item from a changed source. Migrate only creates. A changed source is reported (R3.3).
- **NG7.** New model union members visible to web (`Op`, `Via`, `Status`, `Outcome`) (RL4). Exception: if Q4 falls to form (2), `Via::Migrated` and one compile-only web arm for it, granted by the foreman (overrides RL4 and NG1 for that arm only). File and line asked of the foreman before writing. Whichever of migrate and assignee-ui merges second merges main and regenerates `web/src/api`.
- **NG8.** Dependencies (`isBlockedBy`) from `start:` or `After` text. The text stays in the description.

## Requirements

### Requirement 1: Command and sources

**User Story:** As the foreman or the human, I want one command that reads a repo's specs and the foreman files, so that the board holds the work they describe.

#### Acceptance Criteria

1. WHEN `pernix migrate [<repo path>] [--foreman <dir>] [--dry-run] [--json]` runs THEN `pernix` SHALL read every directory under `<repo path>/docs/specs/` (`<repo path>` defaults to the current directory) AND, IF `--foreman <dir>` is given, its `plan.md` and `registry.md`. Without `--foreman` only `docs/specs` is read (Q2).
2. IF a given source path is missing or unreadable THEN `pernix` SHALL exit with the local-error code, name the path, and write nothing.
3. WHEN `--dry-run` is given THEN `pernix` SHALL print the report a real run would print and SHALL write no item file, attachment, staging file or commit.
4. WHEN arguments are invalid THEN `pernix` SHALL exit 2 with one usage line.
5. WHEN the run completes THEN `pernix` SHALL exit 0, even with skips and warnings (R10).
6. WHEN `--help` is given THEN `pernix` SHALL list the command's flags (clap, cli DC2). The command SHALL have no flag beyond those of R1.1 (Q2).

### Requirement 2: Sources stay untouched

**User Story:** As the human, I want migrate never to change my specs or foreman files, so that a bad run costs nothing.

#### Acceptance Criteria

1. WHEN a run ends (real, dry, failed or interrupted) THEN every source file SHALL be byte-identical with an unchanged mtime, AND no file SHALL be created or removed under the source directories.
2. IF a source path resolves inside the target repo's `.pernix/` data worktree THEN `pernix` SHALL refuse with exit 2 and write nothing.
3. WHEN tests run migrate THEN they SHALL use copies of `tests/fixtures/migrate/` in scratch directories only.

### Requirement 3: Identity and idempotency

**User Story:** As the foreman, I want reruns to be safe, so that an interrupted or repeated migration never duplicates or rewrites items.

#### Acceptance Criteria

1. WHEN an item is migrated THEN its id SHALL be derived deterministically from the target repo key and the item's source key (spec id, plan id, registry task id, or the normalized bullet text for Candidates and Human-owned), in `it_` + 10 hex form.
2. WHEN a run follows a completed run on unchanged sources THEN it SHALL write no file, history line or commit, AND SHALL report every item `existing`.
3. IF an item with the derived id exists, in any status, THEN migrate SHALL NOT modify it, AND SHALL report it `existing`, or `changed` when its source differs from the source hash recorded at its migration. The recorded source hash SHALL cover every attached source file (requirements, design, tasks, journal, closeout and every other attached file), so a change to any one of them reports `changed`.
4. WHEN a run stops part way (kill, write failure) THEN the next run SHALL create exactly the missing items, AND the final items SHALL be byte-identical to those of one uninterrupted run, except times stamped "migrated" (R9.4).
5. WHEN a Done or Abandoned item is written THEN it SHALL carry a seal, AND `GET /api/items/{id}/seal` SHALL return `match`.

### Requirement 4: Spec directories

**User Story:** As the human, I want every spec folder as one Spec item with its docs and gates, so that spec history lives on the board.

#### Acceptance Criteria

1. WHEN a directory under `docs/specs/` matches `YYYY-MM-DD-<kebab-slug>` THEN migrate SHALL create one Spec item, titled from the `# Requirements: <title>` heading, else the slug. `_templates` and other names SHALL be skipped and reported.
2. WHEN `requirements.md`, `design.md` or `tasks.md` exists THEN it SHALL be attached as markdown and set as that doc's current version, with gate `draft` → `draft`, `pending-review` → `pending-review`, `approved` → `approved`. A missing file SHALL leave the gate `missing`. A missing or unknown `status` SHALL give `draft` and a warning.
3. WHEN a doc is `approved` THEN its approval SHALL carry `at` = frontmatter `approvedAt` (else migration time, marked), the hash of the attached bytes, and quote `migrated: approved per <path> frontmatter; approver not recorded in the source`, AND SHALL record no human or foreman as approver (Q4, K12). Form = (1) System actor, if design proves the model and rules allow a System approval on a migrated record without a new wire member; else (2) a new `Via::Migrated` (NG7 exception).
4. WHEN tasks.md has a non-null `completedAt` THEN the item SHALL be Done with outcome `merged`. ELSE IF any doc exists THEN Planned with `humanGo` true (amended below). ELSE Draft.
   - Amended 2026-12-12 (human ruling, verbatim: "P161 should import items on HOLD without the go flag yes"): WHEN a `HOLD` entry joins an unfinished spec dir (no `completedAt`) without a `DISPATCHED` entry THEN the item SHALL be Draft with `humanGo` false and SHALL keep its docs and doc gates. A finished spec dir (`completedAt` set) SHALL stay Done (R5.2).
5. WHEN `journal.md` exists THEN it SHALL be attached verbatim as a markdown attachment named `journal.md` (DV1).
6. WHEN tasks.md exists THEN migrate SHALL parse it with `pernix_rules::tasks::parse` only, AND SHALL report parse issues and "all boxes ticked, no completedAt" as warnings, without blocking the item.
7. WHEN the directory holds other files (`closeout.md`, `review-*.md`, `ci-evidence.md`, scripts) THEN migrate SHALL attach each under its own name, subject to R4.9 (Q5 O1).
8. WHEN a Spec item is created THEN Auto Approve SHALL be all three docs (PR Q8 a).
9. IF an attached file exceeds `FILE_MAX` THEN it SHALL be skipped and reported, and its gate SHALL be `missing`.

### Requirement 5: Plan Queue entries

**User Story:** As the foreman, I want each queue entry as an item in the matching state, so that plan.md's Queue can retire.

#### Acceptance Criteria

1. WHEN a `### <PlanId> <name> — <STATE>` heading appears under `## Queue` THEN migrate SHALL create one item, Spec when its `vehicle:` value starts with `spec`, else One-Off.
2. WHEN STATE is `NEEDS-GO` THEN Draft with `humanGo` false. WHEN `HOLD` THEN Draft with `humanGo` false (amended below). WHEN `DISPATCHED` THEN Planned with `humanGo` true, the task, dispatch and worktree in the description, and an `active` report line (DV3, Q3 O1). The foreman restarts or re-assigns after cutover.
   - Amended 2026-12-12 (human ruling, verbatim: "P161 should import items on HOLD without the go flag yes"): `HOLD` SHALL give Draft with `humanGo` false, not Planned with `humanGo` true, so the human approves the item on the board by moving it to Planned. Its start condition stays in the description (R5.4). The same SHALL hold WHEN a `HOLD` entry joins a spec dir that is not Done and has no `DISPATCHED` entry: the item is Draft with `humanGo` false and keeps its docs and gates (foreman confirmation 2026-12-12, verbatim: "the human ruling covers every HOLD entry. HOLD overrides an unfinished spec dir only", amends R4.4 and R7.4). An item migrated before this amendment SHALL NOT be changed by a rerun, which reports it `changed`.
3. IF STATE is anything else THEN the entry SHALL be skipped and reported.
4. WHEN an entry is migrated THEN its description SHALL hold the heading line and every following `- key: value` line verbatim, `ruling:` and `thread:` lines included (DV6).
5. WHEN the entry has `added: <YYYY-MM-DD>` THEN the item's creation time SHALL be that date at `00:00:00Z`.

### Requirement 6: Candidates, Human-owned, other sections

**User Story:** As the foreman, I want candidates and human-owned work on the board, and to know what was left behind.

#### Acceptance Criteria

1. WHEN a top-level bullet appears under `## Candidates` THEN migrate SHALL create a One-Off Draft item, titled by the bullet's first sentence cut to the title limit, with the full bullet as description, AND a leading `(YYYY-MM-DD)` SHALL set the creation time. HTML comment lines SHALL be ignored.
2. WHEN a top-level bullet appears under `## Human-owned` THEN migrate SHALL create a One-Off Planned item with assignee `human` and `humanGo` true, AND "Added YYYY-MM-DD" SHALL set the creation time.
3. WHEN plan.md holds any other content (header lines, charter, standing rulings, NEXT, unknown `##` sections) THEN migrate SHALL skip it and report each section by heading and line range (DV5).

### Requirement 7: Registry rows

**User Story:** As the foreman, I want registry rows folded into the items they belong to, so that registry.md can retire without duplicate items.

#### Acceptance Criteria

1. WHEN registry.md holds a table row `repo | worktree | task | plan | status` THEN migrate SHALL read it. The `foreman run:` header and comments SHALL be skipped and reported.
2. WHEN rows are grouped THEN each row SHALL join, in this order: (a) the spec dir of the target repo whose slug equals the worktree or the worktree without a `spec-` prefix; (b) the plan Queue entry with the same plan id; (c) other rows with the same plan id (not `—`, `one-off`); (d) its own One-Off item keyed by task id. IF (a) matches more than one spec dir THEN the row SHALL fall to (b)-(d) with a warning.
3. WHEN an item comes from registry rows only THEN the last row in file order SHALL set its status: `done…` → Done, outcome `merged` when the text holds `#<n>`, else `report`; `superseded…` → Abandoned, outcome `superseded` with the target item when it resolves, else `dropped`; `lost in restart` → Abandoned, outcome `dropped`; `dispatched` → as R5.2. Any other status SHALL skip the row and report it.
4. WHEN an item has a spec dir or a plan Queue entry THEN its status SHALL come from the spec dir (R4.4), else the Queue entry (R5.2), not from registry rows (amended below).
   - Amended 2026-12-12 (human ruling, verbatim: "P161 should import items on HOLD without the go flag yes"): a `HOLD` entry joined to an unfinished spec dir without a `DISPATCHED` entry SHALL override the spec dir's status: Draft with `humanGo` false, doc gates kept. A finished spec dir (`completedAt` set) SHALL stay Done (R4.4, R5.2).
5. WHEN rows join an item THEN each row SHALL be appended verbatim to the item's description under a "Registry" heading, at creation only.

### Requirement 8: Repo routing

**User Story:** As the human, I want each item on its own repo's board (K16), so that running migrate in two repos never duplicates an item.

#### Acceptance Criteria

1. WHEN migrate runs THEN it SHALL create items on the target repo's board only.
2. IF a Queue entry's `vehicle:` or a registry row's `repo` names another repo THEN it SHALL be skipped and reported `other repo <name>`.
3. WHEN an entry names no repo (Candidates, Human-owned, Queue entries without one) THEN it SHALL be migrated only when the foreman directory lies inside the target repo's checkout, else skipped and reported `unscoped: migrate from <foreman repo>`. Items naming no repo belong to the repo whose checkout contains the foreman dir (accepted, foreman).
4. WHEN repo names are compared THEN a name SHALL match when it equals the basename of the target repo's main checkout directory.

### Requirement 9: History and timestamps (K12)

**User Story:** As the human, I want migrated history to show when things happened, and to see which times are not from the source.

#### Acceptance Criteria

1. WHEN an item is created THEN its `created` event SHALL carry the earliest source time of that item (spec: earliest doc `createdAt`; Queue: `added`; Candidate: found date; Human-owned: added date).
2. WHEN an item is Done or Abandoned THEN one status event SHALL record the move from the created status to it, at the source time (tasks `completedAt`) when one exists.
3. WHEN a doc approval is written THEN its history event SHALL carry the approval `at` of R4.3.
4. WHEN migrate writes an event THEN the event SHALL be marked migrated (system actor, `mig-` key prefix, text naming the source path, line and source hash), AND an event with no source time SHALL carry the run's time and say so in that text.
5. WHEN an item is written THEN `statusSince` SHALL equal the time of its last status event.
6. WHEN `pernix item history` prints events THEN a migrated event SHALL be distinguishable from a native one without reading its quote or text. Design states how.

### Requirement 10: Report

**User Story:** As the foreman, I want a report I can check counts against, so that a cutover (M3) can be verified.

#### Acceptance Criteria

1. WHEN a run ends THEN `pernix` SHALL print one line per item (`id`, source key, type, status, `created | existing | changed`) and one line per skipped source part (`path:line`, reason), then `created N existing N changed N skipped N warnings N`.
2. WHEN `--json` is given (Q2) THEN the same content SHALL be one JSON document on stdout.
3. WHEN a write fails part way THEN `pernix` SHALL report the items written so far and exit non-zero with a code fixed in `crates/pernix-cli/src/exit.rs` and asserted by a test, AND a rerun SHALL complete per R3.4.

### Requirement 11: Write path

**User Story:** As the human, I want migrate to write through the same path as every other write, so that RL3 and the store's guarantees hold.

#### Acceptance Criteria

Per Q1 O1 (ruled):

1. WHEN migrate writes THEN the CLI SHALL send the migration to `pernixd` through one CLI-only route, AND `pernixd` SHALL write it through `pernix-store`. The CLI SHALL never write files under `.pernix/`.
2. WHEN the route exists THEN the parity test SHALL map it to `pernix migrate` (K14).
3. IF the target repo is not open in `pernixd` THEN migrate SHALL refuse with the repo named and write nothing. IF `pernixd` is unreachable THEN exit 3.
4. WHEN items are created THEN they SHALL appear in `GET /api/board` without a daemon restart, AND be committed by the daemon's normal commit. Migrate SHALL push nothing beyond the daemon's push policy.
5. WHEN `--dry-run` is given THEN the route SHALL compute the report (including `existing` and `changed`) without writing.

### Requirement 12: Safety and fixtures

**User Story:** As the human, I want tests that cannot touch my machine's real state.

#### Acceptance Criteria

1. WHEN migrate tests run THEN they SHALL use scratch HOME and data dirs, an env without `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit unsets), `PATH` holding only fakes, and an in-process daemon from the existing test support.
2. WHEN migrate runs THEN it SHALL spawn no `orca`, `gh`, `claude`, `agy` or `opencode`. A test SHALL run migrate with an `orca` on `PATH` that fails the test when executed. `crates/pernix-cli/tests/orca_tripwire.rs`, `crates/pernix-cli/tests/svc_tripwire.rs` and `crates/pernix-svc/tests/tripwire.rs` SHALL stay green.
3. WHEN fixtures are added under `tests/fixtures/migrate/` THEN they SHALL be synthetic, with no real user name, home path, private repo name or token-shaped literal, AND SHALL cover every state and status of R4-R7, two repos, a partly migrated board, and malformed rows and frontmatter.
4. WHEN a test resolves a source path THEN it SHALL be under the test's scratch copy, asserted in the test.

### Requirement 13: Closeout

**User Story:** As the foreman, I want to verify every criterion against a test before merge.

#### Acceptance Criteria

1. WHEN the spec closes THEN `closeout.md` SHALL hold a table mapping every criterion R1.1-R12.4 to a test name and file, each confirmed by grep. A criterion without a test SHALL say why.
2. WHEN shipped behaviour differs from requirement text THEN closeout SHALL list each deviation explicitly.

## Non-Functional Requirements

### Code Architecture and Modularity
- Source parsers (spec dir, plan.md, registry.md) are pure functions from bytes to records, unit-tested without a daemon.
- tasks.md goes through `pernix_rules::tasks::parse` only (SE-1). No second parser.
- Mapping from records to items is pure and deterministic. Same inputs give the same ids, items and report.
- No new dependency (RL4). Wire bodies of a new route are not TS-exported. `PROTOCOL` stays 2 unless design names a break.

### Performance
- One-shot command. No allocation target (K18 hot-path targets do not apply).
- Dry run of a 30-spec, 150-row fixture: target under 5 s in the test profile. Times recorded in closeout, not asserted (foreman).

### Security
- Source text is data. Nothing in it runs. Markdown renders through the existing sanitizer only.
- Source paths are canonicalized before the R2.2 check.

### Reliability
- Idempotency (R3) makes every run restartable. No partial item is ever visible: each item is written in one store save.

### Usability
- Report lines are plain text, one per item or skip, stable order (source order).

## Open questions

1. [x] **Q1 Write path.** The store lock is held by `pernixd` (store D11), and RL3 says the daemon alone writes the `pernix` branch. Options: (O1) the CLI parses the sources and sends the result to one new CLI-only route, and `pernixd` writes it through `pernix-store` with the given times (adds `pernix-engine`, `pernix-api`; DV8). No daemon stop, no Orca call, repo key known to the daemon. (O2) the CLI opens `pernix-store` directly. It needs `pernixd` stopped (new user-visible rule, exit 75 `Locked` otherwise), an Orca repo id lookup (an `orca` call or a new flag), and it bends RL3. **Rec: O1.** **Ruling: O1.** CLI-only daemon route, `pernixd` writes through the store. The two extra crates are accepted (DV8). Folded into R11.
2. [x] **Q2 CLI surface.** Proposed: `pernix migrate [<repo path>] [--foreman <dir>] [--dry-run] [--json]`. `<repo path>` defaults to the current directory. `--foreman` names the directory holding plan.md and registry.md; without it only `docs/specs` is read. Options: (O1) as proposed; (O2) no `--json`; (O3) `--from-marketplace <path>` (ST §11) in place of `--foreman`. **Rec: O1** (`--json` matches every other command). **Ruling: O1, as proposed. No other flag.** Folded into R1.1, R1.6, DV7.
3. [x] **Q3 Active work.** DISPATCHED entries and incomplete specs have no assignee in any source, and K4 needs one for Specifying and In Progress. Options: (O1) Planned, with task, dispatch and worktree in the description and an `active` report line; the foreman restarts or re-assigns after cutover. (O2) In Progress with assignee `human`. (O3) skip them, so cutover waits until nothing is dispatched. **Rec: O1.** **Ruling: O1.** Folded into R5.2.
4. [x] **Q4 Approver on migrated approvals.** Frontmatter gives `approvedAt` only. A new `Via` member needs a web arm (RL4). Options: (O1) `by: human`, `via: verbal`, quote `migrated: approved per <path> frontmatter`; the UI shows "approved verbally" with that quote. (O2) `by: foreman`, `via: auto-approve`, same quote. (O3) add `Via::Migrated` and a follow-up web arm in W4 (web build breaks until then; not allowed alone). **Rec: O1** (the human owns every gate unless delegated; the quote says where it came from). **Ruling: changed.** O1 and O2 rejected: the source does not say who approved, and many gates were approved by the foreman under delegation, so either would put a false approver into history (K12). The approval records no human or foreman as approver. Form = (1) System actor with quote `migrated: approved per <path> frontmatter; approver not recorded in the source`, if design proves the model and rules allow a System approval on a migrated record without a new wire member; else (2) O3 `Via::Migrated` with one compile-only web arm granted by the foreman (NG7). Design brings the chosen form and its rule-layer proof. Folded into R4.3, NG7.
5. [x] **Q5 Other files in spec dirs** (`closeout.md`, `review-*.md`, `ci-evidence.md`, scripts). Options: (O1) attach each file up to `FILE_MAX` under its own name; (O2) skip and report each. **Rec: O1** (closeouts hold the requirement-to-test record). **Ruling: O1.** Folded into R4.7.
