---
status: approved
createdAt: 2026-11-23T18:49:28Z
updatedAt: 2026-11-23T18:55:23Z
approvedAt: 2026-11-23T18:55:23Z
---

# Design: API gaps, spec A

**Spec ID:** 2026-11-23-api-gaps
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-23T18:44:19Z)

## Overview

Spec A = R1-R9, R12, R13. R10-R11 deferred to api-gaps-2: no design here. One PR in `crates/` + `Cargo.lock` (no new dependency expected) + regenerated `web/src/api/*.ts`. Every change additive: new routes, new optional wire fields, two store keys families (F1, F3). Rules compute derived truth (locks, moves fix, create with deps/skips); store owns file formats, seal diff and restore; engine caches and orchestrates; api maps routes; cli maps forms.

**PROTOCOL stays 2.** No wire type changes incompatibly: every new response field is optional, every new request field is optional with today's meaning when absent (R12.4), no field or variant removed or renamed, new routes only add. Old CLI decodes new responses (serde ignores unknown fields on responses); old daemon gets no new-field requests from an old CLI.

## Code Reuse Analysis

### Existing Components to Leverage
- **`wire.rs` optional-field pattern** (`DaemonInfo.watch_journal`): `Option<T>` + `#[serde(default, skip_serializing_if = "Option::is_none")]` + `#[cfg_attr(feature = "ts", ts(optional))]` -> TS `field?: T`. Used for every new wire field (DS1).
- **`pernix_rules::moves` / `verdict`** (`table.rs`): R7 fix is one `Inputs` bit; R6 caches its output.
- **`pernix_rules::fields::check`** (`planning_only`, `started`, `approved`, `locked`): R8 `locks` shares the same predicates.
- **`pernix_rules::deps::check_add`, `fields::check` (`SetSkips`)**: R13 runs them against the new item before mint.
- **`Derived` + DE4 refresh rules** (`derived.rs`, `Core::rederive`): already recompute on save, merge, dependency status change and capacity change, exactly the inputs of `moves` and of search text. R6 and R2 add fields, no new trigger.
- **`Repo::journal`** (save intent -> write -> `update-index` -> intent removed; scan completes a left intent): R4 restore writes through it, so crash recovery is the existing D3/D16 path.
- **`seal::walk`, `seal::check`, `git.rs` `run` / `run_input` / `cat_batch`**: R4 seal source, path list, diff, restore.
- **`merge.rs` `lww` + `lines.rs` `lww_event`**: R5 extends the line; loser and winner unit bytes are already in hand.
- **`frontmatter.rs`** reader/writer with fixed key order: R5 adds key `machine`.
- **`routes.rs` `Who::human_only`**: R4 restore uses it unchanged.
- **`StoreError` -> `StoreErrorView { code, item, paths, .. }` -> `wire::Error.message`**: the existing refusal text path for R4 refusals (codes are strings, no TS union).
- **`login` route + `Core::bind_login`**: R5 machine name rides on `LoginRequest` (human-only `Action::BindLogin`, idempotent when already bound).
- **`status.rs`** (System status from `Snapshot`): R1 projects, R5.7 machine.
- **CLI `forms.rs` table + parity test** (`tests/parity.rs`): new routes fail parity until a form row exists (K14 by construction).
- **Fixtures** `crates/pernix-store/tests/fixtures/item-golden/` and `lines.jsonl` (main-era, P3): Q3 test 1 input.

### Integration Points
- **Orca snapshot** (`pernix-orca` `Snapshot.projects` `Project { id, name }`, `Repo { remote }` = `gitRemoteIdentity.canonicalKey`, e.g. `github.com/o/r`): R1, R3.1. No new Orca method.
- **git** (`pernix` data branch, `.git/config` of each clone): R4 seal source and restore, R5 `pernix.machine`. Same `Git` env (scratch HOME in tests, no global config read beyond what P3 allows).
- **Generated types**: `cargo xtask gen-ts` -> `web/src/api/*.ts`; web read-only here.

## Architecture

```mermaid
graph TD
  subgraph model[pernix-model]
    W[wire.rs: new optional fields, SearchHits, SealChanges, ItemPath, ProjectRow, Restored]
    M[pr.rs Check/CheckState; history.rs LwwLoss fields; command.rs RecordCi, CreateItem; text.rs MachineName]
  end
  subgraph rules[pernix-rules]
    RT[table.rs Inputs::ASSIGNEE]
    RL[fields.rs locks]
    RC[transition.rs create + deps/skips]
    RP[pr.rs check URLs/checks]
  end
  subgraph store[pernix-store]
    SS[seal.rs source, paths, diff]
    SR[repo.rs restore_sealed, machine]
    SF[frontmatter machine key; lines.rs pr-ci, lww DTOs; state.json pr]
    SM[merge.rs lww fields + machines]
  end
  subgraph engine[pernix-engine]
    ED[derived.rs moves_h, text]
    EC[core.rs board+viewer, search, item locks/prUrl/tampered, seal_changes, restore, item_path]
    ES[status.rs projects, machine]
  end
  subgraph api[pernix-api]
    AR[routes.rs: GET /api/board/search, GET /api/items/:id/seal, POST /api/items/:id/seal/restore, GET /api/items/:id/path]
  end
  CLI[pernix-cli forms + flags]
  M --> rules --> engine
  store --> engine --> api --> CLI
  W --> api
```

Restore (R4.4-R4.9):

```mermaid
sequenceDiagram
  participant H as Human (UI/CLI)
  participant A as api
  participant C as Core
  participant R as Repo
  participant G as git
  H->>A: POST /api/items/{id}/seal/restore
  A->>A: Who::human_only(Action::Override)
  A->>C: restore(id)
  C->>R: restore_sealed(id, now)
  R->>R: seal_check == Mismatch? else NotTampered
  R->>G: status --porcelain -z --untracked-files=all -- <rel>
  R-->>C: Unclean{paths} if any, or item in dirty set
  R->>G: log -1 --diff-filter=A --format=%H%x00%(trailers:key=Pernix-Store,valueonly) pernix -- <rel>/seal
  R->>G: ls-tree -r -z S -- <rel>/ ; hash-object --no-filters --stdin-paths (current files)
  R->>G: cat-file --batch (sealed blobs of changed/removed)
  R->>R: journal([rel]): write blobs tmp+rename, delete added files
  R->>G: update-index --add --remove -z --stdin
  R->>R: seal::check == Match
  C->>C: rederive(id), publish report seal-restored
  A-->>H: 200 Restored{item, paths}
```

### Design decisions

- **DS1 Wire additions are `Option<T>`** with the `watch_journal` attributes. Daemon always sends `Some` where the requirement says "SHALL carry"; TS sees `?:`, so web fixtures building `ItemView`, `BoardEntry`, `Needs`, `SystemStatus`, `CreateItem` literals still typecheck (R12.2-3). No new member in any union listed in R12.3. New enums (`CheckState`, `SealChange`) are new types, not members of switched unions.
- **DS2 R1 projects.** `SystemStatus.projects: Option<Vec<ProjectRow<'a>>>`, `ProjectRow { key: &str, name: &str }` borrowed from `Snapshot.projects` rows, Orca order. Project keys absent from Orca get no row (R1.2). CLI `pernix system` prints them; `--json` = DTO.
- **DS3 R2 search route, text in `Derived`.** `Derived.text: Box<str>` = `description.to_lowercase()`, filled where `Derived` is built (warm pass, rederive), so merge/fetch/command refresh it by DE4 (R2.3). `GET /api/board/search?text=&project=&repo=` -> `wire::SearchHits { ids: Vec<ItemId>, at }`: needle `t.to_lowercase()`; entry matches when `board::matches(q)` and (`id` text contains it, or `title.to_lowercase()` contains it, or `Derived.text` contains it); unreadable entries (no `Derived`) match on id only (R2.5). Fold = `str::to_lowercase` both sides (full lowercase mapping; superset of simple fold on every BMP pair the board shows; recorded). Board payload unchanged (R2.2). Memory: one lowercased copy of each description (300 x ~2 KB ≈ 0.6 MB, inside the 40 MB RSS target). Rejected: reading `item.md` per search (300 file reads per keystroke).
- **DS4 R3 PR data.** `PrState` gains `checks: Option<Box<[Check]>>`, `run_url: Option<Box<str>>`; `Check { name: Box<str>, state: CheckState, url: Option<Box<str>>, at: Millis }`, `CheckState = pass | fail | running`. `CommandKind::RecordCi` gains the same two optional fields; apply replaces both on the head it records (absent = cleared to `None`, matching "replacing the previous list"; R3.4 absent = today's behaviour). `Op::PrCi` gains the same two optional fields (audit). Fingerprint (`idem.rs`, field by field) appends both (R3.6). `ItemView.pr_url: Option<Box<str>>` computed per read: `Root.remote` (new, from Orca `Repo.remote`) matches `github.com/<owner>/<repo>` with owner/repo `[A-Za-z0-9._-]{1,100}` -> `https://github.com/<owner>/<repo>/pull/<pr.number>`; else `None`. Daemon makes no network call and spawns no `gh` (R3.7); NG4.
- **DS5 R3 validation in rules** (`pr.rs`): URL = `https://` + host `[A-Za-z0-9.-]+` (+ optional `:port`) + path without spaces/control chars, ≤ 2 048 bytes; check name = `check_title` rule (1-120 chars, trimmed, no control chars); ≤ 64 checks. Refusal variants in "Reused refusals" below.
- **DS6 R4 seal source = sealing commit.** `seal::source(git, rel) -> Option<Oid>`: `git log -1 --diff-filter=A --format=%H%x00%(trailers:key=Pernix-Store,valueonly) refs/heads/pernix -- <rel>/seal`; accepted only with trailer `1` (a store commit, D4 trailer), else `None` -> `SealSourceMissing` (R4.3). Paths (`seal::paths`): `ls-tree -r -z S -- <rel>/` (sealed: mode, oid, path) vs `seal::walk` + `hash-object --no-filters --stdin-paths` (current oids); `seal` file excluded; result `Vec<SealPath { path (item-relative), change }>` sorted by path bytes. 3 spawns, only for items whose seal check is `Mismatch`.
- **DS7 R4.1 tampered list on item read.** `ItemView.tampered: Option<Vec<SealPathView>>`: `Some([])` when `Match`/unsealed/unchecked, computed list when index seal is `Checked(Mismatch)`. Computed at read, not cached (rare; no invalidation logic). A git failure yields `Some([])` plus the existing `seal: mismatch`; the show-changes route reports the error.
- **DS8 R4.2 show changes.** `GET /api/items/{id}/seal` -> `wire::SealChanges { item, sealed_commit: GitSha, paths: Vec<SealPathDiff> }`, `SealPathDiff { path, change, text: Option<String>, truncated: bool, sealed: Option<BlobInfo>, current: Option<BlobInfo> }`, `BlobInfo { size: u64, oid: GitSha }`. Text: `git diff --no-color --no-ext-diff --no-textconv --relative=<rel>/ -U3 S -- <rel>/` (one spawn, covers tracked changed/removed/added); untracked added files rendered in Rust as an all-`+` hunk. Binary (NUL in first 8 KiB, either side) or over 64 KiB per path -> `text: None`, sizes + oids only. Total output cap 512 KiB, then `truncated: true` on remaining paths. Paths item-relative only. Any authenticated reader.
- **DS9 R4.4 restore.** `Repo::restore_sealed(id, now) -> Result<Vec<SealPath>, StoreError>`, order: own-login item (else `NotOwnItem`) -> `seal_check` `Match` or no `seal` -> `NotTampered` -> unclean = `git status --porcelain=v1 -z --untracked-files=all -- <rel>/` non-empty or `self.dirty` holds the id -> `Unclean { item, paths }` (item-relative) -> `source` -> `paths` -> `journal(&[rel], ..)`: changed/removed paths written from `cat_batch` blobs via tmp + rename (recorded in `touched`), added paths deleted (recorded in `touched`) -> `update-index --add --remove -z --stdin` (journal gains `--remove`; no-op for existing files) -> `seal::check` must be `Match` (else `RestoreIncomplete`, intent already completed, state is tampered-or-sealed, R4.9). Commit by the normal 2 s due; replaced bytes are in `pernix` history because the dir was clean (R4.4). Every write is under `<rel>/`; asserted by a test (R4.8). `Core::restore` -> `rederive([id])`, publish item-scoped report event `seal-restored` (existing `EventKind::Report`, `EventDetail::Report(StoreErrorView)`), watchers see it like other reports.
- **DS10 R4.10 item path.** `GET /api/items/{id}/path` -> `wire::ItemPath { path: &str }` = `Repo::item_dir(id)` absolute path. CLI `pernix item path <id>` prints it; unknown -> existing not-found exit code.
- **DS11 R5 machine name.** Model `MachineName` (`InlineStr<64>`, `parse_machine_name`: `[A-Za-z0-9][A-Za-z0-9._-]{0,63}`; refuses control chars, spaces, `/`, `\`, non-ASCII, empty; always a plain frontmatter scalar). Store `Repo.machine: Option<MachineName>`: at `Repo::open` read `git config --local pernix.machine`; unset -> generate `<os>-<4 hex>` (`os` = `mac` | `linux` | `win` by `cfg!(target_os)`, hex from `RepoOpts.machine_seed: [u8; 2]` filled by the engine `Entropy`) and write it with `git config --local`; set but invalid -> `None` (no name written, R5.12) + `StoreError::MachineInvalid` report (System status). Never reads hostname, user name or home path (R5.5). `LoginRequest.machine: Option<Box<str>>` -> `Core::bind_login` validates (`CoreError::BadRequest("machine")`), `Repo::set_machine` writes git config; `LoginBound.machine` + `RepoRow.machine` show it (R5.6-7). Written only in the item.md marker and `lww` lines (R5.8); `Debug`/log output of `Repo` and `StoreError` never includes it (log lines name repo id only).
- **DS12 R5 LWW record.** `item.md` key `machine` after `wrote`, written on every unit write with `Repo.machine`, omitted when `None`; reader keeps the read value so load -> render is byte-stable (R12.8). `merge.rs` `lww()`: parse both units' `item.md` with the frontmatter reader (pure, bytes already in hand), diff fields in `Field` order (title, description, type, project, repo, agent, model, effort, assignee, `blockedBy` -> `dependency`, each differing stage of `skips` -> `skip(stage)`, each differing doc of `autoApprove` -> `auto-approve(doc)`, `autoMerge`); keys with no `Field` (status, branch, head, outcome, humanGo, relatesTo, createdBy) not listed (Q2); unparseable side -> no fields. `LwwLoss` gains `fields: Option<Box<[Field]>>` (omitted when empty), `won_on`, `lost_on: Option<MachineName>` from each side's `machine` key. Deterministic from the two units, so two clones write byte-identical lines; dedupe key `lww-<hash(loser unit)>` unchanged (R5.2).
- **DS13 R6 moves on board.** `Derived.moves_h: [MoveOption; 9]` = `moves(item, &Actor::Human, board, cap)` at derive time (same load as flags; DE4 triggers cover every `moves` input: the item, its dependency targets' status, repo capacity). `Core::board(q, viewer, out)`: viewer `Human` -> `BoardEntry.moves = Some(views borrowed from Derived)`; other viewers -> sliced read, the watch-arm pattern (`watch_arm_begin` / `watch_arm_slice`, `watch::SLICE` 4 ms, each core-lock hold ≤ 5 ms): (1) `Core::board_begin(q, viewer) -> BoardRead` in one hold: entries JSON without moves (as today, ≤ 2 ms) + the ids of readable entries + `SnapBoard`, an owned `pernix_rules::Board` copy of what `moves` reads from the index (per entry id, `Summary`, `deps`; per repo running count) + `cap`; (2) `Core::board_load(&mut BoardRead, SLICE) -> bool` in its own hold per call: `Repo::load` of whole items until the slice crosses 4 ms, items moved into `BoardRead` (owned `Item`s; `Repo` lives in `Core`, so loads stay under the lock, as in watch arm); (3) outside the lock, after each slice, on the blocking pool: `moves(item, viewer, &snap_board, cap)` per loaded item, item dropped after; (4) outside the lock: entries JSON assembled with `"moves":[…]` spliced into each readable entry. Moves reflect the item at its load time against the index at `board_begin`; within one read they can trail the entry by the read's duration; the next read converges. An item gone or unreadable by its slice -> `moves` absent for that entry. Route `board`: Human -> one hold as today; agent -> `pool(begin)`, loop `pool(slice)` + compute, assemble. `moves: None` for unreadable entries (R6.3). Board signature takes the viewer (route already has `Who`).
- **DS14 R7.** `Inputs::ASSIGNEE = 1 << 6`. `verdict()`: `start` rows (T4, T5) union `ASSIGNEE` into `needs` for both `Allowed` and `Rejected`. Wire `Needs.assignee: Option<bool>` = `Some(true)` iff set (DS1). `evaluate` keeps assuming an agent assignee for start rows, so facts-only rejections are unchanged.
- **DS15 R8 locks.** `pernix_rules::locks(item) -> Vec<Field>`: terminal -> `Field::ALL` (11 unit fields + 3 skips + 3 docs = 17, fixed order); else `Agent`, `Model`, `Effort`, `Type` when `!planning(item)`, `Skip(s)` when `started(item, s)`, `AutoApprove(d)` when `approved(item, d)`. `fields::check` calls the same three predicates (extracted, no copy), so lock table and `locks` cannot diverge; property test R8.2. `ItemView.locks: Option<Vec<Field>>`. Item facts only: viewer does not change locks (actor checks come after locks, DD1).
- **DS16 R13 create with deps/skips.** `CreateItem` gains `deps: Option<Box<[NewDependency]>>` (`NewDependency { target: ItemId, until: Until }`), `skips: Option<Skips>`, `skips_reason: Option<Box<str>>`. `pernix_rules::create`: after preconditions, before `mint_item`: each dep through `deps::check_add` on a provisional item (same struct as committed), duplicates refused like a second `add-dependency`; skips through the `SetSkips` arm of `fields::check` (H/FM, FM report-only One-Off rule, `check_reason`). Any error -> return it, nothing minted (R13.2). Commit appends, same key and fingerprint, after `created`: `dependency-added` per dep (input order), then `skips { from: [], to, reason }` (existing ops, existing lines, R13.6). Fingerprint appends deps, skips, reason (R13.4). Replay (`creates` map, `take_while(key)`) already returns the whole group.
- **DS17 Gen-ts and web.** One task regenerates `web/src/api/*.ts`, then runs `pnpm install --frozen-lockfile && pnpm run typecheck && pnpm test && pnpm run build` in `web/` read-only (no edits) as a gate step (R12.2); e2e runs in CI.

## Components and Interfaces

### Files (changed unless marked new)

| File | Change |
|---|---|
| `crates/pernix-model/src/wire.rs` | `ProjectRow`, `SearchHits`, `SealChanges`, `SealPathDiff`, `SealPathView`, `SealChange`, `BlobInfo`, `ItemPath`, `Restored`; optional fields `SystemStatus.projects`, `RepoRow.machine`, `BoardEntry.moves`, `ItemView.{locks, pr_url, tampered}`, `Needs.assignee`, `LoginRequest.machine`, `LoginBound.machine` |
| `crates/pernix-model/src/pr.rs` | `Check`, `CheckState`, `PrState.{checks, run_url}` |
| `crates/pernix-model/src/command.rs` | `RecordCi.{checks, run_url}`, `CreateItem.{deps, skips, skips_reason}`, `NewDependency` |
| `crates/pernix-model/src/history.rs` | `Op::PrCi.{checks, run_url}`, `LwwLoss.{fields, won_on, lost_on}` |
| `crates/pernix-model/src/text.rs` | `MachineName`, `parse_machine_name` |
| `crates/pernix-model/src/error.rs` | `Field::ALL` const (no new variant) |
| `crates/pernix-rules/src/table.rs` | `Inputs::ASSIGNEE`, `verdict` |
| `crates/pernix-rules/src/fields.rs` | `locks`, shared predicates |
| `crates/pernix-rules/src/pr.rs` | `RecordCi` validation + apply of checks/run URL |
| `crates/pernix-rules/src/transition.rs`, `idem.rs` | create deps/skips; fingerprints |
| `crates/pernix-store/src/seal.rs` | `source`, `paths`, `diff` |
| `crates/pernix-store/src/repo.rs` | `restore_sealed`, `machine`, `set_machine`, journal `--remove` |
| `crates/pernix-store/src/frontmatter.rs`, `item_io.rs` | `machine` key |
| `crates/pernix-store/src/lines.rs`, `text.rs` | `pr-ci` and `lww` DTO keys, `state.json` pr keys, `Field` text table |
| `crates/pernix-store/src/merge.rs` | `lww` fields + machines |
| `crates/pernix-store/src/error.rs` | `NotTampered`, `Unclean { item, paths }`, `SealSourceMissing`, `RestoreIncomplete`, `SealRestored { item, paths }` (report), `MachineInvalid` (report) |
| `crates/pernix-engine/src/derived.rs` | `Derived.{moves_h, text}` |
| `crates/pernix-engine/src/core.rs` | `board(q, viewer)`, `search`, `seal_changes`, `restore`, `item_path`, item view fields |
| `crates/pernix-engine/src/roots.rs`, `status.rs` | `Root.remote`; projects, machine |
| `crates/pernix-api/src/routes.rs`, `errors.rs` | 4 routes; store codes `not-tampered`, `unclean`, `seal-source-missing`, `restore-incomplete` -> 409 |
| `crates/pernix-cli/src/forms.rs`, `cli.rs`, `build.rs`, `out.rs` | forms `item list` group `text`, `item seal`, `item restore`, `item path`; flags below |
| `crates/pernix-api/tests/attachment_headers.rs` (new) | R9 |
| `crates/pernix-store/tests/compat.rs` (new) | Q3 tests 1 and 2 |
| `web/src/api/*.ts` | regenerated only |
| `docs/architecture/` | closeout note R5.10 (closeout task) |

### Routes

| Route | Body -> response | Who | Req |
|---|---|---|---|
| `GET /api/board/search?text=&project=&repo=` | -> `SearchHits` | any authenticated | R2 |
| `GET /api/items/{id}/seal` | -> `SealChanges` | any authenticated | R4.2-3 |
| `POST /api/items/{id}/seal/restore` | empty -> `Restored { item, paths }` | human only | R4.4-9 |
| `GET /api/items/{id}/path` | -> `ItemPath` | any authenticated | R4.10 |

Existing routes extended: `GET /api/board` (moves), `GET /api/items/{id}` (locks, prUrl, tampered), `GET /api/system` (projects, machine), `POST /api/repos/login` (machine), `POST /api/items` (deps, skips), `POST /api/items/{id}/commands` `record-ci` (checks, runUrl).

### CLI (K14)

| Command | Route |
|---|---|
| `pernix item list --text <t>` | search, then board; prints matching rows |
| `pernix item seal <id>` | show changes |
| `pernix item restore <id>` | restore |
| `pernix item path <id>` | item path |
| `pernix repo login <repo> <login> [--machine <name>]` | login |
| `pernix item create ... [--dep <id>[:<until>]]... [--skip <stage>]... [--skip-reason <text>]` | create |
| `pernix pr ci <id> ... [--check <name>=<pass|fail|running>[@<url>]]... [--run-url <url>]` | `record-ci` |
| `pernix system` | prints projects and machine |

### Reused refusals (no new union member, R12.3)

| Case | Variant reused | Status |
|---|---|---|
| Search text empty / over 200 chars | `RuleError::Text(TextError::TooShort / TooLong { field: TextField::Body })` | 422 |
| R3 URL not https / bad host / control chars | `RuleError::Text(TextError::Shape { field: TextField::Body })` | 422 |
| R3 URL over 2 048 bytes | `RuleError::Text(TextError::TooLong { field: TextField::Body, max: 2048 })` | 422 |
| R3 check name invalid | `check_title` errors (`TextField::Title`) | 422 |
| R3 more than 64 checks | `RuleError::Text(TextError::TooLong { field: TextField::Body, max: 64 })` | 422 |
| R4 restore by non-human | `RuleError::HumanOnly { action: Action::Override }` (Q-D1) | 403 |
| R4 not tampered / unclean / no source / incomplete | store codes `not-tampered`, `unclean` (paths), `seal-source-missing`, `restore-incomplete` in `StoreErrorView` | 409 |
| R5 invalid machine name on login | `CoreError::BadRequest("machine")` -> `ErrorDetail::BadRequest { field: "machine" }` | 400 |
| R13 deps / skips | whatever `check_add` / `SetSkips` return today (`UnknownItem`, `DependencyCycle`, `ReasonRequired`, `HumanOnly { action: SetSkips }`, `FieldLocked`...) | as today |

Refusal text (R4.6, existing `Display` -> `message`): `unclean`: "<n> local edit(s) in this item: <paths>. Commit or discard the local edit, then restore."; `not-tampered`: "this item matches its seal; nothing to restore"; `seal-source-missing`: "the commit that sealed this item is not in the pernix branch history; nothing changed".

## Data Models

### Store-format fields added (Q3: absent = today's meaning, no backfill, no version marker; synthetic machine names only)

| Id | File | Field | Example line |
|---|---|---|---|
| F1a | `state.json` `pr` | `checks` (after `ciAt`, omitted when none) | `"checks": [{"name": "build · linux", "state": "fail", "url": "https://github.com/o/r/actions/runs/7/job/9", "at": "2026-11-23T10:00:00.000Z"}],` |
| F1b | `state.json` `pr` | `runUrl` (after `checks`, omitted when none) | `"runUrl": "https://github.com/o/r/actions/runs/7",` |
| F1c | `history.jsonl` `pr-ci` op | `checks`, `runUrl` (omitted when none) | `{"k":"k5","fp":"0123456789abcdef","at":"2026-11-23T10:00:00.000Z","a":"system","ch":"system","op":"pr-ci","head":"9f2c0d4e1a7b5c3d2e1f0a9b8c7d6e5f4a3b2c1d","ci":"red-own","checks":[{"name":"build · linux","state":"fail","at":"2026-11-23T10:00:00.000Z"}],"runUrl":"https://github.com/o/r/actions/runs/7"}` |
| F3a | `item.md` frontmatter | `machine` (after `wrote`, omitted when none) | `machine: mac-7f3a` |
| F3b | `history.jsonl` `lww` op | `fields`, `wonOn`, `lostOn` (each omitted when none/empty) | `{"k":"lww-0123456789abcdef","fp":"0000000000000000","at":"2026-11-23T14:05:00.000Z","a":"system","ch":"system","op":"lww","wonAt":"2026-11-23T14:05:00.000Z","lostAt":"2026-11-23T14:04:10.000Z","itemMd":"---\n…\n---\n","state":"{}\n","fields":["title","skip-qa"],"wonOn":"mac-7f3a","lostOn":"linux-09bc"}` |

`Field` text table (store `text.rs`, exhaustive both ways, D12): `type project repo agent model effort assignee title description dependency skip-code-review skip-qa skip-pr auto-approve-requirements auto-approve-design auto-approve-tasks auto-merge`. No other file changes: R13 uses existing `created`, `dependency-added`, `skips` lines; restore writes sealed bytes only.

### Wire (TS-optional fields, DS1)

```rust
pub struct ProjectRow<'a> { pub key: &'a str, pub name: &'a str }
pub struct SearchHits { pub ids: Vec<ItemId>, pub at: Millis }
pub enum SealChange { Changed, Added, Removed }               // kebab
pub struct SealPathView<'a> { pub path: Cow<'a, str>, pub change: SealChange }
pub struct BlobInfo { pub size: u64, pub oid: GitSha }
pub struct SealPathDiff { pub path: Box<str>, pub change: SealChange, pub text: Option<String>,
                          pub truncated: bool, pub sealed: Option<BlobInfo>, pub current: Option<BlobInfo> }
pub struct SealChanges { pub item: ItemId, pub sealed_commit: GitSha, pub paths: Vec<SealPathDiff> }
pub struct Restored { pub item: ItemId, pub paths: Vec<SealPathView<'static>> }
pub struct ItemPath<'a> { pub path: &'a str }
pub struct Check { pub name: Box<str>, pub state: CheckState, pub url: Option<Box<str>>, pub at: Millis }
pub enum CheckState { Pass, Fail, Running }                    // kebab
pub struct NewDependency { pub target: ItemId, pub until: Until }
// optional additions: SystemStatus.projects, RepoRow.machine, BoardEntry.moves: Option<[MoveView; 9]>,
// ItemView.locks: Option<Vec<Field>>, ItemView.pr_url: Option<Box<str>>, ItemView.tampered: Option<Vec<SealPathView>>,
// Needs.assignee: Option<bool>, PrState.checks/run_url, RecordCi.checks/run_url, Op::PrCi.checks/run_url,
// LwwLoss.fields/won_on/lost_on, CreateItem.deps/skips/skips_reason, LoginRequest.machine, LoginBound.machine
```

`GitSha` for `sealed_commit`/`oid`: git object ids are 40 hex (SHA-1 repos) or 64 hex (SHA-256 repos); `GitSha::parse` accepts both (40 or 64 lowercase hex).

## Budgets (K18; release ceilings asserted by `perf.rs`, alloc counts by `alloc.rs`, debug at 10x as today)

| Operation | Allocations | Release ceiling |
|---|---|---|
| Board read, 300 items, Human viewer, with moves | ≤ 2 (unchanged: body reserve + entries `Vec`; moves borrowed from `Derived`, inline `[MoveView; 9]`) | ≤ 4 ms; body ≤ 400 KB |
| Board read, 300 items, agent viewer | 300 `Repo::load` heaps (one item alive at a time outside the lock) + `SnapBoard` (1 + 1 per entry with deps) + entries JSON + body | every core-lock hold ≤ 5 ms (`board_begin` ≤ 5 ms, each `board_load` slice ≤ 5 ms); total ≤ 400 ms wall |
| Search, 300 items | ≤ 3 (needle, ids `Vec`, body) | ≤ 1 ms |
| Item read with locks + prUrl (warm, 200 events) | today + 2 (locks `Vec`, prUrl `String`) | ≤ 5 ms (unchanged) |
| Item read, tampered item | above + seal paths (3 git spawns) | ≤ 40 ms |
| Show changes, 10 changed paths, ≤ 64 KiB each | git output buffers + body | ≤ 100 ms; body ≤ 512 KiB |
| Restore, 10 paths | ≤ 6 git spawns + journal buffers | ≤ 500 ms |
| Warm pass, 300 items (adds moves + lowercase text) | + 1 text `Box<str>` per item | ≤ 300 ms (unchanged) |
| Unchanged Orca tick | 0 | unchanged |

Implementation measures each row on this host and records figures as a record-only amendment here and in the PR body.

## Error Handling

1. **Restore on unclean dir** (local hand edit of a sealed item): 409 `unclean`, paths item-relative, text names next step; nothing written. User discards (`git checkout`) or commits, then restores.
2. **Seal source missing** (seal added by a foreign commit, or history rewritten): 409 `seal-source-missing` for show changes and restore; ItemView still `seal: mismatch`, `tampered: []`.
3. **Restore crash** at any `CrashPoint` (after write, after `update-index`): intent left -> next scan completes it (D3); state is sealed (completed) or tampered (no rename happened); tampered bytes in `pernix` history. Crash test per point.
4. **Restore post-check not `Match`** (concurrent hand edit during restore): 409 `restore-incomplete`; item stays tampered, nothing lost.
5. **Invalid `pernix.machine`** in git config: no name written, `machine-invalid` report in System status; login with `--machine` invalid -> 400, config untouched.
6. **`git config` write fails** at default generation: report, `machine: None`; items write no marker.
7. **R3 invalid URL/check**: 422 via reused text errors; nothing changes.
8. **Agent board read** (300 loads): sliced, each core-lock hold ≤ 5 ms, so commands and watchers interleave; an item removed or turned unreadable between `board_begin` and its slice -> its `moves` absent; core poisoned or pool closed mid-read -> 503 `unavailable` as for every route (RK2).
9. **Search during warm pass**: `Derived` missing -> id-only match for those entries (same as unreadable).
10. **R13 create refused**: one error, no item, no `creates` entry; retry with same key re-evaluates.

## Testing Strategy

Every test: scratch HOME, scratch data dir, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`, git env per P3 test helper, loopback ephemeral ports, `gh` never on a real `PATH` (stub dir), synthetic names only.

### Unit (crate `#[cfg(test)]` and `tests/`)
- model: `parse_machine_name` accepts `mac-7f3a`, `a`, 64 chars; refuses empty, 65 chars, space, `\t`, `\n`, `\u{7f}`, `/`, `\`, `é`, leading `.`/`-` (R5.12). Wire round-trip for every new DTO; TS-optional attribute present (gen-ts snapshot).
- rules: `table.rs` T4/T5 `needs.assignee` (R7.1); `props.rs` new property: every `allowed { needs }` -> command with exactly those inputs (assignee -> `start` with agent or human) never fails with `AssigneeRequired`, `ReasonRequired`, `QuoteRequired`, `PrRefMissing`, `SupersededByInvalid` (missing-input set) (R7.2); `locks` property vs `fields::check` (R8.2) + terminal = `Field::ALL` (R8.3); `RecordCi` validation table and fingerprint (R3.5-6); create with deps/skips: success group order, each refusal leaves nothing, fingerprint conflict (R13.1-4).
- store: frontmatter `machine` read/write/absent; `lines.rs` golden lines for F1c, F3b added to `lines.jsonl`; `merge::lww` fields + machines table (each Field, both sides none, one side none, unparseable side), two-clone byte identity (R5.1-3); `seal::paths`/`diff` table (changed, added tracked, added untracked, removed, binary, over cap); `restore_sealed` table (not own, match, unclean worktree, unclean untracked, dirty set, no source, foreign seal commit, success) + crash points + "no path outside `<rel>/` changed" (R4.8); machine default `^(mac|linux|win)-[0-9a-f]{4}$`, never contains test host's hostname or user name (read in the test only, R5.11), stored in clone `.git/config`, not in scratch global config.
- `tests/compat.rs` (Q3): test 1 loads `item-golden` (+ a sealed copy built by the main-era code at task 1) -> parse, render byte-identical, sealed copy `Match` (R12.7); test 2 writes an item with F1 + F3 keys, load -> render byte-identical (R12.8).

### Integration (daemon `tests/`, CLI `tests/`)
- `routes.rs` route list includes the 4 routes; CLI `parity.rs` covers them.
- Search: id/title/description/case, project/repo filter, unreadable id-only, description change via command and via merge (R2).
- System: projects from fake Orca snapshot, absent key no row, change -> new name (R1); machine shown (R5.7).
- PR: `record-ci` with checks/run URL via HTTP and CLI flags; `prUrl` for `github.com/o/r`, `None` for other host; `gh` stub on `PATH` that writes a marker file -> marker absent after item read and `record-ci` (R3.7).
- Seal: tamper a sealed item via a foreign commit on the remote fixture -> `tampered` list, show changes text, restore by human -> `Match`, flag cleared, report event on SSE; agent claim -> 403 `human-only`; local untracked edit -> 409 `unclean` with item-relative paths and next-step text (R4).
- Board: Human board moves == item moves for every entry after a scripted sequence (create, dep, move dep target Done, capacity fill, doc approval) (R6.1-2); agent viewer board moves == that agent's item moves when nothing changes during the read (R6.1); T4/T5 on board carry `assignee` (R7.3).
- K18 lock hold, agent viewer (release, `perf.rs`, 300-item fixture): times `board_begin` and every `board_load` call (each = one core-lock hold in the route) and asserts each ≤ 5 ms; route test asserts the agent board route takes the sliced path (a command issued mid-read completes before the read ends).
- Create with deps/skips over HTTP and CLI (R13.7).
- `tests/attachment_headers.rs` (R9): one attachment per media type through `router()`; asserts four headers each.
- Alloc + perf rows of Budgets.

### Web (read-only gate)
- After gen-ts: `pnpm run typecheck`, `pnpm test`, `pnpm run build` in `web/` with no web edit (R12.2); CI e2e.

## Task outline (for tasks.md, ≤ 16)

1. Q3 baseline: sealed main-era fixture + `compat.rs` test 1 (before any format change).
2. Model wire + model types (DS1, all optional fields, new DTOs, `MachineName`, `Field::ALL`) + gen-ts + web read-only gate.
3. R1 projects + `Root.remote` + System status machine field plumbing.
4. R2 search (`Derived.text`, route, CLI `item list --text`).
5. R3 rules + store F1 + `prUrl` + CLI flags + `gh` stub test.
6. R4 store `seal::source`/`paths` + `ItemView.tampered`.
7. R4 show changes (`seal::diff`, route, CLI `item seal`).
8. R4 restore (store, engine, route, report event, CLI `item restore`) + item path route + CLI.
9. R5 machine name (store config, default, validation, login `--machine`, item.md F3a, privacy tests).
10. R5 LWW fields + machines (merge, F3b, two-clone test).
11. R7 `Inputs::ASSIGNEE` + `Needs.assignee` + property test.
12. R6 `Derived.moves_h` + board viewer + sliced agent read (`board_begin` / `board_load`, `SnapBoard`) + alloc/perf + lock-hold test.
13. R8 `locks` + property test.
14. R9 attachment header test.
15. R13 create deps/skips (rules, fingerprint, CLI).
16. Budgets measured + amendment, `compat.rs` test 2, PROTOCOL-2 assertion unchanged, closeout architecture note (R5.10).

## Risks

- **RK1 Restore blocked by local edits** (ruled Q6/P2): most local tampering is an uncommitted hand edit; restore refuses until discarded or committed. Text names the step.
- **RK2 Agent board read cost** (DS13): ~300 ms wall in ≤ 5 ms lock holds (lock-hold test); never blocks commands or watchers longer than one slice. Moves can trail entries within one read. If CLI agents poll the board, follow-up: cache per agent identity.
- **RK3 `git diff --relative` on Windows paths**: covered by CI Windows leg; untracked-file rendering in Rust avoids `--no-index`.
- **RK4 Parallel merge with threads-docs-ui**: second to merge reruns gen-ts (R12.9); type changes are optional-only, so the web branch compiles either way.
- **RK5 Lowercase vs simple case fold** (DS3): differs only for a handful of special-casing chars (e.g. `İ`); recorded.

## Rulings (foreman, design gate, 2026-11-23)

1. [x] **Q-D1 Restore refusal action:** O1, `RuleError::HumanOnly { action: Action::Override }`. The web UI is always the human, so this text is reachable only by CLI agents; the CLI prints its own restore-specific text for this refusal on `pernix item restore` ("only the human may restore a sealed item"). To be given proper members in the web switch spec.
2. [x] **Q-D2 Reused text refusals:** O1, as tabled (`TextField::Body` for URLs, check count, search text; `TextField::Title` for check names; 422). To be given proper members in the web switch spec.
3. [x] **RK2 change:** agent-viewer board read sliced, each core-lock hold ≤ 5 ms, moves computed outside the lock, K18 lock-hold test (DS13, Budgets, Error Handling 8, Testing, RK2). Record-only edit, no new gate.

## Links

- Related specs: `docs/specs/2026-11-17-model-rules/`, `2026-11-17-store/` (D3, D4, D8, D9, D12, D16), `2026-11-17-orca-reader/`, `2026-11-21-engine-api/` (DE2-DE4, budgets), `2026-11-22-cli/` (D10), `2026-11-22-board-ui/` (DV2, DV3, DV11, DV12, DV13d, DV15, D1), `2026-11-23-item-form/` (DV4, DV7), threads-docs-ui (branch `avataraps/spec-threads-docs-ui`, C4).
- Deferred: spec api-gaps-2 (R10-R11).
