---
status: approved
createdAt: 2026-12-26T21:51:00Z
updatedAt: 2026-12-26T21:51:00Z
approvedAt: 2026-12-26T21:52:23Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Show on the board when an agent waits for your permission

**Spec ID:** 2026-12-26-wait-permission

Scope: what a person or the foreman sees, on built code with fakes. Left to the unit and integration tests of [design](./design.md): full `wait_kind` table, odd `agentWait` shapes, `starts.jsonl` key and sealed item, `Audience::Foreman` key filter, partial worker list, older pernixd ignoring `starts.jsonl`, axe runs.

## Preconditions

- Fakes and scratch dirs only: scratch `HOME`, data dir, repo, `CARGO_TARGET_DIR`. Never real `orca`, `claude`, `agy`, `opencode`, installed pernixd, desktop or browser extension. `CLAUDE_CONFIG_DIR` and every `ORCA_*` unset (explicit `unset` lines), except values the rig sets.
- No sleeps, no fixed timeouts, no wall clock: each step waits on a state (a CLI read that changes, a `fake-orca.log` line, a visible element), under the runner's overall job timeout only.
- **Rig S (screens):** built `web/dist` on e2e fake server `web/e2e/fake`, clock `web/e2e/clock.ts`, headless Playwright. Formats: desktop 1440x900 light, same dark, phone 393x852 light. Look at every capture. Needs it_e72ec900de merged (design D24).
- **Rig D (daemon, CLI):** throwaway test file in a scratch worktree, never committed, on `crates/pernix-daemon/tests/support` and the rig of `crates/pernix-daemon/tests/pause.rs`: real pernixd, fake-orca, foreman `00` (board watch), coordinator `01` with open assignment on Spec `I`. `pernix` = built CLI with that data dir and the actor's claim. Orca state changes by rewriting the fixture files `fake-orca.cfg` names (`worktree ps --json`, `orchestration` worker and run lists); rows shaped as `crates/pernix-orca/tests/fixtures/worktree-ps-expert.json`. Watch lines read with `pernix watch --drain` per actor. Every output goes into the QA report.
- Shared check after every Rig D case: `fake-orca.log` holds no call that writes to a terminal or answers a worker (only reads, doorbell sends, focus) (R7.1). Item git log gains no commit from a wait alone (R1.6).

## Cases

### TC1 Waits on item page, Needs you, card

Covers: R1.4, R2.1-R2.5, R7.2

Rig S, all formats. Fake item `I` with `waits`: architect `claude` permission (older), expert "PostgreSQL DBA" on `agy` trust; second item `J` with one coordinator wait, kind `other`.

1. Board: card of `I`. Hover the chip. Filter "mine". Read nav badge.
2. Open `I`. Then `J`.
3. Click the terminal link of the architect row, fake focus route answers ok. Repeat with focus refused (no Orca), then not writable.
4. "Needs you" page. Click the wait line's terminal link.
5. Screen reader tree (Playwright accessibility snapshot) of the notice and the Needs you row.

Expected: 1 matches picture 1, tip "Architect waits for your permission", `I` and `J` in "mine" and badge count. 2 `I` matches pictures 2, 3, 5, 6 per format, oldest first; `J` reads "waits for your answer"; no "Open assignments", no second header sentence, no button that answers, dismisses or trusts. 3 one focus request with that handle; on refusal handle copied, tooltip says why. 4 matches picture 4, same focus request. 5 role, kind, since and "Focus terminal `<handle>`" in words, notice `role="status"`. Report names every difference from the pictures. Nothing clipped or overlapping.

### TC2 Coordinator wait comes, repeats nothing, goes

Covers: R1.1, R1.2, R1.5, R1.6, R3.1, R3.3, R6.1, R6.2, R8.1-R8.3, R9.1-R9.5

Rig D. Coordinator `01` agent row `claude`, handle `H1`.

1. Row gets `agentWait {source: prompt-text, reason: agent-approval-prompt, since: T1}`. `pernix item show I`, `--json`, `pernix item list --json`. Drain `00`, drain `01`.
2. Restart pernixd. Then same row with new handle `H2` (Orca restart), same `since`. Drain `00` after each.
3. `worktree ps` fails (Orca unavailable). `pernix item show I --json`.
4. Orca back, `agentWait: null`. Reads of step 1, drain `00`.
5. New question: `reason: agent-trust-workspace`, `since: T2`. Drain `00`.
6. `agentWait: null`. Then question `since: T3`, then `agentWait: null` again, all before `00` drains. Drain `00`.
7. Row with `programStatus.kind: permission`, `agentWait: null`, `stateStartedAt: T4`. `pernix item show I --json`.

Expected: 1 `Waiting` block `coordinator · claude · … · permission · since <T1> · H1`; `waits` one entry, flag `waiting-human` `agent-blocked`, `BoardEntry.wait` same; `00` one `wait` line with item, role, kind, handle and "the person answers in the terminal"; `01` none; no thread, history unchanged. 2 no second line; handle shows `H2`. 3 wait still shown, nothing sent. 4 wait, flag, `BoardEntry.wait` gone, no line. 5 one `wait` line, kind `trust`. 6 no line for the `T3` question. 7 since `T4`, kind `permission`.

### TC3 Roles, workers and experts of the item

Covers: R1.3, R1.4, R3.2, R5.1-R5.4, R6.1

Rig D. Run `R1` coordinated by `H1`.

1. `01` runs built `pernix role start I architect` (fake `worker-start` ok, terminal `HA`). Read `<data>/role-starts/HA`.
2. Worker row of `R1` on `HA` (`codex`) waits, reason `agent-sign-in-prompt`.
3. Write an empty `<data>/role-starts/HB` (older CLI). Worker row of `R1` on `HB` (`opencode`) waits, reason `agent-update-prompt`.
4. Worker `HC` of run `R2` coordinated by `HB` (nested) waits. Worker `HD` with no Pernix link waits.
5. Expert consult on `I` open, its terminal (`agy`) waits, `source: hook`.
6. `pernix item show I`, `--json`, `pernix item list --json`. Drain `00`.
7. `HA` terminal gone from `worktree ps`, `HB` dispatch closed in worker list. Step 6 reads.

Expected: 1 file holds `I architect`. 6 waits oldest first: architect `sign-in`, `worker` `other` (step 3), expert with its name `permission`; flag reasons `agent-blocked` and `expert-waiting`; `BoardEntry.wait` the oldest; none for `HC`, `HD`; one `wait` line per shown question. 7 only the expert wait remains, no line.

### TC4 Start fails while waiting

Covers: R4.1-R4.5, R6.3

Rig D.

1. Fresh rig, TC3 step 1. Worker row of `R1` on `HA` waits, reason `agent-trust-workspace`. Then its dispatch turns `failed`. `pernix item show I`, `--json`. Drain `00`, `01`.
2. Restart pernixd and repeat the failed worker list. Drain both.
3. Spec `K`, no assignment. Foreman runs built `pernix item start K`, fake `worker-start` fails with `tests/fixtures/orca/terminal-wait-blocked.json` (`blockedReason`), terminal `HK`. `pernix item show K`. Drain `00`.

Expected: 1 one History line `start-blocked`: architect, agent, dispatch, Orca reason, kind `trust`; `00` and `01` one line each `<I> start-blocked architect <reason> HA`. 2 still one History line, no new watch line. 3 one History line on `K` with role `coordinator` and the `blockedReason`; `00` one line naming `HK`; no assignment on `K`.

## Changelog

- 2026-12-26: first draft.
