# MT-SVC-10 Install the systemd user unit (Linux)

- **ID:** MT-SVC-10
- **Kind:** manual product case, **human only, never run by an agent**, on a human-owned Linux machine with a `systemd --user` manager. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-23-service (requirements R2, R5; design.md "Definitions", "Manual test plan").
- **Automated coverage:** unit golden `crates/pernix-svc/tests/golden/pernixd.service`; fake manager tests in the ubuntu:24.04 container (non-root).

## Preconditions

1. A desktop or SSH login session with a user manager (`systemctl --user status` answers); no Pernix unit installed.
2. The live build at the checkout root:

   ```sh
   export PATH="$HOME/.cargo/bin:$PATH"
   PERNIX_LIVE_SVC=1 cargo build --release -p pernix-cli -p pernix-daemon
   P=target/release/pernix
   ```

## Steps

1. Install.

   ```sh
   $P daemon install --from target/release; echo "exit $?"
   ```

   Expected (exit 0):

   ```
   binaries: installed 0.0.1 to $HOME/.local/bin
   definition: written $HOME/.config/systemd/user/pernixd.service
   registration: systemd loaded, enabled
   daemon: running pid <n> boot <16 hex digits>
   open the board: pernix open
   exit 0
   ```

   Undo: `$HOME/.local/bin/pernix daemon uninstall`.

2. Check systemd and status.

   ```sh
   systemctl --user status pernixd
   $HOME/.local/bin/pernix daemon status; echo "exit $?"
   ```

   Expected: `active (running)` with main pid `<n>`; status service line `service   systemd pernixd.service · enabled · running pid <n>`, `exit 0`.

   Undo: none (read only).

## Undo (whole case)

```sh
$HOME/.local/bin/pernix daemon uninstall
```

If `pernix` is broken:

```sh
systemctl --user disable --now pernixd
rm $HOME/.config/systemd/user/pernixd.service $HOME/.local/bin/pernix $HOME/.local/bin/pernixd
systemctl --user daemon-reload
```

## Record

Paste the outputs into `docs/specs/2026-11-23-service/journal.md` under a "MT-SVC-10" heading with the date and distribution. Replace user names and home paths with `$HOME` before pasting.
