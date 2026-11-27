# Review r1: 2026-11-27-watch-doorbell

Branch `avataraps/spec-watch-doorbell`, base `edb09c5` → head `039b70a`. Reviewed 2026-11-27 by an independent worker (task_4ceabfe2778d) against requirements.md, design.md, closeout.md and docs/architecture/watch-doorbell.md.

**Summary.** pernixd now sends one Orca `status` mail ("run `pernix watch --drain`") to a watcher key with undelivered events and no live stream. `pernix watch --drain` replays, acks and exits. Mail lines are gone.

Method: `assisted-review` skill run in one pass by this worker. The brief forbids subagents, so the skill's per-slice reviewer fan-out was not used. The task's focus areas replaced the skill's C#-oriented slices. F1-F3 were confirmed by probe tests added to a `git archive HEAD` copy in a scratch dir (`cargo test -p pernix-engine --features seams --test bell probe_`, all three failed as predicted). The working tree was not changed apart from this file.

## Findings

| ID | Severity | Location | Defect |
|---|---|---|---|
| R1-F1 | blocking | `crates/pernix-engine/src/journal.rs:475` | R4.1 60 s spacing resets at every cycle end |
| R1-F2 | should-fix | `crates/pernix-engine/src/watch.rs:1411` | Mailbox flap allows unbounded sends per mailbox per cycle (R4.3) |
| R1-F3 | should-fix | `crates/pernix-engine/src/watch.rs:702` | A late `fold_bell` lands on the next cycle and silences it for 30 min |
| R1-F4 | nit | `crates/pernix-api/src/bell.rs:89` | A panicking `fold_bell` re-sends every backoff period |
| R1-F5 | nit | `crates/pernix-engine/src/watch.rs:1129` | A drain with no open cycle opens one that can ring for lines just printed |
| R1-F6 | nit | `crates/pernix-cli/src/watch.rs:739` | The `caughtUp` ack sends every pending id unbatched |

### R1-F1 (blocking): R4.1 spacing resets at every cycle end

- **Where.** `crates/pernix-engine/src/journal.rs:475` (`Op::Quiet` resets the whole `Bell`, including `sent_at`). `crates/pernix-engine/src/watch.rs:354` (`due` with no `sent_at` returns `since + 2 s`). The reset is reached from `crates/pernix-engine/src/watch.rs:1486` and `crates/pernix-engine/src/watch.rs:1491`.
- **Defect.** The spacing clock lives inside the per-cycle `Bell`, and `quiet` clears it. A new cycle that opens less than 60 s after a send rings again after the 2 s settle. R4.1 says "Per key, at most one send per 60 s, from any cause". The design table says `max(sent_at + 60 s, …)` "always". The R4.4 cost table also assumes 60 s per key.
- **Failure scenario.** Confirmed by probe: a ring at `s`, a drain plus `caughtUp` ack at `s+3 s` with one event after the marker, then a second ring at `s+5 s`. A foreman that drains on every wake while events keep arriving gets one 85 MiB `orca` child per drain round trip (seconds apart), not one per 60 s. That breaks the stated K18 worst case. The same happens after a stream ack reaches head (`Quiet`) followed by a new event.
- **Fix.** Keep the last send time per key across cycles: either keep `sent_at` through `Op::Quiet`, or add a key-level `last_send` that `due` always applies (`max(since + SETTLE, last_send + SPACING)`). Persist it so a restart keeps it. Add an engine test `spacing_60s_across_cycles`. The current `spacing_60s` only covers one cycle.

### R1-F2 (should-fix): mailbox flap allows unbounded sends to one mailbox in a cycle

- **Where.** `crates/pernix-engine/src/watch.rs:1411-1419` (`Watch::orca` sets `sends = 0` whenever the computed mailbox differs from `to`). `crates/pernix-engine/src/journal.rs:462-466` (`Rang` resets `sends` to 1 when `to` changes).
- **Defect.** `sends`, `NotFound` and `rerung` are tracked only for the current `to`. Changing A→B→A clears the history for A. R4.3 caps sends at 2 per drain cycle per mailbox. R3.3 forbids resending to a `terminal_not_found` mailbox in the cycle.
- **Failure scenario.** Confirmed by probe: the coordinator's run row alternates between present and absent across Orca changes. The mailbox flips between `run:run_c1` and the bare handle, and the bare handle got 4 sends in one cycle (one per 60 s for as long as the flap lasts). A transient run-list or worker-list gap, or two handles joined to one key, is enough. A `NotFound` mailbox is also rung again after one flap away and back.
- **Fix.** Record per-cycle outcomes per mailbox. A small inline list of `(Mailbox, sends, NotFound)` is enough, since 2-3 mailboxes per cycle are realistic. Have `eligible` check the target mailbox's entry, not only `to`. Alternatively, cap total sends per cycle (for example 4). Add a flap test.

### R1-F3 (should-fix): a late `fold_bell` lands on the next cycle

- **Where.** `crates/pernix-engine/src/watch.rs:702-709`. `fold_bell` checks only `since.is_some()`. `start_cycle` (`crates/pernix-engine/src/watch.rs:318-323`) and `Op::Quiet` keep `inflight` across the cycle boundary.
- **Defect.** A send that was in flight for cycle 1 is folded into cycle 2 if cycle 1 ended and cycle 2 opened before the outcome came back. Cycle 2 then has `first_at` and `out = Accepted` for a mail that announced cycle 1's events, so its own events wait for the 30 min re-ring.
- **Failure scenario.** Confirmed by probe: job taken at `s`, drain and `caughtUp` ack (with an after-marker event) at `s+300 ms`, fold at `s+400 ms`. No ring is due at `s+400 ms+60 s`, and cycle 2 stays silent for 30 min. The window is the send's duration: about 0.2 s normally, up to 15 s with a hanging `orca`.
- **Fix.** Put the cycle's `since` in the job (`BellJob`/`BellDone`), and in `fold_bell` drop the `rang` op when `k.bell.since` differs. Keep the send time for R4.1 spacing (see R1-F1).

### R1-F4 (nit): a panicking `fold_bell` re-sends every backoff period

- **Where.** `crates/pernix-api/src/bell.rs:89-96`, with `Backoff::fail` → `Core::bell_recover`.
- **Defect.** When the ring succeeded but `fold_bell` panics, `rang` is never recorded. `bell_recover` clears `inflight`, `due` is still `since + 2 s`, and the next iteration sends again. L9 says a lane that panics on every step "never rings". In this case it rings every backoff period (capped at 60 s) for the rest of the cycle, which exceeds R4.3.
- **Failure scenario.** A bug in the `rang` fold or journal encode that panics deterministically. The agent gets a doorbell every 60 s until restart.
- **Fix.** On a failed fold, park the key (or record `sent_at` in memory) before the retry. Alternatively, correct L9 to state the behaviour.

### R1-F5 (nit): a drain with no open cycle opens one that can ring for lines just printed

- **Where.** `crates/pernix-engine/src/watch.rs:1129-1134`. `arm_finish` for a drain calls `ended`, which owes every sent, unacked line and opens a cycle with `since = now` when none was open.
- **Defect.** If the CLI's burst ack arrives more than 2 s later (slow stdout pipe, large replay, a paused agent shell), the lane sees an open cycle with no live stream and rings for lines the agent is reading.
- **Failure scenario.** An agent runs `pernix watch --drain` on its own initiative. The output takes more than 2 s to flush, and a doorbell plus an agent turn follow for nothing.
- **Fix.** Treat a drain sid with `caught-up` sent but not yet acked as still live for doorbell purposes until its ack or a short timeout. Alternatively, open the cycle from `ended` with `since = now + ack timeout`. Known Q2 at-least-once otherwise, so low priority.

### R1-F6 (nit): the `caughtUp` ack is unbatched

- **Where.** `crates/pernix-cli/src/watch.rs:739-747`.
- **Defect.** `caught_up` posts every `pending_ev` in one body. `ack` batches under `ACK_MAX`, but this path does not.
- **Failure scenario.** A burst ack inside `flush` fails transiently (no answer or 5xx), so `pending_ev` keeps a large replay. The `caughtUp` POST then exceeds `ACK_MAX`, gets 413, and the drain exits 3 even though the daemon is healthy. The lines repeat on the next drain.
- **Fix.** Call `self.ack(..)` until `pending_ev` is empty, then post `{events: [], caughtUp: true}`.

## Focus areas checked with no finding

- **Single Orca write site.** `crates/pernix-orca/src/bell.rs` builds the argv from fixed literals, the validated `Mailbox` (`run_[A-Za-z0-9]{1,64}` / `term_[A-Za-z0-9-]{1,64}`, from the Orca snapshot, never item data) and a decimal `u32`. `Cli::run_argv` is `pub(crate)`. A missing configured `orca_cli` yields `CliNotFound` with no PATH fallback. Env is `cli_env` after `env_clear`, and cwd is `/`. The `nospawn.rs` tripwires (`only_bell_writes_to_orca`, `ring_only_from_lane`, `bell_crate_links_no_model`) match the code. No strict-source file has non-test code after its first `#[cfg(test)]` line, so the textual scan has no blind spot today. HTTP handlers only notify `bell_wake`, and only the lane calls `bell_job` and `ring`.
- **Delivery guarantees.** Acks still mark delivery only after the CLI writes. A doorbell marks nothing delivered. A drain killed before its ack leaves the lines owed and undelivered. Events after the `caught-up` marker are owed, not sent, because the drain `Live` is removed at `arm_finish` and the body ends.
- **`--drain`.** Exit 3 on unreachable or EOF before the marker with no reconnect, exit 4 on protocol mismatch, exit 6 when replaced, usage error with `--agy`. Matches design, apart from the N4 deviation already listed.
- **Lane panic and restart.** `catch_unwind` on the thread, respawn on a closed channel, backoff 1→60 s reset after a fold, `bell_recover` clears `inflight`. No busy loop: an empty job sets `idle` and the lane waits for a wake. Only R1-F4 remains.
- **K18.** `bell_due` is O(keys × live) with no allocation. `owe_offline` reuses `hit_ops`. The owed Vec is reserved once per cycle. Closeout figures are within budget.
- **Tests.** Engine tests use no Orca process. Daemon and orca tests use fake-orca with a scratch HOME, and the PATH filter drops dirs holding `orca`. Fixtures are synthetic. Gap: there is no cross-cycle spacing, mailbox-flap or in-flight-race test (R1-F1 to R1-F3).
