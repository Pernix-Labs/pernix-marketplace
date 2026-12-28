---
status: approved
createdAt: 2026-12-26T10:16:00Z
updatedAt: 2026-12-26T15:51:37Z
approvedAt: 2026-12-26T15:52:27Z
---

# Design: Experts with Codex, OpenCode and Antigravity

**Spec ID:** 2026-12-26-expert-agents
**Requirements:** [requirements.md](./requirements.md)

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

## Overview

One table, one entry per expert agent. Entry holds everything that differs: Orca id, start command, permission flags, sign-in check, pause before the first question. `ask`, turn rule, record, stop stay one code path. Three new entries, plus fixes where claude is fixed in code (F3, F4, F6, F7).

```mermaid
flowchart TD
  A[pernix expert ask] --> I{agent in Orca's list?}
  I -- no --> R1[refused: not installed]
  I -- yes --> S{entry's sign-in check}
  S -- signed out --> R2[refused: signed out]
  S -- ok or unknown --> C[entry's start command in an Orca terminal]
  C --> W{idle?}
  W -- prompt --> P[waiting, a person answers in the terminal]
  P --> W
  W -- yes --> X[agy only: delete its file]
  X --> Z[opencode only: 2 s pause]
  Z --> Q[type question, once]
  Q --> D{Orca row done after send}
  Q -- no turn after 10 s, agent idle --> L[failed: not-sent, terminal closed]
  D -- text --> OK[answered]
  D -- no text --> F[failed: no-answer]
```

## Agents: answers and sources

Versions on this Mac: codex-cli 0.180.0, opencode 2.6.7 (first runs: 2.2.4), agy 1.6.4, Orca 1.4.321. Real runs: foreman, 2026-12-26, msg_d975473df5d4, msg_121e8e025cdc and msg_b3f80e46ede3 (opencode 2.6.7, human's default model, no model flag), no prompt came in any of them. No agent run by the author.

| | codex | opencode | antigravity (`agy`) |
| --- | --- | --- | --- |
| Instructions | `-c developer_instructions=<TOML string>`, after codex's own base text. Documented key (developers.openai.com/codex/config-reference), answered live (it_9f6321a58d T2) | `OPENCODE_CONFIG_CONTENT`, agent key `system`, replaces base text (opencode.ai/v2/docs/agents), live (it_9f6321a58d B). 2.6.7: role held, quotes, `$HOME`, backticks, backslash exact (real run) | Agent file `<dir>/.agents/agents/pernix-expert.md` with `--add-dir <dir> --agent pernix-expert`. Body is system prompt, agy adds its own after it (antigravity.google/docs/subagents), live (T4). No flag for text without a file found |
| File needed | No | No | Yes |
| Model, effort | `-m`, `-c model_reasoning_effort=` | `model: "<m>#<effort>"` in agent | `--model`, `--effort` |
| Question and answer | Typed by Orca, answer read from Orca's row. Agent never calls `orca`, so codex's sandbox block doesn't matter | same | same |
| Follow-up, same session | Works (real run) | Works (B, 2.6.7 real run) | Works (real run) |
| Normal tools | Yes, ran a command (real run) | Yes, file read and shell (2.6.7 real run) | Yes, with a `tools` entry in its file (D3, real run). Without it no shell |
| First question after idle | Arrives | Can get lost (2 of 4 starts, 2.6.7) → D9a | Arrives |
| Prompts that stop it | Trust, for repo root (T2). Command approval | None seen | Trust, for folder (T4, it_7bdde2fa27). Approval depends on its mode |
| Not installed | Orca's list (`pernix agents`) | same | same, Orca's id `antigravity` |
| Signed out | `codex login status`, exit 1 with "Not logged in" (it_3f408dfc20) | No check: providers also come from env and cloud logins, `opencode auth list` can't say signed out (opencode.ai/v2/docs/cli/providers) → unknown, R3.4 | `agy login --status`, exit 0 signed in, 1 otherwise (antigravity.google/docs/cli/reference). Exists in 1.6.4 (real run) |

Permission flags, read from Orca's own tables (Orca 1.4.321, `orcad-server.js`):

| Orca choice | codex | opencode | antigravity |
| --- | --- | --- | --- |
| own | none | none | none |
| ask | `-a on-request -s read-only -c approvals_reviewer=user` | none | none |
| accept-edits | none | none | none |
| auto | `--approve-for-me` | none | `--mode auto` |
| full-access | `--dangerously-bypass-approvals-and-sandbox` | none | `--dangerously-skip-permissions` |

Choice not readable: no flag, agent's own default. Claude keeps `auto` as today. Agy without `--mode` runs in its own `agentMode`, default `auto` where available (antigravity.google/docs/cli/reference), seen in the real run. No text says that agy asks for permission.

## Decisions

- **D1. Table, not branches (foreman 4).** `EXPERT_AGENTS` in `crates/pernix-model/src/expert.rs` = `claude, codex, opencode, antigravity`: the one list of names. CLI, rules, API, Fill in read it. `crates/pernix-cli/src/role.rs` gets `EXPERT_LAUNCH`, a table of `ExpertAgent` entries, one per name: `name`, `label`, `start: fn(&ExpertLaunch, Option<Permission>) -> Result<Start, RoleError>`, `sign_in`, `model_fallback`, `settle`. `ExpertLaunch` is the input of one start, not the table. `Start` = command, plus text of agy's file or none. A unit test fails when a name has no entry. Remove an agent (R5.4) = delete its name. Its stored experts stay, show and refuse with today's text.
- **D2. Commands.** All: `PERNIX_EXPERT_RUN=<cs> ... ; exit`, words quoted by `word()`, frame D15 of experts design before instructions, as for claude.

  ```sh
  codex -c <developer_instructions=TOML> [-m <m>] [-c model_reasoning_effort=<e>] <permission>
  OPENCODE_CONFIG_CONTENT=<json> opencode --standalone     # json: agents.pernix-expert {mode: primary, system, model?}, default_agent
  agy --add-dir <dir> --agent pernix-expert [--model <m>] [--effort <e>] <permission>
  ```

  - TOML text: `toml_string` of it_0554371ed7 moves from `pernix-store` to `pernix-model` (`crates/pernix-model/src/toml.rs`). `pernix-rules` has no `serde_json`, and `pernix-model` has `serde_json` as a dev-dependency only, so the escape is hand-written with the same output and no new dependency.
  - opencode effort without model: refused with today's role text (`RoleError::Value`), at add and edit too.
- **D3. Agy's file (foreman 3).** Only agy needs one. `<data>/expert-run/<cs>.<ask pid>/.agents/agents/pernix-expert.md`, folder 0700, file 0600.
  - `ask` makes it before the terminal opens and deletes that folder once agent is idle, before the first question. Agy keeps its instructions after that, follow-up included (real run). `ask` also deletes it on each way out where the terminal closes.
  - Prompt open when `--wait` ends: file stays, agent may still need it. Next `ask` of that asker closes that terminal and deletes the file (`close_unrecorded`), then starts anew.
  - Crash or never asked again: pernixd looks on each complete terminal list, the first one after start included. It deletes a folder when its pid no longer runs and no live terminal is noted for that `<cs>` in `<data>/expert-chats`. Covers a crash before the terminal was noted too. No clock.
  - Header: `name: pernix-expert`, `description: Pernix expert`, `tools`. Expert's name goes only into the body, so no quoting in the header.
  - `tools`: without it agy gives no shell (real run), and human wants normal tools (NG1). One list for roles and experts: `AGY_DEFAULT_TOOLS` in `scripts/lib/agy.mjs`. It's already in the generated `pernix/agy/agents/pernix-qa.md`. CLI takes that file in with `include_str!`, as it does for opencode roles, and copies its `tools:` line. No list in Rust. `build.mjs --check` in the repo keeps file and list equal, a unit test fails when the line is missing or lacks `run_command`.
  - Who notices when agy changes a tool: no automatic check, agy only complains at run time. Renamed or removed tool: roles and experts on agy break together, seen as no answer or a hanging turn. New tool: experts don't have it until the list gets it. Foreman's real run (below) is the check, again when agy is updated. Person's MCP tools aren't in the list, same as for agy roles.
- **D4. Names (R1.6).** Stored and shown name is Orca's `antigravity`. CLI turns `agy` into it before any check, on `add` and `edit`. Web shows "Antigravity".
- **D5. Model (R1.2-1.4, F4).** `ask` no longer falls back to `opus`: no model set = no model flag = agent's default. Claude expert without model: same `opus` as today stays, set in claude's entry, so nothing changes for it (R1.8). `check_agent`: Orca lists models → given model must be one. Lists none → any model from CLI passes. Web locks Model and Effort then, as role agents do.
- **D6. Sign-in (R3).**
  - pernixd: `Avail` of it_0554371ed7 has one cache per agent. Availability loops over `EXPERT_AGENTS`, each with its own check. codex: check of it_0554371ed7. agy: new entry, exit 0 yes, exit 1 no, else unknown. Only its exit code is read: output names the account, never shown, logged or stored. opencode: no entry = unknown.
  - `ask`: reads `GET /api/experts/availability` for its agent, `signed-out` refuses, anything else goes on. Claude keeps its own check in the terminal's environment (R1.8), as a field of its entry: a key set only in the shell must keep working.
  - pernixd can't find the program: unknown, never "signed out".
- **D7. Permission choice (F3).** `agent_permission(cfg, <expert's agent>)`, Orca's id = stored name.
- **D8. Turn without an answer (R2.6, foreman 5).** Orca's row is `done` after the send with no text: seen for Esc in codex and a failed model call in opencode (real runs). One rule for all agents, claude too: `pernix_rules::consult::turn_end` gives answered or no-answer, both callers (`expert_ask.rs`, `crates/pernix-engine/src/consult.rs`) use it. Blank text = no answer. In all real runs the text was there in the first `done` row, so no extra wait.
  - New `FailReason::NoAnswer`. Text names the agent and points to its terminal. Nothing of the screen is copied: opencode's error holds a workspace id. This is how Q3 "say what the terminal shows" is met (foreman msg_d975473df5d4).
  - Terminal stays open. A follow-up goes to it. Chat dialog keeps its Open terminal button while the last turn has no answer and that terminal is open. Today the footer goes away when a turn ends.
- **D9. Prompts (R4).** Nothing new: idle wait returns `blockedReason`, `ask` reports `waiting`, same ask sends it later (it_e0d768eef8). Codex has no Orca row at its trust prompt, so this wait is what holds the first question back. As today, the repeated `ask` opens a new terminal in place of the old one: the agent has saved the trust by then. No pre-trust, no setting of the person changed.
- **D9a. First question can get lost (foreman msg_b3f80e46ede3).** opencode 2.6.7: idle wait satisfied, send returns ok, input box stays empty, row stays at its boot `done`. Sent 36 to 92 ms after the boot row: 2 of 4 lost. 2 s after idle: 4 of 4 arrive. Both parts are in `crates/pernix-cli/src/orca_write.rs`, section "D9a: the first question, shared with role start": `pause` keeps the settle pause, `lost` is the lost-question check, `first_turn` uses both for role start. `expert_ask.rs` calls `pause` and `lost`. Two parts:
  - **Avoid it: pause, opencode only.** Entry field `settle`, 2 s for opencode, zero for others. `open_terminal` waits it after idle, before it returns, so it covers first question and a follow-up in a new terminal. Follow-up in a live terminal: no pause. In `caller.sleep()` steps, asker gone = exit 50, nothing sent. No signal found for "input box ready": idle and boot row both come too early, send receipt says only that input was accepted. Reason goes in a comment at the field. `fake` builds skip the pause (no fixed waits in tests).
  - **Never hang: one rule, all agents, every turn.** In `follow`, so `ask` and `wait` both have it. Turn counts as lost when all hold, in this order:
    1. More than 10 s since `sent_at`, compared in ms. Seen start: `working` 270 to 850 ms after send.
    2. `terminal_wait` says idle, no `blockedReason`. A reason = `waiting`, as in D9. Timeout or error = go on.
    3. Row read again after that: still `done` with `stateStartedAt` <= `sent_at`. Any other row = go on by the turn rule. Row missing or read failed = go on, never lost.
  - Clock alone never ends a turn (R4.4): agent must sit idle with no turn begun. A slow model shows `working`, so it isn't touched.
  - **Then:** record `failed: not-sent`, close the terminal, also one from an earlier turn. Today's text and exit 53: "The question did not reach the expert. Ask again.". Record first, close second, so pernixd doesn't record `closed`.
  - **Never sent twice:** Pernix sends once and never repeats by itself. Terminal closes before the asker can ask again, so a second ask always meets a new agent, even if the rule was wrong. A follow-up then carries the earlier messages, as today.
  - pernixd doesn't get the rule: it can't type or ask for idle. Asker gone within 10 s: turn stays open until `wait` or stop, as today.
  - Rejected: `terminal send --wait-submit`. It proves a started turn, its timeout proves nothing (Orca's guide: "never resend on silence"), and an older Orca refuses it. Row gives the same proof. Rejected: automatic second send, can't be told from a slow start.
- **D10. Agent in chats (R2.8, F7).** `ConsultSessionView` gains `expertAgent` from the `started` line, which holds it already. `ExpertChats.tsx` and `expert log` use it. No model set: only "Expert".
- **D11. One list for the web (R5.4, F1).** `AgentMatrixView` entry gains `expert: bool`, set by pernixd from `EXPERT_AGENTS`. Form shows entries with it. Copy in `ExpertForm.tsx` goes away. Same way as `recommended` today.
- **D11a. Locked fields fit (R1.4).** Agent without listed models: Agent, Model, Effort stand one below the other, full width, on phone and desktop, as in the role agent dialog. Today's side by side fields in this form cut "Agent only, no model/effort choice". `MatrixPickers` marks the two locked fields, one `:has()` rule in `web/src/system/experts.css`. Texts stay. Claude keeps its layout.
- **D12. Fill in (R6).** After it_0554371ed7. `schema()` and `check()` in `crates/pernix-api/src/assist.rs` take expert agents that are in Orca's list instead of all. Orca's list unread: `claude` only, as today. Chosen agent without models: model and effort empty (`check` does that today).
- **D13. Frame.** Same text for all agents. It tells an expert never to ask another one, and `PERNIX_EXPERT_RUN` makes the CLI refuse it. Variable reaches the shell of codex and agy (real runs).

## Code reuse

- **`expert_command`, `flags`, `word`, `check_values`** (`crates/pernix-cli/src/role.rs`): claude entry and shared quoting. `flags` gets codex, roles don't change.
- **`terminal_create`, `terminal_wait`** (`crates/pernix-cli/src/orca_write.rs`).
- **`Avail`, `Spec`, `toml_string`** of it_0554371ed7.
- **`Consults::observe`** (`crates/pernix-engine/src/consult.rs`): already knows when an expert terminal is gone (D3).
- **`MatrixPickers` with `only`**, `logoFor`, `agentLabel`, `modelLabel`: no new part in the web app.

## Data and wire changes

- `ended` line: `failed` reason `no-answer`. An older pernixd skips a line it can't read, its chat then shows that turn as open.
- `ConsultSessionView.expertAgent`, `AgentMatrixView` entry `expert`. `PROTOCOL` stays 13, no release has it.
- `<data>/expert-run/`: agy's files only (D3). No store change.
- `docs/architecture/experts.md`: agents, file, new reason, limits.

## Texts

| Where | Text |
| --- | --- |
| CLI, unknown agent | Experts can't run on <agent>. Use claude, codex, opencode or antigravity. |
| CLI, signed out | <agent> is signed out on this computer. The human must sign in again. (today's, right name) |
| CLI and chat, no answer | \<Agent> ended without an answer. Look at its terminal. (shown name: Claude, Codex, OpenCode, Antigravity) |
| `experts.md`, exit 52, four files | Exit 52 `expert-changed-files`: keep or undo the changed files. `wait` lists every file changed since the question, your own changes too. (rest stays) |

Not installed, waiting, closed, stopped and the marks in Settings: unchanged, they name the agent already.

## Screens that change

Real web components on the e2e fake server, headless. Desktop light, dark, phone. Marks in Settings look as today, only the name differs.

1. **New expert, agent list:** [light](./P1-agents-light.png), [dark](./P1-agents-dark.png), [phone](./P1-agents-phone.png).
2. **New expert, Codex chosen:** [light](./P2-codex-light.png), [dark](./P2-codex-dark.png), [phone](./P2-codex-phone.png). Pictures scrolled to the end. Fields as in today's role agent dialog, which shows full text on phone (rendered for comparison).
3. **Chat of a Codex expert:** [light](./P3-chat-light.png), [dark](./P3-chat-dark.png), [phone](./P3-chat-phone.png).
4. **Chat without an answer:** [light](./P4-failed-light.png), [dark](./P4-failed-dark.png), [phone](./P4-failed-phone.png). OpenCode as example, other agents show their own name.

## Error handling

| Case | Result |
| --- | --- |
| Agent not in Orca's list | Refused, named, nothing opened or recorded |
| Known signed out | Refused, named, nothing opened or recorded |
| Sign-in unknown | Goes on. A sign-in screen in the terminal is `waiting` where Orca reports it |
| Turn ends without text | `failed: no-answer`, exit 53, terminal stays |
| First question lost (D9a) | `failed: not-sent`, exit 53, terminal closed. Asker asks again |
| Agent retries by itself, model not available for minutes (agy, real run) | Row stays working, wait goes on, answer is recorded. No clock |
| Agy's file can't be written | Local error, exit 5, no terminal |
| Crash with agy's file on disk | pernixd deletes it (D3) |
| Windows | Refused as today |
| Older CLI or pernixd | Exit 4 as today, protocol 13 |

## Unit tests

- `role.rs`: each entry's command with and without model, effort and each permission choice; shell round trip of instructions with quotes, `$`, backticks, backslashes, line breaks for codex and opencode; every `EXPERT_AGENTS` name has an entry.
- `consult.rs` (rules): blank text gives no-answer, text gives answered.
- `check_agent`: `agy` = `antigravity`, no models listed, unknown agent.
- `assist.rs`: each agent by its own sign-in, schema only with installed agents.

## Integration tests

- `crates/pernix-cli/tests/expert_ask.rs` with fake Orca: ask and follow-up per new agent, right permission id read, trust prompt then the same ask, failed turn, signed-out codex refused without a terminal, agy's file mode and removal, also after a killed `ask`.
- `crates/pernix-cli/tests/expert.rs` keeps `agy_is_stored_as_antigravity` (`--agent agy` stored as `antigravity`) and `edit_keeps_an_agent_that_is_no_longer_installed`.
- `crates/pernix-cli/tests/expert_ask.rs`, `first_question_lost` (D9a), **task 2**: first send ignored. Fake send returns ok, every row stays at boot `done` before `SENT`, idle wait satisfied. Expect exit 53 with the not-sent text, exactly one `terminal send`, turn recorded `not-sent`, terminal closed after that. Runs with claude, rule is the same for all. No wait: fake `SENT` lies in 1970, so 10 s are over at once. Tests with an old `done` row right after the send now see one idle wait more.
- `web/e2e/experts.spec.ts`, `expert-chats.spec.ts`: agent list, codex saved without model, locked fields not cut on phone and desktop, logo and failed text. axe as today.
- No real agent, no wall clock.

## Real runs before merge (R5.1, foreman)

Per new agent, build of the branch, cheapest model: `pernix expert add`, `ask` with a question that reads a file, trust prompt answered by the human if shown, follow-up with `--session`, `stop`. Permission choice of the human, so `--approve-for-me` and `--mode auto` run here for the first time if he has `auto`. Trust prompt of a new agent wasn't seen in the design runs: use a worktree the agent doesn't know. OpenCode runs with the human's default model (provider connected, 2.6.7), so TC6 runs on the reviewed head like TC5 and TC7. Then: chat shows right agent, `ps` shows no process left, `<data>/expert-run/` is empty.

## Order of work (foreman 6)

1. First, touches no file of the other two items: start table with opencode and agy entries, agy's file, `expert_ask.rs` with D9a (task 2, in its rework), turn rule, engine `consult.rs`.
2. After it_6ecb454421: `wire.rs` fields and what reads them (`ExpertChats.tsx`, D11), `expert.rs` in CLI, `experts.md` copies.
3. After it_0554371ed7: `toml_string` move and codex entry, sign-in per agent, Fill in, `ExpertForm.tsx`.
4. Names go into `EXPERT_AGENTS` last, so no step offers an agent that can't start yet.

## Changelog

- 2026-12-26: first draft, foreman's real runs folded in.
- 2026-12-26: review round 1: no-answer text names each agent, locked Model and Effort fields stacked so text fits (D11a, P2 rendered again).
- 2026-12-26: foreman's opencode 2.6.7 runs: lost first question (D9a, test in task 2), version in table, TC6 no longer waits for the human.
- 2026-12-26: task 3: D2 `toml_string` target corrected to `pernix-model` with a hand-written escape.
- 2026-12-28: matched to the code: `EXPERT_LAUNCH` of `ExpertAgent` (D1), sweep on each complete terminal list (D3), D9a helpers in `orca_write.rs`, test file names; empty "Open questions" section removed (it_07c4c879c4).
