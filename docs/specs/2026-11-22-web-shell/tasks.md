---
status: approved
createdAt: 2026-11-22T07:43:34Z
updatedAt: 2026-11-22T09:25:13Z
approvedAt: 2026-11-22T07:46:43Z
completedAt: 2026-11-22T09:25:13Z
---

# Tasks: Web shell

**Spec ID:** 2026-11-22-web-shell
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

## Record-only amendment (requirements.md is frozen)

- **AM1 R6.1** (foreman ruling at design approval, 2026-11-22): read "exactly one `EventSource` on `/api/events` per tab" as "exactly one SSE connection on `/api/events` per tab" (fetch-streamed, design DS1). Changes no requirement. Placed here because the approved-doc hook refuses edits to requirements.md.

## Rules every task carries

- Edit only the task's Files. Never edit `crates/`, `Cargo.toml`, `Cargo.lock`, cargo CI jobs (spec cli P6 owns them), `web/src/api/*` (generated; P6 may add optional fields such as `RepoRow.path`: code and fixtures tolerate extra optional fields), or approved spec docs. A wrong generated type or route -> `orca orchestration ask`, never Rust edits.
- Tests: scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`, listeners on `127.0.0.1` ephemeral ports only. Never run the real `orca`, `claude`, `agy`, `opencode` or `pernixd`; never touch the human's repos, `~/.gitconfig`, gh auth, SSH keys; never push.
- Headless only: no visible window, no installed browser or profile, no Claude-in-Chrome or computer-use, no `sudo`, `osascript`, `security`, `sfltool`. Playwright browsers only from Playwright's own CDN into `web/.cache/ms-playwright`.
- No real user name, home path, private repo name or token-shaped literal in committed files. Commits without co-author lines.
- New deps pinned exact, >= 14 days old at install. UI texts exactly as design.md (Shell table, Pages, DV1-DV4); never internal state names as UI text.
- Run in `web/`: `npm run typecheck && npm run lint && npm test && npm run build` must pass at the end of every task.

## Tasks

- [ ] 1 Tooling, config and CI job
  - Files: web/package.json, web/package-lock.json, web/tsconfig.json, web/vite.config.ts, web/.gitignore, web/playwright.config.ts, web/scripts/e2e.mjs, web/scripts/check-size.mjs, web/scripts/check-size.test.mjs, .github/workflows/build.yml
  - Verify: in web/: npm ci && npm run typecheck && npm run lint && npm test && npm run build (prints size table, passes) && npm run e2e:install (chromium headless shell lands in web/.cache/ms-playwright, no prompt); git diff shows no file outside Files
  - Purpose: every shared config edit in one task so later tasks touch disjoint files (design "Files", "Dependencies", "Budgets", "End-to-End Testing" runner, "CI").
  - Add dev deps `@playwright/test` `1.65.0` and `@types/node` newest `22.x` >= 14 days old (exact pins); `npm install` updates the lockfile.
  - `package.json` scripts: `"build": "vite build && node scripts/check-dist.mjs && node scripts/check-size.mjs"`, `"e2e": "node scripts/e2e.mjs"`, `"e2e:install": "node scripts/e2e.mjs install"`; `test` stays `vitest run`.
  - `tsconfig.json`: `include` adds `e2e`, `playwright.config.ts`, `scripts`; `lib` adds `DOM.Iterable`; `types` covers node for e2e and scripts only if needed by `tsc` (keep `src` DOM-only where possible).
  - `vite.config.ts`: `test.include` adds `src/**/*.test.ts`; keep `environment: "node"`.
  - `web/.gitignore`: `.cache/`, `test-results/`, `playwright-report/`.
  - `playwright.config.ts`: `testDir: "e2e"`, `use: { headless: true, browserName: "chromium", permissions: ["clipboard-read", "clipboard-write"] }`, no `channel`, no `executablePath`; projects `desktop` (1440 x 900) and `mobile` (393 x 852, `isMobile`, `hasTouch`, `deviceScaleFactor: 3`); `forbidOnly: !!process.env.CI`; `retries: 0`.
  - `scripts/e2e.mjs`: env = `process.env` minus `CLAUDE_CONFIG_DIR` and every `ORCA_*`; `HOME` and `USERPROFILE` = `web/.cache/home` (mkdir -p); `PLAYWRIGHT_BROWSERS_PATH` = `web/.cache/ms-playwright`; argv `install` -> `playwright install --only-shell chromium` (no `--with-deps`); else `playwright test ...rest`; spawn local `node_modules/.bin/playwright` (`.cmd` on Windows), `shell: false`, exit with child code.
  - `scripts/check-size.mjs`: export `measure(dir)` = per-file gzip level 9 sizes of every `dist/**/*.js`, `dist/**/*.css` (includes `dist/theme-boot.js` once it exists); budget `40960` B total; print each file and total; exit 1 over budget. `check-size.test.mjs`: sum, gzip, over-budget failure on synthetic files in a temp dir.
  - `build.yml` job `web`: after `npm run build` append `- run: npm run e2e:install` and `- run: npm run e2e`. No other job touched. Note in the step comment: Linux leg may need `npx playwright install-deps chromium` (runner only) if the shell fails to launch; add it only if CI proves it.

- [ ] 2 Typed API client and SSE stream
  - Deps: 1
  - Files: web/src/client/http.ts, web/src/client/routes.ts, web/src/client/sse.ts, web/src/client/stream.ts, web/src/client/http.test.ts, web/src/client/sse.test.ts, web/src/client/stream.test.ts, web/src/client/api-guard.test.ts
  - Verify: in web/: npm run typecheck && npm run lint && npm test (client suites green) && npm run build; grep shows no `type`/`interface` in web/src/client duplicating a name exported from web/src/api
  - Purpose: requirements R5, R6 (AM1); design DS1, DS2, DS10, "client/http.ts", "client/routes.ts", "client/sse.ts and client/stream.ts".
  - `http.ts`: `Fail`, `Result<T>`, `call<T>(method, path, opts)` exactly as design. No import of `live.ts`: expose `configureClient({ writable: () => boolean, onAuth: (e: Error) => void })` (defaults: writable true, onAuth no-op); `live.ts` (task 4) wires it. Mutations (`mutate: true`) check `writable()` first -> `{type:"offline"}`, nothing sent; send `Idempotency-Key`. 204 -> `undefined`. Non-2xx: JSON with string `kind` + object `detail` -> `{type:"api"}` else `{type:"http"}`; fetch reject -> `{type:"network"}`. 401 + `kind === "auth"` -> `onAuth`. Never throws. `credentials: "same-origin"`, relative URLs, `encodeURIComponent` path params.
  - `routes.ts`: one function per row of design "client/routes.ts" (R5.1) with request/response types imported from `../api`; no CLI-only routes; `exchange` and `render` not offline-gated; `action()` binds one `crypto.randomUUID()` key reused across retries. Confirm each response type against `crates/pernix-api/src/routes.rs` handlers (read only); mismatch -> ask.
  - `sse.ts`: incremental parser per design (CR/LF/CRLF, chunk splits at any offset, comments, multi-line `data`, `id`, BOM).
  - `stream.ts`: `openStream(since, handlers, deps)` over injected `fetch` with `AbortController`, `Accept: text/event-stream`, `?since=` when set; status 401 -> parse body -> `onAuth`; other non-2xx -> `onDown("status")`; reject -> `onDown("network")`; body end -> `onDown("end")`; 35 s silence watchdog reset on every chunk (comments included) -> abort + `onDown("silent")`; `ev` parsed once, boot change vs last id -> `onResync()` before `onEvent`; malformed JSON -> `onResync()`; `resync` frame -> `onResync()`.
  - Tests: design "Unit Testing" bullets for `sse.test.ts`, `stream.test.ts` (fake fetch with controllable `ReadableStream`, `vi.useFakeTimers`), `http.test.ts`; `api-guard.test.ts`: every `src/api/*.ts` except `index.ts` starts with the ts-rs / gen-ts header line; no file under `src/` outside `src/api/` has `export type|interface <Name>` where `<Name>` is a generated type name (R5.2).

- [ ] 3 Design-system UI kit
  - Deps: 1
  - Files: web/src/ui/tokens.css, web/src/ui/base.css, web/src/ui/icons.ts, web/src/ui/media.ts, web/src/ui/Icon.tsx, web/src/ui/Button.tsx, web/src/ui/IconButton.tsx, web/src/ui/Avatar.tsx, web/src/ui/CountBadge.tsx, web/src/ui/NavItem.tsx, web/src/ui/Connection.tsx, web/src/ui/Menu.tsx, web/src/ui/Dialog.tsx, web/src/ui/BottomSheet.tsx, web/src/ui/Overlay.tsx, web/src/ui/Toast.tsx, web/src/ui/Banner.tsx, web/src/ui/EmptyState.tsx, web/src/ui/ErrorPage.tsx, web/src/ui/Skeleton.tsx, web/src/ui/CodeBlock.tsx, web/src/ui/ui.css, web/src/ui/drift.test.ts, web/src/ui/ui.test.tsx
  - Verify: in web/: npm run typecheck && npm run lint && npm test (drift + ui suites green) && npm run build; manual compare of each component against design/exports PNGs named in the task (05.1, 02.1, 03.2, 07.1, 07.2, 07.3, 08.1, 08.2) recorded in the worker_done body
  - Purpose: requirements R8.1, R9.1, R9.4, R10.3-R10.7; design DS4, DS6, "Accessibility", Code Reuse "Design tokens", "Icons", "Component specs".
  - `tokens.css`: every `COLOR` (incl. `status/*`, `flag/*`), `SPACE`, `RADIUS`, `SHADOW` and `TYPE` value of `design/build/core.py` as custom properties; light on `:root`, dark on `[data-theme=dark]` and `@media (prefers-color-scheme: dark) { :root:not([data-theme=light]) }`; font stacks per DS6. No literal hex outside tokens.css.
  - `base.css`: reset, `body` canvas + ink, focus ring `:focus-visible { outline: 1px solid var(--accent-solid); box-shadow: 0 0 0 3px var(--accent-ring) }`, `.px-sr-only`, reduced-motion rule.
  - `icons.ts`: paths for board, inbox, folder, pulse, plus, chevron-left, more, close, alert, link, copy, check copied from `design/build/sheets_a.py` `ICONS`; `Icon` renders `<svg viewBox="0 0 16 16" aria-hidden="true">` stroke `currentColor` 1.5, round caps and joins (filled flag respected).
  - `media.ts`: `useMobile()` via `matchMedia("(max-width: 639.98px)")` with change listener (SSR-safe default false).
  - Components per design.md "Shell" table and `design/build/sheets_b.py` / `sheets_c.py`: Button (Primary, Secondary, Ghost, Danger x Md, Sm, Touch; disabled), IconButton (requires `label` prop -> `aria-label`), Avatar (Human letter circle Sm/Md), CountBadge, NavItem (Default/Hover/Active, `aria-current`), Connection (Connected "pernixd", Reconnecting "Reconnecting…", Offline "pernixd offline" pill), Menu (radio items + action items, arrow keys, Enter/Space, Escape, focus return), Dialog (Sm 400, Md 560) and BottomSheet (`role="dialog" aria-modal="true" aria-labelledby`, focus trap, Escape, focus return, `inert` siblings), Overlay (Dialog >= 640 px, BottomSheet below), Toast (Success, Error, Info) and a `role="status"` host, Banner (Info, Warning, Error, Success; Desktop with action slot, Mobile without), EmptyState (Page, Mobile; icon, title, body, action), ErrorPage (Desktop, Mobile; title, body, command, Primary action, footnote), Skeleton (line; static under reduced motion), CodeBlock.
  - `drift.test.ts`: parse `design/build/core.py` (`COLOR`, `STATUS`, `flag/*`, `SPACE`, `RADIUS`, `SHADOW`) and `design/build/sheets_a.py` (`ICONS`) with regex over the dict lines (path from `import.meta.url`), compare with `tokens.css` and `icons.ts`; fail naming the token or icon.
  - `ui.test.tsx` (`preact-render-to-string`): IconButton has `aria-label`; Dialog/BottomSheet render `role="dialog"` + `aria-modal` + labelled heading; Connection renders each word; NavItem active has `aria-current="page"`.

- [ ] 4 Live store, theme and theme boot
  - Deps: 2
  - Files: web/src/store.ts, web/src/live.ts, web/src/theme.ts, web/public/theme-boot.js, web/index.html, web/src/store.test.ts, web/src/live.test.ts, web/src/theme.test.ts
  - Verify: in web/: npm run typecheck && npm run lint && npm test (live, store, theme suites green) && npm run build (dist/theme-boot.js present and counted by check-size)
  - Purpose: requirements R1.5, R1.8, R4, R6.1-R6.7, R7.1-R7.5, R7.8, R9.2, R9.3; design DS2, DS5, DS8, DS9, "Connection state machine", "live.ts", "store.ts", "Theme".
  - `store.ts`: `store<T>`, `useStore` per design.
  - `live.ts`: `Conn`, `LiveState`, `live`, `subscribe`, `onResync`, `useLive`, `useBoard` per design; calls `configureClient` (task 2) with `writable` and `onAuth -> live.sessionEnded()`. State machine exactly as the design diagram; retry schedules: Reconnecting every 1 s until 10 s since first failure then `offline`; `offline` every 5 s; `no-data` 5 s, 10 s, then every 30 s; `session-ended` every 5 s; `retryNow()` runs the next attempt at once. Attempt = `openStream(lastId)`. `starting`/`no-data` reach `ready` only after a board read 200 following the first `resync`. Board re-read on `resync`, boot change, and 500 ms trailing debounce after `ev`; one in flight, pending coalesces. `needsYou` = entries with a `waiting-human` flag. `login` from `client.system()` once after first `ready`. `lastDataAt` = last chunk or board 200. `sessionDialog` per design (data present; dismissed stays until a later `ready`). Subscriber errors caught, `console.error` once per subscriber. `start()` idempotent; not called on `/open` (task 5 calls it after exchange). No timer runs in `ready`.
  - `theme.ts`: `Theme`, `getTheme`, `setTheme`, `useTheme`; key `pernix.theme`; storage wrapped in try/catch; `dataset.theme` set for light/dark, removed for system.
  - `public/theme-boot.js`: classic script, same logic as `setTheme` read path, < 300 B; `index.html` loads it in `<head>` before module script: `<script src="/theme-boot.js"></script>`. No inline script or style anywhere.
  - Tests: `live.test.ts` covers every transition of the design diagram with fake stream and fake client (`vi.useFakeTimers`): retry schedules, `since` = last id on reconnect and null after resync, writable flag per state, badge count + debounce coalescing, dismissed dialog not reopened, login fallback null; `store.test.ts`; `theme.test.ts` (fake storage that throws -> system).

- [ ] 5 Router, route table and pages
  - Deps: 3, 4
  - Files: web/src/router.ts, web/src/routes.ts, web/src/pages/Open.tsx, web/src/pages/Placeholder.tsx, web/src/pages/NotFound.tsx, web/src/pages/pages.css, web/src/router.test.ts, web/src/pages/pages.test.tsx
  - Verify: in web/: npm run typecheck && npm run lint && npm test (router + pages suites green) && npm run build
  - Purpose: requirements R2, R3; design "routes.ts and router.ts", "Pages", DV3.
  - `routes.ts`: `RouteKey`, `Route`, table exactly as design (paths, nav, mobile header kind, title, W1 page); param regexes `it_[0-9a-f]{10}`, `at_[0-9a-f]{10}`, tab set; `new`/`edit` before `:id`; one module W2-W4 edit by swapping `page` (R2.7).
  - `router.ts`: `match`, `navigate(to, {replace})` (pushState/replaceState with `{px: true}` state), `useRoute`, `Link` (same-origin, button 0, no modifiers, no target), popstate, trailing-slash replace, `/` -> replace `/board`, after commit `document.title` and focus `main h1[tabindex="-1"]` (not on initial load), `scrollTo(0, 0)`.
  - `Open.tsx`: token from `#t=`, `history.replaceState(null, "", "/open")` before the request; token only in a closure; states opening / dead / unreachable with texts from design "Pages"; 204 -> `navigate("/board", {replace: true})` + `live.start()`; 401 or other 4xx -> dead; network or 5xx -> unreachable, retry every 5 s with the same token plus Retry now and countdown. Copy action uses `navigator.clipboard.writeText("pernix open")` with success/error toast texts of DV4 (through the toast host from task 3).
  - `Placeholder.tsx` (`h1 tabindex=-1` = name; EmptyState body "This page is not available yet."), `NotFound.tsx` ("Page not found", "There is nothing at this address.", Secondary "Go to board").
  - Tests: `router.test.ts` every R2.1 row, regex rejects, precedence, trailing slash, unknown -> not-found, titles; `pages.test.tsx` (render-to-string) placeholder and not-found texts, Open states with stubbed client (token never in any URL passed to fetch other than the exchange body).

- [ ] 6 Shell layout, overlays and app entry
  - Deps: 5
  - Files: web/src/shell/Shell.tsx, web/src/shell/TopBar.tsx, web/src/shell/MobileHeader.tsx, web/src/shell/TabBar.tsx, web/src/shell/AvatarMenu.tsx, web/src/shell/SessionEnded.tsx, web/src/shell/NoData.tsx, web/src/shell/OfflineBanner.tsx, web/src/shell/Toasts.tsx, web/src/shell/SkipLink.tsx, web/src/shell/HeaderSlot.tsx, web/src/shell/shell.css, web/src/shell/shell.test.tsx, web/src/app.tsx, web/src/main.tsx, web/src/app.test.tsx
  - Verify: in web/: npm run typecheck && npm run lint && npm test && npm run build (size table under 40960 B); visual compare against design/screens/system/exports/00 App shell and navigation/* and 13 First open and session/* recorded in worker_done body
  - Purpose: requirements R1, R4, R7.1-R7.7, R8, R10; design "Shell" table, "Accessibility", DV1, DV2, DV4.
  - `Shell.tsx`: renders per design "Shell" table for every `Conn` x width x route; `main id="main" tabindex="-1"`; `header` landmark; `performance.mark("pernix:ready")` once on first commit in `ready`.
  - `TopBar.tsx` (52 px; logo, "Pernix", "Mission Control", NavItems with icons board/inbox/folder/pulse, Connection, New item Secondary disabled unless `ready`, AvatarMenu; No-session variant logo only), `MobileHeader.tsx` (Root: logo, "Pernix", Connection, New IconButton "New item"; Detail: back IconButton "Back" + item id mono + `HeaderSlot` for More; Form: back + title; No session), `TabBar.tsx` (four destinations, badge, fixed, safe-area insets), `nav aria-label="Main"`; badge label folded into link name "Needs you, N waiting"; badge hidden at 0.
  - `AvatarMenu.tsx`: Avatar Human with `(login?.[0] ?? "Y").toUpperCase()`; Menu: Theme radio Light/Dark/System + "Copy pernix open". Desktop only.
  - `SessionEnded.tsx`: heading "Your session ended", summary DV1 "This browser session has ended. Your items are safe. Run `pernix open` in a terminal to continue." (`<code>pernix open</code>`), CodeBlock `$ pernix open`, Primary "Copy pernix open"; Overlay (Dialog Sm / BottomSheet) when data exists, close + Escape -> `live.dismissSessionDialog()`; centred card under logo-only top bar when no data (DV2).
  - `NoData.tsx`: ErrorPage under Offline top bar, texts per design, Retry now -> `live.retryNow()`, "Retrying in N s" from `retryAt`.
  - `OfflineBanner.tsx`: Error Banner "Can't reach pernixd" / "Showing data from HH:MM. Changes are off until it reconnects." (local 24 h from `lastDataAt`), Retry on desktop only, `role="alert"` once per entry.
  - `Toasts.tsx`: host; Reconnecting Info toast (desktop "Connection dropped. Reconnecting to pernixd…", mobile "Reconnecting to pernixd…") while `reconnecting`.
  - `SkipLink.tsx`: "Skip to content" -> `#main`, first focusable. `HeaderSlot.tsx`: portal target for the item page More control (empty in W1).
  - `app.tsx`: `<Shell><RouteView/></Shell>`; `main.tsx`: render + `live.start()` unless path is `/open`; import `ui/base.css`, `ui/tokens.css`.
  - Tests: `shell.test.tsx` (render-to-string with stubbed live state) for each Conn: texts, disabled New item, badge label, no internal state names in output (`starting`, `no-data`, `session-ended`, `waiting-human`, route keys); `app.test.tsx` replaces the scaffold test.

- [ ] 7 Fake API server and e2e harness
  - Deps: 1
  - Files: web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/test.ts, web/e2e/clock.ts, web/e2e/fake.spec.ts
  - Verify: in web/: npm run typecheck && npm run lint && npm run build && npm run e2e -- e2e/fake.spec.ts (both projects green, headless, browsers from web/.cache)
  - Purpose: requirements R11.2, R11.4; design DS11, DS12, "End-to-End Testing" (Fake API, keepalive, down scope, advance helper).
  - `server.ts`: `startFake({ dist, keepaliveMs? }) -> Promise<Fake>` on `127.0.0.1:0` (`node:http`). Static `dist/` + SPA fallback (non-`/api`, non-asset path -> `index.html`). Every R5.1 route with typed fixtures; `/api/events` with boot (hex) + ring + `since` replay/resync per engine-api (no cursor -> `event: resync\ndata: {}\n\n` first; `id: <boot hex>-<pos>`; `event: ev`); cookie `pernix_session` (`HttpOnly; SameSite=Strict; Path=/`) from `POST /api/session` with a one-use token (204), else 401 `{kind:"auth", detail:{auth:"link-invalid"}, message}`; API without valid cookie -> 401 `session-ended`; R5.10 headers on every response (`Content-Security-Policy: default-src 'self'`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`, `Cache-Control: no-store` on API). Later amended: the cookie name now carries the UI port (`docs/specs/2026-11-26-embed-web/requirements.md` R1.6, P97).
  - `Fake` methods exactly as design: `issueToken`, `endSessions`, `setBoard`, `setSystem`, `emit`, `resync`, `newBoot`, `dropStreams`, `keepalive(): Promise<void>`, `streams()`, `down(on)`, `requests`, `url`, `close()`. Keepalive only through `keepalive()` unless `keepaliveMs` given (no spec sets it). `down(true)` affects only `/api/*` and `/healthz`: destroys open event-stream sockets and each later API socket on arrival; static and SPA fallback keep serving.
  - `fixtures.ts`: `Board`, `SystemStatus`, `EventView`, `ItemView` etc. built with `satisfies <GeneratedType>` so `tsc` fails on drift; one board with 7 `waiting-human` entries (badge) and helpers to build `EventView`s.
  - `test.ts`: `test.extend<{ fake: Fake }>` starting one fake per test (`dist` = `web/dist`, requires `npm run build` first), `baseURL` = fake url; console error / `pageerror` / CSP violation collectors (`addInitScript` listener for `securitypolicyviolation`) failing the test.
  - `clock.ts`: `advance(page, fake, ms)` = `for (let left = ms; left > 0; left -= step) { await fake.keepalive(); step = Math.min(10_000, left); await page.clock.runFor(step) }`.
  - `fake.spec.ts`: harness self-test with a static page only (does not need shell features): static and SPA fallback serve during `down(true)`; `/api/board` 401 without cookie; token exchange sets cookie; SSE first frame `resync`; `since` replay; `newBoot` -> resync; `keepalive()` resolves.

- [ ] 8 Playwright smoke specs
  - Deps: 6, 7
  - Files: web/e2e/open.spec.ts, web/e2e/routes.spec.ts, web/e2e/badge.spec.ts, web/e2e/connection.spec.ts, web/e2e/session.spec.ts, web/e2e/theme.spec.ts, web/e2e/a11y.spec.ts, web/e2e/budget.spec.ts, web/src/live.ts, web/src/router.ts, web/src/pages/Open.tsx, web/src/shell/Shell.tsx, web/src/shell/TopBar.tsx, web/src/shell/MobileHeader.tsx, web/src/shell/TabBar.tsx, web/src/shell/AvatarMenu.tsx, web/src/shell/SessionEnded.tsx, web/src/shell/NoData.tsx, web/src/shell/OfflineBanner.tsx, web/src/shell/Toasts.tsx, web/src/shell/shell.css
  - Verify: in web/: npm run build && npm run e2e (all specs, desktop + mobile, headless) green twice in a row; first-render value printed by budget.spec.ts quoted in worker_done body
  - Purpose: requirements R11.3, R12.2, idle NFR; design "End-to-End Testing" specs list, "Budgets".
  - Cases exactly as design "Specs" bullet (both projects unless noted): open, routes, badge, connection (incl. watchdog: `runFor(36_000)` with no keepalive -> Reconnecting -> Connected; Offline recovery via `advance` in 5 s steps), session (DV1 text; second-page `issueToken` recovery without reload; no-data card), theme (desktop menu; persistence across reload; no flash: computed `--canvas` at `DOMContentLoaded`; `emulateMedia`), a11y (skip link, Tab order, menu and dialog trap/Escape/focus return, landmarks, icon names, `scrollWidth <= innerWidth` at 1440, 393, 320), budget (desktop only: median of 5 cold loads of `pernix:ready` `startTime`, assert <= 1500 ms and print; idle: `advance(page, fake, 120_000)` then no new `/api/*` or `/healthz` request and `fake.streams() === 1`).
  - Every test that moves the page clock past 30 s while expecting `ready` uses `advance`; only the watchdog case skips keepalives.
  - Shell bugs these specs expose: fix them in the listed `web/src/` files (minimal change, keep their unit tests green and extend them for the bug); any other file -> ask the coordinator. Never weaken a spec to pass.
