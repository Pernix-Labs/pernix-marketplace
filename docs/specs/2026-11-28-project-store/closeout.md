Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen). Where they differ, this file describes what shipped.

# Closeout: 2026-11-28-project-store

Spec branch head at closeout: `0c107c6` (tasks 1-7 merged, coord 4 and coord 6 rework 1 merged). Final head: the docs commit that adds this line, on top of `7a311381`. CI evidence ran at `17eb2841` (section 10); every later commit is doc-only. Review rework: round 1 `122b3290..b7557852`, round 2 `8c6e7971..7a311381`. Base: main `ef2bf47`. Sources: requirements.md, design.md (Testing Strategy "Requirement-to-test plan", D1-D17, DV1-DV6), [journal.md](./journal.md), `git log ef2bf47..0c107c6`, `web/scripts/check-size.mjs` at `0c107c6`, and the coordinator's closeout inputs.

## 1. Requirement to test

Every test name below was found with `grep -nwF '<name>'` at `0c107c6`; names added by review round 1 rework (`.claude/orca-spec/runs/run_2468c360b7c9/review-1.md`, F1-F17) were found with `grep -nF` on the rework branch head; names added by review round 2 rework (section 11) were found the same way at `7a311381`.

| Criterion | Tests (file: name) |
|---|---|
| R1.1 | `crates/pernix-engine/tests/project.rs`: `charter_empty_then_saved_view`, `view_renders_current_and_conflicts_only` (F6) |
| R1.2 | `crates/pernix-engine/tests/project.rs`: `save_appends_version_previous_in_history` |
| R1.3 | `crates/pernix-engine/tests/project.rs`: `stale_base_refused_nothing_written`, `two_clone_saves_conflict_surfaced`; `crates/pernix-cli/tests/project.rs`: `cli_show_names_conflict_and_resolve_command` |
| R1.4 | `crates/pernix-rules/tests/project.rs`: `charter_human_only`; `crates/pernix-engine/tests/project.rs`: `retry_key_by_other_actor_refused` (F2) |
| R1.5 | `crates/pernix-rules/tests/project.rs`: `charter_over_64k_bad_request` |
| R1.6 | `crates/pernix-engine/tests/project.rs`: `retry_same_key_returns_first` |
| R1.7 | `crates/pernix-daemon/tests/project.rs`: `charter_html_sanitized` |
| R2.1 | `crates/pernix-rules/tests/project.rs`: `rulings_active_oldest_first_fields` |
| R2.2 | `crates/pernix-engine/tests/project.rs`: `ruling_quote_byte_for_byte_given_default`; `crates/pernix-model/tests/ts.rs`: `add_ruling_ts_has_no_source` (F8) |
| R2.3 | `crates/pernix-rules/tests/project.rs`: `ruling_bad_quote_or_item_refused` |
| R2.4 | `crates/pernix-engine/tests/project.rs`: `retire_leaves_list_stays_in_history` |
| R2.5 | `crates/pernix-engine/tests/project.rs`: `retire_unknown_or_retired_not_found` |
| R2.6 | `crates/pernix-rules/tests/project.rs`: `ruling_actor_table`; `crates/pernix-engine/tests/project.rs`: `refused_actor_writes_nothing_even_with_pending_repair` (F2), `refused_actor_before_member_check` (round 2 F3) |
| R2.7 | `crates/pernix-engine/tests/project.rs`: `retry_same_key_returns_first` (ruling cases) |
| R2.8 | `crates/pernix-engine/tests/project.rs`: `ruling_add_leaves_item_history` |
| R2.9 | `crates/pernix-cli/tests/project.rs`: `rulings_json_active_default_all_flag`, `rulings_read_by_every_cli_actor` |
| R3.1 | `crates/pernix-rules/tests/project.rs`: `context_add_order_fields` |
| R3.2 | `crates/pernix-engine/tests/project.rs`: `context_add_event` |
| R3.3 | `crates/pernix-rules/tests/project.rs`: `context_target_and_why_rules` (4096 B caps, F15); `crates/pernix-store/tests/project.rs`: `context_line_shape_checked_on_read` (F1) |
| R3.4 | `crates/pernix-engine/tests/project.rs`: `context_remove_stays_in_history` |
| R3.5 | `crates/pernix-engine/tests/project.rs`: `context_remove_unknown_not_found` |
| R3.6 | `crates/pernix-rules/tests/project.rs`: `context_actor_table` |
| R3.7 | `crates/pernix-engine/tests/project.rs`: `retry_same_key_returns_first` (context cases) |
| R4.1 | `crates/pernix-engine/tests/project.rs`: `unknown_key_not_found_stored_key_readable`; `crates/pernix-daemon/tests/project.rs`: `project_key_is_stored_name`, `retired_bad_value_names_retired` (F14) |
| R4.2 | `crates/pernix-engine/tests/project.rs`: `no_member_unavailable_multi_repo_writes`, `schema_too_new_repo_read_not_member` (rework) |
| R4.3 | `crates/pernix-engine/tests/project.rs`: `history_newest_first_kinds_previous`, `history_pages_newest_first_before_cursor` (F5); `crates/pernix-cli/tests/project.rs`: `history_cli_reads_all_pages`, `history_reply_size_linear_in_text` (F5), `history_escape_heavy_charter_pages` (round 2 F1); `crates/pernix-engine/tests/project.rs`: `history_page_bounded_by_bytes` (round 2 F1) |
| R4.4 | `crates/pernix-engine/tests/project.rs`: `fold_own_logins_and_repos_dedup`; `crates/pernix-rules/tests/project.rs`: `fold_order_independent` (proptest) |
| R4.5 | `crates/pernix-daemon/tests/project.rs`: `project_frame_on_change`, `project_frame_never_reaches_watch` |
| R5.1 | `crates/pernix-engine/tests/project.rs`: `write_fans_out_own_login_only` |
| R5.2 | `crates/pernix-store/tests/project.rs`: `project_file_round_trip_bytes` |
| R5.3 | `crates/pernix-store/tests/project.rs`: `two_clones_rulings_context_union` |
| R5.4 | `crates/pernix-store/tests/project.rs`: `two_clones_charter_no_quarantine`; `crates/pernix-rules/tests/project.rs`: `charter_order_version_then_id` |
| R5.5 | `crates/pernix-engine/tests/project.rs`: `unreadable_project_file_isolated` |
| R5.6 | `crates/pernix-engine/tests/project.rs`: `project_reads_from_memory` |
| R5.7 | `crates/pernix-engine/tests/project.rs`: `partial_fan_out_held_count_then_repair` (chmod seam, unix; asserts the failing repo's report, F16, and exactly one report for that write, round 2 F2), `retry_completes_without_duplicate`, `added_repo_gets_events_at_next_sync`, `fetch_merge_repairs_missing_member` (rework), `added_repo_repair_is_one_append` (F7) |
| R5.8 | `crates/pernix-store/tests/project.rs`: `paths_carry_no_project_key`; `crates/pernix-engine/tests/project.rs`: `rename_splits_items_and_project_alike` |
| R6.1 | `crates/pernix-store/tests/sync.rs`: `older_store_keeps_project_files_read_only` (section 5) |
| R6.2 | No test: R6.1 passed, so no `SCHEMA` bump and no `schema_two_marker_written_once` (design R6.2 row). |
| R6.3 | No test: process. Journal 2026-11-28T18:25:10Z "R6.3: probe PASS reported to foreman", before task 2 was dispatched. |
| R7.1 | `crates/pernix-daemon/tests/commands.rs`: `ui_override_grants_round` |
| R7.2 | `crates/pernix-cli/tests/spec_event.rs`: `third_reject_exits_escalated` (existing override path, unchanged) |
| R7.3 | `crates/pernix-daemon/tests/commands.rs`: `ui_override_reason_required` (422 `rule`, section 3 b) |
| R7.4 | `crates/pernix-daemon/tests/commands.rs`: `ui_override_refusals` |
| R7.5 | `crates/pernix-model/tests/ts.rs`: `dag_command_override_only` |
| R8.1 | `crates/pernix-daemon/src/main.rs`: `host_name_parse` (unit); `crates/pernix-daemon/tests/system.rs`: `system_has_host` |
| R8.2 | `crates/pernix-daemon/tests/system.rs`: `system_has_orca_socket`; `crates/pernix-model/tests/wire_roundtrip.rs`: `system_status_escaped_socket_decodes` (round 2 F6) |
| R8.3 | `crates/pernix-engine/tests/core.rs`: `terminals_with_items_counts_open_handles` |
| R8.4 | `crates/pernix-engine/tests/core.rs`: `pushed_at_from_history` |
| R8.5 | `crates/pernix-model/tests/ts.rs`: `generated_types_additive`; `crates/pernix-store/tests/compat.rs`: `new_keys_round_trip` (unchanged) |
| R9.1, R9.2 | No test: this file, section 4 (review check). |
| R10.1 | `crates/pernix-cli/tests/migrate_parse.rs`: `plan_charter_section_verbatim`, `second_charter_section_reported` (F11) |
| R10.2 | `crates/pernix-cli/tests/migrate_parse.rs`: `plan_rulings_bullets_given_date_skips` (comment line reported, F3), `ruling_quote_keeps_inner_comment_verbatim` (F3), `oversized_ruling_skipped_rest_migrated` (F11) |
| R10.3 | `crates/pernix-cli/tests/migrate.rs`: `project_dry_run_writes_nothing`; `crates/pernix-engine/tests/migrate.rs`: `project_dry_run_two_members_writes_nothing` (rework) |
| R10.4 | `crates/pernix-engine/tests/migrate.rs`: `project_rerun_existing_changed_not_overwritten` |
| R10.5 | `crates/pernix-cli/tests/migrate.rs`: `project_migrate_human_only` |
| R10.6 | `crates/pernix-engine/tests/migrate.rs`: `project_migrate_history_migrated_kind` |
| R10.7 | `crates/pernix-cli/tests/migrate.rs`: `project_migrate_target_project_and_skips_kept`; `crates/pernix-engine/tests/migrate.rs`: `project_migrate_key_must_match_repo`, `project_migrate_schema_too_new_repo_refused` (F10), `project_migrate_oversized_origin_refused` (round 2 F4) |
| R10.8 | `crates/pernix-engine/tests/migrate.rs`: `rerun_does_not_readd_retired_ruling` |
| R11.1 | `crates/pernix-cli/tests/parity.rs`: `project_forms_map_routes` |
| R11.2 | `crates/pernix-cli/tests/project.rs`: `project_refusal_exit_codes`, `project_bad_key_exits_2_sends_nothing` (F13) |
| R11.3 | `crates/pernix-cli/tests/parity.rs`: `every_cli_route_has_a_form`, `clap_leaves_match_forms`; `crates/pernix-api/src/routes.rs`: `ROUTES.len()` 40 |
| R11.4 | `crates/pernix-cli/tests/system.rs`: `system_json_new_fields`; `crates/pernix-cli/tests/commands.rs`: `item_show_json_pushed_at` |
| R11.5 | `tests/unit/pernix-skill.test.mjs`, `tests/unit/pernix-manuals.test.mjs`, unchanged; no edit under `src/pernix` or `pernix/` on the branch. |
| R11.6 | `crates/pernix-cli/tests/project.rs`: `rulings_read_by_every_cli_actor` |
| R12.1 | `crates/pernix-model/tests/wire_roundtrip.rs`: `project_store_old_bodies_decode`; `crates/pernix-api/src/lib.rs`: `protocol_is_4` |
| R12.2 | `crates/pernix-cli/tests/project.rs`: `older_daemon_project_verb_line`; `crates/pernix-cli/tests/migrate.rs`: `project_parts_against_older_daemon_write_nothing` (F4) |
| R12.3 | `crates/pernix-model/tests/ts.rs`: `no_drift`; commit count: 8 new files in `7643b3c` (section 6). |
| R13.1 | `crates/pernix-svc/tests/tripwire.rs`; `tests/unit/test-env-isolation.test.mjs`; no `#[ignore]` added (3 pre-existing on main, journal 2026-11-28T19:12:03Z). |
| R13.2 | No test: process, coordinator asks the foreman "evidence slot?" (section 10). |

Design-decision tests:

| Decision | Tests (file: name) |
|---|---|
| D1 rename pin | `crates/pernix-engine/tests/project.rs`: `rename_splits_items_and_project_alike` |
| D4 | `crates/pernix-rules/tests/project.rs`: `charter_order_version_then_id`, `resolves_settles_conflict`; `crates/pernix-engine/tests/project.rs`: `two_clone_saves_conflict_surfaced` |
| D5 | `crates/pernix-engine/tests/project.rs`: `partial_fan_out_held_count_then_repair`, `added_repo_gets_events_at_next_sync`, `fetch_merge_repairs_missing_member` |
| D13 | `crates/pernix-daemon/tests/project.rs`: `project_frame_never_reaches_watch` |
| D14 | `crates/pernix-store/tests/sync.rs`: `older_store_keeps_project_files_read_only` |

Rework tests: `project_dry_run_two_members_writes_nothing` (`crates/pernix-engine/tests/migrate.rs`, coord 4 rework), `schema_too_new_repo_read_not_member` and `fetch_merge_repairs_missing_member` (`crates/pernix-engine/tests/project.rs`, coord 4 rework).

Web: `web/src/text/rules.test.ts`: "project store actions read as plain words (project-store DQ1)"; `web/scripts/check-size.test.mjs`: "form routes cap at 64632, /items/:id at 60801, /board at 41253", "fails naming a form route over 64632".

## 2. Bundle caps

All values gzip level 9 bytes, from `web/scripts/check-size.mjs` at `ef2bf47` (before) and `0c107c6` (after). One commit changed sizes: `7643b3c` (task 2, four `actionText` arms in the entry module `web/src/text/rules.ts`). Caps raised by the measured overrun under the human bundle ruling (coordinator decision msg_b56831c09c68).

| Cap | Before | After |
|---|---|---|
| entry (`ENTRY_BUDGET` 40960, unchanged) | measured 40889 | measured 40923 (+34 B, 37 B left) |
| route `/board` | 41222 | 41253 |
| route `/items/new` | 64593 | 64632 |
| route `/items/:id/edit` | 64593 | 64632 |
| route `/needs-you` | 47179 | 47207 |
| route `/project` | 48134 | 48163 |
| route `/system` | 50839 | 50866 |
| group `src/form/FormPage.tsx` | 23704 | 23709 (chunk-hash churn) |
| group `src/assign/AssignTab.tsx` | 9492 | 9496 (chunk-hash churn) |

## 3. Deviations from design.md and requirements.md

- **(a) D8, D9 `?retired=1` shipped as `?retired=true`.** `ProjectQuery.retired` is a typed `Option<bool>`. Coordinator ruling at coord 6 verify. The CLI sends `&retired=true` (`crates/pernix-cli/src/project.rs`).
- **(b) R7.3 refusal class.** A blank, empty or over-2048 B override reason is refused 422 `rule` text by the existing `check_reason`, not 400 `BadRequest`. D11 holds: no engine change.
- **(c) D5 repair trigger added.** Repair also runs on an Orca repo-to-project map change (`Core::watch_orca` -> `observe_projects`), because the map arrives after open.
- **(d) D1 write members.** Members additionally require `Repo::is_writable` (new `pernix-store` accessor). A repo whose store is `SchemaTooNew` stays in the read set and is never a member (`schema_too_new_repo_read_not_member`).
- **(e) Rules API.** `rules::project::check` takes an extra `now: Millis` argument, the default `given`. The `add-ruling` `item` field travels as text and the rules parse it (`BadRequest` on a malformed id, R2.3), not as a typed `ItemId`.
- **(f) DV1-DV6 shipped as designed:** stored-only key readable (DV1); terminals-with-items per request (DV2); previous text stored once as `base`, served as `previous` (DV3); stale save is store code `stale-charter` 409, exit 11 (DV4); retired, removed and unknown ids answer `not-found` (DV5); unreadable data reported by log line and `ProjectView.unreadable` (DV6).
- **(g) Found comparing design.md to the code.**
  - Data Models: no cached `folds: HashMap<ProjectKey, Fold>`. The engine folds per request from the in-memory slot lines (`crates/pernix-engine/src/project.rs` header). Reads stay memory only (R5.6).
  - D1: `project_of` lives in `crates/pernix-engine/src/project.rs`; `crates/pernix-engine/src/status.rs` calls it.
  - D16: the unreadable log line names the repo's Orca id (`pernixd: project data of <orca id> unreadable: <code>`). `ProjectView.unreadable` carries display names as designed.
  - D10: HTML comment lines inside the `Standing human rulings` section were dropped without a skip line. Fixed in review round 1 (F3): each comment line or block outside a bullet is a `line not migrated` skip, and a comment inside a bullet's continuation stays verbatim in the quote.
- **(h) Review round 1 rework.**
  - D8 history paging: `GET /api/project/history` takes `before=<event id>` and `limit=<n>` (default 50, max 200, out of range `bad-request` `limit`; unknown `before` `bad-request` `before`), newest first. No new wire type: `ProjectQuery` gains two optional fields. `charter-saved` rows keep `previous` with text and HTML (R4.3). `pernix project history` reads 20-row pages until a short page (an empty page since round 2, see (i)) and prints them all; `--json` prints the concatenated array. A query rejection names its field: `project`, `retired`, `before` or `limit`.
  - D10 migrate older-daemon probe: when plan.md has a charter or rulings, `pernix migrate` sends `GET /api/project?project=<key>` before any write. A `404 not-found route` prints `pernixd <v> does not know pernix project; upgrade pernixd`, exit 16, nothing written, items included.
  - D10 `Core::project_migrate` refuses `bad-request` `project` when Orca maps `req.repo` to another key (a repo with no Orca project stays the D10 fallback), and `unavailable` `repo` when `req.repo` fails the members predicate (not writable, for example `SchemaTooNew`, or unreadable project data).
  - D5, R5.7: a member's failed project append is pushed onto that repo's reports (shown on `/api/system`, as a failed item write) besides the log line.
  - D7: `rules::project::authorize` (role only) runs before repair and before the idempotent-retry answer, so a refused call writes nothing and a same-key retry by another actor is refused like a fresh call.
  - R3.3: path and link shape checks moved to `pernix_model::text` (`check_context_path`, `check_context_link`, 1-4096 B each) and run on read too; a context line with a bad target or a two-line `why` fails the file `Corrupt` (D16).
  - R11: `--project` and `ruling add --item` parse locally: a malformed value exits 2 and sends nothing (was 15 from the daemon).
  - Generated `web/src/api/ProjectCommand.ts` modified (no new file): `add-ruling` has no `source` field.
- **(i) Review round 2 rework.**
  - D8 history paging by bytes: a page also ends before the row that would pass `HISTORY_PAGE_BYTES` (4 MiB of serialized rows), with one row at least; `limit` still caps rows (default 50, max 200). `pernix project history` follows `before` until an empty page, not a short one.
  - D5: `fan_out` no longer repairs after the write (the caller already repaired), so a failing member gets one append attempt and one report per new event.
  - D7: `rules::authorize` runs before the member check, so a refused actor gets 403 even when the project has no open repo (role, then shape, then state).
  - D10: `Core::project_migrate` caps `origin` like a body (64 KiB) and answers `bad-request` `origin`, as the store reader does.
  - R3.3: the context `why` check is one function, `pernix_model::text::check_context_why`, used by the rules and the store reader.
  - R8.2: `OrcaView.socket` is `Option<Cow<str>>`, so a JSON-escaped Windows pipe name decodes through the typed `SystemStatus` path. Generated TS unchanged.

## 4. Designed but not built, and what it needs

| Designed | Screen | What it needs |
|---|---|---|
| Steps checklist on "You hold this item" (Q3, R9.1) | 08 | An item field, commands, history ops and a stored key. Older daemons read a new item key as `Corrupt` (`deny_unknown_fields`), so building it needs a store `SCHEMA` bump. Interim: a task list in the description renders as read-only checkboxes (F9). |
| Foreman charter proposals (Q2, R9.2) | 11 | Project threads (threads belong to one item today) and an accept action for H. |
| Active rulings in every dispatch prompt (Q10) | DN | Prompt injection in the dispatch path (FU3). Agents can read rulings now with `pernix project rulings --json`. |

## 5. Older-daemon probe (R6)

`older_store_keeps_project_files_read_only` (`crates/pernix-store/tests/sync.rs`) passed 4/4 cases on `ef2bf47` store code, commit `4d6a34f`. Reported to the foreman before task 2 (journal 2026-11-28T18:25:10Z). Store `SCHEMA` stays 1. `PROTOCOL` stays 4: `project_store_old_bodies_decode`, `protocol_is_4`. The probe stays as a regression test.

## 6. Generated files

Exactly 8 new `web/src/api` files, all in `7643b3c`: `CharterView.ts`, `ContextView.ts`, `DagCommand.ts`, `ProjectCommand.ts`, `ProjectEventView.ts`, `ProjectView.ts`, `ProjectWriteResult.ts`, `RulingView.ts`. Modified: `Action.ts`, `AssignmentView.ts`, `CommandKind.ts`, `DaemonInfo.ts`, `OrcaView.ts`, `index.ts`.

Hand-written web edits: `web/src/text/rules.ts` (4 `actionText` arms), `web/src/text/rules.test.ts`, `web/scripts/check-size.mjs` and `web/scripts/check-size.test.mjs`.

## 7. Files edited outside task file lists

From journal.md worker notes, each approved by the coordinator:

| Task | File | Change |
|---|---|---|
| 2 | `crates/pernix-engine/tests/core.rs` | `host: None` at struct literals |
| 5 | `crates/pernix-orca/src/client.rs` | discovery accessor ungated |
| 5 | `crates/pernix-api/src/lib.rs` | `Opts` / `App` host |
| 5 | `crates/pernix-daemon/Cargo.toml`, `Cargo.lock` | `libc` workspace dependency |
| 5 | `crates/pernix-daemon/tests/support/mod.rs`, `bell_perf.rs`, `stop.rs` | literal fills |
| 5 | `crates/pernix-engine/src/verify.rs`, `crates/pernix-engine/tests/bell.rs`, `catalog.rs`, `liveness.rs` | literal fills |
| 4 | `crates/pernix-api/src/errors.rs` | `CoreError::NoEntry` arms (approved O1) |
| 6 | `crates/pernix-cli/src/build.rs` | `Cmd::Project` arm, `pct` made `pub(crate)` |
| 4 rework | `crates/pernix-store/src/repo.rs` | `Repo::is_writable` |

## 8. Limits

- **SL1.** The project page shows own-login data only. A colleague's charter, rulings or context in a shared repo are not shown.
- **SL4.** Two clones with no shared repo of the project see different project data.
- **DL1.** An Orca project whose name fails the `ProjectKey` shape (for example holds a space) has no project data, as its items have none.
- **DL2.** Two Orca projects with one display name share one key, as their items do.

## 9. Follow-ups

- **FU1 Manuals.** Foreman manual reads `pernix project charter`, `pernix project rulings --json` and `pernix project context`; records project-wide rulings with `pernix project ruling add` (per-item `pernix item ruling` stays); maintains context with `pernix project context add|rm`. New verbs to list in manuals: `pernix project show`, `charter`, `charter edit --file <f> --base <rev|none> [--resolves <rev>]...`, `rulings [--all]`, `ruling add (--quote <t> | --quote-file <f>) [--item <id>] [--given <utc>]`, `ruling retire <id>`, `context`, `context add (--path <p> | --link <url>) --why <line>`, `context rm <id>`, `history`; each with `--project <key>` and `--json`.
- **FU2 W5 web.** Charter, rulings and context cards and edit controls, project history, charter conflicts, DAG Override dialog, host, socket path, terminal count, push time. W4 defect: `web/src/project/ProjectPage.tsx` matches items and repos by `p.key` (Orca id) instead of `p.name` (stored key).
- **FU3 Rulings in dispatch prompts.** Inject active rulings into every dispatch prompt.
- **FU4 Manuals read the project store** instead of `.pernix-foreman/foreman.md`.
- **FU5 Project key.** Items and project lines store the Orca display name. A fix needs a stable id (an Orca project id equal across machines, or a Pernix project id), a rewrite of item `project` fields and project lines, and a store `SCHEMA` bump because `item.md` changes.
- **FU6 Verifier notes not fixed.**
  - No test for migrate exit 40 after a project part write.
  - `pushedAt` uses `i64::MAX` as the end bound of an open record.
  - `terminalsWithItems` is absent when Orca is `Unsupported`, not only `Unavailable`.
  - `Repo::append_file` duplicates `Out::append` without crash hooks.
  - A migrated charter starts with the blank line after its heading.
- **FU7 Review round 1 open nits** (`.claude/orca-spec/runs/run_2468c360b7c9/review-1.md`).
  - F12: a journal error after the append rename leaves the event on disk but not in memory, so a same-key retry can write a second event. Needs the crash hooks of F18.
  - F18: `append_file` lacks `Out::append` crash points; the CLI `Daemon` (`open`, `call`, `lost`) is in four files; `idem_key` duplicates `spec::fresh_key`; the CLI re-derives the ruling `source` default; `TRIES` is redeclared; `same()` and the `read_event` guard end in catch-alls; `RulingSource` names are hand-mapped twice and the TS unions have no drift test; `Action::Create` is reused for project migrate refusals.
  - F19: `CharterView.rev` and `--base <rev>` name a `pe_` id "rev", beside the item's integer `rev` and the charter's integer `version`.
  - F20: no fsync before rename in project appends; fold dedup by id resolves by slot order on an id clash; every fetch merge re-reads project files; charter relative images resolve against `it_0000000000`; `UnsafePath` text speaks of seals; the closeout lacks an `Architecture:` link.

- **FU8 Review round 2 open nits.**
  - F7: `Repo::append_file` copies the whole `events.jsonl` before every append, per member, under the core lock. Fix with `O_APPEND` in place under the existing intent, together with the FU6 crash hooks.
  - F8: `Core.projects` must stay index-aligned with `Core.repos`. Make `SlotProject` a field of `Slot`.
  - Pre-existing: `RepoRow.path` is a borrowed `&str`, so a JSON-escaped Windows path fails the typed `SystemStatus` decode in `pernix migrate`, as `OrcaView.socket` did (round 2 F6).

## 10. CI evidence

GitHub refuses every job for billing, so local runs are the evidence. Full record: [evidence-local.md](./evidence-local.md). Commit `17eb2841`, run 2026-11-29, every job passes.

| Job | Leg | Result | Totals |
|---|---|---|---|
| cargo | macos-15 | pass (steps 08, 09 after the TMPDIR rerun) | cargo test 4434 passed, 0 failed, 12 ignored |
| web | macos-15 | pass | vitest 1341 passed. Playwright e2e 1140 passed, 86 skipped, 0 failed |
| embed | macos-15 | pass | Playwright e2e:daemon 12 passed, 1 skipped, 0 failed |
| windows cross-clippy | macOS host | pass | clippy `x86_64-pc-windows-msvc`, with and without `--all-features` |
| check | ubuntu-24.04 | pass | node --test 453 tests, 452 pass, 0 fail, 1 skipped |
| cargo | ubuntu-24.04 | pass | cargo test 4437 passed, 0 failed, 10 ignored |

- **macOS TMPDIR rerun.** The first macOS run set `TMPDIR=<S>/tmp`, outside the precedent method. Steps 08 and 09 (`cargo test --workspace`, with and without `--all-features`) then failed twice each with the same 3 tests in `crates/pernix-cli/tests/migrate.rs`, `bind stub: ... path must be shorter than SUN_LEN`. Rerun without `TMPDIR` (steps 08m, 09m), both passed. The Linux leg passed the same tests on the first run. Classification: environment (run setup), not flake, not real.
- **Known flake.** `web/e2e/drag.spec.ts:581` did not fail.
- **Windows.** Cross-clippy only. No Windows tests ran.

## 11. Review dispositions

Round 1 (`122b3290..b7557852`):

| F | Disposition |
|---|---|
| F1 context shape on read | fixed: `context_line_shape_checked_on_read` |
| F2 authorize before repair and retry | fixed: `refused_actor_writes_nothing_even_with_pending_repair`, `retry_key_by_other_actor_refused` |
| F3 plan.md comment lines | fixed: `ruling_quote_keeps_inner_comment_verbatim`, `plan_rulings_bullets_given_date_skips` |
| F4 migrate older-daemon probe | fixed: `project_parts_against_older_daemon_write_nothing` |
| F5 history reply size | fixed by paging: `history_pages_newest_first_before_cursor`, `history_cli_reads_all_pages`, `history_reply_size_linear_in_text`; byte bound completed in round 2 F1 |
| F6 view renders current only | fixed: `view_renders_current_and_conflicts_only` |
| F7 one append per member on repair | fixed: `added_repo_repair_is_one_append` |
| F8 TS `source` | fixed: `add_ruling_ts_has_no_source` |
| F9 tasks.md unticked | fixed: tasks 1-7 ticked (doc check, no open box) |
| F10 migrate key and writability | fixed: `project_migrate_key_must_match_repo`, `project_migrate_schema_too_new_repo_refused` |
| F11 second or oversized charter, oversized ruling | fixed: `second_charter_section_reported`, `oversized_ruling_skipped_rest_migrated` |
| F12 journal error after append rename | not fixed: needs the crash hooks of FU6 (FU7) |
| F13 local `--project` and `--item` parse | fixed: `project_bad_key_exits_2_sends_nothing` |
| F14 query field names | fixed: `retired_bad_value_names_retired` |
| F15 path and link cap | fixed: `context_target_and_why_rules` (4096 B) |
| F16 failed member reported | fixed: `partial_fan_out_held_count_then_repair` |
| F17 project-line `SCHEMA` rule | fixed: rule in `docs/architecture/project-store.md`, no test (doc) |
| F18 code-quality nits | not fixed: no behavior change, FU7 |
| F19 "rev" naming | not fixed: spec-frozen names, left to the spec owner, FU7 |
| F20 minor | partly fixed: migrate help, rerun hint and exit table name the project parts (`b7aa5793`); the rest is FU7 |

Round 2 (`8c6e7971..7a311381`):

| F | Disposition |
|---|---|
| F1 history pages bounded by bytes | fixed: `history_page_bounded_by_bytes`, `history_escape_heavy_charter_pages` |
| F2 repair inside `fan_out` | fixed: `partial_fan_out_held_count_then_repair` asserts one report per write |
| F3 authorize before member check | fixed: `refused_actor_before_member_check` |
| F4 migrate `origin` cap | fixed: `project_migrate_oversized_origin_refused` |
| F5 duplicated `why` check | fixed: shared `check_context_why`, covered by `context_target_and_why_rules`, `context_line_shape_checked_on_read` |
| F6 escaped `OrcaView.socket` | fixed: `system_status_escaped_socket_decodes`; `RepoRow.path` left as FU8 |
| F7 `append_file` copies the whole file | not fixed: FU8, with the FU6 crash hooks |
| F8 `Core.projects` index alignment | not fixed: FU8 |
| F9 docs | fixed: migrate flow and exit row, this file's head, ranges and dispositions (doc) |
