# CI evidence: Windows green

**Spec ID:** 2026-11-30-windows-green

## Security check (design Error Handling 1)

No possible security defect in the diag dump (run 46366698824, job 141673963024):
- Every ACE of pipe, data dir, file `f` and file `t` (`cli.token`) has `user=true` (`EqualSid` against the token user SID).
- Pipe and data dir DACLs are present and protected.
- Files `f` and `t` DACLs are present, not protected, and hold only one inherited (`ID`) ACE for the user SID. Design D4 expects this for child files.
- The runner user is `runneradmin`, RID 500, which SDDL renders as `LA`. That explains F3: the SDDL text match fails, and the access itself is owner-only.

## Ledger

| # | run_id | branch | sha | trigger | purpose |
|---|---|---|---|---|---|
| 1 | 46366698824 | D `avataraps/spec-windows-green-diag` | `7647b2c9` | push | diag: U1-U9, ACE dump, dist both Windows targets |
| 2 | 46388518571 | S `avataraps/spec-windows-green` | `251fc941` | push | tasks 1, 3, 4, 6, 14, 15, 18-22: Linux, macOS, Windows signal |
| 3 | 46397413969 | S `avataraps/spec-windows-green` | `34cb2f33` | push | tasks 10-13, 16, 17 product-class fixes, `limit.spec.ts:62`, Windows e2e (also carries `bb13ff8c` fmt fix) |
| 4 | 46406330752 | D `avataraps/spec-windows-green-diag` | `00179b9d` (merge of S `3855c467` into D `7647b2c9`) | push | discovery: every Windows step after fixes (task 24) |
| 5 | 46420070342 | S `avataraps/spec-windows-green` | `1ef390d5` | push | final head before PR, all three OS (task 9) |
| 6 | 46433137741 | S `avataraps/spec-windows-green` | `fc8c4775` | push | PR head, all three OS |
| 7 | 46433153820 | S `avataraps/spec-windows-green` | `fc8c4775` | pull_request | PR-head evidence run (closeout) |

Total Build pipeline runs used: 7 of 15 (rows 1-7). No rerun was made.

Run 6 (push) failed B5 (`perf.spec.ts`, long tasks per drag `[1,0,0,0,0]`, the known hosted macOS cold-first-drag flake). Its `cargo (macos-15)` job was not acquired by a runner (capacity). Run 7 (pull_request) is superseded by the next push (the B5 warm-up drag commit, foreman msg_d6b3b8ec3416), which starts runs 8 and 9.

Run 5 jobs (conclusion `success`, 2026-11-30 12:35Z-13:47Z). No artifacts (no e2e failure, so the task 14 upload did not fire).

| job | job_id | conclusion | result |
|---|---|---|---|
| check | 141852642286 | success | |
| cargo (ubuntu-24.04) | 141852642356 | success | |
| cargo (macos-15) | 141852642350 | success | |
| cargo (windows-2025) | 141852642174 | success | `cargo test --workspace --locked`: 183 `test result` lines, 1955 passed, 0 failed, 3 ignored. Soak `test soak ... ok`. `--all-features`: 184 lines, 1981 passed, 0 failed, 5 ignored. `pernix-orca --all-features`: 17 lines, 268 passed, 0 failed. Deny `advisories ok, bans ok, licenses ok`, `bans ok`, `bans ok` |
| web (ubuntu-24.04) | 141852641707 | success | vitest 90 files, 1415 passed; e2e 1392 passed, 94 skipped, 0 flaky |
| web (macos-15) | 141852642201 | success | vitest 90 files, 1415 passed; e2e 1392 passed, 94 skipped, 0 flaky |
| web (windows-2025) | 141852642199 | success | vitest 90 files, 1415 passed; e2e 1392 passed, 94 skipped, 0 flaky |
| embed (ubuntu-24.04) | 141852642193 | success | |
| embed (macos-15) | 141852642268 | success | |
| embed (windows-2025) | 141852642470 | success | `e2e:daemon` 12 passed, 1 skipped |

Run 5 failures: none. In run 5, `limit.spec.ts:62` and `:108`, `system.spec.ts:289` and `filters.spec.ts:218` passed on all three web jobs with no flaky retry.

Final PR-head run (pull_request): <filled at closeout>

Run 2 jobs (conclusion `failure`). No test-results artifact was uploaded (the run has no artifacts).

| job | job_id | conclusion | failed step | result |
|---|---|---|---|---|
| check | 141744825000 | success | none | |
| cargo (ubuntu-24.04) | 141744825548 | failure | `cargo fmt --all --check` | clippy, test, soak and deny skipped |
| cargo (macos-15) | 141744825492 | failure | `cargo fmt --all --check` | clippy, test, soak and deny skipped |
| cargo (windows-2025) | 141744825476 | failure | `cargo fmt --all --check` | clippy, test, soak and deny skipped |
| web (ubuntu-24.04) | 141744825605 | success | none | vitest 1415 passed; e2e 1392 passed, 94 skipped |
| web (macos-15) | 141744825526 | success | none | vitest 1415 passed; e2e 1392 passed, 94 skipped |
| web (windows-2025) | 141744825410 | success | none | vitest 1415 passed; e2e 1392 passed, 94 skipped |
| embed (ubuntu-24.04) | 141744825547 | success | none | |
| embed (macos-15) | 141744825509 | success | none | |
| embed (windows-2025) | 141744825697 | success | none | `e2e:daemon` 12 passed, 1 skipped |

Run 2 failures. All three come from one cause, the same in every OS.

| job | job_id | step | file | error | cause |
|---|---|---|---|---|---|
| cargo (all three) | 141744825548, 141744825492, 141744825476 | `cargo fmt --all --check` | `crates/pernix-cli/tests/system.rs:295` (task 18), `crates/pernix-daemon/tests/install_dir.rs:39` (task 4) | `Diff in ...` with exit code 1 | test: rustfmt was not run on the task commits. Fixed after this run by `bb13ff8c`, which was not pushed |

Run 2 flags:
- R8.2: `pipe_dacl_is_owner_only` and `dir_dacl_is_owner_only_and_inherited` did not run, because `cargo test` was skipped in `cargo (windows-2025)` (job 141744825476). R1 is still open, and nothing showed a foreign SID or an unprotected DACL (R1.5).
- R6.3: Linux and macOS cargo did not reach tests. No web or embed regression showed on Linux or macOS.
- `web (macos-15)` `filters.spec.ts:218` passed: no failure and no flaky retry in e2e (job 141744825526).
- `web (ubuntu-24.04)` e2e passed with 0 failed and 0 did not run, so `limit.spec.ts:108` passed (job 141744825605).
- `embed (windows-2025)` `e2e:daemon` passed with 12 passed and 1 skipped (R3.4, job 141744825697).
- `web (windows-2025)` passed: the F4 `blocks.test.ts` and `system.spec.ts:402` failures from run 1 are gone (job 141744825410).
- Open on Windows: every U1/U3/U4 cargo row from run 1 is still unverified.

Run 3 jobs (conclusion `failure`). No test-results artifact was uploaded (the run has no artifacts).

| job | job_id | conclusion | failed step | result |
|---|---|---|---|---|
| check | 141774849060 | success | none | |
| cargo (ubuntu-24.04) | 141774849783 | success | none | |
| cargo (macos-15) | 141774849502 | success | none | |
| cargo (windows-2025) | 141774849659 | failure | `cargo test --workspace --locked` | fmt and all 5 clippy steps passed. `cargo test` stopped after `pernix-cli --test migrate` (no `--no-fail-fast`). Soak, `--all-features` test, `pernix-orca --all-features` test and deny skipped |
| web (ubuntu-24.04) | 141774849561 | success | none | e2e 1392 passed, 94 skipped, 0 flaky |
| web (macos-15) | 141774849391 | success | none | e2e 1392 passed, 94 skipped, 0 flaky |
| web (windows-2025) | 141774849657 | success | none | e2e 1392 passed, 94 skipped, 0 flaky |
| embed (ubuntu-24.04) | 141774849592 | success | none | |
| embed (macos-15) | 141774849559 | success | none | |
| embed (windows-2025) | 141774849588 | success | none | `e2e:daemon` 12 passed, 1 skipped |

Run 3 product-class results, `cargo (windows-2025)` (job 141774849659):
- Task 11, `pernix-cli --test alloc`: `test result: ok. 5 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 80.01s` (`hot_path_allocations ... ok`, `hot_path_uncaptured ... ignored, run by hot_path_allocations without output capture`).
- Task 10, `pernix-cli --test migrate`: `test result: FAILED. 31 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 59.94s`. The 25 run 1 tests with `internal: unexpected response from pernixd` all passed, and so did `missing_source_exits_5` and `orca_on_path_never_run`. The 2 failures are new and test class (table below).
- Task 12, `pernix-engine --test journal` `failed_append_cut_back`: did not run on Windows. Cargo stopped at the failing `pernix-cli --test migrate` target. It passed on ubuntu (job 141774849783) and macOS (job 141774849502).
- Task 13, `pernix-svc` `capture::tests`: did not run on Windows, for the same reason. All 5 (`control_char_dirs_skipped`, `defaults_dropped_and_none`, `order_dedupe_defaults`, `relative_dirs_and_windows_ignored`, `same_output_with_agent_env`) passed on ubuntu and macOS.
- R1: `listen::win::tests::pipe_dacl_is_owner_only ... ok` and `listen::win::tests::dir_dacl_is_owner_only_and_inherited ... ok` (`pernix-api --lib` `test result: ok. 93 passed`).

Run 3 failures. These are the only failures on any OS.

| job | job_id | step | test | error line | cause |
|---|---|---|---|---|---|
| cargo (windows-2025) | 141774849659 | `cargo test --workspace --locked` | `pernix-cli --test migrate` `project_dry_run_writes_nothing` | `migrate.rs:1292` left `["project charter created (plan.md:7-10)"]`, right also has `project ruling created (plan.md:14)` and `(plan.md:16)`; report ends `rulings 0 created` | test: `tests/fixtures/migrate/` is not under an `eol=lf` rule in `.gitattributes`, so `plan.md` checks out CRLF and `human_rulings` (`migrate.rs:1242`) `replace` on `"## Standing rulings\n\n..."` matches nothing |
| cargo (windows-2025) | 141774849659 | `cargo test --workspace --locked` | `pernix-cli --test migrate` `project_migrate_target_project_and_skips_kept` | `migrate.rs:1381` left `[]`, right `["Remote branches stay.", "Tests use scratch directories only.\n  Continued."]` | test: same CRLF fixture and `human_rulings` replace |

Run 3 flags:
- Not run on Windows in run 3: every `cargo test` target after `pernix-cli --test migrate`, including the rest of `pernix-cli` (e.g. `system`), `pernix-daemon` (e.g. `actors`), `pernix-engine` (`journal`, `limit`, `liveness`, `migrate`, `project`), `pernix-orca` (`bell`), `pernix-svc` (`capture::tests`) and `xtask`. Their run 1 rows are still unverified on Windows, and so are U2, U3, U4 and U5.
- Task 16: `limit.spec.ts:62` passed on all three web jobs, with no flaky retry.
- Task 17: `web (windows-2025)` passed, with 0 failed and 0 did not run, so `system.spec.ts:402` passed and the run 1 "16 did not run" is gone (job 141774849657).

Run 4 (D, task 24). D's tree is S `3855c467` plus only D's `build.yml` diag edits (`git diff 3855c467 00179b9d --stat`: `build.yml` only). `ace_dump` and its step were dropped: D's test needs a `Result`-returning `dacl_of` and a `dump` helper, so it does not compile over S's walker with name changes alone (R1 passed in run 3). `support/mod.rs` and `listen.rs` are S's files. The run conclusion is `success` only because of `continue-on-error`. The step outcomes below come from the job logs (no `##[error]` line in any job).

| job | job_id | conclusion | step outcomes |
|---|---|---|---|
| cargo (windows-2025) | 141805523482 | success | fmt, 5 clippy steps, `whoami /user`, U1, U2, U3, U4, U5 all passed |
| web (windows-2025) | 141805523952 | success | `pnpm test` 90 files, 1415 passed; build and `e2e:install` passed; e2e 1392 passed, 94 skipped, 0 flaky |
| embed (windows-2025) | 141805524001 | success | `e2e:daemon` 12 passed, 1 skipped |
| dist (x86_64-pc-windows-msvc) | 141805523915 | success | passed (section Dist) |
| dist (aarch64-pc-windows-msvc) | 141805524141 | success | passed (section Dist) |

Run 4 failures: none. Every `test result` line in the cargo job is `ok` with `0 failed`.

Run 4 U results, `cargo (windows-2025)` (job 141805523482):
- U1 `cargo test --workspace --locked --no-fail-fast`: 183 targets, 1955 passed, 0 failed, 3 ignored.
- U2 `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak`: `test soak ... ok`, `test result: ok. 1 passed; 0 failed`.
- U3 `cargo test --workspace --all-features --locked --no-fail-fast`: 184 targets, 1981 passed, 0 failed, 5 ignored.
- U4 `cargo test -p pernix-orca --all-features --locked --no-fail-fast`: 17 targets, 268 passed, 0 failed.
- U5 `cargo deny` (3 commands): `advisories ok, bans ok, licenses ok`, `bans ok`, `bans ok`; `syn` duplicate warning only.
- `whoami /user`: `runnervmop6rv\runneradmin S-1-5-21-2315611937-1800655502-2561009274-500`, the same SID as run 1.

Run 4 per-task results on Windows, U1 step (job 141805523482):
- Task 23, `pernix-cli --test migrate`: `test result: ok. 33 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 50.79s` (`project_dry_run_writes_nothing ... ok`, `project_migrate_target_project_and_skips_kept ... ok`).
- Task 10, the same target: `missing_source_exits_5 ... ok`, `orca_on_path_never_run ... ok`.
- Task 11, `pernix-cli --test alloc`: `test result: ok. 5 passed; 0 failed; 1 ignored` (`hot_path_allocations ... ok`).
- Task 18, `pernix-cli --test commands`: `test result: ok. 17 passed; 0 failed` (`inline_body_over_the_limit_is_too_large_before_sending ... ok`). `--test item_start`: `test result: ok. 28 passed; 0 failed` (`worker_start_argv_from_matrix ... ok`). `--test system`: `test result: ok. 7 passed; 0 failed` (`system_json_new_fields ... ok`).
- Task 20, `pernix-daemon --test actors`: `test result: ok. 7 passed; 0 failed` (`claim_rules_reasons_read_now_and_foreman ... ok`).
- Task 12, `pernix-engine --test journal`: `test result: ok. 15 passed; 0 failed` (`failed_append_cut_back ... ok`).
- Task 19, `pernix-engine --test limit`: `test result: ok. 7 passed; 0 failed` (`boot_planned_before_open_is_capacity_blocked ... ok`). `--test liveness`: `test result: ok. 13 passed; 0 failed` (`observations_write_nothing ... ok`). `--test migrate`: `test result: ok. 40 passed; 0 failed` (`migrate_stores_no_own_auto_values ... ok`). `--test project`: `test result: ok. 29 passed; 0 failed` (`write_fans_out_own_login_only ... ok`).
- Task 21, `pernix-orca --test bell`: `test result: ok. 12 passed; 0 failed` (`cwd_is_root ... ok`). Also passed in U4.
- Task 13, `pernix-svc --lib`: `test result: ok. 33 passed; 0 failed` (all 5 `capture::tests` ok).
- Task 22, `xtask --bin xtask`: `test result: ok. 24 passed; 0 failed` (`release::tests::manifest_golden ... ok`, `tests::committed_manifest_parses ... ok`).
- R8.2, `pernix-api --lib`: `test result: ok. 93 passed; 0 failed` (`listen::win::tests::pipe_dacl_is_owner_only ... ok`, `listen::win::tests::dir_dacl_is_owner_only_and_inherited ... ok`, in U1 and U3). No foreign SID and no unprotected DACL (R1.5).

Run 1 jobs. The run conclusion is `success` only because D sets `continue-on-error` on every step listed in design D1. The step outcomes are below.

| job | job_id | conclusion | failed steps (outcome) |
|---|---|---|---|
| cargo (windows-2025) | 141673963024 | success | `cargo test --workspace --locked --no-fail-fast` (U1), `cargo test --workspace --all-features` (U3), `cargo test -p pernix-orca --all-features` (U4) |
| web (windows-2025) | 141673963463 | success | `pnpm test`, `pnpm run e2e` |
| embed (windows-2025) | 141673963269 | success | none |
| dist (x86_64-pc-windows-msvc) | 141673963411 | success | none |
| dist (aarch64-pc-windows-msvc) | 141673963549 | success | none |

Run 1 failures are the U1, U3, U4 and U6 rows below. Cause classes come from the log line and the test source. The ones marked "(confirm)" need W5 triage before a fix is chosen.

## U1-U9 (run 1)

| U | step | result |
|---|---|---|
| U1 | `cargo test --workspace --locked --no-fail-fast` | failed: 15 targets, 47 tests (table U1/U3) |
| U2 | `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak` | passed (1 test) |
| U3 | `cargo test --workspace --all-features --locked` | failed: the same 15 targets and 47 tests as U1 |
| U4 | `cargo test -p pernix-orca --all-features --locked` | failed: 1 test, `pernix-orca --test bell` `cwd_is_root` (in U1 too) |
| U5 | `cargo deny` (3 commands) | passed (`advisories ok, bans ok, licenses ok`; `syn` duplicate warning only) |
| U6 | web `pnpm run build`, `e2e:install`, `e2e` | build and `e2e:install` passed. `e2e`: 1374 passed, 2 failed, 94 skipped, 16 did not run. `pnpm test` still fails F4 (`blocks.test.ts`) |
| U7 | embed `e2e:daemon` | passed with the D5 probe: 12 passed, 1 skipped (`smoke.spec.ts:52` mobile, by design) |
| U8 | child file DACL | observed in the ACE dump: owner SID only, inherited |
| U9 | `cargo xtask dist` both Windows targets | passed for both (section Dist) |

### U1/U3 failing tests (job 141673963024)

| target | test | error line | cause |
|---|---|---|---|
| `pernix-api --lib` | `listen::win::tests::dir_dacl_is_owner_only_and_inherited` | `listen.rs:820` `one ACE: D:PAI(A;;FA;;;LA)(A;OICIIO;GA;;;LA)` left 2 right 1 | test (F3, R1) |
| `pernix-api --lib` | `listen::win::tests::pipe_dacl_is_owner_only` | `listen.rs:840` `D:P(A;;FA;;;LA)` | test (F3, R1) |
| `pernix-cli --test alloc` | `hot_path_uncaptured`, `hot_path_allocations` | `alloc.rs:214` `item show --json: 14 allocations over 10` | product (confirm): the Windows CLI transport allocates past the budget |
| `pernix-cli --test commands` | `inline_body_over_the_limit_is_too_large_before_sending` | `common/mod.rs:101` `spawn pernix: Os { code: 206 ... "The filename or extension is too long." }` | test: the argv passed exceeds the Windows command-line limit |
| `pernix-cli --test item_start` | `worker_start_argv_from_matrix` | `item_start.rs:152` spec file at `...\home\pernix-start-*.md`, not under scratch `tmp` | test: Windows temp dir comes from `TMP`/`TEMP`, not the test's tmp setting |
| `pernix-cli --test migrate` | 25 tests: `board_shows_items_without_restart`, `claimed_terminal_refused`, `dry_run_30_specs_150_rows`, `dry_run_reports_existing_and_changed`, `dry_run_writes_nothing`, `existing_never_modified`, `history_marks_migrated`, `id_collision_reported`, `interrupted_run_completes`, `keyless_registry_row_stable_on_insert`, `partial_failure_exit_40`, `project_dry_run_writes_nothing`, `project_migrate_target_project_and_skips_kept`, `reads_specs_and_foreman`, `repo_not_open_refused`, `report_json`, `report_text`, `rerun_changes_nothing`, `scratch_copies_only`, `skips_and_warnings_exit_0`, `source_in_pernix_dir_refused`, `sources_untouched`, `specs_only_without_foreman`, `terminal_items_sealed_match`, `two_repos_no_duplicates` | e.g. `migrate.rs:120` exit `Some(1)` vs `Some(0)`, stderr `internal: unexpected response from pernixd` (all 25) | product (confirm): the CLI cannot read the daemon's migrate response on Windows |
| `pernix-cli --test migrate` | `missing_source_exits_5` | `migrate.rs:171` message `\\?\C:\...\no-specs\docs\specs: The system cannot find the path specified.` lacks `docs/specs` | test: `/` separator assumed in the message |
| `pernix-cli --test migrate` | `orca_on_path_never_run` | `migrate.rs:942` `link persona: Os { code: 2, kind: NotFound ... }` | test: link setup in the fixture |
| `pernix-cli --test system` | `system_json_new_fields` | `system.rs:306` `orca.socket` left `\\.\pipe\pernix-fake-9740-4`, right `...\pernix-fake-9740-4\o.sock` | test: expects the unix socket path |
| `pernix-daemon --test actors` | `claim_rules_reasons_read_now_and_foreman` | `support/mod.rs:757` `open cli pipe: Os { code: 231, ... "All pipe instances are busy." }` | test: the support pipe client does not wait for a free instance |
| `pernix-engine --test journal` | `failed_append_cut_back` | `journal.rs:676` length left 132, right 108 | product (confirm): a failed append is not cut back on Windows |
| `pernix-engine --test limit` | `boot_planned_before_open_is_capacity_blocked` | `limit.rs:464` `a Planned item ahead of the open one` | test: relies on filesystem scan order, which NTFS sorts |
| `pernix-engine --test liveness` | `observations_write_nothing` | `liveness.rs:772` `Os { code: 33, ... "another process has locked a portion of the file." }` | test: the tree read opens a file the daemon holds locked |
| `pernix-engine --test migrate` | `migrate_stores_no_own_auto_values` | `migrate.rs:1512` `item.md` | test: `/` path suffix match |
| `pernix-engine --test project` | `write_fans_out_own_login_only` | `project.rs:907` left `[]`, filter `contains("/project/")` | test: `/` path filter |
| `pernix-orca --test bell` | `cwd_is_root` | `bell.rs:90` left `"cwd=C:\\"`, right `"cwd=/"` | test: POSIX root assumed |
| `pernix-svc --lib` | `capture::tests::{control_char_dirs_skipped, defaults_dropped_and_none, order_dedupe_defaults, relative_dirs_and_windows_ignored}` | `capture.rs:90,105,120,132` `Option::unwrap()` on `None` (`path_env(.., Os::Macos, ..)`) | product (confirm): `path_env` applies host `Path` rules, where `/x` is not absolute on Windows |
| `xtask --bin xtask` | `release::tests::manifest_golden` | `release.rs:616` right side has `\r\n` | test: `tests/fixtures/release/` is not under an `eol=lf` rule in `.gitattributes`, so checkout gives CRLF |
| `xtask --bin xtask` | `tests::committed_manifest_parses` | `main.rs:111` `Err("format")` | test: same CRLF fixture |

### U6 web failures (job 141673963463)

| step | test | error line | cause |
|---|---|---|---|
| `pnpm test` | `src/annotate/blocks.test.ts` "parseDoc is imported only by AnnotateView" | `expected [ 'annotate\AnnotateView.tsx', …(1) ] to deeply equal [ 'annotate/AnnotateView.tsx', …(1) ]` | test (F4, R2) |
| `pnpm run e2e` | `[desktop]` and `[mobile]` `e2e/system.spec.ts:402` "footprint footer: DS12 rows below the repos, in the copy report" | `system.spec.ts:420` `toContain("\nFootprint\nCPU: 0.04 % of a core · target under 0.15 %\n")`; the copied report has other line breaks | test (confirm): the Windows clipboard returns CRLF |

## ACE dump

`whoami /user` (job 141673963024):

```
User Name                 SID
========================= =============================================
runnervmop6rv\runneradmin S-1-5-21-2315611937-1800655502-2561009274-500
```

`cargo test -p pernix-api --lib --locked --no-fail-fast listen::win::tests::ace_dump -- --exact --nocapture` (job 141673963024):

```
token user sid=S-1-5-21-2315611937-1800655502-2561009274-500 account=runnervmop6rv\runneradmin
pipe present=true protected=true sddl=D:P(A;;FA;;;LA)
pipe #0 type=0 flags=- mask=0x1f01ff sid=S-1-5-21-2315611937-1800655502-2561009274-500 user=true account=runnervmop6rv\runneradmin
dir present=true protected=true sddl=D:PAI(A;;FA;;;LA)(A;OICIIO;GA;;;LA)
dir #0 type=0 flags=- mask=0x1f01ff sid=S-1-5-21-2315611937-1800655502-2561009274-500 user=true account=runnervmop6rv\runneradmin
dir #1 type=0 flags=OI|CI|IO mask=0x10000000 sid=S-1-5-21-2315611937-1800655502-2561009274-500 user=true account=runnervmop6rv\runneradmin
file f present=true protected=false sddl=D:AI(A;ID;FA;;;LA)
file f #0 type=0 flags=ID mask=0x1f01ff sid=S-1-5-21-2315611937-1800655502-2561009274-500 user=true account=runnervmop6rv\runneradmin
file t (cli.token via write_private) present=true protected=false sddl=D:AI(A;ID;FA;;;LA)
file t (cli.token via write_private) #0 type=0 flags=ID mask=0x1f01ff sid=S-1-5-21-2315611937-1800655502-2561009274-500 user=true account=runnervmop6rv\runneradmin
test listen::win::tests::ace_dump ... ok
```

Type 0 is `ACCESS_ALLOWED`. Mask `0x1f01ff` is `FILE_ALL_ACCESS`, and `0x10000000` is `GENERIC_ALL`. File `t` is written by `CliToken::load_or_create`, which goes through `auth::write_private` (temp file and rename).

Foreman ruling msg_bb943f2cc8db (gate gate_ac5132974717) accepted this dump as test fault: every ACE on the pipe, the data dir and both child files is the token user's SID, and the pipe and dir DACLs are protected. Task 6 rewrote the DACL tests after this ruling. Section R1 result has the passing runs.

## Dist

| target | job_id | result | assets (`ls -l $RUNNER_TEMP/dist`) |
|---|---|---|---|
| x86_64-pc-windows-msvc | 141673963411 | passed (release build 3m 30s) | `pernix-0.0.1-x86_64-pc-windows-msvc.exe` (3974656 B), `pernixd-0.0.1-x86_64-pc-windows-msvc.exe` (6609408 B) |
| aarch64-pc-windows-msvc | 141673963549 | passed (release build 3m 42s) | `pernix-0.0.1-aarch64-pc-windows-msvc.exe` (3316736 B), `pernixd-0.0.1-aarch64-pc-windows-msvc.exe` (5928448 B) |

No upload, no tag, no release.

Run 4 (run 46406330752, task 24 D re-push, approved by the foreman at the revision-2 gate, msg_ccc60b3f63d7):

| target | job_id | result | assets (`ls -l $RUNNER_TEMP/dist`) |
|---|---|---|---|
| x86_64-pc-windows-msvc | 141805523915 | passed (release build 3m 26s) | `pernix-0.0.1-x86_64-pc-windows-msvc.exe` (3873792 B), `pernixd-0.0.1-x86_64-pc-windows-msvc.exe` (6609408 B) |
| aarch64-pc-windows-msvc | 141805524141 | passed (release build 2m 33s) | `pernix-0.0.1-aarch64-pc-windows-msvc.exe` (3233792 B), `pernixd-0.0.1-aarch64-pc-windows-msvc.exe` (5928448 B) |

No upload, no tag, no release.

## Non-Windows failures, PR #45 runs

Foreman ruling msg_b53dbb53528d. Read only, not fixed. In both runs, only the `web` `pnpm run e2e` step failed off Windows.

| run | job | job_id | step | test | error line |
|---|---|---|---|---|---|
| 46361105472 | web (macos-15) | 141656229598 | `pnpm run e2e` | `[desktop] e2e/filters.spec.ts:218` "focuses search on desktop" | `:224` `expect(locator).toBeFocused() failed`, timeout 5000ms, `getByRole('textbox', { name: 'Search items' })` |
| 46361105472 | web (ubuntu-24.04) | 141656229778 | `pnpm run e2e` | `[mobile] e2e/limit.spec.ts:108` "refusal actor-not-allowed override reads as the limit seam text (CL18)" | `Test timeout of 30000ms exceeded.` (16 did not run) |
| 46361099038 | web (macos-15) | 141656208703 | `pnpm run e2e` | `[desktop] e2e/filters.spec.ts:218` "focuses search on desktop" | `:224` `expect(locator).toBeFocused() failed`, timeout 5000ms |

## macOS local run

Task 8 (R6.1). S head `a27d5ee1`, Darwin 27.2.0 (arm64), run on 2026-11-30. Every step ran under `caffeinate -i -s` with a hard `timeout`, a scratch `HOME` and `CARGO_HOME`, `RUSTUP_HOME` pointing at the installed 1.100.0 toolchain, explicit `unset` lines for `CLAUDE_CONFIG_DIR`, every `ORCA_*` var, `SSH_AUTH_SOCK` and `GIT_ASKPASS`, and fakes only (no live Orca). The run started with `cargo fmt --all --check`, then `cargo clean -p` for all 10 workspace members (each exit 0), then `cargo build -p pernix-orca --features fake --bin fake-orca` (0, 3s) and `cargo build -p pernix-store --features fake --bin fake-gh` (0, 13s). pnpm ran as `node <corepack>/pnpm/12.18.0/bin/pnpm.mjs` with `pnpm_config_store_dir` and `pnpm_config_cache_dir` in scratch and `pnpm_config_verify_deps_before_run=false`. `store path` printed the scratch store (`<scratch>/pnpm-store/v11`). `~/Library/pnpm/store/v11/index.db` was `16187392 B, mtime 1795970041` before and after every step, so it stayed unchanged.

| step | command | exit | duration | `pmset -g batt` | result |
|---|---|---|---|---|---|
| fmt | `cargo fmt --all --check` | 0 | 3s | 100%; finishing charge | |
| clippy 1 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 20s | 100%; finishing charge | |
| clippy 2 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 22s | 100%; finishing charge | |
| clippy 3 | `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings` | 0 | 3s | 100%; finishing charge | |
| clippy 4 | `cargo clippy -p pernix-orca --lib --locked -- -D warnings` | 0 | 1s | 100%; finishing charge | |
| clippy 5 | `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings` | 0 | 2s | 100%; finishing charge | |
| test | `cargo test --workspace --locked` | 0 | 917s | 100%; finishing charge | 183 `test result` lines, 2164 passed, 0 failed, 5 ignored |
| soak | `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1` | 0 | 75s | 100%; finishing charge | `test result: ok. 3 passed; 0 failed` |
| test all-features | `cargo test --workspace --all-features --locked` | 0 | 915s | 100%; finishing charge | 184 lines, 2190 passed, 0 failed, 7 ignored |
| test orca | `cargo test -p pernix-orca --all-features --locked` | 0 | 27s | 99%; AC attached | 17 lines, 268 passed, 0 failed |
| deny 1 | `cargo deny --locked check advisories licenses bans` | 0 | 2s | 99%; AC attached | `advisories ok, bans ok, licenses ok`; `syn` duplicate warning only |
| deny 2 | `cargo deny --locked --manifest-path crates/pernix-model/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s | 99%; AC attached | `bans ok` |
| deny 3 | `cargo deny --locked --manifest-path crates/pernix-rules/Cargo.toml --config deny-pure.toml check bans` | 0 | 0s | 99%; AC attached | `bans ok` |
| web install | `pnpm --dir web install --frozen-lockfile` | 0 | 10s | 99%; AC attached | |
| web typecheck | `pnpm --dir web run typecheck` | 0 | 2s | 99%; AC attached | |
| web lint | `pnpm --dir web run lint` | 0 | 1s | 99%; AC attached | |
| web test | `pnpm --dir web test` | 0 | 4s | 99%; AC attached | 90 files, 1415 passed |
| web build | `pnpm --dir web run build` | 0 | 1s | 99%; AC attached | |
| web e2e:install | `pnpm --dir web run e2e:install` | 0 | 1s | 99%; AC attached | chromium shell already in `web/.cache/ms-playwright` |
| web e2e | `pnpm --dir web run e2e` | 0 | 167s | 99%; AC attached | 1392 passed, 94 skipped, 0 failed, 0 flaky |
| embed web_host | `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host` | 0 | 3s | 98%; AC attached | |
| embed pernix | `cargo build --locked -p pernix-cli --bin pernix` | 0 | 11s | 98%; AC attached | |
| embed e2e:daemon | `PERNIX_WEB_HOST=$PWD/target/debug/examples/web_host PERNIX_CLI=$PWD/target/debug/pernix pnpm --dir web run e2e:daemon` | 0 | 5s | 98%; AC attached | 12 passed, 1 skipped (`smoke.spec.ts:52` mobile, by design) |

Failures: none. No rerun was needed.

## F and U items: cause and fix

Each item's Windows proof is in run 4 (D, every step) and run 5 (S, every job green).

| item | cause class | cause | fix commit or result |
|---|---|---|---|
| F3 | test | DACL tests matched SDDL text and counted ACEs. The runner user is RID 500 (`LA`) | `9f00fb99` (task 6). Product DACL code unchanged |
| F4 | test | `blocks.test.ts` compared host-separator paths to `/` literals | `dad42b8c` (task 3) |
| F5 | test | test-support `Daemon` had no Orca install dir, so the Windows fail-closed rule classified the CLI peer `Unknown` | `4b4676c1` (task 4) |
| F8 | test | `system.spec.ts:289` synced on the server reply count. `limit.spec.ts:108` was not reproduced | `3297ee89`, `08fe9962` (task 1), table Flakes |
| U1 | product and test | 15 targets, 47 tests (table W5) | `0237dd05`, `629803ca`, `fda52a5d`, `997574a8`, `c0c15c4a`, `9b6428ff`, `b70300c2`, `6270dcb4`, `da622390`, `e97cf560`, `9f00fb99` |
| U2 | none | | passed (runs 1, 4, 5) |
| U3 | product and test | same set as U1 | same commits as U1 |
| U4 | test | `bell` `cwd_is_root` assumed `/` | `6270dcb4` (task 21) |
| U5 | none | | passed (runs 1, 4, 5) |
| U6 | test | F4, and the Windows clipboard returns CRLF (`system.spec.ts:402`). The 16 that did not run are the perf project, which is skipped when desktop or mobile fails | `dad42b8c` (task 3), `7321af26` (task 17) |
| U7 | test | F5 | `4b4676c1` (task 4). Passed in runs 1 (D5 probe), 2, 3, 4, 5 |
| U8 | none | child files `f` and `cli.token` hold one inherited owner ACE | passed (ACE dump run 1, R1 test in runs 3, 4, 5) |
| U9 | none | | passed for both targets (runs 1, 4, section Dist) |

## W5 failures

Verdicts for tasks 10-13 follow foreman ruling msg_bb943f2cc8db (2): name the cause first and state whether it affects a user's Windows machine or only the runner.

| failure (run 1, job 141673963024) | cause | user-machine verdict | fix commit | task |
|---|---|---|---|---|
| `pernix-cli --test migrate` 25 tests, `internal: unexpected response from pernixd` | `migrate/mod.rs:326` decoded `/api/system` into the borrowed `SystemStatus`, whose `&str` fields cannot hold JSON-escaped Windows paths | real Windows defect: every `pernix migrate` exited 1 before any write. No half-migration was possible. An audit of every other client decode found no other borrowed site | `0237dd05` | 10 |
| `pernix-cli --test alloc` 14 allocations over 10 | `conn.rs`: std `File::open` heap-encodes each Windows path (3), plus two `PathBuf` joins for the pipe name (2) | real on every Windows machine: a tiny cost, but over the K18 budget. Windows count 9 after the fix (`hot_path_allocations ... ok` in runs 3, 4, 5) | `629803ca` | 11 |
| `pernix-engine --test journal` `failed_append_cut_back` | `set_len` on an `append(true)` handle lacks `FILE_WRITE_DATA` on Windows. The error was dropped | real Windows defect, only when a real write fails (disk full, I/O error). Not data loss: `fold_glued` drops the fragment, and load truncates a torn tail. Fix is Windows-only | `fda52a5d` | 12 |
| `pernix-svc --lib` 4 `capture::tests` | `path_env` applied host `split_paths` and `Path::is_absolute` to a macOS or Linux target | runner-only: the CLI always passes `Os::HOST`. Unix hosts byte-identical | `997574a8` | 13 |
| `pernix-cli` `commands`, `item_start`, `migrate` (`missing_source_exits_5`, `orca_on_path_never_run`), `system` | argv over the Windows limit, `TMP` not set, `/` in the message (foreman msg_647e3935b93e O1), missing `.exe` suffix on links, unix socket path expected | test | `c0c15c4a` | 18 |
| `pernix-engine` `limit`, `liveness`, `migrate`, `project` | NTFS name scan order, `LockFileEx` bars reading the held lock, `/` substring matches | test | `b70300c2` | 19 |
| `pernix-daemon --test actors` `All pipe instances are busy` | the support pipe client did not retry error 231. Product `conn.rs` already retries | test | `9b6428ff` | 20 |
| `pernix-orca --test bell` `cwd_is_root` | POSIX root assumed | test | `6270dcb4` | 21 |
| `xtask` `manifest_golden`, `committed_manifest_parses` | `tests/fixtures/release/` checked out CRLF | test | `da622390` | 22 |
| `pernix-cli --test migrate` `project_dry_run_writes_nothing`, `project_migrate_target_project_and_skips_kept` (run 3, job 141774849659) | `tests/fixtures/migrate/plan.md` checked out CRLF | test | `e97cf560` | 23 |
| web e2e `system.spec.ts:402` (job 141673963463) | Chromium on Windows writes clipboard text with CRLF | test | `7321af26` | 17 |

## R1 result

`cargo (windows-2025)`, run 5, job 141852642174, in both `cargo test --workspace --locked` and `--all-features`:

```
test listen::win::tests::pipe_dacl_is_owner_only ... ok
test listen::win::tests::dir_dacl_is_owner_only_and_inherited ... ok
test result: ok. 93 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.76s
```

They also passed in run 3 (job 141774849659) and run 4 (job 141805523482). Product DACL code unchanged: every `crates/pernix-api/src/listen.rs` hunk since main `5076f35` is in `mod win { mod tests }` (line 478 and later). `user_sid`, `owner_only_dir` and `create_pipe` are untouched (R1.6). No foreign SID and no unprotected DACL was seen (R1.5).

## Flakes

Failures/runs, local macOS, `--project=desktop --project=mobile`.

Task 1 (`3297ee89`, `08fe9962`). Cause of `system.spec.ts:289`: H1, confirmed by trace. `limit.spec.ts:108` was not reproduced, and foreman msg_2db3d40265c8 ruled O2: no blind fix, `toBeEnabled` diagnostic only, plus the task 14 upload.

| test | project | N=30 | N=30 workers=20 | N=100 | N=100 workers=20 |
|---|---|---|---|---|---|
| `system.spec.ts:289` before | desktop | 1/30 | 0/30 | 0/100 | 0/100 |
| `system.spec.ts:289` before | mobile | 0/30 | 0/30 | 0/100 | 0/100 |
| `system.spec.ts:289` after | desktop, mobile | 0/30 | 0/30 | 0/100 | 0/100 |
| `limit.spec.ts:108` before and after | desktop, mobile | 0/30 | 0/30 | 0/100 | 0/100 |

Task 1 verifier, after the fix: 0/30 for each test, project and variant (0/240 in total).

Task 15 (`1e71fcab`), `filters.spec.ts:218` desktop. Cause: the loaded filter bar adds its `/` listener in a Preact effect one frame after commit, so a press in that frame is dropped on a slow runner.

| variant | before | after |
|---|---|---|
| repeat-each=30 | 0/30 | 0/30 |
| repeat-each=30 workers=20 | 0/30 | 0/30 |
| CDP CPU throttle x6 | 1/10 | |
| CDP CPU throttle x20 | 6/10 | 0/30 |

After the fix, the whole `filters.spec.ts` ran on both projects: 29 passed, 3 skipped.

Task 16, `limit.spec.ts` whole file (`:62` and `:108`). Not reproduced, so there is no commit. Foreman msg_a6e5f19fb785 ruled O1: `limit.spec.ts:62` stays a known open flake. A recurrence on a PR-head run blocks merge until the human re-runs it and it is traced.

| variant | failures/runs |
|---|---|
| repeat-each=20 | 0/240 |
| repeat-each=20 workers=20 | 0/240 |
| repeat-each=10 CDP CPU throttle x6 | 0/120 |
| repeat-each=10 CDP CPU throttle x20 | 0/120 |
| total | 0/720 |

On CI, all four tests passed with no flaky retry in runs 3, 4 (Windows) and 5 (all three OS).

## Task 23 CRLF reader verdict

Finding for the foreman (msg_ccc60b3f63d7): no defect. A Windows user with `core.autocrlf=true` sees correct headings, values, rulings and report rows, so the fix size is zero. Every migrate reader strips a trailing `\r` per line:
- `crates/pernix-cli/src/migrate/plan.rs:82-83` (sections, queue, bullets, heading) and `:187-188` (charter `:234`, rulings `:165`, joined with `\n`).
- `crates/pernix-cli/src/migrate/specs.rs:125` (frontmatter) and `:304-306` (title).
- `crates/pernix-cli/src/migrate/registry.rs:46-48` (rows).
- `crates/pernix-rules/src/tasks.rs:92-94` (tasks.md warnings).

Spec doc bodies are copied verbatim, so they keep CRLF. That is content preservation, not a mis-read. No migrate unit test pins CRLF input (optional follow-up).

## Closeout notes

- The D branch `avataraps/spec-windows-green-diag` (origin at `00179b9d`) stays on origin. The human removes it. No agent deletes it.
- Only a `v*` tag runs `release.yml` `dist`. This spec proved both Windows targets only on D (runs 1 and 4). A permanent dist check is a follow-up candidate (DQ1 ruling msg_b563a19302ed).
- `limit.spec.ts:62` [mobile] (and `:108`) is a known open flake (task 16, foreman msg_a6e5f19fb785). It did not reproduce locally (0/720). A recurrence on a PR-head run blocks merge until it is re-run and traced.
- Product follow-up candidates from foreman rulings:
  - Windows user messages print the verbatim `\\?\` path prefix, in all commands, not only migrate (msg_647e3935b93e).
  - A `/` typed in the one frame after the board's `FilterBar` loads is lost, because its listener attaches in a `useEffect`. It showed as the macOS e2e race that task 15 fixed in the test.
  - No migrate unit test pins CRLF input (task 23 finding: the readers already strip CR).
  - `pernix-cli` `conn.rs` handles `ERROR_PIPE_BUSY` with a bounded sleep-retry. `WaitNamedPipe` would be a refinement (task 20).
- Tooling: workers repeatedly believed the corepack pnpm 12.18.0 copy was missing. It ships `bin/pnpm.mjs`, not `pnpm.cjs`. Several worker gates ran web tools from `node_modules/.bin`. The task 8 evidence run used `pnpm.mjs`.
- B5 cold first drag is no longer asserted (warm-up drag observed and logged, not asserted; foreman msg_d6b3b8ec3416); follow-up candidate: assert it once attribution shows what the hosted-runner long task is.
- `limit.spec.ts` flake cause (run 46443027043 job 141932876366, `:157` [mobile], also `:62`/`:108`): `web/src/system/Limit.tsx:36` copied `view.limit` into the field in a `useEffect` that ran on mount. Preact 11.2 runs it after paint, so text typed in that window was reset and Set limit stayed disabled. Fixed with a render-time sync on a changed `view.limit`. `web/src/system/Limit.test.tsx` fails on the old line.
- Same-pattern grep in `web/src` (effect copying a prop into input state on mount): no other hit with the defect. Near misses, not changed: `web/src/project/CharterEditor.tsx:91` (`setO(guard(x, view))` re-guards the open state, never touches the draft text), `web/src/form/SidePanels.tsx:257` and `:271` (set a default only while the field is `null`, so a user choice is never overwritten).
- B14 1 MiB parse -> paint now asserts the min of the 5 samples against the unchanged budget, and logs the median. Reason: shared-runner variance, samples 1907-3472 ms in one job (windows run 46443027043 job 141932876339). Follow-up candidate: return to the median once runners are steadier.
- `liveness_in_item_view` (windows run 46443040851 job 141932924144) was test sync, not a product race: an open assignment always carries a liveness object, and before the join runs it reads `unknown` with no heartbeat (`crates/pernix-engine/src/core.rs:1912`, `crates/pernix-engine/src/liveness.rs:286`). The loop broke on that placeholder. It now waits for `working` within the same 100 x 50 ms bound.
- Non-perf e2e projects (desktop, mobile in both Playwright configs) now keep a trace on failure.
- Runs 10 (push 46448900870) and 11 (pull_request 46448913866) red in every web and embed job at `pnpm run build` -> `web/scripts/check-size.mjs`, over cap by 5-6 B from chunk-hash churn of the `Limit.tsx` mount fix (`c0de4ec4`). Caps raised to the measured sizes (local equals CI), foreman msg_7a2ffbb1b104: `confirm.tsx` 5002 -> 5008, `ProjectPage.tsx` 12751 -> 12756, `/project` 53827 -> 53833.
