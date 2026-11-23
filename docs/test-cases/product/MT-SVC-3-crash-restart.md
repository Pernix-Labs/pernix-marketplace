# MT-SVC-3 launchd restarts a crashed daemon

- **ID:** MT-SVC-3
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-23-service (requirements R2, R8, R9; design.md "Definitions", "Manual test plan").
- **Automated coverage:** plist golden (`KeepAlive {SuccessfulExit false}`, `ThrottleInterval 60`); `crates/pernix-daemon/tests/instance.rs` (lock free after SIGKILL).

## Preconditions

1. MT-SVC-1 passed; the service is running.
2. A plain Terminal.app or iTerm window.

## Steps

1. Note the pid and kill the daemon.

   ```sh
   pgrep -x pernixd
   kill -9 $(pgrep -x pernixd)
   ```

   Expected: one pid printed, `kill` prints nothing.

   Undo: step 2 restores it; if it does not, `$HOME/.local/bin/pernix daemon start`.

2. Wait past the throttle and check.

   ```sh
   sleep 70
   $HOME/.local/bin/pernix daemon status; echo "exit $?"
   tail -3 $HOME/.pernix/logs/pernixd.log
   ```

   Expected: status as MT-SVC-2 step 1 with a new pid and a new boot, `exit 0`. The log tail holds timestamped (`YYYY-MM-DDTHH:MM:SS.mmmZ`) lines from the new start.

   Undo: none.

## Record

Paste the outputs into `docs/specs/2026-11-23-service/journal.md` under a "MT-SVC-3" heading with the date. Replace user names and home paths with `$HOME` before pasting.
