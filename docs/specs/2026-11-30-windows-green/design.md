---
status: approved
createdAt: 2026-11-30T05:57:07Z
updatedAt: 2026-11-30T05:59:11Z
approvedAt: 2026-11-30T05:59:11Z
---

# Design: Windows green (every Windows job of the Build pipeline passes)

**Spec ID:** 2026-11-30-windows-green
**Requirements:** [requirements.md](./requirements.md) (approved, foreman msg_4897611c5b29, rulings Q1-Q3, R1 checkpoint, evidence slot)

## Overview

Branches:
- `avataraps/spec-windows-green` (spec branch, S): docs + fixes. Base main `5076f35`. PR opened only at the end.
- `avataraps/spec-windows-green-diag` (diag branch, D): S at its first commit + one diag commit. Pushed once before fixes. Never merged, never PR'd, never deleted by an agent. Closeout names it for the human to remove.

Work streams:
- **W1 flakes (Q1).** Linux `web` e2e `limit.spec.ts:108`, `system.spec.ts:289`. Independent, first in DAG.
- **W2 discovery (R4, Q2, Q3, R1 dump).** One diag push shows U1-U9 and dumps ACEs.
- **W3 DACL (R1).** Foreman checkpoint on the dump, then test rewrite.
- **W4 known test faults (R2, R3).** Web path test, peer fixture install dir.
- **W5 discovered failures (R5).** Fixes for what W2 shows. tasks.md revised after W2 if new classes appear.
- **W6 verify + evidence (R6, R8).** Windows verify pushes on S, local macOS gate set, PR, final run, `ci-evidence.md`.

```mermaid
graph TD
  W1[W1 flake fixes Linux e2e] --> V
  D[W2 diag commit + push on D] --> L[read logs, ledger, ACE dump]
  L --> FC{{foreman checkpoint: ACE dump}}
  FC -->|all ACEs owner SID| R1[W3 DACL test rewrite on S]
  FC -->|foreign SID| SEC[escalate: product security defect]
  W4a[W4 web path test] --> V
  W4b[W4 fixture install dir] --> V
  L --> W5[W5 discovered fixes, dist fix if red]
  R1 --> V[W6 S push: Windows verify run]
  W5 --> V
  V --> M[local macOS gate set, evidence slot]
  M --> PR[gh pr create, final run 3 OS]
  PR --> E[ci-evidence.md]
```

## Code Reuse Analysis

### Existing Components to Leverage
- **`listen::win` (`crates/pernix-api/src/listen.rs:315-560`)**: `owner_only_dir`, `create_pipe`, `user_sid`, `SecDesc`, `Handle`, `wide`, test helper `dacl_sddl`. Diag dump and R1 tests call these; product functions unchanged (R1.6).
- **`windows-sys` `Win32_Security` (workspace `Cargo.toml:29`)**: already enabled. Gives `GetAce`, `EqualSid`, `GetLengthSid`, `LookupAccountSidW`, `GetSecurityDescriptorControl`, `GetAclInformation`, `ACE_HEADER`, `ACCESS_ALLOWED_ACE`. No new feature, no new dependency.
- **`auth::write_private` (`crates/pernix-api/src/auth.rs:220`)**: real token-file write path (temp + rename). Dump and R1.3 test write a child file through it.
- **`peer::classify` unit `windows_no_install_dir_orca_running_is_unknown` (`crates/pernix-api/src/peer/mod.rs:729`)**: pure, runs on every OS. Satisfies R3.3 unchanged.
- **Test support `Daemon` (`crates/pernix-daemon/tests/support/mod.rs:404`)**: one place sets `Opts.engine.orca_install_dir` (`:535`). Shared by daemon tests, `pernix-cli` tests (`crates/pernix-cli/tests/common/mod.rs:5` `#[path]`) and `examples/web_host.rs`. One change covers R3.1 and R3.5.
- **`web/e2e/clock.ts` `advance`**: page-clock stepping for W1.
- **`xtask dist` (`xtask/src/release.rs:222`)**: builds `pernix`, `pernixd` per target, byte-scans `pernixd` for version line and web hash; never executes the binary, so `aarch64-pc-windows-msvc` cross-build on an x64 runner is checkable.
- **`build.yml` actions**: diag job reuses only actions already in `build.yml` (`checkout@v4`, `rust-cache@v2`, `pnpm/action-setup@v6.1.1`, `setup-node@v4`). No new action.

### Integration Points
- **Actions**: S and D pushes trigger `Build pipeline` (`on: [push, pull_request]`). Push to a branch with an open PR triggers two runs (seen: 46361105472 pull_request + 46361099038 push, same sha). So PR opens only at the end (budget, below).
- **gh**: read runs and job logs (`gh run list --branch`, `gh run view --json jobs`, `gh api repos/Pernix-Labs/pernix-marketplace/actions/jobs/<id>/logs`), `git push`, final `gh pr create`. Nothing else.

## Architecture

### D1. Diag commit (D only)

One commit on D on top of S's first commit (docs only). Contents:

| File | Change | Why |
|---|---|---|
| `.github/workflows/build.yml` | matrix of `cargo`, `web`, `embed` = `[windows-2025]`; drop `check` | Linux, macOS give no new info |
| same, `cargo` | new step after clippy: `whoami /user` (shell `pwsh`); new step `cargo test -p pernix-api --lib --locked listen::win::tests::ace_dump -- --exact --nocapture`; every `cargo test` step `--no-fail-fast`; every step after clippy `continue-on-error: true` | U1-U5, R1 dump |
| same, `web` | `continue-on-error: true` on `pnpm test`, `build`, `e2e:install`, `e2e` | U6 |
| same, `embed` | `continue-on-error: true` on `e2e:daemon` | U7 |
| same, new job `dist` | matrix `target: [x86_64-pc-windows-msvc, aarch64-pc-windows-msvc]`, `windows-2025`: checkout, `rustup toolchain install`, `rustup target add $T`, pnpm + node setup, `pnpm --dir web install --frozen-lockfile`, `pnpm --dir web run build`, `cargo xtask dist --target $T --version 0.0.1 --out "$RUNNER_TEMP/dist"`, `ls -l "$RUNNER_TEMP/dist"`. No upload, no tag | U9, Q2 |
| `crates/pernix-api/src/listen.rs` win tests | `ace_dump` test + ACE walker (D3) | R1 ruling |
| `crates/pernix-daemon/tests/support/mod.rs` | D5 install-dir change | lets U1 and U7 show what lies past F5 |

- `--version 0.0.1`: `dist_in` refuses any version but the workspace's (`release.rs:223`); requirements R4.3 example `0.0.0` would fail on that, not on Windows.
- `continue-on-error` on D only satisfies NG4 (never on merged workflows).
- D5 on D is a probe: same diff later lands on S by its own task. Without it U1 shows only the predicted `peer-unknown` class and U7 stays hidden; with it one run shows both.
- U8 (child file) is covered by the dump.

### D2. Run budget (R7.2, cap 15)

| # | Branch | Trigger | Purpose |
|---|---|---|---|
| 1 | D | push | diag: U1-U9, ACE dump |
| 2 | S | push | W1 flake fixes + W4 (Linux, macOS, Windows signal) |
| 3-6 | S | push | W3, W5 fixes; Windows verify; at most 4 |
| 7 | D | push (rebased D) | only if `dist` was red: re-verify dist fix (DQ1) |
| 8 | S | push | final head before PR |
| 9 | S | pull_request | `gh pr create` on final head: evidence run |
| 10-15 | — | — | reserve; any use reported to coordinator first |

Ledger in `ci-evidence.md` (R4.4): run id, branch, sha, trigger, purpose, per-job conclusion, failures (step, test, error line, job id, cause class).

### D3. ACE walker (diag dump, then R1 tests)

Test-only code in `listen::win::tests`. Written once on D, cherry-picked to S by the W3 task.

```rust
struct Ace {
    kind: u8,          // ACE_HEADER.AceType
    flags: u8,         // OI, CI, IO, ID bits
    mask: u32,
    sid: String,       // ConvertSidToStringSidW, never the SDDL alias
    is_user: bool,     // EqualSid(ace sid, token user sid)
    account: String,   // LookupAccountSidW "DOMAIN\name", "?" on failure
}
struct Dacl { present: bool, protected: bool, aces: Vec<Ace>, sddl: String }
fn dacl_of(path: &Path) -> Dacl; // GetNamedSecurityInfoW + GetSecurityDescriptorControl + GetAce loop
```

`ace_dump` (D only): token user SID + account; then `Dacl` of (1) pipe from `create_pipe` (2) dir from `owner_only_dir` (3) file `f` via `std::fs::write` (4) file `t` via `auth::write_private` in that dir. Prints one line per ACE. Asserts only that reads succeed.

### D4. R1 tests (S, after foreman checkpoint)

`pipe_dacl_is_owner_only`, `dir_dacl_is_owner_only_and_inherited` rewritten on `dacl_of`; one new check per R1.3 in the dir test (files `f` and `t`). For each object:
- `present && protected` (child files: `present` only; inherited ACEs allowed).
- `!aces.is_empty()`, every `kind == ACCESS_ALLOWED_ACE_TYPE`, every `is_user`.
- object (pipe, dir): some ACE without `INHERIT_ONLY_ACE` has `mask` covering `FILE_ALL_ACCESS` (`0x1F01FF`) or `GENERIC_ALL`.
- dir: some user ACE has `OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE`.
- failure message prints `sddl` and the `Ace` list.
- No ACE count, no SDDL text match (R1.4). Binary SID compare (R1.1, R1.7).
- Pipe test keeps `create_pipe(&name, true).is_err()` second-instance check.

### D5. Peer fixture install dir (R3)

`support::Daemon` gets `pub orca_install_dir: Option<PathBuf>`, default `Some(<scratch>/orca-install)` (empty dir, created by `Daemon::new`). `start` passes it into `Opts.engine.orca_install_dir`. Effect:
- Windows: `hint.install_dir` is `Some`, root-reached walk → `Outside`, `pernix open` mints (R3.1). No image lives under that dir, so the install-dir rule never matches.
- macOS, Linux: install-dir rule reads image paths; none under the scratch dir; outcomes unchanged.
- `peer::classify`, routes, `pernixd` flag parsing unchanged (R3.2, NG5).
- System status `daemon.orcaInstallDir` becomes the scratch path in tests. Only `stop.rs:107` names the key, not its value.
- Fixture-local configs that build `Opts` themselves (`perf.rs:78`, `soak.rs:249`, `alloc.rs:125,713`, `support/world.rs:439`) keep `None` unless U1 shows them failing; then same change.

### D6. Web path test (R2)

`web/src/annotate/blocks.test.ts:219`: `.map((f) => relative(src, f).split(sep).join("/"))` with `relative`, `sep` from `node:path`. Expected list and filter unchanged (R2.2). No product change (R2.3).

### D7. Flakes (W1, Q1)

Rule: find cause from evidence, fix there; no retries, no longer timeouts, no skip.

| Test | Failure | Hypothesis (to confirm before fixing) |
|---|---|---|
| `e2e/system.spec.ts:289` (mobile, run 46359284567) | `:323` `expect.poll(reads).toBe(n + 2)` got `n + 1` | H1: test syncs on server-side reply count (`fake.replies`), page arms `setTimeout(run, POLL_MS)` only after `await client.system()` resolves (`web/src/system/SystemPage.tsx:53-60`). Under load `advance(page, fake, 5_000)` runs before the timer exists, jump is missed. Fix candidate: test waits for page-side state (reply consumed) before each `advance`. |
| `e2e/limit.spec.ts:108` (mobile, run 46361105472) | 30 s test timeout, no failed expect | H2: an action (`fill`, `click`) waited on actionability for the whole test timeout. Which one and why unknown: trace needed. |

Method:
1. Before: `pnpm exec playwright test <file>:<line> --project=desktop --project=mobile --repeat-each=N --trace=retain-on-failure`, plus a load variant (`--workers` above core count) to match CI. Record failures/runs.
2. Read trace of a failure; name cause (test sync or product race).
3. Fix. IF the cause is in product code that changes behaviour on any platform THEN stop and ask (R5.3).
4. After: same commands, same N; record counts. Target 0 failures.
5. Ask coordinator "evidence slot?" before steps 1 and 4.

### D8. Discovered failures (W5, R5)

Diag run lists failures. Each gets: cause class (product, test, runner), fix site, task. New classes → tasks.md revision (status-only downgrade, edit, re-gate). Rules carried: no weakening (NG4), product change on macOS/Linux → ask (R5.3), no new dependency/feature/action → ask (R5.4).

Dist (Q2): IF `dist` job red THEN fix at cause on S (xtask, build script, crate code, or toolchain target setup in the release job); re-verify by rebasing D onto S and pushing D once (D2 row 7, DQ1). Release workflow itself changes only if the cause lies there (e.g. a missing MSVC component step); publish steps untouched.

## Components and Interfaces

### C1 diag commit
- **Purpose:** discovery and ACE dump in one run.
- **Interfaces:** `build.yml` on D; `ace_dump` test.
- **Dependencies:** S first commit.
- **Reuses:** build.yml jobs, `listen::win`, `auth::write_private`.

### C2 ACE walker + R1 tests
- **Purpose:** prove owner-only (R1).
- **Interfaces:** `dacl_of(&Path) -> Dacl` (test-only).
- **Dependencies:** foreman checkpoint on C1 dump.
- **Reuses:** `wide`, `SecDesc`, `user_sid`, `Win32_Security`.

### C3 fixture install dir
- **Purpose:** classify test CLI peers `Human` on Windows the approved way (R3).
- **Interfaces:** `support::Daemon::orca_install_dir`.
- **Reuses:** `Opts.engine.orca_install_dir`, `peer::install_dir` flag-first rule.

### C4 web path test, C5 flake fixes, C6 discovered fixes
- As D6, D7, D8.

### C7 evidence
- **Purpose:** R8.
- **Interfaces:** `docs/specs/2026-11-30-windows-green/ci-evidence.md`: ledger, ACE dump excerpt, F/U table (cause, fix commit), flake before/after counts, macOS local run (commands, results, `pmset -g batt`), final run id per job, D branch name for human removal.

## Data Models

Run ledger row:
```
run_id: u64, branch: S|D, sha, trigger: push|pull_request, purpose,
jobs: [{name, conclusion, job_id}], failures: [{step, test, error_line, job_id, cause: product|test|runner, fix_commit?}]
```

ACE dump line (D3):
```
<object> #<i> type=<n> flags=<OI|CI|IO|ID> mask=0x<hex> sid=<S-1-...> user=<true|false> account=<DOMAIN\name>
```

## Error Handling

### Error Scenarios
1. **Dump shows any ACE with `user=false`, a missing or unprotected DACL.**
   - **Handling:** stop W3; escalate to coordinator as product security defect with dump; fix `owner_only_dir`/`create_pipe` (R1.5) under a revised task.
   - **User Impact:** none until fixed; Windows pipe/data dir exposure documented.
2. **Diag run refused or runner fault** (billing, `taiki-e/install-action` bash startup failure, which its Windows wrapper retries).
   - **Handling:** ledger marks `runner`; no rerun (forbidden); ask coordinator before spending another push.
3. **`ace_dump` read call fails** (`GetNamedSecurityInfoW` on pipe path).
   - **Handling:** dump prints the OS error; checkpoint gets that; W3 asks before choosing another read path.
4. **Linux or macOS job red on a test this spec did not touch.**
   - **Handling:** report job id and test (R6.3); no rerun; W1 method if it is a flake.
5. **Fix needs a product change affecting macOS/Linux, a new dependency, feature or action.**
   - **Handling:** ask before landing (R5.3, R5.4).
6. **Budget nears 12 runs.**
   - **Handling:** coordinator told before run 13.

## Testing Strategy

### Unit Testing
- R1 tests (D4) run on `windows-2025` in `cargo test --workspace`. Compile-checked locally by clippy only for host (Windows cfg not built on macOS).
- `peer` unit `windows_no_install_dir_orca_running_is_unknown` stays green on all OS (R3.3).
- `blocks.test.ts` on all OS (R2).

### Integration Testing
- Daemon and CLI suites with C3 on all three OS (Actions), macOS locally.
- `cargo test --workspace --all-features`, `pernix-orca --all-features`, soak CPU step, `cargo deny` on Windows via S verify run.

### End-to-End Testing
- `web` `e2e` and `embed` `e2e:daemon` on all three OS (Actions); macOS locally, both Playwright projects.
- Flake repeat-each before/after counts (D7).
- Local macOS gate set = R6.1 list, run once on final S head after "evidence slot?"; cargo under `caffeinate -i -s`, `cargo clean -p <member>` first, `pmset -g batt` recorded.

## Open questions

1. [x] **DQ1. Dist re-verify.** If the diag `dist` job is red, re-verify the fix by rebasing D on S and pushing D once more (run 7)? Alternative: add a permanent Windows `dist` build job to merged `build.yml` (more CI minutes each push, but release breakage caught every PR). Recommend: rebase-and-push D; no permanent job in this spec.

Rulings (foreman msg_b563a19302ed, 2026-11-30):
- **DQ1.** Re-verify a dist fix by one D re-push; no permanent dist job. Closeout records that only a tag exercises dist, as a follow-up candidate.
- **D5.** Also assert in a test that the empty install dir default is test support only and cannot reach a production build (cfg or a type that only tests construct).
- **D7.** The flake task (W1) is first, in parallel with the diag push (max 2 live workers); PR #45 waits on it. The coordinator tells the foreman when it is on the spec branch, so W1 pushes nothing itself unless its task says so.

## Links

- Related specs: `docs/specs/2026-11-21-engine-api/` (R4, R5, design "Orca install dir", Testing `auth.rs`), `docs/specs/2026-11-23-service/` (owner-only files), `docs/specs/2026-11-29-footprint-soak/` (soak step).
- Architecture docs: none touched.
- ADRs: none (`docs/adr/` absent).
