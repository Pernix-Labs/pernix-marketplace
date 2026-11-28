---
status: approved
createdAt: 2026-11-27T12:56:32Z
updatedAt: 2026-11-27T13:00:32Z
approvedAt: 2026-11-27T13:00:12Z
---

# Requirements: watch-doorbell

**Spec ID:** 2026-11-27-watch-doorbell
**Author:** architect worker, task_c3c2500d0ab2

## Introduction

Option O4 of `pernix/research/watch-native-wake.md` (foreman repo), human ruling 2026-11-27 (th_64d1ba551e): "O4 without the monitor script. No mute." Not a breakdown row. Changes `docs/specs/2026-11-22-watch` (merged), builds on main `edb09c5` (assignee-start #29, spec-engine #30).

Today an Orca agent hears watch events only while it runs `pernix watch` under a `Monitor`, re-armed every 30 min. After this spec: when a watcher key has undelivered events, no live stream and no doorbell outstanding, Pernix sends ONE small Orca mail (doorbell) to the key's current mailbox. Orca wakes the agent on mail by itself. The agent runs `pernix watch --drain`, which replays exactly as a re-arm does, acks, prints `pernix: caught up` and exits. Cursor, ack-after-write, replay, self-exclusion and the Q2 kill window stay as today. The doorbell carries no event. `pernix watch --mail` and `--mail-types` go. The human's `pernix watch` stream in a plain terminal and use outside Orca stay.

Inputs (binding, rulings > designs > proposal): charter K1-K26 and P41/P69 rulings (`plan.md`), `pernix/proposal.md`, `pernix/research/{architecture,workflow-model}.md`, `design/`, merged spec designs (platform-skeleton, model-rules, store, orca-reader, engine-api, web-shell, cli, watch, assignee-start, spec-engine). Measured Orca facts: `watch-native-wake.md` F1-F32, `watch-native-wake-probes.md` P1-P16 and "What the O4 spec must do" items 1-8 (Orca 1.4.278). Cited below as F<n>, P<n>, item <n>.

## Alignment with Product Vision

- K15: watch decoupled from `orca terminal send` and terminal-id tracking. Doorbell addresses the mailbox the daemon already computes per key (watch DW7, F19). Agents never pass a handle.
- Human direction 2026-11-27: no agent mounts a `Monitor` or re-arms anything. Not every agent has a Monitor tool; Monitor times out.
- K18: one Orca send per drain cycle, not per event. Bound in R4.
- Proposal §1.9 / watch G2: delivery guarantee unchanged. Orca mail is only a wake (F24): a lost doorbell loses no event; the next drain replays all.
- WM §1.12: foreman hears board-query events without a stream (spec-engine DAG events, assignee-start start requests ring its doorbell with no change to those specs).

## Goals

- **G1.** A key with undelivered events, no live stream and no outstanding doorbell gets exactly one doorbell per drain cycle, plus at most one re-ring (R1, R4).
- **G2.** `pernix watch --drain` delivers what a re-arm would, acks, prints `pernix: caught up`, exits 0 (R5).
- **G3.** Watch delivery guarantees (watch R2-R6, Q2) hold unchanged; existing watch tests stay green or change only where R7 removes mail (R6).
- **G4.** `--mail`, `--mail-types`, mail lines and daemon mail collection are gone; older watch journals still load (R7).
- **G5.** Every Orca send has fixed, tested argv, cwd and env: `--from pernix`, no `--run`, cwd outside every worktree, no terminal-identifying env, never a `dispatch:` mailbox or Dispatch-bound type (R2, R3).
- **G6.** The doorbell sender is the process the human rules in Q1; tripwire tests prove that ruling (R8).
- **G7.** No test, gate or evidence step runs a real `orca` or reaches the real Orca socket; a tripwire proves it (R10).

## Non-goals

- **NG1.** Mute or per-key opt-out. D4 dropped by the human.
- **NG2.** Changes to the human stream beyond R7 removals. Ruling.
- **NG3.** Hand-written `web/` files. threads-docs-ui owns `web/` except `web/src/api`. Only generated `web/src/api/*.ts` change (R9); compile-only arms only with the human's OK (none foreseen, Q6).
- **NG4.** W4, P13 migrate, release changes. Own specs.
- **NG5.** Plugin manuals and hooks (M1, M2): doorbell handling text, removal of Monitor and re-arm prose. Own specs.
- **NG6.** Codex doorbell support. Codex sandbox blocks `orca` (P8, P16). Limit L1, no workaround.
- **NG7.** Chat-mode agents and plain (non-worker, non-coordinator) agent terminals as verified recipients. Unmeasured (P13, P15, F28). No chat- or terminal-mode branch is added; manual cases only (R10.6).
- **NG8.** A supported Orca sender identity replacing the unchecked `--from` (R1 of the research). Orca-side.
- **NG9.** Doorbell status in `pernix system`, the board or the UI. New user-visible surface, not asked.
- **NG10.** Agent-specific doorbell rules (per agent id). Not asked; Codex is a limit (NG6).

## Definitions

- **Watcher key, event, identity, delivered, live stream, arm, re-arm, watch set, watch state.** As watch requirements "Definitions" and watch design. "Live stream" = a `Live` in `Replaying` or `Streaming`, including a drain (R5).
- **Undelivered event (of key K).** A history event that passes watch `matches` for K (audience, not self, subscription with start <= `at`, board hit) and is not in K's delivered set. Includes events sent to a stream of K that ended without their ack.
- **Doorbell.** One Orca mail sent by Pernix that tells the recipient to run `pernix watch --drain`. Carries no event.
- **Drain cycle (of K).** From the first undelivered event of K while K has none to the moment K again has none (all acked) or a drain of K completes (R5.4).
- **Mailbox (of K, at send time).** From the current Orca snapshot: K's terminal row (watch DW4 order: pane key, pty id, handle) gives the current handle `h`. `run:<id>` when `h` is the `coordinator_handle` of a run; else bare `h`. Never `dispatch:<id>`.
- **Outstanding doorbell.** A doorbell of the current drain cycle whose send was accepted or held (R3), not yet cleared (R1.5).
- **Sender.** The process that runs the Orca send, per Q1.

## Requirements

### Requirement 1: Doorbell trigger and state

**User Story:** As an Orca agent with no watch stream, I want one wake when something I watch changes, so that I hear news without a Monitor.

#### Acceptance Criteria

1. WHEN a key K gets an undelivered event AND K has no live stream AND K has no outstanding doorbell AND K is not the human key THEN Pernix SHALL send one doorbell to K's mailbox, after a settle delay of 2 s from that event (a burst of one command or one merge rings once).
2. WHILE K has an outstanding doorbell THEN further undelivered events of K SHALL send nothing (except the R4 re-ring and R3.5 mailbox change).
3. WHILE K has a live stream THEN no doorbell SHALL be sent for K; WHEN that stream ends with undelivered events of K left (sent and not acked, or held) THEN R1.1 SHALL apply from the stream's end.
4. Events filtered by watch R4 (self, `Human` to the human key, draft audience) and events before a subscription start SHALL NOT start a cycle or count toward one.
5. WHEN K has no undelivered event (acks reached head) or a drain of K completes (R5.4) THEN K's outstanding doorbell SHALL clear and the cycle SHALL end.
6. WHEN events arrive by merge (other clone or machine), from the UI, from the CI recorder or from `System` THEN they SHALL ring like local CLI events.
7. Doorbell state (cycle start, sent-at, mailbox, outcome, re-ring used) SHALL be part of watch state: crash-safe per watch R5.8, loaded at daemon start. WHEN the daemon restarts THEN a key with an outstanding doorbell SHALL NOT ring again before its R4 re-ring time, and a key whose cycle began and had not rung SHALL ring per R1.1.
8. Attention notices (`Watch::notice`, assignee-start DV4) SHALL behave per the Q2 ruling. Until ruled, they stay streaming-only and ring nothing.

### Requirement 2: Doorbell addressing and send

**User Story:** As the human, I want each doorbell sent in one fixed, safe form, so that Pernix never acts as an agent, reopens a finished worker or sends Dispatch mail.

#### Acceptance Criteria

1. WHEN a doorbell is sent THEN the sender SHALL run exactly `orca orchestration send --from pernix --to <mailbox> --type <T> --subject <S> --body <B>` plus only the output flag design.md shows yields the JSON receipt (items 1, 4; P1, P2, P4), with no `--run`, no `--task-id`, no `--dispatch-id`. Argv SHALL be pinned by a test.
2. `<T>` SHALL be one fixed type that wakes and is not Dispatch-bound; it SHALL NOT be `worker_done`, `question`, `escalation`, `dispatch`, `decision_gate`, `merge_ready`, `handoff` or `heartbeat` (P3, P6). design.md names `<T>` and its evidence.
3. `<mailbox>` SHALL be the Definitions mailbox, computed from the snapshot at send time. A `dispatch:<id>` address SHALL never be sent (F8).
4. IF K's handle belongs to an Orca worker row whose dispatch is not active (design maps `dispatch_status`/`outcome` strings; unknown string = not active) THEN no doorbell SHALL be sent: a bare handle routes to `dispatch:<id>` (P1) and may reopen a finished worker (F8). Undelivered events stay for the next arm or drain.
5. IF K has no current terminal row, or Orca is down THEN no doorbell SHALL be sent; the cycle stays un-rung and R1.1 SHALL apply again when a row or Orca returns.
6. `<S>` and `<B>` SHALL each carry the full instruction `pernix watch --drain` (item 6, P11: agents see only a generic note and read the mail through `check`). They SHALL carry at most counts (events, items), never item ids, titles, summaries, handles or paths. `<S>` <= 120 chars. Exact texts in design.md, golden-tested.
7. The send SHALL run with cwd in a directory that is not inside any Orca worktree or any repo root Pernix scans (F2, item 1); design.md names it and a test asserts the child's cwd.
8. The child env SHALL carry no variable that identifies a terminal or pane: no `ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY`, `ORCA_AGENT_PANE`, `ORCA_WORKTREE_ID`, and no other `ORCA_*` except those design.md shows the CLI needs to find Orca (F1, F2). A test asserts the child's env.
9. Sends SHALL run off the core lock and never delay command handling, UI streams or watch streams (watch R11.5). At most one Orca child SHALL run at a time; each SHALL be killed after 15 s (the reader's CLI timeout).
10. Pernix SHALL never consume or acknowledge mail (P4 R3.5, F22).

### Requirement 3: Send outcomes

**User Story:** As the platform, I want every Orca answer mapped to one doorbell state, so that a refused or held doorbell neither loops nor goes silent.

#### Acceptance Criteria

1. WHEN the receipt is `ok` with a message id and no warning THEN the doorbell SHALL be outstanding (accepted).
2. WHEN the receipt carries `recipient_delivery_held` THEN the doorbell SHALL be outstanding (held), not counted as delivered (item 3, P8); only R4 may send again in this cycle.
3. WHEN Orca refuses with `terminal_not_found` THEN the doorbell SHALL count as not rung ("no mailbox now", item 2, P5) and SHALL NOT be resent to the same mailbox in this cycle; R3.5 applies.
4. WHEN the send fails otherwise (other refusal code, non-zero exit, unparseable output, spawn failure, `orca` not found, 15 s kill) THEN the doorbell SHALL count as rung-unknown and outstanding, and the daemon SHALL log one line naming the Orca error code (no token, handle or path). A timed-out send SHALL NOT be retried with `--retry-request`.
5. WHEN K's computed mailbox differs from the mailbox of its outstanding or not-rung doorbell (Orca restart, handle churn, new run) THEN K SHALL ring once to the new mailbox, subject to R4.1.
6. Receipt parsing SHALL tolerate unknown fields; the held warning SHALL be found by its code wherever the receipt carries it (real shape unmeasured, L3).

### Requirement 4: Re-ring and cost bound

**User Story:** As the human, I want an agent that misses a doorbell nudged once more and never spammed, so that wakes stay cheap.

#### Acceptance Criteria

1. Per key, at most one send per 60 s, from any cause.
2. WHEN a doorbell has been outstanding (accepted, held or rung-unknown) for 30 min AND the cycle has not ended AND K has no live stream THEN Pernix SHALL send one re-ring to K's current mailbox. After it, K SHALL get no further doorbell in this cycle except by R3.5.
3. Per drain cycle per mailbox: at most 2 sends (first + re-ring).
4. design.md SHALL state the cost per send (F29: about 0.19 s CPU, 85 MiB peak RSS for the `orca` child) and the worst case under R4.1-R4.3 for 1, 8 and 32 keys, and the K18 treatment ruled in Q4.
5. Doorbell work per published event SHALL allocate nothing for keys whose doorbell state does not change; budgets in design.md, asserted in the watch alloc tests (watch R11 style).

### Requirement 5: `pernix watch --drain`

**User Story:** As an agent woken by a doorbell, I want one short command that prints what I missed and exits, so that I need no long-running process.

#### Acceptance Criteria

1. WHEN `pernix watch --drain` runs THEN it SHALL arm exactly as a re-arm (watch R2 claim, key resolve; R3.4-R3.6 subscription flags `--item`, `--thread`, `--board`, `--project`, `--repo`, `--no-board` apply), deliver every undelivered event of the key in watch R5.1 order plus live events held during the replay, write and flush lines (watch R6 formats, `--json` allowed), and ack per watch R5.3.
2. WHEN all those lines are acked THEN it SHALL print `pernix: caught up` and exit 0. With nothing undelivered it SHALL print only state lines that apply (`state-reset`, `resumed`) and `pernix: caught up`.
3. The daemon SHALL mark the end of the replay to a drain stream with one state frame and send no frame after it; events published after that point stay undelivered for the next cycle. The new `WatchState` member is additive.
4. A drain completes when the end marker and every line before it are acked; R1.5 then clears K's doorbell.
5. IF the daemon is unreachable or the stream drops THEN `--drain` SHALL print `pernix: daemon unavailable: <reason>` once and exit with the P6 unreachable code, with no reconnect loop. Protocol mismatch, not-verified, replaced, signal and EPIPE SHALL keep the watch exit codes.
6. IF killed between write and ack THEN watch Q2 applies (at-least-once, identity on every line).
7. `--drain` SHALL work for the human key (replay then exit; the human key never rings).
8. `--drain` with `--agy` SHALL follow the Q3 ruling; until ruled it is a usage error (exit 2).
9. `pernix watch --help` SHALL document `--drain`, the caught-up line and the doorbell text agents will see.

### Requirement 6: Watch guarantees unchanged

**User Story:** As an agent, I want the doorbell to change how I am woken, not what I receive, so that nothing is lost or repeated.

#### Acceptance Criteria

1. Watch R2 (key), R3 (watch set, auto-watch, Q1), R4 (self-exclusion), R5 (cursor, replay, kill window Q2, crash safety, retention), R6 (event and state line formats, except R7 removals) and R9.1-R9.4 SHALL hold unchanged for streams and drains.
2. A doorbell SHALL NOT mark any event delivered; only CLI acks do (F24).
3. A lost doorbell (closed terminal, Orca restart, mail consumed without a drain) SHALL lose no event: the next drain or arm replays everything undelivered.
4. Existing watch tests SHALL stay green, changed only where R7 removes mail; each changed test is listed in the closeout.
5. A live stream of the human or of any key SHALL behave as today; the stream is not refused for agent callers unless Q5 rules otherwise.

### Requirement 7: Remove mail lines

**User Story:** As an Orca agent, I want no Pernix mail lines, so that Orca's own wake is not doubled (D1, F13).

#### Acceptance Criteria

1. `pernix watch` SHALL no longer accept `--mail` or `--mail-types` (clap usage error, exit 2), and `--help` SHALL not list them.
2. The daemon SHALL drop mail collection: no mail frames, no `mail-gap` state, no pending mail, no `mail=`/`types=` arm parameters (an old CLI sending them gets `bad-request` or the R9.1 protocol refusal).
3. WHEN a journal holding older `mail`, `pend` or `mack` ops loads THEN it SHALL load without reset or `.bad-` move, ignore those ops and drop them at the next rewrite.
4. The orca-reader T0 inbox read and `Message` fields stay (other readers); only watch mail use goes.
5. Wire: `MailView`, the `WatchLine` mail member and the `WatchState` mail-gap member SHALL be removed; `cargo xtask gen-ts` output committed (R9).

### Requirement 8: Sender process and tripwires

**User Story:** As the human, I want the process that writes to Orca chosen on purpose and pinned by tests, so that the daemon's no-write boundary changes only as ruled.

#### Acceptance Criteria

1. The sender SHALL be the process ruled in Q1.
2. Every tripwire in `crates/pernix-daemon/tests/nospawn.rs` (`engine_and_api_spawn_nothing`, `daemon_dependency_graph_excludes_writer`, `daemon_sources_never_name_worker_start`, `daemon_sources_never_name_orca_writes`) and `crates/pernix-cli/tests/orca_tripwire.rs` SHALL stay green, changed only as the Q1 ruling states; each change is listed in the closeout.
3. A new tripwire SHALL prove that the doorbell site is the only Orca write the sender's side gains, that its argv matches R2.1-R2.2, and that no `worker-start`, task, worker or terminal write is reachable from it.
4. The doorbell's Orca call SHALL be exercised in tests only through the in-repo fake orca (`crates/pernix-orca/src/bin/fake-orca.rs`, extended with `orchestration send` replies: ok, held, `terminal_not_found`, other refusal, hang, non-zero exit; and a log of argv, cwd and env), injected by a test-only path or feature.

### Requirement 9: Protocol and generated types

**User Story:** As the platform, I want version skew caught, so that an old CLI never silently loses mail lines it asked for.

#### Acceptance Criteria

1. R7 removes a query parameter and wire members (non-additive, engine-api R7.2): `PROTOCOL` SHALL go from 2 to 3 in daemon and CLI, with the existing mismatch exit (watch R10.2, `protocol_stays_2` renamed for 3).
2. WHEN wire types change THEN `cargo xtask gen-ts` output SHALL be committed, the TS drift test green, and the PR body SHALL list every regenerated or deleted `web/src/api/` file. Per standards, at most 8 new generated files per commit.
3. IF a generated change breaks a hand-written `web/` file THEN the implementer SHALL stop and ask (NG3); none is expected (no hand-written file reads `MailView` or `mail-gap` at `edb09c5`).

### Requirement 10: Tests and safety

**User Story:** As the foreman, I want every doorbell rule proven by hermetic tests, so that the PR merges on local evidence with live Orca untouched.

#### Acceptance Criteria

1. Tests SHALL use scratch HOME and data dirs, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*` (explicit `unset` lines in scripts), fake orca only, loopback ephemeral ports, never the real `~/.pernix`, a real service manager, real `orca`, `claude`, `agy`, `opencode` or `gh`, never the real Orca socket.
2. A tripwire test SHALL fail when a test process of this spec would resolve `orca` from `PATH` or the Orca app bundle (extends `test_env_resolves_no_orca` to the doorbell sender's harness).
3. Orca output fixtures SHALL be synthetic and sanitized (P4 denylist): no real handle, id, subject, body, user name, home path, private repo name or token-shaped literal.
4. Tests SHALL cover: R1.1 settle and one ring per burst; R1.2 no second ring; R1.3 stream suppresses, stream end with unacked rings; R1.4 self and pre-start events never ring; R1.5 clear after drain and after stream ack to head; R1.6 merge-, UI- and System-origin events ring; R1.7 restart keeps state, no re-ring storm; R2.1-R2.2 exact argv; R2.3 coordinator `run:` vs worker bare handle, never `dispatch:`; R2.4 inactive worker never rung; R2.5 no row and Orca down; R2.6 golden texts; R2.7 cwd; R2.8 env; R2.9 one child at a time, kill at 15 s, commands not delayed; R3.1-R3.6 each outcome; R4.1-R4.3 spacing, re-ring once, cap; R4.5 alloc; R5.1-R5.9 drain incl. held events, end marker, outage exit, human key, `--json`, kill window; R6.3 lost doorbell then drain loses nothing; R7.1-R7.3 removals and old journal load; R9.1 protocol.
5. Every gate command SHALL run under a hard timeout; one shared `CARGO_TARGET_DIR` per spec with `cargo clean -p` of built members before each gate.
6. Manual cases (human only, never run by an agent) SHALL be written for: a real doorbell to a dispatched Claude worker and to a coordinator run mailbox; a plain agent terminal (P15); a chat-mode agent (P13, F28); the real `recipient_delivery_held` receipt shape (L3); whether bare-handle mail to a live but finished worker reopens it (R2.4).

### Requirement 11: Closeout

**User Story:** As the foreman, I want a requirement-to-test table and listed deviations, so that I can verify and merge without guessing.

#### Acceptance Criteria

1. The closeout SHALL map every criterion of this document to a test name and file; a criterion without a test states why.
2. The closeout SHALL list every deviation from requirement text, every changed existing test, every tripwire change and every regenerated or deleted generated file.

## Non-Functional Requirements

### Code Architecture and Modularity
- Doorbell decision (trigger, clear, re-ring, spacing) = pure functions over watch state and time, no I/O, unit-tested in `pernix-engine` beside `watch::matches`.
- Doorbell state persisted through the existing watch journal (`crates/pernix-engine/src/journal.rs`); no new store.
- Engine and api spawn nothing (P1 D4). The Orca send lives where Q1 rules.
- No new crate or npm dependency.

### Performance
- R4. Zero added Orca calls on unchanged reader ticks (orca-reader zero-allocation tick test stays green). No polling added: rings are driven by publish, stream end, Orca-change notifications and one timer per outstanding doorbell.
- `--drain` adds no idle cost: it exits.

### Security
- Doorbell text carries no item content (R2.6); Orca's store gets counts only.
- Fixed `--from pernix`; never an agent's handle as sender (F2, F3).
- No real user name, home path, private repo name or token-shaped literal in committed files.

### Reliability
- Orca down, handle churn, daemon restart, lost doorbell: R1.7, R2.5, R3.5, R6.3.
- A failing or hanging `orca` never blocks the daemon (R2.9).

### Usability
- An agent reading the doorbell through `check` sees the complete next command (R2.6).
- `pernix: caught up` tells the agent the drain finished.

## Limits (accepted, stated)

- **L1.** Codex: every Orca wake ends in a sandbox approval prompt and later mail is held (P8, P16). Doorbells to Codex agents are sent like any other and will not work until Codex's sandbox allows `orca` and `pernix` calls. No workaround.
- **L2.** Orca does not check `--from` (F4, P2). A release that enforces it stops every doorbell; events stay safe (R6.3) and the daemon logs the refusal (R3.4).
- **L3.** The real `recipient_delivery_held` receipt shape is unmeasured; fixtures are synthetic (R3.6, R10.6).
- **L4.** OpenCode and antigravity take the wake only at turn end (P9, P10). The doorbell means "drain at your next turn" (item 5).
- **L5.** Antigravity may prompt before running `orca` commands (P10).
- **L6.** Chat agents and plain agent terminals are unverified recipients (NG7). A chat agent without `ORCA_TERMINAL_HANDLE` is a Human caller to Pernix and has no key to ring (F17).
- **L7.** Auto-watched agents that never armed a watch now get woken (R11 of the research). Accepted by the human ("No mute").

## Open questions

1. [x] **Ruling (foreman msg_ec97ecfea9d0, 2026-11-27): S1. pernixd sends through `pernix-orca`, one fixed write site, pinned argv, spawned off the request path (queue only). Amended tripwire fails on a second write site, any other orca verb, any argv element from item content. P4 read-only table and proposal sentence amendments recorded as deviations.** **Q1. Which process sends the doorbell (D6).** Today only `pernix-cli` writes to Orca, in the caller's process (proposal); `crates/pernix-daemon/tests/nospawn.rs` proves pernixd cannot: `engine_and_api_spawn_nothing`, `daemon_dependency_graph_excludes_writer` (no `pernix-cli` in the daemon closure), `daemon_sources_never_name_worker_start`, `daemon_sources_never_name_orca_writes`. pernixd already spawns `orca` for reads only, through `pernix-orca`'s frozen read table (`crates/pernix-orca/src/cli.rs`, P4 R3.1/DD9). Events that must ring come from the UI (K25 Request Changes), merges, the CI recorder and `System`, where no CLI process runs.
   - **S1. pernixd through `pernix-orca`, one fixed write.** `pernix-orca` gains one write type outside the read `Method` table, used only for the doorbell argv (R2.1), spawned by its existing CLI spawner on a dedicated daemon thread. Tripwires: `engine_and_api_spawn_nothing` unchanged; `daemon_dependency_graph_excludes_writer` unchanged; `daemon_sources_never_name_worker_start` unchanged; `daemon_sources_never_name_orca_writes` amended: `orchestration send` joins the verb list and exactly one site (the doorbell module) is allowed, with a test pinning its argv; P4 "read-only method table" and proposal "Orca writes in the caller's process" amended for this one write. Cost: 0.19 s CPU and an 85 MiB child per send (F29). Covers every event source.
   - **S2. pernixd through the socket RPC `orchestration.send`.** No child process. Cost unmeasured (F30) and cannot be measured here (live Orca forbidden). Internal RPC outside the CLI surface and outside the P4 table, a write under the runtime auth token; may change in any Orca release. `daemon_sources_never_name_orca_writes` amended with the RPC name.
   - **S3. pernixd spawns its own `pernix` binary** (hidden command that calls `orca_write`). Tripwires stay green in letter (no `pernix-cli` link), but the daemon still triggers Orca writes; adds a new command (needs the human's OK); doubles process cost per send.
   - **S4. CLI only.** The daemon returns due doorbells in CLI responses and the CLI sends them after its command. All tripwires unchanged. UI, merge, CI recorder and `System` events ring only when some CLI happens to run, so a human Request Changes may never ring. Needs env scrub and cwd change in the child (F2, F3).
   - **Rec: S1.** Smallest change that rings for every event source, uses the measured CLI form (items 1-4), keeps engine and api spawn-free and keeps `pernix-cli` out of the daemon. Plan.md P69 says the foreman rules this at the design gate; the brief asks the human. Requirements are written sender-neutral except R8.
2. [x] **Ruling: O1. Attention notices durable per key, replayed on drain, ring.** **Q2. Attention notices.** Dead-worker `attention` lines go through `Watch::notice` to streaming keys only and are not replayed (assignee-start DV4). With no agent streams, the foreman never sees them. Options: (O1) make notices durable per key until acked, replay them on drain, ring like events; (O2) leave as is: board and `pernix item show` flags still show the dead worker; (O3) ring a doorbell for a notice without making it durable (the drain then shows nothing, so no value). **Rec: O1.** It changes a delivery guarantee, so the human rules.
3. [x] **Ruling: A1. `--agy` kept on the stream; usage error with `--drain`.** **Q3. `--agy` (D5).** Inside Orca, antigravity wakes on mail natively (P10, F13), so `--agy` forwarding is only useful outside Orca, where the caller is the human key. Options: (A1) keep `--agy` on the stream unchanged, refuse it with `--drain`; (A2) remove `--agy`; (A3) keep it and allow it with `--drain`. **Rec: A1** (no removal of a command the human may use, no new behaviour).
4. [x] **Ruling: O1. Child counted outside the daemon budget; design states cost for 1/8/32 keys.** **Q4. K18 budget for the `orca` child.** One send = 0.19 s CPU, 85 MiB peak RSS (F29). K18 targets pernixd at < 0.15 % of a core sustained and < 40 MB RSS. One send per minute alone is 0.33 % of a core; R4 worst case with 8 busy keys is 8 sends per minute. Options: (O1) count the child outside the daemon budget, bounded by R4 and reported in design.md; (O2) hold the daemon budget: a global send cap that delays rings past it; (O3) require S2 (socket RPC) once measured by the human. **Rec: O1.** Sends follow agent turns, not event rate.
5. [x] **Ruling: O1. No refusal of agent streams; manuals carry the rule.** **Q5. Agent streams.** The goal says agents inside Orca never run a stream. A live stream suppresses the doorbell (R1.3), so a forgotten Monitor stream only delays rings until it ends. Options: (O1) no refusal; manuals (M1/M2) carry the rule; (O2) `pernix watch` without `--drain` refuses verified agent callers (exit 2 with a hint to `--drain`). **Rec: O1.** O2 is a new user-visible refusal that breaks today's manuals before M2 lands.
6. [x] **Ruling: confirmed. No standing web grant; ask before any hand-written web edit.** **Q6. Compile-only web arms.** None expected (R9.3). If removing `MailView` or `mail-gap` breaks a hand-written `web/` file found later, the implementer asks before any edit. Confirm no standing grant is wanted.
