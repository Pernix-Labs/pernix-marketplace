---
status: approved
createdAt: 2026-11-28T18:11:08Z
updatedAt: 2026-11-28T18:17:39Z
approvedAt: 2026-11-28T18:17:39Z
---

# Design: Project store and W4 follow-up routes (Rust)

**Spec ID:** 2026-11-28-project-store
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-28T18:02:01Z)
**Author:** architect worker, task_51a8bed9cd58; revision 1 task_05c9b42eb22c; revision 2 task_e328aff5c3cb

## Overview

Project data = one append-only event file per repo per own login, `<login>/project/events.jsonl` on each repo's `pernix` branch. Each event carries the same project key items carry. Writes go to every open repo of the project (fan-out, Q4 O2). Reads fold every readable repo and own login, deduplicated by event id. Fold is pure (rules). Engine holds the lines in memory, folds, repairs missing copies, serves views. Four new routes, four new `Action`s, 8 new TS files, `PROTOCOL` 4. DAG override: TS export only. Read fields: optional wire fields, no format change. Migrate: plan.md charter and rulings sections go through a new CLI-only project migrate route.

Base: main `ef2bf47`. Gate order: R6.1 probe first (D14).

## Code Reuse Analysis

### Existing Components to Leverage
- **`Repo::journal`** (`crates/pernix-store/src/repo.rs:853`, `id: Option<ItemId>`): intent, atomic append, crash recovery for project appends (`None` item).
- **Store merge `path()` + `union()`** (`crates/pernix-store/src/merge.rs:263`, `:104`): `*.jsonl` outside `items/` merges by line union, identical lines dedupe. Project file needs no merge code.
- **Commit / push / fetch path** (`Repo::due`, `commit`, `push_job`, `merge_fetched`): unchanged. Project appends ride the debounce.
- **Id kinds** (`crates/pernix-model/src/id.rs`): add `ProjectEventK ProjectEventId "pe"`.
- **Text validators** (`check_body`, `check_quote`, `check_reason`, `crates/pernix-model/src/text.rs`).
- **Roles** `creation_roles` (`crates/pernix-rules/src/roles.rs:55`): item-free roles for H, FM, other agent, System.
- **Refusals** `RuleError::HumanOnly`, `RuleError::ActorNotAllowed`, `IdempotencyConflict`; `CoreError::{BadRequest, Unavailable}`; `ApiError::NotFound(Box<str>)` (`crates/pernix-api/src/errors.rs`); store codes mapped to 409 by `store_status`.
- **`Who` extractor** (`crates/pernix-api/src/routes.rs:338`): UI = `Human`/`Ui`, CLI = verified agent or peer human. Reads need only `Who`.
- **Idempotency-Key extractor `Idem`** (`routes.rs:821`).
- **Markdown renderer** (`renderer(cache)`, `crates/pernix-api/src/markdown.rs`): charter HTML like `ItemView.description_html`.
- **`EventLog::push`** (`crates/pernix-engine/src/events.rs:333`): ring + broadcast; UI SSE filters by `for_ui`. Watch is fed from `Core::publish` metas, not the ring.
- **`TermIndex.by_handle`** (`crates/pernix-engine/src/verify.rs:41`) and `Core.open` (`Vec<Open>`, handles of open assignments).
- **Migrate CLI** (`crates/pernix-cli/src/migrate/{plan,mod,report}.rs`): section splitter, skip reports, `target_repo` (D3), local strict UTC parser (DI7), exit 40 partial.
- **Store probe precedent** `unknown_approval_from_remote_is_read_only` + `unchanged_by_sync` (`crates/pernix-store/tests/sync.rs:549-650`).
- **Write-failure seam** chmod `0o500` under `#[cfg(unix)]` (`crates/pernix-engine/tests/migrate.rs:803` precedent).
- **Parity** `FORMS` with `group` rows (`crates/pernix-cli/src/forms.rs`), `crates/pernix-cli/tests/parity.rs`.

### Integration Points
- **Orca snapshot** `Project { id, name, repo_ids }`: repo -> project key mapping, extracted from `status.rs:73-78` into one shared fn (D1).
- **Wire** (`crates/pernix-model/src/wire.rs`): new views and command, three optional fields, `CommandKind::Dag` TS member.
- **Generated types** `web/src/api` via `cargo xtask gen-ts`, one regeneration point (D17).
- **Web text arms** `web/src/text/rules.ts` `actionText` is exhaustive over `Action` (assertNever): pending DQ1.

## Architecture

```mermaid
graph TD
  subgraph clients
    UI[web UI listener]
    CLI[pernix CLI listener]
  end
  UI --> R[api project.rs routes]
  CLI --> R
  R -->|Who, Idem| E[engine project.rs Core::project_*]
  E -->|pure| F[rules project.rs fold + check]
  E -->|members by project key| M[Published snapshot: repo -> project key]
  E -->|append same line| S1[(repo A pernix branch login/project/events.jsonl)]
  E -->|append same line| S2[(repo B pernix branch login/project/events.jsonl)]
  S1 -->|fetch merge jsonl union| E
  S2 -->|fetch merge jsonl union| E
  E -->|event: project frame| L[EventLog ring + broadcast]
  L --> UI
```

Write path (D5):

```mermaid
sequenceDiagram
  participant C as caller
  participant E as engine
  participant A as repo A
  participant B as repo B
  C->>E: POST /api/project/commands?project=<key> (Idempotency-Key k)
  E->>E: fold(key); k seen? -> retry path
  E->>E: rules::project::check(fold, cmd, actor)
  E->>A: append_project(ev)
  E->>B: append_project(ev)
  B-->>E: Err (write failed)
  E-->>C: 200 {id, held 1, repos 2, summary}
  Note over E,B: next write, open or fetch merge: repair appends ev to B (absent id only)
```

## Design decisions

### D1 Project key (Q4 condition 1)
- Stored key = `ProjectKey` items carry today: the Orca project display name as served in `RepoRow.project` (F12). The web create form and migrate send that value, so items hold it.
- Shared fn `project_of(snap: &Snapshot, orca_repo_id: &str) -> Option<&str>`: first `Project` whose `repo_ids` contain the repo, its `name`. `status.rs` and project code both call it. No behaviour change in `status.rs`.
- Every project event line holds `project: <key>`. File paths hold no project id or name (R5.8).
- Read set for key K: every event with `project == K` in every readable open repo, own logins only. Not limited to repos Orca maps to K. Same as the board, which filters items by stored project string across all repos (`board.rs:28`).
- Write members for K: open, writable repos with `project_of == K` and readable project data.
- Orca rename: items and project data both keep the old key. The page for the new name is empty, and writes there go to the members under the new name. The old key stays readable through `--project <old>` and the route, like `GET /api/board?project=<old>`. Split and togetherness are identical for items and project data. Pin test `rename_splits_items_and_project_alike` (engine).
- Unknown key: not in Orca projects and no stored event carries it -> `not-found` id `project` (DV1).
- **Key on the wire (one rule):** every project route and `--project` take the stored key, which is the Orca project display name. Values that are equal today: `ProjectRow.name` = `RepoRow.project` = `BoardEntry.project` = `ItemView.project`. `ProjectRow.key` (Orca id) is not accepted and is not mapped. An id that does not equal a name answers `not-found` id `project`, like any unknown key. Facts behind the rule:
  - `RepoRow.project` is `p.name` (`crates/pernix-engine/src/status.rs:73-78`). `ProjectRow { key: p.id, name: p.name }` (`status.rs:141-148`).
  - Items store `RepoRow.project`: the create form sends it (`web/src/form/state.ts:83-91`), and so does migrate (migrate design D3).
  - The web sends no `?project=` today. `web/src/live.ts:202` calls `client.board()` with no query, and the board filters client-side on `e.project`, the stored name (`web/src/board/filters.ts:72`). The daemon filter compares the stored string (`crates/pernix-engine/src/board.rs:28`). So the project routes take what the board filter compares.
  - W5 gets the key from existing views with no lookup route: `ProjectRow.name` from `GET /api/system` `projects`, or `BoardEntry.project`. No new wire field. D17 count stays 8.
  - Pre-existing W4 defect: `web/src/project/ProjectPage.tsx:33-34` matches `e.project` and `r.project` against `p.key` (Orca id). Items and repos show only when an Orca id equals its name. W5 must match on `p.name` and keep `?p=<key>` for navigation only. Listed under FU2 and FU5.
- **Shape and encoding:** `parse_project_key` accepts 1-64 bytes of `[A-Za-z0-9._:/-]` (`crates/pernix-model/src/text.rs:152-162`): no spaces, `/` allowed.
  - The key travels as query parameter `project=` (D8), the same as `BoardQuery.project` (`GET /api/board?project=`). It is never a path segment, so `/` and `:` need no routing care. Clients percent-encode the value: the CLI with its existing `pct` (`crates/pernix-cli/src/build.rs:465`), the web with its client `query` option.
  - Absent or unparseable `project=` -> `BadRequest("project")`, exit 15.
  - An Orca project whose name fails the shape (e.g. holds a space) has no usable key. Its items cannot be created today either (`CreateItem.project` is a `ProjectKey`). Limit DL1.
  - Two Orca projects with one display name share one key, as their items already do. Limit DL2.
- FU5 in closeout: a fix needs stored keys moved to a stable id (Orca project id equal across machines, or a Pernix project id), a rewrite of item `project` fields and project lines, and a migration for older daemons (store `SCHEMA` bump, because `item.md` changes).

### D2 Storage format (R5)
- Path `<login>/project/events.jsonl`, `layout.rs` consts `PROJECT_DIR = "project"`, `PROJECT_EVENTS = "events.jsonl"`. No new key in any existing file.
- One line per event, fixed field order, compact JSON, `deny_unknown_fields` on read (store policy):

```
{"id":"pe_0a1b2c3d4e","k":"<idem key>","at":"2026-11-28T18:00:00.000Z","by":<actor>,"project":"<key>","op":"charter","v":3,"base":"pe_…"|null,"resolves":["pe_…"],"text":"<markdown>","origin":"plan.md:7-41"}
{"id":…,"k":…,"at":…,"by":…,"project":…,"op":"ruling","quote":"<verbatim>","given":"2026-11-23T00:00:00.000Z","source":"ui|thread|verbal|migrated","item":"it_…"}
{"id":…,"k":…,"at":…,"by":…,"project":…,"op":"retire","ruling":"pe_…"}
{"id":…,"k":…,"at":…,"by":…,"project":…,"op":"context","path":"docs/x.md"|"link":"https://…","why":"<line>"}
{"id":…,"k":…,"at":…,"by":…,"project":…,"op":"remove","context":"pe_…"}
```

  - `by`: the `actors.jsonl` actor encoding, inline.
  - `at`: store time text (`t(Millis)`).
  - Optional keys are omitted when absent: `origin`, `item`, `resolves` when empty.
- Entity id = id of its adding event (a ruling id is its `ruling` event id).
- Two clones, same login, same file: `*.jsonl` union keeps both sides' lines, nothing goes to quarantine (R5.3, R5.4). Re-serialising one event gives the same bytes, so a repaired copy is line-identical and union dedupes it.
- Store API (`crates/pernix-store/src/project.rs`, `pub use` in `lib.rs`):
  - `Repo::project_events(&self) -> Result<Vec<ProjectEvent>, StoreError>`: every own-login file in this repo. Parse failure -> `Corrupt { path }`.
  - `Repo::append_project(&mut self, ev: &ProjectEvent, now: Millis) -> Result<(), StoreError>`: `writable()`, own login dir, `journal(&[rel], now, None, …)` append.
- Size: a charter version is at most 64 KiB per line. File growth is accepted, as for `history.jsonl`.

### D3 Fold (pure, `crates/pernix-rules/src/project.rs`)
- `fold(events: impl Iterator<Item = &ProjectEvent>, key: &ProjectKey) -> Fold`, deduplicated by `id`.
- `Fold { charter: Option<&Ev>, conflicts: Vec<&Ev>, rulings: Vec<RulingState>, context: Vec<ContextState>, keys: HashMap<IdemKey, ProjectEventId>, history: Vec<&Ev> }`.
- Rulings: add events oldest first by `(given, id)`. Retired = any `retire` names it. Context: by `(at, id)`, removed = any `remove` names it. A retire or remove whose target is unknown is kept in history and ignored for state.
- History order: `(at, id)` descending. Wall clock is used for display only.
- Order independent: a proptest over permutations of one event set gives equal folds (R5.3, R5.4).

### D4 Charter order and conflicts (Q4 condition 2)
- `charter` event: `v` = version, `base` = rev (event id) it was edited from, `resolves` = conflicting revs this save settles.
- Current = max by `(v, id)`, `id` compared as bytes. Deterministic on every clone, no wall clock.
- Chain = current plus ancestors via `base`. Conflicts = `charter` events not on the chain and not named in any chain member's `resolves`.
- One clone: `save-charter.base` != current rev (or `Some` when none, or `None` when one exists) -> refused, store code `stale-charter`, HTTP 409, CLI exit 11. Message names the current version: `the charter changed since you opened it; current version <v> (<rev>)`. Nothing written (R1.3, DV4). Accepted saves: `v = base.v + 1`, or 1 when `base` is null.
- Two clones (both saved from rev X, then synced): both events survive the union. Current = higher `(v, id)`. The other is in `conflicts`. No text is lost: every version stays an event, shown in history with its text.
- How the UI learns of it:
  - Every fold change caused by open, fetch merge or write emits `event: project` with `{"project":"<key>"}` (D13). The web rereads the project.
  - `ProjectView.conflicts` lists each losing version (rev, v, text, html, by, at). It stays non-empty until H saves with `resolves` naming them.
  - CLI (parity, foreman ruling): `pernix project show` and `pernix project charter` print, when `conflicts` is non-empty, one line per unresolved conflict and then the resolve command:
    - `conflict: version <v> (<rev>) saved by <who> at <when> is not in the current charter`
    - `resolve: pernix project charter edit --base <current rev> --resolves <rev> [--resolves <rev>]... --file <f>`
    `--json` carries the same data as `ProjectView.conflicts`. Test `cli_show_names_conflict_and_resolve_command`.
- Settle: H saves from the current rev with `resolves = [losing revs]`. `resolves` naming a rev that is not a conflict -> `BadRequest("resolves")`.
- R1.2 "previous text": stored once, as the `base` event. History view resolves it into `previous` (DV3).

### D5 Fan-out, partial failure, repair (Q4 conditions 3, 4)
- Write (`Core::project_command`):
  1. Resolve key, members (D1). None -> `Unavailable("project repo")` (R4.2).
  2. Fold. If `k` is known: same content -> retry path (step 6). Different content -> `IdempotencyConflict`.
  3. `rules::project::check` -> event (id from `cfg.entropy`, retry on collision like items).
  4. `append_project` on each member. Failures are logged as `pernixd: project <key> write to <repo> failed: <code>` and reported to the caller in the count.
  5. held = 0 -> return the first error (`CoreError::Store`), nothing in memory. held >= 1 -> keep the event in each holding slot, refold, emit the frame, wake the commit debounce.
  6. Reply `ProjectWriteResult { id, held, repos, summary }`. `summary` is plain words:
     - `Saved.` (one repo).
     - `Saved in both repos of the project.` / `Saved in all <n> repos of the project.`
     - `Saved in <held> of <n> repos; the rest get it at the next sync.`
- Repair (`Core::project_repair(key)`): for each member, for each id in the key's read set missing from that member's own-login files, append that event unchanged. Presence is checked per repo by id, so no duplicate. Triggers:
  - before and after every project write and retry of that key;
  - after `Core` open;
  - after every `merge_fetched` of any repo (fetch every 5 min, or `pernix repo sync`).
- Retry with the same `k` after a partial write: no new event, repair fills the missing members, reply carries the new `held`.
- Repo added to the project later (condition 4): it gets every existing event of the key at the next sync (any repo's fetch merge) or the next write of that key, whichever comes first. Until then reads fold without it, and lose nothing, because other members hold the events.
- Repo removed from the project: it leaves the members. Its events stay readable while the repo is open (read set, D1), and every remaining member already holds them through repair.
- Limit SL4 stands: clones with no shared repo of the project diverge.

### D6 Idempotency
- Every write needs `Idempotency-Key` (existing `Idem`). The stored line keeps it as `k`.
- Same `k` and same content (field-wise compare of command vs stored event) -> first result plus repair. Same `k`, other content -> `IdempotencyConflict`.
- Migrate uses a deterministic `k` = `mig-` + fnv64 hex of `origin` + content (shape-valid like `ci_key`, `core.rs:2757`).

### D7 Actors and refusals (Q2)

| Command | Allowed | Refusal |
|---|---|---|
| read (view, history) | every authenticated actor, both listeners | auth errors only |
| `save-charter` | H | `HumanOnly { action: edit-charter }` |
| `add-ruling` | H, FM | `ActorNotAllowed { role, action: add-ruling }` |
| `retire-ruling` | H | `HumanOnly { action: retire-ruling }` |
| `add-context`, `remove-context` | H, FM | `ActorNotAllowed { role, action: edit-context }` |
| project migrate route | H, CLI listener | `HumanOnly { action: create }` (same as `/api/repos/migrate`, DR8) |

- Roles via `creation_roles`. H holds FM. System -> `SYS`, refused.
- `Action` gains `edit-charter`, `add-ruling`, `retire-ruling`, `edit-context`. Appended at the end. No `RuleError` variant is added.
- Unknown or retired ruling, unknown or removed context -> `CoreError::NoEntry("ruling" | "context")` -> `not-found` id `ruling` / `context` (DV5). Unknown project key -> `NoEntry("project")`.
- Ruling `source`: Ui channel -> body omits it and `ui` is stored (a sent value -> `BadRequest("source")`). CLI -> `thread` or `verbal` (CLI default: `thread` with `--item`, else `verbal`). `migrated` only via the migrate route. `given` defaults to `at`.
- Validation order: role, then shape (`check_body`, `check_quote`, `check_reason` and no `\n` for `why`, path or link rules R3.3), then state (stale, unknown id). Nothing written on any refusal.

### D8 Routes and wire

| Method | Path | On | Body / query | Reply |
|---|---|---|---|---|
| GET | `/api/project` | Both | `?project=<key>[&retired=1]` | `ProjectView` |
| GET | `/api/project/history` | Both | `?project=<key>` | `Vec<ProjectEventView>` newest first |
| POST | `/api/project/commands` | Both | `?project=<key>`, `ProjectCommand`, `Idempotency-Key` | `ProjectWriteResult` |
| POST | `/api/project/migrate` | Cli | `?project=<key>`, `ProjectMigrateRequest` | `ProjectMigrateResult` |

`project` = the stored key (D1 "Key on the wire"), percent-decoded, parsed with `parse_project_key`, through one `ProjectQuery { project: ProjectKey, retired: Option<bool> }` (serde, CLI only, no ts). `ROUTES.len()` 36 -> 40. Handler file `crates/pernix-api/src/project.rs`. `ProjectView.project` echoes the key.

Types (`crates/pernix-model/src/project.rs` for stored, `wire.rs` for views):

```
ProjectEvent { id: ProjectEventId, k: IdemKey, at: Millis, by: Actor, project: ProjectKey, op: ProjectOp, origin: Option<Box<str>> }
ProjectOp = Charter { v: u32, base: Option<ProjectEventId>, resolves: Box<[ProjectEventId]>, text: Box<str> }
          | Ruling { quote, given: Millis, source: RulingSource, item: Option<ItemId> }
          | Retire { ruling: ProjectEventId } | Context { target: ContextTarget, why } | Remove { context: ProjectEventId }
ContextTarget = Path(Box<str>) | Link(Box<str>);  RulingSource = Ui | Thread | Verbal | Migrated

ProjectView    { project, charter?: CharterView, conflicts: CharterView[], rulings: RulingView[], context: ContextView[], repos: number, unreadable: string[] }
CharterView    { rev: string, version: number, text, html, by: ActorView, at: Millis }
RulingView     { id, quote, given, source: "ui"|"thread"|"verbal"|"migrated", item?: string, by, at, retiredBy?: ActorView, retiredAt?: Millis }
ContextView    { id, path?: string, link?: string, why, by, at }
ProjectEventView { id, kind: "charter-saved"|"ruling-added"|"ruling-retired"|"context-added"|"context-removed"|"migrated", by, at, charter?, previous?, ruling?, context? }
ProjectCommand (tag "kind", kebab): save-charter { base: string|null, text, resolves?: string[] } | add-ruling { quote, given?, source?: "thread"|"verbal", item? }
               | retire-ruling { id } | add-context { path?, link?, why } | remove-context { id }
ProjectWriteResult { id, held: number, repos: number, summary: string }
ProjectMigrateRequest { repo: RepoKey, dryRun: bool, part: Charter { text, origin } | Ruling { quote, given?, origin } }   (CLI only, no ts)
ProjectMigrateResult  { id?: string, result: MigrateStatus }                                                              (CLI only, no ts)
```

- `kind: "migrated"` marks any event with `origin`. Its payload field says charter or ruling.
- String unions are inline `#[ts(type = …)]`. `ProjectEventId`, `ProjectKey` and `ItemId` render as `string`, so no extra files.
- Read fields (D12): `DaemonInfo.host?: string`, `OrcaView.socket?: string`, `OrcaView.terminalsWithItems?: number`, `AssignmentView.pushedAt?: Millis`. All `skip_serializing_if = "Option::is_none"`, `ts(optional)`.

### D9 CLI forms (K14, R11)

| Words | Route | FORMS row |
|---|---|---|
| `project show` (prints charter head, counts, unresolved conflicts and the resolve command, D4) | GET project | `f` |
| `project charter` (text, then unresolved conflicts and the resolve command, D4) | GET project | `f` |
| `project rulings [--all]` | GET project `?retired=1` | `f` |
| `project context` | GET project | `f` |
| `project history` | GET history | `f` |
| `project charter edit --file <f> --base <rev\|none> [--resolves <rev>]…` | POST commands | group `save-charter` |
| `project ruling add (--quote <t> \| --quote-file <f>) [--item <id>] [--given <utc>]` | POST commands | group `add-ruling` |
| `project ruling retire <id>` | POST commands | group `retire-ruling` |
| `project context add (--path <p> \| --link <url>) --why <line>` | POST commands | group `add-context` |
| `project context rm <id>` | POST commands | group `remove-context` |
| `migrate` (second row) | POST project migrate | group `project` |

- Every project verb takes `--project <key>` and `--json`. `<key>` is the stored key: the Orca project name as `pernix system` prints it and as `pernix item list` shows per item (D1). The CLI percent-encodes it into `?project=`.
- Default key: `RepoRow.project` (the same stored key) of the repo at the current directory, found through `GET /api/system` (migrate `target_repo` lookup). A repo with no project -> exit 2 `this repo has no project in Orca; pass --project <key>`.
- `--base` is required on `charter edit`. It names the rev the edit started from, so CLI saves keep stale protection. `none` = no charter yet.
- Writes print `summary`. Refusals print the daemon message with existing exit codes: rule 10, store `stale-charter` 11, bad request 15, not-found 16, unavailable 18.
- Older daemon (R12.2): `not-found` id `route` on any project route -> `pernixd <version> does not know pernix project; upgrade pernixd`, exit 16. `version` comes from `/healthz`.
- `rulings --json` prints `RulingView[]`, active only unless `--all` (R2.9). Allowed for every authenticated CLI actor.

### D10 Migrate (R10)
- `plan.rs` `parse`:
  - Heading starting `Pernix charter` -> `Plan.charter = Some(Charter { start, end, text })`. `text` = section lines after the heading through `s.end`, joined with `\n`, verbatim, HTML comment lines included.
  - Heading starting `Standing human rulings` -> `Plan.rulings`:
    - each top-level `- ` line plus its following indented continuation lines -> one ruling, quote verbatim with the `- ` marker stripped;
    - `given` = first `(YYYY-MM-DD)` in the heading at `T00:00:00Z` (DI7 parser), else `None` (daemon uses run time);
    - other lines -> `line not migrated` skip by line number.
  - Both sections are no longer reported as skipped sections.
- `mod.rs`: after items, one `POST /api/project/migrate?project=<key>` per part: charter first, then rulings in file order. `key` = the target project from `target_repo`. `repo` = target repo key.
- Engine `Core::project_migrate(req, now)`:
  - Members are D1 members plus `req.repo`. This covers migrate's project-key fallback when the repo has no Orca project.
  - Charter: none -> `Created` (base null, `origin`). Equal text -> `Existing`. Else `Changed`, nothing written.
  - Ruling: any ruling, active or retired, with byte-equal quote -> `Existing`, so a retired migrated ruling is never re-added (R10.4, R10.8). Else `Created` (`source: migrated`).
  - `dryRun` computes the result and writes nothing.
  - `Existing` runs repair (D5), so a rerun after a partial write completes it.
- Report: one line per part (`project charter created (plan.md:<a>-<b>)`, `project ruling existing (plan.md:<n>)`). The counts line gains `charter <status>, rulings <c> created <e> existing`. A failure after any write -> exit 40 (existing rule).

### D11 DAG override TS (R7, Q7)
- `crates/pernix-model/src/command.rs`: remove `#[ts(skip)]` from `CommandKind::Dag`.
- `DagCommand` derives `TS` with `#[ts(skip)]` on `Materialize`, `Round`, `Verdict`.
- TS: `CommandKind` gains the `dag` member, and `DagCommand.ts` = override `{ coord, reason }` only.
- No route, rule or engine change: H on the UI listener already reaches `Core::command` -> `dag_gate` -> rules `OVERRIDE_BY` (F4; `CHANNELS` allows `Dag` on every channel, `channels.rs:24`).

### D12 Read fields (R8)
- **Host:** `pernix-daemon` reads it once at start, stored as `App.host: Option<Box<str>>`.
  - Unix: `libc::gethostname`, trimmed at NUL; empty or not UTF-8 -> `None`.
  - Windows: env `COMPUTERNAME`, empty -> `None`.
  - Helper `host_name(raw: &[u8]) -> Option<Box<str>>` is unit tested. No new crate or feature.
- **Socket:** `pernix-orca` `Reader::endpoint_text() -> Option<Box<str>>` (Unix path or pipe name without NUL, from the current `Discovery`). It is carried in `Published.endpoint: Option<Arc<str>>`, set at each publish, and `status::build` copies it.
- **Terminals with items:** in `status::build`, distinct `Core.open[].handle` with a `TermIndex.by_handle` hit. `None` when `OrcaState::Unavailable`. Per request, O(open), one small dedupe over handles (DV2).
- **Push time:** in the `AssignmentView` build (`core.rs:1790`), scan history backwards for the latest `Op::Push(sha)` with `sha == last_pushed` and `started <= at <= end.at` (or now). No allocation.

### D13 UI live frame (R4.5, Q9)
- `EventLog::project(&mut self, key: &ProjectKey) -> u64`: `push` of `id: <boot>-<pos>\nevent: project\ndata: {"project":"<key>"}\n\n`, `Audience::All`.
- It takes a ring position, so `Last-Event-ID` replay covers it. UI streams pass it (`for_ui`).
- No `Meta` and no `Core::publish`, so `pernix watch` never sees it. Test `project_frame_never_reaches_watch`.
- No TS type: the data is one key, and the web parses it locally.

### D14 Older-daemon probe first (R6)
- Task 1 lands only the probe, on base store code `ef2bf47`, plus fixture `crates/pernix-store/tests/fixtures/project/events.jsonl` in the D2 format (one line per op, the 64 KiB charter case included).
- Test `older_store_keeps_project_files_read_only` in `crates/pernix-store/tests/sync.rs`, reusing `unchanged_by_sync`. A third clone `c` commits the fixture as `alice/project/events.jsonl` with git plumbing and pushes. Cases:
  1. new to B;
  2. B already synced an earlier project file, then the file grows;
  3. B diverged (own item commit) -> merge commit with 3 parents, `tree_of(HEAD, alice/project)` == theirs;
  4. B re-opened (`Repo::open`) on a branch holding the file -> no errors.
- Asserts each case:
  - `out.reports` empty;
  - `Index::scan` errors empty and B's items load;
  - `tree_of(HEAD, "alice/project")` == remote tree;
  - `status --porcelain` empty;
  - no `quarantine.jsonl`;
  - `commit` makes no new commit and `push_job()` is `None`.
- Result goes coordinator -> foreman (R6.3). No task that writes the format (model, store, engine, api, cli project work) starts before the foreman has the result. Pass -> no `SCHEMA` bump. Fail -> `SCHEMA` 2 per store R1.6, design amended.
- The probe stays as a regression test.

### D15 `PROTOCOL` stays 4 (R12, Q6)
- Additive only: new optional response fields, new routes, new `Action` members only in refusals from new routes, and the `CommandKind` TS member (no wire shape change).
- Test `project_store_old_bodies_decode` (`crates/pernix-model/tests/wire_roundtrip.rs`):
  - main-era `SystemStatus`, `ItemView` and `CommandKind` JSON fixtures decode with new types;
  - new JSON with every new field decodes with test-local main-era struct copies (serde ignores unknown keys).
- `protocol_is_4` unchanged.

### D16 Unreadable project file (R5.5)
- `project_events` `Corrupt` -> slot marked unreadable (log line `pernixd: project data of <repo> unreadable: <code>`), not in members, not repaired.
- `ProjectView.unreadable` lists repo display names. Items unaffected, nothing rewritten (DV6).

### D17 Generated types: one regeneration point
- The model task owns every wire type change (D8, D11, D12) and runs `cargo xtask gen-ts` once.
- New files, exactly 8: `DagCommand.ts`, `ProjectView.ts`, `CharterView.ts`, `RulingView.ts`, `ContextView.ts`, `ProjectCommand.ts`, `ProjectWriteResult.ts`, `ProjectEventView.ts`.
- Modified: `CommandKind.ts`, `Action.ts`, `DaemonInfo.ts`, `OrcaView.ts`, `AssignmentView.ts`, `index.ts`.
- Any extra new type -> stop and escalate before commit (standards). Never split a commit to pass the hook.
- `crates/pernix-model/tests/ts.rs`: `refusal_unions_unchanged` gains the 4 `Action` members, `generated_types_additive` stays green, and a new test `dag_command_override_only` checks the TS.
- No generated name collides with a web export (`web/src/client/api-guard.test.ts`; checked: none).

## Data Models

D2 (stored line), D8 (wire). Memory (`crates/pernix-engine/src/project.rs`):

```
Projects { slots: Vec<SlotProject> }                    // index = Core.repos slot
SlotProject { events: Vec<ProjectEvent>, ids: HashSet<ProjectEventId>, unreadable: Option<Box<str>> }
folds: HashMap<ProjectKey, rules::project::Fold>         // rebuilt for keys touched by a write, open or merge
```

## Error Handling

1. **Stale charter (one clone):** `stale-charter` 409, exit 11. The message names the current version. Nothing written.
2. **Two-clone charter conflict:** current by `(v, id)`, losers in `conflicts`, `event: project` frame, H settles with `resolves`. Loser text stays in history.
3. **Partial fan-out:** reply `held < repos` with summary. Repair at next write, open or fetch merge. Retry same key completes without a new event.
4. **No member repo:** `Unavailable("project repo")`, exit 18. Reads return what is stored.
5. **All members fail:** first store error, 5xx per `store_status`, nothing in memory.
6. **Unreadable file:** D16.
7. **Bad body:** `BadRequest(<field>)` 400, exit 15.
8. **Unknown id or key:** `not-found` id `ruling` / `context` / `project`, exit 16.
9. **Wrong actor:** `HumanOnly` / `ActorNotAllowed` 403, exit 10.
10. **Older daemon:** D9 line, exit 16.
11. **Idempotency mismatch:** `IdempotencyConflict` (existing), exit 10.

## Deviations from requirements (record only)

- **DV1 (R4.1, D1):** a key Orca does not list but stored events carry is readable (writes `Unavailable`). Needed by Q4 condition 1. `not-found` only when neither applies.
- **DV2 (NFR Performance):** terminals-with-items is computed per `/api/system` request, O(open assignments), not cached on snapshot change, because its input also changes on item writes. No allocation per open record beyond one handle dedupe.
- **DV3 (R1.2):** previous text stored once (the `base` event). The history view carries it as `previous`.
- **DV4 (R1.3):** stale save is a store-kind conflict (`stale-charter`, 409, exit 11), not a rule refusal, so the `RuleError` union and the web `ruleText` stay unchanged.
- **DV5 (R2.5, R3.5):** retired, removed and unknown ids all answer `not-found`.
- **DL1, DL2 (D1):** an Orca project name outside the `ProjectKey` shape has no project page data. Two Orca projects with one name share one key. Both are pre-existing for items.
- **DV6 (R5.5):** unreadable project data is reported by log line and `ProjectView.unreadable`, not by an SSE `report` frame (`EventLog::report` is item-scoped).

## Testing Strategy

All tests: scratch HOME and data dirs, env scrubbed (`unset CLAUDE_CONFIG_DIR`, `unset ORCA_*` names as explicit lines), fake Orca only, loopback ephemeral ports, hard timeouts, no `#[ignore]`. Seams: `#[cfg(unix)]` chmod `0o500` for write failure (precedent), `seams` feature for engine hooks.

### Requirement-to-test plan

| Criterion | Test | File |
|---|---|---|
| R1.1 | `charter_empty_then_saved_view` | `crates/pernix-engine/tests/project.rs` |
| R1.2 | `save_appends_version_previous_in_history` | `crates/pernix-engine/tests/project.rs` |
| R1.3 | `stale_base_refused_nothing_written`; `two_clone_saves_conflict_surfaced`; `cli_show_names_conflict_and_resolve_command` (`project show` and `project charter` print version, rev, who, when per conflict and the exact `charter edit --base <current rev> --resolves <rev>... --file <f>` line; `--resolves` from that line settles it) | `crates/pernix-engine/tests/project.rs`; `crates/pernix-cli/tests/project.rs` |
| R1.4 | `charter_human_only` | `crates/pernix-rules/tests/project.rs` |
| R1.5 | `charter_over_64k_bad_request` | `crates/pernix-rules/tests/project.rs` |
| R1.6 | `retry_same_key_returns_first` | `crates/pernix-engine/tests/project.rs` |
| R1.7 | `charter_html_sanitized` | `crates/pernix-daemon/tests/project.rs` |
| R2.1 | `rulings_active_oldest_first_fields` | `crates/pernix-rules/tests/project.rs` |
| R2.2 | `ruling_quote_byte_for_byte_given_default` | `crates/pernix-engine/tests/project.rs` |
| R2.3 | `ruling_bad_quote_or_item_refused` | `crates/pernix-rules/tests/project.rs` |
| R2.4 | `retire_leaves_list_stays_in_history` | `crates/pernix-engine/tests/project.rs` |
| R2.5 | `retire_unknown_or_retired_not_found` | `crates/pernix-engine/tests/project.rs` |
| R2.6 | `ruling_actor_table` | `crates/pernix-rules/tests/project.rs` |
| R2.7 | `retry_same_key_returns_first` (ruling cases) | `crates/pernix-engine/tests/project.rs` |
| R2.8 | `ruling_add_leaves_item_history` | `crates/pernix-engine/tests/project.rs` |
| R2.9 | `rulings_json_active_default_all_flag`; `rulings_read_by_every_cli_actor` | `crates/pernix-cli/tests/project.rs` |
| R3.1 | `context_add_order_fields` | `crates/pernix-rules/tests/project.rs` |
| R3.2 | `context_add_event` | `crates/pernix-engine/tests/project.rs` |
| R3.3 | `context_target_and_why_rules` | `crates/pernix-rules/tests/project.rs` |
| R3.4 | `context_remove_stays_in_history` | `crates/pernix-engine/tests/project.rs` |
| R3.5 | `context_remove_unknown_not_found` | `crates/pernix-engine/tests/project.rs` |
| R3.6 | `context_actor_table` | `crates/pernix-rules/tests/project.rs` |
| R3.7 | `retry_same_key_returns_first` (context cases) | `crates/pernix-engine/tests/project.rs` |
| R4.1 | `unknown_key_not_found_stored_key_readable`; `project_key_is_stored_name` (`project=<ProjectRow.name>` served; `project=<ProjectRow.key>` with id != name -> not-found; a key with `/` percent-encoded round-trips; a space or missing `project=` -> bad request) | `crates/pernix-engine/tests/project.rs`; `crates/pernix-daemon/tests/project.rs` |
| R4.2 | `no_member_unavailable_multi_repo_writes` | `crates/pernix-engine/tests/project.rs` |
| R4.3 | `history_newest_first_kinds_previous` | `crates/pernix-engine/tests/project.rs` |
| R4.4 | `fold_own_logins_and_repos_dedup`; proptest `fold_order_independent` | `crates/pernix-engine/tests/project.rs`; `crates/pernix-rules/tests/project.rs` |
| R4.5 | `project_frame_on_change`; `project_frame_never_reaches_watch` | `crates/pernix-daemon/tests/project.rs` |
| R5.1 | `write_fans_out_own_login_only` | `crates/pernix-engine/tests/project.rs` |
| R5.2 | `project_file_round_trip_bytes` | `crates/pernix-store/tests/project.rs` |
| R5.3 | `two_clones_rulings_context_union` | `crates/pernix-store/tests/project.rs` |
| R5.4 | `two_clones_charter_no_quarantine`; `charter_order_version_then_id` | `crates/pernix-store/tests/project.rs`; `crates/pernix-rules/tests/project.rs` |
| R5.5 | `unreadable_project_file_isolated` | `crates/pernix-engine/tests/project.rs` |
| R5.6 | `project_reads_from_memory` (file removed after load, view unchanged) | `crates/pernix-engine/tests/project.rs` |
| R5.7 | `partial_fan_out_held_count_then_repair` (chmod seam, unix); `retry_completes_without_duplicate`; `added_repo_gets_events_at_next_sync` | `crates/pernix-engine/tests/project.rs` |
| R5.8 | `paths_carry_no_project_key`; `rename_splits_items_and_project_alike` | `crates/pernix-store/tests/project.rs`; `crates/pernix-engine/tests/project.rs` |
| R6.1 | `older_store_keeps_project_files_read_only` | `crates/pernix-store/tests/sync.rs` |
| R6.2 | none unless R6.1 fails (then `schema_two_marker_written_once`) | `crates/pernix-store/src/worktree.rs` |
| R6.3 | journal line + coordinator message (process) | `docs/specs/2026-11-28-project-store/journal.md` |
| R7.1 | `ui_override_grants_round` | `crates/pernix-daemon/tests/commands.rs` |
| R7.2 | existing `crates/pernix-cli/tests/spec_event.rs` override tests, unchanged | `crates/pernix-cli/tests/spec_event.rs` |
| R7.3 | `ui_override_reason_required` | `crates/pernix-daemon/tests/commands.rs` |
| R7.4 | `ui_override_refusals` (not escalated, agent, busy) | `crates/pernix-daemon/tests/commands.rs` |
| R7.5 | `dag_command_override_only` | `crates/pernix-model/tests/ts.rs` |
| R8.1 | `host_name_parse`; `system_has_host` | `crates/pernix-daemon/src` unit; `crates/pernix-daemon/tests/system.rs` |
| R8.2 | `system_has_orca_socket` | `crates/pernix-daemon/tests/system.rs` |
| R8.3 | `terminals_with_items_counts_open_handles` | `crates/pernix-engine/tests/core.rs` |
| R8.4 | `pushed_at_from_history` | `crates/pernix-engine/tests/core.rs` |
| R8.5 | `generated_types_additive` + no store file diff (`compat.rs` `new_keys_round_trip` unchanged) | `crates/pernix-model/tests/ts.rs`; `crates/pernix-store/tests/compat.rs` |
| R9.1, R9.2 | closeout "Designed but not built" rows (review check) | `docs/specs/2026-11-28-project-store/closeout.md` |
| R10.1 | `plan_charter_section_verbatim` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R10.2 | `plan_rulings_bullets_given_date_skips` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R10.3 | `project_dry_run_writes_nothing` | `crates/pernix-cli/tests/migrate.rs` |
| R10.4 | `project_rerun_existing_changed_not_overwritten` | `crates/pernix-engine/tests/migrate.rs` |
| R10.5 | `project_migrate_human_only` | `crates/pernix-cli/tests/migrate.rs` |
| R10.6 | `project_migrate_history_migrated_kind` | `crates/pernix-engine/tests/migrate.rs` |
| R10.7 | `project_migrate_target_project_and_skips_kept` | `crates/pernix-cli/tests/migrate.rs` |
| R10.8 | `rerun_does_not_readd_retired_ruling` | `crates/pernix-engine/tests/migrate.rs` |
| R11.1 | `project_forms_map_routes` | `crates/pernix-cli/tests/parity.rs` |
| R11.2 | `project_refusal_exit_codes` | `crates/pernix-cli/tests/project.rs` |
| R11.3 | `every_cli_route_has_a_form`, `clap_leaves_match_forms` (ROUTES 40) | `crates/pernix-cli/tests/parity.rs` |
| R11.4 | `system_json_new_fields`; `item_show_json_pushed_at` | `crates/pernix-cli/tests/system.rs`; `crates/pernix-cli/tests/commands.rs` |
| R11.5 | `tests/unit/pernix-skill.test.mjs`, `tests/unit/pernix-manuals.test.mjs` unchanged and green | `tests/unit/` |
| R11.6 | `rulings_read_by_every_cli_actor` | `crates/pernix-cli/tests/project.rs` |
| R12.1 | `project_store_old_bodies_decode`; `protocol_is_4` | `crates/pernix-model/tests/wire_roundtrip.rs`; `crates/pernix-api/src/lib.rs` |
| R12.2 | `older_daemon_project_verb_line` | `crates/pernix-cli/tests/project.rs` |
| R12.3 | `no_drift` + commit file count (review check) | `crates/pernix-model/tests/ts.rs` |
| R13.1 | tripwire, check-pm, `test-env-isolation.test.mjs` green; review: no `#[ignore]` | `crates/pernix-svc/tests/tripwire.rs`; `tests/unit/` |
| R13.2 | coordinator asks "evidence slot?" (process) | `journal.md` |

Design-decision tests also named above: D1 `rename_splits_items_and_project_alike`; D4 `charter_order_version_then_id`, `two_clone_saves_conflict_surfaced`, `resolves_settles_conflict`; D5 `partial_fan_out_held_count_then_repair`, `added_repo_gets_events_at_next_sync`; D13 `project_frame_never_reaches_watch`; D14 probe.

### Task order sketch (for tasks.md)

```mermaid
graph LR
  T1[T1 R6.1 probe on ef2bf47, result to foreman] --> T2[T2 model + rules + wire + gen-ts once]
  T2 --> T3[T3 store project.rs]
  T3 --> T4[T4 engine projects, fan-out, repair, migrate engine]
  T2 --> T6[T6 read fields + DAG TS tests]
  T4 --> T5[T5 api routes + daemon tests]
  T5 --> T7[T7 cli project verbs, parity, migrate parse]
  T6 --> T7
```

- No task after T1 starts until the foreman has the probe result.
- T2 is the single regeneration point. Web arms per DQ1 land in T2, or tsc on `web/` fails.

## Open questions

1. [x] **DQ1 Web text arms for 4 new `Action` members.** `web/src/text/rules.ts` `actionText` is exhaustive over `Action` (`assertNever`, `web/src/text/never.ts`), so regenerated `Action.ts` with `edit-charter`, `add-ruling`, `retire-ruling`, `edit-context` fails web `tsc` unless arms exist. NG1 forbids `web/` edits beyond `web/src/api`. Precedent: spec-engine (Rust) added `actionText` arms (`spec-dag`, `spec-dag-override`); migrate DQ1 grant.
   - O1: grant 4 compile-only arms in `actionText` (`"edit the project charter"`, `"add a ruling"`, `"retire a ruling"`, `"change project context"`) plus one vitest case, in T2. This spec owns those 4 lines; threads-docs-ui merges around them. (rec)
   - O2: `#[ts(skip)]` on the 4 members. No web change. Web shows the fallback `"do that"` until W5, which then needs a Rust change.
   - **Rec: O1.** Smallest correct change, follows precedent, keeps the TS union honest.
   - Ruled (foreman 2026-11-28): O1. Four compile-only text arms in `web/src/text/rules.ts` plus one vitest case. No other hand-written web edit, except an entry cap raise if one is needed (below).
     - Texts short and plain, saying what the user can do, no internal names: `"edit the charter"`, `"add a ruling"`, `"retire a ruling"`, `"change context"`.
     - `rules.ts` is entry code. The entry cap is gzip level 9 bytes of the entry files, enforced by `ENTRY_BUDGET = 40960` (`web/scripts/check-size.mjs:7`, check at `:247`, method `:1`), pinned by `web/scripts/check-size.test.mjs:654` and `:698`. 71 B are left today.
     - T2 measures the entry gzip bytes the way `check-size.mjs` counts them (`pnpm` size check), before and after the arms. If the entry exceeds 40 960 B, T2 raises `ENTRY_BUDGET` and its two test pins only by the measured remainder.
     - The before, after and new cap numbers go to the coordinator for the foreman and into closeout (human 2026-11-23: "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements. Don't bother me with such small decisions. Make them yourself.").
     - T1 probe result goes to the foreman before any other task starts (D14).

## Links

- Related specs:
  - `docs/specs/2026-11-17-store` (R1.6, merge);
  - `docs/specs/2026-11-21-engine-api` (routes, errors);
  - `docs/specs/2026-11-22-cli` (parity);
  - `docs/specs/2026-11-27-spec-engine` (D6, web arms);
  - `docs/specs/2026-11-28-migrate` (D3, DI7, DR8);
  - `docs/specs/2026-11-28-auto-merge-default` (D13 probe, DV3);
  - `docs/specs/2026-11-28-assignee-ui/closeout.md` section 4.
- Closeout must carry:
  - "Designed but not built": Steps (R9.1), foreman charter proposals (R9.2);
  - follow-ups FU1-FU5, with FU5 per D1;
  - probe result (D14);
  - generated-file count.
