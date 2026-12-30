---
status: approved
createdAt: 2026-12-29T16:37:00Z
updatedAt: 2026-12-30T15:04:50Z
approvedAt: 2026-12-29T16:39:38Z
completedAt: 2026-12-30T15:04:50Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: One expert in several projects

**Spec ID:** 2026-12-29-expert-projects
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) **Test cases:** [test-cases.md](./test-cases.md) **Item:** it_4d170cf0e7

## DAG shape

```
1 ─┬─> 2
   └─> 4 ─┬─> 5 ──> 7 ──> 8 ─┬─> 9 ──> 10 ─┬─> 12 ──> 13 ─┬─> 14 ──> 15 ──> 16 ─┬─> 18 ──> 19 ──> 20
3 ────┘   └─> 6 ─────────────┴─> 11 ───────┘              └─> 17 ──────────────┘    (19, 20 wait for th_938354be7d)
```

- Live workers <= 2. Pairs with disjoint files: 1 + 3, 2 + 4, 5 + 6, 9 + 11 (or 10 + 11), 17 + one of 14, 15, 16. All else alone.
- **Human gate:** only 19 and 20 wait for th_938354be7d. Every other task finishes without them.
- **PR cut, if split:** after 7. 1-7 read and keep the new lines, nothing writes them yet. 8-20 write them.

## All tasks

- Read first: design sections named in task, this section, STANDARDS block of dispatch. Code contradicts task or design: `orca orchestration ask`, never guess. Line numbers are of aef9a6a56, find by name.
- Write only files on Files line. Compiler or failing test names another file: ask first.
- **Newer than requirements and design, these win:**
  - Off text (R3.6, D10): "New changes stay on this computer. The repo of \<project\> now names it: \<computer\>. The text saved so far stays in the repo, and everyone who can read the repo can still read it. Your other computers can no longer use this expert in \<project\>." Then second sentence of R2.9.
  - G1: a save where every project fails is refused as `nothing-saved`, exit 18, also for adding, removing and git choices.
  - G2: after an expert's last project here is removed, only output of the remove command says its text is still in the repo.
- Computer name: `Slot::machine()` only, never hostname. it_885cf49669 uses the same function: no second one.
- No screen, form or list work, no removal of `expert copy`: it_56b7d99f8d. No feature beyond task.
- Never log, record or put into an error an expert's instructions or "Ask it about".
- Tests: only those task names, extend existing ones where they cover the case. No sleep, wall clock, fixed wait: `TestClock` set by test.
- Never run real `orca`, `claude`, `codex`, `agy`, `opencode`, installed `pernixd`. Fakes, scratch HOME, scratch data dir, scratch repo only. Never write to the real Pernix data dir, `~/.local/bin`, `~/Library`. No `gh auth`, no non-loopback address, no desktop or browser tools.
- Load: every cargo build, test, clippy and pnpm build as `/usr/bin/lockf -k /private/tmp/pernix-heavy.lock nice -n 15 <command>`, `CARGO_BUILD_JOBS=4`, `--test-threads=4`, hard timeout, under `caffeinate -i -s`. Vitest `--maxWorkers=2`, Playwright `--workers=2`, headless.
- `CARGO_TARGET_DIR` in own `mktemp -d` scratch. Before each gate `cargo clean -p <member>` for each member it builds. Then rebuild what tests start: after `pernix-orca`: `cargo build -p pernix-orca --features fake --bin fake-orca`. After `pernix-store`: `cargo build -p pernix-store --features fake --bins` (fake-gh, fake-upload-pack). After `pernix-cli`: `cargo build -p pernix-cli --bin pernix`.
- `cargo test` of `pernix-cli` or workspace: scratch HOME (keep real `CARGO_HOME`, `RUSTUP_HOME`), PATH only cargo dir, `/usr/bin`, `/bin`, `/usr/sbin`, `/sbin`.
- **Rust gate**, each its own command: `cargo fmt --all --check`; `cargo clippy -p <crates touched> --all-targets --locked -- -D warnings`, same with `--all-features`; `cargo test -p <crate> --all-features --locked <targets on Gate line> -- --test-threads=4`; `cargo check --workspace --all-targets --all-features --locked` (every user of a changed type compiles).
- **Web gate** in `web/`, pnpm only, store and cache in scratch (`pnpm store path` proves it): `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest on named files, `pnpm run build`, `pnpm run e2e --workers=2 <named specs>`.
- Full workspace suite, whole vitest and Playwright: coordinator, once before push. CI runs them again.
- Generated `web/src/api/*.ts` come from `write_ts` only, in the task that changes the Rust type. `index.ts` with them. Size lines in `web/scripts/size-limits.mjs`: ask first, with numbers.
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag. Quoted heredocs only. Delete scratch by literal path before `worker_done`.
- Agents: clear tasks `claude-haiku-5-5` high. 1, 9, 10 `opus` medium, reason in task. Haiku failing verification twice: `opus` medium.
- Verify `standard`: fresh verifier reads diff against task and design sections, runs the task's gate, checks that each named test fails without the change.

## Tasks

- [x] 1 Fold: place and text of an expert, with its table test
  - Files: crates/pernix-model/src/expert_mark.rs, crates/pernix-model/src/lib.rs, crates/pernix-rules/src/project.rs, crates/pernix-rules/tests/project.rs, crates/pernix-rules/tests/consult.rs, crates/pernix-rules/tests/expert.rs, crates/pernix-store/tests/project.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/consult.rs, crates/pernix-engine/src/item_experts.rs, crates/pernix-engine/tests/project.rs, crates/pernix-model/Cargo.toml
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: one function answers place per project and text of each copy, same for any order of lines (R3.10, R4.1, R6.1-R6.4, R6.6-R6.8, R7.1, R7.7, R10.1, R10.2). Everything rests on it. Opus: rules interact, a wrong tie or rule order loses an expert silently. Read design D1, D2, D12 rows 1-2.
  - Steps:
    1. `expert_mark.rs`: `ExpertMark::{On { rev, at, by }, Off { machine }}`, `parse(&str) -> Option`, `Display`. JSON of D1 table. Bad JSON, missing or invalid field: `None`. Unknown inner keys ignored. `serde_json` moves from dev-dependencies to dependencies of `pernix-model` (workspace crate already, no new package). `Cargo.lock` must not change, else ask.
    2. `mark_of(&ProjectEvent)`: mark only when shape fits (`on` with text, `off` on a removal), else plain line. Never an error.
    3. `fold(repo_events, local_events, key)`. Same line = same `id`; add lines also same `k` and `at` (L2). Read all expert lines first, order after. Other ops unchanged: rulings, charter, context, role agents never come from local events.
    4. `Place::{Git, Local, Off { computers }, Removed}` by the three rules of D2. `computers` newest first, all `off` lines newer than every `on`, add and removal line. Own computer is removed by the caller, fold does not know it.
    5. `ExpertState`: `place`, `def_ev` = newest text among lines of that place, `live()`, `rev()`, `changed()`, `text_in_repo()`. `Fold::expert_rev(id, rev)`. `history` holds repo and local lines.
    6. All callers pass an empty local list here. Task 4 fills it. Global fold: its events as first list.
  - Tests: `crates/pernix-rules/tests/project.rs`: one table of line sets with expected place and text, each folded in every order (at most 6 lines a set): A1-B4, L2, every row of D2 case table (two blind git offs from both computers and a third), blind choices, equal times, bad `origin`. Existing tests stay, only call changes. Exception: an expert living only by an edit after removal now counts as removed (R10.1).
  - Acceptance: table green in every order, engine and store tests unchanged but for the call.
  - Gate: Rust gate, `pernix-model` (`--lib`), `pernix-rules`, `pernix-store` (`--test project`), `pernix-engine` (`--test project --test consult`), `pernix-daemon` (`--test item_experts --test project`).

- [x] 2 Stored lines an older pernixd can read
  - Deps: 1
  - Files: crates/pernix-store/tests/project.rs, crates/pernix-store/tests/fixtures/expert-places.jsonl
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: guard the line format (R11.1, R11.2, R11.5). Read design D1.
  - Steps:
    1. Fixture: one line per row of D1 table, made with the writer, plus one ruling line where the store keeps rulings (`events.jsonl`) in the test.
    2. Test: writer gives these bytes; each line has only keys of a fixed list in the test (keys v0.0.31 reads: `git show v0.0.31:crates/pernix-store/src/project.rs`, the DTO); all lines and the ruling are read. No build of the old version.
  - Acceptance: a new key in the writer turns the test red.
  - Gate: Rust gate, `pernix-store` (`--test project`).

- [x] 3 Local lines in `settings.json`
  - Files: crates/pernix-engine/src/settings.rs, crates/pernix-engine/tests/settings.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: local copies survive restart, damage and downgrade (R2.7, R5.8, R11.6). Read design D3. Pattern: `experts`, `push_expert`.
  - Steps:
    1. `Settings.local_experts: Vec<ProjectEvent>`, `local_experts_bad: bool`, key `localExperts`. Load as `experts()` does, but any project key is allowed except `global`. Bad entry: kept in raw array, skipped, logged with index and reason only. Not an array: none served, value stays.
    2. `push_local(s, evs: Vec<ProjectEvent>) -> Option<()>`: appends all or none to raw array and list. `None` when bad.
    3. Module comment names the key. Nothing calls `push_local` yet.
  - Tests: `tests/settings.rs`, one: a bad entry survives a write, others are served after reload, an entry of a project nobody knows stays. Log without entry text: verifier reads code.
  - Acceptance: reload gives the same lines in the same order.
  - Gate: Rust gate, `pernix-engine` (`--lib --test settings`).

- [x] 4 Local lines in every read, repair that carries no hidden text
  - Deps: 1, 3
  - Files: crates/pernix-engine/src/project.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/consult.rs, crates/pernix-engine/src/item_experts.rs, crates/pernix-engine/tests/project.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: engine sees local copies, repair keeps repos clean (R1.7, R2.5, R2.8, R7.3). Read design D2 first paragraph, D4 "Repair", D12.
  - Steps:
    1. Each project fold in the four src files gets `&self.settings.local_experts` as local list. `missing_in` and its callers pass it as a parameter. Global fold stays empty.
    2. `SlotProject.ids`: set of `(ProjectKey, ProjectEventId, IdemKey, Millis)`. Update `load`, `append_to`, `held`, `repair`, `fresh_project_id`. `fresh_project_id` also refuses ids of local lines.
    3. `repair`: fold once per project. Expert place Local or Off: skip lines with text, copy lines without. Reads repo lines only.
    4. `read_keys`: `HashSet<(ProjectEventId, ProjectKey)>`. `projects_changed` compares sets.
    5. `project_history`: local lines are in, cursor and `by_id` take first match.
  - Tests: `tests/project.rs`, one: two repos, text line and `off` line in one, second repo gets the `off` line and never the text; a ruling still goes to both.
  - Acceptance: a line in `localExperts` makes the expert live in `GET /api/experts` of its project, nothing of it in any repo file.
  - Gate: Rust gate, `pernix-engine` (`--lib --test project --test consult --test settings`), `pernix-daemon` (`--test item_experts --test project`).

- [x] 5 History of git on and git off
  - Deps: 4
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/project.rs, web/src/api/ProjectEventKind.ts, web/src/project/text.ts, web/src/project/History.tsx, web/src/project/History.test.tsx
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: history says truthfully what happened (R1.7, R3.8, R6.5, R6.10). Read design D11, D12 row "history kind".
  - Steps:
    1. `ProjectEventKind::ExpertGitOn`, `ExpertGitOff` (`expert-git-on`, `expert-git-off`). An `on` mark on an add line is `ExpertAdded`, on an edit line `ExpertGitOn`. A local add or `on` line is `ExpertAdded`. An `off` mark is `ExpertGitOff`.
    2. Kind `Migrated` only for lines with `origin` that are not about experts.
    3. `text.ts`: "Added expert \<name\> to git", "Stopped saving expert \<name\> in git". `History.tsx`: list key id plus time.
  - Tests: `History.test.tsx`: two labels.
  - Acceptance: no text says deleted, erased or gone.
  - Gate: Rust gate, `pernix-model`, `pernix-engine` (`--test project`). Web gate, vitest `src/project`.

- [x] 6 Chats find an expert by id alone
  - Deps: 4
  - Files: crates/pernix-rules/src/consult.rs, crates/pernix-rules/tests/consult.rs, crates/pernix-engine/src/consult.rs, crates/pernix-engine/tests/consult.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: a chat goes on after git changes or a move out of global (R3.2, R4.3, R4.6, part of R10.5). Read design D7 "Into projects", D12 consult rows.
  - Steps:
    1. `expert_of` returns the id only. `OtherExpert` when ids differ, scope does not count.
    2. Engine: where `rev` is looked up as a line id of this project, use `Fold::expert_rev(id, rev)`, which also knows marked and local lines.
  - Tests: `crates/pernix-rules/tests/consult.rs`: first turn global, second project, same id: accepted; another id: `OtherExpert`.
  - Gate: Rust gate, `pernix-rules` (`--test consult`), `pernix-engine` (`--test consult`), `pernix-cli` (`--test expert_ask`).

- [x] 7 Bring copies up to date
  - Deps: 5
  - Files: crates/pernix-engine/src/expert_sync.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/tests/project.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: newest text reaches every live copy here, nothing else moves (R1.2, R4.4, R5.5, R5.6, R6.5, R6.9, R6.11, R7.2, R7.3, R7.6, R8.3, R8.4, R11.3, R11.4). Read design D4 `sync_experts`, D2 "Time of a new line".
  - Steps:
    1. `Core::sync_experts()` in the new file, the four steps of D4. Call at the end of `repair_all`.
    2. Carried line: original edit with other `project`, same id, `k`, `at`, `by`, no `origin`. Only a marked line has the text: build edit from mark (`id` = `rev`, `at`, `by` of mark, `k` = text of `rev`).
    3. In git: `append_to` each member. Local: `push_local` plus settings save, restore list when save fails. Failed write: log without text, go on. No timer. Stop when a pass wrote nothing, at most one pass per live copy.
    4. `event: project` for each project that got a line, local too.
    5. `line_time(expert) -> Millis` = max(now, newest `at` of any line of X, all projects, repo, local and global, + 1 ms). Task 9 uses it.
  - Tests: `tests/project.rs`, two cores, two projects: an edit that arrives by git reaches git and local copy; taken name waits, then follows when freed; a removal stays in its project; an unaware edit after git off reaches the local copy and place stays local. **R7.6:** during a fetch the settings write is denied: old copy still served, after the next trigger with writing allowed it has the new text.
  - Acceptance: second run of `sync_experts` writes nothing.
  - Gate: Rust gate, `pernix-engine` (`--lib --test project --test settings`), `pernix-daemon` (`--test project --test events --test sync`).

- [x] 8 Types of a save, refusals and reason codes
  - Deps: 7
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-model/tests/ts.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/src/project.rs, crates/pernix-api/src/errors.rs, web/src/api/ExpertSave.ts, web/src/api/ProjectChange.ts, web/src/api/ExpertSaved.ts, web/src/api/ProjectSaved.ts, web/src/api/Did.ts, web/src/api/SaveCode.ts, web/src/api/ExpertReason.ts, web/src/api/ReasonView.ts, web/src/api/ExpertSaveRefusal.ts, web/src/api/ErrorKind.ts, web/src/api/index.ts, crates/pernix-rules/src/project.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/src/out.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: stable codes in one place (R2.2, R12.3, R12.5, R14.3-R14.5). Read design D5 code blocks, D6.
  - Steps:
    1. Types of D5 as written, `DEFAULT_GIT` only here. `ExpertReason`: ten codes of D6. Refusal detail `{ code, projects: [{ project, reason? }] }`.
    2. `ErrorKind::ExpertSave`, `CoreError::ExpertSave(…)`, HTTP status per code (D6). CLI exit per code, read from the detail: 10 or 18 (`exit::code` knows only the kind today).
    3. `write_members` and `write_refusal` return `ExpertReason` beside today's error. Choice among several repos stays. Texts of today stay.
    4. Open for task 9: `pub(crate)` on the private helpers of engine `project.rs` it calls (`members`, `write_members`, `append_to`, `held`, `fresh_project_id`, `project_known`, `all`), `pub` on `expert_shape`, `own_model_set`, `name_free` in rules. No change of behaviour.
  - Tests: `wire_roundtrip.rs`: `ExpertSave` body with each `op`, refusal detail.
  - Acceptance: today's refusals keep code and text.
  - Gate: Rust gate, `pernix-model`, `pernix-engine` (`--lib --test project`), `pernix-api` (`--lib`), `pernix-cli` (`--lib`). Web: typecheck.

- [x] 9 One save over several projects
  - Deps: 8
  - Files: crates/pernix-engine/src/expert_save.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/tests/project.rs
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: check all, then write all, per project result (R1.1, R1.2, R1.5, R1.6, R1.8, R2.1, R2.4, R2.5, R3.1, R3.2, R3.4, R3.5, R3.9, R4.1, R4.2, R4.5, R4.7, R5.1-R5.4, R6.2, R7.4, R8.1, R8.2, R12.1-R12.7, R12.10). Opus: order of writes over two stores decides whether a copy can be lost. Read design D1, D3, D5 to "A copy is never lost", D6, "Error handling".
  - Steps:
    1. `Core::expert_save(&ExpertSave, k, actor, channel) -> Result<ExpertSaved, CoreError>`. Checks in the order of D5, all before the first write, each refusal names every project. Reuse `expert_shape`, `own_model_set`, matrix check of `checked_event`.
    2. No-op rules of D5 (already there, already gone, same git value, `not-in-project`).
    3. Writes, steps 1 and 2 of the D5 table: local store once for all projects, then each project's repos. One id and one `line_time` for the edit, a place line per project per D1 table. `off` line only after local copy is stored.
    4. Then `sync_experts`, then `event: project` per changed project.
    5. All projects fail: `nothing-saved` with reason per project (G1), for every kind of change.
    6. Global id: refuse as unknown expert here, task 14 adds it.
  - Tests: `tests/project.rs`: after git off and an edit no repo file has new text, git on writes only current text; one save edits, adds, removes and switches at once.
  - Gate: Rust gate, `pernix-engine` (`--lib --test project --test settings`).

- [x] 10 The same key finishes a save
  - Deps: 9
  - Files: crates/pernix-engine/src/expert_save.rs, crates/pernix-engine/tests/project.rs
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: a half-done save is finished, never doubled (R3.9, R12.7-R12.10). Opus: what counts as done differs per store and change. Read design D5 "A copy is never lost", "Same key again".
  - Steps:
    1. Before checks: find lines with key `k` in any project, repo or local, and act per the list in D5. Different content or choice: `idempotency-conflict`. Later change by somebody else is not undone.
    2. Checks run only for what is still missing.
  - Tests: `tests/project.rs`: a write denied at each step (`deny`, as `partial_fan_out_held_count_then_repair`), reopen, old or new state per project, same key finishes without a second line. Covers a stop between local save and `off` line. "1 of 2 repos" in `held`/`repos`.
  - Gate: Rust gate, `pernix-engine` (`--test project`).

- [x] 11 Rows, asks and chats seen from another computer
  - Deps: 6, 8
  - Files: crates/pernix-rules/src/expert.rs, crates/pernix-rules/tests/expert.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/item_experts.rs, crates/pernix-engine/src/consult.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/tests/consult.rs, crates/pernix-daemon/tests/item_experts.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/expert_ask.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/expert_ask.rs, web/src/api/ExpertElsewhere.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: other computers name the computer that has it (R4.3, R9.1-R9.9). Read design D8 without its first bullet.
  - Steps:
    1. `row_state` per D8 bullet "Row". Own computer is taken out of `computers` here. `line_of` stays as is: task 20.
    2. `from_elsewhere` also for project chats: expert id not known here. Then `ConsultSessionView.from` fills by itself.
    3. `expert::all` elsewhere sources: chats, `only-on` rows, `off` marks. `ExpertElsewhere.lastAsked` optional.
    4. Refused ask: CLI text of D8, both forms. Nothing started.
  - Tests: `crates/pernix-daemon/tests/item_experts.rs`: expert in git, assigned, then git off (lines written straight to the shared repo): row `only-on` with computer on the other one, ask refused, git on makes the row `here` without a new assignment. **R9.4:** start lines there do not name it. **R9.5:** its old chat is readable in full with `from`. `crates/pernix-rules/tests/expert.rs`: elsewhere before the first chat.
  - Gate: Rust gate, `pernix-rules` (`--test expert`), `pernix-model`, `pernix-engine` (`--lib --test consult --test project`), `pernix-daemon` (`--test item_experts`), `pernix-cli` (`--lib --test expert --test expert_ask`). Web: typecheck.

- [x] 12 Read of all experts
  - Deps: 10, 11
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-model/tests/ts.rs, crates/pernix-engine/src/expert_all.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/tests/project.rs, web/src/api/ExpertsAll.ts, web/src/api/ExpertEverywhere.ts, web/src/api/CopyView.ts, web/src/api/LeftView.ts, web/src/api/CopyState.ts, web/src/api/ProjectOffer.ts, web/src/api/UnreadableProject.ts, web/src/api/ExpertFacts.ts, web/src/api/ItemRecord.ts, web/src/api/ExpertLookup.ts, web/src/api/ExpertView.ts, web/src/api/index.ts, web/e2e/fake/fixtures.ts, web/e2e/fake/server.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one read holds all the form needs (R1.3, R1.4, R3.10, R4.6, R5.7, R5.8, R7.5, R8.5, R12.12, R14.1, R14.2, R14.5, R14.6). Read design D9.
  - Steps:
    1. Types of D9. `Core::experts_all(reveal, out)` in new file. Definition = newest text over all lines. Expert without live copy here: not listed.
    2. `state`: `in-step`, `name-taken`, else `later` with reason. `here: false` for a project Orca does not list.
    3. `projects` with reason codes of task 8. `facts` as in D9. All five records are true before task 20: a chat line stores the computer already.
    4. Project rows of `GET /api/experts` gain `copies`. Web typecheck covers `e2e`: give the fakes the new field.
  - Tests: none of its own, task 13 reads it.
  - Gate: Rust gate, `pernix-model`, `pernix-engine` (`--lib --test project`). Web: typecheck.

- [x] 13 Routes, and today's commands on the new save
  - Deps: 12
  - Files: crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/project.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/tests/project.rs, crates/pernix-cli/src/conn.rs, crates/pernix-cli/src/expert.rs, crates/pernix-daemon/tests/project.rs, crates/pernix-daemon/tests/routes.rs, web/src/api/ProjectCommand.ts, web/src/system/ExpertForm.tsx, web/src/system/Experts.tsx, crates/pernix-api/src/consult.rs, crates/pernix-rules/src/project.rs, crates/pernix-rules/tests/project.rs, crates/pernix-engine/tests/consult.rs, crates/pernix-engine/tests/settings.rs, crates/pernix-engine/tests/watch.rs, crates/pernix-daemon/tests/item_experts.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-cli/tests/project.rs, crates/pernix-cli/tests/commands.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: save and read over both listeners, old web commands keep working (R1.8, R2.2, R2.3, R2.8, R12.2, R14.3, R14.7). Read design D5, D9, D11.
  - Steps:
    1. `POST /api/experts/save` (`Idempotency-Key`), `GET /api/experts/all`, human or foreman rights as today's expert routes, instructions through `reveal_instructions`. `PROTOCOL` 16 in both places, plus the tests that pin 15 (`pernix-api` `lib.rs`, CLI `project.rs`, `commands.rs`). `parity.rs` wants each route in the form table: enter both beside today's expert commands, task 15 uses them.
    2. `AddExpert.git: Option<bool>`, absent = `DEFAULT_GIT`. Test files on the Files line only get the new field in their literals: `git: Some(true)`, so they test what they test today. `project_command` sends add, edit, rm of experts to `expert_save`. Answer stays `ProjectWriteResult`, `summary` names each project not done.
    3. So that behaviour stays until task 15: CLI `add` and `copy` send `git: true`. Web form and `CopyWindow` send `git: true` for a project (R2.3).
  - Tests: `crates/pernix-daemon/tests/project.rs`: one table of saves with codes and projects, a git choice that changes nothing and one for a copy on another computer included; one read of `/all` as human and as agent, instructions only for the first.
  - Gate: Rust gate, `pernix-model`, `pernix-api` (`--lib`), `pernix-rules` (`--test project`), `pernix-engine` (`--test project --test consult --test settings --test watch`), `pernix-daemon` (`--test project --test routes --test item_experts --test events`), `pernix-cli` (`--lib --test expert --test transport --test parity --test project --test commands`). Web: typecheck, lint, vitest `src/system`.

- [x] 14 A global expert becomes one of chosen projects
  - Deps: 13
  - Files: crates/pernix-engine/src/expert_save.rs, crates/pernix-engine/src/core.rs, crates/pernix-daemon/tests/project.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one save, id and chats stay (R10.3-R10.6). Read design D7 "Into projects".
  - Steps:
    1. `expert_save` accepts id of a live global expert with one or more `Add`. Add lines carry id X as `id`, text = current one plus this save's edit.
    2. Every added project `done`: removal line in `experts`. Else global stays.
    3. While both exist an edit also goes to the global lines. Same key finishes. No global expert is changed otherwise.
  - Tests: `crates/pernix-daemon/tests/project.rs`: global into two projects, one denied, then finished with the same key. Chat goes on, assignment stays.
  - Gate: Rust gate, `pernix-engine` (`--lib --test project`), `pernix-daemon` (`--test project --test item_experts`).

- [x] 15 CLI: add, edit, rm, copy
  - Deps: 14
  - Files: crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/src/http.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/alloc.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/tests/parity.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: everything a person can do, from the CLI (R2.9, R3.3, R3.6-R3.8, R4.5-R4.7, R8.6, R10.7, R10.9, R12.6, R12.11, R13.1, R13.3-R13.7). Read design D10, D6 texts.
  - Steps:
    1. Flags of D10, one `POST /api/experts/save` per command. Name or id, id goes first. Repeat of a project in one call: usage error.
    2. `Expert::Partial` = 54. Per project one line, first line `Saved only in some projects.` on stderr. Not complete or `nothing-saved`: print the key and how to run again.
    3. Texts as consts, printed after results from `did`, `git`, `text_in_repo`, and in help of the flag that causes them: R2.9, R3.3, off text, R3.7, R4.5, R10.7. R2.9 is one const: th_938354be7d may change it.
    4. G2: only `rm` output says that text is still in the repo.
    5. `copy` saves a new expert with git on and prints R3.3. `add --global` unchanged: task 19.
    6. `--json`: body of D5.
  - Tests: `tests/expert.rs`: flags to body, exit 54, each text once, two experts of one name list both ids.
  - Gate: Rust gate, `pernix-cli` (`--lib --test expert --test alloc --test commands --test parity`).

- [x] 16 CLI: list and show
  - Deps: 15
  - Files: crates/pernix-cli/src/expert.rs, crates/pernix-cli/tests/expert.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: each expert once with projects, git and state (R1.3, R1.4, R5.7, R5.8, R7.5, R12.12, R13.2, R13.3). Read design D10 `list` bullet.
  - Steps:
    1. `list --all` and `show` read `/api/experts/all`. Lines exactly as D10, reason texts of D6. `show` adds author and time per copy.
    2. `--global` and `--item` stay as today. `--json`: body of D9.
  - Tests: `tests/expert.rs`: one list with a line of each kind.
  - Gate: Rust gate, `pernix-cli` (`--lib --test expert --test parity`).

- [x] 17 Web tests of today's form
  - Deps: 13
  - Files: web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/experts.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: form saves into git as before (R2.3). Read design D11.
  - Steps:
    1. Fake server takes `git` in `add-expert`, fixtures get what the new specs need.
    2. No layout change, no new screen.
  - Tests: existing `experts.spec.ts`: body has `git: true`, for Create and for Copy.
  - Gate: Web gate, e2e `experts.spec.ts`.

- [x] 18 Documents
  - Deps: 16, 17
  - Files: docs/architecture/experts.md, docs/architecture/project-store.md, docs/architecture/store.md, src/pernix/skills/pernix/experts.md, src/pernix/skills/pernix/SKILL.src.md, pernix/skills/pernix/experts.md, pernix/skills/pernix/SKILL.md, pernix/agy/skills/pernix/experts.md, pernix/agy/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/experts.md, pernix/opencode/skills/pernix/SKILL.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: docs match the build. Read design "Documents", D1 to D10, "Known limits".
  - Steps:
    1. `experts.md` (architecture): storage, places, sync, save route, CLI, limits L1-L6, why `origin`. Replace "Lookup", "Elsewhere", "Row state", "Compatibility". Drop the wrong line on older pernixd and `experts.jsonl`.
    2. `project-store.md`: `origin` on expert lines, repair rule, command table. `store.md`: key `localExperts`.
    3. Skill: new flags, exit 54, "lives only on" line. Copies with `node scripts/build.mjs`, then `--check`.
    4. Nothing on "no new global experts" or on the computer in an assignment: 19, 20.
  - Gate: `node scripts/build.mjs --check`. Build changes a file not on Files line: ask.

- [x] 19 No new global experts (waits for th_938354be7d)
  - Deps: 18
  - Files: crates/pernix-engine/src/core.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-daemon/tests/project.rs, docs/architecture/experts.md, src/pernix/skills/pernix/experts.md, pernix/skills/pernix/experts.md, pernix/agy/skills/pernix/experts.md, pernix/opencode/skills/pernix/experts.md, crates/pernix-daemon/tests/item_experts.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: **waits for th_938354be7d.** Start only after the human's answer. New experts belong to projects (R10.8). Read design D7 second bullet.
  - Steps:
    1. `add-expert` in `global_expert_command`: refuse `no-new-global` unless `Channel::Ui`. One condition.
    2. CLI `add --global`: text and exit 10 of D6. One line in each doc.
  - Tests: existing `add --global` tests change to the refusal. Tests that need a global expert add it over the web listener.
  - Gate: Rust gate, `pernix-engine` (`--lib`), `pernix-cli` (`--lib --test expert`), `pernix-daemon` (`--test project --test item_experts`). `node scripts/build.mjs --check`.

- [x] 20 Computer of a local expert in the item record (waits for th_938354be7d)
  - Deps: 19
  - Files: crates/pernix-model/src/expert_assign.rs, crates/pernix-engine/src/item_experts.rs, crates/pernix-daemon/tests/item_experts.rs, crates/pernix-cli/src/expert_assign.rs, crates/pernix-cli/tests/expert.rs, docs/architecture/experts.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: **waits for th_938354be7d.** Start only after the human's answer. An item names the computer of an expert that was never in git (R2.6, R2.9, R9.1, R9.2). Read design D8 first bullet.
  - Steps:
    1. `line_of`: `computer` set when live expert is global **or its place is Local**. One condition. Name from `Slot::machine()`, as the caller passes it. it_885cf49669 adds the computer to this record too: if it is merged, use its field and function.
    2. Fix the two field comments in `ExpertAssignLine`. No format change.
    3. CLI assign of a local expert prints R2.9, the const of task 15. One line in the doc.
  - Tests: `crates/pernix-daemon/tests/item_experts.rs`: local expert assigned, seen from the other computer: `only-on` with computer; item files hold no instructions and no "Ask it about".
  - Gate: Rust gate, `pernix-model`, `pernix-engine` (`--lib`), `pernix-daemon` (`--test item_experts`), `pernix-cli` (`--lib --test expert`).

## Requirements map

| Requirement | Tasks |
| --- | --- |
| R1 | 4, 5, 7, 9, 12, 13, 16 |
| R2 | 3, 4, 8, 9, 13, 15, 17, 20 |
| R3 | 1, 5, 6, 9, 10, 12, 15 |
| R4 | 1, 6, 7, 9, 11, 12, 15 |
| R5 | 3, 7, 8, 9, 12, 16 |
| R6 | 1, 5, 7, 9 |
| R7 | 1, 4, 7, 12, 16 |
| R8 | 7, 9, 12, 15 |
| R9 | 11, 20 |
| R10 | 1, 6, 14, 15, 19 |
| R11 | 1, 2, 3, 7 (R11.7: known limit, no work) |
| R12 | 8, 9, 10, 12, 13, 15, 16 |
| R13 | 15, 16 |
| R14 | 8, 12, 13 |

| Design | Tasks |
| --- | --- |
| D1, D2 | 1, 2, 7 (time) |
| D3 | 3, 4 |
| D4 | 4, 7 |
| D5, D6 | 8, 9, 10, 13 |
| D7 | 6, 14, 15 (`copy`), 19 |
| D8 | 11, 20 |
| D9 | 4 (`read_keys`), 12, 13 |
| D10 | 15, 16 |
| D11 | 5, 13, 17 |
| D12 | 1, 4, 5, 6, 7, 9, 11, 15 |
| Documents | 18, 19, 20 |

## Changelog

- 2026-12-29: first draft. R3.6 text, G1 and G2 taken from the coordinator's brief, ahead of their revision in the approved docs.
