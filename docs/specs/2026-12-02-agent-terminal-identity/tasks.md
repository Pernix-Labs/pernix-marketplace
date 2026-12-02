---
status: approved
createdAt: 2026-12-02T19:52:05Z
updatedAt: 2026-12-02T21:17:09Z
approvedAt: 2026-12-02T20:27:35Z
completedAt: 2026-12-02T21:17:09Z
---

# Tasks: Agent terminal identity

**Spec ID:** 2026-12-02-agent-terminal-identity
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

<!--
DAG grammar: see the orca-spec-workflow tasks template. Checkboxes = plan notation, never ticked.
Order: roots 1 wire+CLI, 2 peer, 3 pane_state run in parallel (Isolation: worktree, disjoint Files) -> 4 seat + T1-T10.
5 docs after 2 (shares peer/mod.rs), parallel to 4.
Same-file pairs ordered by Deps: crates/pernix-api/src/routes.rs (2, 4), crates/pernix-daemon/tests/actors.rs
(2, 4), crates/pernix-daemon/tests/support/mod.rs (2, 4), crates/pernix-api/src/peer/mod.rs (2, 5).
Rulings (foreman + human, 2026-12-02): Q5 -> O2 (no F4), Q3 -> O1 (RR1 accepted), Q6 accepted (RR5 accepted). Evidence: MT-PEER-3 (human, Terminal.app, released v0.0.1): `env ORCA_TERMINAL_HANDLE=probe <installed pernix> system` refused with in-orca-terminal-without-claim, exit 13, so pernixd reads the caller's env.
Coordinator closeout, not a task: PR and the PR-head Build pipeline on macOS, Linux, Windows (R7.3). MT-PEER-3 and
MT-PEER-4 are human-only manual cases; no worker runs them.

Safety block S (binding; every task obeys it verbatim):
LIVE ORCA FORBIDDEN: never call the real orca, claude, agy or opencode, never the live Orca socket, human repos,
~/.pernix, ~/.claude, ~/.local/bin, ~/Library/LaunchAgents, foreman state, ~/.gitconfig, gh auth or SSH keys; never a
real service manager (tripwire crates/pernix-svc/tests/tripwire.rs green); never the running pernixd; live-built
(PERNIX_LIVE_SVC=1) binaries only ever run --version; fakes only (fake-orca, scripted `ProcInfo`, `TestClock`); scratch
HOME and scratch data dirs; env scrubbed with explicit `unset CLAUDE_CONFIG_DIR` and one `unset` line per ORCA_* name
(no zsh pattern expansion); listeners on loopback ephemeral ports only. gh: none (no push, tag, release, PR, workflow
run or rerun). No-writes-outside rule: no write, move or delete outside this worktree and the worker's own mktemp
scratch dir; wrappers/shims only in that scratch dir; check a target is not a symlink before writing; never touch
~/.cache/node/corepack or ~/Library/Caches. `export PATH="$HOME/.cargo/bin:$PATH"`; `export
CARGO_TARGET_DIR="<mktemp scratch>/target"`; `cargo clean -p <member>` per member a gate builds before the gate; after
`cargo clean -p pernix-orca` run `cargo build -p pernix-orca --features fake --bin fake-orca`; after `cargo clean -p
pernix-store` or `-p pernix-cli` run `cargo build -p pernix-store --features fake --bins` and `cargo build -p pernix-cli
--bin pernix` before daemon tests. Every gate under a hard timeout and `caffeinate -i -s`; `pmset -g batt` per
evidence job; stop and ask below 30 % battery or 8 GiB free disk. pnpm only where a task says so, with: `export
pnpm_config_store_dir=<scratch>/pnpm-store`, `export pnpm_config_cache_dir=<scratch>/pnpm-cache`, `export
pnpm_config_verify_deps_before_run=false`; `pnpm store path` must print the scratch path; `stat
~/Library/pnpm/store/v11/index.db` before and after (any change: stop and ask); never npm/npx; no new dependency.
No timing-dependent assertion: freshness via `Clock::mono_ms` values (`TestClock::advance`, explicit `fresh` stamps);
real-time polls only bound wall cost. Before every commit touching Rust: `cargo fmt --all`, then `cargo fmt --all
--check` exits 0. Commit on the current spec branch, no push, no co-author line. No real user name, home path, private
repo name or token-shaped literal in committed files. Scratch cleanup: `rm -rf` on the literal printed path in its own
command, never on a variable or command substitution, never chained with a commit or worker_done. Questions via
`orca orchestration ask`, never AskUserQuestion. No subagents.
-->

- [ ] 1 Wire `AgentStateUnknown` + CLI way-out line
  - Files: crates/pernix-model/src/wire.rs, web/src/api/VerifyReason.ts, crates/pernix-cli/src/out.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: new refusal reason on the wire and the R3.6 way-out line in the CLI printer (design "Wire and CLI").
  - Safety: Safety block S in docs/specs/2026-12-02-agent-terminal-identity/tasks.md (header comment) applies verbatim.
  - Read: design.md "Wire and CLI", "Error Handling"; requirements R3.2, R3.6.
  - Steps:
    - `wire.rs`: append `AgentStateUnknown` to `VerifyReason` (after `PeerUnknown`; serde kebab `agent-state-unknown`, doc line: agent rows not fresh, read failed, Orca unavailable or partial read missing the pane's worktree, R3.2). `NotVerified.data_age_ms` already exists, no change. Add a roundtrip test next to the existing `in-orca-terminal-without-claim` one: `{"kind":"not-verified","detail":{"not-verified":{"reason":"agent-state-unknown","dataAgeMs":3000}},...}`.
    - `cargo xtask gen-ts`: only `web/src/api/VerifyReason.ts` may change (union gains `"agent-state-unknown"`). Any other generated diff: revert it and ask. Do not regenerate `crates/pernix-model/tests/fixtures/ts-main-era.txt`.
    - `out.rs` not-verified printer: for reasons `agent-state-unknown`, `in-orca-terminal-without-claim`, `peer-unknown` print `  human: use a plain Orca terminal once Orca answers, a terminal outside Orca, or the web UI` after the existing reason, handle and data-age lines. Other reasons unchanged.
  - Unit tests (`out.rs` `mod tests`): existing in-orca expectation (`not-verified: m\n  reason: in-orca-terminal-without-claim\n  handle: term_ab\n`) gains the human line; `agent-state-unknown` with `dataAgeMs: 3000` prints reason, `  data age 3s`, human line; `peer-unknown` prints the human line; `stale` does not.
  - Gates: `cargo fmt --all --check`; `cargo clippy -p pernix-model -p pernix-cli --all-targets --all-features --locked -- -D warnings`; `cargo test -p pernix-model --all-features --locked`; `cargo test -p pernix-cli --locked`; pnpm (scratch-store rules in S) in `web/`: `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run lint`.
  - Done: gates green, one commit (1 generated web/src/api file).

- [ ] 2 Peer layer: `exec_env`, `PaneRef`, S2/S3 hints, holder agreement
  - Files: crates/pernix-api/src/peer/mod.rs, crates/pernix-api/src/peer/macos.rs, crates/pernix-api/src/peer/linux.rs, crates/pernix-api/src/peer/windows.rs, crates/pernix-api/tests/procargs.rs, crates/pernix-api/tests/peer_live.rs, crates/pernix-api/src/routes.rs, crates/pernix-daemon/tests/support/mod.rs, crates/pernix-daemon/tests/actors.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: OS facts per peer: inside Orca, agreed pane handle (`PaneRef`), agent hint S2/S3 (design `peer` component, ER1-ER3, DA2, DA3, DA4).
  - Safety: Safety block S in docs/specs/2026-12-02-agent-terminal-identity/tasks.md (header comment) applies verbatim.
  - Read: design.md "Env readability" (Consequences ER1-ER4), "Design decisions" DA2-DA4, Components `peer`, "Unit Testing" `peer/mod.rs` and parsers; requirements Definitions S2, S3, R2.4, R2.5, R3.4, R3.5.
  - Steps:
    - `peer/mod.rs`: add `LAUNCH_ENV`, `AGENT_IMAGES`, private `INTERPRETERS`, `ExecEnv`, `PaneRef { Env(Handle), Conflict, Unseen }`; `ProcInfo::orca_env` -> `exec_env` (`Ok(None)` = hidden, ER1) plus `arg1`; `OrcaHint` gains `agent_ids: &[InstalledAgent]`; `PeerClass::Inside { pane: PaneRef, agent: bool }`; `classify(pid, me, procs, hint)` drops `&TermIndex` (DA4). Walk past the first holder to the Orca app/host image or existing `End` (DA2); every same-uid readable holder must agree else `Conflict`; all hidden + host image -> `Unseen`; S2/S3 scanned on every same-uid process peer..span end (DA3); env/image read error above first readable holder -> `agent: true`, at or below -> `Unknown`. S3 match exactly as design "S3 match". Windows: `Inside { pane: Conflict, agent: false }` only.
    - Do not rewrite the module/`classify` residual-risk doc comments (task 5 owns that text); only update comments that describe changed signatures.
    - `macos.rs` / `linux.rs`: `exec_env` one pass for handle + launch keys, `None` on argv-only buffer / empty `environ`; `arg1` from procargs buffer / `/proc/<pid>/cmdline`. `windows.rs`: `exec_env` and `arg1` return `Ok(None)`.
    - `tests/procargs.rs`: `orca_env` -> `exec_env` (handle from `ExecEnv`). `tests/peer_live.rs` (`peer_live_chain`): print per hop `hidden` / `handle=<v>` / `launch`, new `classify` signature. Neither runs Orca; keep existing ignore/cfg gating.
    - `routes.rs`: adapt `peer_who` to the new `classify` signature only, behaviour identical to main: `Outside` -> `Human`; `Inside { pane, .. }` -> `InOrcaTerminalWithoutClaim { handle }` with `handle` named only when `pane` is `Env(h)` and `p.terms.row(h)` exists (today's rule); `Unknown` -> `PeerUnknown`. `OrcaHint.agent_ids` from `snap.catalog` installed agents (empty slice when absent). No other routes.rs change (task 4 owns `seat`).
    - `pernix-daemon/tests/support/mod.rs`, `actors.rs`: rename scripted `orca_env` impls to `exec_env`/`arg1` (`OutsidePeer`, `UnreadablePeer`, actors' `Os` call at the `orca_env(me)` site). No new daemon test here.
  - Unit tests (`peer/mod.rs` `Table` gains `launch`, `arg1`): every case in design "Unit Testing" `peer/mod.rs` bullet; parser cases in design "`macos.rs`/`linux.rs` parsers" bullet (measured argv-only shape `argc 2`, `/bin/sleep`, `sleep`, `20`). Every existing verdict test still green.
  - Gates: `cargo fmt --all --check`; `cargo clippy -p pernix-api -p pernix-daemon --all-targets --all-features --locked -- -D warnings`; `cargo test -p pernix-api --locked`; fake-orca and fake bins per S, then `cargo test -p pernix-daemon --test actors --locked`.
  - Done: gates green (actors suite unchanged in outcome), one commit.

- [ ] 3 `verify::pane_state` and `rows_fresh`
  - Files: crates/pernix-engine/src/verify.rs
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: Orca facts for one handle at request time, pure over `Published` + time (design `verify::pane_state`, DA5, DA7).
  - Safety: Safety block S in docs/specs/2026-12-02-agent-terminal-identity/tasks.md (header comment) applies verbatim.
  - Read: design.md Components `verify::pane_state`, DA5, DA7, "Unit Testing" `verify.rs` bullet; requirements Definitions S1, R3.1-R3.4, R4.1, R4.2.
  - Steps:
    - `pub const AGENT_FRESH_MS: u64 = 2_000;` `pub enum Pane { Plain, Agent, Unresolved, Unknown { data_age_ms: Option<u64> } }`.
    - `rows_fresh(p, t_req)`: agents and terminals sections both stamped `>= t_req - AGENT_FRESH_MS` (`Published::fresh`/`ages`) and Orca up (`orca::up`).
    - `pane_state(p, handle, t_req, now)` order: `!rows_fresh` -> `Unknown`; no `terms.row(handle)` -> `Unresolved`; `snap.worktrees.partial.is_some()` and row `worktree_id` not in `snap.worktrees.rows` -> `Unknown`; any `snap.agents` row (any `state`) with `pane_key` equal to row `pane_key` or `recorded_pane_key` -> `Agent`; else `Plain`. `data_age_ms` = agents section age at `now`.
    - No caller yet (task 4). No `orca.rs` change: if `Published` lacks an accessor needed here, stop and ask (Files would widen).
  - Unit tests (existing `published()` helper, `NOW`, explicit `fresh` stamps): each case in design "Unit Testing" `verify.rs` bullet, incl. boundary `t_req - AGENT_FRESH_MS` fresh and one less stale, agents fresh + terminals stale -> `Unknown`, `done` row -> `Agent`.
  - Gates: `cargo fmt --all --check`; `cargo clippy -p pernix-engine --all-targets --all-features --locked -- -D warnings`; `cargo test -p pernix-engine --locked`.
  - Done: gates green, one commit.

- [ ] 4 `routes::seat` + daemon tests T1-T10
  - Deps: 1, 2, 3
  - Files: crates/pernix-api/src/routes.rs, crates/pernix-daemon/tests/actors.rs, crates/pernix-daemon/tests/support/mod.rs
  - Agent: any
  - Verify: standard
  - Purpose: the single human decision for CLI peers; `Who` and `AckWho` use it; red-on-main daemon tests (design `routes::seat`, DA1, DA6, DA7; requirements R1-R4, R7).
  - Safety: Safety block S in docs/specs/2026-12-02-agent-terminal-identity/tasks.md (header comment) applies verbatim.
  - Read: design.md Architecture (flowchart), DA1, DA6, DA7, Components `routes::seat` (table, Wait, Callers), "Error Handling", "Integration Testing"; requirements R1-R4, R7.
  - Steps:
    - `routes.rs`: private `enum Seat { Human, Agent { handle: Option<Handle> }, Refuse(NotVerified) }`, `async fn seat(app, peer, has_claim, t_req) -> Seat` implementing the design table, with these arms only: `Inside { pane: Unseen, agent: false }` -> `Agent` with or without claim (Q5 O2, final: refused as today without a valid claim). `Plain` -> `Human` as one arm. Wait: `!rows_fresh` and Orca up -> set `read_now`, `unpark`, poll 25 ms up to `CLAIM_WAIT` until `rows_fresh(app.published(), t_req)`; Orca down -> no wait. `t_req = app.clock.mono_ms()` at extractor entry. `Unknown{age}` -> `NotVerified { AgentStateUnknown, data_age_ms: age }`.
    - `Who` (`Listener::Cli`) and `AckWho` call `seat()` first per design "Callers"; claim on plain pane ignored (R1.2); `peer_who` removed. `Listener::Ui` untouched.
    - Unit tests in `routes.rs` for the `seat` table where a fake `App` is cheap; else cover via daemon tests.
    - `actors.rs` (+ `support/mod.rs` helpers only if needed): T1*-T10 per design "Integration Testing", scripted `procs`, fake-orca fixtures (`terminal.list.json`, `worktree.ps.json` agent rows, fail script), `TestClock`. T1 includes the `pernix open` mint-session path. Existing `peer_inside_orca_without_claim_is_refused` stays green.
    - Red on main: tasks 1-3 keep main's actor behaviour (task 2 leaves `peer_who` identical). Write the tests first and run them before any `routes.rs` change: T1, T2, T7 (reason), T8 second half must fail there. Record failing test names with one-line reasons in the commit message body. Do not use `git stash` or `git worktree add`.
  - Gates: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`; `cargo test -p pernix-api -p pernix-engine -p pernix-model -p pernix-cli --locked`; fake-orca and fake bins per S, then `cargo test -p pernix-daemon --test actors --test routes --test auth --locked`.
  - Done: gates green, red-on-main list recorded, one commit.

- [ ] 5 Docs: amendments, residual risks, MT-PEER-3/4
  - Deps: 2
  - Files: crates/pernix-api/src/peer/mod.rs, docs/specs/2026-11-21-engine-api/requirements.md, docs/specs/2026-11-21-engine-api/design.md, docs/test-cases/product/MT-PEER-3-env-readability.md, docs/test-cases/product/MT-PEER-4-plain-orca-pane.md
  - Agent: any
  - Verify: standard
  - Isolation: worktree
  - Purpose: amend approved identity docs in one place and state residual risks for the human (requirements R5, R6; design "Amendments", Security).
  - Safety: Safety block S in docs/specs/2026-12-02-agent-terminal-identity/tasks.md (header comment) applies verbatim.
  - Read: requirements R5, R6; design.md Security (RR1-RR5), "Env readability" ER1, "End-to-End / manual" (MT-PEER-3, MT-PEER-4), "Amendments".
  - Steps:
    - `docs/specs/2026-11-21-engine-api/requirements.md`: one pointer line directly under `### Requirement 4: Actor verification`: R4.2, R4.8, R4.9, R4.10, R4.11 amended by `docs/specs/2026-12-02-agent-terminal-identity/requirements.md` R5.1; that spec wins on conflict. No other edit (approved doc; pointer only).
    - `docs/specs/2026-11-21-engine-api/design.md` DE6: one pointer sentence: in-Orca `Human` now needs fresh Orca agent rows (agent-terminal-identity R3); DE6 "does not need the Orca terminal list" holds only for refusals.
    - `peer/mod.rs` module and `classify` doc comments: residual list = R4.11 + RR1, RR2, RR3, RR4, RR5, each with the step the agent takes alone (design Security text), plus the ER1 hidden-env rule, plus one line: security bar "no step an agent takes alone" not met while RR1 stands (R6.2). Comments only, no code change.
    - RR5: accepted residual (Q6, 2026-12-02); write it as its own bullet like RR1-RR4.
    - `MT-PEER-3-env-readability.md`, `MT-PEER-4-plain-orca-pane.md`: follow the shape of `docs/test-cases/product/MT-PEER-1-human-terminal-cli.md`; content from design "End-to-End / manual". Human-only, read-only; no user names or home paths (use `$HOME`). MT-PEER-3 records the measured outcome: human, 2026-12-02, Terminal.app, released v0.0.1, `env ORCA_TERMINAL_HANDLE=probe <installed pernix> system` refused with `in-orca-terminal-without-claim`, exit 13 (pernixd reads the caller's env).
  - Gates: `cargo fmt --all --check`; `cargo clippy -p pernix-api --all-targets --locked -- -D warnings`; `cargo test -p pernix-api --doc --locked`; `git diff --stat` shows only the Files above.
  - Done: gates green, one commit.
