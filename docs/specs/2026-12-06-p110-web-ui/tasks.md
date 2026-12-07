---
status: approved
createdAt: 2026-12-07T05:04:11Z
updatedAt: 2026-12-07T15:29:44Z
approvedAt: 2026-12-07T05:06:43Z
completedAt: 2026-12-07T15:29:44Z
---

# Tasks: P110 web UI requests (links, docs dialog, markdown, notes "+", board height)

**Spec ID:** 2026-12-06-p110-web-ui
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar: see the orca-spec-workflow tasks template. Checkboxes = plan notation, never ticked.

Shape (foreman ruling, design gate 2026-12-07): five PRs, each merges alone.
  P1 = 1.1 impl -> 1.2 integration      (R5, R6; C12, C13)
  P2 = 2.1 impl -> 2.2 integration      (R3; C10)
  P4 = 4.1 impl -> 4.2 integration      (R2, R1.4 tooltip; C5, C7, C8 paths)
  P3 = 3.1 impl -> 3.2 integration      (R4; C11)          after P2
  P5 = 5.1 daemon -> 5.2 web -> 5.3 integration (R1; C1-C4, C6, C8 handles, C9)   last
Roots 1.1, 2.1, 4.1 run in parallel (disjoint Files). Integration tasks chain 1.2 -> 2.2 -> 4.2 -> 3.2 because
every one edits web/scripts/check-size.mjs and its test pins; the chain is cheap and only orders cap edits.
Same-file pairs ordered by Deps: check-size.mjs / check-size.test.mjs (all integrations); e2e a11y, docs-lazy,
review-safety specs (1.1, 3.1); annotate/AnnotateView.tsx (1.1, 5.2); ui/MarkdownHtml.tsx (2.1, 5.2);
docs/DocsTab.tsx (3.1, 5.2); web/e2e/fake/fixtures.ts (2.1, 5.2).

Branch rule B (binding; coordinator and every worker):
- Every task runs Isolation: worktree. PR branch names: p110-p1, p110-p2, p110-p3, p110-p4, p110-p5.
- First task of a PR (1.1, 2.1, 3.1, 4.1, 5.1): `git fetch origin main`, then `git switch -c <branch> origin/main`
  in the fresh child worktree. Exception 5.1: if `git cat-file -e origin/main:web/src/ui/copy.ts` fails (P4 not
  merged yet), cut p110-p5 from `p110-p4` instead and state "stacked on p110-p4" in worker_done.
- Later tasks of the same PR: `git switch <branch>` (the earlier worktree is already removed by C).
- Coordinator: for this DAG do NOT merge a child branch into the spec branch; the PR branch is the deliverable.
  After impl-done, `dispose-worker.sh rm-worktree` so the branch is free for the next task. Verifiers read
  `git diff origin/main...<branch>` read-only. No worker pushes; C pushes and opens the PR after its integration
  task is approved.

Safety block S (binding; every task obeys it verbatim):
LIVE ORCA FORBIDDEN: never call the real orca, claude, agy or opencode, never the live Orca socket or the running
pernixd or its socket, never the Pernix data dir in the home folder, ~/.claude, ~/.local/bin, ~/Library/LaunchAgents,
human repos, ~/.gitconfig, gh auth or SSH keys; never a real service manager (tripwire crates/pernix-svc/tests/
tripwire.rs green); live-built (PERNIX_LIVE_SVC=1) binaries only ever run --version; fakes only (FakeRuntime /
fake-orca, e2e fake daemon); scratch HOME and scratch data dirs; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR`
and one `unset` line per ORCA_* name (no zsh pattern expansion); listeners on loopback ephemeral ports only. gh: none
(no push, tag, release, PR, workflow run or rerun). No-writes-outside rule: no write, move or delete outside this
worktree and the worker's own mktemp scratch dir; wrappers/shims only in that scratch dir; check a target is not a
symlink before writing; never touch ~/.cache/node/corepack or ~/Library/Caches. Playwright headless only, browsers via
`pnpm run e2e:install` into web/.cache (inside the worktree); never a visible window, the human's browser or the
desktop. Rust: `export PATH="$HOME/.cargo/bin:$PATH"`; the spec's shared CARGO_TARGET_DIR: `cargo clean -p <member>`
for each member a gate builds before the gate; after `cargo clean -p pernix-orca` run `cargo build -p pernix-orca
--features fake --bin fake-orca`; after `cargo clean -p pernix-store` or `-p pernix-cli` run `cargo build -p
pernix-store --features fake --bins` and `cargo build -p pernix-cli --bin pernix` before daemon tests; a failure in
code you did not touch: clean those members and rerun once before reporting. Before every commit touching Rust:
`cargo fmt --all`, then `cargo fmt --all --check` exits 0. Every gate under a hard timeout and `caffeinate -i -s`;
`pmset -g batt` per evidence job; stop and ask below 30 % battery or 8 GiB free disk. pnpm only, never npm/npx or
package-lock.json: `export pnpm_config_store_dir=<scratch>/pnpm-store`, `export pnpm_config_cache_dir=<scratch>/
pnpm-cache`, `export pnpm_config_verify_deps_before_run=false`; corepack's shim is broken: run `node
~/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs <args>` with node 22 (`node --version` v22.x), read-only use of
that file. No new dependency, action or tool without asking. Size: entry (`ENTRY_BUDGET` in check-size.mjs) never
edited; never add a static import or preload path to the entry graph (router.ts, routes.ts, board, shell,
text/history.ts and what they import eagerly) without asking C with numbers; if the entry total grows past
`ENTRY_BUDGET`, stop and ask with before/after numbers. Never trim a feature for size. Route/group caps: raised only
in integration tasks, to measured size, one log line each in check-size.mjs plus pins in check-size.test.mjs.
Generated web/src/api/*.ts: commit normally, at most 8 new files per commit; hook blocks -> human-approved
[comment-verbosity-ok] token; refused -> stop and ask. Timing-dependent tests only for a high-value signal; tooltip
hide asserted by state with fake timers. UI text never names internal state (no "socket", "fallback", "Orca",
method names). Commits on the PR branch (rule B), no push, no co-author line. No real user name, home path, private
repo name or token-shaped literal in committed files. Cleanup before worker_done: delete your scratch dir, web/dist,
web/.cache browsers you installed only if outside the worktree's ignore rules, and any temp/build dirs; `git status`
clean. Scratch removal: `rm -rf` on the literal printed path in its own command, never a variable or command
substitution, never chained with a commit or worker_done. Questions via `orca orchestration ask`, never
AskUserQuestion. No subagents or helper workers.

Web gate W (impl tasks; in web/): pnpm install --frozen-lockfile; typecheck; lint; test; `pnpm exec vite build`
(measure only; check-size failures here are expected and logged for the integration task, not fixed);
`pnpm run e2e:install`; `pnpm run e2e -- <the specs this task adds or edits>`. Delete web/dist afterwards.
Full local gate G (integration tasks): every CI job whose inputs the branch diff vs origin/main touches, run as
.github/workflows/build.yml writes it: `web` job always (install, typecheck, lint, test, build incl. check-size,
e2e:install, full e2e); `embed` job always (pnpm --dir web build, PERNIX_WEB=require cargo build -p pernix-daemon
--example web_host, cargo build -p pernix-cli --bin pernix, fake-orca, fake-gh, e2e:daemon); `check` job node tests
and `node scripts/build.mjs --check` (skip apt and install.sh lines; note them as CI-only); `cargo` job (fmt, the
five clippy lines, cargo test --workspace --all-features --locked, cargo test -p pernix-model -p pernix-orca
--locked) only when the diff touches crates/ or Cargo.*. Record per step: command, exit code, last lines.
-->

- [ ] 1.1 P1 impl: board fills the page height + note "+" on selection
  - Files: web/src/board/board.css, web/src/annotate/Selection.tsx, web/src/annotate/annotate.css, web/src/annotate/AnnotateView.tsx, web/src/annotate/selection.test.tsx, web/e2e/board-height.spec.ts, web/e2e/note-plus.spec.ts, web/e2e/annotate.spec.ts, web/e2e/annotate-delete.spec.ts, web/e2e/a11y.spec.ts, web/e2e/docs-lazy.spec.ts, web/e2e/review-safety.spec.ts, web/e2e/perf.spec.ts
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: R5 + R6 (design C12, C13). Branch p110-p1 from origin/main (rule B).
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim.
  - Read: design.md C12, C13, Testing "P1"; requirements R5, R6.
  - Steps:
    - `board/board.css`: add the five C13 rules inside the existing `@media (min-width: 640px)`; remove `.px-col` `max-height: calc(100vh - 160px)` and `.px-board__cols` `align-items: flex-start` as C13 says. board.css is entry CSS: record entry total before/after (`pnpm exec vite build` then `node scripts/check-size.mjs`); past `ENTRY_BUDGET` -> stop and ask (S).
    - `annotate/Selection.tsx`: replace `SelectionBar` with `AddPlus` per C12 (position from last client rect of the DOM selection, else last rect of the `range.end` unit; `IconButton icon="plus" variant="ghost"`, size `sm` desktop / `touch` mobile, label `Add note on ${linesText(start,end).toLowerCase()}`, placed in DOM right after the doc body; hidden when `range` null; recompute on range change and container resize; not rendered read-only). Keep `useSelection`, `gutterKey`, `linesText`, `ADD_NOTE` and perf mark `pernix:selection-bar`.
    - `annotate/AnnotateView.tsx`: render `AddPlus` where `SelectionBar` was; doc container `position: relative`. No other change.
    - `annotate/annotate.css`: drop `.px-selbar*`, add `.px-addplus { position: absolute; color: var(--ink-2) }`.
  - Unit (`selection.test.tsx`): AddPlus shows on range, hides on null, accessible name "Add note on lines a-b", not rendered read-only, gutter Enter still adds.
  - E2E (new `board-height.spec.ts`, `note-plus.spec.ts`; existing specs edited only where they assert the old bar): Testing "P1" in design.md (1280×800 one card per column: column bottom within page padding of viewport bottom, `scrollHeight === innerHeight`, overflowing column scrolls its list only, horizontal scrollbar at viewport bottom; list/empty/no-match layouts unchanged; drag-select -> one `button[aria-label^="Add note on"]`, no `.px-selbar`; Escape hides; 375 px -> 44 px target; Tab from range reaches "+").
  - Gates: web gate W.
  - Done: one commit on p110-p1; worker_done body = SHA, entry before/after, measured route/group sizes that exceed caps (for 1.2).

- [ ] 1.2 P1 integration: merge origin/main, size caps, full gate
  - Deps: 1.1
  - Files: web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: p110-p1 ready for review, merges alone.
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim.
  - Steps: `git switch p110-p1`; `git fetch origin main`; `git merge origin/main` (no rebase; conflicts only in this PR's files, resolved keeping both sides' intent; any other conflict -> ask). Build; raise every exceeded route/group cap to measured size with one log line `docs/specs/2026-12-06-p110-web-ui P1 (board height, note "+"): <name> a -> b` and update pins in check-size.test.mjs. Entry over `ENTRY_BUDGET` -> stop and ask (S). Run full local gate G.
  - Done: gate G green; branch clean; worker_done body = head SHA, gate G record, size log lines.

- [ ] 2.1 P2 impl: shared markdown stylesheet
  - Files: web/src/ui/markdown.css, web/src/ui/MarkdownHtml.tsx, web/src/item/item.css, web/src/threads/threads.css, web/e2e/fixtures/markdown-all.md, web/e2e/fixtures/markdown-all.html, web/e2e/fake/fixtures.ts, web/e2e/markdown.spec.ts, crates/pernix-api/tests/markdown_fixture.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: R3.1-R3.3, R3.5-R3.7 (design C10, D1). Branch p110-p2 from origin/main (rule B).
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim.
  - Read: design.md C10, Testing "P2"; requirements F1, F3, R3.
  - Steps:
    - New `ui/markdown.css` with every C10 rule (tokens only, no new tokens); `import "./markdown.css"` at top of `ui/MarkdownHtml.tsx` (MarkdownHtml is not in the entry graph; confirm with build output that no entry file changes, else stop and ask).
    - Move all `.px-md` rules out of `item/item.css` into markdown.css (extend per C10). `threads/threads.css` keeps only post overrides (`.px-post .px-md …`) that do not redefine base rules.
    - Fixture: `web/e2e/fixtures/markdown-all.md` with every R3.2 construct (h1-h6, paragraphs, 3-level mixed nested lists, task list, aligned table wider than 375 px, fenced code with info string, inline code, block quote, link, image of an attachment, hr, footnote, `~~del~~`). `markdown-all.html` = exact daemon output: new `crates/pernix-api/tests/markdown_fixture.rs` asserts `pernix_api::markdown::render(md, Mode { lines: true, .. })` equals the pinned html (write the html from the renderer once; the test then pins it). No change to `crates/pernix-api/src/`.
    - `e2e/fake/fixtures.ts`: serve the pinned html as a doc attachment, a thread post body and the project charter (existing fixture shapes only).
  - E2E (`markdown.spec.ts`): Testing "P2" in design.md (computed list-style-type per level, task item no bullet, `th` background, `pre` white-space `pre` and overflow-x auto, inline code background, `html` `scrollWidth <= clientWidth` at 375 and 1280 px; same computed styles in Docs, a thread post and the project charter).
  - Gates: web gate W; `cargo fmt --all --check`; `cargo test -p pernix-api --test markdown_fixture --locked`.
  - Done: one commit on p110-p2; worker_done body = SHA, measured sizes over cap (for 2.2).

- [ ] 2.2 P2 integration: merge origin/main, size caps, full gate
  - Deps: 2.1, 1.2
  - Files: web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: p110-p2 ready for review, merges alone.
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim.
  - Steps: as task 1.2 on branch p110-p2, log prefix `docs/specs/2026-12-06-p110-web-ui P2 (markdown stylesheet)`. Gate G includes the cargo job (diff touches crates/).
  - Done: gate G green; branch clean; worker_done body = head SHA, gate G record, size log lines.

- [ ] 4.1 P4 impl: path links + "Copied" tooltip
  - Files: web/src/ui/copy.ts, web/src/ui/copy.test.ts, web/src/ui/PathLink.tsx, web/src/ui/PathLink.test.tsx, web/src/ui/link.css, web/src/assign/AssignTab.tsx, web/src/project/Context.tsx, web/src/item/changes.tsx, web/src/reports/RunTable.tsx, web/e2e/path-links.spec.ts
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: R2, R1.4 tooltip primitive (design C5, C7, C8 rows marked P4). Branch p110-p4 from origin/main (rule B).
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim.
  - Read: design.md C5, C7, C8, Testing "P4"; requirements R2.
  - Steps:
    - `ui/copy.ts`: `copyWithTip(anchor, text)`, `COPIED = "Copied"`, `COPY_FAILED = "Copy failed"`, one lazily created `div.px-tip` + one `role="status" aria-live="polite"` sr-only node on `document.body`, placement above anchor (below when no room), restart not stack, one 1500 ms timer, reduced-motion no fade. CSS (`.px-tip`, `.px-tip--on`, keyframes, `.px-link`, `.px-link--mono`) in new `ui/link.css`, imported by copy.ts and PathLink.tsx only (never from entry modules).
    - `ui/PathLink.tsx`: button per C7 (`aria-label="Copy path <p>"`, click `copyWithTip`).
    - Sites (C8, P4 rows only): AssignTab Worktree kv, project Context path, changes.tsx PR file `h3`, RunTable case cell when the string contains `/`. Asset paths stay in-app links (R2.1); confirm existing attachment/doc links already route in-app, no change.
  - Unit: `copy.test.ts` (Copied, Copy failed on rejected writeText, restart not stack, reduced-motion, live region text, hide by fake timers); `PathLink.test.tsx` (name, visible text, click copies exact path).
  - E2E (`path-links.spec.ts`): Testing "P4" in design.md (clipboard permission on the fake origin, exact path, "Copied" visible then gone via Playwright fake clock, Enter and Space, focus ring visible).
  - Gates: web gate W.
  - Done: one commit on p110-p4; worker_done body = SHA, measured sizes over cap (for 4.2).

- [ ] 4.2 P4 integration: merge origin/main, size caps, full gate
  - Deps: 4.1, 2.2
  - Files: web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: p110-p4 ready for review, merges alone.
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim.
  - Steps: as task 1.2 on branch p110-p4, log prefix `docs/specs/2026-12-06-p110-web-ui P4 (path links, Copied tooltip)`.
  - Done: gate G green; branch clean; worker_done body = head SHA, gate G record, size log lines.

- [ ] 3.1 P3 impl: Docs dialog
  - Deps: 2.2, 1.1
  - Files: web/src/item/ItemPage.tsx, web/src/docs/DocsTab.tsx, web/src/docs/docs.css, web/src/docs/docs.test.tsx, web/src/router.ts, web/src/router.test.ts, web/src/ui/Dialog.tsx, web/src/ui/Overlay.tsx, web/src/ui/BottomSheet.tsx, web/src/ui/ui.css, web/src/ui/ui.test.tsx, web/e2e/docs-dialog.spec.ts, web/e2e/docs.spec.ts, web/e2e/docs-lazy.spec.ts, web/e2e/a11y.spec.ts, web/e2e/axe.spec.ts, web/e2e/review-safety.spec.ts, web/e2e/routes.spec.ts, web/e2e/confirm.spec.ts
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: R4 + R3.4 regression (design C11, D4, D5, RL5). Branch p110-p3 from origin/main (rule B; does not need P2 code).
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim.
  - Read: design.md C11, Testing "P3"; requirements R4, F2, F9.
  - Steps:
    - `item/ItemPage.tsx`: `tab === "docs"` renders Overview main plus `<Panel of={docs} … key="docs" />` after the cols; no new import; tab bar unchanged, "Docs" active while open.
    - `docs/DocsTab.tsx`: wrap `section.px-docs` in `<Overlay size="lg" title={docLabel(doc)} onClose={close}>`; close per C11 (`history.state?.from === base ? history.back() : navigate(base, { replace: true })`); doc switch `navigate(…, { replace: true })`; body click and "Request changes" unchanged.
    - `router.ts` `navigate`: push writes `{ px: true, from: <path+search> }`, replace writes `{ ...history.state, px: true }`. router.ts is entry: record entry before/after; past `ENTRY_BUDGET` -> stop and ask (S).
    - `ui/Dialog.tsx`: size union adds `"lg"`; focus restore fallback opener -> `#main h1[tabindex="-1"]` -> `#main`. `ui/Overlay.tsx`: size prop widened; `lg` on BottomSheet passes `.px-sheet--full`. `ui/ui.css`: `.px-dialog--lg { width: min(960px, 100%); height: min(100%, 90vh) }`, `.px-sheet--full` (ui.css is entry CSS: same budget rule).
  - Unit: DocsTab close logic (four cases in design Testing "Unit"), router push stamps `from` and replace keeps it, Dialog `lg` class and focus fallback.
  - E2E (`docs-dialog.spec.ts`; existing specs edited only where they assert the Docs page layout): Testing "P3" in design.md, including frontmatter doc shows no `status:` text (R3.4), 375 px bottom sheet, axe clean.
  - Gates: web gate W.
  - Done: one commit on p110-p3; worker_done body = SHA, entry before/after, measured sizes over cap (for 3.2).

- [ ] 3.2 P3 integration: merge origin/main, size caps, full gate
  - Deps: 3.1, 4.2
  - Files: web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: p110-p3 ready for review, merges alone.
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim.
  - Steps: as task 1.2 on branch p110-p3, log prefix `docs/specs/2026-12-06-p110-web-ui P3 (docs dialog)`.
  - Done: gate G green; branch clean; worker_done body = head SHA, gate G record, size log lines.

- [ ] 5.1 P5 daemon: `terminal.focus` write, fake, route, wire type
  - Deps: 3.2
  - Files: crates/pernix-orca/src/focus.rs, crates/pernix-orca/src/client.rs, crates/pernix-orca/src/lib.rs, crates/pernix-orca/src/fake/server.rs, crates/pernix-orca/src/fake/mod.rs, crates/pernix-orca/tests/fake.rs, crates/pernix-model/src/wire.rs, web/src/api/FocusTerminal.ts, crates/pernix-api/src/routes.rs, crates/pernix-api/src/lib.rs, crates/pernix-daemon/tests/routes.rs, crates/pernix-cli/tests/parity.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: R1.3, R1.6-R1.8 (design C1, C2, C3, Data Models, RL4). Branch p110-p5 per rule B (stack on p110-p4 if P4 not on origin/main).
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim. Tests use FakeRuntime only; never the real Orca socket.
  - Read: design.md C1, C2, C3, Data Models, Error Handling 1-4, Testing "Unit"/"Integration"; requirements R1, RL4, F6, F7.
  - Steps:
    - `pernix-orca`: new `focus.rs` (`FOCUS = "terminal.focus"`, `Focus::new(&Config)`, `focus(&mut self, handle)`: `valid_handle` else `NotAllowed` and nothing sent; params `{"navigation":"host"}` + `("terminal", handle)`; deadline `Timeouts.socket`). `client.rs`: split `call_inner` so the name comes from the caller; `call` passes `method.socket_name()`, new `pub(crate) fn write(&mut self, name: &'static str, …)`. `Method` table and `method.rs` tests untouched. Export from `lib.rs`.
    - Fake (`fake/server.rs`, `fake/mod.rs`): before `Method::from_name`, `FOCUS` -> ok `{}` when the handle is in the `terminal.list` fixture, else `terminal_not_found`; `FakeRuntime::focus_error(code)` one-shot; recorded in `calls()`.
    - `wire.rs`: `FocusTerminal { handle: Handle }` per Data Models; `cargo xtask gen-ts` -> only new `web/src/api/FocusTerminal.ts` (any other generated diff: revert and ask).
    - `routes.rs`: `r("POST", "/api/terminal/focus", On::Ui)`, `focus_terminal` per C3 (parse body first, 204 / 503 `unavailable` `orca`, one log line per failure with `ErrorKind`); no `human_only` guard (Q1). `lib.rs`: `App.focus: Arc<Mutex<Focus>>` from `Parts.orca`. `nospawn.rs` must stay green, unedited.
    - `parity.rs` `UI_ONLY` gains `("POST", "/api/terminal/focus", "UI-only terminal focus (p110 RL4)")` (array length +1).
  - Tests: `pernix-orca` unit `focus_request_line` (exact bytes), `focus_invalid_handle_sends_nothing`, `focus_remote_error_maps`, `focus_retry_on_runtime_change`; fake tests in `tests/fake.rs`; `pernix-daemon/tests/routes.rs`: 204 + one `terminal.focus` call with exact params; CLI listener -> not-found, zero calls; no cookie -> 401, zero calls; bad handle -> 400, zero calls; fake down -> 503.
  - Gates: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`; `cargo clippy -p pernix-orca --lib --locked -- -D warnings`; `cargo test -p pernix-orca -p pernix-model -p pernix-api -p pernix-cli --all-features --locked`; `cargo test -p pernix-daemon --all-features --locked` (fake-orca rebuilt per S); web `pnpm run typecheck`.
  - Done: one commit on p110-p5 (1 generated file); worker_done body = SHA, branch base (origin/main or stacked on p110-p4).

- [ ] 5.2 P5 web: TermLink, Who, markdown handle upgrade, sites
  - Deps: 5.1
  - Files: web/src/client/terminal.ts, web/src/ui/TermLink.tsx, web/src/ui/TermLink.test.tsx, web/src/ui/Who.tsx, web/src/ui/Who.test.tsx, web/src/ui/MarkdownHtml.tsx, web/src/ui/controls.test.tsx, web/src/docs/DocsTab.tsx, web/src/assign/AssignTab.tsx, web/src/threads/Post.tsx, web/src/item/HistoryList.tsx, web/src/annotate/NotesPanel.tsx, web/src/annotate/AnnotateView.tsx, web/src/project/History.tsx, web/src/project/ProjectPage.tsx, web/src/project/Rulings.tsx, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/term-links.spec.ts
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: R1.1-R1.5 web side (design C4, C6, C8 rows marked P5, C9). Branch p110-p5 (rule B).
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim.
  - Read: design.md C4, C6, C8, C9, Testing "P5"; requirements R1, D3.
  - Steps:
    - `client/terminal.ts` `focusTerminal(handle)` per C4 (never throws).
    - `ui/TermLink.tsx` per C6: button `px-link px-link--mono`, `aria-label="Focus terminal <h>"`; click focus, on false `copyWithTip(el, h)`; exports `TERM_RE` and `onTermClick(root)`. Uses `ui/copy.ts` and `ui/link.css` from P4.
    - `ui/Who.tsx`: prefix text from `actorText` / `whoText` minus trailing handle, then `<TermLink>`; string functions in `text/history.ts` and `project/text.ts` unchanged (entry).
    - Sites (C8 P5 rows only): AssignTab Handle kv, `threads/Post.tsx` meta, `item/HistoryList.tsx`, `annotate/NotesPanel.tsx:78`, `annotate/AnnotateView.tsx:280`, project History (`HISTORY_TEXT.who` -> component), `project/Rulings.tsx`. Other `actorText` callers stay text.
    - `ui/MarkdownHtml.tsx` (C9): `useLayoutEffect([html])` wraps `code:not(pre code)` whose text matches `TERM_RE` in the TermLink button; one delegated click listener. `docs/DocsTab.tsx` body-click guard `closest("a")` -> `closest("a, button")`.
    - `e2e/fake/server.ts`: `POST /api/terminal/focus` -> 204 or scripted 503; `fixtures.ts`: a post with an inline-code handle.
  - Unit: `TermLink.test.tsx` (ok -> no tip; fail -> clipboard + tip; aria-label), `Who.test.tsx` (agent, foreman, human, system), MarkdownHtml upgrade (exact match only, `pre code` skipped, prose `term_…` untouched).
  - E2E (`term-links.spec.ts`): Testing "P5" in design.md; no UI text names Orca or the failure.
  - Gates: web gate W.
  - Done: one commit on p110-p5; worker_done body = SHA, measured sizes over cap (for 5.3).

- [ ] 5.3 P5 integration: merge origin/main, size caps, full gate
  - Deps: 5.2
  - Files: web/scripts/check-size.mjs, web/scripts/check-size.test.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: p110-p5 ready for review, merges alone once P4 is on main.
  - Safety: Safety block S and branch rule B in docs/specs/2026-12-06-p110-web-ui/tasks.md (header comment) apply verbatim.
  - Steps: as task 1.2 on branch p110-p5, log prefix `docs/specs/2026-12-06-p110-web-ui P5 (terminal focus links)`. If stacked on p110-p4 and P4 is now on origin/main, the merge drops the stack; if P4 is still unmerged, keep the stack and say so. Gate G includes the cargo job.
  - Done: gate G green; branch clean; worker_done body = head SHA, base (origin/main or stacked), gate G record, size log lines.
