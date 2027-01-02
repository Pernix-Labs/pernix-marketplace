---
status: approved
createdAt: 2027-01-01T13:12:28Z
updatedAt: 2027-01-01T13:18:49Z
approvedAt: 2027-01-01T13:18:49Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Test cases: Help chats 1: the chats and their commands

**Spec ID:** 2027-01-01-help-chats

Scope: flows a person, the foreman, the help agent or part 2 can see. Rest: "Left to tests and review". C1, C2 of the design are the foreman's, in `tasks.md`.

## Preconditions

**Safety.** PR head, sha in the report. Scratch only: `HOME`, data dir, help folder, repo, `CARGO_TARGET_DIR`. `CLAUDE_CONFIG_DIR` and every `ORCA_*` unset by explicit `unset` lines, except values the rig sets. Never real Orca, agents, installed pernixd, desktop, browser extension. Before start, with the rig's `PATH`: `command -v orca claude agy opencode codex` finds only fakes or nothing, else stop.

**Waiting.** Each step waits for a state: a `pernix chat read --json` value, a `fake-orca.log` line, a live event. Never for time.

**Rig.** Scratch copy of `crates/pernix-daemon/examples/web_host.rs`, never committed, its 15 min stop removed. Real pernixd code, fake Orca, `TestClock`. `d.procs = None`, so the real process table counts: with the example's `outside_peer()` every caller is the human. The copy puts `fake-claude` steered by `FAKE_ASSIST_DIR` in as `claude` and `codex` (`crates/pernix-daemon/tests/assist.rs:492`), and reads commands from a file (table below).

Help options, fields of `Daemon` in `crates/pernix-daemon/tests/support/mod.rs`, set in the copy before `d.start()`:

- `help_text`: default is `TEST INSTRUCTIONS`, so the copy passes the shipped file, the one `main.rs` compiles in: `d.help_text = Some(include_str!("../../../src/pernix/help/AGENTS.md"));`. Path counts from `crates/pernix-daemon/examples/`.
- `help_folder`: default, a folder in the rig's scratch dir. The copy prints it.
- `help_windows`: default `false`.

| Command | Does |
| --- | --- |
| `clock <ms>` | `TestClock.advance` |
| `down`, `up` | `d.stop()`, `d.start()` on same data dir |
| `orca down`, `orca up` | `FakeRuntime::stop()`, `resume()` |

Build, in scratch, `PERNIX_LIVE_SVC` unset: without it the CLI holds no real service manager (`crates/pernix-svc/build.rs`).

```sh
cargo build -p pernix-orca --features fake --bin fake-orca
cargo build -p pernix-store --features fake --bins
cargo build -p pernix-cli --bin pernix
cargo run -p pernix-daemon --example <copy>     # prints {"ui","data","item"}
```

**Fake Orca, played by QA.** `fake-orca` only logs and answers by `fake-orca.cfg`. It starts no terminal and no agent. QA does the rest by hand:

- Rules: `seq-prefix terminal create`, `seq-prefix terminal send`, `seq-prefix terminal wait`, `repo add`. Each create answers with the next handle `HA`, `HB`, `HC`, `HD`, … Receipts and rows shaped as in `tests/fixtures/orca`.
- After a create: add the row to `terminal.list.json`, and its agent row. "Idle", "works", "asks", "gone" = that row rewritten, then wait for the next Orca read.
- Before start: `hostScope.omittedHostIds` in `terminal.list.json` = `[]`. The recorded list otherwise reads as partial, and no terminal is ever gone.
- Close arrives on the socket, `FakeRuntime::calls()`. Then remove the row.

**Callers.** `pernix` = built CLI with the rig's `--data-dir`.

| Name | Process |
| --- | --- |
| `human` | detached: double fork, `setsid`, cleared environment. QA's own shell is inside Orca, so it is not the human |
| `help(H)` | child of a `python3` process with `ORCA_TERMINAL_HANDLE=H`, its `ORCA_PANE_KEY` and `ORCA_WORKTREE_ID`. "Without claim" = those three dropped for `pernix` only, the `python3` parent keeps them. Not below `/bin/sh` or `/bin/zsh` alone: macOS hides their environment |
| `agent` | as `help`, handle of a normal terminal |
| `foreman` | as `agent`, coordinator of a run in the fake Orca |

**Raw.** Request to the CLI listener without the CLI, as `peer_body` in `crates/pernix-daemon/tests/support/mod.rs`.

**Web.** `curl` with the session cookie of the rig, `Idempotency-Key` on writes. "Stream" = open `GET /api/events` of that session.

**Fakes can't show:** a real front window, real permission or folder questions, real sign-in, that start options refuse anything, one argument per text (the log joins them by spaces).

**Start state.** Fresh rig per case, setup done as in TC1, unless named. "Ask `C`: x" = `human`: `chat new "x"` or `chat send C "x"`, `HA` idle, send seen in the log, `HA` works. "Answer" = `help(H)` runs `chat reply C --question <n>` with text on stdin, then `H` idle. "Refused" = exit 10, chat, board, settings files unchanged, no new call to Orca that writes.

## Cases

### TC1 Set up Help

Covers: R2.1, R3.1-R3.8, R3.11, R3.12, R7.1

1. `human`: `pernix chat --help`, `pernix chat setup --status`, `pernix chat new "Hi"`.
2. `agent`: `chat setup`. `foreman`: `chat setup`, then with `--quote "Set up Help"`.
3. `HA` not idle, no question yet: `chat setup --status` of `human`, `GET /api/help` in two web sessions. `down`, `up`, status again. Then `HA` asks. Status.
4. `HA` gone. Status.
5. `human`: `chat setup`. `HB` idle at once. Status. `git -C <help folder> rev-parse`.
6. `human`: `chat setup --agent codex`, `settings help-chats`. Then `chat setup --agent antigravity --model <listed> --effort <listed>`, `settings help-chats`, `HC` idle.
7. `orca down`. `human`: `chat setup`. `POST /api/help/setup`.
8. Fresh rig, Orca up. Claude signed out, Antigravity and OpenCode missing in the fake's agent list. `chat setup --status`.

Expected:

- 1: every command of R7.1 listed. State `not-set-up`. `new` refused, `help-not-ready`, names `pernix chat setup`.
- 2: first two refused. Third exit 0, state `starting`, log: one `repo add`, one `terminal create` in the help folder.
- 3: `starting` everywhere, also after the restart, `terminal` null, no second create. Then `waiting`, `terminal` = `HA`, names Claude, says choose Yes, no word on a preselected answer.
- 4: `not-set-up`, with reason. 5: `starting`, then `ready` without a question, no second `repo add`, `HB` closed, folder is no git repository.
- 6: first refused, `agent-unusable` with reason, setting unchanged, no create. Second: setting = the given agent, model, effort, create with that agent, `starting`, then `ready`.
- 7: CLI exit 10, web 409 `orca-unreachable`: "Pernix can't reach Orca. Open Orca and try again." State as before, no create. 8: `no-agent`, one reason each, Codex "Can't use Pernix yet".

### TC2 One chat from question to answer

Covers: R1.1, R1.2, R2.2-R2.4, R2.9, R6.3, R8.5-R8.7, R9.1, R9.2, R9.9, R9.10, R13.8

File `hold` in `FAKE_ASSIST_DIR`, `reply` = a good title, 4 words.

1. `human`: `chat new -`, stdin: two lines with `it's "x"`, `$(touch <scratch>/bad)`, `` `id` ``. `chat read <C> --json`, `chat list --json`.
2. `HA` idle. Read. `HA` works. `human`: `chat send <C> "Now"`, `chat agent <C> --agent opencode`.
3. `help(HA)`: reply with `--note`. Read.
4. `help(HA)`: reply with `--source bad:x`, then with `--item it_0000000000`.
5. `help(HA)`: reply with a source of each kind (`item`, `page`, `file`), a second `file` outside every repo, `--item <id of the rig item>`, text with a code block. Read `--json`. `HA` idle.
6. Remove `hold`. Read title.
7. `foreman`: `chat read <C>`, `GET /api/chats/<C>`. Then `human`: `chat read <C>`, same GET.
8. Ask `C`: "And now?". Answer.
9. File `code` = 1. `human`: `chat new "Short second question"`.

Expected:

- 1: exit 0. `waiting-to-start`, title = first words. Log: one create, no word of the question in it.
- 2: one send, first line `Chat <C>, question 1.`, text unchanged, `bad` not there. `working`. Both commands refused, `turn-runs`, text says an answer runs and can be stopped, nothing stored.
- 3: note shown, still `working`. 4: both refused, `bad-source` (web status 422), text says which and why, still `working`.
- 5: `answered`, `taken` null, agent, model, effort, time, sources, item in `--json`. `label` of the files: `<repo name>/<path in the repo>`, and the full path. `path` whole in both. Title still first words: answer did not wait for it.
- 6: title from `reply`. 7: `newAnswer` true after the foreman, false after the human.
- 8: no new create, second send to `HA`, no earlier messages in it. 9: title stays first words, no mark in the chat.
- Files only under `<data>/chats/<C>`, none in the repo (`git status` clean).

### TC3 No reply, no text, waiting at the computer, ask again

Covers: R9.3-R9.8, R9.11, R2.11, R13.2

1. Ask `C`. `HA` idle, last message "From the screen", no reply.
2. Ask. `HA` idle, last message of 8000 characters.
3. Ask. `HA` idle, no last message. `human`: `chat again <C>`. Read.
4. `HA` asks for a permission (`agentWait.reason` `agent-approval-prompt`). Read `--json`. `clock` 60 min. `POST /api/terminal/focus` with the chat's `terminal`.
5. `HA` works. Answer. `chat again <C>`.
6. Ask. Row of `HA` gone from a complete list.

Expected:

- 1: `answered`, `taken` = `last-message`. 2: `taken` = `last-message-cut`.
- 3: `no-answer`, `reason` `no-text`, `detail` a sentence for the person. Ask again: new turn, same text, one more send, old result still shown.
- 4: `waiting-at-computer`, `wait` = `permission` in turn and chat head, `detail` a sentence, `terminal` = `HA`, turn goes on, no close. Focus 204, fake saw `terminal.focus` with `HA`.
- 5: `answered`, `wait` and `terminal` null. Ask again refused, `not-repeatable`.
- 6: `no-answer`, `reason` `terminal-closed`. No send repeated anywhere by itself.

### TC4 Stop

Covers: R10.1-R10.5, R10.7

1. Ask `C`, note, then `human`: `chat stop <C>`. Read. `HA` idle.
2. `help(HA)`: reply to that question. `human`: `chat stop <C>`.
3. Ask `C`. Stop. `HA` keeps working over the next fresh reads.
4. Ask `C`.
5. New chat `D`, terminal not idle yet. Stop.

Expected:

- 1: stopped, note stays, one send of Escape to `HA`, no close. 2: both refused, `late` and `no-turn`.
- 3: `HA` closed. 4: new create, send holds the earlier messages and the new question.
- 5: stopped, no question of `D` in any send.

### TC5 Three terminals, idle time

Covers: R2.5-R2.7, R2.11

1. Ask in chats `A`, `B`, `C` (`HA`, `HB`, `HC`), all work. Ask in `D`, then `E`. Read both.
2. Answer in `B`. `HD` idle.
3. Answer in `A`. `HE` idle.
4. Answer in `C`, `clock` 1 min, answer in `D`. Ask in new chat `F`.
5. Answer in `F`. `HE` asks for a permission. `clock` 15 min.

Expected:

- 1: no fourth create. `D`, `E` `queued`, CLI says it waits for a free place.
- 2: `HB` closed, `D` starts before `E`. 3: `HA` closed, `E` starts.
- 4: `HC` closed, idle longest, not `HD`. Never more than 3 entries in `terminals.json`, `starting` included.
- 5: idle ones closed, `HE` stays. All chats still listed.

### TC6 Agent can't start

Covers: R2.8, R4.3-R4.5, R5.1, R5.2, R9.5

1. Create rule exits 1. `human`: `chat new "x"`.
2. Claude signed out (`signed-out`). Ask. Then Claude missing in the fake's agent list. Ask again.
3. Claude back, signed in. `orca down`. Ask again.
4. `human`: `chat agent <C> --agent codex`. `chat new --agent codex "x"`. `settings help-chats --agent codex`. `chat agent <C>` with an unknown model, then effort.
5. `GET /api/help/agents`.

Expected:

- 1: exactly two creates, then no answer, `could-not-start`. Question kept.
- 2: no create. `not-signed-in`, `agent-missing`, agent named. 3: `orca-unreachable`.
- 4: refused with reason, Codex "Can't use Pernix yet", chat and setting unchanged. 5: same reason for Codex, `usable` false. Other agent never started in its place.

### TC7 Change of agent, settings, new project, new instructions

Covers: R3.9, R3.10, R4.1, R4.2, R11.1-R11.3, R11.5, R15.4, R15.5

1. Ask `C`, answer. `human`: `settings help-chats --agent opencode`. `chat new` without text. Read `C` and the new chat.
2. Change a word in `AGENTS.md` of the help folder. `human`: `chat agent <C> --agent antigravity --model <listed>`. Read. Ask `C`, new terminal asks about the folder first (`agentWait.reason` `agent-trust-workspace`), then idle.
3. Answer. Add a repo row to `repo.list.json`. Ask `C`.
4. Ask with agent `opencode`.

Expected:

- 1: `C` keeps `claude`, `opus`, `medium`, new chat has OpenCode.
- 2: change stored in its place: from, to, time. `HA` closed. `waiting-at-computer`, `wait` = `trust`, question not sent before idle, then sent with earlier messages. `AGENTS.md`, `CLAUDE.md` = part A of the approved `help-instructions.md` word for word, nothing of part B.
- 3: idle terminal closed, new create names the new folder, earlier messages sent.
- 2 to 4: commands in the log as in design section 6, Antigravity `accept-edits`, no `orca` rule.

### TC8 Help can read and reply, nothing else

Covers: R6.1-R6.5, R6.9-R6.11, R6.14, R6.15, R3.12

Chats `C` (`HA`) and `D` (`HB`), both work. Hash `<data>` and the repo before and after each row.

| Caller | Does | Expected |
| --- | --- | --- |
| `help(HA)` | `item list`, `item show`, `project rulings`, `chat list`, `chat read D`, `chat search` | exit 0 |
| `help(HA)` | `item create`, `item edit`, `thread open`, `doc approve`, `pr merge`, `settings help-chats --agent opencode`, `project ruling add --quote "<sentence of C>"`, `chat new`, `chat send`, `chat archive`, `chat delete --yes`, `chat stop`, `chat setup`, `open --no-browser` | each refused: "Help can't do this. Only the person can." |
| `help(HA)` | `chat reply D`, and `chat reply C` with an old question number | refused |
| `help(HA)` without claim | `item create`, then reply in `C` with `--note` | refused, then exit 0 |
| `help(HA)` with the claim of the foreman | `item create`, `doc approve` | refused |
| `help(HA)`, raw, no claim | `POST /api/items`, `DELETE /api/chats/<D>`, `GET /api/events` | 403, `read-only` |
| `help(HA)`, run row with coordinator `HA` in the fake | `doc approve`, `item create` | refused, not foreman |
| `agent`, worker row of that run | `item create`, `chat reply C`, `chat list`, `item show` | three refused, last exit 0 |
| `human`, `foreman`, `agent` | `chat reply C` | refused |

### TC9 Everybody else keeps his rights while Help works

Covers: R6.13, R7.4, R7.5, R6.7

`C` works in `HA`.

1. `human`: `item create`, `settings form-help --agent codex`, `chat list`.
2. Person in a plain Orca terminal: process as `agent`, row without agent identity and agent row, without claim: `item create`. Same with `orca down`.
3. `agent`: `item create`, then `chat list`, `chat read C`, `chat new "x"`.
4. `foreman` known before `HA` opened: a command no other agent may use, `project context note --project <key> --title t --text x --key k1`. New foreman, run row added now: same.
5. `foreman`: `chat list`, `read`, `search`. Then `new`, `send`, `archive`, `activate`, `delete --yes`, `stop`, `again`, `agent`, each also with `--quote` where the flag exists.

Expected: 1 exit 0. 2 exit 0, then exit 13, nothing created. 3 first exit 0, rest refused. 4 both exit 0. 5 first three exit 0, rest refused (unknown flag: exit 2), no chat changed.

### TC10 Help stays Help after restarts, and its local commands

Covers: R6.4, R6.6, R6.8

`C` works in `HA`.

1. Orca restart: new runtime id, row of `HA` now `HA2`, same incarnation. `help(HA)`, its environment still old: `item create`, reply with `--note`.
2. `down`, `orca down`, `up`. Same two.
3. `help(HA)`, valid arguments: `daemon stop`, `daemon install`, `worker sweep`, `expert ask`, `role start`. Then `down`, same again.
4. `up`, `orca up`. Answer, `clock` 15 min, `HA2` closed and gone from the list. New normal terminal with handle and pane of `HA`. `agent` there: `item create`.

Expected: 1, 2: refused, then exit 0. 3: exit 10, `daemon install` exit 75, in both rounds, no write in `fake-orca.log`, pernixd untouched, no login service file in scratch `HOME`. 4: exit 0, author is that agent.

### TC11 Restarts in the middle of a turn

Covers: R1.4, R14.1-R14.6, R9.6

1. Ask `C`. Orca restart as TC10 step 1. Answer.
2. Ask. `orca down`, read, `orca up` with the row of the terminal gone.
3. Ask. `down`. Start `help(H)` reply, it waits. `up`.
4. Ask. `down`, agent idle with a last message, `up`.
5. `A`, `B`, `C` work, `D` `queued`. `down`. In `<data>` change `boot` in `sent` of the three entries and in `terminals.json`, empty the terminal list. `up`.
6. Answer in `D`. Ask `A`.
7. `down`. Add a `starting` mark to `terminals.json` and a terminal with an agent in the help folder to the list, neither in `before` nor an entry. `up`.

Expected:

- 1: answered, no second send. 2: unchanged while Orca is down, then no answer, `terminal-closed`.
- 3: reply exits 0 after `up`, answer stored once. 4: answered, `last-message`. All chats read as before.
- 5: three turns no answer, `computer-restarted`. `D` started and sent exactly once. 6: new terminal, earlier messages sent.
- 7: that terminal closed, limit counts only living ones.

### TC12 Archive, make active, delete

Covers: R1.3, R7.3, R7.6-R7.10

1. Ask `C`, working. `human`: `chat archive C`. `chat list`, `chat list --archived`.
2. `chat send C "x"`. List. Stop, archive again, `chat activate C`.
3. `chat delete C --yes` while active. Archive. `chat delete C` without a terminal, without `--yes`. Then on a pty (`python3`, `pty`), answer no.
4. Ask `C`, answer, archive, terminal still open. `chat delete C`, pty, answer yes.
5. `chat read C`, `chat search <word of C>  --archived`, `GET /api/chats/C`, `chat send C "x"`, `ls <data>/chats`.

Expected:

- 1: turn stopped, then archived with its time, only in the second list. 2: active again each time.
- 3: refused, `not-archived`. Without a terminal: exit 2, text asks for `--yes`. On the pty: text says it can't come back and the agent program keeps its own copy. Nothing deleted.
- 4: exit 0, terminal closed. 5: read and send exit 16, GET 404, no hit, no folder.

### TC13 Search

Covers: R8.1-R8.4

Chats: title, question, note and answer each hold "Limit" once, one archived chat holds "LIMITS".

1. `human`: `chat search imi --json`. Same with `--archived`. Again without.
2. `chat search zzzz --json`. `GET /api/chats/search?text=imi`.

Expected: 1 one hit per place, with `chat`, `title`, `where`, `entry`, `snippet`, `archived`, `changedAt`, `archivedAt`, last three as in the chat list. Archived chat only in the second call, `archived` true, `archivedAt` set. Others: false, null. 2 exit 0, empty `hits`. Web as CLI.

### TC14 Bad files and bad messages

Covers: R1.4-R1.8

1. Chats `A`, `B`, `C`. `down`. Break the JSON of an entry of `A`. In `B` set an author `{"kind":"agent","handle":"term_x","agent":"codex","model":null}`. Hash `A`. `up`. `chat list --json`, `chat read` of all.
2. `human`: `chat send A "x"`.
3. `chmod 500 <data>/chats/C`. `chat send C "x"`. `chmod 700`.
4. `chat send C` with blanks only, then 65537 bytes from stdin.

Expected: 1 `A` unreadable by id, others read, `B` shows another agent, hash equal. 2, 3 exit 18, says so, no send in the log, nothing new in `C`. 4 exit 10, reason named, nothing stored.

### TC15 "AI help" is now "Form help"

Covers: R12.1-R12.7, R12.10

1. `down`. In `settings.json` write an `aiHelp` value `codex` with one history entry, in the list format of `crates/pernix-engine/src/settings.rs`. `up`. `settings form-help`, `settings ai-help`, `settings help-chats`.
2. `settings form-help --agent claude`, `down`, `up`, read. `--unset`, read.
3. `settings help-chats --agent opencode`, read, `--unset`. `foreman`: both settings without, then with `--quote "Yes"`. `agent`: both.
4. `down`, make the `aiHelp` value unreadable, `up`, read. Look at the file.
5. Headless Playwright, desktop and phone: Settings page, change "Form help". Expert form: AI help fills in a draft (`reply` of `fake-claude`).

Expected:

- 1: `codex` in the first two, history kept, `help-chats` = `claude`, `opus`, `medium`. 2: newer value survives, then `claude`, `haiku`, `low`.
- 3: human exit 0. Foreman refused without quote, then exit 0. Agent refused.
- 4: default used, old value still in the file. 5: words "Form help", no "AI help" left, both work, captures in the report.

### TC16 Web API and live events for part 2

Covers: R7.2, R13.1-R13.8

Two streams `S1`, `S2` and one CLI `watch` of the foreman open.

1. Each route of design section 3, table "Routes", by the web session, in the order setup, new, answer, second message, stop, again, agent, archive, activate, archive, delete. Setup once with `agent` in the body. Settings and agents too. `reply` and `/api/help/me` also.
2. Compare each body with "Data". Repeat one `POST /messages` with the same `Idempotency-Key`.
3. Provoke each `code` of "Errors and refusals" that no case above saw.
4. During 1: read `S1`, `S2`, `watch`, `fake-orca.log`.
5. Chat with 5 entries: `GET /api/chats/<C>?limit=2`, then `before=<first n>`.
6. Close `S1`. Answer arrives. Open `S1` with its `Last-Event-ID`. Then with an unknown id.
7. `newAnswer` in `GET /api/chats`. `POST /seen`. Same list in a second web session. `help(HA)` and `foreman`, raw: `POST /seen`.
8. Setup waits, then a turn waits: `terminal` of both to `POST /api/terminal/focus`.

Expected:

- 1, 2: status and fields as designed. Setup 202, state `starting`. Times in ms. `reply`, `/api/help/me` absent on the web listener. Repeat: same turn, no second entry.
- 3: status, `kind`, `code`, sentence without internal words. Not `windows`: see last table.
- 4: both streams get `chat` with `change` for created, turn, title, agent, archived, active, seen, deleted, a new `wait` as `turn`, and `help` at each setup state, `starting` included. `watch` prints nothing, no doorbell send.
- 5: newest 2, `earlier` true, then older ones. 6: missed events once, or `resync`.
- 7: true, then false in both sessions, `seen` event. Agents refused. 8: 204 with the current handle.

## Left to tests and review

QA checks that each test exists and is green on the PR head.

| Requirement | Why not by hand | Proof |
| --- | --- | --- |
| R2.10 | document | review of `docs/adr/0001-service-starts-help-terminals.md`, `nospawn.rs` |
| R2.9, one argument | fake log joins by spaces | `help_chats.rs`, question with quotes |
| R3.7, hidden entry | fakes show no window | C1, foreman |
| R4.2, no permission question | needs real agents | C2, foreman. `help_command` test |
| R4.6, R3.3: code `windows`, state `unsupported` with its text | no Windows computer | `help_refused_on_windows` in `crates/pernix-daemon/tests/help_chats.rs`, runs on every system. Table of setup states in `help.rs` of `pernix-engine` (`src` or `tests`) |
| R6.4, every route | too many | `help_is_read_only` walks `ROUTES` |
| R6.7, unreadable chain, reused first handle | needs a scripted process table | `help_rights.rs` H6, H7, H18 |
| R6.12 | document | review of `docs/architecture/help-chats.md` |
| R6.15, gap until Orca lists the run | order of two reads | `help_rights.rs` H23, H24 |
| R6.13, local commands of the person and of agents | would act on services and worktrees | `help_local_acts` in `crates/pernix-cli/tests/help.rs`, H26 |
| R10.6 | race | turn table test |
| R11.4 | | TC2 step 2 |
| R12.8, R12.9 | small, no own flow | one test each, design section 7 |
| R15.1-R15.3 | document | review: attachment, human's approval before merge, part B |

## Changelog

- 2027-01-01: first draft.
- 2027-01-01: foreman's seven additions to design section 3: G1 `changedAt`, `archivedAt` in hits (TC13). G2 `wait` (TC3, TC7). G3 setup with agent (TC1, TC16). G4 `starting` (TC1). G5 `unsupported` (table). G6 `label` of files (TC2). G7 setup without Orca (TC1).
- 2027-01-01: coordinator's objections: names, states, codes as in the changed design (TC1, TC2, TC3, TC7, TC13, TC16). Windows tests named. Rig passes the shipped instructions. `chat delete` without terminal: exit 2 (TC12).
- 2027-01-01: rig empties `hostScope.omittedHostIds` (Preconditions).
