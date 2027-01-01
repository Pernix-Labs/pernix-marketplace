---
status: approved
createdAt: 2027-01-01T13:20:00Z
updatedAt: 2027-01-01T17:30:00Z
approvedAt: 2027-01-01T17:30:00Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Waiting coordinators show as "Agent stopped" because they never learn to record the wait

**Spec ID:** 2027-01-01-waiting-coordinators

Scope: what a person or agent sees, on built code. V1-V8 of the design are not repeated (list at the end).

## Preconditions

- After code review, on the PR head. Record its sha.
- Scratch only: `HOME`, data dirs, repos, `CARGO_TARGET_DIR`, pnpm store. `CLAUDE_CONFIG_DIR` and every `ORCA_*` unset by explicit `unset` lines, except values the rig sets. Never installed pernixd or its data dir, human's board, real `orca`, `claude`, `codex`, `opencode`, `agy`, desktop, browser extension.
- Each step waits on a state (CLI read, `fake-orca.log` line, visible element), never on a sleep. Nobody waits real minutes.
- Headless Playwright. Look at every screenshot. Report names their folder.

**Rig D (behaviour, TC1-TC5, TC7):** scratch copy of `crates/pernix-daemon/examples/web_host.rs`, never committed: real pernixd code, embedded web, fake Orca, scratch repo, injected clock.

- Copy reads commands: move clock, restart pernixd on same data dir, rewrite fake Orca rows. No 15 min stop. Agents can claim, as in `crates/pernix-daemon/tests/pause.rs`.
- **Clock moves in steps of 30 s, one quiet check per step.** A gap over 60 s adds nothing to any limit, so one big jump proves nothing.
- Actors, each with own fake terminal: foreman `00` (runs, watches the board), coordinators `01` to `04` (claude unless named), human = web session. `pernix` = built CLI with that data dir and the actor's claim.
- "Works" = agent row `working`. "Stops" = row `done`, `state_started_at` = rig clock. A command of a coordinator runs while it works. `lastOutputAt` follows the rig clock.
- "Drain" = `pernix watch --drain` as that actor. "Cut drain" = same, `| cut -c1-200`.
- "Read" = `pernix item show <id>`, `pernix item list`, card in the web app.
- Each case: fresh data dir. Drain all before step 1. Minutes count from the stop named in the step.

**Rig S (screens, TC6):** built `web/dist` on e2e fake server `web/e2e/fake`, page clock `web/e2e/clock.ts`. Computer 1440x900, phone 393x852 with touch, each light and dark.

## Cases

### TC1 Long title, cut wake-up, agent records its wait

Covers: R1.1, R1.2, R8.1

Set-up: Rig D. Task `I`, In Progress, title of 200 characters, coordinator `01`.

1. `01` stops. Clock 15.5 min on. `01`: cut drain.
2. `01` works. Run the command exactly as the cut line shows it, only the two values filled in: `it_X to merge`, now + 3 h. Nothing else, no manual. `01` stops.
3. Clock 35 min on. Read `I`, open "i" on the card. Drain `00`, `01`.

Expected:

- 1: one `nudge`. Cut text holds the command whole. Reader without a manual knows what to do.
- 2: exit 0.
- 3: no red. Card "Waits until <local time>", "i" names `it_X to merge`, CLI names both. No line for `00` or `01`.

### TC2 Other wake-up lines, whole and cut

Covers: R1.1-R1.5, R2.4

Set-up: Rig D. All titles 200 characters.

| Item | State |
|---|---|
| `A` | Spec, Specifying, `01`, decision open whether design still fits |
| `B` | Task, In Progress, `02`, agent codex |
| `C` | Spec, Specifying, `03`, design in Auto Approve just submitted |

1. All three stop. Clock 15.5 min on. Drain `01`, `00`. Keep whole lines, then cut each at 200.
2. Clock to 30.5 min. Drain `00`. Same.

Expected, texts as in design R1 table:

- 1: `01`: one line for `A`, command whole in the cut. `00`: `B` cut says type in the terminal, `C` cut names the step to do. `02`, `03`: no `nudge`.
- 2: `00`: for `A`, cut starts with the question whether the agent holds on purpose, before restart or replace.
- Every whole line: one line, title last, item id, status, step. Plain to read, no fact twice.

### TC3 A later turn ends the wait, the agent is told once

Covers: R3.1-R3.4, R8.2

Set-up: Rig D. Task `I`, In Progress, `01`. `01` works, records a wait for `load test`, 3 h, stops.

1. Clock 1 min on. `01` works without any `pernix` command (stands for mail from the foreman), stops. Next check. Read `I`. Drain `01`, `00`.
2. `01` works, runs the command of that line with `load test` and now + 3 h, stops. Clock 35 min on. Read `I`. Drain `01`, `00`.
3. `01` works, records a new wait in that same turn, stops. Clock 1 min on. Drain `01`.
4. `01` works without a command, stops. Next check. Drain `01`.
5. `01` works (only reads), stops. Clock 14 min on. Drain `01`. History of `I` in the web app.

Expected:

- 1: `01`: one line `Your wait ended`, command whole, `load test`. Not red. `00`: none.
- 2: no red. Card "Waits until", `load test` behind "i". `01`: none. `00`: only today's one line about a second wait in a row (item, text, end).
- 3: no line.
- 4: one new `Your wait ended`.
- 5: no line. History: one sentence per ended wait that was told (two in all), in plain words.

### TC4 Blocked by an open dependency

Covers: R4.1-R4.3, R4.5, R4.6, R8.3

Set-up: Rig D. Items `T1`, `T2`, open. Tasks `I` (`01`) and `J` (`02`), In Progress, work left. `00`: `pernix item dep add I T1 --until merge`, same for `J` with `T2`.

1. `01` stops, terminal row of `02` gone. Clock to 5.5, 15.5, 31 min. At each: Read both, drain `00`, `01`.
2. `T1` reaches Done. Next check: Read `I`.
3. Clock 14 min on: drain `01`. To 15.5 min: drain `01`. To 31 min: Read `I`, drain `00`.

Expected:

- 1, `I`: "Blocked by" with age, grey "Inactive for 5m", "15m", "31m" beside it. Never red, no `nudge` to anybody.
- 1, `J`: "Blocked by" and red "No agent" from 5.5 min on. `00` gets only today's one line for the closed terminal.
- 1, CLI: `item show` and `item list` say `Blocked by <id of T1> <age>`, no bare "Blocked". Same states as the card.
- 2: no "Blocked by", no "Inactive for": count starts at zero.
- 3: nothing at 14 min, one wake-up at 15.5 min, red "Agent stopped" and one line for `00` at 31 min.

### TC5 Blocked by an abandoned item

Covers: R1.1, R1.2, R4.6

Design Q1. Set-up: Rig D. Item `T`, open. Task `I`, In Progress, title of 200 characters, `01`. `00`: `pernix item dep add I T --until merge`.

1. `01` stops. Clock 20 min on. Drain `01`.
2. `T` is abandoned. Next check: Read `I`.
3. Clock 15.5 min on. Drain `01`, whole and cut.
4. Clock to 31 min. Read `I`. Drain `00`.
5. `00`: `pernix item dep rm I T`. Read `I`.

Expected:

- 1: no line.
- 2: "Inactive for" gone, not red.
- 3: one wake-up. Cut holds the command whole. Whole line says to ask the foreman to remove or replace the dependency, title after it.
- 4: red "Agent stopped". `00`: one line, step is to remove or replace the abandoned dependency.
- 5: exit 0, "Blocked by" gone.

### TC6 "Blocked by" on the card

Covers: R4.3-R4.5

**Depends on the human's answer A or B in thread `th_d7e4ec2e68`. Open on 2027-01-01. Written for A. No answer: result `blocked`. Answer B: rewrite this case first.**

Set-up: Rig S. Cards: `D1` blocked by an item with a long title, quiet for 20 min. `D2` blocked, target's title unknown. `D3` blocked by an abandoned item. `D4` held by the item limit.

1. Board, four formats. Compare `D1` with the pictures: `at_c78af45b4e` computer dark, `at_17d90fd9c1` computer light, `at_1dd9902ae9` phone dark, `at_33fd130c31` phone light.
2. Each format: measure top of every chip in one row of `D1`.
3. Computer: hover "i" of `D1` to `D3`. Move into the tooltip, click the link. Back. Click the card beside the chip.
4. Keyboard: Tab to "i" of `D1`, Tab to the link, Escape.
5. Phone: tap "i" of `D1`, tap outside, tap "i" again, tap the link.
6. Item page of `D1`: same chip and tooltip. Accessibility snapshot of the card.

Expected:

- 1: words, colours, order, icon place as in the pictures. "Inactive for 20m" grey beside it. Nothing clipped or overlapping, also with the tooltip open at the screen edge. `D4` says "Blocked", no target.
- 2: tops equal.
- 3: `D1` linked id, whole title, what waits until Done. `D2` link, no title, no gap or "undefined". `D3` says abandoned, remove or replace. Moving in keeps the tooltip open. Link opens the other item, card opens its own.
- 4: focus opens, Escape closes and returns focus to "i".
- 5: tap on "i" opens no item, tap outside closes, link opens the other item.
- 6: texts equal on both. Card's spoken name has "Blocked by", age, id, title.

### TC7 Running sessions learn the new rules after an upgrade

Covers: R7.1-R7.3

Set-up: Rig D, two builds: base `4277a793c` and PR head, each with own `CARGO_TARGET_DIR`. Base pernixd and base CLI on a fresh data dir. `00` and three coordinators, each on an own item in In Progress: `01` claude, `02` opencode, `03` antigravity. Each drained once. Clock 10 min on. Stop base pernixd.

1. Start PR head pernixd on the same data dir, same fake Orca rows, `pernix` = PR head CLI. Read `fake-orca.log`.
2. Cut drain, then drain again: `00`, `01`, `02`, `03`.
3. Clock 1 min on. New terminal `04` takes a new item. Drain `04`.
4. Restart pernixd. Drain all five.

Expected:

- 1: doorbell message to each of the four, nobody restarted, human did nothing.
- 2: first drain, one `pernix upgrade:` line each: `01` to `03` the wait command, `00` the dependency command. Command whole in the cut. Rest of the whole line understandable without a manual. Second drain: none.
- 3: no `pernix upgrade:` line.
- 4: none for anybody.

## Left to tests and review

QA checks that each named test exists and is green on the PR head. It does not repeat them.

| Requirement | Proof |
|---|---|
| R1.2, R1.3, R1.5 for every line, step and status, R8.4 | V1 |
| Exact minutes of R3, R4 | V2, V3 |
| R8.1-R8.3 red on unfixed code | V6, V7, design "Reproduction on unfixed code" |
| R2.1-R2.3, R2.5, R3.6, R5.1-R5.3, R6.1 | code review: manual text, rendered for all three programs (`node scripts/build.mjs --check`) |
| R3.5, R7.4 | done in the design |
| R4.7 | code review: one note in `closeout.md` of it_885cf49669, approved documents untouched |
| R6.2, R6.3 | no code change, existing tests of "Waiting on you" stay green |

Not shown here: real older sessions of the three programs, a real phone.

## Changelog

- 2027-01-01: first draft.
