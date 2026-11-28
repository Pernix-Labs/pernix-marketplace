# Project store

Per Orca project: a versioned charter, standing rulings and context pointers, with project history. Stored as append-only event lines on each repo's `pernix` branch, written to every open repo of the project, folded on read. Also the W4 follow-up read fields (`DaemonInfo.host`, `OrcaView.socket`, `OrcaView.terminalsWithItems`, `AssignmentView.pushedAt`) and the DAG override command exported to TS.

Spec: [2026-11-28-project-store](../specs/2026-11-28-project-store/requirements.md), shipped state in its [closeout](../specs/2026-11-28-project-store/closeout.md). Store it writes through: [store](store.md). Migrate import: [migrate](migrate.md).

## Components

| Component | Where | Role |
|---|---|---|
| Model | `crates/pernix-model/src/project.rs`, `wire.rs` | `ProjectEvent { id, k, at, by, project, op, origin }`, `ProjectOp` (`Charter`, `Ruling`, `Retire`, `Context`, `Remove`), id kind `pe`. Views `ProjectView`, `CharterView`, `RulingView`, `ContextView`, `ProjectEventView`, command `ProjectCommand`, reply `ProjectWriteResult`. CLI-only `ProjectQuery`, `ProjectMigrateRequest`, `ProjectMigrateResult`. |
| Rules | `crates/pernix-rules/src/project.rs` | Pure. `fold` (dedupe by id, charter current = max `(v, id)`, conflicts off the `base` chain minus `resolves`) and `check` (role, then shape, then state). |
| Store | `crates/pernix-store/src/project.rs`, `repo.rs` | `<login>/project/events.jsonl`, one compact JSON line per event, `deny_unknown_fields`. `Repo::project_events`, `Repo::append_project` (journal append), `Repo::is_writable`. Merge needs no new code: `*.jsonl` outside `items/` merges by line union. |
| Engine | `crates/pernix-engine/src/project.rs` | `SlotProject` per repo slot in memory. `project_of` maps an Orca repo to its stored key. `project_command` (fan-out, partial failure count), `project_migrate`, `project_view`, `project_history`, repair. |
| Events | `crates/pernix-engine/src/events.rs` | `EventLog::project`: `event: project` frame `{"project":"<key>"}` to UI streams. No `Meta`, so `pernix watch` never sees it. |
| API | `crates/pernix-api/src/project.rs` | `GET /api/project`, `GET /api/project/history`, `POST /api/project/commands` (both listeners), `POST /api/project/migrate` (CLI listener, human only). |
| CLI | `crates/pernix-cli/src/project.rs`, `forms.rs` | `pernix project show`, `charter [edit]`, `rulings [--all]`, `ruling add|retire`, `context [add|rm]`, `history`. Each takes `--project <key>` (default: the project of the repo at the current directory) and `--json`. |

## Project key

The stored key is the Orca project display name, the same value items store as `project` (`RepoRow.project`, `ProjectRow.name`). `ProjectRow.key` (Orca id) is not accepted. The key travels as the `project=` query parameter, never a path segment. File paths carry no key, so a renamed Orca project keeps its data under the old key, exactly as its items do.

## Write and read

```mermaid
sequenceDiagram
  participant C as caller
  participant E as engine
  participant A as repo A
  participant B as repo B
  C->>E: POST /api/project/commands?project=<key> (Idempotency-Key)
  E->>E: fold, key seen? -> first result plus repair
  E->>E: rules::project::check
  E->>A: append_project(ev)
  E->>B: append_project(ev)
  E-->>C: {id, held, repos, summary}
```

- **Members** of a key: open repos that Orca maps to the key, writable (`Repo::is_writable`), with readable project data. None -> `Unavailable("project repo")`.
- **Read set**: every event carrying the key in every readable open repo, own logins only. Folded per request from memory.
- **Partial failure**: success when at least one member holds the event. `summary` says how many in plain words.
- **Repair** appends each missing event unchanged to each member, checked by id. Triggers: before and after every write, after open, after every fetch merge, and on an Orca repo-to-project map change.
- **Charter**: a save names its `base` rev. A stale base is refused `stale-charter` (409, CLI exit 11). Two clones saving from one base both survive the union. The higher `(v, id)` is current, the other is listed in `ProjectView.conflicts` until H saves with `resolves`.

## Actors

| Command | Allowed |
|---|---|
| read | every authenticated actor, both listeners |
| `save-charter`, `retire-ruling` | H |
| `add-ruling`, `add-context`, `remove-context` | H, FM |
| project migrate | H, CLI listener |

## Compatibility

Store `SCHEMA` stays 1 and `PROTOCOL` stays 4. An older daemon (store code of `ef2bf47`) treats project files read-side only: no rewrite, quarantine, commit or push because of them, and a diverged merge keeps them byte for byte. Test: `older_store_keeps_project_files_read_only` (`crates/pernix-store/tests/sync.rs`). A new CLI against an older daemon prints `pernixd <version> does not know pernix project; upgrade pernixd`, exit 16.

## Limits

- Own-login data only. A colleague's project data in a shared repo is not shown.
- Two clones with no shared repo of the project see different data.
- An Orca project name outside the `ProjectKey` shape has no project data. Two Orca projects with one name share one key.
