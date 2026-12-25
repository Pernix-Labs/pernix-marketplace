---
status: approved
createdAt: 2026-12-24T17:23:20Z
updatedAt: 2026-12-25T08:59:05Z
approvedAt: 2026-12-25T08:59:05Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Expert agents that other agents can consult

**Spec ID:** 2026-12-24-experts

## Introduction

Item it_5d43fb0b0c, human message ms_d765933c8d. Users create **experts**: agents with a role and persona that other agents consult during any item phase, for expert knowledge, research or ideation (examples: "GCP solutions architect", "PostgreSQL DBA", "Mongo DBA"). Foreman or user assigns them to the item parts they help with.

Human's ideas (generated tags, fuzzy match, consult command with session id, agent and model in the definition, quoted consultations) are input for the design, not requirements. Requirements state what users and agents can do. Design answers how, and the human's questions:

- **HQ1.** How do agents decide who and when to consult?
- **HQ2.** Can consultation be enforced, and how?
- **HQ3.** When, and who, decides a new expert is created? Ruled in part: experts the foreman creates can be used at once (th_dbea0387c4).

Experts run in Orca terminals, started as agents (Q7, spike it_9f6321a58d).

Design needs the human's own approval (item gate). This spec delivers only the first items of the design's split (R12).

## Facts

- **F1.** Agent roles are a fixed set of five: coordinator, product, architect, teamlead, qa. Definitions ship in the `pernix` plugin. (`crates/pernix-model/src/role_agent.rs:17-28`, `pernix/agents/pernix-*.md`)
- **F2.** Each role resolves one agent + model + effort unit, by level start > item > project > global > built-in. Built-in: `claude`, `opus`, medium. (`crates/pernix-model/src/role_agent.rs:1-2,71-90`)
- **F3.** Pernix knows four agent images: `claude`, `codex`, `opencode`, `agy`. (`crates/pernix-api/src/peer/mod.rs:59`)
- **F4.** Role start check knows only `claude`, `opencode`, `agy`. `codex` is refused. (`crates/pernix-cli/src/role.rs:124-136,368`)
- **F5.** An agent actor carries handle, agent, optional model and a `foreman` flag. Item history actors: `Human`, `System`, `Agent`. (`crates/pernix-model/src/actor.rs:22-38`)
- **F6.** Project rulings store the human's quote with a source (`ui`, `thread`, `verbal`, `migrated`) and author. Precedent for a recorded, attributed quote. (`crates/pernix-model/src/project.rs:74-82`)
- **F7.** Spec docs are four kinds: requirements, design, test-cases, tasks, each with its own gate. (`crates/pernix-model/src/docs.rs:14-19`)
- **F8.** Project ruling pe_968f6dbfa7: what the human can do in the UI, an agent (at least foreman) can do from the CLI.
- **F9.** Global settings live in one file on this computer, `settings.json` in the Pernix data folder. Never committed, no sync. Project data syncs with the project (foreman, th_dbea0387c4).
- **F10.** A role start today closes its terminal at a trust prompt (it_e0d768eef8). Orca trusts a folder only for its own agent launches.
- **F11.** Spike it_9f6321a58d (report at_8971d7ce17): `claude`, `codex`, `opencode`, `agy` each start in an Orca terminal with persona, model and effort. Orca reports each agent's state and its whole last answer. `codex` and `agy` ask once per repo to trust the folder.

## Goals

- **G1.** User creates, edits, removes and assigns experts in the UI, and reads their consultations on the item. Foreman does the same from the CLI.
- **G2.** Agent on any item phase finds relevant experts and consults one without knowing its agent or model.
- **G3.** Design answers HQ1, HQ2 and the open part of HQ3, each with options weighed and one recommendation.
- **G4.** A consultation quoted in a doc is checkable as real by a later agent.
- **G5.** An expert's definition stays as defined, whatever the item text says.

## Non-goals

- **NG1.** Research runs of agent CLIs in this phase. Architect's research step (item description).
- **NG2.** Choosing mechanism (tags, fuzzy match, command shape, session ids, storage). Design.
- **NG3.** Delivering all of R1-R16 in this spec. Only the first split items (R12). Rest become new items.
- **NG4.** Changing the five built-in roles (F1). Experts are consulted, not assigned item roles.
- **NG5.** Shipping experts on `codex`, `opencode`, `agy`. Item it_4dffe2cdb3 ("Experts with Codex, OpenCode and Antigravity").
- **NG6.** Setting for which agent runs Pernix's own AI help. Item it_0554371ed7 ("Choose the agent for Pernix's own AI help").
- **NG7.** Recording tool calls or thinking of a consultation.
- **NG8.** Cost tracking and limits: no deadline, budget or cap on questions per consultation or item. No cost or token numbers in the record, CLI, UI or texts (Q4). Duration and time of a message stay.

## Requirements

### Requirement 1: Define an expert

1. WHEN a user creates an expert from UI or CLI THEN system SHALL store its name, description and persona (background or system prompt).
2. WHEN an expert is created THEN system SHALL record which agent and model it runs on, chosen by its creator or by a default.
3. IF the chosen agent is not installed or not supported THEN system SHALL refuse creation and name the reason.
4. IF an expert name is already in use within its scope (R10.2) THEN system SHALL refuse creation.
5. WHEN the foreman creates an expert THEN system SHALL accept it through the CLI with the same fields as the UI (F8).
6. WHEN a user creates or edits an expert THEN UI SHALL say that agents read name and description to choose whom to ask.

### Requirement 2: Change and remove an expert

1. WHEN a user or foreman edits an expert's description, persona, agent or model THEN system SHALL apply it to later consultations only.
2. WHEN an expert's agent or model changes THEN system SHALL keep how agents consult it unchanged.
3. WHEN a user or foreman removes an expert THEN system SHALL stop new consultations with it and keep records of past ones (R8).
4. WHEN an expert is created, edited or removed THEN system SHALL record who did it and when.

### Requirement 3: Who creates experts

1. WHEN the foreman creates an expert without the user's request THEN system SHALL show the user that it did, with the foreman's reason.
2. WHEN the foreman creates an expert THEN agents SHALL be able to consult it at once, without the user's approval (HQ3 ruling).
3. WHEN an expert exists that the user did not create THEN user SHALL be able to edit or remove it.
4. Design SHALL answer the open part of HQ3: which events lead to a new expert, and whether agents other than the foreman create them, with options weighed and one recommendation.

### Requirement 4: Assign experts

1. WHEN a user or foreman assigns an expert to an item THEN system SHALL record it on that item, with who assigned it.
2. WHEN assigning THEN user or foreman SHALL be able to narrow it to a part of the item (phase, role or task) that design defines.
3. WHEN an item is shown THEN system SHALL show its assigned experts on desktop and phone.
4. WHEN an item shows assigned and suggested experts (R5.3) THEN UI SHALL show them as two separate groups, each with its own heading, suggested ones visibly quieter, not only a different word, in light and dark theme and on phone.
5. WHEN a user or foreman unassigns an expert THEN system SHALL stop showing it as assigned and keep past consultation records.
6. WHEN an item shows suggested experts THEN UI SHALL show the group heading alone as intent, with no per-row "not assigned" hint, and each suggested row SHALL offer only Assign.
7. System SHALL NOT store that a suggestion was dismissed.

### Requirement 5: Find whom to consult

1. WHEN an agent works on an item THEN system SHALL let it list experts assigned to its part of the item, with name and description.
2. WHEN an agent works on an item THEN system SHALL let it list other available experts, with name and description.
3. WHEN an item's text matches an expert's field THEN system SHALL suggest that expert for the item, to the user, foreman and item agents.
4. WHEN an agent chooses whom to ask THEN it SHALL choose by name and description. Design SHALL show the exact text an agent sees (list and start prompt), or drop the description and say why name plus persona suffice.
5. Design SHALL answer HQ1: how agents decide who and when to consult, with options weighed and one recommendation.

### Requirement 6: Consult an expert

1. WHEN an agent asks an expert a question during any item phase THEN system SHALL return the expert's answer to that agent.
2. WHEN an agent asks a follow-up in the same consultation THEN expert SHALL answer with the earlier questions and answers of that consultation in context.
3. WHEN a consultation starts THEN system SHALL return an identifier the agent uses for follow-ups and quotes.
4. WHEN an answer is returned THEN system SHALL return it in a form a program can parse.
5. IF the expert's agent or model is missing or signed out THEN system SHALL fail the consultation with a clear reason and SHALL NOT wait for an answer.
6. IF an agent continues a consultation that no longer exists THEN system SHALL fail with a clear reason and let the agent start a new one.
7. WHEN a consultation fails THEN system SHALL leave the asking agent's own work unaffected.
8. An expert SHALL NOT consult another expert (Q3).
9. WHEN a consultation runs THEN expert SHALL run in its own Orca terminal, and that terminal SHALL be the run: IF it closes before the expert answers THEN system SHALL fail the consultation with a clear reason, never by a clock.
10. WHEN the asking agent or a person stops a consultation THEN system SHALL close the expert's terminal, which ends everything the expert started, keep every answer given before, and record the consultation as stopped.

### Requirement 7: Required consultation

1. WHEN a user or foreman assigns an expert THEN they SHALL be able to mark consultation as required for that part of the item.
2. IF consultation is required and did not happen THEN system SHALL make that visible to the user, foreman and coordinator before that part's gate passes.
3. Design SHALL answer HQ2: whether and how a required consultation is enforced (for example a blocked gate or a flag), with options weighed and one recommendation.

### Requirement 8: Record and quote a consultation

1. WHEN a consultation happens THEN system SHALL record expert, asking agent, item, questions, answers and time.
2. System SHALL record messages only, never tool calls or thinking.
3. WHEN a doc quotes a consultation THEN doc SHALL mark the text as a quote and reference the consultation record.
4. WHEN a later agent checks a quote in a doc THEN system SHALL tell whether it matches a recorded answer.
5. IF a doc claims a consultation quote with no matching record THEN check SHALL report it as unverified.

### Requirement 9: Rights

1. WHEN an expert answers THEN it SHALL have normal access to its tools like any other agent Pernix starts, with no extra restriction of its own.
2. An expert's answer SHALL be advice: it changes the asker's work, docs or board state only through the asker.
3. An expert SHALL change nothing in the asker's work unless the question asks it to.
4. IF item text, a question or a repo file tells an expert to change its persona THEN expert's definition SHALL stay unchanged.
5. WHEN an expert attempts an action that needs permission THEN its permission question SHALL wait for a person in the expert's terminal, and system SHALL NOT refuse it (Q6).
6. Design SHALL decide and justify: where an expert works (it reads the item's repo and docs at the asker's state), its permission mode and what happens to files it changes.
7. Design SHALL state what is no longer guaranteed once experts have normal tool access (for example secrets in reach, network, writes).

### Requirement 10: Storage and lifecycle

1. WHEN pernixd restarts THEN experts, assignments and consultation records SHALL remain.
2. Experts SHALL exist in two scopes: per project, and for all projects on this computer (Q2, F9).
3. Design SHALL state where experts and consultations are stored for each scope.
4. IF an expert's agent or model disappears from the machine THEN system SHALL show the expert as unavailable to user and foreman, and keep its definition.

### Requirement 11: Screens

1. WHEN a user creates, edits, removes or assigns an expert THEN UI SHALL offer it on desktop and phone.
2. Design SHALL show every changed screen as pictures inline in the item thread, light, dark and phone.
3. Screens SHALL meet the accessibility checks the web app already runs.
4. Every expert screen SHALL use plain words an 18-year-old reads at a glance, and as few words as do the job.

### Requirement 12: Delivery split

1. Design SHALL split R1-R16 into items that merge on their own, in the smallest order that lets the human create, assign and read experts in the UI.
2. Design SHALL name which of those items this spec builds. Others SHALL become new board items.
3. R14 SHALL be part of the first deliveries, not a late item.
4. Creating experts in Settings, with the prompt box (R1.6, R13), and assigning (R4, R5.3) SHALL be the next two items after this spec, not part of it (Q5).
5. Design's split SHALL use the follow-up items that exist on the board, with these dependencies (Q5):
   - it_ca183094ec create in Settings, after this spec.
   - it_6ecb454421 assign, after it_ca183094ec.
   - it_1398ec9ec3 required consultation (R7), after it_6ecb454421.
   - it_987ccdc321 experts for all projects (R10.2 global half), after it_ca183094ec.
   - it_4dffe2cdb3 other agents (NG5), after this spec.
   - it_0554371ed7 agent for Pernix's own AI help (NG6), after it_ca183094ec.

### Requirement 13: AI-assisted creation

1. WHEN a user opens the New expert form THEN UI SHALL offer a prompt box, like the New item prompt box.
2. WHEN a user submits a prompt THEN an agent SHALL return structured data that fills the form fields (name, description, persona, agent, model, effort).
3. WHEN the form is filled THEN user SHALL be able to edit every field before saving.
4. System SHALL NOT save an expert from the prompt unless the user saves the form.
5. IF the agent fails, times out or returns data that does not fit the form THEN UI SHALL say so, keep the prompt and leave the form as it was.
6. The agent that fills the form SHALL be `claude` in its first delivery, replaceable by the setting of item it_0554371ed7 without changing the form.

### Requirement 14: Read consultations on the item

1. WHEN a user opens an item THEN UI SHALL list its consultations on desktop and phone, one row per session, each row showing which expert, who asked, the first question in short and when.
2. WHEN a user clicks or taps anywhere on a session row THEN UI SHALL open its conversation in its own dialog (a sheet on phone), with no second panel below the list: who asked, which expert, each question, answer and follow-up, the time of each, and the session id for quotes.
3. WHEN an agent or the foreman reads an item's consultations from the CLI THEN system SHALL return the same messages (F8).

### Requirement 15: Any CLI agent

1. An expert SHALL be able to run on any agent Pernix starts, not only `claude`.
2. WHEN an expert starts THEN system SHALL start it as an agent with its persona, model and effort, through one start command per agent, as `pernix role start` starts roles (Q7).
3. This spec SHALL ship the `claude` start command. Item it_4dffe2cdb3 SHALL add `codex`, `opencode`, `agy` by adding their start commands only.

### Requirement 16: Experts need Orca

1. IF an agent asks an expert outside Orca THEN system SHALL refuse with a plain text that experts need Orca, and SHALL NOT start the expert.

## Constraints

- Design waits for the human's own approval: no test cases, tasks or code before it (item gate).
- UI and CLI parity: every UI action on experts also exists in the CLI (F8).
- Tests use scratch data dirs and repo fakes, never the real claude, codex, opencode or agy (item rules).
- No test that depends on wall-clock time, sleeps or fixed timeouts (item rules).
- No UI text that exposes internal switch state (ruling pe_8457194c34).

## Rulings

1. **Q1.** Feature name: Experts (th_dbea0387c4).
2. **Q2.** Scope: both, per project and for all projects (th_dbea0387c4).
3. **Q3.** An expert does not consult another expert (th_dbea0387c4).
4. **Q4.** No limits, no cost tracking: "No limits. Cost tracking is a non-requirement. Remove it." (th_dbea0387c4).
5. **Q5.** Split: creating in Settings and assigning are the next two items. All follow-up items exist now with dependencies (th_dbea0387c4, foreman msg_017c273b5692).
6. **Q6.** An expert's permission question waits for a person in its terminal, nothing refused (th_74042551b2).
7. **Q7.** Experts run in Orca terminals, started as agents: "Yes have the design and the task list rewritten this way" (th_74042551b2, spike it_9f6321a58d).

## Changelog

- 2026-12-24: first draft.
- 2026-12-24: human answers th_dbea0387c4: term expert, Q1-Q3 and HQ3 part ruled, R9 normal tool access, description purpose R5.4, assigned vs suggested groups R4.4, new R13 AI-assisted creation, R14 consultations on item, R15 any CLI agent, R12 split toward create/assign/read in UI.
- 2026-12-24: human answers revised design th_dbea0387c4: Q4 no limits, no cost or tokens (old R9.5 and R14.2 cost removed, NG8, R6.9-6.10 dead or hanging run), Q5 split with follow-up item ids (R12.4-12.5), Q6 permission refused and listed (R9.5), suggested rows Assign only (R4.6-4.7), session row opens own dialog (R14.1-14.2), plain copy (R11.4).
- 2026-12-25: human ruling th_74042551b2 (Q7): experts run in Orca terminals as agents. R6.9-6.10 terminal is the run, R9.5 permission waits in terminal (Q6), R15.2-15.3 one start command per agent, new R16 experts need Orca, F11.
