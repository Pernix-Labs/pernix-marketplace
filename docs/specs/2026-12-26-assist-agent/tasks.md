---
status: approved
createdAt: 2026-12-26T09:49:14Z
updatedAt: 2026-12-28T13:18:41Z
approvedAt: 2026-12-26T09:53:09Z
completedAt: 2026-12-26T13:52:09Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Choose the agent for Pernix's own AI help

**Spec ID:** 2026-12-26-assist-agent
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) **Item:** it_0554371ed7

## DAG shape

```
1 ──> 2 ──> 3 ──> 4     Rust, one at a time
└───> 5                 web only
```

- Live workers <= 2. 1 alone, then 5 beside Rust chain. 3 waits for 2 only to keep one cargo run at a time.

## All tasks

- Read first: requirements and design sections named in task, this section, STANDARDS block of dispatch. Code contradicts task or design: `orca orchestration ask`, never guess.
- Write only files on Files line. Compiler or failing test names another file: ask first.
- Never touch: item page, assignment, start prompt (it_6ecb454421); `expert_ask.rs`, ended path of engine `consult.rs` (it_b2982a8122). Windows leftover temp dir (it_cdd2831f02): don't fix, don't make worse.
- All texts verbatim from design "Texts that change", new ones included. `PROTOCOL` stays 13. No new crate, no new dependency.
- Tests: only those task names, one per defect. Fakes, scratch HOME and scratch data dir only. Test support gives every agent that fake Orca lists same models, so locked codex fields are checked on web fake server only. Never run real `orca`, `claude`, `codex`, `agy`, `opencode`. No sleeps, no wall clock.
- Load: heavy commands `caffeinate -i -s timeout 1800 nice -n 15 <command>`, one at a time, `CARGO_BUILD_JOBS=4`, `--test-threads=4`. Vitest `--maxWorkers=2`, Playwright `--workers=2`, headless. Only tests of changed files. CI runs full suite.
- `CARGO_TARGET_DIR`, pnpm store and pnpm cache in own `mktemp -d` scratch dir. Delete scratch by literal path before `worker_done`, except screenshot folder of task 5.
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag, CI rerun.
- **Rust gate**, each its own command: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; same with `--all-features`; `cargo test -p <crate> --all-features --locked <targets on Gate line> -- --test-threads=4`. Before daemon and CLI tests build bins as STANDARDS says, also `cargo build -p pernix-store --features fake --bins`.
- **Web gate** in `web/`, pnpm only: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest on named files, `pnpm run build`, `pnpm run e2e --workers=2 <named specs>`.
- Size: worker may raise a line of `web/scripts/size-limits.mjs` for approved texts and screens, only when build names it, entry up to 57900. Task 4 may raise bound of `clap_parse_largest_form` to measured value plus at most 50. No new import in entry's static graph. Never trade function for size.
- `worker_done` lists: tests run, every size raise with old and new number.
- Agents: every task `claude-haiku-5-5` high. Haiku failing verification twice: `claude-opus-5-6` medium.

## Delivery (coordinator)

- Before PR: it_6ecb454421 and it_b2982a8122 are merged, then merge main, regenerate TS and skill copies, run both gates again.
- PR body names: `--no-session-persistence` as fix of today (design D2), every size raise, steps of design "Real codex run" for `codex`, and same steps for `claude` (`--agent claude --model haiku --effort low`). Foreman runs both.

## Tasks

- [x] 1 Wire types, list of agents, error kinds, codex in service PATH
  - Files: crates/pernix-model/src/role_agent.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-api/src/errors.rs, crates/pernix-api/src/assist.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/src/expert.rs, crates/pernix-svc/src/capture.rs, web/src/api/AiHelpSet.ts, web/src/api/AiHelpView.ts, web/src/api/SetAiHelp.ts, web/src/api/AiHelpState.ts, web/src/api/AiHelpRefusal.ts, web/src/api/RuleError.ts, web/src/api/ErrorKind.ts, web/src/api/index.ts, web/src/system/ExpertForm.tsx, web/e2e/experts.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: shared types for engine, API, CLI and web (R2.1, R2.2, R2.3, R2.6, R6.1, R6.7).
  - Read: design "Which agents", D3 last point, D5, D6, "Components and interfaces", "Data and wire changes", "Texts that change".
  - Steps:
    1. `AI_HELP_AGENTS = ["claude", "codex"]` in `role_agent.rs`, apart from `EXPERT_AGENTS`. Beside it built-in entry: `claude`, `haiku`, `low`.
    2. `AiHelpSet` (`RoleAgentSet` without `role`), `AiHelpView {entry, builtIn, agents, history}`, `SetAiHelp {entry, quote?}`, `AiHelpState {agent, state}` with `state`: `ok | not-installed | signed-out | unknown | not-offered`.
    3. `RuleError` gains one variant `ai-help` with `code: AiHelpRefusal`: agent, model or effort, each with values its text needs. `Display` prints three "Refused" texts of design, list of agents from `AI_HELP_AGENTS`.
    4. `ErrorKind`: `claude-missing` becomes `agent-missing` (503), new `ai-help-agent` (409). `ApiError` follows, both carry agent in `detail.unavailable.reason`. Exit 18 for both. Message: "{agent} is not found on this computer".
    5. Callers in `assist.rs`, `expert.rs`, `ExpertForm.tsx`, `experts.spec.ts` only follow new kind. Their other texts change in tasks 4 and 5.
    6. `TOOLS` in `capture.rs` gains `"codex"`, last. Update its doc comments.
    7. `cargo xtask gen-ts`. Extend goldens in `ts.rs`.
  - Tests: `wire_roundtrip.rs`: new types, three refusal texts. `errors.rs` table: both kinds. `capture.rs`: codex dir captured.
  - Acceptance: whole workspace and web compile, behaviour same as before except renamed kind.
  - Gate: Rust gate, `pernix-model`, `pernix-svc` (`--lib`), `pernix-api` (`--lib`), `pernix-cli` (`--lib`). Web gate without build (Playwright `experts.spec.ts`).

- [x] 2 Store: agent table, codex run, upper limit
  - Deps: 1
  - Files: crates/pernix-store/src/assist.rs, crates/pernix-store/src/bin/fake-claude.rs, crates/pernix-store/tests/assist.rs, crates/pernix-api/src/assist.rs, crates/pernix-daemon/tests/assist.rs, crates/pernix-cli/tests/expert.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: run claude or codex through one shared run (R5.3, R6.2, R6.3, R6.7).
  - Read: design "Which agents", D1-D4, D14, "Error handling".
  - Steps:
    1. `Claude` becomes `Agent { spec: &'static Spec, exe, env }`. `Spec`: `name`, `args`, `reply`, `signed_in` as plain `fn`. `args` gets run dir, system text, schema, model and effort, writes files it needs into run dir and returns arguments. `find(name)` replaces `find_claude()`, same folders, looked up at each start, never cached. Env, dir, record, cancel, kill stay shared.
    2. claude: today's arguments plus `--no-session-persistence`. codex: every argument of D3's command, copied, none added, dropped or reordered; schema in `<run dir>/schema.json`, cwd empty folder `work`. Model and effort are options, flag and value both left out when unset. A flag that seems wrong: ask, never drop it. These flags are what keeps tools off.
    3. `toml_string(&str)`: `serde_json::to_string`, then replace U+007F by `\u007f`. Argument is `developer_instructions=` joined with its result, no format string quotes it.
    4. `Reply` gains `TooOld`, only codex returns it. codex reply reads exit code first: 2 = `TooOld`, other than 0 = `Failed`, 0 = last `agent_message` of stdout per D3. `codex login status`: exit 0 = yes; not 0 with "Not logged in" in stdout or stderr = no; else unknown. Same `child::run` with `AUTH_LIMIT` and cancel as claude's.
    5. `RUN_LIMIT` = 5 minutes replaces `NO_LIMIT` in run. `Run::wait(self, cancel, limit)` only passes limit on to `Spawned::wait`, which already kills and reaps. `Ok(None)` = cancelled or limit reached, caller tells them apart by cancel flag. Don't edit `child.rs`.
    6. `fake-claude` also plays codex, no second bin: `exec` uses same prompt protocol, `login status` follows `FAKE_CLAUDE_AUTH`.
    7. Same bin, both agents, for QA (TC3, TC5, TC6), where prompt is a person's text: env `FAKE_ASSIST_DIR` (through `Agent.env`) names a folder that steers it in place of prompt. File `signed-out`: sign-in check says no. File `hold`: run blocks while it exists. Files `reply` and `code`: stdout and exit code, default a good reply and 0. Each run appends one JSON line to `log`: arguments, stdin, cwd and its listing, schema, own pid, pid of its long-lived child. Update doc comment.
    8. Callers in `pernix-api` and tests only follow new names and pass `claude`, `haiku`, `low`. Setting comes in task 4.
  - Tests: arguments per agent, with and without model and effort; `toml_string` (quote, backslash, new line, tab, control character, DEL, non-ASCII); codex reply (last `agent_message` wins, no message, text no JSON, exit 1, exit 2); codex sign-in ("Not logged in", other failure); one run steered by `FAKE_ASSIST_DIR` for step 7.
  - Acceptance, checked line by line in `worker_done`:
    - Test compares codex's whole argument list with D3, and claude's whole list with today's plus one flag.
    - `impl Drop for Run`, `clear_leftover` and `temp_dir` have no logic change in diff: end tree and reap, then delete dir, then delete `assist.json`. So Windows leftover gets no worse.
    - Existing tests for cancel (child, grandchild, temp dir gone) and leftover stay green.
  - Gate: Rust gate, `pernix-store` (`--lib --test assist`), `pernix-api` (`--lib`), `pernix-daemon` (`--test assist`), `pernix-cli` (`--test expert`).

- [x] 3 Engine: keep and check the setting
  - Deps: 1, 2
  - Files: crates/pernix-engine/src/settings.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/settings.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one setting per computer, safe on bad data, right people only (R1.1-R1.7, R2.2-R2.5).
  - Read: design D5, D6, D7, "Data and wire changes". Patterns: `push_expert`, `experts_bad` in `settings.rs`; `set_role_agent_global` in `core.rs`.
  - Steps:
    1. `settings.json` key `aiHelp`: array of `AiHelpSet`, oldest first, last counts, `entry: null` = cleared. Raw array stays in `Settings.file`, write appends to it. Don't use `list()`: it drops bad entries.
    2. Unreadable last change: default and log line, older change must not count again. No array: default, writes refused, value stays.
    3. Rights and quote check of `set_role_agent_global` become one helper, both setters use it. Role agents behave as before.
    4. `Core`: view (`AiHelpView`), entry to run now (set entry, else built-in), setter. Setter checks in D6 order. Equal to built-in: always allowed. No models known for agent: any model goes through. Effort without model: accepted when any model of agent offers it.
    5. Effort check is own code beside `Matrix::check`, which skips it unless source is `orca`. Setter never looks at installed or signed in.
    6. Entry whose agent left `AI_HELP_AGENTS` stays and is returned as it is. Save through `save_settings`, then `log.resync()`.
  - Tests: bad last change gives default and survives a save; no array refuses write; restart keeps setting; worker refused, foreman without quote refused, with quote kept in history; agent outside list, unknown model, unknown effort refused and nothing changed; built-in allowed when list lacks it.
  - Gate: Rust gate, `pernix-engine` (`--lib --test settings --test limit`).

- [x] 4 API and CLI: routes, draft runs the chosen agent, `pernix settings ai-help`, skill
  - Deps: 2, 3
  - Files: crates/pernix-api/src/assist.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/errors.rs, crates/pernix-api/src/lib.rs, crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/tests/settings.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-cli/tests/alloc.rs, crates/pernix-daemon/tests/assist.rs, crates/pernix-daemon/tests/support/mod.rs, docs/architecture/experts.md, src/pernix/skills/pernix/SKILL.src.md, pernix/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: setting decides what runs, every failure names agent that ran, CLI does what Settings does (R3.4, R4.1-R4.4, R5.1-R5.4, R6.1-R6.4, R6.7).
  - Read: design diagram, D7, D8, D11, D13, D14, "Components and interfaces", "Data and wire changes", "Error handling", "Texts that change". Pattern for CLI: `cards-per-column` and `role-agent` in `cli.rs`, `build.rs`, `forms.rs`, `out.rs`.
  - Two commits: steps 1-8 (API) with their tests green, then steps 9-14 (CLI).
  - Steps, API:
    1. `GET` and `PUT /api/settings/ai-help`, `GET /api/settings/ai-help/state`, all `On::Both`. Add their forms in `forms.rs` in same commit, else parity test fails.
    2. `draft`, in exactly this order: who check, parse, one `with_core` for entry and matrix, agent outside `AI_HELP_AGENTS` gives 409 `ai-help-agent`, agent not found gives 503 `agent-missing`, build schema, `take` slot, create `Held`, `Run::start`, `record`. Refusals come before `take`, so a refused request never cancels an open run.
    3. Agent, model and effort are read once there and moved into run thread. Error lines use that agent, never a second read of setting.
    4. Run thread keeps today's order: `wait`, build line, `avail.note`, `drop(held)`, `done.send`, then send line only if cancel flag is not set. Result of `wait(&flag, limit)`:
       - `Ok(Some(out))`: line from reply, step 5.
       - `Ok(None)`, flag set: no line.
       - `Ok(None)`, flag not set (limit): `failed`, no sign-in read.
       - `Err`: `failed`, no sign-in read.
    5. Reply to line: `Draft` that passes `check` = `{"draft"}`; `Draft` that fails it or `Bad` = `bad-reply`; `TooOld` = `too-old`; `Failed` = sign-in read, "no" gives `signed-out`, yes or unknown gives `failed`. Every error line: `{"error", "agent"}`. Nowhere a second run or another agent.
    6. `Avail`: one `Seen` and one `gate` per agent of `AI_HELP_AGENTS`, logic of `signed_in` unchanged. `note` gets agent and changes only that one. A codex sign-in read never blocks or changes claude's. Never hold a `std` mutex across `.await`, never probe inside `with_core`.
       State route: agent outside list `not-offered`, not found `not-installed`, else sign-in: yes `ok`, no `signed-out`, unreadable `unknown`. Expert availability keeps Orca's list rule and uses claude's cache.
    7. `schema(&Matrix, agent)` per D13: every field required, null form per agent. `SYSTEM` gains its one sentence.
    8. `Hook`: fake claude, fake codex, each with its env, and optional run limit. No limit given: `RUN_LIMIT`. Zero ends a run at once (D14). `Hook` stays reachable through `Running::assist_hook` from an example, because QA (TC6) sets zero limit and `FAKE_ASSIST_DIR` in a scratch copy of `web_host.rs`.
  - Steps, CLI:
    9. `pernix settings ai-help [--agent] [--model] [--effort] [--unset] [--quote]`. No flag reads. `--model`, `--effort` need `--agent`. `--quote` needs `--agent` or `--unset`. `--agent` and `--unset` exclude each other.
    10. Read calls both GET routes: line of design, second line "Can't run: …" for `not-installed`, `signed-out`, `not-offered`. `unknown` or failed state read: no second line, exit 0. `--json`: route's body plus `state`.
    11. `expert draft`: every error text of design, agent's display name from stream line's `agent` or `detail.unavailable.reason`. Remove fixed Claude texts. `failed`, `too-old`: exit 18.
    12. One line in Role agents section of `SKILL.src.md`: read and set command, foreman needs `--quote`. Render copies with `node scripts/build.mjs`, never by hand.
    13. `alloc.rs`: raise bound only if test fails, comment names this item and measured value.
    14. `docs/architecture/experts.md` "Prompt box" and "Limits": agent from setting, `aiHelp` key, codex command, new errors, upper limit.
  - Tests:
    - api: both schemas require every field; null reads as not set; signed-out codex leaves claude's cached `ok` alone.
    - daemon: setting picks fake; change during a run leaves it alone and next run uses new one; each error with agent's name; stored agent outside list starts nothing; codex too old, signed out; limit zero gives `failed`, temp dir and `assist.json` gone. In limit test don't wait for fake's sockets: it may be killed before it connects.
    - cli: `settings.rs` read default, set, `--unset`, `--json`, foreman without quote refused, signed-out line; `expert.rs` draft texts name codex; `parity.rs` forms.
  - Acceptance, checked line by line in `worker_done`:
    - Existing daemon tests for closed connection, other form 409, same form replaces, stop leaves no process are green and unchanged except new names.
    - `take`, `release`, `close` and `impl Drop for Held` have no logic change in diff. Slot is freed only after reap and dir delete.
    - No path starts a process for `ai-help-agent` or `agent-missing`.
  - Gate: Rust gate, `pernix-api` (`--lib`), `pernix-daemon` (`--test assist --test stop --test nospawn --test routes`), `pernix-cli` (`--lib --test settings --test expert --test parity --test alloc`). Then `node scripts/build.mjs --check` and `node --test tests/unit/pernix-skill.test.mjs tests/unit/pernix-manuals.test.mjs`.

- [x] 5 Web: AI help in Settings, New expert names the agent
  - Deps: 1
  - Files: web/src/system/AiHelp.tsx, web/src/system/AiHelp.test.tsx, web/src/system/RoleDefaults.tsx, web/src/system/RoleDefaults.test.tsx, web/src/system/settings.css, web/src/system/ExpertForm.tsx, web/src/assign/RoleRows.tsx, web/src/client/settings.ts, web/src/client/http.test.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/ai-help.spec.ts, web/e2e/experts.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard; verifier opens every screenshot listed in worker_done and compares it with design before its verdict
  - Isolation: worktree
  - Purpose: see and change setting on desktop and phone, help and errors name agent that runs or ran (R3.1-R3.8, R6.1-R6.6).
  - Read: design D7, D9-D12, "Web", "Texts that change", "Error handling", "Screens that change". Look at pictures `P1-*`, `P2-*`, `P3-*` in spec dir.
  - Two commits: steps 1-6 (Settings) with their tests green, then steps 7-9 (New expert).
  - Steps, Settings:
    1. `client/settings.ts`: read, set, state, routes as in design "pernixd". Fake server answers all three, default `claude`, `haiku`, `low`.
       Controls on fake server, for this spec's tests and QA (TC1, TC2), usable from outside the page while Settings is open, built as its existing test controls: set value with resync (as another client), state per agent (all five of `AiHelpState`), setting read fails, state read fails, save refused with a reason. Each failure can be switched off again.
    2. `AiHelp.tsx`, imported only by lazy `RoleDefaults.tsx`: own `<ul>` under role list, same columns, line "Fills in the form for a new expert." below. Shown for every "Applies to" choice, not in count "1 of 5 are set".
    3. Source "Set for all of Pernix" or "Built-in default". Marks for `signed-out`, `not-installed`, `not-offered`, display name from `agentLabel`. `unknown` or failed state read: no mark. Row doesn't wait for state.
    4. Own load, own error line with Retry, roles stay usable. Read again on resync.
    5. `AgentDialog` gains `title` and `only`; `only` = `agents` from route, no copy of list in web code. Role dialogs unchanged. Dialog isn't a child of row (`.px-set__role > :last-child`).
    6. "Use default" clears. Refused or failed save: reason shown, choice stays in fields. Not writable: Change disabled with reason.
  - Steps, New expert:
    7. Reads setting through call of step 1 when it opens and on resync. Until read, or read fails: "AI fills in the form. You can change anything before you save." Edit reads nothing.
    8. Errors `signed-out`, `bad-reply`, `failed`, `too-old`: name from stream line's `agent`, never from setting. `agent-missing`, `ai-help-agent`: name from `detail.unavailable.reason`. Names through `agentLabel`. After each error prompt and fields stay, Fill in works again, form saves by hand.
    9. Fake server sends `agent` in error lines. Control: next run ends with a chosen error, `failed` for QA (TC1).
  - Steps, screenshots:
    10. Headless Playwright, each at desktop light, desktop dark, phone: six screens of design "Screens that change", and four it did not render: missing mark, left-the-list mark, load error, refused save. 30 files, in own `mktemp -d` folder apart from build scratch, named like design pictures. Compare first 18 with `P1-*`, `P2-*`, `P3-*`, fix differences, take them again after last code change.
  - Tests:
    - vitest: mark per state, none for `unknown`.
    - Playwright `ai-help.spec.ts`: change, back to default, signed-out mark, resync, load error with Retry, read-only, refused save, axe on row and dialog, desktop and phone.
    - Playwright `experts.spec.ts`: extend error table with `failed`, `too-old`, `ai-help-agent` and new missing text; help names codex when set; error names agent of line when setting changed during run.
  - Acceptance:
    - `worker_done` lists full path of all 30 screenshots, each with result. Files show final code.
    - Verifier looks at each screenshot before its verdict: missing file, clipped or overlapping part, or difference from design is a fail.
    - Screenshot folder stays until verdict, then coordinator deletes it. Not committed.
    - No fixed "Claude" left in `ExpertForm.tsx` texts.
  - Gate: Web gate (vitest `src/system/AiHelp.test.tsx src/system/RoleDefaults.test.tsx src/system/Experts.test.tsx src/client/http.test.ts`; Playwright `ai-help.spec.ts role-agents.spec.ts settings.spec.ts experts.spec.ts`).

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: test controls that test-cases.md needs: fake codex steered by a folder, zero run limit in `Hook`, fake server controls.
- 2026-12-26: foreman msg_1097c510a8d3: seven tasks become five. Merged API and CLI (old 4 and 5: shared files, back to back, no interim parity exemption) and both web tasks (old 6 and 7). All tasks on Haiku high, hard points of store and API are explicit steps and acceptance lines. Web task keeps screenshots, verifier looks at them before its verdict.
