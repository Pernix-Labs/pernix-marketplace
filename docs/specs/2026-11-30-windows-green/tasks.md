---
status: approved
createdAt: 2026-11-30T06:00:45Z
updatedAt: 2026-11-30T06:03:13Z
approvedAt: 2026-11-30T06:03:13Z
completedAt: null
---

# Tasks: Windows green (every Windows job of the Build pipeline passes)

**Spec ID:** 2026-11-30-windows-green
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar: see the orca-spec-workflow tasks template. Checkboxes = plan notation, never ticked.
Order: 1 flakes (W1) || 2 diag on D (worktree) -> 3 web path test (deps 1) ; 4 fixture install dir (deps 2)
-> 5 push S run row 2 (deps 1, 3, 4) ; 6 DACL rewrite (deps 2, held by coordinator behind foreman gate on the
ACE dump) -> 7 push S run row 3 (deps 5, 6) -> [revision after 2: W5 discovered-failure tasks, dist fix + one
D re-push if dist red, run rows 4-7] -> 8 macOS local gate set -> 9 final push S run row 8 + ci-evidence.md.
PR creation and its pull_request run (row 9) are the coordinator's at closeout; closeout fills that run id.
Max 2 live workers. Same-file pairs ordered by Deps: ci-evidence.md (2, 5, 7, 8, 9), listen.rs (2 on D only, 6),
support/mod.rs (2 on D only, 4). Pushes (2, 5, 7, 9 and any revision push) are serialized by Deps.

Branches: S = avataraps/spec-windows-green (shared spec worktree). D = avataraps/spec-windows-green-diag (task 2's
own worktree only). D is never merged into S, never PR'd, never deleted by an agent (no remote deletes).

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
  - Read first: design.md D5, D5 ruling; requirements.md F5, R3; task 2 report (U1, U7 results with the probe; whether perf/soak/alloc/world configs failed on Windows).
  - Steps:
    - Bring the D5 change from D (`git show avataraps/spec-windows-green-diag:crates/pernix-daemon/tests/support/mod.rs` diff) or rewrite it: `Daemon::orca_install_dir: Option<PathBuf>`, default `Some(<scratch>/orca-install)` (empty dir made by `Daemon::new`), passed into `Opts.engine.orca_install_dir`.
    - Same change in `world.rs`, `perf.rs`, `soak.rs`, `alloc.rs` configs only if task 2 shows them failing on Windows for this cause; else leave them.
    - D5 ruling: the default is test support only and cannot reach a production build. Use a cfg or a type only tests construct, and add `crates/pernix-daemon/tests/install_dir.rs` (or a test in an existing support-using file if that fits better, then list it) asserting: production `pernixd` resolves no install dir without `--orca-install-dir` (call the production flag/opts path, not support), and the scratch default exists only in `tests/support/`. Reason in the report why `xtask dist` (bins `pernix`, `pernixd` only, `xtask/src/release.rs:232-241`) never builds support or `examples/web_host.rs`.
    - Do not touch `crates/pernix-api/src/peer/`, routes, or `crates/pernix-daemon/src/` (R3.2, NG5). If the ruling test needs a production-code seam, stop and ask.
    - Commit on S. Do not push.
  - Acceptance: macOS daemon and CLI suites green; R3.3 unit test unchanged and green; ruling test present and green; product code unchanged.
  - Safety: S (LIVE ORCA FORBIDDEN, fakes only, scratch HOME, explicit unset lines, no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p` first and fake-orca rebuild, no #[ignore], no push, no co-author lines).

- [ ] 5 Push S, run row 2: W1 + web path + fixture
  - Deps: 1, 3, 4
  - Files: docs/specs/2026-11-30-windows-green/ci-evidence.md
  - Agent: any
  - Verify: ci-evidence.md ledger row 2 matches `gh run view <id> --json jobs` (run id, sha, per-job conclusion)
  - Purpose: first Actions signal for tasks 1, 3, 4 on all three OS. Run-budget row 2.
  - Read first: design.md D2; ci-evidence.md (ledger format, row 1).
  - Steps:
    - `git status` clean except this task's file; `git log origin/main..HEAD` lists only spec docs and tasks 1-4 commits (no D commit).
    - `git push origin avataraps/spec-windows-green` (no PR exists; one push run). Find the run for the pushed sha; `timeout 5400 gh run watch <id>`.
    - Read every failed job log. Ledger row 2: per job conclusion; each failure with step, test, error line, job id, cause class. Mark U items now observed. Flag: Linux/macOS red on an untouched test (R6.3), `web (ubuntu-24.04)` e2e result (W1 effect), `embed (windows-2025)` e2e:daemon result (R3.4).
    - Commit ci-evidence.md on S. Do not push again.
  - Acceptance: one run used; row 2 complete; report lists every Windows failure still open and any Linux/macOS regression.
  - Safety: S (gh read-only plus this one push to S, never rerun, no co-author lines).

- [ ] 6 DACL tests rewritten on binary-SID ACE walk (R1, design D4) — held behind foreman gate on the ACE dump
  - Deps: 2
  - Files: crates/pernix-api/src/listen.rs
  - Agent: any
  - Verify: Windows cross-clippy per header for pernix-api; host `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test -p pernix-api --locked` green; `git diff` touches only `listen::win::tests` (product fns `owner_only_dir`, `create_pipe`, `user_sid` unchanged)
  - Purpose: prove owner-only DACL of pipe, data dir and child files on Windows without SDDL text or ACE counts.
  - Gate: the coordinator holds this task until the foreman has read task 2's ACE dump. Foreman accepts "test fault" only if every ACE is the owner's SID. IF the dump shows any foreign SID (`user=false`), a missing or unprotected DACL THEN this task does not run as a rewrite: it becomes an escalation (product security defect, R1.5) and the coordinator revises the plan.
  - Read first: design.md D3, D4, Error Handling 1; requirements.md F3, F6, R1, R1 ruling; ci-evidence.md ACE dump; foreman ruling on the dump (from the coordinator).
  - Steps:
    - Bring the ACE walker (`Ace`, `Dacl`, `dacl_of`) from D (`git show avataraps/spec-windows-green-diag:crates/pernix-api/src/listen.rs`) by copying that code or rewriting it; never merge or cherry-pick D's workflow or support changes. Do not bring `ace_dump`.
    - Rewrite `pipe_dacl_is_owner_only` and `dir_dacl_is_owner_only_and_inherited` per design D4: present + protected (child files: present), non-empty, every ACE `ACCESS_ALLOWED_ACE_TYPE` and `EqualSid` with token user; pipe and dir have a non-inherit-only ACE covering `FILE_ALL_ACCESS` or `GENERIC_ALL`; dir has a user ACE with `OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE`; child files `f` (`std::fs::write`) and `t` (`auth::write_private`) every ACE user SID (R1.3). Failure message prints SDDL and ACE list. No ACE count, no SDDL text match (R1.4, R1.7). Keep the second-first-instance pipe check.
    - Commit on S. Do not push.
  - Acceptance: tests compile for Windows (cross-clippy); product DACL code unchanged (R1.6); report quotes the foreman ruling id.
  - Safety: S (no-writes-outside rule, shared CARGO_TARGET_DIR with `cargo clean -p pernix-api` first, no #[ignore], no new windows-sys feature, no push, no co-author lines).

- [ ] 7 Push S, run row 3: DACL tests on Windows
  - Deps: 5, 6
  - Files: docs/specs/2026-11-30-windows-green/ci-evidence.md
  - Agent: any
  - Verify: ci-evidence.md ledger row 3 matches `gh run view <id> --json jobs`
  - Purpose: R1 proof on `windows-2025`; next Windows signal. Run-budget row 3.
  - Read first: design.md D2; ci-evidence.md ledger.
  - Steps:
    - `git log origin/avataraps/spec-windows-green..HEAD` lists task 6 (and only S commits since row 2). Push S once; `timeout 5400 gh run watch <id>`.
    - Ledger row 3 as in task 5. Quote `pipe_dacl_is_owner_only` and `dir_dacl_is_owner_only_and_inherited` result lines from job log of `cargo (windows-2025)` with job id (R8.2). IF either fails with a foreign SID or unprotected DACL THEN escalate at once (R1.5).
    - List every remaining Windows failure for the revision (W5).
    - Commit ci-evidence.md on S. Do not push again.
  - Acceptance: one run used; R1 result stated with job id; open-failure list ready for the tasks.md revision.
  - Safety: S (gh read-only plus this one push to S, never rerun, no co-author lines).

<!--
Revision point (design D8): after task 2 (and refreshed by tasks 5, 7) the coordinator revises tasks.md
(status-only downgrade, edit, re-gate) to add: one W5 fix task per discovered failure class (cause, Files, Deps);
if the diag dist job was red, a dist fix task on S and one D re-push task (run row 7, D rebased onto S, design
DQ1 ruling); S verify pushes (rows 4-6). Task 8 then gains those tasks as Deps. Budget: 15 runs; coordinator told
before run 13.
-->

- [ ] 8 Local macOS gate set (R6.1)
  - Deps: 7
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

- [ ] 9 Final push S (run row 8) and ci-evidence.md complete for closeout (R6.2, R8)
  - Deps: 8
  - Files: docs/specs/2026-11-30-windows-green/ci-evidence.md
  - Agent: any
  - Verify: run row 8 shows every job green on ubuntu-24.04, macos-15, windows-2025 incl. `check`; ci-evidence.md has every section below with only the PR-head run id left for closeout
  - Purpose: green push run on the final head and a complete evidence doc, so closeout only opens the PR and fills the pull_request run id.
  - Read first: requirements.md R6.2, R8; design.md D2, DQ1 ruling; ci-evidence.md.
  - Steps:
    - Push S once (row 8); `timeout 5400 gh run watch <id>`. All jobs green. Any red job: report with job id and test, do not rerun, stop.
    - Complete ci-evidence.md: ledger rows 1-8 with total runs used; F3-F5 and U1-U9 table (cause class, fix commit or "passed"); ACE dump excerpt and foreman ruling id; R1 test result lines with job id and "product DACL code unchanged" (or the fix); flake before/after table from task 1; dist both targets result (and D re-push row if used); macOS local run (task 8); placeholder line `Final PR-head run (pull_request): <filled at closeout>`; closeout notes: D branch `avataraps/spec-windows-green-diag` left on origin for the human to remove; only a tag exercises `release.yml` dist (follow-up candidate, DQ1 ruling).
    - Commit ci-evidence.md on S. Do not push again (docs-only commit rides with the PR at closeout).
  - Acceptance: row 8 green on all three OS; evidence doc complete except the PR-head run id.
  - Safety: S (gh read-only plus this one push to S, never rerun, never `gh pr create`, no co-author lines).
