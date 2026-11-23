# MT-SVC-5 Stop persists across logins

- **ID:** MT-SVC-5
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it. It needs a logout and login.
- **Spec:** docs/specs/2026-11-23-service (requirements R6, Q2 = a; design.md "Stop, start, restart", "Manual test plan").
- **Automated coverage:** fake manager only: `crates/pernix-daemon/tests/svc_ops.rs` (`daemon_stop_disables_before_stop_request`), `crates/pernix-svc/src/stop.rs` (`disable_before_request_stop`).

## Preconditions

1. MT-SVC-1 passed; the service is running.
2. A plain Terminal.app or iTerm window.

## Steps

1. Stop.

   ```sh
   $HOME/.local/bin/pernix daemon stop; echo "exit $?"
   launchctl print-disabled gui/$(id -u) | grep pernixd
   grep 'stop requested' $HOME/.pernix/logs/pernixd.log | tail -1
   ```

   Expected: `stopped (disabled)`, `exit 0`; `"io.github.pernix-labs.pernixd" => disabled`; a log line ending `pernixd: stop requested by human (cli-human)`.

   Undo: `$HOME/.local/bin/pernix daemon start`.

2. Log out of macOS, log in, open a plain terminal and check.

   ```sh
   $HOME/.local/bin/pernix daemon status; echo "exit $?"
   ```

   Expected (exit 3): first line `pernixd not reachable at $HOME/.pernix/run/pernixd.sock`, service line `service   launchd io.github.pernix-labs.pernixd · disabled · not loaded` (or `loaded, not running`), last line `next: pernix daemon start`, then `exit 3`.

   Undo: step 3.

3. Start.

   ```sh
   $HOME/.local/bin/pernix daemon start; echo "exit $?"
   ```

   Expected: `daemon: running pid <n> boot <16 hex digits>`, `exit 0`; `launchctl print-disabled gui/$(id -u) | grep pernixd` shows `=> enabled`.

   Undo: none (service back to the MT-SVC-1 state).

## Record

Paste the outputs into `docs/specs/2026-11-23-service/journal.md` under a "MT-SVC-5" heading with the date. Replace user names and home paths with `$HOME` before pasting.
