# Watch doorbell

How an agent with no watch running learns it missed events: the daemon owes the events per watcher key, rings that key's Orca mailbox once with `orca orchestration send --from pernix`, and the agent runs `pernix watch --drain` to replay and acknowledge them. Besides Help it is the daemon's only Orca CLI write. All Orca writes: [Orca-write placement](#orca-write-placement). The daemon no longer reads or relays Orca mail: `--mail`, `--mail-types`, mail lines and `mail-gap` are gone.

Spec: [2026-11-27-watch-doorbell](../specs/2026-11-27-watch-doorbell/requirements.md), shipped state in its [closeout](../specs/2026-11-27-watch-doorbell/closeout.md).

## Components

| Component | Where | Role |
|---|---|---|
| Doorbell cycle | `crates/pernix-engine/src/watch.rs` | Per non-human key with no live stream: `Bell` (cycle start, event count, owed identities cap 64, `blind`, last mailbox, send times, outcome, failing run). Owe hooks in `dispatch`, `notice`, `message`, `orca` and the stream drop sites. Pure `due`, `eligible`, `mailbox`. `bell_wake` (`tokio::sync::Notify`) fires when a due time moves earlier. |
| Journal ops | `crates/pernix-engine/src/journal.rs` | `bell` (cycle start), `rang` (mailbox, time, outcome), `quiet` (cycle end), `note` (durable attention notice or agent wait line) in `<data>/watch.jsonl`. Old `mail`, `pend`, `mack` ops parse, fold to nothing and drop at the next rewrite. |
| `Core` glue | `crates/pernix-engine/src/core.rs` | `bell_due`, `bell_job`, `fold_bell`, `bell_wake`, `bell_recover`. |
| Bell lane | `crates/pernix-api/src/bell.rs` | Spawned in `serve`. Sleeps until `bell_due` or `bell_wake`, runs the due checks of [quiet items](quiet-items.md) inside `bell_job`, takes one `BellJob`, runs it on the `pernix-bell` std thread off the core lock, folds the `Outcome`. One child at a time. Panic: one log line, backoff 1 s doubling to 60 s, reset after a completed ring. Only caller of `bell_job` and `pernix_orca::bell::ring`. |
| Ring | `crates/pernix-orca/src/bell.rs` | `Mailbox` (`run:run_…` or `term_…`, validated constructors only), `Ring { to, events }`, pinned 13-element argv, `ring(cli, &Ring, roots) -> Outcome` (`Accepted`, `Held`, `NotFound`, `Failed(Code)`). Subject and body built from fixed text and the count. |
| Spawner | `crates/pernix-orca/src/cli.rs` | `Cli::run_argv`, shared with the reader's CLI fallback: env cleared to `Config.cli_env` (`PATH`, `HOME`, `TMPDIR`), cwd `/`, 15 s kill, stdout cap, envelope parse. |
| Drain | `crates/pernix-cli/src/watch.rs`, `crates/pernix-api/src/watch.rs` | `pernix watch --drain` arms with `drain=1`. The daemon replays missed events, held lines, notes, a foreman's messages, pause lines and upgrade lines in `at` order, sends a `caught-up` state frame and ends the body. The CLI acks the bursts, then posts `caughtUp: true`, prints `pernix: caught up`, exits 0. |
| Tripwires | `crates/pernix-daemon/tests/nospawn.rs` | `only_bell_and_help_write_to_orca`, `only_the_help_lane_calls_help_writes`, `ring_only_from_lane`, `bell_crate_links_no_model`, amended `daemon_sources_never_name_orca_writes`. |

## Flow

```mermaid
sequenceDiagram
  participant E as Watch (engine)
  participant L as bell lane
  participant O as orca (child)
  participant A as agent
  E->>E: event or notice matches key K, K not live -> owe (bell op), wake
  L->>E: bell_due -> since + 2 s
  L->>E: bell_job -> quiet checks, then Ring{to, events}, K inflight
  L->>O: orchestration send --from pernix --to <mailbox> --type status ... --json (cwd /)
  O-->>L: receipt
  L->>E: fold_bell (rang op)
  A->>E: pernix watch --drain (replay, held, notes)
  E-->>A: lines, caught-up, body ends
  A->>E: acks, then caughtUp: true
  E->>E: owed all delivered -> quiet op
```

1. **Owe.** An event for a key with no live stream (UI, CLI, merge, CI and System events alike), or a dead-worker attention notice, or a new agent wait line to a foreman key ([wait-permission](../specs/2026-12-26-wait-permission/design.md) D17, dropped once answered, D18), starts a cycle. Self events, events before the key started, and human keys never ring. A stream that closes or stalls with unacked lines owes them and wakes the lane.
2. **Mailbox.** From the last Orca snapshot: the key's current terminal handle. A handle with no row is looked up through the agent's recorded terminal process (`TermIndex::at`), only while that process lives. Then a run it coordinates (`run:<id>`), else a worker on that terminal (`term_<h>`, skipped when any worker field is in `SETTLED`), else a plain agent terminal (`term_<h>`), all with the current handle. A run still bound to another handle of the agent rings the current terminal, before the worker rows. Never `dispatch:<id>`. No row, Orca down, a settled worker or a repo at `/` means no send; the next Orca change re-evaluates.
3. **Send.** First ring 2 s after the cycle starts. At most one send per key per 60 s and two accepted or held sends per mailbox per cycle (first plus one re-ring at 30 min). `NotFound` is never resent to the same mailbox. A mailbox change resets the count.
4. **Retry.** A failed or timed-out send (`Failed`, journaled `unknown`) uses up neither of the two. A kill at 15 s does not say whether the message arrived, and a second message for the same events is harmless. It is tried again 1, 2, 4, 8, then every 16 min after the last failure, until Orca accepts one or the agent drains. The wait survives a restart. A new event or a moved mailbox brings it back to the 60 s spacing.
5. **Unreachable.** When no send was accepted for 15 min since the first that failed, timed out or got `NotFound`, `Core::flags` adds `attention` `agent-unreachable` to each item whose open assignment is that agent's, at read time like `no-heartbeat`. After `NotFound` the flag shows although nothing is sent again. An accepted or held send, a drain or a new stream clears it. A settled worker is never rung, so it is not flagged. That also holds when its terminal row is gone: then every worker row of its newest handle must be settled, and it must coordinate no run and have no older handle that is still rung. The next failed send or Orca change writes one log line, `doorbell w<n>: no send accepted for 15 min`.
6. **End.** An ack that delivers every owed identity ends the cycle (`quiet`). A completed drain ends it even when the owed set is incomplete (`blind`, after overflow or a daemon restart). Events after the drain marker start a new cycle.

Doorbell text, counts only:

```
subject: pernix: <n> new watch events; run pernix watch --drain
body:    Pernix has <n> new watch events for you. Run: pernix watch --drain
```

## Quiet checks

The lane has a second reason to wake ([quiet items](quiet-items.md)).

- `Core::bell_due` is the earlier of the first doorbell and the next quiet check. `Core::bell_job` runs the due checks first: a wake-up is a history line, which the doorbell then owes in the same turn.
- `Quiet::mark` wakes the lane through the same `bell_wake` handle. Without it, a coordinator that stops while nothing else happens is not checked.
- Audience `Only(Coordinator | Foreman)` (`crates/pernix-engine/src/events.rs`): a `nudge` line and the second wait in a row go to one agent and the human's pages, and wake no other agent. A first wait and the `wait-ended` record wake nobody. The `wait-ended` nudge is a nudge line like the others: its coordinator only.

## Message events

A message from the web app to the foreman, and each answer to the foreman's question, rides the same cycle ([design](../specs/2026-12-20-foreman-messages/design.md), C3).

- **Record.** `<data>/messages/<id>/` holds `message.json` and the images, written only by `pernixd` (`crates/pernix-engine/src/messages.rs`). Finish deletes the folder; the items it names keep their own record. Routes: `crates/pernix-api/src/messages.rs`. Submit and answer are UI listener only, ask and finish CLI listener and foreman only.
- **Identity.** An `EventIdent` with `item` = `NO_ITEM` (`it_0000000000`, never issued), `key` = the message id, `group` = 0 for the message and `n` for its n-th answer. Owing, ringing and acks need no new journal op, and a rewrite of the journal always keeps `NO_ITEM` records. On the wire it is a frame (`event: msg`) and a `WatchLine::Message` of its own, so no line shows that item id.
- **Who.** Only a foreman key: not human, stored board subscription, and its terminal coordinates an Orca Run with no unsettled worker dispatch. `pernix watch --board` from an agent that is not foreman yet reads Orca once more first, so a new Run counts at the first drain.
- **What is owed.** Worked out, not stored: the events of unfinished messages minus what the key acknowledged. `Watch.messages` is rebuilt from `<data>/messages/` at start. Each Orca change owes the missing ones to every foreman key with no live stream. An Orca change skips a key whose cycle is `blind`: that cycle ends only on a drain, which brings all messages. A newly stored message or answer is owed to such a key too. So a late foreman, a restart, and a crash between store and ring all end in a delivery, and a message waits without limit while no foreman runs.
- **Finished before its drain.** The message leaves `Watch.messages`. The next drain drops its owed identity, else the cycle could never end.

## Pause events

Pausing a project's agents rides the same cycle ([pause-agents design](../specs/2026-12-25-pause-agents/design.md), C5).

- **Record.** `<data>/settings.json` key `projectPauses`: append-only list of changes (project, paused, reason, actor, time, quote), like `roleAgents`. The last change of a project is its state. `Core::pause` / `Core::resume` (`crates/pernix-engine/src/pause.rs`): human, or foreman with the human's words as `quote`; all or nothing over the named projects. Routes `POST /api/pauses`, `POST /api/pauses/resume` (both listeners), CLI `pernix project pause|resume --project <key>...`.
- **Identity.** `EventIdent` with `item` = `NO_ITEM`, `key` = `pz<i>` (`i` = index in `projectPauses`), `group` 0. Frame `event: pause`, `WatchLine::Pause`. No new journal op.
- **Who.** Foreman keys, plus keys holding an open agent assignment handle of the project (`Watch.pause_audience`, rebuilt by `Core::note_pause_audience`). A resume line goes only to a key whose last delivered change of the project is a pause (`PauseLine.after`: the earlier changes of the project, newest first, each with its `paused`). Workers hear it from their coordinator, never from a bell.
- **What is owed.** `Watch.pauses` holds the last change per project, rebuilt from settings at start. `Watch::pause` sends it to live streams and owes it to the rest; `owe_pauses` runs on every Orca change like messages. A replaced line drops from the owed set at the next drain.
- **Other readers of the state.** `start_may_spawn` and `role_start_check` refuse first with `ProjectPaused` (exit 10). `Core::flags` adds `paused` to items with an open agent assignment. Callers in a paused project get a `Pernix-Paused` response header on the CLI listener, printed once to stderr by `pernix`. `Board.pauses` and `Board.restart` (per-agent Orca state while any project is paused, `pause::seen`, with `Watch::pause_bells` so a just-rung agent counts as still stopping) drive the web banner, top-bar button and dialogs.

## Upgrade lines

Rows of `UPGRADE_NEWS` (`crates/pernix-model/src/wire.rs`) tell running sessions the new rules after an upgrade ([waiting coordinators](../specs/2027-01-01-waiting-coordinators/design.md#r7-running-sessions-learn-after-an-upgrade)). A release without news adds no row.

- **Record.** `<data>/settings.json` key `upgradeNews`: the first start the daemon saw for each row. `Watch::set_news` loads it at start.
- **Identity.** `EventIdent` with `item` = `NO_ITEM`, `key` = `up<n>`, group 0. Frame `news`, `WatchLine` of its own. No new journal op.
- **Who.** Foreman keys, when the row is for foremen. Coordinator keys, when the row is for coordinators: keys of an open assignment. Only keys that existed before the row's first start are owed it (`gets_news`).
- **Once.** The journal keeps the acks, so a restart repeats nothing. Several rows missed: one line each.
- **Wakes.** The line wakes its agent, so a running wait ends with its turn. The row asks the agent to record the wait again.

## Orca-write placement

`pernixd` writes four things to Orca:

1. The doorbell, from the `pernix-bell` thread, never from a request handler. It is the daemon's only Orca CLI write besides Help.
2. `terminal.focus` (`crates/pernix-orca/src/focus.rs`), from the UI-only route `POST /api/terminal/focus` ([assignee UI](assignee-ui.md#terminal-focus)).
3. `terminal.close` for a recorded terminal of an expert ([experts](experts.md)) or of Help.
4. Help: terminals, and the help folder's entry, only from `crates/pernix-orca/src/help.rs` and only by the help lane ([ADR 0001](../adr/0001-service-starts-help-terminals.md)).

Every other Orca write (`worker-start`, `task-create`, …) stays in `pernix-cli` and runs in the caller's process. The read `Method` table stays reads only (`cli_args_are_reads_only`). Focus and close send their names through `Client::write`, outside that table. `pernix-orca` links `pernix-rules` for `HelpCommand` only. That start line holds fixed text, a checked model and effort and, for Antigravity, the shell-quoted folders of the projects Orca lists. Text of a chat is never in it: a question is one argument of `terminal send`.

## Protocol

`PROTOCOL` 19 (`crates/pernix-api/src/lib.rs`, `crates/pernix-cli/src/conn.rs`). 19 came with the chats and rights of Help and the setting route `form-help` in place of `ai-help` ([help chats](../specs/2027-01-01-help-chats/design.md)). 18 came with the `news` frame of the upgrade lines ([waiting coordinators](../specs/2027-01-01-waiting-coordinators/design.md#r7-running-sessions-learn-after-an-upgrade)): an older `pernix` refuses at `/healthz`. 17 came with the expert save route `POST /api/experts/save` and the read `GET /api/experts/all` ([expert projects](../specs/2026-12-29-expert-projects/design.md), it_4d170cf0e7), with the `git` field of `AddExpert` (it_4d170cf0e7), and with the fields `global` and an optional `lastAsked` of an expert elsewhere (it_4d170cf0e7). 16 came with the wake-ups, the recorded waits and the doc decisions of [quiet items](../specs/2026-12-29-quiet-items/design.md): a 15 CLI can not decode their history lines, so `pernix item show` ends with `internal: cannot print the response` and exit 1. 15 came with the expert's `worktree` in the `expert-start` answer ([expert folder](../specs/2026-12-24-experts/design.md), it_03a183860d) and with the effort that the agent and model command of `item edit` carries (#304, it_20abe2c9ab), because an older daemon drops them without a word. 14 came with own model names ([custom-models](../specs/2026-12-27-custom-models/design.md)) and with agent waits and start-blocked lines ([wait-permission](../specs/2026-12-26-wait-permission/design.md)): a 13 CLI reads the new `RuleError` variants `OwnModel` and `ModelNotKnown` as an internal error. A mismatched CLI and daemon refuse at `/healthz`; `pernix watch` prints `pernix: protocol mismatch: daemon <d>, cli <c>` and exits 4. An old CLI's `mail`/`types` arm params are `bad-request` `query`.

3 -> 4 by docs/specs/2026-11-28-auto-merge-default (DV3): a mixed-version CLI and daemon would otherwise break on tri-state Auto Merge values (`null` in history and in `set-auto-merge`).

4 -> 5 by docs/specs/2026-11-29-auto-approve-default (D19): same reason for tri-state Auto Approve (`null` in history and in `set-auto-approve`, unset on create).

8 -> 9 by docs/specs/2026-12-18-priority-size: an older daemon ignores unknown keys of a command and would drop a given priority, size or category silently.

9 -> 10 by docs/specs/2026-12-20-foreman-messages: the watch stream has a new frame and line for messages, which an older CLI does not know. The optional `quote` on `PUT /api/settings/cards-per-column` and the optional `history` in its answer are part of the same step.

10 -> 11 by docs/specs/2026-12-25-pause-agents: the watch stream has a new `pause` frame and line, which an older CLI does not know.

11 -> 12 by docs/specs/2026-12-24-experts: items and board reads carry the new `expert-waiting` flag reason, project history the three expert event kinds and project commands the `instructions` field, which an older CLI does not decode.

12 -> 13 by docs/specs/2026-12-26-global-experts: `ExpertStartView.expert` becomes an `ExpertRef` (a global expert is named by its `rev`), which an older CLI does not decode.

13 -> 14 by docs/specs/2026-12-26-wait-permission (agent waits and start-blocked lines) and docs/specs/2026-12-27-custom-models (own model names, it_55cd94a589, PR #295): item and board reads carry `waits` and `wait`, history the `start-blocked` op and the watch stream the `start-blocked` and `wait` events, which an older CLI does not decode.

## Limits

See closeout section 4 (L1-L11) and manual cases MT-BELL-1..7. The main ones: Orca does not check `--from`, so a release that enforces it stops every doorbell (events stay safe). A key that ignores two accepted sends hears nothing more until its mailbox changes or it drains. An unreachable agent with no open assignment, such as the foreman, has no item to carry the flag: only the log line shows it. `agent-unreachable` is kept in memory: after a restart the 15 min count from the failures still in the journal. After a daemon restart an open cycle is `blind`, so one extra ring is possible. A settled worker string missing from `SETTLED` counts as active and is logged.
