---
status: approved
createdAt: 2026-11-25T14:47:17Z
updatedAt: 2026-11-25T14:52:11Z
approvedAt: 2026-11-25T14:53:14Z
---

# Design: CI recorder

**Spec ID:** 2026-11-25-ci-recorder
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-25T14:42:49Z; gate ruling foreman msg_ca26fa5bf8e7: D1-D12 as recommended, Q3/Q4/Q5 rec, Q1/Q2 held for human, RK1 must not raise a keychain dialog), amended by [amendments.md](./amendments.md) A1-A2 (foreman ruling msg_657ea138764a)

## Overview

One recorder in `pernix-engine` (`src/ci/`), driven by the existing daemon scheduler (`pernix-api` `lib.rs` `scheduler`) on its own net thread. Per round, per own login: one `gh auth token` child, one `gh api graphql` child with the query on stdin, parse, decide per item, issue `record-ci` through `Core::command` as `Actor::System` / `Channel::System`. Eligibility comes from `Core::rederive` (DE4), never a tick scan. Status per repo on `RepoRow.ci` (new optional field) and `pernix system`.

**PROTOCOL stays 2.** Only additive wire change: optional `RepoRow.ci` + two new types. No field removed or renamed, no new member in any existing union. Old CLI ignores the field (serde), old daemon never sends it.

**Behaviour changes (gate list).**
- **BC1.** CI is now recorded. `Ci::Green` makes `flags.rs` raise `WaitingForeman/PrVerdict` (verdict pending) and `WaitingHuman/MergePermission` (approved, no Auto Merge, no grant). `merge_ready` (`deps.rs`) now reports `CiGreen` passing or `CiNotGreen` from real data.
- **BC2.** Each record writes a `pr-ci` history line (actor `system`), commits (2 s), pushes (60 s), and wakes watchers (K15). Records only on DS7 triggers (A1): aggregate change, newly failing job, final list. About 1-3 records per CI run per item; per-job progress is not written.
- **BC3 (D5).** PR head on GitHub != `item.head` -> recorder records `pending`, no checks, for `item.head`: a stale green is cleared.

**All checks fail for account reasons** (e.g. GitHub refuses every job for billing, as it does for this repo's macOS jobs): GitHub reports those check runs `completed` with conclusion `failure` (or `startup_failure`). D4 maps both to `fail` -> `Ci::Red(Own)`. `merge_ready` then fails `CiGreen`; no merge flag is raised. T14 (PR -> Done) needs `MergedRecorded`, which nothing issues until FU2, so no item reaches Done through the board in any CI state; with red it also never shows as merge-ready. A human force-merge on GitHub is outside Pernix; the item stays in PR, red, polled until GitHub reports `MERGED`, then polling stops (R1.5). Cause shows `own`, though it is account/infra: FU3.

## Code Reuse Analysis

### Existing Components to Leverage
- **`pernix-api` `scheduler` + `NetJob`/`Fold`** (`lib.rs`): recorder adds one more due source and one more job kind; folds go through the same `done_tx`. New: a second net thread `pernix-ci` so a slow `gh` never delays git push/fetch (R5.1).
- **`pernix-store` `git.rs` `spawn_wait` / `drain` / `wait`**: timeout, kill, reap, pipe drain with grandchild grace, Windows `CREATE_NO_WINDOW`. Moved verbatim to `pernix-store/src/child.rs` as `pub fn run(cmd, input, limit, cancel)`; git keeps its `SPAWNS` count in its wrapper so R9.6 zero-git-spawn asserts are unaffected. Only addition: optional `cancel: Option<&AtomicBool>` checked in the existing 20 ms `wait` poll.
- **`pernix-store` `git.rs` `child_env`**: same shape for `gh`: user env (or none when `GitEnv.clear`), then fixed vars (DS3).
- **`pernix-cli` `login.rs` `can_push`**: token pattern (token only in `GH_TOKEN` of one `gh api` child, stdout buffer zeroed). Copied as pattern, not code (cli crate is not a daemon dependency).
- **`pernix-store` `text.rs` `parse_time` helpers** (`digits`, `days_from_civil`, `days_in_month`): new sibling `parse_utc_seconds` for GitHub `YYYY-MM-DDTHH:MM:SSZ`.
- **`pernix-rules` `pr.rs` `check_ci_extras` / `check_url` / `check_title`**: recorder pre-validates with the same rules (exported as `pub fn check_url`, `pub const MAX_CHECKS`) so its commands never fail validation (R3.6).
- **`Core::rederive`** (DE4): already runs on every command, merge, fetch, rescan. One call added: `self.ci.note(id, ci::target(&item, login))`.
- **`Core::command`**: unchanged; recorder calls it with `Actor::System`, `Channel::System` (`channels.rs` allows every channel).
- **api-gaps `prUrl` remote rule** (`github.com/<owner>/<repo>`, owner/repo `[A-Za-z0-9._-]{1,100}`): one shared fn `ci::github_slug(remote)` used by both `prUrl` and eligibility.
- **`status.rs` `build`**: fills new `RepoRow.ci`.
- **`pernix-cli` `out.rs` `system`**: repo line gains a `ci ...` suffix.
- **fake-orca pattern** (`pernix-orca` feature `fake`, `src/bin/fake-orca.rs`, cfg file): `fake-gh` bin, same shape.
- **daemon flags** (`main.rs` `--orca-cli`): `--gh <path>` the same way.
- **`TestClock`, `SeqEntropy`, `Scratch`** (daemon test support): drive cadence and jitter.

### Integration Points
- **Engine `Config`**: new field `github: Arc<dyn GitHub>` (port). Every `Config` literal (11 files: `main.rs`, engine tests, daemon support, perf, alloc) sets it; no default, so no site can forget (R11.2).
- **Store**: no format change; only existing `pr-ci` op and `PrState` keys (api-gaps F1).
- **Wire / TS**: `RepoRow.ci?: CiStatusView`; new `CiStatusView.ts`, `CiRecState.ts` (2 new generated files, `RepoRow.ts` changed).

## Architecture

```mermaid
graph TD
  subgraph pernix-api
    S[scheduler loop] -->|ci_due / ci_job| C
    S -->|NetJob| T[pernix-ci thread]
    T -->|Fold| S
    ST[GET /api/system] --> SB
  end
  subgraph pernix-engine
    C[Core] --> R[ci::Recorder state]
    C -->|rederive -> note| R
    R --> M[ci::map pure: parse, aggregate, decide]
    C -->|command System| RU[pernix-rules pr.rs]
    SB[status.rs] --> R
    P[ci::GitHub port]
    G[ci::gh GhCli] -.impl.-> P
  end
  T -->|run round| P
  G -->|pernix_store::child::run| GH[(gh auth token / gh api graphql)]
  FK[fake port / fake-gh bin] -.tests.-> P
```

```mermaid
sequenceDiagram
  participant S as scheduler
  participant C as Core (lock)
  participant T as pernix-ci thread
  participant G as gh
  S->>C: ci_due() (cached Option<Millis>)
  S->>C: ci_job(now) -> Round{login, asks<=50}
  S->>T: NetJob
  T->>G: gh auth token --hostname github.com --user L (10 s)
  T->>G: gh api graphql --input - (GH_TOKEN=..., 30 s)
  T-->>S: Fold(Outcome)
  S->>C: fold_ci(round, outcome, now)
  C->>C: per ask: map::decide -> command(record-ci, System) if changed
  C->>C: login state, next due
```

### Modular Design Principles
- `ci/map.rs` pure (no IO, no clock): parse, aggregate, decide. Unit-tested by table.
- `ci/rec.rs` state + schedule, pure over `now` and entropy bytes passed in.
- `ci/gh.rs` the only process code. `ci/port.rs` the trait.
- Core glue in `core.rs` stays a few methods.

## Components and Interfaces

### `pernix-engine/src/ci/port.rs`
- **Purpose:** process boundary (D10a).
- **Interface:**
  ```rust
  pub trait GitHub: Send + Sync {
      /// One round for `login`: token, then the GraphQL body. `cancel` set on daemon stop.
      fn round(&self, login: &str, body: &[u8], cancel: &AtomicBool) -> Result<Vec<u8>, Fail>;
  }
  ```
- **Reuses:** none. Fakes: `ci::testing::Scripted` (engine tests), `GhCli` + `fake-gh` (daemon tests).

### `pernix-engine/src/ci/gh.rs` `GhCli`
- **Purpose:** production port over the `gh` program.
- **Interface:** `GhCli::new(program: Option<PathBuf>, env: &GitEnv)`. `program = None` -> resolve `gh` on `PATH` per round (no spawn: dir walk, like the service `capture.rs` lookup); `Some(p)` -> exactly `p`, `PATH` never read (R11.2).
- **Round:** (1) `gh auth token --hostname github.com --user <login>`, env DS3 minus every `GH_TOKEN`, `GITHUB_TOKEN`, `GH_ENTERPRISE_TOKEN`, `GITHUB_ENTERPRISE_TOKEN`, `GH_HOST`; limit 10 s. (2) `gh api graphql --hostname github.com --input -`, body on stdin, env DS3 + `GH_TOKEN=<token>`; limit 30 s. Token stdout buffer zeroed after (2) is spawned. argv carries no repo name, number, sha or token (body on stdin; local `ps` sees nothing private).
- **Classification (`Fail`)** from exit, stderr (first 512 B, never logged raw), and body:
  | Signal | `Fail` |
  |---|---|
  | spawn `NotFound` | `GhMissing` |
  | (1) stderr `unknown flag: --user` | `GhMissing` (too old; command names "gh 2.40 or later") |
  | (1) non-zero or empty token | `Auth` |
  | (1) timeout (killed at 10 s) | `TokenStall` (RK1 rule, DS4) |
  | (2) stderr `HTTP 401` | `Auth` |
  | (2) stderr `HTTP 403`/`429` + `rate limit`, or body error `type: RATE_LIMITED` | `RateLimited { until }` (`resetAt`, `retry-after`, else D7 ladder) |
  | (2) stderr `HTTP 5xx`, connect/DNS/TLS text, or timeout | `Offline` |
  | body not JSON / missing `data` | `BadOutput` |
  | cancel set | `Cancelled` (no state change) |
- **Reuses:** `pernix_store::child::run`.

### `pernix-engine/src/ci/map.rs` (pure)
- `pub fn query(asks: &[Ask]) -> Vec<u8>`: JSON `{query, variables}`; per ask alias `i<n>` with variables `o<n>`, `r<n>`, `n<n>`, `s<n>`; plus `rateLimit { limit remaining resetAt }`. Per ask: `repository(owner,name){ pullRequest(number){ state headRefOid } object(oid){ ... on Commit { statusCheckRollup { contexts(first:100){ nodes{ __typename ... on CheckRun { name status conclusion detailsUrl startedAt completedAt isRequired(pullRequestNumber) checkSuite{ workflowRun{ url } } } ... on StatusContext { context state targetUrl createdAt isRequired(pullRequestNumber) } } } } } }`. `isRequired` fetched always so Q2(b) is a filter change only.
- `pub fn parse(body: &[u8], n: usize) -> Result<Parsed, Fail>`: borrowed serde structs, unknown fields ignored; per alias `Obs::Pr(PrObs) | Obs::Missing` (alias null or `NOT_FOUND` error = no access or no such PR).
- `pub fn state_of(raw) -> CheckState`: D4 table.
- `pub fn aggregate(checks: &[RawCheck], cx: &AggCtx) -> Ci` — **the held decision point (Q1, Q2)**:
  ```rust
  pub struct AggCtx { pub now: Millis, pub head_seen: Millis }
  pub fn aggregate(checks: &[RawCheck], cx: &AggCtx) -> Ci {
      let counted = checks.iter().filter(|c| counts(c));        // Q2: all (a) | c.required (b)
      // fail > running > pass, over `counted`
      ...
      if none counted { return zero_checks(cx); }               // Q1: Pending (a) | Green after 10 min (b) | Green (c)
  }
  ```
  `counts` and `zero_checks` are the only lines that change per answer. Its implementation is a separate task, not started before Q1/Q2 are relayed. Everything else calls `aggregate` and is answer-independent.
- `pub fn shape(checks: &[RawCheck]) -> (Option<Box<[Check]>>, Option<Box<str>>)`: D4 names (truncate 120 at char boundary), URLs through `pr.rs` `check_url` (invalid -> `None` for that URL), first 64 by name, `runUrl` rule, `at` = completed else started via `parse_utc_seconds` (unparsable -> round `BadOutput`). Empty -> `None` (matches `RecordPush` reset, so equality holds).
- `pub fn decide(pr: &PrState, item_head: GitSha, obs: &Obs, cx: &AggCtx) -> Decision`:
  - `Missing` -> `Decision::NoAccess`.
  - `CLOSED` / `MERGED` -> `Decision::Stop` (R1.5).
  - head != `item_head` -> want `(Pending, None, None)` (D5), flag mismatch; `Record` iff want != stored (`ci`, `checks`, `run_url`), else `Same` (D5 unchanged by A1).
  - else want `(aggregate, shape)`; `Record` iff a DS7 trigger fires, else `Same`. A `Record` always carries the full current list and run URL.
  - Every result also returns `running: bool` = any observed check `running` (feeds DS1, not stored).
  - `Record` -> `Decision::Record(CommandKind::RecordCi{ head: item_head, .. })`.

### `pernix-engine/src/ci/rec.rs` `Recorder`
- **State** (Data Models). Interfaces:
  - `note(&mut self, id, Option<Target>, now, jitter: u16)`: insert/update/remove. New or head/number changed -> `due = now + 15 s`, `closed = false`. Same head -> keep `due`. Recomputes cached `next`.
  - `roots_changed(&mut self)`: clears `skip_repo` marks (remote may now be GitHub).
  - `due(&self) -> Option<Millis>`: cached `next`; `None` when nothing eligible or every login is waiting with no item due. O(1), 0 allocations.
  - `round(&mut self, now, slots) -> Option<Round>`: earliest-due login not in backoff; its asks due by `now + 5 s`, at most 50, oldest due first; items whose slot remote is not GitHub get `skip_repo` and leave the due set; sets `flight`.
  - `fold(&mut self, round, outcome, now, entropy) -> Vec<(ItemId, Decision)>`: updates login state (D7) and per item `due` (D6) from the decision and the value the item will hold; clears `flight`.
  - `status(&self, slot) -> Option<CiStatus>`.
- **Startup (R4.6):** on `Core::open` every noted item gets `due = now + 15 s + jitter(0..30 s)`.

### `Core` glue (`core.rs`)
- Field `ci: Recorder`.
- `rederive`: after `derive`, `self.ci.note(id, ci::target(&item, self.index login of id, own logins), now, jitter)`. `derived.retain` also drops gone ids from `ci`.
- `ci::target(item, login, own) -> Option<Target>`: non-terminal, `live_pr` with `merged == None`, `item.head == Some(h)`, login in own logins -> `Target { login, slot, number, head: h }` (R1.1 item part; repo part checked in `round`).
- `set_roots`: `ci.roots_changed()`.
- `pub fn ci_due(&self) -> Option<Millis>`; `pub fn ci_job(&mut self, now) -> Option<CiJob>` (round + body + `Arc<dyn GitHub>`); `pub fn fold_ci(&mut self, job: CiDone, now)`: per `Decision::Record` -> `self.command(id, Command{ key: ci_key(), kind }, &Actor::System, Channel::System, &mut no_render, &mut buf)`; error -> one log line (R3.4), item `due` per D6. `ci_key()` = `ci-` + 16 hex from `cfg.entropy` (fresh per command, R3.7; `parse_idem_key` shape).
- `pub fn ci_status(&self, slot_ix) -> Option<CiStatus>`.

### Scheduler (`pernix-api` `lib.rs`)
- Second channel + thread `pernix-ci` (same loop as `pernix-net`).
- Loop sleeps to `min(sched::next, core.ci_due())`. When the ci due wins: `pool(core, c.ci_job(now))` -> send to `pernix-ci`; its fold arrives on the existing `done_rx`.
- Stop: set the shared `cancel: Arc<AtomicBool>` before `rt.shutdown_timeout`; `child::run` kills and reaps within one 20 ms poll; the `pernix-ci` thread is joined with a 1 s cap (R5.1). `ci_due` is read in the same `pool` call as `sched::next`, so no extra lock round trip.

### Daemon (`main.rs`)
- Flag `--gh <path>` -> `GhCli::new(Some(path), ..)`; absent -> `GhCli::new(None, ..)`. Usage string updated.

### Status and CLI
- `status.rs`: `ci: core.ci_status(ix).map(view)`; `None` for repos with no eligible item (R5.2).
- `out.rs` repo line suffix: `  ci <state> items <n> last <ago|never> next <in>`; for `auth-failed` / `gh-missing` an indented line with the command; `--json` = wire.
- Log: one line per login state change, `pernixd: ci <repo-id> <state>`; never token, body, stderr text, query.

### Test fakes
- **`ci::testing::Scripted`** (engine, `#[cfg(any(test, feature = "testing"))]`): queue of `Result<Vec<u8>, Fail>` per login; records `(login, body)` calls.
- **`fake-gh` bin** (`pernix-engine` feature `fake`, `src/bin/fake-gh.rs`, built like fake-orca): reads `<dir of exe>/fake-gh.cfg` or `FAKE_GH_CFG` path: rules `argv-prefix -> exit, stdout file, stderr text, sleep ms`; appends one line per call to `fake-gh.log` (argv, env names, whether `GH_TOKEN` set, stdin length). Mode `fail`: writes marker, exit 1. Run in place from the cargo target dir by absolute path; never copied (R10.3).

## Data Models

```rust
// pernix-model wire (additive)
pub struct RepoRow<'a> { /* existing */ #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)] pub ci: Option<CiStatusView<'a>> }
pub struct CiStatusView<'a> {           // camelCase
    pub state: CiRecState,
    pub items: u32,                      // eligible items in this repo
    pub head_mismatch: u32,              // D5 count
    pub last_ok: Option<Millis>,
    pub next: Option<Millis>,
    pub until: Option<Millis>,           // rate-limited
    pub command: Option<&'a str>,        // auth-failed / gh-missing
}
pub enum CiRecState { Polling, Offline, AuthFailed, GhMissing, RateLimited, NoAccess, BadOutput }  // kebab

// engine
pub struct Target { login: Box<str>, slot: SlotKey, number: u32, head: GitSha }
struct Poll { t: Target, due: Millis, closed: bool, skip_repo: bool, mismatch: bool,
              running: Option<bool> }        // last observed "any check running"; None = not observed since note
struct LoginState { login: Box<str>, fail: Option<Fail>, streak: u8,
                    stalls: u8,                 // consecutive TokenStall; reset only by a successful token read
                    wait_until: Option<Millis>, last_ok: Option<Millis>, slow_until: Option<Millis> }
pub struct Recorder { polls: HashMap<ItemId, Poll>, logins: Vec<LoginState>, next: Option<Millis>, flight: bool }
pub struct Ask { id: ItemId, owner: Box<str>, repo: Box<str>, number: u32, head: GitSha }
pub struct Round { login: Box<str>, asks: Vec<Ask> }
pub struct RawCheck<'b> { name: &'b str, state: CheckState, url: Option<&'b str>, run: Option<&'b str>, at: Millis, required: bool }
pub enum Fail { GhMissing, Auth, TokenStall, Offline, RateLimited { until: Option<Millis> }, BadOutput, Cancelled }
// token read succeeded in the round <=> Ok, or Fail in {Auth (HTTP 401, stage 2), Offline, RateLimited, BadOutput}
```
Heap: one `Poll` per eligible item (~120 B; `Target.login` boxed per item). Bounded by items in PR status.

## Design decisions (this doc)

- **DS1 Cadence (D6).** `fast` = `Poll.running == Some(true)` (last observation had a running check, recorded or not, A1), or `Poll.running == None` and stored `ci == Pending`: next `+60 s`; else `+10 min`. So a run whose per-job progress is not recorded (DS7) still polls every 60 s until every check is terminal, also after an early red; `Decision::Stop` -> `closed`, out of the due set until `note` sees a new head/number; `NoAccess` -> `+30 min`. Login `slow_until` multiplies by 4.
- **DS2 Backoff (D7).** Ladder `[1, 2, 4, 8, 16, 30]` min by `streak`, jitter +-10 % from entropy; `Auth` and `GhMissing` jump to 30 min; `TokenStall`: `stalls += 1`, wait `min(30 min * 2^(stalls-1), 6 h)` = 30, 60, 120, 240, 360, 360 ... min (A2); `RateLimited` -> `until.min(now + 1 h)` or ladder if no time; success resets `streak`, `fail`; `stalls` resets only when the round's token read succeeded (see `Fail` note), never on time, restart excepted (DS6); `remaining * 10 < limit` -> `slow_until = resetAt`. While a login waits, its items keep their `due` but `next` skips them.
- **DS3 `gh` env.** Base as `child_env` (user env, or none when `GitEnv.clear`), then `GH_PROMPT_DISABLED=1`, `GH_NO_UPDATE_NOTIFIER=1`, `GH_SPINNER_DISABLED=1`, `NO_COLOR=1`, `CLICOLOR=0`, `GH_PAGER=`, `PAGER=`, `GIT_TERMINAL_PROMPT=0`; remove token vars (above). stdin = body or null, no TTY, `CREATE_NO_WINDOW` on Windows.
- **DS4 RK1 keychain.** What is guaranteed by construction: `gh` itself never prompts (DS3, no TTY, stdin not a terminal); the daemon never runs `gh auth login/refresh/switch`, never `security`, never touches the keychain itself; a token read that does not finish in 10 s is killed and counts as `TokenStall`, with the doubling wait of DS2 (30 min to 6 h, reset only by a successful token read). A locked keychain therefore gets at most 7 read attempts in its first 24 h (t = 0, 0.5, 1.5, 3.5, 7.5, 13.5, 19.5 h) and 4 per day after, never one every 30 min. What is not guaranteed: on macOS `gh` keeps tokens in the login keychain by default and reads them through `/usr/bin/security`; if the keychain is locked (lock-after-sleep/idle set), macOS may show an unlock dialog for that read. No env, flag or child setting prevents it, and a non-prompting lock probe would need `security` or a new dependency. On Linux the same holds for a locked Secret Service collection. Windows Credential Manager does not prompt. The store's push/fetch already read the same keychain entry through the `gh auth git-credential` helper (P5 ruling O2), so the recorder adds no new class of exposure. Residual accepted (Q-D1, O1). Closeout must state this residual (possible unlock dialog when the OS keyring is locked, bounded by DS2) in the human notice.
- **DS5 One round in flight** daemon-wide (D12); 50 asks cap per round; contexts `first: 100` (shortcut: more than 100 contexts on one commit reads the first 100; upgrade with `pageInfo` paging if seen).
- **DS6 No persisted state** (NG11). Restart: R4.6 jitter.
- **DS7 Record triggers (A1).** After `shape`, with stored `PrState` as `old` and the observation as `new`, `Record` iff any of:
  - (a) `new.ci != old.ci` (aggregate changed);
  - (b) a `new` check is `fail` and `old.checks` holds no `fail` check of the same name (newly failing job; red shows early with that job);
  - (c) no `new` check is `running` AND (`new.checks`, `new.run_url`) != (`old.checks`, `old.run_url`) (final list once, not again every 10 min).
  Otherwise `Same`: per-job progress while `ci` stays the same is not recorded. `old` is the stored state, so triggers survive restarts. Bound per CI run per item: one (a) record per aggregate change (typically pending -> red/green, at most 2), one (b) record per 60 s poll that finds a new failing job, one (c) record. Typical run: 1 (green: (a) and (c) in one record) or 2 (red: first fail via (a)+(b), final via (c)); each later poll that finds another newly failing job adds 1. `PartialEq` derives; `at` included in (c).

## Error Handling

### Error Scenarios
1. **`gh` missing / too old.** `GhMissing`; status `gh-missing`, command "install gh 2.40 or later"; retry 30 min. User: system page/CLI line; items keep last CI.
2. **Not logged in for that login / token read fails.** `Auth`; status `auth-failed`, command `gh auth login --hostname github.com`; 30 min.
2a. **Token read stalls (killed at 10 s; likely a locked keyring prompting).** `TokenStall`; status `auth-failed`, same command; wait doubles 30 min to 6 h, reset only by a successful token read (DS2, DS4).
3. **Offline / 5xx / timeout.** `Offline`; ladder.
4. **Rate limited.** `RateLimited`; status with `until`; no call before it.
5. **PR or repo not visible to the login.** `NoAccess` per item; status counts it; 30 min.
6. **Malformed output.** `BadOutput`; ladder; no panic, no record.
7. **`record-ci` refused** (`stale-head` race, `NotOwnItem`, `item-terminal`). Logged once, dropped; next `note` re-plans.
8. **`gh` hang.** Killed at limit; reads/commands unaffected (separate thread, no core lock held during the round).
9. **Daemon stop mid-round.** `cancel` kills child; fold discarded.
10. **Head mismatch.** D5 record `pending`; status `head-mismatch` count.

User impact in every case: CI not updated, reason on screen 12 data and `pernix system`; nothing blocked, no flag, no history line.

## Fixes

- **R9 `purge_refusals`.** `svc_uninstall.rs`: `let mine = |p| std::fs::metadata(p).unwrap().uid();` (`std::os::unix::fs::MetadataExt`); expected `/` reason = `if mine("/") == mine(&s.scratch.root) { "filesystem-root" } else { "not-owned" }`. Product code untouched. Red-first: run as root in a Linux container if available (no `sudo`); else CI evidence says not run (RK3).
- **R10 ETXTBSY.** `tests/support/exe.rs`: `pub fn run_fresh(cmd: &mut Command) -> io::Result<ExitStatus>`: retries `ErrorKind::ExecutableFileBusy` 50 x 20 ms. `pr_data.rs` direct stub run uses it. Red-first test (Linux, `#[cfg(target_os = "linux")]`): thread holds a write fd on a fresh stub for 200 ms; plain `Command::status` fails `ExecutableFileBusy`, `run_fresh` succeeds. Daemon-side spawns of copied fakes (fake-orca) happen long after the copy and are not changed; `fake-gh` is never copied.
- **R6.4 `http_pr_data_runs_no_gh`.** Daemon built by support with `GhCli::new(Some(fake-gh in fail mode))`, separate from the `PATH` stub; asserts both: `PATH` marker absent (R6.1), and fake-gh log shows only recorder calls (the item is eligible: PR #7, remote `github.com/o/r`, own login).

## Testing Strategy

Safety (R11, binding, copied into every task): scratch HOME/data, `unset CLAUDE_CONFIG_DIR` and every `ORCA_*` as explicit lines, loopback ephemeral ports, `GitEnv.clear`, never real `gh`/`orca`/`claude`/`agy`/`opencode`, no real gh auth, SSH keys, repos or remotes, synthetic fixtures only (owners `o`, logins `alpha`/`beta`, tokens like `fake-token-1`), no `sudo`/`osascript`/`security`, hard timeouts, shared `CARGO_TARGET_DIR` with `cargo clean -p` per gate, build `fake-orca` and `fake-gh` after cleaning, pnpm only, temp files deleted.

### Unit Testing (`pernix-engine` `ci/`, `pernix-store`)
- `map`: D4 table, every conclusion/status/commit-state row; `shape` truncation, URL drop, 64 cap, `runUrl` rule, empty -> `None`; `decide` each branch incl. D5 and `Same`, each DS7 trigger (a)/(b)/(c) alone and none (running -> running with job progress = `Same`; repeated final list = `Same`; `running` flag); `parse` committed fixtures (open/closed/merged, statuses + check runs, `NOT_FOUND`, `RATE_LIMITED`, garbage); `query` golden body. `aggregate` tests land with its own task after Q1/Q2.
- Billing case: fixture with every check run `failure` (and one `startup_failure`) -> `Red(Own)`; through `Core`: `merge_ready` = `CiNotGreen`, no `MergePermission` flag.
- `rec`: cadence (15 s first, 60 s fast incl. fast after an early red while jobs still run, 10 min slow, stop on closed), backoff ladder and reset, stalled token reads: consecutive `TokenStall` waits 30, 60, 120, 240, 360, 360 min, an `Offline` round with a successful token read resets `stalls`, `Auth`/`GhMissing`/`TokenStall` rounds do not, jitter bounds, rate-limit wait and low-remaining x4, 50-ask cap, one flight, `due()` None when empty; 0 allocations for `due()` (alloc counter).
- `child::run`: timeout kill, cancel kill, grandchild pipe grace (existing git tests keep passing after the move).
- `parse_utc_seconds`: valid, out of range, wrong length.
- `GhCli` classification table with `fake-gh` (argv, env, stdin; token never in argv).

### Integration Testing
- Engine (`tests/ci.rs`, `Scripted` port, `TestClock`): eligibility each R1 branch through real commands (start -> push -> PR); record on change only (equal poll -> history length unchanged, no commit due); write-volume bound (A1): scripted run of 12 jobs over 15 polls with many per-job transitions (queued -> in_progress -> success, one job failing mid-run) -> exactly 2 `pr-ci` lines (first fail, final list) and polls every 60 s throughout; green run of the same shape -> exactly 1 line; a second job failing in a later poll adds exactly 1; assert `pr-ci` count <= 4 for every scripted run; refused record dropped; idle 24 h simulated: 0 port calls, `ci_due() == None`; restart jitter window.
- Daemon (`tests/ci_recorder.rs`, `fake-gh`): end to end PR item -> `ItemView.pr` shows `ci`, checks, `runUrl`; watcher gets the event; token absent from fake-gh argv, daemon log, `/api/system`, history (R11.4); hang (sleep 60 s rule) -> item read and a command answer under their budgets, stop finishes and fake-gh pid gone; `gh-missing` (path to nothing); auth fail; malformed; `/api/system` + `pernix system --json` + human line.
- Roles (R7): Human/agent `record-ci` over HTTP and CLI -> 403 (existing test kept); route/CLI walk has no recorder trigger.
- Tripwire (R11.2): every `Config` literal sets `github`; support default is fake-gh `fail` mode with a marker asserted absent in `Drop` unless the test opted in; `GhCli::new(Some(p))` resolution test proves `PATH` unread; svc tests pass `--gh <fake-gh>`; service tripwire green.
- Existing alloc/perf: `unchanged_orca_steps_and_healthz_allocate_nothing` green; re-run on a quiet machine for CI evidence.

### End-to-End Testing
- Web: no hand-written change; `cargo xtask gen-ts` drift check; `pnpm run typecheck`, `pnpm test`, `pnpm run build` in `web/` read-only; CI e2e.
- Manual cases (tasks phase, human runs, real `gh`): token read with locked/unlocked keychain (RK1 observation), real GraphQL shape on one repo, footprint 15 min with 3 repos x 1 pending PR (< 0.15 % of a core).

## File map

| File | Change |
|---|---|
| `crates/pernix-store/src/child.rs` (new), `git.rs`, `text.rs`, `lib.rs` | `run` moved + cancel; `parse_utc_seconds`; exports |
| `crates/pernix-rules/src/pr.rs`, `lib.rs` | export `check_url`, `MAX_CHECKS` |
| `crates/pernix-model/src/wire.rs` | `RepoRow.ci`, `CiStatusView`, `CiRecState` |
| `crates/pernix-engine/src/ci/{mod,port,map,rec,gh,testing}.rs` (new), `src/bin/fake-gh.rs` (new), `core.rs`, `status.rs`, `lib.rs`, `Cargo.toml` (feature `fake`) | recorder |
| `crates/pernix-api/src/lib.rs` | `pernix-ci` thread, due merge, cancel |
| `crates/pernix-daemon/src/main.rs` | `--gh` |
| `crates/pernix-cli/src/out.rs` | `ci` suffix |
| `crates/pernix-daemon/tests/{ci_recorder.rs, support/mod.rs, support/exe.rs, pr_data.rs, svc_uninstall.rs, perf.rs, alloc.rs}`, `crates/pernix-engine/tests/{ci.rs, core.rs, board.rs, reads.rs, watch.rs, watch_alloc.rs}` | tests, `Config.github` |
| `crates/pernix-engine/tests/fixtures/gh/*.json` | synthetic responses |
| `web/src/api/{RepoRow,CiStatusView,CiRecState}.ts` | generated |

No new external crate; `Cargo.lock` changes only for the new bin target, if at all.

## Open questions

1. [x] **Q-D1 RK1 guarantee.** Resolved by foreman ruling msg_657ea138764a (2026-11-25): O1, residual accepted (same exposure as the push path), tightened: stalled token reads back off 30 min doubling to 6 h, reset only by a successful token read (DS2, DS4). Closeout states the residual in the human notice.
2. [ ] **Q1, Q2** (held from requirements): answers change only `aggregate`'s `zero_checks` and `counts`; its task waits for them.

## Links

- Related specs: api-gaps (R3, Q5, DS4-DS5, F1), api-gaps-2, engine-api (scheduler, net jobs), store (D4, DE10, `git.rs`), service (`capture.rs`, tripwire), cli (`login.rs`).
- Follow-ups: FU1 `RecordConflict`, FU2 `RecordMerged` / closed, FU3 red cause, FU4 screen 12 UI.
