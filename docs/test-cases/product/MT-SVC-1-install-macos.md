# MT-SVC-1 Install the launchd user agent (macOS)

- **ID:** MT-SVC-1
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it. It loads a real launchd agent and can raise a Background Items notice.
- **Spec:** docs/specs/2026-11-23-service (requirements R1, R2, R4, R14; design.md "Manual test plan").
- **Automated coverage:** fake manager only: `crates/pernix-daemon/tests/svc_install.rs`, `crates/pernix-svc/src/swap.rs` unit tests, plist golden `crates/pernix-svc/tests/golden/launchd.plist`.

## Preconditions

1. A plain Terminal.app or iTerm window (not an Orca terminal, not an IDE terminal).
2. The working directory is the root of a Pernix checkout.
3. No Pernix service installed and no `pernixd` running: `pgrep -x pernixd` prints nothing.
4. The live build, made by hand for the manual cases only (no automated test or CI step builds it; CI only runs a compile-only clippy with this variable):

   ```sh
   export PATH="$HOME/.cargo/bin:$PATH"
   PERNIX_LIVE_SVC=1 cargo build --release -p pernix-cli -p pernix-daemon
   P=target/release/pernix
   ```

## Steps

1. Check the start state.

   ```sh
   $P daemon status; echo "exit $?"
   ```

   Expected (exit 3):

   ```
   pernixd not reachable at $HOME/.pernix/run/pernixd.sock
   service   not installed
   binaries  $HOME/.local/bin · cli 0.0.1
   data      $HOME/.pernix · log $HOME/.pernix/logs/pernixd.log · socket $HOME/.pernix/run/pernixd.sock
   next: pernix daemon install
   exit 3
   ```

   Undo: none (read only).

2. Install.

   ```sh
   $P daemon install --from target/release; echo "exit $?"
   ```

   Expected (exit 0):

   ```
   binaries: installed 0.0.1 to $HOME/.local/bin
   definition: written $HOME/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist
   registration: launchd loaded, enabled
   daemon: running pid <n> boot <16 hex digits>
   open the board: pernix open
   exit 0
   ```

   Exactly one Background Items notice naming pernixd appears (RK3: it may arrive at the first upgrade, MT-SVC-4, instead).

   Undo: `$HOME/.local/bin/pernix daemon uninstall`.

3. Check launchd.

   ```sh
   launchctl print gui/$(id -u)/io.github.pernix-labs.pernixd | grep -E 'state =|pid ='
   ```

   Expected: `state = running` and `pid = <n>`, the same `<n>` as step 2.

   Undo: none (read only).

4. Check the plist.

   ```sh
   plutil -lint $HOME/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist
   stat -f '%Lp' $HOME/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist
   ```

   Expected: `...: OK`, then `644`.

   Undo: none (read only).

## Undo (whole case)

```sh
$HOME/.local/bin/pernix daemon uninstall
```

If `pernix` is broken:

```sh
launchctl bootout gui/$(id -u)/io.github.pernix-labs.pernixd
rm $HOME/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist $HOME/.local/bin/pernix $HOME/.local/bin/pernixd
```

## Record

Paste the step outputs into `docs/specs/2026-11-23-service/journal.md` under a "MT-SVC-1" heading with the date and macOS version. Replace user names and home paths with `$HOME` before pasting.
