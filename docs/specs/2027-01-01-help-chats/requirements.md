---
status: approved
createdAt: 2027-01-01T12:51:14Z
updatedAt: 2027-01-01T13:16:46Z
approvedAt: 2027-01-01T13:16:46Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Help chats 1: the chats and their commands

**Spec ID:** 2027-01-01-help-chats

## Introduction

Item it_d91e4d3f3a, part 1 of 6 of it_e7e6faa9c1. Human asks Pernix a question without creating an item. Built-in help agent answers in a chat. This part: chats, agent, rights, commands, web API. No screen.

Words: **help terminal** = Orca terminal the service opened for a chat or for setup. **Help agent** = agent in it. **Turn** = one question and its answer. **Begun** = agent has started work on the question. A turn **runs** while it is waiting to start, working or waiting at the computer (R9.9).

## Facts

- **F1.** Service starts no terminal today; writes three things to Orca. (`docs/architecture/watch-doorbell.md:84`, `crates/pernix-daemon/tests/nospawn.rs`)
- **F2.** Caller outside Orca without agent claim counts as human. Same for a pane Orca lists without agent. (`crates/pernix-api/src/routes.rs:959`, `:983`)
- **F3.** Coordinator of an Orca run with no open assignment or unsettled dispatch counts as foreman. (`crates/pernix-engine/src/verify.rs:174`)
- **F4.** Expert write guard is an environment variable read by the CLI; a shell can unset it. (`crates/pernix-cli/src/http.rs:145`)
- **F5.** Orca restart can change a handle. Expert wait looks for old handle only, loses answer (it_b27819d3ce). (`crates/pernix-cli/src/expert_ask.rs:1065`) Lookup that knows new handles exists. (`crates/pernix-engine/src/identity.rs:495`)
- **F6.** Orca cuts agent's last message at 8000 characters. (`crates/pernix-orca/src/schema.rs:288`)
- **F7.** "AI help": `claude` or `codex`, default `claude`, `haiku`, `low`; changes kept under `aiHelp`. (`crates/pernix-model/src/role_agent.rs:19`, `:83`, `crates/pernix-engine/src/settings.rs:73`)
- **F8.** Item limit and "Pause agents" look only at items. (`crates/pernix-engine/src/core.rs:5034`, `:1516`)
- **F9.** Quote is checked for length and not blank only. (`crates/pernix-model/src/text.rs:263`)
- **F10.** "Show in Orca" route exists, UI only. (`crates/pernix-api/src/routes.rs:254`)
- **F11.** Live test (`live-report.md` on it_e7e6faa9c1): Claude and Antigravity ask once about the folder, OpenCode doesn't. Hidden entry keeps terminals alive. Options never proven to refuse a write. Open chat needs 120 to 370 MB.
- **F12.** Service places a caller by its chain of processes, so a process that only drops variables stays placed in its Orca terminal. Fully detached process, or text typed into another plain terminal through `orca`, counts as human: accepted risks R4.11, RR1, RR2. (`crates/pernix-api/src/peer/mod.rs:8`)

## Goals

- **G1.** Human holds complete chat with Help from command line. Foreman reads and searches chats there.
- **G2.** Help agent can't change the board, whatever it reads, claims or starts in Orca. Limit: R6.12.
- **G3.** Every question ends in an answer, a stop, or "No answer" with reason. Restarts included.
- **G4.** Part 2 (it_d67ccd24cc) builds its screen on this web API without changing it.

## Non-goals

- **NG1.** Anything in `web/`, except what the renamed setting would break.
- **NG2.** Board changes and their cards: part 3.
- **NG3.** Agents that Help starts in projects: part 4.
- **NG4.** Filling in forms: part 5.
- **NG5.** Questions from other agents: part 6.
- **NG6.** Help on Windows. Only the refusal (R4.6) and its state (R3.3).

## Requirements

### Requirement 1: Chats as files

1. System SHALL keep each chat as plain files on this computer, outside every repo, never in git.
2. Chat SHALL hold title, active or archived with the time of archiving, its agent, model and effort, and every message with author, time and, for answers, the agent, model and effort that wrote it.
3. System SHALL keep a chat until the human deletes it. Archiving and idle closing SHALL delete nothing.
4. WHEN service restarts THEN all chats SHALL read as before.
5. IF one chat can't be read THEN system SHALL name it as unreadable, leave its files unchanged, and serve all others.
6. IF a message can't be stored THEN system SHALL refuse it, say so, and send nothing to an agent.
7. IF a message is blank or over the size limit THEN system SHALL refuse it and name the reason.
8. Who opened a chat and who wrote a message SHALL be stored as data, in a form that can name other agents later. Part 6 SHALL need no change of stored files. In this part only the human opens chats, and only human and Help write.

### Requirement 2: Help agent and its terminal

1. Help SHALL be a built-in role with own instructions, working in `~/.pernix-help`, tied to no project.
2. Each chat SHALL have at most one help terminal.
3. WHEN a question arrives and the chat has no terminal THEN system SHALL start one and give the agent the chat's earlier messages.
4. WHILE a help terminal is open and idle WHEN next question arrives THEN system SHALL use the same one.
5. WHEN no turn runs for the idle time THEN system SHALL close the terminal. Starting value 15 minutes.
6. System SHALL hold one hard limit for open help terminals, in one place, over all chats. Starting value 3. Terminals being started or used for setup SHALL count.
7. IF the limit is reached THEN system SHALL close the terminal idle longest and start the new one. IF none is idle THEN question SHALL wait to start, chat SHALL say so, and it SHALL start when a terminal is free, oldest question first.
8. IF start or send fails before the turn has begun THEN system SHALL retry at most once by itself.
9. Text from a chat SHALL never go through a shell or into a start command.
10. What the service may start, with which fixed text, and what stays forbidden SHALL stand in an ADR. Existing no-spawn tests SHALL still hold for everything else (F1).
11. A terminal with a running turn, one waiting for a permission and one waiting for the setup question SHALL count as working. System SHALL never close them for the limit or the idle time.

### Requirement 3: Setup

1. One command SHALL set up Help: create the folder without a git repository, write the instructions, add one Orca entry, start the chosen agent for its question about the folder. Setup SHALL optionally take an agent with model and effort, from the page and by command. System SHALL check them like the "Help chats" setting and store them as that setting in the same step. IF the check fails THEN system SHALL store nothing and start nothing.
2. WHEN setup runs again THEN system SHALL reuse folder and entry and add no second entry.
3. System SHALL report one state: not supported, on Windows, with the sentence of R4.6; not set up; starting, from the start of setup until the agent asks about the folder or is ready; waiting for an answer at the computer, with the agent's name; ready; no usable agent, with a reason per agent ("Not installed", "Not signed in", "Can't use Pernix yet"). Every open page SHALL get the same state, starting included, also after a restart of the service.
4. WHEN the agent asks nothing about the folder THEN setup SHALL go from starting straight to ready.
5. IF the person declines, closes the terminal, or the agent ends THEN state SHALL return to not set up with the reason, and setup SHALL be repeatable.
6. IF Orca isn't reachable THEN setup SHALL be refused with a reason of its own, which page and command can tell from other refusals, and not report ready.
7. Entry SHALL be visible during setup. After it, entry SHALL be hidden only if "Show in Orca" still brings a help terminal to the front; else it SHALL stay visible.
8. IF Help isn't ready WHEN a question is sent THEN system SHALL refuse it with the state of R3.3 and the setup command. On Windows R4.6 holds.
9. WHEN a later chosen agent asks about the folder THEN the chat SHALL show the waiting state of R9.8.
10. WHEN Pernix is updated THEN Help SHALL use the new instructions without a new setup.
11. WHILE the agent waits for its question about the folder THE state text SHALL tell the person to choose Yes. No text SHALL mention which answer is preselected.
12. Human SHALL run setup; foreman only with human's quote, as for global settings today; others SHALL be refused.

### Requirement 4: Which agents run

1. System SHALL start Claude, OpenCode and Antigravity with the options proven in the live test. Antigravity SHALL NOT run in its auto mode.
2. Reading the board and files of other projects SHALL raise no permission question with these options. This SHALL hold for every project Pernix has when a question is sent, also one added after setup or while the chat's terminal is open.
3. IF chosen agent isn't installed or signed in THEN system SHALL start nothing, name agent and reason, and keep the question.
4. IF agent, model or effort isn't available THEN choosing it SHALL be refused with the reason and change nothing.
5. System SHALL NOT switch to another agent, model or effort by itself.
6. WHEN used on Windows THEN setup and questions SHALL be refused with one clear sentence.

### Requirement 5: Codex

Separate on purpose: human's answer is open. First decision counts until then.

1. IF Codex is chosen for Help THEN system SHALL refuse with "Can't use Pernix yet" and start nothing.
2. The reason SHALL show for Codex in R3.3 and wherever agents for Help are listed.

If he says yes, R5.1 and R5.2 are replaced by: Codex starts only after a check, before each start, that a second socket is refused; IF the check fails THEN Codex doesn't start and the reason is named.

### Requirement 6: Rights

1. System SHALL record a terminal as help terminal when it opens it, and check that on every command before any other identity.
2. Help agent SHALL read everything an agent may read today, and all chats.
3. Help agent SHALL reply only in its own chat, and only to the running turn.
4. Every other change SHALL be refused by the service with a text that says Help can't do it, and change nothing. Includes settings, threads, items, approvals, merges, records, chats, sign-ins and a new UI session.
5. R6.4 SHALL hold when the agent drops or changes its claim or environment variables, calls the API without the CLI, or coordinates its own Orca run. It SHALL never count as human or foreman (F2, F3, F4).
6. R6.1 to R6.5 SHALL hold after a restart of Orca, with a new handle, and after a restart of the service.
7. IF a caller is in an Orca terminal and system can't tell which one THEN every change SHALL be refused with the reason.
8. WHEN a help terminal is closed and Orca reuses its handle or pane THEN the new agent there SHALL have its normal rights.
9. No right SHALL rest on start options or instructions (F11).
10. A sentence in a chat SHALL never count as a quote of the human, for any agent (F9). Instructions of Help and the Pernix manual SHALL say so; service SHALL refuse every quote a help agent passes.
11. Only the help agent of a chat SHALL reply in it. A reply from anyone else SHALL be refused.
12. Known limit, to be written in the docs: Help runs as his own user with a shell. The limits stop mistakes and simple tricks, not a determined program: a process fully detached from its terminal, or a command typed into another plain terminal, still counts as human (F12).
13. A person in a normal terminal outside Orca SHALL keep all rights of today, also while Help works.
14. IF a command comes from any process in a help terminal without claim, without Orca variables or without both THEN system SHALL recognise it as Help or refuse it under R6.7. It SHALL NOT take it for the human.
15. Workers of an Orca run that a help agent coordinates SHALL be refused every change as in R6.4, and SHALL NOT reply in a chat.

### Requirement 7: Commands

1. `pernix chat` SHALL offer: new, send, list, read, search, archive, make active, delete, stop, ask again, change agent, reply. Each with `--help`; reads also with `--json`.
2. Human SHALL be able to do everything the web API of R13 offers, except bringing a terminal to the front.
3. `list` SHALL show active chats; archived ones only when asked for.
4. Foreman SHALL read and search all chats. Every other `pernix chat` command SHALL be refused for the foreman, with or without a quote. Setup: R3.12.
5. Agents other than foreman and Help SHALL be refused on every `pernix chat` command.
6. WHEN a message is written in an archived chat THEN the chat SHALL become active again.
7. Delete SHALL work only on an archived chat and only for the human, after a confirmation that it can't come back and that the agent program keeps its own copy.
8. WHEN a chat is deleted THEN its files SHALL be gone, its terminal closed, and it SHALL appear in no list, search or API answer.
9. IF a chat doesn't exist THEN the command SHALL say so with the exit code for not found.
10. WHEN a chat is archived while a turn runs THEN system SHALL stop the turn (Requirement 10), then archive.

### Requirement 8: Search and title

1. Search SHALL find part of a word, any case, in titles and messages.
2. Archived chats SHALL be searched only when asked for, each time anew.
3. Each hit SHALL name chat, title, active or archived, when it last changed, when it was archived, and where it matched.
4. WHEN nothing matches THEN search SHALL return an empty result, not an error.
5. WHEN first question is stored THEN title SHALL be its first words at once.
6. THEN system SHALL ask a one-off agent for a short title, with JSON schema output and the "Form help" setting. It SHALL NOT delay the answer.
7. IF that fails, is blank or doesn't fit THEN first words SHALL stay, without an error in the chat.

### Requirement 9: Answers

1. Help SHALL be able to send short lines during a turn, then one answer as a whole.
2. Answer SHALL carry its sources as data: item, page or file each. A file source SHALL keep its full path and carry a name for display, made by the service: repo name plus path in the repo, else the full path. Items to show as cards SHALL be data too, by id. IF one is malformed THEN reply SHALL be refused and agent told why.
3. IF the agent ends its turn without a reply THEN system SHALL take its last message as the answer and mark it. IF Orca cut it THEN the mark SHALL say so (F6).
4. IF there is no text at all THEN turn SHALL end as "No answer" with the reason.
5. Reasons SHALL cover at least: agent missing, not signed in, could not start, ended, terminal closed, Orca not reachable, computer restarted, ended without text.
6. A question SHALL never be sent twice after its turn has begun, except by "ask again".
7. Ask again SHALL work after "No answer" and after a stop, start a new turn with the same question, and keep the earlier result visible.
8. WHILE the agent waits for a person's permission or answer THE turn SHALL show as waiting at the computer, not as "No answer", and stop SHALL work. Turn and its chat in the list SHALL say as data what the agent waits for: trust in the folder, a permission, a sign-in, or something else. The sentence for the person SHALL stay.
9. A turn SHALL always be in exactly one state: waiting to start, working, waiting at the computer, answered, stopped, no answer.
10. IF a message or ask again is sent while a turn runs THEN system SHALL refuse it, say that an answer is running and can be stopped, and store nothing.
11. No clock SHALL end a turn. WHILE Orca says the agent works or waits for a person THE turn SHALL go on. WHEN the terminal is gone or the agent is idle without an answer THEN the turn SHALL end as in R9.3 or R9.4. WHILE Orca isn't reachable THE begun turn SHALL stay as it is.

### Requirement 10: Stop

1. WHEN a turn is stopped THEN the agent SHALL stop working and turn SHALL show as stopped. Short lines already there SHALL stay.
2. IF the agent doesn't stop THEN system SHALL close its terminal. Nothing it started SHALL go on.
3. IF a reply arrives after the stop THEN system SHALL refuse it.
4. WHEN next question comes after a stop THEN chat SHALL go on with earlier messages.
5. IF no turn runs THEN stop SHALL say so and change nothing.
6. IF answer and stop arrive together THEN exactly one SHALL win, and chat SHALL show that one.
7. WHEN a turn waiting to start is stopped THEN its question SHALL NOT be sent.

### Requirement 11: Change of agent

1. Human SHALL change agent, model and effort of a chat between two messages.
2. Chat SHALL store the change in its place: from, to, time.
3. WHEN next question comes THEN the new agent SHALL get the earlier messages, and the old terminal SHALL be closed.
4. IF a turn runs THEN change SHALL be refused, say that an answer is running, and change nothing.
5. New chat SHALL start with the "Help chats" setting unless another agent is given. Later changes of the setting SHALL NOT change existing chats.

### Requirement 12: Settings, pause, limit

1. Two settings SHALL replace "AI help": "Help chats" (answers questions) and "Form help" (expert form and chat titles). Each holds agent, model and effort as one unit.
2. Commands SHALL read, set and unset both. Human may write; foreman with human's quote; others refused, as today.
3. "Help chats" SHALL accept the agents of R4.1, plus Codex only as Requirement 5 says. "Form help" SHALL accept those of today (F7).
4. WHEN a computer with an "AI help" value is updated THEN "Form help" SHALL have the same value and its history. "Help chats" SHALL start at its default (R12.10).
5. IF there was no value THEN "Form help" SHALL use today's default (F7). IF the old value is unreadable THEN it SHALL stay in the file, and the default applies.
6. WHEN the service starts again THEN the move SHALL NOT happen twice or overwrite a newer value.
7. Settings page and expert form SHALL work as before after the rename.
8. Help chats SHALL NOT count as items in progress, and the item limit SHALL NOT hold them back (F8).
9. WHILE agents of a project are paused THE help chats SHALL go on.
10. Default of "Help chats" SHALL be `claude`, `opus`, `medium`.

### Requirement 13: Web API and live events

1. Web API SHALL give part 2: setup state (R3.3) and start of setup, with agent, model and effort if given (R3.1); list of active and, on demand, archived chats; one chat with messages, turn state, what a waiting turn waits for (R9.8), sources, marks and agent changes; search; new, send, stop, ask again, archive, make active, delete, change agent; agents that can be chosen with reasons; both settings.
2. API SHALL give for a help terminal what "Show in Orca" needs, in setup and in a waiting turn (F10).
3. WHEN a chat, a message, a turn state, a title or the setup state changes THEN every open page SHALL get a live event, without reload, on computer and phone.
4. A long chat SHALL load newest messages first, earlier ones on demand. WHEN a page reconnects THEN it SHALL get missed changes or be told to load again.
5. Service SHALL remember per chat whether the human has seen the newest answer, same on computer and phone. API and live events SHALL give it, so that part 2 shows a new answer while its window is hidden.
6. Live events of chats SHALL NOT wake the foreman or any agent.
7. Human's rules of R6 and R7 SHALL hold on the web API as on the command line.
8. Answer SHALL become seen when the human opens the chat on a page or reads it by command. Reading by foreman or Help SHALL NOT change it.

### Requirement 14: Restarts

1. WHEN Orca restarts during a turn and the agent lives THEN its answer SHALL arrive, also with a new handle (F5).
2. IF the terminal is gone after an Orca restart THEN a begun turn SHALL end as "No answer" with the reason.
3. WHEN the service restarts during a turn THEN the turn SHALL go on, and a reply or end in the meantime SHALL NOT be lost.
4. WHEN the Mac restarts THEN a begun turn SHALL end as "No answer" with the reason. One not begun SHALL be sent once.
5. WHEN a question comes after any restart without a living terminal THEN system SHALL start a new one with the earlier messages.
6. After a restart system SHALL NOT leave a help terminal open that belongs to no chat, and the limit of R2.6 SHALL count living ones.

### Requirement 15: Instructions go to the human first

1. Full text of the instructions SHALL be attached to it_d91e4d3f3a as `help-instructions.md` during design.
2. Nothing that writes this text into the product SHALL be merged before the human approved it.
3. Text SHALL cover his four responsibilities in it_e7e6faa9c1, state only what this part can do, and mark sentences that parts 3 to 6 add.
4. Shipped text SHALL be the approved text, word for word.
5. Text shipped in this part SHALL hold no sentence marked for later parts, and say nothing about starting agents or workers.

## Constraints

- Chats stored by this part stay readable when parts 3 to 6 come.
- Lookup of terminals: the one that knows new handles. No copy of the expert wait (F5).
- Tests: repo's fakes, scratch data dir, scratch help folder. Never the real home folder, orca or agents. No test that depends on time.
- Texts for persons: short, plain, no internal states.
- Reuse existing agent, model and effort checks, availability check, terminal start and close.

## Changelog

- 2027-01-01: first draft.
- 2027-01-01: foreman's answers folded: Q1 R2.7, R2.11; Q2 R9.10; Q3 R1.8, R3.12, R7.4; Q4 R7.10; Q5 R12.10; Q6 R13.5, R13.8; Q7 R9.11; Q8 R6.15, R15.5. Coordinator objections: R3.11, R4.2, R6.7, R6.12 to R6.14, G1. Codex stays refused (Requirement 5).
- 2027-01-01: foreman's seven additions from part 2: G1 R8.3; G2 R9.8, R13.1; G3 R3.1, R13.1; G4 R3.3, R3.4; G5 R3.3, R3.8, NG6; G6 R9.2; G7 R3.6.
