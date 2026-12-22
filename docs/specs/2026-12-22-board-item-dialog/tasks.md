---
status: approved
createdAt: 2026-12-22T20:55:14Z
updatedAt: 2026-12-22T20:55:14Z
approvedAt: 2026-12-22T20:57:22Z
completedAt: 2026-12-22T21:45:28Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Board: open an item in a large dialog over the board

**Spec ID:** 2026-12-22-board-item-dialog
**Requirements:** [requirements.md](./requirements.md) (approved, R1-R7)
**Design:** [design.md](./design.md) (approved)
**Item:** it_16adbb6a5b

## DAG shape

```
1 ──┐
    ├──> 3
2 ──┘
```

- 1 and 2 run at same time, share no file. 1 in spec checkout, 2 in own child worktree based on spec branch, merged back on done.
- 3 runs in spec checkout after both merged.
- One PR for whole spec. No release, version bump or tag.

Owners of files:

| File | Written by |
| --- | --- |
| `web/src/board/query.ts`, `web/src/board/query.test.ts`, `web/src/router.ts`, `web/src/router.test.ts`, `web/src/ui/guard.tsx` | 1 only |
| `web/src/item/lazy.tsx`, `web/src/item/Header.tsx` | 2 only |
| `web/src/board/BoardPage.tsx`, `web/src/board/board.css`, `web/src/board/board.test.tsx`, `web/e2e/*.spec.ts` listed in 3, `docs/architecture/assignee-ui.md` | 3 only |

Design read at `6e2e8e39`. Find code by symbol name. Line numbers move.

## All tasks

### Rules

- Read first: requirements and design sections task names, this section, STANDARDS block of your dispatch.
- Build only what task says. Task unclear, or code contradicts task or design -> `orca orchestration ask`, never guess.
- Write only files in Files. Compiler or failing test names another file -> ask first.
- Must not touch, all tasks: `crates/`, `web/src/api/`, `web/src/ui/Dialog.tsx`, `web/src/ui/Overlay.tsx`, `web/src/ui/BottomSheet.tsx`, `web/src/board/Card.tsx`, `web/src/board/drag.ts`, `web/src/item/ItemPage.tsx`, `web/src/routes.ts`, `web/package.json`, `web/scripts/size-limits.mjs`. Item page at `/items/<id>` keeps its behaviour (NG3).
- No copied item UI. No new module on entry static graph, no new preload name (design "Entry graph check").
- Size: growth inside `SLACK` of `web/scripts/size-limits.mjs` needs no question and no edit. Entry or any part over its limit, new entry module, new preload name, any other size error -> ask coordinator with numbers (whole `check-size.mjs` output), wait. Never trim a feature for size.
- No UI text exposing internal switch state.
- Tests: only those task names (project ruling pe_1ddfadf6eb). None may depend on wall clock, sleep or fixed timeout. Each edited expectation follows from a requirement, never to hide a failure.
- Browser tests: no one-shot `boundingBox`, scroll or focus read right after a click or layout change: read inside `expect.poll` or `toPass`. Each changed e2e test once with `--repeat-each=40` before `worker_done`: `pnpm run e2e <spec name> -g "<test name>" --repeat-each=40`.
- Never call real `orca` (except `orca orchestration` mail to your coordinator), `claude`, `agy`, `opencode`. Never touch installed `pernixd`, its login service or data. Never `gh auth`. Listeners on loopback only.
- Committed text holds no real user name, home path, private repo name or token-shaped text.
- Headless only: no desktop, browser extension or permission dialog.
- Quoted heredocs only (`<<'EOF'`). Commit on your branch, small plain messages, no co-author line. Add files by name, never `git add -A`. No push, PR, rebase, tag, CI rerun.
- No new dependency.
- Scratch: one dir from `mktemp -d`. Delete at end with `rm -rf` on its literal printed absolute path, in its own command.
- Every long command as `caffeinate -i -s timeout 1800 <command>`. Record `pmset -g batt` per run: below 30 % -> ask. Free disk below 8 GiB -> ask.
- Verifier: claude-opus-5-5, medium. Runs typecheck itself, gives all findings in one round.

### Web gates

Setup, once per shell, node 22.18.0:

```sh
export pnpm_config_store_dir=<your scratch dir>/pnpm-store
export pnpm_config_cache_dir=<your scratch dir>/pnpm-cache
export pnpm_config_verify_deps_before_run=false
```

Run pnpm 12.18.0 through its `bin/pnpm.mjs` with node (corepack shim broken). Wrapper script for it lives only in your scratch dir. `pnpm store path` must print your scratch dir before install. Compare `stat ~/Library/pnpm/store/v11/index.db` before and after: changed -> stop and ask.

In `web/`, each line as own command:

1. `pnpm install --frozen-lockfile`
2. `pnpm run typecheck`
3. `pnpm run lint`
4. `pnpm test`
5. `pnpm run build` (vite build, `check-dist.mjs`, `check-size.mjs`, `compress.mjs`). Size error -> rule "Size" above.
6. Task 3 only: `pnpm run e2e:install` once, then `pnpm run e2e` (whole suite, desktop and mobile). It tests `web/dist`: build first, also after each change.

Shared per checkout: `web/dist`, `web/test-results`, `web/.cache`: never run two suites, or build and suite, in one checkout. Each fake server listens on `127.0.0.1` port 0, never set fixed port.

### Rust gates

No Rust file changes. Item rule asks full Rust verify: task 3 only, once, after its web gates, `CARGO_TARGET_DIR` in scratch, `export PATH="$HOME/.cargo/bin:$PATH"`:

1. `cargo fmt --all --check`
2. `cargo clippy` lines of `.github/workflows/*.yml`, each as in CI.
3. `cargo build -p pernix-orca --features fake --bin fake-orca`, `cargo build -p pernix-store --features fake --bins`, `cargo build -p pernix-cli --bin pernix`, then `cargo test --workspace --all-features --no-fail-fast`.

Env: explicit `unset CLAUDE_CONFIG_DIR` and `unset` each `ORCA_*` line before cargo. Scratch HOME for tests.

### Before the PR (coordinator)

PR text carries: what changed for human (card click opens dialog, id link opens new tab, Back closes), size lines of entry and `src/item/ItemPage.tsx` before and after (from task 3), e2e tests whose expectation changed with requirement, unverified points (no real screen reader, no real phone, real pernixd only through CI). New-behaviour e2e and axe come from QA's test-cases.md, not from these tasks.

### Requirements to tasks

| Task | Criteria |
| --- | --- |
| 1 | 1.1, 1.2 (mapping), 2.3, 2.4, 2.5 (D4 unmapped), 4.1, 4.2, 4.6 (`splitDialog`), 4.7 helper, 4.8 (Discard path), 5.2 (no scroll), 5.4 (guard opts) |
| 2 | 2.2, 3.1-3.3 (header side), 7.2 (phone More) |
| 3 | 1.1-1.7, 2.1, 2.6, 2.7, 3.1-3.4, 4.3-4.8, 5.1-5.4, 6.1-6.3, 7.1-7.7 |

## Tasks

- [x] 1 Dialog address helpers and router mapping
  - Files: web/src/board/query.ts, web/src/board/query.test.ts, web/src/router.ts, web/src/router.test.ts, web/src/ui/guard.tsx
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Purpose: while on `/board`, item links become board dialog addresses, in place. Read requirements D1, D2, D4, R4, R5.4, design "Overview", "`board/query.ts`", "`router.ts`", "`ui/guard.tsx` + `router.ts` leave path", "Error handling", "Unit tests".
  - Steps:
    1. `query.ts`: `DIALOG_KEYS`, `splitDialog`, `dialogHref` exactly as design. Tab and id regexes inlined (no import from `routes.ts`: cycle). `decode`, `encode`, `remember`, `lastQuery` unchanged.
    2. `router.ts` `navigate(to, { replace?, force?, inPlace? })`: guard asked with original `to` and opts. Then on `location.pathname === "/board"` call `dialogHref(to, location.search)`. Hit -> `next = d.href`, `replace = d.replace`, `inPlace = true`. `inPlace` skips `focusNext = true` and `scrollTo`/`scrollIntoView`. Push branch otherwise unchanged (snapshot, `px`, `from`, `nav`, `key`). Bare `/board` stored-query rule unchanged.
    3. `useRouteEffects`: after `focusNext = false`, `if (was === p && p === "/board") return`.
    4. `setLeaveGuard(g: ((to, opts?: NavOpts) => boolean) | null)`, `NavOpts = { replace?: boolean; inPlace?: boolean }`. `leave(to, opts?)`: `to === undone` -> `history.back()`, else `navigate(to, { ...opts, force: true })`. Popstate calls `guard(to)` as today.
    5. `guard.tsx`: `arm(open: (to, opts?) => void, stay?)` passes opts. `useLeaveGuard` target state `{ to, opts } | null`, Discard -> `leave(target.to, target.opts)`. Other callers (`FormPage.tsx` `leave`) unchanged and untouched.
  - Tests:
    1. `query.test.ts`: `splitDialog` strips dialog keys, keeps board key order, nulls invalid `item` and `tab`. `dialogHref`: card push, same-id tab replace carrying `doc`/`thread`, other item -> null, `/items/<id>/edit` and `/items/<id>/attachments/<at>` -> null, tab path with no dialog open -> null.
    2. `router.test.ts` `describe("navigate")`: on `/board`, `navigate("/items/<id>")` pushes `/board?…&item=<id>` without `scrollTo`. Dialog open, `navigate("/items/<id>/threads?thread=x")` replaces. Guard receives original item path.
    3. `router.test.ts` `describe("Discard after a guarded Back")`: guarded `navigate(to, { replace: true, inPlace: true })` refused, then `leave(to, opts)` replaces entry (history length unchanged) without `scrollTo`.
  - Gate: web gates 1-5.
  - Acceptance: gates green, existing `router.test.ts`, `guard.test.ts`, `query.test.ts` tests unchanged and green. Off `/board` every `navigate` behaves as before. `worker_done`: entry line of `check-size.mjs`.

- [x] 2 Item header inside dialog
  - Files: web/src/item/lazy.tsx, web/src/item/Header.tsx
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Isolation: worktree
  - Purpose: item header knows it is in dialog: no Back, no id `Copyable` (dialog head shows them), phone More inline. Read requirements D5, D6, R2.2, R3, R7.2, design "`item/lazy.tsx`", "`item/Header.tsx`", "Entry graph check".
  - Steps:
    1. `lazy.tsx`: `export const InDialog = createContext(false)` (`preact`). Nothing else.
    2. `Header.tsx`: `const dialog = useContext(InDialog)`. `dialog`: no Back `IconButton`, no id `Copyable`. `dialog && mobile`: More button inline at end of `px-ihead__meta`, no `createPortal` into `HEADER_SLOT`, `setSlot` effect skipped.
    3. Default `false`: item page output byte for byte as before.
  - Tests: none new. Existing `header-actions.test.tsx`, `header-docs.test.tsx`, `item.test.tsx` unchanged and green.
  - Gate: web gates 1-5.
  - Acceptance: gates green. `Header.tsx` stays in item chunk: size output shows no new entry module, no new preload name. `worker_done`: entry and `src/item/ItemPage.tsx` lines of `check-size.mjs`.

- [x] 3 Board dialog, close, focus, e2e fixes, docs
  - Deps: 1, 2
  - Files: web/src/board/BoardPage.tsx, web/src/board/board.css, web/src/board/board.test.tsx, web/e2e/board.spec.ts, web/e2e/swipe.spec.ts, web/e2e/nav.spec.ts, docs/architecture/assignee-ui.md
  - Agent: claude:claude-opus-5-5:medium
  - Verify: standard
  - Purpose: card click opens item UI in large dialog over board, close returns board as it was. Read requirements all, design "Overview" (sequence), "Code reuse", "`board/BoardPage.tsx`", "`board/board.css`", "Error handling", "Entry graph check".
  - Steps:
    1. Base: before code, run whole `pnpm run e2e` on spec branch with 1 and 2 merged. Record failing tests (expected: card-click tests that wait for `/items/<id>`, e.g. `board.spec.ts` "Show N more" test with `toHaveURL(/\/items\/it_/)`, `swipe.spec.ts` "tapping a card opens it"). A failure not caused by card click -> report, do not fix.
    2. `BoardPage.tsx`: `splitDialog(search)`, `decode(boardSearch)`, `remember(boardSearch)` (R4.7). `set(q)` writes `q` plus current `dialog` part. Invalid `item` or `tab` cleanup with `replaceQuery` (R4.6).
    3. Local `ItemDialog` in same file, markup as design: `InDialog.Provider`, `Overlay size="lg" closeOnOutside`, title `${item} ${entry?.title ?? ""}` trimmed, heading `Copyable` around id `<a class="px-ihead__id" href="/items/<id>" target="_blank" rel="noopener" aria-label="<id>, open item page in a new tab">`, body `div.px-item-dlg` with `ItemRoute key={item}` and `params` with `tab` when set. `entry` from all `board.entries`, not filtered.
    4. `close`: `history.state?.px ? history.back() : navigate(boardHref, { replace: true, inPlace: true })`.
    5. Focus: open -> layout effect focuses `[role=dialog] h1[tabindex="-1"]` (R7.4). Record opener when `document.activeElement` is inside `.px-card__link`. Close -> focus `[data-id="<last item>"] .px-card__link` (re-queried) if opener recorded and found, else board `h1` (R5.3).
    6. `board.css`: `:root:has(.px-item-dlg) { overflow: hidden; }`, `.px-item-dlg .px-item { padding: 0; }`. Colours from tokens only.
    7. E2E fixes: tests from step 1 that expected item page after plain card click now expect dialog (`[role=dialog]` with item heading, address `item=<id>`). Keep what each test checks otherwise (scroll, "Show N more", status). Only in `board.spec.ts`, `swipe.spec.ts`, `nav.spec.ts`. Another spec file needs change -> ask with test names.
    8. `docs/architecture/assignee-ui.md`: one row "Board item dialog": files `board/BoardPage.tsx`, `board/query.ts`, `router.ts`, `item/lazy.tsx` `InDialog`, `item/Header.tsx`. Dialog state in board address (`item`, `tab`, `doc|thread|report`), never stored. Plain click pushes, tab switch replaces, item links leaving item navigate normally. Id link opens `/items/<id>` in new tab.
  - Tests:
    1. `board.test.tsx` `describe("BoardPage")`: one test, `item=<valid id>` in address renders `role="dialog"` with id link `target="_blank"` and accessible name of R3.2. Existing tests unchanged and green (mock `ItemRoute` only if render needs it).
    2. E2E: only step 7 changes. No new e2e: QA's test-cases.md covers R1-R7 in browser, axe included.
  - Gate: web gates 1-6, then Rust gates.
  - Manual check (headless Playwright, uncommitted script on fake server, scratch dir): 1440 and 390 px: plain click opens dialog, Escape closes, focus back on card, column scroll and "Show N more" kept. Back closes, Forward reopens on same tab. Reload of `/board?item=<id>&tab=threads` reopens. Middle-click (or Cmd-click) opens `/items/<id>` as new page, no dialog. Axe on open dialog, both widths, no violations. Results as lines in `worker_done`, nothing committed.
  - Acceptance: gates green, whole e2e green except failures recorded in step 1 that step 7 does not own (named in `worker_done`). `worker_done`: base failure list, changed e2e tests with reason, entry and `src/item/ItemPage.tsx` size lines before (spec branch base) and after, manual check results, unverified points.

## Changelog

- 2026-12-22: first draft.
