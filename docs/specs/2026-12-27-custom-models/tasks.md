---
status: pending-review
createdAt: 2026-12-27T17:14:17Z
updatedAt: 2026-12-27T17:14:17Z
approvedAt: null
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Add your own models for agents like OpenCode, Codex and Antigravity

**Spec ID:** 2026-12-27-custom-models
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) **Item:** it_55cd94a589

## DAG shape

```
1 ──> 2 ─────────────────────────────────────> 8
1 ──> 3 ──> 5 ──> 6.1 ───────────────────────> 8
1 ──> 4 ──────┴─> 6.1
              5 ──> 6.2 (after PR #288) ─────> 8
              5 ──> 7.1 (after it_e72ec900de) ──> 7.2 ──> 8
```

- Live workers <= 2.
- 1 first, alone. Then pairs from {2, 3, 4}; 5 after 3; 6.1, 6.2, 7.1 after 5; 7.2 after 7.1; 8 last.
- Parallel pairs (disjoint files): 2+3, 2+4, 3+4, 2+5, 4+5, 6.1+6.2, 6.1+7.1, 6.2+7.1, 6.1+7.2, 6.2+7.2.
- **Merge gate OpenCode (G-288):** 6.2 starts only after PR #288 (it_ffafdcd595, OpenCode first turn) is merged into main and the coordinator has merged `origin/main` into the spec branch.
- **Merge gate web (G-E2):** 7.1 and 7.2 start only after it_e72ec900de (E2 `MatrixPickers`) is merged into main and merged into the spec branch. The coordinator asks the foreman before starting either.

## All tasks

- Read first: the design sections named in the task, this section, the STANDARDS block of the dispatch. Code contradicts task or design: `orca orchestration ask`, never guess.
- Design revision (coordinator msg_e02ddffe582a): OpenCode has no effort in this item. D1 `efforts` for `opencode` is empty, the web effort field shows "None offered" for OpenCode, `check` refuses any effort for OpenCode. D9 checks the name only, with `opencode models --standalone` (one `providerID/id` a line); no `/api/model` call, no variant check. D13 does not apply. Where design.md still says otherwise, this line wins.
- Write only files on the Files line. Compiler or a failing test names another file: ask first.
- Tests: only those the task names (ruling "do not add more tests than necessary"). No test depends on wall-clock time, sleeps or fixed timeouts. The 30 s OpenCode limit is never waited for: fakes exit.
- Never run real `orca`, `claude`, `codex`, `agy` or `opencode`. Fakes, scratch HOME, scratch data dir, scratch repo only. Never the real Pernix data dir.
- Heavy commands (cargo build/test/clippy, vitest, Playwright, `pnpm run build`), one at a time: `caffeinate -i -s /usr/bin/lockf -k /private/tmp/pernix-heavy.lock nice -n 15 timeout 1800 <command>`. Cargo `-j 4` at most, `--test-threads=4`. Vitest `--maxWorkers=2`, Playwright `--workers=2`, headless.
- `CARGO_TARGET_DIR` in own `mktemp -d` scratch dir. pnpm only, `pnpm_config_store_dir` and `pnpm_config_cache_dir` in that scratch dir, `pnpm_config_verify_deps_before_run=false`.
- **Test env:** every cargo test of the workspace or of `pernix-cli` runs with scratch HOME and PATH of only the toolchain dir plus `/usr/bin:/bin:/usr/sbin:/sbin`: `TC=$(dirname "$(rustup which cargo)")`, then `HOME=<scratch>/home PATH="$TC:/usr/bin:/bin:/usr/sbin:/sbin" <cargo test ...>`. Reason: `crates/pernix-cli/tests/expert_ask.rs` finds the real `codex`/`agy` otherwise; not this item's fix.
- Before every Rust commit: `cargo fmt --all`, then `cargo fmt --all --check` exits 0.
- **Rust gate**, each its own command: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; same with `--all-features`; `cargo test -p <crate> --all-features --locked <targets on Gate line> -j 4 -- --test-threads=4`.
- **Web gate** in `web/`: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, `pnpm exec vitest run --maxWorkers=2 <named files>`, `pnpm run build`, `pnpm run e2e --workers=2 <named specs>`.
- Generated `web/src/api/*.ts` only from `write_ts` (`cargo xtask gen-ts`). At most 8 new generated files per commit; more: stop and ask.
- Web size limits (`web/scripts/size-limits.mjs`): growth inside the slack needs nothing. Never add to the entry's static graph, never raise a recorded size, without asking the coordinator first with numbers. Never trim a feature for size.
- `PROTOCOL` stays 13.
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag.
- Agents: workers `claude:claude-haiku-5-5:high`. Verifiers `claude:claude-opus-5-5:medium`.

## Tasks

- [ ] 1 Model names: own-model table, token store form, shell quoting, wire types
  - Files: crates/pernix-model/Cargo.toml, crates/pernix-model/src/lib.rs, crates/pernix-model/src/text.rs, crates/pernix-model/src/models.rs, crates/pernix-model/src/own_model.rs, crates/pernix-model/src/shell.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/src/error.rs, crates/pernix-model/tests/ts.rs, web/src/api/ModelEntryView.ts, web/src/api/AgentEntryView.ts, web/src/api/RuleError.ts, web/src/api/OwnModelView.ts, web/src/api/OwnModelsView.ts, web/src/api/OwnModelRefusal.ts, web/src/api/OwnModelChange.ts, Cargo.lock
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: base every other task builds on (R1.1-R1.4, R7.1, R7.2, R7.4, R7.5, R8 store form, R9 helper). Read design D1-D4, D11, D15, "Data and wire changes", "Error handling".
  - Steps:
    1. `own_model.rs`: `OwnModel`, `OWN_MODELS` (3 rows), `of`, `check` per D1 table. OpenCode `efforts` empty (All tasks revision): any effort refused. Names of token shape `px-[a-z2-7]{29}` refused for every agent.
    2. `OwnModelRefusal` (`Pattern`, `Effort`, `Suffix`) as `RuleError::OwnModel` in `error.rs`, texts of D2. Agents without a row: today's old-shape refusal.
    3. `models.rs` (D4): process-wide intern table, `intern`, `name_of`, `stored(f)` thread-local scope, `tokens_in(&[u8])`. Token `px-` + 29 lower base32 chars of SHA-256(name). Add `sha2` (workspace dep) to `pernix-model`.
    4. `text.rs` (D3): `ModelName` becomes a Copy newtype over `InlineStr<32>`. `parse_model_name`: old shape as today, else up to 128 printable ASCII without space, interned. `as_str`, `Display`, `Serialize` give the name; inside `models::stored` the token. `Deserialize` through `parse_model_name`. Narrow names stored unchanged. Keep the public surface callers use today; if another crate stops compiling, ask.
    5. `shell.rs` (D11): `shell_word(s, windows) -> Result<String, ShellRefused>`, moved logic of `word` in `crates/pernix-cli/src/role.rs:568` (do not edit `role.rs`: task 6.2 switches it).
    6. `wire.rs` (D15): `ModelEntryView.saved: bool`, `AgentEntryView.own: Option<OwnModelView>`, `OwnModelView {placeholder, hint, pattern}`, `OwnModelsView {agents: [{agent, names}]}`, request body `OwnModelChange {agent, name, quote?}`. Register in `tests/ts.rs`, regenerate TS.
  - Tests (only these): `own_model.rs` one table test (good and bad name per agent, token-shape refusal, effort set incl. OpenCode none, agy suffix conflict). `models.rs`: wide name -> token -> name; narrow name stays itself; `stored` switches `Serialize` and `as_str`. `shell.rs`: `shell_word` of a name with `'`, space, `$( )`, backtick round-trips through `/bin/sh -c 'printf %s <word>'` unchanged.
  - Gate: Rust gate, `pernix-model` (lib tests, `--test ts`); `cargo check --workspace --all-targets --all-features -j 4`. Web: `pnpm run typecheck`.
  - Acceptance: tests green, workspace compiles, at most 8 new generated files, `web/src/api` matches `write_ts`.

- [ ] 2 Store: write wide names as tokens, repo dictionary
  - Deps: 1
  - Files: crates/pernix-store/src/repo.rs, crates/pernix-store/src/layout.rs, crates/pernix-store/tests/models.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: older pernixd keeps every repo readable (R8.1, R8.2). Read design D5, D6, the storage table, "Error handling" rows on tokens and dictionary.
  - Steps:
    1. Wrap every persisted write in `models::stored`: `Repo::journal` (`repo.rs:1376`), project append (`:1235`), item `experts.jsonl` and `consultations.jsonl` appends (`:647`, `:692`). DTO code in `lines.rs`, `item_io.rs`, `project.rs` unchanged.
    2. Dictionary `<login>/project/models.jsonl` (`layout.rs` path), `{"name":"<name>"}` a line, append-only. `Repo::journal` runs `tokens_in` over its bytes; an unknown token's line goes in the same journal write.
    3. `Repo::open` interns every `*/project/models.jsonl` name; an unparsable line is skipped.
  - Tests (only this): `tests/models.rs` writes every repo place of the storage table (item `model:`, history `agent-model`, `start-requested`, `role-agent`, DAG picks, actor, project role agents, project experts, item experts, consultations) with `openai/gpt-6-luna`; asserts no stored byte holds the name, every model field parses with the old `[a-z0-9.-]{1,32}` check, the dictionary holds it, a reopen gives the name back.
  - Gate: Rust gate, `pernix-store` (`--test models`, lib tests).
  - Acceptance: test green; no other store test changes.

- [ ] 3 Engine: saved names in settings, matrix view merge, prompt quoting
  - Deps: 1
  - Files: crates/pernix-engine/src/settings.rs, crates/pernix-engine/src/catalog.rs, crates/pernix-engine/src/prompt.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: saved-name list and its global dictionary (R2.2-R2.4, R4.1 storage, R8), saved names in every model list (R3.1, R4.2 data), safe `PERNIX_MODEL` line (R9). Read design D5 (settings part), D7, D11, D12, D15.
  - Steps:
    1. `settings.rs`: keys `ownModels` (agent -> names as typed, order of adding) and `modelNames` (every wide name a global entry used; never shrinks; interned at load). `save` runs inside `models::stored`. Functions add (refuses per `own_model::check`, no second copy) and remove (from `ownModels` only), used by task 5.
    2. `catalog.rs`: merge `ownModels` into the matrix view at read time, saved first, each id once, `saved: true`, efforts = D1 set; set `AgentEntryView.own` for own-model agents. Never write into `agents.json`.
    3. `prompt.rs` (`:69`, `:85`, `:97`): `PERNIX_MODEL=` value through `shell_word`.
  - Tests: none (design names none here).
  - Gate: Rust gate, `pernix-engine` (lib tests, whole crate tests to catch fallout).
  - Acceptance: engine tests green; an older-format `settings.json` loads unchanged.

- [ ] 4 Rules: own-model check replaces ModelMissing for own-model agents
  - Deps: 1
  - Files: crates/pernix-rules/src/matrix.rs, crates/pernix-rules/src/project.rs, crates/pernix-rules/tests/matrix.rs, crates/pernix-rules/tests/role_agent.rs, crates/pernix-rules/tests/preconditions.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: a matching name is never refused for missing from Orca's list (R5.1, R1.2, R1.4, R7.2, R7.5). Read design D14, D2.
  - Steps:
    1. `Matrix::check` (`matrix.rs:114`): own-model agent -> `own_model::check` and return, never `ModelMissing`. Other agents: today's path plus the old-shape refusal.
    2. `project.rs` expert rule: own-model agents through `own_model::check` instead of catalog membership.
    3. Existing tests in `tests/role_agent.rs` or `tests/preconditions.rs` that expect `ModelMissing` for `codex`/`opencode`/`antigravity`: switch them to an agent without a row, keeping what they test. Touch those files only for that.
  - Tests (only these, in `tests/matrix.rs`): Codex name outside Orca's list passes; Claude wide name refused.
  - Gate: Rust gate, `pernix-rules` (all its tests).
  - Acceptance: all `pernix-rules` tests green.

- [ ] 5 API: saved-name routes, worker start args, AI-help check
  - Deps: 3
  - Files: crates/pernix-api/src/lib.rs, crates/pernix-api/src/own_models.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/start.rs, crates/pernix-api/src/assist.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: web and CLI save, list, remove names (R2.2-R2.4, R4.1); Codex and Antigravity get model and effort through `worker_start` (R6.1, R7.3); AI help takes own names (R4.3, R6.2). Read design D10, D14 (AI-help), D20, "Data and wire changes", "Error handling".
  - Steps:
    1. `own_models.rs` + `routes.rs`: `GET /api/settings/models` -> `OwnModelsView`; `POST` / `DELETE` body `OwnModelChange` -> `OwnModelsView`, through task 3's settings functions. Rights as `settings role-agent`: human, or foreman with `quote`; else `HumanWordRequired`. Refusal: D2 text.
    2. `start.rs` `worker_args` (`:241`): own-model agent passes its model always, effort when in D1's set, also when Orca lists none. A token with no dictionary name: start refused "model name not known on this computer yet: <token>". Antigravity start failure line adds "(agent antigravity, model <m>)" when a model was passed (D10).
    3. `assist.rs`: AI-help model of an own-model agent checked by `own_model::check`, not catalog membership.
  - Tests: none (design names none here).
  - Gate: Rust gate, `pernix-api` (lib tests, whole crate tests).
  - Acceptance: `pernix-api` tests green; `PROTOCOL` still 13.

- [ ] 6.1 CLI: settings models command, agents listing, expert check
  - Deps: 4, 5
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/expert.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: every web action from the CLI (R4.1, R4.4), `pernix agents` shows saved names (R4.2), typed names accepted but never saved (R4.3, R5.1). Read design D14 (expert part), D20, D21, D22.
  - Steps:
    1. `pernix settings models` (list, every agent), `... models add <agent> <name> [--quote]`, `... models rm <agent> <name> [--quote]` -> task 5's routes. Refusals print the D2 text, exit 10.
    2. `pernix agents`: saved names after Orca's, marked `(saved)`; `--json` `saved: true`.
    3. `expert.rs` `check_agent` (`:1078`): own-model agents through `own_model::check`, not Orca's list.
    4. `--model`, `--use-model` take wide names through `parse_model_name`; nothing saved.
  - Tests: none (design names none here). Existing tests stay green.
  - Gate: Rust gate, `pernix-cli` (lib tests, `--test` targets touching `settings`, `agents`, `expert`), test env of All tasks.
  - Acceptance: listed commands work against fake daemon in existing harness; tests green.

- [ ] 6.2 CLI: OpenCode start with model, name check, quoting
  - Deps: 4, 5
  - Files: crates/pernix-cli/src/lib.rs, crates/pernix-cli/src/start.rs, crates/pernix-cli/src/role.rs, crates/pernix-cli/src/expert_ask.rs, crates/pernix-cli/src/opencode_check.rs, crates/pernix-cli/tests/role_start.rs, crates/pernix-cli/tests/item_start.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: OpenCode runs the chosen model on every start, never silently another (R6.1, R6.3, R6.4, R6.7, R6.8, R9). Read design D8, D9 (name check only, All tasks revision), D10, D11.
  - Start only after G-288: PR #288 (it_ffafdcd595) merged into main and main merged into the spec branch. Build on its `first_turn`, do not change it.
  - Steps:
    1. `opencode_check.rs`: `listed(model, dir, env) -> Result<(), String>` runs `spawn::run_in(Prog::OpenCode, ["models", "--standalone"], dir, env)` (CLI PATH, 30 s kill as today). Name listed when a `providerID/id` output line equals it. Refusals, nothing created: "OpenCode does not list model <m>. Check the name: opencode models"; exit != 0, timeout, not on PATH: "OpenCode model check failed: <why>". Declare the module in `lib.rs`.
    2. `start.rs` (D8): an OpenCode start with a model always takes `role_start`; Spike: `launch_of` takes `Option<Role>`, `None` + OpenCode builds `OPENCODE_CONFIG_CONTENT='{"agents":{"build":{"model":"<m>"}}}' opencode --standalone`. `listed` runs first, before worktree create; `dir` repo path for a new worktree, else the worktree. The `RoleError::Agent | Shell` fallback (`:390-395`) fails the start for an own-model agent with a model: "opencode with model <m> cannot start here: <why>". Token without dictionary name: refuse as task 5.
    3. `expert_ask.rs`: `listed` before `terminal_create` for OpenCode with a model.
    4. `role.rs`: replace `word` with `shell_word` from `pernix-model`; OpenCode JSON stays `serde_json::json!` then `shell_word`. OpenCode agent entry carries no `#effort` (no OpenCode effort in this item).
    5. `tests/item_start.rs`: only adjust existing tests that break because own-model agents no longer get `ModelMissing`.
  - Tests (only these): `opencode_check.rs` unit tests against a fake `opencode` script on a scratch PATH printing `providerID/id` lines: name listed, not listed, non-zero exit. `tests/role_start.rs`: OpenCode Spike with a model takes the terminal path with the model in `OPENCODE_CONFIG_CONTENT`; a not-listed name fails before `worktree create` (fake orca records no call). No test waits for the 30 s limit.
  - Gate: Rust gate, `pernix-cli` (lib tests, `--test role_start`, `--test item_start`, `--test expert_ask`), test env of All tasks.
  - Acceptance: tests green; no OpenCode start path drops the model.

- [ ] 7.1 Web: model list with saved names and New model line
  - Deps: 5
  - Files: web/src/ui/Select.tsx, web/src/assign/matrix.ts, web/src/assign/matrix.test.ts, web/src/assign/Pickers.tsx, web/src/assign/NewModel.tsx, web/src/assign/pickers.css, web/src/client/settings.ts, web/e2e/fake/server.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: every model place lists saved and Orca names and takes a typed name that is used and saved (R3.1-R3.5). Read design D15-D17, D19, pictures 4-10.
  - Start only after G-E2: it_e72ec900de merged into main and into the spec branch; the coordinator asks the foreman first. If a model place does not use E2 `MatrixPickers` after that merge, ask.
  - Steps:
    1. `matrix.ts` `lists()`: agent with `own` -> options grouped "Saved" / "Orca" (`SelectOption.group`), saved names as given, `agentOnly` false. OpenCode effort: "None offered".
    2. `Select.tsx`: `head?: ComponentChildren`, passed to `Menu head`.
    3. `NewModel.tsx`: `TextField` "New model", placeholder `own.placeholder`, button "Use", Enter = Use. Use -> `POST /api/settings/models` (client in `client/settings.ts`); ok -> `onChange(modelChange(..))`, menu closes, matrix re-read; refused -> refusal text under field, nothing saved.
    4. `Pickers.tsx`: `<NewModel>` as `head` for own agents; `helper` "Saved in Settings" after a typed pick until the next change. Next to a logo only the model label.
    5. `e2e/fake/server.ts`: `GET|POST|DELETE /api/settings/models`, `own` on fake matrix agents, refusal per D2 for a bad OpenCode name.
  - Tests (only this): `matrix.test.ts`: `lists()` groups and `agentOnly` false for an own agent.
  - Gate: Web gate, vitest `src/assign/matrix.test.ts`, e2e `assign.spec.ts choose-agent.spec.ts`.
  - Acceptance: tests green; size check passes without raising a line and without adding to the entry's static graph (else ask with numbers).

- [ ] 7.2 Web: Settings Models section and e2e spec
  - Deps: 7.1
  - Files: web/src/system/OwnModels.tsx, web/src/system/SettingsPage.tsx, web/src/system/settings.css, web/e2e/own-models.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: Settings lists, adds, removes saved names per agent found here (R2.1-R2.4). Read design D18, D19, pictures 1-3.
  - Start only after G-E2 (see 7.1); the coordinator asks the foreman first.
  - Steps:
    1. `OwnModels.tsx`, lazy like `Experts` (`SettingsPage.tsx:28-66`), placed after "Experts": `Group` "Models", help "Your own model names. Pernix offers them wherever you choose a model." One block per own-model agent in the matrix; none found -> no section. Names one a line with `IconButton` "Remove <name>", "None yet", `TextField` "New <Agent> model" + "Add". Uses `client/settings.ts` of 7.1.
    2. Phone: one column.
  - Tests (only this): `web/e2e/own-models.spec.ts`: type a name in "New model", Use, field holds it, Settings lists it; a refused name shows the text.
  - Gate: Web gate, e2e `own-models.spec.ts settings.spec.ts`.
  - Acceptance: spec green; Settings chunk lazy; size rule as 7.1.

- [ ] 8 Final gate
  - Deps: 2, 6.1, 6.2, 7.2
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: whole item green before the PR. No code change; a failure is reported with its test, never fixed here.
  - Steps (spec branch head, test env of All tasks for cargo test):
    1. `cargo fmt --all --check`.
    2. The five CI clippy lines of `.github/workflows/build.yml:49-53`.
    3. `cargo test --workspace --all-features --locked --no-fail-fast -j 4 -- --test-threads=4`.
    4. Web: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, `pnpm exec vitest run --maxWorkers=2`, `pnpm run build`, `pnpm run e2e --workers=2`.
  - Acceptance: every command exits 0, or `worker_done` lists each failure (known random failures named as such, after one rerun of that test).

## Open points

- Agents: 1 (token scope in serde) and 6.2 (start paths) are the hardest; all workers Haiku high per brief. Coordinator may move either to `claude-opus-5-5` medium after a failed verification.
- Design revision on OpenCode effort is not yet in design.md at c54854ebe; tasks follow msg_e02ddffe582a. Re-check after design approval.
- Global expert rule location (engine or api) not named by the design; tasks 3 and 5 ask if it falls outside their Files.

## Changelog

- 2026-12-27: first draft; OpenCode effort dropped per coordinator msg_e02ddffe582a.
