---
status: approved
createdAt: 2026-11-30T06:00:45Z
updatedAt: 2026-11-30T13:50:58Z
approvedAt: 2026-11-30T11:04:15Z
completedAt: 2026-11-30T13:50:58Z
---

# Tasks: Windows green (every Windows job of the Build pipeline passes)

**Spec ID:** 2026-11-30-windows-green
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar: see the orca-spec-workflow tasks template. Checkboxes = plan notation, never ticked.
Revision 1 (design D8, after diag run 46366698824; tasks 1, 2, 3 done, text unchanged). Foreman rulings:
msg_bb943f2cc8db (R1 test fault, task 6 released; product-class tasks first; migrate and journal are possible
data-safety defects until proved otherwise), msg_2db3d40265c8 (build.yml upload), msg_b53dbb53528d (macOS filters).
Order: 1 flakes || 2 diag on D -> 3 web path (deps 1); 4 fixture install dir (deps 2); 6 DACL rewrite (deps 2).
Dispatch product classes first: 10 migrate, 11 alloc (deps 10, same transport files), 12 journal, 13 capture.
Then: 14 build.yml upload (deps 2), 15 macOS filters, 16 limit:62 (deps 1), 17 Windows system.spec:402 (deps 1),
18 pernix-cli tests, 19 pernix-engine tests, 20 support pipe busy (deps 4), 21 bell, 22 xtask CRLF.
5 push S row 2 (deps 1, 3, 4, 6, 14, 15, 18-22) -> 7 push S row 3 (deps 5, 10-13, 16, 17) -> 8 macOS local
gate set (deps every fix task) -> 9 final push S row 4 + ci-evidence.md.
Revision 2 (after run 3 46397413969; tasks 1-6, 10-22 done, 7 in verify, their text unchanged): 23 /tests eol rule
-> 24 D re-push, discovery of every remaining Windows step (foreman yes at the revision-2 gate) -> 8 -> 9.
Run budget (cap 15, design D2): rows 1-3 used (D diag, task 5, task 7). Row 4 task 24 (D re-push), row 5 task 9,
row 6 the PR's pull_request run (coordinator, closeout). Reserve 9. If 24 finds new failures, the coordinator
revises again (fix tasks and verify pushes take the next rows; 9 moves); otherwise 8 then 9.
Coordinator told before run 13.
PR creation and its pull_request run are the coordinator's at closeout; closeout fills that run id.
Max 2 live workers. Same-file pairs ordered by Deps: ci-evidence.md (2, 5, 7, 24, 8, 9), listen.rs (2 and 24 on D only, 6),
support/mod.rs (2 and 24 on D only, 4, 20), build.yml (2 and 24 on D only, 14), .gitattributes (22, 23), web/e2e/system.spec.ts (1, 17),
web/e2e/limit.spec.ts (1, 16), crates/pernix-cli/src/conn.rs and http.rs (10, 11). Pushes (2, 5, 7, 24, 9) are
serialized by Deps. Playwright runs share web/test-results in the S worktree: run them only inside a granted
evidence slot.

Branches: S = avataraps/spec-windows-green (shared spec worktree). D = avataraps/spec-windows-green-diag (own worktree
of tasks 2 and 24 only). D is never merged into S, never PR'd, never deleted by an agent (no remote deletes).

Safety block S (binding; each task repeats it):
LIVE ORCA FORBIDDEN: never call the real orca, claude, agy or opencode, never the live Orca socket, human repos,
~/.pernix, ~/.claude, ~/.local/bin, ~/Library/LaunchAgents, foreman state, ~/.gitconfig, gh auth or SSH keys; never a
real service manager (tripwire crates/pernix-svc/tests/tripwire.rs green); live-built (PERNIX_LIVE_SVC=1) binaries
only ever run --version; fakes only; scratch HOME and scratch data dirs; env scrubbed with explicit
`unset CLAUDE_CONFIG_DIR` and one `unset` line per ORCA_* name (no zsh pattern expansion); loopback ephemeral ports.
gh only to read pernix-marketplace Actions runs and job logs (`gh run list`, `gh run view`, `gh run watch`,
`gh api repos/Pernix-Labs/pernix-marketplace/actions/jobs/<id>/logs`) and, only where a task says so, `git push` of
S or D. Never tag, never create a release, never run or rerun a workflow, never `gh pr create` (coordinator),
never touch PR #45's branch avataraps/watchdog-cpu-limit. No-writes-outside rule: no write, move or delete outside
the worktree and a mktemp scratch dir; wrappers/shims only in that scratch dir; check a target is not a symlink
before writing; never touch ~/.cache/node/corepack or ~/Library/Caches; nothing under $HOME deleted.
`export PATH="$HOME/.cargo/bin:$PATH"`;
`export CARGO_TARGET_DIR="$HOME/orca/workspaces/pernix-marketplace/.cargo-target/windows-green"` (create if
missing, not a symlink, cargo writes only); `cargo clean -p <member>` per member a gate builds before the gate; after
`cargo clean -p pernix-orca` run `cargo build -p pernix-orca --features fake --bin fake-orca`. Every gate under a
hard timeout and `caffeinate -i -s`; `pmset -g batt` per evidence job; stop and ask below 30 % battery or 8 GiB
free disk. pnpm: only pnpm 12.18.0 read-only from the cached corepack copy; before any pnpm call
`export pnpm_config_store_dir=<scratch>/store pnpm_config_cache_dir=<scratch>/cache pnpm_config_verify_deps_before_run=false`,
check `pnpm store path` prints the scratch path, `stat ~/Library/pnpm/store/v11/index.db` before and after each
call (any change: stop and ask); never npm/npx/package-lock.json. Weakening forbidden: no `#[ignore]`, no
`test.skip`/`.only`, no new platform cfg that removes a check, no retries or longer timeouts to hide a race,
`continue-on-error` only on D. No new dependency, crate feature, action or tool without asking. A product change
that alters macOS or Linux behaviour: stop and ask. Entry chunk: no new import in the web entry's static graph
without asking. No co-author lines. No subagents; questions via `orca orchestration ask`. Long local runs (local
`pnpm run e2e`, `e2e:daemon`, `--repeat-each`, full macOS gate set): first ask the coordinator "evidence slot?"
and wait for the answer. Delete scratch dirs before worker_done.

Windows compile check (local, no Windows host): targets x86_64-pc-windows-msvc and aarch64-pc-windows-msvc are
installed. `cargo clippy -p <crate> --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`; if it
fails for a C build-script toolchain reason (not our code), report it and continue (Actions is the Windows test bed).
-->

- [ ] 1 Linux e2e flakes at cause: `system.spec.ts:289`, `limit.spec.ts:108` (W1, Q1, D7)
  - Files: web/e2e/system.spec.ts, web/e2e/limit.spec.ts, web/e2e/clock.ts
  - Agent: any
  - Verify: in web/: `pnpm run typecheck && pnpm run lint`; the after-fix `--repeat-each` command from this task's report reproduces 0 failures on both projects; `git diff --name-only` within Files
  - Purpose: remove two flakes that failed `web (ubuntu-24.04)` on PR #45 runs, at their cause, with before and after counts. Runs first; PR #45 waits on it.
  - Read first: design.md D7 (H1, H2, method), D7 ruling; requirements.md F8, Q1 ruling, R5.2, R5.3.
  - Evidence of failure (CI): `e2e/system.spec.ts:289` mobile, run 46359284567 job 141654355644: `:323` `expect.poll(reads).toBe(n + 2)` got `n + 1`. `e2e/limit.spec.ts:108` mobile, run 46361105472 job 141656229778: "Test timeout of 30000ms exceeded", no failed expect.
  - Steps:
    - Ask coordinator "evidence slot?" and wait. Then in web/: `pnpm install --frozen-lockfile`, `pnpm run build`, `pnpm run e2e:install`.
    - Before counts: `pnpm run e2e e2e/system.spec.ts:289 e2e/limit.spec.ts:108 --project=desktop --project=mobile --repeat-each=30 --trace=retain-on-failure`, then the same with `--workers=20` (load variant, matches CI contention). Record failures/runs per test per project per variant. If 0 failures, raise N to 100 once; still 0 -> report and ask before fixing blind.
    - Read failure traces (`pnpm exec playwright show-trace` is a GUI: do not open; read `test-results/**/trace.zip` contents or the error-context.md). Name the cause per test. H1: test syncs on server reply count while the page arms `setTimeout(run, POLL_MS)` only after `client.system()` resolves (`web/src/system/SystemPage.tsx:53-60`). H2: an action waited for actionability the whole test timeout.
    - Fix at cause in the test files above (sync on page-side state, not server counters). IF the cause is in product code (`web/src/**`) THEN stop and ask with the trace evidence; do not edit outside Files.
    - After counts: same commands, same N, after a fresh `pnpm run build`. Target 0 failures.
    - Run the two whole spec files once on both projects: green.
    - Commit on S (current worktree branch). Do NOT push (coordinator tells the foreman when it is on S).
  - Acceptance: before/after table (test, project, variant, failures/runs) in the worker_done body and report; named cause per test; no retry, no timeout raise, no skip; only Files changed.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, pnpm scratch store + index.db stat, "evidence slot?" before long runs, no push, no co-author lines).

- [ ] 2 Diag push on D: discovery U1-U9, ACE dump, dist both Windows targets (W2, Q2, Q3, R1 ruling)
  - Files: docs/specs/2026-11-30-windows-green/ci-evidence.md, .github/workflows/build.yml, crates/pernix-api/src/listen.rs, crates/pernix-daemon/tests/support/mod.rs
  - Agent: any
  - Verify: `gh run view <run id> --json jobs` shows every diag job completed; ci-evidence.md has ledger row 1, U1-U9 table and full ACE dump; `git log` of the task branch has no D commit; D exists on origin with exactly one commit over its base
  - Isolation: worktree
  - Purpose: one diag run that shows every hidden Windows step, dumps every ACE of pipe, data dir and child files, and builds both Windows release targets. Run-budget row 1.
  - Read first: design.md D1, D2, D3, D5, Error Handling 1-3; requirements.md F3-F7, U1-U9, R4, Q2/Q3/R1 rulings.
  - Files note: build.yml, listen.rs, support/mod.rs are written only on D (never on this task's branch). Only ci-evidence.md is committed on the task branch and merges back.
  - Steps:
    - In this task's own worktree: `git switch -c avataraps/spec-windows-green-diag` from the task branch HEAD (= S HEAD). Never switch branches in the shared S worktree.
    - `.github/workflows/build.yml` on D exactly per design D1 table: `cargo`, `web`, `embed` matrix `[windows-2025]`; drop `check`; `cargo`: `whoami /user` step (shell pwsh), `cargo test -p pernix-api --lib --locked listen::win::tests::ace_dump -- --exact --nocapture` step, `--no-fail-fast` on every `cargo test`, `continue-on-error: true` on every step after clippy; `web`: `continue-on-error: true` on `pnpm test`, `build`, `e2e:install`, `e2e`; `embed`: `continue-on-error: true` on `e2e:daemon`; new job `dist` (matrix `target: [x86_64-pc-windows-msvc, aarch64-pc-windows-msvc]`, `windows-2025`, shell bash, only actions already in build.yml): checkout, `rustup toolchain install`, `rustup target add ${{ matrix.target }}`, pnpm/action-setup + setup-node as in `web`, `pnpm --dir web install --frozen-lockfile`, `pnpm --dir web run build`, `cargo xtask dist --target ${{ matrix.target }} --version 0.0.1 --out "$RUNNER_TEMP/dist"`, `ls -l "$RUNNER_TEMP/dist"`. No upload-artifact, no tag, no release.
    - `listen.rs` win tests on D: ACE walker `dacl_of(&Path) -> Dacl` and `Ace` per design D3 (GetNamedSecurityInfoW, GetSecurityDescriptorControl, GetAce loop, ConvertSidToStringSidW, EqualSid vs `user_sid` token SID, LookupAccountSidW; `Win32_Security` only, no new feature). Test `ace_dump`: prints token user SID + account, then `Dacl` (present, protected, SDDL, one line per ACE in design Data Models form) for (1) pipe from `create_pipe` (2) dir from `owner_only_dir` (3) file `f` via `std::fs::write` (4) file `t` via `auth::write_private`. Asserts only that reads succeed. Existing tests unchanged.
    - `support/mod.rs` on D: probe of design D5 (`Daemon::orca_install_dir`, default `Some(<scratch>/orca-install)` empty dir, passed to `Opts.engine.orca_install_dir`).
    - Local: `cargo clippy -p pernix-api -p pernix-daemon --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` (see header note); host `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test -p pernix-daemon --locked` on macOS green (D5 probe does not break macOS).
    - One commit on D. `git push -u origin avataraps/spec-windows-green-diag` once. Find run: `gh run list --branch avataraps/spec-windows-green-diag --json databaseId,headSha`; wait with `timeout 5400 gh run watch <id>`.
    - Read every job log. For each failing step and test: step, test, error line, job id, cause class (product, test, runner).
    - `git switch` back to the task branch. Create `docs/specs/2026-11-30-windows-green/ci-evidence.md`: sections Ledger (design Data Models row; row 1 = this run), U1-U9 table (passed / failed with failures), ACE dump (full, verbatim, plus `whoami /user` output), Dist (both targets: result, asset names or error). Commit there.
    - Never merge D, never open a PR for D, never delete D.
  - Acceptance: report carries the full ACE dump (every ACE: object, type, flags, mask, SID, EqualSid result, account) and U1-U9 results with failure list and cause class; one Build pipeline run used (row 1); dist result for both targets stated; any `user=false` ACE, missing or unprotected DACL flagged first in the report as a possible security defect (design Error Handling 1).
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR, one push to D only, continue-on-error only on D, no new action or dependency, no co-author lines).

- [ ] 3 Web path test separator-independent (R2, design D6)
  - Deps: 1
  - Files: web/src/annotate/blocks.test.ts
  - Agent: any
  - Verify: in web/: `pnpm run typecheck && pnpm run lint && pnpm test` green; `git diff --name-only` = Files
  - Purpose: `parseDoc is imported only by AnnotateView` compares `/` paths on every OS.
  - Read first: design.md D6; requirements.md F4, R2.
  - Steps:
    - `blocks.test.ts:219`: `.map((f) => relative(src, f).split(sep).join("/"))`, `relative` and `sep` from `node:path`. Expected list and filter unchanged.
    - R2.2: filter lines unchanged, so any other non-test file naming `parseDoc` still fails the test; state this in the report.
    - Commit on S. Do not push.
  - Acceptance: test green on macOS; diff is the map line and the import line only; no product change.
  - Safety: S (pnpm scratch store + index.db stat, no-writes-outside rule, no push, no co-author lines).

- [ ] 4 Test-support Orca install dir, test-only proof (R3, design D5, D5 ruling)
  - Deps: 2
  - Files: crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/support/world.rs, crates/pernix-daemon/tests/perf.rs, crates/pernix-daemon/tests/soak.rs, crates/pernix-daemon/tests/alloc.rs, crates/pernix-daemon/tests/install_dir.rs
  - Agent: any
  - Verify: `cargo test -p pernix-daemon -p pernix-cli --locked` green on macOS; `cargo test -p pernix-api --lib --locked peer::` green (`windows_no_install_dir_orca_running_is_unknown` unchanged); Windows cross-clippy per header for pernix-daemon; `git diff --name-only` within Files
  - Purpose: CLI peers in daemon/CLI tests and `web_host` classify `Human` on Windows by the approved rule, with no product change.
  - Read first: design.md D5, D5 ruling; requirements.md F5, R3; ci-evidence.md U1/U3 table and U7 (run 46366698824: `e2e:daemon` passed with the D5 probe; no `pernix-daemon` perf, soak, alloc or world failure listed). `crates/pernix-cli/tests/common/mod.rs` includes `support/mod.rs` by `#[path]`, so the CLI suites get the same default.
  - Steps:
    - Bring the D5 change from D (`git show avataraps/spec-windows-green-diag:crates/pernix-daemon/tests/support/mod.rs` diff) or rewrite it: `Daemon::orca_install_dir: Option<PathBuf>`, default `Some(<scratch>/orca-install)` (empty dir made by `Daemon::new`), passed into `Opts.engine.orca_install_dir`.
    - `world.rs`, `perf.rs`, `soak.rs`, `alloc.rs` configs: run 46366698824 shows none failing for this cause, so leave them unless the D5 ruling test needs a line there.
    - D5 ruling: the default is test support only and cannot reach a production build. Use a cfg or a type only tests construct, and add `crates/pernix-daemon/tests/install_dir.rs` (or a test in an existing support-using file if that fits better, then list it) asserting: production `pernixd` resolves no install dir without `--orca-install-dir` (call the production flag/opts path, not support), and the scratch default exists only in `tests/support/`. Reason in the report why `xtask dist` (bins `pernix`, `pernixd` only, `xtask/src/release.rs:232-241`) never builds support or `examples/web_host.rs`.
    - Do not touch `crates/pernix-api/src/peer/`, routes, or `crates/pernix-daemon/src/` (R3.2, NG5). If the ruling test needs a production-code seam, stop and ask.
    - Commit on S. Do not push.
  - Acceptance: macOS daemon and CLI suites green; R3.3 unit test unchanged and green; ruling test present and green; product code unchanged.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p` first and fake-orca rebuild, no #[ignore], no push, no co-author lines).

- [ ] 6 DACL tests rewritten on binary-SID ACE walk (R1, design D4)
  - Deps: 2
  - Files: crates/pernix-api/src/listen.rs
  - Agent: any
  - Verify: Windows cross-clippy per header for pernix-api; host `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test -p pernix-api --locked` green; `git diff` touches only `listen::win::tests` (product fns `owner_only_dir`, `create_pipe`, `user_sid` unchanged)
  - Purpose: prove owner-only DACL of pipe, data dir and child files on Windows without SDDL text or ACE counts.
  - Foreman ruling msg_bb943f2cc8db: R1 checkpoint accepted as test fault (ACE dump of run 46366698824: every ACE is the owner SID, pipe and dir DACLs present and protected). This task is released.
  - Read first: design.md D3, D4, Error Handling 1; requirements.md F3, F6, R1, R1 ruling; ci-evidence.md sections Security check and ACE dump.
  - Steps:
    - Bring the ACE walker (`Ace`, `Dacl`, `dacl_of`) from D (`git show avataraps/spec-windows-green-diag:crates/pernix-api/src/listen.rs`) by copying that code or rewriting it; never merge or cherry-pick D's workflow or support changes. Do not bring `ace_dump`.
    - Rewrite `pipe_dacl_is_owner_only` and `dir_dacl_is_owner_only_and_inherited` per design D4: present + protected (child files: present), non-empty, every ACE `ACCESS_ALLOWED_ACE_TYPE` and `EqualSid` with token user; pipe and dir have a non-inherit-only ACE covering `FILE_ALL_ACCESS` or `GENERIC_ALL`; dir has a user ACE with `OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE`; child files `f` (`std::fs::write`) and `t` (`auth::write_private`) every ACE user SID (R1.3). Failure message prints SDDL and ACE list. No ACE count, no SDDL text match (R1.4, R1.7). Keep the second-first-instance pipe check.
    - Commit on S. Do not push.
  - Acceptance: tests compile for Windows (cross-clippy); product DACL code unchanged (R1.6); report quotes the foreman ruling id msg_bb943f2cc8db.
  - Safety: S (no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p pernix-api` first, no #[ignore], no new windows-sys feature, no push, no co-author lines).

- [ ] 10 pernix-cli migrate "internal: unexpected response from pernixd" on Windows, cause first (W5, product candidate, data safety)
  - Files: crates/pernix-cli/src/migrate/mod.rs, crates/pernix-cli/src/conn.rs, crates/pernix-cli/src/http.rs, crates/pernix-api/src/migrate.rs
  - Agent: any
  - Verify: host `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test -p pernix-cli -p pernix-api --locked` green on macOS; Windows cross-clippy per header for pernix-cli and pernix-api; report has the cause statement and the user-machine verdict; `git diff --name-only` within Files
  - Purpose: 25 `pernix-cli --test migrate` tests exit 1 with `internal: unexpected response from pernixd` on `windows-2025` (run 46366698824, job 141673963024, e.g. `migrate.rs:120`). Foreman msg_bb943f2cc8db: possible product defect (data safety) until proved otherwise.
  - Read first: ci-evidence.md U1/U3 table; design.md D8; requirements.md R5; foreman ruling msg_bb943f2cc8db (in this block).
  - Steps:
    - Name the cause from code and the job log before any edit: `gh api repos/Pernix-Labs/pernix-marketplace/actions/jobs/141673963024/logs`. The message is printed at `crates/pernix-cli/src/migrate/mod.rs:260, 328, 492, 552`; find which branch fires and what the daemon actually sent (status, body). Hypotheses to confirm or reject: H1 the daemon refuses a Windows path in the request (`\\?\` verbatim prefix from canonicalize, seen in `missing_source_exits_5`) with a body shape the CLI does not decode; H2 the pipe transport returns a short or split body for the larger migrate responses. Other CLI suites pass on Windows, so diff migrate's call path against theirs.
    - Report states: the cause with file:line; whether it is real behaviour on a user's Windows machine or runner-only; whether user data (sources, `~/.pernix` store) could be left half-migrated by it.
    - Fix at cause. A product fix is expected to be Windows-scoped. IF the fix changes macOS or Linux behaviour THEN ask the coordinator first. IF you conclude it is a test fault THEN ask the coordinator with the evidence before changing any test (the foreman decides), and do not edit `crates/pernix-cli/tests/`. IF the fix site is outside Files THEN ask (DAG revision).
    - Commit on S. Do not push (task 7 pushes; Windows proof is run row 3).
  - Acceptance: cause named with evidence; user-machine verdict stated; fix at cause with no test weakened; macOS suites green.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p` first and fake-orca rebuild, no push, no co-author lines).

- [ ] 11 pernix-cli alloc `item show --json` 14 allocations over 10 on Windows, cause first (W5, product candidate)
  - Deps: 10
  - Files: crates/pernix-cli/src/conn.rs, crates/pernix-cli/src/http.rs
  - Agent: any
  - Verify: `cargo test -p pernix-cli --test alloc --locked` green on macOS with the budget unchanged; Windows cross-clippy per header for pernix-cli; `git diff --name-only` within Files
  - Purpose: `hot_path_uncaptured` and `hot_path_allocations` fail on `windows-2025` (`alloc.rs:214` `item show --json: 14 allocations over 10`, job 141673963024).
  - Read first: ci-evidence.md U1/U3 table; task 10 report (shared transport files); requirements.md R5.3.
  - Steps:
    - Name the cause from code and the job log: which allocations the Windows client path adds over macOS/Linux (named-pipe connect and read in `conn.rs`/`http.rs` are the candidates; confirm). Re-check after task 10's fix, which may change the same path.
    - Report states: cause with file:line; real behaviour on a user's Windows machine or runner-only.
    - Fix at cause, Windows-scoped. IF the fix changes macOS or Linux behaviour, or any test budget (`alloc.rs` limits) THEN ask the coordinator first; never raise the budget without a ruling. IF the fix site is outside Files THEN ask.
    - Commit on S. Do not push.
  - Acceptance: cause named; verdict stated; budget unchanged; macOS alloc suite green.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p` first and fake-orca rebuild, no push, no co-author lines).

- [ ] 12 pernix-engine journal `failed_append_cut_back` on Windows, cause first (W5, product candidate, data safety)
  - Files: crates/pernix-engine/src/journal.rs
  - Agent: any
  - Verify: `cargo test -p pernix-engine --all-features --locked --test journal` green on macOS; Windows cross-clippy per header for pernix-engine with `--all-features`; `git diff --name-only` within Files
  - Purpose: `journal.rs:676` length left 132, right 108 on `windows-2025` (job 141673963024): a failed append is not cut back. Foreman msg_bb943f2cc8db: possible product defect (data safety) until proved otherwise.
  - Read first: ci-evidence.md U1/U3 table; foreman ruling msg_bb943f2cc8db (in this block).
  - Steps:
    - Name the cause before any edit. Candidate to confirm: `Journal::append` (`crates/pernix-engine/src/journal.rs:1058-1068`) cuts back with `let _ = self.file.set_len(len)` on a file opened with `OpenOptions::new().append(true)` (`:1033`); on Windows an append-only handle lacks `FILE_WRITE_DATA`, so `set_len` fails and the error is dropped. Check the other `set_len` sites (`:998-1018`).
    - Report states: cause with file:line; real behaviour on a user's Windows machine or runner-only; what a left fragment does at load (`fold_glued`) and whether data can be lost.
    - Fix at cause, Windows-scoped. IF the fix changes macOS or Linux behaviour (for example a different open mode on every OS) THEN ask the coordinator first. IF you conclude it is a test fault THEN ask with evidence before touching the test.
    - Commit on S. Do not push.
  - Acceptance: cause named; verdict stated; no test changed; macOS journal suite green.
  - Safety: S (no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p pernix-engine` first, no push, no co-author lines).

- [ ] 13 pernix-svc capture `path_env` host `Path` rules on Windows, cause first (W5, product candidate)
  - Files: crates/pernix-svc/src/capture.rs
  - Agent: any
  - Verify: `cargo test -p pernix-svc --locked` green on macOS; tripwire `crates/pernix-svc/tests/tripwire.rs` green; Windows cross-clippy per header for pernix-svc; `git diff --name-only` within Files
  - Purpose: `capture::tests::{control_char_dirs_skipped, defaults_dropped_and_none, order_dedupe_defaults, relative_dirs_and_windows_ignored}` panic at `capture.rs:90,105,120,132` (`unwrap()` on `None`) on `windows-2025` (job 141673963024).
  - Read first: ci-evidence.md U1/U3 table; requirements.md R5.3, NG4.
  - Steps:
    - Name the cause: `path_env` (`capture.rs:24-36`) splits and checks with host rules (`std::env::split_paths`, `Path::is_absolute`) while the tests pass a macOS/Linux target `os`. Read the product caller `crates/pernix-cli/src/svc.rs:373` (`ctx.os()`): can a user's Windows machine ever call it with a non-Windows `os`?
    - Report states: real behaviour on a user's Windows machine or runner-only, with the caller evidence.
    - Fix at cause without weakening: either the function applies the target `os` rules (product change; IF it alters macOS or Linux output THEN ask first) or the tests build inputs valid on the host. A platform cfg that drops these checks on Windows is weakening: if no other fix holds, ask with evidence (open question for the human).
    - Commit on S. Do not push.
  - Acceptance: cause and verdict stated; the four tests keep their assertions; macOS suite and tripwire green.
  - Safety: S (never a real service manager, tripwire green, no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p pernix-svc` first, no push, no co-author lines).

- [ ] 14 build.yml: upload Playwright test-results on e2e failure (foreman msg_2db3d40265c8)
  - Deps: 2
  - Files: .github/workflows/build.yml
  - Agent: any
  - Verify: `git diff` of build.yml is exactly the two new steps below; YAML indentation matches the neighbouring steps; run row 2 (task 5) shows the workflow parsed and jobs ran
  - Purpose: keep traces of the next CI e2e failure (lost for `limit.spec.ts:108` and `:62`).
  - Steps:
    - In job `web`, directly after `- run: pnpm run e2e`, add a step: `if: failure()`, `uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2`, `with:` `name: web-test-results-${{ matrix.os }}`, `path: web/test-results`, `retention-days: 7`.
    - In job `embed`, directly after the `e2e:daemon` step, the same step with `name: embed-test-results-${{ matrix.os }}`, `path: web/test-results`.
    - Check the sha matches the one `.github/workflows/release.yml` uses (`grep upload-artifact .github/workflows/release.yml`). Nothing else in build.yml changes.
    - Commit on S. Do not push.
  - Acceptance: two steps added, nothing else; same pinned sha as release.yml.
  - Safety: S (no new action beyond this foreman-approved one, no push, no co-author lines).

- [ ] 15 macOS web e2e `filters.spec.ts:218` "[desktop] focuses search on desktop", cause first (foreman msg_b53dbb53528d)
  - Files: web/e2e/filters.spec.ts
  - Agent: any
  - Verify: in web/: `pnpm run typecheck && pnpm run lint`; the before/after repeat-each counts from this task's report; `git diff --name-only` within Files
  - Purpose: `:224` `expect(locator).toBeFocused()` timed out (5000 ms) on `getByRole('textbox', { name: 'Search items' })` on GitHub `macos-15` in both PR #45 runs (job 141656229598 of run 46361105472, job 141656208703 of run 46361099038).
  - Read first: ci-evidence.md section Non-Windows failures; design.md D7 method; requirements.md R5.2, R5.3.
  - Steps:
    - Read both job logs (`gh api repos/Pernix-Labs/pernix-marketplace/actions/jobs/<id>/logs`) and the test and the component it focuses. Name the cause (for example window focus on a hosted runner, an autofocus raced by hydration, a key shortcut that needs a focused page).
    - Ask the coordinator "evidence slot?" and wait. Then in web/: `pnpm install --frozen-lockfile`, `pnpm run build`, `pnpm run e2e:install`; before counts `pnpm run e2e e2e/filters.spec.ts:218 --project=desktop --repeat-each=30 --trace=retain-on-failure`, plus `--workers=20` load variant.
    - Fix at cause in the test. IF the product is at fault (`web/src/**`) THEN stop and ask with the evidence. No retry, no timeout raise, no skip.
    - After counts with the same commands; the whole `filters.spec.ts` once on both projects: green.
    - Commit on S. Do not push (task 5's run row 2 tests it on `macos-15`).
  - Acceptance: named cause from both logs; before/after table; test-only change unless a ruling says otherwise.
  - Safety: S (pnpm scratch store + index.db stat, "evidence slot?" before long runs, no-writes-outside rule, no push, no co-author lines).

- [ ] 16 `limit.spec.ts:62` "[mobile] D10: no PUT before confirm" flake, cause first
  - Deps: 1
  - Files: web/e2e/limit.spec.ts
  - Agent: any
  - Verify: in web/: `pnpm run typecheck && pnpm run lint`; before/after counts in the report; `git diff --name-only` within Files
  - Purpose: `:62` failed 1 of 2 whole-file local runs (~33.5 s, 30 s timeout signature, trace lost); `:108` had the same CI signature (run 46361105472, job 141656229778) and never reproduced alone (0/260 per project, task 1).
  - Read first: design.md D7 (H2, method); task 1 commit 08fe9962 and journal rows for coord 1; requirements.md R5.2, R5.3.
  - Steps:
    - Ask the coordinator "evidence slot?" and wait. In web/: `pnpm install --frozen-lockfile`, `pnpm run build`, `pnpm run e2e:install`.
    - Before counts on the whole file: `pnpm run e2e e2e/limit.spec.ts --project=desktop --project=mobile --repeat-each=20 --trace=retain-on-failure`, plus a `--workers=20` load variant. Keep every failure trace; read `test-results/**/trace.zip` contents or error-context.md (never open the GUI trace viewer).
    - Name the cause from a kept trace (which action waited, on what). Fix at cause in the test; IF product code is at fault THEN stop and ask. No blind fix, no retry, no timeout raise, no skip.
    - IF not reproduced THEN commit nothing and report the counts (foreman decides).
    - After counts with the same commands and N.
    - Commit on S. Do not push.
  - Acceptance: before/after table (test, project, variant, failures/runs); named cause or "not reproduced" with counts.
  - Safety: S (pnpm scratch store + index.db stat, "evidence slot?" before long runs, no-writes-outside rule, no push, no co-author lines).

- [ ] 17 Windows web e2e `system.spec.ts:402` copied report line breaks, and "16 did not run" (W5)
  - Deps: 1
  - Files: web/e2e/system.spec.ts, web/playwright.config.ts
  - Agent: any
  - Verify: in web/: `pnpm run typecheck && pnpm run lint`; `pnpm run e2e e2e/system.spec.ts` green on both projects; `git diff --name-only` within Files
  - Purpose: `[desktop]` and `[mobile]` `system.spec.ts:402` fail at `:420` `toContain("\nFootprint\nCPU: ...\n")` on `windows-2025` (job 141673963463); the run also reports 16 did not run (ubuntu run 46361105472 too).
  - Read first: ci-evidence.md U6 table; requirements.md R5.2, R5.3.
  - Steps:
    - Confirm from the job log (`gh api repos/Pernix-Labs/pernix-marketplace/actions/jobs/141673963463/logs`) and the code that the copied text has `\r\n` and where it comes from: the browser clipboard on Windows, or the product's copy-report builder. IF the product writes `\r\n` or the user-visible copy is wrong THEN stop and ask.
    - Fix at cause in the test without weakening: the assertion keeps every line and its order (for example normalise `\r\n` to `\n` on the read side only if the clipboard is the cause).
    - "16 did not run": confirm the cause. Candidate: project `perf` in `web/playwright.config.ts` has `dependencies: ["desktop", "mobile"]`, so any failure there skips it. IF that is the cause THEN no config change (the dependency is correct) and the report says so; IF another cause THEN fix it here or ask.
    - Ask the coordinator "evidence slot?" before any whole-suite or repeat-each run.
    - Commit on S. Do not push.
  - Acceptance: CRLF cause confirmed with evidence; assertion still checks every line; "did not run" cause named.
  - Safety: S (pnpm scratch store + index.db stat, "evidence slot?" before long runs, no-writes-outside rule, no push, no co-author lines).

- [ ] 18 pernix-cli test-class Windows assumptions (W5)
  - Files: crates/pernix-cli/tests/commands.rs, crates/pernix-cli/tests/common/mod.rs, crates/pernix-cli/tests/item_start.rs, crates/pernix-cli/tests/migrate.rs, crates/pernix-cli/tests/system.rs
  - Agent: any
  - Verify: `cargo test -p pernix-cli --locked` green on macOS; Windows cross-clippy per header for pernix-cli; `git diff --name-only` within Files
  - Purpose: five test-class failures in one crate's test files (job 141673963024), each its own cause:
    - (a) `commands` `inline_body_over_the_limit_is_too_large_before_sending`: `common/mod.rs:101` spawn error 206 "The filename or extension is too long." The argv exceeds the Windows command-line limit.
    - (b) `item_start` `worker_start_argv_from_matrix`: `item_start.rs:152` spec file under `...\home\pernix-start-*.md`, not scratch `tmp`; Windows temp dir comes from `TMP`/`TEMP`.
    - (c) `migrate` `missing_source_exits_5`: `migrate.rs:171` message has `\` separators, the test expects `docs/specs`.
    - (d) `migrate` `orca_on_path_never_run`: `migrate.rs:942` `link persona: Os { code: 2, NotFound }` in fixture link setup.
    - (e) `system` `system_json_new_fields`: `system.rs:306` expects the unix socket path, Windows reports `\\.\pipe\pernix-fake-<pid>-<n>`.
  - Read first: ci-evidence.md U1/U3 table; requirements.md R5, NG4.
  - Steps:
    - Per item: confirm the cause from code and the job log before editing. IF any item is product behaviour (for example (a): does the product itself pass a body over the Windows argv limit? (b): does the product pick the temp dir wrongly?) THEN stop and ask.
    - Fix each test's POSIX assumption without weakening: the check still proves the same requirement on Windows (for example (a) keeps "too large before sending" with an input that exercises the size check without the OS argv limit, or reads it from a file/stdin if the CLI supports that; (e) asserts the platform's socket form per `cfg` with both arms checking a value).
    - Commit on S. Do not push.
  - Acceptance: each item's cause stated; no check removed; macOS suite green.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p` first and fake-orca rebuild, no #[ignore], no push, no co-author lines).

- [ ] 19 pernix-engine test-class Windows assumptions (W5)
  - Files: crates/pernix-engine/tests/limit.rs, crates/pernix-engine/tests/liveness.rs, crates/pernix-engine/tests/migrate.rs, crates/pernix-engine/tests/project.rs
  - Agent: any
  - Verify: `cargo test -p pernix-engine --all-features --locked` green on macOS; Windows cross-clippy per header for pernix-engine with `--all-features`; `git diff --name-only` within Files
  - Purpose: four failures (job 141673963024), each its own cause:
    - (a) `limit` `boot_planned_before_open_is_capacity_blocked`: `limit.rs:464` "a Planned item ahead of the open one"; candidate: relies on directory scan order.
    - (b) `liveness` `observations_write_nothing`: `liveness.rs:772` error 33 "another process has locked a portion of the file"; candidate: the test's tree read opens a file the daemon holds locked.
    - (c) `migrate` `migrate_stores_no_own_auto_values`: `migrate.rs:1512` `/` path suffix match.
    - (d) `project` `write_fans_out_own_login_only`: `project.rs:907` filter `contains("/project/")` returns `[]`.
  - Read first: ci-evidence.md U1/U3 table; requirements.md R5, NG4.
  - Steps:
    - Triage first per item from code and log. (a) and (b) can be product: IF boot planning depends on scan order (a), or a product reader can hit the locked file on a user's Windows machine (b), THEN stop and ask with the evidence.
    - Fix each test's assumption without weakening (separator-independent path compare, explicit order the requirement defines, read only what the test owns).
    - Commit on S. Do not push.
  - Acceptance: each cause stated; no check removed; macOS suite green.
  - Safety: S (no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p pernix-engine` first, no #[ignore], no push, no co-author lines).

- [ ] 20 pernix-daemon support pipe client "All pipe instances are busy" (W5)
  - Deps: 4
  - Files: crates/pernix-daemon/tests/support/mod.rs
  - Agent: any
  - Verify: `cargo test -p pernix-daemon -p pernix-cli --locked` green on macOS; Windows cross-clippy per header for pernix-daemon; `git diff --name-only` within Files
  - Purpose: `actors` `claim_rules_reasons_read_now_and_foreman` fails at `support/mod.rs:757` `open cli pipe: Os { code: 231, "All pipe instances are busy." }` (job 141673963024).
  - Read first: ci-evidence.md U1/U3 table; task 4 commit (same file).
  - Steps:
    - Confirm the cause: the support client opens the pipe once without waiting for a free instance. Read the product client (`crates/pernix-cli/src/conn.rs`): IF it has the same gap (no wait/retry on `ERROR_PIPE_BUSY` within its timeout) THEN report it as a product candidate and ask; do not edit product code here.
    - Fix the support client the way the product client handles busy (or `WaitNamedPipeW` bounded by the existing deadline); no longer test timeouts, no sleep loop that hides a race.
    - Commit on S. Do not push.
  - Acceptance: cause stated; product client checked and reported; macOS suites green.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p` first and fake-orca rebuild, no push, no co-author lines).

- [ ] 21 pernix-orca `bell` `cwd_is_root` POSIX root (W5)
  - Files: crates/pernix-orca/tests/bell.rs
  - Agent: any
  - Verify: `cargo test -p pernix-orca --all-features --locked --test bell` green on macOS; Windows cross-clippy per header for pernix-orca; `git diff --name-only` within Files
  - Purpose: `bell.rs:90` left `"cwd=C:\\"`, right `"cwd=/"` on `windows-2025` (job 141673963024; U1 and U4).
  - Steps:
    - Confirm the test assumes `/` is the root. Fix: expect the platform's root as the product computes it (same requirement: cwd is the filesystem root). IF the product should report `/` on Windows THEN ask.
    - Commit on S. Do not push.
  - Acceptance: cause stated; assertion still checks the root.
  - Safety: S (fakes only, no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p pernix-orca` first, no push, no co-author lines).

- [ ] 22 xtask release fixtures checked out with CRLF (W5)
  - Files: .gitattributes
  - Agent: any
  - Verify: `cargo test -p xtask --locked` green on macOS; `git check-attr eol -- tests/fixtures/release/manifest.txt` prints `eol: lf`; `git ls-files --eol tests/fixtures/release` shows `i/lf`; `git diff --name-only` = Files
  - Purpose: `release::tests::manifest_golden` (`release.rs:616`, `\r\n` on the right) and `tests::committed_manifest_parses` (`main.rs:111`, `Err("format")`) fail on `windows-2025` (job 141673963024): `tests/fixtures/release/` (repo root) is under no `eol=lf` rule, so checkout gives CRLF to `include_str!`.
  - Steps:
    - Confirm the index holds LF (`git ls-files --eol tests/fixtures/release`). Add `/tests/fixtures/release/** text eol=lf` to `.gitattributes` beside the existing rules. IF the index holds CRLF THEN ask before renormalising.
    - No change to the tests or the parser.
    - Commit on S. Do not push.
  - Acceptance: rule added; no test or code change.
  - Safety: S (no-writes-outside rule, no push, no co-author lines).

- [ ] 5 Push S, run row 2: flakes, web path, fixture, DACL tests, build.yml upload, macOS filters, test-class fixes
  - Deps: 1, 3, 4, 6, 14, 15, 18, 19, 20, 21, 22
  - Files: docs/specs/2026-11-30-windows-green/ci-evidence.md
  - Agent: any
  - Verify: ci-evidence.md ledger row 2 matches `gh run view <id> --json jobs` (run id, sha, per-job conclusion)
  - Purpose: first Actions signal on all three OS for tasks 1, 3, 4, 6, 14, 15, 18-22. Run-budget row 2.
  - Read first: design.md D2; ci-evidence.md (ledger format, row 1).
  - Steps:
    - `git status` clean except this task's file; `git log origin/main..HEAD` lists only spec docs and S task commits (no D commit).
    - `git push origin avataraps/spec-windows-green` (no PR exists; one push run). Find the run for the pushed sha; `timeout 5400 gh run watch <id>`.
    - Read every failed job log. Ledger row 2: per job conclusion; each failure with step, test, error line, job id, cause class. Quote `pipe_dacl_is_owner_only` and `dir_dacl_is_owner_only_and_inherited` result lines from `cargo (windows-2025)` with job id (R8.2); IF either fails with a foreign SID or unprotected DACL THEN escalate at once (R1.5). Flag: Linux/macOS red on an untouched test (R6.3); `web (macos-15)` `filters.spec.ts:218` result; `web (ubuntu-24.04)` e2e result; `embed (windows-2025)` e2e:daemon result (R3.4); any uploaded test-results artifact name.
    - Commit ci-evidence.md on S. Do not push again.
  - Acceptance: one run used; row 2 complete; R1 result stated with job id; report lists every Windows failure still open and any Linux/macOS regression.
  - Safety: S (gh read-only plus this one push to S, never rerun, no co-author lines).

- [ ] 7 Push S, run row 3: product-class fixes, limit:62, Windows e2e
  - Deps: 5, 10, 11, 12, 13, 16, 17
  - Files: docs/specs/2026-11-30-windows-green/ci-evidence.md
  - Agent: any
  - Verify: ci-evidence.md ledger row 3 matches `gh run view <id> --json jobs`
  - Purpose: Windows proof for tasks 10-13, 16, 17. Run-budget row 3.
  - Read first: design.md D2; ci-evidence.md ledger.
  - Steps:
    - `git log origin/avataraps/spec-windows-green..HEAD` lists only S commits since row 2. Push S once; `timeout 5400 gh run watch <id>`.
    - Ledger row 3 as in task 5. Quote the result lines for `pernix-cli --test migrate`, `pernix-cli --test alloc`, `pernix-engine --test journal` `failed_append_cut_back`, `pernix-svc` `capture::tests` from `cargo (windows-2025)` with job id.
    - List every remaining failure on any OS (step, test, error line, job id, cause class) for a D8 revision; if none, say so.
    - Commit ci-evidence.md on S. Do not push again.
  - Acceptance: one run used; product-class results stated with job id; open-failure list ready.
  - Safety: S (gh read-only plus this one push to S, never rerun, no co-author lines).

<!--
Revision point (design D8): if row 4 (task 24) shows new failures, the coordinator revises tasks.md again
(status-only downgrade, edit, re-gate) with fix tasks and verify pushes; task 8 then gains them as Deps and task 9's
row moves. Otherwise 8 then 9.
-->

- [ ] 23 Repo-root /tests tree checks out LF (W5, extends task 22)
  - Deps: 22
  - Files: .gitattributes
  - Agent: any
  - Verify: `git check-attr text eol -- tests/fixtures/migrate/plan.md tests/fixtures/release/manifest.txt` prints `eol: lf` for both; `git ls-files --eol tests` shows no `i/crlf` and `tests/fixtures/migrate/alpha/docs/specs/2026-01-12-blob/data.bin` still `i/-text`; `git status --short` after the edit lists only `.gitattributes`; report answers the CRLF parser question with file:line; `git diff --name-only` = Files
  - Purpose: `pernix-cli --test migrate` `project_dry_run_writes_nothing` (`migrate.rs:1292`) and `project_migrate_target_project_and_skips_kept` (`migrate.rs:1381`) fail on `windows-2025` (run 46397413969, job 141774849659): `tests/fixtures/migrate/plan.md` checks out CRLF because only `/tests/fixtures/release/**` has an eol rule, so the test's `human_rulings` replace (`crates/pernix-cli/tests/migrate.rs:1242`) matches nothing.
  - Read first: ci-evidence.md run 3 failures table; task 22 rule in `.gitattributes`; foreman ruling msg_b29ae1bd236d (task 22: `.gitattributes` must not rewrite a file committed with CRLF on purpose).
  - Steps:
    - Confirm the index: `git ls-files --eol tests` (expected at task write time: 156 `i/lf`, 1 binary `i/-text`, no `i/crlf`). IF any file is `i/crlf` in the index THEN stop and ask (no renormalise, no `git add --renormalize`).
    - Add `/tests/** text=auto eol=lf` to `.gitattributes` above the existing `/tests/fixtures/release/** text eol=lf` line (later line wins, so task 22's rule keeps applying to release fixtures). `text=auto` leaves the binary `data.bin` untouched.
    - No change to tests, fixtures or product code.
    - Report-only finding for the foreman (no product edit in this task): does the product migrate reader handle a CRLF `plan.md` or spec file that a real Windows user has with `core.autocrlf=true` (git's default there)? Read `crates/pernix-cli/src/migrate/plan.rs` (`:82`, `:165`, `:187`, `:234`), `crates/pernix-cli/src/migrate/specs.rs` (`:125` strips `\r`, `:304`), `crates/pernix-cli/src/migrate/registry.rs:46` and any other reader they call. Per reader, with file:line: what that user would see (correct read, or what is mis-read: missed heading, trailing `\r` in values or ruling text, missing rulings or rows in the migrate report) and how large a fix would be (files, lines, behaviour on macOS/Linux unchanged or not). A throwaway check in the scratch dir is allowed; commit nothing for it. IF any reader mis-reads CRLF THEN state it is a real Windows defect and put it first in the worker_done body as a finding for the foreman; do not fix it in this task.
    - Commit on S. Do not push (task 24's run proves it on Windows).
  - Acceptance: one rule line added, nothing else changed; index LF confirmed; CRLF finding per reader (file:line, user-visible effect, fix size, macOS/Linux effect) in the report, any mis-read named a real Windows defect.
  - Safety: S (no-writes-outside rule, no renormalise, no push, no co-author lines).

- [ ] 24 D re-push, run row 4: every remaining Windows step at once (D8, DQ1 extension)
  - Deps: 7, 23
  - Files: docs/specs/2026-11-30-windows-green/ci-evidence.md, .github/workflows/build.yml, crates/pernix-api/src/listen.rs, crates/pernix-daemon/tests/support/mod.rs
  - Agent: any
  - Verify: `gh run view <run id> --json jobs` shows every D job completed; `git merge-base --is-ancestor <B> origin/avataraps/spec-windows-green-diag` (B = task-branch HEAD); `git diff <B> origin/avataraps/spec-windows-green-diag --stat` lists only D's diag files (build.yml, and listen.rs if `ace_dump` kept); `git log` of the task branch has no D commit; origin S unchanged by this task; ci-evidence.md has ledger row 4 and the run 4 tables
  - Isolation: worktree
  - Purpose: run 3 stopped `cargo test --workspace` at `pernix-cli --test migrate` (no `--no-fail-fast` in build.yml), so every later Windows test target, the soak, `--all-features`, `pernix-orca --all-features` and `cargo deny` steps have not run on Windows since the fixes (tasks 11-13, 18-23 unproven there). One D run shows them all. Run-budget row 4.
  - Foreman yes msg_ccc60b3f63d7 (O2: merge, no force).
  - Read first: design.md D1, D2, D8, DQ1 ruling; ci-evidence.md (ledger, run 1 and run 3 tables, Dist); task 2 block above (how D was built).
  - Files note: build.yml, listen.rs, support/mod.rs are written only on D (never on this task's branch). Only ci-evidence.md is committed on the task branch and merges back to S.
  - Steps:
    - In this task's own worktree (never switch branches in the shared S worktree): note the task branch HEAD `B` (= S HEAD with task 23). `git switch avataraps/spec-windows-green-diag`; local D must equal `origin/avataraps/spec-windows-green-diag` (`7647b2c9`), IF not THEN stop and ask. `git merge --no-ff B`.
    - Resolve merge conflicts so D's tree is S's content plus only D's diag edits: build.yml = S's file (incl. task 14 upload steps) plus D's diag edits (Windows-only `cargo`/`web`/`embed` matrix, no `check`, `whoami /user`, `--no-fail-fast` on every `cargo test`, `continue-on-error: true` on the steps design D1 names, `dist` job for both Windows targets). support/mod.rs = S's file (task 4 and 20 already carry the D5 default): drop D's hunk. listen.rs = S's file; keep D's `ace_dump` test only if it compiles over S's walker with name changes alone, else drop it and its build.yml step (R1 already passed in run 3). IF a conflict needs a judgement beyond this THEN stop and ask.
    - Local before push: `cargo fmt --all --check` exits 0; IF listen.rs changed THEN Windows cross-clippy per header for pernix-api; `git diff B HEAD --stat` lists only build.yml (and listen.rs if `ace_dump` kept).
    - Push D once, normal push: `git push origin avataraps/spec-windows-green-diag` (no force of any kind). Never push S. Find the run: `gh run list --branch avataraps/spec-windows-green-diag --json databaseId,headSha`; wait with `timeout 5400 gh run watch <id>`.
    - Read every job log (`gh api repos/Pernix-Labs/pernix-marketplace/actions/jobs/<id>/logs`). Per failing step and test: step, test, error line, job id, cause class (product, test, runner). Quote result lines with job id for: `pernix-cli --test migrate` (task 23), `pernix-cli` `commands`, `item_start`, `system` (task 18), `pernix-daemon --test actors` (task 20), `pernix-engine` `journal` `failed_append_cut_back` (task 12), `limit`, `liveness`, `migrate`, `project` (task 19), `pernix-orca --test bell` (task 21), `pernix-svc` `capture::tests` (task 13), `xtask` (task 22), DACL tests (R8.2). State U2-U5 and dist (both targets) outcomes. Any foreign SID or unprotected DACL: escalate at once (R1.5).
    - `git switch` back to the task branch. In ci-evidence.md: ledger row 4 (D, merge sha, push, purpose "discovery: every Windows step after fixes"), run 4 jobs table with step outcomes, run 4 failures table (or "none"), run 4 per-task result lines, dist both targets. Commit there.
    - Never merge D, never open a PR for D, never delete D.
  - Acceptance: one Build pipeline run used (row 4); B is an ancestor of origin D and D differs from B only in diag files; every Windows failure listed with cause class, or "none" stated; per-task Windows result lines with job id.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, no-writes-outside rule, shared CARGO_TARGET_DIR, one normal push to D only (no force), continue-on-error only on D, no new action or dependency, never rerun, no co-author lines).

- [ ] 8 Local macOS gate set (R6.1)
  - Deps: 1, 3, 4, 6, 7, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24
  - Files: docs/specs/2026-11-30-windows-green/ci-evidence.md
  - Agent: any
  - Verify: every command below exits 0; ci-evidence.md "macOS local run" section lists command, result, duration, `pmset -g batt`
  - Purpose: local macOS evidence on the final S head.
  - Read first: requirements.md R6.1, R8.1; ci-evidence.md.
  - Steps:
    - Ask coordinator "evidence slot?" and wait.
    - `cargo clean -p` every workspace member; `cargo build -p pernix-orca --features fake --bin fake-orca`; `cargo build -p pernix-store --features fake --bin fake-gh`.
    - Under `caffeinate -i -s`, each under a hard timeout, the build.yml set: `cargo fmt --all --check`; the five clippy lines; `cargo test --workspace --locked`; `PERNIX_SOAK_CPU=1 cargo test -p pernix-daemon --test soak --locked -- --test-threads=1`; `cargo test --workspace --all-features --locked`; `cargo test -p pernix-orca --all-features --locked`; the three `cargo deny` lines; web: `pnpm install --frozen-lockfile`, `typecheck`, `lint`, `pnpm test`, `build`, `e2e:install`, `e2e`; embed: `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host`, `cargo build --locked -p pernix-cli --bin pernix`, then `PERNIX_WEB_HOST=... PERNIX_CLI=... pnpm --dir web run e2e:daemon`.
    - Record results in ci-evidence.md; commit on S. Do not push.
  - Acceptance: all green; any failure reported with output (one rerun allowed only after `cargo clean -p` of the members, per standards).
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR, pnpm scratch store + index.db stat, "evidence slot?" first, battery check, no push, no co-author lines).

- [ ] 9 Final push S (run row 5) and ci-evidence.md complete for closeout (R6.2, R8)
  - Deps: 8
  - Files: docs/specs/2026-11-30-windows-green/ci-evidence.md
  - Agent: any
  - Verify: the final push row shows every job green on ubuntu-24.04, macos-15, windows-2025 incl. `check`; ci-evidence.md has every section below with only the PR-head run id left for closeout
  - Purpose: green push run on the final head and a complete evidence doc, so closeout only opens the PR and fills the pull_request run id. Run-budget row 5 (or the next free row if a revision after task 24 added verify pushes); the PR's pull_request run is row 6; the coordinator is told before run 13.
  - Read first: requirements.md R6.2, R8; design.md D2, DQ1 ruling; ci-evidence.md.
  - Steps:
    - Push S once; `timeout 5400 gh run watch <id>`. All jobs green. Any red job: report with job id and test, do not rerun, stop.
    - Complete ci-evidence.md: all ledger rows with total runs used; F3-F5 and U1-U9 table (cause class, fix commit or "passed"); W5 table (each failure: cause, user-machine verdict for tasks 10-13, fix commit); ACE dump excerpt and foreman ruling msg_bb943f2cc8db; R1 test result lines with job id and "product DACL code unchanged" (or the fix); flake before/after tables from tasks 1, 15, 16; dist both targets: run 1 and run 4 (task 24 D re-push, foreman yes at the revision-2 gate); task 23 CRLF reader verdict; macOS local run (task 8); placeholder line `Final PR-head run (pull_request): <filled at closeout>`; closeout notes: D branch `avataraps/spec-windows-green-diag` left on origin for the human to remove; only a tag exercises `release.yml` dist (follow-up candidate, DQ1 ruling).
    - Commit ci-evidence.md on S. Do not push again (docs-only commit rides with the PR at closeout).
  - Acceptance: final push row green on all three OS; evidence doc complete except the PR-head run id.
  - Safety: S (gh read-only plus this one push to S, never rerun, never `gh pr create`, no co-author lines).
