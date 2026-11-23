# MT-SVC-6 Repo push from the launchd daemon

- **ID:** MT-SVC-6
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it. It pushes to one of the human's own remotes.
- **Spec:** docs/specs/2026-11-23-service (requirements R2.3, R2.6, R2.7 captured `PATH`; design.md "Captured PATH", "Manual test plan").
- **Automated coverage:** `crates/pernix-svc/src/capture.rs` unit tests (PATH capture as text only).

## Preconditions

1. MT-SVC-1 passed; the service is running.
2. `pernix system` lists at least one repo row in state `in-sync`.

## Steps

1. Pick a repo.

   ```sh
   $HOME/.local/bin/pernix system
   ```

   Expected: a repo row in state `in-sync`. Note its project `<P>` and repo `<R>`.

   Undo: none (read only).

2. Create an item so the daemon commits and pushes.

   ```sh
   $HOME/.local/bin/pernix item create --type one-off --title "svc push check" --project <P> --repo <R>
   ```

   Expected: the new item id `<id>`, exit 0.

   Undo: step 4.

3. Wait for the push.

   ```sh
   sleep 70
   $HOME/.local/bin/pernix system
   ```

   Expected: the repo row is `in-sync` with last push now. No keychain or credential dialog appeared.

   Undo: step 4.

4. Abandon the item.

   ```sh
   $HOME/.local/bin/pernix item move <id> --to abandoned --reason "svc push check"
   ```

   Expected: exit 0. The item stays in history (K8).

   Undo: none.

## Record

Paste the repo row before and after into `docs/specs/2026-11-23-service/journal.md` under a "MT-SVC-6" heading with the date. Replace repo names, user names and home paths with placeholders before pasting.
