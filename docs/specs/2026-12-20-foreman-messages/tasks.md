---
status: approved
createdAt: 2026-12-20T11:10:00Z
updatedAt: 2026-12-20T19:37:06Z
approvedAt: 2026-12-20T18:59:29Z
completedAt: 2026-12-20T19:37:06Z
---

# Tasks: Message the foreman from the web app

**Spec ID:** 2026-12-20-foreman-messages

Live workers <= 2

```text
1 wire types ─┬─ 2 engine ── 3 API + CLI ── 4 manual ── 8 settings rework ─┬─ 7 close
              └─ 5 web dialog ── 6 web Needs you ──────────────────────────┘
```

| Task | Agent | Why |
| --- | --- | --- |
| 1, 3, 6 | `claude:claude-haiku-5-5:high` | Clearly defined: types, routes, commands and section are spelled out in design |
| 2 | `claude:claude-opus-5-5:medium` | Judgement: owe and ack rules, crash order, no endless ring |
| 4 | `claude:claude-opus-5-5:medium` | Judgement: wording that steers the foreman, under a byte limit that is already full |
| 5 | `claude:claude-opus-5-5:medium` | Judgement: no double message, focus, phone keyboard, bundle size |
| 7 | `claude:claude-opus-5-5:medium` | Judgement: merged build, size numbers, real-app evidence |
| 8 | `claude:claude-opus-5-5:medium` | Judgement: rework takes code out of files that hold other later work |

## All tasks

### Rules

- Read first: requirements and design sections the task names, this section, STANDARDS block of your dispatch.
- Build only what the task says. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess.
- Write only files in Files. Compiler or a failing test names another file -> ask first.
- Verifier: claude-opus-5-5, medium.
- Fakes only. Never call real `orca` (except `orca orchestration` mail to your coordinator), `claude`, `agy`, `opencode`. Real `pernix` CLI: only this item's own board commands. Never stop, start or change installed `pernixd` or its login service. Never write to its data dir, `~/.local/bin`, `~/Library/LaunchAgents`, `~/.cache/node/corepack`, `~/Library/Caches`. Never run `gh auth`. Never bind a non-loopback address.
- Only tests the task names. None may depend on wall clock, sleep or fixed timeout. Each edited expectation follows from a rule in the task, never to hide a failure.
- Committed text holds no real user name, home path, private repo name or token-shaped text.
- Headless only: no desktop, browser extension or permission dialog.
- Quoted heredocs only (`<<'EOF'`). Commit on your branch, small plain messages, no co-author line. Add files by name, never `git add -A`. No push, PR, rebase, tag, release change, CI rerun.
- No new dependency. No subagents.
- Scrub env with explicit `unset NAME` lines (`CLAUDE_CONFIG_DIR`, each `ORCA_*`), never with zsh expansion patterns. Scratch `HOME` and data dir for every run of code under test.
- Scratch: one dir from `mktemp -d`. Delete at the end with `rm -rf` on its literal printed absolute path, in its own command. No globs, no variables.
- Every long command as `caffeinate -i -s timeout 1800 <command>`. Record `pmset -g batt` per run: below 30 % -> ask. Free disk below 8 GiB -> ask.
- `web/src/api/*.ts`: generated, only by `cargo xtask gen-ts`, only in tasks 1 and 8. `pernix/**`: generated, only by `node scripts/build.mjs`, only in tasks 4 and 8. Later task needs a wire change -> ask.
- Q1 is ruled (human, 2026-12-20, th_058124f203): Auto Merge default, Auto Approve default and network access by the human only, every agent refused, as on `main`. Cards per column also by the foreman with the human's words: `pernix settings cards-per-column <n> --quote "<verbatim>"`. No settings command takes a message id. In-progress limit and agent per role as on `main`. Code (design C10), manual, skill and `store.md` for this: only task 8. What the human does in the web app and with his own command stays as it is.

### Branches and merges

- Base of every task: spec branch `avataraps/it_41b769506c-1`, with all its Deps merged. Tasks 4 and 5 start in a new worktree: pass `--base-branch` with that branch, else Orca branches from `main`.
- Coordinator merges each branch into the spec branch. Tasks 1 to 7 are built and merged. Task 8 reworks the result: it runs alone, on the spec branch at `3d885629` or later. A conflict in a generated file: run its generator again, never edit by hand.

### Deviations from design.md

Reviewer: not findings.

- **D1.** Task 2 also owes a foreman his undelivered messages at once when his stream ends. The C3 table does not name this. Without it, a message that arrives during an aborted drain waits for the next Orca change. UT1 covers it.

### Fake Orca for every run outside `cargo test`

Without an `orca` on `PATH`, `pernix` and `pernixd` run the installed Orca app (`crates/pernix-orca/src/cli.rs`, `resolve` and `app_paths`, line 292). An empty or short `PATH` does not protect. So each step that runs a built `pernix`, `pernixd` or `web_host`:

- `pernix`: fake `orca` first on `PATH`. It has no flag for it.
- `pernixd run`: always `--orca-cli <fake>` and `--orca-user-data <dir of the fake runtime>`. Without the second one it connects to the live Orca socket.
- Check before the start that the fake is the one found. Else stop and ask.

**Scratch daemon.** Source: plan of `docs/specs/2026-12-19-board-cards`, tried there on that spec's code. Nobody has run these commands for this spec. A step fails -> ask, no workaround. Steps follow "Preconditions" of this spec's `test-cases.md`: on a difference that file wins.

1. Preconditions step 1: `mktemp -d /tmp/fmq.XXXXXX`, note printed path.
2. Preconditions step 2, in the checkout, in `bash`, not `zsh`. It sets `X` (printed path), `W` (checkout), `K` (`$X/kit`), `NEW` (`$X/t-new`), also `OLD` and `BASE`, unsets the `ORCA_*` names, and builds the kit helper into `$K/rig-t`. It writes three kits into `$K`: from `docs/specs/2026-12-18-priority-size/test-cases.md` (`kit/lib` and its helpers), `docs/specs/2026-12-19-board-cards/test-cases.md` (`kit/more`) and this spec's `test-cases.md` (`kit/msg`, `kit/msg.mjs`). Then it appends `. $K/more` and `. $K/msg` to `$K/lib`.
3. Build `$NEW`. With the app: Preconditions step 3 (web build, then binaries with `PERNIX_WEB=require`). Its `$OLD` build is needed only for TC15 and TC16. Without the app:

   ```bash
   CARGO_TARGET_DIR=$NEW cargo build --locked -p pernix-cli --bin pernix -p pernix-daemon --bin pernixd \
     -p pernix-orca --features pernix-orca/fake --bin fake-orca
   ```

4. Start, Preconditions step 4, in a new `bash` that inherits the names of step 2:

   ```bash
   export Q=$(mktemp -d $X/c.XXXX); . $K/lib; w1 $NEW || exit 1
   ```

   Source only `$K/lib`: its last lines load `kit/more`, which defines `w1`, then `kit/msg`, which replaces `world` and `up` and adds `guard`. `w1` checks that `orca` is the fake. `up` runs `guard` before each start of `pernixd`, also a restart, and passes `--orca-cli` and `--orca-user-data`. Any `STOP` line: end the run and ask. Never use `world` + `up` without `w1`.
5. `fm <args>` runs `pernix` as foreman, `ag <args>` as another agent. Never call `$NEW/debug/pernix` directly. End: `stop_all`, `exit`.

**Already safe, no extra step:**

- `web_host`: `Daemon::new` links the fake into its scratch dir and fails when `fake-orca` is not built (`crates/pernix-daemon/tests/support/mod.rs:475`, `:245`). `opts` passes it as `orca_cli` with the fake runtime's dir (`:569`, `:570`), takes every dir with an `orca` off the child `PATH` (`:559`), and stops when the CLI is not under the scratch root (`:593`). A copy of the example is safe while it uses `Daemon::new` and leaves `orca_cli` alone.
- `pnpm run e2e:daemon`: `web/scripts/e2e.mjs:13` drops `ORCA_*`, `:15` sets a scratch `HOME`. It starts only `web_host` (`web/e2e-daemon/setup.ts`, `startHost`) and runs only `pernix open --no-browser` (`web/e2e-daemon/test.ts`, `openUrl`). `open` never looks for `orca`: only `item start`, `role start`, `worker` and `spec` commands do (callers of `orca_source` in `crates/pernix-cli/src`). It does not put a fake on `PATH`: a spec of yours must not run any other `pernix` command. Seed over HTTP.

### Evidence

- Repo holds no PR pictures. Worker collects, coordinator attaches to it_41b769506c.
- Task 7: second dir from `mktemp -d`. Name its absolute path in `worker_done`, do not delete it. Fixture data only.
- File names: `<what>-<width>-<light|dark>-<before|after>.png`, text outputs as `.txt`.

### Rust gates

Setup, once per shell:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=<your scratch dir>/target
unset CLAUDE_CONFIG_DIR ORCA_TERMINAL_HANDLE ORCA_PANE_KEY ORCA_WORKTREE_ID ORCA_AGENT_LAUNCH ORCA_AGENT_LAUNCH_TOKEN
```

`env | grep ORCA_` in that shell: unset the rest by name. Use another shell for `orca orchestration`.

1. `cargo clean -p <member>` for each workspace member you build, then fakes:
   - `cargo build -p pernix-orca --features fake --bin fake-orca`
   - `cargo build -p pernix-store --features fake --bins`
   - `cargo build -p pernix-cli --bin pernix`
2. `cargo fmt --all`, then `cargo fmt --all --check`
3. CI clippy lines:
   - `cargo clippy --workspace --all-targets --locked -- -D warnings`
   - `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
   - `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
   - `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
   - `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
4. `cargo test --workspace --all-features --no-fail-fast --locked`
5. `cargo test -p pernix-model -p pernix-orca --locked`

Failure in code you did not touch: clean those members, rerun once, then report.

### Web gates

Setup, once per shell, node 22.18.0:

```sh
export pnpm_config_store_dir=<your scratch dir>/pnpm-store
export pnpm_config_cache_dir=<your scratch dir>/pnpm-cache
export pnpm_config_verify_deps_before_run=false
```

Run pnpm 12.18.0 through its `bin/pnpm.mjs` (corepack shim is broken). `pnpm store path` must print your scratch dir before install. Compare `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`:

1. `pnpm install --frozen-lockfile`
2. `pnpm run typecheck`, `pnpm run lint`, `pnpm test`
3. Build: `pnpm run build`. Tasks 5 and 6 while a size question is open: four commands instead, each on its own, because `pnpm run build` stops at the size check:
   - `pnpm exec vite build`
   - `node scripts/check-dist.mjs`
   - `node scripts/check-size.mjs`
   - `node scripts/compress.mjs`
4. `pnpm run e2e:install` once, then `pnpm run e2e` (whole suite, desktop and mobile). It tests `web/dist`: build first, also after each change.

**Size check.** Growth inside `SLACK` of `web/scripts/size-limits.mjs`: no question, no edit. Over it, a new preload name on the entry, or a new import in the entry's static graph -> ask coordinator with numbers (recorded, measured, limit). Raise a recorded size only after the answer. Never trim a feature. Put the `entry` line and each changed part into `worker_done`.

### Requirements to tasks

| Criteria | Task |
| --- | --- |
| R1.1-R1.5, R2.1-R2.11 | 5 (pernixd's own checks of R2.3, R2.4: 2) |
| R3.1-R3.5 | 2, 3, 5 |
| R3.6 | 2, 3 |
| R4.1-R4.5 | 2, 3 |
| R4.6-R4.8 | 2 (state), 5 (dialog), 6 (section) |
| R5.1-R5.8 | 2, 3 (list, count), 6 |
| R6.1-R6.7 | 2, 3 |
| R7.1-R7.5, R7.8 | 8 (R7.6, R7.7 dropped) |
| R8.1-R8.3 | 4 |
| R8.4 | 8 |
| R8.5 | 1 (protocol), 3 (help), 4 (skill), 8 (skill, settings) |

## Tasks

- [x] 1 Wire types, message id, protocol 10
  - Files: crates/pernix-model/src/id.rs, crates/pernix-model/src/message.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/text.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/core.rs, crates/pernix-api/src/lib.rs, crates/pernix-cli/src/conn.rs, crates/pernix-cli/src/line.rs, crates/pernix-cli/tests/project.rs, crates/pernix-cli/tests/commands.rs, crates/pernix-cli/tests/transport.rs, web/src/api/*.ts, web/src/text/rules.ts, web/src/text/rules.test.ts
  - Agent: claude:claude-haiku-5-5:high
  - Purpose: every type both chains need, so they can run side by side. Only task that writes `web/src/api`.
  - Read: design C1, "Stored record", "Wire", "Versions".
  - Step 1: `id.rs` `kinds!`: `MessageK`, `MessageId`, prefix `ms`. New `message.rs`: `Message`, `MessageKind`, `MessageState`, `Message::state()`, fields exactly as "Stored record". `check_message_text`, `check_message_note` on top of `check_body` in `text.rs`. Export in `lib.rs`.
  - Step 2: `error.rs`: `RuleError::Message { code: MessageRefusal }`, codes `done`, `question-open`, `no-question`, with `Display`. Append `Action::HandleMessage` last.
  - Step 3: `wire.rs`: `Messages`, `ForemanState`, `MessageView`, `SubmitMessage`, `AnswerMessage`, `AskMessage`, `FinishMessage`, `MessageEvent`, `WatchLine::Message { message }` (last variant), `Board.messageQuestions` (optional, left out when 0). Existing `Board` literals (`Core::board` in `core.rs`, two in `wire_roundtrip.rs`) get the empty value: task 2 fills it.
  - Step 4: `PROTOCOL` 9 -> 10 in `crates/pernix-api/src/lib.rs` (constant and its test) and `crates/pernix-cli/src/conn.rs`, both in one commit. Literals `"protocol":9` in `tests/project.rs`, `tests/commands.rs`, comment and test in `tests/transport.rs`.
  - Step 5: `cargo xtask gen-ts`. `tests/ts.rs`: new file names, and the grown `RuleError` and `Action` unions in both `generated_types_additive` and `refusal_unions_unchanged`.
  - Step 6: `web/src/text/rules.ts`: plain text for the three codes and the action (switches end in `assertNever`). Add them to the list in `rules.test.ts`.
  - Tests: no new test. Only the pins named above change.
  - Gate: Rust gates, then Web gates.
  - Acceptance: a second `cargo xtask gen-ts` leaves `git status` clean. No behaviour change except protocol 10.

- [x] 2 Engine: store, delivery, foreman state, purge
  - Deps: 1
  - Files: crates/pernix-engine/src/messages.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/watch.rs, crates/pernix-engine/src/journal.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/verify.rs, crates/pernix-engine/src/roots.rs, crates/pernix-store/src/attach.rs, crates/pernix-store/src/lib.rs, crates/pernix-svc/src/purge.rs, crates/pernix-engine/tests/messages.rs, crates/pernix-engine/tests/bell.rs
  - Agent: claude:claude-opus-5-5:medium
  - Purpose: messages survive every crash, reach the foreman once, never ring forever.
  - Read: design C2, C3, C4, "Stored record", "Error handling". Requirements R3, R4, R6.
  - Step 1: `crates/pernix-store`: make `attach::{stage, staged, staged_path, sweep}` public and re-export them. No logic change.
  - Step 2: `messages.rs` as C2: `load`, `stage`, `submit`, `ask`, `answer`, `finish`. Check order 1 to 4 of C2 exactly. Write to disk first, then change memory. Reuse `roots::write_atomic`. Keep the `shortcut:` comment C2 asks for.
  - Step 3: `Core`: load in `Core::new`, methods `message_stage`, `message_submit`, `message_ask`, `message_answer`, `message_finish`, `messages(open)`, `message(id)`, `message_image(id, n)`. Submit and answer: only `Actor::Human` with `Channel::Ui`. Ask and finish: only `Actor::Agent` with `foreman`, else `ActorNotAllowed`. Finish checks each item exists. Task 3 calls these names: report any change in `worker_done`.
  - Step 4: `watch.rs`: every row of the C3 table: `NO_ITEM`, `Watch.messages`, `foreman(k, terms)`, `message(event)`, `orca()`, `arm_begin`, `arm_finish` with its last step, which drops owed `NO_ITEM` identities that were not sent. Fill `messages` after `Watch::load` in `Core::open_roots`. `State::compact` in `journal.rs` keeps `NO_ITEM` records.
  - Step 5: `Watch::foreman_state()` as C4. `Core::watch_orca` and `watch_arm_begin` emit the UI event when it changes.
  - Step 6: `events.rs`: `EventLog::message`, frame `event: message`, data `{}`, ring position, after the pattern of `project`. `Core::board`: `messageQuestions` = messages in state `question`, human viewers only. Hook the 24 h staged sweep into `Core::sweep`.
  - Step 7: `purge.rs`: purge also removes `messages/` of the data dir. Uninstall without purge keeps it.
  - Tests: UT1 in `tests/bell.rs`, UT2 and UT3 in `tests/messages.rs`, as in design. Existing `bell.rs` tests stay unchanged. Purge: extend `seed` and the existing purge assertions, no new test.
  - Gate: Rust gates.
  - Acceptance: UT1 proves the cycle ends for a message finished before its drain. A key without `board` set or without foreman terms never owes a message. Nothing sleeps or reads the wall clock.

- [x] 3 HTTP routes, `pernix message` commands, watch line
  - Deps: 2
  - Files: crates/pernix-api/src/messages.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/watch.rs, crates/pernix-api/src/upload.rs, crates/pernix-api/src/errors.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/line.rs, crates/pernix-cli/src/watch.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-cli/tests/watch.rs, crates/pernix-cli/tests/alloc.rs, crates/pernix-daemon/tests/messages.rs, crates/pernix-daemon/tests/routes.rs, crates/pernix-daemon/tests/web.rs, crates/pernix-daemon/tests/ci_recorder.rs, crates/pernix-daemon/tests/project.rs, crates/pernix-daemon/tests/watch_stream.rs, crates/pernix-daemon/tests/bell.rs, crates/pernix-daemon/tests/settings.rs, crates/pernix-daemon/tests/support/world.rs
  - Agent: claude:claude-haiku-5-5:high
  - Purpose: open the engine of task 2 to app and foreman. Routes and commands are one task: `parity.rs` fails when one is there without the other.
  - Read: design C5, C6, C7, "Wire", "Error handling". Requirements R3.6, R6.
  - Engine, as built in commit 20d208a9 (`crates/pernix-engine/src/core.rs`): `message_stage(bytes, media)`, `message_submit(SubmitMessage, key, actor, channel, render)`, `message_answer` and `message_ask` `(id, &body, key, actor, channel, render)`, `message_finish(id, FinishMessage, key, actor, channel, render)`, `messages(open, channel, render)`, `message(id, channel, render)`, `message_image(id, n)` with `n` from 1. It sets image paths on every channel but `Ui`. Unknown message or image: `NoEntry("message")`, `NoEntry("image")`.
  - Step 1: `messages.rs` (API): the eight routes of the C5 table, with rows in `ROUTES` and `.route(` lines in `router()` before `.fallback(`. Submit, answer, upload, image: `only(&c, Listener::Ui)`, `Who`, not `Desk`. Every `POST` but the upload: `Idem`. Ask and finish: one `late_foreman` retry, as `command` does. Make the private helpers you need `pub(crate)`.
  - Step 2: `MessageView`: `textHtml` and `html` from the existing renderer. `path` only on the CLI listener. List order: question, waiting, done, each newest first. Without `open=1` at most 20 done.
  - Step 3: `errors.rs`: statuses of design "Error handling". `rule_status` gives 409, so exit 10, for the new refusals without change.
  - Step 4: `watch.rs` (API) `arm`: an agent that arms with `board=set` and is not foreman yet goes through `late_foreman` first.
  - Step 5: CLI: `message list`, `show`, `ask`, `finish` as C6, body flags like `PostArgs`. `build.rs` `Route` fills `{id}` only from an item `Ref`: add a message id fill, used by `run.rs`. Add sample args to the test in `build.rs`.
  - Step 6: `watch.rs` (CLI): `frame_in` accepts `msg`, maps `MessageEvent` to identity `NO_ITEM`, message id, `n` for the seen ring and the ack. `line.rs` prints both lines of C7. `MessageEvent.summary` already starts with `new-item: ` or `settings: `: do not add it again. `HELP` gains that line, its `subject:` and `body:` lines stay unchanged.
  - Step 7: counts 54 -> 62 in `routes.rs` and `parity.rs`. Four `UI_ONLY` entries with reason: upload, submit, answer, image.
  - Step 8: `tests/support/world.rs`: `Sse::event`, and with it `drain`, skips a frame that has the line `event: message`, as it skips keepalives. Reason: pernixd sends that frame soon after a start, at a moment no test controls, so about ten existing tests that read the stream right after a start can fail at random. A test that wants the frame reads it with `Sse::next`. No edit in those tests for this.
  - Tests: IT1 in `crates/pernix-daemon/tests/messages.rs`, UT4 in `line.rs`, IT2 as step 7. Existing arms with `board=set` in the listed daemon and CLI tests may now wait for `late_foreman`: edit one only if it fails for that reason, and say so.
  - Gate: Rust gates.
  - Acceptance: submit and answer on the CLI listener answer 404 `route` for human, agent and foreman. `show` prints an absolute image path whose file has the uploaded bytes. `--json` text is byte-exact.

- [x] 4 Foreman manual and pernix skill
  - Deps: 3
  - Files: src/pernix/agents/pernix-foreman.src.md, src/pernix/skills/pernix/SKILL.src.md, pernix/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, tests/unit/pernix-manuals.test.mjs, tests/unit/pernix-skill.test.mjs
  - Agent: claude:claude-opus-5-5:medium
  - Isolation: worktree
  - Purpose: foreman finds, handles and finishes each message exactly once, also after a restart.
  - Read: design C9. Requirements R6.7, R8.1-R8.3, R8.5.
  - Step 1: `pernix-foreman.src.md`: every row of the C9 table for that file. Restart step 5 drains with `--board` and the same `--project` or `--repo` as before. Keep the sentence "The only way to reach the human is an item thread" (a test pins it) and put the one exception right after it.
  - Step 2: settings split: written in the old form with `--message`, in manual and skill. Replaced by task 8.
  - Step 3: `SKILL.src.md`: Doorbell names both line kinds. New section Messages: four commands, ask and finish foreman only.
  - Step 4: `node scripts/build.mjs`. Commit the six generated files.
  - Step 5: size. Foreman limit is 29480 B, largest copy (agy) has 29479 B, so the new text cannot fit. First cut words that repeat. Then ask the coordinator with the measured size before you raise the limit in `pernix-manuals.test.mjs`. Skill limit 16384 B (now 15129 B) stays.
  - Tests: no new test. Pins that must follow: size limit after the answer, `M1_SHA` of `SKILL.src.md`, `SECTIONS` in `pernix-skill.test.mjs`, and "every acted-on kind has a rule", where `message` and `message-answer` are allowed though they are no `EventKind`.
  - Gate: `node scripts/build.mjs --check`, then `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`. No cargo or web gate.
  - Acceptance: text never uses the word "default" or a protocol number, each `pernix watch` has `--drain` or `--help` (tests check this). Create always carries the message id as `--key`, finish is the last step.

- [x] 5 Web: dialog, unsent text, openers
  - Deps: 1
  - Files: web/src/message/MessageDialog.tsx, web/src/message/message.css, web/src/message/draft.ts, web/src/message/draft.test.ts, web/src/message/text.ts, web/src/form/lazy.tsx, web/src/form/FormPage.tsx, web/src/shell/Shell.tsx, web/src/shell/Toasts.tsx, web/src/shell/TopBar.tsx, web/src/shell/MobileHeader.tsx, web/src/shell/shell.test.tsx, web/src/ui/toasts.ts, web/src/board/BoardPage.tsx, web/src/board/board.test.tsx, web/src/system/SettingsPage.tsx, web/src/system/system.css, web/src/client/http.ts, web/src/client/attachments.ts, web/src/client/stream.ts, web/src/client/stream.test.ts, web/src/attach/upload.tsx, web/src/live.ts, web/src/live.test.ts, web/scripts/size-limits.mjs, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/messages.spec.ts, web/e2e/axe.spec.ts, web/e2e/board.spec.ts, web/e2e/connection.spec.ts, web/e2e/form-create.spec.ts, web/e2e/form-images.spec.ts, web/e2e/form-lazy.spec.ts, web/e2e/nested.spec.ts, web/e2e/perf.spec.ts, web/e2e/popup-focus.spec.ts, web/e2e/routes.spec.ts, web/e2e/session.spec.ts
  - Agent: claude:claude-opus-5-5:medium
  - Isolation: worktree
  - Purpose: "New item" and the Settings button open a dialog whose text is never lost and never sent twice.
  - Read: design C8 except "Needs you", C4, C5, "Wire", "Error handling". Requirements R1, R2, R3, R4.6-R4.8.
  - Step 1: `stream.ts`: `event: message` -> window event `px-message`, like `px-project`. `live.ts`: reread the board on it, add `messageQuestions` to `needsYou`.
  - Step 2: `http.ts`: optional `signal` in `CallOpts`, and the shared refusal test of design "Send and retry" step 4 (API error below 500, not kind `auth`). `attachments.ts` and `upload.tsx`: upload without an item goes to `/api/messages/uploads`.
  - Step 3: `draft.ts` as design "Unsent text", "Send and retry", "Double-message guard". `sent` exists -> no path makes a new key.
  - Step 4: `MessageDialog.tsx`, re-exported by `FormPage.tsx`. `openMessage(kind)` and the store in `form/lazy.tsx`, rendered by `Shell` next to `Toasts`. Toast store gains an action for "Messages" and for reopening.
  - Step 5: openers: `TopBar`, `MobileHeader`, `BoardPage` (link becomes `Button`, disabled while not connected), `SettingsPage` title row `IconButton`. Prefetch on hover and focus stays. `/items/new`, `?from=` and edit routes stay.
  - Step 6: fake server: all routes of C5 that the app calls, `event: message`, a setter for messages and foreman state. Task 6 reuses it.
  - Step 7: tests that press "New item" and expected the form: `board.spec.ts` (empty board), `form-lazy.spec.ts`, `form-create.spec.ts` (Repo menu: go through "Create manually"), `board.test.tsx`, `shell.test.tsx`. `perf.spec.ts` B10: dialog sets mark `pernix:form-paint` after its first paint, test waits for the dialog and closes it with Escape. Limit 600 ms stays. Other listed specs: edit only where the new dialog breaks them.
  - Tests: UT5 in `draft.test.ts`. IT3 dialog part in `messages.spec.ts`: address unchanged, focus in the text, text survives closing and a change of width, desktop and phone. `axe.spec.ts`: dialog, light and dark. No other new test.
  - Sizes: `LAZY_IMPORTS` gains `src/message/MessageDialog.tsx > src/attach/upload.tsx`. Growth inside `SLACK` needs no edit. Over it, or a new preload name on the entry: ask the coordinator with numbers before any change to a recorded size. Never cut a feature for size.
  - Gate: Web gates, with the four separate build commands while a size question is open. `PERNIX_PERF=1 pnpm run e2e` once for B10.
  - Acceptance: closing, rotation or page change during sending keeps key and text. Foot stays visible above the phone keyboard. "Submit" and "Retry" disabled with `RECONNECT` while not connected.

- [x] 6 Web: Messages section in Needs you
  - Deps: 5
  - Files: web/src/needs/Messages.tsx, web/src/needs/NeedsPage.tsx, web/src/needs/needs.css, web/scripts/size-limits.mjs, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/messages.spec.ts, web/e2e/axe.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Purpose: human sees each message, answers questions and reads results.
  - Read: design C8 "Needs you", C4. Requirements R5, R4.6-R4.8.
  - Step 1: `Messages.tsx`: reads `GET /api/messages` on mount, on `px-message` and on resync. Section id `messages`, last on the page, absent without messages. Keep the order pernixd sends.
  - Step 2: row and opened content as design. Open question starts expanded. State texts of R5.1.
  - Step 3: answer: `Textarea`, not blank, at most 8192 bytes. Freeze and retry by the rules of `web/src/message/draft.ts`, own store keyed `<message>/<question number>`, refusal test from `client/http.ts`. Do not import from `web/src/message/`: that would make a new shared chunk.
  - Step 4: waiting messages with no foreman: same notice text as the dialog. `NeedsPage` badge adds `messageQuestions`, and the empty state shows only when there is no message either.
  - Step 5: link `/needs-you#messages` scrolls to the section once it is loaded.
  - Tests: rest of IT3 in `messages.spec.ts`: a question raises the count without reload, an answer lowers it. No new axe case, existing `/needs-you` case stays green.
  - Sizes: as task 5. `NeedsPage` over `SLACK`: ask with numbers.
  - Gate: Web gates, with the four separate build commands while a size question is open.
  - Acceptance: leaving the page with an unconfirmed answer and coming back shows the same text and retries with the same key.

- [x] 7 Close: merged build, full gates, docs, evidence
  - Deps: 4, 6, 8
  - Files: docs/architecture/watch-doorbell.md, docs/architecture/project-store.md, docs/architecture/store.md, docs/test-cases/product/MT-SVC-2-status.md, web/scripts/size-limits.mjs
  - Agent: claude:claude-opus-5-5:medium
  - Purpose: prove the merged branch works with a real daemon, and collect the PR material.
  - Read: whole design, requirements.
  - Step 1: docs. `watch-doorbell.md`: message events, `NO_ITEM`, protocol 10 with its reason. `project-store.md`: `PROTOCOL` is 10. `MT-SVC-2-status.md` step 1: protocol 10.
  - Old settings form: the `store.md` "Routes" lines of step 1 and the settings message run of step 4 are replaced by task 8 (run: TC13 and TC16 of `test-cases.md`).
  - Step 2: all gates on the merged branch: Rust gates, Web gates with the full `pnpm run build`, `PERNIX_PERF=1 pnpm run e2e`, `e2e:daemon`, and the node gate of task 4. `cargo xtask gen-ts` and `node scripts/build.mjs --check` leave `git status` clean.
  - Step 3: sizes: table of recorded, measured and limit per changed part. A recorded size is raised only after the coordinator answered a question with these numbers.
  - Step 4: scratch daemon with fake Orca (above): submit in the app, foreman drains and sees the line once, `show`, `ask`, answer in the app, `finish`, result in the section. Again with a daemon restart between submit and drain, and with a foreman who starts after submit. Save outputs as `.txt`.
  - Step 5: pictures, 1440 and 390 wide, light and dark: header button and Settings title row before and after, dialog, dialog with "no foreman", section with question and result. "Before" from a build of `main` in scratch.
  - Step 6: PR text material. Item rules speak of a defect, this is a feature, so instead: behaviour before (what "New item" did, how the human reached the foreman), behaviour after, tests by file and name with the criteria they cover, and what is unverified: real Orca, real phone keyboard, the 30 s abort.
  - Tests: none new.
  - Gate: step 2.
  - Acceptance: a failure in code of tasks 1 to 6 or 8 -> report to the coordinator, who sends it back. Do not fix it here. Delete scratch and target dirs, keep the evidence dir.

- [x] 8 Settings rework: cards per column with quote, both Auto defaults human only
  - Deps: 3, 4
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/settings.rs, crates/pernix-engine/tests/settings.rs, crates/pernix-engine/tests/ci.rs, crates/pernix-api/src/routes.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/tests/settings.rs, crates/pernix-daemon/tests/settings.rs, web/src/api/SetCardsPerColumn.ts, web/src/api/SetAutoMergeDefault.ts, web/src/api/SetAutoApproveDefault.ts, web/src/api/CardsPerColumn.ts, web/src/api/CardsPerColumnSet.ts, web/src/api/index.ts, src/pernix/agents/pernix-foreman.src.md, src/pernix/skills/pernix/SKILL.src.md, pernix/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, tests/unit/pernix-manuals.test.mjs, docs/architecture/store.md
  - Agent: claude:claude-opus-5-5:medium
  - Purpose: foreman sets cards per column with the human's words as quote. Auto Merge default and Auto Approve default go back to human only, as on `main`. `Core::may_set`, `--message` and the `message` field go away.
  - Read: design C10 whole ("Rework of the branch" lists each file), C9 rows "Messages, settings" and `SKILL.src.md`, "Wire" (Settings, Versions, Generated types), "Error handling". Requirements R7, R8.4, R8.5.
  - Base: spec branch at `3d885629` or later. It has the old form from `40bf775e`, `41993f27`, `313d70d4`. Do not revert these commits: their files hold other later work. "Main" = merge base, see `git diff origin/main...HEAD`.
  - Step 1: `wire.rs`: `SetAutoMergeDefault`, `SetAutoApproveDefault` as on main. `SetCardsPerColumn { cards_per_column, quote? }`, new `CardsPerColumnSet { cards_per_column, at, by, quote }`, `CardsPerColumn` gains `history`, absent when empty. Serde and ts attributes as in "Wire". `PROTOCOL` stays 10.
  - Step 2: `settings.rs` (engine): `Settings.cards_changes`, key `cardsPerColumnChanges`, load and save as `roleAgents`, parse block shared in one private helper. `core.rs`: delete `may_set` and imports only it uses. Both Auto setters with doc comments and log line back to main. `set_cards_per_column(n, actor, quote)`: cases 1 to 5 of the C10 table in that order, value and list in one `save_settings`. New `cards_per_column_view`.
  - Step 3: `routes.rs`: both Auto handlers back to main, `who.human_only(..)` before the body. Cards per column: `GET` and `PUT` answer the view, `PUT` passes `req.quote`. No `late_foreman` retry.
  - Step 4: `cli.rs`, `build.rs`: both Auto commands back to main. `settings cards-per-column [<n>] [--quote "<verbatim>"]`, `--quote` requires `<n>` and is checked as in `role-agent`. `out.rs`: history lines as in C10 "Read".
  - Step 5: `tests/ts.rs`: `CardsPerColumnSet.ts` in the list of expected files. Then `cargo xtask gen-ts`: exactly the six `web/src/api` files of Files change. Another one changes -> ask.
  - Step 6: `pernix-foreman.src.md`, `SKILL.src.md` as C9. In-progress limit: `pernix limit set`. Agent per role and cards per column: human's words as `--quote`. All three also outside a message. Auto Merge, Auto Approve, network access and any other setting: leave it, result names page or command. Message asks for both kinds: change the allowed ones, one result for all, with old and new value. Nothing about `--message`.
    - Test "no default words" stays: no `pernix settings`, no word "default". Write "the `settings cards-per-column <n> --quote "<verbatim>"` form of `pernix`".
    - `node scripts/build.mjs` for the six files under `pernix/`. `M1_SHA` of `SKILL.src.md` follows.
    - Size: foreman manual at most 31482 B (agy copy has 31481 B), skill at most 16384 B (now 16146 B). Never raise them. Manual shorter by more than the test allows -> lower the recorded limit to the measured size, else leave it.
  - Step 7: `store.md`, both "Routes" lines: Auto Merge default and Auto Approve default by the human only. Cards per column by the human, or by the foreman with the human's words, kept in `cardsPerColumnChanges`.
  - Tests: no new one, two changed.
    - UT6 `crates/pernix-engine/tests/settings.rs`: `cards_per_column_human_only` becomes `cards_per_column_who_may_set`. Refused, no file written, value 7: worker without and with quote, `Actor::System`, foreman without quote, with a blank one, with 8193 bytes. Then foreman with quote: value and one entry with value, handle and words, same after a new `Core`.
    - IT4 `crates/pernix-cli/tests/settings.rs`, end of `settings_cards_per_column_read_and_set`: foreman (`fm_env`) without quote: exit 10, value as before. With `--quote`: exit 0. The command without a number then prints new value and words.
    - Delete `settings_message_reaches_the_body` (`build.rs`) and `settings_by_foreman_message_checks_the_id` with `foreman_world`, `submit`, `FM` (daemon `settings.rs`).
    - Auto Merge and Auto Approve tests and comments, also in `ci.rs` and `wire_roundtrip.rs`: back to main. `messageQuestions` lines stay. `CardsPerColumn` literal in `wire_roundtrip.rs` gets `history` with one entry.
    - Tests that C10 lists under "Stay" keep their expectations. One fails -> the code is wrong, or ask.
  - Gate, on the committed result:
    - Rust gates, all.
    - Node gate: `node scripts/build.mjs --check`, then `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`.
    - Second `cargo xtask gen-ts` and second `node scripts/build.mjs`: `git status` clean.
    - Web gates 1 to 4 with the full `pnpm run build` and its size check, because generated types change. Whole `pnpm run e2e` once. No `PERNIX_PERF`, no `e2e:daemon`. Only types change, so no recorded size moves: the build names one -> ask.
  - Acceptance:
    - `git diff origin/main...HEAD` shows no change in `set_auto_merge_default`, `set_auto_approve_default`, their routes, commands and generated types. `git diff origin/main...HEAD -- web/src/api/SetAutoMergeDefault.ts web/src/api/SetAutoApproveDefault.ts crates/pernix-engine/tests/ci.rs` prints nothing.
    - `git grep -n may_set -- crates src/pernix pernix` finds nothing. `git grep -n -e '--message' -- src/pernix pernix crates/pernix-cli/src` finds only the `pr merge-refused` sample in `build.rs`, which is on main.
    - Foreman: no quote exit 10, blank or over 8192 bytes exit 2 (route: 422), with quote exit 0. Other agent, quote or not: exit 10. `--quote` without `<n>`: exit 2. Every refusal leaves the setting unchanged.
    - Human's change without a quote: same request body, `cardsPerColumnChanges` not touched.
    - `ROUTES`, `FORMS`, `UI_ONLY`, route count 62, `MessageRefusal` and network access unchanged.

## Changelog

- 2026-12-20: first version.
- 2026-12-20: review: source of the scratch daemon steps named, steps match `test-cases.md`, phone pictures 390 px wide.
- 2026-12-20: Q1 ruled. Task 8 added for design C10. Tasks 3, 4 and 7, rules, graph and tables follow, D1 recorded.
- 2026-12-20: Q1 ruled again (th_058124f203). Task 8 is now the rework to design C10, unticked, with manual, skill and `store.md`. Tasks 4 and 7, rules, graph and tables follow.
