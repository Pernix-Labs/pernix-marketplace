---
status: approved
createdAt: 2026-12-02T19:36:30Z
updatedAt: 2026-12-02T23:30:00Z
approvedAt: 2026-12-02T19:50:00Z
---

# Design: Agent terminal identity

**Spec ID:** 2026-12-02-agent-terminal-identity
**Requirements:** [requirements.md](./requirements.md)

## Overview

Daemon decides `Human` vs agent for CLI-listener callers from peer ancestry plus Orca agent rows, not from the claim header. One new decision function `seat()` in `crates/pernix-api/src/routes.rs` feeds `Who` and `AckWho`. Plain Orca pane -> `Human`/`cli-human`. Agent pane -> claim verified as today or refused. Unknown -> refused, never `Human`.

Scope: daemon only (`pernix-api`, `pernix-engine` verify, `pernix-model` wire enum, one CLI output line). No new Orca method, no CLI claim change (NG4). Windows unchanged (Q2 O1).

## Rulings recorded (foreman, 2026-12-02, requirements approval)

- **Q1 -> O1.** Keep S2. Orca-launched pane stays agent pane after its agent exits (R4.3).
- **Q2 -> O1.** Windows keeps today's refusal inside Orca. Separate spec later.
- **Q3 -> open with human (thread `th_3e7cf06d77`).** Design assumes O1 (RR1 accepted as residual). The plain-pane `Human` verdict is made in one arm of one function (`seat()`, `Seat::Human` from `Pane::Plain`), so O2 changes that arm only (see "Q3 O2 hook").

- **Q4 -> accepted (foreman, 2026-12-02, design request-changes).** S3 list as written.
- **Design request-changes (foreman, 2026-12-02).** Env readability unproven on macOS 27 -> sections "Env readability", "Fallback when env is unreadable", manual case MT-PEER-3. Rest kept (single `seat()` arm, `AgentStateUnknown`, fake-clock freshness).

- **Q3 -> O1 (foreman + human, 2026-12-02).** RR1 accepted as residual.
- **Q5 -> O2 (foreman + human, 2026-12-02).** F4 not built: `Unseen` takes the agent path (today's refusal without a claim).
- **Q6 -> accepted (foreman + human, 2026-12-02).** RR5 accepted; requirements R6.1 lists it.
- **Pre-PR review C1 (2026-12-02).** An Orca app/host image only marks the peer inside; it never ends the walk. S2/S3 and holder agreement run on every same-uid process up to the walk end (root, boundary, cap), so an agent above a copied `Orca.app` path is still seen. The macOS bundle match stays unanchored: the real `Orca Agents` host runs from a per-user dir, and a hit can only make the verdict stricter.

requirements.md unchanged (approved) except R6.1 RR5 and one Security line (Q6, C1). F4 is not built (Q5 O2).

## Env readability

### Measured (this Mac, macOS 27.2.1 build 26B131, 2026-12-02)

Probe: `sysctl {CTL_KERN, KERN_PROCARGS2, pid}` (same call as `peer/macos.rs` `procargs`), Python ctypes script in the worker's scratch dir. **Caller = worker's sandboxed Bash (child of an Orca-launched `claude`), not pernixd.** Each target started with `FOO=1 ORCA_TERMINAL_HANDLE=t1` unless noted.

| Target | Signing | Env strings read | argv |
|---|---|---|---|
| `/bin/sleep`, `/bin/zsh -c 'sleep 5; :'`, `/usr/bin/perl -e` | Apple platform binary (`Platform identifier=27`) | 0 (buffer ends after argv) | yes |
| Orca pane login shell `-/bin/zsh -l` (real, ancestor) | platform | 0 | yes |
| ad-hoc signed C `sleep` (scratch build), same with hardened runtime | non-platform | 2 (`FOO`, `ORCA_TERMINAL_HANDLE`) | yes |
| Xcode `python3` (TeamIdentifier set) | non-platform | all | yes |
| Orca-launched `claude` 2.1.334 (real, ancestor) | non-platform | 73, incl. `ORCA_TERMINAL_HANDLE`, `ORCA_PANE_KEY`, `ORCA_AGENT_LAUNCH`, `ORCA_AGENT_LAUNCH_TOKEN` | yes |
| `Orca Agents` host (real, ancestor) | non-platform | 18 | yes |
| own process | non-platform | all | yes |

Rule that fits every row, foreman's probe included (`sleep` 0, five `-zsh` 0, launchd pernixd 18): **macOS 27 omits envp from `KERN_PROCARGS2` for Apple platform binaries; other same-uid targets return full exec-time env.** No error is returned: a redacted target looks like a process with an empty env. `kinfo` (uid, ppid, `p_comm`), `proc_pidpath`, `getsid`, argv: readable for every target above.

### Assumed (not measured)

- **pernixd as caller sees the same.** Basis: two different callers (foreman's Orca agent terminal, worker sandbox) gave identical per-target results, so redaction follows the target. pernixd is unsandboxed (plist has no sandbox key, `ProcessType Background`). Caller-side redaction for a launchd caller not excluded: MT-PEER-3 checks it.
- **`pernix` CLI is readable** (non-platform, like the ad-hoc C probe). So the peer's own env is readable, and today's peer code is not blind: in a plain pane the peer itself is the holder; `-zsh` reads as "no holder", which the walk already skips.
- **R4.3 (Q1 O1) still holds** when Orca puts `ORCA_AGENT_LAUNCH*` in the pane shell's env: the redacted shell passes it to the peer, whose env is readable. If Orca sets it only on the agent command line, the pane turns plain once its row drops (Q1 O2 behaviour). Not measurable without live Orca.
- **Linux:** `/proc/<pid>/environ` needs `PTRACE_MODE_READ_FSCREDS`: same uid and dumpable. No per-binary redaction. Yama `ptrace_scope` limits attach, not read. Non-dumpable target -> `EACCES` -> read error (existing fail-closed rules). systemd user unit sets no `ProtectProc`/`ProcSubset` (`pernix-svc/src/render.rs`). No Linux host measured.
- **Windows:** no env read (NG3, `Plat::Windows`). Unchanged.

### Consequences for the design

- **ER1. Empty env = hidden, not evidence.** `exec_env` returns `None` for a target with zero env strings (macOS redaction, Linux empty `environ`, `env -i`). A hidden process is neither holder nor non-holder, adds no S2. Not a read error (else every plain pane fails).
- **ER2. Holders = readable holders.** DA2 agreement runs over processes whose env is readable. In a plain pane: peer (`pernix`, handle) -> `-zsh` (hidden) -> `login` (foreign, skipped) -> `Orca Agents` (walk end). In an agent pane: peer -> `zsh -c` (hidden) -> `claude` (readable: handle, S2, S3) -> `-zsh` (hidden) -> ...
- **ER3. The peer's own env carries no more trust than the claim header.** Both are set by the peer's parent. Protection against a forged handle comes only from readable holders *above* the peer (the agent's own process) plus S2/S3. Every known agent image (`claude`, `codex`, `opencode`, `agy`, Node/Bun/Deno hosts) is non-platform, so its process stays a readable holder it cannot leave (short of RR2).
- **ER4. New residual RR5** (Security): agent made only of platform binaries (shell-script agent run by `/bin/bash`, `/usr/bin/perl`) has no readable process above the peer.

## Fallback when env is unreadable

Case: pernixd sees no env strings on any process in the chain (caller-side redaction, MT-PEER-3 step 1 fails), or the chain has no readable holder (peer run with `env -i` and only platform ancestors). Signals that remain readable (measured, any target): uid, ppid, session, `p_comm`, exe path, argv, controlling tty (`kp_eproc.e_tdev`).

| # | Signal | Gives | Forgery by an agent alone | Verdict |
|---|---|---|---|---|
| F1 | Image/argv (S3) | agent present in chain | Unknown binary, or platform interpreter (`/bin/bash` script): not matched. Cannot remove a matched image from its own chain (RR2 aside). | Kept. Adds agent only (R2.5). |
| F2 | Peer controlling tty vs Orca's pty for the pane | pane identity | Strong (tty fixed by session), but Orca exposes no pty path, pid or tty: `terminal.list` row has opaque `ptyId` only (`schema.rs`; bundle 1.4.285 has no `shellPid`/`ptyPid`/`ttyName`). Needs a new Orca method (out of scope, D4). | Rejected. Q5 notes O3-style ask to Orca. |
| F3 | Process start under the Orca pty host (`Orca Agents` image in chain) | inside Orca, not which pane | Not forgeable short of RR2. | Kept (already the `Inside` image rule). Not enough alone. |
| F4 | Claim's handle names the pane, checked against `terminal.list` + agent rows | pane identity + S1 | Any agent reads plain handles (`orca terminal list`) and sends a claim naming one. Defeated only by S1 (agent's own pane row is irrelevant: claim names another pane) and F1. So F4 security = F1 coverage: known agents refused, unknown or platform-only agents pass as `Human` (RR3 permanent, RR5). Per ER3, no weaker than the env path when no readable holder exists above the peer. | Not built (Q5 O2, 2026-12-02): `PaneRef::Unseen` takes the agent path. |

**F4 rule** (Not built (Q5 O2, 2026-12-02): `PaneRef::Unseen` takes the agent path.) (in `seat()`): `Inside { pane: PaneRef::Unseen, agent: false }` + complete claim -> treat the claim's handle as the pane handle -> `pane_state` -> `Plain` -> `Human`, `Agent` -> verify claim, `Unresolved`/`Unknown` -> refuse as for `Env`. No claim -> refuse (today). `Conflict` never falls back.

**If pernixd is caller-blind (MT-PEER-3 step 1 fails):** S2 is lost everywhere; R4.3 cannot hold (Q1 O1 degrades to O2); R2.4 env-stripped agent panes resolve by F1 only; RR3 has no time bound for unknown binaries. G1 still met via F4. Q5 asks the human to accept this or keep today's refusal (G1 unmet in that case).

**If Q5 is declined:** `Unseen` -> `Agent` path (today's refusal). G1 holds only where the peer's env is readable (expected case per measurement).

## Code Reuse Analysis

### Existing Components to Leverage
- **`peer::classify` + `ProcInfo`** (`crates/pernix-api/src/peer/mod.rs`): ancestry walk, uid rules, macOS foreign-uid skip, session-leader rule, Orca image rules, fail-closed. Extended, not replaced.
- **`peer::Os` env readers** (`peer/macos.rs` `env_value` over `KERN_PROCARGS2`, `peer/linux.rs` `env_value` over `/proc/<pid>/environ`): same buffer scan gains `ORCA_AGENT_LAUNCH*` presence.
- **`snap.agents`** (`pernix-orca` `Agent { pane_key, worktree_id, state, .. }` from `worktree.ps`, E1): S1 source. Already read, published, fake-backed.
- **`snap.worktrees.partial`** (`Partial`, from `truncated`/`hostScope.omittedHostIds`): R3.3.
- **`snap.catalog` installed agents** (`InstalledAgent.id`): S3 image names for Orca's launchable agents.
- **`Published::fresh` / `ages`** (`crates/pernix-engine/src/orca.rs`): per-section monotonic time of last good read, stamped with the read's start `now_ms` (`Reader::read`). R3.1 freshness.
- **`TermIndex::row`** (`crates/pernix-engine/src/verify.rs`): handle -> `terminal.list` row (`pane_key`, `recorded_pane_key`, `worktree_id`).
- **`App::orca.read_now` + `thread.unpark()`**, `Schedule::read_now` rate limit `READ_NOW_MIN_MS = 2 s`: one forced read shared by concurrent requests (R3.1, NFR performance).
- **`verified()`, `verify_claim()`**: agent path unchanged (R2.1).
- **`App::procs` test seam, `App::clock`** (`Clock::mono_ms`), daemon test `TestClock` and fake-orca fixtures (`terminal.list.json`, `worktree.ps.json`).
- **`Who::human_only`** and R4.14 channel table: unchanged.

### Integration Points
- **`Who::from_request_parts`, `AckWho::from_request_parts`** (R1.4): both call `seat()` first on `Listener::Cli`. `Listener::Ui` untouched.
- **Routes using `Who`**: every CLI route, incl. `MintSession` (`pernix open`), `start.rs`, `dag.rs` (agent-only, NG6: plain pane `Human` gets their existing human refusal), `/api/orca/read-now`.
- **Wire**: `VerifyReason::AgentStateUnknown` -> regenerated `web/src/api/VerifyReason.ts` (1 generated file).
- **CLI** `crates/pernix-cli/src/out.rs` not-verified printer: one way-out line (R3.6).

## Architecture

```mermaid
flowchart TD
    R[CLI-listener request] --> C["peer::classify(pid) walk"]
    C -->|Outside| O{claim?}
    O -->|no| H[Human, cli-human]
    O -->|yes| V["verified() R4.2, unchanged"]
    C -->|Unknown| U{claim?}
    U -->|no| X1[NotVerified PeerUnknown]
    U -->|yes| V
    C -->|"Inside{agent: true} or pane Conflict (S2/S3, holder mismatch, Windows)"| A{claim?}
    A -->|yes| V
    A -->|no| X2[NotVerified InOrcaTerminalWithoutClaim]
    C -->|"Inside{pane: Unseen, agent: false}"| G{"claim? (F4, Q5)"}
    G -->|no| X2
    G -->|"yes: claim handle"| F
    C -->|"Inside{pane: Env(h), agent: false}"| F{"agents+terminals fresh at t_req? (AGENT_FRESH_MS)"}
    F -->|no, Orca up| N["read_now once, wait <= CLAIM_WAIT"] --> F2{fresh now?}
    F2 -->|no| X3[NotVerified AgentStateUnknown]
    F -->|no, Orca down| X3
    F -->|yes| P["verify::pane_state(published, handle)"]
    F2 -->|yes| P
    P -->|Plain| H
    P -->|"Agent (S1 row)"| A
    P -->|"Unresolved (no terminal row)"| X2
    P -->|"Unknown (partial read missing worktree)"| X3
```

Layers: `peer` = OS facts (pure over `ProcInfo`). `verify::pane_state` = Orca facts (pure over `Published` + time). `routes::seat` = wait + combine. Each pure piece unit-tested with fakes.

### Design decisions

- **DA1. Classify every CLI request, claim or not.** R1.2 needs the peer to override a claim. Today claimed requests skip the walk. Cost: one walk per claimed request (NFR below).
- **DA2. Walk past the first `ORCA_TERMINAL_HANDLE` holder up to the Orca app/host image or walk end.** Closes a hole in a first-holder-only rule: agent runs `env ORCA_TERMINAL_HANDLE=<plain handle> pernix` -> first holder would be the forged peer. Rule: every same-uid *readable* holder (ER1, ER2) in the span must carry the same value, else `PaneRef::Conflict` (-> agent path). On macOS 27 the pane shell is hidden; the agent's own process (non-platform, ER3) is the holder that exposes a forged peer value. Stricter than the requirements' "first holder" definition, identical when values agree.
- **DA3. S2/S3 scanned on every same-uid process from peer to span end** (peer included). Requirements' span is peer..first holder; wider scan only adds agent verdicts (R2.5). Read error (not hidden, ER1) on an env or image above the first readable holder -> `agent: true` (fail toward agent), not `Unknown`, so today's `InOrcaTerminalWithoutClaim` reason holds. Errors at or below it stay `Unknown` (today).
- **DA4. Pane lookup moves from `classify` to `pane_state`.** `classify` drops its `&TermIndex` param and returns `PaneRef`. After a forced read the `TermIndex` may differ from the one at walk time; `pane_state` reads the current `Published`.
- **DA5. Freshness covers agents and terminals sections.** Pane mapping from a stale `terminal.list` can miss the current pane key and so miss an S1 row -> false `Human`. `read_now` forces all tiers, so one read refreshes both. Strictly adds refusals.
- **DA6. Claim + unknown state -> refuse, not claim-verify.** R3.2 literal. Agents launched by Orca carry S2 and hand-started known agents carry S3, so they take the agent path without needing rows; only unknown hand-started binaries hit this.
- **DA7. `AGENT_FRESH_MS = 2_000`** (`pernix-engine/src/verify.rs`, `pub const`). Equals `READ_NOW_MIN_MS`: a forced read is allowed once per window, so every request in a window can be served by one read. Measured against request arrival `t_req = app.clock.mono_ms()` taken at extractor entry: a read stamped `t >= t_req - AGENT_FRESH_MS` is fresh, so waiting never ages a request out. Not a timing-dependent test: both sides are `Clock::mono_ms` values; unit tests set `fresh[i]` and `now` explicitly, daemon tests use `TestClock` (moves only on `advance`). The real-time 25 ms poll + `CLAIM_WAIT` only bound wall cost; no assertion reads elapsed time.

## Components and Interfaces

### `peer` (`crates/pernix-api/src/peer/mod.rs`, `macos.rs`, `linux.rs`, `windows.rs`)
- **Purpose:** OS facts for one peer: inside Orca or not, agreed pane handle, agent hint (S2/S3).
- **Interfaces:**
  ```rust
  pub const LAUNCH_ENV: [&str; 2] = ["ORCA_AGENT_LAUNCH", "ORCA_AGENT_LAUNCH_TOKEN"];
  /// Agent executables (S3), plus `OrcaHint::agent_ids` (Orca catalog).
  pub const AGENT_IMAGES: [&str; 4] = ["claude", "codex", "opencode", "agy"];
  /// Interpreters whose argv[1] names the agent (Node-hosted `claude`, `codex`).
  const INTERPRETERS: [&str; 3] = ["node", "bun", "deno"];

  pub struct ExecEnv { pub handle: Option<Box<str>>, pub launch: bool }

  pub trait ProcInfo {
      fn uid(&self, pid: u32) -> io::Result<u32>;
      fn parent(&self, pid: u32) -> io::Result<Option<u32>>;
      /// Exec-time env: `ORCA_TERMINAL_HANDLE` value, any `LAUNCH_ENV` key present. Replaces `orca_env`.
      /// `Ok(None)` = hidden: zero env strings (macOS 27 platform binary, `env -i`), ER1.
      fn exec_env(&self, pid: u32) -> io::Result<Option<ExecEnv>>;
      fn session_leader(&self, pid: u32) -> io::Result<Option<u32>>;
      fn image(&self, pid: u32) -> io::Result<Image>;
      /// argv[1]; called only when the image basename is in `INTERPRETERS`.
      fn arg1(&self, pid: u32) -> io::Result<Option<Box<str>>>;
  }

  pub struct OrcaHint<'a> { pub install_dir: Option<&'a Path>, pub running: bool, pub agent_ids: &'a [InstalledAgent] }

  pub enum PaneRef {
      /// Value every same-uid readable holder agrees on, parsed.
      Env(Handle),
      /// Holder values disagree or malformed; Windows (no env read, NG3). Agent path, never F4.
      Conflict,
      /// macOS/Linux: inside by image, no readable holder (all hidden). F4 candidate (Q5).
      Unseen,
  }

  pub enum PeerClass {
      Outside,
      /// `agent`: S2 or S3 on any same-uid process in the span, or a read error above the first readable holder.
      Inside { pane: PaneRef, agent: bool },
      Unknown,
  }

  pub fn classify(pid: u32, me: u32, procs: &dyn ProcInfo, hint: &OrcaHint<'_>) -> PeerClass;
  ```
- **S3 match** (per process, same-uid only): basename in `AGENT_IMAGES` or `agent_ids`; or macOS exe path containing `/claude/versions/` (native Claude Code install names its binary by version); or basename in `INTERPRETERS` and `arg1` basename in the same set or `arg1` containing `/@anthropic-ai/claude-code/`. Exact, case-sensitive (Linux, macOS).
- **OS readers:** macOS `exec_env` = existing `KERN_PROCARGS2` scan, one pass for both keys, `None` when no env string follows argv; `arg1` = same buffer, first argv after argv[0] (argv readable on platform binaries too, measured). Linux `exec_env` = `/proc/<pid>/environ` scan, `None` when empty; `arg1` = `/proc/<pid>/cmdline` second NUL field. Windows: `exec_env` returns `Ok(None)` and `arg1` `Ok(None)`; `Plat::Windows` never calls them (no env, NG3), so Windows `Inside` always has `pane: Conflict` -> agent path = today.
- **Walk end:** first Orca app/host image hit (existing `inside()` image rules) or existing `End::{Root, Boundary, Cap}`. `Inside` iff any holder or image hit (unchanged verdict set).
- **Dependencies:** `pernix_orca::InstalledAgent`, `pernix_model::text::parse_handle`.
- **Reuses:** `Rules::classify`, `inside`, `same_uid`, `session`, uid skip rules, env parsers.
- **Doc comment:** module and `classify` residual-risk text replaced by R4.11 + RR1-RR5 and ER1 (R6.1, R5.2).

### `verify::pane_state` (`crates/pernix-engine/src/verify.rs`)
- **Purpose:** Orca facts for one handle at request time. Pure.
- **Interfaces:**
  ```rust
  pub const AGENT_FRESH_MS: u64 = 2_000;

  pub enum Pane {
      /// Fresh rows, terminal row found, worktree covered, no S1 row.
      Plain,
      /// S1: an agent row whose `paneKey` equals the row's `pane_key` or `recorded_pane_key`, any `state`.
      Agent,
      /// Handle not in `terminal.list` (R3.4).
      Unresolved,
      /// Not fresh at `t_req`, Orca not up, or partial read without the pane's worktree (R3.2, R3.3).
      Unknown { data_age_ms: Option<u64> },
  }

  /// Agents and terminals sections both read at or after `t_req - AGENT_FRESH_MS`, Orca `up`.
  pub fn rows_fresh(p: &Published, t_req: u64) -> bool;
  pub fn pane_state(p: &Published, handle: &str, t_req: u64, now: u64) -> Pane;
  ```
- **Order:** `!rows_fresh` -> `Unknown`; no `terms.row(handle)` -> `Unresolved`; `snap.worktrees.partial.is_some()` and row `worktree_id` not in `snap.worktrees.rows` -> `Unknown`; S1 hit -> `Agent`; else `Plain`. `data_age_ms` = agents section age at `now`.
- **Reuses:** `Published::ages`/`fresh`, `TermIndex::row`, `orca::up`.

### `routes::seat` (`crates/pernix-api/src/routes.rs`) — the single human decision
- **Purpose:** combine peer and pane facts into one verdict. Only place a CLI peer inside Orca becomes `Human`.
- **Interfaces:**
  ```rust
  enum Seat {
      Human,
      /// Verify the claim (`verified`, or `AckWho`'s churn path); no claim -> `InOrcaTerminalWithoutClaim { handle }`
      /// (`handle` named only when `TermIndex` knows it, as today). Outside + claim also lands here (R4.2, NG2).
      Agent { handle: Option<Handle> },
      Refuse(NotVerified),
  }
  async fn seat(app: &App, peer: Option<u32>, has_claim: bool, t_req: u64) -> Seat;
  ```
- **Table** (arms of one `match`):

  | `classify` | claim | Seat |
  |---|---|---|
  | `Outside` | no | `Human` |
  | `Outside` | yes | `Agent` |
  | `Unknown` or no pid | no | `Refuse(PeerUnknown)` |
  | `Unknown` or no pid | yes | `Agent` |
  | `Inside{agent: true}` or `Inside{pane: Conflict}` | any | `Agent` |
  | `Inside{pane: Unseen, agent: false}` | no | `Agent` (-> `InOrcaTerminalWithoutClaim`, today) |
  | `Inside{pane: Unseen, agent: false}` | yes | F4 (Q5): `pane_state` on the claim's handle, rows below; Q5 declined -> `Agent` |
  | `Inside{pane: Env(h), agent: false}` | any | by `pane_state` after freshness wait |
  | ... `Plain` | any | `Human` (claim ignored, R1.2) |
  | ... `Agent` | any | `Agent` |
  | ... `Unresolved` | any | `Refuse(InOrcaTerminalWithoutClaim { handle: None })` |
  | ... `Unknown{age}` | any | `Refuse(AgentStateUnknown, age)` |

- **Wait:** `!rows_fresh(published, t_req)` and `orca::up` -> set `read_now`, `unpark`, poll every 25 ms up to `CLAIM_WAIT` until `rows_fresh(app.published(), t_req)`. Orca not up -> no wait. At most one forced read per `READ_NOW_MIN_MS` (existing limiter).
- **Callers:** `Who` (`Listener::Cli`): `Human` -> `Who { Human, CliHuman }`; `Agent` + claim -> existing `verified` + assignee override; `Agent` without claim -> refusal; `Refuse` -> `ApiError::NotVerified`. `AckWho`: claim present -> `seat()` first; `Human` -> human `Who`; `Agent` -> existing churn-aware `verify_claim`; claim absent -> `Who` (unchanged delegation). `peer_who` removed (folded into `seat`).
- **Q3 O2 hook:** O2 = change the `Plain -> Human` arm only (e.g. mark `Who` as from an Orca pane and require web confirmation in `Who::human_only`, or map it to a channel the R4.14 table restricts). No other site decides `Human` for an in-Orca peer.

### Wire and CLI
- `pernix-model::wire::VerifyReason::AgentStateUnknown` (kebab `agent-state-unknown`), `data_age_ms` in `NotVerified`. Regenerate `web/src/api/VerifyReason.ts`.
- `pernix-cli/src/out.rs`: for `agent-state-unknown`, `in-orca-terminal-without-claim`, `peer-unknown` print `  human: use a plain Orca terminal once Orca answers, a terminal outside Orca, or the web UI` after the existing reason and data-age lines (R3.6). Existing out.rs expectation for in-orca refusal gains the line.

## Data Models

```
ExecEnv           { handle: Option<Box<str>>, launch: bool }          // peer, per process; Option<ExecEnv> = hidden (ER1)
PeerClass::Inside { pane: PaneRef, agent: bool }                      // was { handle: Option<Handle> } (TermIndex-named)
PaneRef           Env(Handle) | Conflict | Unseen                     // peer, ER2, F4
OrcaHint          { install_dir, running, agent_ids: &[InstalledAgent] }
Pane              Plain | Agent | Unresolved | Unknown { data_age_ms } // verify
Seat              Human | Agent { handle } | Refuse(NotVerified)      // routes, private
VerifyReason      + AgentStateUnknown                                 // wire, TS regenerated
```
No store, history or event change. Channel set unchanged (`cli-human` for plain-pane human).

## Error Handling

### Error Scenarios
1. **Orca unavailable / unsupported.** `pane_state` -> `Unknown`, no wait. User: `not-verified`, `reason: agent-state-unknown`, way-out line. Outside-Orca humans and web UI unaffected.
2. **Forced read fails or takes over `CLAIM_WAIT`.** Same refusal with data age.
3. **Partial `worktree.ps` without the pane's worktree.** `Unknown` -> same refusal.
4. **Handle not in `terminal.list` after fresh read.** `Unresolved` -> `in-orca-terminal-without-claim` (R3.4).
5. **Holder values disagree / malformed handle.** `Conflict` -> agent path: claim verified (agent) or `in-orca-terminal-without-claim`.
6. **Env or image read error at/below first readable holder.** `Unknown` -> `peer-unknown` (no claim) or claim verify (unchanged). Above it -> `agent: true`.
7. **Env hidden on every process (ER1).** `Unseen`: claim -> F4 (Q5), no claim -> `in-orca-terminal-without-claim`. Not an error, not `peer-unknown`.
8. **pernixd caller-blind on macOS (MT-PEER-3 step 1 fails).** Every Orca peer is `Unseen` -> F4 or, Q5 declined, today's refusal. Degradations listed under "Fallback".
7. **Plain pane, agent-only route (`start`, `dag`).** `Human` -> their existing human refusal (NG6).

## Security

- `Human` inside Orca only from `Pane::Plain`: needs `PaneRef::Env` (or F4 claim handle with `Unseen`, Q5), no S2/S3 anywhere in the same-uid span, fresh rows, terminal row found, worktree covered, no S1 row.
- Claim header never yields `Human` and never blocks it in a plain pane (R1.2, D3).
- Stripped env (`unset ORCA_*`, `env -i`): the agent's own readable process (non-platform, measured for `claude`) still holds the handle and S2; agent image still in chain (S3) -> agent path (R2.4, G3). Hidden shells between add nothing (ER1).
- Forged `ORCA_TERMINAL_HANDLE` on a descendant: mismatch with the agent's own readable process -> agent path (DA2, ER3).
- Env trust (ER3): the peer's env and the claim header are equally parent-controlled. Only readable processes above the peer, S2 and S3 resist forgery. Measured readability: "Env readability".
- **Residual risks (R6, for the human):**
  - **RR1.** Agent runs `orca terminal send --terminal <plain handle> --text "pernix ..." --enter` (or `create` then `send`). Runs under a plain pane's shell -> `Human`. Standard Orca agent command; Pernix cannot tell typed from injected input. Accepted under Q3 O1 pending the human; O2 hook above.
  - **RR2.** Detach (double fork + `setsid` + cleared env; launchd, `at`, cron, AppleScript Terminal window) -> `Outside` -> `Human`. Unchanged R4.11.
  - **RR3.** Unknown agent binary started by hand in a plain pane (not in `AGENT_IMAGES`, not in Orca catalog, no S2) acts as `Human` until its first hook row is read (bounded by hook lag + `AGENT_FRESH_MS`).
  - **RR4.** Same-user process with debugger rights rewrites an ancestor's env region -> defeats S2 and pane mapping. Same class as R4.11.
  - **RR5 (new, ER4; needs human acceptance, Q6).** Agent whose every process above the peer is an Apple platform binary (shell-script agent under `/bin/bash`, `/bin/zsh`, `/usr/bin/perl`; macOS 27): env hidden, image not in S3, so `env ORCA_TERMINAL_HANDLE=<plain handle> pernix` (or, with F4, a claim naming that handle) -> `Human` once rows show no S1 for that pane. Same step on Linux is caught (env readable). If pernixd is caller-blind, RR5 covers every agent not matched by S3.
- The security bar "no step an agent takes alone" is **not met** while RR1 stands (R6.2).

## Performance

- Claimed CLI requests now walk ancestry (DA1): per hop `sysctl` + `KERN_PROCARGS2` (macOS) or 2-3 `/proc` reads (Linux), typically 3-6 hops. `arg1` read only for interpreter images. No spawn. Allocation: existing per-hop procargs buffer.
- Inside-Orca human decision: zero or one forced read per `READ_NOW_MIN_MS`, shared. Outside-Orca no-claim path: unchanged cost.

## Testing Strategy

Fakes only (R7.1): scripted `ProcInfo` tables, fake-orca fixtures (`terminal.list.json`, `worktree.ps.json` agent rows, fail script), `TestClock`, scratch HOME/data dirs, `unset ORCA_*` and `unset CLAUDE_CONFIG_DIR` lines. No live Orca, agent CLI, launchd, `~/.pernix`.

### Unit Testing
- **`peer/mod.rs` (`Table` extended with `launch`, `arg1`):** holders agree -> `handle`; forged lower holder -> `Conflict`; `launch` on peer, mid, pane shell -> `agent`; images `claude`, catalog id, `node` + `arg1 .../bin/claude`, macOS `/claude/versions/2.1.0` -> `agent`; read error above first readable holder -> `agent: true`, below -> `Unknown`; hidden env (`None`) on shells -> skipped, peer holder alone -> `Env(h)`; hidden peer + hidden shells + host image -> `Unseen`; peer forged `h2`, hidden shell, readable `claude` holder `h1` -> `Conflict` + `agent`; walk stops at Orca host image; every existing verdict test still green (reason set unchanged). Windows: `Inside { pane: Conflict, agent: false }` only.
- **`macos.rs`/`linux.rs` parsers:** `exec_env` finds handle and launch keys in one buffer; argv-only buffer (measured shape: `argc 2`, `/bin/sleep`, `sleep`, `20`, nothing after) and empty `environ` -> `None`; `arg1` from procargs/cmdline incl. empty argv0.
- **`routes.rs` `seat` table:** `Unseen` + claim -> F4 arm (`Plain` -> `Human`, S1 -> `Agent`), `Unseen` no claim -> refusal, `Conflict` + claim never F4. Behind no flag: Q5 declined deletes the F4 arm and its tests.
- **`verify.rs` `pane_state` / `rows_fresh`** (existing `published()` helper, `NOW`, explicit `fresh` stamps): fresh boundary `t = t_req - AGENT_FRESH_MS` fresh, `-1` stale; agents fresh + terminals stale -> `Unknown`; S1 via `pane_key` and via `recorded_pane_key`, `done` state -> `Agent`; partial with/without worktree; `Unavailable` -> `Unknown`; missing row -> `Unresolved`.
- **`out.rs`:** way-out line for the three reasons, not for others.

### Integration Testing (`crates/pernix-daemon/tests/actors.rs`, scripted `procs`, fake-orca, `TestClock`)
Requirements R7.2 cases; `*` = red on main.
- **T1\*** plain pane (holders = `h`, terminal row `h`, `worktree.ps` without pane), claim present -> `Human`/`cli-human`; `POST` mint session (`pernix open` path) succeeds.
- **T2\*** same, no claim -> `Human`.
- **T3** S1 row for pane, claim -> agent, `cli-terminal`.
- **T4** env stripped: peer no env, ancestor shell holder, agent image `claude` between -> `in-orca-terminal-without-claim`.
- **T5** hand-started: no row, no launch, ancestor `claude` -> agent/refusal, not `Human`.
- **T6** launch marker on pane shell, no row -> not `Human`.
- **T7\*** (reason changes) fake-orca unavailable -> `agent-state-unknown`; fresh read failing after `TestClock::advance(AGENT_FRESH_MS + 1)` -> `agent-state-unknown`; partial `worktree.ps` missing worktree -> `agent-state-unknown`.
- **T8\*** `done` row -> not `Human`; rewrite `worktree.ps.json` without it, forced read -> `Human` (second half red on main).
- **T9** holder handle absent from `terminal.list` after read -> refused, never `Human`.
- **T10** outside, no claim -> `Human` (regression).
- **T11** (F4, Q5) scripted chain all hidden + `Orca Agents` host image, claim naming plain pane -> `Human`; same with `claude` image in chain -> agent; claim naming an S1 pane -> agent.
- Existing `peer_inside_orca_without_claim_is_refused` stays green (reexec chain has no terminal row for `handle("42")` -> `Unresolved`/agent path).

### End-to-End / manual
- **MT-PEER-3 Env readability as pernixd sees it** (new, human-only, read-only, before tasks approval). Uses today's released daemon: a claim-less request whose chain holds `ORCA_TERMINAL_HANDLE` in a readable env is refused `in-orca-terminal-without-claim`; one where pernixd reads no holder passes as `Human` (`peer_who`, any value counts). The CLI sends no claim without all three `ORCA_*` vars.
  - Preconditions: service running (MT-SVC-1); a plain Terminal.app window, not Orca; `env | grep '^ORCA_'` prints nothing.
  - Step 1 (peer env, non-platform `pernix`): `env ORCA_TERMINAL_HANDLE=probe $HOME/.local/bin/pernix system; echo "exit $?"`. Expected: refused `in-orca-terminal-without-claim`, nonzero exit. System status printed instead -> pernixd is caller-blind: Q5 decides.
  - Step 2 (platform shell holder): `env ORCA_TERMINAL_HANDLE=probe /bin/zsh -c 'unset ORCA_TERMINAL_HANDLE; $HOME/.local/bin/pernix system; echo "exit $?"'`. Expected (measured rule): status printed, `exit 0` (zsh hidden). Refusal -> pernixd reads platform env too: record, no design change.
  - Step 3 (optional, non-platform holder; skip unless `xcode-select -p` prints a path): `env ORCA_TERMINAL_HANDLE=probe /usr/bin/python3 -c 'import os,subprocess as s; e=dict(os.environ); e.pop("ORCA_TERMINAL_HANDLE"); s.run([os.path.expanduser("~/.local/bin/pernix"),"system"],env=e)'`. Expected: refused (python holder readable).
  - Undo: none (read only). Record: outputs, macOS version and build, under "MT-PEER-3" in this spec's journal; no user names or home paths.
- **MT-PEER-4 Plain Orca pane is the human** (after implementation; replaces the old "MT-PEER-1 updated" item): human runs `peer_live_chain` in a plain Orca pane (expect `Inside{pane: Env(h), agent:false}`), and `pernix open` there (session minted); from inside an agent's shell (expect `agent: true`), confirming real image/argv forms for S3. Human-only, never run by workers (no live Orca in gates).
- PR evidence: green Build pipeline macOS/Linux/Windows + one local macOS run of `pernix-api`, `pernix-engine`, `pernix-daemon`, `pernix-cli`, `pernix-model` tests.

## Amendments (R5; edits land in tasks)
- `docs/specs/2026-11-21-engine-api/requirements.md` Requirement 4: one pointer line naming this spec (R4.2, R4.8, R4.9, R4.10, R4.11 amended per requirements R5.1).
- `docs/specs/2026-11-21-engine-api/design.md` DE6: same pointer (Orca list now needed for in-Orca `Human`).
- `crates/pernix-api/src/peer/mod.rs` doc comments: residual list R4.11 + RR1-RR5, ER1 hidden-env rule.
- `docs/test-cases/product/MT-PEER-3-env-readability.md`, `MT-PEER-4-plain-orca-pane.md` (above). `peer_live_chain` prints `exec_env` per hop as `hidden`/`handle`/`launch`.

## Open questions

1. [x] **Q3 (human, thread `th_3e7cf06d77`).** RR1 accepted (O1) vs O2 gate. Design is O1; O2 touches only the `Plain -> Human` arm of `seat()`. Resolved: O1.
2. [x] **Q4. S3 image list.** Accepted (foreman, 2026-12-02).
3. [x] **Q5. F4 fallback = requirement change (human).** F4 lets the claim's handle locate the pane when no readable holder exists. Conflicts with requirements Definitions "Peer pane" (first exec-time env holder), D3 and Security "claim headers never yield `Human` by themselves" (F4 still needs host image, no S3, fresh rows, no S1, but the pane comes from the claim). Needed amendment: Definitions "Peer pane" += "or, when no process in the chain has readable env, the complete claim's handle"; D3 and Security note F4. If MT-PEER-3 step 1 shows pernixd caller-blind, F4 also degrades R2.4 (S3 only), R4.3 (Q1 O1 -> O2 in effect) and RR3 (no time bound). O1: amend requirements, keep F4. O2: drop F4 (`Unseen` -> refusal); G1 then holds only where pernixd reads the peer's env (expected per measurement). Recommendation: run MT-PEER-3 first; step 1 refused -> O2 (F4 unused in practice, smaller change); step 1 passes -> O1. Resolved: O2, F4 not built.
4. [x] **Q6. RR5 (human).** Platform-binary-only agent on macOS 27 passes as `Human` in a plain pane it names. Not in requirements R6.1 list; accepting it extends R6.1 (requirement change, same amendment as Q5). Resolved: accepted, R6.1 extended.

## Links

- Requirements: [requirements.md](./requirements.md)
- Amended: `docs/specs/2026-11-21-engine-api/requirements.md` R4.2, R4.7-R4.11; `design.md` DE6
- Code: `crates/pernix-api/src/peer/`, `crates/pernix-api/src/routes.rs` (`Who`, `AckWho`, `peer_who`, `verified`), `crates/pernix-engine/src/verify.rs`, `crates/pernix-engine/src/orca.rs` (`Published`), `crates/pernix-orca/src/schedule.rs` (`READ_NOW_MIN_MS`)
- Tests: `crates/pernix-daemon/tests/actors.rs`, `docs/test-cases/product/MT-PEER-1-human-terminal-cli.md`, MT-PEER-3/4 (above)
- Probe used for "Env readability": worker scratch script (not committed), `sysctl KERN_PROCARGS2` via ctypes, same parse as `peer/macos.rs` `env_value`.
