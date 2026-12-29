---
status: approved
createdAt: 2026-12-29T09:47:13Z
updatedAt: 2026-12-29T09:48:29Z
approvedAt: 2026-12-29T10:05:00Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Experts in Settings, where an expert applies and AI at work

**Spec ID:** 2026-12-29-expert-form

## Introduction

Item it_56b7d99f8d, human message ms_103c6d73ba. Settings > Experts hides where an expert applies behind a select outside the form, and "Fill in" shows nothing of the AI's work. This spec re-thinks list, form and fill-in. Human approves pictures and motion demos before any implementation (R9).

Words: **place** = where an expert applies: one project, or all projects on this computer. **Fill-in** = one run of "Fill in".

## Facts

- **F1.** Select "Applies to" stands outside the form, filters the list and sets where New expert saves. (`web/src/system/Experts.tsx:188,370`)
- **F2.** Form shows place as summary line "For <project>." only, not changeable. (`web/src/system/Experts.tsx:347`, `web/src/system/ExpertForm.tsx:245`)
- **F3.** Copy goes from all projects to one project only, in own window (UI) and `pernix expert copy` (CLI). (`web/src/system/Experts.tsx:303`, `crates/pernix-cli/src/cli.rs:476`)
- **F4.** `pernix expert list` reads one project, one item or `--global`. No read of all places. (`crates/pernix-cli/src/cli.rs:498`)
- **F5.** Project experts sync to person's other computers. Experts for all projects live in this computer's settings, never sync. (global-experts F1, NG1)
- **F6.** Assignment holds expert's id. Id belongs to its place. Expert removed from its place: item row says "Removed from the project" or "Removed from this computer". (`crates/pernix-model/src/expert_assign.rs:154`, `web/src/item/Experts.tsx`, `STATE`)
- **F7.** Chat records keep expert's name and agent, stay after removal. (global-experts F2, `web/src/system/Experts.tsx:321`)
- **F8.** Lookup by name: project's expert wins over one for all projects. (global-experts R3.1)
- **F9.** Fill-in writes all fields at once, skips fields person typed in. Shows "Filling in…" and Stop. No undo. (`web/src/system/ExpertForm.tsx:216,285`, `web/src/system/expertFields.ts:62`)
- **F10.** Pernix's `claude` run uses `--output-format json`: one object at the end. `codex` run uses `--json`: draft is text of last completed `agent_message`. Neither gives partial fields to Pernix today. (`crates/pernix-store/src/assist.rs:207,223,270,330`)
- **F11.** Reply is checked as a whole before form gets it. (`crates/pernix-api/src/assist.rs:640`)
- **F12.** Streaming, read 2026-12-29, no real run made: Claude Code documents `--output-format stream-json --verbose --include-partial-messages` ([headless docs](https://code.claude.com/docs/en/headless.md)). No source found says a `--json-schema` reply arrives in parts there. Codex documents item events with `--json` ([non-interactive docs](https://developers.openai.com/codex/noninteractive.md)). No source found shows parts of an `agent_message`. So per-field arrival is unproven for both.
- **F13.** Notice "Orca did not list models for every agent" depends on whole agent list, not on chosen agent. (`web/src/assign/matrix.ts:40`, `web/src/assign/Pickers.tsx:115`)
- **F14.** Error line "Can't load the experts." has no heading. Empty texts are separate literals in Settings and item page. (`web/src/system/Experts.tsx:290,310`, `web/src/item/Experts.tsx:29,260`)

## Goals

- **G1.** Person sees every expert and its place without choosing a project.
- **G2.** Place is a field of the form. What it shows is what gets saved.
- **G3.** Fill-in shows that AI works, on which fields, when done, what it wrote. Person can stop, undo, change all.
- **G4.** Form is calm: notices only when they matter for chosen agent.
- **G5.** Same information in light, dark, desktop, phone, by keyboard, by screen reader, with reduced motion.
- **G6.** `pernix expert` does what web app does.

## Non-goals

- **NG1.** Syncing experts for all projects between computers, or keeping copy and original in step.
- **NG2.** Restricting expert's tools, or making its answers more than advice.
- **NG3.** New AI help agents, other limits of a run, a second prompt per fill-in.
- **NG4.** Fill-in in Edit expert (expert-settings ruling Q2).
- **NG5.** AI choosing the place. Person does.
- **NG6.** Changing agent notices on other screens that share the Agent, Model, Effort fields.
- **NG7.** Experts that exist only on another computer in the Settings list.

## Requirements

### Requirement 1: See every expert

1. WHEN person opens Settings > Experts THEN UI SHALL show every expert of every project on the board and every expert for all projects on this computer, without a choice first.
2. Each expert SHALL show its place in words, plus what rows show today: name, agent logo with model only (K26), "Ask it about" line, "Added by", reason, "Can't run".
3. IF two experts in different places share a name THEN UI SHALL show both, told apart by place.
4. WHERE UI offers to narrow the list, it SHALL start showing all, say that it is narrowed, and never decide by itself where an open form saves.
5. WHEN experts of any place change elsewhere THEN open list SHALL update without reload.
6. IF experts of one place can't load THEN UI SHALL show the others, name the place that failed and offer Retry. It SHALL NOT call that place empty.
7. IF there is no expert anywhere THEN UI SHALL show the empty text and New expert.
8. IF there is no project THEN experts for all projects SHALL still work in full.
9. WHEN person removes an expert THEN question SHALL name expert and place.
10. IF person can't write THEN actions SHALL be disabled with reason, as today.

### Requirement 2: Choose the place in the form

1. New expert form SHALL have a place field beside the other fields, offering every project and "All projects on this computer".
2. Field SHALL always hold a visible first value: project the list is narrowed to, else the only project if there is exactly one, else "All projects on this computer".
3. WHEN person saves THEN system SHALL save expert in the place the field shows, nowhere else.
4. Form SHALL say in one short line what the chosen place means: project = also on your other computers, all projects = this computer only (F5).
5. WHEN person changes place THEN every other field and the prompt SHALL stay as they are.
6. IF name is taken in chosen place THEN system SHALL refuse, show reason at the name field and keep all input. Same name in another place SHALL NOT block.
7. IF chosen project disappears while form is open THEN UI SHALL say so and ask for another place. It SHALL NOT pick one silently.
8. Fill-in SHALL NOT change the place (NG5).

### Requirement 3: Edit an existing expert

1. Edit form SHALL show the expert's place in the same spot as New expert.
2. WHEN person edits name, "Ask it about", instructions, agent, model or effort THEN expert's id, assignments and chats SHALL stay. Change applies to later chats only.
3. An existing expert SHALL keep its place. Edit SHALL show the place as read-only text with a "Copy to" action next to it (D1).
4. WHEN an edit of a project expert is saved THEN it SHALL reach person's other computers with the project. An edit of an expert for all projects SHALL stay on this computer.

### Requirement 4: Copy to another place

1. Person or foreman SHALL be able to copy an expert from all projects to a project, and from a project to all projects on this computer.
2. Person or foreman SHALL be able to copy a project expert to another project. Copy form SHALL offer the same places as New expert, except the place the expert already has (D2).
3. Before copying, UI SHALL say where the copy will apply, whether it reaches other computers, and that the original stays.
4. WHEN copied THEN copy SHALL hold same name, "Ask it about", instructions, agent, model, effort, and be independent of the original.
5. WHEN copied THEN original SHALL keep its place, assignments and chats. Copy SHALL start with none.
6. IF target place has that name THEN system SHALL refuse, name the reason, change nothing.
7. WHEN a project expert is copied to all projects THEN that project SHALL still use its own one (F8). UI and CLI SHALL say so after the copy.
8. WHEN person removes the original afterwards THEN today's rules SHALL hold: past chats stay, assigned rows stay marked as removed (F6, F7). System SHALL NOT move assignments by itself.
9. IF caller may not read the instructions THEN copy SHALL be refused with today's text.

### Requirement 5: Fill-in at work

1. WHILE a fill-in runs UI SHALL show that an AI works, name the agent, and mark which fields it may write. Fields it will leave alone, because person wrote them, SHALL NOT carry that mark.
2. Fill-in SHALL have these states, each told apart by more than colour or motion: empty (no prompt), ready, at work, fields arriving, done, stopped, failed.
3. WHEN fill-in is done THEN UI SHALL show which fields it wrote. Mark on a field SHALL go when person changes it.
4. IF nothing changed THEN UI SHALL say so, as today.
5. Fill-in SHALL stay one prompt with one JSON-schema reply from the agent's CLI (ruling pe_ccc86502da), with all limits of assist-agent R5.3.
6. UI SHALL NOT show a percentage, a remaining time, a made-up step or text the AI did not write. WHEN reply has arrived THEN UI SHALL NOT claim AI still works on a field.
7. Per-field arrival from the agent SHALL NOT be required (F12). Default: whole checked reply arrives, then UI shows its fields one after another as a reveal.
8. IF design wants true per-field arrival THEN it SHALL first name proof from a real run of each AI help agent, made by the foreman, never by code under test. An agent without proof SHALL use the default of R5.7. Only a complete, checked field SHALL enter the form.
9. Reveal SHALL NOT delay use: all fields stay editable, and saving during it SHALL save the complete reply, not a part.
10. Person SHALL be able to type in any field at any time. Fill-in SHALL NOT overwrite a field person changed, also while it runs (expert-settings Q1).

### Requirement 6: Stop, undo, nothing saved alone

1. WHILE a fill-in runs UI SHALL offer Stop. WHEN stopped THEN system SHALL end the agent and everything it started, drop its result, and UI SHALL say it was stopped.
2. IF fill-in is stopped or fails THEN every field SHALL hold what it held before that fill-in, plus what person changed since. Prompt SHALL stay and retry SHALL work.
3. IF fill-in fails THEN UI SHALL show today's text for its cause, naming the agent that ran.
4. WHEN fill-in is done THEN UI SHALL offer Undo. Undo SHALL restore every field that fill-in wrote to its value before it, except fields person changed since.
5. Undo SHALL NOT leave agent, model and effort in a combination the form doesn't offer. IF person changed one of the three THEN all three SHALL stay.
6. Undo SHALL stay offered until next fill-in starts or form closes. Prompt SHALL stay after Undo.
7. System SHALL save an expert only when person presses the save button. Neither fill-in, reveal nor Undo saves.
8. WHEN person saves while a fill-in runs THEN that fill-in SHALL end, and system SHALL save the fields as shown at that press. A late reply SHALL change nothing.
9. WHEN person closes the form with unsaved input THEN UI SHALL ask first, as today. Fill-in result counts as unsaved input.

### Requirement 7: Calm notices

1. "Orca did not list models for every agent" SHALL NOT show in the expert form when chosen agent has models.
2. IF chosen agent has no listed models THEN form SHALL say so once, at Model and Effort.
3. IF agent list is old or missing THEN form SHALL say so only where it limits the chosen agent or the choice of one, with text that fits an expert, not an item.
4. IF agent list can't be read THEN form SHALL show the error and Retry, as today.
5. WHEN chosen agent changes THEN notices SHALL follow it.

### Requirement 8: Every screen, every person

1. List, form, copy and all fill-in states SHALL work in light and dark, on desktop and phone.
2. Every action SHALL work by keyboard: place, Fill in, Stop, Undo, copy, save. Focus SHALL NOT jump into a field because AI wrote it, and SHALL NOT be lost when Stop or Undo disappears.
3. Screen reader SHALL announce once each: start, done with names of written fields, stopped, failed with cause, undone. It SHALL NOT read the reveal step by step.
4. Mark of an AI-written field SHALL be readable by a screen reader at that field.
5. WHILE reduce motion is on, UI SHALL show the same states and texts without movement, and whole reply at once.
6. Motion SHALL NOT decide state: every state follows from data and events, never from a timer or an animation's end.
7. Texts SHALL be few and plain, for an 18-year-old. No internal switch state (ruling pe_8457194c34).
8. Existing accessibility checks SHALL cover changed screens.

### Requirement 9: Human approves designs first

1. No implementation SHALL start, and `design` SHALL NOT be approved, before human approved the pictures in a thread on this item. This SHALL hold also with Auto Approve on.
2. Design SHALL say in one line each what it takes from Gemini, ChatGPT, Claude and other current AI products, and why. Idea only: colours, type, spacing, components stay Pernix.
3. Design SHALL show at least two clearly different directions, for list and place choice and for fill-in, and recommend one.
4. Each direction SHALL have pictures in desktop dark, desktop light and phone, of list, New expert, Edit, copy, and all seven fill-in states of R5.2.
5. Pictures SHALL be rendered on the real web components with the e2e fake server, with plausible texts. Nothing drawn, no lorem ipsum.
6. Each direction SHALL have one self-contained HTML file (no network, fake data) that plays the fill-in with done, stopped, failed and undo. It SHALL follow reduce motion. It SHALL be attached to the item and foreman told, who shows it to human.
7. Motion demo SHALL be honest too: it SHALL play only what R5.6-R5.8 allow.
8. Coordinator SHALL look at every picture before it goes to human.
9. Thread SHALL start with "Background:", explain what the section is for and how it works today, be written for an 18-year-old, and ask one clear question. It SHALL show decisions D1 and D2 with the pictures.
10. IF implementation must differ visibly from approved pictures THEN human SHALL approve the difference first.

### Requirement 10: CLI parity

1. `pernix expert` SHALL list experts of all places in one call, each with its place, both of a shared name included, as text and `--json`. Existing `list` forms SHALL stay unchanged.
2. IF one place can't be read THEN that list SHALL name it and still print the others.
3. `pernix expert copy` SHALL do every copy of R4, with same refusals and texts. Its present form SHALL stay valid.
4. `add`, `edit`, `rm` SHALL keep choosing the place by `--project` and `--global`. Text output of a write SHALL name the place.
5. `pernix expert draft` SHALL give the same fields as the web fill-in, save nothing, end on Ctrl-C. Marks, reveal and Undo are screen matters: draft changes nothing there is to undo.
6. Pernix skill SHALL name what is new, so foreman finds it.

### Requirement 11: Also in these files

1. Error card shown when experts can't be loaded SHALL have a heading.
2. "No experts yet" and "No experts assigned" texts SHALL come from one source, used by Settings and item page.

### Requirement 12: What this item may replace

1. This item MAY replace layout and texts, only in these parts:
   - `2026-12-24-experts`: screens 1 and 2, their Appendix B texts, look of the prompt box (R13.1).
   - `2026-12-26-expert-settings`: choosing a project first (R1.1), look and place of the prompt box and "Filling in…" (R3.1, R3.4), text for an unchanged form (R3.15).
   - `2026-12-26-global-experts`: "Applies to" beside the title (R2.1-R2.3), prompt box "as today" (R2.6), copy window and its texts (R5.2, R5.8, picture P2), ban on copying a project expert to all projects (NG2, first half).
   - `2026-12-26-assist-agent`: look and spot of prompt help and failure texts (R6.6). Agent stays named.
   - `2026-12-26-expert-agents`: spot and look of notices and of locked Model and Effort in the form (design D11a).
2. Everything else in those specs SHALL stay, all rulings in their "Rulings" and "Changelog" sections included. Among them: fill-in never overwrites person's text, prompt box in New expert only, row keeps "Added by", foreman needs no quote for experts, instructions visible to human and foreman only, one run at a time, `claude` and `codex` as AI help.
3. Design SHALL list each replaced screen and text by spec and section.

## Constraints

- Ruling pe_968f6dbfa7: UI and CLI parity. Ruling pe_9df27469fa: never trade function for size. Web entry size limits stay, a raise needs foreman's word.
- Ruling pe_1ddfadf6eb: no more tests than necessary. Tests wait for a state, never for time. Positions read only at rest.
- Tests and pictures use fakes, scratch data dir, scratch repo. Never real orca, claude, codex, agy, opencode.
- Older pernixd on a synced computer SHALL still read project experts written by this version.
- No new dependency.

## Decisions

Coordinator, msg_b58e43865023. Human sees both in the design thread (R9.9).

1. **D1.** Existing expert keeps its place, copy instead of move: a move gives a new id, so assigned items would show the expert as removed, and a move to all projects takes it away from other computers.
2. **D2.** Copy may go to any other place, project to project included: same action and form, no detour over all projects.

## Changelog

- 2026-12-29: first draft.
- 2026-12-29: coordinator answers folded as D1 (R3.3) and D2 (R4.2), shown to human by R9.9.
