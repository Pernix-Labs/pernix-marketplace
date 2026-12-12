# Migrate

How `pernix migrate` turns a repo's `docs/specs` dirs and a foreman dir's `plan.md` and `registry.md` into Pernix items, and the `plan.md` charter and standing rulings into the [project store](project-store.md): read-only parsing in the CLI, one human-only daemon route per item, deterministic ids and source hashes, and sealed terminal items.

Spec: [2026-11-28-migrate](../specs/2026-11-28-migrate/requirements.md), shipped state in its [closeout](../specs/2026-11-28-migrate/closeout.md). Store and seals it writes through: [store](store.md).

## Components

| Component | Where | Role |
|---|---|---|
| CLI command | `crates/pernix-cli/src/migrate/mod.rs` | `pernix migrate [<repo path>] [--foreman <dir>] [--dry-run] [--json]`. Canonicalizes and reads sources (never writes them), skips symlinks that leave `docs/specs` or the foreman dir, picks the repo row from `GET /api/system`, sends one POST per record, maps exit codes. |
| CLI parsers | `crates/pernix-cli/src/migrate/specs.rs`, `plan.rs`, `registry.rs`, `group.rs` | Pure. Spec dir frontmatter and docs, plan.md Queue, Candidates and Human-owned, plan.md `Pernix charter` and `Standing human rulings` sections, registry rows, grouping into one `MigrateItem` per planned item (spec > plan > task). |
| CLI report | `crates/pernix-cli/src/migrate/report.rs` | Text and `--json` report: item lines, collisions, skips, warnings, counts. Paths relative, never absolute. |
| Wire | `crates/pernix-model/src/wire.rs` | `MigrateRequest`, `MigrateItem`, `MigrateDoc`, `MigrateFile`, `MigrateOutcome`, `MigrateResult`, `MigrateStatus`. |
| Engine builder | `crates/pernix-engine/src/migrate.rs` | Pure. `id_of`, `source_hash`, `attachment_id`, `key_of`, `check` (refusals before any write), `build` (item, history, approvals). |
| Engine core | `crates/pernix-engine/src/core.rs` | `Core::migrate` -> `migrate_with`: slot, held-id lookup, dry run through `Repo::check_create`, else stage, `build`, `Repo::create`, `index.put`, publish. `migrate_at` (forced id) is a `seams` wrapper only. |
| API | `crates/pernix-api/src/migrate.rs` | `POST /api/repos/migrate`, CLI listener only, human only, body cap `MIGRATE_MAX` 32 MiB. |
| Project parts | `crates/pernix-cli/src/migrate/mod.rs`, `crates/pernix-engine/src/project.rs`, `crates/pernix-api/src/project.rs` | After items, one `POST /api/project/migrate?project=<key>` per part, charter first, then rulings in file order. CLI listener only, human only. |
| Store | `crates/pernix-store/src/text.rs` | `Approver::System` (`"system"`) and `Via::Migrated` (`"migrated"`) text arms. Store schema stays 1. |

## Flow

```mermaid
sequenceDiagram
    participant C as pernix migrate (CLI)
    participant D as pernixd
    participant S as store (pernix branch)
    C->>C: read and parse sources, group into records (no writes)
    C->>D: GET /api/system (repo row, login, project)
    opt plan.md has a charter or rulings
        C->>D: GET /api/project?project=<key> (route probe, older daemon: exit 16)
    end
    loop one record per request, source order
        C->>D: POST /api/repos/migrate {repo, project, dryRun, item}
        D->>D: human_only, migrate::check, id_of, held id?
        D-->>C: existing / changed / collision (nothing written)
        D->>S: stage files, build, Repo::create (seal if Done or Abandoned)
        D-->>C: created
    end
    loop one part per request, charter first, then rulings in file order
        C->>D: POST /api/project/migrate?project=<key> {repo, dryRun, part}
        D->>S: append to each member's project events (not on existing, changed or dry run)
        D-->>C: created / existing / changed
    end
    C->>C: report, exit code
```

Dry run sends the same records with `dryRun: true`. The daemon measures each file, builds the item and runs `Repo::check_create`, so it refuses what a real run refuses, and writes nothing. The daemon never sees a source path, only bytes.

## Ids and source hash

- Repo key = slot `remote` when present, else `orca_id`. The same repo on two machines gives the same ids.
- A held id is looked up under both the remote-derived and the `orca_id`-derived key, so a slot that learns its remote after a first run reruns `existing` (closeout DR9).
- Item id = low 5 bytes of `Fnv("pernix-migrate/1\0" + repo key + "\0" + source key)`. Source keys: `spec:<dir>`, `plan:<PlanId>`, `task:<task id>`, `cand:<hash>`, `human:<hash>`. A keyless registry row is keyed on a hash of its normalized cells, not its line.
- Source hash = `Fnv` over the tag `pernix-migrate-src/1\0` and a fixed, length-prefixed field list (every attached file, gate, time, title, description). `origin` is not hashed, so a moved source line stays `existing`.
- Every migrated event: actor and channel `system`, idempotency key `mig-<id hex>`, fingerprint = source hash.

## Plan Queue states

| State in plan.md | Imported as | `humanGo` |
|---|---|---|
| `NEEDS-GO`, `HOLD` | Draft | false |
| `DISPATCHED` | Planned, `active` in the report | true |
| anything else | skipped, `unknown state <s>` | |

An entry joined to a spec dir takes the spec dir's state, except that `HOLD` makes an unfinished spec dir without a `DISPATCHED` entry Draft with `humanGo` false, docs and gates kept.

The human approves a Draft by moving it to Planned, which needs an agent and a model on the item. The start condition of a `HOLD` entry stays in the description. Before 2026-12-12 `HOLD` was imported as Planned with `humanGo` true. The state is part of the source hash, so a rerun reports such an item `changed` and leaves it as it is.

## Idempotency and partly migrated repos

A held id answers without a write. `existing`: the first event has the `mig-` key and the same fingerprint. `changed`: same key, other fingerprint, or the id is held by a native item (warning). `collision`: the held item's Created quote names another source key. Migrate only creates and never updates an item. One item per request is one store save, so an interrupted or failed run leaves whole items only. Rerunning the same command finishes it, and created items report `existing`. An absorbed key whose id is already held warns `already migrated as <id>, not merged`.

## Approval form and history markers

An approved doc gets `{ by: "system", via: "migrated", quote: "migrated: approved per <path> frontmatter; approver not recorded in the source" }`. Clients can never send either value (`via_ok` refuses `Migrated` on every channel, the rules never produce a `System` approver). The Created quote is `migrated: [<source key>] <path>:<line> (source <hash>)`, plus the run-time events. `pernix item history` appends `  migrated` to every line with channel `system` and a `mig-` key. The web shows `Migrated · approver not recorded`.

## Project charter and rulings

The section body under a heading starting `Pernix charter` becomes the target project's charter, verbatim. Each top-level bullet under a heading starting `Standing human rulings` becomes one ruling, source `migrated`, given time from the first `(YYYY-MM-DD)` in the heading, else the run time. Other lines in that section are skipped by line number. The header and NEXT lines stay skipped. Idempotency key `mig-` + fnv64 of origin and content. A rerun reports a byte-equal charter or ruling quote, active or retired, `existing`, so a retired migrated ruling is never re-added. A stored charter that differs from the source reports `changed` and is not overwritten. A dry run writes nothing, repair included. The counts line adds `charter <status>, rulings <c> created <e> existing`.

## Human-only route

A migrated record can carry `humanGo`, approved gates and a seal, so only the human may send it. The handler calls `who.human_only(Action::Create)` (no migrate action exists) before parsing the body. A claimed terminal, foreman included, gets `rule` 403 `human-only`, CLI exit 10, nothing written. The human runs migrate from an unclaimed terminal. `migrate::check` also refuses with `bad-request` `status` any record whose status or created status is outside Draft, Planned, Done and Abandoned, in dry and real runs.

## Exit codes

| Exit | When |
|---|---|
| 0 | run completed, skips, warnings and collisions included |
| 2 | usage error, or a source inside `.pernix/` |
| 3 | `pernixd` unreachable |
| 5 | source path missing or unreadable |
| 10 | first request refused by a rule (a claimed terminal: `human-only`), nothing written |
| 16 / 18 | repo not open in `pernixd`, nothing sent |
| 16 | plan.md has a charter or rulings and `pernixd` has no project routes (older daemon): `pernixd <v> does not know pernix project; upgrade pernixd`, nothing written |
| 10-18 | first item, charter or ruling request refused with that daemon kind, nothing written |
| 40 | a request failed after an item, the charter or a ruling was created; report so far, error line, rerun hint as last stderr line |

## Compatibility

Upgrade `pernixd` on every clone that shares the repo's `pernix` branch before anyone runs migrate. The store schema stays 1, so an older daemon does not stop at `SchemaTooNew`. It cannot parse `system` or `migrated` and treats such an item read-side only: `load` fails `Corrupt` on `state.json`, the board still lists it, and the daemon reports, rewrites, quarantines, commits, pushes and seals nothing because of it. A diverged merge keeps the remote's item dir byte for byte. Test: `unknown_approval_from_remote_is_read_only` (`crates/pernix-store/tests/sync.rs`).
