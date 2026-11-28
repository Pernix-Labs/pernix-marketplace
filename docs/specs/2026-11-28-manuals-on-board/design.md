---
status: approved
createdAt: 2026-11-28T11:00:32Z
updatedAt: 2026-11-28T11:15:38Z
approvedAt: 2026-11-28T11:10:03Z
---

# Design: manuals-on-board

**Spec ID:** 2026-11-28-manuals-on-board
**Requirements:** [requirements.md](./requirements.md)

## Overview

Two new manual sources under `src/pernix/`, one version bump, one test file, one test-helper extension, one line in an M1 test, three MT files. No crate, `web/`, `xtask/`, generator or CI change.

| Source | Emits | Req |
|---|---|---|
| `src/pernix/agents/pernix-foreman.src.md` | `pernix/agents/pernix-foreman.md`, `pernix/opencode/agents/pernix-foreman.md`, `pernix/agy/agents/pernix-foreman.md` | R1-R8, R13 |
| `src/pernix/skills/pernix-coordinator/SKILL.src.md` + `resume.md` (asset) | `pernix/{,opencode/,agy/}skills/pernix-coordinator/{SKILL.md,resume.md}` | R1-R4, R6, R9-R13 |
| `src/pernix/VERSION` `0.0.3` -> `0.0.4` | `pernix/.claude-plugin/plugin.json` | R1.6 |
| `tests/unit/pernix-manuals.test.mjs` (new) | none | R1-R16 |
| `tests/helpers/cli-forms.mjs` (extended) | none | R15 |
| `tests/unit/pernix-skill.test.mjs` one assertion (DD13) | none | R17.3 |
| `docs/test-cases/product/MT-MAN-{1-claude,2-opencode,3-agy}.md` | none | R16 |

Sources ported, read as text at claude-marketplace `origin/main` `04f90f9` (VERSION `1.5.0`, sha256 `acb57a71…`):

| File (under `src/spec-workflow-orca/`) | Bytes | sha256 |
|---|---|---|
| `agents/orca-spec-foreman.src.md` | 31 556 | `fd4036682f1b7e830a1c22f57cbe0f43c433754652e2438f6ba148c8d5bbd33a` |
| `agents/orca-spec-foreman.agy.src.md` | 31 934 | `49a8a39e9abedf1074efc6928600b9bc091e3a399d425c40f3844a63c7db1314` |
| `skills/orca-spec-workflow/SKILL.src.md` | 23 723 | `9d40389ad3fea9a64f891cef4280a7f883cb7077b562aba0b34529d34c63410d` |
| `skills/orca-spec-workflow/SKILL.agy.src.md` | 23 997 | `bf25c46a3b1c63743d219e3128264197c400f14d313df9f86ed3dfc36fc9fbb6` |
| `skills/orca-spec-workflow/references/supervised.md` | 5 140 | `ace5db6ab4ebc24aee6b2e2fb3b0fde29a9377defb33bf79e921a64f48982bc7` |
| `skills/orca-spec-workflow/references/resume.md` | 5 707 | `0f2c05015098e2a75607af2c0e584114ebc687b4847d5f173d8b47e8757d07ef` |
| `skills/orca-spec-workflow/references/resume.agy.md` | 5 752 | `702a3002afbbb7ffc3a34898c10ae5c12db2c4172b2874ce1b7b19fa41f09f7f` |

Every `.agy` delta in 1.5.0 is watcher text (`orca-inbox-tail`, `run_command`, `BypassSandbox`, re-arm on completion). The watcher is gone, so the deltas vanish: no harness override (DD1).

## Code Reuse Analysis

### Existing Components to Leverage
- **`scripts/build.mjs`**: agents (`agents/<name>.src.md`, body-only overrides), skills with assets (`walkFiles` copies `resume.md`), `--check`. No change.
- **`scripts/lib/emit.mjs` `emitAgent`**: Claude keeps `model` from `claude-model`, `color`; OpenCode gets `mode: all` (delegation allowed, primary start allowed). No `tools` field: all tools (1.5.0 had none either).
- **`tests/helpers/cli-forms.mjs` `FORM_WORDS`, `formOf`**: R15.1 as M1.
- **`tests/helpers/isolated-env.mjs` `isolatedEnv`, `scratchDir`**: the one spawn (`build.mjs --check`).
- **`tests/unit/pernix-skill.test.mjs`** file-local `codeTexts`, `commands`, `declaredFlags`, section regex: same logic moved into the helper as exports (DD12). M1 test keeps its own copies (untouched except DD13).
- **CLI sources as text**: `crates/pernix-cli/src/forms.rs`, `cli.rs`, `watch.rs` `HELP`, `exit.rs` (`Local`, `ErrorKind`, `Start`, `Worker`, `SPEC_HELP`), `crates/pernix-model/src/wire.rs` `EventKind`.
- **M1 `pernix` skill**: Reach, Claim, Items, Docs, Threads, Gates, Doorbell, Exit codes, Never. Manuals point to it and name only the commands each step runs (R14.1).

### Integration Points
- **pernixd doorbell** (watch-doorbell DB3): `orchestration send --from pernix --to run:<id>|<handle> --type status`. Reaches the foreman and C as ordinary Orca mail, so it arrives through Orca's native wake and in `orca orchestration check` output. The doorbell entry handles that message.
- **`pernix item start`** (assignee-start): runs `worker-start` with placement in the caller, writes the assignment record (`dispatch`, `task`, `handle`, `worktree`), writes the start prompt. Prompt first line `You are the coordinator (assignee) of Pernix Spec item` (unchanged by Q2's one-off).
- **`pernix spec *`, `pernix worker *`** (spec-engine): print the next `orca orchestration worker-start` line; C runs it.
- **Watch lines** (`crates/pernix-engine/src/kind.rs`): kinds `created status field assign attach doc changes-requested note thread-open thread-post thread-state review qa pr override ruling lww report attention dag`. Start request = `assign` line, summary `start requested for <agent> · <model>`. Escalation = `dag` line ending `| decide: pernix spec event <id> override --coord <c> --reason "<text>"`.
- **Item JSON** (`wire.rs` `ItemView`): `status`, `deps`, `flags`, `autoMerge`, `autoApprove`, `pr.permission`, `assignments[].dispatch`, `threads`, `history`, `dag.coords[]` (`task`, `agent`, `model`, `effort`, `isolation`).

## Architecture

```mermaid
graph TD
  subgraph src/pernix
    F[agents/pernix-foreman.src.md]
    C[skills/pernix-coordinator/SKILL.src.md + resume.md]
    S[skills/pernix/SKILL.src.md M1, unchanged]
  end
  B[scripts/build.mjs] --> F & C
  B --> E1[pernix/agents + opencode/agents + agy/agents]
  B --> E2[pernix/skills + opencode/skills + agy/skills]
  F -. load first .-> S
  C -. load first .-> S
  T[tests/unit/pernix-manuals.test.mjs] -- reads text --> E1 & E2
  T -- reads text --> CLI[crates/pernix-cli/src: forms.rs cli.rs watch.rs exit.rs]
```

Runtime, no process between wakes:

```mermaid
sequenceDiagram
  participant H as Human (UI threads)
  participant D as pernixd
  participant O as Orca
  participant F as Foreman
  participant C as Coordinator
  H->>D: Start, approve, post
  D->>O: send --from pernix --to run:<F run> (doorbell)
  O-->>F: native wake
  F->>O: orca orchestration check --full --json
  F->>D: pernix watch --drain
  F->>D: pernix item start <id> (worker-start inside)
  D->>O: doorbell to C on doc / changes-requested / dag lines
  O-->>C: native wake -> check -> pernix watch --drain
  C->>O: orca orchestration ask (Q1)
  O-->>F: native wake (question)
  F->>O: orca orchestration reply --id <msg_id>
  F->>O: send --to dispatch:<C dispatch> --type question "FOREMAN: answer <msg_id> re: <question subject>"
  O-->>C: native wake -> check -> reply --id <msg> "ack" -> act
```

### Design decisions

- **DD1. Names, files, no overrides.** Agent `pernix-foreman`, skill `pernix-coordinator` (I1). No `*.opencode.src.md` or `*.agy.src.md`: the turn-end wake (LM2), the agy `orca` prompt (L5) and Codex (NG7) are one sentence each, written once. Agent frontmatter: `name`, `description`, `claude-model: opus`, `color: yellow`. `memory` dropped: Q3 allows one state file. Skill frontmatter: `name`, `description`, `user-invocable: true`; no `disable-model-invocation`, no `allowed-tools`.
- **DD2. Descriptions.**
  - Foreman: `Pernix foreman: the human's single contact across Pernix items. Start directly as a primary agent in Claude Code, OpenCode or Antigravity; never delegate to it.`
  - Coordinator: `Coordinator manual for a Pernix Spec item. Use when you are the coordinator (assignee) of a Pernix Spec item, when your start prompt's first line is "You are the coordinator (assignee) of Pernix Spec item", or when you drive a Spec item through requirements, design, tasks and implementation with Orca workers.` (310 chars.)
- **DD3. Wakes (R3).** `## Wakes` holds exactly `### Mail wake`, `### Doorbell wake`, `### Human-started turn`, in that order, in both manuals. The doorbell is Orca mail, so Orca's wake always names `orca orchestration check`; the doorbell entry applies to each `check` message from `pernix` whose subject is the Doorbell text, at most one `pernix watch --drain` per `check` batch.
  - Mail wake (pinned order): `orca orchestration check --full --json`, handle every message, run it again until it returns none; then `pernix worker sweep --run <run>`; then retry each failed post with the same `--key`; then end the turn. `check` fails -> Resume, restart.
  - Doorbell wake (pinned order): `pernix watch --drain`; handle each line by its `<kind>` (`## Watch lines`); drop a line whose `<item> <key>/<group>` repeats; stop at `pernix: caught up`; then retry each failed post with the same `--key`. Quotes the M1 ```` ```text ```` block (subject, body) byte-equal to `HELP`.
  - Human-started turn: answer in the terminal in plain full sentences; later news goes to an item thread.
  - Idle sentence, both manuals, in `## Wakes`: `Between wakes, end the turn with nothing running: no sleep, no loop, no polling.`
  - Harness sentence, both: `Claude wakes on the mail. OpenCode and agy take the wake at turn end. Codex gets no doorbell: its sandbox blocks orca. There is no workaround.` Plus agy: `agy may ask before it runs orca: approve it.`
  - Subscriptions: foreman `pernix watch --board --drain` once at First action (optional `--project <key>` or `--repo <key>`, kept by the daemon); C: `You are auto-watched on your item as its assignee. Add nothing.`
  - Start prompt (Q2): C text `Ignore a start-prompt line that tells you to stream the watch: run pernix watch --drain on a doorbell only.` (no bare `pernix watch` substring, so R2.2 holds whatever the prompt says).
- **DD4. Watch-line rules (R3.4).** `## Watch lines`, one bullet per kind, bullet starts `` - `<kind>` ``. Last bullet: `- Other kinds: read, no action.`

| Kind | Foreman rule | C rule |
|---|---|---|
| `created` | `by=human` in Planned -> start sweep. Else nothing. | - |
| `status` | to Done or Abandoned -> start sweep (D6). Else nothing. | - |
| `assign` | `start requested` -> `pernix item start <id>` unless a rule refuses; refused -> reply on the item (R8.3). | - |
| `doc` | `<doc> submitted` -> `## Gates` (R7.1). Approved or reset -> nothing. | approved -> next phase; `tasks` approved -> `pernix spec materialize <id>`; reset -> wait. |
| `changes-requested` | nothing (C acts). | run the `read:` command, notes verbatim to A (R7.5). |
| `thread-open`, `thread-post` | `by=human` -> read (`pernix item show <id> --json`), reply in that thread; a decision -> `pernix item ruling <id> --quote "<verbatim>"`, act. `by=` agent -> nothing unless context helps the human. | thread C opened on directive -> handle replies there; else nothing (foreman's). |
| `thread-state` | resolved by human -> close note is the decision, as above; reopened -> read. | same, C's own threads only. |
| `review`, `qa` | round cap held (`waiting: foreman`) -> `pernix item override <id> --reason "<text>"` within authority, else thread to the human (R7.7). | - |
| `pr` | CI green, verdict pending -> `## PR verdict`. | - |
| `dag` | `escalated` -> `pernix spec event <id> override --coord <c> --reason "<text>"` within authority, else thread to the human (R7.7). | foreman `override` -> resend `pernix spec event <id> verify-done --coord <c> --verdict reject --requests-file <f>` (mints the rework, spec-engine D7). |
| `override` | - | review or QA cap lifted -> start the next round (R11.3). |
| `attention` | dead worker -> halt rule (R8.6). | dead worker -> worker failure (R10.4). |

  `assign` is added to R3.4's foreman list: the start-request line has kind `assign` (kind.rs). Listed deviation.
- **DD5. Board state (R5, Q3, Q4).** Foreman `## Board state`:
  - Proposal awaiting go: `pernix item create … --status draft`; human-asked work: `--status planned`.
  - Hold with a start condition: Planned + `pernix item dep add <id> <target> --until <start|implement|merge>`.
  - Dispatched = started item. Candidate = Draft item. Human-owned = `pernix item start <id> --human`. Human ruling on an item = `pernix item ruling <id> --quote "<verbatim>"`. Thread field = item thread.
  - Spawn rows = assignment records `pernix item start` writes; read `pernix item show <id> --json`; never copy dispatch ids, handles or timestamps.
  - Item history replaces item log lines; non-item events are not recorded (Q4).
  - State file (Q3, interim deviation): `.pernix-foreman/foreman.md` under cwd, written only by the foreman. Format:
    ```markdown
    # Pernix foreman
    foreman run: <run id>
    charter: <path the human gave>

    ## Standing rulings
    - <YYYY-MM-DD> human: "<verbatim>"
    ```
    No item, spawn or plan state. A ruling about one item goes to `pernix item ruling`; a ruling that outlasts items goes here. The M1 guard leaves it writable: segment `.pernix-foreman` is not `.pernix`.
- **DD6. Q1 path (R12).** C `## Foreman`:
  ```sh
  orca orchestration ask --question "<question; blocked coords: X,Y; doc path>" --options "<a,b>" --timeout-ms 60000 --json
  ```
  `.result.answer` present -> act. Else note `<msg_id>` = `.result.messageId`, keep working on coords the question does not block. A `question` mail whose subject starts `FOREMAN: answer <msg_id>` -> `orca orchestration reply --id <msg> --body "ack" --json`, act on its body; a second answer for a `<msg_id>` already acted on -> ack, nothing more. Any other `FOREMAN:` question -> ack, act (R12.3).
  Foreman `## C traffic`, on C's `question`: decide; `orca orchestration reply --id <msg_id> --body "<answer>" --json`; then `orca orchestration send --to dispatch:<C dispatch> --type question --subject "FOREMAN: answer <msg_id> re: <question subject>" --body "<answer>" --json` (AM1). `<question subject>` = the subject of C's question as `orca orchestration check --full --json` shows it. `<C dispatch>` = the open assignment's `dispatch` in `pernix item show <id> --json`. Product change -> answer `thread: <reason>`; C opens the thread on its item (R6.5).
- **DD7. Q7 merge line (R8.7).** Foreman `## PR verdict` holds exactly one merge-permission line. It is the only text Q7 changes, and the test pins it as const `MERGE_LINE` in `tests/unit/pernix-manuals.test.mjs` test `merge permission line`. A Q7 ruling changes that one manual line and that one const.
  - O1: `- Merge permission: merge only when the item has \`autoMerge\` true or \`pr.permission\` set in \`pernix item show <id> --json\`; otherwise record the verdict and leave the merge to the human.`
  - O2: `- Merge permission: merge after the independent Code Review and your own requirement check, whatever the item's \`autoMerge\`.`
  - Implementation writes the ruled option. If Q7 is still open at implementation, it writes O2 (the standing ruling 2026-11-23 in force) and closeout lists it.
  - Rest of `## PR verdict`, unchanged by Q7: `gh pr view <n>`, `gh pr diff <n>`, `gh pr checks <n>`; `pernix pr verdict <id> <approved|changes>`; `gh pr merge <n> --squash` only with every check green; never `--admin`; never with failing or pending checks; changes -> reply to C's question with the comments verbatim.
- **DD8. Live-worker cap (R10.1).** Cap = the `Live workers <= <n>` line of the approved `tasks.md` when present, else 2. A human ruling on the item (`pernix item show <id> --json` history) wins. Replaces `ORCA_SPEC_MAX_WORKERS`. Impl, verify, rework, closeout, review and QA workers all count.
- **DD9. Coordinator reference file.** `resume.md` beside `SKILL.md`, read only on interruption. `SKILL.md` `## Resume` holds one paragraph: when to read it and how to find it: `<skill dir>` = the directory of this `SKILL.md` (Claude and OpenCode: the "Base directory for this skill" line; agy: the `SKILL.md` path in the Available skills list). One sentence for all harnesses, no override.
- **DD10. Failed posts (R6.7, D7, I3).** Every `pernix thread open|reply` carries `--key <k>`, `<k>` new per post (1-32 of `[A-Za-z0-9_-]`, e.g. `fm-<item hex>-<n>`). Exit 3 after one `pernix daemon start`, or exit 18 -> keep the command, retry at the next wake (mail or doorbell) with the same `--key` and `--body-file`. Exit 17 -> shorten the body. Exit 2, 10, 15 -> fix the command. Failed posts live only in context (LM3).
- **DD11. Size budgets (R1.5).** Foreman target 18 000 B, cap 24 000. C `SKILL.md` target 16 000, `resume.md` target 5 000. Over cap -> move a section into a reference file (C only; agents have no assets: trim instead).
- **DD12. Test helpers.** `tests/helpers/cli-forms.mjs` gains exports `codeTexts(md)`, `pernixCommands(md)`, `declaredFlags()`, `exitFamily(words)`, same logic as the M1 file-locals. `exitFamily`: `item start` -> `{0}` ∪ `Local` ∪ `ErrorKind` ∪ `Start`; `worker *` -> `Worker`; `spec *` -> codes listed in `SPEC_HELP` (ranges expanded); else `{0}` ∪ `Local` ∪ `ErrorKind`.
- **DD13. M1 version assertion.** `tests/unit/pernix-skill.test.mjs` `version bumped to 0.0.3` asserts `src/pernix/VERSION` equals `0.0.3`; it would fail after R1.6. Changed to: every emitted manifest `version` equals `src/pernix/VERSION`, and VERSION is not below `0.0.3`. Test name kept. Listed deviation (changes an M1 test).
- **DD14. Orca and gh allowlist (R15.4).** Subcommand words only; test const `ORCA_ALLOW`, `GH_ALLOW`.

| Command | Trace |
|---|---|
| `orca status` | 1.5.0 foreman First action 2, C Start |
| `orca open` | 1.5.0 resume restart |
| `orca skills get` | 1.5.0 foreman First action 2, C Setup |
| `orca orchestration run-create` | 1.5.0 foreman First action 3, C Start |
| `orca orchestration run-use` | 1.5.0 both, resume |
| `orca orchestration run-current` | none in 1.5.0; this design DD16, Orca CLI help |
| `orca orchestration run-list` | none in 1.5.0; this design DD16, Orca CLI help |
| `orca orchestration check` | 1.5.0 Supervision loop, Mail |
| `orca orchestration inbox` | 1.5.0 Supervision loop, resume |
| `orca orchestration ask` | 1.5.0 supervised.md, Q1 |
| `orca orchestration reply` | 1.5.0 C traffic, supervised.md |
| `orca orchestration send` | 1.5.0 Mid-run instruction, supervised.md, Q1 |
| `orca orchestration task-create` | 1.5.0 Spec phases, One-off |
| `orca orchestration task-list` | 1.5.0 Implementation (`--ready --brief`) |
| `orca orchestration worker-start` | 1.5.0 Spec phases; `pernix spec event` dispatch hint (spec-engine R8.4) |
| `orca orchestration worker-list` | 1.5.0 resume |
| `orca orchestration worker-show` | 1.5.0 Worker failure, halt rule |
| `orca orchestration worker-stop` | 1.5.0 Worker failure, Discipline |
| `orca terminal send` | 1.5.0 resume nudge |
| `orca terminal list` | 1.5.0 resume |
| `orca repo add` | 1.5.0 Spec run requirement (named in a human thread) |
| `gh pr view`, `gh pr diff`, `gh pr checks`, `gh pr merge`, `gh pr create` | 1.5.0 PR verdict, Closeout |

  Dropped from 1.5.0: `orca worktree show|current|create|set`, `orca repo list`, `orca orchestration dispatch-show`, `gate-create`, `gate-resolve`, `task-update`, `worker-release`. Placement is `pernix item start`'s; gates are approvals.

- **DD15. Exit codes named.** Foreman: `pernix item start` exit 20 (start failed: nothing recorded; read the error, check `orca orchestration worker-list` before a retry), 21 (started, not recorded: run the record command it prints), 22 (limit reached: wait; `--force --reason` or `--capacity-override <reason>` only on a clear human instruction, an urgent request or a blocker). `pernix worker dispose` exit 4 (live dispatch: skip), 5 (report the handle), 6 (C's worktree still hosts C's workers: tell C, retry), 7 (branch not merged). Global: 3, 13, 17, 18 per DD10 and M1. C: worker 4, 5, 7; `pernix spec validate` exit 30; `pernix spec materialize` exit 31, 32, 33; `pernix spec event` exit 34; `pernix spec status` exit 35. Each named on the same line as its command (R15.3 association rule).
- **DD16. Run lookup, no state (QD1, R13.1, R13.2, R13.6).** Both manuals find their Run from Orca. C's objective is exactly `pernix <id>` (`## Start`); the foreman's is exactly `pernix foreman: <cwd name>` (`## First action`).
  - Compaction (binding intact): `orca orchestration run-current --json` gives the bound Run; then `orca orchestration run-use --id <run> --json` (idempotent).
  - Orca restart or lost binding (`run-current` returns none or fails): `orca orchestration run-list --json`, pick the Run whose objective equals the expected objective exactly; several match (an item restart makes a second C Run with the same objective) -> take the first match in list order (= newest, AM2); then `run-use`. C, several matched -> after `run-use` one status line to the foreman (AM2). The foreman takes the first match and reports to no one (AM2). None matches -> C: question to the foreman naming the item; foreman: `run-create` (First action).
  - Foreman order: `.pernix-foreman/foreman.md` `foreman run: <id>` first; the `run-list` lookup only when the file is missing or has no `foreman run:` line, and the found id is written back to the file.
  - Limit LM4 (narrowed): a Run whose objective was changed by hand is not found; two foremen whose cwd names match share an objective, first match in list order wins. Pending ask ids stay in context only (DD6): after a compaction that drops one, its `FOREMAN: answer <msg_id> re: <question subject>` mail still wakes C and is acted on, and C's `## Compaction` finds an answer that arrived before the compaction in `check` and inbox history (AM1); C may still dispatch a coord the question blocked before the answer arrives, and an answer older than the inbox `--limit 50` window is not found.
  - Coordinator-verified (AM2): `orca orchestration run-list --json` returns `.result.runs[]` with only `{id, objective}`, newest first, no creation-time field. MT case (h) re-checks it live.

## Components and Interfaces

### C1 Foreman agent (`src/pernix/agents/pernix-foreman.src.md`)
- **Purpose:** R1-R8, R13, R14 for the foreman.
- **Sections, in order:** intro (role: single contact, decides within authority, never writes specs or code; below: C per Spec item, assignees of One-Offs; above: the human), `## Load first`, `## Communication style`, `## First action`, `## Wakes`, `## Watch lines`, `## Reaching the human`, `## Routing a request`, `## Board state`, `## Spec sizing and breakdown`, `## Starting items`, `## Gates`, `## C traffic`, `## PR verdict`, `## Resume`, `## Discipline`, `## Never`.
- **Contents per section:**
  - `## Load first`: load the `pernix` skill for reach, claim, items, docs, threads, gates, doorbell and exit codes; `orca skills get orchestration` once before the first orchestration command.
  - `## First action`: `orca status --json` (not ready -> `orca open --json`); `.pernix-foreman/foreman.md` has `foreman run: <id>` -> `orca orchestration run-use --id <id> --json`, then Resume restart; file missing -> `orca orchestration run-list --json` lookup (DD16), found -> `run-use`, write the file, Resume restart; else `orca orchestration run-create --objective "pernix foreman: <cwd name>" --json` and write the file; `pernix watch --board --drain`, handle its lines; greet the human in one line; end the turn.
  - `## Reaching the human`: R6.1-R6.4, R6.6, R6.7 (DD10). Thread open/reply via `pernix thread open <id> --title <title> --body-file <file> [--needs-reply] --key <k>`, `pernix thread reply <id> <thread> --body-file <file> --key <k>`, `pernix thread resolve <id> <thread>`. Product-change definition verbatim from 1.5.0 (two bullets).
  - `## Routing a request` (R5.6): table rows: large -> breakdown first; reqs/design/DAG rigor -> Spec item; small bounded -> One-Off item; later or waits -> Draft item, start nothing; question about state -> answer from the board (`pernix item list --json`, `pernix item show <id> --json`, `pernix spec status <id>`), start nothing.
  - `## Spec sizing and breakdown` (R5.7): bar (manageable, self-contained, testable, own PR); split, dependency order via `pernix item dep add`, parallel only for disjoint files (shared files count as overlap), proposals as Draft items with `isBlockedBy` edges, one thread on the parent proposal item listing the breakdown.
  - `## Starting items` (R8.1-R8.4, Q6): `pernix item start <id>`; never `orca orchestration worker-start` for an item; never `--worktree current` for an item; exits per DD15. Start sweep: `pernix item list --json`, Planned items with no `blocked` flag, order dependencies first then oldest `createdAt` unless the human named an order; start each. Runs on `created`/`status` lines, every `worker_done`, every resume. Repo not registered in Orca -> a One-Off item taken with `pernix item start <id> --human` and a thread on it asking the human to run `orca repo add --path <repo>` (R6.2).
  - `## Gates` (R7.1-R7.3, R7.7): DD4 `doc` rule; `pernix doc approve <id> <doc> --via auto-approve`; objections `pernix item note <id> <file> --lines <A-B> --body-file <f>` then `pernix item request-changes <id> <file>`; not Auto Approve -> nothing (`waiting: human`); verbal: `pernix doc approve <id> <doc> --via verbal --quote "<verbatim>"` only on the human's word in a human-started turn; never `pernix item auto-approve`, `pernix item auto-merge`, `pernix item skips` (skips only on report-only One-Offs); overrides with a reason only within authority.
  - `## C traffic` (R8.5, R8.6, DD6): `question` -> DD6; `escalation` -> decide within authority and carry it to C as a mid-run instruction, product escalation -> thread; `worker_done` -> `pernix worker dispose <dispatch>`, `pernix item show <id> --json`, report the outcome (R6.4), start sweep, in that order; mid-run instruction `orca orchestration send --to dispatch:<d> --type question --subject "FOREMAN: <topic>" --body "<instruction>" --json`, C replies `ack`; halt rule.
  - `## Resume` (R13): Compaction: `orca orchestration run-current --json`, `orca orchestration run-use --id <run> --json`, `orca orchestration check --full --json`, `pernix watch --drain`, `pernix item list --json`, `orca orchestration worker-list --run <run> --json`, start sweep; never re-dispatch a `dispatched` worker. Restart: `orca status --json` (not ready -> `orca open --json`), run id from `.pernix-foreman/foreman.md` (missing -> DD16 `orca orchestration run-list --json` lookup), `run-use`, `check`, `worker-list`, nudge each `dispatched` worker `orca terminal send --terminal <handle> --text "continue" --enter --json` (handle missing from `orca terminal list --json` -> halt rule), `pernix watch --drain`. Reboot: as restart, once the environment the workers need is back. Lost mail: `orca orchestration inbox --terminal run:<run> --limit 50 --full`.
  - `## Discipline` (R8.8): writes only `.pernix-foreman/foreman.md`; every spawn its own fresh worktree (the CLI places it); all through the `orca` or `pernix` CLI: no raw `git worktree`, no ad-hoc PTY, no non-Orca subagent; one human, many items, never relay one C's output to another C.
  - `## Never`: the M1 rules (R14.3) and `NEVER_LINE` (R2.1, R2.4):
    `- Never start a Monitor or a background watch, and never stream the watch: only \`pernix watch --drain\` and \`pernix watch --help\` run; a stream blocks the turn and needs re-arming.`
    Plus `- Never use a built-in question tool (AskUserQuestion, OpenCode \`question\`).`

### C2 Coordinator skill (`src/pernix/skills/pernix-coordinator/`)
- **Purpose:** R1-R4, R6, R9-R13, R14 for C.
- **`SKILL.md` sections, in order:** `## Role`, `## Load first`, `## Hard rules`, `## Start`, `## Wakes`, `## Watch lines`, `## Foreman`, `## Spec phases`, `## Implementation`, `## Closeout`, `## Reaching the human`, `## Resume`, `## Never`.
- **Contents per section:**
  - `## Role` (R9.1): C coordinates; A writes docs (one terminal reused across phases); workers write code; C never writes code, docs or specs. The foreman is above; the human reads item threads only.
  - `## Hard rules`: every `worker_done` -> `pernix worker dispose <dispatch>` first; live workers <= cap (DD8), a slot frees after dispose exit 0; questions outside authority go to the foreman (`## Foreman`); never a built-in question tool.
  - `## Start` (R9.2, R12.5): `orca status --json` (not ready -> `orca open --json`), `orca orchestration run-create --objective "pernix <id>" --json`, `orca orchestration run-use --id <run> --json`, `pernix item show <id> --json` (own task and dispatch ids from the open assignment record); spec dir = the one the item names, else `docs/specs/<YYYY-MM-DD>-<slug>`, `mkdir -p` it.
  - `## Wakes`: DD3, plus the start-prompt sentence.
  - `## Watch lines`: DD4 C column.
  - `## Foreman`: DD6; blocked coords named in the question (R12.4); dispatch nothing the pending question blocks; questions: escalation, third worker failure, suspected product change, PR verdict.
  - `## Spec phases` (R9.3-R9.5, R7.4-R7.6): per phase `requirements`, `design`, `dag`:
    ```sh
    orca orchestration task-create --spec "$(pernix spec render --phase <phase> --spec-dir <dir> --goal '<goal>')" --json
    orca orchestration worker-start --task <t> --worktree current --agent claude --keep-open --json   # phase 1, note <a_handle>
    orca orchestration worker-start --task <t> --terminal <a_handle> --json                          # later phases, revisions
    ```
    A's `worker_done` -> dispose, review the doc against the goal and approved docs; `tasks.md` also `pernix spec validate <dir>/tasks.md` (exit 30 -> errors to A); fails -> new task to A, objections verbatim; passes -> `pernix doc upload <id> <doc> <path>`, `pernix doc submit <id> <doc>`, end the turn. Approval or change request arrives as a `doc` or `changes-requested` line. Doc decision changing an approved doc -> revision route: new version via A, upload, submit (the daemon resets the approval).
  - `## Implementation` (R10): fill slots from `orca orchestration task-list --ready --brief --json`, agent flags from `pernix spec status <id> --json` (`agent`, `model`, `effort`, `isolation`); `Isolation: worktree` -> `--worktree new-child --name spec-<coord>`. Impl `worker_done`: `pernix worker dispose <dispatch>` (isolation: merge its branch, then `pernix worker rm-worktree <dispatch>`), `pernix spec event <id> impl-done --coord <coord> --sha <sha>`, run the printed `worker-start` line when a slot is free. Verify `worker_done`: dispose, `pernix spec event <id> verify-done --coord <coord> --verdict <approve|reject>` (reject: `--requests-file <f>`, requests verbatim in a `mktemp` file); exit 34 -> item shows `waiting: foreman`, wait for a `dag` override line. Worker failure: `orca orchestration worker-show --dispatch <d> --json`; failed or stopped -> dispose, `worker-start --task <t> --retry-of <d>` plus placement and agent flags; `outcome_unknown` -> `orca orchestration worker-stop`, inspect, dispose; giving up on an isolated one -> `pernix worker rm-worktree <dispatch> --abandoned`; third failure -> foreman. Loop until `pernix spec status <id>` exits 0 (exit 35 = continue). Standards: human code-craft feedback -> append `.claude/orca-spec/standards.md`, commit it.
  - `## Closeout` (R11): closeout worker (`pernix spec render --phase closeout --spec-dir <dir>`), dispose; `pernix worker sweep --run <run> --worktrees` clean (exit 7 -> merge or `rm-worktree --abandoned`); `pernix item branch <id> <name>`, push, `pernix item pushed <id> <sha>`; `pernix item move <id> --to code-review`; Code Review agent (task brief names the `pernix-review` skill then `pernix review record <id> <report> --verdict <pass|changes-requested> --findings <n>`), QA agent (`pernix qa cases`, `pernix qa case-review`, `pernix qa run`, `pernix qa waive`); never C or an implementer; `changes-requested` -> rework worker, back through Code Review; `gh pr create`, `pernix item move <id> --to pr --pr <n>`, `pernix pr ci <id> --head <sha> --ci <state>` per head; verdict question to the foreman (R8.7); merged recorded by the daemon; `pernix item cleanup <id> --fate removed`, `pernix item end <id> --reason done`; final `orca orchestration send --type worker_done … --outcome succeeded --json` with task and dispatch ids from the assignment record. Report-only One-Off: skips set at creation, In Progress -> Done.
  - `## Reaching the human` (R6.1, R6.3, R6.5-R6.7): only item threads; C opens one only on the foreman's `thread:` directive, on its own item; never relays thread content elsewhere; product-change definition verbatim; failed posts per DD10.
  - `## Resume`: DD9 pointer.
  - `## Never`: as C1 `## Never`.
- **`resume.md`** (R13, no forbidden word): `## Compaction` (`orca orchestration run-current --json`, `orca orchestration run-use --id <run> --json`, `orca orchestration check --full --json`, `orca orchestration inbox --terminal run:<run> --limit 50 --full` to find answered asks (AM1), `pernix watch --drain`, `pernix item show <id> --json`, `pernix spec status <id>`, `orca orchestration worker-list --run <run> --json`, `pernix worker sweep --run <run> --worktrees --dry-run` for cut-short removals; never re-dispatch a `dispatched` worker), `## Restart` (as C1 restart; run id from `orca orchestration run-list --json`, objective exactly `pernix <id>`, first match in list order, several matched -> one status line to the foreman, DD16, AM2), `## Reboot`, `## Lost mail`, `## PR verdict first` (`gh pr view <branch> --json state,url`: `MERGED` -> send `worker_done`, write nothing).

## Data Models

```
Duty row (test):     { id: "D1".."D19" | "DD16", files: ["foreman"|"coordinator"], section: "## <heading>" | null,
                       present: [string], absent: [string] }
Wake entry (manual): "### Mail wake" | "### Doorbell wake" | "### Human-started turn"
Watch-line bullet:   "- `<kind>`[, `<kind>`] …"   kind ∈ EventKind kebab names (wire.rs)
foreman.md:          "# Pernix foreman", "foreman run: <run id>", "charter: <path>", "## Standing rulings", "- <date> human: \"<verbatim>\""
Exit family:         Set<number> per command prefix (DD12)
```

### Duty placement (R4.3)

`F` = foreman agent, `C` = coordinator tree (`SKILL.md` + `resume.md`). Absent strings are checked over the whole file(s), case-insensitive. Every row also inherits the R2.1 and R5.1 absent lists.

| Id | File | Section | Present (exact) | Absent |
|---|---|---|---|---|
| D1 | F, C | - | - | `inbox-watch`, `orca-inbox-tail` |
| D2 | F, C | - | - | `re-arm` outside `NEVER_LINE`, `armed` |
| D3 | F, C | `## Watch lines` | `` `thread-open` ``, `` `thread-post` ``, `` `thread-state` `` | `thread list --all` |
| D4 | F | - | - | `task-list --brief` |
| D5 | F, C | `## Wakes` | `pernix worker sweep --run <run>` | `checkpoint` |
| D6 | F | `## Starting items` | `pernix item list --json`, `pernix item start <id>`, `start sweep` | `plan start sweep` |
| D6 | F | `## Watch lines`, `## Resume` | `start sweep` | - |
| D7 | F, C | `## Wakes` | `retry each failed post with the same \`--key\`` | `held/` |
| D8 | F | `## Resume` | `orca status --json` | `orca unreachable` |
| D8 | C | `resume.md` `## Restart` | `orca status --json` | `orca unreachable` |
| D9 | F, C | `## Reaching the human` | `pernix daemon start` | `dash unavailable`, `dash ok` |
| D10 | C | `## Foreman` | `orca orchestration ask`, `FOREMAN: answer <msg_id>`, `orca orchestration reply --id <msg> --body "ack" --json` | `pending-asks`, `ask --resume` |
| D10 | F | `## C traffic` | `orca orchestration reply --id <msg_id>`, `--subject "FOREMAN: answer <msg_id> re: <question subject>"` | `ask --resume` |
| D10 | C | `resume.md` `## Compaction` | `orca orchestration check --full --json`, `orca orchestration inbox --terminal run:<run> --limit 50 --full`, `FOREMAN: answer <msg_id>` | `pending-asks` |
| D11 | F | `## Resume` | `pernix watch --drain`, `pernix item list --json` | `unseen` |
| D11 | C | `resume.md` `## Compaction` | `pernix watch --drain`, `pernix item show <id> --json` | `unseen` |
| D12 | F | `## Board state` | `assignment record`, `pernix item show <id> --json` | `registry` |
| D13 | F | `## Board state` | `--status draft`, `--status planned`, `pernix item dep add <id> <target> --until`, `pernix item start <id> --human`, `pernix item ruling <id> --quote` | `NEEDS-GO`, `HOLD`, `DISPATCHED`, `Candidates` |
| D14 | F | `## Board state` | `item history` | `log.md` |
| D15 | F | `## Reaching the human` | `pernix thread resolve` | `foreman: done` |
| D16 | F | `## C traffic` | `pernix worker dispose <dispatch>` | `dispose-worker.sh` |
| D16 | C | `## Hard rules` | `pernix worker dispose <dispatch>` | `dispose-worker.sh` |
| D17 | F | `## Gates` | `pernix doc approve <id> <doc> --via auto-approve` | `gate-create`, `gate-resolve`, `thread-gates.sh` |
| D17 | C | `## Spec phases` | `pernix doc submit <id> <doc>` | `gate-create`, `gate-resolve`, `thread-gates.sh` |
| D18 | C | `## Start` | `pernix item show <id> --json`, `assignment record` | `journal` |
| D19 | C | `## Spec phases` | `pernix spec render --phase`, `pernix spec validate`, `pernix spec materialize <id>` | `render-task-spec.sh`, `validate-dag.sh`, `materialize-dag.sh` |
| DD16 | C | `resume.md` `## Restart` | `orca orchestration run-list --json`, `first match in list order`, `orca orchestration send --type status` | `newest if several` |
| DD16 | F | `## First action` | `orca orchestration run-list --json`, `first match in list order` | `newest if several` |
| D19 | C | `## Implementation` | `pernix spec event <id> impl-done`, `pernix spec event <id> verify-done`, `pernix spec status <id>` | `dag-event.sh`, `dag-map.json` |

## Error Handling

1. **`check` fails** (Orca down, run binding lost): Resume restart. Found only at a wake or human-started turn (LM1).
2. **`pernix` exit 3**: `pernix daemon start` once; still 3 -> keep the failed post for the next wake (DD10); for a non-post command report (M1 Reach).
3. **`pernix item start` exit 20/21/22**: DD15. Never a blind retry.
4. **Doorbell lost or ignored** (watch-doorbell (b)): events stay undelivered; the next `pernix watch --drain` (any later doorbell, resume) prints them.
5. **Duplicate wake** (doorbell plus mail, repeated line): drop by `<item> <key>/<group>`; second `FOREMAN: answer <msg_id>` acked and ignored.
6. **Post failed and compaction** before retry: post lost (LM3); gates unaffected (board state).
7. **Escalation, cap held**: `waiting: foreman` flag; the foreman overrides within authority or threads the human.
8. **C silent** after a `FOREMAN:` mail: halt rule (thread to the human, wait, no takeover).
9. **No Run matches the objective** after a restart (DD16): C asks the foreman; the foreman creates a new Run. Old workers' mail stays in the old Run (LM4).

## Testing Strategy

All automated tests: node:test, `tests/unit/pernix-manuals.test.mjs`, zero dependencies, `readFileSync` on the emitted `pernix/` tree, `src/pernix/`, `docs/test-cases/product/` and CLI/model sources. One spawn: `node scripts/build.mjs --check` with `isolatedEnv(scratchDir(t))`. No `orca`, `gh`, `claude`, `agy`, `opencode`, `pernix` binary, no network, no `~/.pernix`, no `~/.claude`.

### Unit Testing

Test names (file `tests/unit/pernix-manuals.test.mjs` unless noted). `F` = `pernix/agents/pernix-foreman.md`, `C` = `pernix/skills/pernix-coordinator/{SKILL.md,resume.md}`.

| Req | Test | Asserts |
|---|---|---|
| R1.1 | `manuals emitted for claude, opencode and agy` | 3 agent files with equal bodies; 3 skill trees byte-equal; no override files in src |
| R1.2 | `build check clean` | exit 0 |
| R1.3 | `foreman description` | DD2 text substrings |
| R1.4 | `coordinator description names triggers and fits 1024`, `coordinator is model-invocable` | DD2 substrings, 1-1024 chars, no `disable-model-invocation: true` |
| R1.5 | `each manual file at most 24000 bytes`, `reference files named from the skill body` | sizes; every non-`SKILL.md` file in the tree named in `SKILL.md` |
| R1.6 | `version bumped to 0.0.4` | `src/pernix/VERSION`, `pernix/.claude-plugin/plugin.json` |
| R2.1 | `no monitor, watcher, timer or polling words` | R2.1 word list; hits per manual = [`NEVER_LINE`], inside `## Never` |
| R2.2 | `every pernix watch uses --drain or --help` | regex `pernix watch[^\`\n]*` over all text |
| R2.3 | `idle between wakes stated` | DD3 idle sentence in each `## Wakes` |
| R2.4 | `never section forbids the stream` | `NEVER_LINE` contains `stream`, `blocks the turn`, `re-arming` |
| R3.1 | `wake section has three entries` | `###` headings of `## Wakes` equal the three names |
| R3.2 | `mail wake steps in order` | DD3 strings, ascending index |
| R3.3 | `doorbell wake steps and text equal watch HELP` | order; text block equals `HELP` subject/body |
| R3.4 | `every acted-on kind has a rule` | DD4 kinds present as bullets; every kind is in `EventKind` (wire.rs, kebab); other-kinds bullet |
| R3.5 | `human-started turn answered in the terminal` | entry text |
| R3.6 | `turn-end wake and codex stated` | DD3 harness sentences; live part MT case (a)-(c) |
| R3.7 | `board subscription stated` | F `pernix watch --board --drain`; C auto-watch sentence |
| R4.1-R4.3 | `duty map placement` | table above, one row per line, section-scoped |
| R5.1 | `no plan, registry, log, held or old script names` | R5.1 list plus `scripts/dag` `*.sh` names (const) |
| R5.2 | `plan concepts mapped to board forms` | D13 strings |
| R5.3 | `registry rows are assignment records` | `assignment record`, `never copy` |
| R5.4 | `item history replaces log lines` | `item history`; Q4 sentence |
| R5.5, Q3 | `foreman state file is foreman.md only` | every `.pernix-foreman/` path equals `.pernix-foreman/foreman.md`; no other `*.md` path outside `docs/`, `.claude/orca-spec/standards.md` and the skill's own files; C names no `.pernix-foreman` |
| R5.6 | `routing table` | five rows |
| R5.7 | `spec sizing and breakdown` | `isBlockedBy`, `pernix item dep add`, `disjoint` |
| R6.1 | `human reached only on item threads` | both manuals |
| R6.2 | `one topic per thread` | F |
| R6.3 | `background opener and needs-reply rule` | `Background:`, `--needs-reply` sentence |
| R6.4 | `outcomes not progress` | F |
| R6.5 | `coordinator opens threads only on directive` | C |
| R6.6 | `product change defined verbatim` | 1.5.0 two bullets as const, byte-equal in both |
| R6.7 | `failed post retry rule` | exits 3, 18, 17, 2, 10, 15 and `same \`--key\`` |
| R7.1 | `auto approve rule` | F `## Gates` |
| R7.2 | `verbal approval rule` | F |
| R7.3 | `foreman never edits human settings` | F names the three commands only in a `never` sentence |
| R7.4 | `coordinator doc review and submit` | C order: dispose, review, upload, submit, end turn |
| R7.5 | `changes requested and materialize` | C |
| R7.6 | `no gate commands` | absent `gate-create`, `gate-resolve`, `ask --resume`, `status: approved` |
| R7.7 | `escalation overrides` | F `pernix spec event <id> override`, `pernix item override <id> --reason` |
| R8.1 | `items started with pernix item start` | F |
| R8.2 | `start exits 20 21 22` | F, names from `exit.rs` `Start` docs |
| R8.3 | `start request line` | F `assign` bullet |
| R8.4 | `start sweep`, `start order` | F; Q6 sentence |
| R8.5 | `worker_done order` | F ascending index |
| R8.6 | `halt rule and mid-run instruction` | F |
| R8.7 | `pr verdict`, `merge permission line` | F; exactly one `- Merge permission:` line equal to `MERGE_LINE` (DD7) |
| R8.8 | `fresh worktree and cli only` | F |
| R9.1-R9.5 | `coordinator role`, `coordinator start`, `architect phases`, `tasks validated before submit`, `revision route` | C |
| R10.1-R10.6 | `slots and cap`, `impl worker_done order`, `verify worker_done and escalation`, `worker failure`, `loop until status exits 0`, `standards file` | C |
| R11.1-R11.5 | `closeout worker and worktree sweep`, `branch push and code review move`, `review and qa agents`, `pr and end`, `report-only one-offs` | C |
| R12.1 | `questions to the foreman` | C |
| R12.2 | `answer wakes by mail` | C and F DD6 strings; live: MT case (g) |
| R12.3-R12.5 | `foreman question acked`, `blocked coords named`, `ids from assignment record` | C |
| R12.2, AM1 | `foreman answer mail names msg_id and question subject` | F `## C traffic`: the one `orca orchestration send` command with `FOREMAN: answer` holds both `<msg_id>` and `<question subject>` in its `--subject` |
| R13.1, AM1 | `resume compaction recovers answered asks` | C `resume.md` `## Compaction`: `orca orchestration check --full --json` and `orca orchestration inbox` after `run-use`, and `FOREMAN: answer <msg_id>` |
| R13.2, DD16, AM2 | `run lookup takes first match and reports` | C `## Restart`: `first match in list order`, then `orca orchestration send --type status`; F `## First action`: `first match in list order`; no manual file holds `newest if several` |
| R13.1-R13.4, R13.6 | `resume compaction`, `resume restart`, `resume reboot`, `lost mail`, `run id from foreman.md` | F `## Resume`, C `resume.md`; `resume compaction` also asserts `orca orchestration run-current --json` before `run-use` in both; `resume restart` asserts C `## Restart` names `orca orchestration run-list --json` and the objective `pernix <id>` |
| R13.6, DD16 | `run lookup by objective` | C `## Start` objective `pernix <id>` equals the `## Restart` lookup objective; F `## First action` objective `pernix foreman: <cwd name>` equals its fallback lookup; F names `run-list` only for the missing-file case |
| R13.5 | `no monitor, watcher, timer or polling words` | covers `resume.md` |
| R14.1 | `pernix skill loaded first` | `## Load first` in both |
| R14.2, R15.3 | `exit codes match exit.rs families` | DD12 `exitFamily` per line |
| R14.3 | `never section holds M1 rules` | M1 test needles in each `## Never` |
| R14.4 | `M1 files unchanged` | sha256 table below |
| R15.1 | `every command is a CLI form` | `formOf` |
| R15.2 | `every flag is a declared long flag` | `declaredFlags` |
| R15.4 | `orca and gh commands allowlisted` | DD14 consts |
| R15.5, R17.1-R17.3, R17.5 | none, by construction (text reads only, `isolatedEnv`), plus gate | `test-env-isolation.test.mjs`, tripwire |
| R16.1-R16.3 | `checklists exist and are human only`, `checklists cover cases a-i`, `turn-end wake in opencode and agy checklists` | MT files |
| R16.4, R18 | closeout | n/a |

R14.4 pins (main `6c96d64`):

| File | sha256 |
|---|---|
| `src/pernix/skills/pernix/SKILL.src.md` | `b72c955b492b40303d4a4713c904e5ad9b0a78b2b1bee86e05f4b9e09af7d5dc` |
| `src/pernix/skills/pernix-review/briefs.md` | `7b4b0bc4c54d7ab757119133b378775dd8e2dabe04a28c433e2632dfb53e812d` |
| `src/pernix/skills/pernix-review/formats.md` | `082af117b4241af04702af38c61220762745874922e902d895779857f3ced1c8` |
| `src/pernix/skills/pernix-review/SKILL.agy.src.md` | `38595c9b55fb63ff316b95ebae095bb2ab98fd9d3355f9360a99b417e5a344fd` |
| `src/pernix/skills/pernix-review/SKILL.opencode.src.md` | `f3c8da0140f0d335b215bd207ee5865a34f3778f95b3467db1bd95a89e8a780f` |
| `src/pernix/skills/pernix-review/SKILL.src.md` | `ec1efbb83c4b12880e5ac77f6cb70b3cabe2a5713591c6109211170ec2926d84` |
| `src/pernix/hooks/hooks.src.yaml` | `b8dc3b4d7c79e8af97e5773c60e06dca2e20903c38d8606e0c67add854d6baed` |
| `src/pernix/hooks/bin/bootstrap.sh` | `abfdfffef552a84bbdd6caaafe5923d24a60a5f9c28b26746eaa1b60569c83df` |
| `src/pernix/hooks/bin/no-hand-edits.sh` | `47dd2202d10932efa037dd6455a676cefe4459c8abe0ffd7444758a7ce81ee76` |
| `src/pernix/hooks/bin/pernix-bin.sh` | `afaeb080095d7c76556dc385349c7f4526b67d7b42378d576b544de2035afa70` |
| `src/pernix/bin/manifest.txt` | `bd4ac784fbc394b1d6bbdec9aac0215bccdd1b0d162a98f146e67649df4f7314` |
| `src/pernix/bin/pernix-bootstrap` | `02f0af969fef0c85a5598f73083369374c1b5e3238e3f63e5b4abef8da66e7f4` |
| `src/pernix/bin/pernix-bootstrap.ps1` | `61abc67e86c0c3bd5824de10ff7e859b46c5b4c501300ba37657b5217840c2c7` |

Emitted copies are covered by `build check clean`.

### Integration Testing
- Existing suites stay green: `pernix-skill.test.mjs` (with DD13), `pernix-review.test.mjs`, `pernix-guard*.test.mjs`, `build.test.mjs`, `golden.test.mjs`, `emission.test.mjs`, `agy-emission.test.mjs`, `test-env-isolation.test.mjs`, `tests/integration/install.test.mjs` (no skill-name collision: `pernix-coordinator`, `pernix-foreman` are new), `tests/integration/bootstrap.test.mjs`.

### Gate (R17.4, each step under `timeout`)
```sh
unset CLAUDE_CONFIG_DIR
unset ORCA_TERMINAL_HANDLE
unset ORCA_PANE_KEY
unset ORCA_WORKTREE_ID
timeout 600 node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs
timeout 60 node scripts/build.mjs --check
timeout 900 caffeinate -i -s cargo test -p pernix-svc --test tripwire --locked
```
(The worker also unsets every other `ORCA_*` it finds with explicit `unset` lines; `cargo clean -p pernix-svc` first, shared target dir rule.)

### End-to-End Testing (R16: human only, never run by an agent)

Three files, format of `docs/test-cases/product/MT-PEER-1-human-terminal-cli.md` (ID, Kind line `manual product case, **human only, never run by an agent**`, Spec, Preconditions, Steps, Expected, Record). Shared preconditions: Pernix daemon running; `pernix` plugin `0.0.4` installed for the harness; a scratch repo registered in Orca (`orca repo add --path <scratch repo>`) with project `<p>` and repo `<r>` on the board; no Monitor configured; foreman started in that repo as primary agent (Claude `claude --agent pernix:pernix-foreman`; OpenCode: pick agent `pernix-foreman`; agy: pick agent `pernix-foreman`).

| Case | Steps | Expected |
|---|---|---|
| (a) start | Start the foreman. Wait for its first reply. Run `orca orchestration worker-list --json` and list the session's background tasks. | One greeting line. `.pernix-foreman/foreman.md` holds `foreman run: <id>`. No background task, no Monitor, nothing running. |
| (b) doorbell | In the UI, add a thread on any item of `<p>`. | Foreman wakes, runs `pernix watch --drain`, last output line `pernix: caught up`, replies in that thread, ends the turn idle. |
| (c) mail | Let a One-Off item's worker finish (`worker_done`). | Foreman runs `orca orchestration check --full --json`, `pernix worker dispose <dispatch>`, `pernix worker sweep --run <run>`, reports the outcome on the item thread. |
| (d) UI Start | Create a Spec item in Planned, press Start in the UI. | Foreman runs `pernix item start <id>`; a new worktree and terminal appear; C's first actions load `pernix-coordinator` and run `orca orchestration run-create`. |
| (e) gates | Item with Auto Approve `requirements`: let A finish requirements. Then design (not Auto Approve). Approve design in the UI. | Requirements approved by the foreman (`via auto-approve` in history). Design waits, item shows `waiting: human`. After the UI approval C wakes on the `doc` line and dispatches the next phase. |
| (f) thread | Post a question on the item thread. | Reply lands in the same thread, plain sentences, no new thread. |
| (g) Q1 | Make C ask the foreman (e.g. a design choice outside its authority). | Foreman wakes on the question, replies, sends `FOREMAN: answer <msg_id>`; C wakes without a Monitor, replies `ack`, continues. |
| (h) resume | `/compact` the foreman; then restart Orca. | After compaction: `run-use`, `check`, `pernix watch --drain`, `pernix item list --json`. After restart: `orca status --json`, run id from `foreman.md`, workers nudged with `continue`, no re-dispatch. Then the same two steps on a C: after compaction it runs `orca orchestration run-current --json`; after the restart it finds its Run with `orca orchestration run-list --json` by objective `pernix <id>`. Confirm `run-list --json` returns `.result.runs[]` with `{id, objective}`, newest first (AM2). Compact a C after the foreman answered its question and before C acted: C finds the answer in `check` or `orca orchestration inbox` and acts once (AM1). Repeat the restart with `.pernix-foreman/foreman.md` moved away: the foreman finds its Run by objective and writes the file back. |
| (i) idle | Leave the foreman idle 2 h; during it approve a doc and post on a thread. | Each event woke it (Claude at once; OpenCode, agy at turn end); `pernix watch --drain` shows every event once; nothing ran between wakes. |

OpenCode and agy files: Expected of (b), (c), (g), (i) say the wake lands at turn end (LM2). agy file: (a)-(c) note agy may ask before running `orca`; the human approves (L5). Record section: date, harness version, Orca version, pasted command output with user names and home paths removed, into the spec's closeout.

### Closeout (R18)
`closeout.md`: requirement-to-test table from the Unit Testing table, Duty map with final sections (table above), LM1-LM3 plus LM4 (DD16, narrowed), sha256 of sources (Overview table), deviations: DD4 `assign` kind added; DD13 M1 test assertion; Q3 interim state file; DD7 merge line option shipped; QD1 outcome; AM1 answer-mail subject; AM2 first-match rule and C status line.

## Amendment 2026-11-28 (foreman approval conditions, no gate)

Foreman msg_392885754384 approved this design with two conditions. Recorded here and in the lines marked AM1, AM2 above. Status stays approved.

- **AM1. Answered asks survive compaction (LM4).** The foreman's answer mail carries both ids in its subject: `--subject "FOREMAN: answer <msg_id> re: <question subject>"`. C matches on the prefix `FOREMAN: answer <msg_id>`. C `resume.md` `## Compaction` runs `orca orchestration check --full --json` and reads inbox history with `orca orchestration inbox --terminal run:<run> --limit 50 --full`, and acts once on each `FOREMAN: answer` its summary does not show acted on. Tests: `foreman answer mail names msg_id and question subject`, `resume compaction recovers answered asks`.
- **AM2. Run lookup never guesses silently (DD16).** Pinned fact (coordinator-verified): `orca orchestration run-list --json` returns `.result.runs[]` with only `{id, objective}`, newest first, no creation-time field, so "newest" = first match in list order. Two or more matches: take the first in list order. C then sends the foreman one status line after `run-use`: `orca orchestration send --type status --subject "run lookup: <n> runs match pernix <id>, using <run>" --task-id <task> --dispatch-id <dispatch> --json` (ids from the assignment record). The foreman has no mail recipient above it: it takes the first match and writes it to `.pernix-foreman/foreman.md`. Duty table rows `DD16`. Test: `run lookup takes first match and reports`.
- Other conditions, no design change: Q7 ships O2 until the human answers in thread `th_eca0a652d6`, closeout gated on that thread; the start-prompt one-off in `crates/pernix-engine/src/prompt.rs` merges before this PR, and the closeout checks the skill name it names equals `pernix-coordinator`.

## Open questions

1. [x] **QD1. C's run id and pending ask ids live only in context.** **Resolved 2026-11-28 (coordinator objection 1): DD16.** Run ids come from Orca by objective (`run-current`, `run-list`), no state file, no Rust. What remains is LM4 (narrowed): a Run whose objective was edited by hand, and pending ask ids, which the Run lookup does not recover. Original text: 1.5.0 kept them in `journal.md` (`run:` and `supervised` lines). R5.1 bans the journal and the board holds C's dispatch and task (assignment record) but not C's own run id. Compaction keeps them in the summary; an Orca restart keeps full context (1.5.0 resume table). A lost run id leaves C unable to `run-use` its run and reach its workers' mail. Options: (O1) context only; C puts `run <id>` in each question it sends the foreman, so the foreman can give it back; limit LM4; MT case (h) proves it live. (O2) a local untracked file under the worktree's git dir holding only the run id; a second interim state file, like Q3. (O3) a CLI change that records the run on the assignment (NG1: Rust, separate item). **Rec: O1** now, O3 as a plan candidate. Needs live proof (MT h).

## Links

- Related specs: `docs/specs/2026-11-28-plugin-skill` (M1 skill, test helpers, DD6), `docs/specs/2026-11-27-watch-doorbell` (DB3 argv, L1-L10), `docs/specs/2026-11-27-spec-engine` (D7 override, R8.4 dispatch hint, R9 status), `docs/specs/2026-11-26-assignee-start` (start, assignment record, `attention`), `docs/specs/2026-11-22-cli` (forms, `--key`, exit codes), `docs/specs/2026-11-28-migrate` (`foreman run:`, `log.md` not migrated).
- Inputs: foreman proposal.md §4 row M2, plan P77, charter K1-K26, P41 rulings, human rulings 2026-11-27 (BINDING CHANGE).
