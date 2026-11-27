# Probes: Orca native wake for the O4 doorbell

Date 2026-11-27. Orca 1.4.278. Task task_5c869e63e360. Measurement only, no product code changed.

This report settles the UNVERIFIED claims F10, F11, F16 and F17 of `.orca-spec-foreman/pernix/research/watch-native-wake.md` (claude-marketplace repo) as far as this machine allows. F28 and F30 stay UNVERIFIED (P14).

## Method

All probes ran inside one scratch Run, `run_1007137087ad`, created by this worker. Workers were started with `orca orchestration worker-start --environment local --run run_1007137087ad --worktree current --agent <id>` with no `--model`, at most three alive at once. Every one was stopped and released after its test. `orca orchestration worker-list --run run_1007137087ad` ends with seven dispatches, all `stopped` and `released`.

Every probe mail was sent from a process outside any Orca terminal: `cd /; env -i HOME="$HOME" PATH="$PATH" orca orchestration send ...`. Mail went only to workers of the scratch Run, to the scratch Run mailbox, or to handles that do not exist.

Each worker got a trivial spec. It prints its `ORCA_` environment, waits idle for mail, reports the exact wake text, then runs a foreground `sleep 90` so that a second mail lands mid-turn. Timing comes from the stored `created_at` and `delivered_at` of each message (`orca orchestration inbox --run run_1007137087ad --full --json`) and from `orca orchestration worker-read`.

`orca agent installed --json` lists four agent ids: `claude`, `codex`, `opencode` and `antigravity`. Every worker started with `"mode":"terminal"`, because the worker mode follows the user's setting for new agent tabs and has no flag.

## Agent table

| Agent id | Idle wake | Mid-turn wake | Wake text | ORCA_TERMINAL_HANDLE / ORCA_PANE_KEY |
| --- | --- | --- | --- | --- |
| claude | Yes. Sent 09:24:31, reported 09:24:35 (P7). | Yes, inside the running turn (P7). | `` You have 1 orchestration message. Run `orca orchestration check --terminal term_77746a2f-…`. `` | Both set (P12). |
| codex | Yes. Sent 09:28:01, note shown as user input (P8). | Not measured. Every wake made Codex run `orca … check`, which its sandbox blocks, and it stopped at an approval prompt. Mail sent then was held (P8). | Same form as claude, own handle. | Both set (P12). |
| opencode | Yes. Sent 09:25:31, reported 09:25:34 (P9). | Delivered 09:25:42 during `sleep 90`, surfaced only as a new turn after the sleep (P9). | Same form as claude, own handle. | Both set (P12). |
| antigravity | Yes. Sent 09:28:01, note shown as user input (P10). | Not cleanly measured. It ran `sleep 90` as a background task and ended its turn, so the 09:28:50 mail arrived as a new turn (P10). | Same form as claude, own handle. | Both set (P12). |

Counts: 4 agents woken while idle, 0 not woken, 0 not testable. Mid-turn: 1 woken inside the turn (claude), 1 woken at turn end (opencode), 2 not measured (codex, antigravity).

## Findings

### Addressing and sender identity (F10, F11)

- **P1** MEASURED. A bare handle of a live dispatched worker needs no `--run` from a process outside Orca. `send --from term_00000000-0000-0000-0000-000000000000 --to term_77746a2f-…` with no `--run` returned `{"ok":true,"result":{"messageId":"msg_1b915e3a8f20"}}` and was stored with `to_handle: dispatch:ctx_9873b51e302f`, `sender_pane_key: null`. The same routing held for opencode, codex and antigravity workers (`to_handle: dispatch:ctx_…` each time).
- **P2** MEASURED. `--from` accepts any non-empty string. `--from pernix` (msg_3084f82819ee, msg_dbf6add9115b) and `--from "pernix daemon"` (msg_17a6f1f6cde2) were accepted and stored verbatim as `from_handle`. The recipient sees that value as the sender.
- **P3** MEASURED. These forms are refused from a process outside Orca:
  - No `--from`: `no_active_sender_terminal: Could not determine the calling terminal for this orchestration command.`
  - `--from ""`: `invalid_argument: Missing value for --from`.
  - `--from pernix` with no `--to`: `run_required: No recipient or active Dispatch Run could be resolved. No effects were applied.`
  - `--to term_11111111-…` (never existed): `terminal_not_found: Terminal term_11111111-… has no live pane or durable Run/Dispatch mailbox.`
  - `--to orca_session_id:bogus`: `session_caller_unknown: orca_session_id:bogus does not name an Orca session ID. No message was sent.`
  - `--type worker_done --from pernix --to run:<id>`: `missing_task_id: worker_done requires taskId.`
- **P4** MEASURED. `--to run:run_1007137087ad` works both with and without `--run` (msg_dbf6add9115b, msg_40325e028d0d), stored as `to_handle: run:run_1007137087ad`. This worker, a Claude terminal that coordinates that Run, received the wake note mid-turn for each one.
- **P5** MEASURED. Mail to the bare handle of a stopped and released worker (`term_318d813e-…`, opencode) is refused with `terminal_not_found … has no live pane or durable Run/Dispatch mailbox` and does not reopen the worker. A stale handle fails loudly rather than starting a follow-up Task.
- **P6** MEASURED. The refused `worker_done` in P3 still put a notice in the target mailbox: this worker's `check` returned `msg_3ef22f95c471`, from `pernix`, subject `Rejected worker_done: A9`. A refused send of this type can still wake the recipient.

### Wake behaviour per agent (F16)

- **P7** MEASURED, claude. The idle worker reported WAKE1 at 09:24:35 for mail created at 09:24:31, with the text above and "Idle: yes". Mail sent at 09:24:42 while the worker was still in the same turn (its `sleep 90` was blocked by the Claude Code harness, but the turn was running) reached it inside that turn. The worker reported: "Arrived inside the same turn (mid-turn …)".
- **P8** MEASURED, codex. The idle wake arrived as a user message: `worker-read` shows `[user] You have 1 orchestration message. Run \`orca orchestration check --terminal term_da4c123d-…\`.` Codex then ran that `check` and its sandbox refused it: `runtime_access_denied: The Codex sandbox blocked this command from connecting to Orca (EPERM).` It asked for escalation and stopped at an approval prompt (Orca escalation "Worker is waiting on a prompt"). Mail sent to it then was queued and not delivered: receipt warning `recipient_delivery_held`, `delivered_at: null` (msg_1a1d2bb9bf30, msg_b828b968cb34). This happened in all three Codex attempts, including two whose spec forbade every `orca` command.
- **P9** MEASURED, opencode. The idle wake arrived 1 s after sending (`delivered_at` 09:25:32). Mail created at 09:25:41, while `sleep 90` ran, was marked delivered at 09:25:42, but the note appeared in the transcript after the sleep and the worker reported "Arrived as a new turn (after the sleep returned), not inside the same turn." WAKE2 was sent at 09:27:08. OpenCode queues the note until the current turn ends.
- **P10** MEASURED, antigravity. The idle wake arrived as user input (`> You have 1 orchestration message. Run …`). Antigravity ran `sleep 90` as a background task and ended its turn ("Waiting for sleep 90 to finish."). The 09:28:50 mail arrived as a new turn, even though `worker-show` reported `activity: working` at that moment. The first antigravity attempt also stopped at its own permission prompt before running `orca orchestration send` ("Requesting permission for: orca orchestration send … Run this command?").
- **P11** MEASURED. The wake text is the same for all four agents: ``You have 1 orchestration message. Run `orca orchestration check --terminal <own handle>`.`` A dispatched worker's note names only `--terminal`. A coordinator's note names `--run <id> --terminal <handle>`, as this worker received it. Neither carries the subject or body.

### Environment (F17)

- **P12** MEASURED. All four terminal workers had `ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY` and `ORCA_AGENT_PANE`, with `ORCA_PANE_KEY` equal to `ORCA_AGENT_PANE`. Example (claude): `ORCA_TERMINAL_HANDLE=term_77746a2f-…`, `ORCA_PANE_KEY=051204a3-…:3d23248b-…`.
- **P13** UNVERIFIED. The chat-mode environment. `worker-start` has no flag for chat mode and every start here returned `"mode":"terminal"`. Settling it needs the user's new-agent-tab setting switched to chat for one scratch worker, which this worker may not change.

### Not measured

- **P14** UNVERIFIED. F28 (the body size above which a chat gets a `check` note) needs a chat worker (P13). F30 (socket RPC cost) needs the runtime auth token and a scratch binary, which is not cheap.
- **P15** UNVERIFIED. A plain agent terminal that is not a worker, and a human-started foreman chat, as recipients of a bare-handle send without `--run`. Only dispatched workers and a coordinator Run mailbox were tested.
- **P16** UNVERIFIED. Whether Codex's sandbox also blocks `pernix watch --drain`. It blocked the connection to Orca's socket with EPERM (P8). If pernixd is reached the same way, a Codex doorbell would end in the same approval prompt.

## What the O4 spec must do

1. Send each doorbell as `orca orchestration send --from pernix --to <mailbox> --subject … --body …` from a cwd outside every worktree (F2), with `--from` set to a fixed non-empty name such as `pernix` (P2, P3). `--run` is not needed (P1, P4).
2. Address a dispatched worker by its live bare handle or `dispatch:<id>`, and a coordinator by `run:<id>` (P1, P4). Treat `terminal_not_found` as "no mailbox now": keep the doorbell pending and let the next arm replay (P5).
3. Treat `recipient_delivery_held` in the receipt as "not rung yet", not as delivered (P8).
4. Never send a `worker_done` or other exact-Dispatch type from pernixd (P3, P6).
5. Not rely on mid-turn delivery. Claude takes the note inside the turn, but OpenCode and antigravity take it only after the turn ends (P7, P9, P10). The doorbell is a "drain at your next turn" signal.
6. Not rely on the body. Agents see only the generic note and must run `check` to see `run: pernix watch --drain` (P11). The doorbell text read through `check` must carry the whole instruction.
7. Mark Codex as unsupported for doorbells until its sandbox allows `orca` and pernix calls without approval. Every wake ends in an approval prompt, and later mail is held (P8, P16). Antigravity may also prompt before running `orca` commands (P10).
8. Keep the chat path open: verify P13 and F28 before claiming chat agents work.

## Residue

The scratch Run `run_1007137087ad` stays listed with seven stopped Tasks and seven released dispatches. Orca has no CLI command to delete or stop a Run. Two held probe mails stay unread in stopped Codex dispatch mailboxes (msg_1a1d2bb9bf30, msg_b828b968cb34), and the antigravity v3 mailbox holds two unread probes (msg_637c13ab25aa, msg_055839a6986c). Every message addressed to this worker's Run mailbox was read with its own `check`.
