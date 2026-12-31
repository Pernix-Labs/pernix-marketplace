---
status: approved
createdAt: 2026-12-29T09:47:13Z
updatedAt: 2026-12-29T18:33:00Z
approvedAt: 2026-12-29T18:33:56Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Experts in Settings, where an expert applies and AI at work

**Spec ID:** 2026-12-29-expert-form

## Introduction

Item it_56b7d99f8d, human message ms_103c6d73ba. Settings > Experts hides where an expert applies behind a select outside the form, and "Fill in" shows nothing of the AI's work. This spec re-thinks list, form and fill-in, and gives Edit expert the same AI help. Human chose list and form (H1), projects by tick with "Commit to git" for each (H3), no hints under them (H4), and approves the pictures before any implementation (R9).

This spec says what form and list show and send. Storage, sync, API and CLI of an expert in several projects: it_4d170cf0e7. This item waits for it until implement.

Words: **place** = where an expert applies: its ticked projects, each with its own git choice. **Git choice** = checkbox "Commit to git" of one ticked project. **Global expert** = expert for all projects on this computer, as they exist today. **Can't be written** = a project on the board whose data Pernix can't change on this computer now, for example no repo of it is open here. **Fill-in** = one run of AI help in the form, New or Edit. R5, R6 and R8 hold for both. R13 says what differs in Edit. A run is **open** from its start until its reply is in the form, it is stopped, or it failed.

## Facts

- **F1.** Select "Applies to" stands outside the form, filters the list and sets where New expert saves. (`web/src/system/Experts.tsx:188,370`)
- **F2.** Form shows place as summary line "For <project>." only, not changeable. (`web/src/system/Experts.tsx:347`, `web/src/system/ExpertForm.tsx:245`)
- **F3.** Copy goes from all projects to one project only, in own window (UI) and `pernix expert copy` (CLI). (`web/src/system/Experts.tsx:303`, `crates/pernix-cli/src/cli.rs:476`)
- **F4.** `pernix expert list` reads one project, one item or `--global`. No read of all places. (`crates/pernix-cli/src/cli.rs:498`)
- **F5.** Today a project expert is always written to every open repo of its project, and Pernix pushes its data branch to origin. Who can read the repo can read the instructions. Global experts live in this computer's settings, never sync. (`crates/pernix-engine/src/project.rs:629`, `crates/pernix-store/src/remote.rs:60`, global-experts F1, NG1)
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
- **F19.** Today each project's expert is its own, with its own id. Nothing keeps two alike. (it_4d170cf0e7, `model-check.md` point 1)
- **F20.** A write to a project is refused when Pernix knows the project but has no open, writable, readable repo of it here. Reason comes with the refusal. (`crates/pernix-engine/src/project.rs:509,537`)

## Goals

- **G1.** Person sees every expert once, with its projects and which of them have it in git, without choosing a project.
- **G2.** Place is a field of the form: tick projects, choose git for each. What it shows is what gets saved. What "Commit to git" means is one click away, no hint stands under the projects (H4).
- **G3.** Fill-in shows that AI works, when done, what it wrote. Person can stop, undo, and change all once the run is over.
- **G4.** Form is calm: notices only when they matter for chosen agent.
- **G5.** Same information in light, dark, desktop, phone, by keyboard, by screen reader, with reduced motion.
- **G6.** `pernix expert` does what web app does: AI help here, projects and git choice in it_4d170cf0e7.
- **G7.** In Edit, person says what should change. AI changes only that, in the form, not in the saved expert.

## Non-goals

- **NG1.** Storage, sync, API and CLI of an expert in several projects, git choice included. it_4d170cf0e7 builds them. Exception: `pernix expert copy` goes away here (R10.7).
- **NG2.** Restricting expert's tools, or making its answers more than advice.
- **NG3.** New AI help agents, other limits of a run, a second prompt per fill-in.
- **NG5.** AI choosing the place. Person does.
- **NG6.** Changing agent notices on other screens that share the Agent, Model, Effort fields.
- **NG7.** Experts that exist only on another computer in the Settings list.
- **NG8.** A copy action in UI or CLI, a choice "All projects" that also covers later projects, a separate choice "Only on this computer" (H3).

## Requirements

### Requirement 1: See every expert

1. WHEN person opens Settings > Experts THEN UI SHALL show every expert of every project on the board and every global expert, without a choice first.
2. Each expert SHALL show once, with all its projects by name and, for each, whether it is in git or only on this computer, told apart by more than colour. IF git is off there but older text is in its repo, as far as this computer knows, THEN the project SHALL say so (H4). Plus what rows show today: name, agent logo with model only (K26), "Ask it about" line, "Added by", reason, "Can't run".
3. IF two different experts share a name THEN UI SHALL show both, told apart by place. It SHALL NOT join them.
4. List SHALL be one list with the place on each row and filter chips that narrow it to one project, or to global experts if there are any (H1). An expert in several projects SHALL show under each of them, with all its projects still named. List SHALL start showing all. WHILE it is narrowed UI SHALL say "Showing n of m", an expert counted once. IF the chosen project disappears THEN list SHALL show all again.
5. WHEN experts change elsewhere THEN open list SHALL update without reload.
6. IF experts of one project can't load THEN UI SHALL show the others, name the project that failed and offer Retry. It SHALL NOT call that project empty, nor claim that an expert is not in it.
7. IF there is no expert anywhere THEN UI SHALL show the empty text and New expert.
8. IF there is no project on the board THEN global experts SHALL still show, and be editable and removable. New expert SHALL say that it needs a project first.
9. WHEN person removes an expert THEN question SHALL name the expert and every project it goes away from, and say that past chats stay. IF the text is in the repo of one of them THEN question SHALL also hold the sentence of R4.5. IF one of them can't be written THEN remove SHALL be refused, nothing changed, and UI SHALL name that project, the reason, and unticking single projects in Edit as the other way (Q5).
10. IF person can't write THEN actions SHALL be disabled with reason, as today.
11. WHEN an expert is saved and the narrowed list does not show it THEN UI SHALL say where it went.
12. A global expert SHALL show as what it is: for all projects on this computer, stored only here, in no git. It SHALL NOT look like an expert with all projects ticked.
13. IF system reports that an expert in one project is behind the others THEN row SHALL say so and name project and reason (Q2).
14. List and form SHALL show only what this computer knows, and SHALL NOT claim that these are all projects of an expert (Q3).

### Requirement 2: Choose projects in the form

1. New and Edit SHALL have the same field "Applies to" (H1), in the same spot: every project on the board as a row with a checkbox. Several MAY be ticked (H3).
2. In New the field SHALL start with one project ticked: the one the list is narrowed to, else the only project if there is exactly one. Else none SHALL be ticked. Nothing else outside the form SHALL influence it, and none SHALL change it after the form opened.
3. "Select all" SHALL tick every project on the board now that can be ticked. It SHALL NOT change a git choice already made. UI SHALL NOT suggest that a later project gets the expert.
4. IF no project is ticked THEN system SHALL NOT save, and UI SHALL say so at the field, above the project rows, once person tries to save. In Edit the text SHALL name Remove as the way to delete the expert.
5. WHEN person saves THEN form SHALL send the ticked projects with the git choice of each, as the field shows them. System SHALL save the expert there, nowhere else. Edit: R3.6 holds too.
6. WHEN person ticks or unticks THEN every other field and the prompt SHALL stay as they are.
7. IF name is taken in a ticked project THEN save SHALL be refused before anything is written, reason and project name shown at the name field, all input kept. Same name in a project not ticked SHALL NOT block.
8. IF a ticked project disappears from the board while the form is open THEN UI SHALL name it and save nothing for it silently.
9. IF a project can't be written THEN its row SHALL show its real state, the row SHALL be disabled, tick and git choice included, and the reason SHALL stand behind an "i" icon in that row (H4). The icon SHALL work while the row is disabled, and opens as in R4.3. The other rows SHALL work. IF it becomes so while the form is open THEN a save that changes its tick or git choice SHALL be refused before anything is written, project named, all input kept (Q2).
10. Fill-in SHALL NOT change ticks or git choices, in New or Edit (NG5).

### Requirement 3: Edit an existing expert

1. Edit SHALL open with the expert's projects ticked and each git choice as saved.
2. WHEN person edits name, "Ask it about", instructions, agent, model or effort THEN one save SHALL change the expert in all its projects. Id, assignments and chats SHALL stay. Change applies to later chats only.
3. WHEN person ticks another project and saves THEN the expert SHALL be added there.
4. WHEN person unticks a project and saves THEN the expert SHALL be removed there. Chats stay, items there that have it assigned show it as removed (F6).
5. WHEN person takes a change of tick or git choice back before saving THEN project SHALL have the state it had.
6. Save SHALL change only the ticks and git choices the person changed. A project added or removed elsewhere while the form was open SHALL NOT be undone by it.
7. IF one of the expert's projects can't be written THEN edit of the other fields SHALL still work. After the save, the save result SHALL say that this project gets the change later, by name, and its row in the list SHALL show it as a state. Form SHALL NOT say it before (H4).
8. IF a save did not reach every project THEN UI SHALL name those that lack it, with the reason, and SHALL NOT show plain success (Q2).
9. WHEN person edits a global expert THEN Edit SHALL show its place as in R1.12, as a state above the project rows, no project ticked. This state SHALL NOT change with ticks. It SHALL work and save as a global expert, as long as person ticks no project.
10. WHEN person ticks projects for a global expert and saves THEN the expert SHALL apply only to the ticked projects. One save SHALL do it, id, assignments and chats kept. It can't be turned back into "all projects". Without the person's own tick a global expert SHALL never become a project expert (Q4).

### Requirement 4: "Commit to git" for each project

1. Each ticked project SHALL have its own checkbox "Commit to git" at the right of its row (H3). A project not ticked SHALL NOT offer a git choice.
2. WHEN a project gets ticked, by hand or by "Select all", THEN its git choice SHALL start off, except R3.5 (Q1).
3. Label "Applies to" SHALL have an "i" icon behind it, named "About Commit to git" for a screen reader (H4). WHEN person clicks or taps it, or presses Enter or Space on it, THEN Pernix's existing popover SHALL open with one text, the same in New and Edit and for every tick: "On: the expert is saved in the project's repo. Off: it stays on this computer, only its chats on items go to the repo." The words "Commit to git" MAY lead it. It SHALL replace the button "What is in these chats?".
4. WHEN person ticks, unticks, or turns a git choice on or off THEN no line, warning or confirm window SHALL come up, before or on Save.
5. Remove question (R1.9) SHALL say in one short sentence that the text saved so far stays in the repo, and name each project whose repo has it, also when git was turned off earlier. Form SHALL NOT say it.
6. No text in list, form, question or message SHALL claim that the text is gone from git, nor that an expert was pushed.
7. Nothing SHALL stand below the project rows inside the field, in any state: no explanation, change line, reason or error (H4). Next field follows.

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
12. Fill-in MAY write every field except the place (R2.10), also one person typed in, changed or emptied (H2).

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
6. Form SHALL NOT show a hint that only repeats what a label, checkbox or button already says (H4). Hint of the AI prompt box SHALL stay. Helper lines of "Ask it about" and Instructions SHALL stay: they say who reads the text, the labels don't.

### Requirement 8: Every screen, every person

1. List, form and all fill-in states SHALL work in light and dark, on desktop and phone.
2. Every action SHALL work by keyboard: project ticks, git choices, "Select all", both kinds of "i" icon, Fill in, Stop, Undo, save. Focus SHALL NOT jump into a field because AI wrote it, and SHALL NOT be lost when fields get disabled, or when Stop or Undo disappears: WHEN a run starts THEN focus SHALL go to Stop. WHEN it is no longer open and focus was in the bar THEN focus SHALL stay on a working control of the bar.
3. Screen reader SHALL announce once each: start, with agent and that fields are locked until it ends, done with names of written fields, stopped, failed with cause, undone. It SHALL NOT read the reveal step by step.
4. Mark of an AI-written field SHALL be readable by a screen reader at that field.
5. WHILE reduce motion is on, UI SHALL show the same states and texts without movement, border of the bar still, and whole reply at once.
6. Motion SHALL NOT decide state: every state follows from data and events, never from a timer or an animation's end.
7. Texts SHALL be few and plain, for an 18-year-old. No internal switch state (ruling pe_8457194c34).
8. Existing accessibility checks SHALL cover changed screens.
9. The two checkboxes of a project row SHALL be separate targets of Pernix's touch size on phone, each with a visible label. Tapping one SHALL NOT change the other. Screen reader SHALL hear the project's name with both, and the reason with a locked one. Each "i" icon SHALL be a target of its own, 44 px on phone, with a name that says what it explains. WHEN its popover opens THEN screen reader SHALL hear the text. Esc, a press outside or the icon SHALL close it, focus back on the icon.
10. A long project name, and many projects, SHALL NOT push "Commit to git" or Save out of reach.

### Requirement 9: Human approves designs first

1. No implementation SHALL start, and `design` SHALL NOT be approved, before human said yes to the new pictures, projects with git choice and Edit with AI help, in thread th_3cca443e8f. This SHALL hold also with Auto Approve on.
2. Design SHALL say in one line each what it takes from Gemini, ChatGPT, Claude and other current AI products, and why. Idea only: colours, type, spacing, components stay Pernix.
3. Design SHALL hold only the chosen parts, list of B and form of A (H1), with H2. Parts of the other direction SHALL leave it and need no pictures.
4. Pictures SHALL be one full set in desktop dark, desktop light and phone, with H2 and H3:
   - List: experts with one and several projects, in git and not, a global one. Also narrowed.
   - New: first state, several projects ticked with mixed git choices, "Select all" used.
   - Edit: project added, project unticked, git choice turned on, turned off, a project that can't be written, with its reason open, a global expert.
   - Popover of "Applies to" open, also on phone.
   - Remove question.
   - Edit with AI help in all its states: the seven of R5.2, unchanged and undone.
5. Pictures SHALL be rendered on the real web components with the e2e fake server, with plausible texts. Nothing drawn, no lorem ipsum.
6. One self-contained HTML file (no network, fake data) SHALL play New and Edit, each with done, stopped, failed and undo. It SHALL follow reduce motion and play only what R5.6-R5.8 allow. It SHALL be attached to the item.
7. Coordinator SHALL look at every picture, then send all to foreman first, then post them in the same thread as a post that needs a reply.
8. Post SHALL be written for an 18-year-old and ask one clear question about the pictures, plus whether "Commit to git" may start off (Q1).
9. IF implementation must differ visibly from approved pictures THEN human SHALL approve the difference first.

### Requirement 10: CLI parity

1. Everything the form and list do with projects and git choices SHALL be possible with `pernix expert`. it_4d170cf0e7 builds it (NG1). This item SHALL NOT be done while a part is missing there.
2. `pernix expert draft` SHALL give the same fields as the web fill-in, save nothing, end on Ctrl-C. Marks, reveal and Undo are screen matters: draft changes nothing there is to undo.
3. `pernix expert draft` SHALL also take an existing expert, named the way `pernix expert edit` names it, and a request what to change. It SHALL start from the saved expert, follow R13, and save nothing.
4. Its output SHALL give the whole expert and name the fields that changed, as text and `--json`. IF nothing changed THEN it SHALL say so and succeed. IF no such expert exists THEN it SHALL refuse before a run starts.
5. Present form and `--json` output of `draft` without an existing expert SHALL stay valid.
6. Pernix skill SHALL name what is new in `draft`, so foreman finds it. It SHALL NOT name `pernix expert copy` any more.
7. `pernix expert copy` SHALL go away with this item, as copy in the UI does (H3). WHEN somebody still runs it THEN CLI SHALL refuse, change nothing, and name the new way: tick the project for the expert, in Edit or with `pernix expert edit`. The refusal for an expert that lives only on another computer SHALL name the same way, on that computer, instead of `expert copy`.

### Requirement 11: Also in these files

1. Error card shown when experts can't be loaded SHALL have a heading.
2. "No experts yet" and "No experts assigned" texts SHALL come from one source, used by Settings and item page.

### Requirement 12: What this item may replace

1. This item MAY replace layout and texts, only in these parts:
   - `2026-12-24-experts`: screens 1 and 2, their Appendix B texts, remove question, look of the prompt box (R13.1), which Edit gets too.
   - `2026-12-26-expert-settings`: choosing a project first (R1.1), look and place of the prompt box and "Filling in…", fields usable during a run (R3.1, R3.4), which fields it may write (R3.5, R3.14, ruling Q1), text for an unchanged form (R3.15), no prompt box in Edit (R3.1, ruling Q2), and for Edit only: input of the run (R3.3), as in R13.
   - `2026-12-26-global-experts`: "Applies to" beside the title and its choice "All projects on this computer" (R2.1-R2.3), new global experts from the form (R1.1, UI only), prompt box "as today" (R2.6), copy in UI and CLI with its window and texts (R5, picture P2), copy command in the refusal for an expert on another computer (R4.4).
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
- Implementation waits for it_4d170cf0e7, as the board's dependency says (until implement). Form and list SHALL build their texts from its codes, project and reason (Q2).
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

Human, same thread, post po_5a309651b8, 2026-12-29, on the foreman's questions in po_74c5a3ad5c (Q1: tick several projects, one edit changes all, no "Copy to…". Q2: "Select all" and "Only on this computer", no automatic "All projects". Q3: own item for keeping copies the same, before the form):

> Q1 yes
> Q2 yes, I actually think making "Commit to git" explicit for each project is a better idea. In the project multi-select, there can be a checkbox on the right of each project to specify if the expert should be committed to the git of that project. if it's not ticked, the expert is only stored locally for that project.
> Q3 yes

- **H3.** One expert, several projects by tick, in New and Edit. "Select all" ticks the projects of today. "Commit to git" for each ticked project, not ticked = only on this computer for that project. No copy action. "Commit to git" replaces the separate "Only on this computer" (foreman, po_a6e346cdf6). Replaces former D1 (place fixed) and D2 (copy anywhere).

Human, same thread, post po_5e34cb5184, 2026-12-29:

> The hints under the "Applies to" section are all over the place. Remove them and suffix "Applies to" with an "i" icon. Clicking it opens a tooltip with static one-line explanation of "Commit to git" on/off.

- **H4.** Nothing below the project rows, one static text behind the "i" icon of "Applies to". Reason of a locked project behind an "i" icon in its row. Older text in the repo: said in list and remove question, not in the form. Change that comes later: said after the save and in the list. CLI texts stay (foreman, msg_a78d1d4d5dc3, msg_38e5fac7b782).

Foreman, msg_1825f7d5a349, for this item and it_4d170cf0e7:

1. **Q1.** Git choice starts off: on can't be fully taken back. Human confirms it with the pictures (R9.8).
2. **Q2.** it_4d170cf0e7 reports per project of an expert a stable code, project and reason. States: in step, gets the change later (can't be written now), behind (name taken there). Refusals before anything is written: name taken in a project, or a project that can't be written gets ticked, unticked or another git choice. Save that reached only some projects: result per project, no plain success. That item owns codes and CLI texts, this item owns screen texts. Its architect may add a state and tells the foreman.
3. **Q3.** A computer knows only its own repos and its own local store. Form, list and CLI show that and never claim to be complete. No locked row for an unknown project.
4. **Q4.** Global expert becomes an expert of the ticked projects in one save, only on a person's click, id, assignments and chats kept. IF storage architect finds it unsafe, he asks the foreman before dropping it.
5. **Q5.** Remove is refused while one of the expert's projects can't be written, project named. Person can untick single projects instead.

## Changelog

- 2026-12-29: first draft.
- 2026-12-29: coordinator answers folded as D1 (R3.3) and D2 (R4.2).
- 2026-12-29: human ruling po_622f70b7c8 folded as H1: list B (R1.4, R1.11), form A (R2.1, R2.2, R5.9), AI help in Edit (R13, R10.6-R10.8, R12, NG4 gone), gate for the new pictures (R9).
- 2026-12-29: human ruling po_9d45f486f0 folded as H2 (R5.1, R5.9-R5.12, R6.2, R6.4, R6.5, R6.8, R8.2, R8.3, R8.5, R9.4, R12). R13: own-change rules, "may change" mark, own Undo rule and "shorter" check gone, former R13.7-R13.15 are now R13.5-R13.13, R13.17 is R13.14, R13.18 is R13.15.
- 2026-12-29: human ruling po_5a309651b8 folded as H3: projects by tick (R2, R3), "Commit to git" (R4, was copy), each expert once (R1), checkbox rows (R8.9, R8.10), pictures (R9), D1 and D2 gone, storage and CLI of places to it_4d170cf0e7 (NG1, R10.1). Former R10.5-R10.9 are now R10.2-R10.6. Approval reset.
- 2026-12-29: foreman answers msg_1825f7d5a349 folded: Q1 to Q5 (R1.9, R1.13, R1.14, R2.9, R3.8, R3.10, R4.2, R9.8, Constraints), Open questions gone.
- 2026-12-29: foreman msg_e504dac63491 folded: text saved so far stays in the repo (R4.5), `pernix expert copy` goes away (R10.6, R10.7, R12.1, NG1, NG8). Approval reset.
- 2026-12-29: human ruling po_5e34cb5184 folded as H4: no hints under the project rows, "i" icon with one static text (G2, R1.2, R1.9, R2.4, R2.9, R3.2-R3.5, R3.7, R3.9, R3.10, R4.3-R4.5, R4.7, R7.6 new, R8.2, R8.9, R8.10, R9.4). Approval reset.
