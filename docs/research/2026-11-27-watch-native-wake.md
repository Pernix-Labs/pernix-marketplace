# Research: replace the agent-side watcher with Orca native wake

Date 2026-11-27. Orca 1.4.278 (`orca --version`). Claude Code 2.1.332 terminal agent. Task task_f2171bdfb8d7, analysis only, no product code changed.

## Answer

The daemon can wake an agent through Orca mail today, but only by passing a `--from` handle Orca does not check, and one `orca` CLI send costs about 0.2 s of CPU. Recommended option: O4, a doorbell. The daemon sends one small Orca mail per watcher when undelivered events exist and no stream is live. The agent drains with a short `pernix watch --drain` that exits once it has caught up. The cursor, ack, replay and self-exclusion stay as they are today. `pernix watch` stays for humans and for use outside Orca. `--mail` is removed because Orca wakes on mail natively.

## Method

Claims are marked MEASURED (command and output excerpt), DOCUMENTED (source cited) or UNVERIFIED (with the test that would settle it).

Sources: `orca orchestration send|check|inbox|run-create|ask|worker-start --help`, `orca agent list|show|read --help`, `orca bot list --help`, `orca terminal create --help`, `orca skills get orchestration` (cited "orch guide"), `orca skills get orca-cli` (cited "orca-cli skill"), `orca skills get orchestration --reference references/messaging-and-gates.md`, the Orca bundle file `app.asar.unpacked/out/shared/rpc-contract/rpc-params-catalog.generated.js` (read only), `docs/specs/2026-11-22-watch/*`, and the three native-wake patches in `~/Downloads/patches` (commit messages).

Live experiment: I created the scratch Run `run_1548d0534572`, which is bound to my own terminal. I sent mail only to that Run's mailbox and to my own terminal handle, with `--run run_1548d0534572`. I read the mail with my own `check`. No other terminal, worker or Run was read, mailed or changed. To simulate a daemon, every send ran under `cd /; env -i HOME=$HOME PATH=$PATH orca orchestration send ...`.

## Findings

### Sending from a non-agent process (Q1)

- **F1** MEASURED. A process with no `ORCA_TERMINAL_HANDLE` whose cwd is outside an Orca worktree is refused. Output: `no_active_sender_terminal: Could not determine the calling terminal for this orchestration command. Pass --from with your own terminal's handle — another pane's handle would act on its mailbox — or run the command inside a live Orca terminal with ORCA_TERMINAL_HANDLE set.`
- **F2** MEASURED. With `env -i` but cwd inside my worktree, Orca still identified the caller as my Dispatch (`dispatch_run_mismatch: Dispatch ctx_c9d0e7032a3d belongs to Run run_8ea3c934904d, not run_1548d0534572`). Orca infers the sender from the environment or from the cwd's worktree, so pernixd must not run `orca` with a cwd inside an agent's worktree, or it is taken for that agent.
- **F3** MEASURED. A sender identified as a dispatched worker cannot send into another Run, even with `--from` set to its own handle (same `dispatch_run_mismatch`). That refusal covered both `--to run:<id>` and `--to <own handle> --run <id>`.
- **F4** MEASURED. `--from term_00000000-0000-0000-0000-000000000000` (a handle that does not exist) with `--run run_1548d0534572 --to run:run_1548d0534572` was accepted: `{"ok":true,"result":{"messageId":"msg_381d4fc7b857"}}`. The stored row has `from_handle` set to the bogus handle and `sender_pane_key: null`. Orca does not check `--from` against a live terminal for this path. This is the only way I found for a process without a terminal to send.
- **F5** MEASURED. `--to term_87ce…` (my bare handle) with `--run run_1548d0534572` was stored as `to_handle: run:run_1548d0534572` (msg_2df7a4da1ff7). Orca routes a bare handle to the agent's mailbox in that Run. The recipient needs no Task.
- **F6** DOCUMENTED (orca-cli skill, "Messaging agents"). Orca addresses a terminal agent by its terminal handle: "its Orca session ID is refused for sending today". A chat is addressed by `orca_session_id:<id>`. "A one-way message needs no Task or Run". A plain terminal's mailbox is "a live terminal-only mailbox" and delivery "is not durable after that terminal closes".
- **F7** DOCUMENTED (`orca orchestration send --help`). The address forms are `run:<id>`, `dispatch:<id>`, `bot:<name>` and a legacy handle. "A sender in no Run must use run:<id> or dispatch:<id>" applies to group addresses.
- **F8** DOCUMENTED (orch guide line 81, `send --help`). Mail to a finished worker's `dispatch:<id>` "gets it as a follow-up Task" and reopens the worker. pernixd must never send notifications to a `dispatch:` mailbox unless the worker is active.
- **F9** DOCUMENTED (bundle `rpc-params-catalog.generated.js`). A socket RPC `orchestration.send` exists, along with `orchestration.runStop`, which no CLI command exposes. pernix-orca's frozen method table holds read methods only (P4 R3.1/DD9). The proposal says "Orca writes go through the `orca` CLI".
- **F10** UNVERIFIED. I did not test whether a send with no `--run` reaches a bare handle from a process without a terminal (human-started foreman chat, plain terminal agent, dispatched worker). Testing it would have put mail into my coordinator's Run. Test to settle: in a scratch Run, start a scratch worker and a plain scratch agent terminal, then from `cd /; env -i` send `--from <fake> --to <each handle>` with no `--run`, and record the stored `to_handle` and whether each one woke.
- **F11** UNVERIFIED. I did not test whether `--from` accepts a value that is not a `term_` handle, such as `pernix`. Test: the same scratch send with `--from pernix`.

### Agent coverage (Q2)

- **F12** MEASURED. A Claude Code terminal agent mid-turn was woken about 1 s after each send. msg_381d4fc7b857 was created 05:23:50Z and delivered 05:23:51Z, and the note appeared as queued user input inside my running turn. Note text: `You have 1 orchestration message. Run orca orchestration check --run run_1548d0534572 --terminal term_87ce…`. Seven messages in five send rounds produced six notes, all mid-turn.
- **F13** DOCUMENTED (patch e9e3189: "Orca 1.4.272 wakes Claude and OpenCode coordinators once per inbox message"; patch 93247f7: "Measured on Orca 1.4.272 with agy 1.5.16: Orca wakes an idle agy coordinator on every inbox message, including status mail and mail that lands mid-turn"). These were measured by another worker on 1.4.272, not by me.
- **F14** DOCUMENTED (orca-cli skill). A chat "gets the whole message with its sender header". A message too large for a chat gets a note to run `check`. A terminal gets the note only "once the agent's live status shows it takes input (idle or working)". Until then the mail waits unread, and the sender gets a `recipient_delivery_held` warning. "A sleeping terminal agent can't be messaged."
- **F15** DOCUMENTED (orch guide line 81) against MEASURED (F12). The guide says "a working worker gets it when its current turn ends". In my test the mail went to a coordinator Run mailbox, not to `dispatch:`, and the note arrived mid-turn.
- **F16** UNVERIFIED. Codex, Cursor, Grok, Pi, OMP, zcode, muse and opencode2 have not been measured on any version. Neither has a human-started foreman chat receiving mail from a process outside Orca. Test: one scratch worker per agent id from `orca agent installed --json`, each mailed from a `cd /; env -i` process idle and mid-turn, recording whether a note arrived.
- **F17** UNVERIFIED. Whether a chat agent has `ORCA_TERMINAL_HANDLE` and `ORCA_PANE_KEY`, which pernix's claim (P5 R4) needs. If it has neither, a chat is a Human caller to Pernix today, with no watcher key to address. Test: `env | grep ORCA_` from a scratch chat worker.

### K15 and the watcher key (Q3)

- **F18** DOCUMENTED (orca-cli skill line 211). "Handles are runtime-scoped: after an Orca restart or a `terminal_handle_stale` error, re-list". Mail by handle needs the current handle at send time.
- **F19** DOCUMENTED (`docs/specs/2026-11-22-watch/design.md` DW4, DW7). The watcher key already stores pane key, pty id and every handle it has seen. The daemon already recomputes each key's mailboxes (current handle, `run:<id>` where the key's handle coordinates, `dispatch:<id>` of its workers) on every `RUNS|WORKERS|TERMINALS` change. Addressing by mail reuses that map and adds no new tracking. It does not use `orca terminal send`. K15's "no terminal-id tracking" stays true for agents: they never pass a handle. The daemon resolves the address the way it already does for `--mail`.
- **F20** DOCUMENTED (design.md DW4). The human key has no handle, so no mailbox. Native wake cannot reach the human.

### Delivery semantics (Q4)

- **F21** MEASURED. A burst of 3 sends in 0.5 s produced 2 notes (`You have 1 orchestration message`, then `You have 2 orchestration messages`). One `check` returned all 3. Orca coalesces part of a burst, depending on timing. One mail does not guarantee one wake.
- **F22** DOCUMENTED (`check --help`). "A consuming check marks the batch it returns as handled." Mail Pernix sends lands in the agent's own mailbox next to coordinator mail, and the agent's normal `check` reads both. Pernix never consumes (P4 R3.5 holds).
- **F23** DOCUMENTED (`send --help`). `--retry-request <id>` replays an earlier request "instead of repeating it". The request ID is printed on errors (seen in F2: `Orchestration mutation request ID: 1119d1df-…`). A receipt lost to a timeout has no ID yet. pernixd can still dedupe by finding its own message in the next T0 inbox read, which it already does.
- **F24** DOCUMENTED (design.md R5, Q2 ruling). Today an event counts as delivered only when the CLI acks a written line. Replay after re-arm or daemon restart comes from history plus the journal, and is at-least-once only in the kill window. If Orca mail carried the event (O1, O2), "delivered" would mean "Orca stored it". The ack would move from "the agent printed it" to "Orca has it". A terminal that closes before `check` loses the mail (F6), and Pernix cannot tell.
- **F25** DOCUMENTED (F14, design.md R4). Self-exclusion is computed in the daemon before any line or mail exists, so it holds under every option. A sleeping or closed terminal cannot be mailed. Pernix must hold events until the key has a live handle again, which the journal already does for non-streaming keys.

### What the wake carries (Q5)

- **F26** MEASURED. A terminal agent receives only the note (F12). The subject and body arrive through `check`, and `check --json` returned the whole body.
- **F27** MEASURED. A 64 KiB body was accepted and returned whole (65537 chars). A 1 MiB body was refused before sending: `The serialized runtime request exceeds the 1048576-byte local transport limit` with `effectsApplied:false, requestSent:false`.
- **F28** UNVERIFIED. I did not measure the threshold above which a chat gets a `check` note instead of the message. Test: scratch chat worker, bodies of 4, 16 and 64 KiB.

### Cost (Q6)

- **F29** MEASURED. One `orca orchestration send` from `env -i` (`/usr/bin/time -l`): `0.19 real 0.16 user 0.04 sys`, peak RSS `88834048` (85 MiB), 1.6 G instructions. At 1 send per minute that is 0.33 % of a core, above the K18 daemon budget of 0.15 % sustained. The 85 MiB child also exceeds the daemon's 40 MB RSS target while it runs.
- **F30** UNVERIFIED. I did not measure the cost of the `orchestration.send` socket RPC (F9), to avoid handling the runtime auth token. Test: a scratch binary on `pernix-orca`'s `Client::call_raw` sending to a scratch Run, timed.
- **F31** DOCUMENTED (design.md "Error Handling" row "Orca down"). Today, Orca down means no mail lines while events still flow. Under daemon-sent mail, Orca down means no wake at all. Orca's own wake is also down then, so agents lose nothing Orca would have given them. Pending events stay in the journal.
- **F32** DOCUMENTED (`docs/specs/2026-11-22-watch/design.md` DW8). Today `--mail` adds 0 Orca calls. Every daemon-sent wake adds one Orca write plus the existing T0 inbox read.

## Options (Q7)

### O1. Daemon sends each event in mail, `pernix watch` removed

- Removed: the `pernix watch` CLI, the Monitor arm and re-arm, `--mail`, `--agy`, the arm-watch reminder.
- Kept: subscriptions, auto-watch, self-exclusion, watcher keys, the journal, the UI SSE.
- Risks: **R1** it depends on the unchecked `--from` (F4), and Orca may enforce it in any release. **R2** "delivered" becomes "stored in Orca", so mail to a closed terminal is lost silently (F6, F24). **R3** it costs 0.2 s of CPU per send over the CLI (F29). **R4** the human and every process outside Orca lose watch entirely (F20). **R5** the daemon would write to Orca for the first time, against the proposal's "Orca writes go through the CLI in the caller's process". **R6** coverage of agents beyond Claude, OpenCode and agy is unknown (F16).
- Spec size: L. It needs a new outbox, addressing, batching and Orca outage handling, the removal of the CLI, the route and parity rows, and manual rewrites.

### O2. Daemon sends each event in mail, `pernix watch` kept as fallback

- Removed: Monitor duty for Orca agents, `--mail`.
- Kept: `pernix watch` for the human, for non-Orca use and for `--agy` outside Orca.
- Risks: R1, R2, R3, R5 and R6 from O1. **R7** two delivery paths with two definitions of "delivered" for the same key, so an agent that also arms a watch gets each event twice unless the daemon picks one path per key.
- Spec size: M-L.

### O3. Keep today

- Removed: nothing, except that `--mail` should go anyway because it doubles Orca's wake (F13, and the P68 probe).
- Kept: everything.
- Risks: **R8** agents without a Monitor-like tool hear nothing, and the 30-minute re-arm duty stays. This misses the human's aim.
- Spec size: S (remove `--mail`, its tests and its help text).

### O4. Doorbell mail plus `pernix watch --drain` (recommended)

When a watcher key has deliverable events, no live stream and no doorbell outstanding, the daemon sends one mail to the key's current mailbox (F19). The subject is `pernix: <n> new events` and the body is one line: `run: pernix watch --drain`. The agent runs `--drain`, which arms, replays exactly as a re-arm does, acks, prints `pernix: caught up` and exits. Acking up to head clears the doorbell. Events that arrive while a doorbell is outstanding send nothing more. A key that never drains gets one doorbell, then a single re-ring after a period the spec fixes.

- Removed: the Monitor arm and the 30-minute re-arm for Orca agents, `--mail`, and `--agy` inside Orca (agy wakes natively, F13).
- Kept: cursor, ack-after-write, replay, self-exclusion, the Q2 kill window, coalescing per burst, the stream route, the human watch, the non-Orca watch.
- Why it beats O1 and O2: the delivery guarantee does not change (F24), because Orca mail is only a doorbell. If a doorbell is lost (closed terminal, Orca restart), the next arm still replays everything. There is one send per drain cycle rather than per event, so the CPU cost of R3 is bounded by agent turns, not event rate. The body is tiny, far under every limit (F27, F28). It avoids R7 because a live stream suppresses the doorbell.
- Risks: R1, and R5 in its smaller form (the daemon still writes to Orca). R6 stays. **R9** the drain adds one extra command per wake, and an agent that ignores doorbells hears nothing more after the re-ring. **R10** if the cwd is wrong, the sender is taken for the agent (F2), so pernixd must spawn `orca` from its data dir. **R11** wake noise: auto-watched agents that never armed a watch now get woken, so a per-key mute is needed.
- Spec size: S-M. It needs a doorbell flag and a re-ring time in the watch journal, an Orca send in the daemon (CLI spawn with fixed `--from`, cwd in the data dir, dedupe via T0 inbox), and `--drain` on the CLI. Tests use the fake `orca` persona.

Recommendation: O4. Before it ships, run F10 and F11 to settle the addressing and the `--from` value, and ask Orca for a supported sender identity for non-terminal processes to retire R1.

## Product-visible changes for the human to decide

- **D1** Remove `pernix watch --mail` and `--mail-types` (every option except none). Orca already wakes on mail.
- **D2** Add `pernix watch --drain` (O4).
- **D3** Change the guarantee: an Orca agent with no live watch is woken by Orca mail. Today it hears nothing until it arms (O1, O2, O4).
- **D4** Add a per-key mute (for example `pernix watch --mute` or `--unmute`), because auto-watch now causes wakes (O4, O1, O2).
- **D5** `--agy` becomes for use outside Orca only, or is removed (O1, O4).
- **D6** Architecture: pernixd writes to Orca, sending mail as a fixed `--from`. Today only the CLI writes, in the caller's process (O1, O2, O4).
- **D7** The human watch has no native wake and stays a `pernix watch` stream (every option).

## Impact on other specs (Q8)

- **assignee-start** (branch `avataraps/spec-assignee-start`, head e779d47, in review). Start-request lines reach the foreman only through its watch (requirements R3.7). Attention lines go through `Watch::notice` to streaming watchers only and are not replayed (closeout DV4). Under O4 an attention notice for a key with no live stream is lost and rings no doorbell. The follow-up spec must make notices durable or ring for them. No change is needed on the branch now. The branch's CLI-side `orca` spawn helper in `crates/pernix-cli/src/orca_write.rs` lives in the CLI, so the daemon needs its own spawn path.
- **spec-engine** (P12, planned). DAG events (materialize, dispose) reach the foreman through watch. P12 should not assume the foreman has a live stream. Under O4 its events ring the foreman's doorbell with no P12 change.
- **M1 plugin-hooks-skill**. The arm-watch reminder hook becomes "on a `pernix:` doorbell, run `pernix watch --drain`". The SessionStart reminder can drop to one line or go away.
- **M2 manuals-on-board**. Remove the Monitor arm and re-arm prose, the `--mail` line handling and `--agy` forwarding from the foreman and coordinator manuals for Claude, OpenCode and agy. This matches what patches e9e3189 and 93247f7 did for orca-spec-workflow.

## Residue

The scratch Run `run_1548d0534572` stays listed and bound to my terminal, with 0 tasks and 0 workers. Every probe message in it was read with my own `check`, and `check --peek` returns `[]`. Orca has no CLI command to delete or stop a Run (`orca orchestration --help`). `orchestration.runStop` exists only as an RPC (F9), which I did not call. The scratch 64 KiB file was deleted.

## UNVERIFIED count

6 claims: F10, F11, F16, F17, F28, F30. Risk R6 rests on F16.
