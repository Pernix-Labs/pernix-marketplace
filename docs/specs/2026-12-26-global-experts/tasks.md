---
status: approved
createdAt: 2026-12-26T05:52:47Z
updatedAt: 2026-12-26T08:19:37Z
approvedAt: 2026-12-26T05:54:08Z
completedAt: 2026-12-26T08:19:37Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Experts for all projects on this computer

**Spec ID:** 2026-12-26-global-experts
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) **Item:** it_987ccdc321
**Base texts:** [experts design](../2026-12-24-experts/design.md) Appendix B, "After" column

## DAG shape

```
1 ──┐
2 ──┴─> 3 ──> 4 ──> 5 ──> 8
        └───> 6 ──> 7
```

- Live workers <= 2. Pairs: 1 + 2, then 3 alone, 4 + 6, 5 + 7, then 8.
- One PR, opened by coordinator. Merges before it_6ecb454421, which builds on `ExpertLookup` (1, 3).
- it_b2982a8122 changes `follow` and `print_end` in `expert_ask.rs`. Only task 5 touches that file, never those two functions.

## All tasks

- Read first: requirements and design sections named in task, this section, STANDARDS block of dispatch. Code contradicts task or design: `orca orchestration ask`, never guess. Find code by symbol, line numbers move.
- Write only files on Files line. Compiler or failing test names another file: ask first. Out of scope: item Experts panel, assignment, start prompt (it_6ecb454421), prompt box (it_0554371ed7).
- Texts exactly design "New texts", else Appendix B. Design text wins over pictures.
- Tests: only those task names, one per defect. An existing test that asserts old behaviour is changed, not doubled. No sleeps, wall-clock or fixed waits.
- Never run real `orca`, `claude`, `agy`, `opencode`. Fakes, scratch HOME, scratch data dir only. Never touch installed pernixd or its data dir.
- Load: heavy commands `caffeinate -i -s timeout 1800 nice -n 15 <command>`, one at a time, `CARGO_BUILD_JOBS=4`, `--test-threads=4`. Vitest `--maxWorkers=2`, Playwright `--workers=2`, headless. No full suite here: CI runs it.
- `CARGO_TARGET_DIR` in own `mktemp -d` scratch dir. Delete scratch by literal path, own command, before `worker_done`.
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag, CI rerun. No new dependency.
- **Rust gate**, each its own command: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; same with `--all-features`; `cargo test -p <crate> --all-features --locked <targets on Gate line> -- --test-threads=4`.
- **Web gate** in `web/`, pnpm only, store and cache in scratch: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest on named files, `pnpm run build`, `pnpm run e2e --workers=2 <named specs>`.
- Size: growth inside SLACK needs no edit in `web/scripts/size-limits.mjs`. No new import in entry's static graph, no raised size, without asking with numbers.
- Agents: clearly defined tasks `claude-haiku-5-5` high. Tasks 2, 5 and 7 `claude-opus-5-5` medium, reason in task. Haiku failing verification twice: `claude-opus-5-5` medium.

## Tasks

- [x] 1 Lookup: wire types and the one rule
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/ts.rs, crates/pernix-rules/src/expert.rs, crates/pernix-rules/src/lib.rs, crates/pernix-rules/tests/expert.rs, web/src/api/ExpertLookup.ts, web/src/api/ExpertElsewhere.ts, web/src/api/index.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one pure rule says who a name means, for this item and it_6ecb454421 (R3.1-R3.5, R4.4-R4.7).
  - Read: design Overview, "Lookup result", D5, D6.
  - Steps:
    1. `ExpertLookup`, `ExpertElsewhere` exactly as in design, flat JSON with `scope`. TS through `write_ts`.
    2. New `expert.rs`: `find` and `all` with design's signatures, `ExpertMiss` reused from `project.rs`. Pure, no clock.
    3. Public predicate for D6: a global `started` line is from elsewhere only when `rev` is not in global history here **and** `machine` is not `here`. Task 3 reuses it.
  - Tests: `tests/expert.rs`, one table: project wins; global after project removal; two project experts give `Ambiguous`, never global; elsewhere; name here beats elsewhere; own line after machine rename is not elsewhere.
  - Acceptance: additive only, nothing calls the rule yet.
  - Gate: Rust gate, `pernix-model` (`--test ts`), `pernix-rules` (`--test expert`). Web: typecheck, lint.

- [x] 2 Global experts in settings.json: storage and writes
  - Files: crates/pernix-store/src/project.rs, crates/pernix-store/src/lib.rs, crates/pernix-store/tests/project.rs, crates/pernix-engine/src/settings.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/settings.rs, crates/pernix-engine/tests/project.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: store, change and keep global experts (R1.1-R1.8). Opus: a wrong save loses the human's data, and the project write path is refactored under it.
  - Read: design D1-D4, D10, "Code reuse", "Error handling".
  - Steps:
    1. Store: public pair, one expert event to JSON object and back, on `write_event` and `read_event`. Any op but `Expert` is refused.
    2. `Settings.experts: Vec<ProjectEvent>`, project key constant `global`, parsed from raw array `experts` in `Settings.file`. `save` never writes it from parsed events (D2). A write appends to the raw array. Bad entry: log line, stays in file. No array: log line, no global experts, writes refused, value stays.
    3. Check-to-event part of `project_command` (authorize, repeat of same key, `rules::check`, agent matrix check, event) becomes one helper for project and global. Project behaviour unchanged.
    4. Core method for a global command: only add, edit, rm expert, else `BadRequest`. Folds global events alone, `save_settings`, then `log.resync()`. Result as for project commands, summary "Saved.". No project history, no event text.
  - Tests: store: event round trip. `settings.rs`: bad entry survives a later write; no array refuses the write and stays. `tests/project.rs`: global add, edit, remove, still there after core reopen, name taken only among global experts.
  - Gate: Rust gate, `pernix-store` (`--test project`), `pernix-engine` (`--test settings --test project`).

- [x] 3 Routes: read and change experts, computer name on chats
  - Deps: 1, 2
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/src/consult.rs, crates/pernix-engine/tests/consult.rs, crates/pernix-api/src/project.rs, crates/pernix-api/src/routes.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-daemon/tests/project.rs, web/src/api/ConsultSessionView.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: pernixd serves the lookup and says where a chat's expert lives (R3.4, R4.1-R4.3, R4.6-R4.8, R6.1).
  - Read: design "Lookup result", D6, D10, D12, "Components and interfaces" pernixd.
  - Steps:
    1. Engine builds `ExpertLookup[]` from `pernix_rules::expert::all` and `expert_view`: by item (its project, its consultation lines), by project (no lines), global only.
    2. `GET /api/experts` with exactly one of `item`, `project`, `scope=global`, else 400. Instructions only through `reveal_instructions`.
    3. `POST /api/experts/commands` with `Idempotency-Key`, calls task 2's core method. Other command kind 400, item agent 403 with approved text.
    4. Both routes `On::Both`, with a parity exemption until task 4 adds the forms.
    5. `ConsultSessionView.from`, optional, set only for a global expert from elsewhere (task 1's predicate). `machine` stays.
  - Tests: engine `tests/consult.rs`: two data dirs, one item record with a global `started` line: elsewhere with computer name and `from` on the second, chat readable in full. Daemon `tests/project.rs`: item agent reads no instructions and its write gets 403; other command kind 400.
  - Gate: Rust gate, `pernix-model` (`--test ts --test wire_roundtrip`), `pernix-engine` (`--test consult`), `pernix-api` (`--lib`), `pernix-cli` (`--test parity`), `pernix-daemon` (`--test project --test routes`). Web: typecheck, lint.

- [x] 4 CLI: --global, copy, list, show, log
  - Deps: 3
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/parity.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: CLI does all that Settings does, and more for agents (R3.5, R3.6, R4.3, R4.6, R5.1-R5.6, R6.2-R6.4).
  - Read: design D8, D9, "Components and interfaces" CLI, "New texts".
  - Steps:
    1. `--global` on `add`, `edit`, `rm`, `list`, `show`: needs no repo or project. With `--project`: usage error, exit 2.
    2. `list`, `show`, `edit`, `rm` read `GET /api/experts`. New name lookup over `ExpertLookup[]`. `named` stays for `expert_ask.rs` until task 5 replaces it.
    3. `list`: marks for global and elsewhere. `show`: optional `--item`, "For:" line, clash line first when the name is also global, elsewhere form without instructions. `--json`: today's fields plus `scope`.
    4. `edit`, `rm` without `--global` on a name that is only global: refused, text names `--global`.
    5. `copy <name> [--project [<key>]] [--item <id>]` sends `add-expert` to the project. Hidden instructions: approved "Only the human or the foreman…" text, nothing sent. Elsewhere: text names the computer.
    6. `log`: "(from mac-7f3a)" after the name when `from` is set. Forms for both routes, parity exemption goes.
  - Tests: `tests/expert.rs`: `--global` on each verb; `--global` with `--project` refused; copy; copy refused for a taken name; `list` and `show --item` with an expert elsewhere; `log` with `from`.
  - Gate: Rust gate, `pernix-cli` (`--lib --test expert --test parity`).

- [x] 5 Ask a global expert, and go on with the same one
  - Deps: 4
  - Files: crates/pernix-model/src/consult.rs, crates/pernix-model/src/error.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-rules/src/consult.rs, crates/pernix-rules/tests/consult.rs, crates/pernix-engine/src/consult.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/tests/consult.rs, crates/pernix-api/src/consult.rs, crates/pernix-api/src/errors.rs, crates/pernix-api/src/lib.rs, crates/pernix-cli/src/conn.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/expert_ask.rs, crates/pernix-cli/tests/expert_ask.rs, web/src/api/ConsultRefusal.ts
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: agents of every project here can ask it, and a chat never changes its expert (R1.8, R3.1-R3.3, R3.7, R4.1, R4.4, R4.5). Opus: identity over rename, removal and live terminals needs reasoning. One task, because `ExpertStartView` changes in pernixd and CLI at once.
  - Read: design D5-D7, "Data and wire changes", "Code reuse", "Error handling".
  - Steps:
    1. `ExpertStartView.expert` becomes `ExpertRef`. `ConsultPost::Started` gains optional `rev`, required for `global`, else 400. `ConsultRefusal::OtherExpert` with its text. `PROTOCOL` 13 in `lib.rs` (and its test) and `conn.rs`.
    2. `consult::check` gets the global fold: `Global` is live when `rev` leads to a live global expert. Turn > 1 with another expert than the chat's: `OtherExpert`, project experts too.
    3. `expert_start` uses `pernix_rules::expert::find`, takes optional `session`, refuses elsewhere and other expert before any terminal opens. `consult_line` fills the `Global` arm with `rev`, name, agent.
    4. `expert_ask.rs`, function `ask` only: lookup through `GET /api/experts?item=`, `session` in start body, `expert` and `rev` from start view into `Started`. `follow` and `print_end` untouched. Old `named` goes when unused.
  - Tests: rules: global live, global removed, turn 2 with another expert. Engine: ask of an expert elsewhere refused, no line written. CLI with fake Orca: ask of a global expert records `global` and `rev`; follow-up whose name now means another expert is refused, no terminal opened.
  - Acceptance: `worker_done` gives changed line count of `expert_ask.rs`.
  - Gate: Rust gate, `pernix-model` (`--test ts --test wire_roundtrip`), `pernix-rules` (`--test consult`), `pernix-engine` (`--test consult`), `pernix-api` (`--lib`), `pernix-cli` (`--lib --test expert_ask --test expert`). Web: typecheck, lint.

- [x] 6 Web: Settings for all projects, and Copy to project
  - Deps: 3
  - Files: web/src/system/Experts.tsx, web/src/system/Experts.test.tsx, web/src/system/ExpertForm.tsx, web/src/system/experts.css, web/src/system/settings.css, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/experts.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: make, change, remove and copy global experts in Settings (R2.1-R2.6, R5.1, R5.2, R5.4, R5.5, R5.8).
  - Read: design D9, D11, D13, "Components and interfaces" Web, "New texts", "Error handling". Pictures `P1-*`, `P2-*`, `P3-*` beside design.
  - Steps:
    1. "Applies to": projects by name, then "All projects on this computer". First project stays first choice. No project: global chosen and usable. Value of the option can't equal a project key.
    2. Global list from `GET /api/experts?scope=global`, read again on `onResync`, same rows, empty text, mark, load error with Retry, Edit, Remove. Writes go to `POST /api/experts/commands`.
    3. "Copy to project" before Edit on global rows, absent without a project. Window with `Overlay`: title, Project field, line, buttons. Sends `add-expert` to that project. Refusal shows in the window, nothing changes.
    4. `ExpertForm` target is a project or global: only line under title and send route differ. Prompt box untouched.
    5. `.px-set__side .px-field` 260 px, phone full width, for both "Applies to" fields.
    6. Fake server: both routes, resync after a global write.
  - Tests: Playwright `experts.spec.ts`: global chosen, New, then row shown; no project; copy, and copy refused for a taken name; list updates after resync; axe on list and Copy window, desktop and phone.
  - Gate: Web gate (vitest `src/system/Experts.test.tsx`; Playwright `experts.spec.ts settings.spec.ts`).

- [x] 7 Web: chat label, then compare every design picture
  - Deps: 6
  - Files: web/src/item/ExpertChats.tsx, web/src/item/ExpertChats.test.tsx, web/src/item/expert-chats.css, web/src/system/Experts.tsx, web/src/system/ExpertForm.tsx, web/src/system/experts.css, web/src/system/settings.css, web/e2e/fake/fixtures.ts, web/e2e/expert-chats.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: chat says on which computer the expert exists (R4.2, R4.3, R4.8). Opus: picture comparison needs judgement.
  - Read: design D11, D12, D13, "Screens that change", "New texts".
  - Steps:
    1. `ExpertFrom`: "Expert from <computer>" in place of "Expert" when `from` is set. On phone the longer line goes under the name. Rows, title and chats of project experts stay.
    2. Compare all 15 pictures of design (`P1` to `P4`, light, dark, phone) with own screenshots, side by side. Fix every difference except texts of "New texts" and 260 px width, where design text wins.
  - Tests: `ExpertChats.test.tsx`: label only with `from`. No new Playwright case.
  - Acceptance: `worker_done` lists each picture with result, before review starts.
  - Gate: Web gate (vitest `src/item/ExpertChats.test.tsx`; Playwright `expert-chats.spec.ts experts.spec.ts`).

- [x] 8 Docs and manual
  - Deps: 5
  - Files: docs/architecture/experts.md, src/pernix/skills/pernix/experts.md, pernix/skills/pernix/experts.md, pernix/agy/skills/pernix/experts.md, pernix/opencode/skills/pernix/experts.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: agents and developers find global experts and copy (R3.4, R5.3, R6.2).
  - Steps:
    1. `docs/architecture/experts.md`: "Project experts only" in Limits replaced. Add storage in `settings.json`, lookup order, elsewhere rule (D6), both routes, `rev` on global lines, protocol 13.
    2. Manual `experts.md` in `src/`: one line for `--global` and `expert copy` (human or foreman), one that a project expert wins and "only on <computer>" can't be asked here. Three copies through `node scripts/build.mjs`, never by hand.
    3. Role files stay unchanged. A size cap in a test fails: ask.
  - Tests: none new.
  - Gate: `node --test tests/unit/pernix-skill.test.mjs tests/unit/pernix-manuals.test.mjs`; `node scripts/build.mjs --check`.

## Changelog

- 2026-12-26: first draft.
