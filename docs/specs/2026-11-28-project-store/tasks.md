---
status: approved
createdAt: 2026-11-28T18:18:27Z
updatedAt: 2026-11-28T22:32:04Z
approvedAt: 2026-11-28T18:21:31Z
completedAt: 2026-11-28T22:32:04Z
---

# Tasks: Project store and W4 follow-up routes (Rust)

**Spec ID:** 2026-11-28-project-store
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar: see the orca-spec-workflow tasks template. Checkboxes = plan notation, never ticked.
Order: 1 (probe, alone; C holds every other task until the foreman has its result) -> 2 (model, rules,
wire, single gen-ts point, web arms) -> 3 store || 5 read fields + DAG override tests (max 2 live
workers) -> 4 engine -> 6 api + CLI project verbs + parity -> 7 migrate.
Closeout, review and local CI evidence are the coordinator's, not tasks here.

Safety block S (binding, every task; each task below repeats it):
scratch HOME and scratch data dirs; env scrubbed with explicit lines `unset CLAUDE_CONFIG_DIR` and
`unset` for every ORCA_* name; fakes only, never the real orca, gh, claude, agy or opencode, never the
live Orca socket, human repos, ~/.pernix, ~/.gitconfig, gh auth or SSH keys, never push or tag; listeners
on loopback ephemeral ports; every gate command under a hard timeout and `caffeinate -i -s`;
`export PATH="$HOME/.cargo/bin:$PATH"`;
`export CARGO_TARGET_DIR="$HOME/orca/workspaces/pernix-marketplace/.cargo-target/project-store"`
(create if missing, not a symlink); `cargo clean -p <member>` for each member a gate builds before
the gate; after `cargo clean -p pernix-orca` run `cargo build -p pernix-orca --features fake --bin fake-orca`;
no writes outside the worktree and a mktemp scratch dir; no `#[ignore]`; commits without co-author lines;
stop and ask if free disk < 8 GiB or battery < 30 %; no new dependency;
when a task runs pnpm: read-only use of the cached pnpm 12.18.0 under ~/.cache/node/corepack (never write there; pnpm store and cache in the mktemp scratch dir; checksum pnpm.mjs before and after and report both), fallback corepack with COREPACK_HOME in the scratch dir; never npm or npx, never a package-lock.json; check-pm test stays green; never touch ~/Library/Caches; check a target is not a symlink before writing.
-->

- [ ] 1 R6.1 older-daemon probe on base store code (D14)
  - Files: crates/pernix-store/tests/sync.rs, crates/pernix-store/tests/fixtures/project/events.jsonl
  - Agent: any
  - Verify: standard
  - Purpose: prove an older `pernixd` (store code of main `ef2bf47`, unchanged) treats project files read-side only, before any format lands.
  - Read first: design.md D14, D2 (line format); requirements.md R6.
  - Steps:
    - Write fixture `crates/pernix-store/tests/fixtures/project/events.jsonl` in the exact D2 line format: one line each of op `charter` (plus one 64 KiB `text` line), `ruling`, `retire`, `context` (path and link), `remove`, and one with `origin`.
    - Add test `older_store_keeps_project_files_read_only` to `crates/pernix-store/tests/sync.rs`, reusing `unchanged_by_sync`, `tree_of`, `Scratch`, `with_origin`, `open` there. A third clone `c` commits the fixture as `alice/project/events.jsonl` with git plumbing and pushes. Cases:
      1. new to B;
      2. B synced an earlier shorter file, then it grows;
      3. B diverged (own item commit) -> merge commit has 3 parents and `tree_of(HEAD, "alice/project")` == theirs;
      4. `Repo::open` again on B with the file present -> no errors.
    - Asserts each case: `out.reports` empty; `Index::scan` errors empty; B's items load; `tree_of(HEAD,"alice/project")` == remote; `status --porcelain` empty; no `quarantine.jsonl`; `commit` makes no new commit; `push_job()` is `None`.
    - No change under `crates/*/src`.
  - Acceptance: R6.1 `older_store_keeps_project_files_read_only` passes on unchanged store code. `cargo test -p pernix-store --test sync` green.
  - Report: the worker_done body states PASS or FAIL per case. On FAIL, do not change store code: report and stop (R6.2, `SCHEMA` 2 then needs a design amendment).
  - Safety: S (scratch HOME, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, fakes only, no live orca/gh/claude/agy/opencode, loopback ephemeral ports, hard timeouts, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/project-store, ~/.cargo/bin on PATH, no writes outside worktree and mktemp scratch, no #[ignore], no co-author lines, stop if disk < 8 GiB).

- [ ] 2 Model, rules, wire types, single gen-ts, web text arms (D3, D4, D7, D8, D11, D12 wire, D15, D17, DQ1)
  - Deps: 1
  - Files: crates/pernix-model/src/id.rs, crates/pernix-model/src/project.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/src/command.rs, crates/pernix-model/src/dag.rs, crates/pernix-model/src/error.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-model/tests/fixtures/, crates/pernix-rules/src/project.rs, crates/pernix-rules/src/lib.rs, crates/pernix-rules/tests/project.rs, crates/pernix-engine/src/status.rs, crates/pernix-engine/src/core.rs, crates/pernix-api/src/routes.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/spec.rs, web/src/api/, web/src/text/rules.ts, web/src/text/rules.test.ts, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Agent: any
  - Verify: standard
  - Purpose: land every wire and model type once, the pure fold and checks, and the one `cargo xtask gen-ts` run.
  - Read first: design.md D2-D4, D7, D8, D11, D12 (wire part), D15, D17, DQ1 ruling; requirements.md R1-R3, R7.5, R12.
  - Steps:
    - **Model:**
      - `ProjectEventK ProjectEventId "pe"` in `id.rs`.
      - `project.rs` with `ProjectEvent`, `ProjectOp`, `ContextTarget`, `RulingSource` (D8).
      - Four `Action` members appended: `edit-charter`, `add-ruling`, `retire-ruling`, `edit-context`.
    - **Wire (`wire.rs`):**
      - `ProjectView`, `CharterView`, `RulingView`, `ContextView`, `ProjectEventView`, `ProjectCommand`, `ProjectWriteResult`.
      - `ProjectMigrateRequest`, `ProjectMigrateResult` and `ProjectQuery` (no ts).
      - Optional `DaemonInfo.host`, `OrcaView.socket`, `OrcaView.terminalsWithItems`, `AssignmentView.pushedAt`.
      - String unions and ids rendered inline as `string` (D8), so no extra TS files.
    - **DAG TS (D11):** remove `#[ts(skip)]` from `CommandKind::Dag`. `DagCommand` derives TS with `#[ts(skip)]` on `Materialize`, `Round`, `Verdict`.
    - **Struct literals:** fill new fields with `None` at every existing literal (`status.rs`, `core.rs` AssignmentView build, `routes.rs` DaemonInfo, `pernix-cli/src/out.rs` tests). Add `Action` arms wherever a Rust match needs them (e.g. `pernix-cli/src/spec.rs`). No behaviour change.
    - **Rules `project.rs` (pure):**
      - `fold` per D3 and D4: dedupe by id; current charter = max `(v, id)`; chain via `base`; conflicts = off-chain saves not named in `resolves`.
      - `check(fold, cmd, actor, channel)` per D7: roles via `creation_roles`, validation order role -> shape -> state.
    - **Generated types:** run `cargo xtask gen-ts` once. Exactly 8 new files: `DagCommand.ts`, `ProjectView.ts`, `CharterView.ts`, `RulingView.ts`, `ContextView.ts`, `ProjectCommand.ts`, `ProjectWriteResult.ts`, `ProjectEventView.ts`. More -> stop and escalate before committing.
    - **TS tests (`ts.rs`):** `refusal_unions_unchanged` gains the 4 Action members, `generated_types_additive` stays green, add `dag_command_override_only`.
    - **Web (DQ1 O1, the only hand-written web edit):**
      - 4 arms in `web/src/text/rules.ts` `actionText`: `"edit the charter"`, `"add a ruling"`, `"retire a ruling"`, `"change context"`.
      - One vitest case in `web/src/text/rules.test.ts`.
      - Measure entry gzip-9 bytes as `web/scripts/check-size.mjs` counts them (`pnpm --dir web run build`), before and after.
      - If the entry exceeds `ENTRY_BUDGET` 40960 (`web/scripts/check-size.mjs:7`), raise it and its pins (`web/scripts/check-size.test.mjs:654`, `:698`) by exactly the measured remainder.
  - Acceptance tests:
    - `crates/pernix-rules/tests/project.rs`: R1.4 `charter_human_only`; R1.5 `charter_over_64k_bad_request`; R2.1 `rulings_active_oldest_first_fields`; R2.3 `ruling_bad_quote_or_item_refused`; R2.6 `ruling_actor_table`; R3.1 `context_add_order_fields`; R3.3 `context_target_and_why_rules`; R3.6 `context_actor_table`; R4.4 proptest `fold_order_independent`; R5.4 `charter_order_version_then_id`; D4 `resolves_settles_conflict`.
    - R7.5 `dag_command_override_only`; R8.5 and R12.3 `generated_types_additive`, `no_drift` (`crates/pernix-model/tests/ts.rs`).
    - R12.1 `project_store_old_bodies_decode` (`crates/pernix-model/tests/wire_roundtrip.rs`), `protocol_is_4` unchanged.
    - `cargo test --workspace` green. `pnpm --dir web run typecheck`, `lint`, `test`, `build` green.
  - Report: the worker_done body gives the entry bytes before and after, and the cap (unchanged or new value).
  - Safety: S (scratch HOME, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, fakes only, no live orca/gh/claude/agy/opencode, loopback ephemeral ports, hard timeouts, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/project-store, ~/.cargo/bin on PATH, no writes outside worktree and mktemp scratch, no #[ignore], no co-author lines, stop if disk < 8 GiB). pnpm (binding): when a task runs pnpm: read-only use of the cached pnpm 12.18.0 under ~/.cache/node/corepack (never write there; pnpm store and cache in the mktemp scratch dir; checksum pnpm.mjs before and after and report both), fallback corepack with COREPACK_HOME in the scratch dir; never npm or npx, never a package-lock.json; check-pm test stays green; never touch ~/Library/Caches; check a target is not a symlink before writing. Generated types commit (standards): at most 8 new generated web/src/api/*.ts files in the commit; [comment-verbosity-ok] only when every counted comment line is a generator header; if a commit is refused, stop and ask, never work around.

- [ ] 3 Store project file: load, append, merge (D2, D16 store part)
  - Deps: 2
  - Files: crates/pernix-store/src/project.rs, crates/pernix-store/src/layout.rs, crates/pernix-store/src/lib.rs, crates/pernix-store/src/repo.rs, crates/pernix-store/src/error.rs, crates/pernix-store/tests/project.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: `<login>/project/events.jsonl` read and write through the store's journal. Merge needs no new code (`*.jsonl` union).
  - Read first: design.md D2, D4 (stale code), D16; requirements.md R5.
  - Steps:
    - `layout.rs`: `PROJECT_DIR`, `PROJECT_EVENTS`.
    - `project.rs`: line DTO with fixed field order, `deny_unknown_fields`, `by` in the `actors.jsonl` encoding. Re-serialising an event gives the same bytes.
    - `Repo::project_events(&self)`: every own-login file. Parse failure -> `Corrupt { path }`.
    - `Repo::append_project(&mut self, ev, now)`: `writable()`, own login dir, `journal(&[rel], now, None, …)`.
    - `StoreError::StaleCharter { current }`, code `stale-charter`.
    - The task 1 probe must stay green.
  - Acceptance (`crates/pernix-store/tests/project.rs`): R5.2 `project_file_round_trip_bytes`; R5.3 `two_clones_rulings_context_union`; R5.4 `two_clones_charter_no_quarantine`; R5.8 `paths_carry_no_project_key`. Also `older_store_keeps_project_files_read_only` and `cargo test -p pernix-store` green.
  - Safety: S (scratch HOME, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, fakes only, no live orca/gh/claude/agy/opencode, loopback ephemeral ports, hard timeouts, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/project-store, ~/.cargo/bin on PATH, no writes outside worktree and mktemp scratch, no #[ignore], no co-author lines, stop if disk < 8 GiB). Concurrency (runs beside task 5 on the one shared CARGO_TARGET_DIR): a test failing only under concurrent load is rerun alone once and named in the worker_done body; never a second target dir.

- [ ] 4 Engine projects: fold, fan-out, repair, idempotency, views, frame, migrate engine (D1, D4-D6, D10 engine, D13, D16)
  - Deps: 3, 5
  - Files: crates/pernix-engine/src/project.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/status.rs, crates/pernix-engine/tests/project.rs, crates/pernix-engine/tests/migrate.rs
  - Agent: any
  - Verify: standard
  - Purpose: `Core::project_view`, `project_history`, `project_command`, `project_migrate` and `project_repair`, with the D1 key and members.
  - Read first: design.md D1, D4, D5, D6, D10 (engine bullets), D13, D16; requirements.md R1-R5, R10.4, R10.6, R10.8.
  - Steps:
    - **D1 key:** extract `project_of(snap, orca_repo_id)` from `status.rs:73-78` (no status behaviour change). Read set = events with stored key K in every readable open repo, own logins only. Members = open writable repos with `project_of == K`.
    - **Memory:** `Projects` per slot. Load at open and after every `merge_fetched`. Refold touched keys.
    - **Write (D5 steps 1-6):** reply with `held`, `repos` and plain-words `summary`.
    - **Repair:** before and after writes and retries, after open, after every fetch merge. Presence checked by id, no duplicate.
    - **Idempotency:** D6.
    - **Stale save:** `StoreError::StaleCharter` with the message naming the current version.
    - **Errors:** `CoreError::NoEntry("ruling"|"context"|"project")` -> not-found; `Unavailable("project repo")` when there are no members.
    - **Frame:** `EventLog::project(key)` frame (D13) on every fold change.
    - **Unreadable slot:** D16 (log line, `unreadable` list, excluded from members).
    - **Migrate engine (D10):** members plus `req.repo`; charter Created / Existing / Changed; ruling Existing on a byte-equal quote, active or retired; `dryRun` writes nothing; deterministic `k` (D6).
  - Acceptance:
    - `crates/pernix-engine/tests/project.rs`:
      - charter: R1.1 `charter_empty_then_saved_view`; R1.2 `save_appends_version_previous_in_history`; R1.3 `stale_base_refused_nothing_written`, `two_clone_saves_conflict_surfaced`; R1.6, R2.7, R3.7 `retry_same_key_returns_first`;
      - rulings: R2.2 `ruling_quote_byte_for_byte_given_default`; R2.4 `retire_leaves_list_stays_in_history`; R2.5 `retire_unknown_or_retired_not_found`; R2.8 `ruling_add_leaves_item_history`;
      - context: R3.2 `context_add_event`; R3.4 `context_remove_stays_in_history`; R3.5 `context_remove_unknown_not_found`;
      - scope: R4.1 `unknown_key_not_found_stored_key_readable`; R4.2 `no_member_unavailable_multi_repo_writes`; R4.3 `history_newest_first_kinds_previous`; R4.4 `fold_own_logins_and_repos_dedup`;
      - storage: R5.1 `write_fans_out_own_login_only`; R5.5 `unreadable_project_file_isolated`; R5.6 `project_reads_from_memory`; R5.7 `partial_fan_out_held_count_then_repair` (`#[cfg(unix)]` chmod 0o500 seam), `retry_completes_without_duplicate`, `added_repo_gets_events_at_next_sync`; R5.8 `rename_splits_items_and_project_alike`.
    - `crates/pernix-engine/tests/migrate.rs`: R10.4 `project_rerun_existing_changed_not_overwritten`; R10.6 `project_migrate_history_migrated_kind`; R10.8 `rerun_does_not_readd_retired_ruling`.
    - `cargo test -p pernix-engine` green.
  - Safety: S (scratch HOME, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, fakes only, no live orca/gh/claude/agy/opencode, loopback ephemeral ports, hard timeouts, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/project-store, ~/.cargo/bin on PATH, no writes outside worktree and mktemp scratch, no #[ignore], no co-author lines, stop if disk < 8 GiB).

- [ ] 5 Read fields and DAG override from the UI listener (D11 tests, D12)
  - Deps: 2
  - Files: crates/pernix-orca/src/reader.rs, crates/pernix-engine/src/orca.rs, crates/pernix-engine/src/status.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/core.rs, crates/pernix-api/src/routes.rs, crates/pernix-daemon/src/main.rs, crates/pernix-daemon/tests/system.rs, crates/pernix-daemon/tests/commands.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: fill the optional fields task 2 added, and prove H's DAG override on the UI listener (no new route).
  - Read first: design.md D11, D12; requirements.md R7, R8.
  - Steps:
    - **Host:** `host_name(raw: &[u8]) -> Option<Box<str>>` in `pernix-daemon` (unix `libc::gethostname`, Windows env `COMPUTERNAME`), read once into `App.host`. `routes.rs` system handler sets `DaemonInfo.host`.
    - **Socket:** `Reader::endpoint_text()` -> `Published.endpoint` -> `OrcaView.socket`.
    - **Terminals with items:** in `status::build`, distinct `Core.open` handles with a `TermIndex.by_handle` hit; `None` when Orca is unavailable.
    - **Push time:** `AssignmentView.pushedAt` = the latest `Op::Push(sha)` with `sha == last_pushed` within the record's start and end, no allocation.
    - **DAG override:** daemon tests only (UI session, `POST /api/items/{id}/commands`, `CommandKind::Dag(Override)`).
  - Acceptance:
    - R8.1 `host_name_parse` (unit), `system_has_host` (`crates/pernix-daemon/tests/system.rs`); R8.2 `system_has_orca_socket` (same file).
    - R8.3 `terminals_with_items_counts_open_handles`; R8.4 `pushed_at_from_history` (`crates/pernix-engine/tests/core.rs`).
    - R7.1 `ui_override_grants_round`; R7.3 `ui_override_reason_required`; R7.4 `ui_override_refusals` (`crates/pernix-daemon/tests/commands.rs`).
    - R7.2: existing `crates/pernix-cli/tests/spec_event.rs` override tests green.
    - `cargo test -p pernix-orca -p pernix-engine -p pernix-daemon` green. Tripwire `crates/pernix-svc/tests/tripwire.rs` green.
  - Safety: S (scratch HOME, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, fakes only, no live orca/gh/claude/agy/opencode, loopback ephemeral ports, hard timeouts, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/project-store, ~/.cargo/bin on PATH, no writes outside worktree and mktemp scratch, no #[ignore], no co-author lines, stop if disk < 8 GiB; rebuild fake-orca after cleaning pernix-orca). Concurrency (runs beside task 3 on the one shared CARGO_TARGET_DIR): a test failing only under concurrent load is rerun alone once and named in the worker_done body; never a second target dir.

- [ ] 6 API project routes, CLI project verbs, parity (D1 wire key, D7, D8, D9, D13)
  - Deps: 4, 5
  - Files: crates/pernix-api/src/project.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/errors.rs, crates/pernix-daemon/tests/project.rs, crates/pernix-daemon/tests/support/, crates/pernix-daemon/tests/fixtures/, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/project.rs, crates/pernix-cli/src/lib.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/tests/project.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-cli/tests/system.rs, crates/pernix-cli/tests/commands.rs
  - Agent: any
  - Verify: standard
  - Purpose: four routes on `?project=<stored key>` and every `pernix project` verb, landed together so parity stays green.
  - Read first: design.md D1 ("Key on the wire", "Shape and encoding"), D4 (CLI conflict lines), D7, D8, D9, D13; requirements.md R2.9, R4, R11, R12.2.
  - Steps:
    - **Routes:** `GET /api/project`, `GET /api/project/history`, `POST /api/project/commands` (Both, `Idem`), `POST /api/project/migrate` (Cli, `human_only(Action::Create)`). All through `ProjectQuery`. `ROUTES.len()` 36 -> 40.
    - **Errors:** `stale-charter` -> 409 in `store_status`; `NoEntry` -> not-found id.
    - **Charter HTML:** via `renderer(cache)`.
    - **CLI:** forms and clap per D9, including the second `migrate` row (group `project`) mapped to the migrate route.
      - `--project` is the stored key, percent-encoded with the existing `pct`. Default key = `RepoRow.project` of the cwd repo.
      - `--base` is required on `charter edit`.
      - Writes print `summary`.
      - `project show` and `project charter` print one `conflict: version <v> (<rev>) saved by <who> at <when> is not in the current charter` line per conflict, then `resolve: pernix project charter edit --base <current rev> --resolves <rev>... --file <f>`.
      - Older daemon (`not-found` id `route`) -> `pernixd <version> does not know pernix project; upgrade pernixd`, exit 16.
    - **Parity:** `crates/pernix-cli/tests/parity.rs` updates the `ROUTES.len()` assertion and adds `project_forms_map_routes`.
  - Acceptance:
    - `crates/pernix-daemon/tests/project.rs`: R1.7 `charter_html_sanitized`; R4.1 `project_key_is_stored_name`; R4.5 `project_frame_on_change`, `project_frame_never_reaches_watch`.
    - `crates/pernix-cli/tests/project.rs`: R1.3 `cli_show_names_conflict_and_resolve_command`; R2.9 and R11.6 `rulings_json_active_default_all_flag`, `rulings_read_by_every_cli_actor`; R11.2 `project_refusal_exit_codes`; R12.2 `older_daemon_project_verb_line`.
    - `crates/pernix-cli/tests/parity.rs`: R11.1 `project_forms_map_routes`; R11.3 `every_cli_route_has_a_form`, `clap_leaves_match_forms`.
    - R11.4 `system_json_new_fields` (`crates/pernix-cli/tests/system.rs`), `item_show_json_pushed_at` (`crates/pernix-cli/tests/commands.rs`).
    - R11.5: `node --test tests/unit/pernix-skill.test.mjs tests/unit/pernix-manuals.test.mjs` green with no edit under `src/pernix` or `pernix/`.
    - `cargo test --workspace` green. Tripwire green.
  - Safety: S (scratch HOME, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, fakes only, no live orca/gh/claude/agy/opencode, loopback ephemeral ports, hard timeouts, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/project-store, ~/.cargo/bin on PATH, no writes outside worktree and mktemp scratch, no #[ignore], no co-author lines, stop if disk < 8 GiB; rebuild fake-orca after cleaning pernix-orca).

- [ ] 7 Migrate plan.md charter and standing rulings (D10 CLI)
  - Deps: 6
  - Files: crates/pernix-cli/src/migrate/plan.rs, crates/pernix-cli/src/migrate/mod.rs, crates/pernix-cli/src/migrate/report.rs, crates/pernix-cli/tests/migrate.rs, crates/pernix-cli/tests/migrate_parse.rs, crates/pernix-cli/tests/fixtures/
  - Agent: any
  - Verify: standard
  - Purpose: `pernix migrate --foreman` sends the charter and each ruling to `POST /api/project/migrate?project=<key>`.
  - Read first: design.md D10; requirements.md R10; migrate closeout DV5, DI7, DR8.
  - Steps:
    - `plan.rs`:
      - Heading `Pernix charter…` -> `Plan.charter`, body verbatim, HTML comments kept.
      - Heading `Standing human rulings…` -> each top-level `- ` bullet plus its indented continuation lines -> one ruling. `given` = heading `(YYYY-MM-DD)` at `T00:00:00Z` via the local strict parser; other lines -> `line not migrated` skips.
      - Neither section is reported skipped any more.
    - `mod.rs`: after items, the charter, then the rulings in file order. `project` and `repo` from `target_repo`.
    - `report.rs`: per-part lines and the counts-line additions (D10). Exit 40 on failure after any write.
  - Acceptance:
    - `crates/pernix-cli/tests/migrate_parse.rs`: R10.1 `plan_charter_section_verbatim`; R10.2 `plan_rulings_bullets_given_date_skips`.
    - `crates/pernix-cli/tests/migrate.rs`: R10.3 `project_dry_run_writes_nothing`; R10.5 `project_migrate_human_only`; R10.7 `project_migrate_target_project_and_skips_kept`.
    - Existing migrate tests green. `cargo test -p pernix-cli` green.
  - Safety: S (scratch HOME, env scrubbed of CLAUDE_CONFIG_DIR and ORCA_*, fakes only, no live orca/gh/claude/agy/opencode, loopback ephemeral ports, hard timeouts, shared CARGO_TARGET_DIR $HOME/orca/workspaces/pernix-marketplace/.cargo-target/project-store, ~/.cargo/bin on PATH, no writes outside worktree and mktemp scratch, no #[ignore], no co-author lines, stop if disk < 8 GiB; fixtures are scratch copies, never real foreman data).
