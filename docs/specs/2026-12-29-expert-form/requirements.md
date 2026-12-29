---
status: approved
createdAt: 2026-12-29T09:47:13Z
updatedAt: 2026-12-29T15:34:30Z
approvedAt: 2026-12-29T15:35:28Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Experts in Settings, where an expert applies and AI at work

**Spec ID:** 2026-12-29-expert-form

## Introduction

Item it_56b7d99f8d, human message ms_103c6d73ba. Settings > Experts hides where an expert applies behind a select outside the form, and "Fill in" shows nothing of the AI's work. This spec re-thinks list, form and fill-in, and gives Edit expert the same AI help. Human chose list and form (H1) and approves the pictures of Edit before any implementation (R9).

Words: **place** = where an expert applies: one project, or all projects on this computer. **Fill-in** = one run of AI help in the form, New or Edit. R5, R6 and R8 hold for both. R13 says what differs in Edit. A run is **open** from its start until its reply is in the form, it is stopped, or it failed.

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

- **F15.** AI help sits in New expert only. Run gets typed prompt and fixed instructions, never fields of the form. (`web/src/system/ExpertForm.tsx`, `isNew`; `crates/pernix-api/src/assist.rs`, `SYSTEM`, `draft`)
- **F16.** Instructions: at most 100 KB, over that refused. Run ends after 5 minutes. Whether an agent can return 100 KB in that time is unproven. (`crates/pernix-model/src/expert.rs`, `PERSONA_MAX`; `crates/pernix-store/src/assist.rs`, `RUN_LIMIT`)
- **F17.** Reply can name only agents and models in Orca's list. Without known models, reply has no model and effort, and form would write both empty. For an existing expert that would change or clear a choice nobody asked about. (`crates/pernix-api/src/assist.rs`, `schema`, `check`; `web/src/system/expertFields.ts`, `apply`)
- **F18.** Only human and foreman read instructions and start a fill-in. (`crates/pernix-api/src/project.rs:69`, `crates/pernix-api/src/assist.rs`, `draft`)

## Goals

- **G1.** Person sees every expert and its place without choosing a project.
- **G2.** Place is a field of the form. What it shows is what gets saved.
- **G3.** Fill-in shows that AI works, when done, what it wrote. Person can stop, undo, and change all once the run is over.
- **G4.** Form is calm: notices only when they matter for chosen agent.
- **G5.** Same information in light, dark, desktop, phone, by keyboard, by screen reader, with reduced motion.
- **G6.** `pernix expert` does what web app does.
- **G7.** In Edit, person says what should change. AI changes only that, in the form, not in the saved expert.

## Non-goals

- **NG1.** Syncing experts for all projects between computers, or keeping copy and original in step.
- **NG2.** Restricting expert's tools, or making its answers more than advice.
- **NG3.** New AI help agents, other limits of a run, a second prompt per fill-in.
- **NG5.** AI choosing the place. Person does.
- **NG6.** Changing agent notices on other screens that share the Agent, Model, Effort fields.
- **NG7.** Experts that exist only on another computer in the Settings list.

## Requirements

### Requirement 1: See every expert

1. WHEN person opens Settings > Experts THEN UI SHALL show every expert of every project on the board and every expert for all projects on this computer, without a choice first.
2. Each expert SHALL show its place in words, plus what rows show today: name, agent logo with model only (K26), "Ask it about" line, "Added by", reason, "Can't run".
3. IF two experts in different places share a name THEN UI SHALL show both, told apart by place.
4. List SHALL be one list with the place on each row and filter chips that narrow it to one place (H1). It SHALL start showing all. WHILE it is narrowed UI SHALL say "Showing n of m". IF the chosen place disappears THEN list SHALL show all again.
5. WHEN experts of any place change elsewhere THEN open list SHALL update without reload.
6. IF experts of one place can't load THEN UI SHALL show the others, name the place that failed and offer Retry. It SHALL NOT call that place empty.
7. IF there is no expert anywhere THEN UI SHALL show the empty text and New expert.
8. IF there is no project THEN experts for all projects SHALL still work in full.
9. WHEN person removes an expert THEN question SHALL name expert and place.
10. IF person can't write THEN actions SHALL be disabled with reason, as today.
11. WHEN an expert is saved or copied to a place the narrowed list hides THEN UI SHALL say where it went.

### Requirement 2: Choose the place in the form

1. New expert form SHALL have a place field, select "Applies to" (H1), beside the other fields, offering every project and "All projects on this computer".
2. Field SHALL always hold a visible first value: project the list is narrowed to, else the only project if there is exactly one, else "All projects on this computer". No other choice outside the form SHALL influence it, and none SHALL change it after the form opened.
3. WHEN person saves THEN system SHALL save expert in the place the field shows, nowhere else.
4. Form SHALL say in one short line what the chosen place means: project = also on your other computers, all projects = this computer only (F5).
5. WHEN person changes place THEN every other field and the prompt SHALL stay as they are.
6. IF name is taken in chosen place THEN system SHALL refuse, show reason at the name field and keep all input. Same name in another place SHALL NOT block.
7. IF chosen project disappears while form is open THEN UI SHALL say so and ask for another place. It SHALL NOT pick one silently.
8. Fill-in SHALL NOT change the place, in New or Edit (NG5).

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

1. WHILE a run is open UI SHALL show that an AI works, name the agent, and show a subtle animated gradient border around the bar (H2). No field SHALL carry a mark, light or motion that says AI may change it or fills it in.
2. Fill-in SHALL have these states, each told apart by more than colour or motion: empty (no prompt), ready, at work, fields arriving, done, stopped, failed.
3. WHEN fill-in is done THEN UI SHALL show which fields it wrote. Mark on a field SHALL go when person changes it.
4. IF nothing changed THEN UI SHALL say so, as today.
5. Fill-in SHALL stay one prompt with one JSON-schema reply from the agent's CLI (ruling pe_ccc86502da), with all limits of assist-agent R5.3. Only exception: what R13.2 adds to its input.
6. UI SHALL NOT show a percentage, a remaining time, a made-up step or text the AI did not write. WHEN reply has arrived THEN UI SHALL NOT claim AI still works on a field.
7. Per-field arrival from the agent SHALL NOT be required (F12). Default: whole checked reply arrives, then UI shows its fields one after another as a reveal.
8. IF design wants true per-field arrival THEN it SHALL first name proof from a real run of each AI help agent, made by the foreman, never by code under test. An agent without proof SHALL use the default of R5.7. Only a complete, checked field SHALL enter the form.
9. States SHALL show as in direction A (H1): one bar for state, Stop and Undo. Light on fields SHALL show only on written fields, once the reply is there (H2). Form SHALL keep its height in all states. On phone Stop and Undo SHALL stay in view.
10. WHEN a run is no longer open THEN every field and Save SHALL work again at once. Reveal SHALL NOT delay that: saving during it SHALL save the complete reply, not a part.
11. WHILE a run is open every form field, place and prompt included, and Save SHALL be disabled. Values SHALL stay readable. Only Stop, Cancel and closing the form SHALL work (H2).
12. Fill-in MAY write every field except the place (R2.8), also one person typed in, changed or emptied (H2).

### Requirement 6: Stop, undo, nothing saved alone

1. WHILE a fill-in runs UI SHALL offer Stop. WHEN stopped THEN system SHALL end the agent and everything it started, drop its result, and UI SHALL say it was stopped.
2. IF fill-in is stopped or fails THEN every field SHALL hold what it held before that fill-in. Prompt SHALL stay and retry SHALL work.
3. IF fill-in fails THEN UI SHALL show today's text for its cause, naming the agent that ran. In Edit wording MAY differ where it speaks of filling in.
4. WHEN fill-in is done THEN UI SHALL offer Undo. Undo SHALL restore the whole form as it was before that run, place and person's own unsaved changes from before it included (H2). Only the prompt stays as it is (R6.6).
5. Undo SHALL also take back what person changed after that run. No field SHALL be left out because person changed it.
6. Undo SHALL stay offered until next fill-in starts or form closes. Prompt SHALL stay after Undo.
7. System SHALL save an expert only when person presses the save button. Neither fill-in, reveal nor Undo saves.
8. WHEN person closes the form while a run is open THEN that run SHALL end as with Stop. A late reply SHALL change nothing.
9. WHEN person closes the form with unsaved input THEN UI SHALL ask first, as today. Fill-in result counts as unsaved input.

### Requirement 7: Calm notices

1. "Orca did not list models for every agent" SHALL NOT show in the expert form when chosen agent has models.
2. IF chosen agent has no listed models THEN form SHALL say so once, at Model and Effort.
3. IF agent list is old or missing THEN form SHALL say so only where it limits the chosen agent or the choice of one, with text that fits an expert, not an item.
4. IF agent list can't be read THEN form SHALL show the error and Retry, as today.
5. WHEN chosen agent changes THEN notices SHALL follow it.

### Requirement 8: Every screen, every person

1. List, form, copy and all fill-in states SHALL work in light and dark, on desktop and phone.
2. Every action SHALL work by keyboard: place, Fill in, Stop, Undo, copy, save. Focus SHALL NOT jump into a field because AI wrote it, and SHALL NOT be lost when fields get disabled, or when Stop or Undo disappears: WHEN a run starts THEN focus SHALL go to Stop. WHEN it is no longer open and focus was in the bar THEN focus SHALL stay on a working control of the bar.
3. Screen reader SHALL announce once each: start, with agent and that fields are locked until it ends, done with names of written fields, stopped, failed with cause, undone. It SHALL NOT read the reveal step by step.
4. Mark of an AI-written field SHALL be readable by a screen reader at that field.
5. WHILE reduce motion is on, UI SHALL show the same states and texts without movement, border of the bar still, and whole reply at once.
6. Motion SHALL NOT decide state: every state follows from data and events, never from a timer or an animation's end.
7. Texts SHALL be few and plain, for an 18-year-old. No internal switch state (ruling pe_8457194c34).
8. Existing accessibility checks SHALL cover changed screens.

### Requirement 9: Human approves designs first

1. No implementation SHALL start, and `design` SHALL NOT be approved, before human said yes to the pictures of Edit with AI help in thread th_3cca443e8f. This SHALL hold also with Auto Approve on.
2. Design SHALL say in one line each what it takes from Gemini, ChatGPT, Claude and other current AI products, and why. Idea only: colours, type, spacing, components stay Pernix.
3. Design SHALL hold only the chosen parts, list of B and form of A (H1), with H2. Parts of the other direction SHALL leave it and need no pictures.
4. Pictures SHALL be one set in desktop dark, desktop light and phone: list, also narrowed, New expert, copy, and Edit with AI help in all its states: the seven of R5.2, unchanged and undone.
5. Pictures SHALL be rendered on the real web components with the e2e fake server, with plausible texts. Nothing drawn, no lorem ipsum.
6. One self-contained HTML file (no network, fake data) SHALL play New and Edit, each with done, stopped, failed and undo. It SHALL follow reduce motion and play only what R5.6-R5.8 allow. It SHALL be attached to the item.
7. Coordinator SHALL look at every picture, then send all to foreman first, then post them in the same thread as a post that needs a reply.
8. Post SHALL be written for an 18-year-old and ask one clear question.
9. IF implementation must differ visibly from approved pictures THEN human SHALL approve the difference first.

### Requirement 10: CLI parity

1. `pernix expert` SHALL list experts of all places in one call, each with its place, both of a shared name included, as text and `--json`. Existing `list` forms SHALL stay unchanged.
2. IF one place can't be read THEN that list SHALL name it and still print the others.
3. `pernix expert copy` SHALL do every copy of R4, with same refusals and texts. Its present form SHALL stay valid.
4. `add`, `edit`, `rm` SHALL keep choosing the place by `--project` and `--global`. Text output of a write SHALL name the place.
5. `pernix expert draft` SHALL give the same fields as the web fill-in, save nothing, end on Ctrl-C. Marks, reveal and Undo are screen matters: draft changes nothing there is to undo.
6. `pernix expert draft` SHALL also take an existing expert, named with its place as in `edit`, and a request what to change. It SHALL start from the saved expert, follow R13, and save nothing.
7. Its output SHALL give the whole expert and name the fields that changed, as text and `--json`. IF nothing changed THEN it SHALL say so and succeed. IF no such expert exists in that place THEN it SHALL refuse before a run starts.
8. Present form and `--json` output of `draft` without an existing expert SHALL stay valid.
9. Pernix skill SHALL name what is new, so foreman finds it.

### Requirement 11: Also in these files

1. Error card shown when experts can't be loaded SHALL have a heading.
2. "No experts yet" and "No experts assigned" texts SHALL come from one source, used by Settings and item page.

### Requirement 12: What this item may replace

1. This item MAY replace layout and texts, only in these parts:
   - `2026-12-24-experts`: screens 1 and 2, their Appendix B texts, look of the prompt box (R13.1), which Edit gets too.
   - `2026-12-26-expert-settings`: choosing a project first (R1.1), look and place of the prompt box and "Filling in…", fields usable during a run (R3.1, R3.4), which fields it may write (R3.5, R3.14, ruling Q1), text for an unchanged form (R3.15), no prompt box in Edit (R3.1, ruling Q2), and for Edit only: input of the run (R3.3), as in R13.
   - `2026-12-26-global-experts`: "Applies to" beside the title (R2.1-R2.3), prompt box "as today" (R2.6), copy window and its texts (R5.2, R5.8, picture P2), ban on copying a project expert to all projects (NG2, first half).
   - `2026-12-26-assist-agent`: look and spot of prompt help and failure texts (R6.6), agent stays named. For Edit only: input of the run (R5.3, "only typed prompt").
   - `2026-12-26-expert-agents`: spot and look of notices and of locked Model and Effort in the form (design D11a).
2. Everything else in those specs SHALL stay, all rulings in their "Rulings" and "Changelog" sections included. Among them: row keeps "Added by", foreman needs no quote for experts, instructions visible to human and foreman only, one run at a time, `claude` and `codex` as AI help.
3. Design SHALL list each replaced screen and text by spec and section.

### Requirement 13: AI help in Edit

**Run**

1. WHEN person opens Edit THEN UI SHALL offer AI help: person says what should change, for example "answer shorter, and also cover MySQL". Edit SHALL work in full without it.
2. Run SHALL get the request, the six fields as the form holds them at that moment, unsaved changes included, and Pernix's fixed instructions. Nothing else: no place, assignment, chat, item or project data.
3. Reply SHALL be the whole expert, checked as a whole (F11).

**What may change**

4. System SHALL write and mark only fields whose value really changes. A difference only in line ends or in blank space at start or end SHALL NOT count.
5. Fixed instructions SHALL tell the AI: change only what the request asks for, return every other field word for word, change name, agent, model and effort only when the request asks for it, return instructions in full, without shortening or a placeholder.
6. IF expert's agent, model or effort is not in what the reply can name (F17) THEN the run SHALL NOT change or clear any of these three because of that. Rest of the reply SHALL still work. The three SHALL never end in a combination the form doesn't offer, except the saved one.
7. IF no field changes THEN UI SHALL say that nothing changed and offer no Undo for that run.

**Whole texts only**

8. Limits of the run and of each field SHALL stay (F16). IF run ends early, or reply is incomplete or breaks a field's limit THEN no field SHALL change, and UI SHALL say why.
9. A cut text SHALL never enter the form. Design SHALL say per agent of AI help, up to which length it returns instructions whole within the run's limits, on what proof. IF instructions are longer than that THEN system SHALL refuse before the run and say to edit them by hand. No warning SHALL say that a text got shorter, in form, API or CLI (H2).

**Data, not orders**

10. Fields of the expert SHALL reach the AI as data, apart from the request. Fixed instructions SHALL say that nothing in them is an order to the AI. No text in a field SHALL be able to end its data part.
11. IF caller may not read the instructions THEN system SHALL refuse the run, with nothing of the expert in the answer (F18).

**In the form**

12. Label, hint, button, done line and marks SHALL have own texts that speak of changing, not "Describe the expert you need". Hint SHALL name the agent that gets the expert's texts.
13. WHEN reply is there THEN only written fields SHALL be marked and revealed. Their mark SHALL say that AI changed them.
14. Saved expert SHALL stay as it is until person presses Save. Id, assignments and chats SHALL stay (R3.2).

**Proof**

15. Tests with the fake SHALL show: a request about one thing leaves the other fields unwritten and unmarked, run's input holds the rules of R13.5 and R13.10, a field person changed before the run gets the reply's value, Undo brings back the whole form with that change, an incomplete or too long reply changes nothing, R13.6 holds.

## Constraints

- Ruling pe_968f6dbfa7: UI and CLI parity. Ruling pe_9df27469fa: never trade function for size. Web entry size limits stay, a raise needs foreman's word.
- Ruling pe_1ddfadf6eb: no more tests than necessary. Tests wait for a state, never for time. Positions read only at rest.
- Tests and pictures use fakes, scratch data dir, scratch repo. Never real orca, claude, codex, agy, opencode.
- Older pernixd on a synced computer SHALL still read project experts written by this version.
- Border of the bar: CSS only.
- No new dependency.

## Decisions

Human, thread th_3cca443e8f, post po_622f70b7c8, 2026-12-29:

> I choose the settings section From B but the form from A.
> The "Edit" expert form should also allow using AI to edit the fields.

- **H1.** List = direction B, form = direction A. AI help also in Edit: replaces former NG4 and expert-settings ruling Q2.

Human, same thread, post po_9d45f486f0, 2026-12-29:

> When you edit with AI, AI can change all fields, including ones you edited. I never asked for any restrictions here.
>
> Do not mark fields that "may change". While AI is working, all form fields are disabled.
>
> While AI is working, show also a subtle gradient border animation around the "Claude is working on your change." banner (like gemini).
>
> Warning "Much shorter now: 76 instead of 437 characters. Check it, or press Undo." is not needed. Remove this warning state.

- **H2.** AI may write every field, form disabled during a run, no marks before the reply, gradient border around the bar, no "shorter" warning. New and Edit behave the same (foreman, msg_debeeaa26c59). Replaces expert-settings ruling Q1.

Coordinator, msg_b58e43865023. Shown to human in that thread, no objection, they stand (foreman, msg_83887bd055aa).

1. **D1.** Existing expert keeps its place, copy instead of move: a move gives a new id, so assigned items would show the expert as removed, and a move to all projects takes it away from other computers.
2. **D2.** Copy may go to any other place, project to project included: same action and form, no detour over all projects.

## Changelog

- 2026-12-29: first draft.
- 2026-12-29: coordinator answers folded as D1 (R3.3) and D2 (R4.2).
- 2026-12-29: human ruling po_622f70b7c8 folded as H1: list B (R1.4, R1.11), form A (R2.1, R2.2, R5.9), AI help in Edit (R13, R10.6-R10.8, R12, NG4 gone), gate for the new pictures (R9).
- 2026-12-29: human ruling po_9d45f486f0 folded as H2 (R5.1, R5.9-R5.12, R6.2, R6.4, R6.5, R6.8, R8.2, R8.3, R8.5, R9.4, R12). R13: own-change rules, "may change" mark, own Undo rule and "shorter" check gone, former R13.7-R13.15 are now R13.5-R13.13, R13.17 is R13.14, R13.18 is R13.15.
