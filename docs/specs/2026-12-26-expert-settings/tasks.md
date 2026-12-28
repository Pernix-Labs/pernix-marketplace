---
status: approved
createdAt: 2026-12-26T01:07:00Z
updatedAt: 2026-12-28T13:18:41Z
approvedAt: 2026-12-26T01:08:12Z
completedAt: 2026-12-26T05:37:23Z
---

# Tasks: Create and edit experts in Settings, with an AI prompt box

**Spec ID:** 2026-12-26-expert-settings
**Requirements:** [requirements.md](./requirements.md) **Design:** [design.md](./design.md) **Item:** it_ca183094ec
**Base texts:** [experts design](../2026-12-24-experts/design.md) Appendix B, screens 1 and 2, "After" column

## DAG shape

```
1 ──> 2 ──> 3 ──> 4 ──> 5
└───> 6     │
      2,6 ──> 7 ──> 8 ──> 9      9 also waits for 3
```

- Live workers <= 2. 1 alone. Pairs: 2 + 6, 3 + 7, 4 + 8, then 5 + 9.
- **Proof gate:** 2 and 6 start only when 1 is verified on macOS and its tests are green in CI on Windows and Ubuntu. Workers never push: coordinator pushes and reads CI. One proof fails: stop, design changes first.

## All tasks

- Read first: requirements and design sections named in task, this section, STANDARDS block of dispatch. Code contradicts task or design: `orca orchestration ask`, never guess.
- Write only files on Files line. Compiler or failing test names another file: ask first. Stay out of `FlagChip`, `Card`, `Notice`, `Header`, `web/src/text/flags.ts` (it_f17ac7dd39).
- **Row mark texts (foreman, replace design's lower-case text):** "Can't run: Claude is signed out on this computer", "Can't run: OpenCode is not installed on this computer". Agent display name comes from `agentLabel` (`web/src/text/labels`). CLI keeps lower-case agent id, as design CLI says.
- Tests: only those task names. No sleeps, wall-clock or fixed waits: block on a file, pipe, socket EOF or process exit.
- Never run real `orca`, `claude`, `agy`, `opencode`. Fakes, scratch HOME and scratch data dir only.
- Load: heavy commands `caffeinate -i -s timeout 1800 nice -n 15 <command>`, one at a time, `CARGO_BUILD_JOBS=4`, `--test-threads=4`. Vitest `--maxWorkers=2`, Playwright `--workers=2`, headless. No full suite here: CI runs it.
- `CARGO_TARGET_DIR` in own `mktemp -d` scratch dir. Delete scratch by literal path before `worker_done`.
- Commit on own branch, files by name, no co-author line. No push, PR, rebase, tag, CI rerun. No new crate in `Cargo.lock`.
- **Rust gate**, each its own command: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; same with `--all-features`; `cargo test -p <crate> --all-features --locked <targets on Gate line> -- --test-threads=4`.
- **Web gate** in `web/`, pnpm only, store and cache in scratch: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, vitest on named files, `pnpm run build`, `pnpm run e2e --workers=2 <named specs>`.
- Size: growth inside SLACK needs no edit in `web/scripts/size-limits.mjs`. New lazy part: add its line only when build names it. No new import in entry's static graph, no raised size, without asking with numbers.
- Agents: clearly defined tasks `claude-haiku-5-5` high. Tasks 1, 3 and 9 `claude-opus-5-5` medium, reason in task. Haiku failing verification twice: `claude-opus-5-5` medium.

## Tasks

- [x] 1 Proof: whole process tree ends on cancel and on closed connection
  - Files: Cargo.lock, crates/pernix-store/Cargo.toml, crates/pernix-store/src/child.rs, crates/pernix-store/src/assist.rs, crates/pernix-store/src/lib.rs, crates/pernix-store/src/bin/fake-claude.rs, crates/pernix-store/tests/assist.rs, crates/pernix-api/Cargo.toml, crates/pernix-api/src/assist.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/lib.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/assist.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: prove riskiest parts of design before anything builds on them (R3.7, R3.8, D3, D5). Opus: OS process rules on two platforms and async drop order need reasoning.
  - Read: design D1-D5, "Code reuse".
  - Steps:
    1. `child.rs`: option for own process group (Unix, kill goes to group) and job object with kill on close (Windows, `Win32_System_JobObjects`), and "no limit". Existing git and `gh` callers unchanged. Grandchild started before job assignment must not escape: start suspended or ask.
    2. `assist.rs` in `pernix-store`: `Run::start(prompt, schema)` with D1 command, env and empty temp dir, prompt on stdin, cancel, reap, delete dir. Executable path is injectable for tests.
    3. `assist.rs` in `pernix-api`: `POST /api/experts/draft` runs on own `std::thread`, streams a blank line per keepalive, then one JSON line. Body drop sets cancel. Human or foreman only. Register `On::Ui` with a parity exemption for now: task 5 opens it to CLI. No slot, no reply checks yet: task 3.
    4. `fake-claude` bin (feature `fake`): starts a grandchild of itself, both hold a loopback socket to the test, blocks until a file appears.
  - Tests: store: cancel ends child and grandchild, both sockets reach EOF, temp dir gone (Unix and Windows). Daemon: client drops connection mid-run, same three facts.
  - Acceptance: each of three proofs reported on its own with test name and output: process group, job object, closed connection. Windows result comes from CI: say so in `worker_done`. A proof that fails is reported, not worked around.
  - Gate: Rust gate, `pernix-store` (`--lib --test assist`), `pernix-api` (`--lib`), `pernix-daemon` (`--test assist --test nospawn --test routes`), `pernix-cli` (`--test parity`).

- [x] 2 Wire types, creator of an expert, claude in service PATH, doc comment
  - Deps: 1
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/project.rs, crates/pernix-engine/src/consult.rs, crates/pernix-engine/tests/project.rs, crates/pernix-svc/src/capture.rs, crates/pernix-cli/src/exit.rs, crates/pernix-cli/src/expert.rs, web/src/api/ExpertView.ts, web/src/api/ExpertAdded.ts, web/src/api/ExpertDraft.ts, web/src/api/ExpertAvailability.ts, web/src/api/ErrorKind.ts, web/src/api/index.ts, web/src/project/History.test.tsx, web/e2e/fake/fixtures.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: shared types for backend, CLI and web (R1.2, R1.7, R6.1, D2, D10).
  - Steps:
    1. `ExpertView.added: {by, at, reason?}` from chain's add event, reference kept next to `def_ev`. `by`, `at`, `reason` keep last-change meaning. Nothing new stored.
    2. `ExpertDraft {name, description, instructions, agent, model?, effort?}`. `ExpertAvailability`: per expert agent `ok | not-installed | signed-out | unknown`. `ErrorKind` gains `draft-busy` and `claude-missing`, exit code 18 for both in `exit.rs`.
    3. `TOOLS` in `capture.rs` gains `"claude"`, last. Update its doc comment.
    4. Move first two doc lines above `Consults::seal` back above `Consults::closed`.
    5. Regenerate TS through `write_ts`. Fix literals that build an `ExpertView`.
  - Tests: engine: edit by another actor keeps `added`. `capture.rs`: claude dir captured. `wire_roundtrip.rs` literal updated.
  - Gate: Rust gate, `pernix-model`, `pernix-engine` (`--test project`), `pernix-svc` (`--lib`), `pernix-cli` (`--lib`). Web: typecheck, lint, vitest `src/project/History.test.tsx`.

- [x] 3 Draft run: one slot, reply checks, errors, leftover, daemon stop
  - Deps: 1, 2
  - Files: crates/pernix-store/src/assist.rs, crates/pernix-store/src/child.rs, crates/pernix-store/src/bin/fake-claude.rs, crates/pernix-store/tests/assist.rs, crates/pernix-api/src/assist.rs, crates/pernix-api/src/errors.rs, crates/pernix-api/src/lib.rs, crates/pernix-api/src/routes.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/assist.rs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: complete draft route on proven base (R3.2, R3.3, R3.6-R3.13). Opus: slot hand-over, reap and shutdown order are concurrent code.
  - Read: design D1-D7, "Data and wire changes", "Error handling".
  - Steps:
    1. `find_claude` per D2, own dir first on child `PATH`. Not found: 503 `claude-missing`.
    2. One slot per pernixd (D4). Same `form`: cancel, reap, then start new run. Other `form`: 409 `draft-busy`. Slot is free only after reap.
    3. Schema and checks of D7. Any miss: `{"error":"bad-reply"}`. Exit not 0 or `is_error`: `signed_in` decides `signed-out` or `bad-reply`. Success: `{"draft": ExpertDraft}`.
    4. `<data>/assist.json` with pid, start time, temp dir while run is open. `clear_leftover` at start kills group only if start time matches. pernixd stop cancels and reaps before exit.
    5. No clock ends a run. Prompt goes to no file and no log. No expert is stored.
  - Tests: store: reply parsed, leftover with other start time not killed. Daemon: other form 409, same form replaces, slot free after closed connection, stop leaves no process, signed-out and bad-reply lines.
  - Gate: Rust gate, `pernix-store` (`--lib --test assist`), `pernix-api` (`--lib`), `pernix-daemon` (`--test assist --test stop --test nospawn`).

- [x] 4 Availability route
  - Deps: 3
  - Files: crates/pernix-store/src/assist.rs, crates/pernix-store/src/bin/fake-claude.rs, crates/pernix-api/src/assist.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/lib.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-daemon/tests/assist.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: tell why an expert can't run (R4.1-R4.3, R4.5). Read design D9.
  - Steps:
    1. `GET /api/experts/availability`, all rules of D9: matrix source `orca` or `agents-only` alone may say `not-installed`; `claude auth status --json` with 30 s kill limit; anything unreadable is `unknown`.
    2. Cache on injected `Clock`: `ok` 5 min, others never kept. Parallel reads share one process. Successful draft stores `ok`, signed-out draft drops it.
    3. Register `On::Ui` with parity exemption: task 5 opens it. Never called by `GET /api/project`, no timer.
  - Tests: `pernix-api`: stale matrix gives `unknown`; `signed-out` is read again; `ok` kept until clock passes 5 min.
  - Gate: Rust gate, `pernix-store` (`--test assist`), `pernix-api` (`--lib`), `pernix-daemon` (`--test assist --test nospawn`), `pernix-cli` (`--test parity`).

- [x] 5 CLI: rename, draft, availability in list and show
  - Deps: 4
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/expert.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/http.rs, crates/pernix-cli/src/project.rs, crates/pernix-cli/src/run.rs, crates/pernix-cli/tests/expert.rs, crates/pernix-cli/tests/parity.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/assist.rs, crates/pernix-daemon/tests/assist.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: CLI does what Settings does (G4, R5.1-R5.4, R3.12). Read design "CLI", D6, D9.
  - Steps:
    1. Both routes become `On::Both`, parity exemptions go, forms added. Draft refuses others with 403 and approved text of D6. `PERNIX_EXPERT_RUN` guard refuses draft.
    2. `expert edit <name> --name <new>`: own args with `ExpertWrite` flattened, `add` unchanged. Two fields may not share clap id `name`.
    3. `expert draft "<prompt>" [--json]`, `-` reads stdin: random `form`, skips blank lines, no read timeout. Text: one labelled line per field, instructions last. Error lines use approved Appendix B texts, exit not 0. Saves nothing.
    4. `list` and `show`: text `(can't run: claude is signed out)` or `(can't run: <agent> is not installed)`. `--json`: `availability: {state, reason}` per expert. Remove `installed()`. Failed availability read: `unknown`, no mark, exit 0.
  - Tests: `expert.rs`: rename; draft text and JSON; list and show with signed-out. Daemon: item agent gets 403.
  - Gate: Rust gate, `pernix-cli` (`--lib --test expert --test parity`), `pernix-api` (`--lib`), `pernix-daemon` (`--test assist --test routes`).

- [x] 6 Web shared parts: dialog options, avatar in lists, discard text
  - Deps: 1
  - Files: web/src/ui/Dialog.tsx, web/src/ui/BottomSheet.tsx, web/src/ui/Overlay.tsx, web/src/ui/ui.css, web/src/ui/Select.tsx, web/src/ui/Menu.tsx, web/src/ui/controls.css, web/src/ui/guard.tsx, web/src/ui/ui.test.tsx, web/src/ui/controls.test.tsx, web/src/assign/matrix.ts, web/src/item/ExpertChats.tsx, web/src/item/expert-chats.css, web/e2e/expert-chats.spec.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: options that form and expert chat share (R2.6, R6.2, R6.3). Read design D12, "Web".
  - Steps:
    1. `Dialog`, `BottomSheet`, `Overlay`: `contentHeight?: boolean`, `initialFocus?: "close"`. Component focuses its own Close button in place of `startTarget`.
    2. Expert chat uses both. Remove its `:has(.px-xc__talk)` rules and document-wide Close query. Same look and focus: compare before and after pictures, light, dark, phone.
    3. `SelectOption.avatar` reaches `Menu` item, which shows `Avatar` before label. Agent options in `matrix.ts` set it.
    4. `useLeaveGuard` and `Discard`: body text as parameter, default unchanged.
  - Tests: `ui.test.tsx`: Close focused with option. `controls.test.tsx`: item shows avatar. `expert-chats.spec.ts`: existing cases stay green.
  - Gate: Web gate (vitest `src/ui/ui.test.tsx src/ui/controls.test.tsx`; Playwright `expert-chats.spec.ts pickers.spec.ts form-guard.spec.ts`).

- [x] 7 Web: Experts group in Settings
  - Deps: 2, 6
  - Files: web/src/system/Experts.tsx, web/src/system/Experts.test.tsx, web/src/system/experts.css, web/src/system/SettingsPage.tsx, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/experts.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: see and remove experts (R1.1-R1.7, R2.4, R4.1-R4.5). Read design D9-D11, D14, P1, "New texts"; Appendix B screen 1. Pictures `P1-*` on item (`pernix item show it_ca183094ec --json`, attachments).
  - Steps:
    1. Group with `Group`, `Line`, "Applies to" `Select` of projects by name, first chosen. Loading skeletons, empty text, load error with Retry, live updates through `useProject`.
    2. Row: name, agent with logo, model, "Added by" from `added` with reason. Phone: Edit and Remove under text.
    3. Mark per All tasks text, colours of D14, own class. Read availability on mount with at least one expert, when tab gets visible, on Retry. Rows show at once. `unknown` or failed read: no mark. Marked rows stay editable and removable.
    4. Remove asks with approved text. Not writable: New expert, Edit, Remove disabled with reason. New expert and Edit call one open handler that task 8 fills.
    5. Fake server: experts, both expert routes, project commands add, edit, remove.
  - Tests: vitest: creator kept after edit; both mark texts; no mark on `unknown`. Playwright: list, empty, remove, mark gone after tab returns, axe, desktop and phone.
  - Gate: Web gate (vitest `src/system/Experts.test.tsx`; Playwright `experts.spec.ts settings.spec.ts`).

- [x] 8 Web: New and Edit expert form by hand
  - Deps: 7
  - Files: web/src/system/ExpertForm.tsx, web/src/system/expertForm.ts, web/src/system/expertForm.test.ts, web/src/system/Experts.tsx, web/src/system/experts.css, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/experts.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Isolation: worktree
  - Purpose: create and edit without any AI (R2.1-R2.7). Read design D8, D12, D14, P3, "Error handling"; Appendix B screen 2. Picture `P3-edit-phone.png` on item.
  - Steps:
    1. `expertForm.ts`, pure: each field `{value, mine}`, rules of D8 complete, with function that applies a draft and tells whether any value differs.
    2. `ExpertForm.tsx`, loaded on click: Name, "Ask it about" (one line that grows, line breaks become spaces), Instructions, `MatrixPickers` with expert agents only. Phone: Agent on own line, sheet with `contentHeight`.
    3. Create sends `add-expert`, Save sends `edit-expert` with name. Refusal shows at its field, input stays. Expert removed elsewhere, clash, offline: message, input stays.
    4. Unsaved input: Discard dialog with expert text. Edit has no prompt box and opens with focus in Name.
  - Tests: `expertForm.test.ts`: untouched preset written, typed field kept, second fill-in, nothing to write, picked model gets no impossible effort. Playwright: create, edit with rename, name taken, discard, axe.
  - Gate: Web gate (vitest `src/system/expertForm.test.ts`; Playwright `experts.spec.ts`).

- [x] 9 Web: prompt box, then compare every design picture
  - Deps: 3, 8
  - Files: web/src/system/ExpertForm.tsx, web/src/system/expertForm.ts, web/src/system/expertForm.test.ts, web/src/system/Experts.tsx, web/src/system/experts.css, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/experts.spec.ts, web/scripts/size-limits.mjs
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: AI fills form, person saves (R3.1, R3.4-R3.10, R3.14, R3.15). Opus: abort, focus and late replies interact, and picture comparison needs judgement.
  - Read: design D3, D4, D8, D14, P1-P3, "New texts", "Error handling"; Appendix B screen 2.
  - Steps:
    1. Prompt box above fields, New expert only. Fill in posts `{prompt, form}`, `form` random per opened form, reads stream, skips blank lines. Disabled while description is empty.
    2. While open: "Filling in…" plus Stop. Stop is a clear button, visibly different from "Filling in…", which reads as status and not as a button. Same on phone and in dark. Fields stay usable.
    3. Stop and form close abort request and drop a late reply. Focus goes to Stop, then back to Fill in.
    4. Reply goes through `expertForm.ts`, state read at reply time. Nothing differs: "Nothing changed. What you entered stays." Every error shows its approved text, prompt and fields stay, retry works. Stream ends without a line: connection-lost text.
    5. Compare all pictures of design P1, P2, P3, each at desktop light, desktop dark and phone, side by side with own screenshots. Fix every difference. Pictures attached to item are six; for others compare with approved screens 1 and 2 on it_5d43fb0b0c and design text.
  - Tests: Playwright: fill in, typed field kept during run, Stop aborts request, close aborts request, nothing changed, one error table over four causes and lost connection, axe while filling.
  - Acceptance: `worker_done` lists each picture and width with result, before review starts.
  - Gate: Web gate (vitest `src/system/expertForm.test.ts src/system/Experts.test.tsx`; Playwright `experts.spec.ts settings.spec.ts axe.spec.ts`).

## Changelog

- 2026-12-26: first draft. Foreman points folded: proof first and alone, display names in row marks, Stop different from "Filling in…".
