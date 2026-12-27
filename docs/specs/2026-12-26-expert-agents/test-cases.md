---
status: approved
createdAt: 2026-12-26T10:38:23Z
updatedAt: 2026-12-26T10:38:23Z
approvedAt: 2026-12-26T10:39:18Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: Experts with Codex, OpenCode and Antigravity

**Spec ID:** 2026-12-26-expert-agents

Scope: TC1-TC4 on fakes, run by QA. TC5-TC7 are real runs, run by the foreman before merge. Left to unit and integration tests or code review, not here:

- `ask` with a scripted Orca terminal, per new agent: follow-up after a closed terminal (R2.3), instruction quoting at full size (R2.4), signed-out refusal (R3.2 for `ask`), prompt then same `ask` (R4.1-R4.4), turn without text (R2.6), one more read of the row for claude if the code needs it (foreman note 1).
- Agy's file: mode, and removal after a killed `ask`, once (R2.9, foreman note 2).
- Refusal to ask another expert or change the board (R2.7), Needs you for a sent question (R4.5): shared code, existing tests.
- One table entry per agent (R5.4), exit 52 text in four files (R7.1): code review.
- axe runs.

## Preconditions

### Fakes (TC1-TC4)

- Never real `orca`, `claude`, `codex`, `opencode`, `agy`, or installed pernixd. `HOME` scratch. `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and every `ORCA_*` unset. `PATH` = dir `F`, then system dirs. `command -v` of all four agents must print a path in `F` before a rig starts, else stop.
- Headless Playwright only. Look at every capture. Formats: desktop 1440x900 light, same dark, phone 393x852 light.
- Texts: this design's "Texts", else as shipped.

**Rig S (screens):** `web/dist` on e2e fake server `web/e2e/fake`, data as in the design pictures.

**Rig D (behaviour):** scratch copy of `crates/pernix-daemon/examples/web_host.rs`, never committed. Real pernixd code, embedded web, scratch data. Start fresh per case, it ends itself after 15 min.

- Fake Orca lists `claude`, `codex`, `opencode`, `antigravity`, models for `claude` only. Variant `D-`: same without `antigravity`.
- `F/claude auth status --json`, `F/codex login status`, `F/agy login --status`: signed in by default, each switched by its own file beside it. Signed out: `{"loggedIn":false}`, exit 1 with "Not logged in", exit 1. `F/agy` also prints `probe@example.invalid`. `F/opencode`: logs its call, exit 2.
- `F/claude -p …`: logs argv and stdin, prints file `reply`.
- Sign in with built `pernix --data-dir <data> open --no-browser`. `pernix` in TC2-TC4 = built CLI with that `--data-dir`, `<P>` = its project.

### Real runs (TC5-TC7, foreman)

- `pernix` and pernixd both built from the PR head, record sha. Record versions of Orca and the agent, and the human's Orca permission choice for it. Change none of his settings or logins.
- pernixd of the branch must hold the test repo's store: two pernixd can't open one repo (`crates/pernix-store/src/repo.rs`). Foreman picks how.
- Asker = plain Orca terminal in a new worktree of a test repo with a `README.md`, not yet trusted by the agent. `<I>` = a test item of that repo. Push of its `pernix` branch off, put back after.
- Only the human answers a prompt of an agent.

Steps, same for each agent `<a>`, model `<m>` = cheapest it has:

1. `pernix expert add "Files <a>" --agent <a> --model <m> --about "Files in this repo." --persona-file p.txt`. `p.txt`, two lines: `Start every answer with PINE.` and `Quotes "a" 'b', $HOME and` followed by `` `date` `` `are plain text.` Then `pernix expert list`.
2. Asker: `pernix expert ask "Files <a>" --item <I> "Read README.md and give its first line."`. Exit 50 or 51: run `next`. Prompt shown: leave it a while, human answers in the terminal, then run `next`.
3. While the terminal is open: `ps -axo args` line of the agent.
4. `pernix expert ask "Files <a>" --item <I> --session cs_<id> "Which file did I ask about?"`.
5. `pernix expert stop cs_<id>`. Open the chat in the web app. `pernix expert log --item <I>`.
6. `orca terminal list`, `ps` for the agent, `ls -A <data>/expert-run`, `git status --short` in the worktree. `pernix expert rm "Files <a>"`.

Expected for each: 1 added, no "can't run" mark. 2 answer starts with PINE and holds the real first line, recorded once. Prompt, if any: terminal stays open, `waiting` reported, question not sent twice. 3 permission flag as in the design's table for the human's choice, and `<m>`. 4 same terminal, turn 2, starts with PINE, names `README.md`. 5 terminal closes, chat and log show `<a>` and `<m>`, not Claude. 6 no expert terminal, no process, no agy file, no changed file in the worktree.

Result: foreman gives QA the output per step, QA records it. Not run = `blocked`. A failed run goes to the foreman with step and output. No agent is dropped without the human's word (R5.3).

## Cases

### TC1 Built screens match design pictures

Covers: R1.1, R1.4, R2.6, R2.8

Rig S. Bring each built screen to the picture's state, in all three formats, compare side by side.

| Pictures | State |
| --- | --- |
| `P1-agents-*` | New expert, Agent list open |
| `P2-codex-*` | New expert, Codex chosen, scrolled to end |
| `P3-chat-*` | chat of a Codex expert |
| `P4-failed-*` | chat of an OpenCode expert, last turn without answer |

1. Compare all pictures.
2. New expert: choose OpenCode, Antigravity, then Claude.
3. Open a chat of a Claude expert.

Expected: 1 layout, texts, order, sizes, colours match. Report names every difference. Nothing clipped or overlapping, both locked fields readable in full. 2 locked fields as for Codex, right agent named. Claude: Model and Effort usable, layout as on `main`. 3 Claude logo and model as on `main`.

### TC2 Add and edit an expert per agent

Covers: R1.1-R1.8, R5.4

Rig D.

1. Settings, New expert: one each with Codex, OpenCode, Antigravity, other fields by hand. Desktop, Codex also on phone.
2. `pernix expert show` of each, text and `--json`.
3. `pernix expert add A1 --agent agy …`, `add A2 --agent antigravity …`, `add G1 --global --agent codex …`. `show` each. Look at the rows in Settings.
4. `pernix expert add C1 …` without `--agent`, `--model`, `--effort`. Open New expert, look at Agent.
5. Settings: Edit C1, agent to Codex, Save, `show C1 --json`. Back to Claude with a model, Save.
6. `pernix expert add X …` with each: `--agent claude --model nope`, `--agent codex --model any-name`, `--agent opencode --effort high`, `--agent gemini`.
7. `D-`: `pernix expert add Y --agent agy …`. New expert, open Agent list.

Expected: 1 all saved. 2 own agent, no model, no effort. 3 A1 and A2 both `antigravity` in CLI, "Antigravity" in Settings, G1 saved as global. 4 Claude both times. 5 no model or effort left from Claude, then the chosen model. 6 first, third and fourth refused with a reason, fourth names the four agents, nothing stored. Second saved. 7 refused, names antigravity and "not installed".

### TC3 Can't run marks per agent

Covers: R3.1-R3.6

Rig D, one expert per agent.

1. `claude` signed out, rest signed in. Settings, `pernix expert list`, `show` each, text and `--json`.
2. `claude` in, `codex` out. Hide the tab, show it. Repeat reads.
3. `codex` in, `agy` out. Same.
4. Remove `F/codex` and `F/agy`, fresh start. Same.
5. `D-` with an Antigravity expert already stored. Same.
6. Search `<data>`, pernixd's output, CLI output and API replies for `probe@example.invalid`. Read the log of `F/opencode`.

Expected: 1-3 only the signed-out agent's expert is marked, right name in Settings and CLI. 4 Codex and Antigravity unmarked, state `unknown`. 5 marked "not installed", Edit and Remove work. OpenCode never marked, state `unknown`. 6 no hit, no sign-in call.

### TC4 Fill in suggests an agent that can run

Covers: R5.4, R6.1, R6.2

Rig D, Fill in runs on `F/claude`.

1. Reply names `codex`, no model. New expert, description, Fill in. Create expert.
2. Same reply with model `opus-5.5` and effort `high`. Fill in on a fresh form.
3. `D-`. Fill in, read the schema in the log of `F/claude`. Then a reply that names `antigravity`.

Expected: 1 Codex chosen, Model and Effort locked, saved. 2 Model and Effort empty. 3 schema lists `claude`, `codex`, `opencode` only. Second reply: shipped bad-reply error, fields unchanged.

### TC5 Real run: Codex

Covers: R2.1-R2.5, R2.7-R2.9, R4.1-R4.3, R5.1, R5.2

Real-run steps, `<a>` = `codex`. A trust prompt is likely.

Expected: as listed there.

### TC6 Real run: OpenCode

Covers: R2.1-R2.5, R2.7-R2.9, R4.1-R4.3, R5.1, R5.2

Real-run steps, `<a>` = `opencode`. Needs a working subscription or a free model (human's answer in th_6f46c620d6).

Expected: as listed there. Step 3: no permission flag.

### TC7 Real run: Antigravity

Covers: R2.1-R2.5, R2.7-R2.9, R4.1-R4.3, R5.1, R5.2

Real-run steps, `<a>` = `agy`. A trust prompt is likely. After step 4 also: `ls -A <data>/expert-run`, then ask with `--session` "Run git status with your shell tool. Give its first line."

Expected: as listed there, name shown is `antigravity`. Folder empty while the terminal is still open. Shell command runs: the `tools` list still fits this agy version.

## Changelog

- 2026-12-26: first draft.
