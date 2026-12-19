---
status: approved
createdAt: 2026-12-18T19:25:00Z
updatedAt: 2026-12-19T01:32:42Z
approvedAt: 2026-12-19T01:32:42Z
---

# Design: Agents keep working after an Orca restart

**Spec ID:** 2026-12-18-orca-restart-identity
**Requirements:** [requirements.md](./requirements.md)

## Overview

Agent's environment keeps first handle for life of agent. So first handle stays its Pernix identity (P4). Records, roles, independence, own-event filter compare it as today: no rule changes, no shared data changes.

New: pernixd records, per terminal process, which agent processes used that handle. Local file `<data>/identities.json`. After handle change, claim with old handle passes only if caller's agent process is a recorded one and pane's current row has recorded `incarnationId`. Else refused, with cause and next step.

Where Pernix needs Orca's current row (doorbell, Run, placement, liveness, focus), it asks `TermIndex::at(handle)`: exact row, else current row of that agent's terminal.

Names: **H1** = handle in agent's environment. **H2**, **H3** = later handles. **I** = `incarnationId`.

```mermaid
flowchart TD
  C[claim: handle, pane, worktree] --> V{verify_claim, as today}
  V -- "other refusal" --> R0[refuse, as today]
  V -- "row has claimed handle" --> E{record for row's I}
  E -- "none" --> N{agent process env: same pane, other handle?}
  N -- no --> S[new record, accept]
  N -- yes --> RM[refuse: new handle]
  E -- "same handle, never changed" --> A[new process: only after a read that starts after the request, else refuse. Add, accept]
  E -- "other handle, or changed before" --> P1{process recorded?}
  P1 -- yes --> OK[accept as H1]
  P1 -- no --> RM
  V -- "no-row" --> L{row for pane?}
  L -- none --> RG[refuse: terminal gone]
  L -- "one, with another handle" --> P2{record for its I, claimed handle in it, process recorded?}
  P2 -- yes --> W[store new handle, check row as today, accept as H1]
  P2 -- no --> RM
  L -- several --> RM
```

## Comparison of ways

| Way | Taken | Reason |
| --- | --- | --- |
| P1 pane row on `no-row` | No | Pane key is not proof. New handle loses roles, unblocks self-review (F4) |
| P2 incarnation must match | Part | Stops new terminal process in pane. Not enough alone: two agents in one shell share I |
| P3 link both handles in records | No | Same proof needed. Touches model, rules, store, shared lines (F13), two releases. Wrong link is permanent and shared |
| **P4 old handle stays identity** | **Yes** | Old handle is what agent sends anyway. Records and rules untouched. Cost: lookups of current row, all in one function |
| P5 CLI sends new handle | No | Proof moves to client. Records would get new handle |
| P6 confirm by foreman or human | No | Breaks R1.3. No help for foreman |
| **P7 refusal with cause** | **Yes** | For every case without proof (R5.7-R5.9) |
| **P8 `item start` passes current handle** | **Yes** | Needed for R1.6. Daemon gives it in start plan |
| **M1 handle lookup in manuals** | **Yes** | `orca orchestration check` needs it (F15). Pernix does not |
| **M2 new session as fallback** | **Yes** | R8.5 |
| M3 warning hook | No | Session hook does not run on Orca restart. Refusal text and manuals cover it |
| M4 hook replaces handle variable | No | Agent changes own identity, forbidden |
| M5 advice before Orca update | No | Rests on human and on a guess (report Q2) |
| U1-U4 | Out | Orca 1.4.314 as is. Human's separate decision (NG1) |

Chosen: **P4 + P7 + P8 + M1 + M2**, with P2's incarnation plus agent process as proof.

## Code reuse

- `verify_claim` (`crates/pernix-engine/src/verify.rs:114`): unchanged. Called a second time with pane's current handle, as `AckWho` does today.
- `AckWho` fallback (`crates/pernix-api/src/routes.rs:541-560`): removed, replaced by common path (R5.5).
- `peer::Rules::agent_image`, uid rules, `MAX_HOPS` (`crates/pernix-api/src/peer/mod.rs`): reused for agent process lookup.
- `read_newer`, `read_since` (`crates/pernix-api/src/routes.rs:622`, `:644`): reused before a process is recorded.
- `write_atomic` (`crates/pernix-engine/src/roots.rs:71`): tmp, fsync, rename.
- Damaged-file handling of `Reads::load` (`crates/pernix-engine/src/reads.rs:34`): same pattern.
- `Opts::procs` seam and `Chain` (`crates/pernix-daemon/tests/support/mod.rs`): scripted processes.

## The proof

Caller is same agent when **all** hold:

| # | Value | Source | Recorded |
| --- | --- | --- | --- |
| 1 | Agent process id `pid` | Walk from socket peer pid | While a claim verifies |
| 2 | Start time of `pid` | `ProcInfo::start`, new | Same moment |
| 3 | H1 in that process's exec-time environment | `ProcInfo::exec_env`, exists | Compared, not stored |
| 4 | `incarnationId` of terminal row | Orca `terminal.list`, new field of `Terminal` | Same moment |
| 5 | Pane key, worktree id | Claim against current row, rules of `verify_claim` | Not stored |

1-3 tell agents apart. 4 ties agent to terminal, so a surviving detached agent is not matched to a new terminal in its old pane. 5 alone is never proof.

**Agent process.** New `peer::agent_process(pid, me, procs, hint) -> Option<AgentProc { pid, start, handle, pane }>`:

1. Walk up from peer, uid rules and cap of `classify`.
2. Take nearest process with an agent image (S3) and a readable environment. Its handle is `handle`.
3. Go on up. Result is **outermost** agent image with same `handle`. So `claude` that starts `opencode` is one agent (Definitions).
4. Agent image with another handle above is skipped: it sits in another terminal.
5. Read error, cap, hidden environment of nearest agent image, or no agent image -> `None` -> no proof.

Nearest agent process decides handle, not the peer: `ORCA_TERMINAL_HANDLE=H2 pernix ...` still finds agent with H1.

Checked on this Mac (macOS 27.3, scratch C program, since deleted) from a `claude` in Orca:

```text
peer -> zsh (env hidden) -> claude (handle readable) -> zsh (hidden) -> login (root) -> orca-terminal-host -> Orca Agents -> launchd
```

Start time was equal on two reads. `kinfo_proc` start time is at offset 0 and equals `proc_pidinfo`. `opencode` and `agy` were not checked: H2 covers the agent the human runs.

### Operating systems

| OS | Start time | Result |
| --- | --- | --- |
| macOS | `kp_proc.p_starttime` (offset 0 of buffer `kinfo` already reads), microseconds | Proof works |
| Linux | `/proc/<pid>/stat` field 22 (`stat_field(pid, 19)`), clock ticks since boot | Proof works when `/proc/<pid>/environ` is readable (same user, dumpable). Else refuse |
| **Windows** | Not read: `ProcInfo::start` default returns `Unsupported` | **Always refuses a changed agent.** Pernix reads no environment there (NG3 of agent-terminal-identity), and parent links break when a parent exits. Agent with kept handle works as today |

### Reused process id

Match needs `pid` **and** start time. Same pid, other start time -> another process. Linux ticks restart at boot: after a reboot terminal process is dead, so I differs too. No boot id needed.

### Two agents in one shell

- Agent A ends, handle changes, B starts in same shell: B has H1 in environment, its process is not recorded -> refused.
- A ends, B starts and runs its first Pernix command only after the change: same, refused (R1.9, R5.2).
- A and B both ran Pernix commands **before** the change: both go on as H1 (R3.6, R5.2, NG6). Two conditions:
  - B is recognised by **its own recorded process** (`pid`, start time), never by pane, worktree or shell. Met: `verify` looks for caller's process in `procs`. A's entry does not help B.
  - Self-review and self-QA stay blocked for A and B together, as one agent, before and after. Met: every act of both is stored under H1, every later claim of both yields H1, also when H2 is sent. Independence checks compare H1 with H1.
- Pernix cannot read processes: nothing recorded -> refused, whichever sent it.

## Components and interfaces

### C1. Reader: `Terminal.incarnation`

- `crates/pernix-orca/src/schema.rs` `TERMINAL`: `opt("incarnationId", Ty::Str(ID), 11)`. `snapshot.rs` `Terminal.incarnation: Option<Box<str>>`.
- Missing, or same value in several rows -> treated as missing: nothing recorded, nothing recovered, today's behaviour.
- Field exists in recorded fixture `tests/fixtures/orca/1.4.259/terminal.list.json`.

### C2. `crates/pernix-engine/src/identity.rs`, new

```rust
pub struct Proc { pid: u32, start: u64 }
pub struct Caller { proc: Proc, handle: Handle, pane: Option<Box<str>> }
struct Rec { incarnation: Box<str>, handle: Handle, at: Millis, later: Vec<(Handle, Millis)>, procs: Vec<Proc> }
pub struct Identities { /* Mutex<Vec<Rec>>, data dir, start_of: fn(pid) -> io::Result<u64>, save lock */ }

fn load(data, now, start_of) -> Identities
fn verify(&self, claim, caller: Option<&Caller>, p: &Published, mono, now) -> Result<AgentActor, NotVerified>
fn row<'t>(&self, h: &str, t: &'t TermIndex) -> Option<&'t Terminal>   // current row of H1, live process only
fn first(&self, h: Handle, t: &TermIndex) -> Handle                    // H2 -> H1, live process only
fn handles(&self, h: &str, t: &TermIndex) -> Vec<Handle>               // H1 and every later one
```

`verify` follows the diagram. Details:

1. **Row found, no record for I.** Agent process has claim's pane but another handle -> refuse: handle was replaced and overridden (R1.9, R3.4). Else new record with `handle` = claimed handle.
2. **Row found, record has same handle, `later` empty.** As today. New process whose own handle equals claimed one: see When recorded.
3. **Row found, record has another handle, or `later` not empty.** Process must be recorded. Actor gets record's `handle`. Covers H2 sent by agent itself and H1 -> H2 -> H1.
4. **`no-row`.** Pane's one current row gives I. Claimed handle must be in record (`handle` or `later`), process must be recorded. Then `verify_claim` runs with that row's handle. Its result stands, for example `tab-not-open`. Actor gets record's `handle`.
5. All other refusals (`orca-unavailable`, `stale`, `agent-state-unknown`, ...) return first, unchanged (R1.8).

`row` and `first` need a recorded process that is alive now (`start_of(pid)` = its start time). So a dead agent's doorbell does not reach next agent.

**When recorded.** Agent process not in record, own handle = claimed handle -> `read_newer`: one forced terminals read that **starts after the request**, then `verify` again on it, then record.

- Read shows H1 gone -> case 4 -> refused. So a later agent is never recorded from an old row.
- No such read within `CLAIM_WAIT` (2.5 s): record for I exists -> refuse, `orca-unavailable` when Orca is not up, else `agent-state-unknown`. Pernix cannot tell caller from earlier agent (R5.2). Retry works once Orca answers. No record for I -> answered as today, nothing recorded.
- No readable agent process: record for I is made without a process and without a read. It proves nobody.
- Cost: one read per agent process, at its first command. Waits up to 2 s when another forced read just ran (`READ_NOW_MIN_MS`). Known process -> no read, no write, no wait.
- `AckWho` never waits and never records. Its stream id is known only to the process that opened the stream, and opening did the steps above.

**Saves.** Two locks: records (short, never held over disk work) and save (held over whole save). A save, on blocking pool:

1. Take save lock.
2. Copy records under records lock, release it.
3. `write_atomic`, release save lock.

Copy is taken **inside** save lock, so a later writer always has a same or newer copy, and one tmp name has one writer. Request goes on after its own save, whose copy holds its change. Lock order is save, then records, never the reverse. A second pernixd on same data dir cannot run (single-instance lock, `crates/pernix-daemon/tests/instance.rs`). Save fails -> one log line, record stays in memory, next save writes it.

**Cleanup**, whenever a process is added, for all records:

- Process leaves `procs` when `start_of` says no such process, or another start time. Any other read error keeps it. So `procs` holds live agents of that shell, normally one.
- Removing is safe: match needs exact pair `pid` + start time. A later agent or a reused pid has another pair, so it is unknown, not matched.
- Record itself stays, with `handle` and `later`, also with empty `procs`: terminal still counts as used, and as changed.
- Record leaves when `procs` is empty, I is not listed, and `at` is older than one day.

**Log** on each new handle: `pernixd: terminal <H1> now has handle <H2>` (R2.7, with `at` in file).

### C3. `TermIndex` (`crates/pernix-engine/src/verify.rs`)

- New field `ids: Arc<Identities>`, default empty. `Published::of` copies it from `prev`. Startup sets it on first `Published`. So signatures of `mailbox`, `key_ref`, `auto`, `placement` stay.
- `row(h)`: exact, unchanged. `verify_claim` and `close_moved` need exact.
- `at(h)`: `row(h)`, else `ids.row(h, self)`.
- `roots` becomes two sorted sets: coordinator handles, and handles of unsettled dispatches. `is_foreman(h)`: any of `ids.handles(h)` is a coordinator **and** none is in an unsettled dispatch. One handle -> today's result.

### C4. Routes (`crates/pernix-api/src/routes.rs`)

- `verified` and `AckWho` both call `Identities::verify` with `peer::agent_process`. `AckWho` still does not wait for a read.
- `seat`: `Pane::Unresolved` **with** a claim -> `Seat::Agent { handle: None }`, so refusal comes from `verify` with new text. Without claim as today. Never `Human`.
- `late_foreman`: unchanged, uses `is_foreman`.
- `NotVerified` (engine, not wire) gets `moved: bool`. Wire reason stays `no-row`, no new enum value.

### C5. CLI

- `StartPlan.from: Option<Handle>`, serde default, skipped when none. Daemon sets it from `at(caller)`. `start.rs:319` uses it, else environment handle.
- `pernix role start`: `RoleStartPlan.from`, same. `own_worktree` uses `at`, `run_role` uses `plan.from`.
- `worker.rs`: own handles = environment handle **and** handle of row whose `tabId:leafId` or `recordedPaneKey` equals `ORCA_PANE_KEY`, from `terminal list` it already reads. Used by `bound_run` and by own-terminal guard. Still no daemon call. No identity proof needed: guard only refuses more.

## Handles: every place

Claims always yield H1, so places that compare **recorded** handles need no change.

| Place | Today | After |
| --- | --- | --- |
| `pernix-rules/src/roles.rs:35` AS, RV, QA | Recorded handle = caller | Unchanged, both H1 |
| `pernix-rules/src/review.rs:50-58` pushed head | Same | Unchanged |
| `pernix-rules/src/review.rs:137-164` implementer, case author | Same | Unchanged |
| `pernix-rules/src/assignment.rs:47`, `qa.rs:69` case author rights | Whole stored actor | Unchanged: handle, agent, model same. `foreman` bit kept by C3 |
| `pernix-engine/src/core.rs:1323` `assignee_identity`, `:1105`, `:1155`, `:1236` start leases, `dag.rs:430`, `:456`, API `dag.rs:47`, `start.rs:100` | Handle equality | Unchanged |
| `events.rs:121`, `core.rs:4176`, `watch.rs` `for_key`, `Key::owned` own events | Handle of event in key's `joined` | Unchanged, H1 stays joined |
| `watch.rs:625` `find`, `resolve` | Pane, pty, handle | Unchanged. Row comes from `at` |
| `api/watch.rs:100` `key_ref`, `watch.rs:1438` `auto` | `row` | `at` |
| `watch.rs:491` `mailbox_with` | `row`, then handle in runs, workers | `at`, see below |
| `watch.rs:1106` predecessor gone | `row` or pane | Unchanged, pane covers it |
| `watch.rs:1725` `close_moved` | `row` | Unchanged, must be exact |
| `liveness.rs:136` `resolve` last step | `row` | `at`, so no false `gone` after pernixd restart |
| `status.rs:150` open assignments with terminal | `row` | `at` |
| `api/start.rs:197` `placement`, `own_worktree` (`pernix role start`) | Search by handle | `at` |
| `verify.rs:86` `is_foreman` | One handle | All handles of agent (C3) |
| `routes.rs:1783` `focus_terminal` | Handle to Orca | `at(handle)`, so terminal link of changed agent works |
| `core.rs` `apply`: `Start`, `Restart`, `RecordDispatch` | Handle from receipt or `--handle` stored as given | `first(handle)`: foreman linking with H2 stores H1 |
| CLI `start.rs:319`, `run_role` (`pernix role start`), `worker.rs:163`, `:303` | Environment handle | C5 |

**Foreman.** Run bound to H1 (not yet re-bound) or H2: role. Run bound to another agent's handle: no role (R2.3). Worker whose dispatch row still has H1 and whose Run has H2 gets no foreman role by the change (R2.5).

**Records.** H2 never enters an item when agent is known. Board and item page show one agent (R2.6).

## Doorbell before first command

Orca change -> `Watch::orca` re-evaluates open cycles, as today. New event -> cycle, 2 s settle, as today. `mailbox_with`:

1. Cut-list guard: unchanged.
2. Latest joined handle with a row: `at(h)` instead of `row(h)`. For changed agent this checks live process at time of ring.
3. `cur` = that row's handle. Run with coordinator `cur` -> `run:<id>`.
4. Run with coordinator H1 only -> `term:<cur>`. `run:` would go to a handle no terminal has.
5. Worker rows: those of any handle of agent. All settled -> no ring, as today.
6. Else `term:<cur>`.

Later agent in same pane with own handle joins same watcher by pane key (R4.7). Its handle joined last, so it is rung. Earlier agent dead, no later agent yet -> no row -> no ring (R4.6).

Doorbell text stays. `pernix watch --drain` works with old handle in environment.

## pernixd restart, damage, several changes

| Case | Result |
| --- | --- |
| pernixd restarts between change and next command | Record loaded, claim accepted |
| pernixd down while Orca restarts | Same: proof uses I and process, not having seen H2 |
| Stop while saving | Rename: old or new file whole. Old file -> that process is unknown: refused after a change, recorded again if handle is kept |
| File missing | Empty. Kept handles recorded at next command. Changed agents refused (R5.7) |
| File damaged | Moved to `identities.json.bad-<ms>`, one log line, then as missing |
| H1 -> H2 -> H3 | I is same, each handle added to `later`. Missed H2 does not matter |
| H1 -> H2 -> H1 | Process must be recorded, also though H1 has a row again |
| Orca down, list stale or cut | As today. No change is decided |

## Data and wire changes

| Data | Shared or local | Older pernixd |
| --- | --- | --- |
| `<data>/identities.json`: `{"v":1,"terminals":[{"incarnation","handle","at","later":[[handle,ms]],"procs":[[pid,start]]}]}` | **Local**, never in `pernix` branch | Ignores it. After a downgrade: today's behaviour |
| `StartPlan.from` | Wire, CLI to local daemon, optional | Absent -> CLI uses environment handle |
| `RoleStartPlan.from` (`pernix role start`, PR #195) | Wire, CLI to local daemon, optional | Absent -> CLI uses environment handle |
| `Terminal.incarnation` | Memory | None |

- **No change to items, history, project files or `watch.jsonl`. No two-release rollout.** `SCHEMA` and `PROTOCOL` stay.
- Process ids and I never leave the machine (R7.5).
- `--purge`: `identities.json` and `identities.json.*` join `KNOWN` in `crates/pernix-svc/src/purge.rs`. Older `pernix` leaves file in place.

## Error handling

Exit 13 and wire reason stay. First stderr line is `not-verified: <text>`. `pernix watch` state line on stdout cuts at 200 characters, stderr has whole text.

Pane has a row with another handle, no proof (R5.7):

```text
actor not verified: Orca gave this terminal a new handle, probably at an Orca restart. Pernix cannot prove that you are the agent that used the old one. Worker or coordinator: tell whoever started you (orca orchestration send), then stop. Foreman: tell the human. A new session needs a NEW terminal: this one keeps the old handle. Never change the claim variables and never retry as another identity.
```

No row has handle or pane (R5.8):

```text
actor not verified: Orca no longer lists this terminal, neither its handle nor its pane. Worker or coordinator: tell whoever started you (orca orchestration send), then stop. Foreman: tell the human. A new session needs a NEW terminal: this one keeps the old handle. Never change the claim variables and never retry as another identity.
```

New terminal matters: shell keeps H1 in its environment, so every new agent in it is refused too (R5.2).

`human:` hint line of `crates/pernix-cli/src/out.rs` is printed for `no-row` too, since a human's plain terminal can get this refusal (NG4).

## Manual changes

Sources under `src/pernix`, then `scripts/build.mjs` for all copies.

### Shared `pernix` skill, `## Claim`

Replace exit 13 bullet:

```text
- An Orca restart can give your terminal a new handle while your environment keeps the old one. Pernix still knows you: go on and change nothing.
- Exit 13 (not verified) means stop and report. Never retry as another identity. Worker or coordinator: tell whoever started you with `orca orchestration send`. Foreman: tell the human. A new session needs a new terminal, the old one keeps the old handle.
```

Exit table row 13: `claim not verified: stop and report, see Claim`.

### Coordinator, `resume.md`

`## Restart`, after `orca status`:

```text
Find your own handle, an Orca restart can replace it: in `orca terminal list --limit 500 --json` take the row whose `tabId:leafId` equals `ORCA_PANE_KEY` exactly. Its `handle` is `<my handle>`. No row or several -> stop and report to the foreman, never guess. For the rest of this session every `orca orchestration check` takes `--terminal <my handle>`, also on later mail wakes. Never change the claim variables: `pernix` works with the old ones.
```

- Both `check` lines, in `## Compaction` and `## Restart`, become `orca orchestration check --terminal <my handle> --full --json`. `## Compaction` points to the lookup above.
- After `pernix watch --drain`:

```text
`pernix` exits 13 and says that Orca gave this terminal a new handle -> no retry, no change to the claim variables. Tell the foreman with `orca orchestration send`, then end the turn.
```

- Missing worker handle. Today's rule disposes a worker that is alive under a new handle. Orca has the exact key, so new start of that rule:

```text
A `dispatched` worker whose handle is missing from `orca terminal list --json`: read `.result.dispatch` of `orca orchestration worker-show --dispatch <d> --json --full`. The row whose `tabId:leafId` equals `assigneePaneKey` and whose `incarnationId` ends `processIncarnation` is its terminal: nudge that row's handle with `--text "continue dispatch <d>, ignore this if it is not yours"`. No such row -> worker failure: ...
```

- Dispose after a restart:

```text
After an Orca restart, do that lookup before each `pernix worker dispose <d>`. Dispose prints `<old handle>  gone` although the row is there -> the terminal is still open: report its handle to the foreman. Never close it: the pane can hold another agent.
```

Checked read-only on 1.4.314, `ctx_207525a95999` and `ctx_e859e26afe33`:

- `assigneePaneKey` is there **only with `--full`**. Without it `.result.dispatch` is missing.
- It equals `tabId:leafId` of exactly one row. Also there on a completed dispatch. After a release: not checked, so lookup comes before dispose.
- `processIncarnation` is `<ptyId>:<incarnationId>` of that row. Same pane with a new terminal process does not match: worker is dead, today's rule.

Nudge when worker ended and a later agent runs in **same shell**: both keys match, Orca cannot tell them apart. Text goes to that agent, which has no such dispatch and is told to ignore it. Nothing is recorded for the worker. At an empty shell prompt the line is only a failed command. Worker sends no mail and stays `dispatched` -> today's rule for an unresponsive worker. Nudge gives no identity: Pernix still refuses that agent.

`SKILL.src.md` is unchanged: emitted file is at its 25000 B cap, and it already sends a failed `check` to `## Restart`.

### Foreman, `pernix-foreman.src.md`

- Mail wake: `` `check` fails -> [Resume](#resume), restart. After a restart `check` takes `--terminal <my handle>`. ``
- Resume, restart step 3:

```text
3. Your handle can be new: `<my handle>` = `handle` of the `orca terminal list --limit 500 --json` row whose `tabId:leafId` equals `ORCA_PANE_KEY` exactly. No row or several -> stop, tell the human. `orca orchestration run-use --id <run> --json`, then `orca orchestration check --terminal <my handle> --full --json` and handle it. Use `--terminal` for every later `check` of this session.
```

- Resume, compaction: same `check` form, "handle as in restart step 3".
- Restart step 4, handle missing:

```text
Handle missing from `orca terminal list --json` -> `.result.dispatch` of `orca orchestration worker-show --dispatch <d> --json --full`: row with `tabId:leafId` = `assigneePaneKey` and `incarnationId` at the end of `processIncarnation` -> nudge its handle, text "continue dispatch <d>, ignore this if it is not yours". None -> halt rule; after a reboot -> Reboot. Same lookup before a dispose: row there but dispose prints `gone` -> still open, tell the human its handle.
```

- Restart step 5, added:

```text
Exit 13 with "new handle" -> no retry, no change to the claim variables. Tell the human to start a new foreman session in this folder in a NEW terminal (this one keeps the old handle): it takes over the Run by First action step 2.
```

Size: emitted foreman file has 170 B left under its 28195 B test cap. Cap in `tests/unit/pernix-manuals.test.mjs:160` rises to 29200 for agents (foreman ruling 2026-12-18). Texts above bring it to about 29030 B. Pinned `check` strings there change too.

Architecture docs: `watch-doorbell.md` mailbox step, `assignee-start.md` `--from` line.

## Residual risks

- **RR1.** Agent whose Pernix child is detached from it (parent exited) has no agent process in its ancestry. Refused after a change.
- **RR2.** Agent image not in S3 or Orca's catalog: refused after a change. `claude`, `codex`, `opencode`, `agy` are always known.
- **RR3.** Later agent in same shell, old row still in Pernix's last read. Exact window left:
  - Readable agent process, record for I exists: **none**. Read after request, or refusal.
  - Readable agent process, no record for I (earlier agent ran no command on this pernixd): only while Orca does not answer. Accepted as today, not recorded. An agent whose every command fell in such a time is refused after a change.
  - Unreadable agent process (Windows, RR1, RR2): until next regular terminals read shows H2. Normally 2 to 10 s (`band_s`), longer when reader backs off. Closing it would force a read on every command of every such caller.
- **RR4.** Windows, or unreadable process: file lost **and** agent overrides its handle, against the manual -> accepted as a new agent, as today.
- **RR5.** Agent known only to an older pernixd, no command since the upgrade, then a change: refused.
- **RR6.** Same-user process that forges data: unchanged (NG2).
- **RR7.** `pernix worker dispose` of a worker with a replaced handle does not close its terminal. It prints `<dispatch>  <old handle>  gone  released=<state>` and exits 0 (`crates/pernix-cli/src/worker.rs`, `dispose`). Code stays. Manuals make the coordinator look up the pane first and report a terminal that is still open.

## Unit tests

- `identity.rs`: one table over `verify`: kept handle, H1 after change, H2 sent, H1 -> H2 -> H1, unknown process, reused pid, other incarnation, missing and repeated incarnation. One for save, load, damaged file, and cleanup: dead and reused pid leave `procs`, record stays.
- `peer/mod.rs`: one table over `agent_process`: nested agent, overridden peer, other handle above, hidden environment, read error. `own_process_reads` on macOS and Linux also reads `start`.
- `verify.rs`: `is_foreman` with several handles, one of them in an unsettled dispatch.

## Integration tests

Fake Orca gives same pane a new handle. `Chain` hops get a `start`. No real Orca, no new sleep. Tests move the fake clock 2 s before an agent's first command, as `actors.rs:723` does for `read_now`.

- `pernix-daemon/tests/actors.rs`: changed assignee reads and writes (**red before fix: `no-row`**), self-review refused with H1 and H2, second change, pernixd restart, two agents known before the change both go on and stay blocked from self-review, later agent in same shell refused with text, also when its first command meets the old row, acks same. Foreman after `run-use`.
- `pernix-daemon/tests/bell.rs`: ring to H2 before first command. Dead process: no ring.
- `pernix-cli/tests/item_start.rs`: `--from` is H2. `worker_dispose.rs`: own terminal under H2 refused.
- **Changed tests.** `pernix-cli/tests/watch.rs:610` and `:648` re-use one `incarnationId` and have no agent process. First gets a new one for its second handle. Second moves to `actors.rs`, since an ack by pane alone must now be refused (R5.5). Fake rows get an `incarnationId` per pane.
- `pernix-manuals.test.mjs`, `pernix-skill.test.mjs`: pins of new text.

H1-H5 stay with the human (R9.3).

## Trace

| Requirement | Design part |
| --- | --- |
| R1.1-R1.5 | The proof, C2, C4 |
| R1.6, R1.7 | C5, `placement`, RR7 |
| R1.8, R1.9 | C2 steps 5, 1 and 4 |
| R2.1, R2.4, R2.5 | Handles table, C3 |
| R2.2, R2.3 | C3, Foreman |
| R2.6, R2.7 | Records, C2 log and `at` |
| R3.1-R3.5 | Handles table, C2 steps 1 and 3, `first` |
| R3.6 | Two agents in one shell: both stored as H1, independence compares H1 |
| R4.1, R4.3-R4.5 | Handles table: `find`, `for_key`, `key_ref` |
| R4.2, R4.6, R4.7 | Doorbell |
| R5.1-R5.4 | The proof, Two agents in one shell |
| R5.5, R5.6 | C4. Refusal returns before handler, stores nothing |
| R5.7-R5.10 | Error handling |
| R6.1-R6.4 | pernixd restart table |
| R7.1-R7.5 | Data and wire changes |
| R8.1-R8.7 | Manual changes |
| R9.1, R9.2 | Unit and integration tests |
| R9.3, R9.4 | H1-H5 go to test-cases.md as human steps |

## Delivery steps for the tasks author

1. PR release notes say: on Windows Pernix cannot prove that an agent is the same after its handle changed, so it refuses every changed agent. Start a new session in a new terminal (foreman ruling 2026-12-18, no objection).

## Open questions

None.

## Changelog

- 2026-12-18: first draft.
- 2026-12-18: coordinator review and foreman rulings. Worker terminal found by `assigneePaneKey` and `processIncarnation`, not worktree. Refusals ask for a new terminal. Save order, `procs` cleanup, read after request before recording (RR3), dispose of a replaced handle (RR7). Two agents known before the change: conditions stated. Manual cap and Windows settled. Trace of new R3.6.
- 2026-12-19: `RoleStartPlan.from` of `pernix role start` (PR #195, tasks.md K5) added to C5, handles table and data table (R7.1).
