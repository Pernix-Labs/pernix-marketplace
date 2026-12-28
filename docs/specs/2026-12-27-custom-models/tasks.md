---
status: approved
createdAt: 2026-12-27T17:14:17Z
updatedAt: 2026-12-28T03:06:43Z
approvedAt: 2026-12-27T19:29:21Z
completedAt: 2026-12-28T03:06:43Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Add your own models for agents like OpenCode, Codex and Antigravity

**Spec ID:** 2026-12-27-custom-models
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) (approved, `58f1c083c`, bytes of `97c6c3a58`) **Item:** it_55cd94a589

## DAG shape

```
1 ──> 2 ─────────────────────────────────────> 8
1 ──> 3 ──> 5 ──> 6.1 ───────────────────────> 8
1 ──> 4 ──────┴─> 6.1
              5 ──> 6.2 (after PR #288) ─────> 8
              5 ──> 7.1 (after #289) ──> 7.2 ──> 8
```

- Live workers <= 2.
- 1 first, alone. Then pairs from {2, 3, 4}; 5 after 3; 6.1, 6.2, 7.1 after 5; 7.2 after 7.1; 8 last.
- Parallel pairs (disjoint files): 2+3, 2+4, 3+4, 2+5, 4+5, 6.1+6.2, 6.1+7.1, 6.2+7.1, 6.1+7.2, 6.2+7.2.
- Tasks 1-5 start once this list is approved.
- **Merge gate OpenCode (G-288):** 6.2 starts only after PR #288 (it_ffafdcd595, OpenCode first turn) is merged into main and the coordinator has merged `origin/main` into the spec branch. The foreman tells the coordinator.
- **Merge gate web (G-E2):** 7.1 and 7.2 start only after it_e72ec900de (PR #289, E2 `MatrixPickers`) is merged into main and into the spec branch. The foreman tells the coordinator; the coordinator asks the foreman before starting either.

## Human choices on the design

"I approve the designs with O1 for both." (recorded on at_177186920e): C1 O1 (new names work at once, older Pernix shows a `px-…` code; no switch), C2 O1 (no `ultra` for Codex).

## Rulings after design approval

design.md stays the approved bytes (`97c6c3a58`, committed approved as `58f1c083c`): never upload a new version, it resets the human's approval. Later revisions `c54854ebe` and `8a6ab717b` are not approved; tasks quote what K1-K5 need from them. Where design.md and K1-K5 differ, K1-K5 win. The PR body lists K1-K5 verbatim (task 8). Foreman's rulings, verbatim:

> K1. OpenCode: no effort offered (V2). Name check with `opencode models --standalone` only. Entries that already hold a model with an effort stay readable and are passed as today.
>
> K2. Antigravity efforts: low, medium, high, xhigh. NO max: the human said so, and agy refuses it: `invalid model selection (--model "gemini-helium" --effort "max"): gemini-helium has no "max" effort (available: low, medium, high, xhigh)`, before any call. Gemini Carbon has no xhigh: agy refuses in the same way, R6.5 shows it. The suffix list for the conflict check keeps all suffixes.
>
> K3. Codex efforts: low, medium, high, xhigh, max (codex debug models lists max for gpt-6-luna and nearly all others). No ultra.
>
> K4. Refusal and hint texts as in picture 1 ("Antigravity takes a-z, 0-9, . and -"), Codex in the same way.
>
> K5. Model ids for the tests and examples as agy gives them: gemini-helium, gemini-4-hydrogen.

## All tasks

- Read first: the design sections named in the task, "Rulings after design approval", this section, the STANDARDS block of the dispatch. Code contradicts task or design: `orca orchestration ask`, never guess.
- Write only files on the Files line. Compiler or a failing test names another file: ask first.
- Tests: only those the task names (ruling "do not add more tests than necessary"). No test depends on wall-clock time, sleeps or fixed timeouts. The 30 s OpenCode limit is never waited for: fakes exit.
- Antigravity ids in tests and examples: `gemini-helium`, `gemini-4-hydrogen` (K5).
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
- Agents: workers `claude:claude-haiku-5-5:high`. Verifiers `claude:claude-opus-5-5:medium`. A Haiku task failing verification twice: coordinator moves it to `claude-opus-5-5` medium.

## Tasks

- [x] 1 Model names: own-model table, token store form, shell quoting, wire types
  - Files: crates/pernix-model/Cargo.toml, crates/pernix-model/src/lib.rs, crates/pernix-model/src/text.rs, crates/pernix-model/src/models.rs, crates/pernix-model/src/own_model.rs, crates/pernix-model/src/shell.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/src/error.rs, crates/pernix-model/tests/ts.rs, web/src/api/ModelEntryView.ts, web/src/api/AgentEntryView.ts, web/src/api/RuleError.ts, web/src/api/PreFailure.ts, web/src/api/OwnModelView.ts, web/src/api/OwnModelsView.ts, web/src/api/OwnModelRefusal.ts, web/src/api/OwnModelChange.ts, Cargo.lock
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: base every other task builds on (R1.1-R1.4, R7.1, R7.2, R7.4, R7.5, R8 store form, R9 helper). Read design D1-D4, D11, D15, "Data and wire changes", "Error handling".
  - Steps:
    1. `own_model.rs` (D1): `OwnModel` with fields `agent, label, placeholder, hint, pattern, max, check, efforts, suffixes` (`placeholder` added per K4), `OWN_MODELS` (3 rows), `of`, `check`. Rows:
       - `opencode`: label OpenCode, placeholder `provider/model`, hint `provider/model`, pattern `<provider>/<model>` (provider `[a-z0-9][a-z0-9-]*`, model `[A-Za-z0-9._:@/-]+`), max 128, efforts empty (K1), suffixes none.
       - `codex`: label Codex, placeholder `model`, hint `A-Z, a-z, 0-9, . _ : / and -` (K4), pattern `[A-Za-z0-9][A-Za-z0-9._:/-]*`, max 128, efforts `low medium high xhigh max` (K3, no `ultra`), suffixes none.
       - `antigravity`: label Antigravity, placeholder `model`, hint `a-z, 0-9, . and -` (K4), pattern `[a-z0-9][a-z0-9.-]*`, max 64, efforts `low medium high xhigh` (K2, no `max`), suffixes `-low -medium -high -xhigh -max` (K2: all suffixes kept).
       - Names of token shape `px-[a-z2-7]{29}` refused for every agent.
    2. `check(agent, model, effort)` is the check for a value being set or changed. An OpenCode effort is refused there ("opencode takes no effort", K1). Callers decide when to call it: task 4 skips it for stored entries at start (K1).
    3. `OwnModelRefusal` (`Pattern`, `Effort`, `Suffix`; `Copy`, no heap) in `error.rs`, carried as `RuleError::OwnModel` and as a `PreFailure` variant so `Matrix::check` (task 4) can return it. Texts (D2, K4): web `Pattern` "<Label> takes <hint>": "OpenCode takes provider/model", "Codex takes A-Z, a-z, 0-9, . _ : / and -", "Antigravity takes a-z, 0-9, . and -"; CLI "<agent> takes `<pattern>`". `Effort`: "codex takes effort low, medium, high, xhigh or max", "antigravity takes effort low, medium, high or xhigh" (K2), "opencode takes no effort" (K1). `Suffix`: "gemini-helium-high names an effort already: choose no effort, or gemini-helium" (K5 ids). Agents without a row: today's old-shape refusal.
    4. `models.rs` (D4): process-wide intern table, `intern`, `name_of`, `stored(f)` thread-local scope, `tokens_in(&[u8])`. Token `px-` + 29 lower base32 chars of SHA-256(name). Add `sha2` (workspace dep) to `pernix-model`.
    5. `text.rs` (D3): `ModelName` becomes a Copy newtype over `InlineStr<32>`. `parse_model_name`: old shape as today, else up to 128 printable ASCII without space, interned. `as_str`, `Display`, `Serialize` give the name; inside `models::stored` the token. `Deserialize` through `parse_model_name`. Narrow names stored unchanged. Stored OpenCode entries with a model and an effort keep their shape and stay readable (K1). Keep the public surface callers use today; if another crate stops compiling, ask.
    6. `shell.rs` (D11): `shell_word(s, windows) -> Result<String, ShellRefused>`, the logic of `word` in `crates/pernix-cli/src/role.rs:568` (do not edit `role.rs`: task 6.2 switches it).
    7. `wire.rs` (D15, K4): `ModelEntryView.saved: bool`, `AgentEntryView.own: Option<OwnModelView>`, `OwnModelView {placeholder, hint, pattern, efforts}` (`efforts` = D1 set, empty for OpenCode), `OwnModelsView {agents: [{agent, names}]}`, request body `OwnModelChange {agent, name, quote?}`. Register in `tests/ts.rs`, regenerate TS.
  - Tests (only these): `own_model.rs` one table test: good and bad name per agent, token-shape refusal, effort sets (OpenCode none, Codex with `max`, Antigravity without `max`: `gemini-helium` + `max` refused, `gemini-4-hydrogen` + `xhigh` passes), suffix conflict `gemini-helium-high` + `low` refused (K1-K3, K5). `models.rs`: wide name -> token -> name; narrow name stays itself; `stored` switches `Serialize` and `as_str`. `shell.rs`: `shell_word` of a name with `'`, space, `$( )`, backtick round-trips through `/bin/sh -c 'printf %s <word>'` unchanged.
  - Gate: Rust gate, `pernix-model` (lib tests, `--test ts`); `cargo check --workspace --all-targets --all-features -j 4`. Web: `pnpm run typecheck`.
  - Acceptance: tests green, workspace compiles, at most 8 new generated files, `web/src/api` matches `write_ts`.

- [x] 2 Store: write wide names as tokens, repo dictionary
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

- [x] 3 Engine: saved names in settings, matrix view merge, AI-help check, prompt quoting
  - Deps: 1
  - Files: crates/pernix-engine/src/settings.rs, crates/pernix-engine/src/catalog.rs, crates/pernix-engine/src/prompt.rs, crates/pernix-engine/src/core.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: saved-name list and its global dictionary (R2.2-R2.4, R4.1 storage, R8), saved names in every model list (R3.1, R4.2 data), AI help takes own names (R4.3, R5.1, R6.2), safe `PERNIX_MODEL` line (R9). Read design D5 (settings part), D7, D11, D12, D14, D15.
  - Steps:
    1. `settings.rs`: keys `ownModels` (agent -> names as typed, order of adding) and `modelNames` (every wide name a global entry used; never shrinks; interned at load). `save` runs inside `models::stored`. Functions add (refuses per `own_model::check`, no second copy) and remove (from `ownModels` only), used by task 5.
    2. `catalog.rs`: merge `ownModels` into the matrix view at read time, saved first, each id once, `saved: true`, efforts = D1 set (OpenCode none, K1; Codex K3; Antigravity K2); set `AgentEntryView.own` for own-model agents. Never write into `agents.json`.
    3. `core.rs` `check_ai_help_entry` (`:3226`, the AI-help rule D14 names): own-model agent -> `own_model::check` on a set or changed entry, refusal `RuleError::OwnModel`; never refused for missing from Orca's list. Other agents unchanged.
    4. `prompt.rs` (`:69`, `:85`, `:97`): `PERNIX_MODEL=` value through `shell_word`.
  - Tests: none (design names none here).
  - Gate: Rust gate, `pernix-engine` (lib tests, whole crate tests to catch fallout).
  - Acceptance: engine tests green; an older-format `settings.json` loads unchanged.

- [x] 4 Rules: own-model check replaces ModelMissing for own-model agents
  - Deps: 1
  - Files: crates/pernix-rules/src/matrix.rs, crates/pernix-rules/src/project.rs, crates/pernix-rules/src/tasks.rs, crates/pernix-rules/tests/matrix.rs, crates/pernix-rules/tests/role_agent.rs, crates/pernix-rules/tests/preconditions.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: a matching name is never refused for missing from Orca's list (R5.1, R1.2, R1.4, R7.2, R7.5). Read design D14, D2.
  - Steps:
    1. `Matrix::check` (`matrix.rs:114`): own-model agent -> `own_model::check` and return its `PreFailure` (task 1), never `ModelMissing`. With `at_start` true, skip the effort part for OpenCode: a stored entry with an OpenCode effort starts and is passed as today (K1). Other agents: today's path plus the old-shape refusal.
    2. `project.rs` expert check (the function with `effort_without_model`, `:624`; project and global experts both use it, global via `checked_event` in `crates/pernix-engine/src/core.rs:3272`): own-model agent with a model or effort in the command -> `own_model::check`. An edit that leaves agent, model and effort as stored is not refused (K1).
    3. `tasks.rs` DAG `Agent:` check (`:582`): own-model agent -> `own_model::check`, not Orca's list (R5.1).
    4. Existing tests in `tests/role_agent.rs` or `tests/preconditions.rs` that expect `ModelMissing` for `codex`/`opencode`/`antigravity`: switch them to an agent without a row, keeping what they test. Touch those files only for that.
  - Tests (only these, in `tests/matrix.rs`): Codex name outside Orca's list passes; Claude wide name refused.
  - Gate: Rust gate, `pernix-rules` (all its tests).
  - Acceptance: all `pernix-rules` tests green.

- [x] 5 API: saved-name routes, worker start args
  - Deps: 3
  - Files: crates/pernix-api/src/lib.rs, crates/pernix-api/src/own_models.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/start.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: web and CLI save, list, remove names (R2.2-R2.4, R4.1); Codex and Antigravity get model and effort through `worker_start` (R6.1, R6.5, R7.3). Read design D10, D20, "Data and wire changes", "Error handling".
  - Steps:
    1. `own_models.rs` + `routes.rs`: `GET /api/settings/models` -> `OwnModelsView`; `POST` / `DELETE` body `OwnModelChange` -> `OwnModelsView`, through task 3's settings functions. Rights as `settings role-agent`: human, or foreman with `quote`; else `HumanWordRequired`. Refusal: D2 text (K4).
    2. `start.rs` `worker_args` (`:241`): own-model agent passes its model always, effort when in D1's set (Codex K3, Antigravity K2), also when Orca lists none. A token with no dictionary name: start refused "model name not known on this computer yet: <token>". Antigravity start failure line adds "(agent antigravity, model <m>)" when a model was passed (D10, R6.5: also shows agy's own refusal, e.g. Gemini Carbon with `xhigh`, K2).
  - Tests: none (design names none here).
  - Gate: Rust gate, `pernix-api` (lib tests, whole crate tests).
  - Acceptance: `pernix-api` tests green; `PROTOCOL` still 13.

- [x] 6.1 CLI: settings models command, agents listing, expert check
  - Deps: 4, 5
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/src/expert.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: every web action from the CLI (R4.1, R4.4), `pernix agents` shows saved names (R4.2), typed names accepted but never saved (R4.3, R5.1). Read design D14 (expert part), D20, D21, D22.
  - Steps:
    1. `pernix settings models` (list, every agent), `... models add <agent> <name> [--quote]`, `... models rm <agent> <name> [--quote]` -> task 5's routes. Refusals print the CLI text of D2 (K4), exit 10.
    2. `pernix agents`: saved names after Orca's, marked `(saved)`; `--json` `saved: true`. OpenCode rows list no effort (K1).
    3. `expert.rs` `check_agent` (`:1078`): own-model agents through `own_model::check`, not Orca's list.
    4. `--model`, `--use-model` take wide names through `parse_model_name`; nothing saved.
  - Tests: none (design names none here). Existing tests stay green.
  - Gate: Rust gate, `pernix-cli` (lib tests, `--test` targets touching `settings`, `agents`, `expert`), test env of All tasks.
  - Acceptance: listed commands work against the fake daemon of the existing harness; tests green.

- [x] 6.2 CLI: OpenCode start with model, name check, quoting
  - Deps: 4, 5
  - Files: crates/pernix-cli/src/lib.rs, crates/pernix-cli/src/start.rs, crates/pernix-cli/src/role.rs, crates/pernix-cli/src/expert_ask.rs, crates/pernix-cli/src/opencode_check.rs, crates/pernix-cli/tests/role_start.rs, crates/pernix-cli/tests/item_start.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: OpenCode runs the chosen model on every start, never silently another (R6.1, R6.3, R6.4, R6.7, R6.8, R9). Read design D8, D9, D10, D11.
  - Start only after G-288: PR #288 (it_ffafdcd595) merged into main and main merged into the spec branch; the foreman tells the coordinator. Build on its `first_turn`, do not change it.
  - Steps:
    1. `opencode_check.rs` (D9, K1 name only): `listed(model, dir, env) -> Result<(), String>` runs `spawn::run_in(Prog::OpenCode, ["models", "--standalone"], dir, env)` (CLI PATH, 30 s kill as today). Listed when an output line equals the name exactly; any `#<effort>` of a held entry is not part of the match. Refusals, nothing created: "OpenCode does not list model <m>. Check the name: opencode models"; exit != 0, timeout, not on PATH, empty output: "OpenCode model check failed: <why>". No `opencode api` call, no variant check (K1). Declare the module in `lib.rs`.
    2. `start.rs` (D8): an OpenCode start with a model always takes `role_start`; Spike: `launch_of` takes `Option<Role>`, `None` + OpenCode builds `OPENCODE_CONFIG_CONTENT='{"agents":{"build":{"model":"<m>"}}}' opencode --standalone`. `listed` runs first, before worktree create; `dir` repo path for a new worktree, else the worktree. The `RoleError::Agent | Shell` fallback (`:390-395`) fails the start for an own-model agent with a model: "opencode with model <m> cannot start here: <why>". Token without dictionary name: refuse as task 5.
    3. `expert_ask.rs`: `listed` before `terminal_create` for OpenCode with a model.
    4. `role.rs`: replace `word` with `shell_word` from `pernix-model`; OpenCode JSON stays `serde_json::json!` then `shell_word`. A held entry with model and effort still passes `"<model>#<effort>"` as today (`role.rs:284-299`, K1); new entries carry no effort.
    5. `tests/item_start.rs`: only adjust existing tests that break because own-model agents no longer get `ModelMissing`.
  - Tests (only these): `opencode_check.rs` unit tests against a fake `opencode` script on a scratch PATH printing `provider/model` lines: name listed, not listed, non-zero exit. `tests/role_start.rs`: OpenCode Spike with a model takes the terminal path with the model in `OPENCODE_CONFIG_CONTENT`; a not-listed name fails before `worktree create` (fake orca records no call). No test waits for the 30 s limit.
  - Gate: Rust gate, `pernix-cli` (lib tests, `--test role_start`, `--test item_start`, `--test expert_ask`), test env of All tasks.
  - Acceptance: tests green; no OpenCode start path drops the model.

- [x] 7.1 Web: model list with saved names and New model line
  - Deps: 5
  - Files: web/src/ui/Select.tsx, web/src/assign/matrix.ts, web/src/assign/matrix.test.ts, web/src/assign/Pickers.tsx, web/src/assign/NewModel.tsx, web/src/assign/pickers.css, web/src/client/settings.ts, web/e2e/fake/server.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: every model place lists saved and Orca names and takes a typed name that is used and saved (R3.1-R3.5). Read design D15-D17, D19, pictures 4-10.
  - Start only after G-E2: it_e72ec900de (PR #289) merged into main and into the spec branch; the foreman tells the coordinator, who asks the foreman first. If a model place does not use E2 `MatrixPickers` after that merge, ask.
  - Steps:
    1. `matrix.ts` `lists()` (D16): agent with `own` -> options grouped "Saved" / "Orca" (`SelectOption.group`), saved names as given, `agentOnly` false. Efforts of own names from `own.efforts` (Codex K3, Antigravity K2).
    2. OpenCode effort (K1, D16): Effort is the locked "None offered" field with no helper line (not the `noEfforts` "Orca lists …" text). A held effort shows read-only in that locked field, as E2 shows held values; no level is offered.
    3. `Select.tsx`: `head?: ComponentChildren`, passed to `Menu head`.
    4. `NewModel.tsx` (D17): `TextField` "New model", placeholder `own.placeholder`, button "Use", Enter = Use. Use -> `POST /api/settings/models` (client in `client/settings.ts`); ok -> `onChange(modelChange(..))`, menu closes, matrix re-read; refused -> "<Label> takes <hint>" under the field (K4), nothing saved.
    5. `Pickers.tsx`: `<NewModel>` as `head` for own agents; `helper` "Saved in Settings" after a typed pick until the next change. Next to a logo only the model label.
    6. `e2e/fake/server.ts`: `GET|POST|DELETE /api/settings/models`, `own` on fake matrix agents (Antigravity ids `gemini-helium`, `gemini-4-hydrogen`, K5), refusal texts of K4.
  - Tests (only this): `matrix.test.ts`: `lists()` groups and `agentOnly` false for an own agent.
  - Gate: Web gate, vitest `src/assign/matrix.test.ts`, e2e `assign.spec.ts choose-agent.spec.ts`.
  - Acceptance: tests green; size check passes without raising a line and without adding to the entry's static graph (else ask with numbers).

- [x] 7.2 Web: Settings Models section and e2e spec
  - Deps: 7.1
  - Files: web/src/system/OwnModels.tsx, web/src/system/SettingsPage.tsx, web/src/system/settings.css, web/e2e/own-models.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: Settings lists, adds, removes saved names per agent found here (R2.1-R2.4). Read design D18, D19, pictures 1-3.
  - Start only after G-E2 (see 7.1); the foreman tells the coordinator, who asks the foreman first.
  - Steps:
    1. `OwnModels.tsx`, lazy like `Experts` (`SettingsPage.tsx:28-66`), placed after "Experts": `Group` "Models", help "Your own model names. Pernix offers them wherever you choose a model." One block per own-model agent in the matrix; none found -> no section. Names one a line with `IconButton` "Remove <name>", "None yet", `TextField` "New <Label> model" (placeholder `own.placeholder`) + "Add". Refusal under the field: "<Label> takes <hint>", e.g. "Antigravity takes a-z, 0-9, . and -" (K4, picture 1). Uses `client/settings.ts` of 7.1.
    2. Phone: one column.
  - Tests (only this): `web/e2e/own-models.spec.ts`: type a name in "New model", Use, field holds it, Settings lists it; a refused name shows the K4 text.
  - Gate: Web gate, e2e `own-models.spec.ts settings.spec.ts`.
  - Acceptance: spec green; Settings chunk lazy; size rule as 7.1.

- [x] 8 Final gate and PR body
  - Deps: 2, 6.1, 6.2, 7.2
  - Files: docs/specs/2026-12-27-custom-models/pr-body.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: whole item green before the PR, and the PR body text. No code change; a failure is reported with its test, never fixed here.
  - Steps (spec branch head, test env of All tasks for cargo test):
    1. `cargo fmt --all --check`.
    2. The five CI clippy lines of `.github/workflows/build.yml:49-53`.
    3. `cargo test --workspace --all-features --locked --no-fail-fast -j 4 -- --test-threads=4`.
    4. Web: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, `pnpm exec vitest run --maxWorkers=2`, `pnpm run build`, `pnpm run e2e --workers=2`.
    5. Write `pr-body.md`: summary per requirement, the human's choices (C1 O1, C2 O1), then a section "Rulings after design approval" with K1-K5 verbatim from this file, and the note that design.md stays the approved bytes.
  - Acceptance: every command exits 0, or `worker_done` lists each failure (known random failures named as such, after one rerun of that test); `pr-body.md` holds K1-K5 verbatim.

## Open points

None. Resolved: AI-help rule is `check_ai_help_entry` in `crates/pernix-engine/src/core.rs` (task 3); project and global expert rule is the expert check in `crates/pernix-rules/src/project.rs` (task 4); DAG `Agent:` model check `crates/pernix-rules/src/tasks.rs` (task 4); `Matrix::check` carrier is a `PreFailure` variant in `crates/pernix-model/src/error.rs` (task 1).

## Changelog

- 2026-12-27: first draft; OpenCode effort dropped per coordinator msg_e02ddffe582a.
- 2026-12-27: final form after design approval (C1 O1, C2 O1): rulings K1-K5 quoted and written into tasks 1-8; AI-help check moved to task 3 (`core.rs`), DAG check added to task 4, `PreFailure` carrier to task 1, PR body to task 8; gates G-288 and G-E2 (#289) kept.
