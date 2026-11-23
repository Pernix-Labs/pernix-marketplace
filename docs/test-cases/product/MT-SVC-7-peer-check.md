# MT-SVC-7 Human terminal is Outside against the service daemon

- **ID:** MT-SVC-7
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-23-service (requirement R14; design.md "Manual test plan"); docs/specs/2026-11-21-engine-api (R4.7-R4.11).
- **Automated coverage:** `crates/pernix-daemon/tests/stop.rs` (`stop_logs_actor_line`, through the setsid perl peer harness).

## Preconditions

1. MT-SVC-1 passed; the service is running.
2. The preconditions of `docs/test-cases/product/MT-PEER-1-human-terminal-cli.md`.

## Steps

1. Run MT-PEER-1 in the same plain terminal.

   ```sh
   cargo test -p pernix-api --test peer_live -- --ignored --exact peer_live_chain --nocapture
   ```

   Expected: last line `verdict: Outside`.

   Undo: none (read only).

2. Act as the human against the service daemon.

   ```sh
   $HOME/.local/bin/pernix system; echo "exit $?"
   ```

   Expected: System status printed, `exit 0` (no `NotVerified` refusal).

   Undo: none (read only).

## Record

Follow the Record section of MT-PEER-1, under a "MT-SVC-7" heading in `docs/specs/2026-11-23-service/journal.md`.
