---
status: approved
createdAt: 2026-11-26T09:01:21Z
updatedAt: 2026-11-26T09:04:46Z
approvedAt: 2026-11-26T09:04:46Z
---

# Design: embed-web (serve the built SPA from pernixd with ETag, compression, CSP)

**Spec ID:** 2026-11-26-embed-web
**Requirements:** [requirements.md](./requirements.md) (approved 2026-11-26T08:54:08Z)

## Overview

`pernix-api/build.rs` turns `web/dist` into a compile-time table (`Site`) of `&'static [u8]` files with identity, brotli and gzip bodies, content type, cache class and ETags. The router's existing `fallback` handler answers non-API `GET`/`HEAD` on the UI listener from that table. Every other request behaves exactly as on main. No new route, no new crate, no runtime filesystem read, no runtime compression.

Without `web/dist` the build embeds a placeholder page (503) and warns. With `PERNIX_WEB=require` (set by `xtask dist` and the `embed` CI job) it fails. Node writes the `.br`/`.gz` siblings as the last step of `pnpm run build`, after `check-dist` and `check-size`. `release.yml` builds the web app once and hands the same `web/dist` to all six target builds. `xtask dist` proves each `pernixd` holds that `index.html` and not the placeholder.

## Code Reuse Analysis

### Existing Components to Leverage
- **`routes::fallback` + `Gate`** (`crates/pernix-api/src/routes.rs:578`, `:257-299`): the single integration point. `Gate` already does the UI `Host` check (421), the in-flight count and the stopping 503 (R1.3).
- **`headers::apply` via `secure` middleware** (`headers.rs:10-22`, `routes.rs:244-247`): adds CSP and the other headers to static responses too. `Cache-Control` is `or_insert`, so the table's cache value wins (comment at `headers.rs:18` anticipated this). CSP text unchanged (R5.1).
- **`ApiError::NotFound("route")`**: unchanged answer for API paths, CLI listener and non-GET/HEAD (R1.2, R1.5, R2.1).
- **`Listener` / `ConnInfo`** (`listen.rs:29-44`): `c.info.listener == Listener::Ui` decides who may get the app (R1.1, R1.2).
- **`sha2`** (workspace pin `=0.11.1`): build-dependency for ETags. Same package as the normal dependency, so `Cargo.lock` gains no package.
- **`pernix-svc/build.rs` pattern**: build-time env, `rerun-if-env-changed`, immune to `--all-features` (R6.6).
- **`xtask::release::{copy_built, version_line_ok}`** (`xtask/src/release.rs:213-290`): the web check sits beside the version-line check, before any copy (R7.2, R7.7).
- **`dist_bad_version_line_copies_nothing`** (`release.rs:613`): template for the placeholder test.
- **`check-size.mjs` `measure`/`check`, `check-dist.mjs`**: unchanged. Their file filters (`/\.(js|css)$/`, `/\.(html|css|svg)$/`) already ignore `.br`/`.gz` names, and compression runs after them (R4.7).
- **`web/scripts/e2e.mjs`**: env scrub, scratch HOME, browsers path. Reused by `e2e:daemon` with `--config` (R8.1).
- **`web/e2e/test.ts` `collectErrors`**: console, page error and CSP violation collector, imported unchanged (R5.3, R8.2).
- **Daemon test support** (`crates/pernix-daemon/tests/support/`): `Daemon`, `FakeRuntime`, `fake_orca`, `world::one_repo`, `world::create`, `seed_session`, `outside_peer`, `Scratch` (scratch HOME, scrubbed env). The smoke host reuses all of it (DD8).
- **Counting allocator** (`crates/pernix-daemon/tests/alloc.rs`): gains a byte counter for R9.3.
- **`DaemonInfo` optional-field pattern** (`wire.rs:1083-1089`, `watch_journal`): template for R6.9.

### Integration Points
- **Router**: `fallback` only. `ROUTES` table, CLI parity test and `routes.rs:1221` body-slice test unchanged.
- **`Opts` / `App`**: one new field `web: &'static Site` each. Two `Opts` constructors: `crates/pernix-daemon/src/main.rs:142`, `crates/pernix-daemon/tests/support/mod.rs:413`.
- **`GET /api/system`** (`routes.rs:1088` builds `DaemonInfo`): adds `web` (DD7).
- **Generated types**: `cargo xtask gen-ts` rewrites `web/src/api/DaemonInfo.ts` and `index.ts` and adds `web/src/api/WebState.ts` (1 new generated file).

## Architecture

```mermaid
graph TD
  subgraph build[build time]
    V[pnpm run build: vite] --> CD[check-dist] --> CS[check-size] --> CZ[compress.mjs: .br/.gz siblings]
    CZ --> D[(web/dist)]
    D --> BR[pernix-api build.rs + build/embed.rs]
    P[src/placeholder.html] -.dist absent, PERNIX_WEB unset.-> BR
    BR --> G[OUT_DIR/web.rs: static EMBEDDED: Site]
  end
  subgraph run[request on pernixd]
    R[request] --> L{listener}
    L -->|CLI| API[axum routes as main]
    L -->|UI| API
    API -->|no route| F[fallback]
    F -->|CLI, non-GET/HEAD, /api*, /healthz| NF[404 not-found route]
    F -->|UI GET/HEAD non-API| S[web::serve EMBEDDED]
    S --> SH[shell index.html 200 / placeholder 503]
    S --> AS[asset 200 or 304, br/gz/identity]
    S --> M[missing asset 404 empty]
  end
```

Release wiring:

```mermaid
graph LR
  T[tag] --> W[web job: pnpm build incl. checks + compress] -->|artifact web-dist| B[build x6: download to web/dist, cargo xtask dist]
  T --> B
  B -->|PERNIX_WEB=require; binary holds dist index.html, no placeholder marker| A[assemble] --> PB[publish]
```

### Modular Design Principles
- `build/embed.rs`: pure scan + classify + render, shared by `build.rs` and its test through `#[path]`.
- `src/web.rs`: table types + `serve` + header parsing. No I/O.
- `routes.rs`: three-line dispatch in `fallback`.

## Components and Interfaces

### C1 `crates/pernix-api/build.rs` (new)
- **Purpose:** produce `$OUT_DIR/web.rs`.
- **Behaviour:** `dist = CARGO_MANIFEST_DIR/../../web/dist`. Emits `cargo::rerun-if-changed=` for `../../web/dist`, `build.rs`, `build/embed.rs`, `src/placeholder.html`, and `cargo::rerun-if-env-changed=PERNIX_WEB`. Then calls `embed::plan(&dist, env::var("PERNIX_WEB").ok().as_deref())` and only acts on its result:
  - `Ok(Plan::App(files))` -> write `embed::render(&files)`.
  - `Ok(Plan::Placeholder { warning })` -> print `cargo::warning={warning}`, write `embed::render_placeholder(<abs src/placeholder.html>)` (R6.2).
  - `Err(text)` -> `panic!("{text}")` (R6.4, R5.2, R6.5, unknown `PERNIX_WEB`).
  All decisions and texts live in `embed::plan` (C2), so tests cover them without running a build.
- Spawns nothing (R6.1). Writes only `OUT_DIR`.
- **Rerun verified** on cargo 1.100.0 (scratch crate, 2026-11-26): a `rerun-if-changed` dir that does not exist leaves the crate `Fresh`; creating it or touching a file inside marks it `Dirty`; unchanged it stays `Fresh`. So R6.8 holds in both states. `include_bytes!` dep-info also tracks every embedded file.

### C2 `crates/pernix-api/build/embed.rs` (new, pure)
```rust
pub struct Entry { pub url: String, pub abs: String, pub ctype: &'static str,
                   pub immutable: bool, pub etag: String, pub br: Option<String>, pub gz: Option<String> }
pub enum Error { NoType(String), Inline(String, &'static str), Unhashed(String), NotUtf8(PathBuf), Io(PathBuf, std::io::Error) }
pub enum Plan { App(Vec<Entry>), Placeholder { warning: String } }
pub fn plan(dist: &Path, pernix_web: Option<&str>) -> Result<Plan, String>;
pub fn scan(dist: &Path) -> Result<Vec<Entry>, Error>;   // sorted by url
pub fn render(files: &[Entry]) -> String;                 // Rust source of EMBEDDED (Kind::App)
pub fn render_placeholder(placeholder_abs: &str) -> String; // Kind::Placeholder, no files
pub fn ctype(ext: &str) -> Option<&'static str>;
pub fn inline_violation(html: &str) -> Option<&'static str>;
```
- `plan`, the whole build decision:
  - `pernix_web` not `None`, not `""` and not `"require"` -> `Err("PERNIX_WEB=<value> is not a known value: set PERNIX_WEB=require or leave it unset")`. Rejected rather than treated as unset, so a typo in a release env never silently ships a placeholder.
  - `dist/index.html` present (either env) -> `scan(dist)`; `Ok` -> `Plan::App`, `Err(e)` -> `Err(e.to_string())`.
  - absent, `pernix_web` = `Some("require")` -> `Err("web/dist/index.html missing (PERNIX_WEB=require): run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build")`.
  - absent, `None` or `Some("")` -> `Plan::Placeholder { warning: "web/dist missing: pernixd serves the placeholder page. Run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build, then rebuild." }`.
- Walk recursively. Skip `.vite/` and every dotfile/dot dir. A file ending `.br`/`.gz` whose base exists is attached as `br`/`gz` of the base, never its own entry (R2.5). An orphan sibling is skipped.
- `url` = `/` + dist-relative path with `/` separators. `abs` = absolute path; non-UTF-8 -> `NotUtf8`. Rendered with `{:?}` so Windows backslashes escape.
- `ctype`: `html` `text/html; charset=utf-8`, `js`/`mjs` `text/javascript; charset=utf-8`, `css` `text/css; charset=utf-8`, `svg` `image/svg+xml`, `png` `image/png`, `json` `application/json`, `ico` `image/x-icon`, `txt` `text/plain; charset=utf-8`. Else `NoType(url)` (R6.5).
- `immutable` iff `url` starts with `/assets/`. A file there without a hash-shaped segment (`-` then 8+ of `[A-Za-z0-9_-]` before the last `.`) -> `Unhashed(url)`, so a mutable name is never cached immutable (R3.1). `web/public` files land at the root and are `no-cache` (R2.7, R3.2).
- `etag` = `"` + first 32 hex of SHA-256(identity bytes) + `"` (128 bits). `br` tag = same with `-br` before the closing quote, `gz` with `-gz` (R3.3, R3.5).
- `inline_violation(index.html)`, ASCII case-insensitive scan of tags: `<script` tag without `src=` -> `"inline <script>"`; any `<style` -> `"<style> element"`; ` style=` inside a tag -> `"style= attribute"`; ` on<letters>=` inside a tag -> `"on*= attribute"`. Hit -> `Inline("/index.html", what)` (R5.2).
- Rendered source: `pub static EMBEDDED: Site = Site { kind: Kind::App, files: &[File { url: "...", ctype: "...", cache: Cache::Immutable|Cache::Revalidate, etag: "...", etag_br: "...", etag_gz: "...", identity: include_bytes!("..."), br: Some(include_bytes!("...")) | None, gz: ... }, ...] };`
- Placeholder source: `pub static EMBEDDED: Site = Site { kind: Kind::Placeholder(include_bytes!("<abs src/placeholder.html>")), files: &[] };`. Only this mode names `placeholder.html`, so a real build carries no placeholder bytes (DD6).

### C3 `crates/pernix-api/src/web.rs` (new)
```rust
pub enum Cache { Immutable, Revalidate }
pub enum Kind { App, Placeholder(&'static [u8]) }
pub struct File { pub url: &'static str, pub ctype: &'static str, pub cache: Cache,
                  pub etag: &'static str, pub etag_br: &'static str, pub etag_gz: &'static str,
                  pub identity: &'static [u8], pub br: Option<&'static [u8]>, pub gz: Option<&'static [u8]> }
pub struct Site { pub kind: Kind, pub files: &'static [File] }
include!(concat!(env!("OUT_DIR"), "/web.rs"));      // EMBEDDED

impl Site {
    pub fn state(&self) -> WebState;                   // App -> Embedded, Placeholder -> Placeholder
    fn file(&self, url: &str) -> Option<&File>;      // binary search on url
}
pub fn is_api(path: &str) -> bool;                   // "/healthz" | "/api" | "/api/..." (R2.1)
pub fn is_asset(path: &str) -> bool;                 // last segment has '.', or starts with "/assets/" (R2.2)
pub fn serve(site: &Site, path: &str, h: &HeaderMap, head: bool) -> Response;
fn coding(accept: Option<&[u8]>) -> Coding;          // Br | Gzip | Identity
fn not_modified(inm: Option<&[u8]>, tag: &str) -> bool;
```
`serve`:
1. `Kind::Placeholder(page)`: asset path -> 404 empty. Shell path -> 503, `text/html; charset=utf-8`, `Cache-Control: no-store`, body `page` (R6.3).
2. Shell path -> look up `/index.html` (R2.3). Asset path -> look up `path` as given, raw (no percent-decoding, query already split off by `Uri::path`) (R2.4, R2.6). Miss -> 404, empty body, no `Content-Type` (R2.5).
3. `coding`: split `Accept-Encoding` on `,`; token name before `;`, case-insensitive; `q=0`, `q=0.`, `q=0.0`, `q=0.00`, `q=0.000` exclude; `*` stands for any coding not named. Preference fixed br > gzip > identity among accepted codings the file has (R4.2). Other q values do not reorder (DD5).
4. Headers: `Content-Type` = `ctype`; `Cache-Control` = `public, max-age=31536000, immutable` or `no-cache` (R3.1, R3.2); `ETag` = tag of the chosen coding; `Vary: Accept-Encoding` iff the file has `br` or `gz` (R4.3); `Content-Encoding` for br/gzip; `Content-Length` = chosen body length.
5. `If-None-Match` lists, `W/` prefix stripped, `*` matches -> 304 with `ETag`, `Cache-Control`, `Vary`, empty body (R3.4).
6. `head` -> same headers, empty body (explicit, not left to axum).
- Bodies are `Body::from(Bytes::from_static(..))`: no copy (R9.3). Header values from `HeaderValue::from_static` except `Content-Length`.

### C4 `crates/pernix-api/src/routes.rs` (changed)
- `App` gains `pub web: &'static Site`.
- `fallback`:
```rust
async fn fallback(_g: Gate, State(c): State<Conn>, method: Method, uri: Uri, h: HeaderMap) -> Response {
    let get = method == Method::GET || method == Method::HEAD;
    if c.info.listener == Listener::Ui && get && !web::is_api(uri.path()) {
        return web::serve(c.app.web, uri.path(), &h, method == Method::HEAD);
    }
    ApiError::NotFound("route".into()).into_response()
}
```
  `Gate` runs first, so Host 421 and stopping 503 apply to static too (R1.3). No session extractor (R1.4).
- `system` handler: `DaemonInfo { .., web: Some(c.app.web.state()) }` (R6.9).

### C5 `crates/pernix-api/src/lib.rs` (changed)
- `pub mod web;`. `Opts` gains `pub web: &'static web::Site` (doc: "`&web::EMBEDDED` in production; tests pass a fixture"). `start` moves it into `App`.

### C6 `crates/pernix-api/src/placeholder.html` (new)
Static page, no script, no style, no inline attributes. Text:
- Title "Pernix: web app not built".
- "This pernixd was built without the web app, so there is no board to show."
- "To get it, run these in the pernix-marketplace checkout, then rebuild and restart pernixd:" followed by `pnpm --dir web install --frozen-lockfile`, `pnpm --dir web run build`, `cargo build -p pernix-daemon --bin pernixd`.
- "Release builds always include the web app."
- First line: `<!-- pernix-web-placeholder -->` (the marker `xtask dist` searches for, DD6).

### C7 `crates/pernix-model/src/wire.rs` (changed, R6.9 mechanism)
- New `pub enum WebState { Embedded, Placeholder }`, kebab-case, ts export.
- `DaemonInfo` gains `pub web: Option<WebState>` with `#[serde(default, skip_serializing_if = "Option::is_none")]` and `#[cfg_attr(feature = "ts", ts(optional))]`, same as `watch_journal`. The daemon always sends `Some`. Optional, so an older daemon's reply still decodes in a newer CLI, and the fake server's system fixtures still typecheck unchanged. `/healthz` unchanged (DD7).

### C8 `crates/pernix-cli/src/out.rs` (changed)
- `system()` first line gains `  web <embedded|placeholder>` after the `ui` part. Omitted when `web` is `None`. `--json` passes the field through.

### C9 `crates/pernix-daemon/src/main.rs` (changed)
- `Opts { .., web: &pernix_api::web::EMBEDDED }`.

### C10 `xtask/src/release.rs` (changed)
- `dist(target, version, out)` -> `dist_in(target, version, out, web_dist)`. `run` passes `CARGO_MANIFEST_DIR/../web/dist`. Order: version check, target check, then read `web_dist/index.html`. Missing -> `Err("web/dist/index.html missing: run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build")` before cargo (R7.3).
- Cargo child gets `.env("PERNIX_WEB", "require")` next to `PERNIX_LIVE_SVC` (R7.2). `no_live_cargo_test` still sees exactly one live flag line and one `Command::new(`.
- `copy_built(built, out, target, version, web_dist: &Path)`: for `pernixd`, after the version line, `web_check(&bytes, web_dist)`:
  - contains `PLACEHOLDER_MARKER` (`"pernix-web-placeholder"`) -> `Err("<path>: web app not embedded (placeholder build)")`;
  - for every file the embed takes from `web_dist` (same skip rules as `embed::scan`: no `.vite/`, no dotfiles, `.br`/`.gz` siblings only when their base exists), in sorted order: its bytes must occur as a contiguous run in the binary, else `Err("<path>: bytes of web/dist/<rel> absent")` naming the first missing file. This covers `index.html`, every asset's identity bytes and the br/gz siblings.
  - shortcut: naive contiguous search per file (`windows().any()`), about 30 files over a ~10 MB binary; switch to a single-pass multi-pattern search if `xtask dist` time grows noticeably.
  Checked before any copy, so nothing lands in `--out` (R7.7).
- Tests: `dist_placeholder_build_copies_nothing` (fake `pernixd` = version line + `<!-- pernix-web-placeholder -->`) (R7.7); `dist_index_absent_copies_nothing`; `dist_asset_absent_copies_nothing` (scratch `web/dist` with `index.html`, `assets/a-12345678.js` and its `.gz`; fake `pernixd` = version line + index bytes + gz bytes, missing the js bytes -> `Err` naming `assets/a-12345678.js`, `--out` empty); `dist_all_web_bytes_present_copies` (all bytes present -> both binaries copied); `dist_without_web_dist_refused_before_cargo` (`dist_in` with a scratch path, error before cargo runs); `placeholder_holds_marker` (`include_str!("../../crates/pernix-api/src/placeholder.html")` contains `PLACEHOLDER_MARKER`, which ties the two crates without a dependency). The existing `dist_bad_version_line_copies_nothing` passes a scratch `web_dist`.

### C11 `web/scripts/compress.mjs` + `web/scripts/compress.test.mjs` (new; Q1 O1)
- `export function compress(dir)`: walk `dir` (skip `.vite`), delete existing `.br`/`.gz` files first so re-runs are idempotent, then for each `.js .css .html .svg .json` file over 1024 B write `<f>.br` (`brotliCompressSync`, `BROTLI_PARAM_QUALITY` 11, `BROTLI_PARAM_SIZE_HINT` = length) and `<f>.gz` (`gzipSync`, `level: 9`), each only if smaller than identity (R4.1, R4.5). Returns `{file, identity, br, gz}` rows. As main script it runs on `../dist` and prints rows.
- Test (vitest, matched by `scripts/**/*.test.mjs`): temp dist with index.html, one js, one css, a `.vite/manifest.json`; checks round trip (`brotliDecompressSync`/`gunzipSync` equal identity), the ≤1 KiB skip, idempotence, and R4.7: `check(dir)` from `check-size.mjs` and `measure(dir)` are deep-equal before and after `compress`, and `check-dist.mjs` copied into `<tmp>/scripts/` and run on `<tmp>/dist` has the same exit code and stderr before and after.
- `web/package.json` `build`: `vite build && node scripts/check-dist.mjs && node scripts/check-size.mjs && node scripts/compress.mjs` (the one allowed build-script line).

### C12 Daemon smoke (Q2 O1)
- **`crates/pernix-daemon/examples/web_host.rs`** (new): `#[path = "../tests/support/mod.rs"] mod support;`. `Daemon::new("web-host")`, `web = &pernix_api::web::EMBEDDED` (explicit opt-in; the support default is `FIXTURE`), `procs = Some(outside_peer())`, `world::one_repo(&d, "alice", &[])`, `start()` (real `pernix_api::start`, `web` = `&EMBEDDED`), seeds one One-Off item through `world::human(&d, &world::seed_session(&d))` + `world::create`, then prints one JSON line `{"ui":"http://127.0.0.1:<port>","data":"<data dir>","item":"it_…"}` and blocks on stdin. EOF -> `d.stop()`, scratch dropped (removes its dirs). Hard stop: exits after 15 min regardless. Examples get dev-dependencies, so `FakeRuntime` and `fake_orca` work unchanged. See OQ1.
- **`web/playwright.daemon.config.ts`** (new): `testDir: "e2e-daemon"`, `globalSetup: "./e2e-daemon/setup.ts"`, `globalTimeout: 600_000`, `timeout: 60_000`, `retries: 0`, `use: { headless: true, browserName: "chromium" }`, projects `desktop` (1440x900) and `mobile` (393x852, `isMobile`, `hasTouch`) as in `playwright.config.ts`; `bytes.spec.ts` only in `desktop`. Headless only, no visible window (R8.1).
- **`web/e2e-daemon/setup.ts`** (new): requires env `PERNIX_WEB_HOST` and `PERNIX_CLI` (absolute paths, else throws naming them); spawns the host (`shell: false`, inherited scrubbed env from `e2e.mjs`), reads the first stdout line within 120 s, exports `PERNIX_UI`, `PERNIX_DATA`, `PERNIX_ITEM`; teardown ends stdin, waits 10 s, then kills.
- **`web/e2e-daemon/test.ts`** (new): `test.extend` with `baseURL = PERNIX_UI`, `page` wrapped by `collectErrors` from `../e2e/test` (R5.3), and `openUrl()` = `execFileSync(PERNIX_CLI, ["--data-dir", PERNIX_DATA, "open", "--no-browser"], { timeout: 15_000 })`, which returns the printed URL (one token per call; the real CLI mints over the real CLI socket) (R8.2).
- **`web/e2e-daemon/smoke.spec.ts`** (new), both projects:
  - open: `goto(openUrl())` -> URL path `/board`, no `#t=`; board heading visible; New item enabled (writable only when Connected = SSE up) (R1.6, R8.2).
  - shell response headers: `content-security-policy` = `default-src 'self'`, `cache-control` = `no-cache`, `etag` present (R3.2, R5.1).
  - deep links: `goto('/items/'+PERNIX_ITEM)` shows the item title; `reload()` same; `goto('/board')` + `reload()` (R2.3).
  - unknown route `/no-such-page`: client not-found page (R2.3).
  - missing asset: `request.get('/assets/nope-12345678.js')` -> 404, body empty, not `text/html` (R2.5).
  - theme: same steps as `e2e/theme.spec.ts` (avatar menu Dark, reload, `html[data-theme=dark]`) (R2.7).
  - every test: zero console errors, page errors and CSP violations (fixture) (R5.3).
- **`web/e2e-daemon/bytes.spec.ts`** (new, desktop): for every file in `web/dist` (skip `.vite`, siblings), raw `node:http` GET with `Accept-Encoding: br`, `gzip`, and none. Asserts `Content-Encoding` is br/gzip iff the sibling exists, decodes with `brotliDecompressSync`/`gunzipSync`, compares to the file bytes. Also: `ETag` differs per coding; `If-None-Match` with the received tag -> 304 empty; hashed files carry `immutable` (R3, R4.4, R8.3).
- **`web/package.json`**: `"e2e:daemon": "node scripts/e2e.mjs --config=playwright.daemon.config.ts"` (the one allowed script line).

### C13 CI: `.github/workflows/build.yml` `embed` job (new; Q3 O1)
Matrix `ubuntu-24.04`, `macos-15`, `windows-2025`; `permissions: contents: read`; `timeout-minutes: 45`; bash. Steps, with actions as `build.yml` already uses them:
1. `actions/checkout@v4`; `rustup toolchain install`; `Swatinem/rust-cache@v2`.
2. `pnpm/action-setup@v6.1.1` (`package_json_file: web/package.json`); `actions/setup-node@v4` (`node-version-file: web/.nvmrc`, `cache: pnpm`, `cache-dependency-path: web/pnpm-lock.yaml`).
3. `pnpm --dir web install --frozen-lockfile`; `pnpm --dir web run build`.
4. `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host`; `cargo build --locked -p pernix-cli --bin pernix`; `cargo build --locked -p pernix-orca --features fake --bin fake-orca`.
5. `pnpm --dir web run e2e:install`; `PERNIX_WEB_HOST=$PWD/target/debug/examples/web_host$EXE PERNIX_CLI=$PWD/target/debug/pernix$EXE pnpm --dir web run e2e:daemon` (`EXE=.exe` on Windows).
The `cargo` job is unchanged and stays node-free: it builds the placeholder, and its tests use fixture sites (R6.7). The tripwire `workflows_never_build_live_tests` stays green (no `PERNIX_LIVE_SVC`).

### C14 CI: `.github/workflows/release.yml` (changed; R7)
- New job `web` (after `tag`, before `build`): `needs: tag`, `runs-on: ubuntu-24.04`, `timeout-minutes: 20`, no `permissions` block (inherits the top-level `contents: read`, as the test demands only one block), no secret, no cargo. Steps: `actions/checkout@<sha> # v7.0.1` (`persist-credentials: false`); `pnpm/action-setup@<sha> # v6.1.1` (`package_json_file: web/package.json`); `actions/setup-node@<sha> # v4.x.y` (`node-version-file: web/.nvmrc`, no cache); `run: pnpm --dir web install --frozen-lockfile`; `run: pnpm --dir web run build`; `actions/upload-artifact@<sha> # v7.0.2` (`name: web-dist`, `path: web/dist/`, `if-no-files-found: error`).
- SHAs: the implementer resolves the full 40-hex commit of `pnpm/action-setup` tag `v6.1.1` and of the `actions/setup-node` release that `v4` points to at implementation (`git ls-remote`, read-only), and records both tags in the `# vX.Y.Z` comments and in the PR body.
- `build`: `needs: [tag, web]`. New step before `cargo xtask dist`: `actions/download-artifact@<sha> # v8.0.2` with `name: web-dist`, `path: web/dist`.
- `assemble`, `publish` unchanged.

### C15 `tests/unit/release-workflow.test.mjs` (changed; R7.6)
- `ALLOWED` += `pnpm/action-setup`, `actions/setup-node`. The exact-set check stays.
- Job list: `['tag', 'web', 'build', 'assemble', 'publish']`.
- `every cargo run is cargo xtask`: the non-cargo allowlist stays as is for every job except `web`. New explicit block with a comment, "Exception (embed-web R7.6): only the web job may run pnpm, exactly these two commands", asserting `web` runs equal `['pnpm --dir web install --frozen-lockfile', 'pnpm --dir web run build']` and that no run line in any other job contains `node`, `npm`, `npx` or `pnpm`.
- New `web job holds no secret and no cargo`: no `secrets.` line, no `cargo`, no `permissions:` in its body.
- `publish needs every build via assemble`: `needs(build)` = `[tag, web]`; `needs(web)` = `tag`.
- `build downloads web-dist before xtask dist`: in `build`'s lines, the `download-artifact` step with `name: web-dist` comes before the `cargo xtask dist` run.
- Permissions, secret, checkout-credentials and timeout tests unchanged; they now cover `web` too.

## Data Models

```
Site      { kind: App | Placeholder(&'static [u8]), files: &'static [File] }   // sorted by url
File      { url, ctype, cache: Immutable | Revalidate, etag, etag_br, etag_gz,
            identity: &[u8], br: Option<&[u8]>, gz: Option<&[u8]> }          // all 'static
WebState  embedded | placeholder                                             // wire, kebab-case
DaemonInfo.web?: WebState                                                    // additive, optional
```

## Decisions

- **DD1 Fallback-only integration.** No route is added, so API and SSE matching cannot change and the `ROUTES`/CLI parity test needs no edit (R2.1). Rejected: `nest_service`/`ServeDir`-style routes (tower-http is not in the lock; routes would join the parity table).
- **DD2 `&'static Site` seam on `Opts`.** Production passes `&EMBEDDED`. Daemon test support defaults `Daemon.web` to the fixed `support::web::FIXTURE`, never `&EMBEDDED`, so every existing and new daemon test behaves the same whether or not a developer built `web/dist` (R6.7). Only two users opt into `&EMBEDDED`: the single "real `EMBEDDED` reports embedded iff `web/dist/index.html` existed" test and the `web_host` smoke example.
- **DD3 Asset rule = dot in last segment or `/assets/` prefix.** Same as the fake server; no client route segment has a dot (`id.rs` hex ids). Hashed = `/assets/` + hash check at build (C2).
- **DD4 ETag = 128-bit SHA-256 prefix per coding, computed at build.** Strong, distinct per representation (RFC 9110 §8.8.3), zero start-up work (R9.4).
- **DD5 Fixed preference br > gzip > identity; only `q=0` honoured.** Every browser sends both without weights; loopback makes weight tuning moot.
- **DD6 Placeholder only in placeholder builds.** Generated code names `placeholder.html` only in that mode, so the marker search in `xtask dist` is exact. A real build carries no placeholder bytes.
- **DD7 R6.9 = one additive optional field `DaemonInfo.web: Option<WebState>` on `GET /api/system` / `pernix system`.** No existing field fits: `build` is the `PERNIX_BUILD` string, `ui` is the listener bind state. `/healthz` stays as is: its bytes are pre-encoded and drive the CLI protocol handshake. One new generated file (`WebState.ts`). No protocol bump (additive, optional).
- **DD8 Smoke host = `examples/web_host.rs` with test seams.** See OQ1.
- **DD9 No runtime compression, no API compression.** Requirements NG2, R4.6.

## Error Handling

1. **`web/dist` absent, dev build.** Warning at build. `pernixd` runs. UI shell paths 503 placeholder, assets 404, `pernix system` says `web placeholder`. API and CLI unaffected.
2. **`web/dist` absent, `PERNIX_WEB=require`.** Build panics with the path and the commands. `xtask dist` refuses earlier with the same fix.
3. **Unknown extension, unhashed `/assets/` file, inline script/style in index.html, non-UTF-8 path.** Build fails naming the file and the problem (C2).
   Unknown `PERNIX_WEB` value: build fails naming the value (`embed::plan`).
4. **Stale dist in a dev build.** Served as built. Release is immune (web job builds fresh; `xtask dist` matches index bytes).
5. **Placeholder binary reaching `xtask dist`.** `copy_built` refuses; `--out` stays empty.
6. **Bad `Host`.** 421 from `Gate` before `serve`.
7. **Daemon stopping.** 503 `stopping` from `Gate`, as for API.
8. **Smoke host fails to start or print.** `setup.ts` throws after 120 s with the host's stderr; Playwright fails the run.

## Testing Strategy

Safety for every run: scratch HOME and data dirs (support `Scratch`, `e2e.mjs` HOME), `unset CLAUDE_CONFIG_DIR` plus each `ORCA_*` name, fake Orca runtime and fake `orca` CLI only, loopback ephemeral ports, headless Chromium, hard timeout on every command, shared `CARGO_TARGET_DIR` with `cargo clean -p` of built members first, no `PERNIX_LIVE_SVC` build except inside `xtask dist`.

### Unit Testing
- `crates/pernix-api/tests/embed_gen.rs` (`#[path = "../build/embed.rs"]`, scratch dirs), `plan` table: dist absent + `None` -> `Placeholder`, warning contains `web/dist` and `pnpm --dir web install --frozen-lockfile && pnpm --dir web run build` (R6.2); dist absent + `Some("")` -> same `Placeholder`; dist absent + `Some("require")` -> `Err` containing `web/dist/index.html` and the same commands (R6.4); dist present + `None`, `Some("")`, `Some("require")` -> `App`; `Some("requrie")` with dist absent and present -> `Err` naming the value; dist present with an unknown extension -> `Err` naming the file. Also: scan sorts and maps urls; `.vite` and orphan siblings skipped; siblings attach to their base; ctype table and `NoType`; `Unhashed`; `inline_violation` table (inline script, `<style>`, `style=`, `onclick=`, plus clean Vite-shaped index passes); ETag format and per-coding suffixes; ETag changes when bytes change; render output names `placeholder.html` only in placeholder mode.
- `crates/pernix-api/src/web.rs` `#[cfg(test)]`: `is_api`, `is_asset` tables; `coding` table (`br`, `gzip`, `br;q=0, gzip`, `*`, `*;q=0`, `identity`, empty, uppercase, `q=0.000`); `not_modified` table (exact, list, `W/`, `*`, mismatch).
- `crates/pernix-model` wire round-trip: `DaemonInfo` with and without `web`.
- `crates/pernix-cli/src/out.rs`: system line shows `web embedded`, omits when absent.
- `xtask/src/release.rs`: C10 tests.
- `web/scripts/compress.test.mjs`: C11.
- `tests/unit/release-workflow.test.mjs`: C15.

### Integration Testing
`crates/pernix-daemon/tests/web.rs` (new), using `Daemon` with its default `web` = `support::web::FIXTURE` (the support default for every daemon test, DD2) (new `crates/pernix-daemon/tests/support/web.rs`: index.html, `/assets/index-AbCd1234.js` (64 KiB, br and gz forms as distinct marker bytes), `/assets/index-AbCd1234.css` (identity only), `/theme-boot.js`, `/agents/claude.png`), plus `PLACEHOLDER` built in the test from `include_bytes!` of `placeholder.html`:
- UI listener: `/`, `/open`, `/board`, `/items/it_0123456789/threads`, `/no-such-page`, `/board/`, `/board?x=1` -> 200 index bytes, html type (R1.1, R2.3).
- CLI listener: `/`, `/board`, `/assets/index-AbCd1234.js` -> 404 JSON `not-found` id `route`, same as main (R1.2).
- Bad Host on `/` and an asset -> 421, no body (R1.3). No cookie -> 200 (R1.4). `POST /board`, `PUT /assets/x.js` -> 404 route (R1.5).
- `/api`, `/api/`, `/api/nope`, `/healthz` and every `ROUTES` GET path with a bad id -> same status and body as before, never html (R2.1). `/api/events` SSE frames and headers unchanged (no `Content-Encoding`, `no-store`) (R4.6, R3.6).
- Missing: `/assets/nope-12345678.js`, `/assets/`, `/assets/index-AbCd1234.js.br`, `/.vite/manifest.json`, `/assets/../index.html`, `/%2e%2e/index.html`, `/x.png` -> 404 empty, not html (R2.5).
- Cache headers per class; ETag per coding; 304 on match with `Vary`, empty body; HEAD gives headers and empty body (R3.1-R3.4, C3.6).
- Negotiation: `br` -> br bytes + `Content-Encoding: br`; `gzip` -> gz; none -> identity; `br;q=0, gzip` -> gz; css (no siblings) -> identity without `Vary` (R4.2, R4.3).
- CSP and the other `headers.rs` headers on shell, asset, 404 and 304 (R5.1).
- Placeholder site: shell paths 503, `no-store`, page bytes contain the marker and the three commands; asset 404; `GET /api/system` `daemon.web` = `placeholder`; fixture site -> `embedded` (R6.3, R6.9).
- Real `EMBEDDED` (the only daemon test that sets `d.web = &pernix_api::web::EMBEDDED`): `GET /api/system` reports `embedded` iff `web/dist/index.html` existed at build (asserted against `Path::exists` at test compile via `env!("CARGO_MANIFEST_DIR")`).
- `crates/pernix-daemon/tests/alloc.rs`: new row `serve_embedded_asset`: `web::serve` of the 64 KiB fixture asset, total bytes allocated < 4096 (adds a per-thread byte counter beside the existing count) (R9.3).

### End-to-End Testing
- `web/e2e-daemon/smoke.spec.ts` + `bytes.spec.ts` against `web_host` (C12), desktop and mobile, in the `embed` job on 3 OS and locally on this Mac (R8).
- Existing `pnpm run e2e` against the fake: unchanged and green (R10.3).

### Footprint (R9.1, R9.2; measured, reported, no gate)
Recorded in `docs/specs/2026-11-26-embed-web/ci-evidence.md`, same host, same commands, aarch64-apple-darwin:
1. Baseline: `git archive main | tar -x -C <scratch>/main`, `cargo build --release --locked -p pernix-daemon --bin pernixd` there (shared target dir). Branch: `pnpm --dir web run build`, then `PERNIX_WEB=require cargo build --release --locked -p pernix-daemon --bin pernixd`. Report `stat` size of both and the delta, against the 6-10 MB expectation. Above 10 MB: stop, foreman rules before merge.
2. Each binary: scratch HOME and data dir, `pernixd run --data-dir <d> --ui-addr 127.0.0.1:<free> --orca-user-data <empty dir> --orca-cli <fake-orca>`, under `timeout 420`. `ps -o rss=,time= -p <pid>` at 60 s; idle CPU = Δ`time` from 60 s to 360 s / 300 s. Branch only: at 60 s also fetch the shell and every `web/dist` file with `curl --compressed` (one full app load), then RSS 60 s later.
3. Pass marks from D9: idle RSS < 40 MB, idle CPU < 0.15 % of a core. Scratch dirs and the baseline tree are deleted after.

### Requirement-to-test map (seed for the PR table, R10.1)

| Req | Tests |
|---|---|
| R1.1-R1.5 | `pernix-daemon/tests/web.rs` |
| R1.6 | `web/e2e-daemon/smoke.spec.ts` open |
| R2.1-R2.6 | `tests/web.rs`; `web.rs` unit `is_api`/`is_asset`; smoke deep links, missing asset |
| R2.7 | `tests/web.rs` `/theme-boot.js`, `/agents/claude.png`; smoke theme |
| R3.1-R3.6 | `tests/web.rs`; `embed_gen.rs` ETag; `bytes.spec.ts` |
| R4.1, R4.5 | `compress.test.mjs` |
| R4.2-R4.3 | `tests/web.rs`; `web.rs` unit `coding` |
| R4.4 | `bytes.spec.ts`; `compress.test.mjs` round trip |
| R4.6 | `tests/web.rs` SSE/API headers |
| R4.7 | `compress.test.mjs` |
| R5.1 | `tests/web.rs`; smoke headers |
| R5.2 | `embed_gen.rs` `inline_violation` |
| R5.3 | smoke fixture (every test) |
| R6.1, R6.6 | `embed_gen.rs` source test: no `std::process` in `build.rs` or `build/embed.rs`; `PERNIX_WEB` read via env only (no `[features]` entry) |
| R6.2 | `embed_gen.rs` `plan` absent + unset/empty -> `Placeholder` with warning text; `tests/web.rs` placeholder site behaviour |
| R6.4 | `embed_gen.rs` `plan` absent + `require` -> `Err` text; unknown value -> `Err`; present + `require` -> `App` |
| R6.3, R6.9 | `tests/web.rs` placeholder + system; `out.rs` unit; wire round trip |
| R6.5 | `embed_gen.rs` `NoType` |
| R6.7 | `tests/web.rs` uses fixtures; `cargo` job has no node |
| R6.8 | build fingerprint is cargo behaviour: rerun experiment recorded here and repeated in ci-evidence (touch dist -> Dirty; unchanged -> Fresh) |
| R7.1, R7.4-R7.6 | `release-workflow.test.mjs`; tripwire |
| R7.2, R7.3, R7.7 | `xtask/src/release.rs` tests (`dist_placeholder_build_copies_nothing`, `dist_index_absent_copies_nothing`, `dist_asset_absent_copies_nothing`, `dist_all_web_bytes_present_copies`, `dist_without_web_dist_refused_before_cargo`) |
| R8.1-R8.4 | `e2e-daemon/*`, `embed` job, local macOS run. Release link: `web_host` serves the same generated `EMBEDDED` table as `pernixd` (one `pernix-api` build script, same `web/dist`), and `xtask dist` proves every release `pernixd` contains the bytes of every embedded `web/dist` file (C10). Together these prove the release binary serves the bytes the smoke exercised |
| R9.1, R9.2 | ci-evidence measurement (no test: report only, ruling Q4) |
| R9.3 | `alloc.rs` `serve_embedded_asset` |
| R9.4 | review: generated table is `static`; no start-up code path touches it |
| R10.1-R10.3 | PR body, ci-evidence.md |

## Files

New: `crates/pernix-api/build.rs`, `crates/pernix-api/build/embed.rs`, `crates/pernix-api/src/web.rs`, `crates/pernix-api/src/placeholder.html`, `crates/pernix-api/tests/embed_gen.rs`, `crates/pernix-daemon/examples/web_host.rs`, `crates/pernix-daemon/tests/web.rs`, `crates/pernix-daemon/tests/support/web.rs`, `web/scripts/compress.mjs`, `web/scripts/compress.test.mjs`, `web/playwright.daemon.config.ts`, `web/e2e-daemon/setup.ts`, `web/e2e-daemon/test.ts`, `web/e2e-daemon/smoke.spec.ts`, `web/e2e-daemon/bytes.spec.ts`, `web/src/api/WebState.ts` (generated), `docs/specs/2026-11-26-embed-web/ci-evidence.md`.

Changed: `crates/pernix-api/Cargo.toml` (`[build-dependencies] sha2 = { workspace = true }`), `crates/pernix-api/src/lib.rs`, `crates/pernix-api/src/routes.rs`, `crates/pernix-model/src/wire.rs`, `crates/pernix-cli/src/out.rs`, `crates/pernix-daemon/src/main.rs`, `crates/pernix-daemon/tests/support/mod.rs` (`Daemon.web` field, default `&web::FIXTURE` (never `&EMBEDDED`), passed in `opts()`; `pub mod web;`), `crates/pernix-daemon/tests/alloc.rs`, `web/src/api/DaemonInfo.ts` and `web/src/api/index.ts` (generated), `web/package.json` (build line, `e2e:daemon` line), `xtask/src/release.rs`, `.github/workflows/build.yml`, `.github/workflows/release.yml`, `tests/unit/release-workflow.test.mjs`, `web/tsconfig.json` (`include` gains `"e2e-daemon", "playwright.daemon.config.ts"`, OQ2 = O1).

Unchanged, checked: `scripts/build.mjs` (plugin generator, never reads `web/`), `web/scripts/check-size.mjs`, `web/scripts/check-dist.mjs`, `web/scripts/e2e.mjs`, `web/e2e/**`, `web/playwright.config.ts`, every hand-written `web/src` file, `Cargo.lock` (no new package; verify with `--locked`), `crates/pernix-svc/**`.

## Resolved questions

Foreman 2026-11-26: "approve design.md."

1. [x] **OQ1. Smoke host is not the `pernixd` binary (R8.1 wording).** R8.1 says the smoke runs "against a `pernixd` built with `PERNIX_WEB=require`" and gets its URL from the real `pernix open`. Minting needs a `Human` peer. engine-api peer rule (macOS: any same-uid ancestor whose executable is inside `Orca.app`) classifies every process started from an Orca terminal as inside, even with `ORCA_*` unset, so a real `pernixd` refuses `pernix open` in every local run, and local macOS runs are the required evidence.
   - O1: `crates/pernix-daemon/examples/web_host.rs` runs the production `pernix_api::start` with `&EMBEDDED` (built with `PERNIX_WEB=require`), fake Orca, seeded repo and item, and the existing `outside_peer` seam. The real `pernix` CLI mints over the real socket. Only `pernixd`'s argv parsing, logger and service glue are not exercised (`main.rs`, covered by existing tests).
   - O2: real `pernixd` plus a peer override switch compiled only under a build-time cfg. Adds a security-relevant switch to the daemon crate.
   - O3: real `pernixd`, CI only. No local macOS evidence, which the CI ruling requires.
   - Resolved: O1 ("example host on the production pernix_api::start path with the real embedded table; no peer override switch in product code, O2 refused"). R8.1 amended record-only (requirements.md "Amendments"). Added proof: `xtask dist` byte check of every embedded file (C10). Recommendation was: O1, with R8.1 amended record-only to "a daemon built from the production `pernix_api::start` path with `PERNIX_WEB=require`".
2. [x] **OQ2. `web/tsconfig.json` include.** It lists `src`, `e2e`, `scripts`, `vite.config.ts`, `playwright.config.ts`. Without a change, `pnpm run typecheck` skips `e2e-daemon/` and `playwright.daemon.config.ts`; Playwright runs them without type checking. NG1 allows only the two `package.json` lines.
   - O1: add `"e2e-daemon", "playwright.daemon.config.ts"` to `include` (one line in an existing web file).
   - O2: leave tsconfig alone; the smoke is linted by biome but not type-checked.
   - Resolved: O1; `web/tsconfig.json` is in the Changed files list. Recommendation was: O1. Typed smoke code catches drift against `web/src/api` types.

## Closeout notes

- "Real `pernixd` serving to a browser" is covered only by the `xtask dist` byte check (C10: every embedded `web/dist` file present in the release binary) plus existing daemon tests of `pernixd` `main.rs` glue. The browser smoke runs against `web_host`, not the `pernixd` binary (OQ1 = O1). The closeout states this.
- `DaemonInfo.web` is additive and optional (DD7, foreman-accepted). `crate::PROTOCOL` stays unchanged; the closeout confirms it against the merged diff.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-11-21-engine-api/design.md` (routes, headers, peer rule, `Opts`), `docs/specs/2026-11-22-web-shell/design.md:31` (P10 contract), `docs/specs/2026-11-26-release-bootstrap/` (xtask dist, release.yml), `docs/specs/2026-11-25-entry-diet/` (entry cap).
- Architecture: research `architecture.md` §4 (`:92-95`), §9.9 (`:250-251`), D5, D9.
