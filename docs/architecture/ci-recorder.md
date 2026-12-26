# CI recorder

The daemon records PR checks and the PR merge from GitHub on items it owns. It is the only component that calls GitHub. Agents and humans never record CI or a merge: `record-ci` and `record-merged` stay `System`-only.

Spec: [2026-11-25-ci-recorder](../specs/2026-11-25-ci-recorder/requirements.md), shipped state in its [closeout](../specs/2026-11-25-ci-recorder/closeout.md).

## Components

| Component | Where | Role |
|---|---|---|
| `ci::Recorder` | `crates/pernix-engine/src/ci/rec.rs` | In-memory state: one `Poll` per eligible item, one `LoginState` per own login. Schedule, backoff, round planning, folding results. Pure over `now` and entropy bytes. |
| `ci::map` | `crates/pernix-engine/src/ci/map.rs` | Pure: GraphQL query body, response parse, check state mapping, `aggregate`, `shape`, `decide`. |
| `ci::GitHub` port | `crates/pernix-engine/src/ci/port.rs` | `round(login, body, cancel) -> Result<Vec<u8>, Fail>`. Set on engine `Config.github` with no default. |
| `ci::gh::GhCli` | `crates/pernix-engine/src/ci/gh.rs` | Production port, thin adapter over the store's `gh` round. |
| `gh` round | `crates/pernix-store/src/gh.rs` | The process code: token read, GraphQL call, env, limits, cancel, failure classification. Lives in the store because the engine and api spawn no process. |
| `child::run` | `crates/pernix-store/src/child.rs` | Spawn with timeout, kill, reap, pipe drain and cancel. Shared with git. |
| `Core` glue | `crates/pernix-engine/src/core.rs` | `note_ci`, `ci_due`, `ci_job`, `fold_ci`, `ci_status`. |
| `pernix-ci` thread | `crates/pernix-api/src/lib.rs` | Runs rounds off the core thread. Separate from `pernix-net` so a slow `gh` never delays push or fetch. |
| `--gh <path>` | `crates/pernix-daemon/src/main.rs` | Explicit `gh` path. Without it, `gh` is looked up on `PATH` per round. |
| Status | `crates/pernix-engine/src/status.rs`, `crates/pernix-cli/src/out.rs` | `RepoRow.ci` (`CiStatusView`) on `GET /api/system`, the `ci ...` suffix on `pernix system` repo lines, and the CI line on the web System status Repos card (`web/src/system/model.ts` `ciText`). |

## Data flow

1. **Eligibility.** Every derive (`rederive`, rescan, post-write) calls `Core::note_ci`. An item is a target when it is In Progress, Code Review, QA or PR, has a linked PR with `merged` unset (any of those stages, not only PR), has `item.head`, and its login is an own login. `record-ci` and `record-conflict` write the linked PR state at those stages; other PR records still need the PR stage. `Recorder::note` inserts, updates or drops the `Poll`. Nothing scans items per tick. The repo part (Orca remote is `github.com/<owner>/<repo>`, `ci::github_slug`) is checked when a round is planned.
2. **Schedule.** The scheduler sleeps until the earlier of its own next job and `Core::ci_due()`. `ci_due` is a cached `Option<Millis>`, read in the same core lock call, with no allocation.
3. **Round.** `ci_job` picks the earliest-due login not in backoff and takes its items due within 5 s, at most 50, as one round. One round is in flight daemon-wide.
4. **GitHub call** (on `pernix-ci`, no core lock held). `gh auth token --hostname github.com --user <login>` (10 s limit), then `gh api graphql --hostname github.com --input -` with the query on stdin and the token only in `GH_TOKEN` (30 s limit). The token buffer is zeroed after the query child exits. argv carries no repo, number, sha or token.
5. **Fold** (on the core thread). `fold_ci` parses the body. Per item `decide` returns `Record`, `Same`, `Merged`, `Stop` (PR closed without merge, or a merge already recorded) or `NoAccess`. `Record` runs `record-ci` through `Core::command` as `Actor::System` / `Channel::System` with a fresh `ci-<16 hex>` idempotency key. `Merged` runs `record-merged` with the PR's merge commit the same way, keyed `mrg-<16 hex>` of `fnv64(item id, PR number, merge sha)` (`ci::merged_key`). Either writes one history line (`pr-ci` or `merged`), commits, pushes and wakes watchers like any command. A refused record is logged once and dropped.

```mermaid
graph LR
  D[derive sites] -->|note_ci| R[Recorder]
  S[scheduler] -->|ci_due / ci_job| R
  S -->|round| T[pernix-ci thread]
  T -->|gh auth token, gh api graphql| G[(gh)]
  T -->|outcome| S
  S -->|fold_ci| C[Core::command record-ci as System]
  R -->|ci_status| ST[RepoRow.ci, pernix system]
```

## What gets recorded

- Check state: conclusion `success` / `neutral` / `skipped` is `pass`. `failure` / `timed_out` / `cancelled` / `action_required` / `startup_failure` / `stale` is `fail`. Not completed is `running`. Commit status `SUCCESS` is `pass`, `FAILURE` / `ERROR` is `fail`, `PENDING` / `EXPECTED` is `running`.
- `ci`: any `fail` is `red(own)`, else any `running` is `pending`, else `green`. Every check counts. Zero checks (ruling A3, narrowed by it_80e0f27af1) turn `green` only in a repo known to have no CI, on a PR with no conflict, 10 min after the recorder first saw that head with zero checks. Otherwise they stay `pending`: on a conflicting PR GitHub runs no pull request checks, and in a repo with CI a missing check is not a pass.
- Repo has CI: a check seen on any of its PRs in a round, a check list recorded on a polled PR, or a workflow file on the default branch that names `pull_request`. The workflow files are read once per GitHub owner and repo, in the same GraphQL request (`wf:object(expression:"HEAD:.github/workflows")`), only for a PR already seen with zero checks. The answer is kept in memory per owner and repo, not per slot, so a change of the roots keeps it with its repo; a restart reads it again. A check seen later marks a no-CI repo as having CI. Until the answer comes, zero checks stay `pending`. A `wf` that is null with a GraphQL error on its path is a failed read: still not known, asked again.
- `pernix_rules::ci_counts_green` is the one green that merge (`merge_ready`), approval, merge permission and the verdict flags accept: a `green` without a check list counts only when the recorder knows the item's repo has no CI (`Board::known_no_ci`). A zero-check `green` stored before this rule is never approved, granted or merged in a repo with CI. The page and `pernix item show` name the case: "No checks", "No check has started", "Checks do not run while the PR conflicts".
- Head on GitHub differs from `item.head`: record `pending` with no checks, so a stale green is cleared.
- A record happens only when `ci` changes, a job newly fails, or every check is terminal and the list differs from the stored one. Per-job progress while `ci` is unchanged is not written. Typical run: 1 record (green) or 2 (red).
- Names are cut at 120 chars, at most 64 checks are kept (by name), invalid URLs are dropped from that check.

## Merge

- The query asks `mergeCommit{oid}` with the PR state. A `MERGED` PR whose stored `merged` is unset gives `Merged { number, sha }`: `sha` is the merge commit, or `headRefOid` when GitHub reports none.
- The key is the same for every poll, daemon restart and clone that sees this merge, so a repeat replays the first record: no second history line and no second event. After the record the item is no longer eligible, so it is not polled again.
- The watch line is `<id> pr <key>/<group> by=system <title>: merged at <sha7>`.
- Recording the merge sets `MergedRecorded`. The item still moves Pr -> Done (T14) by SYS or FM, once cleanup is done and the assignment is ended. Dependents resolve when it is Done.
- A merge seen before the PR stage (In Progress, Code Review, QA) cannot be recorded yet and stops the poll. Entering PR reads the PR again 15 s later and records the merge.
- A PR closed without merge records only that it is closed (`closedAt`, it_a420aa4cb8); the rest of the stored `PrState` stays as last recorded. The poll stops, and the item stays in Pr until a new head or PR number re-enables polling.

## Merge executor

The daemon also merges PRs (spec [2026-12-06-p119-types-cases](../specs/2026-12-06-p119-types-cases/design.md) P3). Agents and humans never run `gh pr merge`.

- **Request.** `pernix pr merge <id>` sends `request-merge` (AS or FM, H holds FM). It sets `PrState.mergeRequest` and clears any refusal. `record-verdict` stores `verdictHead` = `item.head`.
- **Wanted.** `Core::note_merge` runs after every committed command on a PR item and in `fold_ci`. An item is wanted when `merge_ready` holds (CI green on the head, approved verdict on the current head, merge requested, Auto Merge on or merge permission granted, no conflict, no dependency waiting on a merge) and no refusal stands. A fresh daemon learns wanted merges from its first CI fold.
- **Job.** `Core::merge_job` (`gh_job` returns merges before CI rounds) builds a `MergeJob` from the repo's bound login and `github_slug(remote)`. One job is in flight per lane, on the same `pernix-ci` thread and `GitHub` port as CI rounds: no new process, token path or fake.
- **Rounds** (`crates/pernix-engine/src/ci/merge.rs`). Round 1 reads the PR node id, state and head. Not `OPEN` at the recorded head is `HeadMoved`, already `MERGED` reports its merge commit. Round 2 is `mergePullRequest(expectedHeadOid, SQUASH)` with no commit headline or body, so GitHub's default squash message is used. Bodies carry only owner, repo, number, node id and head.
- **Fold** (`Core::fold_merge`). Merged: `record-merged` as `System` with `merged_key`, so a merge the poller also saw collapses to one history line. GitHub's `errors[0].message` (sanitized, 512 B), head moved, auth, `gh` missing, bad output, or a non-GitHub remote: `record-merge-refused`, which raises `Attention/merge-refused` with the message. A message naming merge conflicts also records `record-conflict` true, so `pr-conflict` shows without waiting for a poll. A `bad-output` failure of `gh` refuses with "gh failed without a usable answer": it may be a failed token read, so the text does not name GitHub. Offline, rate limit, token stall, cancel: requeued at the lane's login backoff, no record.
- **Retry.** A refused merge is not tried again until an input changes: push, CI record, verdict, grant, revoke, request or conflict record clears `mergeRefused`.

## Cadence and backoff

| Case | Next poll |
|---|---|
| Item newly eligible, new head/PR number, or entering the PR stage | +15 s |
| Last poll saw a running check, stored `ci` is `pending`, or `mergeable` is `UNKNOWN` | +60 s |
| All checks terminal | +10 min |
| PR closed without merge | not polled until head or number changes or the daemon restarts |
| PR merged | merge recorded once, then never polled again: an item with `merged` set is not eligible |
| The daemon recorded a merge | the other open PRs of the repo are read 60 s later, also while the login backs off (not a rate limit). An earlier read, such as a sync, does not replace this one: GitHub may still serve the old `mergeable` |
| PR or repo not visible to the login | +30 min |
| Daemon start | +15 s plus 0-30 s jitter per item |

Per login:

| Failure | Wait |
|---|---|
| Offline, 5xx, query timeout, bad output (also a token read that fails for any other reason) | 1, 2, 4, 8, 16, 30 min (cap), +-10 % jitter. Reset on success. |
| Auth failure: `gh` has no token for the login (`no oauth token`), or GitHub answers 401 | 1, 2, 4, 8, 16, 30 min (cap), +-10 % jitter. Reset on success. Three without a good read between them raise `attention` `ci-auth` on every live item of the login, also those not in the failing rounds, from the first failure; other failures between them do not reset the count; the next good read clears it on every item. |
| `gh` missing or older than 2.40 | 30 min |
| Token read stalled (killed at 10 s, or killed by a signal) | 1 min doubling to 6 h. Reset once `gh` answers the token read. Never counts as an auth failure and does not lengthen the wait of one. Three in a row raise `attention` `ci-stalled` on every live item of the login, from the first stall; the next round in which `gh` answers the token read, also without a token, clears it. `ci-auth` wins when both hold. |
| Rate limited (GraphQL `RATE_LIMITED`) | until GitHub's reset time, at most 1 h |
| `rateLimit.remaining` under 10 % of limit | cadence x4 until reset |

`pernix repo sync` and an approval refused for CI not green make the polls due now and drop the login's wait, unless GitHub set a rate limit. Forced reads of one login are at least 30 s apart. The read 60 s after a merge is not a forced read, so it does not hold a sync back. A sync during a round of the login reads again when that round ends. When the reads do not start at once, the sync answer carries `ciWait` (`rateLimited`, `next`) and `pernix repo sync` prints the wait and the reason.

Time comes from the engine `Clock`. No state is persisted, so a restart re-polls.

## Failure states

`CiStatusView.state` per repo with eligible items: `polling`, `offline`, `auth-failed`, `gh-stalled` (`gh` did not answer the token read), `gh-missing`, `rate-limited` (with `until`), `no-access`, `bad-output`. It also carries `items`, `headMismatch`, `lastOk`, `next`, and the command the human runs: install gh 2.40 or later for `gh-missing`, `gh auth login --hostname github.com` for `auth-failed` after three auth failures without a good read between them. One failure may pass: `gh` also prints `no oauth token` when its own keyring read times out. Repos with no eligible item carry no `ci` field.

A failure never writes history, commits or emits an item event. Only repeated failures raise a flag (`ci-auth`, `ci-stalled`). Flags are derived in memory and never written to the `pernix` branch. Stored `PrState` stays as last recorded. The daemon log gets one line per state change, `pernixd: ci <repo-id> <state>`, never the token, body, stderr or query.

On stop the shared cancel flag is set. `child::run` kills and reaps the `gh` child within one 20 ms poll, and `pernix-ci` is joined with a 1 s cap.

## Safety boundary

- Only the recorder calls GitHub. Serving PR data (item, board, search, system, SSE) and a client's `record-ci` attempt run no `gh` and no network call. No route handler waits on a round.
- `record-ci` and `record-merged` are `System`-only. Human, foreman and agent attempts get 403 `actor-not-allowed`.
- Only own-login items are polled. The store refuses writes to foreign items.
- GitHub sees only owner, repo name, PR number and commit oid per item, plus the token.
- `gh` children get no TTY, stdin is the body or null, `GH_PROMPT_DISABLED=1`, no pager, no update check, and inherited token vars removed. The daemon never runs `gh auth login/refresh/switch` or touches the keychain itself.
- Residual: when the OS keyring is locked, the token read may raise an OS unlock dialog. The stalled-read backoff bounds it (at most 12 scheduled attempts in the first 24 h, 4 per day after). Each `pernix repo sync` or refused approval can add one, at most one per 30 s, and so can the read after a merge. The store's push and fetch have the same exposure.
- Tests inject `gh` (the `Scripted` port, or the cargo-built `fake-gh` by absolute path, fail mode by default) and never resolve it from `PATH`.
