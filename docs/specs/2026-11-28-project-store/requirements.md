---
status: approved
createdAt: 2026-11-28T17:51:05Z
updatedAt: 2026-11-28T18:02:01Z
approvedAt: 2026-11-28T18:02:01Z
---

# Requirements: Project store and W4 follow-up routes (Rust)

**Spec ID:** 2026-11-28-project-store
**Author:** architect worker, task_7efc7190cf44; revision 1 task_24bd53bf5f03

## Introduction

Plan P82. Rust side of W4 follow-up: data and routes for designed UI with none today (`docs/specs/2026-11-28-assignee-ui/closeout.md` section 4, FU1). Next web spec (W5) builds UI on it.

Scope: (1) project store: charter, standing rulings, context, project history (screen 11); (2) DAG rework-cap override reachable from the web; (3) read fields `DaemonInfo` host, `OrcaView` socket path and terminals-with-items count, `AssignmentView` push time; (4) Steps checklist deferred (Q3); (5) `pernix migrate` imports plan.md charter and standing rulings. CLI parity (K14) for every new route.

Source keys: **K** = charter (foreman plan.md), **PR** = proposal.md, **DN** = design notes (approved designs, P41 ruling 2026-11-17), **WM** = research/workflow-model.md.

### Today (main `ef2bf47`)

- **F1.** No project data anywhere. Store layout (`crates/pernix-store/src/layout.rs`): `pernix.toml`, `.gitattributes`, `<login>/items/<id>/…`, `quarantine/`. `SCHEMA = 1` (`crates/pernix-store/src/worktree.rs:16`); `> 1` -> `SchemaTooNew` on writes, reads continue (store R1.6).
- **F2.** Per-item ruling exists: `CommandKind::RecordRuling { quote }`, H or FM (`crates/pernix-rules/src/fields.rs:95`), history `Op::Ruling`, CLI `pernix item ruling`. Quote validator `check_quote` 1-8192 B; body `check_body` 0-65536 B; reason `check_reason` 1-2048 B, not blank (`crates/pernix-model/src/text.rs`).
- **F3.** Older store merge (`crates/pernix-store/src/merge.rs` `path()`): non-item path changed only on theirs -> theirs taken; `*.jsonl` changed both sides -> union; other file changed both sides -> quarantine `KeptBoth`. Index scans only `<login>/items/` (`crates/pernix-store/src/index.rs:139`). Line DTOs `deny_unknown_fields` (`crates/pernix-store/src/lines.rs`, incl. `AssignLine`).
- **F4.** DAG override: `DagCommand::Override { coord, reason }`, roles FM or H (`OVERRIDE_BY`, `crates/pernix-rules/src/dag.rs:25`), coord must be escalated, reason `check_reason`. It is a plain command on `POST /api/items/{id}/commands` (`crates/pernix-engine/src/core.rs:699-705`), route `On::Both` (`crates/pernix-api/src/routes.rs:180`). `POST /api/items/{id}/dag` (`On::Cli`) carries only check/record/abort. Web cannot send it: `CommandKind::Dag` is `ts(skip)` (`crates/pernix-model/src/command.rs:248`, "the web never sends it", spec-engine D6). CLI `pernix spec event override --coord --reason`. Closeout claim "CLI listener only" is about the TS type, not the route.
- **F5.** `AssignmentView.last_pushed: Option<GitSha>`, no time (`crates/pernix-model/src/wire.rs:811`). Every `RecordPush` appends history `Op::Push(sha)` with event time (`crates/pernix-rules/src/assignment.rs:76-95`). Assignment line has no time key for push.
- **F6.** `DaemonInfo` has no host; `OrcaView` has `terminals`, `projects`, no socket path, no items count (`crates/pernix-model/src/wire.rs:1575`, `:1629`). Orca socket path comes from `pernix-orca` discovery (`crates/pernix-orca/src/discovery.rs`).
- **F7.** `PROTOCOL = 4` (`crates/pernix-api/src/lib.rs:45`, `crates/pernix-cli/src/conn.rs:12`); `/healthz` mismatch refuses both ways (`crates/pernix-cli/src/http.rs:276`). Wire structs decode leniently (1 `deny_unknown_fields` in `wire.rs`).
- **F8.** Migrate skips plan.md header, "Pernix charter …", "Standing human rulings …" and NEXT lines, reported by line range (`crates/pernix-cli/src/migrate/plan.rs:126-139`, migrate closeout DV5). Migrate route `POST /api/repos/migrate` `On::Cli`, H only (`human_only(Create)`, migrate closeout DR8).
- **F9.** Markdown renderer enables task lists (`crates/pernix-api/src/markdown.rs:24`): `- [ ] x` in an item description renders as a read-only checkbox today.
- **F10.** Route parity test `crates/pernix-cli/tests/parity.rs`: every non-UI-only route needs a CLI form.
- **F11 (project model, Q4).** An Orca project holds a list of repos: `Project { id, name, repo_ids }` (`crates/pernix-orca/src/snapshot.rs:124-128`), parsed from `project.list` `sourceRepoIds` (`crates/pernix-orca/src/schema.rs:1326`). Pernix has no project entity of its own: `Item` stores a free `project: ProjectKey` (1-64 chars, `crates/pernix-model/src/text.rs:100`) beside `repo: RepoKey` (`crates/pernix-model/src/item.rs:30-31`); create never checks the pair (item-form design C1). One index spans every open repo; the board filters by the item's stored project string across repos (`crates/pernix-engine/src/board.rs:28`), so one project's items in several repos show on one board today.
- **F12 (project key, Q4).** `RepoRow.project` is the Orca project display name (`crates/pernix-engine/src/status.rs:73-78`); `ProjectRow.key` is the Orca project id (`status.rs:141-148`). The web create form (`web/src/form/state.ts:83-91`) and migrate (migrate design D3) send `RepoRow.project`, so stored item `project` values are display names, while `projectLabel` looks names up by id (`web/src/text/labels.ts:136`). A repo in two Orca projects maps to the first (`status.rs:76`). Orca repo and project ids are assigned by each Orca install; equality across machines is not proven. `Repo.remote` (`gitRemoteIdentity.canonicalKey`, e.g. `github.com/o/r`, api-gaps design) is the machine-independent repo identity.
- **F13 (data placement, Q4).** Data lives per repo: each repo has its own `pernix` branch, synced only with that repo's remote; the daemon writes only own-login dirs (`<login>/…`) and pushes per repo push policy (`crates/pernix-store/src/remote.rs:256`). A clone opens only the repos its Orca lists.

### Design sources

- Screen 11 (`design/screens/system/build.py:353-612`). DN "Charter": "Markdown with a goal and numbered points (K1, K2, …)." "You edit it in the UI or with pernix project charter edit. The foreman may propose a new version; it waits in a thread on the project until you accept it." "Every save is a history event with the previous text. Nothing is lost." Card meta "Edited by you · <time>".
- DN "Standing rulings": "A ruling is your decision, quoted word for word, with when and where you gave it (UI, thread on an item, or verbal to the foreman)." "The foreman records verbal rulings with your quote; you can add one in the UI. Only you can retire a ruling. Retired rulings leave the list and stay in history." "Agents receive the active rulings with every dispatch prompt."
- DN "Context": "Pointers, not copies: repo paths on the default branch or external links, each with one line on why it matters." "You and the foreman may add or remove context. Agents read but do not edit it."
- DN "What it is": "One page per Orca project." "Project means the Orca project. Its repos are listed under Repos." "Empty: a new Orca project with no charter. The board still works without one."
- Screen 12 (`design/screens/system/build.py:669-686`, `:731`): "pernixd on mac-studio", "Runtime socket ~/.orca/runtime.sock", "Terminals 14 · 6 with Pernix items".
- Screen 08 (`design/screens/item/build/p8_assign.py:24-66`): "Last push 4e1b9c0 · 6m ago"; "You hold this item" card with a "Steps" checkbox list. DN for 08 say nothing on steps.

## Alignment with Product Vision

- PR 1.3: "A project page holds the charter, standing rulings and context pointers that sit in the plan.md header today (… required before plan.md can go)." M3 cutover cannot delete plan.md until this lands (migrate closeout section 7).
- K12: every project change in project history with time and actor.
- K14: every new route has a CLI form (R11).
- K16: project data on the `pernix` branch, synced between clones.
- K18: reads from memory, no per-request disk read.

## Rulings and binding inputs

- **RL1 (foreman brief):** Rust only: model, rules, store, engine, api, cli. `web/` untouched except regenerated `web/src/api` (never hand-edited). threads-docs-ui owns `web/`; second to merge merges main and regenerates.
- **RL2 (foreman brief):** writers per approved rules (Q2 ruled).
- **RL3 (foreman brief):** synced branch: R6 probe on base code, result to the foreman before any format lands.
- **RL4 (foreman brief):** LIVE ORCA FORBIDDEN. Fakes only; scratch HOME and data dirs; tripwire `crates/pernix-svc/tests/tripwire.rs` and check-pm stay green; `tests/unit` manuals and skill tests green without manual edits.
- **RL5 (human):** pnpm only; Preact kept; `record-ci` roles unchanged; no `#[ignore]` on main; generated types commits at most 8 new `web/src/api/*.ts` files, else escalate.
- **RL6 (P41 ruling 2026-11-17):** approved designs incl. notes are binding. Rulings win over designs, designs over proposal.
- **RL7 (foreman gate 2026-11-28):** requirements approved with Q1-Q3, Q5-Q11 ruled (see Open questions). Revision 2: foreman approved requirements with Q4 = O2 and four design conditions (Q4).

## Goals

- **G1.** Each Orca project has a charter (markdown, versioned, previous text kept), a standing rulings list (add, retire) and a context list (add, remove), readable by every authenticated actor over both listeners and CLI.
- **G2.** Writes allowed per Q2 ruling; every other actor refused, nothing written.
- **G3.** Project data lives on `pernix` branches, syncs between clones, survives two-clone edits without loss, and writes work for a project over several repos (Q4).
- **G4.** Older daemon on another clone stays safe (R6 probe) and `PROTOCOL` stays 4.
- **G5.** H overrides a DAG rework cap from the web (UI listener), FM from the CLI, reason mandatory.
- **G6.** `DaemonInfo` host, `OrcaView` socket path and terminals-with-items count, `AssignmentView` push time served on both listeners.
- **G7.** Steps and foreman charter proposals deferred and listed in the closeout with what each needs.
- **G8.** `pernix migrate --foreman` imports plan.md charter and standing rulings into the project store, H only, idempotent, never re-adding a retired migrated ruling.

## Non-goals

- **NG1.** Any `web/` change except regenerated `web/src/api`. W5 builds the UI (RL1).
- **NG2.** `SystemStatus` footprint fields. Owned by P14.
- **NG3.** Plugin manuals and skills (`src/pernix`, `pernix/`). New verbs listed as FU1, FU4.
- **NG4.** Auto Approve default. P81.
- **NG5.** Item revoke control. Route exists (`revoke-merge`); web only.
- **NG6.** Project threads and foreman charter proposals (Q2 ruled: deferred, R9.2).
- **NG7.** Active rulings in dispatch prompts (Q10 ruled: deferred, FU3).
- **NG8.** `pernix watch` lines for project changes (Q9 ruled).
- **NG9.** Steps data (Q3 ruled: deferred, R9.1).
- **NG10.** plan.md header, NEXT lines, `ruling:` lines inside Queue entries. Stay as migrate shipped (DV5, DV6).
- **NG11.** Other developers' (non-own login) project data (SL1).
- **NG12.** Fixing F12 (items store the Orca display name as `project`). Pre-existing; FU5.

## Requirements

### Requirement 1: Charter

**User Story:** As the human, I want one versioned charter per project, so that agents check every item against it and no text is lost.

#### Acceptance Criteria

1. WHEN any authenticated actor reads a project's charter THEN the daemon SHALL return the markdown source, its version, who saved it and when; IF none saved THEN it SHALL return an empty charter (no error) (DN "Empty").
2. WHEN H saves a charter with the version it edited THEN the daemon SHALL store the new text as a new version and append a project history event holding the previous text, actor and time.
3. IF the saved-from version is not the current version on this clone THEN the save SHALL be refused with a conflict naming the current version, nothing written. WHEN two clones each saved the charter from the same version and then sync THEN the daemon SHALL surface a charter conflict to the UI (how the UI learns of it is a design point), and the losing text SHALL stay in project history (Q4 condition 2).
4. IF the actor is not H (foreman, other agent, System) THEN the save SHALL be refused `HumanOnly` naming the action, nothing written (Q2).
5. IF the text fails `check_body` (over 65 536 B) THEN the save SHALL be refused `BadRequest`, nothing written.
6. WHEN a save repeats an idempotency key THEN the daemon SHALL return the first result and write nothing more.
7. WHEN the charter is read for display THEN it SHALL be renderable by the daemon's markdown renderer, sanitized, same as item descriptions.

### Requirement 2: Standing rulings

**User Story:** As the human, I want my rulings quoted word for word on the project, so that agents follow them and only I end them.

#### Acceptance Criteria

1. WHEN any authenticated actor lists rulings THEN the daemon SHALL return active rulings, oldest first, each with id, verbatim quote, when given, source (ui, thread, verbal, migrated), optional cited item id, recorder and record time.
2. WHEN H or FM adds a ruling THEN the daemon SHALL store the quote byte for byte and append a project history event; IF no given time is sent THEN given time SHALL be the record time.
3. IF the quote fails `check_quote` (empty or over 8192 B) or the cited item id is malformed THEN add SHALL be refused `BadRequest`, nothing written.
4. WHEN H retires an active ruling THEN it SHALL leave the active list and stay readable in project history with retirer and time.
5. IF the ruling id is unknown or already retired THEN retire SHALL be refused not-found or conflict, nothing written.
6. IF an agent other than FM, or System, adds, or anyone but H retires THEN the call SHALL be refused with a rule refusal naming the action, nothing written (Q2).
7. WHEN add or retire repeats an idempotency key THEN the daemon SHALL return the first result and write nothing more.
8. WHEN a ruling is added THEN no item history SHALL change (per-item `RecordRuling` stays separate, F2).
9. WHEN any authenticated actor on the CLI listener (verified agent of any role, foreman, unclaimed terminal) runs `pernix project rulings --json` THEN it SHALL print active rulings only; WHEN run with `--all` THEN it SHALL also print retired rulings with retirer and retire time (Q10).

### Requirement 3: Context

**User Story:** As the human, I want pointers to the documents agents read before they plan, so that the project page replaces the plan.md header.

#### Acceptance Criteria

1. WHEN any authenticated actor lists context THEN the daemon SHALL return entries in add order, each with id, kind (path or link), target, one-line why, adder and time.
2. WHEN H or FM adds an entry THEN the daemon SHALL store it and append a project history event.
3. IF kind is path and the target is absolute, contains `..`, a backslash or a control character THEN add SHALL be refused `BadRequest`; IF kind is link and the target is not `https://` or `http://` THEN refused `BadRequest`; IF why fails `check_reason` or holds a newline THEN refused `BadRequest`. Nothing written on refusal.
4. WHEN H or FM removes an entry THEN it SHALL leave the list and stay readable in project history.
5. IF the entry id is unknown or already removed THEN remove SHALL be refused not-found, nothing written.
6. IF the actor is an agent other than FM, or System THEN add or remove SHALL be refused with a rule refusal naming the action (DN "Agents read but do not edit it").
7. WHEN add or remove repeats an idempotency key THEN the daemon SHALL return the first result and write nothing more.

### Requirement 4: Project scope and history

**User Story:** As a client author, I want every project call keyed by Orca project, so that the page switcher and CLI address one project.

#### Acceptance Criteria

1. WHEN a call names a project key Orca lists THEN it SHALL act on that project; IF the key is unknown THEN it SHALL be refused not-found.
2. IF none of the project's repos is open on this clone with a `pernix` data branch THEN writes SHALL be refused `Unavailable` naming the reason, and reads SHALL return empty. A project with several repos SHALL accept writes whenever at least one of its repos is open.
3. WHEN any authenticated actor reads project history THEN the daemon SHALL return every project event newest first with kind (charter-saved, ruling-added, ruling-retired, context-added, context-removed, migrated), actor, time and payload; charter-saved SHALL carry the previous text.
4. WHEN reads fold project data THEN they SHALL fold every own login and every open repo of the project, deduplicated by event id: charter = current version per R5.4; rulings and context = union by id, a retire or remove anywhere applying.
5. WHEN project data changes THEN open UI clients SHALL receive an event on the existing UI event stream; no `pernix watch` line SHALL be emitted (Q9).

### Requirement 5: Storage on the data branch

**User Story:** As the human, I want project data synced like items, so that both my machines show the same charter.

#### Acceptance Criteria

1. WHEN project data is written THEN the store SHALL write the same event, with one event id, under the clone's own login dir on the `pernix` branch of every repo of the project open on this clone, commit and push each through the existing debounce, commit and push path, and never write another login's dir.
2. WHEN project files are saved, loaded and saved again THEN files SHALL be byte-identical.
3. WHEN two clones change rulings or context between syncs THEN the merge SHALL keep both sides' events (no loss, no quarantine).
4. WHEN two clones save the charter between syncs THEN the fold SHALL pick the current version by an order of version number plus a deterministic tie-break that does not depend on the two machines' wall clocks alone, the same on every clone; the other text SHALL stay readable in project history; nothing SHALL go to quarantine because of project files (Q4 condition 2).
5. WHEN the daemon opens a store with project files that fail to parse THEN that repo's project data SHALL read as unavailable with a store error report, item reads SHALL be unaffected, and nothing SHALL be rewritten.
6. WHEN project data is read THEN the daemon SHALL serve it from memory, loaded at open and after each fetch; no disk read per request (K18).
7. WHEN a write reaches some project repos and fails on another THEN the written repos SHALL keep the event, the failing repo SHALL be reported like a failed item write, the write SHALL report success only when at least one repo holds the event, the response SHALL say in plain words how many of the project's repos hold it, and the next write or sync SHALL complete the remaining repos without a duplicate event; a retry with the same idempotency key SHALL write only the repos that lack the event. Tested through the store failure seam (Q4 condition 3).
8. WHEN project files are written THEN their paths SHALL carry no Orca project id or name (F12), so a renamed Orca project or a repo moved between projects keeps its data.

### Requirement 6: Older daemon on the synced branch (RL3)

**User Story:** As the human, I want an older `pernixd` on another clone never to damage project data it does not know, so that upgrading one machine first is safe.

#### Acceptance Criteria

1. WHEN an older `pernixd` (store code of main `ef2bf47`) fetches, fast-forwards or merges a branch holding project files written by the new daemon THEN it SHALL treat them read-side only: no rewrite, quarantine, commit, push or seal because of them; a diverged merge SHALL keep the remote project files byte for byte; its item reads SHALL be unaffected. Proven by a probe test against `ef2bf47` store code, landed before any format change (auto-merge-default D13 precedent).
2. IF R6.1 cannot be proven THEN store `SCHEMA` SHALL bump to 2 so older daemons refuse writes (store R1.6).
3. WHEN the R6.1 result is known THEN the coordinator SHALL tell the foreman which outcome holds before any format lands.

### Requirement 7: DAG rework-cap override from the UI listener

**User Story:** As the human, I want to grant an escalated coord one more rework round from the web, so that I do not need a terminal.

#### Acceptance Criteria

1. WHEN H sends a DAG override (coord, reason) on the UI listener through `POST /api/items/{id}/commands` for a Spec item In Progress whose coord is escalated THEN the daemon SHALL grant one more rework round and record `Op::Dag` Override with the reason, as the CLI path does today (F4). No new route (Q7).
2. WHEN FM sends the same override on the CLI listener (`pernix spec event override`) THEN behaviour SHALL be unchanged.
3. IF the reason is empty, blank or over 2048 B THEN the override SHALL be refused `BadRequest`, nothing written.
4. IF the coord is not escalated THEN refused `NotEscalated`; IF the actor is neither H nor FM THEN refused `ActorNotAllowed { action: SpecDagOverride }`; IF a DAG lease is held by another actor THEN refused `Busy`. Nothing written on refusal.
5. WHEN generated types are regenerated THEN `web/src/api` SHALL carry the override command shape (coord, reason) the web can send and SHALL NOT expose materialize, round or verdict DAG commands (spec-engine D6 kept for those).

### Requirement 8: Read fields

**User Story:** As the human, I want the System and Assignments panels to show host, socket, terminal count and push time, so that the designed text has data.

#### Acceptance Criteria

1. WHEN `GET /api/system` is served THEN `DaemonInfo` SHALL carry an optional `host`: the machine's host name read once at start; absent when the OS gives none.
2. WHEN `GET /api/system` is served THEN `OrcaView` SHALL carry an optional Orca runtime socket path (Windows: pipe name) the reader last discovered; absent when none discovered.
3. WHEN `GET /api/system` is served THEN `OrcaView` SHALL carry an optional count of distinct terminals in the last Orca snapshot whose handle holds an open assignment record (end unset) of an indexed item; absent when Orca is unavailable (Q8).
4. WHEN an item is served with assignments THEN each `AssignmentView` with `lastPushed` SHALL carry an optional push time: the time of the latest history `push` event with that SHA within the record's start and end; absent when no push (Q8).
5. WHEN any of R8.1-R8.4 changes THEN no stored file format SHALL change (Q8).

### Requirement 9: Designed but not built (closeout listing)

**User Story:** As the foreman, I want deferred designed features listed with what they need, so that they are not dropped.

#### Acceptance Criteria

1. WHEN the spec closes THEN the closeout section "Designed but not built" SHALL list the Steps checklist (screen 08, "You hold this item"), needing steps data on the item, commands and a route; reason: a new stored item key makes items `Corrupt` for an older daemon (F3 `deny_unknown_fields`, auto-merge-default R9 finding), so building it needs a store `SCHEMA` bump. Interim: a description task list renders as checkboxes (F9). No steps field, command or route SHALL be added here (Q3).
2. WHEN the spec closes THEN the same section SHALL list foreman charter proposals (DN "The foreman may propose a new version; it waits in a thread on the project until you accept it"), needing project threads (threads belong to one item today, PR decided-by-default 9) and an accept action for H (Q2).

### Requirement 10: Migrate charter and standing rulings

**User Story:** As the human, I want `pernix migrate` to bring my plan.md charter and rulings onto the project page, so that plan.md can be deleted at M3.

#### Acceptance Criteria

1. WHEN `pernix migrate --foreman <dir>` reads a plan.md section whose heading starts with `Pernix charter` THEN it SHALL save the section body verbatim, HTML comment lines included, as the target project's charter.
2. WHEN it reads a section whose heading starts with `Standing human rulings` THEN each top-level bullet SHALL become one ruling, quote verbatim (bullet marker stripped), source migrated, given time `YYYY-MM-DDT00:00:00Z` from a `(YYYY-MM-DD)` in the heading else the run time; every other line in that section SHALL stay skipped and reported by line number.
3. WHEN run with `--dry-run` THEN it SHALL report the charter and ruling counts a real run would write and write nothing.
4. WHEN run again on the same sources THEN the charter and every ruling whose exact quote matches a stored ruling, active or retired, SHALL report `existing` and nothing SHALL be written; IF the stored charter differs from the source THEN it SHALL report `changed` and SHALL NOT overwrite (migrate NG6 rule).
5. IF the caller is not H (agent, foreman, System) THEN migrate SHALL be refused `human-only` as today (DR8), nothing written.
6. WHEN migrate writes project data THEN project history SHALL record a `migrated` event per charter and ruling with actor H.
7. WHEN migrate runs THEN the target project SHALL be the target repo's project, and the header, NEXT lines and Queue `ruling:` lines SHALL stay as today (NG10).
8. WHEN a migrated ruling has been retired and migrate runs again on the same plan.md THEN it SHALL report that ruling `existing` and SHALL NOT re-add it. Test: `rerun_does_not_readd_retired_ruling` (Q11).

### Requirement 11: CLI parity (K14)

**User Story:** As the human, I want the CLI to do what the project page does, so that K14 holds.

#### Acceptance Criteria

1. WHEN a project route is added THEN a `pernix project …` form SHALL exist for it: charter read, charter edit from a file (`pernix project charter edit`, DN), history, rulings list (`--all`, R2.9), ruling add, ruling retire, context list, context add, context remove; each with `--json` and `--project <key>`, default the project of the repo at the current directory.
2. WHEN a CLI write is refused THEN it SHALL print the refusal and exit with the existing code for that refusal class (rule 10, conflict, not-found, bad request).
3. WHEN `crates/pernix-cli/tests/parity.rs` runs THEN it SHALL pass with every new route mapped.
4. WHEN `pernix daemon status --json` / system and `pernix item show --json` run THEN their JSON SHALL carry the R8 fields.
5. WHEN `tests/unit/pernix-skill.test.mjs` and `tests/unit/pernix-manuals.test.mjs` run THEN they SHALL stay green with no edit under `src/pernix` or `pernix/`.
6. WHEN any project read verb runs on the CLI listener THEN every authenticated actor SHALL be allowed (R2.9).

### Requirement 12: Wire and generated types

**User Story:** As a client author, I want old and new clients to keep decoding, so that nothing breaks across versions.

#### Acceptance Criteria

1. WHEN wire types change THEN every new response field SHALL be optional, no field removed or renamed, and `PROTOCOL` SHALL stay 4 (Q6); an old-bodies-decode test SHALL decode new JSON with today's types and today's JSON with new types.
2. WHEN a new CLI runs a project verb against an older daemon THEN it SHALL print one line naming the daemon as too old for that verb and exit non-zero, no panic.
3. WHEN generated `web/src/api/*.ts` change THEN they SHALL be regenerated from Rust in the same commit, never hand-edited, at most 8 new files per commit, else escalate (RL5).

### Requirement 13: Test safety

**User Story:** As the human, I want every test isolated, so that nothing touches my machine.

#### Acceptance Criteria

1. WHEN any test or gate runs THEN it SHALL use scratch HOME and data dirs, env without `CLAUDE_CONFIG_DIR` and `ORCA_*`, fakes for every external binary, loopback ephemeral ports and a hard timeout; tripwire and check-pm SHALL stay green; no `#[ignore]` SHALL reach main.
2. WHEN CI evidence is due THEN the coordinator SHALL ask the foreman "evidence slot?" before running it.

## Non-Functional Requirements

### Code Architecture and Modularity
- Project rules pure in `pernix-rules` (actor sets as data beside `H_FM`, `OVERRIDE_BY`); store owns file format and merge; engine owns memory state, fold and events; api owns routes; cli owns forms.
- Project data a separate store unit, not an item. Item code paths unchanged.
- No new crate. Host name via `libc` (unix) and `windows-sys` or env (Windows), already pinned.

### Performance
- Reads from memory, O(entries), no per-request disk I/O (K18).
- Open and fetch: project load adds at most one directory read per repo with project data.
- Zero-allocation unchanged-Orca-tick test stays green; terminals-with-items count computed on snapshot change, not per request.

### Security
- Actor checks in the daemon (rules), never only in a client.
- All bodies validated at the route (sizes per F2, path and link shape per R3.3).
- Socket path and host shown only on local listeners; never committed to the data branch.

### Reliability
- Writes through the store's existing atomic write, intent and recovery path.
- Unparseable project files never block item reads (R5.5).

### Usability
- CLI texts plain, no internal state names; refusals name what to do.

## Stated limits

- **SL1.** The project page shows own-login data only; a colleague's charter, rulings or context in a shared repo are not shown (foreman ruling at gate).
- **SL2 (Q2).** The foreman cannot propose a charter version on the project; it proposes in an item thread and H saves (R9.2).
- **SL3 (Q11).** The live plan.md charter is the Pernix charter while M3 migrates the claude-marketplace foreman data; it lands in whichever project the human's target repo belongs to.
- **SL4 (Q4 O2, accepted by the foreman).** A clone sees project events written by another clone only through a repo both have open. Two clones with no shared repo of the project see different data.

## Follow-ups

- **FU1 Manuals (M-track, NG3).** Foreman manual: record verbal project-wide rulings with `pernix project ruling add` (per-item `pernix item ruling` stays); maintain context with `pernix project context add|rm`. Coordinator manual: unchanged `pernix spec event override`.
- **FU2 W5 (web).** Charter, rulings, context cards and edit controls, project history, DAG Override dialog, host, socket path, terminal count, last push time.
- **FU3 Dispatch prompts (Q10).** Inject active rulings into every dispatch prompt (DN "Agents receive the active rulings with every dispatch prompt").
- **FU4 Manuals read the project store (Q10).** Foreman and coordinator manuals read `pernix project charter`, `pernix project rulings --json` and `pernix project context` instead of the interim `.pernix-foreman/foreman.md`.
- **FU5 Project key (F12).** Items store the Orca project display name as `project` while `ProjectRow.key` is the Orca id; a rename in Orca splits a project on the board. Needs its own spec.

## Open questions for the human

1. [x] **Q1 Split into two specs?** Rec O1: one spec. Ruled (foreman 2026-11-28): O1, one spec.

2. [x] **Q2 Who may write charter, rulings, context?** Design notes set it (RL6). Rec: charter H only; ruling add H or FM; ruling retire H only; context add and remove H or FM; reads every authenticated actor; System refused; migrate H only; foreman charter proposals deferred. Ruled (foreman 2026-11-28): writers as recommended; foreman charter proposals deferred and listed under closeout "Designed but not built" with what they need (project threads), not dropped (R9.2).

3. [x] **Q3 Steps checklist.** Design means a short checklist of manual steps on an item held by the human (screen 08). Rec O1 defer. Ruled (foreman 2026-11-28): defer; list it under "Designed but not built" with the SCHEMA reason (R9.1).

4. [x] **Q4 Where does a multi-repo project's charter, rulings and context live?**

   Facts. An Orca project holds a list of repos (`sourceRepoIds`, `crates/pernix-orca/src/snapshot.rs:124-128`). Pernix has no project entity: each item stores a free project string beside its repo (`crates/pernix-model/src/item.rs:30-31`), one index spans all repos, and the board groups one project's items across repos (`crates/pernix-engine/src/board.rs:28`), so a multi-repo board works today (F11). Data is per repo: each repo has its own `pernix` branch synced only with its own remote (F13). Stored item project values are Orca display names, while the API's project key is the Orca id (F12). Orca ids are not proven equal across machines. The repo remote identity (`github.com/o/r`) is machine-independent.

   Options. Single-repo behaviour is the same in every option: data in that repo's `pernix` branch under the own login dir.

   - **O1 Home repo by rule.** Data lives in one repo of the project. Rule: the project repo that already holds project data, else the one whose remote identity sorts first (byte order). Never named "home" in UI or CLI text.
     - Sync: one copy, synced through the home repo's remote only.
     - Clone without the home repo: reads empty, writes refused, naming the repo by its display name to open. If that clone holds data in another project repo, two homes exist until both repos meet on one clone. Then "lowest key among repos with data" wins, and the other copy is orphaned.
     - Repo set change: adding a repo with a lower key keeps the home, because data already exists. Removing the home repo from the project hides all data. The rule then picks a new, empty home.
     - Migrate: writes into the home repo, not the target repo, when they differ.
   - **O2 Copy to every open project repo, fold on read (rec).** Each write appends one event (one event id) to every project repo open on this clone. Reads fold all open project repos and own logins, deduplicated by event id (R4.4, R5.1).
     - Sync: each repo syncs alone. Union merge of event lines, plus latest-save-wins for the charter, makes copies converge.
     - Clone without some project repo: reads and writes work with the repos it has, refused only when it has none (R4.2). Events reach clones that share at least one repo (SL4).
     - Repo set change: an added repo gets new events only, while older events stay readable from the other repos. A removed repo leaves the fold, and its events stay in every other repo written while it was a member.
     - Migrate: one project write like any other, so it fans out to all open project repos.
     - Cost: N commits per write (N = open project repos, 2 today) and duplicated text, at most 64 KiB per charter version per repo.
   - **O3 Writer's repo, fold on read.** A write goes to one repo: the CLI's current-directory repo, else the web's chosen repo. Reads fold all open project repos.
     - Sync: per repo.
     - Clone without a repo: events written only into that repo stay invisible. One clone retiring a ruling stored in a repo the other clone lacks leaves it active there.
     - Repo set change: removing a repo loses its events.
     - Migrate: the target repo.
   - **O4 Human-chosen repo.** H picks the project's data repo once. The choice is stored as a pointer in every project repo.
     - Sync: one copy plus pointer lines in every repo.
     - Clone without the chosen repo: reads empty, writes refused.
     - Repo set change: removing the chosen repo needs a new choice and leaves data behind.
     - Migrate: refused until a choice exists.
     - Cost: a new setting and command that no design shows.

   **Rec: O2.** It is the only option where writes work on every clone that has any project repo. It needs no home rule, setting or pointer, so nothing internal is shown. It loses nothing when the repo set changes. It reuses the union merge already proven for item event lines. The cost is a few extra small commits per write. Paths carry no project id or name (R5.8), so the F12 key mismatch cannot strand data. R4.2, R4.4, R5.1, R5.7, R5.8 and SL4 are written for O2.

   Ruled (foreman 2026-11-28): O2 (fan-out, fold on read, dedup by event id). Design conditions, verbatim:
   - (1) state exactly which project key a stored event carries and make it the same key items use today, so project data and items split or stay together identically on an Orca rename; do not fix FU5 here, but add a test that pins the chosen behaviour and list FU5 in closeout follow-ups with what a fix needs.
   - (2) the charter 'latest save wins' needs a defined order that does not depend on wall clocks of two machines alone (version number plus a deterministic tie-break), and a save against a stale version must be refused on one clone and surfaced after a sync conflict on two (say how the UI learns of it; no silent loss of a charter text: the losing text stays in history).
   - (3) partial fan-out failure: the write reports success only when at least one repo holds the event, the response says how many repos hold it in plain words for the caller, and the next write or sync completes the rest without a duplicate (test with the seam).
   - (4) a repo added to the project later receives the existing events at the next write or a stated trigger, or reads fold without it: say which.
   - SL4 accepted as a limit.

5. [x] **Q5 Store `SCHEMA`.** Statement: new files only, no new key in an existing file; expected read-side only safe, no bump, conditional on the R6.1 probe against `ef2bf47` landing first; probe fail -> `SCHEMA` 2. Ruled (foreman 2026-11-28): accepted; probe result to the foreman before any format lands (R6.3).

6. [x] **Q6 `PROTOCOL`.** Statement: stays 4, every change additive (optional fields, new routes, a TS-only type); old-bodies-decode test. Ruled (foreman 2026-11-28): accepted, stays 4 (R12.1).

7. [x] **Q7 DAG override route.** Fact F4: already accepted on the UI listener via `POST /api/items/{id}/commands`; only the TS type is missing. Rec O1: no new route. Ruled (foreman 2026-11-28): no new route; export the override command shape to TS; tests as listed (R7).

8. [x] **Q8 Read field definitions.** Rec: push time derived from history `push` events, no stored key; terminals-with-items = distinct live terminals holding an open assignment record. Ruled (foreman 2026-11-28): accepted (R8.3-R8.5).

9. [x] **Q9 Live updates.** Rec: UI event stream event on project change; no `pernix watch` lines. Ruled (foreman 2026-11-28): accepted (R4.5, NG8).

10. [x] **Q10 Rulings in dispatch prompts.** Rec: defer. Ruled (foreman 2026-11-28): defer prompt injection, but rulings readable by agents now: `pernix project rulings --json`, active only by default, on the CLI listener for every authenticated actor (R2.9, R11.6); follow-ups FU3 (prompt injection) and FU4 (manuals read the project store).

11. [x] **Q11 Migrate mapping.** Rec: charter = section body verbatim; rulings = each top-level bullet (5 today, "Remote branches" included), given time = heading date; NEXT and other non-bullet lines skipped; rerun matches by exact quote. Ruled (foreman 2026-11-28): accepted; a rerun must not re-add a retired migrated ruling, with a test (R10.4, R10.8).
