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

Run 1 jobs. The run conclusion is `success` only because D sets `continue-on-error` on every step listed in design D1. The step outcomes are below.

| job | job_id | conclusion | failed steps (outcome) |
|---|---|---|---|
| cargo (windows-2025) | 141673963024 | success | `cargo test --workspace --locked --no-fail-fast` (U1), `cargo test --workspace --all-features` (U3), `cargo test -p pernix-orca --all-features` (U4) |
| web (windows-2025) | 141673963463 | success | `pnpm test`, `pnpm run e2e` |
| embed (windows-2025) | 141673963269 | success | none |
| dist (x86_64-pc-windows-msvc) | 141673963411 | success | none |
| dist (aarch64-pc-windows-msvc) | 141673963549 | success | none |

Run 1 failures are the U1, U3, U4 and U6 rows below. Cause classes come from the log line and the test source. The ones marked "(confirm)" need W5 triage before a fix is chosen.

## U1-U9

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

## Dist

| target | job_id | result | assets (`ls -l $RUNNER_TEMP/dist`) |
|---|---|---|---|
| x86_64-pc-windows-msvc | 141673963411 | passed (release build 3m 30s) | `pernix-0.0.1-x86_64-pc-windows-msvc.exe` (3974656 B), `pernixd-0.0.1-x86_64-pc-windows-msvc.exe` (6609408 B) |
| aarch64-pc-windows-msvc | 141673963549 | passed (release build 3m 42s) | `pernix-0.0.1-aarch64-pc-windows-msvc.exe` (3316736 B), `pernixd-0.0.1-aarch64-pc-windows-msvc.exe` (5928448 B) |

No upload, no tag, no release.

## Non-Windows failures, PR #45 runs

Foreman ruling msg_b53dbb53528d. Read only, not fixed. In both runs, only the `web` `pnpm run e2e` step failed off Windows.

| run | job | job_id | step | test | error line |
|---|---|---|---|---|---|
| 46361105472 | web (macos-15) | 141656229598 | `pnpm run e2e` | `[desktop] e2e/filters.spec.ts:218` "focuses search on desktop" | `:224` `expect(locator).toBeFocused() failed`, timeout 5000ms, `getByRole('textbox', { name: 'Search items' })` |
| 46361105472 | web (ubuntu-24.04) | 141656229778 | `pnpm run e2e` | `[mobile] e2e/limit.spec.ts:108` "refusal actor-not-allowed override reads as the limit seam text (CL18)" | `Test timeout of 30000ms exceeded.` (16 did not run) |
| 46361099038 | web (macos-15) | 141656208703 | `pnpm run e2e` | `[desktop] e2e/filters.spec.ts:218` "focuses search on desktop" | `:224` `expect(locator).toBeFocused() failed`, timeout 5000ms |
