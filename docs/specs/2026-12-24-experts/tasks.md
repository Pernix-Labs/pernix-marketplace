---
status: approved
createdAt: 2026-12-25T07:05:00Z
updatedAt: 2026-12-25T21:15:20Z
completedAt: 2026-12-25T21:15:20Z
approvedAt: 2026-12-25T09:49:09Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Expert agents that other agents can consult

**Spec ID:** 2026-12-24-experts
**Requirements:** [requirements.md](./requirements.md) (v4, approved)
**Design:** [design.md](./design.md) (approved: experts in Orca terminals, started as agents)
**Test cases:** [test-cases.md](./test-cases.md) (TC1-TC4 screens; post-release check in test-cases.md)
**Item:** it_5d43fb0b0c

Scope: design "Delivery split", this Spec only. CLI `add`, `edit`, `rm`, `list`, `show`, `ask`, `wait`, `stop`, `log`, `verify`, project scope, claude start command and frame, Orca terminal flow, pernixd save, close and stop, record, guards, `WaitingHuman` `ExpertWaiting`, role texts, project History lines, item Expert chats with session dialog. Nothing of it_ca183094ec, it_6ecb454421, it_1398ec9ec3, it_987ccdc321, it_4dffe2cdb3, it_0554371ed7: no Settings group, prompt box, `expert draft`, assign, Suggested, start-prompt line, Required, `ConsultMissing`, global experts, `expert copy`, codex, opencode or agy arms.

## DAG shape

```
1 ──> 2 ──> 3 ──> 4 ──> 5     5 also waits for it_e0d768eef8 merged
│     └──────────┐
└──> 7 ───────> 8 ──> 9       8 deps 2 and 7
6                             root, no deps
```

- `Live workers <= 2`. Pairs that run together: 1 + 6, 2 + 7, 3 + 8, 4 + 9. 5 alone.
- Every task `Isolation: worktree`, merged back into the spec branch on done. One PR for the whole Spec, opened by the coordinator. Each task passes its own gate alone.
- Code starts only after this tasks.md is approved.

## it_e0d768eef8 gate

- **Start once tasks.md is approved:** 1, 2, 3, 4, 6, 7, 8, 9. None touches `terminal_wait`, `crates/pernix-cli/src/orca_write.rs`, `crates/pernix-cli/src/role.rs`, `crates/pernix-cli/src/start.rs` or the `fake-orca` CLI bin.
- **Waits for it_e0d768eef8 merged to `origin/main`:** 5 (`expert_command` in `role.rs`, `terminal_create` `keep_open` and `terminal_wait` use in `orca_write.rs`, `fake-orca` CLI replies). Its worker runs `git merge origin/main` first and checks `terminal_wait` reads `/result/wait/blockedReason`; missing -> ask.

## All tasks

### Rules

- Read first: the design sections and requirements the task names, this whole "All tasks" section, the STANDARDS block of your dispatch.
- Build only what the task says. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess. Find code by symbol: line numbers in docs move.
- Write only files on your Files line. Compiler or a failing test names another file -> ask first.
- No limits, no cost or token numbers anywhere (NG8). No UI text that exposes internal switch state. Texts exactly design Appendix B "After" column.
- Tests: only those the task names (ruling: no more tests than needed). test-cases.md holds only TC1-TC4 plus a post-release check: every behaviour below is proven by the tests the tasks name, nowhere else.
- Never run the real `orca`, `claude`, `codex`, `opencode` or `agy`. Fakes: `fake-orca` (`crates/pernix-orca`, feature `fake`: CLI bin with `fake-orca.cfg`, `fake-orca.hold`, `fake-orca.log`, and the pernixd-side fake server) and a fake `claude` script first on a temp `PATH` that answers only `auth status --json`. Scratch HOME and scratch data dirs only. pernixd's Orca read triggered by the test (`read_now` or a direct step call), never its tick.
- No sleeps, no wall-clock waits, no fixed timeouts in tests: block on `fake-orca.hold` release, process exits, recorded lines.
- Load: at most 4 jobs (`CARGO_BUILD_JOBS=4`, `--test-threads=4`), heavy commands under `nice -n 15`, one heavy command at a time, vitest `--maxWorkers=2`, Playwright `--workers=2`. No full workspace suite locally: targeted per-crate tests, CI runs the rest.
- Every long command: `caffeinate -i -s timeout 1800 nice -n 15 <command>`. `pmset -g batt` per evidence job: below 30 % -> ask. Free disk below 8 GiB -> ask.
- `CARGO_TARGET_DIR` in your own `mktemp -d` scratch dir. Before a gate: `cargo clean -p <member>` for each member it builds. After cleaning `pernix-orca`: `cargo build -p pernix-orca --features fake --bin fake-orca`. After cleaning `pernix-store` or `pernix-cli`: `cargo build -p pernix-store --features fake --bins` and `cargo build -p pernix-cli --bin pernix`. Failure in code you did not touch: clean, rerun once, then report. `export PATH="$HOME/.cargo/bin:$PATH"`.
- Env: explicit `unset CLAUDE_CONFIG_DIR` and `unset ORCA_<NAME>` lines, never zsh pattern expansion. Never connect to the live Orca socket.
- Never touch `~/.pernix`, `~/.claude`, `~/.local/bin`, `~/Library/LaunchAgents`, `~/.gitconfig`, gh auth, SSH keys, human repos, `~/.cache/node/corepack`, `~/Library/Caches`. Never a real service manager (`crates/pernix-svc/tests/tripwire.rs` stays green). Never stop, restart or reconfigure the installed pernixd. Listeners on loopback ephemeral ports only. No sudo, osascript, security, sfltool, Docker, GUI, desktop or browser extension.
- Write nothing outside your worktree and scratch dir. Wrappers and PATH shims only in your scratch dir; check the target is not a symlink.
- No new dependency, tool or action without asking. Allowed: `sha2 = { workspace = true }` in `crates/pernix-cli/Cargo.toml` (task 5). pnpm only, never npm/npx/package-lock.json.
- Committed text: no real user name, home path, private repo name or token-shaped literal. Test token shapes built at run time from parts.
- Git: commit on your branch, plain messages, no co-author line. Add files by name. `cargo fmt --all` then `cargo fmt --all --check` before every commit that touches Rust. Generated `web/src/api/*.ts`: at most 8 new files per commit, commit normally; hook trouble -> ask. Branch behind `origin/main`: `git merge origin/main`, never rebase. No push, PR, tag, release, CI rerun.
- Quoted heredocs only (`<<'EOF'`). Scratch removal: `rm -rf <literal printed path>` in its own command, never on a variable or substitution, never chained with a commit or `worker_done`. Delete your target and temp dirs before `worker_done`.
- Models (foreman): clearly defined tasks `claude:claude-haiku-5-5:high`, judgement tasks `claude:claude-opus-5-5:medium`. Verifiers `claude-opus-5-5`, medium, all findings in one round, run the task's gate themselves incl. `cargo fmt --all --check`. Haiku worker failing verification twice -> replaced by `claude-opus-5-5`, medium.
- Questions only via `orca orchestration ask`. No subagents or helper workers.

### Rust gates

Each its own command:

1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets --locked -- -D warnings`
3. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
4. `cargo test -p <crate> --all-features --locked -- --test-threads=4` for each crate on the task's Gate line.

The CI clippy lines for `-p pernix-orca` (twice) only in task 3. `PERNIX_LIVE_SVC=1 -p pernix-svc`: no task changes it.

### Web gates

Setup once per shell, node 22: `export pnpm_config_store_dir=<scratch>/pnpm-store`, `export pnpm_config_cache_dir=<scratch>/pnpm-cache`, `export pnpm_config_verify_deps_before_run=false`. Corepack's pnpm 12.18.0 shim is broken: run its `bin/pnpm.mjs` with node, wrapper only in scratch. `pnpm store path` prints the scratch dir. `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`, one command each: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest for touched test files `--maxWorkers=2`, `pnpm run build`, `pnpm run e2e:install` once, then `pnpm run e2e --workers=2 <touched specs>` (headless).

Size (`web/scripts/size-limits.mjs`, foreman ruling): growth inside SLACK needs no edit. Change a line only when the build names that part, or it shrank by more than 1 KB. Never add an import to the entry's static graph or a new entry preload path, never raise a recorded size, without asking the coordinator first with numbers. Never trim a feature for size. Put the `entry` line and changed parts' lines into `worker_done`.

### Exit codes (task 4 defines, task 5 uses)

`running` 50, `waiting` 51, `expert-changed-files` 52, `expert-unavailable` 53 (40 is taken by `Migrate::Partial`).

### Requirements to tasks

| Task | Criteria | Test cases |
| --- | --- | --- |
| 1 | R1.1, R1.2, R1.4, R1.5, R2.1-R2.4, R3.2, R3.3, R10.1, R10.3, D4, D7, D7a | none |
| 2 | R6.6 (record), R8.1, R8.2, R10.1, D6, D6a 1, D6a 5a, D11 | none |
| 3 | R6.7, R6.9, R6.10, R9.5, R14.3 (route), D6a 3-5a, D6a 7, D16 4 | none |
| 4 | R1.1-R1.5, R2.3, R5.1, R5.2, R5.4, R8.3-R8.5, R9.2, R10.4, R14.3, D9, D14 | none |
| 5 | R6.1-R6.10, R9.1-R9.4, R15.1-R15.3, R16.1, D2, D3, D6a, D8, D16, D17, D18 | post-release check in test-cases.md |
| 6 | D5, HQ1 role rule, HQ3 foreman steps | none |
| 7 | R2.4, R3.1 | TC1 |
| 8 | R6.10, R8.2, R11.1, R11.3, R11.4, R14.1, R14.2 | TC2, TC3 |
| 9 | R9.5, D6a 5a | TC4 |

## Tasks

- [x] 1 Expert definitions: model, rules, store, engine, project API
  - Files: crates/pernix-model/src/expert.rs, crates/pernix-model/src/project.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-rules/src/project.rs, crates/pernix-rules/tests/project.rs, crates/pernix-store/src/layout.rs, crates/pernix-store/src/project.rs, crates/pernix-store/tests/project.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/tests/project.rs, crates/pernix-api/src/project.rs, crates/pernix-api/src/routes.rs, web/src/api/ExpertView.ts, web/src/api/ProjectEventKind.ts, web/src/api/ProjectEventView.ts, web/src/api/ProjectView.ts, web/src/project/text.ts
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: project experts stored, folded, served, with history and the D7a instructions filter. Read design D4, D7, D7a, D10, D12, "Components and interfaces" Model, Rules, API, "Data and wire changes", `docs/architecture/project-store.md`.
  - Steps:
    1. Model: `expert.rs` `ExpertName` (1-60 chars: letters, digits, space, `.`, `-`, `_`; case-insensitive compare), `ExpertDef { name, description /* ≤ 200 chars */, persona /* ≤ 100 KB */, agent: RoleAgent, reason }`, `EXPERT_AGENTS = ["claude"]`, `PERSONA_MAX`. `ProjectOp::Expert { expert: Option<ProjectEventId>, def: Option<ExpertDef> }` (None = add, Some + def = edit, Some + None = remove). Wire: `ProjectEventKind` `expert-added|edited|removed`, `ProjectEventView.expert` optional, `ProjectView.experts: Vec<ExpertView>` (id, name, description, instructions: Option, instructionsHidden, agent, model, effort, by, at, reason). Serde naming as neighbours. Default unit `RoleAgent::builtin` (D12).
    2. Rules `project::fold` over `events.jsonl` + `experts.jsonl` lines: last event per entity by `(at, id)`; two live with one name (two machines) both live, lookup by name gives `Ambiguous`. `project::check`: human or foreman only (else Appendix B "Only the human or the foreman can change experts. Ask the foreman."), name unique case-insensitive on add and rename, agent in `EXPERT_AGENTS`, description and persona sizes, edit and remove need a live expert.
    3. Store: `<login>/project/experts.jsonl` with the line shape, line-union merge, repair and fan-out of `events.jsonl`. `events.jsonl` reading unchanged (D10).
    4. Engine: apply through `check`, fold into `ProjectView.experts`, history `expert-*` events with `expert` filled, lookup by name for the CLI.
    5. API: `GET /api/project` returns `experts`; `POST /api/project/commands` gains `add-expert`, `edit-expert`, `rm-expert`. D7a filter in one function used by `GET /api/project`, project history events and UI stream payloads: human session and foreman claim get instructions, every other reader `instructions: null, instructionsHidden: true`.
    6. TS via the `write_ts` drift test. `web/src/project/text.ts` `eventText`: the three Appendix B "Project History lines" (keeps typecheck green). Another generated TS file -> ask.
  - Tests: `wire_roundtrip.rs`: `ProjectOp::Expert` add, edit, remove. `ExpertName` accept and refuse cases as unit test in `expert.rs`. `pernix-rules/tests/project.rs`: fold add/edit/remove, `Ambiguous`, unique name case-insensitive, who may write. `pernix-store/tests/project.rs`: `experts.jsonl` round trip and line-union merge. `pernix-engine/tests/project.rs`: add, edit, remove in view and history, still there after a core reopen (R10.1). One D7a test (foreman ruling msg_768a0e09ba89) in `crates/pernix-api/src/project.rs`: a non-foreman agent's `GET /api/project` and history event carry no instructions, the human and the foreman get them.
  - Gate: Rust gates, crates `pernix-model`, `pernix-rules`, `pernix-store`, `pernix-engine`, `pernix-api`. Web: `pnpm run typecheck`, `pnpm run lint`.

- [x] 2 Consultation record: lines, turn rule, flag reason, item journal
  - Deps: 1
  - Files: crates/pernix-model/src/consult.rs, crates/pernix-model/src/id.rs, crates/pernix-model/src/flag.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-rules/src/consult.rs, crates/pernix-rules/src/flags.rs, crates/pernix-rules/src/lib.rs, crates/pernix-rules/tests/consult.rs, crates/pernix-rules/tests/flags.rs, crates/pernix-store/src/layout.rs, crates/pernix-store/src/item_io.rs, crates/pernix-store/tests/roundtrip.rs, web/src/api/FlagReason.ts, web/src/api/EventKind.ts, web/src/api/ConsultSessionView.ts, web/src/api/ConsultTurnView.ts, web/src/api/ConsultLive.ts, web/src/text/flags.ts, web/src/needs/waits.ts, web/src/needs/model.ts, web/src/item/Header.tsx
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: pure types and rules of a consultation and its storage. Read design D6, D6a 1, 2, 5a, D11, "Components and interfaces" Model and Rules, "Data and wire changes", Appendix A.5 C2, C3, C6, C7, C9, Appendix B "Needs you and item notice".
  - Steps:
    1. Model: id kind `ConsultK ConsultId "cs"`. `ConsultLine` exactly design Model: `Started { id, turn: u32, at, by: Actor, expert: ExpertRef, rev, name, agent: RoleAgent, machine, terminal: Handle, q, files: [{name, bytes, sha256}] }`, `Sent { id, turn, sent_at, git: Option<Snapshot> }`, `Stop { id, turn, at, by }`, `Ended { id, turn, at, outcome: Answered { a, cut } | Failed { reason: Closed | Stopped }, ms, changed_while_working: Option<[path]>, whole_wait: bool }`. `QUESTION_MAX = 1 MB`, `ORCA_ANSWER_CAP = 8000`. `FlagReason::ExpertWaiting(ConsultId)`. Wire: `EventKind` `consultation`, `ConsultSessionView` (id, expert name, machine label, asker, turns, open turn `live: answering | waiting | stopping`, `terminal` handle only on its machine), `ConsultTurnView`. No cost, token or limit field.
    2. Rules `consult::check(line, item, lines, experts)`: item not sealed; `Started` needs live expert, turn = last + 1, previous turn ended (one open turn per session); `Sent`, `Stop`, `Ended` need an open `Started` of that turn; `Stop` by the turn's asker, foreman or human only; `Ended` accepted after the expert was removed; second `Ended` of a turn returns the recorded one (first wins).
    3. Rules `consult::turn_end(row, sent_at) -> Option<End>` (D6a 1: `address` match, `done`, `stateStartedAt > sent_at`, answer = `lastAssistantMessage`, `cut` when 8000 chars) and `consult::live(row) -> Answering | Waiting(why, detail)` (`waiting`/`blocked`, `programStatus.kind`). Row type: a plain struct in `pernix-rules` (task 3 maps `pernix_orca::Agent` onto it).
    4. `flags.rs`: `Observations.expert_waiting: Option<(ConsultId, Millis)>` -> `raise(K::WaitingHuman, R::ExpertWaiting(id), at)`; none when cleared.
    5. Store: `items/<id>/consultations.jsonl` append-only, journal path of `notes.jsonl`, sealed items write nothing.
    6. TS regen. Exhaustive web switches get the new case with Appendix B texts: `web/src/needs/waits.ts` group `expert` in `group()` and `TITLES` ("An expert waits for you", "It waits for your answer in its terminal."), `href()` in `web/src/needs/model.ts` to the item, `flagReasonText` in `web/src/text/flags.ts` "An expert waits for you in its terminal." (name form comes in task 9), `web/src/item/Header.tsx` case.
  - Tests: `wire_roundtrip.rs`: one per `ConsultLine` variant. `tests/consult.rs`: line order, sealed, removed expert (new `Started` refused, `Ended` accepted), stop actor, one open turn, first `Ended` wins; `turn_end` on the A.5 C2, C3 (old `done` right after a send), C6 (merged turn) and C9 (boot `done`) row sequences; `live` for `waiting` with `programStatus.kind: permission`. `tests/flags.rs`: `WaitingHuman` `ExpertWaiting` raised while set, gone once cleared. `pernix-store/tests/roundtrip.rs`: `consultations.jsonl` appends and reloads.
  - Gate: Rust gates, crates `pernix-model`, `pernix-rules`, `pernix-store`. Web: `pnpm run typecheck`, `pnpm run lint`, vitest `src/text/flags.test.ts src/needs/model.test.ts`.

- [x] 3 pernixd: consultation routes, Orca rows, save, close, stop, waiting flag
  - Deps: 2
  - Files: crates/pernix-orca/src/snapshot.rs, crates/pernix-orca/src/schema.rs, crates/pernix-orca/src/schedule.rs, crates/pernix-orca/src/reader.rs, crates/pernix-orca/src/method.rs, crates/pernix-orca/src/focus.rs, crates/pernix-orca/src/lib.rs, crates/pernix-orca/src/fake/server.rs, crates/pernix-orca/src/fake/script.rs, crates/pernix-orca/tests/reader.rs, crates/pernix-orca/tests/allowlist.rs, crates/pernix-orca/tests/fixtures/worktree-ps-expert.json, crates/pernix-engine/src/consult.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/orca.rs, crates/pernix-engine/src/events.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/tests/consult.rs, crates/pernix-api/src/consult.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/lib.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: pernixd records every line, saves turn ends when the asker is gone, closes expert terminals, serves the item's consultations. Read design D1, D6a 3, 4, 5, 5a, 7, D11, D16 4, D16 "pernixd's second Orca write", "Components and interfaces" API, "Error handling". No CLI code here.
  - Steps:
    1. `pernix-orca`: `Agent` gains `address`, `state_started_at`, `last_assistant_message` (and `programStatus` kind and message), parsed from `worktree.ps`. `Schedule::set_experts(bool)`: counts as watched for T1 only (10 s band). `terminal.close` writer beside `terminal.focus` (`focus.rs` pattern): handle validated `term_` + UUID, method allowlisted. Fake server answers `terminal.close` and scripted `worktree.ps` rows.
    2. Engine `consult.rs`: `append(item, line, actor)` through `pernix_rules::consult::check`; `Started` without id gets a new `cs_` id. Emits item event `consultation` to web streams only: no `pernix watch` line, no doorbell, no item history line. `sessions(item) -> Vec<ConsultSessionView>`, oldest first, `live` from the last Orca row read (never stored). A `Sent` line sets `read_now`.
    3. Engine Orca watch (on each `worktree.ps` and `terminal.list` read of this machine): per open turn whose `started` machine is this one, `turn_end` -> write `Ended answered`; handle missing from a good `terminal.list` read (new `read_at`, no `partial`) -> `Ended failed: closed`, unless the last row seen ended the turn (then that answer); failed or unreachable reads decide nothing. Asker handle missing from a good read and no open turn in the expert terminal -> `terminal.close` (D16 4). `set_experts` true while this machine has an open turn. Oldest waiting row -> `Observations.expert_waiting` in `obs()` (`core.rs`), cleared on `working`/`done` or `Ended`.
    4. API: `GET /api/items/{id}/consultations` (both listeners). `POST /api/items/{id}/consultations` (CLI listener, `Idempotency-Key`): one `started`, `sent`, `stop` or `ended` line, returns the recorded line (second `ended` a no-op returning the first). `POST /api/items/{id}/consultations/{cs}/stop` (both listeners): asker of the turn, foreman or human session only; writes `stop`, reads the row once (already ended -> answered), writes `failed: stopped`, then `terminal.close` only when the `started` line's machine is this one and records that handle; else leaves it for that pernixd once the line syncs. Any other handle refused before Orca is called.
  - Tests: `pernix-orca/tests/reader.rs`: agent row with `address`, `stateStartedAt`, `lastAssistantMessage`, `programStatus` parsed from the new fixture; `set_experts` gives the 10 s band unwatched. `allowlist.rs` updated for `terminal.close`. `pernix-engine/tests/consult.rs`: lines persist across a core reopen and `sessions` shows each state; one `consultation` event per append on the web stream and nothing to a subscribed watcher; pernixd writes `ended` from a `worktree.ps` fixture when no CLI posts it; second `ended` no-op; `failed: closed` only after a good `terminal.list` without the handle, not after a failed or unreachable read; last row `done` then handle gone -> answered; asker gone closes the idle expert terminal through the fake; waiting row raises `WaitingHuman` `ExpertWaiting`, `done` clears it. Route tests in `crates/pernix-api/src/consult.rs`: stop by asker and by human closes the recorded handle and writes `failed: stopped`, stop by another agent refused, stop for an unrecorded handle refused with no Orca call.
  - Gate: Rust gates incl. the two CI `-p pernix-orca` clippy lines, crates `pernix-orca`, `pernix-engine`, `pernix-api`, `pernix-daemon`.

- [x] 4 CLI: expert add, edit, rm, list, show, log, verify and the expert-run guard
  - Deps: 3
  - Files: crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/http.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/src/lib.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/parity.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: define and read experts and chats from the CLI (F8), check quotes, refuse board writes from inside an expert. Read design "CLI", D7, D7a, D9, D12, D14, "Quote and verify", Appendix B "CLI: `pernix expert list`", "CLI: error lines", "CLI: `verify` lines", "CLI: help lines".
  - Steps:
    1. `pernix expert add <name> --about <text> (--persona <text> | --persona-file <path|->) [--agent claude] [--model <m>] [--effort <e>] [--reason <text>] [--project <key>]`, `edit <name> [same flags]`, `rm <name> [--reason]`, `show <name> [--json]`, `list [--item <id>] [--json]`. No `--global`, no `draft`, no `ask` yet. Help lines from Appendix B. `add`/`edit` refuse an agent outside `EXPERT_AGENTS`, an agent missing from pernixd's installed agents and a model missing from its catalog (the reads `pernix agents` uses), Appendix B texts.
    2. `list` text exactly D14 with Appendix B After texts: header, `Others:`, `(can't run: <agent> is not installed)` from the same reads, empty text. No `Assigned:` group in this Spec. `show`: "Instructions: shown only to the human and the foreman." when hidden (D7a); names both on `Ambiguous`.
    3. `log --item <id> [--session cs_<id>] [--json]`: messages only, same content as `GET /api/items/{id}/consultations`. `verify --item <id> <file.md>`: design "Quote and verify", Appendix B verify lines, non-zero unless all verified.
    4. `exit.rs`: `Expert::Running = 50`, `Waiting = 51`, `ChangedFiles = 52`, `Unavailable = 53`, in help like other command codes.
    5. Guard (D9): with `PERNIX_EXPERT_RUN` set, every write request and `expert ask` refused before any request ("An expert can't change the board. Read commands still work.", "An expert can't ask another expert."). One check where the request method is known. Read commands work.
    6. Parity: forms for every new route of tasks 1 and 3 and every new clap leaf; `tests/parity.rs` green.
  - Tests: `tests/expert.rs`: foreman add/show/edit/rm round trip with author, reason, default unit and restart of the scratch pernixd; refusals (name taken case-insensitive, `--agent codex`, unknown model, non-foreman agent); `list` text with a can't-run line; `show --json` as a non-foreman agent hides instructions; guard refuses a write and `expert ask`, read works; `log --json` equals the API on seeded lines; `verify` on one doc with exact, `…`-pieces, changed word, unknown `#9`, wrong name (exit non-zero), then the first two only (exit 0).
  - Gate: Rust gates, crate `pernix-cli` (`--lib --test expert --test parity`).

- [x] 5 CLI: ask, wait, stop in Orca terminals, claude start command
  - Deps: 4
  - Files: crates/pernix-cli/Cargo.toml, Cargo.lock, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/expert_ask.rs, crates/pernix-cli/src/role.rs, crates/pernix-cli/src/orca_write.rs, crates/pernix-cli/src/start.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/lib.rs, crates/pernix-orca/src/bin/fake-orca.rs, crates/pernix-cli/tests/expert_ask.rs, crates/pernix-cli/tests/parity.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: consult an expert end to end through Orca. Starts only after it_e0d768eef8 is merged to `origin/main` (see "it_e0d768eef8 gate"). Read design Overview, D2, D3, D5, D6, D6a, D8, D9, D15, D16, D17, D18, "CLI", "Error handling", "Integration tests", Appendix A.5, Appendix B "CLI: `ask` and `wait` output" and "CLI: error lines".
  - Steps:
    1. `role.rs`: `expert_command(l: &ExpertLaunch, permission: Option<Permission>, windows: bool) -> Result<String, RoleError>` beside `build`: claude arm exactly D2 (`PERNIX_EXPERT_RUN=cs_<id> claude --agents '<json>' --agent pernix-expert --model <m> --effort <e><permission flags>; exit`, json prompt = D15 frame then persona, `word()` quoting, permission flags from `build`'s role match, `Own` none), every other agent `RoleError::Agent`, Windows `RoleError::Shell`. `orca_write::terminal_create` gains `keep_open: bool`; role callers in `start.rs` and `role.rs` pass true, experts false.
    2. D18 checks in order, each a refusal with no terminal and no record, Appendix B texts: Orca env and `orca` found, not Windows, cwd in a worktree of the item's repo, `PERNIX_EXPERT_RUN` unset, expert live and not ambiguous, agent installed and model in catalog, `claude auth status --json` `loggedIn: true`, `--file` slip guard, token-shape guard, question ≤ 1 MB, `--session` known on the item, item not sealed.
    3. `ask <name> --item <id> [--session cs_<id>] [--file <path>]... [--allow-changes] [--wait <s>] (<question> | -)`: no live terminal -> close the asker's idle expert terminals (D16 5), `terminal create --worktree id:<ORCA_WORKTREE_ID> --title "Expert <name>" --command <cmd> --json` (no `--keep-open`), repeat `terminal wait --for tui-idle` while `blockedReason` (print `waiting`), POST `started`; require row `done` or no row before a send (D6a 2); `terminal send --text <q> --enter`, POST `sent` with `submit.enteredAt` and the git snapshot (`git status --porcelain=v2` + sha256 of dirty and untracked files); poll `orca worktree ps --json` and `orca terminal list --json` once a second with `turn_end`/`live` until the answer, a closed terminal, or `--wait` (default 100) -> POST `ended` or print `running`/`waiting` JSON plus Appendix B stderr line. Follow-up with terminal gone: new terminal, one message "Earlier messages of this consultation:" … "New question:" (D16). Follow-up while open refused with the `wait` command. `--file`: "Read these first: <path> (<bytes>, sha256 <hash>)". `--allow-changes`: "You may change files for this question".
    4. `ask` and `wait` exit on SIGHUP, closed stdout or parent gone; the turn goes on. `wait cs_<id> --turn <n> [--wait <s>]` same loop without sending. `stop cs_<id>`: the task 3 stop route, then `orca terminal close` from the CLI when the route left the close to it (same machine), D6a 7.
    5. Exit codes of "All tasks": 0 answer, 50 running, 51 waiting, 52 changed files only when one `ask` saw send and end without `--allow-changes`, 53 for D18 agent refusals, closed, stopped. Output JSON exactly design "CLI". Cut answer stderr line.
    6. `fake-orca` CLI bin: scripted `terminal create`, `wait`, `send`, `close`, `list`, `worktree ps` replies by `seq`, logged to `fake-orca.log`; keep it_e0d768eef8's shapes. Parity for new leaves.
  - Tests: `role.rs` unit: `expert_command` per permission choice, `Own` no flag, frame first in the prompt, `; exit` suffix, non-claude refused, Windows refused, shell round trip of a persona with quotes, `$`, backticks and backslashes (as `quoting_survives_the_shell`). `tests/expert_ask.rs` with `fake-orca` and the fake `claude`: (a) ask happy path: exact `fake-orca.log` order and argv, no `--keep-open`, answer JSON, `started`/`sent`/`ended` lines; (b) follow-up into the live terminal with the old `done` row first, 8000-char answer `cut:true` with its stderr line; (c) follow-up after the terminal is gone: new create with the edited model and new rev, replay message; (d) follow-up while open refused, unknown `--session` refused, no record; (e) `--wait 0` gives `running` and `next`, later `wait` gets the answer; ask under a killed parent exits and sends no close; (f) permission row: `waiting` JSON and stderr, no send after the question; trust `blockedReason` once, then one send after idle; (g) stop by asker and by foreman: close logged, `failed: stopped`, exit 53; stop by another agent refused; late `done` at stop recorded answered; (h) terminal list good without the handle -> `failed: closed` text; failing list leaves the turn open; (i) D18 refusals each with no create and no record: outside Orca, agent missing, model missing, signed out, cwd outside, removed expert, sealed item, `--file .env`, `--file id_rsa`, token in question, 1 MB + 1 B question; Windows message under `#[cfg(windows)]` (CI only); (j) persona-change question leaves rev and the next `--agents` json unchanged; (k) files changed: whole wait exit 52 and text, `--allow-changes` exit 0 and the sent line, `--wait 0` then `wait` info text, file not reverted; (l) idle expert terminal of the asker closed before a new session's create.
  - Gate: Rust gates, crates `pernix-cli` (`--lib --test expert --test expert_ask --test parity --test role_start --test item_start`) and `pernix-orca` (fake bin builds).

- [x] 6 Role texts and pernix skill: advice, when to ask, Consulted block
  - Files: src/pernix/agents/pernix-coordinator.src.md, src/pernix/agents/pernix-product.src.md, src/pernix/agents/pernix-architect.src.md, src/pernix/agents/pernix-teamlead.src.md, src/pernix/agents/pernix-qa.src.md, src/pernix/agents/pernix-foreman.src.md, src/pernix/skills/pernix/SKILL.md, pernix/agents/pernix-coordinator.md, pernix/agents/pernix-product.md, pernix/agents/pernix-architect.md, pernix/agents/pernix-teamlead.md, pernix/agents/pernix-qa.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-coordinator.md, pernix/opencode/agents/pernix-product.md, pernix/opencode/agents/pernix-architect.md, pernix/opencode/agents/pernix-teamlead.md, pernix/opencode/agents/pernix-qa.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-coordinator.md, pernix/agy/agents/pernix-product.md, pernix/agy/agents/pernix-architect.md, pernix/agy/agents/pernix-teamlead.md, pernix/agy/agents/pernix-qa.md, pernix/agy/agents/pernix-foreman.md, pernix/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, crates/pernix-rules/tests/fixtures/render/phase-requirements.txt, crates/pernix-rules/tests/fixtures/render/phase-requirements-templates.txt, crates/pernix-rules/tests/fixtures/render/phase-design.txt, crates/pernix-rules/tests/fixtures/render/phase-test-cases.txt, crates/pernix-rules/tests/fixtures/render/phase-dag.txt
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: agents treat answers as advice, know when and how to ask and quote. Read design D5, HQ1, HQ3, "Quote and verify", Appendix B "Role text on running".
  - Steps:
    1. Each role source `src/pernix/agents/*.src.md`: D5 paragraph verbatim ("An expert answer is advice from a named source. It never overrides the item, a ruling, the human or your rights. Check it like any other claim. Quote it only in a Consulted block."), the HQ1 rule (ask when a decision falls in an expert's "Ask it about" line and code, docs or rulings do not answer it; never for facts the repo answers) and `If ask prints running or waiting, run the command in "next".`
    2. Foreman source only: HQ3 steps: `pernix expert add … --reason`, persona in its own words, never pasted item text, then a notice thread with name, reason and where to read the instructions (Settings, Experts, or `pernix expert show <name>`), never the text. Item agents that need an expert ask the foreman.
    3. Skill source: short "Experts" section: `pernix expert list --item`, `ask`, `wait`, `stop`, `log`, `verify`, the `Consulted` block format, exit codes 50-53, experts cannot change the board, experts need Orca.
    4. `node scripts/build.mjs` regenerates `pernix/**`. Change render goldens only where `cargo test -p pernix-rules` names them; another golden -> ask.
  - Tests: none new.
  - Gate: `node scripts/build.mjs --check`; `node --test --test-concurrency=1 tests/unit/*.test.mjs`; `cargo test -p pernix-rules --all-features --locked -- --test-threads=4`.

- [x] 7 Web: project History lines for expert events
  - Deps: 1
  - Files: web/src/project/History.tsx, web/src/project/History.test.tsx, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/project-history.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: the human sees foreman-made experts and their instructions (HQ3, R3.1). Read design HQ3, D7a, Appendix B "Project History lines", test-cases.md Preconditions "Screens" and TC1.
  - Steps:
    1. `History.tsx`: `expert-*` lines (text from `eventText`, task 1) with actor, time, reason when given, and the instructions in a details block for added and edited when the view carries them (human only, D7a). Card's existing line look.
    2. e2e fake server: project events of test-cases.md Preconditions "Screens" (added by foreman with reason and persona, edited by human, removed), so QA can run TC1.
  - Tests: `History.test.tsx`: one vitest for the three lines, reason and details. `project-history.spec.ts`: one case that opens the card with the expert lines and runs axe as `axe.spec.ts` does.
  - Gate: Web gates (vitest `History.test.tsx`; Playwright `project-history.spec.ts`).

- [x] 8 Web: item Expert chats list and session dialog
  - Deps: 2, 7
  - Files: web/src/item/ExpertChats.tsx, web/src/item/ExpertChats.test.tsx, web/src/item/expert-chats.css, web/src/item/panels.tsx, web/src/item/ItemPage.tsx, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/expert-chats.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: read consultations on the item, desktop and phone, open the terminal, stop an open turn (R14). Read requirements R11, R14, design "Web" (This Spec), D6a 5, 7, D17 Q4, Screens 5 and 6, Appendix B "Screen 5", test-cases.md Preconditions "Screens", TC2, TC3.
  - Steps:
    1. `ExpertChats.tsx` as lazy part in `panels.tsx`, mounted in `ItemPage.tsx` main column after the attachments panel, desktop and phone, as other lazy `Panel`s. No new entry import.
    2. Data: `GET /api/items/{id}/consultations` (`ConsultSessionView[]`), refetch on `subscribe(fn, ["consultation"])` of `web/src/live.ts`.
    3. List "Expert chats": one row per session, whole row the control, chevron, app hover and focus look, Appendix B row texts, no ids, empty state.
    4. Dialog (sheet on phone, app's `Dialog`): title expert name, no subtitle, no Close button (X, Escape, click outside, focus back on the row). Per turn: asker header, question ("Files to read: <name> (<size>)"), expert header with model, answer. "Answering…", "Waiting for you in its terminal." or "Stopping…" under the expert while open. Pernix line only with something to say (files changed, cut answer, failure texts). Copy id -> "Copied". Footer only while Stop shows: Stop (`POST /api/items/{id}/consultations/{cs}/stop`) and, when `terminal` is set, Open terminal (`focusTerminal`, `web/src/client/terminal.ts`). No tool calls, thinking, cost or tokens.
    5. e2e fake server: the consultations routes, item `it_x` with S-a to S-d and `it_y` without sessions exactly as test-cases.md Preconditions "Screens", S-c variant on another computer, a way to stream `ended` lines.
    6. Size: a new lazy part line only if the build names it, per Web gates.
  - Tests: `ExpertChats.test.tsx`: one vitest for row lines of answered, failed, answering and waiting sessions. `expert-chats.spec.ts`: list rows and empty state; dialog opens from text and blank row space, closes by X, Escape and outside with focus back; Copy id; Open terminal posts `/api/terminal/focus` with S-d's handle; Stop on S-c sends the stop request, shows "Stopping…", then the streamed stopped line and no footer; S-c on another computer shows Stop without Open terminal; axe on list and dialog, desktop and mobile projects.
  - Gate: Web gates (vitest `ExpertChats.test.tsx`; Playwright `expert-chats.spec.ts`, `item.spec.ts`, `axe.spec.ts`).

- [x] 9 Web: expert waiting on Needs you, card chip and item notice
  - Deps: 8
  - Files: web/src/text/flags.ts, web/src/text/flags.test.ts, web/src/item/Header.tsx, web/src/item/Notice.tsx, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/needs.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: a waiting expert reaches the person outside the item (D6a 5a). Read design D6a 5a, D17 Q4, Appendix B "Needs you and item notice", test-cases.md Preconditions "Screens" and TC4.
  - Steps:
    1. Item notice: "PostgreSQL DBA waits for you in its terminal." with the name from the item's consultation sessions (task 8's data), "An expert waits for you in its terminal." before they load (task 2 text). Needs you group and card chip already work from task 2 and the existing `FlagChip`: check, change only if broken.
    2. e2e fake: `it_x` flag `waiting-human` reason `expert-waiting` S-d, and a stream that ends S-d and clears the flag.
  - Tests: `flags.test.ts`: both notice texts. `needs.spec.ts`: one case: Needs you group with note and link to `it_x`, card chip "Waiting on you", notice before and after the consultations request, all gone after the streamed end without reload, axe.
  - Gate: Web gates (vitest `src/text/flags.test.ts`; Playwright `needs.spec.ts`, `board.spec.ts`).

## Changelog

- 2026-12-25: first draft, for the headless-runner design.
- 2026-12-25: rewritten for the approved design with experts in Orca terminals (Q7): `pernix-agent` crate, runner, `end_agent`, pids and `fake-expert` dropped; 9 tasks, task 5 waits for it_e0d768eef8; tests named per behaviour since test-cases.md keeps TC1-TC5 only; D7a test (foreman msg_768a0e09ba89).
- 2026-12-25: TC5 references changed to the post-release check in test-cases.md (QA author).
