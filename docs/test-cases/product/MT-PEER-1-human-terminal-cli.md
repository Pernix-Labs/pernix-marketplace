# MT-PEER-1 Human terminal CLI is classified Outside

- **ID:** MT-PEER-1
- **Kind:** manual product case, **human, at first daemon run**. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-21-engine-api (requirements R4.7-R4.11, design.md Testing > "Peer live checks").
- **Test:** `crates/pernix-api/tests/peer_live.rs`, ignored test `peer_live_chain`.

## Preconditions

1. A plain terminal window opened from Terminal.app or iTerm, not an Orca terminal and not a terminal inside an IDE.
2. The shell's ancestry runs through the root-owned `/usr/bin/login` (the default for new Terminal.app and iTerm windows).
3. The Rust toolchain is on `PATH` (`export PATH="$HOME/.cargo/bin:$PATH"`).
4. The working directory is the root of a Pernix checkout.

## Steps

1. Run:

   ```sh
   cargo test -p pernix-api --test peer_live -- --ignored --exact peer_live_chain --nocapture
   ```

2. Read the printed chain (one `pid uid basename exec_env` line per ancestor) and the final `verdict:` line.

## Expected

- The chain reaches `login` with uid 0 and shows no Orca process.
- No `exec_env` value carries `handle=` (values are `hidden`, `readable`, or an error on root-owned processes).
- The last line is `verdict: Outside`.

Any other verdict (`Inside`, `Unknown`) fails the case: a human CLI caller would be refused `NotVerified` instead of acting as `Human` with channel `cli-human`.

## Record

Paste the chain and the verdict into the spec's journal (`docs/specs/2026-11-21-engine-api/journal.md`) under a "MT-PEER-1" heading with the date, the terminal app and its version, and the macOS version. Remove user names and home paths before pasting.
