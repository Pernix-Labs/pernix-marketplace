---
status: approved
createdAt: 2026-12-26T21:48:12Z
updatedAt: 2026-12-26T21:48:12Z
approvedAt: 2026-12-26T21:49:26Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Design: Show on the board when an agent waits for your permission

**Spec ID:** 2026-12-26-wait-permission
**Requirements:** [requirements.md](./requirements.md)
**Base:** `main` `b2356393`

## Overview

pernixd already reads `worktree.ps` on tier T1. Each agent row there carries Orca's `agentWait` (`{source, reason, since}`), `programStatus.kind`, `address` (terminal handle) and `stateStartedAt`. Today the reader keeps only "blocked or not". It now also keeps `agentWait.reason` and `agentWait.since`. No new Orca method, no new loop, no faster tick.

On each liveness join (already triggered by a change of the agent rows, `liveness::joins`), pernixd computes, per item, the list of its agents that wait. The list is memory only: the item, its card and "Needs you" show it, and the `waiting-human` flag `agent-blocked` is raised from its oldest entry. Two notices are new: one watch line per new question to the foreman (R9), and one stored line per start that failed while waiting (R4).

```mermaid
graph LR
  O["Orca worktree.ps (T1, existing)"] -->|agent rows + agentWait reason/since| R[pernix-orca reader]
  R --> J["liveness join (existing trigger)"]
  A[open assignment] --> J
  RU["Orca runs + workers (existing T2 reads)"] --> J
  C[consult tracker] --> J
  J --> W["waits per item (memory)"]
  W --> F["flag waiting-human agent-blocked / expert-waiting"]
  W --> V["ItemView.waits, BoardEntry.wait"]
  V --> UI["item notice, card chip, Needs you, nav badge"]
  V --> CLI["pernix item show / list --json"]
  W -->|new question| N9["R9 watch line, foreman only (note, journaled)"]
  W -->|dispatch failed after a wait| N4["R4 line in items/id/starts.jsonl + watch line"]
  S["pernix item start abort (blockedReason)"] --> N4
```

## Evidence from Orca data

- **E1. Shape of `agentWait`.** Orca 1.4.x `getTerminalInteractiveWait` (in Orca's app bundle) returns one of: `{source: "prompt-text", reason, since?}`, `{source: "title"}`, `{source: "hook", since}`, or `null`. `worktree.ps` attaches it to every agent row with a live terminal (`attachRuntimeWorktreeAgentRowWaits`). `since` is Orca's `waitBlockedAt` or the hook's `updatedAt`, in ms.
- **E2. Reason codes.** Orca's own list: `agent-trust-workspace`, `codex-trust-workspace`, `agent-approval-prompt`, `agent-interactive-prompt`, `codex-interactive-prompt`, `agent-sign-in-prompt`, `agent-update-prompt`, `agent-cwd-prompt`, `agent-hooks-review-prompt`, `agent-startup-menu-prompt`, `codex-model-migration-prompt`, `agent-unexpected-composer-text`. Orca sets `agent-interactive-prompt` when the agent's state is `permission` with no other reason.
- **E3. Rows today.** The fixture `crates/pernix-orca/tests/fixtures/worktree-ps-expert.json` shows a waiting claude row with `programStatus.kind: "permission"`, `address`, `stateStartedAt`. The reader keeps `blocked`, `address`, `state_started_at` (`crates/pernix-orca/src/schema.rs:1284-1306`) and drops the `agentWait` contents.
- **E4. Failed start.** When a start waits on a prompt until Orca's ready deadline, Orca fails the dispatch and its `worker-start` reply carries `blockedReason` (`tests/fixtures/orca/terminal-wait-blocked.json` for the idle wait, F7). The worker row of `orchestration.workerList` (recent read, `WORKER_RECENT_PARAMS`, `crates/pernix-orca/src/method.rs:28`) then shows `dispatchStatus` or `outcome` `failed` (`liveness::dispatch_health`).
- **E5. Links.** Worker rows carry `runId`, run rows carry `coordinator_handle` (F4). `pernix role start` runs `worker-start --task <t> --terminal <h> --from <coordinator handle>` (`crates/pernix-cli/src/orca_write.rs:127-150`), so a role's run is coordinated by the item's coordinator. `pause.rs` already walks exactly this link for "who of this item is still running" (`crates/pernix-engine/src/pause.rs:328-360`).

## Decisions

### Source

- **D1. One more kept field pair, no new read.** `AGENT.agentWait` (`schema.rs:436`) becomes an object of three optional fields `source`, `reason`, `since`. `null` stays "not waiting". Any other shape stays "waiting" with no reason (today's `V::Present`). `Agent` gains `wait_reason: Option<Box<str>>` and `wait_since: Option<i64>`. The kept-field hash covers both, so a new reason or a new `since` publishes a change.
- **D2. `terminal.show` is not used.** It is a gated per-terminal read. `worktree.ps` covers every terminal of every agent type (R5.2).
- **D3. Since (R1.5).** `agentWait.since`; else `stateStartedAt` when the row is blocked by `programStatus.kind == "permission"` (Orca's time of that state); else the time pernixd first saw the wait.

### Kind (R1.2, R1.3)

- **D4. Map in one place** (`pernix-orca`, `fn wait_kind`), exhaustive over the known codes, everything else `other`:

| Orca | Kind |
| --- | --- |
| `*-trust-workspace` | `trust` |
| `agent-approval-prompt`, `*-interactive-prompt`, `source: hook`, `source: title`, `programStatus.kind == "permission"` | `permission` |
| `agent-sign-in-prompt` | `sign-in` |
| any other code, or no reason | `other` |

`*-interactive-prompt` is `permission` because Orca uses it as the reason of a plain permission state (E2). An unknown future code is `other`, never guessed.

### Which agents count as "of the item" (R5.1, foreman point 1)

- **D5. Only what Orca or Pernix links for sure:**
  1. **Coordinator:** the open assignment, through today's `resolve` (`liveness.rs:146`) to its agent row.
  2. **Roles and workers:** every worker row whose run's `coordinator_handle` is one of the open assignment's handles (`TermIndex::handles`, so an Orca restart's new handle still matches), and that is not over (`watch::over`). This is `pause.rs`'s walk, moved into one shared function `workers_of(p, open)` used by both.
  3. **Experts:** the open consultation turns of the consult tracker (their terminal is Pernix's own record).
- **D6. Not shown, said so in the item notice's help text and in the architecture doc:** a worker started by another worker (its run's coordinator is a worker), a role or worker whose coordinator's assignment has ended, chat workers without a terminal (NG6), the foreman's own terminals. Pernix guesses nothing from titles, paths or times.
- **D7. Role name.** Coordinator: `coordinator`. Expert: `expert` plus the expert's name. Run worker: `pernix role start` already writes `<data>/role-starts/<terminal>` before `worker-start` (`crates/pernix-cli/src/worker.rs:852-862`). The file gets one line `<item id> <role>` (today empty). pernixd reads it only when a run worker starts to wait (one small read per new wait, no polling). No file, an empty file from an older CLI, or another item's id: role `worker`. Orca's task title is not used: the coordinator writes it freely.

### State and flags

- **D8. Waits in memory.** `crates/pernix-engine/src/waits.rs` (new): `fn waits_of(item, open, workers, consults, p) -> Vec<Wait>` and a `Waits` cache `HashMap<ItemId, Vec<Wait>>` refreshed in `Core::observe_orca` right after `live.update`. Items whose list changed are reflagged. No item, history line or commit (R1.6). While Orca is unavailable `live.update` returns early, so the cache keeps its last state (R3.3).
- **D9. Flag.** `Observations` gains `agent_waiting: Option<Millis>`, the oldest non-expert wait. `flags.rs:157` raises `WaitingHuman, AgentBlocked` at the older of it and today's assignee `BlockedOnInput`. Experts keep `ExpertWaiting(id)` (R5.4, F5). One flag per kind, oldest wins (F13), so chip, filter "mine", nav badge and "Needs you" need no change to include the item (R2.1).
- **D10. Not red (it_f17ac7dd39).** A wait keeps the `waiting-human` look: the "Waiting on you" chip and card border in `--flag-waiting-ink`. it_f17ac7dd39 kept `waiting-human` as it is and reserves red for loud `attention`. The item notice uses tone `warning` (amber), matching the blocked dot of it_e72ec900de D7. A failed start shows red only where an open assignment's dispatch failed: today's loud `dispatch-failed`. A role or worker whose start failed raises no flag: nothing runs and nothing waits. Its history line and watch line (D13) tell the coordinator and foreman.
- **D11. Clears by itself (R3).** The next join without the wait drops it. A gone terminal, a closed dispatch, an ended consultation or an ended assignment drops the agent from D5, so its wait goes too.

### Wire and CLI (R6)

- **D12.** `wire::AgentWait { role, name?, agent, model?, kind, since, terminal, dispatch? }`, `role` one of `coordinator product architect teamlead qa expert worker`, `kind` one of `trust permission sign-in other`. `ItemView.waits` (absent when empty, oldest first). `BoardEntry.wait` (the oldest, absent when none), so `item list --json` and board JSON carry it next to the unchanged flag. `pernix item show` text prints a `Waiting` block after `Flags`, one line each: `architect · claude · claude-opus-5-5 · permission · since 11:54 · term_3f1c…`, the whole handle.

### R4: start failed while waiting

- **D13. When.** A dispatch of D5 (assignment or run worker) turns `failed` (E4) and pernixd saw its terminal waiting at an earlier join. pernixd remembers the last wait per dispatch in memory, so a pernixd restart between the wait and the failure loses the line. `pernix item start` adds the other case: the CLI's existing abort call (`POST /api/items/{id}/start` phase `abort`, `crates/pernix-api/src/start.rs`) gains an optional `blocked` field, filled from `result.blockedReason` of Orca's failed `worker-start` reply. A coordinator whose start failed never gets an assignment, so pernixd would not see it otherwise.
- **D14. Store, safe for an older pernixd (foreman point 2).** A new item file `items/<id>/starts.jsonl`, appended as `experts.jsonl` is (`crates/pernix-store/src/item_io.rs:953`). Line: `{key, at, role, agent, dispatch, reason, kind, terminal}`, `reason` Orca's `dispatchStatus` or `blockedReason`. Key `sb-` plus 16 hex of `fnv(item, dispatch)`. An append whose key is already in the file writes nothing, so a restart of pernixd or Orca never adds a second line (R4.5). An older pernixd loads named files only and ignores this one. The item stays readable there, without these lines (same evidence as expert-assign D1). A sealed item writes nothing.
- **D15. History and watch line.** The item view folds the lines into History as a view-only `Op::StartBlocked`, as `expert_history` does (`crates/pernix-engine/src/core.rs:4970`). The writer of `history.jsonl` refuses it. The append emits one item event (as `self.log.item_experts`), actor `system`. The normal item watch delivers it once per watcher key: the assignee through its item subscription, the foreman through its board subscription (R4.2). When the failed agent is the assignee itself (coordinator start), it has no open assignment and no key that subscribes, so only the foreman gets it (R4.3). Watch line text: `<item> start-blocked <role> <reason> <terminal>` (R4.4).

### R9: one watch line per new question, foreman only

- **D16. Identity (R8).** Question key: `wt-` plus 16 hex of `fnv(item, agent id, since)`, agent id = dispatch id for the assignment and run workers, consultation id for experts. The handle is not part of the key, so an Orca restart's new handle keeps the same question (R8.2). A pernixd restart reads the same `since` from Orca, so it is the same question. A new question has a new `since`, so it is new (R8.3). Limit: with `source: title` Orca gives no `since`. Then D3's first-seen time is used, and a pernixd restart during that wait may send that one line again.
- **D17. Delivery.** A non-history notice like today's dead-worker `attention` note (`Watch::notice`, DB6), with a new `Audience::Foreman`: `for_key` passes only keys that `watch::foreman` accepts (R9.4). Journaled per foreman key, so it is sent once and replayed until acked. Text: `<item> wait <role> <kind> <terminal>: the person answers in the terminal` (R9.2). No line when a wait ends (R9.3). No thread, no reply asked.
- **D18. R9.5 holds, without a new timer.** Orca data allows it: the agent row's `agentWait` turns `null` once answered (E1). pernixd checks at the two moments it already acts: the doorbell ring (existing settle and spacing) and `watch --drain` replay. A `wt-` note whose question is no longer in the `Waits` cache is marked delivered and not sent. A foreman with a live stream gets the line at once, so there is nothing to drop.

### Web (R2)

- **D19. Item page: the Notice slot.** This is where the item already shows that something waits for the person (expert wait, start request). `noticed()` returns `agent-blocked` while `waits` is not empty, after seal, gone terminal and pause, before the expert wait, which joins the same list. Title "An agent waits for you" or "N agents wait for you". One row per wait, oldest first:
  - `<Role or expert name> waits for <kind text>` in bold, then "since 11:54 · 12m".
  - E1 `AgentTag` sm with state `blocked` (agent and model), then E3 `TermLink` (short handle, copy icon). A click focuses the terminal through `POST /api/terminal/focus` (R2.3). If that fails, it copies the handle with the tooltip, as `focusOrCopy` does today (R2.4).
  - Kind text: trust "you to trust the folder", permission "your permission", sign-in "you to sign in", other "your answer".
  - Last line: "Answer in its terminal. Pernix never answers for you."
  - The header's "Open assignments" button for `agent-blocked` goes: the rows hold the terminal links. The header drops its own `agent-blocked` sentence because the notice explains it (`Header.tsx:526-536`, as for every noticed reason).
- **D20. No jump (foreman point 3).** The waits sit in the Notice slot, where every other waiting note already appears. When a wait comes or goes while the page is scrolled (`scrollY > 0`), a layout effect in `Notice` scrolls by the slot's height change, so the line the reader reads stays where it was. At the very top of the page the notice grows or shrinks in place, as every notice does today. Rows have a fixed line height and the "since" text uses tabular figures, so the minute count never shifts a row.
- **D21. Needs you.** The groups stay. A row whose entry has `wait` gets one line: the same sentence, E1 sm and E3. On desktop it sits under the title in the Title cell, with no new column. On the phone it is the last line of the row meta. The row link and the chip stay as they are.
- **D22. Card.** The "Waiting on you" chip with its age and the waiting border stay as they are (R1.4: one, oldest). The card has no room for a terminal link. Only change: the chip's tip names the oldest wait, "Architect waits for your permission".
- **D23. Screen readers (R2.5).** The sentence is text. E1 carries its spoken name (it_e72ec900de D5). E3's name is "Focus terminal `<handle>`". The notice is `role="status"`, not `alert`, so a wait is not read twice.
- **D24. Elements of it_e72ec900de (foreman point 5).** Rows use E1 `AgentTag` (`size="sm"`, `state="blocked"`) and E3 `TermLink`, from its approved design (D1, D7, D16). Neither is built yet. **Dependency:** this item's web task waits for it_e72ec900de merged (`pernix item dep add it_3288ccb3b7 it_e72ec900de --until implement`, the coordinator's call). The pictures draw both from that design.

### R7: never answer

- **D25.** Nothing in this design writes to a terminal. The only terminal call is today's focus route, which raises the terminal and sends no input. No new command, route or button answers, dismisses or trusts.

## Pictures

Real renders: headless Chromium (Playwright), the e2e fake server (`web/e2e/fake`), the real web components plus an uncommitted prototype of D19, D21 and D24 on `main` `b2356393`. Data as Orca gives it: `claude-opus-5-5`, `agy`, handles `term_` plus a uuid. The prototype has been removed again.

| # | Picture | Shows |
| --- | --- | --- |
| 1 | [Card](pictures/1-card.png) | card with the waiting chip and border, unchanged (D22) |
| 2 | [Item, one wait](pictures/2-item-one.png) | notice with one row: Architect, permission, since, E1, E3; no "Open assignments", no duplicate header sentence |
| 3 | [Item, two waits](pictures/3-item-two.png) | Architect (permission) and expert "PostgreSQL DBA" on Antigravity (trust), oldest first |
| 4 | [Needs you](pictures/4-needs-you.png) | "Agent blocked on you" row with the wait line under the title |
| 5 | [Dark](pictures/5-item-two-dark.png) | picture 3 in the dark theme |
| 6 | [Phone](pictures/6-phone-item-two.png) | picture 3 on the phone: sentence, since, then E1 and E3 on their own line |

## Code reuse

- **`worktree.ps` reader** (`crates/pernix-orca/src/schema.rs:436`, `:1284`): two more kept fields, no new method.
- **`liveness::joins`, `LiveTracker::update`, `resolve`** (`crates/pernix-engine/src/liveness.rs`): trigger and coordinator link.
- **Run walk of `pause.rs`** (`crates/pernix-engine/src/pause.rs:328-360`): moved into `workers_of`, used by pause and by waits.
- **Consult tracker** (`crates/pernix-engine/src/consult.rs:250`): expert waits and their terminals.
- **`flags()`** (`crates/pernix-rules/src/flags.rs:157`): existing `AgentBlocked` and `ExpertWaiting` reasons, no new flag kind (NG2).
- **`Watch::notice`, journaled notes, `foreman()`** (`crates/pernix-engine/src/watch.rs:1755`, `:666`): R9 line.
- **`experts.jsonl` pattern** (`item_io.rs:934-976`, `core.rs:4970`): R4 file and history fold.
- **`role-starts` record** (`crates/pernix-cli/src/worker.rs:852`): role name.
- **`Notice`, `Banner`, `focusOrCopy`, `needsGroups`** (web): no new page or view.

## Components and interfaces

Files this design touches:

- `crates/pernix-orca/src/schema.rs`, `snapshot.rs` (`Agent.wait_reason`, `wait_since`, `wait_kind`).
- `crates/pernix-engine/src/waits.rs` (new), `liveness.rs`, `pause.rs` (`workers_of`), `core.rs` (`observe_orca`, `obs`, item view, board entry, history fold), `watch.rs` (`Audience::Foreman`, `wt-` note frame and drop), `events.rs` (`Audience`).
- `crates/pernix-rules/src/flags.rs` (`agent_waiting`), `crates/pernix-model/src/flag.rs` (`Observations`), `wire.rs` (`AgentWait`, `ItemView.waits`, `BoardEntry.wait`, abort `blocked`), `history.rs` (`Op::StartBlocked`, view only).
- `crates/pernix-store/src/item_io.rs`, `lines.rs`, `text.rs` (`starts.jsonl`).
- `crates/pernix-api/src/start.rs` (abort `blocked`).
- `crates/pernix-cli/src/start.rs` (abort `blocked`, role-starts line), `worker.rs` (`record_role` content), `orca_write.rs` (read `result.blockedReason` of a failed `worker-start`), `out.rs` (`Waiting` block).
- `web/src/item/Notice.tsx`, `Header.tsx`, `item.css`, `web/src/needs/NeedsPage.tsx`, `needs.css`, `web/src/text/flags.ts` (kind texts, card tip), `web/src/api/*.ts` (generated: `AgentWait`, `ItemView`, `BoardEntry`, `Op`).
- `docs/architecture/assignee-start.md` (Liveness row: waits, D6 limits).

Neighbours:
- it_4dffe2cdb3 (PR #284) changes `orca_write.rs`: one read added here, no shared function changed.
- it_1398ec9ec3 changes the item view, watch lines, `ItemPage.tsx`, `DocHead.tsx`: this design does not touch `ItemPage.tsx` or `DocHead.tsx`. Shared files are `core.rs` (item view) and `watch.rs`. Whichever merges second rebases.
- it_e72ec900de changes every place that shows an agent or a handle, including `Notice.tsx` text and `TermLink`: dependency D24.

## Data and wire changes

- **Orca read:** `worktree.ps` agent rows keep `agentWait.reason` and `agentWait.since`. Same method, same tier.
- **Wire (additive, absent when empty):** `AgentWait`; `ItemView.waits`; `BoardEntry.wait`; watch kinds `start-blocked` (item event) and `wait` (note); `Op::StartBlocked` in views only; start abort body `blocked?`.
- **Store:** `items/<id>/starts.jsonl` (new, append-only, keyed). An older pernixd ignores it (D14). `history.jsonl` is unchanged.
- **CLI data dir:** `<data>/role-starts/<terminal>` holds `<item id> <role>\n` instead of nothing. An older CLI's empty file reads as role `worker`.
- **Memory only:** waits per item, last wait per dispatch, first-seen times.

## Error handling

| Case | Result |
| --- | --- |
| `agentWait` of unknown shape | waiting, kind `other`, since first seen |
| Unknown Orca reason code | kind `other` (R1.3) |
| Orca unavailable or unsupported | waits keep their last state, nothing sent (R3.3) |
| Worker list cut (`partial`) | run workers not in the page keep their last state, as liveness does |
| `role-starts` file missing, empty, unreadable or of another item | role `worker` |
| Terminal focus fails (no Orca, not writable) | handle copied with tooltip, as `TermLink` today (R2.4) |
| Failed dispatch never seen waiting (also after a pernixd restart) | no R4 line, no guess |
| `starts.jsonl` append on a sealed item | nothing written |
| Same failed dispatch seen again | key exists, nothing written (R4.5) |
| Wait answered before the doorbell or drain | note dropped as delivered (R9.5) |
| `since` missing and pernixd restarts mid-wait | the R9 line may come once more (D16 limit) |
| Older pernixd on a synced clone | ignores `starts.jsonl`, item loads, those lines missing |

## Unit tests

Few, per the ruling "do not add more tests than necessary":

- `pernix-orca` schema: `agentWait` object with reason and since, `null`, odd shape; `wait_kind` table (one row per D4 line).
- `pernix-engine` `waits.rs`: `waits_of` over a fixed snapshot: coordinator wait, run worker with role file, run worker without it, expert, a nested worker not shown, a handle change keeping the `wt-` key.
- `pernix-store`: `starts.jsonl` append twice with the same key gives one line; a missing file loads as empty.
- `watch.rs`: `Audience::Foreman` passes only foreman keys; a `wt-` note whose wait is gone is dropped at drain.
- Web: `flag-matrix.test.tsx` and `header-actions.test.tsx` cases for one and two waits (notice rows, no "Open assignments"); `needs/model.test.ts` row with `wait`.

## Integration tests

- Daemon with `fake-orca` and a scratch data dir, scripted snapshots, no sleeps: a waiting agent row gives `waits` on the item, the flag, `BoardEntry.wait` and one foreman watch line; the row answered removes all and sends nothing; the same `since` after a pernixd restart sends nothing; a run worker that waited and then failed gives one `start-blocked` history line and one watch line each to the assignee and the foreman, and none again after a restart.
- CLI `pernix item show` text and `--json` show the `Waiting` block and `waits`.
- Existing Playwright specs that check the item notice, `needs.spec.ts` and `axe.spec.ts` gain the wait case. End-to-end cases live in test-cases.md (the item has QA).

## Open questions

None.

## Changelog

- 2026-12-26: first draft, 6 pictures.
