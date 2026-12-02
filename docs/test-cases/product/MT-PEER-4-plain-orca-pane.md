# MT-PEER-4 Plain Orca pane is the human

- **ID:** MT-PEER-4
- **Kind:** manual product case, **human only, read only, after implementation**. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-12-02-agent-terminal-identity (requirements R1, R2; design.md "End-to-End / manual").
- **Test:** `crates/pernix-api/tests/peer_live.rs`, ignored test `peer_live_chain`, and `pernix open`.

## Preconditions

1. The service is running (MT-SVC-1) with a build of this spec.
2. Orca is running.
3. The Rust toolchain is on `PATH` (`export PATH="$HOME/.cargo/bin:$PATH"`).
4. The working directory is the root of a Pernix checkout.

## Steps

1. In a plain Orca pane (no agent running in it), run:

   ```sh
   cargo test -p pernix-api --test peer_live -- --ignored --exact peer_live_chain --nocapture
   ```

2. Read the printed chain (one `pid uid basename exec_env` line per ancestor, `exec_env` one of `hidden`, `readable` with `handle=` and `launch`, or an error) and the final `verdict:` line.
3. In the same plain pane, run `pernix open`.
4. In an Orca agent pane, have the agent run the step 1 command from its own shell, and read the chain and verdict.

## Expected

- Step 2: the verdict is `Inside { pane: Env(<handle>), agent: false }`, with the pane's handle.
- Step 3: a UI session is minted and the board opens.
- Step 4: the verdict is `Inside { pane: Env(<handle>), agent: true }`. The chain shows the agent's real image basename, which confirms the S3 image list.

Any other verdict fails the case: a plain-pane human would be refused, or an agent would pass as `Human`.

## Undo

None. The case only reads (step 3 opens a browser tab).

## Record

Paste the chains and verdicts under a "MT-PEER-4" heading in the spec's journal (`docs/specs/2026-12-02-agent-terminal-identity/journal.md`) with the date, the Orca version and the macOS version. Remove user names and home paths before pasting.
