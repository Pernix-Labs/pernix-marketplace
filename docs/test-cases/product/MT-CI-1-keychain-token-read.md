# MT-CI-1 CI recorder token read with the login keychain unlocked and locked

- **ID:** MT-CI-1
- **Kind:** manual product case, **human only; workers neither run nor waive it**. It uses the human's real `gh` login and macOS keychain, so no agent runs it.
- **Spec:** docs/specs/2026-11-25-ci-recorder (requirements RK1, R11.7; amendments A2; design.md DS2, DS4, Testing Strategy "Manual cases").
- **Test:** none automated. `crates/pernix-store/tests/gh_cli.rs` `token_read_timeout_is_token_stall` and `crates/pernix-engine/src/ci/rec.rs` `token_stall_backoff_doubles_to_6h_reset_on_token_ok` cover the same rules with fakes.

## Residual under test (RK1)

The recorder reads the token with `gh auth token --hostname github.com --user <login>`. On macOS `gh` keeps the token in the login keychain. If that keychain is locked, macOS may show an unlock dialog for the read. Pernix cannot prevent it. A read that does not finish in 10 s is killed and counts as a token stall, and the next read waits 1, 2, 4, 8, 16, 32, 64, 128, 256, 360, 360 ... min (A2, shortened by it_cf3070abd2), reset once `gh` answers the token read. `pernix repo sync` reads at once, so do not run it during this case. The push path (`gh auth git-credential`) already has the same exposure.

## Preconditions

1. macOS, `gh` 2.40 or later, logged in to github.com (`gh auth status` lists the login).
2. The Pernix daemon is running (installed service or `pernixd run`) and its repo has `pernix.user` set to that login.
3. One item owned by that login is in PR status with an open PR on a `github.com/<owner>/<repo>` remote, with checks still running or recently changed.
4. Keychain Access is available to lock the login keychain (File > Lock Keychain "login").

## Steps

1. With the login keychain unlocked, wait 2 min after the item reaches PR status.
2. Run `pernix system` and note the repo's recorder line (state, items polled, last good poll, next poll).
3. Open the item in the web UI and note its CI state, checks and run link.
4. Lock the login keychain in Keychain Access. Note the time.
5. Watch the screen for 2 h. For every keychain dialog, note the time it appeared. Leave it unanswered for at least 15 s (the daemon kills the read at 10 s), then dismiss it with Cancel (do not unlock).
6. After each dialog, run `pernix system` and note the recorder state and next poll time.
7. Unlock the login keychain. Wait for the next poll time shown by `pernix system`, then run `pernix system` again.

## Expected

- Steps 1-3: no dialog. The recorder state is `polling`, last good poll is recent, and the item shows CI from GitHub recorded by `system`.
- Step 5: at most one dialog per token read. Gaps between dialogs grow as 1, 2, 4, 8, 16, 32 ... min after the first stalled read (A2). A dialog that sits unanswered for 10 s is followed by no further dialog until the next wait ends. A dialog cancelled within 10 s makes `gh` exit with an error instead, which gives gaps of 1, 2, 4, 8, 16, 30 min (a failed read, not a stalled read); redo the step if that happens.
- Step 6: the recorder state is `gh-stalled` and names no command. Item CI is unchanged (no history line). After the third stalled read in a row the item shows the grey chip "CI not read". Its "i" says "GitHub did not answer in time. Pernix tries again by itself." It does not advise signing in. The "More" menu of the item has "Open system".
- Step 7: the next read succeeds without a dialog, the state returns to `polling`, last good poll updates and the flag is gone.

A dialog on an unlocked keychain, dialogs closer together than the A2 waits, or a daemon crash or hang fails the case.

## Record

Paste into the spec's journal (`docs/specs/2026-11-25-ci-recorder/journal.md`) under an "MT-CI-1" heading: the date, macOS and `gh` versions, the dialog count and each dialog time, and the `pernix system` lines from steps 2, 6 and 7. Remove user names, home paths, repo names and tokens before pasting.
