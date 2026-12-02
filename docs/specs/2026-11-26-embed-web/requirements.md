---
status: approved
createdAt: 2026-11-26T08:49:24Z
updatedAt: 2026-11-26T09:04:29Z
approvedAt: 2026-11-26T08:54:08Z
---

# Requirements: embed-web (serve the built SPA from pernixd with ETag, compression, CSP)

**Spec ID:** 2026-11-26-embed-web
**Author:** architect worker, task_839642777559

## Introduction

Plan P64 = proposal §4 row P10 (`proposal.md:135`): "Embed the built SPA in `pernixd` with ETag, compression and CSP." Main path `crates/pernix-api`. After P9 (#27) and W1 (#13), web merged through #25.

Product text, with sources:

- `proposal.md:61` (§1.8): "The web UI is a Preact and TypeScript single-page app embedded in `pernixd` ... Targets: under 0.15 % of a core sustained, under 40 MB RSS."
- `architecture.md:23-25` D5: "TypeScript SPA (Preact + signals, Vite), built at release and embedded in `pernixd`. No CDN, no runtime Node."
- `architecture.md:92-95` §4: "The daemon serves `dist/` from memory with `ETag` and gzip/brotli, precompressed at build time. Everything is same-origin. CSP is `default-src 'self'` ... Keep today's auth model as is: an install-time page token ... exchanged once for an `HttpOnly; SameSite=Strict` cookie, plus the `Host` check."
- `architecture.md:71` §3: "`dist/` embedded by pernix-api via include_dir". Contradicts the no-new-dependency rule (include_dir is not in `Cargo.lock`): D2 below.
- `architecture.md:37-38` D9: CPU < 0.15 % of a core sustained, RSS < 40 MB. `architecture.md:250-251` §9.9: "Expected binary 6-10 MB with the embedded SPA."
- `architecture.md:308` testing: "Playwright headless ... against a daemon with fixture data. Never against the human's browser."

Merged contracts this spec builds on:

| Contract | Source | Use here |
|---|---|---|
| P10 mounts the SPA on the UI listener; P5 headers already set CSP | `2026-11-21-engine-api/design.md:41` | R1, R5 |
| P5 serves API only; embed, ETag, compression are P10 | `2026-11-21-engine-api/requirements.md:45` NG4 | scope |
| Security headers on every response: CSP `default-src 'self'`, nosniff, `no-referrer`, `DENY`, default `Cache-Control: no-store` that a route may override | `crates/pernix-api/src/headers.rs:10-22` | R3, R5 |
| Router, `ROUTES` table, `fallback` -> 404 `not-found` id `route` on both listeners | `crates/pernix-api/src/routes.rs:160-248`, `:578-580` | R1, R2 |
| `Gate`: UI `Host` check (421), mutation `Origin` check; CLI listener skips both | `crates/pernix-api/src/routes.rs:257-271`, `auth.rs:289-303` | R1 |
| Open token: CLI-only mint, URL `http://127.0.0.1:<port>/open#t=<token>`, 60 s, once | `2026-11-21-engine-api/requirements.md:144` | R8 |
| P10 must serve `index.html` for every non-`/api`, non-asset path and `theme-boot.js` from `/`; fake server implements the same fallback | `2026-11-22-web-shell/design.md:31` | R2 |
| Fake server rule: path with an extension = asset (404 if absent); else `index.html`; `/healthz` and `/api/*` = API | `web/e2e/fake/server.ts:466-485`, `:624-630` | R2 parity |
| Web build: `vite build && check-dist && check-size`; `outDir dist`, `manifest: true`; caps measured as gzip level 9 | `web/package.json:9`, `web/vite.config.ts`, `web/scripts/check-size.mjs:77-90` | R4, R6 |
| Playwright fixture fails on console error, page error, CSP violation | `web/e2e/test.ts:15-29`, `:31-43` | R8 |
| `xtask dist` release-builds `pernix`, `pernixd`, sets `PERNIX_LIVE_SVC=1` on the cargo child only, checks the version line in the binary | `xtask/src/release.rs:219-290` | R7 |
| Release workflow: `tag` -> 6-target `build` (`cargo xtask dist`) -> `assemble` -> `publish`; no node anywhere | `.github/workflows/release.yml` | R7 |
| Build-time cfg pattern from env, immune to `--all-features` | `crates/pernix-svc/build.rs` | R6 |
| Tripwire: workflows never build live tests | `crates/pernix-svc/tests/tripwire.rs:59` | R7.5 |
| Ids are `<prefix>_<10 hex>`; no client route segment contains a dot | `crates/pernix-model/src/id.rs:1`, `web/src/routes.ts:51-139` | R2.2 |

Overlap check asked by the goal:

- `scripts/build.mjs` generates the plugin tree (`src/pernix/` -> `pernix/`). It never reads `web/`. No overlap; unchanged.
- `xtask dist` (#27) builds the binaries the embed lands in. It needs `web/dist` present and must prove the binary holds it (R7).
- Web build (`pnpm run build`) produces `web/dist` and runs `check-dist` and `check-size` on it. The release embeds exactly that directory (R7.2), so the bytes shipped are the bytes the checks measured.

Human rulings (binding): pnpm only (`pnpm-lock.yaml`, `packageManager` pin, never npm/npx/package-lock.json; `check-pm` stays green). Web stays on Preact. "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements." Ruling Q1 a: loopback only, no TLS. CI: GitHub refuses macOS jobs for billing; local runs are the evidence. This spec owns `crates/`, `Cargo.toml`, `Cargo.lock`, cargo jobs, generated types. Foreman 2026-11-26: no web spec is running, so `web/` is clear for the Q1 and Q2 files (the threads-docs-ui ownership line is stale).

## Alignment with Product Vision

K18 (Rust, performance, few heap allocations): assets live in the binary's read-only data and are served by reference. D5 (no runtime Node): one binary carries the UI. K14 and D2 (one router, two listeners): the app is a client of the same routes, served only on the UI listener. Closes the dashboard's "no CSP header" gap (`architecture.md:94`) for the shipped app.

## Goals

- **G1.** The UI listener of `pernixd` serves the embedded app at its own origin; the CLI listener never serves it.
- **G2.** Client routes return the app shell; missing assets return 404; every API and SSE route behaves exactly as on main.
- **G3.** Hashed assets are cached immutable; every other app file revalidates by ETag.
- **G4.** Brotli and gzip representations are precompressed at build time and decode to the identity bytes.
- **G5.** CSP `default-src 'self'` with no `unsafe-*`; the app runs under it against the real daemon (Playwright, headless, desktop and mobile).
- **G6.** Ordinary `cargo build` and `cargo test` need no node; a build without `web/dist` serves a stated placeholder; a release build without it fails.
- **G7.** Release builds embed the exact `web/dist` the web checks ran on, proven per binary.
- **G8.** Binary size and idle footprint deltas are measured and reported against D9.

## Non-goals

- **NG1.** Any change to existing hand-written `web/` source beyond the Q1 build-script line and the Q2 script line in `web/package.json`. New `web/` files only as listed in Q1 and Q2.
- **NG2.** Compression of API JSON or SSE. Proposal scopes compression to `dist/` (`architecture.md:92-93`); loopback.
- **NG3.** Starting workers (P11), spec engine (P12), any new product page, any wire change except the one additive app-embedded field of R6.9 (only if needed; mechanism in design).
- **NG4.** Release workflow changes beyond the embed input (R7). Tag, assemble, publish jobs unchanged.
- **NG5.** TLS, non-loopback bind, LAN access. Ruling Q1 a.
- **NG6.** Vite dev-server proxy or hot reload against the daemon. Not requested.
- **NG7.** Footprint footer, watchdog, nightly soak. P14.
- **NG8.** New Rust or JS dependency. None needed (D2, D3); any later need goes to the foreman first.

## Requirements

### Requirement 1: Which listener serves the app

**User Story:** As the human, I want `pernix open` to land on the app served by my daemon, so that no separate web server or Node runs.

#### Acceptance Criteria

1. WHEN a `GET` or `HEAD` for a non-API path (R2.1) arrives on the UI listener THEN `pernixd` SHALL answer from the embedded app (shell, asset or 404 per R2).
2. WHEN any non-API path arrives on the CLI listener (unix socket or named pipe) THEN `pernixd` SHALL answer exactly as main does: 404 `not-found` with id `route`, JSON body. The CLI listener SHALL NOT return the shell, an asset or the placeholder.
3. WHEN a UI-listener request for the shell or an asset carries a `Host` that `host_ok` rejects THEN `pernixd` SHALL answer 421 with no body, as for API routes.
4. The shell and assets SHALL need no session cookie (the `/open` page loads before one exists). Every `/api/*` route SHALL keep its current auth rule unchanged.
5. WHEN a request with a method other than `GET` or `HEAD` targets a non-API path THEN `pernixd` SHALL answer as main does (404 `not-found` id `route`).
6. WHEN the human opens the URL printed by `pernix open --no-browser` THEN the page SHALL exchange the token through `POST /api/session`, receive the `pernix_session_<ui port>` cookie and show the board, all on origin `http://127.0.0.1:<ui port>`.
   - Amended 2026-12-02 (P97): the cookie was `pernix_session`. Browsers share cookies across ports, so an `/open` on another 127.0.0.1 daemon overwrote it and the next page load got 401 and "Your session ended". The name now carries the UI port. A session cookie from before the upgrade stops working once: run `pernix open` again.

### Requirement 2: Path resolution, shell and 404

**User Story:** As the human, I want deep links and reloads to open the right page, and broken asset links to fail loudly, so that a stale tab never runs the wrong code.

#### Acceptance Criteria

1. A path SHALL be an API path iff it is `/healthz`, `/api` or starts with `/api/`. API paths SHALL be routed only by the existing router, unknown ones to the existing 404 `route` JSON. No API path SHALL ever return the shell, an asset or the placeholder.
2. A non-API path SHALL be an asset path iff its last segment contains a `.` or it starts with `/assets/`. Every other non-API path SHALL be a shell path. (Same rule as the fake server; no client route has a dot.)
3. WHEN a shell path is requested (including `/`, `/open`, `/board`, `/items/it_0123456789/threads`, `/no-such-page`, a trailing slash or a query string) THEN `pernixd` SHALL return 200 with the embedded `index.html` and `Content-Type: text/html; charset=utf-8`. The client router SHALL decide not-found.
4. WHEN an asset path names an embedded file THEN `pernixd` SHALL return it with the content type of its extension. The query string SHALL be ignored.
5. WHEN an asset path names no embedded file (unknown name, stale hash, `/assets/` with no file, a `.gz` or `.br` sibling, `.vite/manifest.json`, a traversal such as `/assets/../index.html` or `%2e%2e`) THEN `pernixd` SHALL return 404 with an empty body and SHALL NOT return the shell.
6. Asset lookup SHALL be an exact match of the raw request path (no percent-decoding) against the compile-time table. `pernixd` SHALL NOT read the filesystem to serve the app.
7. `/theme-boot.js` and every other `web/public` file SHALL be served from `/` at the path Vite writes them to.

### Requirement 3: Caching and ETag

**User Story:** As the human, I want instant reloads and no stale UI after an upgrade, so that the board is current the moment the daemon is.

#### Acceptance Criteria

1. Hashed assets (files Vite writes under `assets/` with a content hash in the name) SHALL carry `Cache-Control: public, max-age=31536000, immutable`.
2. The shell and every unhashed file (`index.html`, `theme-boot.js`, `web/public` files) SHALL carry `Cache-Control: no-cache` and a strong `ETag`.
3. Every embedded response SHALL carry an `ETag` derived from the SHA-256 of its identity bytes, computed at build time. Each content coding SHALL have its own tag (identity, `-br`, `-gz` suffix).
4. WHEN `If-None-Match` matches the current tag of the selected representation (list form and `*` included, weak comparison) THEN `pernixd` SHALL return 304 with `ETag`, `Cache-Control`, `Vary` and no body.
5. WHEN the embedded app changes (new daemon build) THEN the shell's ETag SHALL change, so a revalidating browser gets the new shell.
6. API and SSE responses SHALL keep `Cache-Control: no-store` and carry no `ETag` from this spec.

### Requirement 4: Compression

**User Story:** As the human, I want the app to load small and fast, without the daemon spending CPU per request.

#### Acceptance Criteria

1. Text files above 1 KiB (`.js`, `.css`, `.html`, `.svg`, `.json`) SHALL be embedded in identity, brotli and gzip form, compressed at build time (Q1). A compressed form not smaller than identity SHALL be dropped.
2. WHEN `Accept-Encoding` accepts `br` THEN `pernixd` SHALL send the brotli form; ELSE IF it accepts `gzip` THEN the gzip form; ELSE identity. `q=0` SHALL exclude a coding. A coding absent for that file SHALL fall through to the next.
3. Compressed responses SHALL carry `Content-Encoding`, the matching `Content-Length`, and `Vary: Accept-Encoding`. Every file that has a compressed form SHALL carry `Vary: Accept-Encoding` on every coding, identity included.
4. For every embedded file and every coding, decoding the served body SHALL yield bytes equal to the identity bytes and to the file in `web/dist`.
5. The gzip form SHALL be level 9 from Node zlib, the same setting `check-size.mjs` measures, so served gzip sizes equal the measured caps.
6. `pernixd` SHALL NOT compress at runtime. API and SSE responses SHALL carry no `Content-Encoding`.
7. `check-size` and `check-dist` SHALL measure the same bytes as before this spec: they run on the identity files only. Compression SHALL run after them in the build script, or they SHALL skip `.br`/`.gz` siblings. A sibling SHALL never count toward any cap and never fail `check-dist`. A test SHALL prove both checks give the same result with and without siblings present (Q1).

### Requirement 5: Content-Security-Policy

**User Story:** As the human, I want the page locked to its own origin, so that rendered markdown or a hostile link cannot run script.

#### Acceptance Criteria

1. Every response, embedded app included, SHALL carry `Content-Security-Policy: default-src 'self'` and the other `headers.rs` headers, unchanged from main. The policy SHALL NOT contain `unsafe-inline`, `unsafe-eval`, a hash or a nonce.
2. IF the embedded `index.html` contains an inline `<script>` without `src`, a `<style>` element, a `style=` attribute or an `on*=` attribute THEN the build that embeds it SHALL fail, naming the file and the construct. (Proves the app needs no hash; a future need goes to the foreman.)
3. WHEN the Playwright smoke (R8) runs against the daemon THEN no `securitypolicyviolation` event, console error or page error SHALL occur.

### Requirement 6: Build wiring and the no-node rule

**User Story:** As a Rust developer or agent, I want `cargo build` and `cargo test` to work without node, so that Rust-only work stays fast and simple.

#### Acceptance Criteria

1. `crates/pernix-api` SHALL embed `web/dist` at compile time through a build script and `include_bytes!`, with no new crate (D2). The build script SHALL NOT run node, pnpm or any process.
2. IF `web/dist/index.html` is absent AND `PERNIX_WEB` is not `require` THEN the build SHALL succeed, emit one `cargo::warning` naming the fix (`pnpm --dir web run build`, then rebuild), and embed the placeholder (D1).
3. WHEN the placeholder is embedded THEN every shell path on the UI listener SHALL return 503, `Cache-Control: no-store`, a static HTML page under the same CSP that says in plain words that this build has no web app and gives the exact command to get one (`pnpm --dir web install --frozen-lockfile && pnpm --dir web run build`, then rebuild `pernixd`); every asset path SHALL return 404.
4. IF `PERNIX_WEB=require` AND `web/dist/index.html` is absent THEN the build SHALL fail with an error naming the missing path and the fix.
5. IF any embedded file has an extension with no content-type mapping THEN the build SHALL fail naming the file.
6. `PERNIX_WEB` SHALL be a build-time env, not a cargo feature, so `--all-features` never flips it (pattern of `pernix-svc/build.rs`).
7. Static serving SHALL take its asset table through a seam, so `cargo test` covers R1-R5 with fixture assets checked into the repo and never needs a built `web/dist`.
8. Rebuild SHALL follow `web/dist` content and `PERNIX_WEB`: a change there rebuilds `pernix-api`; with neither changed, a Rust-only rebuild SHALL NOT rerun the embed.
9. `pernix system` or `/healthz` SHALL show whether the web app is embedded or the placeholder is served. It SHALL reuse an existing field if one fits; else add one additive field (old clients ignore it, generated types regenerated). design.md SHALL state which (foreman ruling).

### Requirement 7: Release wiring

**User Story:** As the foreman, I want every release binary to carry the checked web build, so that what ships is what was measured.

#### Acceptance Criteria

1. `release.yml` SHALL gain one `web` job that runs `pnpm install --frozen-lockfile` and `pnpm run build` (vite + `check-dist` + `check-size` + compression, Q1) once and uploads `web/dist` as an artifact. Each `build` job SHALL download it into `web/dist` before `cargo xtask dist`.
2. `cargo xtask dist` SHALL set `PERNIX_WEB=require` on the cargo child only (beside `PERNIX_LIVE_SVC=1`) and, after the build, SHALL fail unless the built `pernixd` contains the exact bytes of `web/dist/index.html` and does not contain the placeholder marker.
3. WHEN `web/dist` is absent THEN `cargo xtask dist` SHALL fail before invoking cargo, naming the path.
4. The release `web` job SHALL hold no secret and run with read-only permission (`contents: read`, inherited from the existing top-level block). It SHALL use only `actions/checkout`, `pnpm/action-setup` and `actions/setup-node`, each pinned by full 40-hex commit SHA, at the versions `build.yml` uses (`pnpm/action-setup` v6.1.1; `actions/setup-node` the `v4.x.y` release that `v4` resolves to at implementation), with the full tag recorded in the `# vX.Y.Z` comment the existing test requires (Q3).
5. `crates/pernix-svc/tests/tripwire.rs` and every existing xtask test SHALL stay green.
6. `tests/unit/release-workflow.test.mjs` SHALL be extended, never loosened: allowed actions gain exactly the two setup actions; the job list gains exactly `web`; the "every cargo run is cargo xtask" rule SHALL state in the test an explicit exception that only the `web` job may run `pnpm install --frozen-lockfile` and `pnpm run build`, and no other run step in any job invokes node, npm, npx or pnpm; the permissions, secret, checkout and timeout rules SHALL hold for the `web` job unchanged.
7. A test SHALL prove that `cargo xtask dist` fails when the built `pernixd` holds the placeholder (no `web/dist` embedded), naming the cause, and copies nothing to `--out`.

### Requirement 8: Playwright smoke against the real daemon

**User Story:** As the foreman, I want proof that the embedded app works end to end, not only against the fake server.

#### Acceptance Criteria

1. The smoke SHALL run headless Chromium (no visible window) at the desktop (1440x900) and mobile (393x852) projects against a daemon built from the production `pernix_api::start` path with `PERNIX_WEB=require` (the `web_host` example host, design C12), started with scratch HOME, scratch data dir, fake orca, `--ui-addr 127.0.0.1:0`, env scrubbed of `CLAUDE_CONFIG_DIR` and `ORCA_*`, under a hard timeout.
2. The smoke SHALL get its URL from the real `pernix open --no-browser` against that daemon and SHALL cover: first open lands on the board with the token gone from the address bar; SSE reaches Connected; reload of a deep link (`/items/<seeded id>`, `/board`) with the cookie renders that page; direct load of an unknown route shows the client not-found page; a missing asset URL returns 404 not HTML; theme switch persists across reload (`theme-boot.js`); zero console errors, page errors and CSP violations (fixture of `web/e2e/test.ts`).
3. The smoke SHALL check R4.4 in Node: for each file in `web/dist`, fetch with `br`, `gzip` and no `Accept-Encoding`, decode with Node zlib, compare to the file bytes.
4. The smoke SHALL run in PR CI (Q2, Q3) and locally on this Mac as macOS evidence.

### Requirement 9: Footprint and size

**User Story:** As the human, I want the embed to stay inside the performance charter (K18, D9).

#### Acceptance Criteria

1. The PR SHALL report, for release `pernixd` on aarch64-apple-darwin, main vs branch: file size; idle RSS 60 s after start with no client; RSS 60 s after one full app load; CPU over 5 min idle. Same command, same host, recorded in `docs/specs/2026-11-26-embed-web/ci-evidence.md`.
2. Branch idle RSS SHALL stay under 40 MB and idle CPU under 0.15 % of a core (D9). Binary size SHALL be reported against the 6-10 MB expectation (`architecture.md:251`); report only, no test gate; above 10 MB the PR SHALL NOT merge before the foreman rules (Q4).
3. Serving an embedded file SHALL NOT copy its bytes to the heap: an in-process test with the counting allocator of `crates/pernix-daemon/tests/alloc.rs` SHALL assert that serving a fixture asset of 64 KiB allocates under 4 KiB.
4. Daemon start SHALL do no hashing, compression or copying of embedded files (all computed at build time).

### Requirement 10: Evidence and handover

**User Story:** As the foreman, I want to verify every criterion without re-running the work.

#### Acceptance Criteria

1. The PR body SHALL hold a requirement-to-test table: every criterion above -> test name and file; a criterion without a test says why.
2. The PR SHALL record local runs of every step of both macOS jobs (`cargo`, `web`, and the new `embed` job), the Linux `cargo` job and the `check` job (`ubuntu:24.04` container, non-root user), each with its command, exit status and duration.
3. Every existing test (cargo workspace, web vitest, web e2e against the fake, `check-pm`, node unit tests) SHALL stay green.

## Non-Functional Requirements

### Code Architecture and Modularity
- New code in `crates/pernix-api` only: one static-serving module plus `build.rs`. `routes.rs` changes only at `fallback`. `pernix-daemon` unchanged beyond tests.
- Asset table generated at build time into `OUT_DIR`; no runtime index building.
- Files outside `crates/` limited to: `xtask/src/release.rs`, `.github/workflows/release.yml`, `.github/workflows/build.yml` (Q3), spec docs, `tests/unit/release-workflow.test.mjs`, and the `web/` files of Q1 and Q2. Exact list in design.md.

### Performance
- R9. Asset responses use `Bytes::from_static`. No per-request hashing, compression or encoding negotiation allocation beyond header values.

### Security
- Loopback only, `Host` check on every UI response (R1.3). No filesystem read at runtime (R2.6), so no traversal surface. CSP unchanged and proven (R5). `nosniff` requires correct content types (R6.5).

### Reliability
- Release can never ship the placeholder (R7.2). Dev builds without `web/dist` still run every API and CLI path.

### Usability
- Placeholder page and build warning name the exact fix (R6.2, R6.3).

## Decisions (for the gate)

- **D1. Missing `web/dist`: placeholder by default, failure when required.** Ordinary `cargo build`/`cargo test` embed a 503 placeholder and warn (keeps the no-node rule). `PERNIX_WEB=require` (set by `xtask dist` and the smoke job) fails the build. Rejected: always fail (forces node on every Rust worker); silently serve nothing (hides the fault).
- **D2. Embed with `build.rs` + `include_bytes!`, not `include_dir`.** `architecture.md:71` names `include_dir`; it is not in `Cargo.lock` and a generated table does the same job with no dependency. ETag from workspace `sha2` as a build-dependency (already pinned).
- **D3. Precompress in Node, not Rust.** Rust has no gzip or brotli in the workspace; Node zlib has both built in and is what `check-size` measures with. Where the Node step lives: Q1.

## Resolved questions

Foreman 2026-11-26 (journal gate entry 08:53:03Z): "approve requirements.md. D1-D3 accepted." No open questions remain.

1. [x] **Q1. Where is the compression step?** O1: new `web/scripts/compress.mjs` (Node zlib, br quality 11 + gzip level 9, writes `.br`/`.gz` siblings) plus its unit test, appended by one line to the `build` script in `web/package.json`. Condition: size check and existing dist checks measure the same bytes as before (R4.7).
2. [x] **Q2. Where does the daemon smoke live?** O1: new `web/e2e-daemon/`, new `web/playwright.daemon.config.ts`, new script `e2e:daemon` in `web/package.json`. Condition: headless only, no visible window (R8.1).
3. [x] **Q3. Which CI job runs the smoke; release.yml setup actions?** O1: new `embed` job in `build.yml`, matrix ubuntu-24.04 / macos-15 / windows-2025 (macOS run locally per ruling). Conditions: release `web` job gets no secret and read-only permission, `pnpm/action-setup` and `actions/setup-node` pinned by full commit SHA at the versions `build.yml` uses with the tags recorded, existing release-workflow tests extended not loosened, with the xtask-only exception for the `web` job stated in the test (R7.4, R7.6).
4. [x] **Q4. Binary size?** Report only; above 10 MB comes to the foreman before merge (R9.2).

Added by the foreman with the approval: placeholder wording in plain words (R6.3); app-embedded exposure on `pernix system` or `/healthz`, additive field only if needed, decided in design (R6.9, NG3); `xtask dist` failing on a placeholder build proven by a test (R7.7).

## Amendments

- 2026-11-26, record-only, ordered by the foreman at the design gate (ruling on design OQ1 = O1: "example host on the production pernix_api::start path with the real embedded table; no peer override switch in product code, O2 refused. Record the R8.1 wording amendment."): R8.1 "against a `pernixd` built with `PERNIX_WEB=require`" -> "against a daemon built from the production `pernix_api::start` path with `PERNIX_WEB=require`". No gate.
