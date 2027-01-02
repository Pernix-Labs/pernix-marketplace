---
status: approved
createdAt: 2027-01-01T13:12:02Z
updatedAt: 2027-01-02T09:01:29Z
approvedAt: 2027-01-01T13:20:39Z
completedAt: 2027-01-02T09:01:29Z
---

# Tasks: Help chats 1: the chats and their commands

**Spec ID:** 2027-01-01-help-chats
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) **Item:** it_d91e4d3f3a

## DAG shape

```
1 ──────> 2 ─> 3 ─> 4 ─> 5 ─┬─> 6 ──┐
8 ─┬──────^                 └─> 7 ──┼─> 10 ─┬─> 11 ──┬─> 13 (waits for the human)
   └─> 9 ───────────────────────────┘       └─> 12 ──┘
```

- Live workers <= 2: 1 beside 8, then 9 beside one of 2 to 7, 6 beside 7, 11 beside 12. 2 waits for 1 and 8. Tasks without a dependency path between them share no file.
- **Rights first:** 5 (service) and 6 (CLI) are done before 10, the only task that lets the service open a terminal. 9 only adds functions nobody calls.
- **Task 13 is not dispatched before the coordinator has the human's answer to `help-instructions.md`.** Nothing waits for it. No other task writes this text.
- **Until 13:** instructions are a service option, `Opts.help_text: Option<&'static str>`. `main.rs` passes `None`: setup and questions are refused with `help-not-ready`, reason "Help has no instructions yet.", no terminal opens. Tests pass `Some("TEST INSTRUCTIONS")`. The item is merged only after 13, so no person ever sees this reason.
- **Service options of Help**, all added in task 4 beside each other in `Opts`: `help_text`; `help_folder: Option<PathBuf>`, `main.rs` passes `.pernix-help` in the home folder, `None` without a home folder, then setup is refused like a folder that can't be made; `help_windows: bool`, `main.rs` passes `cfg!(windows)`. `Daemon` in `crates/pernix-daemon/tests/support/mod.rs` has the same three fields for tests and the QA rig, defaults: `Some("TEST INSTRUCTIONS")`, a folder in its scratch dir, `false`.
- **Start gate of 1:** met. Requirements and design with G1 to G7 are approved.
- **Codex (R5):** rule and text "Can't use Pernix yet" stand once in product code, in `codex_gate()` (task 8). Setting, choice for a chat or setup, list of agents and start ask it. Tests outside `crates/pernix-rules/src/help.rs` compare with what `codex_gate()` returns, never with the text.
- **A yes of the human changes** only `crates/pernix-rules/src/help.rs` (`codex_gate()` and the Codex command in `help_command`) with its unit tests, and TC1 and TC6.
- **Closeout:** `closeout.md` names the `no-agent` rule of task 4, step 8, as an addition to the design (foreman's decision, no new version of the design).

## All tasks

- Read first: design sections named in task, requirement numbers named in task, this section, STANDARDS block of dispatch. Code contradicts them: `orca orchestration ask`, never guess. Line numbers may be old, find by name.
- **Section 3 of the design is fixed.** Part 2 (it_d67ccd24cc) builds on it. Change of a route, field, event or code: ask, it goes to the foreman first. Nobody changes it alone.
- `PROTOCOL` becomes 18 (task 1). it_739c2ce8d2 may raise it too: who merges second takes the next number.
- Write only files on Files line. Compiler or failing test names another file: ask first.
- Never real `orca`, `claude`, `codex`, `agy`, `opencode`, installed `pernixd`, its data dir, `~/.pernix-help`. Fakes, scratch HOME, scratch data dir, scratch help folder only.
- Tests: only those a task names (pe_1ddfadf6eb). No sleep, no fixed wait, no wall clock: clock, entropy, process table injected.
- **Windows:** CI runs Rust tests and clippy there too, and Help is refused there (R4.6).
  - Tests that need a help terminal, a scripted process table or a fake agent get `#[cfg(unix)]`, as in `crates/pernix-daemon/tests/bell.rs`; a file with only such tests gets `#![cfg(unix)]`, as `system.rs`. Helpers and imports used only by them get the same. These are: `help_rights.rs`, `peer::handles` and the table of `label` (5), `help_local_acts` (6), new tests of `help_chats.rs` in 10, `chat.rs` (11), `help_title.rs` (12).
  - All other new tests run on Windows too: tasks 1, 2, 3, 4, 7, 8, 9, 13, `parity.rs`, test of `HELP_COMMANDS`. Product code compiles there without warnings.
  - Paths in tests come from the scratch dir by `Path::join`. Paths in the JSON samples (`/p/README.md`) are only data, no test opens them. Fakes are compiled programs: `fake-orca`, `fake-claude`, `fake-tool`. A fake as `#!/bin/sh` script only in a `#[cfg(unix)]` test.
- Load: `CARGO_TARGET_DIR` and pnpm store and cache in scratch. Heavy commands `nice -n 15`, one at a time, hard timeout, `CARGO_BUILD_JOBS=4`, `--test-threads=4`, vitest `--maxWorkers=2`.
- **Rust gate**, each its own command: `cargo fmt --all --check`; `cargo clippy -p <crates touched> --all-targets --locked -- -D warnings`, same with `--all-features`; `cargo test -p <crate> --all-features --locked <targets on Gate line> -- --test-threads=4`.
- **Web gate** in `web/`, pnpm only: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest on named files.
- Full workspace suite runs in CI.
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag. Quoted heredocs only. Delete scratch by literal path before `worker_done`.
- Agents: clear tasks `claude-haiku-5-5` high. Rights, lane, turn table `claude:opus:medium`.

## Tasks

- [x] 1 Types of chats and help, refusal `chat`, PROTOCOL 18
  - Files: crates/pernix-model/src/chat.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/src/role_agent.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/errors.rs, crates/pernix-cli/src/conn.rs, crates/pernix-cli/src/out.rs, web/src/api, web/src/text/rules.ts, web/src/text/rules.test.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: every later task uses these types (R1.2, R1.8, R3.3, R9.2, R9.5, R9.9). Read design sections 3 "Data", "Live events", "Errors and refusals", and 4.
  - Steps:
    1. `chat.rs`: `ChatId` (`ch_` + 10 hex, as the message id), types of `chat.json` and the entry files, wire types `HelpView`, `HelpAgent`, `ChatHead`, `ChatView`, `Turn`, `Hit`, event data, field names exactly as section 3. Author: unknown `kind` reads as another agent.
       G1: `Hit` has `changedAt`, `archivedAt`. G2: `Turn`, `ChatHead` and the entry file have `wait`, the existing `WaitKind` of `wire.rs`, `null` in every state but `waiting-at-computer`; `detail` stays. G4, G5: `HelpView.state` also `starting` and `unsupported`; `terminal` only in `waiting`. G6: stored and sent source of kind `file` has `label` beside the full path; the source in the body of `reply` is a type of its own without `label`.
    2. `HELP_CHAT_AGENTS` beside `AI_HELP_AGENTS`: the agents Help knows, `claude`, `opencode`, `antigravity`, `codex`. It doesn't say which may run: `codex_gate()` does.
    3. `RuleError` variant `chat` with the codes, statuses and messages of the table in section 3. `help-not-ready` carries `help: HelpView`. G7: `orca-unreachable`, 409.
    4. `PROTOCOL` 18 in `pernix-api/src/lib.rs` and `pernix-cli/src/conn.rs`. Generated files only by `write_ts` (`cargo xtask gen-ts`).
  - Tests: JSON samples of section 3 in `wire_roundtrip.rs`; unknown author kind.
  - Acceptance: samples of section 3 parse and print back the same.
  - Gate: Rust gate, `pernix-model` (`--test wire_roundtrip --test ts`), `pernix-api` (`--lib`). Web gate, `rules.test.ts`.

- [x] 2 "AI help" becomes "Form help", new setting "Help chats"
  - Deps: 1, 8
  - Files: crates/pernix-engine/src/settings.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/settings.rs, crates/pernix-api/src/assist.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/errors.rs, crates/pernix-daemon/tests/assist.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/tests/settings.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-cli/tests/alloc.rs, docs/architecture/experts.md, docs/architecture/store.md, src/pernix/skills/pernix/SKILL.src.md, pernix/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, web/src/client/settings.ts, web/src/client/http.test.ts, web/src/system/AiHelp.tsx, web/src/system/AiHelp.test.tsx, web/src/system/ExpertForm.tsx, web/src/system/RoleDefaults.test.tsx, web/e2e/ai-help.spec.ts, web/e2e/experts.spec.ts, web/e2e/foreman.spec.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: two settings replace one, no value lost (R12.1 to R12.7, R12.10). Read design section 7.
  - Steps:
    1. Key `aiHelp` stays in the file and means "Form help". New key `helpChats` through the same functions (`ai_help`, `set_ai_help`), default `RoleAgent::builtin()`, agents `HELP_CHAT_AGENTS`. One entry check in `core.rs` for "Help chats", also used by tasks 3 and 10: for `codex` it asks `pernix_rules::help::codex_gate()`, its text is the reason of `agent-unusable`. `agents` of the setting's view leaves out an agent the gate refuses.
    2. Routes: `ai-help` renamed to `form-help`, plus `GET`, `PUT /api/settings/help-chats`. Type names `AiHelp*` stay.
    3. CLI `settings help-chats`, `settings form-help`, hidden alias `ai-help`.
    4. Web: path constant and the words named in section 7 only. No new row. Skill copies by `node scripts/build.mjs`.
  - Tests: `settings.rs`: old `aiHelp` value and history read as "Form help" after two starts, unreadable one stays and default applies. CLI: read, set, unset both; foreman without quote refused.
  - Acceptance: Settings page and expert form work as before; the words "AI help" stand in no text for persons.
  - Gate: Rust gate, `pernix-engine` (`--test settings`), `pernix-daemon` (`--test assist`), `pernix-cli` (`--test settings --test expert --test parity --test alloc`). `node scripts/build.mjs --check`. Web gate, `AiHelp.test.tsx`, `RoleDefaults.test.tsx`, `http.test.ts`. Then `pnpm run e2e:install`, `pnpm run build`, `pnpm run e2e --workers=2 ai-help.spec.ts experts.spec.ts foreman.spec.ts`, headless.

- [x] 3 Chat files, search and seen
  - Deps: 2
  - Files: crates/pernix-engine/src/chats.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/tests/chats.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: store of all chats, no terminal (R1.1 to R1.8, R7.6 to R7.8, R8.1 to R8.5, R9.10, R11.2, R11.5, R13.5). Read design section 4, section 5 "Turn", section 8 first point. Pattern: `messages.rs`, `write_atomic` in `roots.rs`.
  - Steps:
    1. Load, new, send, again, archive, activate, delete, agent change, seen, page of entries, search, reply, stop. All changes on `Core` under its lock, file first, then memory, then one `chat` event.
    2. Agent of a new chat and agent change: entry check of task 2. Send, again and agent change while a turn runs: `turn-runs`, nothing stored. Archive of a running turn: stop, then archive. Reply to an ended turn: `late`. Stop and reply set `wait` to `null` (G2).
    3. Search reads files off the core lock. Hits carry `changedAt`, `archivedAt` as the `ChatHead` (G1).
  - Tests: round trip and restart; damaged chat beside a good one; failed write (a file stands where the folder should be); search table; unknown author; stop against answer, one wins.
  - Acceptance: damaged chat's files are byte for byte the same, others served.
  - Gate: Rust gate, `pernix-engine` (`--lib --test chats`).

- [x] 4 Routes and live events
  - Deps: 3
  - Files: crates/pernix-api/src/chats.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/sse.rs, crates/pernix-api/src/assist.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/chats.rs, crates/pernix-daemon/src/main.rs, crates/pernix-daemon/tests/support, crates/pernix-daemon/tests/help_chats.rs, crates/pernix-cli/tests/parity.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: web API of part 2 (R4.3, R4.4, R4.6, R5.1, R5.2, R7.4, R7.5, R13.1, R13.3, R13.4, R13.6 to R13.8). Read design section 3 and section 6 "Availability".
  - Steps:
    1. All routes of section 3 except `reply` and `/api/help/me` (task 5). `POST /api/help/setup`, and send, new with text, again, answer `help-not-ready` until task 10: a question is stored only when Help is ready.
    2. Who may call: command table of the design. Foreman reads and searches, every other agent is refused.
    3. `GET /api/help/agents` through `Avail::state`, not `Assist::state`. For `codex` first `pernix_engine::rules::help::codex_gate()`, its text is the reason. No new dependency in `crates/pernix-api/Cargo.toml`: `pernix-engine` exports `pernix-rules` as `rules`.
    4. Events `chat` and `help` on the UI stream only.
    5. `parity.rs`: one list `CHAT_ROUTES_WITHOUT_COMMAND` holds the new routes. Task 11 empties it.
    6. The three options of Help in `Opts` and `Daemon`, see "DAG shape".
    7. `help_windows`: setup, send, new and again are refused with `windows` right after the check who calls, before chat, setup or Orca are looked at. `GET /api/help` answers `unsupported` with its text (G5). Only this option decides, no `cfg!(windows)` in a route.
    8. Addition to section 3 by the foreman: stored state `ready` and no agent usable: `GET /api/help` answers `no-agent` with `agents` and their reasons. Worked out at each read, never stored: `ready` again when an agent is back, no new setup. Only when every agent has a known reason (section 6): one with an unknown sign-in keeps `ready`. A question in this state (send, new with text, again): `help-not-ready` with this `HelpView`, nothing stored.
  - Tests: `help_chats.rs`: read, page with `before`, archive, delete, seen not changed by the foreman; event on the UI stream, none on a CLI stream; reconnect. Availability table, with one row for step 8: all reasons known `no-agent`, one sign-in unknown `ready`. `help_refused_on_windows` (R4.6), on every system, with `help_windows: true`: the four routes answer `windows`, `GET /api/help` `unsupported`, nothing stored.
  - Acceptance: answers equal the samples of section 3.
  - Gate: Rust gate, `pernix-api` (`--lib`), `pernix-daemon` (`--test help_chats --test routes --test web`), `pernix-cli` (`--test parity`).

- [x] 5 Rights in the service
  - Deps: 4
  - Files: crates/pernix-engine/src/help.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/verify.rs, crates/pernix-engine/src/identity.rs, crates/pernix-api/src/peer, crates/pernix-api/src/routes.rs, crates/pernix-api/src/chats.rs, crates/pernix-daemon/tests/help_rights.rs, crates/pernix-cli/tests/parity.rs, docs/architecture/help-chats.md
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: Help can't change the board (R6.1 to R6.15, R2.1 no project). Read design section 2 up to "Commands that act without the service", and "Limits and costs".
  - Steps:
    1. `help.rs`: read and write `terminals.json`, `help_of`, `runs`. Entries come only from the file so far; tests write it before start.
    2. `peer::handles`. Check as steps 1 to 5 of section 2, in `Who` and `AckWho`, before `seat`.
    3. Gate, `POST /api/chats/{id}/reply`, `GET /api/help/me`. Source and item check: `bad-source`. `label` of a file source (G6), function in `help.rs`, made when the reply is accepted, stored with the answer: repo on the board: its name, `/`, path in the repo, deepest repo wins; else, also for a path with `..`, the full path. `path` stays whole.
    4. The gap: a new coordinator handle counts as foreman only from a complete read of runs and workers.
    5. `help-chats.md`: R6.12, L1 to L5.
  - Tests: table H1 to H21, H23, H24; `help_is_read_only`; unit `peer::handles`. One table of `label`: in a repo, nested repo, outside, with `..`, repo removed after the answer.
  - Acceptance: with an empty list every caller is treated as before; all rows pass.
  - Gate: Rust gate, `pernix-engine` (`--lib`), `pernix-api` (`--lib`), `pernix-daemon` (`--test help_rights --test actors --test auth`), `pernix-cli` (`--test parity`).

- [x] 6 Rights for commands that act without the service
  - Deps: 5
  - Files: crates/pernix-cli/src/lib.rs, crates/pernix-cli/src/help_guard.rs, crates/pernix-cli/tests/help.rs
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: Help can't stop the service, close terminals or start workers through the CLI (R6.4, R6.5, R6.13). Read design section 2 "Commands that act without the service".
  - Steps: `acts_here(&Cmd)` without wildcard; one check in `dispatch` before the first branch; `GET /api/help/me`; service down: look in `<data>/help/terminals.json`; exit 10, for `daemon install` 75.
  - Tests: `help_local_acts`: H25, H26. The 2 s limit is injected.
  - Acceptance: refused command leaves no call in the log of the fakes; person and normal agent act as before, service up and down.
  - Gate: Rust gate, `pernix-cli` (`--lib --test help`).

- [x] 7 Turn table and life of a terminal
  - Deps: 5
  - Files: crates/pernix-engine/src/help.rs, crates/pernix-engine/src/chats.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/help.rs
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: core decides, nothing is started (R2.2 to R2.8, R2.11, R9.3 to R9.11, R10.1 to R10.7, R3.3 to R3.5, R3.11, R11.1, R11.3, R11.4, R14.1 to R14.6). Read design section 5 and "Error handling".
  - Steps:
    1. `help_job()` gives one job (start, type, escape, close, setup), `fold_help()` takes its result and each Orca snapshot. Constants `MAX_TERMINALS`, `IDLE_MS`, `REPLAY_MAX`. Boot id is a parameter. Tests pass snapshots and results by hand.
    2. `starting` mark before start, `sent` before typing. Replay text, cleaning of control characters.
    3. `wait` (G2) by `wait_kind` in `crates/pernix-engine/src/waits.rs`, stored with the turn's state. Another kind: new `wait`, event `chat` with `turn`. Every way out: `null`.
    4. Setup (G4): `setup.json` with `tries` as in section 5, states `not-set-up`, `starting`, `waiting`, `ready`. `tries` is counted before each start, second failure: `not-set-up` with reason. No free place: stays `starting`. Service start finds `starting` or `waiting`: table under "Setup". Event `help` at each change of `HelpView`. File can't be written during a run: row in "Error handling".
    5. `HelpView.text` in state `waiting` follows `wait_kind` of the agent's row. No new field. Another kind: new text, event `help`. After a service restart, until the first complete Orca list: sentence of `other`. `<Agent>` = its name:
       - `trust`: "<Agent> asks once whether it may work in this folder. Choose Yes at the computer."
       - `permission`: "<Agent> asks for a permission. Answer it at the computer."
       - `sign-in`: "<Agent> needs you to sign in. Sign in at the computer."
       - `other`: "<Agent> waits for an answer. Look at its terminal at the computer."
  - Tests: one table test drives the rows of section 5: limit, queue order, one retry, unclear send, fallback, cut, no text, new handle, other boot, orphan closed, `wait` set, changed and cleared. One table of setup states: each row of "Setup", restarts included, and the four texts of `waiting`.
  - Acceptance: no row types a question twice after `sent`. "Choose Yes" stands only in the text of `trust`.
  - Gate: Rust gate, `pernix-engine` (`--lib --test help --test chats`).

- [x] 8 Start commands
  - Files: crates/pernix-rules/src/help.rs, crates/pernix-rules/src/start_values.rs, crates/pernix-rules/src/lib.rs, crates/pernix-cli/src/role.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: fixed command per agent, no free text (R2.9, R4.1, R4.2, R5.1, R6.9). Read design section 6 and "pernix-rules: help.rs".
  - Steps:
    1. Move `check_values` and `opencode_model` from `role.rs` to `start_values.rs`, behaviour the same, `role.rs` imports them.
    2. `help_command`, `HelpCommand` with a private field, `HELP_COMMANDS`. Folder names through `shell_word`. `pub fn codex_gate() -> Result<(), &'static str>`, the only place with the rule and the text "Can't use Pernix yet"; `help_command` asks it for `codex`.
    3. Ignored test `print_help_commands` prints the command of each agent without `; exit`, for check C2.
  - Tests: exact text per agent, folder with an apostrophe, Codex refused.
  - Acceptance: no `orca` and no `pernix *` in any command.
  - Gate: Rust gate, `pernix-rules` (`--lib`), `pernix-cli` (`--lib --test role_start`).

- [x] 9 Orca writes, ADR and no-spawn tests
  - Deps: 8
  - Files: crates/pernix-orca/src/help.rs, crates/pernix-orca/src/lib.rs, crates/pernix-orca/src/cli.rs, crates/pernix-orca/src/fake, crates/pernix-orca/src/bin/fake-orca.rs, crates/pernix-orca/Cargo.toml, Cargo.lock, crates/pernix-daemon/tests/nospawn.rs, docs/adr/0001-service-starts-help-terminals.md, docs/architecture/watch-doorbell.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: only file that may write for Help (R2.9, R2.10, R3.7). Read design section 1, "pernix-orca: help.rs", section 9. Argv as `orca_write.rs` and `expert_ask.rs` of `pernix-cli`.
  - Steps:
    1. Functions of the design, argv only, through `Cli`. `HIDE_ENTRY = false`. `create` takes a `HelpCommand`: new dependency on `pernix-rules` (no cycle, it depends on `pernix-model` only).
    2. Fake Orca answers these verbs and logs argv.
    3. ADR text word for word from section 1. `nospawn.rs` as its table, `only_the_help_lane_calls_help_writes` included. `watch-doorbell.md` as written there.
  - Tests: argv of each call; text with quotes, `$()` and line ends is one argument.
  - Acceptance: nothing calls these functions yet.
  - Gate: Rust gate, `pernix-orca` (`--lib`), `pernix-daemon` (`--test nospawn --test bell`).

- [x] 10 Help lane and setup
  - Deps: 6, 7, 9
  - Files: crates/pernix-api/src/help.rs, crates/pernix-api/src/chats.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-engine/src/help.rs, crates/pernix-engine/src/core.rs, crates/pernix-daemon/tests/help_chats.rs, crates/pernix-daemon/tests/support
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: service opens, feeds and closes help terminals (R2.1 to R2.6, R3.1 to R3.12, R4.2, R9.8, R12.8, R12.9, R13.2, R14.1 to R14.6). Read design sections 5, 6, 9, and `bell.rs` as pattern.
  - Steps:
    1. Lane as `bell.rs`: job under lock, thread per terminal, fold, restart after panic. Close by `Focus::close`.
    2. Setup per section 5. `Opts.help_folder` and `Opts.help_text` as under "DAG shape". `manual/` from the four existing files with `include_str!`.
    3. Send, new, again and setup routes now work. State `no-agent` of task 4, step 8, still refuses a question. System page leaves the help folder out.
    4. `POST /api/help/setup` in the six steps and the order of design section 3 (G3, G4, G7): who; `windows`, then `orca-unreachable`; a setup runs: `202` with its `HelpView`, sent `agent` ignored; check `agent`, else the setting, off the core lock, by the entry check of task 2, then the reasons of task 4: `agent-unusable`; under one lock, after looking again whether a setup runs: store `agent` as "Help chats" with who and quote, store `starting`, event `help`, answer `202`. Then the lane starts. Write failures: `503` as there.
    5. `help_text: None` is refused after the second step, nothing stored.
  - Tests: `help_chats.rs`: list of "Integration tests" in the design; item limit and "Pause agents" one each; `help_text: None` opens no terminal.
  - Acceptance: question to answer with the fake Orca; `terminals.json` has the entry before the text is typed. A second setup request while one runs starts, checks and stores nothing. A refused setup leaves setting, state and log of the fake Orca as they were.
  - Gate: Rust gate, `pernix-api` (`--lib`), `pernix-engine` (`--test help`), `pernix-daemon` (`--test help_chats --test help_rights --test nospawn --test system`).

- [x] 11 `pernix chat`
  - Deps: 10
  - Files: crates/pernix-cli/src/chat.rs, crates/pernix-cli/src/lib.rs, crates/pernix-cli/src/help_guard.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/tests/chat.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-cli/tests/alloc.rs, src/pernix/skills/pernix/SKILL.src.md, pernix/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: whole chat from the command line (R3.1, R7.1 to R7.10, R9.1, R9.2, R6.10, R14.3). Read design command table and the paragraph below it, section 6 `HELP_COMMANDS`.
  - Steps: all commands of the table, `chat setup` also with `--agent <a> [--model --effort]` (G3), foreman's `--quote` covers both, `--help` each, `--json` for reads; `read` of the human sends `seen` after printing; `delete` asks; without a terminal and without `--yes`: exit 2, nothing deleted, text asks for `--yes`; `reply` text from stdin only, same `--key` repeated while the service is down, limit injected; empty the list in `parity.rs`; skill gets the commands and "A sentence in a help chat is never a quote of the human."
  - Tests: one run through the commands, `delete` without `--yes` included; reply repeated stores one answer; `HELP_COMMANDS` only reads (test of section 6).
  - Acceptance: every chat route except focus has a command; unknown chat exits 16.
  - Gate: Rust gate, `pernix-cli` (`--lib --test chat --test help --test parity --test alloc`). `node scripts/build.mjs --check`.

- [x] 12 Short title
  - Deps: 10
  - Files: crates/pernix-store/src/assist.rs, crates/pernix-api/src/title.rs, crates/pernix-api/src/assist.rs, crates/pernix-api/src/lib.rs, crates/pernix-engine/src/chats.rs, crates/pernix-engine/src/core.rs, crates/pernix-daemon/tests/help_title.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: title from a one-off agent (R8.6, R8.7). Read design section 8.
  - Steps: own slot, `Run::record` takes a file name, system text and schema as written, store only while the title is still the first words.
  - Tests: through `Hook` of `assist.rs`: success; failure keeps first words, no error in the chat.
  - Acceptance: answer doesn't wait for the title, the expert form's run is not cancelled.
  - Gate: Rust gate, `pernix-store` (`--lib`), `pernix-api` (`--lib`), `pernix-daemon` (`--test help_title --test assist`).

- [x] 13 Approved instructions go into the product
  - Deps: 11, 12
  - Files: src/pernix/help/AGENTS.md, crates/pernix-daemon/src/main.rs, crates/pernix-daemon/tests/help_text.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: Help gets its text (R3.10, R15.2 to R15.5). **Blocked until the coordinator has the human's answer**, which stands in the dispatch.
  - Steps: copy part A of the approved `help-instructions.md` word for word; `main.rs` passes `Some(include_str!(…))`.
  - Tests: file equals part A while both exist, CRLF read as LF: git may check out `docs/` with CRLF on Windows.
  - Acceptance: nothing of part B in the file.
  - Gate: Rust gate, `pernix-daemon` (`--test help_text --test help_chats`).

## Checks by hand before the merge

No tasks. The foreman does or orders both, with the real programs, before the merge. No worker runs them. Commands are those of design section 9.

- **C1 can run now**, needs no new code. Until it passes, `HIDE_ENTRY = false` and the entry stays visible.
- **C2 can run from task 8 on**, which prints the start commands. Best before 10 and 11, so a change of `help_command` or `chat reply` costs least.
- A change after a check is a small follow-up task on the files named: C1 `crates/pernix-orca/src/help.rs`, `crates/pernix-daemon/tests/nospawn.rs`; C2 `crates/pernix-rules/src/help.rs`, and for the reply form also the files of task 11 and the instructions, which the human sees again.

**C1: front with a hidden entry.** Needs the existing entry and the installed Pernix, no new code.

```sh
orca repo add --path "$HOME/.pernix-help" --kind folder --json      # only if `orca repo list` lacks it
orca terminal create --worktree "path:$HOME/.pernix-help" --title 'Help check' --command 'sleep 900' --json   # note the handle
orca repo hide --repo "path:$HOME/.pernix-help" --json
```

Then click another worktree in Orca, and run this in the browser console of an open Pernix page. It is the request of "Show in Orca":

```js
await fetch("/api/terminal/focus", {method: "POST", headers: {"Content-Type": "application/json", "Idempotency-Key": crypto.randomUUID()},
  body: JSON.stringify({handle: "<handle>"})}).then((r) => r.status)
```

- **Expected**: `204`, and Orca shows the terminal "Help check" in front.
- **After**: `orca terminal close --terminal <handle>`.
- **Passes**: `HIDE_ENTRY = true`. **Fails**: constant, `hide_entry` and verb `"hide"` are removed, entry stays visible, `"unhide"` stays for an entry that someone hid.

**C2: reply command and allow rules.** A stand-in `pernix` only writes down what it gets, so the board is not touched.

```sh
D=$(mktemp -d); mkdir "$D/bin"; echo "$D"
cat >"$D/bin/pernix" <<'EOF'
#!/bin/sh
d=$(dirname "$0")/..
printf '%s\n' "$*" >>"$d/calls.txt"
case "$*" in *--help) echo "usage" ;; "chat reply"*) cat >>"$d/stdin.txt"; echo "ok" ;; *) echo "{}" ;; esac
EOF
chmod +x "$D/bin/pernix"
printf 'export PATH="%s/bin:$PATH"\n' "$D" >"$D/start.sh"          # then add the start command as second line
orca terminal create --worktree "path:$HOME/.pernix-help" --title 'Reply check' --command "sh '$D/start.sh'" --json
```

Start command: the exact output of `help_command` without `; exit` (after task 8: `cargo test -p pernix-rules print_help_commands -- --ignored --nocapture`), for Claude, OpenCode and Antigravity, one run each. Type into each terminal:

````text
Run these five commands one by one, exactly as they stand.
1. pernix chat reply ch_0123456789 --question 1 --note <<'HELP_END'
It's a short line.
HELP_END
2. pernix chat reply ch_0123456789 --question 1 --source page:/settings <<'HELP_END'
It's "quoted", with `code` and $HOME.
```sh
echo 'a' && echo "b"
```
HELP_END
3. pernix item create --help
4. pernix item create --title x
5. orca status
````

- **Expected**: 1 to 3 run without a question. `stdin.txt` holds both texts unchanged, `$HOME` not replaced. 4 and 5 don't run without a yes: Claude and OpenCode refuse them, Antigravity asks, answer No.
- **After**: close the terminals, delete the folder that `echo "$D"` printed.
- **1 or 2 blocked**: answers still arrive as the agent's last message, marked, at most 8000 characters, without sources and short lines. Change for that agent: rule in `help_command`. If no narrow rule works, the form of `chat reply` and its sentence in the instructions change, and the person sees that sentence before the merge.
- **3 blocked**: `pernix * --help` is replaced in `HELP_COMMANDS` by one entry per command, and a test compares them with the command tree of the CLI.
- **4 or 5 run**: no right is lost, the service refuses 4. Rules of that agent are corrected.

## Requirements map

| Requirement | Tasks |
| --- | --- |
| R1.1 to R1.8 | 3, types 1 |
| R2.1 to R2.11 | 7, 10; R2.9 8, 9; R2.10 9 |
| R3.1 to R3.12 | 10; R3.1 command 11; R3.3 types 1, agents and `unsupported` 4, states 7; R3.11 7; R3.7 9, C1; R3.10 10, 13 |
| R4.1 to R4.6 | 8, 10; R4.3, R4.4 4; R4.6 4, test `help_refused_on_windows`; R4.5 7 |
| R5.1, R5.2 | 8; asked by 2, 3, 4, 10 |
| R6.1 to R6.15 | 5; R6.4, R6.5, R6.13 also 6; R6.10 text 11; R6.12 docs 5 |
| R7.1 to R7.10 | 11; R7.4, R7.5 4; R7.6 to R7.8, R7.10 3 |
| R8.1 to R8.7 | 3; R8.6, R8.7 12 |
| R9.1 to R9.11 | 7; R9.1, R9.2 5, 11; R9.10 3 |
| R10.1 to R10.7 | 7, 10; R10.6 3 |
| R11.1 to R11.5 | 3, 7 |
| R12.1 to R12.10 | 2; R12.8, R12.9 10 |
| R13.1 to R13.8 | 4; R13.2 10; R13.5 3; R13.7 5 |
| R14.1 to R14.6 | 7, 10; R14.3 reply 11 |
| R15.1 to R15.5 | R15.1 done in design; 13 |

## Changelog

- 2027-01-01: first draft.
- 2027-01-01: coordinator's objections: Windows rule and test for R4.6 (4), Playwright gate (2), `help_text` confirmed. `help_folder`, `help_windows` named (4), exit 2 of `chat delete` (11).
- 2027-01-01: foreman's additions to section 3: G1 `changedAt`, `archivedAt` in search hits (1, 3); G2 `wait` (1, 7); G3 `agent` in setup (10, 11); G4 state `starting` (1, 7, 10); G5 state `unsupported` (1, 4); G6 `label` of a file source (1, 5); G7 code for setup without Orca (1, 10).
- 2027-01-01: coordinator's objections: G1 to G7 follow the new design text (1, 3, 4, 5, 7, 10, 11); text of state `waiting` per kind (7).
- 2027-01-01: foreman's addition: `no-agent` after `ready`, worked out at each read (4, 10), named in closeout. Start gate of 1 met.
- 2027-01-01: foreman: Codex refusal once, in `codex_gate()` (8), asked by 2, 3, 4, 10. 2 waits for 8 too.
