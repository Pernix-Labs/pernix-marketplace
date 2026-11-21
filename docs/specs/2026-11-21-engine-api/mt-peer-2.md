# MT-PEER-2 recorded run

Recorded check from design.md Testing > "Peer live checks". Not CI: CI runners are not Orca terminals.

- **Date:** 2026-11-21
- **Where:** an Orca agent terminal (task 13 worker), macOS, `ORCA_*` set in the shell (30 variables).
- **Scrub:** the Gate's `env -i` hygiene, so the test process has no `ORCA_*`.

## Command

```sh
S=$(mktemp -d); env -i PATH="$HOME/.cargo/bin:/usr/bin:/bin" HOME="$S" USERPROFILE="$S" \
  RUSTUP_HOME="$HOME/.rustup" CARGO_HOME="$HOME/.cargo" \
  cargo test -p pernix-api --test peer_live -- --ignored --exact peer_live_chain --nocapture
```

## Output

```text
running 1 test
install dir: none
pid 70545 uid 501 basename peer_live-41d8ac orca_env false
pid 69355 uid 501 basename cargo orca_env false
pid 69345 uid 501 basename zsh orca_env false
pid 67013 uid 501 basename 2.1.330 orca_env true
pid 66662 uid 501 basename zsh orca_env false
pid 66652 uid 0 basename login orca_env err:InvalidInput
pid 44177 uid 501 basename Orca Agents orca_env false
verdict: Inside { handle: None }
test peer_live_chain ... ok
```

## Verdict

Expected `Inside`, got `Inside { handle: None }`. Pass.

The test process and its `env -i` parents carry no `ORCA_*`, and the walk finds `ORCA_*` on the agent process (pid 67013) above them, so a CLI caller with a stripped claim is refused `NotVerified` and never promoted to `Human`. `handle: None` means no terminal handle was matched against a terminal list (the test passes an empty `TermIndex`).
