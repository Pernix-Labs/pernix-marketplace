# MT-SVC-8 Clean uninstall (macOS)

- **ID:** MT-SVC-8
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-23-service (requirements R5, Q4 = a; design.md "Uninstall and purge", "Manual test plan").
- **Automated coverage:** fake manager only: `crates/pernix-daemon/tests/svc_uninstall.rs`, `crates/pernix-svc/src/purge.rs` unit tests.

## Preconditions

1. MT-SVC-1 passed; the service is installed.
2. A plain Terminal.app or iTerm window at the root of the Pernix checkout, `P=target/release/pernix`.

## Steps

1. Uninstall.

   ```sh
   $HOME/.local/bin/pernix daemon uninstall; echo "exit $?"
   ```

   Expected (exit 0): `stopped` (or `stopped by the service manager`), `unregistered launchd io.github.pernix-labs.pernixd`, then one `removed <path>` line per removed path (the plist, `$HOME/.local/bin/pernixd`, `$HOME/.local/bin/pernix`, `$HOME/.pernix/logs`, `$HOME/.pernix/run`, `$HOME/.pernix/service.json`, ...), then `marker: wrote $HOME/.pernix/uninstalled (the plugin will not reinstall; run pernix daemon install to undo)`, then `exit 0`.

   Undo: MT-SVC-1.

2. Check nothing is left.

   ```sh
   ls $HOME/Library/LaunchAgents | grep pernix
   launchctl print gui/$(id -u)/io.github.pernix-labs.pernixd
   ls $HOME/.local/bin/pernix*
   ls $HOME/.pernix
   ```

   Expected: no output; `Could not find service ...`; `no matches found` / `No such file or directory`; the data dir still holds tokens and sessions (`cli.token`, `session.key`, `sessions`, ...) still holds `install.lock` and the uninstall marker `uninstalled`, and has no `logs`, `run`, `service`, `service.json`, `install.lock.json`.

   Undo: none (read only).

3. Uninstall again.

   ```sh
   $P daemon uninstall; echo "exit $?"
   ```

   Expected: `nothing to uninstall`, then `marker: wrote $HOME/.pernix/uninstalled (the plugin will not reinstall; run pernix daemon install to undo)` (the marker is rewritten), `exit 0`.

   Undo: none.

## Record

Paste the outputs into `docs/specs/2026-11-23-service/journal.md` under a "MT-SVC-8" heading with the date. Replace user names and home paths with `$HOME` before pasting.
