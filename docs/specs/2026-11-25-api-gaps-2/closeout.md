Record of shipped state against [requirements.md](./requirements.md) and [design.md](./design.md) (approved, frozen); where they differ, this file and [amendments.md](./amendments.md) describe what shipped.

# Closeout: 2026-11-25-api-gaps-2

Spec branch head at closeout: 1d71928 (tasks 1-9 merged). Sources: tasks.md "Closes" lines, design "Testing Strategy", [journal.md](./journal.md), amendments A1-A5.

## 1. Requirement to test (merge gate, requirements "Traceability")

Every name confirmed with `grep -n 'fn <test>' <file>` at 1d71928. No criterion is without a test.

| Req | Test | File | Task |
|---|---|---|---|
| R1.1 | `open_thread_title_stored_and_served` | `crates/pernix-daemon/tests/threads.rs` | 2 |
| R1.2 | `open_thread_bad_title_is_422_and_changes_nothing` | `crates/pernix-daemon/tests/threads.rs` | 2 |
| R1.3 | `open_thread_without_title_is_null` | `crates/pernix-daemon/tests/threads.rs` | 2 |
| R1.4 | `main_era_files_load` (extended: titles `None`, files byte-unchanged) | `crates/pernix-store/tests/compat.rs` | 8 |
| R1.5 | `reply_with_title_is_422` | `crates/pernix-daemon/tests/threads.rs` | 2 |
| R1.6 | `open_thread_title_in_fingerprint` | `crates/pernix-rules/tests/threads.rs` | 2 |
| R1.7 | `thread_open_title_flag_and_show_line` | `crates/pernix-cli/tests/commands.rs` | 2 |
| R2.1 | `thread_unread_for_human_viewer` | `crates/pernix-engine/tests/reads.rs` | 5 |
| R2.2 | `post_unread_per_post` | `crates/pernix-engine/tests/reads.rs` | 5 |
| R2.3 | `marks_are_per_viewer` | `crates/pernix-engine/tests/reads.rs` | 5 |
| R2.4 | `mark_read_without_up_to_moves_to_newest` | `crates/pernix-daemon/tests/threads.rs` | 6 |
| R2.5 | `marks_survive_restart` | `crates/pernix-daemon/tests/threads.rs` | 6 |
| R2.6 | `own_post_marks_thread_read` | `crates/pernix-engine/tests/reads.rs` | 6 |
| R2.7 | `mark_read_emits_no_event_or_watch_hit` | `crates/pernix-daemon/tests/threads.rs` | 6 |
| R2.8 | `mark_read_touches_no_repo_file_or_commit` | `crates/pernix-daemon/tests/threads.rs` | 6 |
| R2.9 | `marks_written_atomically_in_data_dir` | `crates/pernix-engine/tests/reads.rs` | 5 |
| R2.10 | `damaged_marks_moved_aside_and_reported`; `damaged_read_marks_show_in_system_status` (`crates/pernix-daemon/tests/auth.rs`, GET /api/system) | `crates/pernix-engine/tests/reads.rs` | 5, review |
| R2.11 | `upgrade_baseline_reads_existing_posts` | `crates/pernix-engine/tests/reads.rs` | 5 |
| R2.12 | `mark_read_unknown_item_or_thread_404` | `crates/pernix-daemon/tests/threads.rs` | 6 |
| R2.13 | `never_opened_thread_shows_other_posts_unread` | `crates/pernix-engine/tests/reads.rs` | 5 |
| R2.14 | `up_to_moves_mark_to_post` | `crates/pernix-engine/tests/reads.rs` | 5 |
| R2.15 | `up_to_never_moves_back` | `crates/pernix-engine/tests/reads.rs` | 5 |
| R2.16 | `mark_read_up_to_unknown_post_400` | `crates/pernix-daemon/tests/threads.rs` | 6 |
| R2.17 | `damaged_marks_never_block_reads_or_posts` (one assertion changed in task 6: the own post marks the earlier agent post read, R2.6; verify 6 confirmed it still pins R2.17); `failed_marks_write_reverts_mark_read_and_keeps_own_post_mark` (DS7 write failures) | `crates/pernix-engine/tests/reads.rs` | 5, 6, review |
| R3.1 | `record_review_findings_served` | `crates/pernix-daemon/tests/reviews.rs` | 3 |
| R3.2 | `findings_null_without_count_or_old_round` | `crates/pernix-daemon/tests/reviews.rs` | 3 |
| R3.3 | `record_review_findings_in_fingerprint` | `crates/pernix-rules/tests/review.rs` | 3 |
| R3.4 | `review_record_findings_flag` | `crates/pernix-cli/tests/commands.rs` | 3 |
| R4.1 | `item_view_cap_equals_round_cap` (pins literal 3, see D-X4) | `crates/pernix-daemon/tests/reviews.rs` | 3 |
| R4.2 | `item_show_prints_cap` (pins literal 3, see D-X4) | `crates/pernix-cli/tests/commands.rs` | 3 |
| R5.1 | `case_reviews_stored_in_request_order` | `crates/pernix-daemon/tests/reviews.rs` | 4 |
| R5.2 | `no_case_reviews_keeps_case_verdict`, `empty_cases_replay_as_absent` (review) | `crates/pernix-rules/tests/qa.rs` | 4 |
| R5.3 | `case_path_not_current_is_422` | `crates/pernix-daemon/tests/reviews.rs` | 4 |
| R5.4 | `case_path_twice_is_422` | `crates/pernix-daemon/tests/reviews.rs` | 4 |
| R5.5 | `case_note_bad_is_422` | `crates/pernix-daemon/tests/reviews.rs` | 4 |
| R5.6 | `new_case_set_clears_case_reviews` | `crates/pernix-rules/tests/qa.rs` | 4 |
| R5.7 | `case_reviews_in_fingerprint`, `empty_cases_replay_as_absent` (review) | `crates/pernix-rules/tests/qa.rs` | 4 |
| R5.8 | `qa_case_review_case_flag` | `crates/pernix-cli/tests/commands.rs` | 4 |
| R5.9 | `pass_with_changes_requested_case_is_422` | `crates/pernix-daemon/tests/reviews.rs` | 4 |
| R5.10 | `no_case_data_any_verdict` | `crates/pernix-rules/tests/qa.rs` | 4 |
| R6.1 | `per_line_marks` (unit; trailing code `>` and nested-quote marker line cases added in review) | `crates/pernix-api/src/markdown.rs` | 7, review |
| R6.2 | `depth0_wrappers_unchanged` (unit) | `crates/pernix-api/src/markdown.rs` | 7 |
| R6.3 | `no_marks_without_lines` (unit) | `crates/pernix-api/src/markdown.rs` | 7 |
| R6.4 | `sanitizer_corpus` (unit, extended) | `crates/pernix-api/src/markdown.rs` | 7 |
| R6.5 | `cli_html_equals_ui_html` (extended) | `crates/pernix-cli/tests/markdown.rs` | 7 |
| R6.6 | `paragraph_breaks_match_source_lines` (unit; O1b, DD1) | `crates/pernix-api/src/markdown.rs` | 7 |
| R7.1 | `generated_types_additive` | `crates/pernix-model/tests/ts.rs` | 1 |
| R7.2 | `refusal_unions_unchanged` | `crates/pernix-model/tests/ts.rs` | 1 |
| R7.3 | `main_era_files_load` (extended) | `crates/pernix-store/tests/compat.rs` | 8 |
| R7.4 | `new_keys_round_trip` (extended with F4-F6) | `crates/pernix-store/tests/compat.rs` | 8 |
| R7.5 | `thread_read_route_has_a_form` + `every_cli_route_has_a_form` | `crates/pernix-cli/tests/parity.rs` | 6 |
| R7.5 | `routes_table_matches_listeners` (existing, unchanged) | `crates/pernix-daemon/tests/routes.rs` | 6 |
| R7.6 | `item_show_json_equals_http` | `crates/pernix-cli/tests/commands.rs` | 8 |
| R7.7 | `protocol_stays_2` (existing, unit) | `crates/pernix-api/src/lib.rs` | 1 |

NFR rows: `reads_rows_meet_their_bounds` (`crates/pernix-daemon/tests/alloc.rs`, task 9), `marks_save_fits_13_digit_baseline` (`crates/pernix-engine/tests/reads.rs`, review: the save buffer never grows) and the perf rows in amendments A1. F6 golden: `state_json_case_reviews_round_trip` (`crates/pernix-store/tests/format.rs`).

## 2. Deviations

### Requirements (DR1-DR7)

- **DR1** api-gaps R11 split into R2 (unread), R3 (finding count), R4 (cap), R5 (per-case); R10 is R1.
- **DR2** R2.2 `PostView.unread` added beyond R11.1 (design 05 Unread post state).
- **DR3** R2.10-R2.11 and R2.7 "no `/api/events` frame" added from ruling Q9 and K15.
- **DR4** R5.3 case paths = paths of the current `record-qa-cases`; R5.5 note rule and R5.6 reset added.
- **DR5** R6 marks use a new attribute (`data-sl`), not `data-l`, so `parseBlocks` keeps working.
- **DR6** R4 cap served on the item view only, not in `/api/system`.
- **DR7** Findings and per-case verdicts are CLI `--json` only.

### Design (DD1-DD8)

- **DD1** R6.1: paragraphs get no per-line attribute (Q3 O1b); per-line numbers come from the pinned break rule (R6.6).
- **DD2** R1.2 control-char rule is a thread-title check beside `check_title`; `EditTitle` and `CreateItem` unchanged.
- **DD3** F6 current case paths: no new field, read from the existing `qa-cases` history op.
- **DD4** R5.6 reset also on a run with a case FAIL.
- **DD5** R2 marks for the human only; agent `unread` absent; agent mark-read 400 `viewer`.
- **DD6** R5.3, R5.4 and R5.9 share one refusal code (RK3).
- **DD7** Per-case verdicts not in history (`qa-case-review` op unchanged).
- **DD8** Code-line marks are `<span data-sl>` elements inside `<code>`.

### Task outline (tasks.md preamble)

- **TO1** R7.5 `thread_read_route_has_a_form` landed in task 6 with the route, not task 8.
- **TO2** View pass-through (title, findings, cap, caseReviews) landed in task 1 so lanes A and B never shared `core.rs`.

### Shipped differences (record-only, C)

- **D-X1** Mark-read allocation bound "load + one marks JSON `String`" replaced by "load + ≤ 8, constant in mark count" (C ruling, task 9, A2). Measured load 891 + 5 = 896 at 1 000 and 10 000 marks.
- **D-X2** Scope extensions approved by C: `crates/pernix-svc/src/purge.rs` (task 5, `reads.json` and `reads.json.*` known to purge), `crates/pernix-cli/src/run.rs` and `crates/pernix-cli/src/svc.rs` (task 6, `{th}` placeholder and route literal), `crates/pernix-engine/src/reads.rs` (task 9, `Reads::save` serializes directly).
- **D-X3** Render delta above the design estimate (section 3).
- **D-X4** R4.1 and R4.2 tests pin the literal 3 (= `pernix_rules::ROUND_CAP`), because `pernix-cli` and `pernix-daemon` do not depend on `pernix-rules`.
- **D-X5** design.md:205: `NewPost.title` generates `title?: string` (absent when none), not `string | null`.
- **D-X6** design.md:40: `Thread`, `ReviewRound` and `QaState` generate no TS files; they are not among the changed generated files.
- **D-X7** `reads.json` `baseline` is stored as i64 millis, not the ISO string in the design example (data dir only).
- **D-X8** F6 golden is `state_json_case_reviews_round_trip` in `crates/pernix-store/tests/format.rs`, not a line in `fixtures/lines.jsonl` (F6 lives in `state.json`).

### Open review candidates (no test)

None. RC1 and RC2 are pinned by tests (rows R2.17 and R6.1).

## 3. Render cost statement (RK2, design "Budgets", amendments A3)

Per-line marks cost, measured by task 9 (release, mixed doc per the design prototype note):

| Size | Without lines | With lines | Time delta | HTML delta | Design estimate |
|---|---|---|---|---|---|
| 64 KiB | 0.76 ms, 134 453 B | 1.71 ms, 245 326 B | +126 % | +82 % | +82 % time, +41 % HTML |
| 1 MiB | 13.8 ms, 2 148 372 B | 31.7 ms, 4 073 392 B | +129 % | +90 % | +77 % time, +44 % HTML |

The measured deltas (+126-129 % time, +82-90 % HTML) exceed the estimate the foreman accepted for RK2 (+77-82 % time, +41-44 % HTML). The measured doc renders faster without lines than the prototype doc did and carries more marks per byte. Absolute times stay inside every ceiling.

Earlier render and read budgets still hold:

| Budget | Source | Ceiling | Measured (task 9) |
|---|---|---|---|
| Item read (now with unread, human viewer, 214 events at read) | engine-api K18, api-gaps release ceiling | ≤ 5 ms | 0.43 ms; allocations human 896 == agent 896 |
| HTML render cache cap | engine-api markdown budget (RK2) | 4 MiB HTML per cached render | with lines a 1 MiB source yields 4 073 392 B, so sources above about 1 MiB exceed the cap and render per request (design estimate ~0.95 MiB; before this spec ~1.4 MiB). No cap change |
| Render with lines, 64 KiB | this spec | ≤ 3 ms | 1.71 ms |
| Render with lines, 1 MiB | this spec | ≤ 60 ms | 31.7 ms |
| Render without lines | this spec (R6.3) | unchanged | no code path change |

Debug ceilings stay 10x. No ceiling was raised.

## 4. Quiet-machine recheck

`unchanged_orca_steps_and_healthz_allocate_nothing` (`crates/pernix-daemon/tests/alloc.rs`), run alone with `--exact` by task 9: passed. Unchanged orca step x100 = 0 allocs, 0 reallocs; healthz body x100 = 0 allocs, 0 reallocs. The machine was not idle (load average about 6.5); the test passed regardless (A4).

## 5. Web seams for the later UI spec

| Req | Seam | Datum |
|---|---|---|
| R1 | `web/src/threads/title.ts` `titleOf` | `ThreadView.title` |
| R2 | none yet | `ThreadView.unread`, `PostView.unread`, `POST /api/items/{id}/threads/{th}/read` |
| R3 | `web/src/reports/model.ts` `roundRow` | `RoundView.findings` |
| R4 | `web/src/item/confirm.tsx` `capText` | `ReviewView.cap`, `QaView.cap` |
| R5 | `web/src/reports/QaCard.tsx` phase 1 | `QaView.caseReviews` |
| R6 | `web/src/annotate/blocks.ts` `parseBlocks` | add `data-sl` reading; `data-l` unchanged |

Text tables note (R5.9 refusal code, mark-read refusals, `unread` absent vs false, paragraph line-number safe rule): design.md "Text tables note for the web spec (api-switch / later UI spec)".

## 6. Foreman additions

- **O1 `BoardEntry.skips`** shipped: always emitted (`[]` when none), so an absent key means an older daemon. Test: `board_moves_equal_item_moves_per_viewer` (`crates/pernix-daemon/tests/board_moves.rs`, y-skip step, human and agent viewers) and the `Board` roundtrip literal (`crates/pernix-model/tests/wire_roundtrip.rs`). Board budgets still hold: 300-item body 321 661 B (≤ 400 000), 2 allocs, 0 reallocs.
- **O2 restore history op** left: the live event already exists (`report` frame `seal-restored`), and a history op needs a new `Op` union member and breaks the sealed history.
