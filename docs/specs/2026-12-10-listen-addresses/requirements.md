---
status: approved
createdAt: 2026-12-10T21:40:00Z
updatedAt: 2026-12-11T13:32:50Z
approvedAt: 2026-12-11T13:32:50Z
---

# Requirements: Additional listen addresses for pernixd

**Spec ID:** 2026-12-10-listen-addresses
**Author:** architect worker, task_a6c90099e6e1

## Introduction

Human adds network addresses pernixd's UI listener also binds and accepts, beyond loopback, so web UI works from their phone over Wi-Fi LAN and Tailscale. Control on `/settings` and same command in `pernix` CLI. Loopback stays on always. Setting persists, survives a vanished address. A non-loopback listener exposes write actions, approvals and merges to the network, so every security choice was an open question (Q1-Q7). All are ruled (RL8-RL15). A phone pairs by a one-use link or QR code minted from the desk (RL12). Remote sessions can do everything except widen exposure or lock the human out (RL13). Tailscale addresses are added directly, and any other address needs an explicit per-address permission for unencrypted traffic (RL14). An address counts as Tailscale only when it is in the Tailscale range and held by a Tailscale-named interface, because `100.64.0.0/10` is also carrier-grade NAT (RL15). The test holds at bind time too: an entry without the permission does not bind while a non-Tailscale interface holds its address.

### Facts

Code read at `33412bad`.

- **FA1. Bind.** `listen::bind_ui` (`crates/pernix-api/src/listen.rs:122`) refuses any address but `127.0.0.1`. `--ui-addr` default `127.0.0.1:4417` (`crates/pernix-daemon/src/main.rs:159`). `AddrInUse` retries via `rebind_ui`; other bind errors set `UiState` and CLI socket keeps serving (`crates/pernix-api/src/lib.rs:573-630`).
- **FA2. Host/Origin.** `host_ok` accepts only `127.0.0.1:<port>` / `localhost:<port>` (421 otherwise). `origin_ok`: mutating UI request needs `Origin` absent or `http://` + an accepted host (`crates/pernix-api/src/auth.rs`, `gate_check` `crates/pernix-api/src/routes.rs:307`). IP-literal Host is the DNS-rebinding defence.
- **FA3. Browser auth.** `POST /api/session/token` is CLI listener only, Human only; returns one-use, 60 s, ≤16 live open token in URL hard-coded `http://127.0.0.1:<port>/open#t=<token>` (`routes.rs:843`, `pernix open`). `POST /api/session` (UI listener) redeems it for cookie `pernix_session_<port>=<id>; HttpOnly; SameSite=Strict; Path=/`, no `Secure`, no `Max-Age` (`routes.rs:861`). Sessions: 256-bit id, stored hashed, 30 days idle, `DELETE /api/session` (CLI) revokes all.
- **FA4. Headers.** Every UI response: `CSP default-src 'self'`, nosniff, `no-referrer`, `X-Frame-Options DENY`, `no-store` (`crates/pernix-api/src/headers.rs`). No CORS.
- **FA5. Unauthenticated on UI listener:** static SPA, `/healthz`, `POST /api/session`. Every other `/api` route needs a session (`Who` extractor).
- **FA6. Settings store.** `<data>/settings.json`, machine-local, keys parse independently, unknown keys kept on save (`crates/pernix-engine/src/settings.rs`). Precedent: `GET|PUT /api/settings/auto-merge` On::Both, `pernix settings auto-merge`, writes `human_only` (`routes.rs:1458`).
- **FA7. Status.** `/api/system` carries `uiAddr` (one string) and `ui: UiState` (`ok|addr-in-use|permission-denied|bind-failed`).
- **FA8. Web.** `/settings` = `web/src/system/SettingsPage.tsx`, System = `web/src/system/SystemPage.tsx` (web-nav P5, #130). Fake daemon `web/e2e/fake/server.ts`.
- **FA9. Deps.** `libc` (unix `getifaddrs`) and `windows-sys` already workspace deps. No interface-listing, TLS or QR crate in `Cargo.lock`.

## Alignment with Product Vision

- Human is the only approver. Reaching the board from the phone keeps approvals moving away from the desk.
- Every UI action has a CLI twin with the same validation.
- Secure by default: nothing new is exposed until the human adds an address.

## Rulings

- **RL1 (foreman):** control on `/settings`. System stays health only; may show active addresses read-only.
- **RL2 (foreman):** CLI command, same effect, same validation.
- **RL3 (foreman):** UI lists current interface IPv4/IPv6 addresses labelled by interface, in a picker, plus custom field. Add and remove. Loopback always on, not removable.
- **RL4 (foreman):** setting persists across restarts and upgrades; vanished address reported, rest keep serving, never crash.
- **RL5 (foreman):** every security choice is an open question with options and recommendation.
- **RL6 (foreman):** mobile acceptance at 390×844 over the new address, fake daemon only, headless Playwright.
- **RL7 (foreman):** web/ tasks start only after web-nav's last PR merges (foreman says when). Daemon/CLI tasks start once DAG approved. Each task lands green alone.
- **RL8 (foreman, Q2 O1):** on an added listener, `Host` must equal that listener's own `<addr>:<port>`.
- **RL9 (foreman, Q5 O1):** IP literals only, no hostnames.
- **RL10 (foreman, Q6):** refused-by-default list accepted as listed. Fresh install is loopback only.
- **RL11 (foreman, Q7 O1):** remote sessions idle out after 30 days, like loopback.
- **RL12 (human, Q1 O2):** pairing link from the CLI (`pernix open --addr <addr>`) plus, on `/settings`, a "Pair a device" link and QR code per serving address. A pairing token may be minted only from a loopback session or the CLI, never from a session on an added listener. The QR encoder is a design choice: a new dependency needs a foreman ask.
- **RL13 (human, Q3 O2):** sessions created on an added listener have full parity with loopback except changing listen addresses, minting pairing tokens and revoke-all. Those are refused for remote sessions (`loopback-only`).
- **RL14 (human, Q4 O2):** UX, verbatim:
  - An address in a Tailscale range (`100.64.0.0/10`, `fd7a:115c:a1e0::/48`) is added directly.
  - Any other non-loopback address shows the warning "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session." and Add stays disabled until the per-address box "Allow unencrypted connections on this address" is ticked.
  - CLI `pernix settings listen add <addr>` refuses with that same warning text unless `--allow-unencrypted` is given.
  - The permission is stored with the address in `listenAddrs` and removed with it. The daemon enforces it (an add without the permission for a non-Tailscale address is refused by the API with a stable code, `unencrypted-not-allowed`), so UI and CLI share one validation.
  - Origin scheme on added listeners is `http`.
  - "Tailscale range" and "Tailscale address" in this ruling mean a Tailscale address as RL15 defines it.
- **RL15 (foreman, tightens RL14):** "100.64.0.0/10 is also CGNAT used by ISPs and hotspots. Treat an address as Tailscale only when it is in the Tailscale range AND currently assigned to an interface whose name looks like Tailscale (macOS utun*, Linux tailscale*, Windows adapter named Tailscale); otherwise it needs allowUnencrypted. Label it Tailscale only in that case."
  - Tailscale range = `100.64.0.0/10` or `fd7a:115c:a1e0::/48`.
  - The daemon decides at add time, from the interfaces enumerated then. An address in the range that no interface holds, or that a non-Tailscale-named interface holds, needs `allowUnencrypted`.
  - A stored entry is never dropped on load because its interface is down or renamed (RL4). It keeps its stored permission and waits as `absent`.
  - Clarification (foreman, second PR #137 review): "RL15 must hold at bind time, not only add time: in place(), when !allow_unencrypted and the interface is not Tailscale-like, do not bind; close any running listener; show a non-serving state (e.g. a new not-tailscale state with a visible reason) and keep the entry (R2.8)."
  - The web UI shows the unencrypted warning for a typed address unless it equals a candidate the daemon marks Tailscale.

## Decisions

Non-security scope choices. Security choices are RL8-RL14.

- **D1. One port.** Every added address binds the loopback listener's bound port (`--ui-addr` port, default 4417). No per-address port. Keeps cookie name `pernix_session_<port>` and URLs uniform.
- **D2. Same router.** Added listeners serve the same UI router as loopback, gated per RL8 and RL13.
- **D3. Stored, not bound, = configured.** Configured list = addresses in `settings.json` key `listenAddrs`. Address state per entry: `serving | absent | addr-in-use | permission-denied | bind-failed | not-tailscale`. `absent` = no local interface holds it now. `not-tailscale` = the entry has no unencrypted permission and the interface holding its address now is not Tailscale-named (RL15 at bind time).
- **D4. Live apply.** Add/remove takes effect without daemon restart.
- **D5. Candidates.** Picker lists addresses from OS interface enumeration, excluding loopback, link-local IPv6 (`fe80::/10`) and already-configured entries. Label = interface name, plus `Tailscale` only when the address is Tailscale per RL15 (in the range and on a Tailscale-named interface). No OS Wi-Fi/Ethernet naming (needs platform frameworks); shortcut noted for design.
- **D6. Test seam.** Tests never bind a non-loopback address (standards: loopback ephemeral ports only). Design provides a seam that maps a configured address to a `127.0.0.1:0` bind while Host/Origin checks use the configured address.

## Goals

- **G1.** Human adds `100.x.y.z` (Tailscale) or LAN IP via `/settings` or `pernix settings listen add`, and a phone browser at `http://<addr>:4417` reaches the board after pairing (RL12), without daemon restart.
- **G2.** Loopback `127.0.0.1:<port>` serves exactly as today in every state; it cannot be removed.
- **G3.** Configured addresses persist across restart and upgrade; a vanished address shows `absent`, others keep serving, daemon never exits for it, and it serves again when it reappears.
- **G4.** Host/Origin checks accept each serving address and nothing else new; DNS-rebinding defence holds.
- **G5.** Fresh install and upgrade expose nothing beyond loopback.
- **G6.** CLI and UI apply identical validation and give identical refusals.
- **G7.** Main web flows render and work at 390×844 when served from an added address (fake daemon, headless Playwright).

## Non-goals

- **NG1.** TLS termination inside pernixd (RL14 chose plain HTTP with opt-in). Own spec if wanted later.
- **NG2.** Per-address ports, wildcard binds (`0.0.0.0`, `::`). D1, Q6.
- **NG3.** Remote access beyond what the OS routes to a bound address (port forwarding, relays, public internet). Human's ask is LAN + Tailscale.
- **NG4.** Theme or layout changes to mobile UI. Mobile layout exists; G7 checks it only.
- **NG5.** CLI over network. CLI stays on unix socket / named pipe.
- **NG6.** OS-friendly interface names ("Wi-Fi"). D5.

## Requirements

### Requirement 1: Configured listen addresses

**User Story:** As the human, I want to add and remove addresses the daemon listens on, so that I can reach the UI from my phone.

#### Acceptance Criteria

1. WHEN the human adds a valid address THEN pernixd SHALL store it in `settings.json` `listenAddrs`, with its unencrypted permission (R1.12), and bind `<addr>:<ui port>` within 2 s, without restart.
2. WHEN the human removes an address THEN pernixd SHALL remove it and its permission from `listenAddrs`, stop accepting on it, and close open connections on it (including SSE) within 2 s.
3. IF the address is `127.0.0.1`, `localhost` or any loopback THEN add SHALL refuse it (`already-on`), and remove of loopback SHALL refuse (`loopback-fixed`).
4. IF the input is not an IPv4 or IPv6 literal THEN add SHALL refuse (`invalid-address`) (RL9).
5. IF the address is unspecified (`0.0.0.0`, `::`), multicast, broadcast, or IPv6 link-local THEN add SHALL refuse (`address-not-allowed`) (RL10).
6. IF the address is already configured THEN add SHALL refuse (`duplicate`). IPv6 compared in canonical form.
7. IF the address is valid but no interface holds it THEN add SHALL store it with state `absent` and say so in the response.
8. IF the caller is not Human THEN add and remove SHALL refuse with today's human-only error, as `SetAutoMerge`.
9. IF `listenAddrs` count would exceed 16 THEN add SHALL refuse (`too-many`).
10. WHEN the `settings.json` write fails THEN pernixd SHALL change nothing (no bind, no unbind) and return the error.
11. Validation SHALL live in one Rust function used by the API; CLI SHALL get every refusal from the daemon response, never re-validate client-side differently.
12. IF the address is not Tailscale per RL15 (in `100.64.0.0/10` or `fd7a:115c:a1e0::/48` AND held now by a Tailscale-named interface) and the request does not carry the unencrypted permission THEN add SHALL refuse (`unencrypted-not-allowed`) with message "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session." (RL14, RL15). Tailscale addresses SHALL be added without it. The check SHALL use the interfaces enumerated at add time.
13. IF the request comes from a session created on an added listener, or arrives on an added listener, THEN add and remove SHALL refuse (`loopback-only`) (RL13).

### Requirement 2: Persistence and resilience

**User Story:** As the human, I want my addresses kept and the daemon stable when Wi-Fi drops, so that I set it once.

#### Acceptance Criteria

1. WHEN pernixd starts THEN it SHALL bind loopback first, then every address in `listenAddrs`.
2. IF an added address fails to bind THEN pernixd SHALL record its state (D3), keep loopback and other addresses serving, and never exit.
3. WHILE an address is `absent`, `addr-in-use` or `bind-failed` THEN pernixd SHALL retry binding at least every 10 s and move it to `serving` when bind succeeds.
4. WHEN a serving address leaves its interface THEN pernixd SHALL mark it `absent` within 10 s and keep its stored entry.
5. IF `listenAddrs` is unreadable or holds an invalid entry THEN pernixd SHALL drop that entry from the effective list, log one line, keep the file as is (FA6 pattern), and never fall back to a wider bind.
6. WHEN a newer or older daemon reads `settings.json` THEN unknown keys SHALL survive save (FA6). Upgrade SHALL keep `listenAddrs` untouched.
7. IF `--ui-addr` port changes THEN added addresses SHALL bind the new port (D1).
8. Loading `listenAddrs` SHALL NOT drop an entry because its interface is down or not Tailscale-named now. The add-time decision (RL15) and the stored permission stand (RL4).
9. WHILE an entry without the unencrypted permission is held by an interface that is not Tailscale-named (RL15) THEN pernixd SHALL NOT bind it, SHALL close its listener and connections within 10 s if it was serving, SHALL mark it `not-tailscale` and keep its stored entry (R2.8). WHEN a Tailscale-named interface holds it again THEN it SHALL move to `serving` within 10 s. This holds at start, on every poll and for an entry edited into `settings.json` by hand.

### Requirement 3: Host and Origin checks

**User Story:** As the human, I want only my chosen addresses accepted, so that DNS rebinding and cross-site requests stay blocked.

#### Acceptance Criteria

1. Loopback listener SHALL keep today's `host_ok`/`origin_ok` behaviour exactly.
2. WHEN a request arrives on an added listener THEN `Host` SHALL be accepted only if it equals that listener's own `<addr>:<port>` (RL8); else 421.
3. WHEN a mutating request arrives on an added listener THEN `Origin` SHALL be absent or `http://` + that listener's own `<addr>:<port>` (RL8, scheme `http` per RL14); else `bad-origin`.
4. IF `Host` is a hostname THEN it SHALL be refused (RL9).
5. IPv6 Host SHALL be accepted only in bracket form `[addr]:port`, canonical compare.
6. Table tests SHALL cover each accepted and refused Host/Origin per listener, including another configured address's Host on the wrong listener.

### Requirement 4: Remote browser authentication

**User Story:** As the human, I want my phone signed in safely, so that nobody else on the network can act as me.

#### Acceptance Criteria

1. Every `/api` route except `POST /api/session` and `/healthz` SHALL need a valid session on added listeners, as on loopback.
2. WHEN the human requests a pairing link for an address from the CLI or a loopback session THEN pernixd SHALL return `http://<addr>:<port>/open#t=<token>` with today's one-use 60 s token (RL12).
3. IF the address is not configured and `serving` THEN pairing SHALL refuse (`not-serving`). A `not-tailscale` address is not serving.
4. IF a pairing token is requested by a session created on an added listener, or on an added listener, THEN pernixd SHALL refuse (`loopback-only`) (RL12, RL13).
5. Session cookie on added listeners SHALL keep `HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000` (Max-Age added by it_9b3f0e3d5a, as on loopback, engine-api R5.7) and no `Secure` flag, since the scheme is `http` (RL14).
6. Each session SHALL record whether it was created on loopback or an added listener.
7. A session created on an added listener SHALL have full parity with loopback except changing listen addresses, minting pairing tokens and revoke-all, which SHALL refuse (`loopback-only`) (RL13).
8. `DELETE /api/session` (revoke all) SHALL revoke remote sessions too.
9. Token and session id SHALL never appear in logs, `Debug`, or `/api/system` (R5.12 holds).

### Requirement 5: CLI

**User Story:** As the human, I want the same control from the terminal, so that every UI action has a CLI twin.

#### Acceptance Criteria

1. `pernix settings listen` SHALL print loopback, each configured address with state, and candidate interface addresses (D5). `--json` per CLI convention.
2. `pernix settings listen add <addr> [--allow-unencrypted]` and `pernix settings listen remove <addr>` SHALL call the same API routes as the UI and print the daemon's refusal code and message verbatim.
3. WHEN `add` names a non-Tailscale address (RL15) without `--allow-unencrypted` THEN the daemon refusal (`unencrypted-not-allowed`) SHALL print the warning "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session." (RL14).
4. `pernix open --addr <addr>` SHALL print the pairing link for that address (R4.2) and not launch a browser.
5. Exit code SHALL be non-zero on any refusal.

### Requirement 6: Settings page

**User Story:** As the human, I want to pick an address from a list, so that I don't have to look IPs up.

#### Acceptance Criteria

1. `/settings` SHALL show a "Network access" section: loopback row (no remove control, text "always on"), each configured address with interface label and state, and a remove control per row.
2. Add control SHALL offer candidates (D5) as `<label> — <addr>` and a custom address field. Add disabled with visible reason when input is empty.
3. WHEN the selected candidate is not marked Tailscale by the daemon, or the typed address does not equal a candidate the daemon marks Tailscale (RL15), THEN the section SHALL show the warning "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session." and a per-address checkbox "Allow unencrypted connections on this address", and Add SHALL stay disabled until it is ticked (RL14). A candidate the daemon marks Tailscale SHALL show neither.
4. WHEN the daemon refuses THEN the section SHALL show the refusal message inline next to the input.
5. WHEN an address state is not `serving` THEN its row SHALL show the state in text. For `not-tailscale` the text SHALL give the reason and the way out, e.g. "On a network that isn't Tailscale. Allow unencrypted connections to use it here." (final wording by the web task).
6. In a loopback session, each serving address row SHALL offer "Pair a device", which shows the pairing link (R4.2) and its QR code (RL12).
7. In a session created on an added listener, the section SHALL show addresses read-only, with no add, remove or pairing controls, and say they are changed from the desk (RL13).
8. Each row stored with the unencrypted permission SHALL show that unencrypted connections are allowed on it.
9. Section SHALL meet existing a11y checks (`web/e2e/axe.spec.ts`) at desktop and 390×844.

### Requirement 7: System page

**User Story:** As the human, I want to see which addresses serve, so that I can debug phone access.

#### Acceptance Criteria

1. `/api/system` SHALL list every listen address with state. `uiAddr` and `ui` stay for compatibility (or protocol bump per API rules).
2. System page SHALL show them read-only, no controls (RL1), with the same state text as R6.5, including `not-tailscale`.

### Requirement 8: Mobile over an added address

**User Story:** As the human, I want the phone UI to work over the new address, so that I can act from the couch.

#### Acceptance Criteria

1. WHEN the web app is served to a 390×844 viewport from an added address (fake daemon, D6 seam) THEN board, item page, Needs you, approve action and `/settings` SHALL render without horizontal scroll and their primary action SHALL work.
2. Pairing flow (`/open#t=`) SHALL land a session and show the board at 390×844.
3. Tests SHALL run headless Playwright against `web/e2e/fake` only.

## Non-Functional Requirements

### Code Architecture and Modularity
- Address validation, Host/Origin rule and interface enumeration each one function, unit-tested.
- Interface enumeration behind a trait or fn seam so tests script interfaces (no real network state in tests).
- Listener set lives in `pernix-api`; persistence in `pernix-engine::settings` (FA6).

### Performance
- Interface poll ≤ 1 per 10 s, no allocation growth while idle (existing idle-alloc check holds).

### Security
- Default exposure unchanged (G5, RL10). Everything else per RL8-RL15.
- No new dependency without asking (standards). The QR encoder is a design choice: a new dependency for it needs a foreman ask (RL12).
- Exposure changes (listen addresses, pairing, revoke-all) only from the CLI or a loopback session (RL13).

### Reliability
- No added-address failure path may panic, exit, or stop the loopback or CLI listener.
- An unauthenticated client on an added address SHALL NOT be able to exhaust file descriptors or starve the loopback listener and the CLI socket (design DR4).

### Usability
- Every disabled control and non-`serving` state carries visible text.

### Worker rules (carry into tasks.md)
- Fakes only: never call real `orca`, `claude`, `agy`, `opencode`. Never talk to running pernixd or its socket. Never touch `~/.pernix`, `~/.local/bin`, `~/Library/LaunchAgents`.
- Tests bind loopback ephemeral ports only (D6).
- `CARGO_TARGET_DIR` and pnpm store/cache in scratch. No co-author lines. Timing-dependent tests only for high-value signal (R2.3/R2.4 retry via fake clock).
- Verify: `cargo test --workspace --all-features --no-fail-fast`, `cargo fmt --check`, all CI clippy lines; web tests and typecheck when web changes.

## Open questions

Security posture. All ruled: Q2, Q5, Q6, Q7 by foreman (RL8-RL11), Q1, Q3, Q4 by human (RL12-RL14). RL15 tightens RL14 after the PR #137 security review and, after the second review, applies at bind time too. None open.

1. [x] **Q1. How a remote browser signs in.** Ruled O2 (RL12).
   - O1. Pairing link only from CLI: `pernix open --addr <addr>` prints link; human sends it to phone. No new dependency.
   - O2. O1 plus `/settings` shows a "Pair a device" link + QR per serving address, mintable only from a loopback session. QR needs a dependency (ask) or hand-written encoder.
   - O3. Password/PIN login page. New secret store, brute-force limits.
   - O4. No auth on Tailscale addresses (trust tailnet ACL).
   - **Recommend O1 now, O2 as follow-up if human wants QR.** Reuses FA3 unchanged; O4 hands full write access to every tailnet device.
2. [x] **Q2. Host rule on added listeners.** Ruled O1 (RL8).
   - O1. Per-listener: `Host` must equal that listener's own `<addr>:<port>`.
   - O2. Any configured serving address accepted on any listener.
   - **Recommend O1.** IP-literal Host keeps rebinding defence; tightest.
3. [x] **Q3. Remote session power.** Ruled O2 (RL13).
   - O1. Full parity with loopback (approve, merge, settings).
   - O2. Parity except listen-address changes, pairing and session revoke: loopback/CLI only.
   - O3. Read-only remote.
   - **Recommend O2.** Phone can act on work; a stolen remote session cannot widen exposure or lock human out.
4. [x] **Q4. Plain HTTP vs TLS.** Ruled O2 (RL14).
   - O1. Plain HTTP on all added addresses.
   - O2. Plain HTTP on Tailscale ranges (D5); other addresses need an explicit "allow unencrypted" confirm (`--allow-http` in CLI, checkbox in UI) and show a warning.
   - O3. Built-in TLS (self-signed, phone trust prompt, new dependency).
   - O4. Use `tailscale serve` (HTTPS, real cert, proxies to loopback); needs Q5 hostname support, no LAN.
   - **Recommend O2.** Tailscale encrypts. LAN Wi-Fi exposes cookie and token to anyone sniffing a shared network, so it needs a deliberate opt-in. O3 is its own spec (NG1).
5. [x] **Q5. Hostnames (MagicDNS `*.ts.net`, `*.local`).** Ruled O1 (RL9).
   - O1. IP literals only.
   - O2. Allow a hostname the human types; Host matched exactly.
   - **Recommend O1.** Hostnames reopen DNS-rebinding surface; human asked for IPs.
6. [x] **Q6. Refused by default.** Ruled: accepted as listed (RL10). Proposed: wildcard `0.0.0.0`/`::`, multicast, broadcast, link-local v6, hostnames (Q5), non-Human callers (R1.8), pairing for non-serving addresses, CLI routes on TCP, remote session changing exposure (Q3). Fresh install = loopback only.
   - **Recommend accept list as is.** Add or remove items.
7. [x] **Q7. Remote session lifetime.** Ruled O1 (RL11).
   - O1. Same 30 days idle as loopback.
   - O2. Sessions created on an added listener idle out after 7 days.
   - **Recommend O1.** Revoke-all exists; shorter lifetime means re-pairing from desk often. Pick O2 if phone loss is a concern.
