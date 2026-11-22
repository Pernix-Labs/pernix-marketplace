---
status: approved
createdAt: 2026-11-22T07:33:17Z
updatedAt: 2026-11-22T07:36:02Z
approvedAt: 2026-11-22T07:36:02Z
---

# Requirements: Web shell

**Spec ID:** 2026-11-22-web-shell
**Author:** architect worker, task_352a22952941

## Introduction

Breakdown row W1 of Pernix (`proposal.md` §4). Fills `web/` and the `web` job of `.github/workflows/build.yml`. Delivers the Preact SPA frame every later web spec builds in: app shell and navigation (design page 00), first open and session (page 13), typed API client over `web/src/api/*.ts`, SSE client for `/api/events` with per-boot replay and resync, routes for every screen of `design/INDEX.md` with placeholder pages, responsive desktop and mobile layout, light and dark themes, accessibility basics, connection error and offline states, headless Playwright smoke tests against a fake API server, bundle-size test. One PR, merges and passes tests alone.

Contracts built on: engine-api `design.md` (routes table, SSE frame, auth R5, error mapping R6.5, headers R5.10), platform-skeleton (Vite + Preact scaffold, `check-dist.mjs`, web CI job), design system 2.1 (`design/README.md`), screen notes `design/screens/system/build.py` (00, 13), `design/screens/board/build/notes.py` (01 data states).

## Alignment with Product Vision

- K1, K14: UI is one client of the one API; the shell adds no write path the CLI lacks.
- K21, ruling 2026-11-17 "Approved": designs 2.1 are the visual contract; shell follows pages 00 and 13 exactly.
- Ruling Q1 a: Mobile = same SPA in a narrow window on this Mac, loopback only. Ruling (P41): no account login; one-time token + cookie.
- K18: bundle and first-render budgets stated in design.md and tested; no polling while connected.

## Goals

- **G1.** `web/` builds an SPA with the page-00 shell: desktop top bar, mobile root/detail/form header and tab bar, four destinations, Needs you badge, New item, avatar menu.
- **G2.** Every screen of `design/INDEX.md` that is a page has a route; screens owned by W2-W4 render a placeholder page inside the shell.
- **G3.** Page-13 flow works: `/open#t=<token>` -> `POST /api/session` -> board; Link no longer works; Session ended; Daemon unreachable.
- **G4.** One typed API client covers every UI-listener route using only generated types from `web/src/api/`.
- **G5.** One SSE client delivers `/api/events` to pages with replay inside a boot and `resync` otherwise; connection state (Connected, Reconnecting, Offline) drives shell UI and write gating.
- **G6.** Light, dark and system themes; desktop and mobile layouts; landmarks, keyboard navigation, visible focus.
- **G7.** `npm test` runs unit tests; `npm run e2e` runs headless Playwright smoke on desktop and mobile viewports against a loopback fake API server; build fails over the bundle budget; web CI job runs all of it.

## Non-goals

- **NG1.** Board, filter bar, cards, create/edit form, transition dialogs (01, 02, 07, 09). W2.
- **NG2.** Item page content: detail, docs, threads, reports, annotation editor, attachments (03-06, 14). W2/W3 per `proposal.md` §4.
- **NG3.** Needs you list, Project page, System status content, assignment and start (08, 10, 11, 12). W4. The shell still owns the Needs you badge (R1.5) and the no-data error page (R7.6) those screens share.
- **NG4.** Any Rust, `crates/`, `Cargo.*`, cargo CI jobs. P6 runs in parallel and owns them. Route or type defects go to the coordinator as open questions.
- **NG5.** Serving the SPA from `pernixd` (history fallback, ETag, compression). P10.
- **NG6.** Phone access over the network, TLS, account login. Ruling Q1 a.
- **NG7.** Sign-out in the UI. Design 00 notes: closing a session is `pernix session revoke`.
- **NG8.** Offline writes or a write queue. Design 00: writes are off while not connected.
- **NG9.** Durable event cursors. P7; UI recovers by `resync` (engine-api D4).

## Requirements

### Requirement 1: App shell and navigation (design 00)

**User Story:** As the human, I want one frame with the four destinations and the connection state on every page, so that I always know where I am and whether data is live.

#### Acceptance Criteria

1. WHEN viewport width >= 640 px AND a session exists THEN shell SHALL render the design-00 desktop Top bar: logo with "Pernix" and "Mission Control", destinations Board, Needs you, Project, System, Connection, New item (Secondary), human avatar. No side bar.
2. WHEN viewport width < 640 px AND route is a destination THEN shell SHALL render the Mobile header Root (logo, "Pernix", Connection, New icon button) and the Mobile tab bar with the same four destinations.
3. WHEN viewport width < 640 px AND route is an item page THEN shell SHALL render the Mobile header Detail (back, item id, More slot the page fills) and no tab bar; WHEN route is the create or edit page THEN the Mobile header Form.
4. WHEN a route belongs to a destination THEN its destination SHALL show the Active state with `aria-current="page"`; item, create and edit pages mark Board active.
5. WHEN board data is loaded THEN Needs you SHALL show a Count badge = number of `GET /api/board` entries (no project/repo filter) whose `flags` contain kind `waiting-human`; count 0 hides the badge. WHEN an event arrives THEN badge SHALL be recomputed from a fresh board read within the debounce design.md fixes.
6. WHEN New item is activated THEN shell SHALL navigate to the create route. IF connection is not Connected THEN New item SHALL be disabled (desktop) or dimmed and inert (mobile).
7. WHEN the avatar is activated (desktop) THEN a menu SHALL offer theme Light, Dark, System (current marked) and Copy pernix open. No sign-out item. The mobile header has no avatar (design 00); the theme chosen applies at every width.
8. The human avatar SHALL be the design-system Human letter avatar with the uppercased first letter of the first own login (`GET /api/system` `sync.ownLogins[0]`); IF none THEN "Y" (You).
9. WHEN Copy pernix open is activated anywhere THEN shell SHALL write `pernix open` to the clipboard and show a Success toast; IF the clipboard write fails THEN an Error toast naming the command.
10. Shell SHALL NEVER render internal identifiers as UI text: no spec ids (W1-W4), connection-machine state names, flag kind slugs, route keys or error kind slugs.

### Requirement 2: Routing

**User Story:** As the human, I want each screen at its own URL, so that reload, back/forward and links work.

#### Acceptance Criteria

1. Shell SHALL route these paths (History API, no hash routing except the `/open` token fragment):

   | Path | Screen (`design/INDEX.md`) | Content owner |
   |---|---|---|
   | `/` | redirect (replace) to `/board` | W1 |
   | `/open` | 13 First open and session | W1 |
   | `/board` | 01 Board, 02 Filter bar, 09 dialogs | W2 |
   | `/needs-you` | 10 Needs you | W4 |
   | `/project` (selected project in query) | 11 Project | W4 |
   | `/system` | 12 System status | W4 |
   | `/items/new` | 07 Create | W2 |
   | `/items/{id}` | 03 Item detail (Overview), 08 | W2 |
   | `/items/{id}/{tab}`, tab in `docs threads reports history assignments` | 04, 05, 06, history, 08 | W2-W4 |
   | `/items/{id}/edit` | 07 Edit | W2 |
   | `/items/{id}/attachments/{at}` | 14 Markdown annotation | W3 |

2. WHEN a route's content is not built THEN shell SHALL render a placeholder page inside the shell: page heading with the screen name and an Empty state (Page size on desktop, Mobile size under 640 px). Placeholder text SHALL NOT name specs, tasks or internal states.
3. IF a path matches no route, or `{id}` is not `it_` + 10 lowercase hex, or `{tab}` is not in the set THEN shell SHALL render a not-found Empty state with an action back to Board.
4. WHEN a page loads directly at any route (reload, pasted URL) THEN the same page SHALL render after session and data checks, with no redirect to `/board`.
5. WHEN an in-app link is activated THEN navigation SHALL be client-side (no full reload); browser back/forward SHALL restore the previous route.
6. WHEN the route changes THEN `document.title` SHALL be "<screen name> · Pernix" ("<item id> · Pernix" on item pages) and focus SHALL move to the new page's main heading.
7. Route table SHALL be one module that W2-W4 extend by replacing a placeholder with a page component, without editing shell components.

### Requirement 3: First open (design 13)

**User Story:** As the human, I want `pernix open` to land me on the board with no sign-in, so that the UI is one command away and the token never lingers.

#### Acceptance Criteria

1. WHEN `/open` loads with fragment `#t=<token>` THEN shell SHALL read the token into memory, remove the fragment from the address bar with `history.replaceState` before any request, and `POST /api/session` with `SessionExchange { token }`.
2. WHILE the exchange is pending THEN shell SHALL show Opening: Top bar with logo only (No session state), the Opening card ("Opening your board", body, skeleton progress bar, `location.host` in mono), no spinner.
3. WHEN the exchange returns 204 THEN shell SHALL replace the history entry with `/board` and render it with the full shell.
4. IF the exchange returns 401 (`auth` / `link-invalid`) OR `/open` has no token THEN shell SHALL show Link no longer works: Empty state "This link no longer works", design body, one Secondary action Copy pernix open. Shell SHALL NOT distinguish wrong, used or expired.
5. IF the exchange fails with a network error or 5xx THEN shell SHALL show the bare Daemon unreachable Error page (logo-only top bar, "Can't reach pernixd", command `pernix daemon status`, Primary Retry now, "Retrying in N s" countdown), retry the same exchange every 5 s and on Retry now, and continue as 3 or 4 on answer.
6. The token SHALL NEVER be written to storage, logs, the console, a URL query, or any request other than the exchange body.

### Requirement 4: Session ended (design 13)

**User Story:** As the human, I want a lost session to keep what I was looking at and tell me how to get back in, so that nothing looks broken or lost.

#### Acceptance Criteria

1. WHEN any API request or the event stream gets 401 with kind `auth` THEN shell SHALL enter Session ended: keep last data on screen, set every page read-only (same gating as Offline, R7.4), Connection shows offline.
2. WHEN Session ended starts AND data is on screen THEN shell SHALL show the Session ended Dialog (Sm) on desktop or Bottom sheet on mobile: heading "Your session ended", summary per open question Q1, Code block `$ pernix open`, Primary Copy pernix open, close button.
3. WHEN the dialog is closed (close button or Escape) THEN shell SHALL keep the read-only stale page and not reopen the dialog until a new 401 follows a recovered session.
4. IF no data was ever loaded in this tab AND a request gets 401 THEN shell SHALL render the same heading, summary, command and action as a centred card under the logo-only top bar (no stale board exists to cover).
5. WHILE Session ended THEN shell SHALL retry an authenticated read every 5 s; WHEN one succeeds (a new session from another tab of the same browser) THEN shell SHALL close the dialog, reconnect the event stream and leave read-only, without a reload.

### Requirement 5: Typed API client

**User Story:** As a W2-W4 developer, I want one typed client for every UI route, so that pages never hand-write DTOs or fetch calls and drift fails typecheck.

#### Acceptance Criteria

1. Client SHALL expose one function per UI-listener route of engine-api `design.md` "Routes": `GET /healthz`, `POST /api/session`, `GET /api/board`, `POST /api/items`, `GET /api/items/{id}`, `POST /api/items/{id}/commands`, `POST /api/items/{id}/uploads`, `GET /api/items/{id}/attachments/{at}` (URL builder), `.../rendered`, `.../notes`, `POST /api/render`, `GET /api/system`, `POST /api/repos/push-policy`, `POST /api/repos/sync`, `POST /api/orca/read-now`, `POST /api/repos/login`, `PUT /api/logins`. CLI-only routes (`POST /api/session/token`, `DELETE /api/session`) SHALL NOT be exposed.
2. Every request and response type SHALL be imported from `web/src/api/`. Files under `web/src/api/` SHALL NOT be edited by hand; no file outside it SHALL declare a type that duplicates a wire shape. A check in `npm test` SHALL fail when a `web/src/api/*.ts` file lacks its generator header line or when a file outside `web/src/api/` exports a type whose name equals a generated type name.
3. WHEN a mutating call is made THEN client SHALL send `Content-Type: application/json` (raw bytes + media type for uploads) and an `Idempotency-Key` created once per user action and reused on every retry of that action.
4. WHEN a response is non-2xx with a JSON body THEN client SHALL return a typed failure carrying the generated `Error`; WHEN non-2xx without a parsable body (e.g. 421) or a network failure THEN a typed transport failure. Client SHALL NOT throw for HTTP outcomes.
5. WHEN any call returns 401 kind `auth` THEN client SHALL report it to the shell session state (R4.1) in addition to returning it.
6. IF connection state is not Connected THEN mutating calls SHALL fail locally with a typed offline failure and send nothing (design 00: writes off).
7. Path parameters SHALL be percent-encoded; ids that may hold `/` or `:` (Orca repo ids) go in bodies or queries, never in paths (engine-api routes note).
8. Requests SHALL be same-origin relative URLs with `credentials: "same-origin"`; client SHALL NOT read or set cookies.

### Requirement 6: Live events (SSE)

**User Story:** As the human, I want changes to stream in without a refresh, so that the board is live while agents work.

#### Acceptance Criteria

1. WHEN a session exists THEN shell SHALL hold exactly one `EventSource` on `/api/events` per tab, shared by all pages through a subscribe API (event kind filter optional).
2. WHEN an `ev` frame arrives THEN client SHALL parse `data` once as `EventView`, store its `id` (`<boot hex>-<pos>`) as last position, and deliver the same object to every subscriber in arrival order.
3. WHEN the shell reconnects THEN it SHALL open the stream with `?since=<last position>`; WHEN there is no last position THEN without `since`.
4. WHEN a `resync` frame arrives THEN client SHALL drop the last position, notify subscribers with one resync signal (pages re-read their data), and continue on the same stream or the reconnected one as the server dictates.
5. WHEN an `ev` frame's boot differs from the last position's boot THEN client SHALL treat it as resync (R6.4) before delivering it.
6. WHEN no bytes (event or keepalive comment) arrive for the window design.md fixes (> 2 x the 15 s server keepalive) OR the `EventSource` errors THEN client SHALL close it and enter Reconnecting (R7.2). Client SHALL control retry timing itself, not rely on `EventSource` auto-retry.
7. A subscriber that throws SHALL NOT stop delivery to other subscribers.

### Requirement 7: Connection, error and offline states (design 00, 01, 12, 13)

**User Story:** As the human, I want to see when data is stale and get it back without a reload, so that I never act on an outdated board.

#### Acceptance Criteria

1. WHILE the event stream is open THEN Connection SHALL show Connected ("pernixd", success dot) and writes are on.
2. WHEN the stream drops THEN shell SHALL enter Reconnecting: Connection Reconnecting, Info toast ("Connection dropped. Reconnecting to pernixd…" desktop, "Reconnecting to pernixd…" mobile, above the tab bar), last data stays, writes off, retry every 1 s for up to 10 s.
3. IF Reconnecting retries all fail THEN shell SHALL enter Offline: Connection offline ("pernixd offline"), Error banner "Can't reach pernixd" / "Showing data from HH:MM. Changes are off until it reconnects." (time of last successful data, local 24 h), Retry action, retry every 5 s, recover without reload.
4. WHILE Reconnecting, Offline or Session ended THEN shell SHALL publish `writable = false` to pages and the API client SHALL refuse mutations (R5.6).
5. WHEN the stream reopens THEN shell SHALL return to Connected, remove toast and banner, and pages SHALL get a resync signal unless replay covered the gap (R6.3).
6. IF the daemon is unreachable AND no data was loaded in this tab (outside `/open`) THEN shell SHALL render the shared Error page (Desktop or Mobile size) under the top bar in its Offline state, with Retry now and countdown, retrying at 5 s, 10 s, then every 30 s (design 01 notes "Daemon unavailable, no data").
7. WHEN connection state changes THEN the change SHALL be announced once through a polite live region (toast) or assertive region (banner); repeated retries SHALL NOT re-announce.
8. WHILE Connected THEN shell SHALL make no periodic requests.

### Requirement 8: Responsive layout

**User Story:** As the human, I want the same app to work in a wide and a narrow window, so that a phone-sized window on this Mac is usable.

#### Acceptance Criteria

1. Layout SHALL switch at 640 px: >= 640 desktop (Top bar), < 640 mobile (Mobile header, tab bar, Touch 44 px controls, bottom sheets instead of menus, popovers and dialogs) (design README convention 4).
2. WHEN width is 1440 px (desktop frame) or 393 px (mobile frame) THEN shell regions SHALL match the design-00 frames' structure, spacing tokens and order.
3. The page SHALL NOT scroll horizontally at any width >= 320 px; the tab bar and top bar stay fixed while the page body scrolls.
4. Mobile layout SHALL honour `env(safe-area-inset-*)` for the tab bar and header.

### Requirement 9: Themes and tokens

**User Story:** As the human, I want light, dark or system theme, so that the app matches my desktop.

#### Acceptance Criteria

1. Every colour, spacing, radius, shadow and type value SHALL come from CSS custom properties generated or transcribed from design system 2.1 variables (`color/*` light and dark modes, `space/*`, `radius/*`, shadow-1/2/3, `Pernix/*` text styles). Components SHALL NOT use literal hex colours.
2. WHEN theme is System THEN shell SHALL follow `prefers-color-scheme` live; Light or Dark SHALL override it.
3. WHEN a theme is chosen THEN it SHALL persist per browser (`localStorage`) and apply before first paint on the next load, with no flash of the other theme, under CSP `default-src 'self'` (no inline script or style).
4. Fonts SHALL be system stacks (UI sans and monospace); no font files and no external references (`check-dist.mjs`).

### Requirement 10: Accessibility basics

**User Story:** As the human using a keyboard, I want to reach and operate everything in the shell, so that no mouse is required.

#### Acceptance Criteria

1. Shell SHALL expose landmarks: `header` (banner), `nav` with an accessible name for destinations (top bar and tab bar), one `main`; dialogs and sheets use `role="dialog"` with `aria-modal="true"` and a labelled heading.
2. Shell SHALL provide a skip link to `main`, hidden until focused.
3. WHEN navigating by Tab THEN every shell control SHALL be reachable in visual order and SHALL show the design focus ring (1 px `accent-solid` stroke + 3 px `accent-ring` halo) on `:focus-visible`.
4. WHEN a menu, dialog or sheet opens THEN focus SHALL move into it and stay trapped; Escape SHALL close it; focus SHALL return to the trigger.
5. Status SHALL NEVER be conveyed by colour alone: Connection states carry their word.
6. WHEN `prefers-reduced-motion: reduce` THEN shell transitions and skeleton shimmer SHALL be disabled.
7. Icon-only controls (mobile New, back, More, close) SHALL have accessible names.

### Requirement 11: Smoke tests

**User Story:** As the coordinator, I want shell behaviour proven in a real browser on both widths, so that W2-W4 start from a verified frame.

#### Acceptance Criteria

1. `npm run e2e` SHALL run Playwright headless Chromium in two projects: desktop 1440 x 900 and mobile 393 x 852 (`isMobile`, `hasTouch`), against the built `dist/` served by a fake API server.
2. The fake API server SHALL be Node, in `web/`, bound to `127.0.0.1` on an ephemeral port, serving `dist/` with SPA fallback, the routes of R5.1 with fixtures typed by `web/src/api/` types (typecheck fails on drift), `/api/events` SSE with `id`, `ev`, `resync` and keepalive frames, and the engine-api R5.10 headers including `Content-Security-Policy: default-src 'self'`. Tests SHALL control it (drop stream, refuse connections, return 401, emit events) through a test-only channel.
3. Smoke cases SHALL cover, on both projects: first open success with token removed from the URL; Link no longer works; first-open Daemon unreachable then recovery; every route of R2.1 renders shell + placeholder; not-found; destination navigation and active state; Needs you badge from fixture and update after an event; Reconnecting then Connected; Offline banner then recovery without reload; replay with `since` after reconnect; resync signal; Session ended dialog/sheet and recovery; New item disabled while not Connected; theme switch and persistence across reload; keyboard: skip link, Tab through top bar, Escape closes menu and dialog with focus return; no horizontal scroll; no CSP violation and no console error.
4. Playwright browsers SHALL be installed into a scratch directory inside `web/` (git-ignored) via `PLAYWRIGHT_BROWSERS_PATH`; tests SHALL run with a scratch HOME, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`, never headed, never using an installed browser or profile, never contacting a real `pernixd`.
5. Unit tests (Vitest) SHALL cover route matching, SSE client state machine (frames, boot change, resync, watchdog, retry schedule with fake timers), API client error mapping and idempotency-key reuse, and Needs you count.

### Requirement 12: Build, CI and budgets

**User Story:** As the coordinator, I want the web job to prove the shell on every PR, so that size and behaviour regressions fail fast.

#### Acceptance Criteria

1. `npm run build` SHALL fail when the gzip size of the entry JS + CSS exceeds the budget design.md states, printing actual and budget.
2. design.md SHALL state a first-render budget (fake server, desktop project); the Playwright run SHALL measure it and fail above the ceiling design.md states.
3. The `web` job SHALL run `npm ci`, typecheck, lint, unit tests, build (with `check-dist.mjs` and the size check), Playwright browser install into the scratch dir, and `npm run e2e`, on every OS leg it already has. Refused macOS legs are not rerun; local runs on this Mac are the evidence (human ruling 2026-11-21).
4. New dependencies SHALL be pinned exact versions >= 14 days old, dev-only unless shipped in the bundle; runtime additions beyond `preact` need a size reason in design.md.
5. `web/src/api/` stays generator-owned; the shell SHALL compile against it unchanged.

## Non-Functional Requirements

### Code Architecture and Modularity
- Shell modules: router, session, API client, event stream, connection state, theme, shell layout components, placeholders. Pages import client and event subscribe API, never `fetch` or `EventSource` directly.
- Design-system components used by the shell (Top bar, Nav item, Connection, Mobile header, Mobile tab bar, Button, Icon button, Avatar, Menu, Dialog, Bottom sheet, Toast, Banner, Empty state, Error page, Skeleton, Code block, Count badge) live as reusable components W2-W4 import.

### Performance
- Budgets (bundle gzip, first render) in design.md; tested per R12.
- While Connected and idle: zero periodic requests; one SSE stream; board re-read for the badge only on events, debounced.
- Each event parsed once and fanned out by reference.

### Security
- Token in fragment only, scrubbed before any request (R3.1, R3.6). Cookie never touched by JS (HttpOnly).
- Works under engine-api R5.10 headers; no inline script or style, no external URL (`check-dist.mjs`).
- Rendered markdown HTML is not the shell's concern (W2/W3); the shell inserts no server HTML.

### Reliability
- Every network failure maps to a typed state (R5.4); no unhandled promise rejection reaches the console (asserted in R11.3).
- Recovery from Reconnecting, Offline and Session ended without reload.

### Usability
- Texts exactly as designs 00 and 13 (except Q1). Labels describe behaviour, never internal switch or flag names (design README convention 5).

## Open questions

1. [ ] **Q1 Session ended summary text.** Design 13 says "pernixd was reinstalled and this browser's session no longer counts. Your items are safe. Run pernix open in a terminal to continue." The 401 body carries only `session-ended`; the UI cannot tell reinstall (key replaced) from 30-day idle or `pernix session revoke`, so the reinstall clause is false in two of three causes. Recommended: "This browser's session no longer counts. Your items are safe. Run pernix open in a terminal to continue." Alternative: keep the design text verbatim.
