---
status: approved
createdAt: 2026-11-26T09:07:27Z
updatedAt: 2026-11-26T11:47:33Z
approvedAt: 2026-11-26T09:09:36Z
completedAt: 2026-11-26T11:47:33Z
---

# Tasks: embed-web

**Spec ID:** 2026-11-26-embed-web
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

Common to every task (repeat of binding rules; each worker reads this block plus its own):

- Read requirements.md and design.md sections named in the task. Follow them exactly. Approved requirements.md and design.md win over any goal text (the old "threads-docs-ui owns `web/`" line is stale: `web/` is clear for the files listed here). A gap -> `orca orchestration ask`, never guess.
- SAFETY: scratch HOME and data dirs only, never real `~/.pernix`, `~/.claude`, `~/.local/bin`, `~/Library/LaunchAgents`; never a real service manager (tripwire `crates/pernix-svc/tests/tripwire.rs` stays green); live-built (`PERNIX_LIVE_SVC=1`) binaries only ever run `--version`; never the live Orca socket, never real `orca`, `claude`, `agy`, `opencode`; never human repos, gh auth, SSH keys, `~/.gitconfig`; listeners loopback, ephemeral ports; never push, tag, create a release, run or rerun a workflow; no sudo, osascript, security, sfltool; never drive the desktop or a browser: Playwright headless only, no visible window, no GUI app, no Docker Desktop start.
- Env scrub: explicit `unset CLAUDE_CONFIG_DIR` and one explicit `unset NAME` line per inherited `ORCA_*` name (list with `env | cut -d= -f1 | grep '^ORCA_'`); never zsh parameter-expansion patterns.
- Rust: `export PATH="$HOME/.cargo/bin:$PATH"`. Target dir, set before any cargo command:
  - Tasks 1-7 (each in its own child worktree): `export CARGO_TARGET_DIR="$(git rev-parse --show-toplevel)/target"`, the task worktree's own target dir, never shared with another live worker. After recording gate results, `rm -rf` it before worker_done.
  - Tasks 8 and 9 (run alone): the spec checkout's target, `export CARGO_TARGET_DIR="$(git worktree list --porcelain | awk '/^worktree /{w=$2} /^branch .*\/spec-embed-web$/{print w; exit}')/target"`. Before every gate run there, `cargo clean -p <member>` for each workspace member the gate builds (the dir is reused).
  - Never create any other target dir. Before every build, check free disk; under 8 GiB -> stop and ask.
  - Daemon tests need fake-orca: run `cargo build -p pernix-orca --features fake --bin fake-orca` first (and again after any `cargo clean -p pernix-orca`). A failure in code you did not touch: rebuild those members, rerun once, then report.
- Every gate command under a hard timeout: `perl -e 'alarm shift; exec @ARGV' <s> <cmd>` (cargo test 1500, clippy 900, node/pnpm tests 600, Playwright 900).
- Cargo serializes builds on one target dir. Time spent "Blocking waiting for file lock" counts inside the alarm, so a gate that times out while blocked on that lock is rerun once, not treated as a failure. No two live workers share a target dir (foreman ruling).
- JS: pnpm only (never npm, npx, package-lock.json); `check-pm` test stays green. No new dependency, crate, action or tool beyond design.md.
- Generated `web/src/api/*.ts`: at most 8 new generated files per commit (this spec adds 1). If the comment hook blocks them, the human-approved `[comment-verbosity-ok]` token applies; if the permission check refuses it, stop and escalate.
- Entry chunk: no import added to the web entry's static graph, no new preload path (this spec changes no `web/src` source).
- No real user name, home path, private repo name or token-shaped literal in committed files. Commits carry no co-author line. Disk: stop and ask if free space < 8 GiB; delete scratch dirs before worker_done.

- [x] 1 Additive wire field `DaemonInfo.web` + CLI line + generated types
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-api/src/routes.rs, crates/pernix-engine/tests/core.rs, crates/pernix-cli/src/out.rs, web/src/api/DaemonInfo.ts, web/src/api/WebState.ts, web/src/api/index.ts
  - Isolation: worktree
  - Purpose: R6.9 wire side (design C7, C8, DD7).
  - Implement: `pub enum WebState { Embedded, Placeholder }` (kebab-case, `ts` export like `UiState`); `DaemonInfo.web: Option<WebState>` with `#[serde(default, skip_serializing_if = "Option::is_none")]` and `#[cfg_attr(feature = "ts", ts(optional))]` (pattern of `watch_journal`). Every `DaemonInfo { .. }` literal gets `web: None` (`routes.rs:1086`, `pernix-engine/tests/core.rs:947`, `:1244`); task 3 sets `Some` in `routes.rs`. `out.rs` `system()`: first line gains `  web <embedded|placeholder>` after the `ui` part, omitted for `None`. Regenerate with `cargo xtask gen-ts` (expect exactly `DaemonInfo.ts`, `index.ts` changed and `WebState.ts` new; anything else -> stop and ask).
  - Do NOT change `crate::PROTOCOL`, `/healthz` or `Health`.
  - Tests: `wire_roundtrip.rs` `daemon_info_web_round_trip` (with `Some(Embedded)`, `Some(Placeholder)`, absent); `out.rs` `system_prints_web_state` (embedded shown, `None` omitted). Existing `crates/pernix-model/tests/ts.rs` `generated_types_additive` must pass unchanged.
  - Gate: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`; `cargo test -p pernix-model --all-features --locked`; `cargo test -p pernix-cli --locked`; `cargo test -p pernix-engine --all-features --locked`; in `web/`: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`, `pnpm test`.
  - Proves: R6.9 (wire, CLI).

- [x] 2 Build-time embed generator, `Site` types, placeholder page
  - Files: crates/pernix-api/build.rs, crates/pernix-api/build/embed.rs, crates/pernix-api/src/web.rs, crates/pernix-api/src/placeholder.html, crates/pernix-api/src/lib.rs, crates/pernix-api/Cargo.toml, crates/pernix-api/tests/embed_gen.rs
  - Isolation: worktree
  - Purpose: R5.2, R6.1-R6.6, R6.8, R3.3, R3.5, R2.7 (generator side) (design C1, C2, C6, the type part of C3, D2, DD3, DD4, DD6).
  - Implement: `build/embed.rs` exactly as design C2: `Plan`, `plan(dist, pernix_web)` (unknown non-empty `PERNIX_WEB` -> `Err`; `""` = unset), `scan`, `render`, `render_placeholder`, `ctype`, `inline_violation`, `Error` with `Display`. `build.rs` per C1: rerun lines, call `plan`, print `cargo::warning`, write `$OUT_DIR/web.rs`, `panic!` on `Err`; spawns nothing. `[build-dependencies] sha2 = { workspace = true }` (no `Cargo.lock` change expected; if it changes, stop and ask). `src/web.rs` in this task: `Cache`, `Kind`, `File`, `Site`, `include!` of `EMBEDDED`, `Site::state()`, `Site::file()` (binary search). No `serve` yet (task 3). `lib.rs`: `pub mod web;` only. `placeholder.html` text per C6 with the `<!-- pernix-web-placeholder -->` first line, no script, style or inline attribute.
  - Tests `crates/pernix-api/tests/embed_gen.rs` (`#[path = "../build/embed.rs"] mod embed;`, scratch dirs): `plan` table per design Testing "Unit" (absent+unset, absent+empty, absent+require, present+each, `requrie` absent and present, unknown extension); scan url mapping and sort; `.vite`, dotfiles and orphan siblings skipped; siblings attach; ctype table; `Unhashed`; `inline_violation` table incl. a clean Vite-shaped index; ETag format, per-coding suffixes, change on byte change; render names `placeholder.html` only in placeholder mode; source test: no `std::process` in `build.rs` or `build/embed.rs`, no `[features]` entry naming `PERNIX_WEB`. `web.rs` unit: `Site::file` lookup hit/miss.
  - Local checks recorded in the PR task notes (worker_done body): this worktree has no `web/dist` -> build prints the warning, `EMBEDDED` is the placeholder; `PERNIX_WEB=require cargo build -p pernix-api` fails with the `web/dist/index.html` text; a second `cargo build -v -p pernix-api` with nothing changed shows `Fresh pernix-api` (R6.8).
  - Gate: `cargo fmt --all --check`; `cargo clippy -p pernix-api --all-targets --locked -- -D warnings`; `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`; `cargo test -p pernix-api --locked`; `cargo test -p pernix-svc --test tripwire --locked`.
  - Proves: R5.2, R6.1, R6.2, R6.4, R6.5, R6.6, R6.8, R3.3, R3.5.

- [x] 3 Serve from the UI listener: `web::serve`, `fallback`, `Opts.web` seam, daemon tests
  - Deps: 1, 2
  - Files: crates/pernix-api/src/web.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/lib.rs, crates/pernix-daemon/src/main.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/support/web.rs, crates/pernix-daemon/tests/web.rs, crates/pernix-daemon/tests/alloc.rs, crates/pernix-daemon/tests/stop.rs
  - Isolation: worktree
  - Purpose: R1, R2, R3, R4.2, R4.3, R4.6, R5.1, R6.3, R6.7, R6.9 (daemon side), R9.3, R9.4 (design C3 `serve` part, C4, C5, C9, DD1, DD2, DD5).
  - Implement: `web.rs` `is_api`, `is_asset`, `serve`, `coding`, `not_modified` exactly per C3 steps 1-6 (`Bytes::from_static` bodies; explicit empty body for HEAD; 304 with `ETag`, `Cache-Control`, `Vary`). `routes.rs`: `App.web: &'static Site`; `fallback` per C4 (Gate first; UI + GET/HEAD + non-API -> `web::serve`; else `ApiError::NotFound("route")`); system handler `web: Some(c.app.web.state())`. `lib.rs`: `Opts.web: &'static web::Site` moved into `App`. `main.rs`: `web: &pernix_api::web::EMBEDDED`. Support: `Daemon.web` public field, default `&support::web::FIXTURE` (never `&EMBEDDED`), passed in `opts()`; `pub mod web;`. `support/web.rs`: `FIXTURE` site (`/index.html`, `/assets/index-AbCd1234.js` 64 KiB with distinct br and gz marker bytes, `/assets/index-AbCd1234.css` identity only, `/theme-boot.js`, `/agents/claude.png`) and a `placeholder()` site built from `include_bytes!` of `crates/pernix-api/src/placeholder.html`. `stop.rs` `DAEMON_KEYS` gains `"web"` (the real binary now sends it; foreman accepted the additive field).
  - Tests: `crates/pernix-daemon/tests/web.rs`, every case listed in design "Integration Testing" (UI shell paths, CLI listener 404 route, bad Host 421, no cookie 200, non-GET/HEAD 404 route, API and `/healthz` paths unchanged incl. `/api/events` headers, missing-asset 404 table incl. traversal and `%2e%2e`, cache headers, ETag per coding, 304, HEAD, negotiation table, CSP and other headers on shell/asset/404/304, placeholder site 503 + `no-store` + marker + commands + asset 404, `/api/system` `daemon.web` for fixture and placeholder); exactly one test sets `d.web = &pernix_api::web::EMBEDDED` and asserts `embedded` iff `web/dist/index.html` existed at compile time. `web.rs` unit tables for `is_api`, `is_asset`, `coding`, `not_modified`. `alloc.rs` row `serve_embedded_asset`: per-thread byte counter beside the count; serving the 64 KiB fixture asset allocates < 4096 B.
  - Gate: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`; `cargo build -p pernix-orca --features fake --bin fake-orca`; `cargo test --workspace --locked`; `cargo test --workspace --all-features --locked`. Run once without `web/dist` and confirm every daemon test result is identical with a built `web/dist` except the single EMBEDDED test's branch (R6.7).
  - Proves: R1.1-R1.5, R2.1-R2.7, R3.1-R3.6, R4.2, R4.3, R4.6, R5.1, R6.3, R6.7, R6.9, R9.3, R9.4.

- [x] 4 `xtask dist`: require the web app, prove every embedded file is in `pernixd`
  - Deps: 2
  - Files: xtask/src/release.rs
  - Isolation: worktree
  - Purpose: R7.2, R7.3, R7.7 and the foreman's release-link proof (design C10).
  - Implement: `dist` -> `dist_in(target, version, out, web_dist)`; `run` passes `CARGO_MANIFEST_DIR/../web/dist`. Order: version, target, then `web_dist/index.html` presence (`Err("web/dist/index.html missing: run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build")`) before cargo. Cargo child `.env("PERNIX_WEB", "require")` beside `PERNIX_LIVE_SVC`. `copy_built(built, out, target, version, web_dist)`: for `pernixd`, after the version line, `web_check`: `PLACEHOLDER_MARKER` (`"pernix-web-placeholder"`) present -> `Err("<path>: web app not embedded (placeholder build)")`; then every file the embed takes (skip `.vite/`, dotfiles, orphan `.br`/`.gz`), sorted, must occur as a contiguous byte run, else `Err("<path>: bytes of web/dist/<rel> absent")`. All checks before any copy. Keep the `shortcut:` comment from C10 on the naive search.
  - Tests (names exact, in `release.rs`): `dist_placeholder_build_copies_nothing`, `dist_index_absent_copies_nothing`, `dist_asset_absent_copies_nothing`, `dist_all_web_bytes_present_copies`, `dist_without_web_dist_refused_before_cargo`, `placeholder_holds_marker` (`include_str!("../../crates/pernix-api/src/placeholder.html")` contains `PLACEHOLDER_MARKER`; the file comes from task 2). Existing `dist_bad_version_line_copies_nothing` passes a scratch `web_dist`; `no_live_cargo_test` stays green unchanged. Never run `dist` itself here (task 8 does).
  - Gate: `cargo fmt --all --check`; `cargo clippy -p xtask --all-targets --locked -- -D warnings`; `cargo test -p xtask --locked`; `cargo test -p pernix-svc --test tripwire --locked`.
  - Proves: R7.2, R7.3, R7.7, release-link half of R8 (design map row R8).

- [x] 5 Precompress `web/dist` after the checks
  - Files: web/scripts/compress.mjs, web/scripts/compress.test.mjs, web/package.json
  - Isolation: worktree
  - Purpose: R4.1, R4.4 (round trip), R4.5, R4.7 (design C11, D3, ruling Q1 O1).
  - Implement: `compress.mjs` per C11 (`export function compress(dir)`, skip `.vite`, delete old siblings first, `.js .css .html .svg .json` over 1024 B, br quality 11 with size hint, gzip level 9, write only if smaller, main runs on `../dist` and prints rows). `web/package.json`: only the `build` script line becomes `vite build && node scripts/check-dist.mjs && node scripts/check-size.mjs && node scripts/compress.mjs`. No other web file changes; `check-size.mjs` and `check-dist.mjs` untouched.
  - Tests `compress.test.mjs` (vitest, picked up by `scripts/**/*.test.mjs`): round trip br and gz equal identity; ≤ 1 KiB skipped; not-smaller skipped; idempotent; `.vite` untouched; R4.7: `check(dir)` and `measure(dir)` from `check-size.mjs` deep-equal before and after `compress`; `check-dist.mjs` copied into `<tmp>/scripts/` run on `<tmp>/dist` gives same exit code and stderr before and after.
  - Gate (in `web/`): `pnpm install --frozen-lockfile`; `pnpm run typecheck`; `pnpm run lint`; `pnpm test`; `pnpm run build` (then confirm `.br`/`.gz` siblings exist under `dist/assets/` and check-size output equals a run without `compress.mjs`); `pnpm run e2e:install`; `pnpm run e2e` (existing fake-server suite unchanged and green).
  - Proves: R4.1, R4.4 (unit), R4.5, R4.7.

- [x] 6 Release workflow: `web` job, `web-dist` into every build, extended workflow test
  - Files: .github/workflows/release.yml, tests/unit/release-workflow.test.mjs
  - Isolation: worktree
  - Purpose: R7.1, R7.4, R7.5, R7.6 (design C14, C15, ruling Q3 O1).
  - Implement: `web` job per C14 (`needs: tag`, `ubuntu-24.04`, `timeout-minutes: 20`, no `permissions` block, no secret, no cargo; checkout with `persist-credentials: false`; `pnpm/action-setup` with `package_json_file: web/package.json`; `actions/setup-node` with `node-version-file: web/.nvmrc`, no cache; `pnpm --dir web install --frozen-lockfile`; `pnpm --dir web run build`; upload `web-dist` from `web/dist/`, `if-no-files-found: error`). `build`: `needs: [tag, web]`, `download-artifact` `name: web-dist`, `path: web/dist` before `cargo xtask dist`. `assemble`, `publish` unchanged. Pins: resolve read-only with `git ls-remote --tags https://github.com/pnpm/action-setup` and `https://github.com/actions/setup-node` (use the peeled `^{}` commit for annotated tags): `pnpm/action-setup` `v6.1.1`; `actions/setup-node` the `v4.x.y` tag whose commit equals `v4`'s. Record both full tags in the `# vX.Y.Z` comments and in worker_done.
  - Test changes per C15 only (extend, never loosen): `ALLOWED` += the two actions; job list `['tag', 'web', 'build', 'assemble', 'publish']`; explicit commented exception: only `web` runs pnpm, exactly the two commands, and no other run line in any job contains `node`, `npm`, `npx` or `pnpm`; new `web job holds no secret and no cargo`; needs `build` = `[tag, web]`, `web` = `tag`; `build downloads web-dist before xtask dist`. Every existing assertion keeps its strength.
  - Gate: `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs`; `node scripts/build.mjs --check`; `cargo test -p pernix-svc --test tripwire --locked`.
  - Proves: R7.1, R7.4, R7.5, R7.6.

- [x] 7 Daemon smoke: `web_host` example, `e2e-daemon` suite, `embed` CI job
  - Deps: 3, 5
  - Files: crates/pernix-daemon/examples/web_host.rs, web/playwright.daemon.config.ts, web/e2e-daemon/setup.ts, web/e2e-daemon/test.ts, web/e2e-daemon/smoke.spec.ts, web/e2e-daemon/bytes.spec.ts, web/package.json, web/tsconfig.json, .github/workflows/build.yml
  - Isolation: worktree
  - Purpose: R1.6, R5.3, R8.1-R8.4, R4.4 over HTTP, R2.3/R2.5/R2.7 in a browser (design C12, C13, OQ1 = O1, OQ2 = O1, requirements R8.1 amendment).
  - Implement: `web_host.rs` per C12 (support via `#[path]`, `d.web = &pernix_api::web::EMBEDDED`, `procs = Some(outside_peer())`, one repo, one seeded One-Off item, one JSON line `{"ui","data","item"}` on stdout, stop on stdin EOF, hard exit after 15 min; no peer override in product code). `playwright.daemon.config.ts`, `setup.ts`, `test.ts`, `smoke.spec.ts`, `bytes.spec.ts` per C12 (headless Chromium only, desktop and mobile projects, `bytes.spec.ts` desktop only, `collectErrors` imported from `../e2e/test` unchanged, `openUrl()` runs the real `pernix --data-dir <data> open --no-browser`). `web/package.json`: only the new `"e2e:daemon": "node scripts/e2e.mjs --config=playwright.daemon.config.ts"` line. `web/tsconfig.json`: `include` gains `"e2e-daemon", "playwright.daemon.config.ts"`. `build.yml`: new `embed` job per C13 (3-OS matrix, `permissions: contents: read`, `timeout-minutes: 45`, steps in C13 order); `cargo` and `web` jobs unchanged.
  - Local run (this Mac, macOS evidence for the smoke): `pnpm --dir web install --frozen-lockfile`; `pnpm --dir web run build`; `PERNIX_WEB=require cargo build --locked -p pernix-daemon --example web_host`; `cargo build --locked -p pernix-cli --bin pernix`; `cargo build --locked -p pernix-orca --features fake --bin fake-orca`; `pnpm --dir web run e2e:install`; `PERNIX_WEB_HOST=<target>/debug/examples/web_host PERNIX_CLI=<target>/debug/pernix pnpm --dir web run e2e:daemon`. Record pass counts per project in worker_done.
  - Gate: the local run above green; in `web/`: `pnpm run typecheck`, `pnpm run lint`, `pnpm test`, `pnpm run e2e` (fake suite unchanged); `cargo clippy -p pernix-daemon --all-targets --locked -- -D warnings`; `cargo test -p pernix-svc --test tripwire --locked`; `node --test --test-concurrency=1 tests/unit/*.test.mjs`.
  - Proves: R1.6, R2.3, R2.5, R2.7 (browser), R3 (HTTP), R4.4, R5.3, R8.1-R8.4.

- [x] 8 Local CI evidence and footprint into `ci-evidence.md`
  - Deps: 1, 2, 3, 4, 5, 6, 7
  - Files: docs/specs/2026-11-26-embed-web/ci-evidence.md
  - Purpose: R9.1, R9.2, R10.2, R10.3 and the CI ruling (GitHub refuses macOS jobs for billing).
  - Setup: AC power, wrap every step in `caffeinate -s`; clean clone of the spec head into a scratch dir (`git clone --no-hardlinks <worktree> <scratch>`, checkout the head sha; never the human repos); `CARGO_TARGET_DIR` = the spec checkout's target per the common block (task 8 runs alone; the scratch clone builds into that same dir; never another target dir; the Linux container uses its own filesystem), `cargo clean -p` per common block; scratch HOME; env scrub; hard timeout per step.
  - Run and record per step (command, exit code, duration, last 20 lines, tool versions `rustc -V`, `cargo -V`, `node -v`, `pnpm -v`, `cargo deny -V`, commit sha), summed test totals (passed/failed/ignored):
    - Every step of `build.yml` `cargo (macos-15)`, `web (macos-15)` and `embed (macos-15)`, same commands and flags, in order (`cargo` job without `web/dist`, as CI runs it).
    - Linux: only if `docker info` already succeeds (never start Docker Desktop): `ubuntu:24.04` container per `docs/specs/2026-11-23-service/ci-evidence.md` method (no mounts, clean tar via `docker cp`, non-root user, node 22.18.0, rustup 1.100.0), every step of `cargo (ubuntu-24.04)` and `check`. Else record "Linux not run: docker info failed".
    - Windows: `cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc --locked -- -D warnings` (std via `rustup target add` only), recorded as not proven at run time.
    - R6.8 rerun check: with `web/dist` built, `cargo build -v -p pernix-api` twice (second `Fresh`), touch one dist file (`Dirty`), rebuild without dist (`Fresh` after first build).
    - Release link: `cargo xtask dist --target aarch64-apple-darwin --version <workspace version> --out <scratch>` with the built `web/dist`; expect success (task 4 checks pass on a real binary); the live-built binaries only run `--version`.
    - Footprint per design "Footprint": baseline from `git archive main` into a scratch dir vs branch (`PERNIX_WEB=require`), release `pernixd` size and delta; idle RSS at 60 s, RSS 60 s after one full app load (`curl --compressed` of shell and every `web/dist` file), idle CPU over 300 s; scratch HOME, `--ui-addr 127.0.0.1:<free>`, empty `--orca-user-data`, fake-orca as `--orca-cli`, `timeout 420`. Release `pernixd` above 10 MB: stop and ask C before continuing (ruling Q4). Report against D9 (RSS < 40 MB, CPU < 0.15 %).
    - Cleanup: scratch clone, baseline tree, scratch HOME/data dirs, containers and volumes; real HOME check entries unchanged.
  - Any failure: record it, fix nothing outside this file, report `--outcome failed` naming the step unless C says otherwise.
  - Proves: R9.1, R9.2, R10.2, R10.3, R6.8 (evidence), R7.2 on a real binary.

- [x] 9 Requirement-to-test table, closeout notes, merge report
  - Deps: 8
  - Files: docs/specs/2026-11-26-embed-web/ci-evidence.md
  - Purpose: R10.1 and design "Closeout notes".
  - Add to `ci-evidence.md`: requirement-to-test table, every criterion R1.1-R10.3 -> test name(s) and file, or evidence step, with pass/fail from tasks 3-8 (seed: design "Requirement-to-test map"; a criterion without a test says why, e.g. R9.1-R9.2 report only per Q4). Closeout notes: "real `pernixd` serving to a browser" covered only by the `xtask dist` byte check (task 8 release-link step) plus existing daemon tests of `pernixd` `main.rs` glue, not by the browser smoke; `crate::PROTOCOL` unchanged for the additive `DaemonInfo.web` (confirm with `git diff main -- crates/pernix-api/src/lib.rs` showing no `PROTOCOL` change); R8.1 record-only amendment named. Unproven list: `embed` job on real Linux and Windows runners, release workflow run, Windows/Linux binaries serving, anything task 8 recorded as not run. `## Merge report` section: ready-to-paste PR body text with the table, footprint numbers, binary size vs 6-10 MB, unproven list.
  - Proves: R10.1.

After task 9 (coordinator, not a task): an independent assisted-review of the branch, a verifier on any fix commits, then the PR and the verdict ask with the requirement-to-test table (foreman ruling).

## Requirement-to-task map

| Requirement | Task | Tests / evidence |
|---|---|---|
| R1.1-R1.5 | 3 | `pernix-daemon/tests/web.rs` |
| R1.6 | 7 | `web/e2e-daemon/smoke.spec.ts` open |
| R2.1-R2.6 | 3, 7 | `tests/web.rs`, `web.rs` unit, smoke deep links and missing asset |
| R2.7 | 2, 3, 7 | `embed_gen.rs` scan, `tests/web.rs`, smoke theme |
| R3.1-R3.6 | 2, 3, 7 | `embed_gen.rs` ETag, `tests/web.rs`, `bytes.spec.ts` |
| R4.1, R4.5, R4.7 | 5 | `compress.test.mjs` |
| R4.2, R4.3, R4.6 | 3 | `tests/web.rs`, `web.rs` unit `coding` |
| R4.4 | 5, 7 | `compress.test.mjs` round trip, `bytes.spec.ts` |
| R5.1 | 3, 7 | `tests/web.rs`, smoke headers |
| R5.2 | 2 | `embed_gen.rs` `inline_violation` |
| R5.3 | 7 | smoke fixture `collectErrors` |
| R6.1, R6.2, R6.4-R6.6, R6.8 | 2, 8 | `embed_gen.rs` `plan` table and source test; R6.8 evidence |
| R6.3, R6.7 | 3 | `tests/web.rs` placeholder site; fixture default |
| R6.9 | 1, 3 | `daemon_info_web_round_trip`, `system_prints_web_state`, `tests/web.rs` system |
| R7.1, R7.4-R7.6 | 6 | `release-workflow.test.mjs`, tripwire |
| R7.2, R7.3, R7.7 | 4, 8 | `release.rs` dist tests; real `xtask dist` run |
| R8.1-R8.4 | 7, 8 | `e2e-daemon/*`, `embed` job, local macOS run; release link via task 4 + 8 |
| R9.1, R9.2 | 8 | footprint in `ci-evidence.md` (report only, Q4) |
| R9.3, R9.4 | 3 | `alloc.rs` `serve_embedded_asset`; static table |
| R10.1-R10.3 | 8, 9 | `ci-evidence.md` |
