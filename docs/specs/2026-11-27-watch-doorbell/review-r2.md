# Review r2: 2026-11-27-watch-doorbell

Branch `avataraps/spec-watch-doorbell`, base `edb09c5` → head `779ceb0`. Round 1 delta: `1ac7346..e31608e`. Reviewed 2026-11-27 by an independent worker (task_7cc640c50333) against requirements.md, design.md, closeout.md, review-r1.md and docs/architecture/watch-doorbell.md.

**Summary.** pernixd sends one Orca `status` mail ("run `pernix watch --drain`") to a watcher key with undelivered events and no live stream. `pernix watch --drain` replays, acks and exits. Mail lines are gone.

**Method.** The `assisted-review` skill was run by this worker alone, because the brief forbids subagents. The task's focus areas replaced the skill's per-slice reviewers. R2-F1 and R2-F2 were confirmed with probe tests added to a `git archive HEAD` copy in a scratch dir. The run used a scratch HOME, an env with `ORCA_*` and `CLAUDE_CONFIG_DIR` unset, and its own `CARGO_TARGET_DIR`. `cargo test -p pernix-engine --test bell probe_` failed both probes as predicted, and the 24 existing tests in that suite passed. The working tree was not changed apart from this file.

## Findings

| ID | Severity | Location | Defect |
|---|---|---|---|
| R2-F1 | should-fix | `crates/pernix-engine/src/watch.rs:1510` | The `caughtUp` ack clears a `blind` flag that a post-marker event set, so that event never rings |
| R2-F2 | should-fix | `crates/pernix-daemon/tests/bell.rs:605`, `crates/pernix-daemon/tests/support/mod.rs:261` | The R10.2 tripwire passes vacuously on a Mac with `/Applications/Orca.app` |
| R2-F3 | nit | `crates/pernix-engine/src/watch.rs:1445`, `:710` | A mailbox that flaps away and back before the next ring parks the key, so its 30 min re-ring waits for an unrelated Orca change |

### R2-F1 (should-fix): `caughtUp` drops the doorbell for an event that overflowed `owed` after the marker

- **Where.** `crates/pernix-engine/src/watch.rs:1510` (`ack` with `caught`: `k.bell.blind = false`, then `owed.retain`, and `quiet` when it is empty). `crates/pernix-engine/src/watch.rs:339` (`owe` with `owed` full only sets `blind`).
- **Defect.** At a drain's `arm_finish`, `ended` owes every replayed line, so `owed` fills to 64 with pre-marker identities. An event E published after the marker and before the CLI's burst acks finds `owed` full. E is not recorded and only `blind` is set. The final `caughtUp` ack clears `blind`, retains nothing (every pre-marker id is delivered), and writes `quiet`. E stays undelivered, but no cycle is open and no doorbell rings for it. This breaks R1.1 and G1. DB8 ("clears `blind`") assumes `blind` only describes the time before the marker.
- **Failure scenario.** Confirmed by probe `probe_overflow_after_marker`: 64 events are owed, the drain replays all 64, one event arrives at +1 s, then come the burst ack and the `caughtUp` ack, and the result is `bell.since == None`. A foreman that drains a backlog of 64 or more lines while events keep arriving never hears about the events that landed during its own ack window, unless a later event opens a new cycle. L12 says the ack window can be seconds. Nothing is lost from delivery (the next drain replays it), but the wake is lost.
- **Fix.** Keep only the post-marker overflow alive through `caughtUp`. One way: when a drain's `arm_finish` runs, record the marker time on the key. In `owe`, record when `blind` was set (`blind_at`). In `ack` with `caught`, clear `blind` only when `blind_at <= marker`. Otherwise start the new cycle `blind`. Alternative: at drain `arm_finish`, clear `owed` and `blind` before `ended` re-owes the sent lines, so that a later overflow is post-marker by construction, and make `caughtUp` stop clearing `blind`. Add an engine test with 64 or more replayed lines plus one post-marker event.

### R2-F2 (should-fix): the R10.2 tripwire cannot fail on the target machine

- **Where.** `crates/pernix-daemon/tests/support/mod.rs:261` (`assert_harness_resolves_no_orca` asserts `resolve_cli(harness PATH, HOME) == resolve_cli(None, None)`). `crates/pernix-daemon/tests/bell.rs:605` (`daemon_harness_resolves_no_orca` checks `NotFoundExe` and `spawns == 0` only when the resolve is `None`).
- **Defect.** `pernix_orca::cli::resolve` always also tries `/Applications/Orca.app/Contents/Resources/bin/orca` on macOS. That file exists on this host. Both sides of the equality then name the real Orca CLI and the assert passes. The guarded block that would prove "`orca_cli` unset → no spawn" is skipped. R10.2 says the tripwire SHALL fail when a test process would resolve `orca` from the app bundle. Closeout section 1 maps R10.2 to this test. Today the daemon harness stays safe only because `Daemon::opts` always sets `orca_cli: Some(fake)` (`support/mod.rs:506`), and no test checks that.
- **Failure scenario.** A later daemon test builds `Opts` with `orca_cli: None` (or clears it, as line 602 does, and then starts a daemon). A key gets an owed event while the fake runtime shows its row, and the bell lane resolves and runs the real app-bundle `orca orchestration send --from pernix` against the live Orca. The suite stays green.
- **Fix.** Assert the invariant that protects the harness: `d.opts().engine.orca.orca_cli` is `Some` and points at a file under the scratch root. Do the same for every `Opts` the daemon tests start. Make `daemon_harness_resolves_no_orca` check the doorbell path with a `Cli` whose configured path is missing (`CliNotFound`, no fallback), so that it runs on every host. Correct the "resolves nothing either" comment in `crates/pernix-cli/tests/orca_tripwire.rs`.

### R2-F3 (nit): a mailbox flap away and back parks the re-ring

- **Where.** `crates/pernix-engine/src/watch.rs:1445` (`Watch::orca` sets `sends = 0` when the computed mailbox differs from `to`, and never restores it when the mailbox flips back). `crates/pernix-engine/src/watch.rs:710` (`bell_job` parks a key that `due` reports as due but `eligible` refuses). `due` with `sends == 0` returns only the 60 s spacing. `eligible` on the same mailbox still refuses inside `first_at + 30 min`.
- **Defect.** After A→B→A, all within the 60 s spacing after the ring to A, `due` fires at +60 s, `eligible(A)` refuses, and the key parks. Only the next Orca change clears `park`, so the R4.2 re-ring at `first_at + 30 min` waits for an unrelated Orca change. This predates round 1 and is not a regression of the R1-F2 fix.
- **Failure scenario.** Confirmed by probe `probe_flap_back_parks_rering`: a ring to the bare handle is accepted at `s`. A run that lists the key's terminal as coordinator appears at `s+30 s` and is gone at `s+40 s`. With no further Orca change, no re-ring comes at `s+30 min`. The impact is low when Orca changes are frequent.
- **Fix.** In `Watch::orca`, set `sends` back to the `tried` count for the computed mailbox, not to 0, whenever it equals `to`. Simpler alternative: in `due`, apply the re-ring time whenever the computed mailbox equals `to`. Another option is to park only for `NoMail`, not for an `eligible` refusal that time will lift.

## Round 1 fixes (`e31608e`)

- **R1-F1 fixed.** `Key.last_ring` is set at `bell_job` and by `rang`, survives `quiet` (`quiet {at}` written at rewrite) and drives `due`. `spacing_60s_across_cycles` and `spacing_60s_across_restart` pass. Residual (not a finding): when a fold from an ended cycle is dropped, `last_ring` from `bell_job` is set in memory only, so a restart before the next `rang` or rewrite forgets that one send.
- **R1-F2 fixed.** The per-mailbox `tried` list (at most 4) bounds sends at 2 per mailbox and never resends to a not-found mailbox after a flap (`mailbox_flap_bounded`). The rewrite replays per-mailbox counts. R2-F3 is a separate, older park issue on the same path.
- **R1-F3 fixed.** `BellJob`/`BellDone` carry `since`, and `fold_bell` clears `inflight` and drops a fold from another cycle (`fold_from_previous_cycle_ignored`). The lane re-reads `bell_due` after every fold, so the missing `notify_one` on the dropped path costs nothing.
- **R1-F4 fixed.** `bell_recover` counts an unfolded in-flight ring as rung-unknown, and the key waits for its re-ring (`fold_panic_waits_for_rering`). The shortcut (in memory, charged to the open cycle) is commented.
- **R1-F5.** Accepted as L12, as the brief says.
- **R1-F6 fixed.** `caught_up` acks pending identities through `ack`'s `ACK_MAX` batches, exits 3 if any remain, then posts an empty `caughtUp` (`drain_caught_up_ack_batched`).
- No regression found in the delta.

## Focus areas checked with no finding

- **State machine.** `owe`, `start_cycle`, `due`, `eligible`, the `ack` cycle rules and the `bell`/`rang`/`quiet`/`note` folds and rewrite agree with the design table and the r1 note, apart from R2-F1 and R2-F3. Restart loads open cycles `blind` with their per-mailbox counts and `last_ring`, so there is no storm. A drain's `Live` is removed at `arm_finish`, so no frame follows `caught-up`.
- **Single write site.** `crates/pernix-orca/src/bell.rs` builds the 13-element argv from literals, a `Mailbox` limited to `run:run_[A-Za-z0-9]{1,64}` / `term_[A-Za-z0-9-]{1,64}` and a decimal `u32`. cwd is `/`, env is `cli_env` after `env_clear`, and there is no `--run`, `--task-id`, `--dispatch-id` or `--retry-request`. `run_argv` is `pub(crate)`. `only_bell_writes_to_orca`, `ring_only_from_lane` (with planted-handler self-tests) and `bell_crate_links_no_model` match the code. HTTP handlers only notify `bell_wake`. Logged codes are `[a-z_]` or fixed local reasons.
- **Delivery guarantees.** Only CLI acks mark delivery. A doorbell marks nothing delivered. A drain killed before its ack leaves the lines owed and undelivered. Post-marker events are owed, not sent (apart from the wake loss in R2-F1).
- **`--drain`.** Exit 0 only after the `caughtUp` 204. Exit 3 on unreachable, EOF before the marker or ack failure, with no reconnect. Exit 4 on mismatch, 6 when replaced, and a usage error with `--agy`. Matches the design plus deviation N4.
- **Lane panic and restart.** `catch_unwind` on `pernix-bell`, respawn on a closed channel, backoff 1 s → 60 s reset after a fold, `bell_recover` on every failure, and `idle` prevents a busy loop. One child at a time, 15 s kill.
- **K18.** `bell_due` is O(keys × streams) with no allocation. `owe_offline` reuses `hit_ops`, and `owed` is reserved once per cycle. Lock figures are within the design's 1 ms. `Watch::orca` computes one `Mailbox` per open cycle per Orca change (not per tick), which is acceptable.
- **Tests.** Engine tests run no Orca process. Orca and daemon tests use the built fake-orca with a scratch HOME and an Orca-free PATH. Fixtures are synthetic. The gaps are R2-F2 (vacuous R10.2 guard) and missing tests for R2-F1 and R2-F3.
