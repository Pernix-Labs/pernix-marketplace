---
status: approved
createdAt: 2026-12-26T09:08:45Z
updatedAt: 2026-12-26T09:44:08Z
approvedAt: 2026-12-26T09:44:08Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Choose the agent for Pernix's own AI help

**Spec ID:** 2026-12-26-assist-agent

## Introduction

Item it_0554371ed7. Pernix runs an AI agent itself for small help the foreman doesn't drive. Today one feature: "Fill in" of New expert, fixed to `claude`. This spec adds one global setting for agent, model and effort of that help, called **AI help setting** below. Base: [expert-settings](../2026-12-26-expert-settings/design.md) and [global-experts](../2026-12-26-global-experts/design.md). Not designed again.

## Facts

- **F1.** Fill in always runs `claude`, model `haiku`, effort `low`: fixed in code. (`crates/pernix-store/src/assist.rs:179`)
- **F2.** Run has no tools, cleared env, empty temp folder, prompt on stdin. Reply is checked before form gets it. (`crates/pernix-store/src/assist.rs:167-189`, `crates/pernix-api/src/assist.rs`, `check`)
- **F3.** Fill in and `pernix expert draft` use same route, `POST /api/experts/draft`. (`web/src/system/ExpertForm.tsx:165`, `crates/pernix-cli/src/expert.rs:642`)
- **F4.** Their texts name Claude: prompt help, missing, signed out, bad reply. (`web/src/system/ExpertForm.tsx:34-55`, `crates/pernix-cli/src/expert.rs:617-620`)
- **F5.** Agent that ends with an error while not signed out gives bad-reply text, "Claude's reply didn't fit the form". (`crates/pernix-api/src/assist.rs`, `reply_line`)
- **F6.** `GET /api/experts/availability` gives `ok`, `not-installed`, `signed-out` or `unknown` per expert agent. (`crates/pernix-api/src/assist.rs`, `states`)
- **F7.** Global role agent: human sets it, foreman needs human's quote, others refused. Every change keeps who, when, quote in this computer's `settings.json`. (`crates/pernix-engine/src/core.rs:3018-3056`)
- **F8.** Settings changes a global role agent through Agent, Model, Effort pickers, with "Use default". (`web/src/assign/RoleRows.tsx:44-130`)
- **F9.** CLI: `pernix settings role-agents` reads, `pernix settings role-agent <role> --agent --model --effort --unset --quote` writes.
- **F10.** Agents an expert may run on are a separate list, `EXPERT_AGENTS`. (`crates/pernix-model/src/expert.rs:8`)

## Goals

- **G1.** One global setting decides agent, model and effort of Pernix's own AI help, in Settings and CLI.
- **G2.** Fill in and `pernix expert draft` use it. Without a choice, they run as today.
- **G3.** If chosen agent can't run, person reads why, and form works by hand.

## Non-goals

- **NG1.** Setting per project, item or feature. One feature uses it today.
- **NG2.** New AI help features.
- **NG3.** Agents that experts or roles run on. Other expert agents: it_4dffe2cdb3.
- **NG4.** Item page, assignment, start prompt (it_6ecb454421). `expert_ask.rs` and ended path of engine `consult.rs` (it_b2982a8122).
- **NG5.** Installing an agent or signing in from Pernix.

## Requirements

### Requirement 1: The setting

1. System SHALL hold one AI help setting per computer: agent, model, effort, kept as one unit. It SHALL NOT sync or be written into a repo.
2. WHILE nothing is chosen system SHALL use today's default: `claude`, `haiku`, `low` (F1).
3. WHEN human sets or clears it THEN system SHALL save it. WHEN foreman does THEN system SHALL need human's quote. IF anyone else tries THEN system SHALL refuse (F7).
4. WHEN it changes THEN system SHALL keep who, when and quote if given.
5. WHEN it is cleared THEN default SHALL apply again.
6. WHEN pernixd restarts THEN setting SHALL remain.
7. IF stored value can't be read THEN system SHALL keep serving all other settings, and use what R1.2 says.

### Requirement 2: Which agents can be chosen

1. System SHALL offer and accept only `claude` and `codex`, each proven to give a checked draft within the limits of R5.3. Design names the proof for each agent.
2. IF another agent is sent THEN system SHALL refuse, name the agents that can be chosen, and change nothing.
3. IF agent's known model list lacks the model, or the model lacks the effort, THEN system SHALL refuse, name the reason, and change nothing.
4. Default (R1.2) SHALL always be allowed, also when the known model list lacks it.
5. IF chosen agent is signed out THEN system SHALL still save the choice.
6. This list SHALL stay separate from agents an expert may run on (F10): a draft still proposes only expert agents.

### Requirement 3: Settings

1. Settings SHALL show agent, model and effort that AI help uses now, and whether that is the default, on desktop and phone.
2. WHEN person changes it THEN UI SHALL offer same Agent, Model and Effort fields as for global role agents, with agents of R2.1 only, and a way back to the default.
3. One short line SHALL say what the setting is for.
4. IF chosen agent is not installed or signed out THEN UI SHALL say so there. IF state can't be read THEN UI SHALL NOT claim it (F6).
5. WHEN setting changes elsewhere THEN open Settings SHALL update without reload.
6. IF setting can't load THEN UI SHALL say so and offer Retry.
7. IF person can't write (read-only or offline) THEN change SHALL be disabled with reason.
8. IF save is refused or fails THEN UI SHALL show reason and keep the choice in the fields.

### Requirement 4: CLI

1. `pernix settings` SHALL read the setting as text and `--json`: agent, model, effort, and whether it is the default.
2. `pernix settings` SHALL set and clear it, with same flags as the global role agent: `--agent`, `--model`, `--effort`, `--unset`, `--quote` (F9).
3. Reading SHALL also tell when chosen agent is not installed or signed out, as R3.4.
4. Pernix skill SHALL name the command, so foreman finds it.

### Requirement 5: Runs use it

1. WHEN Fill in or `pernix expert draft` starts THEN system SHALL run agent, model and effort set at that moment.
2. WHEN setting changes while a run is open THEN that run SHALL go on unchanged.
3. For every agent that can be chosen (`claude`, `codex`), run SHALL answer by JSON schema. `claude` SHALL have no tools. `codex` SHALL have no tool that reads or writes files or runs commands; as second line of defense it SHALL run in a read-only sandbox with no web search. For both, run SHALL keep today's other limits: only typed prompt and Pernix's fixed instructions, empty folder deleted after, checked reply, one run at a time, stop ends everything it started, nothing saved.
4. System SHALL NOT switch to another agent, model or effort by itself.

### Requirement 6: Agent can't run

1. IF chosen agent is missing THEN Fill in and `pernix expert draft` SHALL say so, name it, and say what to do.
2. IF it is signed out THEN they SHALL say so, name it, and say to sign in.
3. IF it ends with an error while not signed out, for example because it doesn't accept the model, THEN they SHALL say the agent couldn't do it, not that its reply didn't fit (F5).
4. IF its reply doesn't fit THEN text SHALL name the agent that ran.
5. After each of these form SHALL keep prompt and fields, allow retry, and work in full by hand.
6. Prompt box help SHALL name the agent that will run, not always Claude (F4).
7. WHEN agent is back THEN next Fill in SHALL work without a pernixd restart. Exception: agent installed in a folder pernixd doesn't know needs `pernix daemon install`, and missing text SHALL say so.

## Constraints

- Few, plain texts for an 18-year-old. Keep today's texts where they still fit, with agent's name in place of "Claude".
- Reuse agent, model, effort fields, availability check, and way of setting global role agents. No second version of any.
- Changed screens: new pictures with design submit (desktop light, dark, phone).
- Existing accessibility checks cover changed screens.
- Tests use fakes and scratch dirs, never a real agent. No wall-clock tests. No more tests than needed.
- Never trade function for size.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: R5.3 limits per agent (`claude`: no tools; `codex`: cannot write, no web search), both answer by JSON schema. R2.1 names both agents, within these limits. Human ruling on th_3e5bb6cc89.
- 2026-12-26: R5.3 `codex`: no tool that reads or writes files or runs commands; read-only sandbox and no web search as second line. Foreman decision msg_22887112668b after spike it_3f408dfc20.
