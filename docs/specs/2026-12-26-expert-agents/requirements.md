---
status: approved
createdAt: 2026-12-26T10:14:12Z
updatedAt: 2026-12-26T10:14:52Z
approvedAt: 2026-12-26T10:15:37Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Experts with Codex, OpenCode and Antigravity

**Spec ID:** 2026-12-26-expert-agents

## Introduction

Item it_4dffe2cdb3. Experts run on `claude` only today. This spec adds Codex, OpenCode, Antigravity ("new agents" below), on the start command seam of the [experts design](../2026-12-24-experts/design.md) (D2, D6a, D15, D18). Asking, record, chats, stop stay as shipped.

## Facts

- **F1.** `EXPERT_AGENTS` = `claude`. Web form has its own copy. (`crates/pernix-model/src/expert.rs:8`, `web/src/system/ExpertForm.tsx:29`)
- **F2.** `expert_command` refuses every agent but `claude`, and Windows. (`crates/pernix-cli/src/role.rs:347`)
- **F3.** `ask` checks Claude's sign-in, names Claude in the refusal and reads Orca's permission choice for `claude`, whatever agent expert has. (`crates/pernix-cli/src/expert_ask.rs:131-135,381,1243`)
- **F4.** Expert without model gets built-in model `opus` in `ask` check. No new agent has it, so agent alone would be refused. (`crates/pernix-cli/src/expert_ask.rs:124-130`, `crates/pernix-cli/src/expert.rs:952`)
- **F5.** `pernix agents` lists 0 models for `codex`, `opencode`, `antigravity` (read 2026-12-26). Orca's id is `antigravity`, program is `agy`. (`crates/pernix-cli/src/role.rs:134,221`)
- **F6.** Availability reads Claude's sign-in for every expert agent. (`crates/pernix-api/src/assist.rs:264-285`)
- **F7.** Chat dialog shows Claude logo and model label for every expert. (`web/src/item/ExpertChats.tsx:217-228`)
- **F8.** Fill in may return any agent of `EXPERT_AGENTS`, installed or not. (`crates/pernix-api/src/assist.rs:407`)
- **F9.** Spike it_9f6321a58d (at_8971d7ce17): OpenCode took persona and a follow-up. Codex and Antigravity answered one question, follow-up not tried. Both ask a person to trust the folder first.
- **F10.** Spike it_7bdde2fa27: OpenCode with an ended subscription starts, then fails at first model call. Trust prompt closed the terminal, since fixed by it_e0d768eef8, not yet seen working with a real new agent.
- **F11.** `codex login status` exits 1 when signed out (it_3f408dfc20). Reports name no such check for OpenCode or Antigravity.
- **F12.** Exit 52 line doesn't say that a late `wait` also lists asker's own changes. (`src/pernix/skills/pernix/experts.md:10` and copies in `pernix/`, `pernix/agy/`, `pernix/opencode/`; CONV-1 of #276)

## Goals

- **G1.** Expert runs on each new agent, made in CLI or web app, answers questions and follow-ups.
- **G2.** Agent that can't run shows as such, with reason.
- **G3.** Person can answer an agent's prompt. Terminal stays open.
- **G4.** One real run per agent proves it.

## Non-goals

- **NG1.** Tool limits for experts (human: normal tools).
- **NG2.** Assignment, item page, start prompt: it_6ecb454421. AI help agent and its texts: it_0554371ed7.
- **NG3.** Role starts on new agents.
- **NG4.** Model lists for new agents: they come from Orca.
- **NG5.** Starting experts on Windows (Q1): it_a9994f9cc9. Text "Experts can't start on Windows yet." stays.
- **NG6.** Doorbells for experts.

## Requirements

### Requirement 1: Choose the agent

1. WHEN human or foreman adds or edits an expert, project or global, THEN CLI and web app SHALL offer Claude, Codex, OpenCode, Antigravity.
2. Agent alone, without model and effort, SHALL be a valid choice. Agent's own default then applies.
3. IF expert has no model THEN system SHALL NOT fill in another agent's model (F4).
4. IF Orca lists models for the agent THEN system SHALL check a given model against them, as for Claude. IF it lists none THEN web form SHALL offer no model or effort.
5. IF chosen agent is not installed THEN system SHALL refuse and name agent and reason, as today.
6. CLI SHALL accept `agy` and `antigravity` as same agent and show it one way everywhere.
7. Default agent of a new expert SHALL stay as today.
8. Existing Claude experts SHALL work unchanged.

### Requirement 2: Ask and follow up

1. WHEN an agent asks an expert on a new agent THEN system SHALL start it in an Orca terminal with Pernix's fixed text, expert's instructions, and its model and effort if set.
2. WHEN it answers THEN system SHALL return and record the answer as for Claude, by the same turn rule.
3. WHEN a follow-up comes THEN expert SHALL still follow its instructions and know earlier turns, also when its terminal was closed between.
4. Instructions SHALL reach the agent unchanged, with quotes, `$`, backticks, backslashes, line breaks, up to today's size limit.
5. Expert SHALL use the person's Orca permission choice for its own agent, not Claude's (F3).
6. IF a turn ends without answer text, for example at a failed model call (F10), THEN system SHALL record it as failed and say what the terminal shows (Q3), never record an empty answer.
7. Stop, closed terminal, changed files list, and refusal to ask another expert or change the board SHALL work as for Claude.
8. Chat dialog and `expert log` SHALL show expert's real agent and model (F7).
9. Start SHALL NOT change the person's agent settings, login or repo files. IF an agent needs a file for its instructions THEN file SHALL be outside the repo, readable by this user only, and removed when no longer needed, also after a crash.

### Requirement 3: Can't run

1. IF agent is not installed THEN Settings, `expert list`, `expert show` SHALL say so and name agent.
2. IF agent is known to be signed out THEN same places SHALL say so, and `ask` SHALL refuse with that reason, open no terminal, record nothing.
3. Each agent SHALL be judged by its own sign-in, never Claude's (F6).
4. IF sign-in can't be read THEN system SHALL NOT claim expert can't run, and `ask` SHALL go on. Agent stays offered (Q3).
5. Codex SHALL use the sign-in check of it_0554371ed7. No second one.
6. Design SHALL look for a sign-in check for OpenCode and Antigravity that changes nothing, and name its source. IF none exists THEN R3.4 applies to that agent.

### Requirement 4: Prompts of the agent

1. WHEN agent asks for trust, permission or sign-in THEN terminal SHALL stay open and Pernix SHALL answer nothing itself.
2. WHILE prompt is open, `ask` and `wait` SHALL report `waiting` with reason where Orca gives one.
3. WHEN a person has answered THEN the question SHALL be answered in the same chat, without being sent twice. Where `ask` ended before the question was sent, its `next` command sends it.
4. IF nobody answers THEN system SHALL NOT end the turn by clock.
5. WHILE a sent question waits at a prompt Orca reports, item and Needs you SHALL show it as for Claude.

### Requirement 5: Only agents that work

1. Manual test plan SHALL have one real run per new agent: start, trust prompt if shown, one question that reads a file, one follow-up, stop. Foreman runs it.
2. Runs SHALL happen before merge (Q2).
3. IF an agent fails its run THEN foreman SHALL be told what failed. Leaving an agent out is the human's decision, never the item's own (Q2).
4. CLI, web form and Fill in SHALL offer the same set of agents, and each agent SHALL be removable as one entry (Q2).

### Requirement 6: Fill in

1. Fill in SHALL suggest only agents an expert can run on that are installed on this computer (Q4). This is not the list of agents that run Fill in (it_0554371ed7).
2. IF suggested agent has no listed models THEN Fill in SHALL leave model and effort empty.

### Requirement 7: Exit 52 text

1. Exit 52 line of `experts.md`, source and three copies, SHALL say that `wait` lists your own changes since the question too (F12).

## Constraints

- Leverage Orca (human): no own process handling per agent where Orca does it.
- Files of it_6ecb454421 and it_0554371ed7 stay theirs. R3.5 and R6 build on it_0554371ed7 after its merge (Q4).
- Texts: few, plain words, name the right agent. Reuse Appendix B of the experts design.
- Automated tests use fakes and scratch dirs, never a real agent. No wall-clock tests. No more tests than needed.
- Existing accessibility checks cover changed screens.

## Rulings

Foreman, msg_b469104e3b02.

1. **Q1.** Windows out: own Draft it_a9994f9cc9. Replaces the note in experts design D17 Q7.
2. **Q2.** One real run per agent before merge, by foreman. Failing agent: tell foreman, don't drop it. Human said "We need them", so leaving one out is his decision. Each agent removable as one entry.
3. **Q3.** No sign-in check: state unknown, agent offered. Failed run says what the terminal shows, as for Claude.
4. **Q4.** Fill in may suggest expert agents, installed ones only. Change it after it_0554371ed7 is merged.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: foreman answers folded: Q1 (NG5), Q2 (R5.2-5.4), Q3 (R2.6, R3.4), Q4 (R6.1, Constraints).
