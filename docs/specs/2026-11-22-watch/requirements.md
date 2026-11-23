---
status: approved
createdAt: 2026-11-22T15:00:04Z
updatedAt: 2026-11-22T15:20:13Z
approvedAt: 2026-11-22T15:03:29Z
---

# Requirements: watch

**Spec ID:** 2026-11-22-watch
**Author:** architect worker, task_7ac62a4f2fdd

## Introduction

Breakdown row P7 of Pernix (`proposal.md` §4). Adds `pernix watch`: long-running CLI process, one stdout line per event on a watched item made by someone else, plus the caller's Orca orchestration mail lines, plus `--agy` forwarding. Daemon side: subscriptions (item, thread, board query), auto-watch, self-exclusion, durable per-watcher cursor keyed on event identity, CLI stream route on the CLI listener. Starts with a read-only probe of Orca `orchestration.inbox`. One PR in `crates/pernix-engine`, `crates/pernix-api`, `crates/pernix-cli` (plus `crates/pernix-orca` inbox row fields, R1.4). Merges and passes tests alone.

## Alignment with Product Vision

- K15: watch, self-exclusion, auto-watch on create and update (attachments, comments, threads), no `orca terminal send`.
- K14: stream route gets a CLI command; parity test updated.
- K18: allocation budget per delivered event and per idle second, measured and asserted; idle watch near zero CPU.
- K25, design 14 notes: Request Changes notifies watchers of the item with the read command `pernix item notes <id> <file>`.
- Proposal §1.9: no polling, durable cursor, re-arm and daemon restart replay, heartbeats never wake, mail read over the socket replaces the inbox poll (~4 % of a core per watcher, plan Candidates), `--agy`, subscriptions keyed through the four-identity resolver (AR §6.1).
- WM §1.12: foreman watches by query (project or repo); events coalesce per item; no self-notification.
- Merged contracts: P4 R3.5 (inbox read is non-consuming only), P4 NG3 (mail semantics and probe are P7); P5 R3 (events carry identity, channel, audience; `seq` never an identity), P5 DE5 and D4 (durable cursors key on full identity), P5 R7.2 (additive change keeps `protocol`); P6 design §P7 (`pernix watch` joins `FORMS`, `GET /api/events` exemption removed), P6 R15 exit table, DC7 (programs resolved on `PATH` only).

## Goals

- **G1.** Probe answers for `orchestration.inbox` recorded in design.md before mail lines are designed.
- **G2.** An armed watcher receives every event on its watch set made by another actor, exactly once across disconnects, re-arms and daemon restarts (kill window per Q2).
- **G3.** Auto-watch subscribes agents to items they create, change or are assigned to, keyed on an identity that survives Orca handle churn.
- **G4.** Stdout carries one line per event, mail message or connection state change, in a stable format documented in design.md, and one JSON document per line with `--json`.
- **G5.** Mail addressed to the watcher's terminal produces mail lines with no Orca call beyond the reader's existing T0 inbox read, no mail consumed, no `orca` spawned.
- **G6.** `--agy` forwards each line to the caller's Antigravity conversation.
- **G7.** CLI stream route on the CLI listener is in `ROUTES`, has `pernix watch` as its form, and the parity test passes with the `GET /api/events` exemption removed.
- **G8.** Allocations per delivered event and per idle second have budgets in design.md, measured and asserted by tests; idle watch CPU and RSS meet R11 targets.

## Non-goals

- **NG1.** SessionStart arm-watch reminder hook. M1.
- **NG2.** "Not listening" liveness on the board, dead-watcher warnings. P11 / W4.
- **NG3.** Service install, daemon auto-start, data-dir platform paths. P8.
- **NG4.** Release, bootstrap, `PERNIX_BIN`. P9.
- **NG5.** `pernix item start` running `worker-start`; acting on `start-request` lines. P11. Watch only prints them.
- **NG6.** Changes under `web/` beyond `cargo xtask gen-ts` output. W2 owns `web/`.
- **NG7.** Ask-answer lines (`answer <id>`, `ask --resume` probes). Needs an `orca` spawn per pending ask (AR R3), forbidden here; Orca already wakes the asker on answer.
- **NG8.** Mail acknowledgement. Agent keeps `orca orchestration check --ack`. Pernix never consumes mail (P4 R3.5).
- **NG9.** Derived-flag events (blocker resolved on an item's dependency, flag changes). Not history events, no identity. The blocker item's own `status` event reaches item and board watchers.
- **NG10.** Store `report` events (`ForeignEdit`, `LateForSealed`, `Tampered`, `MergeKeptBoth`). Not history, no identity to key a cursor; screen 12 and the board show them.
- **NG11.** `--types` event filter, `unwatch`, UI for subscriptions. Not in scope rows; Done and Abandoned items stop producing events.
- **NG12.** `orca terminal send` delivery. Dropped (K15, proposal decided-by-default 16).

## Definitions

- **Event.** P5 `EventView`: identity, `pos`, `boot`, `at`, actor, channel, kind, summary, detail.
- **Event identity.** (item id, idem key `k`, group index), P5 R3.2. Same on every clone. History `seq` and log `pos` are never identities.
- **Watcher key.** Durable identity of a watcher. Agent: a record holding pane key, pty id and every handle seen for that terminal, matched in AR §6.1 order (pane key, then pty id, then handle). Human: one fixed key.
- **Arm.** One `pernix watch` process opening the stream. **Re-arm.** A later arm resolving to the same watcher key.
- **Watch set.** Per watcher key: subscribed items, subscribed threads (item id, thread id), at most one board query (project and/or repo filter, P5 R2.6 semantics). Each subscription has a start time.
- **Delivered.** Daemon has the CLI's ack for the line (R5.3).
- **Watch state.** Watch sets, delivered records and watcher keys, stored in the data dir, never committed.
- **Mail.** An `orchestration.inbox` row addressed (`to_handle`) to the watcher's current handle.

## Requirements

### Requirement 1: Inbox probe

**User Story:** As the architect, I want facts on `orchestration.inbox` before designing mail lines, so that mail lines rest on measured behaviour, not guesses.

#### Acceptance Criteria

1. WHEN the probe runs THEN it SHALL call only methods in the P4 method table through `pernix-orca` (`Method` enum or `Method::from_name`), SHALL NOT call any mail-consuming or acknowledging method or argv (`orchestration.check`, `--ack`, take, markRead), SHALL NOT spawn `orca`, and SHALL send no mail.
2. WHEN the probe finishes THEN design.md SHALL record, with Orca version and date: (a) whether rows cover every recipient or only some; (b) whether params beyond `limit:10` (larger limit, paging, since-sequence) are accepted; (c) meaning of `read` and whether it flips on `check --ack`; (d) message types seen, incl. heartbeat; (e) whether replies and ask answers appear; (f) burst size at which `limit:10` drops rows between two T0 reads at the shortest band (2 s).
3. WHEN probe output is written to the repo THEN it SHALL pass the P4 sanitizer and denylist (no real handle, id, subject, body or path).
4. IF the inbox row type lacks a field mail lines need (`subject`, `read`, per probe) THEN `pernix-orca` `Message` SHALL gain it as an optional field with shape-table entry and fixture update, and the zero-allocation unchanged-tick test SHALL stay green.
5. IF the probe shows mail for a recipient cannot be read without a non-table method, a consuming call or an `orca` spawn THEN mail lines (R7) SHALL be dropped from this spec and the gap reported to the coordinator before design.md goes to review.

### Requirement 2: Watcher identity and arming

**User Story:** As an agent, I want my watch tied to my terminal identity, not to a handle that changes on Orca restart, so that my subscriptions and cursor survive restarts.

#### Acceptance Criteria

1. WHEN `pernix watch` arms THEN it SHALL send the terminal claim exactly like every P6 command, and the daemon SHALL verify it with P5 R4 rules (claim rules a/b, peer classification, `read_now` once). IF verification refuses THEN the CLI SHALL print the P6 `not-verified` line and exit with its P6 R15 code; no stream SHALL open.
2. WHEN a verified agent arms THEN the daemon SHALL resolve its watcher key from the verified terminal row in AR §6.1 order (pane key, then pty id, then handle); a match SHALL inherit the stored watch set and delivered records and SHALL add the current handle to the key's handle set; no match SHALL create a new key.
3. WHEN a claim-less caller classified `Human` (P5 R4.9) arms THEN the watcher key SHALL be the human key.
4. WHEN an arm resolves to a watcher key that already has a live stream THEN the daemon SHALL close the older stream after it writes one `pernix:` line naming the replacement, and that CLI SHALL exit with a code design.md fixes; at most one live stream per watcher key.
5. WHEN two agents in different terminals arm THEN their watcher keys SHALL differ, including after Orca reuses a handle string for another terminal (match order prefers pane key and pty id).

### Requirement 3: Watch set and auto-watch

**User Story:** As an agent or the foreman, I want to be subscribed to what I work on without asking, and to add items, threads or a board query explicitly, so that I hear every change that concerns me.

#### Acceptance Criteria

1. WHEN a command by a verified agent actor is accepted (create, any `CommandKind`, uploads that end in an attachment command) THEN the engine SHALL add the item to that actor's watch set, keyed by the watcher key resolved from the verified row, unless already present.
2. WHEN a command sets an agent as assignee or starts an assignment for it (`Assignee`, `AssignmentStarted`) THEN the engine SHALL add the item to the assignee's watch set, keyed by the assignee's handle resolved to a watcher key against the current terminal snapshot (new key when unresolved).
3. WHEN an item is auto-watched under Q1 "asked on" THEN the rule SHALL follow the Q1 ruling. Until ruled, R3.1 and R3.2 are the only auto-watch rules.
4. WHEN `pernix watch` arms with item or thread arguments (flag spelling in design.md) THEN those SHALL be added to the watch set; a thread subscription SHALL match only `thread-open`, `thread-post` and `thread-state` events of that thread.
5. WHEN `pernix watch` arms with a board query THEN it SHALL replace the key's stored board query; the query SHALL match every event on any item whose board entry matches the filter at event time, including `created`.
6. WHEN `pernix watch` arms with no subscription arguments THEN the stored watch set SHALL apply unchanged.
7. Human and System actors SHALL NOT be auto-subscribed. A human watch set changes only through R3.4 and R3.5.
8. WHEN a subscription is added THEN its start time SHALL be recorded; events on that subscription with `at` before the start SHALL NOT be delivered, later ones SHALL, whether or not a stream was live then.
9. WHEN a command fails or is rejected THEN no subscription SHALL be added.
10. WHEN the daemon restarts THEN every watch set SHALL load unchanged from watch state.

### Requirement 4: Self-exclusion and audience

**User Story:** As an agent, I want never to be woken by my own changes, so that my watch only carries news.

#### Acceptance Criteria

1. WHEN an event's actor is an agent whose handle is in the watcher key's handle set THEN that event SHALL NOT be delivered to that watcher, including on replay.
2. WHEN the watcher is the human key AND the event actor is `Human` THEN the event SHALL NOT be delivered.
3. Events by `System` SHALL be delivered to every matching watcher.
4. Draft-note events (P5 R3.9 audience author-only) SHALL NOT be delivered by any watch (only their author could see them, and R4.1/R4.2 exclude the author).
5. Self-excluded events SHALL count as handled for the cursor, so a re-arm never replays them.

### Requirement 5: Durable cursor and replay

**User Story:** As an agent re-armed after the Monitor 30-minute limit, a crash or a daemon restart, I want exactly what I missed, so that no change is lost and none repeats.

#### Acceptance Criteria

1. WHEN a watcher arms THEN the stream SHALL first deliver every event that matches its watch set (R3.8), passes R4, and is not delivered, ordered by `at` then file order per item (P5 R3.3), then stream live events.
2. Cursor and delivered records SHALL key on event identity (P5 R3.2) and Orca message id for mail. History `seq`, log `pos` and `boot` SHALL NOT appear in watch state, in lines, or in ack messages as a cursor.
3. WHEN the CLI has written and flushed a line (and for `--agy` finished R8.3) THEN it SHALL ack that line's identity to the daemon; only acked identities SHALL count as delivered.
4. WHEN events arrive by merge (P5 R3.1, other clone or machine) THEN they SHALL be delivered like local events; an identity SHALL be delivered once per watcher key even if it appears on two clones of the same repo.
5. WHEN the daemon restarts THEN replay SHALL come from item history on disk and watch state, not from the in-memory ring; un-acked events from before the restart SHALL be delivered after it.
6. WHEN the stream drops and the CLI reconnects in the same process THEN it SHALL resume without duplicating acked lines and without missing un-acked ones.
7. IF the CLI process is killed after writing a line and before its ack reaches the daemon THEN behaviour SHALL follow the Q2 ruling; design.md SHALL bound the number of lines in that window.
8. WHEN watch state is written THEN a crash at any point SHALL leave it loadable, losing at most acks whose lines then replay (never marking an un-written line delivered).
9. IF watch state is unreadable at start THEN the daemon SHALL keep serving, start empty, and each watcher's first arm SHALL print one `pernix:` line saying its watch state was reset.
10. Watch state size SHALL be bounded; design.md SHALL state retention for delivered records of Done and Abandoned items and for watcher keys unused for a period it fixes.

### Requirement 6: Output lines

**User Story:** As the Claude Code `Monitor` tool, OpenCode `monitor` or agy, I want one stable line per event, so that each line wakes the agent with what it needs to act.

#### Acceptance Criteria

1. WHEN an event is delivered THEN stdout SHALL get exactly one line holding item id, kind (P5 kind table name), actor, thread id for thread kinds, and summary (<= 200 chars, CR, LF, TAB as one space). Exact grammar SHALL be in design.md and `pernix watch --help`.
2. WHEN a `changes-requested` event is delivered THEN its line SHALL end with the read command from the event detail (`pernix item notes <id> <file>`, design 14).
3. WHEN mail is delivered THEN the line SHALL be `mail <type> <message_id> from=<handle> <subject>`, the inbox-watch.sh format, so existing manuals keep working.
4. Stdout SHALL carry only event lines, mail lines and `pernix:` lines (R10). Keepalives SHALL never print. Diagnostics SHALL go to stderr.
5. WHEN events of one command, or events arriving within a coalescing window design.md fixes, are delivered THEN their lines SHALL be written in one write per item burst; each event still has its own line.
6. WHEN `--json` is set THEN each line SHALL be one JSON document of a wire type in `pernix-model::wire` with a discriminator for event, mail and state lines; event documents SHALL carry the event identity; TS types SHALL be generated by `cargo xtask gen-ts`.
7. Line formats SHALL be golden-tested; a format change SHALL be a `protocol` change (P5 R7.2).

### Requirement 7: Mail lines

**User Story:** As an Orca agent, I want my orchestration mail to wake me through my watch, so that I stop running a 4 %-of-a-core inbox poll.

#### Acceptance Criteria

1. WHEN `pernix watch` arms with the mail option (flag in design.md) THEN mail addressed to the watcher's current handle SHALL produce mail lines; without it none.
2. Mail lines SHALL come from the reader's existing T0 `orchestration.inbox` read: no new Orca method call, no consuming call, no `orca` spawn (P4 R3.5, G5).
3. Heartbeat messages SHALL never print. A type filter SHALL default to every type except heartbeat; design.md names the flag.
4. WHEN mail is delivered THEN it SHALL be delivered once per message id per watcher key across re-arms and daemon restarts (R5.2).
5. WHEN a watcher arms THEN mail already in the inbox SHALL be printed only if the probe (R1.2 c) shows it is not acked; design.md states the rule from probe facts.
6. IF the daemon cannot prove no mail row was skipped between two inbox reads (R1.2 f) THEN every mail watcher SHALL get one `pernix: mail may be missed; run orca orchestration check` line per gap.
7. IF the caller is the human key THEN the mail option SHALL be a usage error (exit `usage`), since the human has no handle.
8. design.md SHALL state mail line latency (inbox read band while a mail watcher is live, P4 R6.4) and the Orca-side cost it adds.

### Requirement 8: `--agy`

**User Story:** As an Antigravity agent, I want each watch line sent into my conversation, so that I am woken without the `orca-inbox-tail` shell wrapper.

#### Acceptance Criteria

1. WHEN `--agy` is set AND `ANTIGRAVITY_CONVERSATION_ID` is unset or not `[A-Za-z0-9_-]{1,128}` THEN the CLI SHALL exit `usage` before connecting.
2. WHEN a line is produced with `--agy` THEN the CLI SHALL run `agy agentapi send-message "$ANTIGRAVITY_CONVERSATION_ID" "<line>"`, `agy` resolved on `PATH` only (P6 DC7), and SHALL also write the line to stdout.
3. IF a send fails THEN the CLI SHALL log one stderr line and retry within a bound design.md fixes; after the bound the line counts as delivered (orca-inbox-tail behaviour: a failed send does not stop the watch).
4. `--agy` with `--json` SHALL send the JSON line.

### Requirement 9: Stream route and parity

**User Story:** As the platform, I want the watch stream as a real route on the CLI listener, so that K14 parity and the route table stay true.

#### Acceptance Criteria

1. WHEN `pernix watch` runs THEN it SHALL stream from the daemon over the CLI listener with the CLI token (P6 transport); the UI listener SHALL NOT serve the watch stream.
2. WHEN the route table is read THEN every route P7 adds (stream, ack if separate) SHALL be a `ROUTES` row with its listener, and `pernix watch` SHALL be its `FORMS` row.
3. WHEN the parity test runs THEN the UI-only set SHALL equal exactly `{POST /api/session}` (P6 design §P7 removes the `GET /api/events` exemption).
4. WHEN UI SSE runs THEN P5 R3.5-R3.9 behaviour (replay by position, `resync`, keepalive, audience) SHALL be unchanged.
5. WHEN routes are added THEN `protocol` SHALL stay `1` if every change is additive (P5 R7.2), else bump; design.md states which.
6. WHEN wire types change THEN `cargo xtask gen-ts` output SHALL be committed and the TS drift test green; the PR body SHALL list every regenerated `web/src/api/` file.

### Requirement 10: Connection lifecycle and exit

**User Story:** As an agent, I want my watch to ride out daemon outages and tell me once when it is deaf, so that I know whether silence means nothing happened.

#### Acceptance Criteria

1. IF the daemon is unreachable at arm or the stream drops THEN the CLI SHALL print `pernix: daemon unavailable: <reason>` once per outage and reconnect with backoff 2 s doubling to 60 s; on reconnect it SHALL print `pernix: daemon ok` and replay per R5.
2. IF `/healthz` reports another `protocol` or `app != "pernix"` THEN the CLI SHALL print one `pernix:` line naming both versions and exit `protocol` (P6 R15), so a re-arm runs the new binary.
3. WHEN SIGTERM, SIGINT or SIGHUP (Windows ctrl events) arrives THEN the CLI SHALL finish the line being written, send pending acks within a bound design.md fixes, and exit with a code design.md fixes.
4. IF stdout is closed (EPIPE) THEN the CLI SHALL exit without acking the unwritten line.
5. WHEN usage is invalid THEN the CLI SHALL exit `usage` before connecting.

### Requirement 11: Performance (K18)

**User Story:** As the human, I want a watch per agent to cost close to nothing, so that ten watchers do not cost what one inbox poll costs today.

#### Acceptance Criteria

1. design.md SHALL state allocation budgets, with the reason for each allocation, for: daemon per delivered event per watcher (filter, frame, write); daemon per event with N watchers (N = 1, 8, 32), frame encoded once and shared (P5 R3.4); CLI per delivered event (read, format, write, ack); daemon and CLI per idle second.
2. WHEN `alloc.rs` tests run (counting allocator, as P2-P6) THEN they SHALL assert every R11.1 budget; release figures SHALL be measured on this host and recorded in design.md as a record-only amendment.
3. WHEN a watch is idle THEN the CLI SHALL have no timer wakeups beyond the stream keepalive design.md fixes, and SHALL allocate nothing per idle second; the daemon SHALL allocate nothing per idle second per watcher.
4. Targets per idle watcher (AR §6): CPU < 0.01 % of a core over a 60 s window, CLI RSS < 5 MB. A release test SHALL measure both on this host (process CPU time, max RSS) and assert them; debug asserts 10x.
5. WHEN events are published THEN watch fan-out SHALL NOT delay command handling or UI streams; a stalled watcher SHALL be disconnected per a bound design.md fixes and replay on re-arm (R5).
6. WHEN mail lines are on THEN they SHALL add zero Orca calls and zero allocations per unchanged reader tick (P4 zero-allocation test stays green).

### Requirement 12: Tests

**User Story:** As the foreman, I want every watch rule proven by hermetic tests, so that the PR merges on local evidence.

#### Acceptance Criteria

1. WHEN tests run THEN they SHALL use an in-process daemon, scratch HOME and data dir, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`, P4 fake runtime for terminals and inbox, fake `agy` via the P6 `fake-tool` persona on a scratch `PATH`, loopback ephemeral ports; never the live Orca socket, real `orca`, `agy`, `claude`, `opencode` or `gh`.
2. WHEN tests cover watch THEN they SHALL include: self-exclusion (own command, subagent same handle, human UI change to human watch); auto-watch on create, each command kind class, upload attachment, assignment; thread and board subscriptions incl. `created` under a board query; subscription start time; replay after CLI kill, re-arm, stream drop, and daemon restart with nothing missed and nothing twice outside the Q2 window; merge-arrived events delivered once across two clones; handle churn (same pane key, new handle) keeps set and cursor and self-excludes old-handle events; handle reuse by another terminal does not leak a set; one live stream per key; draft notes never printed; `changes-requested` line carries the read command; mail lines from fake inbox rows, heartbeat suppressed, once per id across restart, gap line; `--agy` send argv via fake `agy`, invalid conversation id, failed send; outage and recovery lines; protocol mismatch exit; signals; `--json` lines decode to wire types; golden line formats; parity; R11 alloc and idle tests.
3. WHEN the probe (R1) runs THEN it SHALL be a manual step on the human's Mac recorded in design.md, not a test; tests SHALL use only sanitized fixtures.

## Non-Functional Requirements

### Code Architecture and Modularity
- Watch-set matching, self-exclusion and replay selection are pure functions over (event, watch state) with no I/O, unit-tested in `pernix-engine`.
- Watch state I/O in one engine module; stream and ack handlers in `pernix-api`; line formatting and `--agy` in `pernix-cli`.
- CLI links `pernix-model` only, never `pernix-api` (P1 D1).
- New dependencies only with a P1 pin row and reason (K18).

### Performance
- R11. No polling of daemon, files or Orca by the CLI.

### Security
- Stream served only on the owner-only CLI listener with the CLI token. Watch state files owner-only (0600, owner-only DACL).
- No mail body is read into lines (subject only). Probe output and fixtures sanitized (P4 denylist).
- No real user name, home path, private repo name or token-shaped literal in committed files.

### Reliability
- Daemon restart, Orca restart (handle churn), CLI kill, stream drop: R5. Watch state crash-safe (R5.8).
- A slow or stalled watcher never blocks commands, UI streams or other watchers (R11.5).

### Usability
- `pernix watch --help` documents every line form and flag.
- Lines readable by an agent without docs: item id, kind, who, what, and the command to read notes when relevant.

## Open questions

1. [x] **Ruling Q1 = b (foreman 2026-11-22T15:03:29Z): a post or changes-requested subscribes the item's current assignee and the agents with an open review or QA on it. No @mentions (model and product change).** **Q1. "Asked on" auto-watch.** Brief: an actor is auto-watched on items it is assigned to, authored, or "was asked on". Posts carry no addressee (P2 `Post`), so "asked on" has no data today. Options: (a) no extra rule: posting, opening a review or QA, and assignment already subscribe via R3.1-R3.2; (b) new rule: a post or `changes-requested` on an item subscribes the item's current assignee and its open review/QA agents; (c) mentions: a post body naming a handle (`@term_…`) subscribes that handle (new parse rule, P2 change). Recommended: (b), no model change, covers Request Changes reaching the assignee who never touched the doc.
2. [x] **Ruling Q2 = a (foreman 2026-11-22T15:03:29Z): at-least-once only at the kill-between-write-and-ack boundary; event identity on every line so a consumer can drop the repeat; stated in the documented line format.** **Q2. Kill window.** A CLI killed (SIGKILL, Monitor kill) after writing a line and before the daemon gets its ack cannot be exactly-once: the daemon cannot know the line was printed. Options: (a) at-least-once at that boundary: the line repeats on re-arm, never missed; lines carry the event identity so a reader can tell; (b) at-most-once: ack before write, the line may be lost. Recommended: (a). Clean exit, SIGTERM, stream drop and daemon restart stay exactly-once.
3. [x] **Ruling Q3 = a (foreman 2026-11-22T15:03:29Z): one manual probe by the design architect through the P4 read-only method table only, never check, ack, reply, send or any method outside the table, never spawn orca; output sanitized before commit, raw capture deleted; the only live-Orca step; no test connects to the live socket.** **Q3. Probe on the live socket.** R1 needs reads of the live Orca socket on the human's Mac (read-only, table methods only, sanitized output), like the P4 fixture recorder. Standing rules forbid tests on the live socket. Options: (a) the design architect runs the probe with the P4 `record-orca-fixtures` bin plus a timed repeat of `orchestration.inbox`, before design.md is written; (b) the human runs it; (c) skip the probe, design mail lines from the 1.4.259 fixture only. Recommended: (a).
