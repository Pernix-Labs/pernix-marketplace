# MT-SVC-2 Service status

- **ID:** MT-SVC-2
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-23-service (requirements R7, R12; design.md "Status (R7)", "Manual test plan").
- **Automated coverage:** fake manager only: `crates/pernix-daemon/tests/svc_ops.rs`, `crates/pernix-daemon/tests/system.rs`.

## Preconditions

1. MT-SVC-1 passed; the service is installed and running.
2. A plain Terminal.app or iTerm window.

## Steps

1. Human status.

   ```sh
   $HOME/.local/bin/pernix daemon status; echo "exit $?"
   ```

   Expected (exit 0):

   ```
   pernixd   0.0.1 · protocol 10 · pid <n> · boot <16 hex digits> · ui ok
   service   launchd io.github.pernix-labs.pernixd · enabled · running pid <n>
             definition $HOME/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist
   binaries  $HOME/.local/bin · installed 0.0.1 · cli 0.0.1
   data      $HOME/.pernix · log $HOME/.pernix/logs/pernixd.log · socket $HOME/.pernix/run/pernixd.sock
   exit 0
   ```

   No `next:` line and no `interrupted install` line.

   Undo: none (read only).

2. JSON status.

   ```sh
   $HOME/.local/bin/pernix daemon status --json
   ```

   Expected: one JSON line with `"health"` (`"app":"pernix"`, `"protocol":10`), `"service"` (`"manager":"launchd"`, `"enabled":true`, `"crashRestart":true`, `"running":<n>`), `"next":null`.

   Undo: none (read only).

3. System status.

   ```sh
   $HOME/.local/bin/pernix system | head -1
   ```

   Expected: the `daemon` line contains `Starts at login: Yes · launchd`.

   Undo: none (read only).

## Record

Paste the outputs into `docs/specs/2026-11-23-service/journal.md` under a "MT-SVC-2" heading with the date. Replace user names and home paths with `$HOME` before pasting.
