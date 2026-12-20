# Listen addresses

How `pernixd` serves the web UI on network addresses beyond loopback, so a phone reaches it over Wi-Fi or Tailscale. The loopback UI listener (`127.0.0.1:<port>`, `bind_ui`) and the CLI socket are unchanged and always on. A second, dynamic set of TCP listeners binds each configured address on the loopback listener's port and serves the same router. A fresh install has no added address.

Spec: [2026-12-10-listen-addresses](../specs/2026-12-10-listen-addresses/requirements.md) (RL8-RL15, design DR1-DR5).

## Components

| Component | Where | Role |
|---|---|---|
| Validation | `crates/pernix-engine/src/listen.rs` | The one validation function for CLI and UI. `check_add` order: `localhost` and loopback `already-on`, parse (`IpAddr::from_str`, so hostnames, zone ids, ports, brackets are `invalid-address`), `refused` (unspecified, multicast, broadcast, `fe80::/10`, v4-mapped/compatible v6), `duplicate`, `too-many` (`MAX` 16), `unencrypted-not-allowed`. `check_remove`: `loopback-fixed`, `not-configured`. `is_tailscale(ip)`: in `100.64.0.0/10` or `fd7a:115c:a1e0::/48`. `tailscale_iface(name)`: `utun*`, or `tailscale*` in any case (covers Windows `Tailscale`). `check_add(text, allow, on_tailscale, have)` exempts an address from the permission only when both hold (RL15). The API decides `on_tailscale` at add time from a fresh `Net::addrs` (`Listen::on_tailscale`); the listener set repeats the interface test at every bind (RL15). |
| Stored list | `crates/pernix-engine/src/settings.rs`, `crates/pernix-engine/src/core.rs` | `settings.json` key `listenAddrs` (`[{"addr":"100.101.102.103"},{"addr":"192.168.1.20","allowUnencrypted":true}]`). Each entry parsed alone; a bad entry is dropped from the effective list with one log line, the file is kept until the next listen write. Load never checks interfaces: an entry without `allowUnencrypted` gets the range-only check, one with it is kept as stored, so an entry is never dropped because its interface is down. `Core::add_listen_addr` / `remove_listen_addr`: human only (`Action::SetListenAddrs`), validate, save, one log line. A failed save binds or closes nothing. |
| Net seam | `crates/pernix-api/src/netif.rs` | `Net` trait: `addrs` (interface enumeration), `bind(addr, iface)` and `index(name)` (interface index, 0 = unknown; `if_nametoindex` on unix, 0 on Windows). A Tailscale address binds to its interface (DR5): macOS `IP_BOUND_IF` / `IPV6_BOUND_IF` via `if_nametoindex`, Linux `SO_BINDTODEVICE` (unprivileged since 5.7, older kernels show `permission-denied`), Windows unbound. `OsNet`: `getifaddrs` on unix, `GetAdaptersAddresses` on Windows (adapter `FriendlyName`; `windows-sys` features `IpHelper`, `Ndis`, `WinSock`). `FakeNet` (tests): scripted interfaces and bind failures, binds `127.0.0.1:0` for any address and records the interface asked for (`bound_iface`); `set_index` scripts `index`. `Opts::net`. |
| Listener set | `crates/pernix-api/src/added.rs` | `Listen` in `App.listen`. `sync` diffs the stored list against its slots and runs one pass. A pass is the only code that binds or unbinds: enumerate, close addresses gone from every interface (`absent`), bind present non-serving ones. Before binding, `place()` leaves an entry without `allowUnencrypted` unbound as `not-tailscale` when the interface holding it is not Tailscale-named, closing any running listener and its connections; the entry stays and binds again once a Tailscale-named interface holds it (RL15). Bind errors map through `ui_state()` to `addr-in-use`, `permission-denied`, `bind-failed`. Poll every `EVERY` (10 s, `Opts::listen_every`) only while the list is non-empty. Closing aborts accept and signals `spawn_conn` to drop open connections and SSE streams. Added listeners only (DR4): one semaphore of 64 connections shared by all of them, since 16 listeners at 64 each would pass macOS's default 256 file-descriptor soft limit, plus one pool of 48 shared by every non-Tailscale address, so 16 slots always stay for Tailscale addresses (`listen::Limits`, `Opts::listen_limits`); a socket accepted when either applicable pool is full is dropped unanswered. Pool and interface bind are fixed at bind time: a pass rebinds when the interface label, kind or index changes, closing the listener and binding again. The index is followed only for a Tailscale address, because a Tailscale restart recreates `utunN` under a new index with the same name and address, leaving the old interface bind dead. Until that pass, up to 10 s, the old bind and pool stay (accepted, DR5). Added connections use `TokioTimer` with a 10 s `header_read_timeout`, which hyper also arms while waiting for the next keep-alive request, so it is the idle timeout too. An SSE stream holds a permit and is not idle-closed. `Running::listen_kick` / `listen_view` are test hooks. |
| Connection info | `crates/pernix-api/src/listen.rs` | `ConnInfo.added: Option<IpAddr>`, `None` for loopback and CLI. Added connections keep `Listener::Ui`, so every UI-only route works on them. |
| Host/Origin | `crates/pernix-api/src/auth.rs`, `gate_check` in `crates/pernix-api/src/routes.rs` | Loopback keeps `host_ok` / `origin_ok`. An added listener uses `host_is` / `origin_is`: `Host` exactly `<ip>:<port>` of that listener (IPv6 as `[ip]:port`), compared as parsed `IpAddr`; a mutating request needs `Origin` absent or `http://` plus that host. Hostnames never pass (DNS-rebinding defence). 421 / 403 `bad-origin` as on loopback. |
| Sessions | `crates/pernix-api/src/auth.rs` | `SessionKind { Loopback, Remote }`. `POST /api/session` on an added listener creates `Remote`. `<data>/sessions` row `<hash> <day>` (loopback) or `<hash> <day> r` (remote); an older daemon drops `r` rows. Cookie unchanged, no `Secure`. |
| Pairing tokens | `crates/pernix-api/src/auth.rs` | `OpenTokens::issue` / `redeem` take `at: Option<IpAddr>`. A pairing token redeems only on the listener of its address; a `pernix open` token (`None`) only on loopback. A mismatch is `link-invalid`. |
| `Desk` extractor | `crates/pernix-api/src/routes.rs` | Exposure-changing routes refuse `loopback-only` (403) on an added listener or for a `Remote` session. Order: gate, session, loopback-only, human-only, validation. `DELETE /api/session` (revoke all) on an added listener refuses `loopback-only` before its CLI-only 404. |
| QR | `crates/pernix-api/src/qr.rs` | `encode(text)` over the `qrcodegen` crate: module rows, `'1'` = dark, no quiet zone. |
| CLI | `crates/pernix-cli/src/{cli,forms,build,out}.rs` | `pernix settings listen [--json]`, `settings listen add <addr> [--allow-unencrypted]`, `settings listen remove <addr>`, `pernix open --addr <addr>` (prints the pairing URL, no browser). No client-side validation; refusals print `rule: <message>`, exit 10. |
| Web | `web/src/system/{Network,Qr}.tsx`, `web/src/system/net.ts`, `web/src/client/listen.ts` | "Network access" group on `/settings`, one row per address: loopback row first, then each entry with network name, address and port, "Not encrypted" and state text. Desk rows have "Pair a device" (link, QR, 60 s, under that address) and "Remove", which asks first in the app's confirmation. The add form (candidate picker or custom address, unencrypted warning and per-address checkbox) opens behind "Add an address" and closes on Add, Cancel or Escape. Read-only rows and a lock line when `ListenView.desk` is false. `/system` shows a read-only "Listening on" list from `DaemonInfo.listen`. Lazy chunk only. |

## Routes

| Method | Path | Access | Body / query | 200 |
|---|---|---|---|---|
| GET | `/api/settings/listen` | both listeners, any session | — | `ListenView` |
| POST | `/api/settings/listen` | `Desk`, human | `AddListenAddr` | `ListenView` |
| DELETE | `/api/settings/listen` | `Desk`, human | `?addr=<ip>` | `ListenView` |
| POST | `/api/settings/listen/pair` | `Desk`, human | `PairRequest` | `PairLink` |

Pair requires a configured, `serving` address, else `not-serving` (`not-tailscale` included). URL `http://<ip>:<port>/open#t=<token>`, IPv6 bracketed. `ListenView.desk` = the request may change exposure. `/api/system` `DaemonInfo.listen` lists entries (additive, no `PROTOCOL` change). Every other `/api` route on an added listener needs a session through the unchanged `Who` path; `/healthz`, `POST /api/session` and the SPA stay unauthenticated.

Refusals ride `RuleError::Listen { code: ListenRefusal }`, so CLI and UI show the same `Display` text: `already-on`, `loopback-fixed`, `invalid-address`, `address-not-allowed`, `duplicate`, `too-many`, `unencrypted-not-allowed`, `loopback-only`, `not-serving`, `not-configured`.

## Address states

```mermaid
stateDiagram-v2
  [*] --> absent: not on any interface
  [*] --> serving: bind ok
  [*] --> addr_in_use
  [*] --> permission_denied
  [*] --> bind_failed
  [*] --> not_tailscale: no permission, held by a non-Tailscale interface
  serving --> absent: pass, address gone (listener and connections closed)
  serving --> not_tailscale: pass, moved to a non-Tailscale interface (listener and connections closed)
  not_tailscale --> serving: pass, back on a Tailscale-named interface, bind ok
  not_tailscale --> absent: pass, address gone
  absent --> serving: pass, address back, bind ok
  addr_in_use --> serving: pass retry
  permission_denied --> serving: pass retry
  bind_failed --> serving: pass retry
```

At start the stored list binds after loopback and before ready. An add or remove applies within one pass. Enumeration failure keeps states and logs once per streak. A loopback port of 0 leaves entries `bind-failed`; they never bind a random port.

## Security posture

- Plain HTTP on every added address, no TLS (RL14). Tailscale addresses are added directly (the tunnel encrypts). Tailscale means in the range AND on a Tailscale-named interface at add time, because `100.64.0.0/10` is also ISP and hotspot CGNAT (RL15). The interface test repeats at every bind: an entry without `allowUnencrypted` on a non-Tailscale interface does not serve (`not-tailscale`), whether it moved, the daemon restarted, or `settings.json` was edited by hand. The web shows the warning for a typed address unless it equals a candidate the daemon marks Tailscale. Any other address needs an explicit per-address `allowUnencrypted`, stored with the entry, after the UI warning or `--allow-unencrypted`.
- A phone gets in only by a one-use, 60 s pairing link or QR minted from the desk (CLI or a loopback session) and bound to that address.
- Remote sessions have full parity except changing addresses, minting pairing links and revoke-all (RL13). Revoke-all clears remote sessions too.
- An unauthenticated client on an added address cannot exhaust file descriptors or starve loopback and the CLI socket, and LAN clients together cannot take the 16 connections kept for Tailscale addresses (DR4). A Tailscale listener is bound to its interface, so a LAN peer routing `100.x` through `en0` cannot reach it, except on Windows (DR5).
- A remote session cookie sent to loopback is still refused exposure changes (`loopback-only`, `desk: false`).
- Logs, `Debug` and `/api/system` carry no token or session id (`PairLink` is redacted).
- The web app works outside a secure context: `web/src/client/key.ts` `newKey` replaces `crypto.randomUUID` for idempotency keys, and clipboard copies are guarded.

## Tests

Rust tests use `FakeNet` and loopback ephemeral ports only; no test binds a non-loopback address. `crates/pernix-daemon/tests/listen.rs` (states, Host/Origin, pairing, remote parity and refusals, restart, write failure; `added_listeners_share_one_connection_cap`, `added_listener_closes_idle_and_slow_sockets`, `remote_session_on_loopback_is_loopback_only`, `cgnat_on_other_interface_is_not_tailscale`, `tailscale_entry_moved_off_tailscale_stops_serving`, `restart_with_tailscale_entry_on_en0_never_binds`, `hand_edited_tailscale_entry_on_en0_never_binds`, `lan_addresses_share_one_cap_below_tailscale`, `tailscale_bind_names_its_interface`, `tailscale_rebinds_when_interface_index_changes`; unit `os_bind_iface_sets_ip_bound_if` (macOS) and `os_bind_iface_sets_so_bindtodevice` (Linux) in `crates/pernix-api/src/netif.rs`), `crates/pernix-engine/tests/settings.rs`, `crates/pernix-cli/tests/settings.rs`. Web: `web/e2e/listen.spec.ts`, `web/e2e/remote.spec.ts` (phone viewport through a proxy to the fake daemon with a real added-address `Host`), `web/e2e/axe.spec.ts`, `web/e2e/system.spec.ts`. A real phone QR scan is a manual acceptance check.
