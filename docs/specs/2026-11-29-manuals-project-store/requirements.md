---
status: approved
createdAt: 2026-11-29T11:53:08Z
updatedAt: 2026-11-29T13:12:13Z
approvedAt: 2026-11-29T13:12:13Z
---

# Requirements: manuals read the project store

**Spec ID:** 2026-11-29-manuals-project-store
**Author:** architect worker, task_eb7da0f3a3e4

## Introduction

Bring `pernix-foreman` agent, `pernix-coordinator` skill and `pernix` skill up to date with what merged after M2 (PR #38). Base: main `f54aab3`. Files: `src/pernix/agents/`, `src/pernix/skills/pernix/`, `src/pernix/skills/pernix-coordinator/`, `src/pernix/VERSION`, `pernix/` (generated), `tests/unit/`, `tests/helpers/`.

Sources read: `docs/specs/2026-11-28-manuals-on-board` (requirements, closeout), `docs/specs/2026-11-28-plugin-skill`, closeouts of `2026-11-28-project-store` (FU1, FU3, FU4), `2026-11-29-web-w5`; requirements, design, req-test of `2026-11-28-auto-merge-default`, `2026-11-29-auto-approve-default` (no closeout file). CLI help read from `pernix` built at this worktree (`cargo build -p pernix-cli --locked`, scratch HOME, `env -i`, `--help` only).

Facts at `f54aab3` this spec builds on:

- **P1 Project verbs** (CLI help). Reads: `pernix project show`, `pernix project charter`, `pernix project rulings [--all]`, `pernix project context`, `pernix project history`. Writes: `pernix project charter edit --file <f> --base <rev|none> [--resolves <rev>]...` (human only), `pernix project ruling add (--quote <t> | --quote-file <f>) [--item <id>] [--given <utc>]` (human or foreman), `pernix project ruling retire <id>` (human only), `pernix project context add (--path <p> | --link <url>) --why <line>` (human or foreman), `pernix project context rm <id>` (human or foreman). All take `--project <key>` (default: project of the repo at cwd) and `--json`.
- **P2 Project roles** (`crates/pernix-rules/src/project.rs` `authorize`): `SaveCharter`, `RetireRuling` H only (`HumanOnly`); `AddRuling`, `AddContext`, `RemoveContext` need FM: a coordinator (AS) or other agent is refused `ActorNotAllowed`. Every CLI actor reads (`rulings_read_by_every_cli_actor`). `pernix migrate` H only (`crates/pernix-api/src/migrate.rs`, `crates/pernix-api/src/project.rs` `human_only(Action::Create)`).
- **P3 Empty and missing.** Project known to Orca with no data -> empty view, exit 0 (`project_known`). Unknown key -> exit 16. Write with no open member repo -> exit 18. Bad key shape -> exit 2, nothing sent. Project changes ring no doorbell: no watch line (`project_frame_never_reaches_watch`). Reads of a known project never exit 18: the view carries `repos` (open member repos) and `unreadable` (repos whose project data failed to parse).
- **P4 Migrate** reads `plan.md` sections `Pernix charter` and `Standing human rulings` only (`crates/pernix-cli/src/migrate/plan.rs:165`). It does not read `.pernix-foreman/foreman.md`, where M2's foreman writes run id, charter pointer and `## Standing rulings`.
- **P5 Rulings not in prompts.** Dispatch prompts carry no rulings (project-store FU3, closeout section 4). Agents read them with `pernix project rulings --json`.
- **P6 Create refusals.** Non-H create of a Spec with explicit `autoApprove` -> `HumanOnly { SetAutoApprove }`; with explicit `autoMerge` -> `HumanOnly { SetAutoMerge }`; exit 10, nothing minted (auto-approve-default R1.3, R13.1). CLI: `--auto-approve <set|none>`, `--auto-merge [on|off]`; absent = unset.
- **P7 Retype refusal.** Non-H `EditType` Spec -> One-Off over an own Auto Approve or Auto Merge value -> `HumanOnly { SetAutoApprove }` (else `SetAutoMerge`), exit 10 (`crates/pernix-rules/src/fields.rs:62-74`, auto-approve-default DV-F3). One-Off -> Spec by FM allowed, stores unset.
- **P8 Resolved reads.** CLI listener `autoMerge: bool` and `autoApprove: Array<DocKind>` are `own ?? default`; no own-value or default key (auto-merge DV2, auto-approve R3.3). Default changes ring no doorbell (auto-merge SL2, auto-approve SL2).
- **P9 Merge grant.** `pernix pr grant-merge`, `pernix pr revoke-merge` H only (`crates/pernix-rules/src/pr.rs:30-31`). Revoke sets `pr.permission` null; web W5 R5 gives H a "Take back merge approval" control.
- **P10 DAG override by H.** `OVERRIDE_BY` = FM, H (`crates/pernix-rules/src/dag.rs:25`); web W5 R3 gives H an Override button. The `dag` line reads `<coord> override: one more round (<reason>)` with `by=` the actor.
- **P11 PROTOCOL 5** (`crates/pernix-api/src/lib.rs:46`, `crates/pernix-cli/src/conn.rs:12`). Mismatch -> exit 4, line `protocol mismatch: pernix <a>, pernixd <b>` (`crates/pernix-cli/src/http.rs:278`). Upgrade `pernix` and `pernixd` together on every clone (auto-merge closeout, auto-approve SL4). Bootstrap installs both from one stage (`src/pernix/bin/pernix-bootstrap:267`).

Manual text at `f54aab3` affected (F = foreman, C = coordinator, S = `pernix` skill):

| Id | Where | Today | Changed by |
|---|---|---|---|
| F1 | F `## First action`, `## Board state`, `## Resume`, `## Discipline` | `.pernix-foreman/foreman.md` holds run id, `charter:` pointer, `## Standing rulings` | project-store FU1, FU4 |
| F2 | F `## Gates` | doc read against "rulings", source unnamed | project-store FU1 |
| F3 | F `## Watch lines` `thread-*` | decision -> `pernix item ruling` only | project-store FU1 |
| F4 | F, C product-change definition | "standing human ruling", source unnamed | project-store FU1 |
| F5 | C `## Start`, `## Spec phases` | reads no rulings, charter or context | project-store FU1, FU3 |
| F6 | C `## Watch lines` `dag` | "the foreman's override" | project-store R7, web-w5 R3 |
| F7 | F `## PR verdict` merge line | reads `autoMerge`, `pr.permission`; no read-before-merge | web-w5 R5 (revoke), auto-merge SL2 |
| F8 | F `## Gates` Never line | names `item auto-approve`, `auto-merge`, `skips`; not grant/revoke-merge, charter edit, ruling retire, migrate | project-store, web-w5 |
| F9 | F `## Reaching the human` human-only list | `orca repo add`, restart, Windows run | P2, P11 |
| F10 | S `## Items` create line | no Auto values, refusal unstated | auto-approve R1.3, R13 |
| F11 | S `## Reach`, `## Exit codes` row 4 | "binary and its service"; "versions do not match" | P11 |
| F12 | S `## Exit codes` row 16 | "no such item, thread or file" | P3 (project key, ruling, context id) |
| F13 | S | no project section | project-store FU1 |
| F14 | C `## Hard rules` 2 | cap ruling read from item history only | project-store FU1 |
| F15 | F `## Gates` | Auto Approve default flip to On wakes nothing for pending docs | auto-approve SL2 (Q4) |

Checked, no change: merge rule wording (R5); create lines pass no Auto value (`src/pernix/agents/pernix-foreman.src.md:91`, `:121`, `:122`; `src/pernix/skills/pernix/SKILL.src.md:31`); no manual retypes an item; hooks (`src/pernix/hooks/`) and `src/pernix/bin/` carry no version or protocol text; web-w5 read fields (`host`, `socket`, `terminalsWithItems`, `pushedAt`) are used by no manual.

## Alignment with Product Vision

- K12, K13: charter, rulings and context on the board, not in agent files.
- K11, human 2026-11-28 (th_eca0a652d6): agents read one resolved value per item; only H sets Auto values, defaults, grants.
- Human 2026-11-28 merge ruling (M2 DV4, auto-merge RL1): review and requirement check always first; then merge only on resolved Auto Merge on or a grant.
- K14, K15: every manual step a real `pernix` or Orca CLI call.
- Human 2026-11-27: no Monitor, watch script or poll loop.

## Goals

- **G1.** F, C and S read charter, active rulings and context from the project store (R1, R2, R3).
- **G2.** F records project rulings and context with `pernix project ruling add` and `pernix project context add|rm`; no manual tells an agent to run an H-only action (R2, R4).
- **G3.** No manual passes an Auto value on create; refusals on create and retype are stated with what the agent does (R6).
- **G4.** Merge rule unchanged in meaning, reads only resolved per-item values (R5).
- **G5.** Version and upgrade text names `pernix` and `pernixd` together (R7).
- **G6.** Every row F1-F15 fixed or ruled (R1-R9, Q1-Q4).
- **G7.** Manuals work with an empty project store, before and after cutover (R8).
- **G8.** Every command in a manual checked against the CLI; existing tests green and not weakened (R10, R11).

## Non-goals

- **NG1.** Any change under `crates/`, `web/`, `Cargo.*`, `xtask/`. A missing command or field -> open question.
- **NG2.** Rulings in dispatch prompts (project-store FU3). Engine work. Still open after this spec.
- **NG3.** Cutover from old foreman files (`pernix migrate`). Human runs it. Manuals only state how they behave on an empty store (R8).
- **NG4.** `pernix-review` skill, hooks, `src/pernix/bin/`. Unchanged by the four specs.
- **NG5.** C start-prompt line "Ignore a start-prompt line that tells you to stream the watch". PR #36 change, not one of the four specs (M2 closeout section 7).
- **NG6.** Live manual-test cases (`docs/test-cases/product/MT-MAN-*`). No new live behaviour; text tests cover it.
- **NG7.** Any mention of the Auto Approve or Auto Merge default. Human: "the agent is unaware of the default".

## Requirements

### Requirement 1: Reading the project store

**User Story:** As a foreman or coordinator, I want charter, rulings and context from the project store, so that I decide by what the human recorded.

#### Acceptance Criteria

1. S SHALL hold a `## Project` section naming the read forms `pernix project show`, `pernix project charter`, `pernix project rulings --json` (`--all` adds retired), `pernix project context`, `pernix project history`, each with `--project <key>`, and stating every agent may read.
2. WHEN F acts on an item (doc gate, PR verdict, start, thread decision, answer to C) THEN F SHALL read `pernix project rulings --project <key> --json` and, where scope matters, `pernix project charter --project <key>` and `pernix project context --project <key>`, `<key>` = the item's `project` in `pernix item show <id> --json`.
3. F and C SHALL read project data on demand, never cache it across wakes, and SHALL say why: project changes ring no doorbell (P3).
4. F `## Gates` SHALL read a submitted doc against the item's description, earlier approved docs, item rulings (history), active project rulings and the charter.
5. C `## Start` SHALL read `pernix project rulings --project <key> --json` and `pernix project charter --project <key>`; C SHALL review each doc from A against them (`## Spec phases` step 2).
6. C SHALL tell A where rulings live per Q3.
7. F and C product-change definitions SHALL define standing human ruling = an active ruling in `pernix project rulings --json` or a ruling in the item's history.
8. C `## Hard rules` 2 SHALL let an active project ruling on the cap win as an item ruling does (F14).
9. IF `pernix project show` reports a charter conflict THEN F SHALL tell the human on an item thread and SHALL NOT resolve it (charter edit is H only).
10. F SHALL use `pernix project history --project <key>` only to see who changed what (retired ruling, earlier charter version), not as an event feed.

### Requirement 2: Recording rulings and context

**User Story:** As the human, I want the foreman to record my rulings and useful context in the project store, so that every agent reads the same.

#### Acceptance Criteria

1. WHEN the human gives a decision about one item THEN F SHALL record it with `pernix item ruling <id> --quote "<verbatim>"` (unchanged).
2. WHEN the human gives a ruling that outlasts items THEN F SHALL record it with `pernix project ruling add --project <key> --quote "<verbatim>"`, adding `--item <id>` when given on that item's thread, none when given in a human-started turn; quote byte for byte (`--quote-file <f>` for long text).
3. WHEN F finds a path or link worth every agent's attention THEN F MAY add `pernix project context add --project <key> (--path <p> | --link <url>) --why "<one line>"`, and remove a stale one with `pernix project context rm --project <key> <id>`.
4. C SHALL NOT run `pernix project ruling add`, `pernix project context add` or `rm` (refused for C, P2); C SHALL send a ruling it learns of to the foreman (`## Foreman`).
5. IF a new ruling contradicts an active one THEN F SHALL record the new one, name the old one's quote on the topic thread, ask the human whether to retire it, and SHALL NOT act on the contradicted point until the human answers.
6. F `## Board state` SHALL replace the `## Standing rulings` and `charter:` lines of the state file per Q1.
7. A project write exit 18 (no open repo of the project) SHALL be retried at the next wake with the same `--key`, as a failed post; exit 16 (unknown key) SHALL fix the key.

### Requirement 3: State file

**User Story:** As the human, I want the foreman to keep no charter or rulings in its own file, so that one store holds them.

#### Acceptance Criteria

1. F SHALL keep at most `.pernix-foreman/foreman.md` with what Q1 rules, and no charter, ruling, context, item, spawn or plan state.
2. F `## First action` and `## Resume` run-id steps SHALL follow Q1.
3. Legacy `## Standing rulings` and `charter:` lines in an existing `foreman.md` SHALL be handled per Q2.

### Requirement 4: Human-only actions named

**User Story:** As the human, I want every manual to say what only I can do, so that no agent tries it.

#### Acceptance Criteria

1. F SHALL list as human only: save or resolve the charter (`pernix project charter edit`), retire a ruling (`pernix project ruling retire`), project and item migrate (`pernix migrate`), grant or revoke a merge (`pernix pr grant-merge`, `pernix pr revoke-merge`), set Auto Approve, Auto Merge or skips (`pernix item auto-approve`, `pernix item auto-merge`, `pernix item skips`, except skips on a report-only One-Off), upgrade `pernix` and `pernixd`.
2. S `## Project` SHALL say charter edit and ruling retire are human only, ruling add and context add|rm foreman or human.
3. C SHALL say it writes nothing to the project store.
4. WHEN work needs one of these actions THEN F SHALL ask the human on an item thread (human-owned One-Off per `## Reaching the human` when no item fits) and SHALL NOT run it.
5. No manual SHALL tell an agent to run an R4.1 command; a named R4.1 command SHALL appear only in a sentence that says human only or never.

### Requirement 5: Merge rule (human 2026-11-28)

**User Story:** As the human, I want the merge rule exactly as ruled, so that review and requirement check always come first.

#### Acceptance Criteria

1. F's merge line SHALL keep its meaning: a PR is ready only after the independent Code Review and F's own requirement check, always; once ready, F merges only when the item's `autoMerge` is true or `pr.permission` is set; otherwise F records the verdict and leaves the merge to the human.
2. F SHALL read `pernix item show <id> --json` immediately before `gh pr merge` and SHALL NOT merge when both `autoMerge` is false and `pr.permission` is null at that read (the human may have revoked the grant or changed the value).
3. F and C SHALL read Auto Approve and Auto Merge only as the item's `autoApprove` and `autoMerge` in `pernix item show <id> --json`.
4. No manual SHALL contain `pernix settings`, `autoMergeDefault`, `autoApproveDefault`, `Use default` or text saying a default exists for Auto Approve or Auto Merge (NG7).

### Requirement 6: Create and retype

**User Story:** As the human, I want only me to give an item its Auto values, so that the foreman never grants itself a gate.

#### Acceptance Criteria

1. No `pernix item create` line in a manual SHALL carry `--auto-approve` or `--auto-merge`.
2. S `## Items` and F `## Board state` SHALL say: an agent create with `--auto-approve` or `--auto-merge` is refused (exit 10, only the human may set them); create without them; the human sets them.
3. F SHALL say: `pernix item edit <id> --type one-off` on a Spec exit 10 with an Auto Approve or Auto Merge refusal means the human set a value; leave the type unchanged, tell the human on the item's thread, wait.
4. WHEN a create is refused that way THEN F SHALL rerun it without the flag and tell the human on the new item's thread which value was asked for.

### Requirement 7: Version and upgrade text

**User Story:** As an agent, I want the upgrade note to name both binaries, so that I never report a half upgrade as fixed.

#### Acceptance Criteria

1. S `## Reach` SHALL say the session bootstrap installs or upgrades `pernix` and `pernixd` together.
2. S exit 4 row SHALL say: CLI and daemon protocols differ; `pernix` and `pernixd` must be upgraded together; stop and report.
3. F SHALL treat exit 4 (`protocol mismatch: pernix <a>, pernixd <b>`) as human only: a thread asking the human to upgrade `pernix` and `pernixd` together; no retry, no install.
4. No manual SHALL name a protocol number or a single-binary upgrade.
5. `src/pernix/VERSION` SHALL be `0.0.5`.

### Requirement 8: Empty project store

R8.2 amended after independent review (foreman msg_e1c5aa8369ef, 2026-11-29).

**User Story:** As the human, I want the manuals to work before and after I run the cutover, so that nothing breaks while the store is empty.

#### Acceptance Criteria

1. IF the project has no charter, no active ruling or no context (empty view, exit 0) THEN F and C SHALL proceed with the item's description and item rulings, SHALL NOT read `plan.md`, `registry.md` or any other file for them, and SHALL NOT ask the human to migrate.
2. IF a project read exits 16 THEN F SHALL check the key against `pernix item show <id> --json`; a read of a known project exits 0; IF its view has `repos` 0 or a non-empty `unreadable` THEN F SHALL treat project data as unknown for that wake, SHALL NOT treat rulings as empty, SHALL NOT auto-approve or merge on the strength of no rulings, SHALL proceed only on item-level facts, and SHALL name the gap on the item thread and in any verdict it posts; exit 18 occurs only on project writes (R2.7).
3. WHEN the human migrates THEN no manual text SHALL need to change.

### Requirement 9: Other changed behaviour

**User Story:** As the human, I want every manual line the four specs made wrong fixed, so that agents get one answer.

#### Acceptance Criteria

1. C `## Watch lines` `dag` SHALL handle an override by the foreman or the human the same way (F6).
2. S exit 16 row SHALL read: no such item, thread, file, project, ruling or context entry (F12).
3. F `## Gates` SHALL handle a pending doc after a default flip per Q4 (F15).
4. Every row F1-F15 SHALL be fixed or carry a ruled question; design SHALL map each row to its section and test.

### Requirement 10: Commands checked against the CLI

**User Story:** As a maintainer, I want every manual command checked against clap, so that a rename breaks a test, not an agent.

#### Acceptance Criteria

1. WHEN tests run THEN every `pernix <words…>` in a code span or block of F, C or S SHALL match a CLI form, and every `--<flag>` SHALL be a long flag of that form (`tests/helpers/cli-forms.mjs` `formOf`, `formFlags`), project forms included.
2. WHEN tests run THEN each command line SHALL also carry every required argument of its clap form (e.g. `--why` on `project context add`, `--file` and `--base` on `project charter edit`, one of `--quote` or `--quote-file` on `project ruling add`, the `<id>` positional), by the mechanism Q5 rules.
3. WHEN tests run THEN every exit code a manual names next to a `pernix` command SHALL exist in that command's exit family (`crates/pernix-cli/src/exit.rs`).
4. The role table test SHALL hold a row per project command a manual names: FM allowed for ruling add, context add, context rm; FM refused for charter edit, ruling retire, migrate, grant-merge, revoke-merge; AS refused for every project write; checked against `crates/pernix-rules/src/project.rs`, `crates/pernix-rules/src/pr.rs`, `crates/pernix-api/src/migrate.rs`.
5. A test SHALL assert R5.4 words absent from every manual, R6.1 (no Auto flag on a create line) and R7.4 (no protocol number).

### Requirement 11: Existing tests and safety

**User Story:** As the human, I want proof with no risk to my machine.

#### Acceptance Criteria

1. `tests/unit/pernix-manuals.test.mjs`, `tests/unit/pernix-skill.test.mjs` and every other `tests/unit` test SHALL stay green; no test removed, skipped or `#[ignore]`d; no needle dropped except one design names with the replacing needle.
2. `M1 files unchanged` SHALL keep every pin except `src/pernix/skills/pernix/SKILL.src.md`, whose sha256 SHALL become this spec's final bytes.
3. `version bumped to 0.0.4` SHALL assert VERSION not below `0.0.4` and equal to every emitted manifest; a new `version bumped to 0.0.5` SHALL assert `0.0.5`.
4. S `sections in order` SHALL list `## Project`; F stays at most 24 000 bytes, S at most 16 384, C files at most 24 000; no existing rule cut to fit (over -> ask).
5. Tests SHALL read sources as text and SHALL NOT build or run `pernix`, `orca`, `gh`, `claude`, `agy` or `opencode`; scratch HOME via `tests/helpers/isolated-env.mjs`; no network.
6. No manual SHALL contain a Monitor, watch script, re-arm or poll loop (M2 R2 tests unchanged).

### Requirement 12: Acceptance checks

#### Acceptance Criteria

1. Gate (each under a hard timeout, env without `CLAUDE_CONFIG_DIR` and `ORCA_*` by explicit `unset` lines): `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`; `node scripts/build.mjs --check`; `cargo test -p pernix-svc --test tripwire --locked`.
2. Evidence (coordinator): local CI evidence run plus Linux `ubuntu:24.04` non-root run of the check job, both green, recorded in `evidence-local.md`.
3. Closeout SHALL hold a requirement-to-test table, F1-F15 with final section, deviations, and NG2 (FU3) listed as still open.

## Non-Functional Requirements

### Code Architecture and Modularity
- One source per manual; harness overrides body-only where text differs (M2 rule).
- Reuse `scripts/build.mjs`, `tests/helpers/cli-forms.mjs`; no new dependency, tool or action.

### Performance
- Manuals add no running process; reads on demand only.

### Security
- No agent self-grants: no Auto value on create, no grant, no ruling retire, no charter edit (R4, R6).
- No real user name, home path, private repo name or token-shaped literal in committed files.

### Reliability
- Every retried write uses the same `--key` (R2.7).
- Tests deterministic, no sleeps, no network.

### Usability
- Agent text terse; human-facing posts plain full sentences (M2 rule).

## Open questions

1. [ ] **Q1. Foreman run id home.** Project store holds no run id. (O1) Keep `.pernix-foreman/foreman.md` with only `foreman run: <id>`; drop `charter:` and `## Standing rulings`. Tests `foreman state file is foreman.md only`, `run id from foreman.md` stay. (O2) Drop the file; always the `run-list` objective lookup. Cost: M2 LM4 multi-match risk on every restart. **Rec: O1.**
2. [ ] **Q2. Rulings and charter pointer already in `foreman.md`.** `pernix migrate` does not read `foreman.md` (P4), so rulings M2's foreman recorded there are lost at cutover. `foreman.md` rulings carry no project. (O1) F, once, opens a thread listing each legacy ruling and asking which project it belongs to; after the answer, records each with `pernix project ruling add --project <key> --quote "<verbatim>" --given <date>T00:00:00Z` unless `pernix project rulings --all --json` already holds that quote, then deletes the section and the `charter:` line; until then F reads both. (O2) Same, but F maps a ruling to the only project when it serves one, asking only when several. (O3) The human re-records them in the UI; F only lists them in one thread. **Rec: O2.** Charter pointer: thread asks the human to save the charter (H only).
3. [ ] **Q3. Rulings for A and workers until FU3.** Prompts carry none (P5). (O1) C adds one line to A's `--goal`: read active rulings with `pernix project rulings --project <key> --json`; workers get none. (O2) C only checks A's docs against rulings itself. **Rec: O1.** Cheap, A writes against rulings first time.
4. [ ] **Q4. Pending doc after an Auto Approve default flip to On.** No wake (P8, auto-approve SL2); doc waits until the foreman next reads that item. (O1) F states the limit only. (O2) F's start sweep also takes items with a submitted doc and `waiting: human` whose `autoApprove` now holds that doc, and runs `## Gates` on it. Design checks `pernix item list --json` carries the flag. **Rec: O2.** No new wake, uses an existing sweep.
5. [ ] **Q5. "Parses against clap" mechanism.** (O1) Extend the node text parse of `crates/pernix-cli/src/cli.rs` in `tests/helpers/cli-forms.mjs` with required args, arg groups and positional counts per form (R10.2); no build. (O2) Rust test in `crates/pernix-cli/tests` running `Cli::try_parse_from` on each manual line with placeholders filled. Real clap, but a change under `crates/` (NG1). **Rec: O1**, keeps NG1 and M2 R15.5 (tests never build `pernix`).
