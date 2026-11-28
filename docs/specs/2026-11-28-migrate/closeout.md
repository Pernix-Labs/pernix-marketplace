Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-28-migrate

Spec branch head at closeout: `d8d6a67` (tasks 1-5 and their reworks, on main `465dbd5`), then review rounds 1 and 2 (`e5ac817`, `4fe0cc0` and the review r2 fix commit on top of `4fe0cc0`). Sources: tasks.md, design "Planned requirement-to-test table", [journal.md](./journal.md), `git log 465dbd5..d8d6a67`, the worker_done and verifier bodies of tasks 1-5, and the coordinator's closeout notes.

Architecture: [docs/architecture/migrate.md](../../architecture/migrate.md).

## 1. Requirement to test

Every test name below was confirmed with `grep -nE 'fn <test>\b' <file>` (Rust) or `grep -nF 'test("<title>"' <file>` (web): the 109 Rust names and 2 web titles of the rows before review round 2 at `4fe0cc0`, and the 7 review r2 names at the review r2 fix commit, 116 Rust names and 2 web titles in all, all found. A row without a test gives the reason.

| Req | Test | File |
|---|---|---|
| R1.1 | `reads_specs_and_foreman`, `specs_only_without_foreman` | `crates/pernix-cli/tests/migrate.rs` |
| R1.2 | `missing_source_exits_5` | `crates/pernix-cli/tests/migrate.rs` |
| R1.3 | `dry_run_writes_nothing` | `crates/pernix-cli/tests/migrate.rs` |
| R1.3 | `dry_run_writes_nothing` (daemon side) | `crates/pernix-engine/tests/migrate.rs` |
| R1.4 | `bad_args_exit_2` | `crates/pernix-cli/tests/migrate.rs` |
| R1.5 | `skips_and_warnings_exit_0` | `crates/pernix-cli/tests/migrate.rs` |
| R1.6 | `help_lists_flags` | `crates/pernix-cli/tests/migrate.rs` |
| R2.1 | `sources_untouched` (real, dry, failed, interrupted) | `crates/pernix-cli/tests/migrate.rs` |
| R2.2 | `source_in_pernix_dir_refused` | `crates/pernix-cli/tests/migrate.rs` |
| R2.3 | `scratch_copies_only` | `crates/pernix-cli/tests/migrate.rs` |
| R3.1 | `ids_deterministic_and_repo_scoped` | `crates/pernix-engine/tests/migrate.rs` |
| R3.2 | `rerun_changes_nothing` | `crates/pernix-cli/tests/migrate.rs` |
| R3.3 | `existing_never_modified` | `crates/pernix-cli/tests/migrate.rs` |
| R3.3 | `existing_never_modified`, `any_attached_file_change_reports_changed`, `native_holder_reports_changed` | `crates/pernix-engine/tests/migrate.rs` |
| R3.4 | `interrupted_run_completes` | `crates/pernix-cli/tests/migrate.rs` |
| R3.4 | `write_failure_leaves_no_item`, `many_files_quote_bounded_and_reloads` | `crates/pernix-engine/tests/migrate.rs` |
| R3.5 | `terminal_items_sealed_match` (see DT3) | `crates/pernix-cli/tests/migrate.rs` |
| R3.5 | `terminal_items_sealed_match` | `crates/pernix-engine/tests/migrate.rs` |
| R4.1 | `spec_dir_named_dirs_only`, `spec_dir_long_heading_cut_to_title_limit` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R4.2 | `spec_dir_docs_attached_with_gates`, `spec_dir_frontmatter_warnings_carry_line` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R4.3 | `migrated_approval_record` | `crates/pernix-engine/tests/migrate.rs` |
| R4.4 | `spec_dir_status_from_completed_at_and_docs` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R4.5 | `spec_dir_journal_attached_verbatim` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R4.6 | `spec_dir_tasks_parsed_and_warned` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R4.7 | `spec_dir_other_files_attached` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R4.8 | `spec_dir_auto_approve_all_docs` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R4.9 | `spec_dir_oversize_file_skipped` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R5.1 | `queue_entry_type_from_vehicle` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R5.2 | `queue_states_map_to_status`, `queue_dispatched_folded_into_spec_dir_stays_active` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R5.3 | `queue_unknown_state_skipped` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R5.4 | `queue_description_verbatim`, `queue_entry_stray_lines_reported`, `queue_long_description_truncated` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R5.5 | `queue_added_sets_created` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R6.1 | `candidates_one_off_drafts`, `candidates_long_sentence_cut_to_title_limit` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R6.2 | `human_owned_planned_for_human` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R6.3 | `other_sections_reported` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R7.1 | `registry_rows_read_and_noise_reported` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R7.2 | `registry_join_order` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R7.3 | `registry_only_status_from_last_row` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R7.4 | `registry_status_never_overrides_spec_or_queue` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R7.5 | `registry_rows_appended_verbatim` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R8.1 | `two_repos_no_duplicates` | `crates/pernix-cli/tests/migrate.rs` |
| R8.2 | `routing_other_repo_skipped` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R8.3 | `routing_unscoped_needs_foreman_inside_repo` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R8.4 | `routing_matches_main_checkout_basename` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R9.1 | `history_times_created_at_earliest_source_time` | `crates/pernix-engine/tests/migrate.rs` |
| R9.2 | `history_times_terminal_status_event` | `crates/pernix-engine/tests/migrate.rs` |
| R9.3 | `history_times_approval_at` | `crates/pernix-engine/tests/migrate.rs` |
| R9.4 | `history_times_marker_and_order` | `crates/pernix-engine/tests/migrate.rs` |
| R9.5 | `history_times_status_since_last_status_event` | `crates/pernix-engine/tests/migrate.rs` |
| R9.6 | `history_marks_migrated` | `crates/pernix-cli/tests/migrate.rs` |
| R10.1 | `report_text` | `crates/pernix-cli/tests/migrate.rs` |
| R10.1 | `report_text_line_shapes`, `report_paths_relative_never_absolute` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R10.2 | `report_json` | `crates/pernix-cli/tests/migrate.rs` |
| R10.3 | `partial_failure_exit_40` | `crates/pernix-cli/tests/migrate.rs` |
| R10.3 | `migrate_codes` (exit 40 fixed in `exit.rs`) | `crates/pernix-cli/src/exit.rs` |
| R11.1 | `cli_never_writes_pernix_dir` | `crates/pernix-cli/tests/migrate.rs` |
| R11.2 | `every_cli_route_has_a_form`, `clap_leaves_match_forms` | `crates/pernix-cli/tests/parity.rs` |
| R11.3 | `repo_not_open_refused`, `daemon_down_exit_3` | `crates/pernix-cli/tests/migrate.rs` |
| R11.3 | `unknown_or_closed_repo_refused` (NoRepo only, see K2) | `crates/pernix-engine/tests/migrate.rs` |
| R11.4 | `board_shows_items_without_restart` (board entries, `commitsWaiting` > 0) | `crates/pernix-cli/tests/migrate.rs` |
| R11.5 | `dry_run_reports_existing_and_changed` | `crates/pernix-cli/tests/migrate.rs` |
| R12.1 | no test function: the harness `migrate_world_with` (scratch HOME and data dir, `env_clear`, fakes-only `PATH`, in-process daemon) is used by every test in `crates/pernix-cli/tests/migrate.rs`; the R12.2 tests fail if it leaks a real tool | `crates/pernix-cli/tests/common/mod.rs` |
| R12.2 | `orca_on_path_never_run` | `crates/pernix-cli/tests/migrate.rs` |
| R12.2 | `orca_source_needs_fake_feature`, `test_env_resolves_no_orca` | `crates/pernix-cli/tests/orca_tripwire.rs` |
| R12.2 | `binary_refuses_real_managers` | `crates/pernix-cli/tests/svc_tripwire.rs` |
| R12.2 | `not_live`, `select_refuses_without_fake`, `executor_is_only_spawner`, `workflows_never_build_live_tests` | `crates/pernix-svc/tests/tripwire.rs` |
| R12.3 | `fixtures_synthetic_and_complete` | `crates/pernix-cli/tests/migrate_parse.rs` |
| R12.4 | `scratch_copies_only` (`assert_scratch` in `crates/pernix-cli/tests/common/mod.rs` guards every copy) | `crates/pernix-cli/tests/migrate.rs` |
| R13.1, R13.2 | no test: this file is the deliverable, checked by the foreman | `docs/specs/2026-11-28-migrate/closeout.md` |
| D1 | `migrated_approval_record`, `via_migrated_refused_from_clients`, `system_approver_refused_from_clients` | `crates/pernix-engine/tests/migrate.rs` |
| D1 | `migrate_wire_round_trip` (`Approver::System`, `Via::Migrated`) | `crates/pernix-model/tests/wire_roundtrip.rs` |
| D1 | `via_follows_the_claim` (CLI `--via migrated` usage error) | `crates/pernix-cli/src/build.rs` |
| D1 web | `test("recordText: migrated approval names no approver"` | `web/src/docs/model.test.ts` |
| D1 web | `test("migrated approval names no approver"` | `web/src/text/history.test.ts` |
| D2 collision | `id_collision_against_held`, `absorbed_key_held_warns` | `crates/pernix-engine/tests/migrate.rs` |
| D2 collision | `id_collision_reported` (seam changed, DT1) | `crates/pernix-cli/tests/migrate.rs` |
| NFR | `determinism_same_input_same_records` | `crates/pernix-cli/tests/migrate_parse.rs` |
| NFR perf | `dry_run_30_specs_150_rows` | `crates/pernix-cli/tests/migrate.rs` |
| Task 3 guard | `over_long_title_refused`, `over_long_description_refused`, `bad_file_names_refused`, `agent_assignee_refused` | `crates/pernix-engine/tests/migrate.rs` |
| Task 5 parser | `utc_seconds_matches_the_store_parser` | `crates/pernix-cli/src/migrate/specs.rs` |
| R2.1 (review r1 #2) | `symlink_outside_sources_skipped` | `crates/pernix-cli/tests/migrate.rs` |
| R3.2 (review r1 #3) | `bracket_key_reruns_existing` | `crates/pernix-engine/tests/migrate.rs` |
| R3.2 (review r1 #4) | `keyless_registry_row_stable_on_insert` | `crates/pernix-cli/tests/migrate.rs` |
| R3.3 (review r1 #6, #7) | `moved_entry_reports_existing` | `crates/pernix-engine/tests/migrate.rs` |
| R11.5 (review r1 #8) | `dry_run_refuses_like_real_run` | `crates/pernix-engine/tests/migrate.rs` |
| R5.2 (review r1 #9, K1) | `done_spec_dir_with_dispatched_queue_not_active` | `crates/pernix-cli/tests/migrate_parse.rs` |
| D3 (review r1 F1, DR8) | `migrate_route_human_only` (agent and foreman 403 `human-only`, human `created`, status 400 dry and real), `claimed_terminal_refused` (exit 10, no item) | `crates/pernix-cli/tests/migrate.rs` |
| D3 (review r1 F1, DR8) | `status_outside_allowlist_refused` | `crates/pernix-engine/tests/migrate.rs` |
| Compat (review r1 F5) | `unknown_approval_from_remote_is_read_only` | `crates/pernix-store/tests/sync.rs` |
| R3.2, R3.4 (review r2 #1, DR9) | `remote_learned_later_reports_existing` | `crates/pernix-engine/tests/migrate.rs` |
| D3 (review r2 #2) | `terminal_created_status_refused`, `docs_on_one_off_refused`, `duplicate_attachment_name_refused`, `outcome_without_terminal_move_refused` | `crates/pernix-engine/tests/migrate.rs` |
| R3.3 (review r2 #3, DR10) | `unreadable_held_reports_changed` | `crates/pernix-engine/tests/migrate.rs` |
| R1.5 (review r2 #4, DR11) | `unreadable_entries_skipped` | `crates/pernix-cli/tests/migrate.rs` |

## 2. Deviations from requirement text

### Requirements deviations (accepted at the requirements gate)

- **DV1.** Journal lines are not history events. `journal.md` is attached verbatim. Status and approval times come from frontmatter.
- **DV2.** A spec dir that is not complete becomes Planned, not "keeps its phase", since no source names an assignee.
- **DV3.** DISPATCHED becomes Planned with task, dispatch and worktree in the description and an `active` report line. No assignment record.
- **DV4.** Registry rows covered by a spec dir are merged into that one item, not linked.
- **DV5.** plan.md header, charter, standing rulings and NEXT lines are skipped and reported. No project page exists.
- **DV6.** `ruling:` and `thread:` lines and Candidates stay verbatim in the description. No ruling op, label or thread source.
- **DV7.** `--foreman <dir>` replaces ST §11 `--from-marketplace <path>`.
- **DV8.** `pernix-engine` and `pernix-api` are touched in addition to `pernix-cli` and `pernix-store` (Q1 O1).

### Design deviations (accepted at the design gate)

- **DD1 (R5.1).** A Queue entry joined to a spec dir through registry rows is folded into the spec dir's item. The folded item keeps `active` when any folded entry is DISPATCHED (task 4 rework 1).
- **DD2 (R4.7).** Files that are not UTF-8 are skipped and reported.
- **DD3 (R9.4).** Ops without a text field carry the marker only. The Created quote carries path, line, hash and the run-time events.
- **DD4 (NFR).** `PROTOCOL` stays 3 (requirement text says 2).
- **DD5 (R10.3).** Exit 40 only after an item was created. A refused first request keeps its daemon code 10-18.

### DQ1 web grant (record-only amendment of NG7)

NG7 allowed `Via::Migrated` and one compile-only web arm. The foreman's DQ1 ruling (msg_4cdd695f37e4) extended it to `Approver::System` plus `Via::Migrated`, the `viaText` and `approverText` arms, the `switch (a.via)` record line, the `by === "system"` history text, the regenerated `web/src/api/{Via,Approver}.ts`, and the size gate cap raises. The design ruling added one web test each. requirements.md is unchanged. Section 3 lists what shipped.

### Implementation deviations from design

- **DI1 (D7, task 3 rework 1).** The Created quote does not list every run-time event. File events are summarized as `N files attached`, the source is clipped to 1024 B, the origin to 2048 B and doc names to 255 B, so every quote stays under the 8192 B `check_quote` cap and the item reloads. The recorded-key compare (D2) uses the same clip.
- **DI2 (D3, task 3 rework 2).** `Core::migrate_at` runs `migrate::check` before the held-id lookup and the dry-run return. It refuses with `BadRequest` a title failing `check_title`, a description failing `check_body`, a doc or file name failing `check_file_name`, and an `Agent(_)` assignee. Dry and real runs refuse the same records. A held id whose changed source now has an invalid title gets `BadRequest`, not `changed`.
- **DI3 (D5, task 4).** Titles are cut to 120 chars and never empty (slug, plan id or source key fallback) for every source, including `# Requirements:` headings and registry worktree titles, which D5 leaves uncut.
- **DI4 (task 4).** Descriptions over 64 KiB are truncated with a marker and a warn line. Files whose names fail `check_file_name` are skipped and reported.
- **DI5 (D5, task 4).** A registry row with an unknown status is skipped wholly, also when it would have joined a spec dir or Queue entry.
- **DI6 (task 4).** A repeated source key (same normalized bullet) is reported `duplicate source key` and sent once.
- **DI7 (Code Reuse, task 5 rework 1).** The CLI parses frontmatter times with a local strict `YYYY-MM-DDTHH:MM:SSZ` parser in `crates/pernix-cli/src/migrate/specs.rs`, not `pernix_store::parse_utc_seconds`, because `pernix-store` must stay a dev-dependency of `pernix-cli` (`crates/pernix-cli/tests/deps.rs`). `utc_seconds_matches_the_store_parser` compares both. Task 4 had moved `pernix-store` to `[dependencies]` under a coordinator ruling that was wrong. Task 5 rework 1 reversed it. `crates/pernix-cli/Cargo.toml` and `Cargo.lock` equal main.
- **DI8 (Data Models, task 3).** `migrate::build` also takes the D2 repo key and the staged results, because the engine has no SHA-256 without a new dependency.
- **DI9 (task 3).** `ROUTES` count is also bumped in the own test of `crates/pernix-api/src/routes.rs`.

### Review round 1 fixes that differ from design text

- **DR1 (D2, r1 #6, #7).** Source hash = `Fnv` over the tag `pernix-migrate-src/1\0` and a fixed field list, each field length-prefixed: source, also, type, created and final status, humanGo, assignee, outcome, created, ended, per doc slot (gate and times, name, text, or `-` when absent), file count, per file name and text. Enums and times hash by their serde value. `origin` is not hashed, so a moved source line reports `existing`. It replaces `Fnv(serde_json::to_vec(&MigrateItem))`.
- **DR2 (D2, r1 #3).** Held-key match is the quote prefix `migrated: [<clipped request key>] `. The collision warning's held key is the quote head up to its last `] ` before ` (source `, not the first `] `, so a key holding `] ` is kept whole.
- **DR3 (D2, r1 #4).** A registry row with empty task and worktree is keyed `task:row-<16 hex Fnv of the normalized row>`, not by its line.
- **DR4 (D3, r1 #8).** Dry run measures each file (size limit, hash, lines, no write), builds the item and runs `Repo::check_create` (`writable`, `check_md`), so it refuses what a real run refuses.
- **DR5 (D3, r1 #10).** `Core::migrate` calls the private `migrate_with`. `Core::migrate_at` is a `seams` wrapper only.
- **DR6 (D8, r1 #2).** A `docs/specs` entry or spec dir file whose canonical path is outside canonical `docs/specs` is skipped as `symlink outside docs/specs`. A `plan.md` or `registry.md` resolving outside the canonical foreman dir is skipped as `symlink outside the foreman dir` and that source is treated as absent.
- **DR7 (DD1, r1 #9).** A folded item is `active` only when its spec dir status is not terminal.
- **DR8 (D3, r1 F1, foreman ruling O1).** D3 said "no actor check". The handler now calls `who.human_only(Action::Create)` before parsing the body (no migrate action exists, `Create` is the closest). An agent or foreman claim gets `rule` 403 `human-only`, CLI exit 10, nothing written. `migrate::check` also refuses with `BadRequest("status")` any record whose status or created status is outside Draft, Planned, Done and Abandoned, in dry and real runs. Reason: a migrated record can carry `humanGo`, approved gates and a seal, so the caller must be the one actor allowed to grant all three.

### Review round 2 fixes that differ from design text

- **DR9 (D2, r2 #1).** New ids keep the D2 derivation (slot `remote` when present, else `orca_id`). Every held-id lookup (existing, changed and collision check, `also` absorbed keys) and every `superseded` target resolution checks both the remote-derived id (when `remote` is set) and the `orca_id`-derived id, and takes the one that is held, the remote-derived one when both or neither are. A record held under either id is never created again, so a slot that learns its remote from Orca after a first run reruns `existing`. `migrate::build` takes the resolved `superseded` id instead of the repo key (amends DI8).
- **DR10 (D3, r2 #3).** A held id that fails to load (`Corrupt` or I/O) answers `changed` with warning `held item unreadable` and writes nothing, so the run goes on.
- **DR11 (D8, r2 #4).** A dangling symlink or unreadable entry under `docs/specs`, or a present but unresolvable `plan.md` or `registry.md`, is skipped as `unreadable`. Exit 5 stays for the paths given on the command line and for a missing foreman file.
- **r2 #2.** `migrate::check` also refuses a created status other than Draft or Planned (`status`, design Data Models), docs on a record whose type is not Spec (`docs`), a name used twice across docs and files (`file name`), and an outcome without a terminal status that differs from the created status (`outcome`).

### Tests renamed, moved or seam-changed vs design

- **DT1 `id_collision_reported`.** Design seam `PERNIX_TEST_MIGRATE_SAME_ID=1` (fake build env var) became the per-`Core` engine seam `Core::seam_migrate_same_id` (`seams` feature, `crates/pernix-engine/src/core.rs`), because the daemon runs in the test process and an env seam would race across test threads.
- **DT2 `write_failure_leaves_no_item`.** Uses a read-only items dir instead of store `CrashAt`, because store `CrashPoint` aborts the process.
- **DT3 `terminal_items_sealed_match` (CLI).** `GET /api/items/{id}/seal` has no `match` value. The test asserts `pernix item seal` exit 11 with the `not-tampered` answer, which the store returns only when the seal check is `Match`, plus the seal file on disk. `item show` reports seal `unchecked`, so that check asserts `!= mismatch`.
- **DT4 `sources_untouched`.** The interrupted case kills the run while a stub listener holds its third migrate request unanswered, instead of a timed kill.
- **DT5 `interrupted_run_completes`.** Uses the `fake` build `PERNIX_TEST_MIGRATE_FAIL_AT=<n>` stop as designed. The kill case lives in `sources_untouched`.
- **DT6 R4.1-R4.9, R5, R6, R7.** Design named `spec_dir_*`, `queue_*`, `candidates_*`, `human_owned_*`, `registry_*`, `routing_*` by pattern. Shipped names are in section 1. Added beyond the plan: `spec_dir_long_heading_cut_to_title_limit`, `spec_dir_frontmatter_warnings_carry_line`, `candidates_long_sentence_cut_to_title_limit`, `queue_long_description_truncated`, `queue_dispatched_folded_into_spec_dir_stays_active`, `queue_entry_stray_lines_reported`, `determinism_same_input_same_records`, `report_text_line_shapes`, `report_paths_relative_never_absolute`.
- **DT7 R11.2.** `crates/pernix-cli/tests/parity.rs` changed only its `ROUTES.len()` assertion (33 to 34). `clap_leaves_match_forms` was red from task 3 until task 5 added `Cmd::Migrate` (coordinator ruling O1).
- **DT8 D1.** The wire roundtrip is the new `migrate_wire_round_trip`. The CLI `--via migrated` refusal is asserted in the existing `via_follows_the_claim` (`crates/pernix-cli/src/build.rs`), since the existing arms already refuse it. Enumerating tests in `crates/pernix-rules/tests/docs.rs`, `crates/pernix-rules/tests/props.rs` and `crates/pernix-store/tests/roundtrip.rs` now include the new members.
- **DT9 R12.1.** Design pointed at the harness. No test function exists for it (section 1).
- **DT10 fixtures.** `2026-01-10-empty` is created by the tests after the scratch copy, since git keeps no empty dirs. Added fixtures beyond the design list: `2026-01-21-live` and a P8 DISPATCHED Queue entry with a registry row (task 4 rework 1).

### Known limits left open

- **K1.** Fixed in review round 1 (DR7): a completed spec dir folded with a DISPATCHED Queue entry is not `active`. Test `done_spec_dir_with_dispatched_queue_not_active`.
- **K2.** No test for `Unavailable("repo")`. `unknown_or_closed_repo_refused` covers `NoRepo` only.
- **K3.** `pernix item show` reports seal `unchecked` for a migrated terminal item. Seal match evidence is the seal endpoint's `not-tampered` answer (DT3).

## 3. Web

Edited under the DQ1 grant (task 2, `1d9b495`):

| File | Edit |
|---|---|
| `web/src/text/review.ts` | `viaText` `case "migrated"`, `approverText` `case "system"` |
| `web/src/docs/model.ts` | `switch (a.via)` `case "migrated"`: `Migrated · approver not recorded · <time>` |
| `web/src/text/history.ts` | `by === "system"`: `<doc> approved (migrated, approver not recorded)` |
| `web/src/docs/model.test.ts` | one test (section 1, D1 web) |
| `web/src/text/history.test.ts` | one test (section 1, D1 web) |
| `web/src/api/Via.ts` | regenerated: `+ "migrated"` |
| `web/src/api/Approver.ts` | regenerated: `+ "system"` |
| `web/scripts/check-size.mjs`, `web/scripts/check-size.test.mjs` | the cap raises below, mirrored in the gate's own test |

No new generated file and no import added. No type-level Covers list needed an edit.

Size gate (task 2): entry 40 041 B before, 40 038 B after. Total 115 148 B before, 115 232 B after. Caps raised by the measured remainder, each equal to the measured build value:

| Cap | Before (B) | After (B) |
|---|---|---|
| group `src/item/ItemPage.tsx` | 14 860 | 14 892 |
| group `src/annotate/AnnotateView.tsx` | 15 150 | 15 157 |
| route `/items/:id` | 57 529 | 57 562 |
| route `/items/:id/threads` | 64 275 | 64 313 |
| route `/items/:id/threads+compose` | 69 077 | 69 114 |
| route `/items/:id+stage` | 62 089 | 62 170 |
| route `/items/:id/docs` | 61 044 | 61 125 |
| route `/items/:id/reports` | 60 518 | 60 571 |
| route `/items/:id/attachments/:at` | 67 656 | 67 734 |
| route `/items/:id/attachments/:at+note` | 72 661 | 72 739 |

The entry cap is unchanged.

## 4. Performance

`dry_run_30_specs_150_rows` (30 spec dirs, 150 registry rows, dry run, debug test profile), recorded, not asserted. Target under 5 s.

| Run | Elapsed |
|---|---|
| task 5 worker | 272 ms |
| task 5 verifier | 75 ms |
| task 5 rework 1 | 81 ms |
| task 5 round 2 verifier | 73 ms |

## 5. Exit codes (D8)

| Exit | When | Test |
|---|---|---|
| 0 | run completed, skips, warnings and collisions included | `skips_and_warnings_exit_0`, `id_collision_reported` |
| 2 | usage error, or a source inside `.pernix/` | `bad_args_exit_2`, `source_in_pernix_dir_refused` |
| 3 | `pernixd` unreachable | `daemon_down_exit_3` |
| 5 | source path missing or unreadable | `missing_source_exits_5` |
| 16 / 18 | repo not open in `pernixd`, nothing sent | `repo_not_open_refused` |
| 10-18 | first item request refused with that daemon kind, nothing written (DD5; 11 in the test) | `orca_on_path_never_run` |
| 10 | claimed terminal (agent or foreman): `rule` `human-only`, nothing written (DR8) | `claimed_terminal_refused` |
| 40 | `Migrate::Partial`: a request failed after an item was created; report so far, error line, rerun hint as last stderr line | `partial_failure_exit_40`, `migrate_codes` |

## 6. Compatibility (review r1 F5, foreman ruling O1)

- No store schema bump: `pernix.toml` stays `schema = 1`. Upgrade `pernixd` on every clone before running migrate.
- Upgrade the `pernix` CLI together with `pernixd`. `PROTOCOL` stays 3, so an old CLI still connects, but it fails to decode an `ItemView` holding `by: "system"` or `via: "migrated"` and prints `internal`.
- An older `pernixd` that fetches migrated items cannot parse `by: "system"` or `via: "migrated"`. It treats the item read-side only: `load` fails `Corrupt` on `state.json`, the index lists it without an error, and it reports, rewrites, quarantines, commits, pushes and seals nothing because of it. A diverged merge keeps the remote's item dir byte for byte. Test: `unknown_approval_from_remote_is_read_only`.

## 7. Cutover notes for M3

- Upgrade `pernixd` and the `pernix` CLI on every clone before running migrate (section 6).
- Run migrate from one clone, synced first. Never migrate from two clones before syncing: both write the same ids, which gives `DuplicateItem` across logins, or with one login a union of jsonl lines and `LateForSealed` quarantine on sealed items.
- The human runs the cutover from an unclaimed terminal. A claimed terminal, foreman included, is refused (DR8).
- DISPATCHED Queue entries, DISPATCHED registry rows and incomplete spec dirs land Planned with `humanGo` true (Q3 O1). The report marks the DISPATCHED ones `active`.
- plan.md header, charter, standing rulings and NEXT lines are not migrated and are reported by line range (DV5). plan.md cannot be deleted until a project page exists.
- After cutover the foreman restarts or re-assigns each `active` item. Migrate writes no assignment record.
- Run `--dry-run` first and check the counts line. A rerun of the same command finishes an interrupted run and reports created items `existing`.
- Migrate only creates. A changed source is reported `changed` and the item is not updated (NG6).
- Items naming no repo are migrated only when the foreman dir lies inside the target repo's checkout (R8.3).

## 8. CI evidence

Added by C.
