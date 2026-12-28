---
status: approved
createdAt: 2026-12-24T15:30:00Z
updatedAt: 2026-12-28T13:18:41Z
approvedAt: 2026-12-24T16:00:00Z
completedAt: 2026-12-24T19:44:56Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Keyboard shortcuts for New item and the nav, configurable in Settings

**Spec ID:** 2026-12-24-keyboard-shortcuts
**Requirements:** [requirements.md](./requirements.md) (approved, R1-R6)
**Design:** [design.md](./design.md) (approved, D1-D7)
**Item:** it_6854bc2ffe

## DAG shape

```
1 ──> 2 ──> 3
```

- Serial, one worker live, all in the spec checkout. Parts are small, every task builds on the one before.
- One PR for the whole spec, opened by the coordinator. No release, version bump or tag.
- Manual per-browser key list (design "Manual checks per browser") goes to the human on a thread after the merge. No task runs it.

Owners of files:

| File | Written by |
| --- | --- |
| `web/src/shell/keys.ts`, `web/src/shell/keys.test.ts`, `web/src/ui/media.ts`, `web/src/ui/NavItem.tsx`, `web/src/shell/Shell.tsx`, `web/src/shell/TopBar.tsx`, `web/src/shell/TabBar.tsx`, `web/src/shell/MobileHeader.tsx`, `web/src/board/BoardPage.tsx`, `web/src/shell/shell.css`, `web/src/shell/shell.test.tsx` | 1 only |
| `web/src/system/Shortcuts.tsx`, `web/src/system/Shortcuts.test.tsx`, `web/src/system/SettingsPage.tsx` | 2 only |
| `web/scripts/size-limits.mjs` | 3 only |

Never touched (parallel items it_12c8ad0693, it_c3a8ee8fee): `web/src/ui/Dialog.tsx`, `web/src/board/board.css`, `web/src/item/`.

### Deviations from design.md

Reviewer: not findings.

- **V1.** Design "Overlap" says whoever lands second rebases. Foreman note: whoever lands second merges `origin/main` in, never rebase (repo rule). Tasks follow the note.

## All tasks

### Rules

- Read first: requirements and design sections the task names, this section, STANDARDS block of your dispatch.
- Build only what the task says. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess.
- Write only files in Files. Compiler or failing test names another file -> ask first.
- Web only. Must not touch: `crates/`, `web/src/api/`, `web/src/ui/tokens.css`, `web/package.json`, files in "Never touched" above.
- No new dependency. No new import in the entry static graph and no new entry preload path beyond `src/shell/keys.ts` (ruled, design Q1). Any other -> ask coordinator with numbers.
- `web/scripts/size-limits.mjs`: task 3 only, and every line change asked of the coordinator first with numbers.
- Only the tests the task names (ruling pe_1ddfadf6eb). No wall clock, sleep or fixed timeout: the 500 ms hold uses `vi.useFakeTimers()`. Each edited expectation follows from a rule in the task, never to hide a failure.
- Browser tests: no one-shot `boundingBox` or scroll read after a click or layout change: read inside `expect.poll` or `toPass`.
- Branch behind `origin/main`: `git merge origin/main`, never rebase. Conflict -> stop and ask.
- Find code by symbol name. Line numbers in the docs move.
- Never call real `orca` (except `orca orchestration` mail), `claude`, `agy`, `opencode`. Never touch installed `pernixd`, its login service or data. Never `gh auth`. Listeners on loopback only.
- Committed text: no real user name, home path, private repo name or token-shaped text.
- Headless only: no desktop, browser extension or permission dialog.
- Quoted heredocs only (`<<'EOF'`). Commit on your branch, small plain messages, no co-author line. Add files by name, never `git add -A`. No push, PR, rebase, tag, CI rerun.
- Scratch: one dir from `mktemp -d`. Delete at the end with `rm -rf` on its literal printed absolute path, in its own command.
- Heavy commands (build, vitest, Playwright, cargo) one at a time under `nice -n 15`, at most 4 jobs: vitest and Playwright `--workers=2`.
- Every long command as `caffeinate -i -s timeout 1800 <command>`. Record `pmset -g batt` per run: below 30 % -> ask. Free disk below 8 GiB -> ask.
- Verifier: claude-opus-5-5, medium. Runs typecheck and the task's tests itself, all findings in one round.
- Workers: task 1 Opus medium (judgement on listener guards and hint-rule check); tasks 2, 3 Haiku high (ruling pe_1566ee0ce9, replaces item Agents line for them). Haiku worker failing verification twice -> replaced by claude-opus-5-5, medium.

### Web gates

Setup, once per shell, node 22:

```sh
export pnpm_config_store_dir=<your scratch dir>/pnpm-store
export pnpm_config_cache_dir=<your scratch dir>/pnpm-cache
export pnpm_config_verify_deps_before_run=false
```

Run pnpm 12.18.0 through its `bin/pnpm.mjs` with node (corepack shim broken). Wrapper script only in your scratch dir. `pnpm store path` must print your scratch dir before install. `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`, each line its own command:

1. `pnpm install --frozen-lockfile`
2. `pnpm run typecheck`
3. `pnpm run lint`
4. `pnpm test`
5. Tasks 1, 2: `pnpm exec vite build`, `node scripts/check-dist.mjs`, `node scripts/check-size.mjs`, `node scripts/compress.mjs` as four commands. Task 3: `pnpm run build`.
6. `pnpm run e2e:install` once, then `pnpm run e2e --workers=2` (whole suite, desktop and mobile). It tests `web/dist`: build first.

Size check in tasks 1, 2 may exit 1. Not a failed gate when its only errors are: entry over its line by at most +2,000 B over the measured base, new entry module `src/shell/keys.ts`, `src/system/SystemPage.tsx` over its line. Anything else -> ask coordinator with numbers. Put the `entry` line and the lines of changed parts into `worker_done`. Never trim a feature for size.

No Rust changes. Locally only `cargo fmt --all --check` (task 3). Clippy and `cargo test --workspace`: CI only, not run locally (load rule).

### Requirements to tasks

| Task | Criteria |
| --- | --- |
| 1 | R1.1-R1.7, R2.1-R2.8, R3.1-R3.5, R4.1-R4.7, R6.1 (read), R6.2, R6.3 (read), R6.4 |
| 2 | R5.1-R5.9, R6.1 (write), R6.3 (write) |
| 3 | Constraints (size), foreman PR evidence |

## Tasks

- [x] 1 Entry: keys module, listener, labels, hints
  - Files: web/src/shell/keys.ts, web/src/shell/keys.test.ts, web/src/ui/media.ts, web/src/ui/NavItem.tsx, web/src/shell/Shell.tsx, web/src/shell/TopBar.tsx, web/src/shell/TabBar.tsx, web/src/shell/MobileHeader.tsx, web/src/board/BoardPage.tsx, web/src/shell/shell.css, web/src/shell/shell.test.tsx
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Purpose: every shortcut works with defaults and stored choices, controls carry `data-key` + `aria-keyshortcuts`, holding `Mod` shows hints. Read requirements all, design "Overview", D1-D7, "Code reuse", "`web/src/shell/keys.ts`", "Call sites", "Error handling", "Unit tests", "Integration tests" (`shell.test.tsx` line).
  - Steps:
    1. Base: `git fetch origin`; `git merge origin/main` if behind (`git merge-base --is-ancestor origin/main HEAD` fails). Conflict -> ask.
    2. `media.ts`: export `isMac()` read per call (D7); `submitKey` uses it, behaviour unchanged.
    3. `keys.ts` exactly as design interface list: `Action`, `ACTIONS`, `defaults`, `refused`, `valid`, `read`, `KEY`, `shortcuts`, `recording`, `combo`, `label`, `useKeys`, `useShortcuts`, module `storage` listener. Listener per design flowchart, guards D2 (`.px-header` inside `[inert]`), D3, D4, D5. No write function here (task 2 owns `setShortcut`).
    4. Call sites per design "Call sites": `Shell.tsx` `useShortcuts(!noSession, ready)`; `NavItem.tsx` optional `keys` prop spread on `<a>`; `TopBar.tsx`, `TabBar.tsx`, `MobileHeader.tsx` root variant, `BoardPage.tsx` empty-state New item. `BoardPage.tsx`: one import + one spread only.
    5. Hint-rule check before CSS (foreman note): for every `[data-key]` control (`.px-nav`, `.px-tab`, `.px-btn` of top bar and board empty state, `.px-iconbtn` of phone header) list in `worker_done` its computed `position` and any `::after` it already draws, in active state too (`.px-nav--active`, `.px-tab--active`), with focus ring (`:focus-visible`), and with the Needs you badge (`.px-tab__badge`, `CountBadge`). Lead's read at drafting: none draws `::after`, focus ring is `outline` (`web/src/ui/base.css`), badge is a child `span`; narrow-desktop rule in `shell.css` makes the nav label `span` `position: absolute` (clipped sr-only), which `position: relative` on `.px-nav` then contains, harmless. Confirm in code and in computed styles. Any control positioned other than `static`/`relative`, or already drawing `::after` -> use `::before` if free, else a wrapper `span`, and say which in `worker_done`.
    6. `shell.css`: hint rule per design (`:root[data-keys] [data-key]:not(:disabled)`, `content: attr(data-key) / ""`, centered, `pointer-events: none`, `.px-tip` colours and font). AA contrast both themes (R4.7).
  - Tests:
    1. `keys.test.ts`: the four bullets of design "Unit tests", one test per rule. `navigator.platform` stubbed per test.
    2. `shell.test.tsx` (extend): `aria-keyshortcuts` on 5 nav entries and New item; nav shortcut with armed leave guard opens "Discard changes?" and route stays.
  - Gate: web gates.
  - Acceptance: gates green (size errors only as allowed above). No import of `Dialog.tsx`. `worker_done`: hint-rule check result (step 5), `entry` size line, measured base after merge.

- [x] 2 Settings section "Keyboard shortcuts"
  - Deps: 1
  - Files: web/src/system/Shortcuts.tsx, web/src/system/Shortcuts.test.tsx, web/src/system/SettingsPage.tsx
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: change, record, refuse and reset each shortcut, saved per browser at once. Read requirements R3.4, R5, R6, design "`web/src/system/Shortcuts.tsx`", D1, D6, "Error handling", "Integration tests" (`Shortcuts.test.tsx` line).
  - Steps:
    1. `Shortcuts.tsx`: `export function Shortcuts()`, no props. `Group id="px-set-keys" title="Keyboard shortcuts"`, one `Row` per action in `ACTIONS` order: name (`New item` + `DESTS` labels), `<kbd class="px-fb-kbd">` with `label()`, Change, Reset. Owns `setShortcut(a, c)`: set `shortcuts`, write only non-default entries to `KEY`, `catch {}` on write.
    2. Recorder per design list: `recording.set(true)` on Change, "Press the new shortcut"; `preventDefault` on every key but Tab; modifier alone waits; Escape/Tab/blur cancel, focus on Change; R5.3 texts per `isMac()`; refused -> "The browser keeps this shortcut."; taken -> "Taken by <action>."; valid -> `setShortcut`. Every stop and unmount -> `recording.set(false)`. Messages via `Line` `role="alert"`, say via `role="status"` (R5.9). No text naming internal state (ruling pe_8457194c34).
    3. Reset: `setShortcut(a, defaults()[a])`, `disabled` at default.
    4. `SettingsPage.tsx`: `<Shortcuts />` right after the Board group (`px-set-board`). Nothing else. Import only here, so it stays in the System chunk.
  - Tests:
    1. `Shortcuts.test.tsx`: the cases of design "Integration tests" first line, one test each.
  - Gate: web gates.
  - Acceptance: gates green. `src/system/Shortcuts.tsx` not in the entry graph (check-size output names no new entry module beyond `src/shell/keys.ts`). `worker_done`: `entry` and `src/system/SystemPage.tsx` size lines.

- [x] 3 Size lines, full gates, PR evidence
  - Deps: 2
  - Files: web/scripts/size-limits.mjs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: Reviewer checks size numbers against a fresh `pnpm run build` after `origin/main` merge, and opens each screenshot.
  - Purpose: record the sizes the build names, run every gate, produce the pictures the PR body needs. Read design "Size", requirements "Constraints".
  - Steps:
    1. `git fetch origin`, `git merge origin/main` (never rebase). Conflict -> ask.
    2. Build. Note measured entry vs base (52,059 B after #243, or the base `origin/main` now gives: measure `origin/main` alone in a scratch worktree from `git worktree add` in your scratch dir, removed after). Entry growth over +2,000 B -> stop and ask the foreman through the coordinator.
    3. Ask the coordinator with numbers (base, measured, growth, each line to change) before editing `size-limits.mjs`. On yes: add `src/shell/keys.ts` to `ENTRY_MODULES`, set `entry` to measured, raise `src/system/SystemPage.tsx` only if the build names it. Nothing else.
    4. Gates: web gates with `pnpm run build`; `cargo fmt --all --check`. Clippy and `cargo test --workspace` left to CI.
    5. Screenshots, headless Playwright against the e2e fake server, saved in a second `mktemp -d` dir (keep it, name it in `worker_done`; never committed): (a) desktop 1440 px, hints shown (`data-keys` on `<html>`), light; (b) same, dark (`emulateMedia({ colorScheme: "dark" })`); (c) desktop, focus in board search, hints shown; (d) `/settings` "Keyboard shortcuts" section showing a refusal message ("Taken by …" or "The browser keeps this shortcut.").
  - Gate: web gates with `pnpm run build`, `cargo fmt --all --check`.
  - Acceptance: web gates and `cargo fmt --all --check` green. `worker_done` carries: base, measured entry and System numbers, changed size lines, screenshot dir path with the four file names, gate results.

## Changelog

- 2026-12-24: first draft.
- 2026-12-24: change request: tasks 2, 3 on Haiku high (pe_1566ee0ce9, Opus fallback after two failed verifications); local clippy and `cargo test --workspace` dropped (CI covers); load rule `nice -n 15`, max 4 jobs, `--workers=2`, one heavy command at a time.
