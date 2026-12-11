---
status: approved
createdAt: 2026-12-11T06:50:10Z
updatedAt: 2026-12-11T09:14:49Z
approvedAt: 2026-12-11T06:52:11Z
completedAt: 2026-12-11T09:14:49Z
---

# Tasks: Additional listen addresses for pernixd

**Spec ID:** 2026-12-10-listen-addresses
**Requirements:** [requirements.md](./requirements.md) (approved, RL1-RL14)
**Design:** [design.md](./design.md) (approved, DR1-DR3)

## DAG shape

Coords follow design "Task boundaries". T2 (QR) is folded into 3. Number 2 is unused so 3-6 match the design.

```
1 ──> 3 ──> 4
 └──> 5 ──> 6
```

3 and 5 may run in parallel: 3 writes Rust and `crates/` only, 5 writes `web/` only. No web gate beyond DAG approval (foreman: web-nav is merged).

## Delivery

- One coord = one PR, self-contained and green, on its own branch and worktree. Every coord sets `Isolation: worktree`.
- A coord's branch starts from the spec branch with its predecessors merged in. The coordinator does the merging.
- A coord may build on a predecessor branch still in review, but its PR is not opened until the predecessor's PR has merged. No stacked PRs, no rebase, no force push. Update a branch by merging `origin/main` and pushing normally.
- The coordinator, not the worker, pushes and opens PRs.
- Each PR body states what the PR delivers alone, as given in the coord's "PR body" line.

## Rules for every coord

- Fakes only. Never call the real `orca`, `claude`, `agy` or `opencode`. Never talk to the running pernixd or its socket. Never touch the Pernix home data dir (`~/.pernix`), `~/.local/bin` or `~/Library/LaunchAgents`. Tests use scratch HOME and scratch data dirs.
- Tests bind loopback ephemeral ports only. No test binds a non-loopback address (`FakeNet`, design C4).
- One scratch dir per worker from `mktemp -d`. `CARGO_TARGET_DIR`, pnpm store and pnpm cache live in it. Delete it at the end with `rm -rf` on its literal printed path, in its own command.
- pnpm: run via corepack's `bin/pnpm.mjs` with node 22 (the pnpm 12.18.0 shim is broken). Set `pnpm_config_verify_deps_before_run=false`. Check `pnpm store path` prints the scratch dir before installing. Never npm/npx. No new dependency beyond `qrcodegen` (coord 3).
- Headless Playwright only, against the fake daemon `web/e2e/fake`.
- Commit on your own branch. No push, no PR. No co-author lines.
- Timing-dependent tests only for a high-value signal. Retry and vanish paths run through `Running::listen_kick()`, never a 10 s sleep.
- Every gate command under a hard timeout. Follow the STANDARDS block of your dispatch (shared target dir cleaning, fake binaries rebuild, battery, env scrubbing).

### Rust gates (every coord that changes Rust)

`export PATH="$HOME/.cargo/bin:$PATH"`, then:

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
- `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
- `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
- `cargo test --workspace --all-features --no-fail-fast`
- `cargo test -p pernix-model -p pernix-orca --locked`

### Web gates (every coord that changes `web/`)

In `web/`: `pnpm run typecheck`, `pnpm run lint`, `pnpm test`, `pnpm run build` (size check), headless `pnpm run e2e` (full suite, fake daemon).

- [ ] 1 Model + engine: wire types, validation, settings key, Core methods, generated types
  - Files: crates/pernix-model/src/wire.rs, crates/pernix-model/src/error.rs, crates/pernix-model/tests/ts.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-engine/src/listen.rs, crates/pernix-engine/src/lib.rs, crates/pernix-engine/src/settings.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/settings.rs, crates/pernix-engine/tests/core.rs, crates/pernix-api/src/errors.rs, web/src/api/ListenState.ts, web/src/api/ListenEntry.ts, web/src/api/ListenCandidate.ts, web/src/api/ListenView.ts, web/src/api/AddListenAddr.ts, web/src/api/PairRequest.ts, web/src/api/PairLink.ts, web/src/api/ListenRefusal.ts, web/src/api/RuleError.ts, web/src/api/Action.ts, web/src/api/DaemonInfo.ts, web/src/api/index.ts, web/src/text/rules.ts, web/src/text/rules.test.ts, web/scripts/check-size.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: data model and the one validation function. Design "Data Models", C1, C2, C3, DD7, DD8, DD11. Requirements R1.3-R1.6, R1.8, R1.10, R1.11, R2.5, R2.6.
  - Model (`pernix-model`): `ListenAddr` (no ts), and with ts: `ListenState`, `ListenEntry`, `ListenCandidate`, `ListenView`, `AddListenAddr`, `PairRequest`, `PairLink`, `ListenRefusal` (kebab-case codes). Append `RuleError::Listen { code: ListenRefusal }` (wire `{"listen":{"code":"..."}}`), `Action::SetListenAddrs`, `DaemonInfo.listen: Vec<ListenEntry>` (`#[serde(default)]`, ts optional). `Display` of each refusal is the exact message in design table "Messages". `PROTOCOL` stays 8 (additive).
  - `crates/pernix-api/src/errors.rs` `rule_status`: map each code to the HTTP status in the design table. Only the exhaustive-match arm, no routes.
  - Engine `listen.rs`: `MAX = 16`, `is_tailscale`, `refused`, `check_add`, `check_remove` exactly as design C1, including check order and stored `allow_unencrypted = allow && !is_tailscale`.
  - `settings.rs`: key `listenAddrs` per design C2 (absent → `None`, non-array → `None` + one log line, each entry parsed alone, bad entries dropped with one log line, written only when `Some`, unknown keys survive).
  - `core.rs`: `listen_addrs`, `add_listen_addr`, `remove_listen_addr` per C3, copying the `set_auto_merge_default` pattern (human check `HumanOnly{SetListenAddrs}`, `save_settings`, one log line). Failed save changes nothing.
  - Generated types: regenerate with the repo's ts generation. 8 new files in `web/src/api/` (standards cap is 8 per commit: commit them together, alone if needed). If a further new generated file appears, stop and ask the coordinator.
  - `web/src/text/rules.ts`: `ruleText` case `listen` returns the fallback message; `actionText` case `set-listen-addrs` → "change network access". `rules.ts` may be entry-loaded and the regenerated `web/src/api` can move entry or route chunk sizes: run `pnpm run build`. Size: caps in `web/scripts/check-size.mjs` raise only to measured size, logged in that file's header, with old and new bytes listed in the PR body. Ask the coordinator with numbers before any entry raise. Never trim a feature for size.
  - If the compiler flags another exhaustive match on `RuleError` or `Action` outside Files, ask the coordinator before writing it.
  - Tests: `engine::listen` table per design "Unit Testing" (every code, order, IPv6 canonical duplicate `fd7a:115c:a1e0::1` vs `fd7a:115c:a1e0:0:0:0:0:1`, Tailscale edges `100.63.255.255`, `100.64.0.0`, `100.127.255.255`, `100.128.0.0`, `fd7a:115c:a1e0::`, `fd7a:115c:a1e1::`, v4-mapped refused, zone id and hostname `invalid-address`, 17th `too-many`). `settings.rs`: round trip with unknown keys, bad entry dropped and others kept, non-array key kept on another key's save. Core: agent actor → `human-only`, save failure leaves the list unchanged. Wire round trip for `RuleError::Listen`. `rules.test.ts` for both new cases.
  - PR body: model, validation, settings key, Core methods and generated types only. No route, CLI or UI yet, nothing user-visible.
  - Acceptance: Rust gates and web gates green. The branch builds and passes its gates on its own, without later coords.

- [ ] 3 API: listener set, Host/Origin per listener, sessions, pairing, QR, routes
  - Deps: 1
  - Files: Cargo.toml, Cargo.lock, crates/pernix-api/Cargo.toml, crates/pernix-api/src/lib.rs, crates/pernix-api/src/listen.rs, crates/pernix-api/src/auth.rs, crates/pernix-api/src/routes.rs, crates/pernix-api/src/netif.rs, crates/pernix-api/src/added.rs, crates/pernix-api/src/qr.rs, crates/pernix-daemon/tests/listen.rs, crates/pernix-daemon/tests/logs.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-cli/tests/parity.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: pernixd serves the configured addresses safely. Design C4-C10, DD2-DD6, DD9, DD10, DD12, DR1-DR3, Error Handling 1-10. Requirements R1.1, R1.2, R1.7, R1.9, R1.12, R1.13, R2.1-R2.4, R2.7, R3, R4, R7.1.
  - Dependencies: confirm the current `qrcodegen` version on crates.io, add `qrcodegen = { version = "=x.y.z", default-features = false } # pairing QR matrix (listen-addresses DR1)` to root `[workspace.dependencies]` and `qrcodegen = { workspace = true }` to `pernix-api`. If the latest version is not 1.8.x, has dependencies, or is not MIT, ask the coordinator before adding it. `pernix-api/Cargo.toml` adds `windows-sys = { workspace = true, features = ["Win32_NetworkManagement_IpHelper", "Win32_Networking_WinSock"] }` (DR2), Windows target only as other crates do. Run `cargo deny --locked check advisories licenses bans` if `cargo-deny` is installed; report if not.
  - `qr.rs` (C10): `encode(text) -> Option<Vec<Box<str>>>`, `QrCodeEcc::Low`, rows `'1'` = dark, no quiet zone.
  - `netif.rs` (C4): `Iface`, `Net` trait, `OsNet` (unix `libc::getifaddrs`, Windows `GetAdaptersAddresses`, `#[allow(unsafe_code, reason = ...)]` as `peer/macos.rs`), `FakeNet` (`#[doc(hidden)] pub`, binds `127.0.0.1:0`, records `ip -> local_addr`). `Opts::net: Option<Arc<dyn Net>>` and `Opts::listen_every` (`#[doc(hidden)]`, default 10 s).
  - `added.rs` (C5): `Listen` with `sync`, `pass`, `view`, `candidates`, `start`, `kick`, `stop_all`. One `pass` function binds and unbinds, under a `tokio::sync::Mutex`. Poll task exists only while the list is non-empty (DD5). States from enumeration (DD4) and `ui_state()` for bind errors. Port 0 → `bind-failed` (DD12). No path panics or returns an error to the caller. `Running::listen_kick()` and `Running::listen_view()` (`#[doc(hidden)]`).
  - `listen.rs`: `ConnInfo.added: Option<IpAddr>`; `serve_tcp` takes `ConnInfo` and an optional shutdown receiver; `spawn_conn` adds `rx.wait_for(|s| *s)` to its `select!`. Loopback and CLI pass `None` and behave byte-for-byte as before.
  - `auth.rs` (C6, C7): `host_is`, `origin_is`; `SessionKind`, row `<hash> <day> r` for Remote, old rows read as Loopback; `Sessions::create(.., kind)`, `check -> Option<SessionKind>`; `OpenTokens::issue/redeem(.., at: Option<IpAddr>)`, mismatch refused. Update every call site (`routes.rs` session exchange, auth check, SSE alive check, `lib.rs` `Running::issue_open_token` with `at: None`). Cookie unchanged, no `Secure`.
  - `routes.rs` (C8, C9): `gate_check` branch on `c.info.added`; `Desk` extractor; four routes appended to `ROUTES` (GET/POST/DELETE `/api/settings/listen`, POST `/api/settings/listen/pair`, `On::Both`); update the `ROUTES.len()` assert; `ListenView.desk`; `session_revoke` refuses `loopback-only` first on an added listener (DD9); `/api/system` `DaemonInfo.listen = app.listen.view()`. Pair URL brackets IPv6.
  - `lib.rs` `serve`: start the set after the loopback bind and `App` build, before `ready` (R2.1). Shutdown stops it.
  - `crates/pernix-cli/tests/parity.rs`: the four routes have no CLI form until coord 4. Add a `PENDING_CLI` list holding exactly these four routes, excluded from `every_cli_route_has_a_form`, with the comment `listen-addresses coord 4 removes this`. Change nothing else there.
  - Tests (`crates/pernix-daemon/tests/listen.rs`, in-process daemon with `Opts::net = FakeNet`, scratch data dir): every case in design "Integration Testing" for `pernix-api` / `pernix-daemon`, plus unit tests for `host_is`/`origin_is` tables (R3.6), `host_ok`/`origin_ok` unchanged, `SessionKind` row round trip and old-row compatibility, token `at` mismatch, `qr.rs` longest URL (126 B, square, `17 + 4v` rows), `OsNet::addrs` returns a loopback entry (reads only). Extend the redaction test in `crates/pernix-daemon/tests/logs.rs` with a pairing token (R4.9). Idle-alloc and route tests stay green.
  - PR body: pernixd serves the configured addresses with the four listen routes, sessions, pairing and QR. No CLI or UI yet. `crates/pernix-cli/tests/parity.rs` holds a `PENDING_CLI` list of the four routes that coord 4 removes.
  - Acceptance: Rust gates green. The branch builds and passes its gates on its own, without later coords. `git diff` shows no change to `host_ok`/`origin_ok` bodies.

- [ ] 4 CLI: `pernix settings listen` and `pernix open --addr`
  - Deps: 3
  - Files: crates/pernix-cli/src/cli.rs, crates/pernix-cli/src/forms.rs, crates/pernix-cli/src/build.rs, crates/pernix-cli/src/out.rs, crates/pernix-cli/tests/settings.rs, crates/pernix-cli/tests/parity.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: CLI parity with the Settings card. Design C11. Requirements R5, RL2, RL12.
  - Commands: `pernix settings listen [--json]` (GET), `pernix settings listen add <addr> [--allow-unencrypted]` (POST), `pernix settings listen remove <addr>` (DELETE `?addr=`), `pernix open --addr <addr>` (POST `/api/settings/listen/pair`). `cli::Settings::Listen(ListenArgs { op: Option<ListenOp> })` on the `LimitArgs` pattern. `OpenArgs.addr`: with it, print the URL only, no browser launch.
  - No client-side address validation. Refusals print through the existing error path, exit 10.
  - `Shape::Listen` text output exactly as the design C11 sample (loopback row, entries with iface and state, "unencrypted allowed", candidates).
  - `parity.rs`: delete the `PENDING_CLI` list coord 3 added. Four FORMS rows make the parity tests pass without it.
  - Tests (`crates/pernix-cli/tests/settings.rs`, in-process daemon with `FakeNet`, scratch HOME): `settings listen` text and `--json`; `add`/`remove` refusal message and exit 10; `add` LAN address with `--allow-unencrypted` succeeds; `open --addr` prints the URL and spawns no browser.
  - PR body: `pernix settings listen` and `pernix open --addr`. Removes the `PENDING_CLI` list coord 3 added.
  - Acceptance: Rust gates green. The branch builds and passes its gates on its own, without later coords.

- [ ] 5 Web: Network access card, System list, fake daemon routes, e2e and axe
  - Deps: 1
  - Files: web/src/client/listen.ts, web/src/system/net.ts, web/src/system/net.test.ts, web/src/system/Network.tsx, web/src/system/Network.test.tsx, web/src/system/Qr.tsx, web/src/system/SettingsPage.tsx, web/src/system/SystemPage.tsx, web/src/system/system.css, web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/listen.spec.ts, web/e2e/system.spec.ts, web/e2e/axe.spec.ts, web/scripts/check-size.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: control on `/settings`, read-only list on System. Design C12, C13 (stateful routes and `onListen`, not the added-address proxy path). Requirements R6, R7.2, RL1, RL3, RL14.
  - `client/listen.ts`: `listen()`, `addListen(addr, allowUnencrypted, key)`, `removeListen(addr, key)`, `pair(addr, key)`, same `call()` helper and header comment as `client/settings.ts`. Lazy importers only.
  - `system/net.ts`: `isTailscale(text): boolean | null`, same ranges and table rows as engine `is_tailscale` (display only).
  - `system/Network.tsx` ("Network access" card after `AutoApproveDefault` on `SettingsPage`) and `system/Qr.tsx` (inline `<svg>`, 4-module quiet zone, one `<path fill="currentColor">` on a white `<rect>`, no `style` attribute): every text, state message, disabled reason, checkbox rule, `role="alert"` refusal, pair panel and `desk === false` read-only mode exactly as design C12 and RL14. Use house components (`Select`, `TextField`, `Checkbox`, `CodeBlock`, `DefaultCard`, `usePoll`).
  - `SystemPage.tsx`: read-only "Listening on" list from `daemon.listen`, no controls.
  - Fake daemon: `fx.listenView()` and `fx.system()` `daemon.listen: []`, stateful GET/POST/DELETE/pair and `onListen` override per design C13 (fixed 21×21 `fx.qrRows`). Keep every existing fake spec green.
  - Entry chunk: nothing here is imported by an entry module. Size: caps in `web/scripts/check-size.mjs` raise only to measured size, logged in that file's header, with old and new bytes listed in the PR body. Ask the coordinator with numbers before any entry raise. Never trim a feature for size.
  - Tests: vitest for `net.ts` (same table as engine) and `Network.tsx` (disabled reasons, checkbox reset on address change, read-only mode). `web/e2e/listen.spec.ts` (desktop and mobile projects): add from picker (Tailscale, no warning), custom LAN address (warning, Add disabled until ticked), refusal inline, remove, `absent` state text, pair panel shows link and QR, read-only card when `desk: false`. `system.spec.ts`: listen list, no controls. `axe.spec.ts`: `/settings` with entries, warning and pair panel open, desktop and 390x844 (R6.9).
  - PR body: the Network access card on `/settings` and the read-only list on System, tested against the fake daemon. The card calls the routes coord 3 ships. If coord 3 has not merged, say so: against a real daemon the card's requests fail until it does.
  - Acceptance: web gates green. The branch builds and passes its gates on its own, without later coords.

- [ ] 6 Web: remote mobile e2e over an added address
  - Deps: 5
  - Files: web/e2e/fake/server.ts, web/e2e/fake/fixtures.ts, web/e2e/remote.spec.ts, web/scripts/check-size.mjs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: prove the main flows work on a phone reached over the new address. Design C13 (added-address path), "End-to-End Testing" `remote.spec.ts`. Requirements R8, RL6.
  - Fake: `startFake({ ..., added?: string[] })`. Requests with `Host: <addr>:4417` for a listed address are an added listener: sessions there are remote, GET listen answers `desk: false`, POST/DELETE/pair answer 403 `loopback-only`, cookie name keeps the port from `Host`. `Fake.proxy` = `http://127.0.0.1:<port>`; `Fake.addedUrl(addr)` = `http://<addr>:4417`. Every socket stays on loopback. Existing fake behaviour unchanged when `added` is absent.
  - `web/e2e/remote.spec.ts`: context `viewport 390x844`, `proxy.server = fake.proxy`, base `fake.addedUrl("100.101.102.103")`, `launchOptions.proxy.server = "per-context"` (Windows). Flow: `/open#t=<token>` lands a session and shows the board (R8.2). Board, item page, Needs you, approve action, `/settings` (read-only network card) render with `document.documentElement.scrollWidth <= innerWidth`, and the primary action works (R8.1).
  - `web/scripts/check-size.mjs` only if the build moves sizes. Size: caps in `web/scripts/check-size.mjs` raise only to measured size, logged in that file's header, with old and new bytes listed in the PR body. Ask the coordinator with numbers before any entry raise. Never trim a feature for size.
  - PR body: a remote mobile e2e over an added address on the fake daemon. Test-only, no product change.
  - Acceptance: web gates green. The branch builds and passes its gates on its own, without later coords. Manual QR phone scan is the human's, at acceptance, not this coord's.
