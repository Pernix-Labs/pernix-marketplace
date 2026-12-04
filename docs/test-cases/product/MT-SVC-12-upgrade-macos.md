# MT-SVC-12 macOS upgrade from the previous release through the plugin bootstrap

- **ID:** MT-SVC-12
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-23-service (requirements R4, R6.3; design.md "Install and swap"), docs/specs/2026-11-26-release-bootstrap. Report 2026-12-04: the 0.0.1 to 0.0.2 upgrade failed at register with `Bootstrap failed: 5: Input/output error`.
- **Automated coverage:** fake manager only: `crates/pernix-svc/src/swap.rs` (`launchd_upgrade_waits_for_unload`, `launchd_unload_timeout_keeps_old`), `crates/pernix-svc/src/stop.rs` (`launchd_restart_waits_for_unload`), `crates/pernix-svc/src/fake.rs` (`launchd_disable_and_async_unload`), `crates/pernix-daemon/tests/svc_install.rs` (`upgrade_waits_for_launchd_unload`, macOS only). No test runs the real `launchctl`.

The new `pernix` runs the install, so the fix applies to an upgrade *to* a release that contains it. `P.Q.R` below is the installed previous release, `X.Y.Z` the new one.

## Preconditions

1. A plain Terminal.app or iTerm window on the Mac, at the root of a Pernix checkout of `main` after the "pin release vX.Y.Z" commit merged.
2. Pernix `P.Q.R` installed through the plugin bootstrap and running under launchd in the real `$HOME`.

## Read-only checks

Run these first; they change nothing.

```sh
$HOME/.local/bin/pernixd --version
grep '^version' src/pernix/bin/manifest.txt
launchctl print gui/$(id -u)/io.github.pernix-labs.pernixd | grep -E 'state =|runs ='
launchctl print-disabled gui/$(id -u) | grep pernixd
$HOME/.local/bin/pernix daemon status | head -1
```

Expected: `pernixd P.Q.R`; `version X.Y.Z`; `state = running` and a `runs =` line; `"io.github.pernix-labs.pernixd" => enabled`; a running line with a pid and a boot. Note the pid, the boot and the `runs` count. Stop here if any line differs.

## Steps

1. Upgrade through the bootstrap.

   ```sh
   sh src/pernix/bin/pernix-bootstrap; echo "exit $?"
   ```

   Expected: `pernix: installed X.Y.Z` (with `; add ~/.local/bin to PATH` when it is not on `PATH`), `exit 0`. The run takes at most about 15 s.

   On failure, record the line in full. `install failed (exit 5): install failed at register: register failed: launchd label io.github.pernix-labs.pernixd still loaded 10000 ms after bootout; left it as it is` means launchd never removed the old job; any other `Bootstrap failed: 5` line means the fix did not reach the cause. Then run the read-only checks again and record them.

   Undo: step 4.

2. Check the new daemon.

   ```sh
   $HOME/.local/bin/pernixd --version
   grep '"version"' $HOME/.pernix/service.json
   launchctl print gui/$(id -u)/io.github.pernix-labs.pernixd | grep -E 'state =|runs ='
   launchctl print-disabled gui/$(id -u) | grep pernixd
   $HOME/.local/bin/pernix daemon status | head -1
   ls $HOME/.local/bin/pernixd.old
   ```

   Expected: `pernixd X.Y.Z`; `"version": "X.Y.Z"`; `state = running`; `=> enabled`; a running line whose pid and boot differ from the noted ones; `ls` reports `No such file or directory`.

   Undo: step 4.

3. Run the bootstrap again.

   ```sh
   sh src/pernix/bin/pernix-bootstrap; echo "exit $?"
   ```

   Expected: no output line, `exit 0` (up to date); `pernix daemon status | head -1` shows the same pid and boot as step 2.

   Undo: step 4.

4. Return to `P.Q.R`. The bootstrap never downgrades, so install the previous release's binaries with its own `pernix`. `T` is the Rust target of this Mac (`aarch64-apple-darwin` on Apple silicon).

   ```sh
   D=$(mktemp -d); T=aarch64-apple-darwin
   for n in pernix pernixd; do
     curl -fsSL -o "$D/$n" "https://github.com/Pernix-Labs/pernix-marketplace/releases/download/vP.Q.R/$n-P.Q.R-$T"
   done
   chmod 0755 "$D/pernix" "$D/pernixd"
   "$D/pernix" daemon install --from "$D"; echo "exit $?"
   rm -rf "$D"
   ```

   Expected: `binaries: replaced X.Y.Z with P.Q.R in $HOME/.local/bin`, a `daemon: running` line, `exit 0`. If `P.Q.R` predates this fix, it can fail the same way the report did; then run `$HOME/.local/bin/pernix daemon uninstall` and install `P.Q.R` fresh with that release's bootstrap.

## Record

Paste the read-only checks and each step's command, exit status and output into `docs/specs/2026-11-23-service/journal.md` under an "MT-SVC-12" heading with the date, `P.Q.R`, `X.Y.Z` and the macOS version. Replace user names and home paths with `$HOME` before pasting.
