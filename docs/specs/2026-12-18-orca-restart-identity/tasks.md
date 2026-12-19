---
status: approved
createdAt: 2026-12-18T19:42:00Z
updatedAt: 2026-12-18T19:54:05Z
approvedAt: 2026-12-18T19:54:05Z
completedAt: 2026-12-19T01:45:01Z
---

# Tasks: Agents keep working after an Orca restart

**Spec ID:** 2026-12-18-orca-restart-identity
**Requirements:** [requirements.md](./requirements.md) (approved, R1-R9)
**Design:** [design.md](./design.md) (approved)

## DAG shape

```
1 ──> 2 ──> 4 ──> 5 ──> 6 ──> 8
 └──> 3 ──────────┘           │
7 ────────────────────────────┘
```

- Live workers <= 2. Pairs that can run together share no file: 7 with any, 3 with 2 or 4.
- 1, 2, 4, 5, 6, 8 run one after the other in the spec checkout. 3 and 7 run in own child worktrees, merged back on done.
- One PR for the whole spec. No release, version bump or tag in it.

## All tasks

### Coordinator-confirmed clarifications (2026-12-18, binding)

Within the approved design, design.md stays as it is. Workers, verifiers and the reviewer treat them as binding.

- **K1.** R5.6 wins over order in the Overview diagram: run `verify_claim` on the new row first, store and log the new handle only when it accepts.
- **K2.** `Identities::verify` takes `look: Look` (`Ack`, `Old`, `Fresh`) and returns `Accepted { actor, save }`. New `needs_read`. Behaviour exactly as C2 "When recorded".
- **K3.** `start_of` is `Arc<dyn Fn(u32) -> io::Result<u64> + Send + Sync>`. `ExecEnv` gets field `pane` (`ORCA_PANE_KEY`).
- **K4.** R5.10 is checked in the existing no-row test of `crates/pernix-cli/tests/claims.rs`, no new test. PR facts live in `pr-facts.md` of this spec folder, committed.
- **K5.** `pernix role start` (PR #195, it_9454732ffb, not in the code at 38fd16da) belongs to R1.1: it works for a changed agent as every other command (foreman, 2026-12-18).

### Rules

- Read first: requirements.md, design.md sections named in the task, this section, the STANDARDS block of your dispatch. Code line numbers in docs are from 38fd16da.
- Build only what the task says. Unclear, or code contradicts task or design -> `orca orchestration ask`, never guess. Need a file outside Files -> ask first.
- PR #195 comes first: once it is merged, and before task 5 starts, the coordinator merges `main` into the spec branch. Task 5 never starts on a branch without it. Workers never merge `main`.
- Fakes only. Never the real `orca` (except `orca orchestration` mail to your coordinator), `claude`, `agy`, `opencode`. Never touch installed pernixd, its home data dir, its login service or installed binaries. Never restart, quit or reload Orca, never put the Mac to sleep. Never run H1-H5 (R9.4).
- Tests: scratch data dirs, loopback ephemeral ports. No real-time dependence: no new sleep, no wall clock, no fixed-timeout assertion. Move fake clock with `d.clock.advance`. Existing bounded polling helpers are fine. No more tests than the task lists.
- Committed text holds no real user name, home path, private repo name or token-shaped text.
- Commit on your branch, small plain messages, no co-author line. No push, PR, rebase, tag, CI rerun. Quoted heredocs only (`<<'EOF'`).
- Delete scratch at the end with `rm -rf` on its literal printed absolute path, in its own command.

### Rust gates

Setup, once per shell:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
mktemp -d                                   # print it, then use the literal path below
export CARGO_TARGET_DIR=<that path>/target
unset CLAUDE_CONFIG_DIR ORCA_TERMINAL_HANDLE ORCA_PANE_KEY ORCA_WORKTREE_ID ORCA_AGENT_LAUNCH ORCA_AGENT_LAUNCH_TOKEN
```

Keep `ORCA_*` set in the shell you use for `orca orchestration` (pass `--from`). `env | grep ORCA_` in the gate shell: unset the rest by name too.

Every command as `caffeinate -i -s timeout 1800 <command>`, long ones in background. Record `pmset -g batt` per run: below 30 % on battery -> ask. Free disk below 8 GiB -> ask.

1. `cargo clean -p <member>` for each workspace member the gate builds, then rebuild fakes:
   - `cargo build -p pernix-orca --features fake --bin fake-orca`
   - `cargo build -p pernix-store --features fake --bins`
   - `cargo build -p pernix-cli --bin pernix`
2. `cargo fmt --all`, then `cargo fmt --all --check`
3. CI clippy lines (`.github/workflows/build.yml`):
   - `cargo clippy --workspace --all-targets --locked -- -D warnings`
   - `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
   - `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
   - `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
   - `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
4. Tests the task names. A failure in code you did not touch: clean those members, rerun once, then report.

### Node gates

`timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs` and `timeout 120 node scripts/build.mjs --check`. No pnpm needed: no web file changes. A changed `web/` file -> stop and ask.

## Tasks

- [x] 1 Reproduce the defect on unfixed code, red test and fake rows
  - Files: crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/support/world.rs, crates/pernix-daemon/tests/actors.rs, docs/specs/2026-12-18-orca-restart-identity/pr-facts.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: defect shown with fakes before any product change (R9.2), test red before fix. No file under any `src/`.
  - Steps:
    1. `world.rs` `orca_world`: each row also gets `t["incarnationId"] = json!(format!("inc-{n}"))`. Today all rows carry the template's id.
    2. `support/mod.rs` `Chain::ix`: pid below `HOP_PID` -> hop 0 (any real process is the peer, so a spawned `pernix` can use a `Chain` too), else `pid - HOP_PID`.
    3. `actors.rs`: the three clones of `t["terminals"][0]` (new handles `77`, `c3`, `c3`) set an own `incarnationId` (`inc-77`, `inc-c3`).
    4. `actors.rs`, inside `#[cfg(unix)] mod seat`: helper `agent_hops(n: &str) -> Vec<Hop>` = `[hop("pernix", Some(&handle(n)), false), hidden("zsh"), hop("claude", Some(&handle(n)), false), hidden("zsh")]`.
    5. Helper `async fn new_handle(d: &Daemon, pane: &str, h: &str)`: in `terminal.list.json` the row with `tabId` `tab-<pane>` gets `handle(h)`, all else same. Then `d.clock.advance(3_000)` and one GET with a claim of unlisted handle `99` (`claim(d, &handle("99"), "tab-99:leaf-99", "wt-99")`): its refusal forces one read, so new rows are current when it returns. No sleep.
    6. Test `changed_agent_goes_on`: `world` with chain `agent_hops(A)`, worktrees `wt-a1`, `wt-b2` without agent rows. `world` creates the item as human over the UI. `d.clock.advance(2_000)`, agent `a1` opens a thread (known agent). `new_handle(&d, A, "d4")`. Then with the unchanged claim `agent(&d, A)`: GET `/api/board` and one `open-thread`. `println!` status and body of both. Assert 200 for both, and event actor handle = `handle(A)`.
    7. Mark it `#[ignore = "red until task 5 of 2026-12-18-orca-restart-identity"]`.
    8. Run: `cargo test -p pernix-daemon --test actors changed_agent_goes_on -- --ignored --nocapture`. Must fail with 403 and reason `no-row` for read and write. Print both before the first assert, so one run shows both.
    9. Write `pr-facts.md` (no frontmatter) with headings `Defect`, `Cause`, `Fix`, `After the fix`, `Red test`, `Unverified`, `Release notes`, `Gates`. Fill `Defect`: commit sha, command, both replies verbatim, failing assert. Fill `Red test`: test name and file. Fill `Cause`: `crates/pernix-engine/src/verify.rs:124` looks up by handle only, `crates/pernix-api/src/routes.rs:605` repeats same lookup. Others `pending task 8`.
  - Gate: Rust gates 1-3, then `cargo test -p pernix-daemon --all-features --no-fail-fast` and `cargo test -p pernix-cli --all-features --no-fail-fast`.
  - Acceptance: ignored test fails only because of `no-row`, output in `pr-facts.md`. All other tests green. `git diff --stat` shows no `src/` file.

- [x] 2 Engine: incarnation in the reader, identity records, TermIndex
  - Deps: 1
  - Files: crates/pernix-orca/src/schema.rs, crates/pernix-orca/src/snapshot.rs, crates/pernix-orca/tests/drift.rs, crates/pernix-orca/tests/alloc.rs, crates/pernix-engine/src/identity.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/verify.rs, crates/pernix-engine/src/orca.rs, crates/pernix-engine/src/watch.rs, crates/pernix-engine/tests/core.rs, crates/pernix-engine/tests/bell.rs, crates/pernix-engine/tests/liveness.rs, crates/pernix-engine/tests/watch.rs, crates/pernix-daemon/tests/bell_perf.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/start.rs, crates/pernix-api/src/dag.rs, crates/pernix-api/src/errors.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: proof and records as a library, not called by any route yet (R1.1, R1.4, R1.5, R1.8, R1.9, R2.2, R2.3, R2.5, R2.7, R3.4, R5.1-R5.6, R6.1-R6.4, R7.1, R7.4, R7.5). Read design "The proof", C1, C2, C3, "pernixd restart, damage, several changes", "Data and wire changes", and K1-K3.
  - Reader (C1):
    - `schema.rs` `TERMINAL`: `opt("incarnationId", Ty::Str(ID), 11)`. Row build: `incarnation: o(r[11])?`. If slot count has a fixed bound, raise it to fit.
    - `snapshot.rs` `Terminal`: `pub incarnation: Option<Box<str>>`.
    - Every `Terminal { .. }` literal gets the field: `None` in tests, `st(t, "incarnationId")` in `drift.rs`. `alloc.rs`: add `usize::from(t.incarnation.is_some())` to the kept-string sum. `watch.rs`: only the literal in `mod tests`.
  - `verify.rs`:
    - `NotVerified` gets `pub moved: bool`: another handle holds the pane, or the caller's handle was replaced. `false` in every existing literal (`verify.rs`, `routes.rs`, `start.rs`, `dag.rs`, test in `errors.rs`). No other change in pernix-api.
    - `TermIndex`: new `by_incarnation: HashMap<Box<str>, Hit>` filled in `build`, new `ids: Arc<Identities>`. `build` keeps its signature and leaves `ids` default.
    - `pub fn set_ids(&mut self, ids: Arc<Identities>)`, `pub fn ids(&self) -> &Arc<Identities>`.
    - `pub fn incarnation_of<'a>(&self, row: &'a Terminal) -> Option<&'a str>`: `None` when missing or held by several rows. `pub fn incarnation_row(&self, i: &str) -> Option<&Terminal>`: one row or `None`.
    - `pub fn pane_row(&self, pane: &str) -> Result<Option<&Terminal>, ()>`: union of `by_pane` and `by_recorded` hits. No row -> `Ok(None)`, one distinct row -> `Ok(Some)`, `Dup` or two distinct rows -> `Err(())`.
    - `pub fn at(&self, h: &str) -> Option<&Terminal>`: `row(h)`, else `ids.row(h, self)`. `pub fn first(&self, h: Handle) -> Handle`: `ids.first(h, self)`.
    - `roots(runs, workers)` returns two sorted, deduped hash sets: run coordinators, and handles of workers not `over`. `is_foreman(h)`: let `hs = ids.handles(h, self)`; any of `hs` in first set and none of `hs` in second.
    - `row` and `verify_claim` keep their logic. Adapt the two `foreman_roots*` tests to the new return type, same cases.
  - `orca.rs` `Published::of`: when it builds a new `TermIndex` and `prev` is `Some`, `set_ids(Arc::clone(prev.terms.ids()))` before the `Arc`.
  - `identity.rs` (`pub mod identity;` in `lib.rs`), types:
    - `pub const FILE: &str = "identities.json"`; `pub type StartOf = Arc<dyn Fn(u32) -> io::Result<u64> + Send + Sync>`.
    - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Proc { pub pid: u32, pub start: u64 }`.
    - `#[derive(Clone, Debug)] pub struct Caller { pub proc: Proc, pub handle: Handle, pub pane: Option<Box<str>> }`.
    - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Look { Ack, Old, Fresh }`: `Ack` never records; `Old` = no terminals read since the request; `Fresh` = the read in `p` started after the request.
    - `#[derive(Clone, Copy, Debug)] pub struct Accepted { pub actor: AgentActor, pub save: bool }`.
    - Private `Rec` as in C2. `pub struct Identities` holds `Mutex<Vec<Rec>>`, `Option<DataDir>`, `StartOf`, save `Mutex<()>`. Hand-written `Default` (no records, no data dir, `start_of` answers `Unsupported`) and `Debug`.
  - `identity.rs`, functions:
    - `pub fn load(data: &DataDir, now: Millis, start_of: StartOf) -> Identities`: pattern of `Reads::load`. Remove leftover `.tmp`. Missing -> empty, no file written. Damaged or `v` not 1 -> rename to `identities.json.bad-<ms>`, one `eprintln!` line, empty. JSON form as in design "Data and wire changes", through `serde_json::Value` (no new dependency). Any bad entry -> file is damaged.
    - `pub fn save(&self)`: save lock, then records lock only to copy, release it, `write_atomic`, release save lock. Error -> one `eprintln!`, records stay.
    - `pub fn needs_read(&self, claim: &Claim, caller: Option<&Caller>, p: &Published) -> bool`: true only when caller's handle = claim's handle, `row(claim.handle)` exists, it has an incarnation, caller's `proc` is not in the record for it, and that record is absent or has same `handle` and empty `later`.
    - `pub fn verify(&self, claim: &Claim, caller: Option<&Caller>, p: &Published, mono: u64, now: Millis, look: Look) -> Result<Accepted, NotVerified>`, rules below.
    - `pub fn row<'t>(&self, h: &str, t: &'t TermIndex) -> Option<&'t Terminal>`: record with `handle` = h, at least one live process (`start_of(pid)` = `Ok(start)`), and `t.incarnation_row(I)` is `Some` -> that row.
    - `pub fn handles(&self, h: &str, t: &TermIndex) -> Vec<Handle>`: find record by incarnation of `t.row(h)`, else a record that has h in `handle` or `later` and whose incarnation has a row in `t`. Result without duplicates: its `handle`, all `later`, handle of the incarnation's current row. No record -> h alone.
    - `pub fn first(&self, h: Handle, t: &TermIndex) -> Handle`: same record lookup; record has a live process -> its `handle`, else h.
  - `verify` decides. Never hold the records lock while calling `verify_claim`, `is_foreman`, `handles`, `row` or `first`: they lock it again. `known` = caller's `handle` equals record's `handle` and its `proc` is in `procs`. `moved refusal` = `NotVerified { reason: NoRow, moved: true, data_age_ms: age of terminals section }`.
    1. `verify_claim` -> any error except `NoRow`: return it unchanged.
    2. `Ok`, row without incarnation: accept, no save.
    3. `Ok`, no record for I: caller's pane = claim's pane and caller's handle differs -> moved refusal. `Ack` -> accept, nothing recorded. Caller with own handle = claimed and `Old` -> accept, nothing recorded. Else new record (`handle` = claimed, `at` = now, no `later`, `procs` = caller's proc only when its handle = claimed), save.
    4. `Ok`, record has same `handle`, `later` empty: caller with own handle = claimed and not in `procs`: `Ack` -> accept; `Old` -> refuse `OrcaUnavailable` when `!orca::up(&p.state)`, else `AgentStateUnknown`; `Fresh` -> add proc, save. Every other caller -> accept, no save.
    5. `Ok`, record has another `handle` or `later` not empty: `known` -> accept with actor `handle` = record's `handle`, else moved refusal. Claimed handle new to the record and not `Ack` -> push to `later`, save.
    6. `NoRow`: `pane_row(claim.pane)`: `Ok(None)` -> `NoRow`, `moved: false`. `Err` -> moved refusal. One row: its incarnation has a record with claimed handle in `handle` or `later`, and `known` -> `verify_claim` with that row's handle. Its error is returned and nothing is stored (K1). `Ok` -> actor `handle` = record's `handle`; row's handle new to the record and not `Ack` -> push to `later`, save. Otherwise moved refusal.
    - Each push to `later`: after unlock `eprintln!("pernixd: terminal {H1} now has handle {H2}")`.
    - Each added proc: cleanup over all records as C2 "Cleanup". "No such process" = `ErrorKind::NotFound` or raw OS error 3 on unix. Any other error keeps the proc. One day = 86_400_000 ms.
  - Tests:
    - `identity.rs`: one table test over `verify` with design's cases (kept handle, H1 after change, H2 sent, H1 -> H2 -> H1, unknown process, reused pid, other incarnation, missing and repeated incarnation) plus new row with `pty:` tab -> `TabNotOpen` and record unchanged. One test for save, load, damaged file, cleanup. Scratch dir `crate::testutil::Scratch`, `start_of` = closure over a map.
    - `verify.rs`: `is_foreman` with several handles: run on H1, run on H2, run on another agent's handle (false), H1 in an unsettled dispatch (false).
  - Gate: Rust gates 1-3, then `cargo test -p pernix-orca -p pernix-engine -p pernix-api -p pernix-daemon --all-features --no-fail-fast` and `cargo test -p pernix-model -p pernix-orca --locked`.
  - Acceptance: no behaviour change in daemon, all existing tests green without changed expectations except the two `foreman_roots*` forms. An allocation test that fails -> ask, with numbers.

- [x] 3 Peer: start time, pane in exec env, agent process
  - Deps: 1
  - Files: crates/pernix-api/src/peer/mod.rs, crates/pernix-api/src/peer/macos.rs, crates/pernix-api/src/peer/linux.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/actors.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: find the caller's agent process and its start time (R1.1, R5.2, R5.4, R7.5). Read design "The proof", "Operating systems", "Reused process id", K3. `windows.rs` stays as it is.
  - Steps:
    1. `ProcInfo`: `fn start(&self, _pid: u32) -> io::Result<u64> { Err(io::ErrorKind::Unsupported.into()) }`, doc: start time, unit per OS, equal on every read of one process.
    2. `macos.rs`: `Kinfo.start` from `kinfo` buffer offset 0: `tv_sec` i64 at 0, `tv_usec` i32 at 8, value = sec * 1_000_000 + usec. No second sysctl form.
    3. `linux.rs`: `stat_field` generic over `FromStr`; `start` = `stat_field::<u64>(pid, 19)`.
    4. `ExecEnv`: `pub pane: Option<Box<str>>`, filled in `env_strings` from `ORCA_PANE_KEY` (new `pub const PANE_ENV`), first value wins as for `handle`. Update every `ExecEnv` literal in Files.
    5. `pub struct AgentProc { pub pid: u32, pub start: u64, pub handle: Handle, pub pane: Option<Box<str>> }` (derive `Clone, Debug, PartialEq, Eq`) and `pub fn agent_process(pid: u32, me: u32, procs: &dyn ProcInfo, hint: &OrcaHint<'_>) -> Option<AgentProc>`, logic in a method of `Rules` so tests can set `os`.
    6. Walk: peer first, then parents, uid rules and `MAX_HOPS` of `classify` (macOS skips a foreign or `EPERM` uid, Linux ends there). Move the shared parent-plus-uid step into one private method used by both, `classify` behaviour unchanged.
    7. On each same-uid process read image, test with `agent_image`. Read env only of agent images. Nearest agent image: env read error, hidden env, or no valid handle -> `None`. Further agent images: same handle -> becomes the result (outermost wins); other handle or hidden env -> skipped; read error -> `None`. Peer uid not `me`, any other read error, cap, no agent image, failing `start` of the result, `Plat::Windows` -> `None`.
    8. `support/mod.rs`: `Hop` gets `pub start: u64`, `Chain::start` returns it. `OutsidePeer` and `UnreadablePeer` keep the default. `actors.rs`: `hop` and `hidden` set `start: 1`; `hop` sets `pane: None`.
  - Tests:
    - `peer/mod.rs`: one table test over `agent_process` on Mac and Linux rules: nested `claude` -> `opencode` gives outer pid; overridden peer handle still gives the agent's handle; agent with another handle above is skipped; hidden env of nearest agent; read error above it; no agent. `Table` gets a start value.
    - `own_process_reads` in `macos.rs` and `linux.rs`: `start(me)` is `Ok` and equal on two reads.
    - `procargs_env_parse` and `environ_parse`: add `ORCA_PANE_KEY` to the existing input.
  - Gate: Rust gates 1-3, then `cargo test -p pernix-api -p pernix-daemon --all-features --no-fail-fast`. Linux code is compiled by CI only: say so in worker_done.
  - Acceptance: every existing `classify` test green and unchanged.

- [x] 4 Engine: current row of a changed agent at every lookup, purge list
  - Deps: 2
  - Files: crates/pernix-engine/src/watch.rs, crates/pernix-engine/src/liveness.rs, crates/pernix-engine/src/status.rs, crates/pernix-engine/src/core.rs, crates/pernix-svc/src/purge.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: doorbell, liveness, status and stored starts follow a changed agent (R2.1, R2.6, R4.1, R4.2, R4.4, R4.6, R4.7), purge removes the new file. Read design "Handles: every place", "Doorbell before first command", "Data and wire changes". Task 2 gives `TermIndex::{at, first, ids}` and `Identities::handles`.
  - Steps:
    1. `watch.rs` `mailbox_with`: step 0 cut guard stays `row`. Step 1 filter uses `terms.at(h)`, same pane and pty match. After choosing latest joined handle `h`: `cur` = handle of `terms.at(h)`. Run lookup and final `Mailbox::term` use `cur`. Worker rows: `terminal_handle` is any of `terms.ids().handles(h, terms)`. A run with coordinator H1 only then gives `term:<cur>`.
    2. `watch.rs` auto-subscribe closure `sub` (near line 1438): `terms.at`.
    3. Unchanged on purpose: `close_moved`, predecessor check near line 1106, `find`, `resolve`, `settled`.
    4. `watch.rs`: `pub(crate) fn terms(&self) -> &TermIndex` on `Watch`.
    5. `liveness.rs` `resolve`: last step `p.terms.at(handle)`. `status.rs` `terminals_with_items` filter: `orca.terms.at(h)`.
    6. `core.rs` `apply`: after the `via` check, for `Start` with `StartAssignee::Agent(a)`, `Restart` and `RecordDispatch`: `a.actor.handle = self.watch.terms().first(a.actor.handle)`. Nothing else in the command changes.
    7. `purge.rs`: `"identities.json"` in `KNOWN` (length 8), `name.starts_with("identities.json.")` in `known`, doc comment, both seed and check lists of the existing tests (`identities.json`, `identities.json.bad-1`).
  - Tests: one in `watch.rs` `mod tests`: `TermIndex` with `Identities` that accepted H1 and has row H2, joined H1 only: mailbox `term:<H2>`; with run on H2 `run:<id>`; with run on H1 only `term:<H2>`; recorded process dead -> `NoMail::NoRow`. Build `Identities` through `load` and `verify`.
  - Gate: Rust gates 1-3, then `cargo test -p pernix-engine -p pernix-svc -p pernix-daemon --all-features --no-fail-fast`.
  - Acceptance: with default `Identities` every existing doorbell, watch and liveness test is green and unchanged.

- [x] 5 Daemon: claims checked against identity records, refusal text
  - Deps: 3, 4
  - Files: crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/watch.rs, crates/pernix-api/src/errors.rs, crates/pernix-daemon/tests/actors.rs, crates/pernix-daemon/tests/bell.rs, crates/pernix-cli/tests/watch.rs, crates/pernix-cli/tests/claims.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: defect fixed. A known changed agent goes on, every other one is refused with cause and next step (R1.1-R1.5, R1.8, R1.9, R2.1-R2.7, R3.1-R3.6, R4.1-R4.7, R5.1-R5.10, R6.1, R6.2, R9.1). Read design C2 "When recorded", C4, "Error handling", "Integration tests", K1-K4.
  - Steps:
    1. `lib.rs` `start`: before `orca_thread`, `Identities::load(&data, clock.now(), start_of)`. `start_of` closure owns a clone of `procs`: `Some(p)` -> `p.start(pid)`, `None` -> `peer::Os::default().start(pid)`. Pass `Arc<Identities>` to `orca_thread`, which calls `set_ids` on the first `Published`'s `TermIndex` (`Arc::get_mut`) before sharing it.
    2. `routes.rs`: `fn caller(app: &App, peer: Option<u32>) -> Option<Caller>`: `peer::agent_process` with same `hint` and `procs` as `seat`. Share that setup, do not copy it.
    3. `verified(app, c, caller)`:
       - `p = app.published()`. `needs_read` false -> `verify(.., Look::Old)`. `Ok` -> done. `OrcaUnavailable` and `!orca_running` -> return it, no wait, as today.
       - Otherwise, when Orca runs: one forced read and wait as `read_newer`. `Look::Fresh` only when `read_since(&p, t_force)` holds for the returned view, else `Look::Old`. `read_newer` returns that bool too, adapt its other caller.
       - `needs_read` true and Orca does not run: no wait, `Look::Old`.
       - Then `verify` once on that view and return its result.
       - `Accepted.save` -> `tokio::task::spawn_blocking` with `save()`, awaited before the request goes on.
    4. `AckWho`: after `seat`, one `verify(.., Look::Ack)` on current view. Remove pane fallback. No wait, no record, no save. Rewrite its doc comment.
    5. `seat`: `Pane::Unresolved` with a claim -> `Seat::Agent { handle: None }`. Without a claim as today. Never `Human`.
    6. `focus_terminal`: handle of `published().terms.at(req.handle)`, else the request's handle.
    7. `api/watch.rs` `key_ref`: `p.terms.at`.
    8. `errors.rs`: consts `MOVED` and `GONE`, text exactly as design "Error handling" (R5.7, R5.8). `NoRow` with `moved` -> `MOVED`, `NoRow` without -> `GONE`, `TabNotOpen` -> `NO_TAB`, else as today. Wire reason and exit code unchanged.
  - Tests in `actors.rs` `mod seat` (unix only: Windows has no proof by design). Advance clock 2_000 before each agent's first command, also in existing `seat` tests that let a `claude` hop send its own handle:
    1. `changed_agent_goes_on`: remove `#[ignore]`. Extend: second new handle (H3), goes on; `d.stop()`, `d.start()`, wait with `read_rows`, goes on; claim with H3 gives actor handle H1; `POST /api/watch/acks` with the H1 claim is not refused `not-verified` (any other answer is fine); run coordinator set to the new handle -> `foreman` true, set to `b2`'s handle -> false.
    2. `changed_agent_never_reviews_its_own_work`: `to_code_review` by `a1`, new handle, `record-review` with H1 and with H2 claim both refused `NotIndependent`; `b2` (own chain) is accepted.
    3. `two_agents_known_before_the_change_stay_one`: A and B in one shell, both with a command before the change. After it both go on as H1, and B's review of A's work is refused `NotIndependent`. Keep both processes alive in the chain: A = `[pernix, zsh, claude(start 1), zsh(start 2)]`, B = `[pernix, zsh, zsh(start 1), claude(start 2), zsh]`. `Chain` gives pids by position, so each one's pid keeps its start time while the other calls.
    4. `later_agent_in_the_shell_is_refused`: same hops as A, `claude` with another start. After the change: read, write and ack refused `no-row`, message contains `gave this terminal a new handle` and `NEW terminal`, item history and `identities.json` unchanged. Second case in a fresh world: fixture row already has the new handle but the daemon has not read it yet, first command of later agent (clock advanced) is refused too.
  - Other tests:
    - `bell.rs`: `changed_agent_is_rung_at_its_new_handle` (unix only, `Chain`): watcher known by a drain, its row gets a new handle, event, ring goes to the new handle before any command. Then its process is gone from the chain, next event: a second watcher is rung, the first is not. Wait on the second watcher's send, no new sleep. `poke`: new rows get an own `incarnationId`.
    - `pernix-cli/tests/watch.rs`: `set_terms` sets `incarnationId` from tab and handle, so a second handle is a new terminal process. `handle_churn_keeps_key_and_reuse_by_other_pane_is_new_key` stays green that way. Delete `acks_after_handle_churn_on_the_same_pane_are_accepted`: its case is now in `actors.rs` tests 1 and 4 (R5.5).
    - `pernix-cli/tests/claims.rs`, existing unknown-handle block (K4): stderr of a read (`item list`), the write and `watch --drain` each contain `Orca no longer lists this terminal` and `Never change the claim variables`; `watch --drain` exits 13. No new test.
  - Gate: Rust gates 1-3, then `cargo test --workspace --all-features --no-fail-fast`.
  - Acceptance: test of task 1 green without `#[ignore]`. A test outside Files that breaks because two of its handles share one `incarnationId` -> ask.

- [x] 6 CLI: item start and role start from the current terminal, own-terminal guard, hint line
  - Deps: 5
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-api/src/start.rs, crates/pernix-cli/src/start.rs, crates/pernix-cli/src/worker.rs, crates/pernix-cli/src/orca_worker.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/tests/common/mod.rs, crates/pernix-cli/tests/item_start.rs, crates/pernix-cli/tests/role_start.rs, crates/pernix-cli/tests/worker_dispose.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: `pernix item start`, `pernix role start` and `pernix worker` work for a changed agent (R1.1, R1.6, R1.7, R5.10, K5). Read design C5 and "Handles: every place".
  - Steps:
    1. `wire.rs` `StartPlan`: `#[serde(default, skip_serializing_if = "Option::is_none")] pub from: Option<Handle>`, doc: caller's current Orca handle. `wire_roundtrip.rs`: `Some` in one literal, `None` in the other. `SCHEMA` and `PROTOCOL` stay. No ts type.
    2. `api/start.rs`: `placement` finds caller by `p.terms.at(caller)`. `plan` gets `from` = handle of `p.terms.at(caller)` parsed, set in `StartPlan`.
    3. `cli/start.rs`: `from` = `plan.from`, else environment handle.
    4. `orca_worker.rs` `Live`: `pub panes: Vec<(Box<str>, Box<str>)>`, pane key and handle, filled in `parse_live` for live rows: `tabId:leafId`, and `recordedPaneKey` when present.
    5. `worker.rs` `Ctx`: `pane: Option<String>` from `env.orca_pane_key` (empty = none). `fn mine(&self, h: &str) -> bool`: `h` is `me`, or `live.panes` has (`pane`, `h`). Use it in `close`, `sweep` and `bound_run` (rows whose handle is `mine`, same latest-unsettled-else-last rule). `dispose` code stays (RR7). No daemon call.
    6. `out.rs`: `VerifyReason::NoRow` joins the reasons that print the `human:` line. Add one case to `error_lines`.
    7. Steps 8 and 9 are written against PR #195 at 077e5b9c. First compare merged code of `role_start`, `own_worktree`, `RoleStartPlan`, `run_role` with them. Difference that touches a step -> ask.
    8. `wire.rs` `RoleStartPlan`: optional `from`, same attributes and doc as in step 1. `api/start.rs` `own_worktree`: find row with `p.terms.at(handle)`, return that row's handle too. `role_start` sets `from` with it, parsed as in step 2.
    9. `cli/start.rs` `run_role`: `RoleStart.from` = `plan.from`, else `d.caller()`.
  - Lookups by handle in PR #195, all of them:
    - `own_worktree` (`api/start.rs`): changed, step 8.
    - `run_role` `from` (`cli/start.rs`): changed, step 9.
    - `sweep` own-terminal skip (`cli/worker.rs`): changed, step 5 (`mine`).
    - Claim headers of `role-start` request and of `record_once`: unchanged, environment handle stays the claim, daemon verifies it (task 5).
    - `role_start_check`, `check_role_start`: unchanged, compare verified actor (old handle) with the assignee (old handle).
    - `role-starts/<handle>` (`record_role`, `role_record`, its check in `sweep`): unchanged, key is the started role's terminal, never the caller's.
    - `worktree_of` (`api/start.rs`): unchanged, handle of the new worker from its receipt.
  - Tests:
    - `common/mod.rs`: let `start_world_with` take its process table from a new inner function with a `procs` argument, existing callers unchanged.
    - `item_start.rs` `changed_foreman_starts_from_its_current_terminal` (unix only): `Chain` + `child_prep`. Human steps with chain `[pernix]`, foreman steps with `claude` hop holding `handle(FM)`. Clock +2_000, one foreman command, row and run coordinator get a new handle, clock +3_000, `item start`: one `worker-start`, argv has `--from <new handle>` and `--worktree new-child --base-branch main`.
    - `role_start.rs`, extend `coordinator_starts_a_role_in_its_own_worktree`, no new test or file. On unix the world gets a `Chain`, first `[pernix]`; elsewhere `outside_peer()` as today. Closure `rules` takes the `--from` handle as argument, existing calls pass `handle(WORKER)`. New last block, `#[cfg(unix)]`: chain with `claude` hop holding `handle(WORKER)`, clock +2_000, one coordinator `item list`; row of `WORKER` gets a new handle, all else same; `rules` with the new handle; `role start <id> qa --json` with unchanged coordinator environment: exit 0, same four Orca steps as in the last existing case. Fake `orca` matches whole argv, so `--from <new handle>` and `--worktree id:<wt>` are proven.
    - In both tests, after the row changed: clock +3_000, then one `item list` with `claim_env("99")`, refused. Its miss forces a read, so the new row is current for the start. No sleep.
    - `worker_dispose.rs`, in `refuses_own_and_live`: environment handle `T9`, `ORCA_PANE_KEY` = pane of T1's row (fixture variant with `tabId` and `leafId`): exit 3, nothing closed.
  - Gate: Rust gates 1-3, then `cargo test --workspace --all-features --no-fail-fast`.
  - Acceptance: start argv of every existing test unchanged.

- [x] 7 Manuals, shared skill and architecture docs
  - Files: src/pernix/skills/pernix/SKILL.src.md, src/pernix/skills/pernix-coordinator/resume.md, src/pernix/agents/pernix-foreman.src.md, pernix/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, pernix/skills/pernix-coordinator/resume.md, pernix/opencode/skills/pernix-coordinator/resume.md, pernix/agy/skills/pernix-coordinator/resume.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md, tests/unit/pernix-manuals.test.mjs, tests/unit/pernix-skill.test.mjs, docs/architecture/watch-doorbell.md, docs/architecture/assignee-start.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: an agent with a replaced handle can follow its manual as written (R8.1-R8.7). Read design "Manual changes" in full.
  - Steps:
    1. Copy the text blocks of design "Manual changes" verbatim to the places it names: shared skill `## Claim` and exit table row 13; coordinator `resume.md` `## Compaction` and `## Restart`; foreman Mail wake, Resume compaction, restart steps 3, 4, 5. `...` in the missing-worker block = today's rest of that sentence, kept.
    2. In `resume.md` the lookup text stands after the first code block of `## Restart` (`orca status`, `run-list`). `## Compaction` says: `<my handle>`: lookup in `## Restart`.
    3. Foreman step 4 keeps the existing nudge command for a listed handle and ends `-> halt rule; after a reboot -> Reboot.` as in the design block.
    4. `src/pernix/skills/pernix-coordinator/SKILL.src.md` stays unchanged.
    5. Run `node scripts/build.mjs`. Never edit `pernix/` by hand.
    6. `pernix-manuals.test.mjs`: foreman cap 28195 -> 29200, one comment line (foreman ruling 2026-12-18, it_ed724e9415). New sha256 of shared `SKILL.src.md` in `M1_SHA`. Pins of `orca orchestration check --full --json` in Resume, Compaction and Restart become `orca orchestration check --terminal <my handle> --full --json`; Mail wake pins stay. In `resume restart` add for F and R: `ORCA_PANE_KEY`, `assigneePaneKey`, `processIncarnation`, no-retry text, and for F `NEW terminal`.
    7. `pernix-skill.test.mjs` `claim section`: pins of the new first bullet and `needs a new terminal`.
    8. `watch-doorbell.md` step 2 Mailbox: a key's handle without a row is looked up through the agent's recorded terminal process (`TermIndex::at`), only while that process lives; run and `term_<h>` use the current handle. `assignee-start.md` step 3: `--from` = caller's current Orca handle, sent by the daemon in the plan.
  - Gate: Node gates only.
  - Acceptance: `build.mjs --check` clean, every emitted foreman file <= 29200 B (estimate for agy: about 29190 B, so add no word beyond the design texts), `resume.md` <= 24000 B. Over a cap -> ask with numbers, never trim. `src/pernix/VERSION` unchanged.

- [x] 8 Full gates and PR facts
  - Deps: 6, 7
  - Files: docs/specs/2026-12-18-orca-restart-identity/pr-facts.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: whole branch proven once, defect shown by hand on unfixed code and same steps passing on branch head, facts for the PR body complete (R9.2, R9.4).
  - Steps:
    1. Rust gates 1-3, `cargo build --locked -p pernix-store --features fake --bin fake-upload-pack`, `cargo test --workspace --all-features --no-fail-fast`, `cargo test -p pernix-model -p pernix-orca --locked`. Node gates.
    2. Run the step of task 1 again: `cargo test -p pernix-daemon --test actors changed_agent_goes_on -- --nocapture`. Keep its first read and write reply for step 4.
    3. By hand, with the kit of `docs/specs/2026-12-18-orca-restart-identity/test-cases.md`, before any edit of `pr-facts.md` (checkout must be clean):
       - Run Preconditions 1 to 5, then TC1 (unfixed code, `$OLD`), then TC2 (branch head, `$NEW`), exactly as written there. No other case. Never H1 to H5. Never edit `test-cases.md`.
       - Use `bash`. Your tool may drop variables and functions between calls: then repeat blocks 2 and 5 of Preconditions and the `b()` definition in each call, with the literal scratch path as `K`.
       - Each command under a hard timeout. Shell functions: put the block in a script in the scratch dir and run `caffeinate -i -s timeout 1800 bash <script>`. Timeout hit = case failed.
       - Keep full output of both cases. Compare every line of `Expected` of TC1 and TC2.
       - Result differs from `Expected` -> fix nothing, no change to kit or code. Report case, expected and actual in worker_done.
       - Clean up as the Cleanup line of that file says: `rm -rf` on literal printed path, in its own command, after outputs are in `pr-facts.md`. Broken case: stop only pids in `$Q/pernixd.pid` and `$Q/rt.pid`.
    4. Complete `pr-facts.md`:
       - `Defect`: keep test output of task 1, add TC1: commands, sha of `$BASE`, full output. Scratch paths replaced by `<scratch>`.
       - `Cause`: check file:line against 38fd16da (`git show 38fd16da:<file>`).
       - `Fix`: at most 8 lines: old handle stays identity, local `identities.json`, proof = agent process + start time + `incarnationId`, current row lookups, refusal text, manuals. Local file only: no shared data change, older pernixd ignores it.
       - `After the fix`: test output of step 2, then TC2: commands, sha of branch head it ran on, full output. Scratch paths replaced by `<scratch>`. `Red test`: name, red at task 1 commit, green now.
       - `Unverified`: H1-H5 of R9.3, one line each, human only. `opencode` and `agy` process lookup on a real agent. Linux process reads (CI tests own process only). Real-Orca use of `assigneePaneKey` after a release.
       - `Release notes`: "On Windows Pernix cannot prove that an agent is the same after Orca gave its terminal a new handle, so it refuses every such agent. Start a new session in a new terminal."
       - `Gates`: each command with its result.
    5. A gate fails -> no fix here. Report command, output and the task it belongs to.
  - Acceptance: every gate green. TC1 output under `Defect` and TC2 output under `After the fix`, each next to the test output, both as `Expected` in test-cases.md or the difference reported. `test-cases.md` unchanged, scratch dir deleted. No `pending` left, no user name, home path or token-shaped text in the file. `git log` of the branch has no co-author line.

## Trace

| Requirement | Tasks |
| --- | --- |
| R1.1-R1.5, R1.8, R1.9 | 2, 3, 5 |
| R1.1 for `pernix role start`, R1.6, R1.7 | 6 |
| R2.1-R2.7 | 2, 4, 5 |
| R3.1-R3.6 | 2, 5 |
| R4.1-R4.7 | 4, 5 |
| R5.1-R5.6 | 2, 3, 5 |
| R5.7-R5.10 | 5, 6 (hint line) |
| R6.1-R6.4 | 2, 5 |
| R7.1-R7.5 | 2 (local file, load), 3 (process data), 4 (purge), 6 (`StartPlan.from`) |
| R8.1-R8.7 | 7 |
| R9.1 | 2, 3, 4, 5, 6 |
| R9.2 | 1, then 5 and 8 |
| R9.3 | test-cases.md (its own author) |
| R9.4 | 8, All tasks |

## Changelog

- 2026-12-18: first draft. Clarifications K1-K4 confirmed by the coordinator.
- 2026-12-18: coordinator review. Clarifications, rules and gates moved into `## All tasks`, so every brief carries them. Agent of every task set to claude-haiku-5-5, high.
- 2026-12-18: task 8 also runs TC1 on unfixed code and TC2 on the branch head by hand, outputs go into `pr-facts.md`.
- 2026-12-18: foreman review. Task 6 covers `pernix role start` of PR #195 (K5), coordinator merges `main` with #195 before task 5. Both start tests of task 6 force a read after the row change.
