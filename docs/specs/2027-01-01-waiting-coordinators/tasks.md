---
status: approved
createdAt: 2027-01-01T17:10:00Z
updatedAt: 2027-01-01T18:00:00Z
approvedAt: 2027-01-01T18:00:00Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Tasks: Waiting coordinators show as "Agent stopped" because they never learn to record the wait

**Spec ID:** 2027-01-01-waiting-coordinators
**Requirements:** [requirements.md](./requirements.md)
**Design:** [design.md](./design.md)

## Shape

```
1 red tests ──> 2 names + line ──┬──> 3 rule ─────┐
                                 └──> 4 upgrade ──┼──> 6 card + size (waits for the human's A or B)
5 manuals ────────────────────────────────────────┘
```

- Live workers <= 2.
- 3 and 4 run side by side, 5 beside 1 or 2. Their files do not overlap. 2 and 4 both edit `crates/pernix-cli/src/line.rs` and the model tests: ordered by Deps.
- One PR for the item. It waits for 6. Nothing else waits for 6.

## All tasks

**Read first:** your block, the design sections it names. Line numbers are of `f544cbce5`.

**Foreman, binding:** two red tests on unfixed code first, then the rule. Card only after the human's answer.

**Known red:** V6 and V7 are red from 1 until 3 is in. 2, 4 and 5 report them as expected. Any other red test is yours to explain.

**Tests:** only those named in the block. Clock injected: no sleep, no wall clock, no fixed timeout. Write the test first, keep the red output. A new name can not be red by result: say so, a compile error is no evidence.

**Files:** need a file outside your list? Ask the coordinator first. Exception: a test or fixture that only needs the new enum arm to compile. Name it in the report.

**Rust gates.** `S` = your `mktemp -d` dir, printed. `export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR="$S/target"`. Each command under `caffeinate -i -s nice -n 15`, a hard timeout, `-j 4`, one at a time.

1. Fake binaries first:
   - `cargo build --locked -p pernix-cli --bin pernix`
   - `cargo build --locked -p pernix-orca --features fake --bin fake-orca`
   - `cargo build --locked -p pernix-store --features fake --bins`
2. `cargo fmt --all --check`
3. `cargo clippy --workspace --all-targets --locked -- -D warnings`
4. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
5. `cargo clippy -p pernix-orca --all-targets --all-features --locked -- -D warnings`
6. `cargo clippy -p pernix-orca --lib --locked -- -D warnings`
7. `PERNIX_LIVE_SVC=1 cargo clippy -p pernix-svc --all-targets --locked -- -D warnings`
8. `cargo test --workspace --all-features --no-fail-fast --locked`, with scratch `HOME`, `CARGO_HOME` and `RUSTUP_HOME` set to the real ones, and `PATH` of only the cargo and rustc dir, `/usr/bin`, `/bin`, `/usr/sbin`, `/sbin`.

**Web gates**, when a file under `web/` changes. `pnpm_config_store_dir` and `pnpm_config_cache_dir` in `S`, `pnpm_config_verify_deps_before_run=false`. `pnpm store path` must print `S`. Under `nice -n 15`:

1. `pnpm --dir web install --frozen-lockfile`
2. `pnpm --dir web run typecheck`
3. `pnpm --dir web run lint`
4. `pnpm --dir web test --maxWorkers=2`
5. `pnpm --dir web run build`, with its size check

**Size.** Only 6 edits `web/scripts/size-limits.mjs`. Size check fails in another task: report the number, change nothing. Never cut a function for size.

**Generated types** under `web/src/api/`: written by the `pernix-model` ts test, never by hand. Committed by the task that changes the wire.

**Report** in `worker_done`: commit, files outside the list, each gate with exit code and pass count, red output before and green after, what is unverified. No home paths.

## Shared with it_d91e4d3f3a and it_d67ccd24cc

- Shared: `src/pernix/skills/pernix/SKILL.src.md` with its three rendered files, `PROTOCOL`, entry size. Changes there stay small.
- `PROTOCOL` goes from 17 to 18. Who merges second takes main in and the next number.
- After a merge of main: `web/src/api/` and `pernix/` are generated again by their commands, not merged by hand. All gates run again. No rebase, no force push.

## Pull request body must say

- **Two computers on one repo upgrade together.** An older `pernixd` does not know `wait-ended` and `abandoned-dependency` and refuses the new history lines.
- Reproduction of cases 1, 4 and 5 before (design, "Reproduction on unfixed code") and V6, V7 green after.
- Entry size: old number, new number, reason.
- What stays unverified (design section of that name).

## Tasks

- [x] 1 Red tests for cases 1, 4 and 5
  - Files: crates/pernix-engine/tests/quiet.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: run V6 and V7 on this commit. Both must compile and fail by a wrong result, the one the design's reproduction shows. The older tests of the file stay green, and no file outside crates/pernix-engine/tests/quiet.rs changes.
  - Purpose: the two integration tests V6 and V7 stand before any fix (R3.5, R8.1, R8.2, R8.3). Design "Reproduction on unfixed code", "Integration tests".
  - Use the rig of the file: `Rig`, `stopped`, `works`, `done`, `drain`, `owed`, `standing`, `flag`, `nudges`.
  - V6, cases 1 and 4 in one run, title of 108 chars:
    1. Coordinator stops, is woken after 15 minutes. Build the printed line: prefix of 55 chars (id, `nudge`, key with `/0`, `by=system`) plus the event summary. Cut at 200.
    2. Take the command out of the cut line. Expected: `pernix item wait <id> --for "<foreman|what>" --until <YYYY-MM-DDTHH:MM:SSZ>` whole. Record that wait, stop.
    3. A later turn without any board change starts and stops. Expected: one new line owed to the coordinator, none to the foreman. Its text starts with `Your wait ended.`
    4. Coordinator records the wait again and stops. 31 minutes later: `standing.wait` set, no red.
  - V7, case 5: In Progress, open dependency `until: merge`, work left, coordinator stops. 31 minutes later: no nudge to anybody, no red, `quietSince` set, the blocked flag names the target.
  - Both must compile on unfixed code: check texts, `owed` and names as strings, not the new enum values, which do not exist yet.
  - V6 stops at its first wrong result. So also show, in the report, that step 3 is red on its own (temporary change, not committed).
  - No `#[ignore]`. Commit holds the tests only.
  - Gate: Rust gates 1 to 7, then `cargo test --locked --all-features --no-fail-fast -p pernix-engine`. Expected red: V6 and V7, nothing else.
  - Acceptance: two tests, red by result, output in the report.

- [x] 2 Wake-up line: command first, title last
  - Deps: 1
  - Files: crates/pernix-model/src/history.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-model/tests/ts.rs, crates/pernix-store/src/text.rs, crates/pernix-store/src/lines.rs, crates/pernix-store/tests/fixtures/lines.jsonl, crates/pernix-rules/src/idem.rs, crates/pernix-rules/tests/props.rs, crates/pernix-engine/src/kind.rs, crates/pernix-engine/tests/kind.rs, crates/pernix-engine/tests/quiet.rs, crates/pernix-cli/src/line.rs, web/src/api/Nudge.ts, web/src/api/OpenStep.ts, web/src/text/history.ts, web/src/text/history.test.ts
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: the line alone is enough to record a wait, also cut at 200 chars (R1.1 to R1.5, R2.4, text of R3.1). Design "R1: Wake-up line", "Data and wire changes".
  - New names: `NudgeWhy::WaitEnded` = `wait-ended`, `OpenStep::AbandonedDependency` = `abandoned-dependency`. Display of the step: `remove or replace the abandoned dependency`. Add them to the store's name tables, `lines.jsonl` and the fingerprints in `idem.rs`. New tags go at the end: no old tag changes.
  - `kind.rs`: the six texts of the design table, word for word. pernixd writes the whole line. Title last, cut to what is left of `SUMMARY_MAX`. `titled` has other callers that keep the title in front: they stay as they are.
  - `quiet` with step `AbandonedDependency` uses the row "blocked by an abandoned item".
  - `wait-ended`: `<what>` comes from the newest wait in the history, cut to 71 chars. No title.
  - Agent never woken before `agent-stopped`: keep `never woken` in place of `woken at ..., without a result`.
  - `Op::Waits` line: unchanged.
  - `line.rs`: the suffix `| do it, ask the human in a thread, or: pernix item wait <id>` and the field `woken` go (lines 38, 159, 191, 213, 258, 373, 435). `woken` in `out.rs` is another thing and stays.
  - `history.ts`: "Pernix told the coordinator that its wait ended."
  - Tests: V1 is the changed `quiet_lines_shorten_the_title`: every `NudgeWhy`, every `OpenStep`, longest title, longest status. Prefix of 55 plus text, cut at 200, holds the whole command or instruction. V4: the line tests in `line.rs` follow the text.
  - `crates/pernix-engine/tests/quiet.rs`: only existing assertions that hold the old line text. V6 and V7 stay as 1 wrote them.
  - Not here: who writes `WaitEnded` or returns `AbandonedDependency`. That is 3.
  - Gate: Rust gates and Web gates.
  - Acceptance: V1 and V4 green. V6 gets past step 2 and is red at step 3.

- [x] 3 Rule: a wait that ended is told, a blocked item is left alone
  - Deps: 2
  - Files: crates/pernix-rules/src/quiet.rs, crates/pernix-rules/src/deps.rs, crates/pernix-rules/tests/quiet.rs
  - Agent: claude:opus:medium
  - Verify: standard
  - Purpose: R3.1 to R3.4, R4.1, R4.2, R4.5, R4.6, Q1. Design "R3: The agent learns that its wait ended", "R4: Judgement".
  - R3: `judge` writes `NudgeWhy::WaitEnded` to the coordinator when the four conditions of the design hold. All read from history and this check, nothing new in memory. Key hashes the wait's time. `early_end` stays. `Points.woken` does not read the new nudge, and `board_change` leaves it out.
  - R4: `blocked` = a Blocked flag with reason `Dependency { abandoned: false }`. While it holds: no call of `quiet()`. Timer, `quiet_since`, `no_agent` and `late` run as today. New `Timers.blocked`: was true, now false, then the quiet timer starts at `now`. `excused` is not widened.
  - `stopped_by_dependency` counts open targets only. `open_step` returns `AbandonedDependency` before every other step when an abandoned item blocks this one and no open one does.
  - Item limit (`Capacity`) is not muted.
  - Tests, changed where one exists:
    - V2 `blocked_but_work_can_go_on`: "Blocked" and "Inactive for" only, no nudge. Dependency Done: zero, wake-up after 15 minutes. One row without an agent: "No agent". One more end: target abandoned, wake-up after 15 minutes with the new step, red after 30.
    - V2 `stopped_by_a_dependency`: one assertion, an abandoned target does not excuse.
    - V3 `a_wait_ends`: one message after the later turn. A turn that only reads it and stops: no second one. A wait recorded in the later turn: none.
  - Check the loop argument of the design, steps 1 to 6, against your code. A step that does not hold: stop and ask.
  - Gate: Rust gates. Nothing under `web/` changes.
  - Acceptance: V2, V3 green. V6 and V7 green without any change to `crates/pernix-engine/tests/quiet.rs`.

- [x] 4 Upgrade line for running sessions
  - Deps: 2
  - Files: crates/pernix-engine/src/watch.rs, crates/pernix-engine/src/settings.rs, crates/pernix-engine/src/core.rs, crates/pernix-engine/tests/bell.rs, crates/pernix-engine/tests/settings.rs, crates/pernix-model/src/wire.rs, crates/pernix-model/src/lib.rs, crates/pernix-model/tests/wire_roundtrip.rs, crates/pernix-model/tests/ts.rs, crates/pernix-api/src/lib.rs, crates/pernix-cli/src/conn.rs, crates/pernix-cli/src/watch.rs, crates/pernix-cli/src/line.rs, web/src/api/index.ts
  - Agent: claude:opus:medium
  - Verify: standard
  - Purpose: a running foreman or coordinator learns new rules after an upgrade, once, without a restart (R7.1 to R7.3). Design "R7: Running sessions learn after an upgrade", "Upgrade line".
  - Model to follow: pause lines. Engine `watch.rs` `pause_ident`, `pause_line`, `set_pauses`, `owe_pauses`, set from `core.rs:891`. CLI `watch.rs:735` and `line::pause`.
  - Constant table: number, role, text. The two rows of the design, word for word. The command ends within 200 chars in both: assert it in an existing line test.
  - Who: running foremen by `foreman()`. Coordinators: owners of an open assignment, in every project. Codex: not reached, as today.
  - When: time of the first start with each row stored in `settings.json` as `upgradeNews`. Only keys created before that time are told. Not writable: the start goes on, no line, retried at the next start.
  - Once: identity `up<n>` on `NO_ITEM`, kept by the journal as for pauses. Several rows missed: one line each.
  - Wire: frame `news`. `PROTOCOL` from 17 to 18 in `crates/pernix-api/src/lib.rs:59` and `crates/pernix-cli/src/conn.rs:13`. `--json` prints the frame like the pause frame.
  - Tests: V8 in `bell.rs`: key from before the first start with a row gets one line, a later key none, a restart repeats none. V4: one line test for the printed text. `settings.rs`: `upgradeNews` survives a round trip, in an existing test.
  - A type the web does not use gets no file in `web/src/api/`.
  - Gate: Rust gates. Web gates only if a file under `web/` changed.
  - Acceptance: V8 and V4 green. An old settings file without `upgradeNews` still loads.

- [x] 5 Manuals: record every hold, hold behind another item, human first
  - Files: src/pernix/skills/pernix-coordinator/SKILL.src.md, src/pernix/agents/pernix-foreman.src.md, src/pernix/skills/pernix/SKILL.src.md, pernix/skills/pernix-coordinator/SKILL.md, pernix/opencode/skills/pernix-coordinator/SKILL.md, pernix/agy/skills/pernix-coordinator/SKILL.md, pernix/skills/pernix/SKILL.md, pernix/opencode/skills/pernix/SKILL.md, pernix/agy/skills/pernix/SKILL.md, pernix/agents/pernix-foreman.md, pernix/opencode/agents/pernix-foreman.md, pernix/agy/agents/pernix-foreman.md, tests/unit/pernix-manuals.test.mjs, tests/unit/pernix-skill.test.mjs, docs/specs/2026-12-29-quiet-items/closeout.md
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - Purpose: R2.1 to R2.3, R2.5, R3.6, R4.7, R5.1 to R5.3, R6.1, R6.2. Design "R2, R5, R6: Manuals", "Closeout note of it_885cf49669".
  - Coordinator manual: `## Wakes` gets the design's text word for word, in place of the line "Before a turn ends on a job or CI outside the PR". `## Watch lines`, `nudge`: `Your wait ended` -> record it again if it still holds, else go on.
  - Foreman manual, every row of the design table: `Agent stopped` (line 86) with the check first and the abandoned dependency, `Waits until` (line 88), the hold rule (line 146) and `## C traffic` with `pernix item dep add` in the same turn and the kind by status, the open `--needs-reply` question when the human must act first.
  - Shared manual, `## Doorbell`, one line: `pernix upgrade:` holds new rules, follow them from now on.
  - Limit: `src/pernix/skills/pernix/SKILL.src.md` has 16383 bytes, `tests/unit/pernix-skill.test.mjs:86` allows 16384. Shorten wording inside `## Doorbell` by as much as the new line needs. Keep every rule, command and the meaning. `pernix-skill.test.mjs:168-184` holds some of its sentences word for word: shorten the others first. Do not raise the limit. Show old and new wording in the report. Does not fit: stop and ask.
  - Rendered files: `node scripts/build.mjs`, never by hand. Exactly the nine files of the list change.
  - Closeout of it_885cf49669: one line in "Where the code differs from the approved documents", the three replaced points of the design. Its approved documents stay untouched.
  - Rust render goldens: `crates/pernix-rules/tests/fixtures/render/` stays untouched. The sources of product, architect, qa and teamlead are not edited.
  - The two test files change only if an existing assertion holds the old wording. No new test.
  - Gate: `node scripts/build.mjs --check`, then `node --test --test-concurrency=1 tests/unit/*.test.mjs tests/integration/install.test.mjs tests/integration/bootstrap.test.mjs` with scratch HOME, then the Rust gates (the CLI and the rules embed role files), then `git diff --stat f544cbce5 -- crates/pernix-rules/tests/fixtures/render` prints nothing.
  - Acceptance: three sources, nine rendered files and the closeout line in one commit, `--check` exits 0, goldens untouched.

- [ ] 6 Card names the item it waits for, then the entry size
  - Deps: 2, 3, 4, 5
  - Files: web/src/board/Card.tsx, web/src/board/BoardPage.tsx, web/src/board/Column.tsx, web/src/board/board.css, web/src/board/board.test.tsx, web/src/item/LinkTip.tsx, web/src/item/chips.ts, web/src/item/Header.tsx, web/src/item/item.css, web/src/item/flag-matrix.test.tsx, web/e2e/card-tips.spec.ts, web/e2e/fake/fixtures.ts, web/scripts/size-limits.mjs, crates/pernix-cli/src/out.rs
  - Agent: claude:claude-haiku-5-5:high
  - Verify: standard
  - BLOCKED until the human has answered A or B in thread `th_d7e4ec2e68` of it_739c2ce8d2. Coordinator: do not start it before. Answer A: build as below. Any other answer: back to the design first, this block does not cover it.
  - Purpose: R4.3, R4.4, R8.3. Design "Card: option A", "Size", "CLI".
  - Chip "Blocked by 2h" with the "i" and the tooltip of the item page (`LinkTip`): linked id, title, "Merge waits until it is Done." Item limit: "Blocked", as today. Filter name "Blocked" stays.
  - Text from `depInfo`, one source for page and card. It must not pull `chips.ts` into the entry: move it to a module that is in the entry already, such as `Card.tsx`, with plain arguments for what only `ItemView` knows. Item page text stays the same: `flag-matrix.test.tsx` stays green.
  - Title of the other item comes from the board entries. `Card` draws again only when `sig` or `now` changes, and `sig` is the JSON of its own entry (`BoardPage.tsx:441`): put the title into it. Unknown title: the variants of `depInfo`, link stays.
  - Chip stands in the same `<span>` as the other chips in `.px-card__flags` (`Card.tsx:368`), outside the card's own link. As a direct child it stands 2 px too high.
  - Spoken name: "Blocked by", age, id, title. Styles of `LinkTip` move to `board.css`.
  - CLI, `out.rs:763`: `pernix item show` and `item list` print `Blocked by it_4c1a90be27 2h`. Item limit: `Blocked`, as today.
  - Tests: V5 in `board.test.tsx`: dependency shows "Blocked by" with link and title, item limit shows "Blocked". V4 in `out.rs`. One assertion in an existing test of `card-tips.spec.ts`: equal tops of two chips in one row on the phone.
  - Size, the last step. Coordinator merges `origin/main` into the branch before it: it_d91e4d3f3a and it_d67ccd24cc change the same number. Then build, raise `entry` in `SIZES` to the measured value of that build (the design's 61303 is an estimate), add `src/item/LinkTip.tsx` to `ENTRY_MODULES`. No other new module, import or preload in the entry: stop and ask. Another part over its limit: stop and ask. Never cut a function for size.
  - Main changes the entry again before the merge: coordinator has the size measured again.
  - Gate: Rust gates, Web gates, then `pnpm --dir web run e2e --workers=2`, headless, after the build.
  - Evidence: pictures of the built card, light and dark, computer and phone, headless, as files for the PR.
  - Acceptance: V4, V5 and the chip assertion green, size check green with the measured number, pictures match option A.

## Changelog

- 2027-01-01: first draft.
