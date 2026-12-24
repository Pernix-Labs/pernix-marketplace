---
status: approved
createdAt: 2026-12-24T17:23:20Z
updatedAt: 2026-12-24T17:24:55Z
approvedAt: 2026-12-24T17:24:55Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Expert agents that other agents can consult

**Spec ID:** 2026-12-24-experts

## Introduction

Item it_5d43fb0b0c, human message ms_d765933c8d. Users create agents with a role and persona that other agents consult during any item phase, for expert knowledge, research or ideation (examples: "GCP solutions architect", "PostgreSQL DBA", "Mongo DBA"). Foreman or user assigns them to the item parts they help with.

Working term in this doc: **advisor**. Final name (Consultants, Experts or other) is open (Q1). Human's ideas (generated tags, fuzzy match, consult command with session id, harness and model in the definition, quoted consultations) are input for the design, not requirements. Requirements state what users and agents can do. Design answers how, and the three questions of the human:

- **HQ1.** How do agents decide who and when to consult?
- **HQ2.** Can consultation be enforced, and how?
- **HQ3.** When, and who, decides a new advisor is created?

Design needs the human's own approval (item gate). This spec delivers only the first item of the design's split (R12).

## Facts

- **F1.** Agent roles are a fixed set of five: coordinator, product, architect, teamlead, qa. Definitions ship in the `pernix` plugin. (`crates/pernix-model/src/role_agent.rs:17-28`, `pernix/agents/pernix-*.md`)
- **F2.** Each role resolves one agent + model + effort unit, by level start > item > project > global > built-in. Built-in: `claude`, `opus`, medium. (`crates/pernix-model/src/role_agent.rs:1-2,71-90`)
- **F3.** Pernix knows four agent images: `claude`, `codex`, `opencode`, `agy`. (`crates/pernix-api/src/peer/mod.rs:59`)
- **F4.** Role start check knows only `claude`, `opencode`, `agy`. `codex` is refused. (`crates/pernix-cli/src/role.rs:124-136,368`)
- **F5.** An agent actor carries handle, agent, optional model and a `foreman` flag. Item history actors: `Human`, `System`, `Agent`. (`crates/pernix-model/src/actor.rs:22-38`)
- **F6.** Project rulings store the human's quote with a source (`ui`, `thread`, `verbal`, `migrated`) and author. Precedent for a recorded, attributed quote. (`crates/pernix-model/src/project.rs:74-82`)
- **F7.** Spec docs are four kinds: requirements, design, test-cases, tasks, each with its own gate. (`crates/pernix-model/src/docs.rs:14-19`)
- **F8.** Project ruling pe_968f6dbfa7: what the human can do in the UI, an agent (at least foreman) can do from the CLI.

## Goals

- **G1.** User creates, edits and removes advisors from UI and CLI. Foreman does the same from CLI.
- **G2.** Agent on any item phase finds relevant advisors and consults one without knowing its harness or model.
- **G3.** Design answers HQ1-HQ3, each with options weighed and one recommendation.
- **G4.** A consultation quoted in a doc is checkable as real by a later agent.
- **G5.** Advisor cannot exceed its granted rights, cost or time, whatever the item text says.

## Non-goals

- **NG1.** Research runs of agent CLIs in this phase. Architect's research step (item description).
- **NG2.** Choosing mechanism (tags, fuzzy match, command shape, session ids, storage). Design.
- **NG3.** Delivering all of R1-R11 in this spec. Only the first split item (R12). Rest become new items.
- **NG4.** Changing the five built-in roles (F1). Advisors are consulted, not assigned item roles.

## Requirements

### Requirement 1: Define an advisor

1. WHEN a user creates an advisor from UI or CLI THEN system SHALL store its name, description and persona (background or system prompt).
2. WHEN a user creates an advisor THEN system SHALL offer a suggested name fitting the description, which the user can accept or change.
3. WHEN an advisor is created THEN system SHALL record which agent harness and model it runs on, chosen by its creator or by a default.
4. IF the chosen harness is not installed or not supported THEN system SHALL refuse creation and name the reason.
5. IF an advisor name is already in use within its scope (Q2) THEN system SHALL refuse creation.
6. WHEN the foreman creates an advisor THEN system SHALL accept it through the CLI with the same fields as the UI (F8).

### Requirement 2: Change and remove an advisor

1. WHEN a user or foreman edits an advisor's description, persona, harness or model THEN system SHALL apply it to later consultations only.
2. WHEN an advisor's harness or model changes THEN system SHALL keep how agents consult it unchanged.
3. WHEN a user or foreman removes an advisor THEN system SHALL stop new consultations with it and keep records of past ones (R8).
4. WHEN an advisor is created, edited or removed THEN system SHALL record who did it and when.

### Requirement 3: Who creates advisors

1. WHEN the foreman creates an advisor without the user's request THEN system SHALL show the user that it did, with the foreman's reason.
2. WHEN an advisor exists that the user did not create THEN user SHALL be able to edit or remove it.
3. Design SHALL answer HQ3: which events lead to a new advisor, and who decides (user, foreman, other agents), with options weighed and one recommendation.

### Requirement 4: Assign advisors

1. WHEN a user or foreman assigns an advisor to an item THEN system SHALL record it on that item, with who assigned it.
2. WHEN assigning THEN user or foreman SHALL be able to narrow it to a part of the item (phase, role or task) that design defines.
3. WHEN an item is shown THEN system SHALL show its assigned advisors on desktop and phone.
4. WHEN a user or foreman unassigns an advisor THEN system SHALL stop showing it as assigned and keep past consultation records.

### Requirement 5: Find whom to consult

1. WHEN an agent works on an item THEN system SHALL let it list advisors assigned to its part of the item, with name and description.
2. WHEN an agent works on an item THEN system SHALL let it list other available advisors.
3. WHEN an item's text matches an advisor's field THEN system SHALL suggest that advisor for the item, to the user, foreman and item agents.
4. Design SHALL answer HQ1: how agents decide who and when to consult, with options weighed and one recommendation.

### Requirement 6: Consult an advisor

1. WHEN an agent asks an advisor a question during any item phase THEN system SHALL return the advisor's answer to that agent.
2. WHEN an agent asks a follow-up in the same consultation THEN advisor SHALL answer with the earlier questions and answers of that consultation in context.
3. WHEN a consultation starts THEN system SHALL return an identifier the agent uses for follow-ups and quotes.
4. WHEN an answer is returned THEN system SHALL return it in a form a program can parse.
5. IF the advisor's harness or model is missing, signed out or asks for a sign-in or permission THEN system SHALL fail the consultation with a clear reason and SHALL NOT wait for an answer.
6. IF an agent continues a consultation that no longer exists THEN system SHALL fail with a clear reason and let the agent start a new one.
7. WHEN a consultation fails THEN system SHALL leave the asking agent's own work unaffected.

### Requirement 7: Required consultation

1. WHEN a user or foreman assigns an advisor THEN they SHALL be able to mark consultation as required for that part of the item.
2. IF consultation is required and did not happen THEN system SHALL make that visible to the user, foreman and coordinator before that part's gate passes.
3. Design SHALL answer HQ2: whether and how a required consultation is enforced (for example a blocked gate or a flag), with options weighed and one recommendation.

### Requirement 8: Record and quote a consultation

1. WHEN a consultation happens THEN system SHALL record advisor, asking agent, item, questions, answers and time.
2. WHEN a user or agent opens an item THEN system SHALL let them read its consultations.
3. WHEN a doc quotes a consultation THEN doc SHALL mark the text as a quote and reference the consultation record.
4. WHEN a later agent checks a quote in a doc THEN system SHALL tell whether it matches a recorded answer.
5. IF a doc claims a consultation quote with no matching record THEN check SHALL report it as unverified.

### Requirement 9: Rights and limits

1. WHEN an advisor answers THEN it SHALL have only the rights design grants advisors (repo access, tools, network).
2. Advisor SHALL NOT receive secrets unless design defines a grant the user gives explicitly.
3. WHEN a consultation exceeds its cost or time limit THEN system SHALL stop it and report the limit to the asking agent.
4. IF item text, a question or a repo file tells an advisor to change its persona, rights or limits THEN advisor's definition, rights and limits SHALL stay unchanged.
5. Advisor SHALL NOT change board state (items, docs, gates, threads) by consulting.

### Requirement 10: Storage and lifecycle

1. WHEN pernixd restarts THEN advisors, assignments and consultation records SHALL remain.
2. Design SHALL state where advisors and consultations are stored, and their scope (Q2).
3. IF an advisor's harness or model disappears from the machine THEN system SHALL show the advisor as unavailable to user and foreman, and keep its definition.

### Requirement 11: Screens

1. WHEN a user creates, edits, removes or assigns an advisor THEN UI SHALL offer it on desktop and phone.
2. Design SHALL show these screens as pictures inline in the item thread.
3. Screens SHALL meet the accessibility checks the web app already runs.

### Requirement 12: Delivery split

1. Design SHALL split R1-R11 into items that merge on their own, smallest useful one first.
2. This spec SHALL deliver only the first item. Others SHALL become new board items.

## Constraints

- Design waits for the human's own approval: no test cases, tasks or code before it (item gate).
- UI and CLI parity: every UI action on advisors also exists in the CLI (F8).
- Harness list for advisors follows what Pernix starts today (F3, F4); adding `codex` is a design call.
- Tests use scratch data dirs and repo fakes, never the real claude, codex, opencode or agy (item rules).
- No test that depends on wall-clock time, sleeps or fixed timeouts (item rules).
- No UI text that exposes internal switch state (ruling pe_8457194c34).

## Open questions

1. **Q1.** Feature name. O1: Consultants. O2: Experts. O3: other. Human picks with the design.
2. **Q2.** Advisor scope. O1: global, all projects. O2: per project. O3: both, project overrides global.
3. **Q3.** Can an advisor consult another advisor? O1: no. O2: yes, within the asking consultation's limits.

## Changelog

- 2026-12-24: first draft.
