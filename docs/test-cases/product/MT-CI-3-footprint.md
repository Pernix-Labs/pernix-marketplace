# MT-CI-3 CI recorder footprint over 15 min, 3 repos with 1 pending PR each

- **ID:** MT-CI-3
- **Kind:** manual product case, **human only; workers neither run nor waive it**. It polls GitHub with the human's real `gh` login, so no agent runs it.
- **Spec:** docs/specs/2026-11-25-ci-recorder (requirements NFR Performance, K18, R11.7; design.md Testing Strategy "Manual cases").
- **Test:** none automated. `crates/pernix-daemon/tests/alloc.rs` `ci_due_allocates_nothing` covers the idle allocation bound.

## Budget (K18)

Daemon plus its `gh` children: under 0.15 % of one core over 15 min, which is under 1.35 s of CPU time (user + system) in 900 s. Daemon resident memory under 40 MB.

## Preconditions

1. macOS, `gh` 2.40 or later, logged in to github.com, login keychain unlocked.
2. Three repos registered in Orca with `github.com/<owner>/<repo>` remotes and `pernix.user` set to that login.
3. In each repo, one item owned by that login in PR status with an open PR whose checks stay pending for the whole 15 min (for example a workflow job that waits 20 min).
4. The installed Pernix service is stopped (`pernix daemon stop`), so the daemon runs in the foreground for this case.
5. No `sudo` is needed at any step.

## Steps

1. In a plain terminal, start the daemon under `/usr/bin/time`, with the same arguments as the service (`ProgramArguments` in `$HOME/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist`, minus `--service` and `--log-file`):

   ```sh
   /usr/bin/time -l pernixd run <service flags>
   ```

2. Wait until `pernix system` shows each of the three repos with recorder state `polling` and items polled 1. Note the time as t0.
3. At t0, in a second terminal, record the daemon's numbers:

   ```sh
   ps -o pid,time,rss -p "$(pgrep -x pernixd)"
   ```

4. Leave the machine idle for 15 min. Do not open the web UI.
5. At t0 + 15 min, run the `ps` command from step 3 again.
6. Stop the daemon with Ctrl-C in the first terminal. `/usr/bin/time` prints `user`, `sys` and `maximum resident set size`. These include the reaped `gh` children.
7. Start the installed service again (`pernix daemon start`).

Activity Monitor (CPU tab, "CPU Time" and "Memory" columns for `pernixd`) may be used for steps 3 and 5 instead of `ps`.

## Expected

- `ps` `time` at step 5 minus step 3: under 1.35 s (daemon only).
- `/usr/bin/time` `user` + `sys` minus the startup cost (the step 3 `time` value): under 1.35 s (daemon + `gh` children, includes the minutes before t0 only through that subtraction).
- `rss` at steps 3 and 5: under 40 960 KB.
- `pernix system` during the run shows rounds of one token read and one query per login per round, never more.

Any number over budget fails the case.

## Record

Paste into the spec's journal (`docs/specs/2026-11-25-ci-recorder/journal.md`) under an "MT-CI-3" heading: the date, Mac model, macOS and `gh` versions, both `ps` lines, the `/usr/bin/time` summary lines (`real`, `user`, `sys`, `maximum resident set size`) and the computed CPU percentage. Remove user names, home paths and repo names before pasting.
