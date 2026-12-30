# Project store

Per Orca project: a versioned charter, standing rulings and context pointers, with project history. Stored as append-only event lines on each repo's `pernix` branch, written to every open repo of the project, folded on read. Also the W4 follow-up read fields (`DaemonInfo.host`, `OrcaView.socket`, `OrcaView.terminalsWithItems`, `AssignmentView.pushedAt`) and the DAG override command exported to TS.

Spec: [2026-11-28-project-store](../specs/2026-11-28-project-store/requirements.md), shipped state in its [closeout](../specs/2026-11-28-project-store/closeout.md). Store it writes through: [store](store.md). Migrate import: [migrate](migrate.md).

## Components

| Component | Where | Role |
|---|---|---|
| Model | `crates/pernix-model/src/project.rs`, `wire.rs` | `ProjectEvent { id, k, at, by, project, op, origin }`, `ProjectOp` (`Charter`, `Ruling`, `Retire`, `Context`, `Remove`, `Expert` ([experts](experts.md))), id kind `pe`. `ContextTarget` is `Path`, `Link` or `Note { text, machine, replaces }` (it_3402bde059); a note's `why` is its title. `NOTES_MAX` = 30 active notes per project. `ContextView.kind` (`path`, `link`, `note`) names which of `path`, `link` and `text` is set. Views `ProjectView`, `CharterView`, `RulingView`, `ContextView`, `ProjectEventView`, command `ProjectCommand`, reply `ProjectWriteResult`. CLI-only `ProjectQuery`, `ProjectMigrateRequest`, `ProjectMigrateResult`. |
| Rules | `crates/pernix-rules/src/project.rs` | Pure. `fold` (dedupe by id, charter current = max `(v, id)`, conflicts off the `base` chain minus `resolves`; a note's `replaces` removes the note it names, never a path or link) and `check` (role, then shape, then state; `add-note` past `NOTES_MAX` without `replaces` is refused `bad-request`, field `replaces`). |
| Store | `crates/pernix-store/src/project.rs`, `repo.rs` | `<login>/project/events.jsonl`, one compact JSON line per event, `deny_unknown_fields`. `Expert` events go to `<login>/project/experts.jsonl` instead, with the place mark in `origin` ([experts](experts.md#place-and-text)), and own model names of the repo to `<login>/project/models.jsonl` ([store](store.md#own-model-names)). `Repo::project_events`, `Repo::append_project` (journal append), `Repo::is_writable`. Merge needs no new code: `*.jsonl` outside `items/` merges by line union. |
| Engine | `crates/pernix-engine/src/project.rs` | `SlotProject` per repo slot in memory. `project_of` maps an Orca repo to its stored key. `project_command` (fan-out, partial failure count), `project_migrate`, `project_view`, `project_history`, repair. |
| Events | `crates/pernix-engine/src/events.rs` | `EventLog::project`: `event: project` frame `{"project":"<key>"}` to UI streams. No `Meta`, so `pernix watch` never sees it. |
| API | `crates/pernix-api/src/project.rs` | `GET /api/project`, `GET /api/project/history`, `POST /api/project/commands` (both listeners), `POST /api/experts/save` and `GET /api/experts/all` (both listeners, [experts](experts.md#save)), `POST /api/project/migrate` (CLI listener, human only). |
| CLI | `crates/pernix-cli/src/project.rs`, `forms.rs` | `pernix project show`, `charter [edit]`, `rulings [--all]`, `ruling add|retire`, `context [add|note|rm|show]` (`context --full` adds note texts; the list is one line per entry), `history`, `pause` and `resume` ([watch doorbell](watch-doorbell.md#pause-events); these two need `--project`, repeatable), and `pernix expert add|edit|draft|rm|show|list` ([experts](experts.md)). The others take `--project <key>` (default: the project of the repo at the current directory) and `--json`. |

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
  E->>E: rules::project::authorize (refused: nothing written)
  E->>E: repair, fold, key seen? -> first result
  E->>E: rules::project::check
  E->>A: append_project(ev)
  E->>B: append_project(ev)
  E-->>C: {id, held, repos, summary}
```

- **Members** of a key: open repos that Orca maps to the key, writable (`Repo::is_writable`), with readable project data. None -> `Pending("repo <id>: first fetch pending")` when a repo Orca maps to the key is still opening, whatever closed repos come before it; else the first closed repo's refusal (`Closed`, with the reason and next step) when one is closed, not writable or has unreadable project data, a folder that is not git last (it_dd45ee26dc); else `Unavailable("project repo")`.
- **Read set**: every event carrying the key in every readable open repo, own logins only. Folded per request from memory.
- **Partial failure**: success when at least one member holds the event. `summary` says how many in plain words.
- **Repair** appends each missing event unchanged to each member, checked by id, in one journal append per member. Expert lines are checked by project, id, `k` and `at`, and no line with text of a local or off expert goes to another repo ([experts](experts.md#repair-and-hold)). Triggers: before and after every write, after open, after every fetch merge, and on an Orca repo-to-project map change.
- **History**: `GET /api/project/history?project=<key>[&before=<event id>][&limit=<n>]` pages newest first, `limit` default 50, max 200. `pernix project history` reads every page.
- **Charter**: a save names its `base` rev. A stale base is refused `stale-charter` (409, CLI exit 11). Two clones saving from one base both survive the union. The higher `(v, id)` is current, the other is listed in `ProjectView.conflicts` until H saves with `resolves`.

## Actors

| Command | Allowed |
|---|---|
| read | every authenticated actor, both listeners |
| `save-charter`, `retire-ruling` | H |
| `add-ruling`, `add-context`, `remove-context`, `add-note`, `add-expert`, `edit-expert`, `rm-expert` | H, FM |
| expert save (`POST /api/experts/save`, every kind of change) | H, FM |
| project migrate | H, CLI listener |

## Compatibility

Store `SCHEMA` stays 1. `PROTOCOL` is 16 ([watch-doorbell](watch-doorbell.md#protocol)). An older daemon (store code of `ef2bf47`) treats project files read-side only: no rewrite, quarantine, commit or push because of them, and a diverged merge keeps them byte for byte. Test: `older_store_keeps_project_files_read_only` (`crates/pernix-store/tests/sync.rs`). A CLI and daemon of different versions refuse at `/healthz` before any project route: the CLI prints `protocol mismatch: pernix <cli>, pernixd <daemon>` and exits 4.

Notes (it_3402bde059) add the `context` keys `text`, `machine` and `replaces` with `SCHEMA` still 1, shipped in two releases instead of a bump: a bump changes nothing for repos already at `schema = 1` unless the marker is rewritten, and a rewritten marker makes a pernixd from before notes refuse every write in that repo. v0.0.19 is the release that carries the reader. From the release after it, `POST /api/project/commands` accepts `add-note`; a pernixd older than v0.0.19 fails its project file on the first note line, as below. Start the writes only after v0.0.19 or later is installed on every machine. Mixed CLI and daemon: an older `pernix` prints a note as a `link` with no target, and a newer `pernix` reading an older daemon infers a missing `kind` (`path` when `path` is set, else `link`); `PROTOCOL` stays, so `/healthz` does not catch the first. Ship both in one install.

Experts add the `expert` op in their own file, `experts.jsonl`. pernixd v0.0.31 reads that file and the `origin` key of its lines, so no bump is needed ([experts](experts.md#compatibility)). Own model names follow the same rule in `models.jsonl`, with the names of wide models written as a `px-` token in every other file. Any other change to the `events.jsonl` line format, a new `op` or a new key, needs a store `SCHEMA` bump. Readers parse lines with `deny_unknown_fields`, and one bad line fails the whole file (D16), so a `SCHEMA` 1 reader would drop that repo's project data without a warning.

## Limits

- Own-login data only. A colleague's project data in a shared repo is not shown.
- Two clones with no shared repo of the project see different data.
- An Orca project name outside the `ProjectKey` shape has no project data. Two Orca projects with one name share one key.
