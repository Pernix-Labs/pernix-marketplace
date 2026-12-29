---
status: approved
createdAt: 2026-12-29T19:43:51Z
updatedAt: 2026-12-29T19:45:43Z
approvedAt: 2026-12-29T19:46:39Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Experts in Settings, where an expert applies and AI at work

**Spec ID:** 2026-12-29-expert-form
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) **Test cases:** [test-cases.md](./test-cases.md) **Item:** it_56b7d99f8d

## DAG shape

```
1 ──> 2 ──> 3 ──────────────┐
└──────────────┐            ├──> 8
4 ──> 5 ──> 6 ─┴──> 7 ──────┘
```

- Live workers <= 2: one of 1, 2, 3 beside one of 4, 5, 6, 7.
- **Start gate:** no task starts before it_4d170cf0e7 is merged and its merge is in this branch.

## All tasks

- Read first: requirements and design sections named in task, this section, STANDARDS block of dispatch. Code contradicts them: `orca orchestration ask`, never guess. Line numbers may be old, find by name.
- Write only files on Files line. Compiler or failing test names another file: ask first.
- **Real API wins over prototype names in design "What this relies on".** Its owner is `docs/specs/2026-12-29-expert-projects/design.md` (D5, D6, D9, D10) and its generated `web/src/api/*.ts`. Read all: `GET /api/experts/all`. Save: `POST /api/experts/save`, header `Idempotency-Key`. Design D3 `git: null` is op `remove`. Merged code differs: ask.
- No storage, sync, save route or CLI of places: it_4d170cf0e7. No new dependency. No feature beyond task.
- Never real `orca`, `claude`, `codex`, `agy`, `opencode`, installed `pernixd`. Fakes, scratch HOME, scratch data dir, scratch repo only. Never log or put into an error an expert's instructions.
- Tests: only those a task names, extend or move existing ones first (pe_1ddfadf6eb). Wait for a state, never for time: no sleep, no fixed wait. Positions only at rest.
- Load: heavy commands as `/usr/bin/lockf -k /private/tmp/pernix-heavy.lock nice -n 15 <command>` under `caffeinate -i -s`, hard timeout, `CARGO_BUILD_JOBS=4`, `--test-threads=4`, vitest `--maxWorkers=2`, Playwright `--workers=2`, headless.
- **Rust gate**, each its own command: `cargo fmt --all --check`; `cargo clippy -p <crates touched> --all-targets --locked -- -D warnings`, same with `--all-features`; `cargo test -p <crate> --all-features --locked <targets on Gate line> -- --test-threads=4`. Clean members and rebuild fakes before, scratch HOME and short PATH for `pernix-cli`: STANDARDS.
- **Web gate** in `web/`, pnpm only, store and cache in scratch: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest on named files, `pnpm run build`, `pnpm run e2e --workers=2 <named specs>`.
- Sizes: `src/system/Experts.tsx` and `src/system/ExpertForm.tsx` pass their size line (design D16). Never edit `web/scripts/size-limits.mjs`. Build stops only at the size check of these two parts: note the numbers, go on. Any other part, entry or preload over its line: ask with numbers. Foreman sets the two lines at the final build. Never trim a feature for size.
- Generated `web/src/api/*.ts` come from `write_ts` only. No task here plans one. Needed after all: ask, at most 8 new files a commit.
- Look follows the approved pictures (newest `pictures-*.zip` and `demo-experts.html` on the item). Visible difference: ask, human approves it first (R9.9).
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag. Quoted heredocs only. Delete scratch by literal path before `worker_done`.
- Full workspace suite, whole vitest and Playwright: coordinator, once before push.
- Agents: clear tasks `claude-haiku-5-5` high, visual and motion `claude:opus:medium`. Haiku failing verification twice: `claude:opus:medium`.
- Verify `standard`: fresh verifier reads diff against task and design sections, runs the task's gate, checks that each new test fails without the change.

## Tasks

- [ ] 1 Draft route takes an existing expert
  - Files: crates/pernix-api/src/assist.rs, crates/pernix-daemon/tests/assist.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: one route gives New and Edit runs, form and CLI share its rules (R13.2-R13.11, R5.5). Read design D18-D21, D24, "pernixd", "This item".
  - Steps:
    1. `DraftRequest.expert: Option<…>`: six fields as the form holds them. Without it: request, `SYSTEM`, schema and reply stay byte for byte.
    2. Rights check stays first line. Then, before the slot is taken: instructions over 25,000 characters and AI help agent `codex`: refuse. `claude`: `PERSONA_MAX`. As `CoreError::BadValue` on field `instructions` with the reason from design "Texts": no new `ErrorKind`.
    3. stdin = `serde_json` object `{"request", "expert"}`. `SYSTEM_EDIT` = text of D19, word for word.
    4. Edit schema: same keys, all required, each nullable in the agent's own form. No known models: no `model`, no `effort` key.
    5. Pure merge per D20: `null` = keep, equal after line ends and trim = keep old bytes, changed fields checked as today, agent, model, effort as one unit that falls back to the old one. Last line `{"draft": whole, "changed": [keys]}`.
    6. Run limit in an Edit run: error kind `timed-out`. New run keeps `failed`.
  - Tests: unit, merge: all `null`; trim and line ends; expert's agent not in list stays, rest counts; field over its limit is a bad reply. `tests/assist.rs`: stdin JSON with a field full of quotes and "ignore the request", system text holds the rules; cut reply changes nothing; 25,001 characters refused for codex with no agent started, taken for claude; item agent refused, nothing of the expert in the answer.
  - Acceptance: existing draft tests unchanged and green.
  - Gate: Rust gate, `pernix-api` (`--lib`), `pernix-daemon` (`--test assist`).

- [ ] 2 `pernix expert draft --expert`
  - Deps: 1
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/tests/expert.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: CLI does what AI help in Edit does (R10.2-R10.5). Read design "CLI", D20, D21, D24, "Texts".
  - Steps:
    1. `draft --expert <name or id> [--project <key> | --global] "<request>"`, place and lookup as `edit`. Unknown: today's `missing` text, before a run. Instructions hidden: refuse, no request.
    2. Text: `Changed: Instructions` line, then whole expert. None: `Nothing changed.` first, exit 0. `--json`: `ExpertDraft` fields plus `changed`.
    3. Texts for too long and `timed-out` from the Edit column of design "Texts".
    4. Without `--expert`: output as today. Saves nothing, Ctrl-C ends the run as today.
  - Tests: `tests/expert.rs`, one with fake agent: text, JSON, nothing changed, unknown name.
  - Acceptance: saved expert is unchanged after each call.
  - Gate: Rust gate, `pernix-cli` (`--lib --test expert --test parity --test alloc`).

- [ ] 3 `pernix expert copy` goes, skill and docs
  - Deps: 2
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/expert_ask.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/expert_ask.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-cli/tests/alloc.rs, docs/architecture/experts.md, src/pernix/skills/pernix/experts.md, pernix/skills/pernix/experts.md, pernix/agy/skills/pernix/experts.md, pernix/opencode/skills/pernix/experts.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: no copy action any more, old callers learn the new way (R10.6, R10.7, NG8). Read design "CLI" and the two CLI rows of "Texts".
  - Steps:
    1. `copy`, its args and form-table row go. Hidden command `copy` takes any arguments, sends nothing, prints the text to stderr, exit 10.
    2. Both texts name real flags of the merged CLI: `pernix expert edit "<name>" --add-project <project> --git <project>=on`, for a global expert with `--global`.
    3. "lives only on" refusals never name `expert copy`. it_4d170cf0e7 has already reworded them: keep its text, change only what still names copy.
    4. Skill and architecture doc: `draft --expert`, no `expert copy`. Copies by `node scripts/build.mjs`.
  - Tests: `copy_*` tests become one: old arguments, refused with the text, nothing written. Existing "elsewhere" test checks the hint.
  - Acceptance: `grep -rn "expert copy"` over crates, src, pernix, docs/architecture finds only the hidden command and its test.
  - Gate: Rust gate, `pernix-cli` (`--lib --test expert --test expert_ask --test parity --test alloc`). `node scripts/build.mjs --check`.

- [ ] 4 Shared web parts and fake server
  - Files: web/src/ui/TextField.tsx, web/src/ui/Select.tsx, web/src/ui/Textarea.tsx, web/src/ui/controls.css, web/src/ui/controls.test.tsx, web/src/assign/Pickers.tsx, web/src/text/experts.ts, web/src/item/Experts.tsx, web/src/project/useProject.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: small parts that 5 to 7 use, no visible change on other screens (R7.1, R8.4, R11.2, NG6). Read design D11, D14, D16, "Web", "Code reuse".
  - Steps:
    1. Optional `mark` on `FieldShell`, `Select`, `Textarea`: right in the label line, its full text in `aria-describedby`.
    2. `MatrixPickers`: new prop, no source notice, and marks per field. Default as today.
    3. `web/src/text/experts.ts`: "No experts yet", "No experts assigned.", load error. Item page uses it. Must not enter the entry chunk.
    4. `useProject.ts` re-exports `refusal` (D16).
    5. Fake server: `GET /api/experts/all`, `POST /api/experts/save` with test-set refusal or partial result and recorded body and key, draft body recorded, reply with `changed`. Fixtures: experts in one and several projects, git on and off, `later`, `name-taken`, older text in repo, a project with reason, an unreadable one, a global one. Extend what it_4d170cf0e7 left there.
  - Tests: `controls.test.tsx`: mark is in the field's description. No other.
  - Acceptance: existing e2e unchanged and green.
  - Gate: Web gate, vitest `src/ui src/assign src/item`, e2e `experts.spec.ts item-experts.spec.ts`.

- [ ] 5 List: every expert once
  - Deps: 4
  - Files: web/src/system/Experts.tsx, web/src/system/Experts.test.tsx, web/src/system/Place.tsx, web/src/system/experts.css, web/e2e/experts.spec.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: person sees all experts and their projects without a choice (R1, R4.5, R4.6, R11.1). Opus: visual. Read design D4 (list), D17, D27, "Web", "Texts". Pictures 01-04, 30, 31.
  - Steps:
    1. One read of `/api/experts/all`, again on `px-project` and resync. No poll.
    2. Filter chips, project chips, state lines, "Showing n of m", rows of `unreadable` with Retry, error card with heading, empty text, no-project case.
    3. `Place.tsx`: `names` and reason texts by code. Codes and texts: task 6, step 4. Unknown code: "Pernix can't change it now".
    4. Remove question and refused remove (D27): whole expert by the save route, global one by `/api/experts/commands`.
    5. "Applies to" select, `CopyWindow` and their styles go. Until task 6 the form opens as today for one project: the narrowed one, else the first.
  - Tests: move existing list and remove cases, delete copy cases. New: narrow and count, `later` and older-text rows, one project unreadable, remove refused. Axe on the list.
  - Acceptance: list matches pictures in dark, light, phone. Coordinator gets screenshots.
  - Gate: Web gate, vitest `src/system`, e2e `experts.spec.ts`.

- [ ] 6 Form: projects, "Commit to git" and save
  - Deps: 5
  - Files: web/src/system/ExpertForm.tsx, web/src/system/Experts.tsx, web/src/system/Experts.test.tsx, web/src/system/Place.tsx, web/src/system/Place.test.ts, web/src/system/expertFields.ts, web/src/system/experts.css, web/e2e/experts.spec.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: place is a field, and what it shows is what gets saved (R2, R3, R4, R7, R8.9, R8.10, R1.11). Opus: visual, many states. Read design D1-D4, D10, D12-D15, D28, "Texts", "Error handling". Pictures 10-16, 20-28.
  - Steps:
    1. `Projects` and `Info` in `Place.tsx`, class prefix `px-exp-at`. Rows, Select all, locked row with "i", project gone (D13), global state line (D4). Nothing below the rows, ever. First git choice from `defaultGit`.
    2. Pure `changes`: changed rows only, as ops `add`, `remove`, `git`. Taken-back change is not sent.
    3. Save by `/api/experts/save`. Global expert without a tick: `/api/experts/commands`, as today. Refusals: `name-taken` at Name, `no-project`, `not-writable`, `not-in-project` above the rows. All input stays.
    4. Result texts, foreman 2026-12-29, newer than design "Texts" and D28, by code. They stand in the save message.
       - `nothing-saved`: "Not saved. {project}: {reason}." Projects with the same reason share one line.
       - Any `failed`, or `editSaved: false`: form stays open. "Saved only in part.", then "The edit was not saved." if so, then "{project} was not changed: {reason}."
       - Only `later`: form closes, "Saved, but not everywhere." as in design.
       - `place-first`: "{project} waits until git is off in {projects}." or "… until the expert is removed from {projects}.", both joined with "and".
       - Reasons not in design: `project-not-here` "it isn't on this computer"; `no-repo` "it has no repo Pernix can use here"; `names-unreadable` "the names of its other experts can't be read now"; `name-taken` "another expert there has this name"; `local-store` "Pernix could not save on this computer"; `write-failed` "its repo could not be written".
       - `repo-closed` on a git off: show the server's reason text, the code also means a missing Pernix name.
       - `idempotency-conflict`: "Not saved. This expert was changed somewhere else. Close the form and open it again."
       - Texts do not fit the merged API: ask.
    5. Save again after a save that is not complete (foreman, 2026-12-29). "Changed" = any field, tick or git choice since that save.
       - Nothing changed: same request, same key. A create stays a create, never an edit with its key.
       - Changed after a partial create: form goes on as Edit of `ExpertSaved.expert`, new key. Projects that are `done` count as saved, `changes` compares with them, so failed ones are added now. Title may stay until the save is complete.
       - Changed after `nothing-saved`: still a create, new key.
       - No answer (connection lost), nothing changed: same request, same key. Changed: repeat the old request once with its key, then send the change by the rows above, new key. No answer again: error, nothing more sent. Costs much: ask, then fields get locked until the repeat came back.
    6. Notices per D14, "Ask it about" at least one line (D15). Saved message names projects a narrowed list hides.
  - Tests: `Place.test.ts`: `changes`. e2e, move existing form cases, new: only changed rows sent; one checkbox leaves the other; both "i" by key and tap, also in a locked row, Esc returns focus and keeps the form; nothing below the rows after a tick; `name-taken` and `not-writable` keep input; partial save shows no success; one table test for the rows of step 5, by request, key and order the fake server got; global without tick stays global; form opened after a visit to Projects page. Axe with a locked row.
  - Acceptance: form matches pictures in dark, light, phone. Coordinator gets screenshots.
  - Gate: Web gate, vitest `src/system`, e2e `experts.spec.ts`.

- [ ] 7 Form: AI help in New and Edit
  - Deps: 1, 6
  - Files: web/src/system/ExpertForm.tsx, web/src/system/expertFields.ts, web/src/system/expertFields.test.ts, web/src/system/experts.css, web/src/ui/tokens.css, web/e2e/experts.spec.ts, web/e2e/ai-help.spec.ts, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts
  - Agent: claude:opus:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: person sees AI at work, what it wrote, can stop and undo (R5, R6, R8, R13.1, R13.12-R13.15). Opus: motion and focus. Read design state diagram, D5, D6, D9-D11, D25, D26, "Texts". Pictures 40-48, 50-55, demo.
  - Steps:
    1. `Fields` is plain text per key, `mine` and `typed` go. `apply` writes all (New) or `changed` keys (Edit). Effort the model does not offer: empty in New. Pure `written` for marks.
    2. Prompt in both forms. Edit sends `expert` = fields as they stand, and nothing of projects.
    3. One bar with all states, two `<fieldset disabled>`, Save disabled, Stop, Cancel and close work. Late reply dropped.
    4. One copy of the form before the run: Undo restores all but the prompt, ticks and git choices too.
    5. Reveal and gradient border: CSS only, inside `prefers-reduced-motion: no-preference`, tokens for dark and light. No timer, no `animationend`. Form keeps its height (D9).
    6. Focus and screen reader per D10, D11. Error texts per form, `timed-out` and too long included.
  - Tests: `expertFields.test.ts`: reply over own values, `changed` only, effort not offered, mark goes on edit; tests of `mine` go. e2e, move existing Fill in cases, new: during a run only Stop, Cancel, close work, focus on Stop, no mark; Edit marks only changed fields; own change before the run gets the reply's value and Undo brings it back, also over text typed after; Stop unlocks and keeps fields; close ends the run; reduced motion has no cover and a still border; dialog height equal before, during, after. Axe at work and done.
  - Acceptance: bar and marks match pictures and demo in dark, light, phone. Coordinator gets screenshots.
  - Gate: Web gate, vitest `src/system`, e2e `experts.spec.ts ai-help.spec.ts`.

- [ ] 8 Final build and closeout notes
  - Deps: 3, 7
  - Files: web/scripts/size-limits.mjs, docs/specs/2026-12-29-expert-form/closeout.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: build is green with the foreman's numbers, later details are on record (R12.3, constraint on size).
  - Steps:
    1. `pnpm run build` on the merged branch. Ask with old and new bytes of both parts and the entry. Write the two lines only after the foreman's word.
    2. `closeout.md`: the save-result texts and the Save again rules of task 6, as details added after design approval (foreman, 2026-12-29). Any other difference from the design, with who approved it.
    3. Check R10.1: each action of list and form has its `pernix expert` command in the merged CLI. Missing one: ask.
  - Acceptance: build passes, no other size line changed.
  - Gate: Web gate without e2e.

## Requirements map

| Requirement | Tasks |
| --- | --- |
| R1 | 5, 6 (R1.11) |
| R2, R3 | 6 |
| R4 | 5 (R4.5, R4.6), 6 |
| R5 | 1 (R5.5), 7 |
| R6 | 7 |
| R7 | 4, 6 |
| R8 | 4, 5, 6, 7 |
| R9 | done before (pictures approved), 5 to 7 keep to them |
| R10 | 2, 3, 8 (R10.1) |
| R11 | 4, 5 |
| R12 | 5, 6, 7, 8 |
| R13 | 1, 2, 7 |

## Changelog

- 2026-12-29: first draft. Save-result texts and key rule from the foreman (msg_c3b832b52f2c) in task 6.
- 2026-12-29: foreman (msg_9133290f78c7): Save again after a partial create, `nothing-saved` or a lost answer, in task 6, one table test.
