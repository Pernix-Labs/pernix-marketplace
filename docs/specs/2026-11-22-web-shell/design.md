---
status: approved
createdAt: 2026-11-22T07:38:16Z
updatedAt: 2026-11-22T07:42:46Z
approvedAt: 2026-11-22T07:42:46Z
---

# Design: Web shell

**Spec ID:** 2026-11-22-web-shell
**Requirements:** [requirements.md](./requirements.md)

## Overview

Preact SPA in `web/`, no new runtime dependency. One process-wide `Live` store (session, connection, last-data time, board snapshot, own login) fed by one SSE stream and the typed client. Router over the History API renders a page per route inside `Shell` (desktop Top bar or mobile header + tab bar). Pages W2-W4 import `client`, `useLive`, `subscribe`, design-system components; they never call `fetch` directly.

Startup is one flow for first load and every reconnect: open `/api/events` -> HTTP status decides session (401) or offline (network/5xx) -> first frame is `resync` (no cursor) or replay (cursor) -> board read on resync -> shell ready. Tests: Vitest units in node, Playwright headless Chromium against an in-process Node fake server serving `dist/`.

## Code Reuse Analysis

### Existing Components to Leverage
- **`web/` scaffold (P1)**: Vite 8 + Preact 11 + TS 7 + Biome + Vitest, `scripts/check-dist.mjs` (no external refs, run in `npm run build`), `app.tsx` / `main.tsx` replaced.
- **`web/src/api/*.ts` (P5, ts-rs)**: every request, response, event and error type. Used unchanged (`import type` from `../api`).
- **engine-api contracts**: routes table, `SessionExchange`, 204 + `pernix_session` cookie, `AuthReason`, `Error`/`ErrorDetail` (externally tagged, kebab keys), SSE frame (`id: <boot hex>-<pos>`, `event: ev`, `event: resync` + `data: {}`, keepalive `:\n\n` every 15 s, `since` query, no cursor -> `resync` first, lag -> `resync` + close), R5.10 headers (CSP `default-src 'self'`). Later amended: the cookie name now carries the UI port (`docs/specs/2026-11-26-embed-web/requirements.md` R1.6, P97).
- **Design tokens** `design/build/core.py` (`COLOR` light/dark, `STATUS`, `FLAGS` colours, `TYPE`, `SPACE`, `RADIUS`, `SHADOW`) -> `web/src/ui/tokens.css`, guarded by a drift test that parses `core.py`.
- **Icons** `design/build/sheets_a.py` `ICONS` (16 px grid, stroke 1.5, round caps) -> `web/src/ui/icons.ts` (only icons the shell uses), drift test against `sheets_a.py`.
- **Component specs** `design/build/sheets_b.py` (Nav item, Connection, Top bar, Mobile header, Mobile tab bar), `sheets_c.py` (Dialog, Bottom sheet, Toast, Banner, Empty state, Error page), exports `design/exports/05.1 Navigation`, `07.*`, `08.*`; screens `design/screens/system/build.py` (00, 13) and their PNGs.

### Integration Points
- **W2-W4**: replace a `placeholder(...)` entry in `src/routes.ts` with their page; use `client.*`, `useLive()`, `subscribe()`, `onResync()`, `useBoard()`, `ui/*` components.
- **P10**: embeds `dist/`; must serve `index.html` for every non-`/api`, non-asset path (history fallback) and `theme-boot.js` from `/`. Fake server implements the same fallback.
- **P6**: ships `pernix open` and `pernix daemon status` (texts the shell shows).

## Architecture

```mermaid
graph TD
  main[main.tsx] --> App[app.tsx]
  App --> Router[router.ts]
  App --> Shell[shell/Shell.tsx]
  Router --> Routes[routes.ts: table]
  Routes --> Pages[pages/*: Open, Placeholder, NotFound]
  Shell --> TopBar & MobileHeader & TabBar & Overlays[SessionEnded, Toasts, Banner, ErrorPage]
  Shell --> Live[live.ts: Live store]
  Live --> Stream[client/stream.ts: SSE over fetch]
  Live --> Client[client/http.ts + client/routes.ts]
  Stream --> Parser[client/sse.ts: frame parser]
  Client --> Api[api/*.ts generated]
  Stream --> Api
  Theme[theme.ts] --> Boot[public/theme-boot.js]
  Shell --> UI[ui/*: design-system components, tokens.css, icons.ts]
```

### Connection state machine (`live.ts`)

```mermaid
stateDiagram-v2
  [*] --> Starting
  Starting --> Ready: stream 200 + board 200
  Starting --> SessionEnded: 401
  Starting --> NoData: network / 5xx
  NoData --> Ready: retry ok (5 s, 10 s, then 30 s)
  NoData --> SessionEnded: 401
  Ready --> Reconnecting: stream error / end / 35 s silence
  Reconnecting --> Ready: reopen ok (every 1 s)
  Reconnecting --> Offline: 10 s of failures
  Offline --> Ready: reopen ok (every 5 s, Retry now)
  Ready --> SessionEnded: any 401
  Reconnecting --> SessionEnded: 401
  Offline --> SessionEnded: 401
  SessionEnded --> Ready: retry ok (every 5 s)
```

`Ready` = Connected. `writable = state === "ready"`. `/open` runs before this machine (Opening -> exchange -> `Starting`).

### Design decisions

- **DS1 SSE over `fetch` stream, not `EventSource`.** `EventSource` hides comment frames (keepalive `:\n\n`), so R6.6's silence watchdog cannot see them, and hides the HTTP status, so a 401 looks like a network error and would need a second probe request per retry. `fetch('/api/events?since=..', {signal})` + `body.pipeThrough(new TextDecoderStream())` + own parser sees every byte and the status. Cost ~60 lines. Requirements R6.1 names `EventSource`; see Open questions Q1.
- **DS2 Stream open is the session and liveness probe.** No separate health or session request: stream status 200 -> session ok; 401 -> Session ended; network or 5xx -> offline path. Board read only after `resync` (or on boot change). `GET /healthz` unused by the shell.
- **DS3 No router or state library.** Route table + `match()` (~80 lines) and a 20-line `store<T>()` with `useStore()` hook on `preact/hooks`. Rejected: `preact-iso` (+~2 KB gzip, lazy/hydration features unused), `@preact/signals` (+~3 KB, second state model for W2-W4).
- **DS4 Plain CSS, tokens as custom properties.** One `tokens.css` (`:root` light, `[data-theme=dark]` and `@media (prefers-color-scheme: dark) :root:not([data-theme=light])` dark), one CSS file per component, class prefix `px-`. No CSS-in-JS: CSP `default-src 'self'` blocks inline `<style>` elements and `style` attributes in markup. Dynamic styles, if ever needed, go through CSSOM (`el.style.x = ...`), which CSP allows; the shell needs none.
- **DS5 Theme before paint without inline script.** `public/theme-boot.js` (classic, blocking, ~250 B, in `<head>` before CSS) reads `localStorage["pernix.theme"]` (`light|dark|system`, try/catch) and sets `document.documentElement.dataset.theme` for light/dark; system leaves it unset so the media query applies. Allowed by `default-src 'self'`.
- **DS6 System fonts.** `--font-ui: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif`; `--font-mono: ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace`. Design README: Inter and Liberation Mono are stand-ins. Sizes, weights, line heights from `TYPE`. No font files (bundle budget, `check-dist`).
- **DS7 Single bundle.** No route-level code splitting in W1 (shell + placeholders ~20 KB gzip). W2-W4 may add `import()` per page when the budget needs it.
- **DS8 Retry timing from the notes of each screen.** Reconnecting: 1 s x 10 (00 notes). Offline: 5 s (00). First open unreachable: 5 s (13). No data: 5 s, 10 s, then 30 s (01 notes "Daemon unavailable, no data"). Session ended: 5 s (requirements R4.5). Timers use `setTimeout` from `live.ts` only; none run in `Ready`.
- **DS9 Needs you badge from a shared board snapshot.** `Live.board` = last `GET /api/board` (no query). Re-read: on `resync`, on boot change, and 500 ms (trailing debounce) after any `ev` frame; at most one read in flight, a pending re-read coalesces. Badge = `entries.filter(e => e.flags.some(f => f.kind === "waiting-human")).length`. W2 may reuse `useBoard()` instead of its own unfiltered read.
- **DS10 Idempotency key per user action.** `client.action()` returns a function bound to one `crypto.randomUUID()`; every retry of that action reuses it. Plain calls get a fresh key per call.
- **DS11 Fake server in-process.** Each Playwright test gets its own fake server (`node:http`, `127.0.0.1:0`) through a test fixture; tests drive it by direct method calls (the "test-only channel"). No second process, no port coordination, state isolated per test.
- **DS12 Playwright time control, test-driven keepalive.** `page.clock.install()` drives retry timers (10 s Reconnecting window, 5 s Offline, 35 s watchdog) without wall-clock waits. The fake server sends keepalives only when a test calls `fake.keepalive()` (no real-time interval by default), because a real 15 s timer cannot keep pace with a fast-forwarded page clock and the 35 s watchdog would fire in every long-clock test. Tests that advance the clock past 30 s use `advance(page, fake, ms)`: steps of at most 10 s, `await fake.keepalive()` before each step. Only the watchdog case advances 36 s with no keepalive.

## Components and Interfaces

### Files

| Path | Purpose |
|---|---|
| `web/index.html` | `<html lang="en">`, `<script src="/theme-boot.js">` in head, `#app` |
| `web/public/theme-boot.js` | DS5 |
| `web/src/main.tsx` | `render(<App/>)`, `live.start(location)` |
| `web/src/app.tsx` | `<Shell><RouteView/></Shell>` |
| `web/src/store.ts` | `store<T>(init)`: `get`, `set`, `sub`; `useStore(s)` |
| `web/src/router.ts` | `match(path) -> {route, params}`, `navigate(to, {replace})`, `useRoute()`, `Link`, popstate, title + focus on change |
| `web/src/routes.ts` | route table (R2.1, R2.7) |
| `web/src/live.ts` | `Live` store, state machine, timers, board snapshot, `subscribe`, `onResync`, `useLive`, `useBoard` |
| `web/src/client/http.ts` | `call<Res>(method, path, body?, opts)` -> `Result<Res>`; key, offline gate, 401 hook |
| `web/src/client/routes.ts` | one function per UI route (R5.1) |
| `web/src/client/sse.ts` | `parser(onFrame)` incremental SSE parser |
| `web/src/client/stream.ts` | `openStream(since, handlers, deps)` over `fetch` (DS1) |
| `web/src/theme.ts` | `getTheme`, `setTheme`, `useTheme` |
| `web/src/shell/*.tsx` | `Shell`, `TopBar`, `MobileHeader`, `TabBar`, `AvatarMenu`, `SessionEnded`, `NoData`, `OfflineBanner`, `Toasts`, `SkipLink` |
| `web/src/pages/*.tsx` | `Open`, `Placeholder`, `NotFound` |
| `web/src/ui/*.tsx`, `*.css` | `Button`, `IconButton`, `Icon`, `Avatar` (Human letter), `CountBadge`, `NavItem`, `Connection`, `Menu`, `Dialog`, `BottomSheet`, `Overlay` (picks Dialog/Sheet by width), `Toast`, `Banner`, `EmptyState`, `ErrorPage`, `Skeleton`, `CodeBlock` |
| `web/src/ui/tokens.css`, `base.css` | tokens, reset, focus ring, `.px-sr-only`, reduced motion |
| `web/src/ui/icons.ts` | paths: board, inbox, folder, pulse, plus, chevron-left, more, close, alert, link, copy, check |
| `web/src/ui/media.ts` | `useMobile()` = `matchMedia("(max-width: 639.98px)")` |
| `web/scripts/check-size.mjs` | gzip budget (R12.1) |
| `web/scripts/e2e.mjs` | scrubbed-env Playwright runner (R11.4) |
| `web/e2e/fake/server.ts`, `fixtures.ts`, `test.ts` | fake API server, typed fixtures, `test` fixture |
| `web/e2e/*.spec.ts` | smoke cases (R11.3) |
| `web/playwright.config.ts` | projects desktop/mobile, headless, Chromium only |
| `web/.gitignore` | `.cache/`, `test-results/`, `playwright-report/` |

### `store.ts`
```ts
export type Store<T> = { get(): T; set(next: T): void; sub(fn: () => void): () => void };
export function store<T>(init: T): Store<T>;
export function useStore<T>(s: Store<T>): T; // useState + useEffect(sub), re-render on set when !Object.is
```

### `routes.ts` and `router.ts`

```ts
export type RouteKey = "root" | "open" | "board" | "needs-you" | "project" | "system"
  | "item-new" | "item" | "item-tab" | "item-edit" | "annotate" | "not-found";
export type Route = { key: RouteKey; path: string; title: (p: Params) => string;
  nav: "board" | "needs-you" | "project" | "system" | null; header: "root" | "detail" | "form" | "none";
  page: ComponentType<{ params: Params }> };
```

| key | path pattern | nav | mobile header | page in W1 |
|---|---|---|---|---|
| root | `/` | — | — | `navigate("/board", {replace})` |
| open | `/open` | — | none (logo-only top bar) | `Open` |
| board | `/board` | board | root | Placeholder "Board" |
| needs-you | `/needs-you` | needs-you | root | Placeholder "Needs you" |
| project | `/project` (`?p=<orca project id>`) | project | root | Placeholder "Project" |
| system | `/system` | system | root | Placeholder "System status" |
| item-new | `/items/new` | board | form ("New item") | Placeholder "New item" |
| item | `/items/:id` | board | detail | Placeholder "Item" |
| item-tab | `/items/:id/:tab` | board | detail | Placeholder "Item" |
| item-edit | `/items/:id/edit` | board | form ("Edit item") | Placeholder "Edit item" |
| annotate | `/items/:id/attachments/:at` | board | detail | Placeholder "Markdown annotation" |

- Param checks: `id` `^it_[0-9a-f]{10}$`, `at` `^at_[0-9a-f]{10}$`, `tab` in `docs threads reports history assignments`. `item-new` and `edit` match before `:id`. Fail -> `not-found`. Trailing slash stripped (replace).
- `title`: `"<name> · Pernix"`; item routes `"<id> · Pernix"`.
- `navigate`: `history.pushState`/`replaceState`, route store update, `scrollTo(0,0)`, then after commit `document.title` and focus to `main h1[tabindex=-1]`. Initial load focuses nothing (browser default).
- `Link`: `<a href>`; `onClick` prevents default and navigates only for same-origin, button 0, no modifier keys, no `target`.
- Mobile Detail header id text = `params.id`; back = `history.back()` when `history.state?.px` (in-app entry) else `navigate("/board")`. More slot: `<HeaderSlot>` portal target the item page fills; empty in W1 (no More button rendered).

### `client/http.ts`

```ts
export type Fail =
  | { type: "api"; status: number; error: Error }          // Error from ../api
  | { type: "http"; status: number }                       // non-2xx, body not an Error (e.g. 421)
  | { type: "network" }                                    // fetch rejected
  | { type: "offline" };                                   // R5.6, nothing sent
export type Result<T> = { ok: true; value: T; status: number } | { ok: false; fail: Fail };
export function call<T>(method: "GET" | "POST" | "PUT", path: string,
  opts?: { json?: unknown; bytes?: Blob; media?: string; query?: Record<string, string | null>;
           key?: string; mutate?: boolean }): Promise<Result<T>>;
```
- `credentials: "same-origin"`, relative URL, `Accept: application/json`.
- `mutate` (POST/PUT except `POST /api/session`): if `!live.writable()` -> `{offline}`; else header `Idempotency-Key: key ?? crypto.randomUUID()`.
- Response: 204 -> `value: undefined`; 2xx JSON -> parsed; non-2xx: try JSON, accept as `Error` when it has string `kind` and object `detail`, else `http`. Never throws (try/catch around fetch and parse).
- `status 401 && error.kind === "auth"` -> `live.sessionEnded()` (R5.5).
- Path params through `encodeURIComponent`; repo ids only in bodies (R5.7).

### `client/routes.ts` (R5.1)

```ts
health(): Result<Health>                                   // GET /healthz (not used by shell; for W4)
exchange(b: SessionExchange): Result<void>                 // POST /api/session (no offline gate, no key)
board(q?: BoardQuery): Result<Board>
createItem(b: CreateItem, key?): Result<Applied>
item(id): Result<ItemView>
command(id, b: CommandKind, key?): Result<Applied>
upload(id, bytes: Blob, media: string, key?): Result<Staged>
attachmentUrl(id, at): string
rendered(id, at): Result<Rendered>
notes(id, at): Result<Notes>
render(b: RenderRequest): Result<Rendered>                // POST, not a mutation: no offline gate
system(): Result<SystemStatus>
pushPolicy(b: PushPolicyRequest, key?): Result<PushPolicy>
sync(b: RepoRequest, key?): Result<void>
readNow(key?): Result<void>
login(b: LoginRequest, key?): Result<LoginBound>
logins(b: LoginsRequest, key?): Result<OwnLogins>
action<A extends unknown[], R>(f: (...a: [...A, string]) => Promise<R>): (...a: A) => Promise<R> // DS10
```
Response type names as generated; the implementer confirms each against the Rust handler and raises a mismatch as an open question (never edits Rust).

### `client/sse.ts` and `client/stream.ts`

```ts
export type Frame = { event: string; data: string; id: string | null } | { comment: true };
export function parser(on: (f: Frame) => void): (chunk: string) => void; // CR, LF, CRLF; split chunks; multi-line data joined by "\n"; field without colon; leading space after colon stripped

export type StreamDeps = { fetch: typeof fetch; now: () => number; setTimeout; clearTimeout };
export type StreamHandlers = {
  onOpen(): void; onEvent(e: EventView, id: string): void; onResync(): void;
  onAuth(err: Error): void;            // 401
  onDown(reason: "network" | "status" | "end" | "silent"): void;
};
export function openStream(since: string | null, h: StreamHandlers, d: StreamDeps): { close(): void };
```
- Silence watchdog 35 s (2 x 15 s + 5 s): reset on every chunk, comment frames included; fire -> abort -> `onDown("silent")`.
- `ev`: `JSON.parse` once (parse error -> treat as `onResync` and log once); boot = `id.split("-")[0]`; boot != last boot (when a last id exists) -> `onResync()` before `onEvent` (R6.5).
- `resync` -> `onResync()`; stream continues until server closes (lag close -> `onDown("end")`).

### `live.ts`

```ts
export type Conn = "starting" | "ready" | "reconnecting" | "offline" | "session-ended" | "no-data";
export type LiveState = { conn: Conn; writable: boolean; lastDataAt: number | null; // ms, last byte or board 200
  board: Board | null; needsYou: number; login: string | null; sessionDialog: boolean; retryAt: number | null };
export const live: { state: Store<LiveState>; start(): void; retryNow(): void; sessionEnded(): void;
  dismissSessionDialog(): void; writable(): boolean };
export function subscribe(fn: (e: EventView) => void, kinds?: EventKind[]): () => void;
export function onResync(fn: () => void): () => void;
export const useLive: () => LiveState; export const useBoard: () => Board | null;
```
- `start()` not called on `/open` until exchange 204.
- Reconnect attempt = `openStream(lastId)`. `onOpen` from a retry state -> `ready`, clear timers; Reconnecting entered at first failure with `reconnectSince = now`; attempts at +1 s steps until `now - reconnectSince >= 10 s` -> `offline`.
- `starting`/`no-data` need board 200 before `ready` (shell needs data to render); stream `onOpen` then first `resync` triggers the read.
- `login` = `(await client.system()).sync.ownLogins[0] ?? null`, once after first `ready`; failures ignored (avatar shows "Y").
- Subscriber calls wrapped in try/catch; error goes to `console.error` once per subscriber (R6.7). E2E asserts no console error, so W2-W4 subscribers must not throw.
- Session ended: `sessionDialog = board !== null` (R4.2/R4.4); dismissed flag stays until a `ready` follows (R4.3).

### Shell (`shell/Shell.tsx`)

| Live state | Desktop (>= 640) | Mobile (< 640) |
|---|---|---|
| route `open` | Top bar No session + `Open` page | Mobile header No session + `Open` |
| `starting` | Top bar No session, empty `main aria-busy` | same, no tab bar |
| `no-data` | Top bar Offline (destinations, badge hidden, New item disabled) + Error page Desktop with countdown | Root header offline + Error page Mobile + tab bar |
| `ready` | Top bar Connected + page | header per route + page + tab bar on root routes |
| `reconnecting` | Top bar Reconnecting, Info toast "Connection dropped. Reconnecting to pernixd…" | header Reconnecting, toast "Reconnecting to pernixd…" above tab bar |
| `offline` | Top bar Offline + Error Banner Desktop under it ("Can't reach pernixd", "Showing data from HH:MM. Changes are off until it reconnects.", Retry) | Banner Mobile under header (no Retry button per design 00 mobile frame) |
| `session-ended` | Top bar Offline + stale page + Dialog Sm (data) or centred card (no data) | header offline + Bottom sheet (data) or card |

- Top bar exact parts (05.1): 52 px, surface, bottom `border`; logo mark 24 px `accent-solid` with "P", "Pernix" `label-13-strong`, "Mission Control" `caption-12` `ink-2`; Nav items (icon + label, Active = `accent-50` fill + `accent-ink`); right: Connection, New item (Secondary Md; disabled not `ready`), Avatar Md Human.
- Connection texts: "pernixd" (`positive-600` dot), "Reconnecting…" (`caution-600` dot), "pernixd offline" (`negative-50` pill, `negative-600` dot + text).
- Mobile header 52 px under `env(safe-area-inset-top)`; tab bar 56 px + `env(safe-area-inset-bottom)`, fixed; page body pads for both. Mobile status bar frame in designs is the phone's, not rendered.
- Avatar menu (desktop): `Menu` with radio group "Theme" (Light, Dark, System; `role="menuitemradio"`, `aria-checked`) and "Copy pernix open". Arrow keys move, Enter/Space select, Escape closes.
- Toasts: `role="status"` region (`aria-live="polite"`), bottom-right desktop, above tab bar mobile; Copy success "Copied pernix open" (Success, 4 s); copy failure "Couldn't copy. Run pernix open in a terminal." (Error, 6 s). Connection toast lives while Reconnecting.
- Banner: `role="alert"` once on entering Offline (R7.7).
- Error page (08.2): "Can't reach pernixd", "The Pernix daemon is not answering on this machine. It starts at login; check it from a terminal.", command `pernix daemon status`, Primary "Retry now", "Retrying in N s" (`aria-live="off"`, updates each second only while visible).
- Session ended (all sizes): heading "Your session ended", summary "This browser session has ended. Your items are safe. Run `pernix open` in a terminal to continue." (`pernix open` in `<code>`), Code block `$ pernix open`, Primary "Copy pernix open", close (Dialog/no-data card: close only in Dialog/Sheet).

### Pages

- `Open`: reads `location.hash` `#t=`, then `history.replaceState(null, "", "/open")` before the request (R3.1). Token held in a closure variable only. States: `opening` (card: 40 px mark, "Opening your board", "Checking the one-time link from pernix open. This takes a moment.", Skeleton line, `location.host` `mono-12` `ink-3`); `dead` (Empty state Page/Mobile, link icon, "This link no longer works", "Each link from pernix open works once, within 60 seconds. Run it again in a terminal on this Mac to get a new one.", Secondary "Copy pernix open"); `unreachable` (bare Error page, retry every 5 s with same token). 204 -> `navigate("/board", {replace: true})` + `live.start()`. 401 any reason -> `dead`. Network or 5xx -> `unreachable`. Other 4xx -> `dead`.
- `Placeholder(name)`: `h1` `title-20` = name, Empty state Page/Mobile: title name, body "This page is not available yet.", no action.
- `NotFound`: Empty state "Page not found", "There is nothing at this address.", Secondary "Go to board".

### Theme (`theme.ts`)
`type Theme = "light" | "dark" | "system"`; key `pernix.theme`; `setTheme` writes storage (try/catch) and `dataset.theme` (removed for system). Default system. Mobile has no menu (requirements R1.7).

### Accessibility
- `SkipLink` first focusable: "Skip to content" -> `#main` (`main id="main" tabindex="-1"`).
- `header` (role banner) holds Top bar or Mobile header; `nav aria-label="Main"` in Top bar; tab bar `nav aria-label="Main"` (only one rendered per width).
- Focus ring: `:focus-visible { outline: 1px solid var(--accent-solid); box-shadow: 0 0 0 3px var(--accent-ring) }` (0 offset; inputs and buttons per 02.1).
- `Dialog`/`BottomSheet`: `role="dialog" aria-modal="true" aria-labelledby`, focus first control (close button excluded when a Primary exists -> Primary), Tab/Shift+Tab cycle, Escape closes, focus back to opener or `main`; `inert` on siblings of the overlay root.
- Icon-only names: New "New item", back "Back", close "Close". Tab bar items carry visible labels; badge has `aria-label="<n> waiting"` folded into the link name ("Needs you, 7 waiting").
- `@media (prefers-reduced-motion: reduce)`: no transitions, Skeleton static.

## Data Models

No new wire model; every wire shape comes from `web/src/api/`. Local types: `Conn`, `LiveState`, `Route`, `Fail`, `Result`, `Frame`, `Theme` (above). Local storage: `pernix.theme` only.

## Budgets (K18, R12)

| Budget | Value | How tested |
|---|---|---|
| Bundle | gzip (level 9) sum of every `dist/**/*.js` and `dist/**/*.css` plus `dist/theme-boot.js` <= **40 960 B (40 KiB)**. W1 expected ~20 KiB (Preact ~4.7 KiB). | `scripts/check-size.mjs` runs in `npm run build` after `check-dist.mjs`; prints each file and total; exit 1 above budget. `check-size.test.mjs` covers sum, gzip and failure with synthetic files. Later specs raise the number only in their design.md with a reason. |
| First render | `performance.mark("pernix:ready")` (set once, first commit of `Shell` in `ready`) `startTime` <= **250 ms** on the dev Mac, desktop project, built `dist/`, fake server, cold page. | `e2e/budget.spec.ts`: median of 5 cold loads; asserts <= **1500 ms** (CI ceiling, 6x) on every run, prints value; local release figure recorded in the PR body and here as a record-only amendment. |
| Idle | 0 requests while `ready` | e2e: after ready, `advance(page, fake, 120_000)` (12 steps of 10 s, keepalive before each), then `fake.requests` gained no `/api/*` or `/healthz` entry and the original stream is still open (`fake.streams() === 1`). |

## Error Handling

| Scenario | Handling | User impact |
|---|---|---|
| `/open` without token | no request | Link no longer works |
| Exchange 401 / other 4xx | one state | Link no longer works (cause not shown) |
| Exchange network / 5xx | retry 5 s, same token | bare Error page, countdown, Retry now |
| Stream 401 / API 401 `auth` | `session-ended` | Dialog/Sheet over stale data, read-only; card when no data |
| Stream network/5xx/end/silence while ready | `reconnecting` | toast, writes off |
| 10 s of failed reopen | `offline` | banner with data time, Retry |
| First load unreachable | `no-data` | Error page under Offline top bar |
| `resync` / boot change | drop cursor, `onResync`, board re-read | none visible |
| Malformed `ev` JSON | resync once | none visible |
| Mutation while not ready | `{offline}`, nothing sent | buttons already disabled |
| 421 (Host mismatch) | `{http, 421}` | page-level (not expected on loopback) |
| `localStorage` throws | theme falls back to system | none |
| Clipboard denied | Error toast with the command | user types it |

## Testing Strategy

### Unit Testing (Vitest, node env)
- `sse.test.ts`: frames split across chunks at every byte offset, CRLF/CR/LF, comments, multi-line data, `id` without event, BOM.
- `stream.test.ts` (fake `fetch` returning a controllable `ReadableStream`, fake timers): open, 401 -> `onAuth` with parsed `Error`, network -> `onDown("network")`, 35 s silence -> `silent`, keepalive resets watchdog, boot change -> resync before event.
- `live.test.ts` (fake stream + client, fake timers): every transition of the state diagram; retry schedules 1 s x 10 / 5 s / 5-10-30 s / 5 s; `since` = last id on reconnect, null after resync; badge count and debounce coalescing; dismissed dialog not reopened; writable flag.
- `http.test.ts`: success, 204, typed `Error`, non-JSON 421, network, offline gate sends nothing, key reuse via `action`, 401 hook, path encoding.
- `router.test.ts`: every R2.1 row, param regex rejects, `new`/`edit` precedence, trailing slash, unknown -> not-found, titles.
- `drift.test.ts`: `tokens.css` values equal `design/build/core.py` `COLOR`/`STATUS`/flag colours/`SPACE`/`RADIUS`/`SHADOW` (regex over the Python dict lines); `icons.ts` paths equal `sheets_a.py` `ICONS`; every `src/api/*.ts` (except `index.ts`, `biome.json`) starts with the ts-rs header; no `export type <GeneratedName>` outside `src/api/` (R5.2).
- `check-size.test.mjs` (above); existing `check-dist.test.mjs` unchanged.

### End-to-End Testing (Playwright)
- Config: `testDir: "e2e"`, `use: { headless: true, browserName: "chromium" }`, no `channel`, no `launchOptions.executablePath`; projects `desktop` (1440 x 900) and `mobile` (393 x 852, `isMobile`, `hasTouch`, `deviceScaleFactor: 3`); `workers` default; `forbidOnly` in CI; retries 0. `use.permissions: ["clipboard-read", "clipboard-write"]`.
- Fixture `test.extend<{ fake: Fake }>`: starts `startFake({ dist })` on `127.0.0.1:0`, sets `baseURL`, closes after. Each test attaches `page.on("console")` / `pageerror` collectors and fails on any error or CSP violation (`securitypolicyviolation` listener installed via `addInitScript`).
- `Fake` API: `issueToken(): string`, `endSessions()`, `setBoard(b: Board)`, `setSystem(s: SystemStatus)`, `emit(e: EventView)`, `resync()`, `newBoot()`, `dropStreams()`, `keepalive(): Promise<void>` (writes `:\n\n` to every open event stream; resolves when each socket write callback ran), `streams(): number` (open event streams), `down(on: boolean)`, `requests: string[]` (method + path of every `/api/*` and `/healthz` request). `down(true)` applies only to `/api/*` and `/healthz`: it destroys every open event stream socket and destroys each later API socket on arrival (client sees a network error); `dist/` static files and the SPA fallback keep serving, so a cold start or reload during `down` loads the page and reaches the shell's no-data or offline path. `down(false)` restores API handling. Serves: `dist/` static with SPA fallback; every R5.1 route with typed fixtures (`fixtures.ts` uses `satisfies Board` etc., so `tsc` fails on drift); `/api/events` with ring + boot + `since` replay/resync per engine-api rules, keepalive only through `keepalive()` (option `keepaliveMs` for a real interval exists but no spec sets it); cookie `pernix_session` (`HttpOnly; SameSite=Strict; Path=/`); 401 bodies `{kind:"auth", detail:{auth:"session-ended"|"link-invalid"}, message}`; R5.10 headers on every response. Later amended: the cookie name now carries the UI port (`docs/specs/2026-11-26-embed-web/requirements.md` R1.6, P97).
- Specs (both projects unless noted): `open.spec.ts` (success + hash removed + `/board`; dead link; no token; unreachable -> recover with same token), `routes.spec.ts` (every R2.1 path direct-load renders shell + placeholder + title; not-found; back/forward; active destination + `aria-current`), `badge.spec.ts` (fixture count; `emit` + new board -> updated count after debounce), `connection.spec.ts` (`dropStreams` -> Reconnecting toast -> Connected; `down` + `runFor(10_000)` -> Offline banner with time -> `advance` 5 s steps (keepalives reach no stream while down; none open) -> `down(false)` -> next 5 s retry recovers; watchdog: ready, `runFor(36_000)` with no keepalive -> Reconnecting -> keepalive-free reopen succeeds -> Connected; replay: emit during drop, reconnect carries `since`, event delivered, no board re-read; `newBoot` -> resync -> board re-read; New item disabled while not ready; no-data error page on cold start with `down`), `session.spec.ts` (`endSessions` -> Dialog desktop / Sheet mobile with Q1 text, Escape closes, page read-only; new session via `issueToken` in second page -> first page recovers without reload; no-data card), `theme.spec.ts` (desktop: menu -> Dark -> `data-theme` + reload keeps it, no light flash: computed `--canvas` at `DOMContentLoaded`; system follows `emulateMedia({colorScheme})`), `a11y.spec.ts` (skip link first Tab; Tab order through top bar; menu and dialog focus trap, Escape, focus return; landmarks count; icon buttons named; `scrollWidth <= innerWidth` at 1440, 393, 320), `budget.spec.ts` (desktop only, first render + idle requests).
- Helper `e2e/clock.ts` `advance(page, fake, ms)`: `for (let left = ms; left > 0; left -= step) { await fake.keepalive(); step = Math.min(10_000, left); await page.clock.runFor(step) }`. Delivery bound: a keepalive written before a step reaches the page within that step or the next on loopback, so fake-time silence stays <= 20 s < 35 s watchdog. Every spec that moves the clock more than 30 s in total while expecting `ready` uses it.
- Runner `scripts/e2e.mjs`: env = copy of `process.env` minus `CLAUDE_CONFIG_DIR` and every `ORCA_*`; `HOME` and `USERPROFILE` = `web/.cache/home` (created); `PLAYWRIGHT_BROWSERS_PATH` = `web/.cache/ms-playwright`; spawns local `node_modules/.bin/playwright test` (`shell: false`; `.cmd` on Windows). `npm run e2e:install` runs the same env with `playwright install --only-shell chromium` (Playwright's own CDN, no prompt, no `--with-deps`, no sudo). Nothing outside `web/` is written.
- Scripts in `package.json`: `"e2e": "node scripts/e2e.mjs"`, `"e2e:install": "node scripts/e2e.mjs install"`; `npm test` stays Vitest only (needs no browser).

### CI (`.github/workflows/build.yml`, job `web`)
Append after `npm run build`: `npm run e2e:install`, `npm run e2e`. Same three OS legs; macOS legs are refused for billing and not rerun; local Mac run of the full job sequence is the evidence (R12.3). Linux leg relies on the runner image's Chromium libraries; if the headless shell fails to start for a missing library, add `npx playwright install-deps chromium` on the Linux leg only (runner-side sudo, never run locally) and record it.

## Dependencies

| Package | Version (pin exact, >= 14 days old at implementation) | Kind | Reason |
|---|---|---|---|
| `@playwright/test` | `1.65.0` (2026-11-05) | dev | R11 |
| `@types/node` | newest `22.x` >= 14 days (e.g. `22.20.5`) | dev | fake server and scripts typecheck under `tsc` |

No runtime addition: bundle stays `preact` only (DS3). `tsconfig.json` `include` gains `e2e`, `playwright.config.ts`; `lib` gains `DOM.Iterable`. `vite.config.ts` `test.include` gains `src/**/*.test.ts`.

## Deviations from designs

- **DV1 Session ended summary (design 13, desktop Dialog and mobile Bottom sheet).** Design text "pernixd was reinstalled and this browser's session no longer counts. Your items are safe. Run pernix open in a terminal to continue." is replaced by "This browser session has ended. Your items are safe. Run `pernix open` in a terminal to continue." with `pernix open` styled as code. Reason: the 401 carries only `session-ended`; the app cannot know the cause (key replaced, 30-day idle, revoke). Foreman ruling Q1 at requirements approval, supersedes requirements.md Q1 recommendation.
- **DV2 Session ended without data** (requirements R4.4): no design frame; the dialog content renders as a centred card under the logo-only top bar (13 "Link no longer works" layout).
- **DV3 Placeholder and not-found pages**: no design frames; built from Empty state (08.2) with the texts above.
- **DV4 Toast texts for Copy pernix open**: no design text; Success "Copied pernix open", Error "Couldn't copy. Run pernix open in a terminal."

Not deviations (design-stated): system fonts for the Inter / Liberation Mono stand-ins (README "Tokens"); mobile status bar is the phone's (05.1).

## Open questions

1. [ ] **Q1 R6.1 names `EventSource`.** `EventSource` cannot see keepalive comments (R6.6 watchdog impossible) or HTTP status (401 indistinguishable from offline). Design uses one `fetch`-streamed SSE connection per tab (DS1); every other R6 criterion holds as written. Recommended: accept as a record-only amendment reading R6.1 as "exactly one SSE connection on `/api/events` per tab". Alternative: keep `EventSource` and drop the comment-based watchdog (dead connections then surface only on TCP error) plus an extra probe request per retry to read the status.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-17-platform-skeleton/` (web scaffold, `check-dist`, web CI job), `docs/specs/2026-11-21-engine-api/` (routes, auth R5, SSE frame, errors, headers)
- Designs: `design/INDEX.md` (00, 13; route sources 01-14), `design/README.md` (conventions, tokens), `design/build/core.py`, `design/build/sheets_a.py` (icons), `sheets_b.py` / `sheets_c.py` (navigation, overlays, feedback), `design/screens/system/build.py` (00 and 13 notes), `design/screens/board/build/notes.py` (01 data states)
- Research: claude-marketplace `.orca-spec-foreman/pernix/proposal.md` §1.8, §3, §4 (W1-W4 split)
