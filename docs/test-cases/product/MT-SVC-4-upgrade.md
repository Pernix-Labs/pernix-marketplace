# MT-SVC-4 Upgrade by binary swap, no new notice

- **ID:** MT-SVC-4
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-23-service (requirements R4; design.md "Install and swap", "Manual test plan").
- **Automated coverage:** fake manager only: `crates/pernix-svc/src/swap.rs` unit tests (`rollback_*`, `binary_always_present`), `crates/pernix-daemon/tests/svc_install.rs`.

## Preconditions

1. MT-SVC-1 passed; the service is running.
2. A plain Terminal.app or iTerm window at the root of the Pernix checkout, `P=target/release/pernix`.
3. Note the current boot: `$HOME/.local/bin/pernix daemon status | head -1`.

## Steps

1. Build different bytes of the same version. The release profile strips symbols, so a plain rebuild can be byte-equal and install would print `unchanged`; a different codegen-unit count always changes the bytes.

   ```sh
   CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 PERNIX_LIVE_SVC=1 cargo build --release -p pernix-cli -p pernix-daemon
   ```

   Expected: build finishes, exit 0.

   Undo: step 4.

2. Install over the running service.

   ```sh
   $P daemon install --from target/release; echo "exit $?"
   ```

   Expected (exit 0):

   ```
   binaries: replaced 0.0.1 with 0.0.1 in $HOME/.local/bin
   definition: unchanged
   registration: launchd loaded, enabled
   daemon: running pid <n> boot <16 hex digits>
   open the board: pernix open
   exit 0
   ```

   The boot differs from the noted one. No new Background Items notice appears.

   Undo: step 4.

3. Check no backup is left, then repeat the install.

   ```sh
   ls $HOME/.local/bin/pernixd.old
   $P daemon install --from target/release; echo "exit $?"
   ```

   Expected: `ls` reports `No such file or directory`. The second install prints `unchanged`, `daemon: running pid <n> boot <hex>` (same pid and boot as step 2), `open the board: pernix open`, `exit 0`.

   Undo: step 4.

4. Return to the standard live build.

   ```sh
   PERNIX_LIVE_SVC=1 cargo build --release -p pernix-cli -p pernix-daemon
   $P daemon install --from target/release
   ```

   Expected: `binaries: replaced 0.0.1 with 0.0.1 in $HOME/.local/bin` and a running daemon line.

   Undo: `$HOME/.local/bin/pernix daemon uninstall`, then MT-SVC-1.

## Record

Paste the outputs into `docs/specs/2026-11-23-service/journal.md` under a "MT-SVC-4" heading with the date, and state whether any Background Items notice appeared. Replace user names and home paths with `$HOME` before pasting.
