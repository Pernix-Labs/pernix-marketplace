# Requirement-to-test table: 2026-11-29-auto-approve-default

For the foreman PR verdict. Requirements: [requirements.md](./requirements.md). Design table: [design.md](./design.md) "Requirement-to-test table" and "Safety paths". Every test name below was checked with `git grep` at HEAD `7e26f191` (branch `avataraps/spec-auto-approve-default`, tasks 1-4, the R2.5 log test and review rounds 1 and 2), line numbers included. None is `#[ignore]`d or `.only`. Gates noted where a test runs only under a cfg, feature or project:

- `crates/pernix-daemon/tests/logs.rs` is `#![cfg(unix)]` (macOS and Linux only).
- `crates/pernix-model/tests/ts.rs` is `#![cfg(feature = "ts")]` (runs in the all-features cargo step).
- `crates/pernix-engine/tests/settings.rs` race tests use the `seams` feature, on for tests through the crate's own dev-dependency (`crates/pernix-engine/Cargo.toml:27`).
- `web/e2e/approvals.spec.ts` "Auto Approve Use default (D15)": the two `desktop:` tests `test.skip(isMobile)` and the `mobile:` test `test.skip(!isMobile)` (`:170`, `:192`, `:207`), so each runs on one project. The other Auto Approve e2e and axe tests run on desktop and mobile.

## 1. Requirements to tests

| Criterion | Test(s) | File(s) | Note |
|---|---|---|---|
| R1.1 | `create_unset_or_explicit_auto_approve`; `create_auto_approve_value_none_absent` (CLI absent); `Spec Auto Approve: Use default sends null` (web); e2e `Create Spec: Auto Approve Use default stores unset` | `crates/pernix-rules/tests/transitions.rs:671`; `crates/pernix-cli/tests/commands.rs:1388`; `web/src/form/state.test.ts:198`; `web/e2e/form-create.spec.ts:378` | |
| R1.2 | `create_explicit_auto_approve_records_event` (D4) | `crates/pernix-rules/tests/transitions.rs:702` | |
| R1.3 | `create_explicit_values_human_only` (agent, System); `fm_create_explicit_values_refused` (FM, set and `[]`); `create_explicit_auto_values_refused_for_agent` (route) | `crates/pernix-rules/tests/transitions.rs:762`, `:798`; `crates/pernix-daemon/tests/routes.rs:629` | |
| R1.4 | `set_auto_approve_tri_state_history` | `crates/pernix-rules/tests/fields.rs:685` | |
| R1.5 | `auto_approve_is_human_only` (existing); `one_off_has_no_auto_fields` (existing) | `crates/pernix-rules/tests/fields.rs:328`, `:290` | |
| R1.6 | `edit_type_resets_auto_approve_to_unset` | `crates/pernix-rules/tests/fields.rs:703` | |
| R1.7 | `auto_approve_states_byte_stable` (unset, `[]`, one, all three); `auto_approve_unset_lww_conflict` | `crates/pernix-store/tests/roundtrip.rs:1851`; `crates/pernix-store/src/merge.rs:1044` (unit) | |
| R1.8 | `old_auto_approve_bodies_decode` (list `set`, list `autoApprove`, `null`, missing `set` refused) | `crates/pernix-model/tests/wire_roundtrip.rs:1779` | |
| R2.1 | `auto_approve_default_on_set_and_restart` | `crates/pernix-engine/tests/settings.rs:823` | |
| R2.2 | `auto_approve_default_on_set_and_restart` (engine); `settings_auto_approve_read_and_set` (CLI); `approve card: set On/Off, refuse, fail, live item update` (UI) | `crates/pernix-engine/tests/settings.rs:823`; `crates/pernix-cli/tests/settings.rs:59`; `web/e2e/settings.spec.ts:107` | |
| R2.3 | `approve_default_change_logged_and_stamped` (core); `auto_approve_default_route_actors_and_body` (route) | `crates/pernix-engine/tests/settings.rs:976`; `crates/pernix-daemon/tests/settings.rs:402` | |
| R2.4 | `auto_approve_default_route_actors_and_body` | `crates/pernix-daemon/tests/settings.rs:402` | |
| R2.5 | `auto_approve_default_unreadable_is_off_file_kept`; `approve_default_unreadable_logged` (log line, off, file bytes kept); `auto_approve_default_off_when_file_unreadable` (review F1, R2-1: not an object copied to `.bad-<ms>` and the Off marker written, off through a limit save and a restart; a file that cannot be read kept, off, nothing written); `auto_approve_default_off_when_marker_write_fails` (review R2-1: marker write fails, bad file kept, off after restart, a human set Off then On saves) | `crates/pernix-engine/tests/settings.rs:869`; `crates/pernix-daemon/tests/logs.rs:169` (unix only); `crates/pernix-engine/tests/settings.rs:911`, `:942` | |
| R2.6 | `approve_default_change_logged_and_stamped` (stamps, no item history); `same_approve_default_is_a_no_op`; `approve_default_change_logged` (log line); `shows the default and what it means` (card) | `crates/pernix-engine/tests/settings.rs:976`, `:1009`; `crates/pernix-daemon/tests/logs.rs:146` (unix only); `web/src/system/AutoMergeDefault.test.tsx:160` | |
| R2.7 | `save_keeps_unowned_keys` (extended for Auto Approve); `auto_approve_default_unreadable_is_off_file_kept` (limit and Auto Merge saves keep the bad bytes) | `crates/pernix-engine/tests/settings.rs:613`, `:869` | |
| R3.1 | `approve_resolved_every_combination` | `crates/pernix-engine/tests/settings.rs:1036` | |
| R3.2 | `approve_resolved_every_combination` | `crates/pernix-engine/tests/settings.rs:1036` | |
| R3.3 | `cli_listener_has_no_approve_setting_key`, `ui_listener_has_approve_setting` | `crates/pernix-daemon/tests/routes.rs:544`, `:580` | |
| R3.4 | `doc_flag_follows_resolved` (flags); `fm_approve_follows_resolved` (ApproveDoc, RequestChanges) | `crates/pernix-rules/tests/flags.rs:511`; `crates/pernix-rules/tests/docs.rs:447` | |
| R3.5 | `approve_default_change_swaps_flags_and_resyncs_ui_only`; `approve_default_change_reads_no_item_file`; `flag_sets_two_defaults_match_fresh_derive`; `both_defaults_flip_in_one_hold_match_fresh_derive`; e2e `approve card: set On/Off, refuse, fail, live item update` (open view) | `crates/pernix-daemon/tests/settings.rs:496`; `crates/pernix-engine/tests/settings.rs:1081`, `:1112`, `:1158`; `web/e2e/settings.spec.ts:107` | Also D10 proof a, section 2 |
| R3.6 | `sealed_bytes_unchanged_on_approve_default_change` | `crates/pernix-engine/tests/settings.rs:1202` | |
| R3.7 | `approve_default_flip_during_command_never_stale` (seam `seam_after_save`, feature `seams`) | `crates/pernix-engine/tests/settings.rs:1266` | |
| R4.1 | Safety paths, section 2 (one test per path) | see section 2 | Web paths assert the shown value in e2e |
| R4.2 | `Spec Auto Approve: Use default sends null`; `One-Off retyped to Spec starts Auto Approve at Use default` (unit and e2e); e2e `Create Spec: Choose documents starts from the default and sends the chosen set` | `web/src/form/state.test.ts:198`, `:240`; `web/e2e/form-edit.spec.ts:223`; `web/e2e/form-create.spec.ts:394` | |
| R4.3 | `fm_approve_follows_resolved` | `crates/pernix-rules/tests/docs.rs:447` | |
| R4.4 | `migrate_stores_no_own_auto_values` | `crates/pernix-engine/tests/migrate.rs:1490` | |
| R5.1 | `approved_doc_lock_on_resolved` | `crates/pernix-rules/tests/fields.rs:792` | |
| R5.2 | `approve_default_change_ignores_lock` | `crates/pernix-engine/tests/settings.rs:1232` | |
| R6.1 | `Auto Approve tri-state menu (D15)` describe (`one radio row, then three checkbox rows`, `unset: Use default checked, doc rows show what the default gives`, `picking a doc while unset starts from the resolved set`, `choosing Use default on an own set sends null`, `closing unchanged sends nothing`, `sheet offers Use default and Choose documents`); `Use default sends set-auto-approve set: null`; `approveText` `Use default names what the default gives`; e2e `desktop: picking a doc while on Use default starts from the resolved set`, `desktop: Use default sends set null and shows what the default gives`, `mobile: Use default and Choose documents in the sheet` | `web/src/item/approvals.test.tsx:276`, `:290`, `:305`, `:310`, `:317`, `:326`, `:336`, `:460`, `:257`; `web/e2e/approvals.spec.ts:165`, `:187`, `:202` | |
| R6.2 | `read-only Use default: plain text, no button (R6.2)`; `own docs in DocKind order, or None`; e2e `read-only Spec item: Auto Approve as text with the resolved default` | `web/src/item/approvals.test.tsx:265`, `:253`; `web/e2e/approvals.spec.ts:219` | |
| R6.3 | `Spec Auto Approve: Use default sends null`; `Auto Approve tri-state edit` describe (`fromView takes the item's own value, not the resolved one`, `unchanged sends nothing; null and [] differ; each change sends its value`); `One-Off retyped to Spec starts Auto Approve at Use default` (unit, e2e) | `web/src/form/state.test.ts:198`, `:213`, `:218`, `:240`; `web/e2e/form-edit.spec.ts:223` | |
| R6.4 | `one_off_has_no_auto_fields` (rules, existing); `One-Off: Auto Merge as plain text, no control (R5.4)` (no Auto Approve shown) | `crates/pernix-rules/tests/fields.rs:290`; `web/src/item/approvals.test.tsx:123` | |
| R6.5 | `older daemon without autoApproveSetting: no Use default row (R6.5)`; `older daemon without autoApproveSetting: the resolved list`; e2e `older daemon (auto-approve settings 404): no Use default, all three sent`; `older daemon: 404 read says to update pernixd, no control` (card) | `web/src/item/approvals.test.tsx:331`, `:261`; `web/e2e/form-create.spec.ts:421`; `web/src/system/AutoMergeDefault.test.tsx:191` | |
| R6.6 | `auto-approve: docs, none and Use default (R6.6)` | `web/src/text/history.test.ts:166` | |
| R6.7 | `form routes cap at 64939, /items/:id at 60801, /board at 41257`; `fails naming a form route over 64939` | `web/scripts/check-size.test.mjs:307`, `:340` | Measured, not unit-tested: entry 40926 of 40960 B (+3 net vs `7a300eb` 40923: task 2 +9, task 4 -6), accepted by foreman msg_1ee970d7f15e (48d407fd body). Control in the lazy `./approvals` chunk |
| R6.8 | `axe: Spec item Auto Approve menu open ${scheme}`, `axe: Spec item Auto Approve read-only ${scheme}`, `axe: create form Auto Approve group ${scheme}` (light, dark) | `web/e2e/axe.spec.ts:108`, `:120`, `:128` | |
| R7.1 | `shows the default and what it means`; `set Off: PUT, new value and text, success toast`; e2e `approve card: set On/Off, refuse, fail, live item update` | `web/src/system/AutoMergeDefault.test.tsx:160`, `:168`; `web/e2e/settings.spec.ts:107` | System chunk bytes measured, as R6.7 (SystemPage 9947 -> 10175, /system 50866 -> 51101) |
| R7.2 | `refused: rule text, old value kept`; `network failure: retried once, failure toast, old value kept` (Auto Approve card); e2e `approve card: ...` | `web/src/system/AutoMergeDefault.test.tsx:177`, `:184`; `web/e2e/settings.spec.ts:107` | |
| R7.3 | e2e `approve card: set On/Off, refuse, fail, live item update` | `web/e2e/settings.spec.ts:107` | One test covers R7.1-R7.3 |
| R7.4 | `axe: System Auto Approve default card ${scheme}` (light, dark) | `web/e2e/axe.spec.ts:139` | |
| R8.1 | `every_cli_route_has_a_form`; `stop_route_covered_by_daemon_stop_svc_row` and `routes_table_matches_router_source` (`ROUTES.len()` 42); `settings_auto_approve_read_and_set` | `crates/pernix-cli/tests/parity.rs:24`, `:73`; `crates/pernix-api/src/routes.rs:1376` (unit); `crates/pernix-cli/tests/settings.rs:59` | |
| R8.2 | `item_auto_approve_set_none_default` | `crates/pernix-cli/tests/commands.rs:1449` | |
| R8.3 | `create_auto_approve_value_none_absent` | `crates/pernix-cli/tests/commands.rs:1388` | |
| R8.4 | `skill emitted for claude, opencode and agy` (existing); `auto approve rule`, `foreman never edits human settings` (existing) | `tests/unit/pernix-skill.test.mjs:74`; `tests/unit/pernix-manuals.test.mjs:382`, `:391` | No spec commit touches `src/pernix`, `pernix/` or `tests/unit` (`git log 7a300eb..HEAD` on those paths is empty); see DV-SHADOW |
| R9.1 | `legacy_all_three_without_event_loads_unset`; `legacy_retype_event_does_not_back`; `legacy_event_to_must_be_all_three` (review F2: the latest non-type-change `auto-approve` event must set all three) | `crates/pernix-store/tests/roundtrip.rs:1883`, `:1898`, `:1925` | |
| R9.2 | `sealed_and_terminal_not_converted` | `crates/pernix-store/tests/roundtrip.rs:1982` | |
| R9.3 | `legacy_approve_rule_idempotent`; `legacy_approve_decided_once` | `crates/pernix-store/tests/roundtrip.rs:1962`, `:2046` | |
| R9.4 | `approve_resolved_identical_before_and_after_conversion` | `crates/pernix-store/tests/roundtrip.rs:2090` | |
| R10.1 | `approve_tri_state_from_remote_loads` | `crates/pernix-store/tests/sync.rs:1076` | The proof against base store code was `newer_auto_approve_from_remote_is_read_only` at 44e44f06 (`crates/pernix-store/tests/sync.rs:1060` there, passed, D18). Task 2 (95149bc3) renamed it; it now asserts the new code loads the items. No test at HEAD runs base store code; the base-code proof is that commit |
| R10.2 | none | | Not applicable: R10.1 passed, no `SCHEMA` bump (D18), so `schema_two_marker_written_once` was never written |
| R10.3 | none | | Process step, not code: probe result reported before task 2 (44e44f06 body; tasks.md foreman msg_25cbbe561895 "probe result before task 2") |
| R11.1 | `protocol_is_5`; `protocol_4_and_5_refuse_each_other`; `protocol_4_daemon_refused`; `old_auto_approve_bodies_decode`, `auto_approve_default_wire` | `crates/pernix-api/src/lib.rs:776` (unit); `crates/pernix-cli/src/http.rs:391` (unit); `crates/pernix-cli/tests/transport.rs:432`; `crates/pernix-model/tests/wire_roundtrip.rs:1779`, `:1819` | `PROTOCOL` 5 at `crates/pernix-api/src/lib.rs:46`, `crates/pernix-cli/src/conn.rs:12` |
| R11.2 | `no_drift`; `generated_types_additive` | `crates/pernix-model/tests/ts.rs:129`, `:348` (feature `ts`) | "Same commit, at most 8 new files" is a commit rule, not tested: 95149bc3 added 3 and changed 5 |
| R12.1 | `not_live`, `select_refuses_without_fake`, `executor_is_only_spawner`, `workflows_never_build_live_tests`; `no npm or npx invocation in web/ or the workflows` | `crates/pernix-svc/tests/tripwire.rs:12`, `:20`, `:41`, `:59`; `web/scripts/check-pm.test.mjs:24` | Scratch HOME, fakes, timeouts are harness setup, shown by the evidence run (section 4) |
| R13.1 | `create_explicit_values_human_only` (agent, System, `autoMerge` true/false); `fm_create_explicit_values_refused`; `create_explicit_auto_values_refused_for_agent` (route, agent and System) | `crates/pernix-rules/tests/transitions.rs:762`, `:798`; `crates/pernix-daemon/tests/routes.rs:629` | DV1 |
| R13.2 | `create_explicit_values_human_only` (H accepted, absent accepted for all); `fm_create_without_values_stores_unset` | `crates/pernix-rules/tests/transitions.rs:762`, `:821` | |
| R13.3 | `fm_edit_type_stores_no_own_value` (FM, both directions); `fm_edit_type_refused_over_own_value` (review F3, R2-3: FM Spec to One-Off over an own value refused `HumanOnly { SetAutoApprove }` or `HumanOnly { SetAutoMerge }`, per field) | `crates/pernix-rules/tests/fields.rs:733`, `:758` | DV-F3 |
| R13.4 | `migrate_stores_no_own_auto_values` | `crates/pernix-engine/tests/migrate.rs:1490` | |
| NFR Arch 1 (one resolution function, rules pure) | none | | By design: `Item::auto_approve_resolved` beside `auto_merge_resolved`; default through required `Board::auto_approve_default` (D6), so a missed board does not compile. Exercised by `approve_resolved_every_combination` (`crates/pernix-engine/tests/settings.rs:1036`) |
| NFR Arch 2 (storage in `settings.rs`) | `auto_approve_default_on_set_and_restart`; `save_keeps_unowned_keys` | `crates/pernix-engine/tests/settings.rs:823`, `:613` | |
| NFR Perf 1 (allocation-free O(1), default in memory) | none | | By design: `Option<DocSet>::unwrap_or` on a `Copy` set (D5). No allocation test covers it |
| NFR Perf 2 (no item file I/O on change) | `approve_default_change_reads_no_item_file`; `approve_default_change_swaps_flags_and_resyncs_ui_only` | `crates/pernix-engine/tests/settings.rs:1081`; `crates/pernix-daemon/tests/settings.rs:496` | Change swaps precomputed flag sets (D10) |
| NFR Sec 1 (H only in the daemon; create explicit values H only) | `approve_default_change_logged_and_stamped`; `auto_approve_default_route_actors_and_body`; `create_explicit_values_human_only`; `create_explicit_auto_values_refused_for_agent` | `crates/pernix-engine/tests/settings.rs:976`; `crates/pernix-daemon/tests/settings.rs:402`; `crates/pernix-rules/tests/transitions.rs:762`; `crates/pernix-daemon/tests/routes.rs:629` | |
| NFR Sec 2 (bodies validated at route) | `auto_approve_default_route_actors_and_body`; e2e fake `auto-approve default: GET, PUT sets it and unset Spec views resolve against it, bad body 400` | `crates/pernix-daemon/tests/settings.rs:402`; `web/e2e/fake.spec.ts:1097` | The e2e test checks the fake, not the daemon |
| NFR Rel 1 (atomic write) | none | | By design: `settings::save` calls the existing `write_atomic`. No test interrupts a write |
| NFR Rel 2 (unreadable never blocks item reads, reads off) | `auto_approve_default_unreadable_is_off_file_kept` | `crates/pernix-engine/tests/settings.rs:869` | Partial: off asserted; no item read asserted in that test |
| NFR Usab 1 (Use default shows what it gives) | `Use default names what the default gives`; `unset: Use default checked, doc rows show what the default gives` | `web/src/item/approvals.test.tsx:257`, `:305` | |
| NFR Usab 2 (text tone) | none | | Review step, not code |

## 2. Tests the foreman and the design required by name

| Ask | Test(s) | File(s) |
|---|---|---|
| D10 proof a (foreman msg_3217dafcb2ae): #39 flip tests unchanged and green | `default_flip_during_command_never_stale`, `default_change_reads_no_item_file`, `same_default_is_a_no_op`, `sealed_bytes_unchanged_on_default_change`, `default_change_logged_and_stamped`; `default_change_rederives_and_resyncs_ui_only` | `crates/pernix-engine/tests/settings.rs:504`, `:565`, `:586`, `:421`, `:353`; `crates/pernix-daemon/tests/settings.rs:327` |
| D10 proof b (foreman msg_3217dafcb2ae) | `both_defaults_flip_in_one_hold_match_fresh_derive` | `crates/pernix-engine/tests/settings.rs:1158` |
| D10 flip sequences | `flag_sets_two_defaults_match_fresh_derive` | `crates/pernix-engine/tests/settings.rs:1112` |
| FM create (foreman design point 3, D12) | `fm_create_explicit_values_refused`; `fm_create_without_values_stores_unset` | `crates/pernix-rules/tests/transitions.rs:798`, `:821` |
| Q3 identity (R9.4) | `approve_resolved_identical_before_and_after_conversion` | `crates/pernix-store/tests/roundtrip.rs:2090` |
| Protocol (Q1, D19) | `protocol_is_5`; `protocol_4_and_5_refuse_each_other`; `protocol_4_daemon_refused` | `crates/pernix-api/src/lib.rs:776`; `crates/pernix-cli/src/http.rs:391`; `crates/pernix-cli/tests/transport.rs:432` |
| Probe (Q2, D18) | `newer_auto_approve_from_remote_is_read_only` at 44e44f06, renamed `approve_tri_state_from_remote_loads` | `crates/pernix-store/tests/sync.rs:1076` (HEAD) |
| Parity counter (foreman design point 1) | `stop_route_covered_by_daemon_stop_svc_row`, `routes_table_matches_router_source` (`ROUTES.len()` 42) | `crates/pernix-cli/tests/parity.rs:73`; `crates/pernix-api/src/routes.rs:1376` |
| Idempotency pins (C2) | `pinned_fingerprints` (`PIN_AA_ALL`, `PIN_AA_NONE`, `PIN_AA_UNSET`) | `crates/pernix-rules/tests/idempotency.rs:79` |
| Safety path: web create, untouched | `Spec Auto Approve: Use default sends null`; e2e `Create Spec: Auto Approve Use default stores unset` | `web/src/form/state.test.ts:198`; `web/e2e/form-create.spec.ts:378` |
| Safety path: web retype One-Off -> Spec | `One-Off retyped to Spec starts Auto Approve at Use default` (unit, e2e) | `web/src/form/state.test.ts:240`; `web/e2e/form-edit.spec.ts:223` |
| Safety path: CLI create | `create_auto_approve_value_none_absent` | `crates/pernix-cli/tests/commands.rs:1388` |
| Safety path: CLI `item edit --type spec` | `edit_type_to_spec_stores_unset` | `crates/pernix-cli/tests/commands.rs:1432` |
| Safety path: API create H / agent / System | `create_explicit_values_human_only`; `create_explicit_auto_values_refused_for_agent` | `crates/pernix-rules/tests/transitions.rs:762`; `crates/pernix-daemon/tests/routes.rs:629` |
| Safety path: API `edit-type` by FM | `fm_edit_type_stores_no_own_value`; `fm_edit_type_refused_over_own_value` (R4.1, review F3) | `crates/pernix-rules/tests/fields.rs:733`, `:758` |
| Safety path: migrate | `migrate_stores_no_own_auto_values` | `crates/pernix-engine/tests/migrate.rs:1490` |
| Safety path: sync of older-daemon create / retype | `older_daemon_all_three_loads_unset` | `crates/pernix-store/tests/roundtrip.rs:2145` |
| Web G1 class drift pin | `item menu row and form option cannot drift`; `null and [] are distinct values` | `web/src/item/approvals.test.tsx:271`, `:357` |

## 3. Deviations from requirement text and design text

| Id | Deviation | Ruling |
|---|---|---|
| DV1 | R13: a non-human Spec create with an explicit `autoMerge` value is refused `HumanOnly { SetAutoMerge }`; the only Auto Merge behaviour change | requirements DV1, foreman msg_090b8629391e (Q8) |
| DV-SHADOW | Design C2 `may_approve(item, doc, by, action, default)`: shipped keeps the shape but `may_approve` takes a private `Approve { auto_approve }` view of the resolved set, bound as `item` at the call sites (`crates/pernix-rules/src/docs.rs`), so the unedited `tests/unit/pernix-manuals.test.mjs` role-table GUARDS regex still matches | C ruling (95149bc3 body) |
| DV-FIXTURE | Shared rules test fixture (`crates/pernix-rules/tests/support/mod.rs`) stores a Spec as unset instead of all three: the D3 load rule converts an unbacked all-three set, which broke `crates/pernix-store/tests/bootstrap.rs` round trips; `bootstrap.rs` passes unedited and resolves the same set | C approved (95149bc3 body) |
| DV-SL5 | SL5 as shipped: a Spec explicitly created with all three docs before upgrade (no event) converts to unset (D3), tested by `legacy_all_three_without_event_loads_unset` | requirements SL5 (Q3 ruling); stated limit, no code change |
| DV-FILES | Files edited outside the task lists, mechanical only: `crates/pernix-engine/tests/board.rs` (`auto_approve_default: true` in an `IndexBoard` literal, compile-forced), `crates/pernix-cli/tests/project.rs` (stub `/healthz` protocol 4 -> 5), `web/e2e/fake/server.ts` (`b.set ?? all three` for the nullable set) in task 2; `web/src/client/http.test.ts` (two route pins its every-route test requires) in task 4 | C approved (95149bc3, 48d407fd bodies) |
| DV-PROBE | R10.1 probe `newer_auto_approve_from_remote_is_read_only` (44e44f06) renamed `approve_tri_state_from_remote_loads` in task 2 and now asserts the new code loads; R10.2 test never written (probe passed) | design R10.1 row ("later renamed"), D18 |
| DV-ENTRY | RL4 / design "Web bytes" target entry delta 0 B: entry ended at 40926 of 40960 B, +3 net vs `7a300eb` 40923 (task 2 +9, task 4 -6) | foreman msg_1ee970d7f15e ("entry 40926 of 40960 B (+3 net vs 7a300eb) accepted") |
| DV-CAPS | Route and chunk caps in `web/scripts/check-size.mjs` raised to measured values, including routes and chunks outside the design list (/board, /needs-you, /project, ProjectPage, AssignTab): /board 41253 -> 41257, /items/new 64632 -> 64939, /items/:id/edit 64632 -> 64939, /needs-you 47207 -> 47210, /project 48163 -> 48172, /system 50866 -> 51101, FormPage 23709 -> 24013, approvals 3095 -> 3282, ProjectPage 7242 -> 7246, SystemPage 9947 -> 10175, AssignTab 9496 -> 9555; entry cap untouched | C decision under the human size ruling, msg_1f7e72ef11f0 (48d407fd body) |
| DV-FMT | Task 4 prep commit e7de588d: whitespace-only biome format of `web/src/text/history.ts` and its test, left unformatted by task 2 | task 4 (e7de588d body) |
| DV-NAMES | Design table R6.1-R6.6 and R7.1-R7.3 rows give summaries, not test names; shipped names are listed in section 1. R7 unit tests live in `web/src/system/AutoMergeDefault.test.tsx` (shared `DefaultCard`, D17) | none needed; every design-named Rust test exists at HEAD under its design name |
| DV-F3 | Review F3: a non-human Spec to One-Off retype over an own Auto Approve value is refused `HumanOnly { SetAutoApprove }`, over an own Auto Merge value alone `HumanOnly { SetAutoMerge }` (R2-3); One-Off to Spec by FM stays allowed and stores unset. Review-driven, not in requirement or design text. `fm_edit_type_stores_no_own_value` fixture starts from both unset | foreman msg_d7b1c0f40261 (9bd5183f body) |
| DV-F1 | Review F1, R2-1: a `settings.json` that is not a JSON object is copied to `.bad-<ms>` and overwritten with the Off marker `{"autoApproveDefault":{"on":false}}` (design kept a rename with no write); a failed write leaves the bad file, so restarts stay Off; a file that cannot be read stays and reads Off with no write. `limit_default_set_and_restart` (`crates/pernix-engine/tests/limit.rs:223`) and `auto_merge_default_unreadable_is_off_file_kept` (`crates/pernix-engine/tests/settings.rs:324`) now expect the marker where they expected no file | review round 1 and 2 (2f1cc9cc, 2e4f21b2 bodies) |
| DV-F8 | Review F8: generated `CreateItem.autoApprove` is optional (`ts(optional = nullable)`, `serde(default)`, as `autoMerge`); `generated_types_additive` allowlists the required-to-optional change | review round 1 (1bad6f76 body) |
| DV-R2-3 | Review round 2 R2-3: a retype refusal over an own value names the field's action, `HumanOnly { SetAutoApprove }` or `HumanOnly { SetAutoMerge }`, tested by `fm_edit_type_refused_over_own_value` (`crates/pernix-rules/tests/fields.rs:758`) | review round 2 (7e26f191 body) |
| DV-R2-2 | Review round 2 R2-2, not fixed: a base-created Spec whose own set is a strict subset with no event loads as own; R9.1 sanctions this, and it is indistinguishable from a human create | review round 2, stated limit, no code change |
| DV-R2-4 | Review round 2 R2-4, not fixed: a mixed-version LWW merge logs the Auto Approve docs in the `lww` event although both sides resolve equal; history noise only | review round 2, stated limit, no code change |

## 4. Evidence

pending: coordinator evidence run. `evidence-local.md` does not exist at HEAD `7e26f191`.

Entry bundle: entry 40926 of 40960 B, +3 net vs `7a300eb`, accepted by foreman msg_1ee970d7f15e.
