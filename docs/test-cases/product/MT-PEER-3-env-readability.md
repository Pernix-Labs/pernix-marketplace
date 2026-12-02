# MT-PEER-3 Env readability as pernixd sees it

- **ID:** MT-PEER-3
- **Kind:** manual product case, **human only, read only**. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-12-02-agent-terminal-identity (design.md "Env readability", "End-to-End / manual").
- **Test:** the installed released `pernix` CLI against the running `pernixd`. A claim-less request whose chain holds `ORCA_TERMINAL_HANDLE` in a readable env is refused `in-orca-terminal-without-claim`. One where pernixd reads no holder passes as `Human`. The CLI sends no claim without all three `ORCA_*` vars, and any `ORCA_TERMINAL_HANDLE` value counts.

## Preconditions

1. The service is running (MT-SVC-1).
2. A plain Terminal.app window, not an Orca terminal and not a terminal inside an IDE.
3. `env | grep '^ORCA_'` prints nothing.

## Steps

1. Peer env (non-platform `pernix`):

   ```sh
   env ORCA_TERMINAL_HANDLE=probe $HOME/.local/bin/pernix system; echo "exit $?"
   ```

2. Platform shell holder:

   ```sh
   env ORCA_TERMINAL_HANDLE=probe /bin/zsh -c 'unset ORCA_TERMINAL_HANDLE; $HOME/.local/bin/pernix system; echo "exit $?"'
   ```

3. Optional, non-platform holder. Skip unless `xcode-select -p` prints a path:

   ```sh
   env ORCA_TERMINAL_HANDLE=probe /usr/bin/python3 -c 'import os,subprocess as s; e=dict(os.environ); e.pop("ORCA_TERMINAL_HANDLE"); s.run([os.path.expanduser("~/.local/bin/pernix"),"system"],env=e)'
   ```

## Expected

- Step 1 is refused `in-orca-terminal-without-claim` with a nonzero exit. If system status prints instead, pernixd is blind to the caller's env and Q5 decides.
- Step 2 prints system status and `exit 0` (zsh env hidden). A refusal means pernixd reads platform env too: record it, no design change.
- Step 3 is refused (python holder readable).

## Undo

None. The case only reads.

## Record

Paste the outputs, the macOS version and build under a "MT-PEER-3" heading in the spec's journal (`docs/specs/2026-12-02-agent-terminal-identity/journal.md`). Remove user names and home paths before pasting.

## Measured outcome

Human, 2026-12-02, Terminal.app, released v0.0.1: step 1 (`env ORCA_TERMINAL_HANDLE=probe <installed pernix> system`) was refused with `in-orca-terminal-without-claim`, exit 13. pernixd reads the caller's env.
