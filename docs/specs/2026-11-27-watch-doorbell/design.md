---
status: approved
createdAt: 2026-11-27T13:04:19Z
updatedAt: 2026-11-27T22:37:58Z
approvedAt: 2026-11-27T13:08:42Z
---

# Design: watch-doorbell

**Spec ID:** 2026-11-27-watch-doorbell
**Requirements:** [requirements.md](./requirements.md)

## Overview

Engine `Watch` tracks, per non-human key with no live stream, a doorbell cycle: events it owes (undelivered matches), when it rang, where, and the Orca answer. A new daemon lane (`crates/pernix-api/src/bell.rs`, own std thread `pernix-bell`, queue only) takes one due job at a time from `Core::bell_job` and calls `pernix_orca::bell::ring`, the single Orca write site, which spawns `orca orchestration send --from pernix …` through `pernix-orca`'s existing CLI spawner with cwd `/` and the reader's scrubbed child env. The answer folds back into `Watch` (`Core::fold_bell`). `pernix watch --drain` arms like a re-arm with `drain=1`; the daemon ends the replay with a `caught-up` state frame and stops sending; the CLI acks with `caughtUp: true` and exits 0, which ends the cycle. Attention notices become durable per key (`note` journal op) and replay like events. `--mail`, `--mail-types` and every daemon mail path go. `PROTOCOL` 2 -> 3. No new dependency.

## Gate rulings (requirements, foreman msg_ec97ecfea9d0, 2026-11-27, binding)

Recorded in requirements.md "Open questions" (record-only amendment, status approved kept).

- **Q1 = S1.** pernixd sends through `pernix-orca`, one fixed write site, pinned argv, spawned off the request path. Conditions C1-C5 below, each with its test ("S1 conditions").
- **Q2 = O1.** Attention notices durable per key, replayed on drain, ring (R1.8, DB6).
- **Q3 = A1.** `--agy` stays on the stream; `--drain --agy` = usage error, exit 2 (R5.8).
- **Q4 = O1.** `orca` child counted outside the daemon K18 budget; cost for 1/8/32 keys in "Cost" (R4.4).
- **Q5 = O1.** No refusal of agent streams (R6.5).
- **Q6.** No web grant. No hand-written `web/` file reads a changed type at `edb09c5` (checked: `WatchAck`, `WatchLine`, `WatchState`, `MailView`, `PROTOCOL` appear only under `web/src/api/`). Any later break: stop and ask.
- **Additions (a)-(d)** for design: "Additions" section, each with its test.

## Design gate amendments (foreman, 2026-11-27, record-only, no requirement changed)

- **DA1 Active-worker default inverted (replaces L11 as drafted).** Orca 1.4.278 `worker-list` shows a live worker as state `ready`, outcome `in_progress`, liveness `live`, never `dispatched`; the drafted rule left working agents silent. Now a worker is inactive only when settled (`SETTLED` below) or its terminal is gone; every other state with a present terminal row is active and gets the bare handle. An unknown string = active plus one daemon log line per distinct string per boot. Mailbox step 3, L11, Error Handling and the test table follow.
- **DA2 Lane restarts after a panic (replaces L9 as drafted).** A panic in a lane step or in `ring` never stops doorbells until restart: caught, one log line, capped backoff 1 s doubling to 60 s, reset after the next completed ring; `inflight` flags cleared on recovery. Tests with injected panics (engine `seams`, lane ring closure). Error Handling, L9 and the test table follow.

## Code Reuse Analysis

### Existing Components to Leverage
- **`pernix_engine::watch`** (`crates/pernix-engine/src/watch.rs`): `matches`, `for_key`, `subscribed`, `board_now`, `Live`, `arm_begin/arm_slice/arm_finish`, `dispatch`, `notice`, `board_hits`, `ack`, `close_moved`. Doorbell decisions hook into `dispatch` (already loops every key per event in `board_hits`), `notice`, Live drop points, `ack`, `orca` (renamed from `mail`).
- **`pernix_engine::journal`** (`journal.rs`): `Op`, fold, compaction, torn-line and unknown-op rules (watch R2-F14), crash seams (`CrashAt`). New ops `bell`, `rang`, `quiet`, `note`; old `mail`/`pend`/`mack` read and dropped.
- **`liveness::attention_frame`** (`liveness.rs`): rebuilds a note's frame from `(item, reason, dispatch, at)` for replay; `DEAD` table maps reason <-> group.
- **`pernix_orca::cli::Cli`** (`crates/pernix-orca/src/cli.rs`, "the crate's only process spawner"): resolve (`configured` path else child-env `PATH`/`HOME`), `env_clear` + `CliEnv`, ETXTBSY retry, stdout cap, deadline kill, `parse_envelope` (error code, token scrub). Generalized from `Method` argv to a borrowed argv + cwd; reads unchanged.
- **`pernix_orca::Config`** (`lib.rs`): `cli_env` already holds only `PATH`, `HOME`, `TMPDIR` (Windows: `PATH`, `APPDATA`, `LOCALAPPDATA`, `USERPROFILE`, `SystemRoot`, `TEMP`, `TMP`), so no `ORCA_*` reaches any child; `orca_cli` (pernixd `--orca-cli`) is the test injection already used by daemon tests; `timeouts.cli` = 15 s.
- **CI lane pattern** (`crates/pernix-api/src/lib.rs` `pernix-ci` thread, `CiJob` in, `CiDone` out, `Core::ci_due/ci_job/fold_ci`): copied shape for the bell lane.
- **`orca_changes` task** (`crates/pernix-api/src/watch.rs`): already calls `c.watch_orca(&p.snap, &p.terms)` on every Orca change; it now also refreshes doorbell mailboxes (R3.5).
- **fake-orca** (`crates/pernix-orca/src/bin/fake-orca.rs`): argv -> fixture + exit rules, `sleep-ms`, log of argv and env names. Gains `\tcwd=<dir>` on the log line.
- **Daemon test support** (`crates/pernix-daemon/tests/support/mod.rs::fake_orca`, `Svc::with_orca`), P4 `FakeRuntime` (terminals, runs, workers), CLI `tests/common` harness, `watch_loop.rs` stub daemon, `alloc.rs` counting allocators.
- **Tripwires** `crates/pernix-daemon/tests/nospawn.rs` (`scan`, `daemon_closure`, `orca_write_names`) and `crates/pernix-cli/tests/orca_tripwire.rs`.

### Integration Points
- **Engine**: `Core::{publish, fold_fetch merge loop, observe_orca}` -> `Watch::{dispatch, notice}` record owed events; `Core::watch_ack` -> cycle end; `Core::watch_orca` -> mailbox refresh; new `Core::{bell_due, bell_job, fold_bell, bell_wake}`.
- **API**: new `crates/pernix-api/src/bell.rs` lane task spawned in `serve` beside `orca_changes`; arm query `drain=1`; `WatchAck.caughtUp`.
- **pernix-orca**: new `src/bell.rs` (typed `Ring`, `Mailbox`, argv, `Outcome`); `cli.rs` gains `run_argv`.
- **CLI**: `pernix watch --drain`; `--mail`, `--mail-types` and mail line removed.
- **Data dir**: same `<data>/watch.jsonl`; no new file.
- **TS**: `cargo xtask gen-ts` regenerates `web/src/api/{WatchLine,WatchState,WatchAck,index}.ts`, deletes `web/src/api/MailView.ts`. 0 new files.

## Architecture

```mermaid
graph TD
    subgraph pernixd
      CMD[CLI/UI routes] --> CORE[Core::command/create]
      MERGE[fold_fetch merge] --> PUB
      CI[CI fold, System] --> PUB
      CORE --> PUB[Core::publish]
      PUB --> DISP[Watch::dispatch]
      OBS[observe_orca] --> NOTE[Watch::notice]
      DISP -->|key streaming| WS[watch stream]
      DISP -->|key not live| OWE[owe: cycle start, bell op]
      NOTE -->|note op, every matching key| OWE
      ORCA[orca_changes task] --> MB[Watch::orca: mailbox refresh]
      OWE --> WAKE((bell_wake Notify))
      MB --> WAKE
      WAKE --> LANE[api bell lane task]
      LANE -->|bell_due / bell_job under lock| CORE2[Core]
      LANE -->|BellJob via std mpsc| T[pernix-bell thread]
      T -->|pernix_orca::bell::ring| SPAWN[orca orchestration send --from pernix, cwd /]
      T -->|Outcome| LANE
      LANE -->|fold_bell| CORE2
      ACK[POST /api/watch/acks caughtUp] --> QUIET[cycle end: quiet op]
    end
    SPAWN -.mail.-> OM[(Orca mailbox)]
    OM -.native wake.-> AG[agent]
    AG -->|pernix watch --drain| ARM[GET /api/events drain=1]
    ARM --> ACK
```

```mermaid
sequenceDiagram
    participant E as Watch (engine)
    participant L as bell lane
    participant O as orca (child)
    participant A as agent
    E->>E: event matches key K, K not live -> owe, cycle start (bell op), wake
    L->>E: bell_due() -> since + 2 s
    L->>E: bell_job(now) -> Ring{to, events} (K inflight)
    L->>O: orchestration send --from pernix --to run:<id>|term_<h> --type status ...
    O-->>L: receipt
    L->>E: fold_bell(K, Accepted|Held|NotFound|Failed) (rang op)
    A->>E: pernix watch --drain (arm, replay, held, notes)
    E-->>A: lines..., state caught-up (no frame after)
    A->>E: acks + caughtUp
    E->>E: owed all delivered -> quiet op (cycle end)
```

### Design decisions

- **DB1 Sender = pernixd lane through `pernix-orca` (Q1 S1).** The lane is the only caller of `pernix_orca::bell::ring`; jobs come only from `Core::bell_job`, called only by the lane. No HTTP handler names either (C4). Rejected: socket RPC (F30 unmeasured), spawning `pernix` (new command), CLI-only (misses UI, merge, CI, System events).
- **DB2 Typed ring, no strings from item data.** `pernix_orca::bell::ring(cli, &Ring)` takes `Ring { to: Mailbox, events: u32 }`. `Mailbox` is `Run(RunId)` or `Term(Handle)`, built only by `Mailbox::run`/`Mailbox::term`, which refuse anything outside `run_[A-Za-z0-9]{1,64}` / `term_[A-Za-z0-9-]{1,64}`. Subject and body are built inside `bell.rs` from fixed text and the decimal count. `pernix-orca` has no `pernix-*` dependency, so it cannot name an item type (C3).
- **DB3 Argv pinned (R2.1, R2.2, addition a).** Exactly, in order: `orchestration send --from pernix --to <mailbox> --type status --subject <S> --body <B> --json`. `--type status`: Orca's ordinary non-Dispatch type (watch probe e: replies and ask answers are `status` mail); Orca wakes agents on status mail (F13, patch 93247f7). No `--run` (P1, P4), no `--task-id`, no `--dispatch-id`, no `--retry-request`. `--json`: the reader's CLI path passes `--json` on every call (`cli.rs`), and the measured receipts are JSON envelopes (F4, P1).
- **DB4 cwd `/` (R2.7).** Measured form (F1, P1-P5 used `cd /`). Windows: the `SystemRoot` value from `CliEnv`, else `C:\`. Guard: no send when any snapshot repo path or worktree path equals the cwd (a repo at `/`); logged once. `/` is never inside a worktree otherwise.
- **DB5 Env = `Config.cli_env` (R2.8).** Already only `PATH`, `HOME`, `TMPDIR` (Windows list above), `env_clear` first. No `ORCA_*` at all: the reader's CLI fallback works with this env today, so the CLI needs none.
- **DB6 Notes durable (Q2 O1).** `Watch::notice` journals `note {w, item, k: dispatch, g, at}` for every key passing `for_key` and (`subscribed` or `board_now`), unless delivered; a `Streaming` stream also gets the frame as today. Ack of `(item, dispatch, group)` lands in the delivered set (existing `Op::Ack`) and drops the note. Replay rebuilds the frame with `liveness::attention_frame`. Notes own the doorbell like events.
- **DB7 Owed set, in memory, cap 64.** Per key `Bell.owed: Vec<EventIdent>` (preallocated to 64 on first owe of a cycle). Overflow or a daemon restart sets `blind` (owed incomplete): the cycle then ends only on a completed drain. Without `blind`, any ack that leaves every owed identity delivered ends the cycle (R1.5 "acks reached head").
- **DB8 Completed drain = ack with `caughtUp` from a drain sid of K.** Engine then drops delivered owed, clears `blind`; empty -> `quiet` (cycle end); else (events after the marker) a new cycle starts at now.
- **DB9 Timer, not polling.** One `bell_wake: Arc<tokio::sync::Notify>` in `Watch`, notified when a key's next due time moves earlier (owe, stream end, mailbox change, fold). The lane sleeps until `bell_due()` or the notify. No timer when no cycle is open.
- **DB10 One child at a time, off the lock (R2.9); lane restarts after a panic (DA2).** Lane awaits each job's outcome before asking for the next. Lock holds: `bell_due` O(keys), `bell_job` O(keys + runs + workers) for one key, `fold_bell` O(1) + one journal append.

## Doorbell state machine (per key K, non-human)

```rust
// crates/pernix-engine/src/journal.rs, inside Key
pub struct Bell {
    pub since: Option<Millis>,           // cycle start; None = no cycle
    pub events: u32,                     // matches counted this cycle (saturating)
    pub owed: Vec<EventIdent>,           // in memory, cap 64
    pub blind: bool,                     // owed incomplete (overflow, restart)
    pub to: Option<Mailbox>,             // mailbox of the last send this cycle
    pub sent_at: Option<Millis>,         // last send (any outcome)
    pub first_at: Option<Millis>,        // first accepted/held/unknown send of the cycle
    pub sends: u8,                       // to the current `to` this cycle (<= 2)
    pub out: Option<Out>,                // Accepted | Held | NotFound | Unknown
    pub rerung: bool,
    pub inflight: bool,                  // in memory
}
```

| Event | Rule | Requirement |
|---|---|---|
| owe(id) | K not live, not human, id passes `matches` (event) or the note rule; `since = since.or(now)` (`bell` op when it was None); `events += 1`; push id unless owed full (then `blind`) | R1.1, R1.4, R1.6, R1.8 |
| Live dropped (closed, stalled, drain end; not `Replaced`: the new stream is live) | each `sent` id not delivered -> owe; `Replaying` dropped with `todo`/`got`/`held` non-empty -> `blind` + owe-cycle start | R1.3 |
| due time | `since + 2 s` for the first send; `max(sent_at + 60 s, …)` always; re-ring at `first_at + 30 min` | R1.1, R4.1, R4.2 |
| eligible | `since` set, not live, not inflight, `sends < 2` for `to`, mailbox computable, not (`out == NotFound` and mailbox unchanged), not (`rerung` and mailbox unchanged), not (`out` in Accepted/Held/Unknown and now < `first_at + 30 min` and mailbox unchanged) | R1.2, R3, R4 |
| fold Accepted / Held / Unknown | `rang {w, to, at, out}`; `first_at = first_at.or(now)`; second send of the cycle sets `rerung` | R3.1, R3.2, R3.4, R4.2 |
| owe a new event while `out == Unknown`, not inflight; or fold an `unknown` answer to a send during which a new event was owed | the cycle's send fields reset (`to`, `sent_at`, `first_at`, `sends`, `tried`, `out`, `rerung`); `since`, `owed`, `events`, `blind` kept; due at `last_ring + 60 s`. Journaled as `quiet` (at `last_ring`) then `bell` (at `since`), which replay to the same reset (amended 2026-12-06, R3-2) | R4.1 |
| fold NotFound | `rang … out:nf`; no `first_at`; same mailbox never again this cycle | R3.3 |
| mailbox changed (Orca change) | `sends = 0`, eligible again (still 60 s spacing) | R3.5 |
| ack | owed.retain(not delivered); `!blind && owed.is_empty()` -> `quiet` | R1.5 |
| ack `caughtUp` from drain sid of K | `blind = false`, owed.retain(not delivered); empty -> `quiet`, else `since = now` | R1.5, R5.4 |
| arm (any stream) | live: no ring; nothing reset (cycle ends only per the two ack rows) | R1.3 |
| load | `bell` without later `quiet` -> cycle open, `blind = true`; `rang` restores `to`, `sent_at`, `first_at`, `sends`, `out`, `rerung` | R1.7 |

Per cycle per mailbox: <= 2 sends (first + one re-ring), counted again after a new event that follows an unconfirmed (`unknown`) send. Per key: <= 1 send per 60 s. No other path sends.

Amended 2026-12-06 (e2e round 3, R3-2): two `orca orchestration send` timeouts in one cycle (the second to a mailbox that an Orca change moved) set `rerung`, so the cycle sent nothing more until a drain, and a doc approval 1 min later never rang the coordinator (63 min stall). A timeout does not say the ring arrived, so a new event after it re-arms the cycle. Tests: `engine/tests/bell.rs::event_after_timeouts_rings`, `::event_during_timed_out_send_rings` (event during the send, and after a restart), `::timeouts_with_events_ring_once_per_minute`.

**Review r1 note (record-only, no requirement changed).** R1-F1: the 60 s spacing reads a key-level `last_ring` (the last send of any cycle), not `sent_at`. `last_ring` survives `quiet` and restarts: a rewrite writes it as `quiet {w, at}`. The due time is `max(since + 2 s, last_ring + 60 s)` for the first send of a cycle. R1-F2: `Bell.tried` holds each mailbox rung this cycle (at most 4) with its send count and a not-found mark. "eligible" also checks the target mailbox's entry, so `sends < 2` and "not NotFound" hold per mailbox even when the mailbox flaps. See closeout.md section 6.

**Review r2 note (record-only, no requirement changed).** R2-F1: DB8's "clears `blind`" applies to overflow before the drain's marker only. An in-memory `over` flag, reset at the drain's `arm_finish`, keeps `blind` through `caughtUp` for an overflow after the marker. R2-F2: every daemon test configures `orca_cli` under the scratch root (asserted in the harness), because `resolve` with no configured path also finds `/Applications/Orca.app`. See closeout.md section 7.

### Mailbox (R2.3, R2.4, R2.5)

`watch::mailbox(k, snap, terms) -> Result<Mailbox, NoMail>` at `bell_job` time, from the last `Published` stored by `Watch::orca`:
1. Current handle `h`: a handle in `k.handles` with a `terms.row(h)` whose pane key equals `k.pane` (else pty equals `k.pty`); several -> latest joined. None -> `NoMail::NoRow`. Orca `Unavailable` -> `NoMail::OrcaDown`.
2. A run with `coordinator_handle == h` -> `Mailbox::run(id)`; several -> the last row in snapshot order (pinned by the unit test; Orca's run order is not documented).
3. Else a worker row with `terminal_handle == h` (DA1): inactive iff any of `dispatch_status`, `outcome`, `terminal_state`, `liveness` is in `SETTLED` -> `NoMail::InactiveWorker` (F8: mail to a settled worker may reopen it). Otherwise active -> `Mailbox::term(h)`, whatever the string; a string in neither `SETTLED` nor `KNOWN_LIVE` logs `pernixd: doorbell: unknown worker state <field>=<value>` once per distinct value per boot (value matches `[a-z_]{1,32}`, else logged as `?`).
   - `SETTLED` = `succeeded`, `completed`, `failed`, `stopped`, `cancelled`, `exited`, `released`, `abandoned`, `lost`, `gone`. Sources: foreman ruling DA1 (succeeded, failed, stopped, cancelled, exited, released, terminal gone), reader fixtures at `edb09c5` (`completed`, `released`, `succeeded`), `liveness::dispatch_health` D5 strings (`failed`, `abandoned`, `lost`). A gone terminal (no row) is already `NoMail::NoRow` (step 1).
   - `KNOWN_LIVE` (no log line) = `ready`, `starting`, `outcome_unknown`, `in_progress`, `dispatched`, `live`, `working`, `idle`. Sources: assignee-start probe F2 (`ready`, `starting`, `outcome_unknown`), DA1 (`in_progress`, `live`), fixtures (`dispatched`), reader terminal activity strings.
   - Amended 2026-12-06 (e2e round 3, R3-2): Orca 1.4.285 worker-list values added. `SETTLED` += `circuit_broken` (dispatch status), `reclaimable`, `release_pending`, `release_unknown` (terminal state). `KNOWN_LIVE` += `pending` (dispatch status), `active`, `retained` (terminal state; `retained` also marks a live worker without an owned worktree), `unverifiable` (liveness), `finished_unverified` (outcome). Source: the installed Orca 1.4.285 orchestration reader and dispatch table; test `watch.rs` unit `worker_states_classified`.
4. Else (plain agent terminal) -> `Mailbox::term(h)` (P15 unverified, MT-BELL-3).
5. Never `dispatch:<id>`: no constructor exists.
`NoMail` keeps the cycle un-rung; the next Orca change re-evaluates (R2.5).

## Components and Interfaces

| File | Change |
|---|---|
| `crates/pernix-orca/src/bell.rs` (new) | `Mailbox` (`Run`, `Term`, private fields, validated constructors, `as_str`), `Ring { to, events }`, `fn argv(&Ring, buf) -> [&str; 13]`, `fn ring(cli: &mut Cli, r: &Ring) -> Outcome`, `Outcome { Accepted, Held, NotFound, Failed(Code) }`, `Code` = Orca error code `[a-z_]{1,64}` or a fixed local reason (`spawn`, `not-found-exe`, `timeout`, `exit`, `output`); texts `SUBJECT`, `BODY` |
| `crates/pernix-orca/src/cli.rs` | `run_argv(&mut self, argv: &[&str], cwd: &Path, cap: usize) -> Result<Range<usize>, ErrorKind>` sharing resolve, env, ETXTBSY retry, deadline; read path `spawn_read` calls it with `Method::cli_args` + `--json` (unchanged argv); `command()` takes cwd (reads keep the inherited cwd) |
| `crates/pernix-orca/src/lib.rs` | `pub mod bell;` |
| `crates/pernix-orca/src/bin/fake-orca.rs` | log line gains `\tcwd=<current dir>`; doc lists the `orchestration send` fixtures |
| `crates/pernix-orca/tests/fixtures/bell/` (new, synthetic) | `ok.json` `{"ok":true,"result":{"messageId":"msg_000000000001"}}`; `held.json` (same + `"warnings":[{"code":"recipient_delivery_held"}]`); `not-found.json` (`{"ok":false,"error":{"code":"terminal_not_found","message":"Terminal term_00000000-0000-0000-0000-000000000000 has no live pane"}}`); `refused.json` (`code: "invalid_argument"`); `garbage.txt` |
| `crates/pernix-engine/src/journal.rs` | `Key.bell: Bell`, `Key.notes: HashMap<ItemId, Vec<(IdemKey, u16, Millis)>>`; ops `bell {w, at}`, `rang {w, to, at, out}`, `quiet {w}`, `note {w, item, k, g, at}`; `mail`/`pend`/`mack` parsed and ignored (dropped at rewrite); `Key.{mail, mail_done, pending, gap}`, `MailFilter`, `Mail` removed |
| `crates/pernix-engine/src/watch.rs` | owe hooks in `dispatch`, `notice`, Live drop sites; `arm_finish` emits notes in `at` order and, for a drain, `caught-up` then removes the `Live` (sid kept in `sids`); `ack` cycle rules; `mail()` -> `orca()` (stores `Arc<Snapshot>`, mailbox refresh, `close_moved` kept); pure `bell::{due, eligible}` and `mailbox`; `bell_wake`; `WatchArgs.mail` -> `WatchArgs.drain: bool`; mail frames, `addressed`, `wants`, `INBOX_LIMIT`, `newest` removed |
| `crates/pernix-engine/src/core.rs` | `bell_due(&self) -> Option<Millis>`, `bell_job(&mut self, now) -> Option<BellJob>`, `fold_bell(&mut self, BellDone, now)`, `bell_wake(&self) -> Arc<Notify>`; `watch_orca` unchanged signature |
| `crates/pernix-api/src/bell.rs` (new) | `pub async fn lane(core, clock, cfg: pernix_orca::Config)`: owns the `pernix-bell` std thread (`Cli` inside, std mpsc of `BellJob`, tokio oneshot back), loop `bell_due` -> sleep or `bell_wake` -> `bell_job` -> thread -> `fold_bell`; ends with `serve` |
| `crates/pernix-api/src/lib.rs` | spawn `bell::lane` in `serve` (abort on stop like `orca_task`); keep a clone of the Orca `Config` for it; `PROTOCOL = 3` |
| `crates/pernix-api/src/watch.rs` | `parse`: `drain=1` (once), `mail`/`types` arms removed (unknown -> `bad-request` `query`); stream ends after a drain's last frame |
| `crates/pernix-model/src/wire.rs` | `WatchState::CaughtUp` (`"caught-up"`) added, `MailGap` removed; `WatchLine::Mail` and `MailView` removed; `WatchAck.mail` removed, `WatchAck.caught_up: bool` (`caughtUp`, default false) added |
| `crates/pernix-cli/src/{cli,watch,line}.rs` | `--drain`; `--mail`, `--mail-types`, mail line and `MailGap` text removed; drain loop; `--help` text |
| `crates/pernix-cli/src/conn.rs` | `PROTOCOL = 3` |
| `crates/pernix-daemon/tests/nospawn.rs` | amended tripwires (S1 conditions) |

### `Watch` / `Core` additions (engine)

```rust
pub struct BellJob { pub w: u32, pub ring: pernix_orca::bell::Ring }
pub struct BellDone { pub w: u32, pub to: pernix_orca::bell::Mailbox, pub out: pernix_orca::bell::Outcome }
impl Core {
    pub fn bell_due(&self) -> Option<Millis>;                 // earliest eligible time, O(keys), no alloc
    pub fn bell_job(&mut self, now: Millis) -> Option<BellJob>; // one key, marks inflight
    pub fn fold_bell(&mut self, d: BellDone, now: Millis);      // rang op, state, wake
    pub fn bell_wake(&self) -> Arc<tokio::sync::Notify>;
}
```

## Data Models

### Journal lines (additions to watch design "Journal lines")

```
{"op":"bell","w":3,"at":…}                                  cycle start
{"op":"rang","w":3,"to":"run:run_…"|"term_…","at":…,"out":"ok"|"held"|"nf"|"unknown"}
{"op":"quiet","w":3}                                        cycle end
{"op":"note","w":3,"item":"it_…","k":"<dispatch id>","g":<group>,"at":…}   durable attention notice
```

Ack of a note's identity removes it (existing `ack` op). Compaction: notes of items absent from the index and of keys dropped by the 30-day rule go; an open cycle is written as `bell` + last `rang`. Older journals: `mail`, `pend`, `mack` parse and fold to nothing (no reset, no `.bad-`), dropped at the next rewrite (R7.3). An older daemon skips the four new ops (watch R2-F14), so downgrade loads.

Bound: `owed` <= 64 x 44 B in memory per key with an open cycle; notes = open dead-worker notices x keys, each <= 80 B on disk.

### Wire (`pernix-model::wire`, TS exported)

```rust
pub enum WatchLine<'a> { Event { event: EventView<'a> }, State { state: WatchState<'a> } }
pub enum WatchState<'a> { DaemonUnavailable { reason }, DaemonOk, Replaced, StateReset, ProtocolMismatch { daemon, cli },
    NotVerified { reason }, Exit { signal }, Resumed { .. }, CaughtUp }
pub struct WatchAck<'a> { pub watch: u64, pub events: Cow<'a, [EventIdent]>, #[serde(default)] pub caught_up: bool }
```

Generated: `WatchLine.ts`, `WatchState.ts`, `WatchAck.ts`, `index.ts` changed; `MailView.ts` deleted. One commit, 0 new files.

### Arm query (changes)

`drain=1` (once; else `bad-request` `drain`). `mail`, `types`: removed, now `bad-request` `query`. Drain frames: hello, state lines (`state-reset`, `resumed`), replay + held + notes in `at` order, `event: state data: "caught-up"`, then the body ends.

## Doorbell text (R2.6, addition d)

```
subject: pernix: <n> new watch events; run pernix watch --drain
body:    Pernix has <n> new watch events for you. Run: pernix watch --drain
```

`<n>` = `Bell.events` (decimal u32). Max subject 61 chars (`n` = 4294967295). No item id, title, summary, handle or path: `bell.rs` has only `n` to format (DB2). Golden test pins both strings.

## Line format (changes)

- Removed: `mail <type> <message_id> from=<handle> <subject>`, `pernix: mail may be missed; run orca orchestration check`.
- Added: `pernix: caught up` (`--json`: `{"type":"state","state":"caught-up"}`).

### CLI usage

```
pernix watch [--item <id>]... [--thread <id>:<thread>]...
             [--board [--project <key>] [--repo <key>] | --no-board]
             [--drain] [--json] [--agy]
```

| Flag | Rule |
|---|---|
| `--drain` | once; `drain=1`; with `--agy` -> exit 2 (`--drain: --agy is for streams outside Orca`) |
| `--mail`, `--mail-types` | gone: clap unknown-argument error, exit 2 |

`--help` adds: "`--drain`: print what you missed, acknowledge it, print `pernix: caught up`, exit. Run it when an Orca message from `pernix` says `run pernix watch --drain`." and drops the mail note.

### Drain loop (`pernix watch --drain`)

1. Parse; signals installed. 2. Connect, `/healthz` (protocol check, exit 4). Unreachable -> `pernix: daemon unavailable: <reason>`, exit 3, no backoff. 3. Send pending acks, arm `GET /api/events?…&drain=1`. 4. Read frames, write lines in bursts, ack each burst (watch steps 4, 6, 7 unchanged). 5. On `caught-up`: ack the last burst with `caughtUp: true`; 204 -> print `pernix: caught up`, exit 0; ack failure -> `pernix: daemon unavailable: <reason>`, exit 3 (lines repeat next time, Q2). 6. EOF before `caught-up` -> `daemon unavailable: stream closed`, exit 3. `Replaced` exit 6, not-verified 13, signals 128+n, EPIPE 1 as today.

### Exit codes (`pernix watch --drain`)

| Code | When |
|---|---|
| 0 | caught up |
| 2 | usage (incl. `--agy`) |
| 3 | daemon unreachable, stream closed early, ack refused by transport |
| 4, 6, 12, 13, 15, 1, 128+n | as watch |

## S1 conditions (Q1 ruling) and their tests

| Condition | Mechanism | Test |
|---|---|---|
| C1 one fixed write site | `bell.rs` is the only daemon-closure file holding an Orca write verb literal | `crates/pernix-daemon/tests/nospawn.rs::only_bell_writes_to_orca`: scans every `daemon_closure()` source (strict for engine, api, daemon, pernix-orca except `src/bin/`) for quoted Orca write verbs `"send"`, `"reply"`, `"ask"`, `"check"`, `"task-create"`, `"task-update"`, `"worker-start"`, `"worker-release"`, `"run-create"`, `"gate-resolve"`, and `terminal`/`worktree` write subcommands; allowed: `"send"` in `crates/pernix-orca/src/bell.rs` only. Self-test: a planted second `"send"` file fails |
| C2 no other orca verb | read table stays reads; bell argv fixed | `crates/pernix-orca/src/method.rs` test `cli_args_are_reads_only` (every `Method::cli_args()` verb in the read allowlist); `crates/pernix-orca/src/bell.rs` test `argv_pinned` (exact 13 elements); `nospawn.rs::daemon_sources_never_name_orca_writes` VERBS gain the list above (`send` exempt in `bell.rs`) |
| C3 no argv element from item content | typed `Ring`; validated `Mailbox`; `pernix-orca` links no `pernix-*` crate | `bell.rs::argv_from_counts_and_mailbox_only` (property over `Mailbox` x `u32`: every element is a fixed literal, the mailbox, or a fixed text with only `[0-9]` substituted); `bell.rs::mailbox_refuses_other_grammar` (`dispatch:ctx_…`, spaces, `--x`, item ids, titles refused); `nospawn.rs::bell_crate_links_no_model` (normal deps of `pernix-orca` contain no `pernix-*`) |
| C4 never from an HTTP handler | lane is the only caller; queue only | `nospawn.rs::ring_only_from_lane`: `bell::ring(` named only in `crates/pernix-api/src/bell.rs`; `bell_job(` named only there; neither in `routes.rs`, `watch.rs`, `start.rs`, `dag.rs`, `limit.rs`, `upload.rs`, `auth.rs`, `web.rs`; plus `crates/pernix-daemon/tests/bell.rs::command_returns_before_send` (fake-orca `sleep-ms 3000`: a command that owes returns in < 500 ms; send logged later) |
| C5 deviations recorded | closeout lists: P4 R3.1/DD9 read-only method table amended by one write outside the table; proposal "Orca writes go through the `orca` CLI … in the caller's own process" amended: pernixd writes one doorbell | closeout section "Deviations" (R11.2) |

## Additions (a)-(d) and their tests

- **(a) Type and no settle/fail/gate/reopen.** `--type status`; no `--task-id`, `--dispatch-id`, `--run`; mailbox never `dispatch:`; inactive workers never rung. Orca settles a task only by `worker_done` with a task id (P3), gates only through `ask`/`decision_gate`/`escalation`, and reopens a finished worker by mail to its dispatch mailbox (F8), which a bare handle reaches (P1); none of those forms can be built. Tests: `crates/pernix-orca/src/bell.rs::argv_pinned`, `::type_is_status_never_dispatch_bound`; `crates/pernix-daemon/tests/bell.rs::doorbell_cannot_settle_gate_or_reopen` (fake runtime with a coordinator, an active worker, and workers in every `SETTLED` value on each of the four fields, plus live ones (`ready`/`in_progress`/`live`); events for each: fake-orca log holds sends only to `run:<id>` and the live workers' `term_…`, each argv equal to the pinned form, no `worker_done`/`question`/`escalation`/`decision_gate`/`dispatch`/`merge_ready`/`handoff`/`heartbeat`, no `--task-id`/`--dispatch-id`/`--run`); `::inactive_worker_never_rung`.
- **(b) Two ignored sends.** After the re-ring the cycle stays open, nothing more is sent (unless the mailbox changes, or a new event follows a send whose outcome is `unknown`); every event stays undelivered and replays at the next drain or arm. Item views, board, `pernix spec status` read store and index, never watch state. Limit L8. Tests: `crates/pernix-engine/tests/bell.rs::two_ignored_sends_then_silence`; `crates/pernix-daemon/tests/bell.rs::ignored_cycle_replays_on_next_drain`; `::views_independent_of_doorbell` (same `item show`, board and `spec status` bodies with the fake orca answering ok, failing, or absent).
- **(c) `PROTOCOL` 3 upgrade lines** (closeout restates): old CLI (2) + new daemon (3): every command refuses at `/healthz`, `pernix watch` prints `pernix: protocol mismatch: daemon 3, cli 2` and exits 4. New CLI (3) + old daemon (2): same line with the numbers swapped, exit 4; the release bootstrap installs both together. Tests: `crates/pernix-api/src/lib.rs::protocol_is_3` (renamed from `protocol_stays_2`); `crates/pernix-cli/tests/watch_loop.rs` mismatch case for `--drain`.
- **(d) Counts and the command only.** Text above. Tests: `crates/pernix-orca/src/bell.rs::texts_golden`, `::argv_from_counts_and_mailbox_only`.

## Cost (R4.4, Q4 O1)

Per send (F29, measured on real Orca 1.4.278, `env -i`): 0.19 s wall, 0.16 s user + 0.04 s sys, 85 MiB peak RSS of the child. Not re-measured: live Orca is forbidden in this spec. One child at a time, so the daemon tree peaks at pernixd RSS + 85 MiB.

| Keys with open cycles | Worst case (every key re-eligible each 60 s) | Typical (one cycle per agent turn, ~1 turn / 10 min, no re-ring) |
|---|---|---|
| 1 | 60 sends/h = 12 s CPU/h = 0.33 % of a core | 6 sends/h = 0.03 % |
| 8 | 480 sends/h = 96 s CPU/h = 2.7 % | 48 sends/h = 0.27 % |
| 32 | 1 920 sends/h = 384 s CPU/h = 10.7 % (serial: 32 x 0.2 s = 6.4 s per minute, fits) | 192 sends/h = 1.1 % |

Worst case needs every key to drain within each minute and get a new event each time; R4.1 caps it. Counted outside the pernixd K18 budget (ruling). Daemon-side cost per ring (lock holds, lane, journal) is measured with fake-orca by `crates/pernix-daemon/tests/bell_perf.rs` (release asserts, debug 10x) for 1, 8 and 32 keys and recorded here as a record-only amendment: `bell_due` + `bell_job` + `fold_bell` lock time per ring <= 1 ms at 32 keys; 0 allocations in `bell_due`.

**Measured (record-only amendment, task 5).** `cargo test --release -p pernix-daemon --test bell_perf -- --nocapture` (`ring_cost_1_8_32_keys`), Apple M1 Pro, macOS 27.2 (Darwin 27.2.0 arm64), rustc 1.100.0, three release runs at `7d22d6d` and `9b2d9e6`:

| Keys | Lock per ring (`bell_due` + `bell_job` + `fold_bell`), mean | max | `bell_due` allocs | Lane ring through fake-orca, mean |
|---|---|---|---|---|
| 1 | 64-417 µs (one ring per run) | 64-417 µs | 0 | 253-405 ms (first spawn, cold) |
| 8 | 50-66 µs | 76-111 µs | 0 | 15.3-15.5 ms |
| 32 | 100-129 µs | 405-482 µs | 0 | 14.8-15.4 ms |

Every figure is within the 1 ms lock and 0 allocation targets. The fake-orca in this test has no `send` rule, so each ring ends `Failed(exit)` and logs `pernixd: doorbell w<n>: exit`. The lane figure is spawn plus exit of the fake, not real Orca.

Shipped differently from this design (record-only): see [closeout.md](./closeout.md) section 2.2. In short: `Cli::run_argv` returns `Result<bool, …>` and is `pub(crate)`, the `cli` module is `pub`, `bell::ring` takes the snapshot repo paths as a third argument (DB4 guard), `WatchAck.caughtUp` is a required boolean in TS, the drain sends its `caughtUp` ack as a separate POST after the last burst ack, `bell_due` returns `Millis(0)` for a lazily swept closed stream, a stream close notifies `bell_wake` (R1.3), and C4 allows the one serve site `bell::orca_ring(&p.orca)` in `crates/pernix-api/src/lib.rs`.

Bounded lane wait (record-only, PR #31 review B1): when a due time is already past and the last `bell_job` came back empty, the lane asks again after 1 s instead of waiting for a `bell_wake`, so a missed wake cannot leave a ring owed. This is not polling in the DB9 sense: with no due time the lane still sleeps until a wake and an idle daemon does no work, and the 1 s retry runs only while a ring is due and not taken. Each such retry may log `pernixd: doorbell: ring due but none taken (<reason>) w<n>; retry in 1 s`, at most once per reason per 60 s of the lane clock, where `<reason>` is why `bell_job` returned nothing (`spacing`, `in flight`, `not eligible`, `other`). See [closeout.md](./closeout.md) section 8.

### K18 allocation budgets (R4.5)

| Path | Budget | Why |
|---|---|---|
| `dispatch` per event, keys with no state change | 0 | `matches` on borrowed state; check only |
| owe, first of a cycle | 1 (`owed` Vec, cap 64) + 1 journal line in the reused buffer | cycle start |
| owe, later in a cycle | 0 | push into preallocated `owed` |
| `bell_due` | 0 | scan |
| `bell_job` | <= 2 | `Mailbox` box, `Ring` |
| `fold_bell` | <= 1 | `to` stored |
| lane per ring | measured, not asserted | process spawn dominates (as `--agy`) |

Tests: `crates/pernix-engine/tests/watch_alloc.rs::dispatch_offline_keys_alloc_free`, `::owe_cycle_allocs`; `crates/pernix-daemon/tests/watch_alloc.rs` totals stay equal for N = 1, 8, 32 streams.

## Error Handling

| Scenario | Handling | User impact |
|---|---|---|
| `terminal_not_found` | `out = nf`; same mailbox never again this cycle; mailbox change re-arms | none; next drain replays |
| `recipient_delivery_held` | `out = held`; re-ring after 30 min | agent woken when Orca delivers, or by re-ring |
| Other refusal, non-zero exit, bad output, spawn failure, `orca` not found, 15 s kill | `out = unknown`; one daemon log line `pernixd: doorbell w<n>: <code>` (no handle, path, token); no `--retry-request` | re-ring after 30 min, or 60 s after the last send when a new event is owed |
| Orca enforces `--from` some day (L2) | every send refused -> `unknown`; logged | no wakes; events safe |
| Orca down / no terminal row / settled worker / repo at `/` | no send; cycle stays un-rung | wake when Orca, a row or an active dispatch returns |
| Worker state string unknown (DA1) | treated as active, bare handle; one log line per distinct value per boot | woken |
| Daemon restart mid-cycle | `bell`/`rang` reload; `blind`; due times from `sent_at`/`first_at` | no storm; ring per R1.7 |
| Lane step panics (`bell_due`/`bell_job`/`fold_bell` under `pool`, JoinError) (DA2) | one log line `pernixd: doorbell lane panicked; retry in <s> s`; backoff 1 s doubling to 60 s, reset after a completed ring; recovery step `Core::bell_recover` clears every `inflight`; lock poison already ignored (`lock` uses `into_inner`) | at most 60 s delay |
| `ring` panics on the `pernix-bell` thread (DA2) | `catch_unwind` -> `Outcome::Failed(Code::Panic)` + one log line; thread lives; if the thread is gone anyway (channel closed) the lane respawns it under the same backoff | re-ring per R4 |
| Drain killed between write and ack | Q2 at-least-once; cycle stays | repeat line, same identity |
| Drain while another stream of K is live | older replaced (exit 6) | as today |
| Journal write fails | in-memory state kept; next write rewrites the fold (watch R2-F5) | after restart a ring may repeat |

## Testing Strategy

Safety (every test, R10.1): scratch HOME and data dir; env without `CLAUDE_CONFIG_DIR` and `ORCA_*` (`unset` lines in scripts); fake orca only (daemon `--orca-cli` / `Config.orca_cli` = built `fake-orca`, hard-linked per DV27); `FakeRuntime` for terminals, runs, workers; loopback ephemeral ports; never the real Orca socket, real `orca`, `claude`, `agy`, `opencode`, `gh`; service tripwire green.

### Requirement to test

| Req | Test (file::name) |
|---|---|
| R1.1 | `crates/pernix-engine/tests/bell.rs::rings_once_after_settle`, `::burst_rings_once` |
| R1.2 | `bell.rs::outstanding_sends_nothing_more` |
| R1.3 | `bell.rs::live_stream_suppresses`, `::stream_end_with_unacked_rings`, `::replay_dropped_mid_way_rings` |
| R1.4 | `bell.rs::self_and_prestart_events_never_ring`, `::draft_audience_never_rings` |
| R1.5 | `bell.rs::ack_to_head_ends_cycle`, `::caught_up_ends_cycle`, `::event_after_marker_starts_new_cycle` |
| R1.6 | `crates/pernix-daemon/tests/bell.rs::ui_merge_ci_system_events_ring` |
| R1.7 | `crates/pernix-engine/tests/journal.rs::bell_ops_round_trip`, `::bell_crash_points`; `bell.rs::restart_no_storm`, `::restart_unrung_cycle_rings` |
| R1.8 | `bell.rs::attention_note_durable_and_rings`; `crates/pernix-cli/tests/watch.rs::drain_replays_attention_note`; existing `attention_line_once_per_reason` kept |
| R2.1, R2.2 | `crates/pernix-orca/src/bell.rs::argv_pinned`, `::type_is_status_never_dispatch_bound` |
| R2.3 | `crates/pernix-engine/src/watch.rs` unit `mailbox_coordinator_run_worker_term_plain_term`; `crates/pernix-daemon/tests/bell.rs::doorbell_cannot_settle_gate_or_reopen` |
| R2.4 | `daemon/tests/bell.rs::inactive_worker_never_rung`; `crates/pernix-engine/src/watch.rs` unit `settled_worker_states_never_rung` (each `SETTLED` value on each of `dispatch_status`, `outcome`, `terminal_state`, `liveness` -> `InactiveWorker`) and `live_worker_states_rung` (each `KNOWN_LIVE` value, and the DA1 row `ready`/`in_progress`/`live` -> `Term`); `::unknown_worker_state_rung_and_logged_once` |
| R2.5 | `engine/tests/bell.rs::no_row_or_orca_down_no_send_then_rings` |
| R2.6 | `orca/src/bell.rs::texts_golden`, `::argv_from_counts_and_mailbox_only` |
| R2.7 | `crates/pernix-orca/tests/bell.rs::cwd_is_root` (fake-orca log `cwd=/`), `orca/src/bell.rs::repo_at_root_refused` |
| R2.8 | `orca/tests/bell.rs::env_has_no_orca_vars` (log env names subset of `PATH HOME TMPDIR`) |
| R2.9 | `daemon/tests/bell.rs::command_returns_before_send`, `::one_child_at_a_time`; `orca/tests/bell.rs::hung_send_killed_at_15s` (short test timeout via `Config.timeouts.cli`) |
| DA2 (Reliability NFR) | `crates/pernix-daemon/tests/bell.rs::lane_survives_job_panic` (engine `seams` `Core::seam_panic_next_bell_job()`: next ring still sent after the backoff, one log line); `crates/pernix-api/src/bell.rs` unit `lane_survives_ring_panic` (ring closure panics once: `Failed(Panic)`, thread alive, next job sent); `::backoff_capped_at_60s` (paused time) |
| R2.10 | `nospawn.rs::only_bell_writes_to_orca` (`"check"` forbidden); existing orca-reader inbox tests unchanged |
| R3.1-R3.4, R3.6 | `orca/tests/bell.rs::outcome_ok`, `::outcome_held`, `::outcome_not_found`, `::outcome_refused`, `::outcome_garbage`, `::outcome_exit_nonzero`, `::outcome_orca_missing`, `::held_found_anywhere_in_receipt`; `engine/tests/bell.rs::not_found_not_resent_same_mailbox` |
| R3.5 | `engine/tests/bell.rs::mailbox_change_rings_again` |
| R4.1-R4.3 | `engine/tests/bell.rs::spacing_60s`, `::rering_once_at_30min`, `::two_ignored_sends_then_silence`, `::event_after_timeouts_rings` |
| R4.4 | "Cost" above; `daemon/tests/bell_perf.rs::ring_cost_1_8_32_keys` |
| R4.5 | `engine/tests/watch_alloc.rs::dispatch_offline_keys_alloc_free`, `::owe_cycle_allocs` |
| R5.1 | `cli/tests/watch.rs::drain_replays_like_rearm`, `::drain_with_board_flags_sets_query`, `::drain_json_lines` |
| R5.2 | `cli/tests/watch.rs::drain_nothing_prints_caught_up` |
| R5.3 | `engine/tests/watch.rs::drain_marker_last_frame`; `daemon/tests/watch_stream.rs::drain_stream_ends_after_marker` |
| R5.4 | `daemon/tests/bell.rs::drain_completes_cycle` |
| R5.5 | `cli/tests/watch_loop.rs::drain_unreachable_exits_3`, `::drain_eof_before_marker_exits_3`, `::drain_protocol_mismatch_exits_4` |
| R5.6 | `cli/tests/watch.rs::drain_sigkill_repeats_same_identity` |
| R5.7 | `cli/tests/watch.rs::drain_human_key` |
| R5.8 | `crates/pernix-cli/src/watch.rs` unit `drain_with_agy_is_usage` |
| R5.9 | `cli/src/line.rs` golden `help_lists_drain` |
| R6.1, R6.4 | existing `crates/pernix-engine/tests/watch.rs`, `crates/pernix-cli/tests/watch.rs`, `watch_loop.rs`, `crates/pernix-daemon/tests/watch_stream.rs` green; changed tests listed in closeout |
| R6.2, R6.3 | `daemon/tests/bell.rs::doorbell_marks_nothing_delivered`, `::ignored_cycle_replays_on_next_drain` |
| R6.5 | `cli/tests/watch.rs::agent_stream_allowed` |
| R7.1 | `cli/src/watch.rs` unit `mail_flags_rejected` |
| R7.2 | `crates/pernix-api/src/watch.rs` unit `mail_params_bad_request` |
| R7.3 | `engine/tests/journal.rs::old_mail_ops_ignored_and_dropped` |
| R7.4 | orca-reader inbox tests unchanged (`crates/pernix-orca/tests/*`) |
| R7.5, R9.2 | `crates/pernix-model/tests/ts.rs` drift test; PR body lists files |
| R8.1-R8.3 | "S1 conditions" table |
| R8.4 | `orca/tests/bell.rs` (fake-orca only), `nospawn.rs` updates |
| R9.1 | `pernix-api/src/lib.rs::protocol_is_3`; `crates/pernix-cli/tests/commands.rs` stub literal `"protocol":2` -> 3 |
| R9.3 | none: no hand-written web file reads changed types (Q6 check above) |
| R10.1, R10.5 | tasks.md safety block per task |
| R10.2 | `crates/pernix-cli/tests/orca_tripwire.rs::test_env_resolves_no_orca` extended; `crates/pernix-daemon/tests/bell.rs::daemon_harness_resolves_no_orca` (harness `PATH`/HOME resolve none; `orca_cli` unset -> `Failed(not-found-exe)`, no spawn) |
| R10.3 | `crates/pernix-orca/tests/fixtures.rs` scan covers `fixtures/bell` |
| R10.4 | rows above |
| R10.6 | manual cases below |
| R11 | closeout |

### Manual (human only, never run by an agent)

- **MT-BELL-1** Real doorbell to a dispatched Claude worker: worker woken, `check` shows from `pernix`, subject and body; `pernix watch --drain` prints the missed line and `pernix: caught up`.
- **MT-BELL-2** Doorbell to a coordinator (`run:<id>`): coordinator woken; its `check --run` shows the mail.
- **MT-BELL-3** Plain agent terminal (not worker, not coordinator) as bare-handle recipient (P15).
- **MT-BELL-4** Chat-mode agent: env carries `ORCA_TERMINAL_HANDLE`? receives? (P13, F28).
- **MT-BELL-5** Real `recipient_delivery_held` receipt shape (L3).
- **MT-BELL-6** Bare-handle mail to a live but finished worker: does Orca reopen it? (R2.4 guard stays either way.)
- **MT-BELL-7** Real worker `dispatchStatus`, `outcome`, `terminalState`, `liveness` strings while working, finished, failed, stopped (confirm `SETTLED`; new live strings only cost a log line).

## Limits (design-level, add to requirements L1-L7)

- **L8 (addition b).** A key that ignores both sends of a cycle hears nothing more until its mailbox changes or it drains or arms by itself; its events stay undelivered and replay then. Views do not depend on the doorbell.
- **L9 (DA2).** A lane panic delays doorbells by its backoff (<= 60 s) and logs one line per restart; a lane that panics on every step logs once per backoff period and never rings until fixed.
- **L10.** After a daemon restart an open cycle is `blind`: it ends only by a completed drain, so one extra ring is possible for a key that acked through a stream meanwhile.
- **L11 (DA1).** A settled state string Orca adds later and `SETTLED` lacks counts as active: such a finished worker could be rung (and maybe reopened, F8) until the string is added. Unknown strings are logged, so the gap is visible.

## Dependencies

None new. `pernix-engine` uses `tokio::sync::Notify` (already a dependency).

## Protocol

`PROTOCOL` 2 -> 3 (`crates/pernix-api/src/lib.rs`, `crates/pernix-cli/src/conn.rs`): removed query params and wire members (engine-api R7.2). Upgrade lines in addition (c).

## Risks

- **RB1** Orca may enforce `--from` (L2): doorbells stop; delivery safe.
- **RB2** Orca may change the `send` receipt or refusal codes: unknown -> `unknown` outcome, re-ring bounded.
- **RB3** Mail to a bare handle of a coordinator that is also an active worker goes to `run:` by rule; if Orca routes it differently, the agent still wakes on either mailbox (P4, P1).
- **RB4** Wake noise for auto-watched agents (L7, no mute by ruling).

## Open questions

None. Every requirement maps to a decision and a test above; Orca facts that only live Orca can settle are manual cases MT-BELL-1..7.

## Links

- Requirements: [requirements.md](./requirements.md)
- Changed contract: `docs/specs/2026-11-22-watch/design.md` (DW7 mail, mail lines, `--mail`)
- Related: `docs/specs/2026-11-26-assignee-start/closeout.md` (DV4 notices, DV27 fake hard links), `docs/specs/2026-11-27-spec-engine/closeout.md` (no-Orca-write tripwires), `docs/specs/2026-11-17-orca-reader/design.md` (P4 table, CLI fallback)
- Research: foreman `pernix/research/watch-native-wake.md` (F1-F32, D1-D7), `watch-native-wake-probes.md` (P1-P16, items 1-8)
