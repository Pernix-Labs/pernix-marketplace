---
status: approved
createdAt: 2026-11-29T06:54:13Z
updatedAt: 2026-11-29T09:52:17Z
approvedAt: 2026-11-29T06:58:48Z
completedAt: 2026-11-29T09:52:17Z
---

# Tasks: Web W5 (project page, DAG cap override, read fields, revoke, a11y and flake fixes)

**Spec ID:** 2026-11-29-web-w5
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar (orca-spec-workflow templates/tasks.md). Fields: Deps, Files, Agent, Verify, Isolation.
Shape. Task 2 (baseline measurements, writes only baseline.md) is a root parallel to task 1. Tasks 1 and 3-13 form
one chain: nearly every one writes web/scripts/check-size.mjs (caps) and web/e2e/fake/{server,fixtures}.ts, so the
grammar forces Deps order. Tasks 11 and 12 also wait on 2. Code tasks run Isolation: worktree, because each writes
web/dist, web/node_modules/.vite and Playwright output. Task 14 (closeout) runs in the spec checkout.
The full macOS + Linux CI evidence run is the coordinator's one-off at the PR head after closeout (precedent:
docs/specs/2026-11-28-assignee-ui), not a DAG task.
Gate rulings carried into bodies:
  requirements gate (foreman msg_1ac386739abc): Q1 O1, Q2 O1 + C1-C3, RK1 (task 1 STOP), R9 bar 0/50 both platforms.
  C2 case B (foreman msg_138317c3b89a): web guard, no Rust, residual race accepted, Rust follow-up in closeout.
  design gate (foreman msg_b9a239174378): D15 baseline 0/50 on both -> no fix, report, record not reproduced;
  D14 font-metric cause -> layout fix that holds on both, never the test threshold;
  D10 revoke control absent once merged, fake refuses revoke-merge after merge (test).
Facts found while drafting: web/src/move/flow.ts is entry code (imported by web/src/board/BoardPage.tsx and
web/src/board/drag.ts), so a D15 fix there is measured like any entry edit. Route caps in check-size.mjs include
the entry, so any entry byte change raises every route cap by the same delta (precedent: project-store task 2).
Bytes logging: commit messages carry entry before/after and every raised cap (git log is the closeout source).
-->

- [x] 1 Live project frame in client/stream.ts (RK1 measure and STOP)
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/client/stream.ts, web/src/client/stream.test.ts, web/scripts/check-size.mjs
  - Purpose: design.md D2. Forward SSE `event: project` frames to the page with the fewest entry bytes, and measure them (R1.14, R10.3, RK1).
  - Prelude (every task that says "Prelude: as task 1" inherits all of it, with its own `SCRATCH`):
    1. Env: run `unset CLAUDE_CONFIG_DIR`, then one explicit `unset <NAME>` line per `ORCA_*` name `env` shows. Never use zsh pattern expansion. Record the task start: `export SCRATCH="$PWD/web/.cache/task-1"; mkdir -p "$SCRATCH/home" "$SCRATCH/bin"; touch "$SCRATCH/start"`.
    2. Disk: free disk must be >= 8 GiB (`df -g .`), else stop and ask C.
    3. pnpm wrapper, never committed, per precedent `docs/specs/2026-11-29-auto-approve-default/evidence-local.md` "Method" "pnpm (host)". Set `P="$HOME/.cache/node/corepack/v1/pnpm/12.18.0/bin/pnpm.mjs"`.
       - Check that `$P`, its directory and every parent up to `$HOME/.cache` are not symlinks (`[ ! -L … ]` on each). If any is, stop and ask C.
       - Record `shasum -a 256 "$P"`.
       - Write `$SCRATCH/bin/pnpm` with two lines, `#!/bin/sh` and `exec node "<expanded $P>" "$@"`, built from `$HOME` at run time. `chmod +x` it, then `export PATH="$SCRATCH/bin:$PATH"`.
       - Check that `command -v pnpm` prints `$SCRATCH/bin/pnpm`.
       - Never run the nvm corepack shim, `corepack`, `npm` or `npx`.
    4. pnpm and XDG dirs under scratch:
       - `export npm_config_store_dir="$SCRATCH/pnpm-store" npm_config_cache_dir="$SCRATCH/pnpm-cache" npm_config_state_dir="$SCRATCH/pnpm-state"`
       - `export XDG_CACHE_HOME="$SCRATCH/xdg/cache" XDG_DATA_HOME="$SCRATCH/xdg/data" XDG_STATE_HOME="$SCRATCH/xdg/state" XDG_CONFIG_HOME="$SCRATCH/xdg/config"`
    5. Install: run `timeout 600 pnpm -C web install --frozen-lockfile` and `timeout 900 pnpm -C web run e2e:install`. If `command -v timeout` fails, use `perl -e 'alarm shift; exec @ARGV' <s> <cmd>`.
    6. Before worker_done, also when failing:
       - Re-run `shasum -a 256 "$P"` and run `find "$HOME/.cache/node/corepack" -newer "$SCRATCH/start" -print`.
       - Report both in worker_done: the hash before and after, and the find output, which must be empty.
       - A hash mismatch or any file found means stop and ask C.
       - Then `rm -rf "$SCRATCH"`.
  - Baseline first: on the untouched base (main `7a7174f`) run `timeout 900 pnpm -C web run build` and record the entry, group and route gzip bytes that check-size prints. Expected entry: 40 926 B.
  - Change: in the `stream.ts` parser, before the `if (f.event !== "ev") return;` line, add `if (f.event === "project") return dispatchEvent(new MessageEvent("px-project", { data: f.data }));`. Change nothing in `live.ts`, `StreamHandlers` or any other entry module. Keep `ev`, `resync`, the silence timer and malformed-`ev` handling as they are.
  - Test (`stream.test.ts`): a `project` frame dispatches one `px-project` `MessageEvent` on `window` with the frame's `data`, and no `onEvent` or `onResync` call. The frames before and after it are unchanged.
  - Measure the entry and every route after the change. If the entry is <= 40 960 B, also measure the two fallback shapes from D2 (O-a: a `StreamHandlers.onProject` plus `live.ts` delivery; O-c is the D2 shape), revert them and keep D2.
  - **STOP before commit (RK1, binding).** `orca orchestration ask` C with: the baseline entry, the entry after D2, the delta, the O-a delta, the route bytes before and after, and `web/dist/index.html` preloads before and after. Commit only on C's answer. If the entry passes 40 960 B, ask with bytes and options and never raise `ENTRY_BUDGET` without a ruling (R10.3). Never weaken live update to save bytes.
  - After C's answer: raise each `ROUTE_CAPS` entry by the measured entry delta only where the build fails. Name the cap, before and after in the commit message, plus "entry <before> -> <after> B".
  - Gate (hard timeouts; report each exit code in worker_done): `timeout 600 pnpm -C web run typecheck`; `timeout 600 pnpm -C web run lint`; `HOME="$SCRATCH/home" timeout 900 pnpm -C web test`; `timeout 900 pnpm -C web run build`; `timeout 2400 pnpm -C web run e2e`.
  - Standing rules (requirements.md RL1-RL8, binding):
    - Write only the Files above. No Rust, no `crates/`, `Cargo.*`. Never hand-edit `web/src/api/*.ts`. Report gen-ts drift to C, never fix it.
    - pnpm only (`pnpm-lock.yaml`, `packageManager` pin). Never npm/npx or `package-lock.json`. The check-pm test stays green. No new dependency, action or tool without asking. Preact stays.
    - Entry <= 40 960 B hard. Ask C with numbers before any new static import or preload path on the entry graph. Never trim a feature for size.
    - Tests: scratch HOME, env scrubbed (explicit `unset` lines), fakes only (`web/e2e/fake`). Never the live Orca socket or real orca, gh, claude, agy, opencode. Loopback ephemeral ports only.
    - Playwright headless only, browsers inside the worktree. Never drive the desktop or browser. No sudo, osascript, security, sfltool, Docker Desktop start.
    - Never touch human repos, `~/.pernix`, `~/.gitconfig`, gh auth or SSH keys. Never push. No writes outside the worktree and its scratch dir. Never touch `~/.cache/node/corepack` or `~/Library/Caches`.
    - No real user name, home path, private repo name or token-shaped literal in committed files. Commits have no co-author line. If a hook refuses a commit, stop and ask C.
    - Disk: stop if < 8 GiB free. Battery: record `pmset -g batt` at start, stop and ask below 30 %.

- [x] 2 Baseline: drag flake count and Linux DocHead overflow element
  - Isolation: worktree
  - Agent: any
  - Verify: baseline.md holds the 50x counts for macOS and Linux at `7a7174f`, the failing actual values, the overflowing element list at 320 px on Linux and macOS, tool versions and the container image digest; no file outside baseline.md changed
  - Files: docs/specs/2026-11-29-web-w5/baseline.md
  - Purpose: evidence that D14 and D15 build on (R8, R9.1, R9.2), plus the design gate ruling on D15. No code change.
  - Prelude: the same as task 1 with `SCRATCH="$PWD/web/.cache/task-2"`, including `pmset -g batt`.
  - Drag baseline (macOS): `timeout 3600 pnpm -C web run e2e -- e2e/drag.spec.ts:581 --repeat-each=50 --project=desktop`. Record the pass/fail count and, for every failure, the assertion line and the actual value (e.g. `itemReads` 3 vs expected 2).
  - Linux: `timeout 30 docker info` must succeed. Never start Docker Desktop; if it is not running, ask C. Use one `ubuntu:24.04` container (`--pull never`, no `-e`, `-v`, socket or credentials) with a non-root user, following `docs/specs/2026-11-29-auto-approve-default/evidence-local.md` "Method" "Linux". Copy in a clean clone of the base sha. In it run the same drag 50x command and record the same data.
  - Linux pnpm (container only): node 22's bundled corepack shim fails on pnpm 12.18.0 (`MODULE_NOT_FOUND` `bin/pnpm.cjs`; evidence-local.md "Deviations" (1), step 34). Inside the container, make the non-root user's `pnpm` the same two-line wrapper form, `exec node <pnpm 12.18.0 dir>/bin/pnpm.mjs "$@"`, pointing at the container's own pnpm 12.18.0 copy, as step 34 did. Never run the corepack pnpm shim in the container. This wrapper exists only in the container. The host Prelude wrapper (task 1, step 3) is unchanged.
  - DocHead (Linux, then macOS): at `/items/<id>/docs?doc=design`, width 320, list every element whose `getBoundingClientRect().right > innerWidth`, with its class, width and computed `flex-wrap` / `white-space` / `min-width`, and the font family actually used (`document.fonts`, computed `font-family`). Use a throwaway Playwright script in `$SCRATCH`, never committed. Record `scrollWidth` and `innerWidth`.
  - baseline.md sections: (1) Drag 50x per platform: counts, actual values, cause hypothesis checked against design.md D15. (2) DocHead overflow per platform: element list, fonts, the cause in one line, and whether it is a font-metric difference (design gate D14). (3) Tool versions, image digest, `pmset -g batt`, free disk.
  - Stop rule (design gate ruling): if drag is 0/50 on both platforms, write that in baseline.md, record "not reproduced", and say so in worker_done. Task 12 then makes no code change.
  - Cleanup before worker_done: remove the container and its volume, `rm -rf "$SCRATCH"` and the clone.
  - Standing rules: as task 1. Write only baseline.md.

- [x] 3 Fake: project routes, project frame, W5 fixtures
  - Deps: 1
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/fake.spec.ts
  - Purpose: design.md "Data Models" fake section, R11.3. Typed from `web/src/api` only. No app code.
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-3"`.
  - Server:
    - `setProject(name, view, events?)`. Pure `ProjectView` / `ProjectEventView` state per name.
    - `GET /api/project?project=` returns the view, or `bad-request` field `project` when the name fails `^[A-Za-z0-9._:/-]{1,64}$` (mirrors `parse_project_key`, `crates/pernix-model/src/text.rs`; cite it in a one-line comment).
    - `GET /api/project/history?project=&before=&limit=` returns newest first, default 50, max 200, and an empty page at the end.
    - `POST /api/project/commands?project=` requires `Idempotency-Key`. The same key and body returns the first result. `save-charter` checks `base` against the current rev (`store` `stale-charter` 409) and `resolves` against the conflicts (`bad-request` `resolves`). It applies `add-ruling`, `retire-ruling` (retired ruling leaves `rulings`), `add-context`, `remove-context` and `not-found` `ruling`/`context`. Every accepted write appends one history event, and losing charter texts stay as events (C3). It returns `ProjectWriteResult` with `held = repos` by default.
    - `onProjectCommand(fn)` overrides the reply (`human-only`, `actor-not-allowed`, `unavailable` `project repo`, `held < repos`).
    - `emitProject(name)` writes `event: project\ndata: {"project":"<name>"}\n\n` on every open stream.
    - `addConflict(name, charter)` models a sync-arrived version. Case A: higher `(version, rev)` becomes current and the old current goes to `conflicts`. Case B: lower stays in `conflicts`. It then emits.
  - Fixtures: `projectView`, `charterView`, `rulingView`, `contextView` and `projectEvents(n)` builders. A `ProjectRow` with `key != name` (R2.5) and a key-shaped name. The existing "Beta Project" stays as the DL1 (space) case. Fixtures use neutral names only.
  - `fake.spec.ts`: paging (`before`, empty last page), stale refusal, `resolves` refusal, idempotent retry, case A and case B conflict results, `emitProject` frame text, history keeps losing texts.
  - Gate: as task 1.
  - Standing rules: as task 1.

- [x] 4 Project page key fix (F2)
  - Deps: 3
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/project/ProjectPage.tsx, web/e2e/project.spec.ts, web/scripts/check-size.mjs
  - Purpose: design.md D1, R2.3-R2.5. Fix the page, never the stored key (project-store FU5).
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-4"`.
  - Change: derive `name = p.name` once. Use it for the items filter, the repos filter, the `Select` helper counts (`count(x.name)`), the meta line and `save({ ...EMPTY, projects: [name] })`. `Select` `value`, option `value` and `?p=` keep `p.key` (navigation only). Add the help line under the selector: "Project data follows the Orca project name. After a rename, items and project data stay under the old name." (R2.4).
  - Tests (`project.spec.ts`): `key != name: items, repos, counts and Open on the board use the name` using the task 3 fixture. On the board after "Open on the board" the project's cards show. `rename limit shown in help text`. Existing tests stay green.
  - Bytes: `/project` chunk only. Raise its cap by the measured overrun and list it in the commit message with "entry <before> -> <after> B" (expected unchanged).
  - Gate: as task 1.
  - Standing rules: as task 1.

- [x] 5 Project read: charter, rulings, context cards, live reread, layout
  - Deps: 4
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/project/ProjectPage.tsx, web/src/project/project.css, web/src/project/api.ts, web/src/project/useProject.ts, web/src/project/useProject.test.ts, web/src/project/text.ts, web/src/project/text.test.ts, web/src/project/Charter.tsx, web/src/project/Rulings.tsx, web/src/project/Context.tsx, web/e2e/project.spec.ts, web/scripts/check-size.mjs
  - Purpose: design.md D3, D6 (read parts), D8. R1.1, R1.2 (view), R1.5 (notice), R1.6, R1.9, R1.13, R1.14, R1.16, R1.17. Everything stays in the `/project` route chunk.
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-5"`.
  - `api.ts`: `read(name)` -> `GET /api/project`, `history(name, before?)` -> `GET /api/project/history`, `send(name, cmd, key)` -> `POST /api/project/commands` (`mutate: true`), all through `client/http` `call`. `client/routes.ts` does not grow.
  - `useProject(name)` returns `{ view, error, loading, reread }`:
    - It reads on mount and on `name` change.
    - It rereads on a `px-project` window event whose parsed `project === name`, and on `live.onResync`. It ignores other names.
    - Latest read wins. There is no poll.
    - `error` is `{kind:"key"}` for `bad-request` `project` and `{kind:"failed"}` otherwise.
    - It also exposes a frame counter for task 7.
  - `text.ts`: `sourceText` (`ui` "added in the web app", `thread` "in a thread on <item>" or "in a thread", `verbal` "told to the foreman", `migrated` "imported from plan.md"), `webLink` (http/https, host present, no credentials, else null) and `RENAME_LIMIT`.
  - Cards (D8):
    - Desktop: left Charter and Standing rulings, right Context, Repos and Items by status.
    - Mobile: `ui/Tabs` links `?p=<key>&t=charter|rulings|context` with counts.
    - Charter: `MarkdownHtml html`, "Version <n> · saved by <who> · <day time>". Empty: "No charter yet".
    - Conflict notice: says another version was saved elsewhere and lists version, who and when per conflict.
    - Ruling rows: the quote in `<blockquote>` verbatim, who, given, source words, item `Link` when present, in served order.
    - Context rows: path in `<code>`, or `webLink` as `<a target="_blank" rel="noopener noreferrer">`, else text, then the why.
    - `unreadable` note: "Couldn't read project data from: <names>."
    - DL1 note: "This project's name can't hold project data." No Retry, and repos and items still show.
    - Read failure: "Can't load project data" with Retry for the project cards only.
    - Loading: skeleton blocks, no spinner.
    - No write controls in this task.
  - Tests:
    - Unit: `useProject` frame filter, resync reread, latest wins (`useProject.test.ts`); `sourceText`, `webLink` incl. `javascript:` and credentials (`text.test.ts`).
    - e2e (`project.spec.ts`, desktop and mobile): `project page reads by stored name; desktop columns; mobile tabs with counts`, `charter shown with version, who, when`, `charter empty state`, `conflict notice lists versions`, `rulings: verbatim quote, who, given, source words, item link, served order`, `context path is text, link opens new tab noopener noreferrer, non-http link is text`, `unreadable repos named`, `name outside key shape: note, repos and items shown`, `project frame for shown key rereads; other key no read` (count `GET /api/project` in `fake.requests`), `read fails: Can't load with Retry, repos and items shown`. Existing loading and switch tests stay green.
  - Bytes: `/project` chunk. Raise `CAPS["src/project/ProjectPage.tsx"]` and `ROUTE_CAPS["/project"]` by the measured overrun, listed in the commit with "entry <before> -> <after> B" (must be unchanged; if the entry moves, stop and ask C).
  - Gate: as task 1.
  - Standing rules: as task 1. Charter HTML is only the daemon's `html`. Never render `text` as HTML. No inline script or style (CSP).

- [x] 6 Project writes: charter editor with conflict guard, add/retire ruling, add/remove context
  - Deps: 5
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/project/ProjectPage.tsx, web/src/project/project.css, web/src/project/text.ts, web/src/project/text.test.ts, web/src/project/Charter.tsx, web/src/project/Rulings.tsx, web/src/project/Context.tsx, web/src/project/CharterEditor.tsx, web/src/project/editor.test.tsx, web/src/project/dialogs.tsx, web/e2e/project.spec.ts, web/e2e/project-charter.spec.ts, web/scripts/check-size.mjs
  - Purpose: design.md D4, D5, D6 (write parts). R1.2 (first charter), R1.3, R1.4, R1.5, C1, C2 (cases A and B), R1.7, R1.8, R1.10-R1.13, R1.15, R6.3 (web). Gate rulings: Q2 O1 + C1-C3 (foreman msg_1ac386739abc), C2 case B web guard (foreman msg_138317c3b89a).
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-6"`.
  - Loading: `CharterEditor.tsx` and `dialogs.tsx` load on gesture through `pages/lazy` `loader()` (precedent `web/src/system/Limit.tsx`). Retire and Remove use `item/ConfirmDialog` `Confirm` through `loader()`. A failed load shows "Can't load this dialog" with Retry.
  - Keys: one `crypto.randomUUID()` key per opening, reused on retry. A rebase (below) gets a new key.
  - Writes (D4): 200 -> toast `summary` and reread. If `held < repos`, `summary` shows as an info Banner.
  - `text.ts` `refusal(fail)`:
    - `rule` -> `ruleText`.
    - `not-found` `ruling`/`context` -> "Already gone." plus a reread.
    - `unavailable` -> "No repo of this project can take changes right now."
    - `bad-request` -> under its field.
    - network -> "Couldn't save. Try again."
    - Input is always kept.
  - Disabled states: every write control is disabled with a `title` reason when `!writable` (`RECONNECT`) or `repos === 0` ("No repo of this project is open on this machine.").
  - Editor (D5): `MarkdownEditor` with `item: null` and `imageOff` saying images can't be added here. Cancel and Save.
    - On open: capture `base` (`charter?.rev ?? null`), `seen` (conflict revs) and a key. Show every conflict's version, who, when and `html` in full above the editor (C1).
    - Save sends `save-charter { base, text, resolves: seen }`, with `resolves` omitted when empty.
    - Guard (C2 case B): on each reread while open, and with one `read()` right before the POST, if the conflict set gained a rev, block Save. Show the Banner "Another version was saved while you were editing. Read it below, then save again." and the new text in full, and grow `seen` to the full current set. Never say the daemon refused.
    - If the current rev differs from `base` (case A, or a `stale-charter` 409): stale state. Keep the draft, say "The charter changed since you opened it.", and offer "Show current version" (read-only beside the draft) and "Use my draft on the current version" (rebase: new `base`, `seen`, key).
    - The shown charter changes only from the reread.
  - Dialogs (D6):
    - Add ruling: quote required, item id optional. Sends `add-ruling` without `source`. `bad-request` `quote`/`item` show under the field.
    - Add context: `Radio` path or link, one text field, one-line why, all required. Sends `add-context`.
    - Retire confirm: "Retire this ruling?", body names the quote and says it stays in history. Sends `retire-ruling`.
    - Remove confirm: "Remove this context?" with the same body pattern. Sends `remove-context`.
  - Tests:
    - Unit (`editor.test.tsx`): one key across retries, seen-set growth blocks Save and the next Save resolves the full set, stale keeps the draft, a rebase gets a new key. `text.test.ts`: `refusal` per code.
    - e2e (`project-charter.spec.ts`): `edit charter: Write/Preview, Save sends base and one key per opening, view changes from reread`, `charter empty: write the first charter (H, writable)`, `stale save keeps draft, shows current beside it`, `conflicts shown in full before Save; Save resolves every shown conflict`, `winning version arrives while editing: Save refused stale, draft kept` (fake `addConflict` case A), `losing version arrives while editing: Save blocked, new text shown, next Save resolves full set` (case B), `human-only 403 on save-charter shown, state unchanged`.
    - e2e (`project.spec.ts`): `add ruling sends add-ruling without source; quote and item errors under field`, `retire ruling confirms, leaves list from answer`, `human-only 403 on retire-ruling shown, state unchanged`, `actor-not-allowed on add-ruling and add-context shown`, `add context path or link with why; remove confirms`, `write shows summary and rereads; held < repos shows notice`, `refusals in plain words: human-only, not-found, unavailable, bad-request`, `no member repo disables writes`, `offline: readable, every write control disabled` (extend the existing test).
  - Bytes: `/project` chunk plus new gesture chunks. Add `CAPS` for `src/project/CharterEditor.tsx` and `src/project/dialogs.tsx` at measured size, and raise `/project` caps by the measured overrun. List both in the commit with "entry <before> -> <after> B" (must be unchanged, else stop and ask C).
  - Gate: as task 1.
  - Standing rules: as task 1. UI text plain, no internal names (no `pe_` ids, no `rev`, no kind names). Version shows as "version <n>".

- [x] 7 Project history
  - Deps: 6
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/project/ProjectPage.tsx, web/src/project/project.css, web/src/project/text.ts, web/src/project/text.test.ts, web/src/project/History.tsx, web/e2e/project-history.spec.ts, web/scripts/check-size.mjs
  - Purpose: design.md D7, DV3. R2.1, R2.2, R1.8 (retired shown in history), C3, R1.14 (history part).
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-7"`.
  - "History" button gesture-loads `History.tsx` via `loader()`. It shows inline below the cards on desktop and as the `t=history` tab panel on mobile.
  - Paging: the first page uses the default size. "Show more" reads `before=<last id>` and appends. An empty page removes "Show more". It never reads all pages at once.
  - Rows (`text.ts` `eventText`):
    - "Charter saved · version <n>", with `<details>` holding the saved `html` and the previous `html` when present.
    - "Ruling added" / "Ruling retired", with the quote.
    - "Context added" / "Context removed", with the target and why.
    - "Imported from plan.md" for `migrated`.
    - Each row also shows who and when.
  - Live: a matching frame (task 5 counter) rereads the first page only when no "more" page was loaded. Otherwise it shows "New changes. Reload history."
  - Tests:
    - Unit: `eventText` per kind.
    - e2e (`project-history.spec.ts`): `history lists kinds, who, when, texts, imported`, `more reads before=<last id>, empty page hides more; retired ruling in history`, `losing texts stay in history after resolve` (C3, fake case B then a resolving save), `frame rereads first page only; with more loaded shows reload`.
  - Bytes: add `CAPS["src/project/History.tsx"]` at measured size, raise `/project` caps by the measured overrun, list in the commit with entry before and after (unchanged).
  - Gate: as task 1.
  - Standing rules: as task 1.

- [x] 8 Item page: DAG cap override and take back merge approval
  - Deps: 7
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/item/confirm.tsx, web/src/item/confirm.test.tsx, web/src/item/Header.tsx, web/src/item/header-actions.test.tsx, web/src/item/Notice.tsx, web/src/item/item.test.tsx, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/dag-override.spec.ts, web/e2e/revoke.spec.ts, web/scripts/check-size.mjs
  - Purpose: design.md D9, D10, DF3, DF5, DV5, DV7. R3.1-R3.4, R5.1-R5.3, R6.3 (web). Design gate ruling D10 (foreman msg_b9a239174378): the revoke control never shows once the PR merged, and the fake refuses `revoke-merge` then (test).
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-8"`.
  - `humanActions(v)` gains two flags. `ro = terminal(v) || !v.writable`.
    - `dag`: `v.type === "spec" && v.status === "in-progress" && v.flags.some(f => f.reason === "dag-cap") && !ro`.
    - `revoke`: `!ro && v.pr?.permission != null && v.pr.merged === null`.
    The Header pushes `askButton("dag","danger","Override")` and `askButton("revoke","secondary"…)` "Take back merge approval". Widen `askButton`'s variant type if needed.
  - `confirm.tsx`: `Kind` gains `"dag" | "revoke"`. `opening(kind, id)` returns `(reason?, coord?)`.
    - dag sends `{ kind:"dag", override:{ coord, reason: reason.trim() } }`. revoke sends `{ kind:"revoke-merge" }`.
    - `DONE` / `NETWORK` texts are plain.
    - `ConfirmAction` dag: `Confirm` with `reason` and one `Radio` per coord with `escalatedAt !== null && !removed`, in document order, labelled "<coord> · <title>". Preselect when there is exactly one. Confirm stays disabled until a coord is chosen and the reason is non-blank.
    - revoke: `Confirm` "Take back merge approval?", body "<id> “<title>”: the foreman won't merge until you approve again."
    - `dagText`: `not-escalated` "This task no longer needs an override.", `busy` "Another change is in progress until <hh:mm>. Try again then.", `coord-removed` "This task was removed from the plan.", other DAG refusals use the daemon message. Non-DAG rule errors go through `ruleText`.
    - The dialog stays open with the reason kept on refusal.
  - `Notice.tsx` dag-cap body: "You or the foreman decide whether it gets another round."
  - Fake: `revoke-merge` on an item whose `pr.merged` is set -> 409 rule refusal (shape from `RuleError`). The dag override command succeeds by clearing `escalatedAt` on that coord and returns `Applied` with `itemView`. Fixtures: Spec in In Progress with `dag-cap` and one or two escalated coords (one removed), and items with `pr.permission` set, unset and merged.
  - Tests:
    - Unit: `humanActions` `dag`/`revoke` truth table incl. merged, terminal, not writable and wrong stage (`header-actions.test.tsx`); `ConfirmAction` dag and revoke bodies and `dagText` per refusal (`confirm.test.tsx`); Notice body (`item.test.tsx`).
    - e2e (`dag-override.spec.ts`): `dag-cap banner offers Override to H while writable; body says you or the foreman`, `one coord preselected; several coords none; blank reason keeps confirm disabled`, `confirm sends dag override with one key per opening; closes on 200`, `refusal keeps dialog open with reason`, `actor-not-allowed on dag override shown`.
    - e2e (`revoke.spec.ts`): `Take back shown when permission set, hidden when merged, terminal or unset`, `confirm sends revoke-merge with one key; control goes; history reads Merge permission revoked`, `refusal shown through ruleText`, `human-only 403 on revoke-merge shown, state unchanged`, `fake refuses revoke-merge after merge` (direct POST to the fake after merge -> 409).
  - Bytes: `Confirm` gesture chunk (`src/item/confirm.tsx`) and `/items/:id` route group. Raise by measured overrun, listed in the commit with entry before and after. The entry must be unchanged, because `Header.tsx` is in the ItemPage chunk. If it moves, stop and ask C.
  - Gate: as task 1.
  - Standing rules: as task 1.

- [x] 9 Read fields: host, Orca socket, terminals with items, push time
  - Deps: 8
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/system/model.ts, web/src/system/model.test.ts, web/src/system/SystemPage.tsx, web/src/assign/AssignTab.tsx, web/e2e/fake/fixtures.ts, web/e2e/system.spec.ts, web/e2e/assign.spec.ts, web/scripts/check-size.mjs
  - Purpose: design.md D11, DF6. R4.1-R4.4.
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-9"`.
  - Changes:
    - `SystemPage` h1 shows `pernixd on <host>` when `d.host` is present, else `pernixd`.
    - `orcaText` socket row: "<socket> · Answering" when `o.socket` is present (mono, wraps at 320 px). The unavailable variant reads "<socket> · No answer since <hh:mm>". Absent: today's text.
    - Terminals: "<n> · <m> with Pernix items" when `terminalsWithItems` is present, else "<n>".
    - `AssignTab` "Last push" in the Current panel and the history table: "<sha7> · <ago>" when `pushedAt` is present, else "<sha7>".
  - Tests:
    - Unit: `orcaText` with and without `socket` and `terminalsWithItems` for each Orca state (`model.test.ts`).
    - e2e: `host, socket, terminals with items present and absent` (`system.spec.ts`) and `Last push with age present and absent, current and history` (`assign.spec.ts`). Use fixtures with and without the four fields, and check 320 px for no horizontal scroll on the socket row.
  - Bytes: `/system` and assignments chunks. Raise by measured overrun, listed with entry before and after (unchanged).
  - Gate: as task 1.
  - Standing rules: as task 1.

- [x] 10 axe causes: board card name and select placeholder contrast; remove EXCLUDED
  - Deps: 9
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/src/board/Card.tsx, web/src/board/board.test.tsx, web/src/ui/controls.css, web/e2e/axe.spec.ts, web/e2e/board.spec.ts, web/e2e/drag.spec.ts, web/scripts/check-size.mjs
  - Purpose: design.md D12, D13, RK2, RK3. R7.1-R7.3, G6. This is entry code, measured.
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-10"`.
  - `cardName(e)` order:
    1. id, type label, title
    2. each flag "<label> <age>", the `FlagChip` text, `age(f.raisedAt, now)`
    3. the assignee's visible text (same source `ui/Assignee` renders), and the doc pips label when shown
    4. `statusLabel`, then liveness
    The error card is unchanged. Thread `now` into `cardName` without a new import. Any new import into `Card.tsx` is an entry-graph import: ask C first with numbers.
  - `.px-select__value--empty { color: var(--ink-2); }`. No token value changes. Confirm 4.5:1 in light and dark with axe on every page in `PAGES` that renders a `Select`.
  - `axe.spec.ts`: delete `EXCLUDED` and its filter in `scan`.
  - Locators: update the board and drag specs that address cards by the old name. If another e2e file breaks on the new name, stop and ask C to widen this task's Files. Never weaken a locator to a CSS selector to dodge the name.
  - Tests: `cardName order contains visible text` (`board.test.tsx`: the visible text of each part appears in the name in reading order). All axe scans are green with no exclusion, light and dark, desktop and mobile.
  - Bytes: measure the entry before and after. If task 1's delta plus this one passes 40 960 B, stop and ask C with bytes and options before commit (R10.3). Raise route caps by the measured entry delta where the build fails, and list each in the commit with "entry <before> -> <after> B".
  - Gate: as task 1.
  - Standing rules: as task 1.

- [x] 11 DocHead 320 px fix (Linux and macOS)
  - Deps: 2, 10
  - Isolation: worktree
  - Agent: any
  - Verify: standard; plus `web/e2e/a11y.spec.ts` "no horizontal scroll at 1440, 393 and 320" passes in the `ubuntu:24.04` non-root container and on macOS, and the test file is unchanged
  - Files: web/src/docs/docs.css, web/src/docs/DocHead.tsx, web/scripts/check-size.mjs
  - Purpose: design.md D14. R8.1, R8.2, G7. Design gate ruling (foreman msg_b9a239174378): for a font-metric cause, fix the layout so it holds on both platforms, never the test threshold.
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-11"`.
  - Input: `docs/specs/2026-11-29-web-w5/baseline.md` section 2 (the overflowing element and its cause on Linux).
  - Fix CSS at that element so content can wrap or shrink (e.g. `flex-wrap: wrap` on `.px-dochead__actions`, `min-width: 0` on flex children, `overflow-wrap: anywhere` on long text). Touch `DocHead.tsx` only if the cause is markup. Never change the test, the viewports or the fonts loaded. The commit message names the element and the cause.
  - Linux check: `timeout 30 docker info` must succeed (never start Docker Desktop; else ask C). One `ubuntu:24.04` container per `docs/specs/2026-11-29-auto-approve-default/evidence-local.md` "Method" "Linux", non-root, with a clean clone of this task's commit, and pnpm through the container-only wrapper from task 2 "Linux pnpm". Run `timeout 1800 pnpm -C web run e2e -- e2e/a11y.spec.ts` and record the exit and the 320 px `scrollWidth` of the docs view in worker_done.
  - Bytes: docs chunk css. Raise `CAPS["src/docs/DocsTab.tsx"]` and affected routes by the measured overrun, listed with entry before and after.
  - Cleanup: remove the container and its volume, and the clone.
  - Gate: as task 1.
  - Standing rules: as task 1.

- [x] 12 drag.spec.ts:581 flake at its cause
  - Deps: 2, 11
  - Isolation: worktree
  - Agent: any
  - Verify: standard; plus `--repeat-each=50` of `web/e2e/drag.spec.ts:581` is 0/50 fails on macOS and in the `ubuntu:24.04` non-root container, `retries` stays 0, no wait lengthened, no skip/fixme/slow added
  - Files: web/src/move/flow.ts, web/src/move/flow.test.ts, web/e2e/drag.spec.ts, web/scripts/check-size.mjs, docs/specs/2026-11-29-web-w5/baseline.md
  - Purpose: design.md D15. R9.1-R9.3, G8. Design gate ruling (foreman msg_b9a239174378): if the task 2 baseline is 0/50 on both platforms, make no code change, report the numbers to C and record the test as not reproduced.
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-12"`.
  - Input: `baseline.md` section 1 (counts, actual values, hypothesis).
  - If not reproduced (0/50 both): append "Not reproduced at <head sha>, no change" to `baseline.md` section 1, send worker_done with the numbers and change no other file.
  - Else:
    1. Confirm the cause with temporary request timestamps (never committed).
    2. If the gesture reads the item again for the `ev` of its own applied move (the leading hypothesis in D15), fix `move/flow.ts` `readPath()`: stop reading on the gesture's own send, or ignore that event. Unit test in `flow.test.ts`.
    3. If the extra read is legitimate app behaviour, fix the test to assert the settled read set deterministically (`expect.poll` on the count after the event is seen), never a longer wait.
    The commit message and `baseline.md` name the cause (race, timing or fake state).
  - After: 50x on macOS and in the Linux container (same method as task 11, pnpm through the container-only wrapper from task 2 "Linux pnpm"), recorded in `baseline.md` beside the baseline. 0/50 on both is required. If not, report to C with the counts, never raise `retries`.
  - Bytes: `flow.ts` is entry code. Measure the entry before and after. If it would pass 40 960 B, stop and ask C (R10.3). Raise route caps by the measured delta, listed in the commit.
  - Cleanup: remove the container and its volume, and the clone.
  - Gate: as task 1.
  - Standing rules: as task 1.

- [x] 13 axe W5 states and lazy-load spec
  - Deps: 12
  - Isolation: worktree
  - Agent: any
  - Verify: standard
  - Files: web/e2e/axe.spec.ts, web/e2e/w5-lazy.spec.ts, web/e2e/fake/fixtures.ts
  - Purpose: R11.1, R11.2, R10.1, RL6.
  - Prelude: as task 1 with `SCRATCH="$PWD/web/.cache/task-13"`.
  - `axe.spec.ts`: add a `W5_STATES` table, each entry a setup plus the scanned state, looped over `light` and `dark`, with desktop and mobile from the Playwright projects. States: charter view, charter empty, editor, editor with conflict, new-conflict guard, rulings, add ruling, retire confirm, context, add context, remove confirm, history, mobile tabs (rulings and context tab, mobile project only), DAG override dialog, revoke confirm, System with host/socket/terminals, Assignments with push time. Use the existing `scan()`. Every scan is green.
  - `w5-lazy.spec.ts`: `/project` fetches no editor, dialogs or history chunk until the gesture. The item page fetches no `confirm` chunk until Override or Take back is used. Each gesture chunk failing to load shows "Can't load this dialog" with Retry, and Retry works (precedent `web/e2e/w4-lazy.spec.ts`).
  - Gate: as task 1.
  - Standing rules: as task 1.

- [x] 14 Closeout
  - Deps: 13
  - Agent: any
  - Verify: every criterion R1.1-R11.6 plus C1, C2 (A and B) and C3 has a row; every test name in the table is found with `grep -n` in its file at the closeout head; every cap row matches web/scripts/check-size.mjs at head; follow-ups list holds the C2 Rust follow-up, NG7 footprint footer and charter image upload, and the rename limit
  - Files: docs/specs/2026-11-29-web-w5/closeout.md
  - Purpose: R11.6, the requirements gate (NG7 follow-ups) and the C2 ruling (Rust follow-up). Runs in the spec checkout. No code change.
  - Sources: requirements.md, design.md ("Requirement-to-test table", DV1-DV7, D1-D15), baseline.md, `git log` of the spec branch (commit messages carry entry and cap bytes), web/scripts/check-size.mjs at head.
  - closeout.md sections:
    1. Requirement-to-test table. Every criterion maps to a test name and file. R6.3 server rows cite `charter_human_only`, `ruling_actor_table`, `context_actor_table` (`crates/pernix-rules/tests/project.rs`), `actor_table` (`crates/pernix-rules/tests/pr.rs`), `override_needs_fm_or_h_and_reason` (`crates/pernix-rules/tests/dag.rs`), `ui_override_grants_round`, `ui_override_refusals` (`crates/pernix-daemon/tests/commands.rs`). A criterion without a test says why.
    2. Bundle table: entry per commit (before and after), every cap raised with before, after and reason, and the RK1 measurement with C's ruling.
    3. Deviations DV1-DV7, plus any found in tasks.
    4. Causes found: D14 element and cause, D15 cause or "not reproduced", with the 50x counts per platform.
    5. Stated limits: the rename limit (R2.4: after an Orca project rename, items and project data keep the old name, the new name's page shows nothing until written, and the old data is readable from the CLI `--project <old>` and the board filter, not this page's selector); DL1, DL2, SL1, SL4 from project-store.
    6. Follow-ups: Rust: save-charter refuses when `resolves` != full conflict set (C2, foreman msg_138317c3b89a); NG7 footprint footer (`SystemStatus` fields); charter image upload (project attachment route); stable project id (project-store FU5).
    7. CI evidence: the coordinator's one-off at PR head, macOS + Linux `ubuntu:24.04` non-root (not run in this task).
  - Standing rules: as task 1. Write only closeout.md.
