# Requirement-to-test table: 2026-11-28-auto-merge-default

For the foreman PR verdict (ruling c). Requirements: [requirements.md](./requirements.md). Design table: [design.md](./design.md) "Requirement-to-test table". Every test name below was checked with `git grep` at HEAD `04c00f5` (branch `avataraps/spec-auto-merge-default`). None is `#[ignore]`d, `test.skip`ped or `.only`. Gates noted where a test runs only under a cfg or project:

- `crates/pernix-daemon/tests/logs.rs` is `#![cfg(unix)]` (macOS and Linux only).
- `crates/pernix-model/tests/ts.rs` is `#![cfg(feature = "ts")]` (runs in the all-features cargo step).
- `web/e2e/approvals.spec.ts` and `web/e2e/axe.spec.ts` Auto Merge tests run on both desktop and mobile projects (no skip on them).

## 1. Requirements to tests

| Criterion | Test(s) | File(s) | Note |
|---|---|---|---|
| R1.1 | `create_unset_or_explicit`; `create_auto_merge_bare_on_off_absent` (CLI absent); `Spec Auto Merge: Use default omits the field, On and Off send it (R5.3)` (web) | `crates/pernix-rules/tests/transitions.rs:613`; `crates/pernix-cli/tests/commands.rs:1299`; `web/src/form/state.test.ts:108` | |
| R1.2 | `create_unset_or_explicit`, `create_explicit_records_event` (D4) | `crates/pernix-rules/tests/transitions.rs:613`, `:633` | |
| R1.3 | `set_auto_merge_tri_state_history` | `crates/pernix-rules/tests/fields.rs:632` | |
| R1.4 | `auto_merge_is_human_only` (existing); `one_off_has_no_auto_fields` (existing) | `crates/pernix-rules/tests/fields.rs:310`, `:290` | Design named `spec_only_rejects_one_off`; that name does not exist. The SpecOnly check is the existing `one_off_has_no_auto_fields` |
| R1.5 | `edit_type_resets_to_unset`; `edit_type_events_carry_reset_fields` (existing, updated for F5) | `crates/pernix-rules/tests/fields.rs:648`, `:504` | As amended by DV4: to One-Off stores false |
| R1.6 | `auto_merge_three_states_byte_stable`; `auto_merge_unset_lww_conflict` | `crates/pernix-store/tests/roundtrip.rs:1592`; `crates/pernix-store/src/merge.rs:1020` (unit) | |
| R1.7 | `old_bodies_decode` (bool `on`, bool `autoMerge`, missing `on` refused per F4) | `crates/pernix-model/tests/wire_roundtrip.rs:1706` | |
| R2.1 | `auto_merge_default_off_set_and_restart` | `crates/pernix-engine/tests/settings.rs:255` | |
| R2.2 | `auto_merge_default_off_set_and_restart` (engine); `settings_auto_merge_read_and_set` (CLI); `card: set On sends one PUT and shows the new default (R6.1)` (UI) | `crates/pernix-engine/tests/settings.rs:255`; `crates/pernix-cli/tests/settings.rs:10`; `web/e2e/settings.spec.ts:33` | |
| R2.3 | `default_change_logged_and_stamped` (core: agent, System refused); `auto_merge_default_route_actors_and_body` (route) | `crates/pernix-engine/tests/settings.rs:346`; `crates/pernix-daemon/tests/settings.rs:48` | |
| R2.4 | `auto_merge_default_route_actors_and_body` | `crates/pernix-daemon/tests/settings.rs:48` | |
| R2.5 | `auto_merge_default_unreadable_is_off_file_kept`; `limit_default_set_and_restart` (existing, updated for G10) | `crates/pernix-engine/tests/settings.rs:321`; `crates/pernix-engine/tests/limit.rs:223` | Partial: off and file kept are asserted. The log line `pernixd: settings.json autoMergeDefault unreadable, using off` (`crates/pernix-engine/src/settings.rs:66`) is stderr only and no test asserts it |
| R2.6 | `default_change_logged_and_stamped` (stamps, no item history); `default_change_logged` (log line, F9); `shows the default, what it means and who changed it` (card) | `crates/pernix-engine/tests/settings.rs:346`; `crates/pernix-daemon/tests/logs.rs:128` (unix only); `web/src/system/AutoMergeDefault.test.tsx:91` | |
| R3.1 | `resolved_read_every_combination` | `crates/pernix-engine/tests/settings.rs:380` | Design named `tests/core.rs`; shipped in `tests/settings.rs` |
| R3.2 | `resolved_read_every_combination` | `crates/pernix-engine/tests/settings.rs:380` | |
| R3.3 | `cli_listener_has_no_setting_key`, `ui_listener_has_setting` | `crates/pernix-daemon/tests/routes.rs:466`, `:498` | |
| R3.4 | `merge_permission_follows_resolved`; `t14_follows_resolved_only` | `crates/pernix-rules/tests/flags.rs:482`; `crates/pernix-rules/tests/deps.rs:319` | |
| R3.5 | `default_change_rederives_and_resyncs_ui_only` (flags on unset items only, no item file write, resync on UI stream and on reconnect, nothing on watch); `default_change_reads_no_item_file` (F3); `default_flip_during_command_never_stale`; `item set to Use default shows the new default after the card change and a resync (R6.3)` (open web view) | `crates/pernix-daemon/tests/settings.rs:326`; `crates/pernix-engine/tests/settings.rs:557`, `:496`; `web/e2e/settings.spec.ts:46` | Name keeps "rederives" although F3 replaced the rederive with the `Derived.other` swap |
| R3.6 | `sealed_bytes_unchanged_on_default_change` | `crates/pernix-engine/tests/settings.rs:414` | |
| R4.1 | `t14_follows_resolved_only` | `crates/pernix-rules/tests/deps.rs:319` | Resolved on: only the other failing precondition remains, no MergePermission |
| R4.2 | `t14_follows_resolved_only`; `merge_permission_follows_resolved` | `crates/pernix-rules/tests/deps.rs:319`; `crates/pernix-rules/tests/flags.rs:482` | |
| R4.3 | `t14_follows_resolved_only` (failed set equals `CiGreen` plus MergePermission only when off) | `crates/pernix-rules/tests/deps.rs:319` | |
| R5.1 | `Spec set to Use default: button names what the default resolves to`; `Auto Merge menu` describe (`three radio rows, own value checked`, `row ${row} closes with ${on}`); `Auto Merge menu sends set-auto-merge on: ${on}, then the daemon's view`; e2e `Auto Merge menu sends On, Off and Use default and shows the daemon value` | `web/src/item/approvals.test.tsx:107`, `:186`, `:292`; `web/e2e/approvals.spec.ts:162` | |
| R5.2 | `read-only Use default: plain text with the resolved default (R5.2)`; e2e `read-only Spec item: Auto Merge as text with the resolved default` | `web/src/item/approvals.test.tsx:139`; `web/e2e/approvals.spec.ts:207` | |
| R5.3 | `Spec Auto Merge: Use default omits the field, On and Off send it (R5.3)`; `Auto Merge tri-state edit` describe (`unchanged sends nothing; each change sends set-auto-merge with its value`); e2e `Create Spec with Auto Merge On sends it; failed default read says Use default` | `web/src/form/state.test.ts:108`, `:233`, `:241`; `web/e2e/form-create.spec.ts:377` | Older daemon (settings 404) starts Off, see DV-G6 |
| R5.4 | `One-Off: Auto Merge as plain text, no control (R5.4)`; e2e `One-Off item: Approvals shows Auto Merge as text only` | `web/src/item/approvals.test.tsx:121`; `web/e2e/approvals.spec.ts:217` | No button; the row shows plain text "Off" |
| R5.5 | `form routes cap at 64593, /items/:id at 60801, /board at 41222`; `exits 1 naming entry over budget` (existing) | `web/scripts/check-size.test.mjs:307`, `:252` | Measured, not unit-tested: entry bytes are a `check-size` run recorded in the journal and commit bodies (40838 -> 40889 of 40960); growth asked and ruled by foreman msg_32a6c64e5e7c |
| R5.6 | `auto-merge: on, off and Use default (R5.6)` | `web/src/text/history.test.ts:158` | |
| R5.7 | `axe: Spec item Auto Merge menu open ${scheme}`, `axe: Spec item Auto Merge read-only ${scheme}`, `axe: create form Auto Merge group ${scheme}` (light, dark) | `web/e2e/axe.spec.ts:74`, `:85`, `:92` | "Every state" = settable (menu open) and read-only, both on a Use default item; own On/Off items are not scanned separately |
| R6.1 | `card: set On sends one PUT and shows the new default (R6.1)`; `set On: PUT, new value and text, success toast` | `web/e2e/settings.spec.ts:33`; `web/src/system/AutoMergeDefault.test.tsx:98` | Lazy chunk and entry bytes: measured by `check-size`, as R5.5 |
| R6.2 | `refusal: rule text and the old value kept (R6.2)`, `failure: toast and the old value kept (R6.2)`; `refused: rule text, old value kept`, `network failure: retried once, failure toast, old value kept` | `web/e2e/settings.spec.ts:68`, `:78`; `web/src/system/AutoMergeDefault.test.tsx:111`, `:118` | |
| R6.3 | `item set to Use default shows the new default after the card change and a resync (R6.3)` | `web/e2e/settings.spec.ts:46` | |
| R6.4 | `axe: System Auto Merge default card ${scheme}` (light, dark) | `web/e2e/axe.spec.ts:99` | |
| R7.1 | `every_cli_route_has_a_form` (existing, route count 34 -> 36); `settings_auto_merge_read_and_set` | `crates/pernix-cli/tests/parity.rs:24`; `crates/pernix-cli/tests/settings.rs:10` | |
| R7.2 | `item_auto_merge_tri_state` | `crates/pernix-cli/tests/commands.rs:1349` | |
| R7.3 | `create_auto_merge_bare_on_off_absent` | `crates/pernix-cli/tests/commands.rs:1299` | |
| R7.4 | `tests/unit/pernix-skill.test.mjs` (existing, e.g. `skill emitted for claude, opencode and agy`) | `tests/unit/pernix-skill.test.mjs:74` | No spec commit touches `src/pernix` (`git log 14c7713..HEAD --no-merges -- src/pernix` lists only main #38) |
| R8.1 | `legacy_false_without_event_loads_unset`; `legacy_decided_once`; `explicit_off_never_loads_unset` | `crates/pernix-store/tests/roundtrip.rs:1618`, `:1682`; `crates/pernix-store/tests/sync.rs:832` | |
| R8.2 | `sealed_and_one_off_not_converted` | `crates/pernix-store/tests/roundtrip.rs:1657` | |
| R8.3 | `legacy_rule_idempotent`; `legacy_decided_once` | `crates/pernix-store/tests/roundtrip.rs:1643`, `:1682` | |
| R8.4 | `resolved_identical_before_and_after_conversion` | `crates/pernix-store/tests/roundtrip.rs:1720` | |
| R9.1 | `tri_state_from_remote_loads` | `crates/pernix-store/tests/sync.rs:715` | The proof against base store code was `newer_auto_merge_from_remote_is_read_only` at c5faa6c (passed, D13a). Task 2 (d89cf50) renamed it and it now asserts the new code loads the items. No test at HEAD runs base store code; the base-code proof is that commit |
| R9.2 | none | | Not applicable: R9.1 passed, no `SCHEMA` bump (D13a), so `schema_two_marker_written_once` was never written |
| R9.3 | none | | Process step, not code: coordinator told the foreman before task 2 (journal 2026-11-28T12:17:05Z) |
| R10.1 | `protocol_is_4`; `protocol_3_and_4_refuse_each_other`; `protocol_3_daemon_refused`; `old_bodies_decode`, `auto_merge_default_wire` | `crates/pernix-api/src/lib.rs:769` (unit); `crates/pernix-cli/src/http.rs:391` (unit); `crates/pernix-cli/tests/transport.rs:432`; `crates/pernix-model/tests/wire_roundtrip.rs:1706`, `:1738` | PROTOCOL 3 -> 4 per DV3 |
| R10.2 | `no_drift` | `crates/pernix-model/tests/ts.rs:122` (feature `ts`) | Drift test proves the files equal the Rust output. "Same commit, at most 8 new files" is a commit rule, not tested: d89cf50 added 3 and changed 5 |
| R11.1 | `not_live`, `select_refuses_without_fake`, `executor_is_only_spawner`, `workflows_never_build_live_tests`; check-pm tests (e.g. `no npm or npx invocation in web/ or the workflows`) | `crates/pernix-svc/tests/tripwire.rs:12`, `:20`, `:41`, `:59`; `web/scripts/check-pm.test.mjs:24` | Scratch HOME, fakes, timeouts are the test harness setup, shown in evidence-local.md Method |
| NFR Perf 1 (allocation-free O(1), default in memory) | none | | By design: `Item::auto_merge_resolved` is `follows_default` plus `Option<bool>::unwrap_or` (D5, G12); the default lives in `Core.settings`, loaded at start. No allocation test covers it |
| NFR Perf 2 (no item file I/O on change, recompute unset only) | `default_change_reads_no_item_file` (F3); `default_change_rederives_and_resyncs_ui_only` | `crates/pernix-engine/tests/settings.rs:557`; `crates/pernix-daemon/tests/settings.rs:326` | Change recomputes nothing: it swaps precomputed `Derived.other` (see DV-F3) |
| NFR Sec 1 (H only, checked in daemon) | `default_change_logged_and_stamped` (core); `auto_merge_default_route_actors_and_body` (route) | `crates/pernix-engine/tests/settings.rs:346`; `crates/pernix-daemon/tests/settings.rs:48` | |
| NFR Sec 2 (bodies validated at route) | `auto_merge_default_route_actors_and_body` | `crates/pernix-daemon/tests/settings.rs:48` | |
| NFR Rel 1 (atomic write) | none | | By design: `settings::save` calls the existing `roots::write_atomic` (`crates/pernix-engine/src/settings.rs:89`), the same writer the limit used. No test interrupts a write |
| NFR Rel 2 (unreadable settings never block item reads) | `auto_merge_default_unreadable_is_off_file_kept` | `crates/pernix-engine/tests/settings.rs:321` | Partial: the core opens and reads off and the limit for each bad file. No item read is asserted in that test |

## 2. Tests the foreman and the reviews required by name

| Ask | Test(s) | File(s) |
|---|---|---|
| Foreman design ruling point 1 | `explicit_off_never_loads_unset` | `crates/pernix-store/tests/sync.rs:832` |
| Foreman design ruling point 1 | `legacy_decided_once` | `crates/pernix-store/tests/roundtrip.rs:1682` |
| Foreman Q3 ruling | `resolved_identical_before_and_after_conversion` | `crates/pernix-store/tests/roundtrip.rs:1720` |
| Foreman design ruling point 2 | `default_flip_during_command_never_stale` (seam `seam_after_save`, feature `seams` on via dev-dependency) | `crates/pernix-engine/tests/settings.rs:496` |
| Foreman Q9 ruling (axe light and dark) | the four `axe: ... ${scheme}` tests above, looped over `light` and `dark` (8 runs) | `web/e2e/axe.spec.ts:74`, `:85`, `:92`, `:99` |
| Foreman F2 ruling | `protocol_3_and_4_refuse_each_other`; also `protocol_3_daemon_refused`, `protocol_is_4` | `crates/pernix-cli/src/http.rs:391`; `crates/pernix-cli/tests/transport.rs:432`; `crates/pernix-api/src/lib.rs:769` |
| Review r1 F1 (pinned fingerprints) | `pinned_fingerprints` (`PIN_AM_ON`, `PIN_AM_OFF`, `PIN_AM_UNSET`, `PIN_CREATE_AM_ON`, `PIN_CREATE_AM_OFF`) | `crates/pernix-rules/tests/idempotency.rs:79` |
| Review r1 F3 | `default_change_reads_no_item_file` | `crates/pernix-engine/tests/settings.rs:557` |
| Review r1 F6 | `same_default_is_a_no_op` | `crates/pernix-engine/tests/settings.rs:578` |
| Review r1 F9 | `default_change_logged` | `crates/pernix-daemon/tests/logs.rs:128` (unix only) |
| Review r1 F10 | `default_flip_during_command_never_stale` (asserts the core lock is held at the save-to-derive point) | `crates/pernix-engine/tests/settings.rs:496` |
| Review r1 F13 | `save_keeps_unowned_keys` | `crates/pernix-engine/tests/settings.rs:605` |
| Review r2 G1 | `Auto Merge on a One-Off retyped to Spec (G1)` (`the field starts at Use default`, `Use default sends only edit-type; Off or On also sends set-auto-merge`); e2e `G1: One-Off retyped to Spec starts at Use default; Off sends set-auto-merge false` | `web/src/form/state.test.ts:255`; `web/e2e/form-edit.spec.ts:205` |
| Review r2 G3 | `cursor_before_resync_resyncs`; `default_change_rederives_and_resyncs_ui_only` (reconnect with a pre-flip Last-Event-ID) | `crates/pernix-engine/src/events.rs:448` (unit); `crates/pernix-daemon/tests/settings.rs:326` |
| Review r2 G6 | e2e `older daemon (settings 404): Spec offers no Use default, starts Off and sends it (G6)`; `One-Off body: planned, no quote, empty -> null, no approvals, Auto Merge false (G6)` | `web/e2e/form-create.spec.ts:400`; `web/src/form/state.test.ts:113` |
| Review r2 G10 | `limit_default_set_and_restart` (updated); `auto_merge_default_off_set_and_restart` (G10 loop) | `crates/pernix-engine/tests/limit.rs:223`; `crates/pernix-engine/tests/settings.rs:255` |

## 3. Deviations from requirement text and design text

| Id | Deviation | Ruling |
|---|---|---|
| DV1 | `ItemView` is in `crates/pernix-model/src/wire.rs`, not pernix-api | requirements DV1 |
| DV2 | CLI listener carries only resolved `autoMerge`; CLI reads the default via `pernix settings auto-merge` (K14 gap) | Q8 ruling, foreman msg_6c817e47989e |
| DV3 | R10.1: `PROTOCOL` 3 -> 4 instead of staying | foreman msg_69d1b9de0bd7 (review r1 F2) |
| DV4 | R1.5: EditType to One-Off stores false, to Spec stores unset, event only when the stored value changes | foreman msg_69d1b9de0bd7 (review r1 F5) |
| DV-F5 | D1, C2, C4 migrate: a One-Off always stores and writes `autoMerge: false` (create, type edit, migrate); only an unset Spec writes no key | foreman msg_69d1b9de0bd7 (F5) |
| DV-F3 | R3.5 and design D10/C4 "rederive": the default change swaps precomputed `Derived.other` flags (kept current on every flags write, liveness too) and reads no item; no rederive. Test name `default_change_rederives_and_resyncs_ui_only` kept | C, review r1 plan (journal 14:54, 15:31); design text amended |
| DV-F1 | Design C2 idem tags were None/false/true = 0/1/2; shipped keeps old bool bytes 0/1 and None = 2 | review r1 F1 (5101da5); design text amended |
| DV-F4 | R1.7 detail: `set-auto-merge` with a missing `on` is refused, `null` = Use default | review r1 F4 (48b7798) |
| DV-F6 | R2.6: setting the current value is a no-op (no write, restamp, log or resync); an unstored default set to off is stored without log or resync | review r1 F6 (0eb88d6) |
| DV-F7 | R5.1, R5.3 on an older daemon (no `autoMergeSetting`): item menu and edit form offer On and Off only, no Use default | review r1 F7 (4c738c4), coord 4 verify N3 |
| DV-F8 | Item menu rows and form options stay two lists pinned by a drift test, not a shared module (a shared module cost the entry 13 B) | C ruling O3 (journal 15:03) |
| DV-F14 | Wake on default change has no test (wake only reruns the scheduler, which does not read the default) | review r1 F14 (dcd6480) |
| DV-F16 | Design R3.5 test text names `Core.after_save_hook`; shipped hook is private, set by `seam_after_save()`. `settings::RANGE` renamed `LIMIT_RANGE` | review r1 F16 (0eb88d6) |
| DV-G3 | D10 addition: `EventLog` keeps a resync watermark; `since()` answers Resync for a cursor below it | review r2 G3 (c3025bd); design C4 amended 2dd3a4b |
| DV-G6 | R5.3 on an older daemon (settings GET 404): the Spec create form offers no Use default and starts Off, sending `autoMerge: false` | review r2 G6 (307e2ec), C plan journal 15:42 |
| DV-G10 | Design C4 first text: out-of-range `inProgressLimit` renamed the file; shipped reads it as absent with a log line and keeps the file (also a wrong type) | review r2 G10 (c3025bd); design D7 amended |
| DV-G14 | Review r2 G14, G15 not fixed (churn); G16 recorded as pre-existing in Closeout | C plan (journal 15:42) |
| DV-CLI-UTC | Design C6 text `changed 2026-11-28 12:00`: shipped prints `out::utc` (ISO 8601 UTC) | coord 3 deviation (fa60729 body), coord 3 APPROVE |
| DV-LOC | Test locations moved from the design table: `resolved_read_every_combination` in `crates/pernix-engine/tests/settings.rs` (not `tests/core.rs`); `default_change_logged` in `crates/pernix-daemon/tests/logs.rs`; `protocol_3_and_4_refuse_each_other` a unit test in `crates/pernix-cli/src/http.rs`; `spec_only_rejects_one_off` is the existing `one_off_has_no_auto_fields`; R6 unit tests in `web/src/system/AutoMergeDefault.test.tsx` | coord 3 deviation (fa60729 body), review r1 F9, F2 |
| DV-R9 | R9.1 probe `newer_auto_merge_from_remote_is_read_only` (c5faa6c) renamed `tri_state_from_remote_loads` in task 2 and now asserts the new code; R9.2 test never written (D13a) | tasks.md ruling foreman msg_f08caf9ed9ea, D13a reported journal 12:17:05 |
| DV-FILES | Files additions outside the tasks.md lists: `crates/pernix-engine/src/dag.rs`, `crates/pernix-daemon/tests/pr_data.rs`, `crates/pernix-daemon/tests/watch_perf.rs`, `web/e2e/fake/server.ts`, `web/e2e/form-create.spec.ts`, `web/src/form/submit.test.ts` (coord 2); `web/e2e/a11y.spec.ts`, `web/e2e/docs-lazy.spec.ts`, `web/src/form/page.test.tsx`, `web/src/client/http.test.ts`, `web/src/item/item.test.tsx` (coord 4); `docs/architecture/assignee-start.md` route row (fix r1 web) | C rulings (journal 12:24, 12:55, 13:39, 15:03; C msg_dec9f5e08234) |
| DV-CAPS | Route and chunk caps in `web/scripts/check-size.mjs` raised to measured values, including 5 routes outside the DQ2 list (/board, /needs-you, /project, ProjectPage, AssignTab); entry cap untouched | DQ2, C msg_22ee36e1b6ee, msg_bf63d101789e (journal 13:34, 13:44, 15:08, 15:56) |
| DV-ENTRY | RL4 expected about 120 B headroom and no entry growth beyond dep-list names; entry grew to 40895 accepted, final 40889 of 40960 (71 B remain) | foreman msg_32a6c64e5e7c (O1) |
| DV-PNPM | Web gates ran pnpm 12.18.0 read-only from the corepack cache (`node .../pnpm.mjs`), checksum checked before and after | foreman msg_82d4a3dc81da (O1) |
| DV-PRE | Pre-existing, unchanged: `pernix item create --type one-off --auto-merge on` stores false without a message (same as main `spec && auto_merge`) | narrow check ctx_a0aa0213b6e4 (journal 16:09), not changed |

## 4. Evidence

Local CI evidence: [evidence-local.md](./evidence-local.md). All 47 of 47 steps passed on the first run at `7123bc2` (macOS cargo, web, embed, Windows cross-clippy; Linux check and cargo in `ubuntu:24.04`). HEAD `04c00f5` adds only spec docs on top of `7123bc2`.
