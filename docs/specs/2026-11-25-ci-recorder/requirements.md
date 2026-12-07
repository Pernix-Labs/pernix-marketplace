---
status: approved
createdAt: 2026-11-25T14:39:01Z
updatedAt: 2026-11-25T14:39:01Z
approvedAt: 2026-11-25T14:42:49Z
---

# Requirements: CI recorder (daemon records PR checks from GitHub)

**Spec ID:** 2026-11-25-ci-recorder
**Author:** architect worker, task_16751d351430

## Introduction

Plan P60. Human ruling 2026-11-25 (thread "who records CI results on an item?"): **O1**, daemon records CI itself by reading the PR's checks from GitHub; agents never report CI on their own work.

Today: `record-ci` is `Role::SYS` only (`crates/pernix-rules/src/pr.rs` `check`), no engine code issues it, so `PrState.ci` stays `pending` forever and `checks` / `runUrl` (api-gaps R3, #21; rendered by web since #22) are never filled. `Pre::CiGreen` (`deps.rs` `merge_ready`) and the `PrVerdict` / `MergePermission` flags (`flags.rs`) can never fire.

This spec: one System-actor recorder in the daemon. For eligible items it reads the PR's checks from GitHub and issues `record-ci` (head, `ci`, per-job checks, run URL). Plus two test fixes (R9, R10), test-first.

One PR: `crates/` (+ `Cargo.lock` only if unavoidable, no new dependency) + regenerated `web/src/api/*.ts` only for additive wire fields (R8).

Contracts built on: model-rules (`pr.rs` RecordCi, `table.rs` `live_pr`, `assignment.rs` RecordPush resets CI on new head, roles), store (own-login writes only, `NotOwnItem`; D4 commit 2 s; push 60 s; fetch 5 min; `remote.rs` credential filter DE10), orca-reader (`Repo.remote` = `gitRemoteIdentity.canonicalKey`), engine-api (`Core::command` with `Actor::System` / `Channel::System`, net jobs off the core thread like `FetchJob`, `SystemStatus`, `PROTOCOL = 2`, K18 budgets), cli (`login.rs`: `gh auth token --user <login>` into `GH_TOKEN` of one `gh api` child only, token zeroed after), watch (K15 events), service (`capture.rs` `TOOLS = orca, git, gh` on the service `PATH`; tripwire), api-gaps (R3, Q5, R12.3 union rule), api-gaps-2.

## Alignment with Product Vision

- K7: PR status shows CI checks waiting to pass, recorded by the platform, not by the agent under review.
- K5/K6 independence carried to CI: the implementing agent cannot self-report green.
- K12: each recorded CI change is a `pr-ci` history line with time, actor `system`.
- K14: recorder status readable via `pernix system` as via the UI data.
- K15: watchers wake on "PR checks finished on head" (workflow-model §1.8 wake list) through the existing item event.
- K16: only items the daemon may write (own logins) are recorded.
- K18 / proposal targets: under 0.15 % of a core, under 40 MB, zero allocations per unchanged Orca tick; no polling when nothing is open.
- Rulings > designs > proposal. Screen 12 has no recorder slot (Q3).

## Goals

- **G1.** An eligible item (R1) whose PR checks change on GitHub shows the new `ci`, checks and run URL in `ItemView.pr` without any client call, recorded by `System`.
- **G2.** Serving PR data and client `record-ci` stay network-free and `gh`-free; the recorder is the daemon's only GitHub caller (R6).
- **G3.** Recorder failure (offline, auth, rate limit, `gh` missing, hang) never blocks reads, commands, sync or Orca reads, and is visible per repo in `GET /api/system` and `pernix system`.
- **G4.** Zero recorder work when no item is eligible: no timer, no spawn, no allocation.
- **G5.** Every test runs with no network, no real `gh`, no real gh auth; R9 and R10 fixed with a failing-first test.
- **G6.** Roles unchanged: `record-ci` stays `System`-only.

## Non-goals

- **NG1.** Hand-written `web/` files. api-switch-2 and threads-docs-ui own `web/` except `web/src/api`. UI for recorder status = later web spec (Q3).
- **NG2.** Release (P9). Starting workers (P11).
- **NG3.** `RecordConflict`, `RecordMerged`, closed-unmerged handling. Data falls out of the same query, behaviour does not (new transitions/flags). Follow-ups FU1, FU2.
- **NG4.** Red cause classification (`infra` / `flake`). Daemon cannot tell; reclassify by FM needs a role change. Follow-up FU3.
- **NG5.** GitHub Enterprise or non-`github.com` remotes. Only `github.com/<owner>/<repo>` (same rule as `prUrl`, api-gaps R3.1).
- **NG6.** Items of foreign logins (colleagues). Store refuses those writes (`NotOwnItem`); their daemon records them.
- **NG7.** Webhooks or any inbound listener. Listeners stay loopback.
- **NG8.** New credential store, token file, token env config, keychain access by the daemon itself.
- **NG9.** Manual "poll now" route or CLI command. Recorder retries on its own (R4). Add later if asked. Amended 2026-12-06 (v0.0.6 e2e PF26, R2-12): `POST /api/repos/sync` (`pernix repo sync`) makes the repo's polls due now and answers `{synced, ciReads}`, printed as `<repo>: fetch queued; PR/CI read queued for <n> item(s)`; a verdict `approved` or merge permission refused for CI not green makes that item's poll due now. The read still runs off the request path (R6.2). Amended 2026-12-07 (v0.0.9 e2e R5-1): the read is due now also while the login backs off; only a rate limit GitHub set or a token stall (RK1) holds it, and forced reads of one login are at least 30 s apart (PR #104 review F2, F5). → `pernix-engine/tests/ci.rs::repo_sync_reads_ci_now`, `::auth_failure_retries_soon_and_sync_overrides_backoff`, `::approval_needs_green_ci_and_reads_it_now`, `pernix-cli/tests/commands.rs`
- **NG10.** `BoardEntry` skips (foreman candidate 2026-11-25). Not in goal; coordinator may add.
- **NG11.** Persisted recorder state. In memory only; restart re-polls.

## Decisions (gate: human/foreman picks; recommendation marked)

### D1 Authentication

- **O1 (rec).** Per round, per login: `gh auth token --hostname github.com --user <login>` where `<login>` = owner login of the polled item's dir (an own login). Token goes only into `GH_TOKEN` of the one `gh api` child; never argv, file, log, response, history. Buffer zeroed after use. Same path `pernix repo login` s3 uses (`login.rs` `can_push`). No token kept between rounds.
- **O2.** Git credential helper (`git credential fill` for `https://github.com`), as store push. Rejected: SSH-only clones have no HTTPS credential; prompting helpers filtered (DE10) or raise dialogs; one account, not per login.
- **O3.** Token in daemon config/env. Rejected: new credential store (NG8); service env holds `PATH` only (service R2.3).

### D2 Transport

- **O1 (rec).** `gh api graphql` spawned by the daemon. No new dependency; `gh` already on the service `PATH` (`capture.rs` `TOOLS`); gh owns TLS, proxy, host config.
- **O2.** `gh pr checks --json` per item. One spawn per item, PR head only (not `item.head`), no PR state. More spawns.
- **O3.** HTTPS from Rust (client + TLS crates). New dependencies: product decision, not taken. Ask only if O1 is refused.

### D3 What one round reads

- **O1 (rec).** One GraphQL query per login covering every due item of that login across repos (aliases; cap fixed in design): per item PR `state` (`OPEN` / `CLOSED` / `MERGED`), PR head oid, and the status-check rollup contexts of commit `item.head` (check runs + commit statuses: name, state, details URL, completed-or-started time, workflow run URL), plus `rateLimit { remaining, resetAt }`. Max 2 spawns per round (token + query).
- **O2.** One query per repo or per item. More spawns, same data.

### D4 Mapping to `Ci` and `Check`

- **O1 (rec).** Check state: conclusion `success` / `neutral` / `skipped` -> `pass`; `failure` / `timed_out` / `cancelled` / `action_required` / `startup_failure` / `stale` -> `fail`; not completed (`queued`, `in_progress`, `waiting`, `pending`, `requested`) -> `running`. Commit status `SUCCESS` -> `pass`; `FAILURE` / `ERROR` -> `fail`; `PENDING` / `EXPECTED` -> `running`. `Ci`: any `fail` -> `red(own)`; else any `running` -> `pending`; else (>= 1 check) -> `green`. Zero checks: Q1. Which checks count: Q2. `Check.url` = details URL; `runUrl` = workflow run of the first failing check, else of the first check, else none. `Check.at` = completed time, else started time. Names over 120 chars truncated to 120 at a char boundary; over 64 checks: first 64 by name, `ci` still from all.
- **O2.** `cancelled` -> `running` or dropped. Rejected: a cancelled run would read as not failing.

### D5 Head mismatch (GitHub PR head != `item.head`)

- **O1 (rec).** Record `pending` with no checks and no run URL for `item.head` (clears a stale green so `Pre::CiGreen` cannot pass on an untested head); repo CI status counts it as `head-mismatch`. Normal flow fixes it: assignee records the push, `record-push` resets CI, next round records the new head.
- **O2.** Record `item.head`'s checks anyway. Rejected: green while the PR carries untested commits.
- **O3.** Record nothing. Rejected: a stale green stays.

### D6 Cadence

- **O1 (rec).** Per item: first poll 15 s after it becomes eligible or its head changes; every 60 s while its stored `ci` is `pending` or any stored check is `running`; every 10 min once all checks are terminal (catches re-runs). Items due within the same 5 s window share a round. Design may lengthen 60 s if R5 footprint misses, never shorten.
- **O2.** Fixed 5 min (fetch cadence). Cheaper; K7 feedback up to 5 min late.
- **O3.** Webhooks. Rejected (NG7).

### D7 Backoff and rate limits

- **O1 (rec).** Per login. Network error, timeout, 5xx: exponential 1, 2, 4, 8, 16, 30 min (cap), +-10 % jitter, reset on first success. Auth failure (`gh auth token` fails, 401, login unknown to gh): retry at 30 min. `gh` missing: retry at 30 min. Rate limited (GraphQL `RATE_LIMITED`, HTTP 403/429 with rate-limit headers): no call before `resetAt` (or `retry-after`), max 1 h. `rateLimit.remaining` under 10 % of limit: cadence x4 until reset (shares the login's budget with the human's and agents' `gh` use). Amended 2026-12-07 (v0.0.9 e2e R5-1): an auth failure retries on the 1, 2, 4, 8, 16, 30 min ladder, not a flat 30 min; `gh` missing stays 30 min. → `pernix-engine/src/ci/rec.rs::backoff_ladder_and_reset`, `pernix-engine/tests/ci.rs::auth_failure_retries_soon_and_sync_overrides_backoff`
- **O2.** Fixed retry at normal cadence. Rejected: hammers GitHub while offline.

### D8 History

- **O1 (rec).** `record-ci` issued only on change: `ci`, `runUrl`, or check list (name, state, url, at) differs from stored `PrState`. One `pr-ci` op per change (existing op, actor `system`, channel `system`). Unchanged polls, failures, rate limits: no command, no history, no commit, no push, no watch event. Failures live in memory, `SystemStatus` and daemon log.
- **O2.** Record only aggregate `ci` changes. Rejected: PR panel shows stale running checks.
- **O3.** Record failures in history. Rejected: K12 audits item changes, not daemon health.

### D9 Same login on two machines

- **O1 (rec).** Both daemons poll; change-only (D8) means identical observations; a duplicate `pr-ci` line from the machine that had not fetched yet is accepted (store D8 LWW + JSONL union already handle it).
- **O2.** Elect one machine (e.g. the one whose Orca holds the assignee terminal). More logic; stops recording when that machine is off.
- **O3.** Per-clone opt-in config. New setting: product decision (Q4).

### D10 Test boundary

- **O1 (rec).** (a) Recorder logic in the engine behind a trait (port) with a fake: scripted responses, fake clock, no process. (b) Process boundary through a cargo-built `fake-gh` bin (fake-orca pattern: feature `fake`, scripted by a cfg file), run in place by absolute path injected through daemon `Opts`; never resolved from `PATH` in tests; never copied or written at test time. Default test fake fails the test when invoked unexpectedly.
- **O2.** Shell stubs written at test time (today's `pr_data.rs`). Rejected for new tests: ETXTBSY on Linux (R10).

### D11 Where status is surfaced

- **O1 (rec).** New optional field `ci` on `RepoRow` (per repo: state, items polled, last good poll, next poll, failure detail with the command the human runs). New type, not a new member of `RepoState`. `pernix system` prints it. Web rendering later (Q3).
- **O2.** New `RepoState` members. Rejected: sync state and recorder state are independent (a repo can be push-failing and CI-offline at once); one enum cannot hold both.

### D12 Isolation

- **O1 (rec).** Round = net job off the core thread (as `FetchJob`); one round in flight daemon-wide; each `gh` child: stdin null, no TTY, hard timeout 30 s then killed and reaped; result folded back on the core thread as a `System` command.
- **O2.** Async per item. More concurrency than the load needs.

## Requirements

### Requirement 1: Eligibility

**User Story:** As the human, I want only open PRs I own polled, so that the daemon costs nothing otherwise.

#### Acceptance Criteria

1. WHEN an item is non-terminal AND has live PR state (`live_pr`) with `merged` unset AND `item.head` is set AND the item's login is an own login AND its repo's Orca remote is `github.com/<owner>/<repo>` (api-gaps R3.1 rule) THEN the recorder SHALL treat it as eligible. Amended 2026-12-05 (v0.0.4 e2e E8, foreman ruling Q5): an item In Progress, Code Review or QA with `branch` and `head` set and no PR state, own login and GitHub remote, SHALL also be eligible for a branch lookup (`pullRequests(headRefName, states: OPEN)`, every 2 min); an open PR found whose head repository is the item's repository (not cross-repository) and whose `headRefOid` equals `item.head` SHALL be recorded as `system` `RecordPr { number }` (a fork PR from a same-named branch is never linked), after which the lookup stops. Amended 2026-12-06 (e2e round 3, R3-7): an item In Progress, Code Review, QA or PR with a linked PR (`merged` unset), `item.head`, own login and GitHub remote SHALL be eligible for the PR poll at any of those stages, not only PR; `record-ci` and `record-conflict` SHALL be accepted from `system` at those stages.
2. IF any condition of R1.1 fails THEN the recorder SHALL not poll the item.
3. WHEN an item becomes eligible (PR opened, fetch/merge brings it, remote or login appears) or its `item.head` changes THEN its first poll SHALL be due per D6.
4. WHEN an item stops being eligible (terminal, PR state gone, merged recorded, leaves the In Progress to PR stages, remote or login gone) THEN no poll for it SHALL start after that change.
5. WHEN a round reads PR state `CLOSED` or `MERGED` THEN the recorder SHALL issue no command for that item and SHALL not poll it again until its head or PR number changes or the daemon restarts.
6. WHEN eligibility is computed THEN it SHALL come from item change events and the derived cache, never from a per-tick scan of all items.

### Requirement 2: Reading GitHub

**User Story:** As the human, I want the daemon to read checks with the gh login I already set up, so that I add no credential.

#### Acceptance Criteria

1. WHEN a round runs THEN the daemon SHALL authenticate per D1 as chosen at the gate, with no new credential store, no token file, no new env config.
2. WHEN a token is obtained THEN it SHALL appear only in the `GH_TOKEN` env of the one `gh api` child; never in argv, files, logs, `SystemStatus`, history, error text or responses; its buffer SHALL be zeroed after the child is spawned.
3. WHEN the daemon spawns `gh` THEN the child SHALL get stdin null, `GH_PROMPT_DISABLED=1`, `GH_NO_UPDATE_NOTIFIER=1`, `NO_COLOR=1`, no TTY, and a hard timeout (D12); the daemon SHALL never run `gh auth login`, `gh auth switch` or any command that changes gh config.
4. WHEN a round runs THEN it SHALL use transport and query shape per D2/D3 as chosen, at most 2 `gh` spawns and 1 GitHub API request per login per round.
5. WHEN the recorder calls GitHub THEN the request SHALL carry only owner, repo name, PR number and commit oid per item; never item data, machine name, local paths or the human's identity beyond the token.
6. IF `gh` output is not the expected shape THEN the round SHALL be a failure (R5), nothing SHALL be recorded, and the daemon SHALL not panic.

### Requirement 3: Recording

**User Story:** As the human, I want the PR panel to show each CI job as GitHub reports it, so that I see what failed without asking an agent.

#### Acceptance Criteria

1. WHEN a round returns an `OPEN` PR whose head equals `item.head` THEN the recorder SHALL compute `ci`, checks and run URL per D4 and, IF they differ from stored `PrState` (D8), issue `record-ci { head: item.head, ci, checks, runUrl }` as `Actor::System`, `Channel::System`.
2. WHEN the PR head differs from `item.head` THEN the recorder SHALL act per D5 as chosen.
3. WHEN the computed values equal stored `PrState` THEN the recorder SHALL issue no command (no history line, commit, push or watch event).
4. WHEN `record-ci` by the recorder is refused (e.g. `stale-head` after a concurrent `record-push`, `NotOwnItem`) THEN the recorder SHALL drop that result, change nothing, log one line without token or URL query, and poll the item per D6.
5. WHEN the recorder's `record-ci` commits THEN `ItemView.pr` SHALL return the recorded `ci`, `checks`, `runUrl`, and watchers of the item SHALL receive the item event exactly as for any other `System` command (K15).
6. WHEN the recorder builds checks and run URL THEN every value SHALL pass api-gaps R3.5 validation (D4 truncation and cap); an invalid URL from GitHub SHALL be dropped from that check, never refuse the whole record.
7. WHEN the recorder issues a command THEN its idempotency key SHALL be fresh per command, so a replay of a different observation is never refused 409.
8. WHEN a round reads an `OPEN` PR whose `mergeable` is `CONFLICTING` or `MERGEABLE` and that differs from the stored `conflict` THEN the recorder SHALL issue `record-conflict` as `System` with the new value; `UNKNOWN` SHALL change nothing. Amended 2026-12-07 (v0.0.9 e2e R5-3): `UNKNOWN` on an open PR (GitHub recomputes it after the base moves) makes the next read +60 s; a daemon merge GitHub refuses with a message naming merge conflicts also records `record-conflict` true. → `pernix-engine/tests/ci.rs::unknown_mergeable_reads_again_soon`, `::merge_refused_for_conflicts_records_conflict` The record wakes the item's watchers (doorbell) and the conflict raises an `attention` flag (model-rules R13.5). Amended 2026-12-06 (v0.0.6 e2e R2-4); narrows NG3 for `RecordConflict`. → `pernix-engine/src/ci/map.rs::mergeable_parsed_and_conflict_recorded_on_change`, `pernix-engine/tests/ci.rs::conflicting_pr_recorded_and_flagged`

### Requirement 4: Cadence, backoff, rate limits, idle cost

**User Story:** As the human, I want polling only while CI matters and gentle on my GitHub quota, so that the daemon stays invisible.

#### Acceptance Criteria

1. WHEN no item is eligible THEN the recorder SHALL arm no timer, spawn no process and allocate nothing per Orca tick or per scheduler step; `unchanged_orca_steps_and_healthz_allocate_nothing` and the existing alloc tests SHALL stay green.
2. WHEN items are eligible THEN polls SHALL follow D6 as chosen; due items of one login SHALL share one round.
3. WHEN a round fails THEN the next round for that login SHALL follow D7 as chosen; WHEN a round succeeds THEN backoff SHALL reset.
4. WHEN GitHub reports a rate limit THEN no call for that login SHALL start before the reported reset (capped per D7).
5. WHEN `rateLimit.remaining` falls under the D7 threshold THEN cadence for that login SHALL slow per D7 until reset.
6. WHEN the daemon restarts THEN the recorder SHALL start empty and spread first polls with jitter (no burst of rounds at start).
7. WHEN time is read for cadence and backoff THEN it SHALL come from the engine `Clock`, so tests drive it with the fake clock.

### Requirement 5: Failures never block; status surfaced

**User Story:** As the human, I want recorder problems shown on the system page and never in my way, so that I know why CI is not updating.

#### Acceptance Criteria

1. WHEN `gh` hangs, is missing, fails auth, is rate limited or the network is down THEN item reads, board reads, commands, SSE, store commit/push/fetch and Orca reads SHALL answer within their existing budgets and stop SHALL finish within its existing budget with every `gh` child killed and reaped.
2. WHEN `GET /api/system` is served THEN each repo row with eligible items SHALL carry recorder status per D11: state (`polling`, `offline`, `auth-failed`, `gh-missing`, `rate-limited` with reset time, `no-access`, `head-mismatch` count), items polled, last good poll time, next poll time; and for `auth-failed` / `gh-missing` the command the human runs (`gh auth login --hostname github.com`, or install gh). Rows with no eligible item SHALL carry no recorder status.
3. WHEN `pernix system` runs (human and `--json`) THEN it SHALL show the same recorder status (K14).
4. WHEN a failure state starts or ends THEN the daemon log SHALL get one line naming repo id and state, never the token, response body or GraphQL text; repeats of the same state SHALL not log again.
5. WHEN a failure persists THEN no item flag, history line, item event or commit SHALL result from it. Amended 2026-12-07 (v0.0.9 e2e R5-1): except auth: three rounds whose `gh` auth fails or stalls, with no good read between, raise `attention` `ci-auth` on each item that login polls (also items not in those rounds), from the first failure, until the login's next good read; still no history line, item event or commit. → `pernix-engine/tests/ci.rs::persistent_auth_failure_flags_until_good_read`, `::ci_auth_flag_reaches_every_item_of_the_login`, `ci/rec.rs::offline_between_auth_failures_keeps_count`
6. WHILE an item's CI cannot be read THEN its stored `PrState` SHALL stay as last recorded.

### Requirement 6: Amendment of api-gaps R3.7 and NG4

**User Story:** As the foreman, I want the network rule restated, so that only one component talks to GitHub.

#### Acceptance Criteria

1. WHEN the daemon serves PR data (item read, board read, search, system read, SSE) or applies a client's `record-ci` attempt THEN it SHALL make no network call and spawn no `gh` (api-gaps R3.7 kept for this path).
2. WHEN the daemon calls GitHub THEN the caller SHALL be the CI recorder only, off the request path (D12); no route handler SHALL wait on it.
3. WHEN this spec closes THEN api-gaps NG4 SHALL read, by record-only amendment in this spec's closeout: "Daemon network calls for PR data, except the CI recorder (spec 2026-11-25-ci-recorder). Agents never record CI." R3.7 likewise: "serving PR data and client `record-ci` run no `gh` and no network call".
4. WHEN `http_pr_data_runs_no_gh` runs THEN its `PATH` stub SHALL still prove R6.1, with the recorder's `gh` injected separately (D10) so a recorder run does not trip the R6.1 marker.

### Requirement 7: Roles unchanged

**User Story:** As the human, I want agents unable to report CI, so that a green check means GitHub said so.

#### Acceptance Criteria

1. WHEN a Human, foreman or agent sends `record-ci` over HTTP or CLI THEN it SHALL be refused as today (`actor-not-allowed`, 403) and nothing SHALL change.
2. WHEN this spec ships THEN the roles table (`pernix-rules` `roles`, `pr.rs`) SHALL be unchanged for every action.
3. WHEN a test enumerates routes and CLI commands THEN none SHALL let a non-`System` actor trigger a recorder round or a recorder `record-ci`.

### Requirement 8: Wire, generated types, PROTOCOL

**User Story:** As the foreman, I want this PR to merge alone beside the web specs, so that nothing else breaks.

#### Acceptance Criteria

1. WHEN wire types change THEN changes SHALL be additive: new optional fields (`?:` in TS) and new types only; no new member in any union the web switches (api-gaps R12.3 list) nor in `RepoState`.
2. WHEN `cargo xtask gen-ts` runs THEN `web/src/api/*.ts` SHALL equal the committed files; at most 8 new generated files per commit (standards).
3. WHEN CI runs THEN web typecheck, lint, unit, build and e2e SHALL pass with no hand-written `web/` file changed.
4. IF no wire type changes incompatibly THEN `PROTOCOL` SHALL stay 2, stated at the design gate; otherwise design.md SHALL say why it bumps.
5. WHEN item files are written THEN only existing keys SHALL be used (`pr-ci` op, `PrState` fields from api-gaps F1); no store format change.
6. WHEN dependencies are listed THEN `Cargo.toml` SHALL gain no new external crate (D2 O3 needs the human).

### Requirement 9: Fix (a) `purge_refusals` as root

**User Story:** As a maintainer, I want the uninstall refusal test correct for any uid, so that root CI runs pass.

#### Acceptance Criteria

1. WHEN `crates/pernix-daemon/tests/svc_uninstall.rs` `purge_refusals` refuses `/` THEN the expected reason SHALL be `filesystem-root` when `/` is owned by the test's own uid (root) and `not-owned` otherwise, decided from file owner uids (owner of `/` vs owner of a file the test created), with no `unsafe` and no `libc` call.
2. WHEN the fix lands THEN the product refusal order (owner check, then filesystem-root) SHALL be unchanged; only the test expectation changes.
3. WHEN the fix is made THEN a failing-first run SHALL be recorded where a root run exists (Linux container or CI root job); IF none is available to the implementer THEN CI evidence SHALL say so. Never `sudo`.

### Requirement 10: Fix (b) ETXTBSY flake in `http_pr_data_runs_no_gh`

**User Story:** As a maintainer, I want test-written executables to run reliably on Linux, so that CI is not flaky.

#### Acceptance Criteria

1. WHEN a test writes an executable and runs it (the `pr_data.rs` `gh` stub, any copied fake) THEN it SHALL go through one support helper that tolerates ETXTBSY (`ErrorKind::ExecutableFileBusy`) by bounded retry or equivalent; no test SHALL fail with "Text file busy".
2. WHEN the fix is made THEN a failing-first Linux test SHALL reproduce ETXTBSY deterministically (a second thread holds a write fd on the stub while the test spawns it) and pass with the helper.
3. WHEN new recorder tests need `fake-gh` THEN they SHALL run the cargo-built binary in place (D10), not a copy.

### Requirement 11: Test strategy and safety (binding, copied into every task)

**User Story:** As the human, I want tests that can never touch my GitHub, repos or machine, so that running them is always safe.

#### Acceptance Criteria

1. WHEN any test runs THEN it SHALL use scratch HOME and scratch data dirs, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines in scripts), loopback ephemeral ports only; never the real `~/.pernix`, never a real service manager (service tripwire green), never the human's repos, `~/.gitconfig`, gh auth or SSH keys, never a push to a real remote.
2. WHEN any test runs THEN it SHALL never invoke real `gh`, `orca`, `claude`, `agy` or `opencode`; the recorder's `gh` SHALL be injected (D10), and a tripwire test SHALL fail if any test daemon resolves `gh` from `PATH` or outside its scratch dir.
3. WHEN recorder logic is tested THEN engine tests with the fake port and fake clock SHALL cover: eligibility each R1 branch; D4 mapping table each row; D5; change-only (D8, no history line on equal poll); D6 cadence incl. 15 s first poll and slow-down; D7 backoff sequence, reset, rate-limit wait, low-remaining slow-down; R1.5 stop on closed/merged; R3.4 refused record dropped; R4.1 idle: zero spawns and no timer over 24 simulated hours with no eligible item.
4. WHEN the process boundary is tested THEN daemon tests with `fake-gh` SHALL cover: token only in child env (fake records argv and env names, asserts token absent from argv, logs, `/api/system`, history); hang killed at timeout and reads/commands answer meanwhile (R5.1); stop reaps children; `gh` missing; auth failure; malformed output (R2.6); `SystemStatus` + `pernix system --json` recorder status (R5.2-3).
5. WHEN tests need a GitHub response THEN it SHALL be a committed synthetic fixture: synthetic owners, repos, logins, oids; no real user name, home path, private repo name or token-shaped literal (fake tokens shaped so no secret scanner matches).
6. WHEN gates run THEN each SHALL have a hard timeout; one `CARGO_TARGET_DIR` per spec with `cargo clean -p <member>` before each gate; `cargo build -p pernix-orca --features fake --bin fake-orca` (and the `fake-gh` bin) after cleaning; toolchain from `~/.cargo/bin`; JavaScript via pnpm only; no desktop/browser driving, no `sudo`, `osascript`, `security`; temp files deleted before worker_done; stop under 8 GiB free disk.
7. WHEN real `gh` behaviour must be checked (keychain dialog, real GraphQL shape, footprint) THEN it SHALL be a manual case run by the human, written in the tasks phase; never by an agent.

## Non-Functional Requirements

### Code Architecture and Modularity
- Rules stay pure and unchanged in roles. Mapping (D4) and eligibility are pure functions with unit tests.
- Engine owns the recorder (schedule, state, command issue) behind a port trait; daemon wires the `gh` process adapter; api/cli only serialize status. No new crate unless design shows a reason.

### Performance
- R4.1 idle: zero. Active: at most 2 spawns per login per round.
- Footprint: daemon + `gh` children under 0.15 % of a core averaged over 15 min with 3 repos, one polled pending PR each (manual case, real `gh`); design states measured `fake-gh` spawn cost and recorder heap per polled item.
- Unchanged Orca tick: 0 allocations (unchanged). Re-check `unchanged_orca_steps_and_healthz_allocate_nothing` on a quiet machine in CI evidence (foreman candidate 2026-11-25).

### Security
- Token: D1/R2.2. No token-shaped literal in committed files.
- GitHub sees only R2.5 data. No new listener. No credential write.
- `gh` children never prompt (R2.3).

### Reliability
- Recorder state in memory; crash or restart loses nothing durable.
- Every failure mode degrades to "CI not updated" with status (R5).

### Usability
- `pernix system` one line per repo with recorder status; failure lines name the command the human runs.

## Risks

- **RK1.** `gh auth token` reads the OS keyring; macOS may show a keychain dialog after a `gh` upgrade. Same exposure as the gh credential helper the store already uses for push (P5 ruling O2). Manual case covers it.
- **RK2.** Agents share the login's GitHub rate limit; D7 slow-down mitigates.
- **RK3.** R9/R10 failing-first runs need Linux or root; the dev host is macOS without sudo.
- **RK4.** `gh` GraphQL field names can change between `gh` / GitHub versions; R2.6 makes it a status, not a crash.

## Follow-ups (not this spec)

- **FU1.** `RecordConflict` from the same query (`mergeable: CONFLICTING`).
- **FU2.** `RecordMerged` / closed-unmerged handling from PR `state`.
- **FU3.** Red cause `infra` / `flake` reclassification (role change).
- **FU4.** Web: render recorder status on screen 12 (after Q3).

## Open questions

1. [ ] **Q1 Zero checks.** PR head has no checks at all. (a) `pending` forever: never claims green without evidence; repos without CI can never pass `Pre::CiGreen`. (b) `green` after no check appeared for 10 min on that head. (c) `green` at once (races checks that register late). Rec: (a).
2. [ ] **Q2 Which checks count.** (a) All checks on the head. (b) Only checks required by branch protection (extra query, needs admin read on some repos). Rec: (a), matches what the PR panel shows.
3. [ ] **Q3 Screen 12 slot.** Design has no recorder status. (a) Per repo row detail + banner only for `auth-failed` / `gh-missing` (like "Push failing"), in a later web spec. (b) A new "CI checks" card. Rec: (a). This spec only ships the data (D11).
4. [ ] **Q4 Off switch.** (a) None: recorder always on for eligible items. (b) Per clone git config (e.g. `pernix.ci=false`). Rec: (a); add when someone needs it.
5. [ ] **Q5 Closed without merge.** GitHub PR closed while item is in PR status. (a) Stop polling, show nothing until FU2. (b) Raise a flag on the item now (product change, new flag reason). Rec: (a).
