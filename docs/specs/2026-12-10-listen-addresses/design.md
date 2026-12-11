---
status: approved
createdAt: 2026-12-11T06:43:41Z
updatedAt: 2026-12-11T17:18:59Z
approvedAt: 2026-12-11T13:32:50Z
---

# Design: Additional listen addresses for pernixd

**Spec ID:** 2026-12-10-listen-addresses
**Requirements:** [requirements.md](./requirements.md) (RL1-RL15)

## Overview

pernixd keeps its loopback UI listener unchanged and runs a second, dynamic set of TCP listeners, one per configured address, on the loopback listener's port (D1). The set lives in `pernix-api` (`App.listen`), is driven by `settings.json` `listenAddrs` (engine), and is reconciled on every add/remove, at start, and on a 10 s poll of the OS interfaces. Each added listener serves the same router (D2). Its connections carry the configured address, so `gate_check` applies the per-listener Host/Origin rule (RL8) and sessions created there are marked remote (RL13). Pairing mints today's one-use open token bound to one address and returns the link plus a QR matrix (RL12). An address is Tailscale only when it is in the Tailscale range and held by a Tailscale-named interface at add time, and an entry without the unencrypted permission binds only while a Tailscale-named interface holds it (RL15, `not-tailscale`). Added listeners share one connection cap, non-Tailscale addresses share a pool of 48, and slow or idle clients time out (DR4). CLI and UI call the same four routes. All validation runs in one engine function.

Code read at `7481404c`.

## Code Reuse Analysis

### Existing Components to Leverage
- **`listen::spawn_conn` / `serve_tcp`** (`crates/pernix-api/src/listen.rs`): reused for added listeners. `serve_tcp` gains a `ConnInfo` value and an optional shutdown receiver (below). No second accept loop.
- **`ConnInfo`**: gains `added: Option<IpAddr>` (`None` = loopback or CLI). `listener` stays `Listener::Ui` for added connections, so every `only(&c, Listener::Ui)` and `On::Ui` route (session exchange, terminal focus, SPA fallback) works unchanged.
- **`gate_check`** (`routes.rs:307`): one branch on `c.info.added`. Loopback keeps `host_ok`/`origin_ok` byte-for-byte (R3.1).
- **`OpenTokens` / `Minter`** (`auth.rs`): same pool, TTL, cap. Entries gain a target address.
- **`Sessions`** (`auth.rs`): same file, hash, idle rule. Rows gain a kind marker. `revoke_all` already clears every row (R4.8).
- **`Who` extractor**: unchanged result type. New `Desk` extractor wraps it for exposure-changing routes.
- **`settings.rs`** (engine): new key `listenAddrs`, parsed independently, unknown keys kept (FA6). `Core::save_settings` gives R1.10 (failed write changes nothing).
- **`Core::set_auto_merge_default` pattern**: human check, save, log one line. Copied for add/remove.
- **`ui_state()`** (`lib.rs:451`): maps bind `io::Error` to `addr-in-use|permission-denied|bind-failed`. Reused for added listener state.
- **`RuleError` + `rule_status` + `ruleText`**: refusal codes ride the existing `rule` error kind (CLI exit 10, R5.5). CLI prints `message` verbatim (`out.rs:1103`).
- **CLI `forms.rs` / `build.rs` / `Shape`**: `settings listen` follows `settings auto-merge` and `limit` (`LimitArgs` subcommand pattern).
- **Web `DefaultCard` / `usePoll` / `client/settings.ts`**: same card layout, `call()` helper, lazy-only client module.
- **Fake daemon** (`web/e2e/fake/server.ts`): `onAutoMergeDefault`-style hooks; `new URL(req.url, base)` already parses absolute-form request targets, which the proxy test path needs.
- **`libc`** (workspace dep, `getifaddrs`) for unix interface enumeration. `#[allow(unsafe_code, reason)]` precedent: `peer/macos.rs`, `listen.rs` `win`.
- **`windows-sys`** (workspace dep, `=0.61.2`) for Windows interface enumeration (`GetAdaptersAddresses`, DR2).

### Dependency changes (root `Cargo.toml` `[workspace.dependencies]`)
- **New:** `qrcodegen = { version = "=1.8.0", default-features = false } # pairing QR matrix (listen-addresses DR1)`. `pernix-api` adds `qrcodegen = { workspace = true }`. MIT, no dependencies; `deny.toml` already allows MIT. The implementing worker confirms the current version on crates.io, pins it exactly (`=x.y.z`, as every workspace dep), and runs `cargo deny check` if available.
- **Changed:** `windows-sys` features gain `Win32_NetworkManagement_IpHelper`, `Win32_NetworkManagement_Ndis` and `Win32_Networking_WinSock` (same version, DR2). Added in `pernix-api/Cargo.toml` as member features (`windows-sys = { workspace = true, features = [...] }`, as `pernix-cli` does) so other crates do not compile them.

### Integration Points
- **`lib.rs` `serve`**: after the loopback bind and `App` build, `app.listen.start(...)` binds the stored list before `ready` (R2.1). Shutdown stops the set with the other tasks.
- **`/api/system`**: `DaemonInfo.listen` added. `uiAddr`/`ui` kept (R7.1). Additive, `PROTOCOL` stays 8.
- **`settings.json`**: `"listenAddrs":[{"addr":"100.101.102.103"},{"addr":"192.168.1.20","allowUnencrypted":true}]`.
- **`<data>/sessions`**: row `<hash> <day>` (loopback, as today) or `<hash> <day> r` (remote).

## Architecture

```mermaid
graph TD
  UI[Web /settings Network card] -->|GET/POST/DELETE /api/settings/listen, POST .../pair| R[routes.rs handlers]
  CLI[pernix settings listen / open --addr] -->|same routes, unix socket| R
  R --> D[Desk extractor: loopback-only, human-only]
  D --> C[Core add/remove_listen_addr]
  C --> V[engine listen::check_add / check_remove]
  C --> S[settings.json listenAddrs]
  R --> L[App.listen: Listen set]
  L --> N[Net seam: OsNet getifaddrs+bind / FakeNet]
  L -->|per address| A[serve_tcp + spawn_conn, ConnInfo.added=Some ip]
  A --> G[gate_check: host_is / origin_is per listener]
  P[10 s poll + kick] --> L
  R --> Q[qr.rs encode -> PairLink.qr]
```

Address state per entry (D3):

```mermaid
stateDiagram-v2
  [*] --> absent: not on any interface
  [*] --> serving: bind ok
  [*] --> addr_in_use: bind AddrInUse
  [*] --> permission_denied
  [*] --> bind_failed
  [*] --> not_tailscale: no permission, held by a non-Tailscale interface
  serving --> absent: poll, address gone (listener + conns closed)
  serving --> not_tailscale: poll, address moved to a non-Tailscale interface (listener + conns closed)
  not_tailscale --> serving: poll, back on a Tailscale-named interface, bind ok
  not_tailscale --> absent: poll, address gone
  absent --> serving: poll, address back, bind ok
  addr_in_use --> serving: poll retry
  bind_failed --> serving: poll retry
  permission_denied --> serving: poll retry
```

### Design decisions

- **DD1. Listener set in `pernix-api`, list in engine.** Engine owns the stored list and validation (pure, no sockets). API owns sockets and state. Matches NFR "Code Architecture".
- **DD2. `ConnInfo.added`, not a new `Listener` variant.** Added connections are UI connections with a different Host rule. A new variant would touch every `Listener::Ui` site (6) and `On` routing.
- **DD3. Reconcile = one pass function.** `Listen::pass` is the only code that binds or unbinds. Add, remove, start, the 10 s tick and the test kick all call it. Serialized by a `tokio::sync::Mutex`.
- **DD4. Presence from enumeration, not bind errors.** `absent` = no interface holds the address (D3). A serving address that leaves its interface is closed on the next pass (R2.4). Bind errors on a present address map through `ui_state()`. Before binding, an entry without `allow_unencrypted` whose holding interface fails `tailscale_iface` is `not-tailscale` and is not bound (RL15 at bind time).
- **DD5. Poll only while the list is non-empty.** Default install runs no poll task, so idle allocation and CPU are unchanged (G5, NFR Performance). The enumeration buffer is reused across passes.
- **DD6. Pairing token bound to its address.** An open token minted for `100.101.102.103` redeems only on that listener. `pernix open` tokens (no address) redeem only on loopback. Tightens RL12; accepted (DR3).
- **DD7. Refusal codes as `RuleError::Listen { code }`.** One new `RuleError` variant carrying `ListenRefusal`. `Display` is the user text, so CLI and UI show identical messages (G6).
- **DD8. Remove of an unknown address** refuses `not-configured` (requirements list no code for it). Accepted by the foreman.
- **DD9. Revoke-all on an added listener** refuses `loopback-only` before today's `only(Cli)` 404, to meet R4.7 literally. Loopback UI keeps today's 404. Accepted by the foreman.
- **DD10. QR encoded in Rust**, returned as module rows. Web draws inline `<svg>` (CSP `default-src 'self'` blocks `data:` images). No web bundle growth beyond a ~30-line component. Encoder: `qrcodegen` crate (DR1).
- **DD11. Wire `addr` fields are text**, parsed by the validator, so a bad address is `invalid-address` (R1.4), not a body parse error.
- **DD12. Port 0 guard.** If the loopback port is 0 (unbound test config), added entries stay `bind-failed`; they never bind a random port.

### Rulings (foreman, design approval)

- **DR1 (QD1 O2).** QR via the `qrcodegen` crate (Project Nayuki, MIT, no dependencies), not a hand-written encoder. `qr.rs` is a thin wrapper (C10). The manual phone scan stays.
- **DR2 (QD2 O1, amended after PR #137 review F4).** `windows-sys` gains `Win32_NetworkManagement_IpHelper`, `Win32_NetworkManagement_Ndis` and `Win32_Networking_WinSock`. `GetAdaptersAddresses` and `IP_ADAPTER_ADDRESSES_LH` are cfg-gated on `Win32_NetworkManagement_Ndis` in 0.61.2, so the first two alone do not compile them. `OsNet` on Windows enumerates with `GetAdaptersAddresses` and reports the adapter's `FriendlyName` as the interface name (RL15 matches "Tailscale" on it).
- **DR3 (QD3 O1).** Pairing tokens redeem only on the address they were minted for. `pernix open` tokens redeem only on loopback (DD6 stands).
- The two extra refusal codes, `not-configured` (DD8) and `loopback-only` for revoke-all on an added listener (DD9), are accepted.
- **DR4 (foreman, PR #137 review F1, amended after the second review and security review 3 F1).** Added listeners share one connection cap of 64 across all of them, not one per listener: 16 listeners at 64 each would pass macOS's default soft limit of 256 file descriptors. Under it, every non-Tailscale address shares one pool of 48, replacing the per-address sub-cap of 48. Foreman: "replace the per-address sub-cap with one shared cap of 48 across all non-Tailscale addresses, so 16 of the 64 slots stay for Tailscale-named addresses". Both come from `listen::Limits` (`conns`, `non_tailscale`). A socket accepted when either applicable pool is full is dropped unanswered. A listener whose interface kind changes is closed and rebound, so its pool follows the interface. Each added connection gets a 10 s hyper header-read timeout, which hyper also arms while waiting for the next keep-alive request, so it is the idle timeout too. An SSE stream holds a permit and is not idle-closed. Loopback and the CLI socket are unchanged. Meets NFR Reliability: an unauthenticated client on an added address cannot exhaust file descriptors or starve loopback and the CLI socket. Mechanism in C5.
- **DR5 (foreman, security review 3 F2, F3).** A Tailscale address is bound to its interface, so a LAN peer that routes `100.x` via `en0` cannot reach it. `Net::bind` takes `iface: Option<&str>`, `Some(name)` only for a Tailscale listener. macOS: `IP_BOUND_IF` / `IPV6_BOUND_IF` set to `if_nametoindex(name)` before bind. Linux: `SO_BINDTODEVICE`, unprivileged since kernel 5.7; an older kernel refuses it and the address shows `permission-denied`. Windows: bound to no interface (`shortcut:` in `netif.rs`, `IP_UNICAST_IF` covers only sends). Between an address moving to another interface and the next pass, up to 10 s, its listener keeps the old interface bind and pool; the foreman accepted this window (F3).

## Components and Interfaces

### C1. `pernix-engine::listen` (new, `crates/pernix-engine/src/listen.rs`)
- **Purpose:** the one validation function (R1.11), Tailscale test (RL15), allowed-address test.
- **Interfaces:**
  ```rust
  pub const MAX: usize = 16;
  pub fn is_tailscale(ip: IpAddr) -> bool;          // range only: 100.64.0.0/10, fd7a:115c:a1e0::/48
  pub fn tailscale_iface(name: &str) -> bool;       // utun*, or tailscale* in any case (Linux tailscale0, Windows FriendlyName "Tailscale")
  pub fn refused(ip: IpAddr) -> Option<ListenRefusal>; // loopback -> AlreadyOn; unspecified, multicast,
                                                       // 255.255.255.255, fe80::/10, v4-mapped/compatible v6 -> AddressNotAllowed
  /// `on_tailscale`: a Tailscale-named interface holds the address now (decided by the caller).
  pub fn check_add(text: &str, allow_unencrypted: bool, on_tailscale: bool, have: &[ListenAddr])
      -> Result<ListenAddr, ListenRefusal>;
  pub fn check_remove(text: &str, have: &[ListenAddr]) -> Result<IpAddr, ListenRefusal>;
  ```
  `check_add` order: `localhost` (any case) → `already-on` (R1.3) → parse (`IpAddr::from_str`, so hostnames, zone ids, ports and brackets are `invalid-address`) → `refused` → `duplicate` (compare `IpAddr`, canonical by construction) → `too-many` → `unencrypted-not-allowed` (`!(on_tailscale && is_tailscale(ip))` and `!allow`). Stored `allow_unencrypted` is `allow && !(on_tailscale && is_tailscale(ip))`. The API decides `on_tailscale` once, at add time, from `Net::addrs` (RL15): a range address no interface holds, or one held by `en0` (CGNAT from an ISP or hotspot), needs the permission. The predicates apply on every OS; `utun*` also matches other macOS VPNs, which RL15 accepts.
  `check_remove`: parse → loopback `loopback-fixed` → `not-configured`.
- **Reuses:** std `IpAddr` predicates (`is_loopback`, `is_unspecified`, `is_multicast`, `is_unicast_link_local`, `to_ipv4_mapped`).

### C2. Settings key (`crates/pernix-engine/src/settings.rs`)
- `Settings.listen: Option<Vec<ListenAddr>>`. Parse: key absent → `None`; not an array → `None` + one log line (file kept). Each entry parsed alone: bad entry (parse error, `refused`, outside the Tailscale range without `allowUnencrypted`, duplicate, past 16) dropped from the effective list with one log line (R2.5). Load never enumerates interfaces. It runs `check_add(text, allow, !allow, kept)`: an entry without the permission keeps the range-only check, so a range entry (Tailscale at add time) is kept even when its interface is down or renamed and waits as `absent` (RL4, RL15, R2.8); an entry with the permission is kept as stored. `save` writes `listenAddrs` only when `Some` (unknown and unreadable keys survive, R2.6). A later add/remove rewrites the key from the effective list.

### C3. Core methods (`crates/pernix-engine/src/core.rs`)
  ```rust
  pub fn listen_addrs(&self) -> &[ListenAddr];
  pub fn add_listen_addr(&mut self, req: &AddListenAddr, on_tailscale: bool, actor: &Actor, ch: Channel)
      -> Result<ListenAddr, CoreError>;  // HumanOnly{SetListenAddrs}, check_add, save_settings, log line
  pub fn remove_listen_addr(&mut self, text: &str, actor: &Actor, ch: Channel)
      -> Result<IpAddr, CoreError>;
  ```
  Refusal → `CoreError::Rule(RuleError::Listen { code })`. Log: `pernixd: settings listen add 192.168.1.20 (unencrypted allowed) by human (ui)`.

### C4. Net seam (`crates/pernix-api/src/netif.rs`, new) — D6
  ```rust
  pub struct Iface { pub name: Box<str>, pub ip: IpAddr }
  pub trait Net: Send + Sync {
      /// Every interface address now. Err = enumeration failed (states kept, one log line).
      fn addrs(&self, out: &mut Vec<Iface>) -> io::Result<()>;
      /// Nonblocking listener for a configured address; `iface`: bound to that interface only (DR5).
      fn bind(&self, addr: SocketAddr, iface: Option<&str>) -> io::Result<std::net::TcpListener>;
  }
  pub struct OsNet;   // unix: libc::getifaddrs (ifa_name); windows: GetAdaptersAddresses, name = FriendlyName (DR2); bind = std bind, or os::bind_iface with iface (DR5), + set_nonblocking
  ```
  `Opts::net: Option<Arc<dyn Net>>` (`#[doc(hidden)]`, `None` = `OsNet`), as `Opts::procs`.
  **`FakeNet`** (`crates/pernix-api/src/netif.rs`, `#[doc(hidden)] pub`, used by `pernix-api` and `pernix-daemon` tests):
  ```rust
  pub struct FakeNet { /* Mutex<Vec<Iface>>, Mutex<HashMap<IpAddr, (SocketAddr, Option<Box<str>>)>>, Mutex<HashMap<IpAddr, io::ErrorKind>> */ }
  impl FakeNet {
      pub fn set_ifaces(&self, v: Vec<Iface>);          // script interfaces (appear/vanish)
      pub fn fail_bind(&self, ip: IpAddr, k: Option<io::ErrorKind>);
      pub fn bound(&self, ip: IpAddr) -> Option<SocketAddr>; // real 127.0.0.1:<eph> for that address
      pub fn bound_iface(&self, ip: IpAddr) -> Option<Box<str>>; // interface the last bind asked for (DR5)
  }
  ```
  `FakeNet::bind(addr, iface)` binds `127.0.0.1:0` and records `addr.ip() -> (local_addr, iface)`. Connections still carry the configured `ip` in `ConnInfo.added`, so Host/Origin and session kind behave as on a real address. Tests send `Host: 100.101.102.103:<ui_port>` to the recorded ephemeral port. No test binds a non-loopback address.

### C5. Listener set (`crates/pernix-api/src/added.rs`, new)
  ```rust
  pub struct Listen { /* net, every, kick: Notify, inner: tokio::sync::Mutex<Vec<Slot>> */ }
  struct Slot { want: ListenAddr, state: ListenState, iface: Option<Box<str>>, run: Option<Run> }
  struct Run { accept: JoinHandle<()>, shut: tokio::sync::watch::Sender<bool> }

  impl Listen {
      pub async fn sync(&self, app: &Arc<App>, want: &[ListenAddr]) -> Vec<wire::ListenEntry>; // diff + pass
      async fn pass(&self, app: &Arc<App>);   // enumerate, close vanished or not-tailscale, bind present non-serving
      pub fn view(&self) -> Vec<wire::ListenEntry>;       // try_lock snapshot for /api/system
      pub fn candidates(&self, have: &[ListenAddr]) -> Vec<wire::ListenCandidate>;
      pub fn on_tailscale(&self, addr: &str) -> bool;  // fresh Net::addrs: a Tailscale-named interface holds addr now (RL15)
      pub fn start(app: &Arc<App>, router: Router<Conn>, want: Vec<ListenAddr>); // first pass, then loop
      pub fn kick(&self);                                 // test seam: run a pass now
      pub fn stop_all(&self);                             // shutdown
  }
  ```
  - `place()` (per slot, inside a pass) checks RL15 before binding: when `!want.allow_unencrypted` and the interface holding the address fails `tailscale_iface`, it does not bind, closes any running `Run` (same close as `absent`) and sets `not-tailscale`; the slot and stored entry stay (R2.8, R2.9). The next pass that finds the address on a Tailscale-named interface binds it. Load keeps such entries (C2), so this is the only check for an address that moved after add, a restart with the address on `en0`, or a hand-edited entry.
  - Close = abort the accept task, then `shut.send(true)`. `spawn_conn` gets `Option<watch::Receiver<bool>>` and adds `rx.wait_for(|s| *s)` to its existing `select!`, so open connections and SSE streams on that address drop (R1.2). Loopback and CLI pass `None` (unchanged).
  - Loop: `select!{ sleep(every), kick.notified() }` then `pass`. `every` = `Opts::listen_every` (`#[doc(hidden)]`, default 10 s). The task exists only while the list is non-empty (DD5).
  - `iface` label: interface name, plus ` Tailscale` only when `is_tailscale(ip) && tailscale_iface(name)` (D5, RL15). `ListenEntry.tailscale` and `ListenCandidate.tailscale` use the same test on the current enumeration, so a CGNAT address on `en0` is never labelled Tailscale. Candidates: every enumerated address minus loopback, `fe80::/10`, configured ones, sorted by name then address.
  - Limits (DR4), added listeners only. `Listen` owns one `Capped { permits: Arc<Semaphore>, lan: Option<Arc<Semaphore>>, header_read }` built from `listen::Limits` (`ADDED_LIMITS`: 64 connections, 48 of them non-Tailscale, 10 s; `Opts::listen_limits` `#[doc(hidden)]` for tests). The cap is shared, not per listener, because 16 listeners at 64 each would pass macOS's default soft limit of 256 file descriptors. Every non-Tailscale `Run` gets the same `lan` pool of `non_tailscale` (48) permits; a Tailscale `Run` gets `lan: None`. So all LAN addresses together hold at most 48 and at least 16 stay for Tailscale addresses. Accept does `try_acquire_owned` on `lan` when present, then on the shared pool; if either fails the accepted socket is dropped unanswered. Both permits move into the connection task and free on close. The pool and the interface bind (DR5) are fixed at bind time: when a pass finds the interface label, kind or index changed, `place()` closes the running `Run` and binds again, into the right pool and with the right interface. `Net::index(name)` (`if_nametoindex` on unix, 0 on Windows, 0 = unknown) is followed only for a Tailscale address: a Tailscale restart recreates `utunN` under a new index with the same name and address, and the old interface bind is dead. Added connections build `http1::Builder` with `.timer(TokioTimer::new())` and `.header_read_timeout(10 s)`. hyper also arms that timeout while waiting for the next keep-alive request head, so it is the idle timeout too; there is no separate idle timer. An SSE stream holds its permit and is not idle-closed. `serve_tcp` / `spawn_conn` take these limits only for added listeners; loopback and CLI pass none and keep hyper's default builder.
  - No path here returns an error to the caller or panics; every failure becomes a `ListenState` (NFR Reliability).
- `Running::listen_kick()` and `Running::listen_view()` (`#[doc(hidden)]`) let daemon tests run a pass and read states without sleeping.

### C6. Host/Origin (`crates/pernix-api/src/auth.rs`)
  ```rust
  /// Added listener: `Host` is exactly `<ip>:<port>`; IPv6 only as `[ip]:port`; compared as parsed IpAddr.
  pub fn host_is(host: Option<&[u8]>, ip: IpAddr, port: u16) -> bool;
  /// Mutating request on an added listener: `Origin` absent or `http://` + `host_is`.
  pub fn origin_is(origin: Option<&[u8]>, ip: IpAddr, port: u16) -> bool;
  ```
  Hostnames fail `IpAddr` parse (R3.4, RL9). Unbracketed IPv6, missing port, other port, another configured address, `https://` origin: refused. `gate_check` picks `host_ok/origin_ok` when `added` is `None`, else `host_is/origin_is` with `app.ui_port`.

### C7. Sessions and tokens (`crates/pernix-api/src/auth.rs`)
  ```rust
  #[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum SessionKind { Loopback, Remote }
  impl Sessions {
      pub fn create(&mut self, now: Millis, entropy: &dyn Entropy, kind: SessionKind) -> io::Result<Box<str>>;
      pub fn check(&mut self, cookie: &str, now: Millis) -> Option<SessionKind>;  // was bool
  }
  impl OpenTokens {
      pub fn issue(&mut self, now_mono: u64, entropy: &dyn Entropy, at: Option<IpAddr>) -> Box<str>;
      pub fn redeem(&mut self, token: &str, now_mono: u64, at: Option<IpAddr>) -> bool; // at must match
  }
  ```
  Row format: `<hash> <day>` = Loopback (today's rows), `<hash> <day> r` = Remote. An older daemon fails to parse `r` rows and drops them: downgrade signs phones out, never upgrades them (fail closed). `session_exchange` creates `Remote` when `c.info.added.is_some()`. Cookie unchanged: `pernix_session_<port>=<id>; HttpOnly; SameSite=Strict; Path=/`, no `Secure` (R4.5). Call sites: `routes.rs:370`, `routes.rs:875`, `routes.rs:1335` (SSE alive check → `.is_some()`), `lib.rs` `Running::issue_open_token` (`at: None`).

### C8. `Desk` extractor (`crates/pernix-api/src/routes.rs`)
  ```rust
  /// Exposure-changing routes (RL13): refused `loopback-only` on an added listener or for a Remote session.
  pub struct Desk(pub Who);
  ```
  `Who`'s UI branch inserts the `SessionKind` into `parts.extensions`. `Desk` runs `Who`, then refuses when `c.info.added.is_some()` or the kind is `Remote`. Order: gate → session → loopback-only → human-only → validation (R1.13 before R1.12).

### C9. Routes (`crates/pernix-api/src/routes.rs`, rows appended to `ROUTES`)

| Method | Path | On | Extractor | Body / query | 200 response |
|---|---|---|---|---|---|
| GET | `/api/settings/listen` | Both | `Who` | — | `ListenView` |
| POST | `/api/settings/listen` | Both | `Desk` + `human_only(SetListenAddrs)` | `AddListenAddr` | `ListenView` |
| DELETE | `/api/settings/listen` | Both | `Desk` + `human_only(SetListenAddrs)` | query `?addr=<ip>` | `ListenView` |
| POST | `/api/settings/listen/pair` | Both | `Desk` + `human_only(MintSession)` | `PairRequest` | `PairLink` |

- POST: `app.listen.on_tailscale(addr)` (fresh `Net::addrs`, RL15) → `with_core(add_listen_addr)` (saves) → `app.listen.sync(...)` (binds, ≤ one pass) → view. The new entry's `state` says `absent` when no interface holds it (R1.7). Bind runs inline, well within 2 s (R1.1).
- DELETE: `with_core(remove_listen_addr)` → `sync` closes it (R1.2).
- Pair: parse addr; must be configured and `serving` else `not-serving` (R4.3; `not-tailscale` included); `open.issue(.., Some(ip))`; URL `http://<ip>:<port>/open#t=<token>`, IPv6 as `http://[<ip>]:<port>/...`; `qr` = C10 rows; `expiresAt` as `SessionToken`.
- Every other `/api` route on an added listener needs a session through the unchanged `Who` path; unauthenticated stay `/healthz`, `POST /api/session` and the SPA (R4.1, FA5).
- `ListenView.desk` = request may change addresses (not added listener, not Remote session). Web uses it for R6.7.
- `session_revoke`: `added.is_some()` → `loopback-only` first (DD9).
- `/api/system`: `DaemonInfo.listen = app.listen.view()`.

### C10. QR wrapper (`crates/pernix-api/src/qr.rs`, new; DR1)
  ```rust
  /// Rows top to bottom, '1' = dark, no quiet zone. `None` if the text does not fit.
  pub fn encode(text: &str) -> Option<Vec<Box<str>>>;
  ```
  `QrCode::encode_text(text, QrCodeEcc::Low)` (the crate picks the smallest version and may raise ECC when it still fits), then one row string per `y` from `get_module(x, y)` over `size()`. Longest pairing URL: `http://[` + 39 + `]:` + 5 + `/open#t=` + 64 = 126 B, so it always fits. ~15 lines.

### C11. CLI (`crates/pernix-cli/src/{cli,forms,build,out}.rs`)
  ```
  pernix settings listen [--json]                          GET    /api/settings/listen
  pernix settings listen add <addr> [--allow-unencrypted]  POST   /api/settings/listen
  pernix settings listen remove <addr>                     DELETE /api/settings/listen?addr=
  pernix open --addr <addr>                                POST   /api/settings/listen/pair
  ```
  - `cli::Settings::Listen(ListenArgs { op: Option<ListenOp> })`, `ListenOp::{Add{addr, allow_unencrypted}, Remove{addr}}` (`LimitArgs` pattern). `OpenArgs.addr: Option<String>`; with it, no browser launch, print the URL only (R5.4).
  - No client-side address validation (R1.11). Refusals print `rule: <message>` via the existing error path, exit 10.
  - `Shape::Listen` text output:
    ```
    127.0.0.1:4417        loopback         always on
    100.101.102.103:4417  utun4 Tailscale  serving
    192.168.1.20:4417     en0              absent   unencrypted allowed
    candidates:
      en1  192.168.1.31
    ```
  - Forms rows and the CLI parity test (`ROUTES` walk) gain the four routes.

### C12. Web (`web/src/system/`, lazy chunk only)
- `client/listen.ts`: `listen()`, `addListen(addr, allowUnencrypted, key)`, `removeListen(addr, key)`, `pair(addr, key)`. Lazy importers only, same header comment as `client/settings.ts`.
- `system/net.ts`: `tailscaleCandidate(text, candidates): boolean`, true only when the trimmed text equals the `addr` of a candidate with `tailscale: true`. No range test in the web (RL15): a typed `100.64.0.0/10` address that is not such a candidate shows the warning. Display only; the daemon decides (R1.11). Unit-tested.
- `system/Network.tsx`: "Network access" card on `SettingsPage` after `AutoApproveDefault`.
  - Loopback row: `127.0.0.1:<port>`, text "always on", no remove (R6.1).
  - Entry rows: `<iface> — <addr>:<port>`; state text when not serving (R6.5): absent "No network on this computer has this address now", addr-in-use "Port in use, retrying", permission-denied "Not permitted to listen here, retrying", bind-failed "Couldn't listen here, retrying", not-tailscale "On a network that isn't Tailscale. Allow unencrypted connections to use it here." or similar (R6.5, final wording by the web task, PR #138). Rows with `allowUnencrypted`: "Unencrypted connections allowed" (R6.8). Remove button `aria-label="Remove <addr>"`.
  - Add: `Select` of candidates `<iface> — <addr>` plus "Custom address", `TextField` for custom. Add disabled with visible reason "Pick or type an address" when empty (R6.2). A selected candidate not marked `tailscale`, or typed text for which `tailscaleCandidate` is false, shows the RL14 warning and `Checkbox` "Allow unencrypted connections on this address"; Add disabled with reason "Tick the box to allow unencrypted connections" until ticked. Checkbox resets when the address changes (R6.3).
  - Refusal: `role="alert"` text next to the input, `f.error.message` (R6.4).
  - "Pair a device" per serving row when `desk` (R6.6): opens a panel with the link (selectable `CodeBlock` + copy), `Qr` and "Works once, for 60 seconds". "New link" mints again.
  - `desk === false`: rows read-only, no add, remove or pair, text "Change network access from the computer running Pernix." (R6.7).
- `system/Qr.tsx`: rows → one `<svg viewBox="0 0 n+8 n+8" role="img" aria-label="QR code for the pairing link">` with a 4-module quiet zone, one `<path fill="currentColor">` on a white `<rect>`. No `style` attribute.
- `SystemPage.tsx`: read-only "Listening on" list from `daemon.listen` (addr, label, state text as on `/settings`, `not-tailscale` included), no controls (R7.2).
- `text/rules.ts`: `ruleText` case for `listen` returns the fallback message; `actionText` case `set-listen-addrs` "change network access". Needed in the same commit as the generated types (exhaustive `assertNever`).
- Entry chunk: nothing above is imported by an entry module (standards, entry cap).

### C13. Fake daemon (`web/e2e/fake/server.ts`, `fixtures.ts`)
- `startFake(opts: { dist; keepaliveMs?; added?: string[] })`.
- State `listen: ListenView` from `fx.listenView()`: port 4417, `loopback "127.0.0.1:4417"`, no entries, candidates `en0 192.168.1.20`, `en5 100.100.1.2` (CGNAT, `tailscale: false`), `utun4 Tailscale 100.101.102.103` (`tailscale: true`), `desk: true`. `fx.system()` gains `daemon.listen: []`.
- Routes, stateful by default: GET returns state; POST adds (a candidate with `tailscale: true` → serving; any other address, including a typed range address that is not such a candidate, needs `allowUnencrypted` or replies 409 `unencrypted-not-allowed` with the RL14 text; duplicate → `duplicate`); DELETE removes; pair returns `{url: "http://<addr>:4417/open#t=<issueToken()>", expiresAt, qr: fx.qrRows}` (fixed 21×21 rows; the fake never encodes).
- `onListen(fn(method, path, body | query) => CommandReply | undefined)`: override any reply (refusal cases).
- Added address path: when `opts.added` lists an address, requests whose `Host` is `<addr>:4417` (absolute-form via the Playwright proxy) are an added listener: sessions created there are remote; GET listen answers `desk: false`; POST/DELETE/pair answer 403 `loopback-only`. Cookie name keeps the port from `Host` there.
- `Fake.proxy`: `http://127.0.0.1:<port>` for the context's `proxy.server`. `Fake.addedUrl(addr)`: `http://<addr>:4417`. The browser then sends real `Host` and `Origin` for the added address and keeps its cookie jar per host, while every socket stays on loopback.

## Data Models

```rust
// pernix-model wire.rs. ts = generated web/src/api/*.ts (8 new files, standards cap).
pub struct ListenAddr { pub addr: IpAddr, #[serde(default)] pub allow_unencrypted: bool } // settings.json entry, no ts
#[ts] pub enum ListenState { Serving, Absent, AddrInUse, PermissionDenied, BindFailed, NotTailscale } // kebab-case; NotTailscale appended after review 2
// tailscale: RL15 test on the current enumeration (range AND Tailscale-named interface)
#[ts] pub struct ListenEntry { addr: Box<str>, url: Box<str>, iface: Option<Box<str>>, tailscale: bool,
                               allow_unencrypted: bool, state: ListenState }
#[ts] pub struct ListenCandidate { addr: Box<str>, iface: Box<str>, tailscale: bool }
#[ts] pub struct ListenView { port: u16, loopback: Box<str>, addrs: Vec<ListenEntry>,
                              candidates: Vec<ListenCandidate>, desk: bool }
#[ts] pub struct AddListenAddr { addr: Box<str>, #[serde(default)] allow_unencrypted: bool }
#[ts] pub struct PairRequest { addr: Box<str> }
#[ts] pub struct PairLink { url: Box<str>, expires_at: Millis, qr: Vec<Box<str>> }
#[ts] pub enum ListenRefusal { AlreadyOn, LoopbackFixed, InvalidAddress, AddressNotAllowed, Duplicate,
                               TooMany, UnencryptedNotAllowed, LoopbackOnly, NotServing, NotConfigured }

// existing types, appended members
RuleError::Listen { code: ListenRefusal }            // {"listen":{"code":"unencrypted-not-allowed"}}
Action::SetListenAddrs                               // appended (additive rule)
DaemonInfo.listen: Vec<ListenEntry>                  // #[serde(default)], ts(optional)
```

`NotTailscale` (`not-tailscale`) is appended. The generated `web/src/api/ListenState.ts` lands in PR #137 (T3); the web state text lands in PR #138 (T5).

`addr` text in views is canonical (`IpAddr` `Display`, RFC 5952 for IPv6). `url` brackets IPv6.

Messages (`Display`, shown by CLI and UI):

| Code | HTTP | Message |
|---|---|---|
| `already-on` | 409 | Loopback is always on. |
| `loopback-fixed` | 409 | Loopback can't be removed. |
| `invalid-address` | 422 | Enter an IPv4 or IPv6 address, like 192.168.1.20. |
| `address-not-allowed` | 422 | This address can't be used for listening. |
| `duplicate` | 409 | This address is already added. |
| `too-many` | 409 | At most 16 addresses. Remove one first. |
| `unencrypted-not-allowed` | 409 | Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session. |
| `loopback-only` | 403 | Change network access from the computer running Pernix. |
| `not-serving` | 409 | This address isn't serving now, so a phone can't reach it. |
| `not-configured` | 404 | This address isn't added. |

## Error Handling

1. **Settings write fails on add/remove.** `save_settings` error, nothing bound or closed (R1.10). UI: inline error; CLI: `store` error, exit 11.
2. **Address not on any interface at add.** Stored, state `absent`, 200 (R1.7). UI row shows the absent text.
3. **Bind error on a present address.** State from `ui_state()`, retried each pass (R2.2, R2.3). Loopback and CLI listeners untouched.
4. **Address leaves its interface.** Next pass (≤ 10 s) closes listener and connections, state `absent`, entry kept (R2.4). Returns to `serving` when it reappears (G3).
5. **Enumeration fails.** States kept, one log line per failure streak, retried next pass.
6. **Bad `listenAddrs` in file.** Entry or key dropped from the effective list, one log line, file kept until the next listen write (R2.5). Never widens a bind.
7. **Remote session or added listener calls an exposure route.** 403 `loopback-only` (R1.13, R4.4, R4.7).
8. **Host/Origin mismatch on an added listener.** 421 no body / 403 `bad-origin`, as loopback (R3.2, R3.3).
9. **Pairing token used on another listener.** `link-invalid`, same as an expired token (DD6).
10. **Loopback port unknown (0).** Added entries `bind-failed` (DD12).
11. **Connection cap or non-Tailscale pool full on an added listener.** New socket closed at accept, no response; Tailscale addresses keep 16 slots, loopback and CLI unaffected (DR4).
16. **Interface bind refused (DR5).** `if_nametoindex` fails or the kernel refuses `SO_BINDTODEVICE` (Linux before 5.7): state from `ui_state()` (`permission-denied` for `EPERM`), retried each pass.
12. **Slow or idle client on an added listener.** Request head not complete in 10 s, or 10 s idle between requests: connection closed (DR4).
13. **Range address on a non-Tailscale interface, or on none, at add.** `unencrypted-not-allowed` without the permission (RL15).
15. **Entry without the permission on a non-Tailscale interface at bind.** Not bound, running listener and connections closed, state `not-tailscale`, entry kept; pair answers `not-serving`; back to `serving` when a Tailscale-named interface holds it (RL15, R2.9).
14. **Not a secure context.** Plain `http` to an added address is not a secure context, so the web app SHALL NOT use secure-context-only APIs: no `crypto.randomUUID`, no unguarded `navigator.clipboard`. Ids come from `web/src/client/key.ts` (`crypto.getRandomValues`); copy buttons check `navigator.clipboard` and fall back to selecting the text.

## Testing Strategy

All Rust tests use `FakeNet` and loopback ephemeral ports (D6). No test sleeps for the 10 s period: `Running::listen_kick()` runs a pass.

### Unit Testing
- `engine::listen`: table over `check_add`/`check_remove`: every code, ordering, IPv6 canonical duplicate (`fd7a:115c:a1e0::1` vs `fd7a:115c:a1e0:0:0:0:0:1`), Tailscale range edges (`100.63.255.255`, `100.64.0.0`, `100.127.255.255`, `100.128.0.0`, `fd7a:115c:a1e0::`, `fd7a:115c:a1e1::`), each crossed with `on_tailscale` true and false (only range plus `on_tailscale` skips the permission, RL15); `tailscale_iface` table (`utun4`, `tailscale0`, `Tailscale` true; `en0`, `wg0`, `eth0`, empty false), v4-mapped refused, zone id and hostname `invalid-address`, 17th entry `too-many`.
- `settings.rs`: round trip with unknown keys; bad entry dropped, others kept; non-array key kept on another key's save; range entry without `allowUnencrypted` kept on load (R2.8); entry with `allowUnencrypted` kept as stored.
- `net.ts`: `tailscaleCandidate` true only for an exact match of a `tailscale: true` candidate; a typed range address with no candidate is false.
- `auth.rs`: `host_is`/`origin_is` tables per R3.6 (own Host ok; other configured address's Host on this listener 421; hostname; bare IPv6; wrong port; `https://` origin); `host_ok`/`origin_ok` tables unchanged; `SessionKind` row round trip and old-row compatibility; token `at` mismatch refused.
- `qr.rs`: encode the longest pairing URL (126 B, IPv6, port 65535); result is `Some`, row count equals `17 + 4v` for some version, and every row has that length (square).
- `netif.rs`: `OsNet::addrs` returns at least one loopback entry on the CI host (reads only, binds nothing). macOS `os_bind_iface_sets_ip_bound_if`: `OsNet::bind(127.0.0.1:0, Some("lo0"))` reads back `IP_BOUND_IF` equal to `if_nametoindex("lo0")`; an unknown name fails (DR5). Linux `os_bind_iface_sets_so_bindtodevice`: `OsNet::bind(127.0.0.1:0, Some("lo"))` reads back `SO_BINDTODEVICE` equal to `lo`, skipped when the kernel refuses it unprivileged (EPERM, before 5.7); an unknown name fails.

### Integration Testing
- `pernix-api` / `pernix-daemon` tests with `Opts::net = FakeNet`:
  - Add Tailscale address → `serving`; GET through `FakeNet::bound` with `Host: 100.101.102.103:<port>` serves SPA and `/healthz`; wrong Host 421.
  - Add LAN address without permission → `unencrypted-not-allowed`; with → serving; `settings.json` holds `allowUnencrypted`.
  - RL15 (`cgnat_on_other_interface_is_not_tailscale`): `100.100.1.2` on `en0` without permission → `unencrypted-not-allowed`, label has no `Tailscale`; a range address no interface holds → `unencrypted-not-allowed`; on `utun4` → added without permission, label `utun4 Tailscale`. Then drop `utun4`, restart → entry kept, `absent` (R2.8).
  - RL15 at bind time: (a) live move (`tailscale_entry_moved_off_tailscale_stops_serving`): `100.101.102.103` serving on `utun4` with an open SSE stream; move it to `en0`, kick → `not-tailscale`, listener and stream closed, entry still in `settings.json`, pair → `not-serving`; move it back to `utun4`, kick → `serving`. (b) restart with the address on `en0` (`restart_with_tailscale_entry_on_en0_never_binds`) → `not-tailscale`, nothing bound. (c) (`hand_edited_tailscale_entry_on_en0_never_binds`) hand-edited `listenAddrs` entry `100.100.1.2` without `allowUnencrypted` while `en0` holds it → kept on load, `not-tailscale`, nothing bound. The same address with `allowUnencrypted` on `en0` → `serving`.
  - DR4 non-Tailscale pool (`lan_addresses_share_one_cap_below_tailscale`), with small `Opts::listen_limits` (`conns` 4, `non_tailscale` 2): fill the pool across two LAN addresses, the next socket on each is closed unanswered, the Tailscale address still serves, loopback and CLI answer.
  - DR5 (`tailscale_bind_names_its_interface`): a Tailscale address is bound with `utun4`, a LAN address with none; the range address on `en0` with the permission binds with none, and after it moves to `utun4` a kick rebinds it with `utun4` and it serves.
  - DR5 index (`tailscale_rebinds_when_interface_index_changes`): a Tailscale address bound on `utun4` at index 7; a kick with the same index keeps the listener; index 9 rebinds it with `utun4` and it serves.
  - DR4 cap (`added_listeners_share_one_connection_cap`), with `Opts::listen_limits` small: fill the cap across two added listeners, the next socket is closed unanswered, loopback `/healthz` and a CLI request still answer; free one, the next connect serves.
  - DR4 timeout (`added_listener_closes_idle_and_slow_sockets`), with a short `header_read`: on an added listener a socket that sends nothing, one with a partial request head, and one idle after a keep-alive response are closed; an SSE stream and an idle loopback socket stay open.
  - Remove closes an open SSE stream on that address within one pass (R1.2).
  - Pairing from CLI and loopback session; token redeemed on the added listener yields a `Remote` session; that session can approve (parity) and gets `loopback-only` on add, remove, pair, revoke-all.
  - Remote cookie on loopback (review F2, `remote_session_on_loopback_is_loopback_only`): the same `Remote` session cookie sent to the loopback listener gets `loopback-only` on add, remove and pair, and `GET /api/settings/listen` answers `desk: false`. The refusal follows the session kind, not only the listener.
  - `FakeNet::set_ifaces` drop → kick → `absent`, other addresses still serve, loopback serves; restore → kick → `serving` (R2.3, R2.4, G3).
  - `fail_bind(AddrInUse)` → `addr-in-use` → clear → kick → `serving`.
  - Restart with stored list binds loopback then entries (R2.1); new `--ui-addr` port used (R2.7).
  - `settings.json` write failure (read-only data dir file) → nothing bound (R1.10).
  - Agent caller → `human-only` (R1.8).
  - Logs, `Debug` and `/api/system` contain no token or session id (R4.9): existing redaction test extended with a pairing token.
- CLI: `settings listen` text and `--json`, `add`/`remove` refusal printing and exit 10, `open --addr` prints URL and spawns no browser, against the in-process daemon with `FakeNet`.
- Existing idle-alloc and route-parity tests stay green.

### End-to-End Testing
- Headless Playwright, `web/e2e/fake` only.
- `web/e2e/listen.spec.ts` (desktop and mobile projects): add from picker (Tailscale, no warning), custom LAN address (warning, Add disabled until ticked), CGNAT candidate `en5 100.100.1.2` and a typed range address that is not a candidate (warning), typed address equal to the Tailscale candidate (no warning), refusal inline, remove, state text for `absent` and `not-tailscale`, pair panel shows link and QR, read-only card when `desk: false`.
- `web/e2e/remote.spec.ts`: context with `viewport 390×844`, `proxy.server = fake.proxy`, base `fake.addedUrl("100.101.102.103")`, `launchOptions.proxy.server = "per-context"` for Windows. Flow: `/open#t=<token>` lands a session and shows the board (R8.2); board, item page, Needs you, approve action, `/settings` (read-only network card) render with `document.documentElement.scrollWidth <= innerWidth` and the primary action works (R8.1).
- `web/e2e/axe.spec.ts`: `/settings` with the network card open (entries, warning, pair panel) at desktop and 390×844 (R6.9).
- `system.spec.ts`: listen list on System page, no controls.
- `remote.spec.ts` runs over plain `http` to the added address, so it also proves no secure-context-only API is reached (Error Handling 14): approve, which needs an idempotency key, works there.
- Manual, once at acceptance: human scans a pairing QR with the phone camera (the only check against a real decoder).

## Task boundaries (for tasks.md)

Each lands green alone. Web tasks: RL7 (web-nav is merged; foreman confirms start).

1. **T1 model + engine:** wire types, `RuleError::Listen`, `Action::SetListenAddrs`, `DaemonInfo.listen`, `engine::listen`, settings key, Core methods, generated `web/src/api/*.ts` (8 new) + `text/rules.ts` cases. Touches web only for generated types and two text cases.
2. **T2 QR encoder:** folded into T3 (now a dependency line and a ~15-line wrapper). Number kept so T3-T6 stay stable.
3. **T3 API:** `qrcodegen` workspace dep and `qr.rs` with its test, `windows-sys` features (DR2), `netif.rs` (Net, OsNet, FakeNet), `added.rs`, `ConnInfo.added`, `spawn_conn` shutdown, `gate_check`, `SessionKind`, token binding, `Desk`, four routes, `/api/system`, start/stop wiring, daemon tests. Needs T1.
4. **T4 CLI:** `settings listen`, `open --addr`, output shape, tests. Needs T3.
5. **T5 Web UI + fake:** `client/listen.ts`, `net.ts`, `Network.tsx`, `Qr.tsx`, SettingsPage/SystemPage, fake routes and fixtures, `listen.spec.ts`, `system.spec.ts`, axe. Needs T1 (types). Can run parallel with T3.
6. **T6 Remote mobile e2e:** fake added-address proxy path, `remote.spec.ts`. Needs T5.

## Open questions

1. [x] **QD1. QR encoder.** Chosen: O2 (DR1). RL12 leaves the choice; a dependency needs a foreman ask.
   - O1. Hand-written Rust `pernix-api/src/qr.rs`: byte mode, ECC L, v1-6, ~300 lines, no dependency. Tests: ISO RS vector, format table, round-trip reader, one manual phone scan.
   - O2. Crate `qrcodegen` (Project Nayuki): MIT, no dependencies, single source file (~1.2 k lines), full spec. Download size and exact version unverified here (no registry access in this worktree); the foreman's ask would confirm.
   - O3. A JS encoder in the web lazy chunk: new pnpm dependency, adds to measured chunk budgets.
   - **Recommend O1.** Input is bounded (≤ 126 B URL), so the encoder needs a small subset of the spec. No new dependency, no web bytes.
2. [x] **QD2. Windows interface enumeration.** Chosen: O1 (DR2). `GetAdaptersAddresses` needs `windows-sys` features `Win32_NetworkManagement_IpHelper` and `Win32_Networking_WinSock` (same crate, same version, new features).
   - O1. Add the two features. Windows gets candidates and `absent` detection like unix.
   - O2. No new features. Windows `OsNet::addrs` returns `Unsupported`: no candidates (custom field only), presence inferred from bind (`WSAEADDRNOTAVAIL` → `absent`), and a vanished serving address is not detected until the socket errors.
   - **Recommend O1.** Windows is a release target and in CI; O2 breaks R2.4 there.
3. [x] **QD3. Pairing token bound to its address (DD6).** Chosen: O1 (DR3). Tightens RL12; listed because it changes the security posture.
   - O1. Bind: a token redeems only on the listener it was minted for; `pernix open` tokens only on loopback.
   - O2. Any token redeems on any listener (today's pool as is).
   - **Recommend O1.** A loopback link leaked to a phone cannot create a remote session, and a pairing link cannot create a desk session. Cost: one field per token.

## Links

- Requirements: [requirements.md](./requirements.md)
- Related specs: `docs/specs/2026-12-10-web-nav` (`/settings` split, RL1, RL7)
- Code: `crates/pernix-api/src/{listen,auth,routes,lib,headers}.rs`, `crates/pernix-engine/src/settings.rs`, `web/src/system/SettingsPage.tsx`, `web/e2e/fake/server.ts`
