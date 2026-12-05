---
status: approved
createdAt: 2026-12-02T19:29:15Z
updatedAt: 2026-12-02T23:30:00Z
approvedAt: 2026-12-02T19:31:45Z
---

# Requirements: Agent terminal identity

**Spec ID:** 2026-12-02-agent-terminal-identity
**Author:** architect worker, task_ca56e0140d1f

## Introduction

Human report 2026-12-02, v0.0.1: `pernix open` in a plain Orca terminal (no agent running) fails `rule: only the human may perform MintSession`.

Cause (code, this branch):
- Orca sets `ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY`, `ORCA_WORKTREE_ID` in every terminal. CLI sends them as `X-Pernix-Terminal` (`crates/pernix-cli/src/lib.rs`).
- `Who` (`crates/pernix-api/src/routes.rs`): complete claim -> `verified()` -> `Actor::Agent`, channel `cli-terminal`. Claim only checked against `terminal.list` (rules a/b). Nothing asks whether an agent runs in that pane.
- Claim-less: `peer_who` -> `peer::classify`. Any ancestor with `ORCA_TERMINAL_HANDLE` in exec-time env -> `Inside` -> `NotVerified(InOrcaTerminalWithoutClaim)` (engine-api R4.10: never promoted to `Human`).
- So every Orca terminal is an agent or refused. A human inside Orca can never be `Human` on the CLI.

Goal: plain Orca terminal -> `Human`. Terminal where an agent runs -> that agent. No step an agent takes alone turns it into `Human`, except residual risks stated in Requirement 6.

## Evidence

Read from Orca 1.4.285 app bundle (`/Applications/Orca.app/Contents/Resources`, files only, Orca not run) and Pernix code.

- **E1. `agent.list` = `worktree.ps` agent rows.** Socket handler `agent.list` (`out/main/chunks/agent-conversation-methods-*.js`) returns `T(await runtime.getWorktreePs(1e4, true, false, worktreeId))`: flattens `worktrees[].agents[]` to `{paneKey, state, agent, worktreeId, ...}`. Pernix already reads `worktree.ps` (T1, `crates/pernix-orca/src/schema.rs` `AGENT`: `paneKey`, `state`, `parentPaneKey`, `agentType`) into `snap.agents`. No new Orca method needed.
- **E2. Agent rows are hook-driven.** `collectRuntimeWorktreeAgentSources` builds rows from `hookSnapshots`; a row is dropped when its identity is `ended` (`ended === true` or `exitedAt >= evidence time`, `pane-agent-identity-*.js`). Sleeping panes keep rows. CLI notes: "A finished terminal agent stays listed as done while asleep, even after Orca restarts"; "a terminal agent reappears only once it reports to Orca". So: hand-started agents appear after their first hook report; a pane whose agent ended can keep a `done` row; rows lag hooks.
- **E3. Launch markers.** `ORCA_AGENT_LAUNCH_TOKEN` = `randomUUID()` per Orca agent launch (`xTe`), set in launch env only; Orca deletes it on reattach (`lS`) and when a pane has no pane key. `ORCA_AGENT_LAUNCH` and `ORCA_AGENT_LAUNCH_TOKEN` both in Orca's "drop inherited identity" key list. Absent for hand-started agents (foreman measurement). Inherited by children, removable by the agent for its own children.
- **E4. Exec-time env of ancestors.** `peer::Os::orca_env` reads `KERN_PROCARGS2` (macOS) and `/proc/<pid>/environ` (Linux): env at exec. An agent that unsets vars changes its children's env, not its own or its ancestors' exec-time env. Windows reads no env (`Plat::Windows`).
- **E5. `terminal.list` `agentIdentity` is not usable.** Derived from evidence `live-hook`, `completed-hook`, `process`, `launch`, `title` (`ddn`). `title` is set by any process via an OSC escape; `completed-hook` stays after the agent ends.
- **E6. Agents can type into other terminals.** Orca CLI has `orca terminal create`, `split`, `send --text ... --enter`. Commands sent this way run under the target pane's shell.
- **E7. Routes needing a terminal.** `start.rs`, `dag.rs` need `Actor::Agent` (caller terminal as `--from`); `Human` there is refused today (outside Orca). Ruling R-3 keeps the human from spawning (`crates/pernix-rules/src/start.rs`).

## Alignment with Product Vision

Human acts from any terminal they own, agents stay agents. Keeps engine-api G: "agents cannot act as me or as the foreman by mistake".

## Goals

- **G1.** Human in a plain Orca terminal runs `pernix open` and other human-only CLI commands as `Human`, channel `cli-human`.
- **G2.** CLI in a pane where an agent runs (launched by Orca or by hand) resolves to that agent or is refused. Never `Human`.
- **G3.** Agent env stripping (`unset ORCA_*`, `env -i`) in an agent pane never yields `Human`.
- **G4.** Unknown agent state (Orca unreachable, stale or partial rows, unmappable pane) never yields `Human` for a caller inside Orca.
- **G5.** Residual risks written in the spec and shown to the human before approval.

## Non-goals

- **NG1.** Agent impersonating another agent handle via a forged claim. Existing behaviour (claim not bound to peer), not human impersonation. Own spec if wanted.
- **NG2.** Callers outside Orca. Unchanged: no claim -> `Outside` -> `Human`; claim -> R4.2 verification.
- **NG3.** Windows human-in-Orca. Windows reads no ancestor env (E4) so cannot map a peer to a pane without trusting the forgeable claim. Windows keeps today's behaviour. See Q2.
- **NG4.** CLI changes. CLI keeps sending the claim; the daemon decides.
- **NG5.** UI listener, foreman bit (R4.6), channel table (R4.14). Unchanged.
- **NG6.** `start` and `dag` for `Human`. Agent-only by design (E7, ruling R-3).

## Definitions

- **Peer pane.** The Orca pane the CLI peer runs in: the first same-uid ancestor (peer included) whose exec-time env has `ORCA_TERMINAL_HANDLE`, mapped through the `terminal.list` row with that handle to its `tabId:leafId` and `recordedPaneKey`.
- **Agent signals** for a peer:
  - **S1.** An agent row (E1) whose `paneKey` equals the peer pane's `tabId:leafId` or `recordedPaneKey`, any `state`.
  - **S2.** Any same-uid ancestor (peer up to and including the first `ORCA_TERMINAL_HANDLE` holder) has `ORCA_AGENT_LAUNCH` or `ORCA_AGENT_LAUNCH_TOKEN` in exec-time env.
  - **S3.** Any same-uid ancestor in the same span is a known agent process (design states the image match per OS; covers `claude`, `opencode`, `agy` and Orca's other launchable agents, including a Node-hosted `claude`).
- **Plain pane.** Peer pane resolved, agent rows fresh and complete for its worktree (R3), no S1, S2 or S3.

## Requirements

### Requirement 1: Plain Orca pane acts as the human

**User Story:** As the human, I want `pernix` in a plain Orca terminal to act as me, so that I can open the board and do human-only actions without leaving Orca.

#### Acceptance Criteria

1. WHEN a CLI-listener request's peer is in a plain pane THEN the actor SHALL be `Human` with channel `cli-human`, with or without a claim. A claim SHALL NOT change this.
2. WHEN a CLI-listener request has a claim AND its peer is in a plain pane THEN the claim SHALL be ignored (not verified, not used for `agent`/`model`).
3. WHEN `pernix open` runs in a plain pane THEN `MintSession` SHALL pass `human_only` and mint a session (human report case).
4. Every CLI-listener extractor that resolves an actor (`Who`, `AckWho`) SHALL apply this decision. design.md lists each.

### Requirement 2: Agent pane acts as the agent

**User Story:** As the human, I want CLI calls from a pane where an agent runs to stay that agent, so that agents cannot act as me.

#### Acceptance Criteria

1. WHEN the peer pane has S1, S2 or S3 AND the request has a claim THEN the engine SHALL verify the claim as engine-api R4.2-R4.6 (unchanged) and the actor SHALL be that agent or `NotVerified`.
2. WHEN the peer pane has S1, S2 or S3 AND the request has no complete claim THEN the request SHALL be refused `NotVerified { InOrcaTerminalWithoutClaim }` and nothing applied (engine-api R4.10, unchanged for agent panes).
3. WHEN an agent was started by hand in a plain Orca terminal THEN S3 SHALL mark it before any Orca hook report (no dependence on E2 lag).
4. IF an agent in an agent pane runs the CLI with `ORCA_*` unset or `env -i` THEN the peer pane and S1-S3 SHALL still resolve from ancestors' exec-time env and images (E4), so the result SHALL be refusal or agent, never `Human`.
5. Env launch markers (S2) and images (S3) SHALL only ever add the agent verdict. Their absence SHALL NOT be evidence of a human.

### Requirement 3: Unknown state fails closed

**User Story:** As the human, I want doubt to refuse rather than promote, so that a stale view of Orca never makes an agent me.

#### Acceptance Criteria

1. WHEN deciding `Human` for a peer inside Orca THEN the engine SHALL use agent rows from a `worktree.ps` read that started no more than 2 s before the request arrived; otherwise it SHALL call `Reader::read_now` once (socket path only, existing rate limit, no `orca` spawn, R4.4 carry-over) and wait at most the existing claim wait for it.
2. IF after R3.1 the rows are older than 2 s, the last `worktree.ps` read failed, or Orca is unavailable THEN the request SHALL be refused `NotVerified { reason: agent-state-unknown, data_age_ms }` and nothing applied. Never `Human`.
3. IF the `worktree.ps` read is partial (`truncated`, `hostScope.omittedHostIds`) AND the peer pane's worktree is not among the returned worktrees THEN R3.2 SHALL apply.
4. IF the peer is inside Orca (current `Inside` rules) AND the peer pane cannot be resolved (no `ORCA_TERMINAL_HANDLE` ancestor, handle not in `terminal.list` after one `read_now`) THEN the request SHALL be refused as today (`InOrcaTerminalWithoutClaim` or `PeerUnknown`), never `Human`. IF that `terminal.list` read is cut short (orca-reader R4.5: `truncated: true` or `totalCount` above the rows shown) THEN R3.2 SHALL apply instead: refused `agent-state-unknown` with the data age, never `Human`. Hosts Orca left out alone keep the reasons above: a caller of the daemon is a local process, and Orca always reads host `local`. Foreman ruling 2026-12-04 (P104 D1).
5. WHEN the peer pid, uid, ancestry, env or image cannot be read THEN `PeerUnknown` (unchanged).
6. WHEN a refusal of R3 reaches the CLI THEN the CLI SHALL print the reason, the data age when known, and one line: use a terminal outside Orca or the web UI.

### Requirement 4: Pane that ran an agent earlier

**User Story:** As the human, I want a clear rule for a pane whose agent exited, so that I know where I am the human.

#### Acceptance Criteria

1. WHEN a pane's agent has ended AND Orca no longer lists its row AND no ancestor of the peer carries S2 or S3 THEN the pane SHALL be plain (R1).
2. WHEN Orca still lists a row for the pane (any state, including `done` and sleeping, E2) THEN the pane SHALL be an agent pane (R2). Accepted cost: the human is refused there until Orca drops the row.
3. WHEN the pane's shell was started by an Orca agent launch (S2 in the shell's exec-time env) THEN the pane SHALL stay an agent pane for that shell's life, even after the agent exits. Accepted cost: the human opens a new terminal. See Q1.

### Requirement 5: Amend approved identity requirements

**User Story:** As the reviewer, I want the old rules amended in one place, so that no approved text contradicts the new behaviour.

#### Acceptance Criteria

1. This spec SHALL amend `docs/specs/2026-11-21-engine-api/requirements.md` as follows; where they conflict, this spec wins:
   - **R4.2:** a complete claim is verified only when the peer is not in a plain pane (R1.2 here).
   - **R4.8:** "inside an Orca-managed terminal" is split into plain pane and agent pane by S1-S3 and fresh agent rows. Design DE6 sentence "does not need the Orca terminal list to decide" no longer holds for `Human` inside Orca (R3 here).
   - **R4.9:** `Human`/`cli-human` also for a peer in a plain pane.
   - **R4.10:** refusal and "SHALL NEVER be promoted to `Human`" apply to agent panes and unknown state (R2.2, R3 here), not to plain panes.
   - **R4.11:** residual risk list extended by Requirement 6 here.
2. tasks.md SHALL include: a pointer line under engine-api Requirement 4 naming this spec; update of `docs/test-cases/product/MT-PEER-1-human-terminal-cli.md` (or a new MT case) for the plain-Orca-pane human check; `crates/pernix-api/src/peer/mod.rs` doc comments updated to the new residual list.

### Requirement 6: Residual risk stated for the human

**User Story:** As the human, I want every remaining way an agent can act as me written down, so that I approve with eyes open.

#### Acceptance Criteria

1. design.md and the `peer/mod.rs` doc comment SHALL state these residual risks, each with the step the agent takes alone:
   - **RR1. Input into a plain pane (E6).** Agent runs `orca terminal send --terminal <plain handle> --text "pernix ..." --enter`, or `orca terminal create` then `send`. The command runs under a plain pane's shell and passes as `Human`. New and easier than the R4.11 AppleScript path: it is a standard Orca agent command. Pernix cannot tell keyboard input from injected input with the data Orca exposes. See Q3.
   - **RR2. Detach.** Double fork + `setsid` + env cleared, or launchd/`at`/cron: unchanged from R4.11 (`Outside` -> `Human`).
   - **RR3. Unknown agent binary, hook lag.** An agent not matched by S3, launched by hand (no S2), acts within 2 s before its first hook reaches Orca and Pernix reads it (R3.1, E2).
   - **RR4. Same-user process memory.** A same-user process able to rewrite an ancestor's env region (debugger rights) defeats S2 and the pane mapping. Same class as R4.11.
   - **RR5. Platform-binary-only agent (macOS 27).** An agent whose every process above the peer is an Apple platform binary has hidden env and no S3 image, so `env ORCA_TERMINAL_HANDLE=<plain handle> pernix ...` passes as `Human` once rows show no S1 for that pane. Accepted (Q6, foreman and human 2026-12-02).
2. Pernix SHALL NOT claim the security bar "no step an agent takes alone" is met while RR1 stands. Approval of this spec accepts RR1-RR5 (RR5 accepted under Q6, 2026-12-02) or answers Q3.

### Requirement 7: Tests

**User Story:** As the reviewer, I want each case pinned by a test with fakes, so that the fix holds and the old bug shows red on main.

#### Acceptance Criteria

1. Tests SHALL use fakes only: fake Orca (`pernix-orca --features fake`, `worktree.ps` agent rows and `terminal.list` scripted), scripted `ProcInfo` (`App::procs`), scratch HOME and data dirs, `ORCA_*` and `CLAUDE_CONFIG_DIR` unset by explicit `unset` lines. No live Orca, agent CLI, launchd or `~/.pernix`. No timing-dependent assertion: freshness uses the engine's test clock.
2. Cases, each red on main where behaviour changes (marked *):
   - **T1*.** Plain pane, claim present, fresh rows without the pane -> `Human`, `cli-human`; `pernix open` mints a session.
   - **T2*.** Plain pane, no claim -> `Human`.
   - **T3.** Agent pane (S1 row), claim -> verified agent, `cli-terminal`.
   - **T4.** Agent pane, env stripped (no claim, peer env without `ORCA_*`, ancestor shell with `ORCA_TERMINAL_HANDLE`) -> `InOrcaTerminalWithoutClaim`.
   - **T5.** Hand-started agent: no S1 row yet, no S2, ancestor image `claude` (S3) -> agent or refusal, never `Human`.
   - **T6.** Launched agent with row missing: S2 only -> not `Human`.
   - **T7.** Orca unavailable -> `agent-state-unknown`, never `Human`; same for rows older than 2 s after a failed `read_now`, and for a partial read missing the pane's worktree.
   - **T8.** Pane with a `done` row (agent exited, row kept) -> not `Human`; same pane after the row is gone and no S2/S3 -> `Human`.
   - **T9.** Peer inside Orca, handle not in `terminal.list` after one `read_now` -> refused, never `Human`.
   - **T10.** Outside Orca, no claim -> `Human` (regression guard, unchanged).
3. Evidence for the PR: green Build pipeline on macOS, Linux and Windows, plus one local macOS run of the touched crates' tests.

## Non-Functional Requirements

### Code Architecture and Modularity
- Decision stays in `pernix-api` `peer` + `routes.rs` `Who`; S1 lookup reads the published `snap.agents` section. No new Orca method (E1), no CLI change (NG4).
- `ProcInfo` gains what S2/S3 need (env key presence, image) through the existing scripted trait.

### Performance
- At most one `read_now` per human decision inside Orca, shared by concurrent requests via the existing rate limit. Outside-Orca path unchanged. No process spawn.

### Security
- Fail closed: every unknown -> refusal. Only a positive plain-pane verdict yields `Human` inside Orca.
- Claim headers never yield `Human` by themselves (R1.2).
- Residual risks RR1-RR5 stated (R6; RR5 accepted under Q6, 2026-12-02).
- An Orca app/host image only marks a peer inside Orca and never ends the ancestry walk: S2/S3 and holder agreement cover every same-uid ancestor above it (pre-PR review C1).

### Reliability
- Orca down: humans inside Orca refused with a clear message (R3.6); outside-Orca humans and the web UI unaffected.

### Usability
- Refusal text names the cause and the way out (R3.6). Panes kept as agent panes (R4.2, R4.3) are a stated cost.

## Decisions

- **D1. Authority = Orca agent rows (S1) plus local agent-only hints (S2, S3).** Rows are the only signal that covers every agent type, but lag hooks (E2). S3 closes hand-started agents without lag; S2 covers Orca launches before the first hook. Hints only add "agent" (R2.5), per foreman lean.
- **D2. Fail closed over usability** for unknown state (R3). Human loses CLI human actions inside Orca while Orca is down; keeps the web UI and outside terminals.
- **D3. Peer evidence, not claim, decides `Human`.** The claim is readable by any agent (`orca terminal list`); peer ancestry is not forgeable by an agent short of RR2/RR4.
- **D4. Reuse `worktree.ps`, no `agent.list` call.** Same data (E1), already parsed and fake-backed.
- **D5. `terminal.list` `agentIdentity` not used.** Title-settable, keeps completed sessions (E5).

## Open questions

1. [ ] **Q1. Pane with launch markers after its agent exits (R4.3).** S2 keeps an Orca-launched agent's terminal an agent pane forever. O1: accept (default, stricter). O2: drop S2 and rely on S1+S3 (pane turns plain once Orca drops the row; weaker before the first hook for unknown binaries). Human picks.
2. [ ] **Q2. Windows (NG3).** O1: keep today's refusal inside Orca on Windows (default). O2: own spec to read ancestor env on Windows (PEB read) and then apply this spec. Human picks.
3. [ ] **Q3. RR1, input injected by `orca terminal send`.** O1: accept as residual risk, same class as R4.11 (default). O2: extra gate for human-only actions from Orca panes (for example `pernix open` prints a code the human types in the web UI, or human-only actions limited to the `ui` channel via the R4.14 table). O3: ask Orca for an input-origin signal. O2 and O3 change scope; human picks.
