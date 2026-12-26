---
status: approved
createdAt: 2026-12-26T09:47:26Z
updatedAt: 2026-12-26T09:51:00Z
approvedAt: 2026-12-26T09:51:00Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Choose the agent for Pernix's own AI help

**Spec ID:** 2026-12-26-assist-agent

Scope: what a person sees or runs, on built code with fakes. Not here:

- Real claude and codex: foreman, design "Real codex run".
- Left to unit tests: text escaping, schema forms, codex reply parsing. Left to web e2e: axe runs.

## Preconditions

Both rigs:

- Fakes only. Never real `orca`, `claude`, `codex`, installed pernixd or the real Pernix data folder. `HOME` scratch. `CLAUDE_CONFIG_DIR` and every `ORCA_*` unset. `PATH` = scratch dir `F`, then system dirs. `command -v claude` and `command -v codex` must print paths in `F` before a rig starts, else stop.
- Headless Playwright only. Formats: desktop 1440x900 light, same dark, phone 393x852 light.
- Texts: design "Texts that change", tables "Old/New" and "New".
- Keep all captures, list their paths in the report: foreman looks at them before the verdict.
- Wait for a state (log line, file, text), never for a time.

**Rig S (screens):** `web/dist` on e2e fake server `web/e2e/fake`, data as in design pictures.

**Rig D (behaviour):** scratch copy of `crates/pernix-daemon/examples/web_host.rs`, never committed. Real pernixd code, embedded web, fake Orca, scratch data. Prints `ui` and `data`, ends itself after 15 min: start fresh per case. Changes in the copy:

- Terminals and run list as in `start_world_procs` (`crates/pernix-cli/tests/common/mod.rs`), so a foreman (`fm_env`) and a worker (`claim_env(WORKER)`, its worktree as there) can call.
- A way to restart pernixd on same data: `stop()`, then `start()`. `ui` may change.
- Fake Orca lists only `claude`, models `opus-5.5` and `sonnet-5.5`, efforts low, medium, high (support default). So `haiku` is not in the list, and no models are known for `codex`.

Sign in with built `pernix --data-dir <data> open --no-browser`. `pernix` below = built CLI with that `--data-dir`. Caller is human unless a step says otherwise.

`F/claude` and `F/codex`: repo's fakes, or scratch scripts with same interface where a step needs more. They keep settings and log beside themselves, pernixd clears their env. Each can:

- answer its sign-in check: signed in or out.
- log each run: arguments, stdin, cwd and its listing, schema, own pid, pid of one long-lived child.
- block while file `hold` exists, then print a set reply and exit with a set code.

Default: both signed in, good reply with agent `claude`, exit 0, no `hold`. "Run gone" = both logged pids dead, logged folder deleted, no `<data>/assist.json`.

## Cases

### TC1 Built screens match design pictures

Covers: R2.1, R3.1-R3.4, R6.3, R6.6

Rig S. Bring each built screen to the picture's state, in all three formats. Compare side by side.

| Pictures | State |
| --- | --- |
| `P1-default-*` | Settings, nothing chosen |
| `P1-signed-out-*` | codex chosen, signed out |
| `P2-change-claude-*` | Change, nothing chosen |
| `P2-change-codex-*` | Change, codex chosen |
| `P2-agents-*` | same, Agent list open |
| `P3-failed-*` | New expert, codex chosen, run ended with `failed` |

Expected: layout, texts, order, colours match. Up to 4 CSS px difference is no fail reason. Report names every other difference. Nothing clipped or overlapping. Agent list holds claude and codex only.

### TC2 Settings: marks, live change, errors

Covers: R3.1, R3.2, R3.4-R3.8

Rig S. Capture steps 1, 3 and 5 in all three formats.

1. codex chosen. State in turn: `not-installed`, `not-offered`, `unknown`, then state read fails.
2. Settings open. Another client sets claude, `sonnet-5.5`, high. Then "Applies to": pick a project.
3. AI help read fails. Reload Settings. Let it work again, click Retry.
4. Server down. Look at Change on row AI help, by mouse and keyboard.
5. Server up. Change, pick codex, Save, server refuses. Then let it work, Save again.
6. Change, "Use default".

Expected: 1 missing mark, then left-the-list mark, then no mark twice. Row and Change stay. 2 row changes without reload, stays with "Set for all of Pernix" after the pick. 3 "Can't load AI help." with Retry, role rows still usable, then row. 4 disabled, reason shown. 5 reason in the dialog, codex still picked, then saved and closed. 6 row shows Haiku, low, "Built-in default".

### TC3 The setting decides what runs

Covers: R1.1, R1.2, R1.5, R1.6, R2.4, R2.6, R5.1-R5.3, R6.6

Rig D.

1. Nothing chosen. New expert, description with unique word `zebra-417`, Fill in. `pernix expert draft "x"`.
2. Settings, Change: claude, `sonnet-5.5`, high, Save. Fill in.
3. Create `hold`. Fill in. While it is open: `pernix settings ai-help --agent codex`, then `pernix expert draft "x"`. Remove `hold`.
4. New expert again. Read prompt box help. Fill in. `pernix expert draft "x"`.
5. Restart pernixd. `pernix settings ai-help`. `pernix expert draft "x"`.
6. Settings, "Use default". Fill in. `pernix settings ai-help --agent claude --model haiku --effort low`.
7. Search `<data>` and scratch clone for `zebra-417`, and clone for `aiHelp`.

Expected:

- 1 both ran claude with `haiku`, `low`.
- 2 claude with `sonnet-5.5`, `high`.
- 3 second call says busy, codex not started. Open run ends as claude and fills the form.
- 4 help names Codex. Both ran codex, no model, no effort. Form is filled, agent field says claude.
- 5 codex still set and run.
- 6 claude, `haiku`, `low` again. Last command accepted.
- 7 no hit.
- Every run: arguments as design D2 or D3, with schema. claude has empty `--tools`. codex has full `--disable` list, `-s read-only`, `--web-search disabled`. Model gets only typed text and fixed instructions. cwd empty. Run gone afterwards.

### TC4 CLI: read, set, refuse, who

Covers: R1.3-R1.5, R2.1-R2.5, R4.1-R4.4

Rig D. After each refusal: `pernix settings ai-help --json` is as before.

1. `pernix settings ai-help`, text and `--json`. `pernix settings ai-help --help`.
2. `--agent opencode`. `--agent claude --model nope`. `--agent claude --model sonnet-5.5 --effort max`.
3. codex signed out: `--agent codex`. Read, text and `--json`. Rename `F/codex` away, read again, put it back.
4. As foreman: `--agent claude --model opus-5.5 --effort low` without `--quote`, then with `--quote "use opus"`.
5. As worker: `--agent codex`, with and without `--quote`. `--unset`.
6. As human: `--unset`. Read `aiHelp` in `<data>/settings.json`.
7. Search `ai-help` in `SKILL.md` of the three skill copies (design "CLI").

Expected: 1 approved text for default. JSON tells agent, model, effort, that it is the default, and `state`. Help lists the five flags. 2 all refused, approved texts, first names claude and codex. 3 saved. Second line says signed out, then missing, `state` agrees. 4 refused with `HumanWordRequired`, then saved. 5 all refused. 6 default again. Every saved change is in the file, in order, with who and when, "use opus" at the foreman's. 7 at least one hit in each.

### TC5 Agent can't run: texts, retry, by hand

Covers: R2.5, R5.4, R6.1-R6.5, R6.7

Rig D. codex chosen. New expert open, description and Name typed. Per row: set the cause, Fill in, `pernix expert draft "x"`, undo the cause, Fill in again. No pernixd restart.

| Row | Cause | Text (design) |
| --- | --- | --- |
| a | `F/codex` renamed away | can't find Codex, names `pernix daemon install` |
| b | signed out, run exits 1 | signed out |
| c | signed in, run exits 1 | couldn't fill in the form |
| d | run exits 2 | too old |
| e | exit 0, reply misses a field | reply didn't fit |

1. All five rows.
2. Choose claude. Rows a, b, c, e with `F/claude`.
3. During the last error: fill every field by hand, Create expert.

Expected: 1 and 2 form and CLI show that text with the name of the agent that ran, CLI exit not 0. Description and Name stay. Next Fill in works, Name stays as typed. The other agent never started. 3 expert is created with typed values.

### TC6 A run ends: Stop and upper limit

Covers: R5.3, R6.3, R6.5

Rig D, codex chosen, `hold` present in steps 1 and 2.

1. Fill in, wait for the log line, Stop.
2. Start again with run limit zero, through the test `Hook` (design D14). Fill in.
3. Start again without the limit, remove `hold`. Fill in.

Expected: 1 run gone, fields unchanged, no error. 2 "couldn't fill in the form" text with Codex, description stays, run gone. 3 form is filled.

### TC7 Stored value broken or no longer offered

Covers: R1.2, R1.7, R5.4

Rig D. First set codex, then set cards per column to 9. Before steps 1 and 2: stop pernixd, edit `aiHelp` in `<data>/settings.json`, start.

1. Add a last change that can't be read (its `entry` is a number), codex change before it stays. Open Settings. `pernix settings ai-help`, `pernix settings cards-per-column`, `pernix expert draft "x"`.
2. Replace it with a valid last change, agent `opencode`. Open Settings. `pernix settings ai-help`. Fill in. `pernix expert draft "x"`.
3. In Settings choose claude, `sonnet-5.5`, high. Fill in.

Expected: 1 default shown and run, codex not started, cards per column 9. 2 row and CLI name the agent with left-the-list mark, form and CLI show approved text, no agent started, no draft. 3 saved, claude runs with it.

## Changelog

- 2026-12-26: first draft.
