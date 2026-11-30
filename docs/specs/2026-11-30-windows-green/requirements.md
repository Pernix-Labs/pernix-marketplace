---
status: approved
createdAt: 2026-11-30T05:51:59Z
updatedAt: 2026-11-30T05:54:22Z
approvedAt: 2026-11-30T05:54:22Z
---

# Requirements: Windows green (every Windows job of the Build pipeline passes)

**Spec ID:** 2026-11-30-windows-green
**Author:** architect worker, task_6e06d4d7e8f4.

## Introduction

Until 2026-11-30 GitHub refused every job for billing; no Windows test ever ran. Repo now public, Actions runs. Goal: every Windows job of `.github/workflows/build.yml` (`cargo (windows-2025)`, `web (windows-2025)`, `embed (windows-2025)`) passes on main `5076f35` or later, each failure fixed at its cause (product or test). Linux and macOS stay green.

### Facts

Runs read (2026-11-30, `gh run view`, job logs via `gh api .../actions/jobs/<id>/logs`):
- **F1.** Newest main runs (46349571000 at `5076f35`, 46275350683 at `22f31b7`, earlier): every job "not started because recent account payments have failed". No step output. No main run has Windows results.
- **F2.** First real results: runs 46361105472 (pull_request) and 46361099038 (push), both `4e52bcc` on `avataraps/watchdog-cpu-limit` (PR #45 = main + 2 commits, daemon watchdog limit and docs; no Windows-relevant change); 46359284567 at `a31620d` same branch. Windows results identical across the three runs. Run 46359258049 was billing-refused.
- **F3. cargo (windows-2025), job 141656229757.** Steps `fmt`, all five `clippy` steps and `taiki-e/install-action` pass. `cargo test --workspace --locked` fails in the first test binary, `pernix-api` lib: 91 passed, 2 failed:
  - `listen::win::tests::pipe_dacl_is_owner_only` (`crates/pernix-api/src/listen.rs:555`): read DACL = `D:P(A;;FA;;;LA)`. One ACE, protected. Assertion `s.contains(&user_sid())` fails: SDDL renders the trustee as alias `LA` (local Administrator account, RID 500), not `S-1-5-21-…`. Runner user `runneradmin` is that account (inferred from the alias; not yet proved).
  - `listen::win::tests::dir_dacl_is_owner_only_and_inherited` (`listen.rs:535`): dir DACL = `D:PAI(A;;FA;;;LA)(A;OICIIO;GA;;;LA)`. Assertion "one ACE" gets 2. Windows split the requested `D:P(A;OICI;GA;;;SID)` (`owner_only_dir`, `listen.rs:420`) into an effective ACE (`FA`, this dir) and an inherit-only ACE (`OICIIO;GA`, children), same trustee. Loop stopped at the dir; child file `f` never checked.
  - Reading of both: DACL protected, every ACE names the same single trustee. Consistent with a test fault (SDDL string match and ACE count), not a security defect. Treated as a possible security defect until R1 proves it.
- **F4. web (windows-2025), job 141656229837.** `install`, `typecheck`, `lint` pass. `pnpm test`: 1414 passed, 1 failed: `src/annotate/blocks.test.ts:220` "parseDoc is imported only by AnnotateView" gets `annotate\AnnotateView.tsx`, `annotate\blocks.ts`; expects `/`. Cause: test builds relative paths with `join` + `slice` and compares to POSIX literals. Test fault.
- **F5. embed (windows-2025), job 141656229841.** Web build, `web_host` example, `pernix`, `fake-orca`, `fake-gh` builds and `e2e:install` pass. `e2e:daemon`: 13 tests, 7 failed, 5 passed, 1 skipped (`smoke.spec.ts:52`, mobile, by design). All 7 fail in `openUrl` (`web/e2e-daemon/test.ts:16`): `pernix.exe --data-dir <tmp> open --no-browser` exits non-zero with `not-verified: actor not verified, reason: peer-unknown`.
  - Cause (code reading, not yet proved on Windows): `web_host` (`crates/pernix-daemon/examples/web_host.rs:23`) scripts peers with `outside_peer()` (`crates/pernix-daemon/tests/support/mod.rs:606`): `parent` = `None`, so `classify` ends at `End::Root` at once. On Windows `End::Root` with `install_dir` `None` and Orca running (fake Orca is running) is `Err` → `PeerClass::Unknown` (`crates/pernix-api/src/peer/mod.rs:166-172`). Support `Daemon` sets `orca_install_dir: None` (`support/mod.rs:535`). macOS and Linux take `session()` → `Outside`.
  - This fail-closed rule is approved product behaviour: engine-api design "Orca install dir" (`docs/specs/2026-11-21-engine-api/design.md:220`): "when `Published.state` says Orca is running … and no rule matched, the result is `Unknown` instead of `Outside`". The fixture models a state the product must refuse. Test fault.
- **F6.** Owner-only requirement, approved docs:
  - engine-api R5.1, R5.3 (`docs/specs/2026-11-21-engine-api/requirements.md:139,141`): CLI listener "owner-only socket or pipe in the data dir"; "the Windows pipe SHALL have an owner-only DACL and reject remote clients".
  - engine-api R5.4 (`:142`): CLI token in "a 0600 (owner-only ACL) file in the data dir". On Windows the token file gets its ACL only by inheritance from the data dir (`crates/pernix-api/src/auth.rs:219`), so the inherited child ACE is security relevant.
  - engine-api design (`design.md:271`): data dir "created 0700 (owner-only DACL on Windows)"; pipe "owner-only DACL `D:P(A;;GA;;;<user SID>)`". Testing (`design.md:429`): "pipe rejects a second-user DACL check by reading the descriptor (Windows)".
  - service R (`docs/specs/2026-11-23-service/requirements.md:84,180,249`): `service.json`, log, definitions, lock owner-only DACL; service design (`docs/specs/2026-11-23-service/design.md:211`): those files rely on "owner-only data dir DACL (P5)".
  - No `docs/adr/` dir exists. `docs/architecture/` has no Windows DACL text.
- **F7. Release workflow.** `.github/workflows/release.yml` job `build` runs `cargo xtask dist --target x86_64-pc-windows-msvc` and `--target aarch64-pc-windows-msvc` on `windows-2025`. Triggers only on a `v*` tag push (forbidden here). Never run. Local macOS cannot build an MSVC target without a new tool.
- **F8. Linux flakes.** `web (ubuntu-24.04)` `pnpm run e2e` failed on PR #45 head in two runs, each a different single mobile test, passed in a third: `e2e/limit.spec.ts:108` "refusal actor-not-allowed override …" (30 s timeout, run 46361105472); `e2e/system.spec.ts:289` "poll … every 5 s while visible" (run 46359284567). Not Windows. Threatens "Linux stays green" evidence (Q1).
- **F9.** Runs used by this spec so far: 0 Build pipeline runs, 0 diagnostic pushes.

### Hidden steps (unknown-yet)

Each job stops at its first failing step; `cargo test` stops at its first failing test binary.
- **U1.** `cargo test --workspace --locked`: every test binary after `pernix-api` lib (all other crates' unit and integration tests, doc tests). Predicted from code reading: daemon and CLI integration tests that use `outside_peer()` with fake Orca running fail as F5 (`outside_peer` callers include `crates/pernix-daemon/tests/{auth,commands,routes,settings,project,agents,bell,limit,stop,watch_stream}.rs`).
- **U2.** `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak`.
- **U3.** `cargo test --workspace --all-features --locked`.
- **U4.** `cargo test -p pernix-orca --all-features --locked`.
- **U5.** `cargo deny` (3 commands).
- **U6.** web: `pnpm run build`, `pnpm run e2e:install`, `pnpm run e2e`.
- **U7.** embed: the 7 failing `e2e:daemon` tests past `openUrl`.
- **U8.** `dir_dacl_is_owner_only_and_inherited` for child file `f` (F3).
- **U9.** Release `cargo xtask dist` for both Windows targets (F7).

Source keys: **EA** = engine-api spec, **SV** = service spec.

## Alignment with Product Vision

Windows is a supported platform (EA R4.7, R5.3, SV R2). Its tests never ran. This spec turns the existing Windows test suite into evidence, and proves the owner-only access the approved docs require (F6) instead of assuming it.

## Goals

- **G1.** `cargo (windows-2025)`, `web (windows-2025)`, `embed (windows-2025)` pass on the PR head, every step, no step skipped or allowed to fail.
- **G2.** Owner-only access of the Windows CLI pipe, the data dir and a file created in it is proved by a test that runs on `windows-2025` and fails on any ACE for another trustee.
- **G3.** Every Windows failure found (F3-F5, plus any behind U1-U8) has a recorded cause (product or test) and a fix at that cause.
- **G4.** Linux and macOS jobs stay green on Actions, and local macOS gates pass.

## Non-goals

- **NG1.** New features. Not this spec.
- **NG2.** The release: no tag, no GitHub release, no `release.yml` run. Brief.
- **NG3.** Plugin manuals. Brief.
- **NG4.** Weakening any test: no `#[ignore]`, `test.skip`, `continue-on-error` on merged workflows, or platform `cfg` that removes a check the approved docs require on Windows. Brief.
- **NG5.** Changing the Windows fail-closed peer rule (F5). Approved EA design; the fixture moves, not the rule.
- **NG6.** Node 20 deprecation warnings on `actions/checkout@v4`, `actions/setup-node@v4`. Warnings, not failures.
- **NG7.** PR #45 branch `avataraps/watchdog-cpu-limit`. Not touched. Brief.

## Requirements

### Requirement 1: Owner-only DACL proved on Windows

**User Story:** As the human, I want proof that no other Windows user can open the CLI pipe or read the data dir, so that the CLI token and board stay mine.

#### Acceptance Criteria

1. WHEN `pipe_dacl_is_owner_only` runs on `windows-2025` THEN it SHALL read the pipe's security descriptor (EA design.md:429) and SHALL fail unless: the DACL is present and protected; it holds at least one ACE; every ACE is `ACCESS_ALLOWED`; every ACE's SID equals the process token user SID compared as binary SIDs (`EqualSid` or byte compare), not as SDDL text; and some ACE grants the user full access.
2. WHEN `dir_dacl_is_owner_only_and_inherited` runs THEN the same checks SHALL hold for the data dir created by `owner_only_dir`, and the dir SHALL carry an ACE that children inherit (object and container inherit), for the same SID only.
3. WHEN a file is created in that dir THEN the test SHALL check its DACL holds only ACEs for the user SID (inherited allowed), none for any other trustee (U8, covers EA R5.4 token file).
4. The tests SHALL NOT count ACEs or match SDDL aliases to decide owner-only. They SHALL print the SDDL in the failure message.
5. IF the first Windows run after R1.1-R1.3 shows any ACE naming another SID, or a missing or unprotected DACL THEN that SHALL be treated as a product security defect: fix `owner_only_dir` or `create_pipe` at cause, and report to the coordinator before any other change lands.
6. IF R1.1-R1.3 pass with no product change THEN `crates/pernix-api/src/listen.rs` product code (`owner_only_dir`, `create_pipe`, `user_sid`) SHALL stay unchanged, and the evidence SHALL quote the passing test names and the job id.
7. The checks SHALL hold for a non-RID-500 user too: they SHALL NOT depend on the runner account being the local Administrator.

### Requirement 2: Path-independent web test

**User Story:** As a developer, I want `blocks.test.ts` to check the same import set on every OS, so that the Windows web job runs its later steps.

#### Acceptance Criteria

1. WHEN `parseDoc is imported only by AnnotateView` runs on any OS THEN it SHALL compare `/`-separated paths relative to `web/src` and expect exactly `["annotate/AnnotateView.tsx", "annotate/blocks.ts"]`.
2. The test SHALL still fail if any other non-test source file mentions `parseDoc`.
3. Product code under `web/src` SHALL NOT change for this requirement.

### Requirement 3: `e2e:daemon` peer fixture on Windows

**User Story:** As a developer, I want the smoke host's CLI peer to classify `Human` on Windows the way it does on macOS and Linux, so that `pernix open` mints and the embed smoke runs.

#### Acceptance Criteria

1. WHEN `web_host` runs on Windows with fake Orca running THEN `pernix --data-dir <tmp> open --no-browser` SHALL print an open URL and exit 0.
2. The fix SHALL be in test support or the example (`crates/pernix-daemon/tests/support/`, `crates/pernix-daemon/examples/web_host.rs`), not in `peer::classify` or `pernix-api` routes (NG5).
3. WHEN the fixture is changed THEN a test SHALL still prove the Windows fail-closed rule: Orca running, no install dir, root reached → `NotVerified(PeerUnknown)`. An existing `peer/mod.rs` unit case MAY satisfy this; design names it.
4. WHEN `e2e:daemon` runs on `windows-2025` THEN all 13 tests SHALL pass except `smoke.spec.ts:52` mobile, which stays skipped by design, same as on Linux and macOS.
5. Daemon and CLI integration tests that use the same fixture (U1) SHALL get the same fix, not a per-test one.

### Requirement 4: Discover hidden Windows steps

**User Story:** As the coordinator, I want every hidden Windows step observed, so that the plan is not surprised one failure per run.

#### Acceptance Criteria

1. Design and tasks SHALL plan discovery of U1-U9 before or alongside the fixes for F3-F5.
2. WHEN a step is hidden THEN discovery SHALL use the branch `avataraps/spec-windows-green-diag` only, with `continue-on-error`, `cargo test --no-fail-fast` or an added diagnostic step only on that branch. That branch SHALL never be merged or opened as a PR, and its workflow edits SHALL never reach the spec branch.
3. A diagnostic step for U9 MAY run `cargo xtask dist --target <windows target> --version 0.0.0 --out <tmp>` on `windows-2025` without tag, upload or publish.
4. WHEN discovery finds a failure THEN it SHALL be added to the spec's run ledger with step, test name, error line, job id and cause class (product, test, runner).
5. WHEN all U items are observed THEN the ledger SHALL show each as passed or as a failure with its fix task.

### Requirement 5: Fix every Windows failure at its cause

**User Story:** As the human, I want each Windows failure fixed where it starts, so that Windows tests mean what they say.

#### Acceptance Criteria

1. WHEN a Windows failure is found THEN the fix SHALL target its cause: product code if the product breaks an approved requirement on Windows, the test if the test encodes a POSIX assumption.
2. No fix SHALL weaken a test (NG4). IF a check truly cannot hold on Windows THEN the worker SHALL stop and ask, with log evidence; the spec records it as an open question for the human.
3. IF a fix changes product behaviour on macOS or Linux THEN it SHALL be raised to the human as an open question before it lands.
4. No new dependency, crate feature, action or tool SHALL be added without asking first.
5. Existing `cfg(windows)` / `cfg(unix)` gates SHALL stay; new ones only where they select a platform's way to make the same check.

### Requirement 6: Platforms stay green

**User Story:** As the human, I want Linux and macOS to stay green while Windows is fixed, so that the fix costs no other platform.

#### Acceptance Criteria

1. WHEN a change lands on the spec branch THEN local macOS gates SHALL pass as earlier specs ran them: `cargo fmt --check`, the `build.yml` clippy set, `cargo test --workspace --locked`, `--all-features`, `pernix-orca --all-features`, `cargo deny`, `pnpm` typecheck, lint, test, build, `e2e`, and the `e2e:daemon` smoke.
2. WHEN the PR head is final THEN one Build pipeline run on it SHALL show every job green on `ubuntu-24.04`, `macos-15` and `windows-2025`, `check` included.
3. IF a Linux or macOS job fails on a test this spec did not touch THEN it SHALL be reported with job id and test name (see Q1), not rerun.

### Requirement 7: Test bed, budget and safety

**User Story:** As the human, I want Windows tested only on Actions within budget and with fakes only, so that nothing real is touched.

#### Acceptance Criteria

1. Windows SHALL be tested only by pushing this spec's branches and reading Build pipeline results with `gh run list`, `gh run view` and job logs.
2. The spec SHALL use at most 15 Build pipeline runs in total; the run ledger SHALL count each run (branch, sha, run id, purpose).
3. `gh` SHALL be used only to read pernix-marketplace runs and logs, push this spec's branches, and `gh pr create` for this spec's PR. No workflow run or rerun by hand, no tag, no release.
4. No test, gate or evidence step SHALL call the real `orca`, `claude`, `agy` or `opencode`, or touch `~/.pernix`, foreman state or repos other than this spec's worktrees. Fakes only.
5. Commits SHALL carry no co-author line.

### Requirement 8: Evidence

**User Story:** As the human, I want one place that proves Windows is green, so that I can approve the PR.

#### Acceptance Criteria

1. WHEN the spec closes THEN `docs/specs/2026-11-30-windows-green/ci-evidence.md` SHALL hold: the green Build pipeline run id on the PR head with each job's conclusion; the local macOS run with commands, results and `pmset -g batt`; the run ledger (R4.4, R7.2); and for each F and U item its cause and fix commit.
2. The evidence SHALL quote the R1 test names passing on `windows-2025` and state whether product DACL code changed (R1.5, R1.6).

## Non-Functional Requirements

### Code Architecture and Modularity
- Fixes stay in the file that holds the cause. No new module or helper crate for this spec.

### Performance
- No change to hot paths. Windows CI job times reported in evidence; no target.

### Security
- Owner-only access (F6) proved per R1, not inferred from SDDL text.
- Windows fail-closed peer rule unchanged (NG5).

### Reliability
- A fix SHALL make its test pass deterministically: no retry loops or longer timeouts to hide a Windows race without a cause found.

### Usability
- No user-visible change expected. Any that appears is an open question (R5.3).

## Open questions

1. [x] **Q1. Linux e2e flakes (F8).** `web (ubuntu-24.04)` `pnpm run e2e` failed on two of three PR #45 runs, each a different mobile test (`limit.spec.ts:108`, `system.spec.ts:289`). Reruns are forbidden, so a flake can block R6.2. In scope to fix at cause if they recur on this spec's runs? Recommend: yes, as a separate task, reported with job ids.
2. [x] **Q2. Release Windows dist (U9).** Report-only via one diagnostic step, or must both Windows targets build green (could need MSVC ARM64 or `xtask` changes)? Recommend: report-only; failures become a follow-up spec unless trivial.
3. [x] **Q3. Diagnostic branch writes outside the spec dir.** Discovery (R4.2) needs `.github/workflows/build.yml` edits (`continue-on-error`, `--no-fail-fast`, U9 step) on `avataraps/spec-windows-green-diag`. Requirements phase rule allows writes only in the spec dir, so no diagnostic push was made (0 of 1 used). Confirm design or tasks phase may push that branch with those edits. Recommend: yes, one push early in implementation, before fixes.

Rulings (foreman msg_4897611c5b29, 2026-11-30):
- **Q1 yes.** Fix `e2e/limit.spec.ts:108` and `e2e/system.spec.ts:289` at their cause as a separate task, with before and after failure counts (playwright `--repeat-each` locally, both platforms as earlier specs did). They block PR #45's checks, so this task runs early in the DAG (no dependency on the Windows work); the coordinator tells the foreman when it is on the branch.
- **Q2.** Both Windows release targets (`x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`) must build green in the diag step, not report-only. A release comes next and it builds Windows binaries. Publishing stays out: no tag, no release, no upload.
- **Q3 yes.** One diag push to `avataraps/spec-windows-green-diag` before fixes. The diag branch is never merged and never deleted by an agent (no remote deletes); closeout names it so the human can remove it.
- **R1.** The first diag run must dump every ACE of the pipe, the data dir and a child file with SIDs resolved (binary SID compare result and account name). That dump goes to the foreman before the DACL tests are rewritten; if every ACE is the owner's SID the foreman accepts 'test fault' then. The DAG must place a foreman checkpoint there (the coordinator asks; the task that rewrites the DACL tests depends on it).
- **Coordinator note.** Before any long local run (local e2e, e2e:daemon, full macOS gate set, repeat-each) the worker asks the coordinator 'evidence slot?' and waits for the answer. Put this in the tasks that run them.
