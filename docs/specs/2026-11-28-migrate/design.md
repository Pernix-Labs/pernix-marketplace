---
status: approved
createdAt: 2026-11-28T00:46:09Z
updatedAt: 2026-11-28T00:54:30Z
approvedAt: 2026-11-28T00:54:30Z
---

# Design: Migrate (docs/specs, foreman plan.md and registry.md into Pernix items)

**Spec ID:** 2026-11-28-migrate
**Requirements:** [requirements.md](./requirements.md)

## Overview

`pernix migrate [<repo path>] [--foreman <dir>] [--dry-run] [--json]` reads every source into memory read-only, parses it with pure functions in `pernix-cli` (`crates/pernix-cli/src/migrate/`), groups the parts into one record per planned item (K1), and sends each record to one new CLI-only route `POST /api/repos/migrate`. `pernixd` derives the item id from the repo key and the record's source key, answers `existing` or `changed` when that id is held, else builds the item (pure `pernix_engine::migrate::build`), stages its attachments and writes it with `Repo::create` (store D9 seals Done and Abandoned in the same save). Dry run sends the same records with `dryRun: true`; the daemon computes the result and writes nothing. The daemon never sees a source path, only bytes, so sources cannot be touched by it. Every migrated event has actor `system`, channel `system`, idempotency key `mig-<id hex>`, fingerprint = source hash. `pernix item history` prints `migrated` on such lines (R9.6). No `orca` spawn, no new dependency, `PROTOCOL` stays 3.

## Gate inputs (requirements rulings, binding)

Q1 O1 (daemon route), Q2 O1 (surface as R1.1, no other flag), Q3 O1 (DISPATCHED -> Planned + `active` line), Q5 O1 (attach other files). Q4: form (2) variant O1, D1.

**DQ1 ruling (foreman msg_4cdd695f37e4, 2026-11-28, verbatim scope):** "O1, grant given: Approver::System + Via::Migrated, written only by the migrate route, never accepted from a client (keep the tests for both refusals). Web grant extended to exactly: web/src/text/review.ts viaText and approverText arms, web/src/docs/model.ts switch(a.via) arm rendering 'Migrated · approver not recorded · <time>', web/src/text/history.ts text for by === 'system', plus the regenerated web/src/api/Via.ts and Approver.ts and any type-level Covers list in web test files that tsc forces. No other hand-written web edit. Run the web size gate: if a cap is exceeded, raise only that cap by the measured remainder and log before/after bytes in closeout." This extends the NG7 exception (record-only amendment, recorded in closeout; requirements.md unchanged). assignee-ui leaves these arms alone; whichever merges second merges main and reruns gen-ts.

## Code Reuse Analysis

### Existing Components to Leverage
- **`pernix_rules::tasks::parse_bytes`** (`crates/pernix-rules/src/tasks.rs:72`): the one tasks.md parser (SE-1). Migrate reads `Parsed.tasks[].ticked` and `Parsed.issues` only.
- **`pernix_rules::Fnv`** (`crates/pernix-rules/src/idem.rs:19`): item id, attachment id and source hash derivation.
- **`pernix_store::parse_utc_seconds`** (`crates/pernix-store/src/text.rs:121`): frontmatter `createdAt` / `updatedAt` / `approvedAt` / `completedAt`; `YYYY-MM-DD` dates read as `<date>T00:00:00Z` through it.
- **`pernix_cli::media::sniff`** (`crates/pernix-cli/src/media.rs:25`): media and `FILE_MAX` check of every attached file (R4.9); SVG refused as for uploads.
- **`Repo::{stage, create, item_dir, load}`** (`crates/pernix-store/src/repo.rs:283-298`): staging by hash, one-save create with seal (store D9), existence across every login dir of the clone.
- **`Core::create` shape** (`crates/pernix-engine/src/core.rs:1081`): slot by `orca_id`, `index.put`, `after_write`, `publish`; `Core::migrate` repeats it minus rules and idempotency map.
- **Route helpers** (`crates/pernix-api/src/routes.rs`): `only(&c, Listener::Cli)`, `parse(body, cap)`, `with_core`, `DefaultBodyLimit` layer as on `/api/render`; `ROUTES` table entry `On::Cli`.
- **`GET /api/system` `RepoRow`** (`crates/pernix-model/src/wire.rs:1686`): CLI resolves the target repo (`path` -> `repo`, `project`, `name`, `state`) before any write; no new read route.
- **Exit codes** (`crates/pernix-cli/src/exit.rs`): `Local` 2/3/5, daemon `ErrorKind` 10-18; new `Migrate::Partial`.
- **Test support**: `crates/pernix-cli/tests/common/mod.rs` (`world_with`, `fakes`, `pernix`, `calls`), `crates/pernix-daemon/tests/support/world.rs` (`orca_world`, `one_repo` pattern), tripwires `crates/pernix-cli/tests/orca_tripwire.rs`, `crates/pernix-cli/tests/svc_tripwire.rs`, `crates/pernix-svc/tests/tripwire.rs`, parity `crates/pernix-cli/tests/parity.rs`.

### Integration Points
- **Model**: `wire::{MigrateRequest, MigrateItem, MigrateDoc, MigrateFile, MigrateOutcome, MigrateResult}` serde only, no `ts` derive (NFR). D1 adds `Approver::System`, `Via::Migrated` (additive, `generated_types_additive` stays green).
- **Engine**: new `crates/pernix-engine/src/migrate.rs` (`id_of`, `source_hash`, `build`) and `Core::migrate`.
- **API**: new `crates/pernix-api/src/migrate.rs` handler; `ROUTES` row; router line with `DefaultBodyLimit::max(cap(MIGRATE_MAX))`, `MIGRATE_MAX = 32 MiB`.
- **CLI**: `Cmd::Migrate(MigrateArgs)` in `cli.rs`, `FORMS` row, `crates/pernix-cli/src/migrate/{mod,specs,plan,registry,group,report}.rs`; `out.rs` history line marker.
- **Store**: two text arms in `crates/pernix-store/src/text.rs:234-241` (D1); no other change.
- **Web (granted, D1)**: `web/src/text/review.ts`, `web/src/docs/model.ts`, `web/src/text/history.ts`, regenerated `web/src/api/{Via,Approver}.ts`.
- **Data**: items land under `.pernix/<login>/` of the target repo, committed by the daemon's normal commit, pushed only by push policy (R11.4).

## Architecture

```mermaid
graph TD
    subgraph pernix CLI
        A[args + canonical paths<br/>R2.2 check] --> B[read sources<br/>fs::read only]
        B --> C1[specs.rs<br/>spec dir records]
        B --> C2[plan.rs<br/>Queue / Candidates / Human-owned]
        B --> C3[registry.rs<br/>rows]
        C1 & C2 & C3 --> D[group.rs<br/>join, status map, routing R8]
        D --> E[MigrateItem list + skips + warnings]
        S[GET /api/system<br/>repo id, project] --> F
        E --> F[one POST per item<br/>/api/repos/migrate]
        F --> R[report.rs<br/>text or --json]
    end
    subgraph pernixd
        F --> G[Core::migrate]
        G -->|id held| H[existing / changed]
        G -->|dryRun| I[created, nothing written]
        G -->|new| J[migrate::build -> Repo::stage + Repo::create<br/>seal if terminal]
        J --> K[index.put, after_write, publish]
    end
```

Why the CLI parses and the daemon builds: Q1 O1 puts parsing in the CLI; ids, attachments, seal and history need the repo key, the store and the clock, which only the daemon holds (RL3).

## Decisions

### D1. Q4 approval form (DQ1 = O1, ruled)

Form (1) is not possible without a new wire member. Rule-layer proof:
- `Approval.by` is `Approver { Human, Foreman }` (`crates/pernix-model/src/docs.rs:99-105`, TS `web/src/api/Approver.ts` `"human" | "foreman"`). A record with no human or foreman approver has no value to put there.
- `pernix_rules::docs::approver` (`crates/pernix-rules/src/docs.rs:202-222`) returns `ActorNotAllowed` for an actor whose roles are `SYS` (`crates/pernix-rules/src/roles.rs:32`). The rules never produce a System approval.
- Event actor `ActorRef::System` is allowed, but it is the event's actor, not the approval record's `by`.

Form (2) as worded (`Via::Migrated` alone) still needs a `by` value, so it records a human or foreman, and it needs two compile arms, not one (`web/src/docs/model.ts:78` `switch (a.via)` ending in `assertNever` at :89, and `viaText` `web/src/text/review.ts:34`). `web/src/text/history.ts:136` prints "approved by you" / "the foreman" from `by`.

Chosen (DQ1 O1): `Approver::System` + `Via::Migrated`, written only by `migrate::build`, never accepted from a client. Record `{ by: system, via: migrated, quote: "migrated: approved per <path> frontmatter; approver not recorded in the source", at, hash }`. Rust: store text arms (`crates/pernix-store/src/text.rs:234-241`), `Via` code 4 in `crates/pernix-rules/src/idem.rs:188`, `via_ok` false on every channel for `Migrated` (`crates/pernix-engine/src/verify.rs:180`), CLI `--via migrated` already a usage error (`crates/pernix-cli/src/build.rs:970`). Web (hand-written, granted lines only): `web/src/text/review.ts` `viaText` +`case "migrated"` and `approverText` +`case "system"`; `web/src/docs/model.ts:78` +`case "migrated"` record line `Migrated · approver not recorded · <time>`; `web/src/text/history.ts:136` `by === "system"` -> `"<doc> approved (migrated, approver not recorded)"`. TS: `web/src/api/{Via,Approver}.ts` regenerated, 0 new files; type-level Covers lists in web test files only where `tsc` forces them. Web tests (granted, foreman design ruling): one test case each for the migrated approval text in `web/src/docs/model.test.ts` (record line) and `web/src/text/history.test.ts` (history line). No other hand-written web edit. Web size gate runs; a cap exceeded is raised by the measured remainder only, before/after bytes in closeout.

### D2. Ids, keys, source hash (R3)

- Repo key for derivation = slot `remote` (Orca canonical remote key) when present, else `orca_id`. Same repo on two machines gives the same ids.
- `id = ItemId::from_raw(low 5 bytes of Fnv("pernix-migrate/1\0" + repo key + "\0" + source key))`.
- Source keys: `spec:<dir name>`, `plan:<PlanId>`, `task:<task id>`, `cand:<16 hex Fnv of normalized bullet>`, `human:<16 hex Fnv of normalized bullet>`. Normalized = trimmed, whitespace runs collapsed to one space.
- A group's key by precedence spec > plan > task (D4). Absorbed keys travel in `MigrateItem.also`; the daemon warns `already migrated as <id>, not merged` when an absorbed key's id exists (partly migrated repo whose grouping changed).
- Attachment id = low 5 bytes of `Fnv(item id raw + "\0" + file name)`.
- Source hash = `Fnv(serde_json::to_vec(&MigrateItem))`. The record holds every attached file's bytes, every doc's frontmatter times and gate, the title and the description (all registry rows and Queue lines), so a change to any one attached file reports `changed` (R3.3). No run time is in the record.
- Every migrated event: key `mig-<id 10 hex>` (14 B), groups 0..n, fingerprint = source hash. `existing` = holder's first event has that key and fingerprint; `changed` = key matches, fingerprint differs; first event key not `mig-` = `changed` plus warning `id held by a native item`.
- Id collision (40-bit id, two distinct source keys). Recorded source key of a held migrated item = the existing Created quote (D7), which starts `migrated: [<source key>] `; no new field. Daemon, holder's first event key `mig-`: quote prefix is not `migrated: [<request key>] ` -> result `collision`, held key (quote text up to the first `] `) as `warnings[0]`, nothing written; checked before the fingerprint, so never `existing` or `changed`. CLI, in one run: a returned id already returned for another source key -> collision whatever the daemon answered (covers dry run, where nothing is held). Both report `id collision: <key a> / <key b>` (a = first or held key, b = this key), nothing written for b.

### D3. Write path and route (R11, K14)

`POST /api/repos/migrate`, `On::Cli`, body cap `MIGRATE_MAX` 32 MiB, JSON cap of the reply `JSON_MAX`.

```
MigrateRequest { repo: RepoKey, project: ProjectKey, dryRun: bool, item: MigrateItem }
MigrateResult  { id: ItemId, result: "created" | "existing" | "changed" | "collision", warnings: [string] }
```

- Handler: `only(Listener::Cli)`, no actor check (no new rule, RL6). `Core::migrate(req, now)` = `Core::migrate_at(req, migrate::id_of(..), now)` (test seam: forced id): slot by `orca_id` (`CoreError::NoRepo`), repo open else `Unavailable("repo")`, id held -> `collision` / `existing` / `changed` (D2) without write, `dryRun` -> `created` without stage or write, else stage files, `build`, `Repo::create`, `index.put`, `after_write`, `publish`.
- One item per request: each item is one store save (no partial item, NFR Reliability), and the CLI knows exactly what was written when a request fails (R10.3).
- CLI first reads `GET /api/system`, picks the `RepoRow` whose canonical `path` equals the canonical repo path. None -> exit 16 `repo <path> is not open in pernixd`; `login` none or state not open -> exit 18; nothing sent (R11.3). Project = `RepoRow.project` if it parses as `ProjectKey`, else `RepoRow.name`, else `RepoRow.repo` (one warning).
- Parity (R11.2): `FORMS` row `words ["migrate"]`, `route Some(("POST", "/api/repos/migrate"))`; existing `every_cli_route_has_a_form` covers it.
- Items appear in `GET /api/board` at once (`index.put`), committed by the daemon's next commit (R11.4).

### D4. Grouping (K1, R7.2, R7.4)

Nodes: spec dirs of the target repo, Queue entries, registry rows. A row joins:
1. (a) the spec dir whose slug equals `worktree` or `worktree` without `spec-`. Two matches -> warning, step (a) skipped.
2. (b) the Queue entry with the row's plan id.
3. (c) the group of earlier rows with the same plan id (not `—`, `-`, `one-off`, empty).
4. (d) else its own group keyed `task:<task id>`.

A Queue entry joins the spec dir its rows matched in (a) when all such rows match the same dir; rows that match different dirs keep the entry apart with a warning `plan <id> spans <dir>, <dir>`. Spec dirs never merge with each other. One item per group (K1 alignment). Status: spec dir (R4.4) > Queue entry (R5.2) > last row (R7.3).

### D5. Mapping tables (R4-R7)

Spec dir (R4):

| Source | Pernix |
|---|---|
| dir `YYYY-MM-DD-<kebab>` | Spec item, title `# Requirements: <t>` else slug |
| other dir names (`_templates`, ...), subdirectories, files at `docs/specs/` top | skip `not a spec dir` / `subdirectory not migrated` |
| `status: draft` / `pending-review` / `approved` | gate `draft` / `pending-review` (`submittedAt` = `updatedAt`) / `approved` |
| missing or unknown `status`, no frontmatter | gate `draft`, warning |
| doc file missing | gate `missing` |
| tasks `completedAt` non-null | Done, outcome `merged` |
| else any doc file | Planned, `humanGo` true (Draft, `humanGo` false with a joined `HOLD` entry, amended 2026-12-12, R5.2) |
| else | Draft |
| `journal.md` | markdown attachment `journal.md`, kind `file` |
| other files | attachment under own name (`sniff`): `.md` markdown, else `application/octet-stream` |
| file over `FILE_MAX`, SVG, not UTF-8 | skip with reason; a doc file skipped leaves gate `missing` |
| tasks.md parse issues, all boxes ticked without `completedAt` | warning, item still created |
| Auto Approve | all three docs |

Plan Queue (R5): `### <PlanId> <name> — <STATE>` under `## Queue`.

| STATE | Status | humanGo | Report |
|---|---|---|---|
| `NEEDS-GO` | Draft | false | |
| `HOLD` | Draft (amended 2026-12-12, R5.2) | false | |
| `DISPATCHED` | Planned | true | `active` |
| other | skip `unknown state <s>` | | |

Type Spec when `vehicle:` starts with `spec`, else One-Off. Title `<name>`. Description = heading line + every following `- key: value` line verbatim (R5.4). `added: YYYY-MM-DD` -> created time (R5.5); text after the date ignored.

Candidates and Human-owned (R6):

| Section | Item | Created time |
|---|---|---|
| `## Candidates` top-level bullet | One-Off Draft, title = first sentence cut to 120 chars, description = full bullet with its continuation lines | leading `(YYYY-MM-DD` |
| `## Human-owned` top-level bullet | One-Off Planned, assignee `human`, `humanGo` true | `Added YYYY-MM-DD` |
| `<!-- -->` lines, blank lines | ignored | |
| title line, header lines, `## Pernix charter`, `## Standing ...`, NEXT lines, unknown `##` | skip `section "<heading>" not migrated`, `plan.md:<a>-<b>` | |

Registry (R7): rows of the `repo | worktree | task | plan | status` table.

| status text | Status, outcome (registry-only items) |
|---|---|
| starts `done`, holds `#<n>` | Done, `merged` |
| starts `done`, no `#<n>` | Done, `report` |
| starts `superseded` | Abandoned, `superseded(<target>)` when `superseded by <worktree>` resolves to a group in this run, else `dropped` |
| starts `lost in restart` | Abandoned, `dropped` |
| `dispatched` | Planned, `humanGo` true, `active` |
| anything else (`paused`, empty) | skip `unknown status <s>` |
| header row, `|---|` row, `foreman run:` line, comments | skip (header/comments reported once each) |
| wrong column count | skip `malformed row` |

Registry-only item: One-Off, title = `worktree`, description = rows under `## Registry`. Rows joined to any item are appended verbatim under `## Registry` at creation only (R7.5).

### D6. Repo routing (R8)

- Target name = basename of the target repo's main checkout (`RepoRow.path`).
- Registry row: `repo` column = target -> kept; other -> skip `other repo <name>`.
- Queue `vehicle:`: split on `,` ` ` `(` `)` `;`; a token equal to target -> kept; else the second comma field, when one token, names the other repo -> skip `other repo <name>`; else no repo named.
- No repo named (Queue without one, Candidates, Human-owned): kept only when the canonical foreman dir is inside the canonical repo checkout, else skip `unscoped: migrate from <foreman repo>` where `<foreman repo>` is the basename of the git checkout holding the foreman dir, or `unknown` (no `git` spawn: walks up for a `.git` entry).

### D7. History and times (R9, K12)

Events of a new item, in this order, all with the D2 marker:

| # | Op | `at` |
|---|---|---|
| 1 | `Created { status: Draft or Planned, quote }` | earliest source time (R9.1); spec without any `createdAt` -> dir date `00:00:00Z` |
| 2 | per doc in gate order: `DocUploaded`, `DocSubmitted` if gate >= pending-review, `DocApproved` if approved (D1) | `createdAt`, `updatedAt`, `approvedAt` |
| 3 | terminal only: `Status { from: created status, to, reason: None, quote }`, then `Outcome(o)` (as `commit_move`, `crates/pernix-rules/src/transition.rs:510`) | tasks `completedAt`; registry has no time |
| 4 | `AttachmentAdded` per other file, name order | run time |

- Created quote: `migrated: [<source key>] <path>:<line> (source <16 hex>)` (the key is the D2 recorded source key), plus `; run time: <list>` naming every event of this item that has no source time. Status quote: same head. This is the R9.4 text; ops without a text field (`DocUploaded`, `DocSubmitted`, `AttachmentAdded`, `Outcome`) carry the marker only (DD3).
- A field missing from a source time -> run time, listed in the Created quote.
- `statusSince` = `at` of the last of events 1 and 3 (R9.5). `created_by` = System. Attachments `by` System, `at` = their event's `at`.
- R9.6: `pernix item history` text appends `  migrated` to a line whose `channel` is `system` and `id.key` starts `mig-` (`crates/pernix-cli/src/out.rs:533`). Clients cannot reach channel `system`, so a native event never matches. `--json` already carries both fields.

### D8. CLI flow, report, exit codes (R1, R10)

1. clap parse; invalid -> exit 2, one usage line (R1.4). `--help` lists `<repo path>`, `--foreman`, `--dry-run` and the global `--json` (R1.6). Global `--key` is ignored by migrate.
2. Canonicalize repo path, `<repo>/docs/specs`, foreman dir and its `plan.md`, `registry.md`. Missing or unreadable -> exit 5 naming the path (R1.2). Any source inside canonical `<repo>/.pernix` -> exit 2 (R2.2).
3. Read every file with `fs::read` (metadata length first, files over `FILE_MAX` not read). No write, rename, create or `set_times` on any source path (R2.1).
4. Parse, group, build records. 5. `GET /api/system` (D3). 6. One POST per record in source order (spec dirs by name, then Queue, Candidates, Human-owned, registry-only groups).

Report (stdout, source order, paths relative to the repo for `docs/specs`, to the foreman dir for `plan.md` / `registry.md`; no absolute path):

```
<id>  <source key>  <type>  <status>  created|existing|changed[  active]
id collision: <key a> / <key b>
skip  <path>:<line>[-<line>]  <reason>
warn  <path>:<line>  <text>
created N existing N changed N collisions N skipped N warnings N
```

`--json`: one document `{ items: [{id, source, type, status, result, active}], collisions: [{a, b}], skips: [{path, line, end, reason}], warnings: [{path, line, text}], counts: {...} }` (CLI type, not wire). Dry run prints the identical report; `dry run: nothing written` goes to stderr.

| Exit | When |
|---|---|
| 0 | run completed, skips, warnings and collisions included (R1.5) |
| 2 | usage; source inside `.pernix/` |
| 3 | `pernixd` unreachable |
| 5 | source path missing or unreadable |
| 16 / 18 | repo not open (D3), before any write |
| 10-18 | first item request refused with that daemon kind, nothing written |
| 40 | `Migrate::Partial`: a request failed after at least one item was created; report so far + error line printed (R10.3) |

Exit 40 prints the rerun hint as its last stderr line: `rerun the same pernix migrate command to finish; created items report existing`. Rerun completes per R3.4 (ids and records are deterministic).

## Data Models

```
MigrateItem {                      // serde camelCase, no ts
  source: Box<str>,                // D2 source key
  also: Box<[Box<str>]>,           // absorbed source keys
  origin: Box<str>,                // "<path>:<line>" for the quote
  ty: ItemType,
  createdStatus: Status,           // Draft | Planned
  status: Status,                  // Draft | Planned | Done | Abandoned
  humanGo: bool,
  assignee: Assignee,              // None | Human
  title: Box<str>, description: Box<str>,
  outcome: Option<MigrateOutcome>, // merged | report | dropped | superseded(source key)
  created: Option<Millis>, ended: Option<Millis>,
  docs: [Option<MigrateDoc>; 3],
  files: Box<[MigrateFile]>,       // non-doc files, name order
}
MigrateDoc  { file: MigrateFile, gate: DocGate, createdAt, updatedAt, approvedAt: Option<Millis> }
MigrateFile { name: Box<str>, text: Box<str> }   // UTF-8 only (DD2); media from name
```

`build(rec, id, repo, project, now) -> Item`: pure; `superseded(source key)` resolved by `id_of` in the daemon.

## Error Handling

1. **Source missing/unreadable:** exit 5 before any request; path named.
2. **Source inside `.pernix/`:** exit 2; nothing read past canonicalization.
3. **Repo not open / daemon down:** exit 16/18 or 3; nothing sent.
4. **Store write fails on item k:** daemon returns the store error; item k not written (one save); CLI prints k-1 results, the error, exit 40. Staged blobs of item k go to the existing staging sweep.
5. **Kill mid-run:** items before the kill are whole; rerun reports them `existing`, creates the rest.
6. **Malformed rows, frontmatter, tasks.md:** skip or warning, run continues, exit 0.
7. **Record over `MIGRATE_MAX`:** CLI checks the encoded size first: skip `item over 32 MiB`, no request.

## Deviations from requirement text

DD1-DD5 accepted (foreman design ruling).

- **DD1 (R5.1).** A Queue entry joined to a spec dir through registry rows is folded into the spec dir's item, not created on its own (K1 alignment line, D4).
- **DD2 (R4.7).** Files that are not UTF-8 are skipped and reported. JSON carries text only and no encoder exists without a new dependency. No such file exists in either repo's `docs/specs` today.
- **DD3 (R9.4).** Ops with no text field carry the marker (system actor, system channel, `mig-` key) but no text; the Created quote names the source path, line, hash and every run-time event of the item.
- **DD4 (NFR).** "`PROTOCOL` stays 2" reads 3 on main since watch-doorbell; it stays 3.
- **DD5 (R10.3).** Exit 40 only when an item was already created; a refusal of the first request keeps its daemon code (10-18), since nothing was written.

## Testing Strategy

All tests: scratch HOME and data dirs, `env_clear` plus explicit unsets of `CLAUDE_CONFIG_DIR` and `ORCA_*`, `PATH` = fakes dir only, fixtures copied to scratch first and every resolved source path asserted under the scratch copy (R12.4).

### Fixtures `tests/fixtures/migrate/` (synthetic, R12.3)

- `alpha/docs/specs/`: `2026-01-05-done-spec` (all three approved, `completedAt`, `journal.md`, `closeout.md`, `review-r1.md`), `2026-01-06-draft-only`, `2026-01-07-pending` (requirements approved, design pending-review, no `approvedAt` on one approved doc), `2026-01-08-ticked` (all ticked, `completedAt: null`), `2026-01-09-bad-front` (no frontmatter, unknown status, tasks.md parse issue), `2026-01-10-empty`, `2026-01-11-dup` + `2026-02-11-dup` (ambiguous slug), `2026-01-12-blob` (non-UTF-8 file, `.svg`), `_templates/`, `notes/`, a subdirectory.
- `beta/docs/specs/2026-01-20-beta-spec/`.
- `foreman/plan.md`: header, charter, standing rulings, NEXT line, Queue with NEEDS-GO, HOLD, DISPATCHED, an unknown state, vehicle `spec, alpha`, `one-off, alpha`, `spec, beta`, no repo; Candidates with dated, undated, multi-line bullets and a comment; Human-owned with `Added`; an unknown `##`.
- `foreman/registry.md`: header, comments, rows for every R7.3 status, `paused`, `beta` rows, plan-id links spec dir <-> Queue entry, two rows on one plan id, `—` plan, superseded with and without a resolvable target, a malformed row.
- Oversize file (> `FILE_MAX`) and the 30-spec / 150-row perf set are generated in scratch by the test, not committed.
- Repo names `alpha`, `beta`; no real user, path, repo or token-shaped literal (checked by the existing fixture scan if one applies, else a test grep).

### Unit (no daemon)

- `crates/pernix-cli/tests/migrate_parse.rs`: spec dir parse, plan.md, registry.md, grouping, routing, normalization, report text, determinism (same input twice -> equal records and order).
- `crates/pernix-engine/tests/migrate.rs`: `id_of` stable and repo-scoped, `source_hash` changes per attached file, `build` events/times/`statusSince`/markers/approval form, `Core::migrate` existing/changed/native-holder/dry/collision, seal match, write failure leaves no item.

### Integration (in-process daemon, `world` with clones named `alpha` and `beta`)

- `crates/pernix-cli/tests/migrate.rs`: real run, rerun, dry run, partly migrated board (subset run then full run, and `PERNIX_TEST_MIGRATE_FAIL_AT=<n>` in the `fake` build: stop as if request n failed), two repos, foreman inside/outside, sources untouched, history marker, board without restart, exit codes, `orca` persona on `PATH` never called.
- `crates/pernix-cli/tests/parity.rs`: unchanged test, new `FORMS` row.

### Planned requirement-to-test table (closeout confirms by grep)

| Criterion | Test | File |
|---|---|---|
| R1.1 | `reads_specs_and_foreman`, `specs_only_without_foreman` | `crates/pernix-cli/tests/migrate.rs` |
| R1.2 | `missing_source_exits_5` | same |
| R1.3 | `dry_run_writes_nothing` (no item dir, staging file or commit) | same |
| R1.4 | `bad_args_exit_2` | same |
| R1.5 | `skips_and_warnings_exit_0` | same |
| R1.6 | `help_lists_flags` | same |
| R2.1 | `sources_untouched` (real, dry, failed, interrupted: bytes, mtime, listing) | same |
| R2.2 | `source_in_pernix_dir_refused` | same |
| R2.3, R12.4 | `scratch_copies_only` (path assertions in every test helper) | same |
| R3.1 | `ids_deterministic_and_repo_scoped` | `crates/pernix-engine/tests/migrate.rs` |
| R3.2 | `rerun_changes_nothing` (no file, history line, commit) | `crates/pernix-cli/tests/migrate.rs` |
| R3.3 | `existing_never_modified`, `any_attached_file_change_reports_changed` | both files |
| R3.4 | `interrupted_run_completes` (FAIL_AT, compare with one uninterrupted run, run-time fields normalized) | `crates/pernix-cli/tests/migrate.rs` |
| R3.5 | `terminal_items_sealed_match` | same |
| R4.1-R4.9 | `spec_dir_*` one per criterion | `crates/pernix-cli/tests/migrate_parse.rs`, `crates/pernix-engine/tests/migrate.rs` (R4.3 approval) |
| R5.1-R5.5 | `queue_*` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R6.1-R6.3 | `candidates_*`, `human_owned_*`, `other_sections_reported` | same |
| R7.1-R7.5 | `registry_*` | same |
| R8.1-R8.4 | `two_repos_no_duplicates`, `routing_*` | both CLI files |
| R9.1-R9.5 | `history_times_*` | `crates/pernix-engine/tests/migrate.rs` |
| R9.6 | `history_marks_migrated` | `crates/pernix-cli/tests/migrate.rs` |
| R10.1, R10.2 | `report_text`, `report_json` | same |
| R10.3 | `partial_failure_exit_40` (report so far, error line, rerun hint on stderr) | same |
| R11.1 | `cli_never_writes_pernix_dir` (stub daemon answers `created` without writing; `.pernix/` tree unchanged after the run) | same |
| R11.2 | `every_cli_route_has_a_form` | `crates/pernix-cli/tests/parity.rs` |
| R11.3 | `repo_not_open_refused`, `daemon_down_exit_3` | `crates/pernix-cli/tests/migrate.rs` |
| R11.4 | `board_shows_items_without_restart` | same |
| R11.5 | `dry_run_reports_existing_and_changed` | same |
| R12.1 | harness (scratch, unsets, fakes PATH) | `crates/pernix-cli/tests/common/mod.rs` |
| R12.2 | `orca_on_path_never_run` + existing tripwires | `crates/pernix-cli/tests/migrate.rs`, `crates/pernix-cli/tests/orca_tripwire.rs`, `crates/pernix-cli/tests/svc_tripwire.rs`, `crates/pernix-svc/tests/tripwire.rs` |
| R12.3 | `fixtures_synthetic_and_complete` | `crates/pernix-cli/tests/migrate_parse.rs` |
| D1 | `migrated_approval_record` (by system, via migrated, quote, hash = attached bytes), `via_migrated_refused_from_clients` (`via_ok`, rules, CLI usage), `system_approver_refused_from_clients` (rules `approver` never yields System); wire roundtrip of both members | `crates/pernix-engine/tests/migrate.rs`, `crates/pernix-model/tests/wire_roundtrip.rs` |
| D1 web | granted test cases: `recordText` and history text for a migrated approval; web size gate (bytes before/after in closeout) | `web/src/docs/model.test.ts`, `web/src/text/history.test.ts` (existing files) |
| D2 collision | `id_collision_against_held` (seam: `Core::migrate_at` forced id; held item with another recorded key -> `collision`, held key returned, nothing written, never `existing`/`changed`) | `crates/pernix-engine/tests/migrate.rs` |
| D2 collision | `id_collision_reported` (seam: `fake` build `PERNIX_TEST_MIGRATE_SAME_ID=1`, `id_of` returns one id; dry run = in-run, real run = against held; `id collision: <a> / <b>` line, count, exit 0, no item for b) | `crates/pernix-cli/tests/migrate.rs` |
| NFR perf | `dry_run_30_specs_150_rows` prints elapsed, asserts correctness only | `crates/pernix-cli/tests/migrate.rs` |

## Open questions

1. [x] **DQ1 Q4 form.** **Ruling: O1, web grant as recorded in "Gate inputs"** (foreman msg_4cdd695f37e4). Form (1) fails (D1 proof). Options: (O1) `Approver::System` + `Via::Migrated`; web: `web/src/text/review.ts` 2 arms, `web/src/docs/model.ts:78` 1 arm, `web/src/text/history.ts:136` 1 condition. (O2) `Via::Migrated` alone with `by: human` placeholder ignored on display; web: `web/src/docs/model.ts:78`, `web/src/text/review.ts:34`, `web/src/text/history.ts:136`; record still names a human (against the Q4 ruling). (O3) no `Approval` record: gate `approved`, `approval: None`, quote in the Created event; no wire or web change, but `crates/pernix-engine/src/dag.rs:102` needs an approval, so a migrated Planned spec cannot materialize until re-approved; R4.3 and R9.3 deviate. **Rec: O1.**

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-17-store` (D9 seal, D11 lock), `docs/specs/2026-11-21-engine-api`, `docs/specs/2026-11-22-cli` (DC1, DC2, parity), `docs/specs/2026-11-27-spec-engine` (tasks parser), `docs/specs/2026-11-26-assignee-start`, `docs/specs/2026-11-27-watch-doorbell` (PROTOCOL 3)
- Source shapes: proposal §4 row P13, storage research §11, workflow-model research §2, the foreman plan.md / registry.md
