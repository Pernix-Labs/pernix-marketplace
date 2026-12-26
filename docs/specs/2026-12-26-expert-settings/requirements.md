---
status: approved
createdAt: 2026-12-26T00:10:00Z
updatedAt: 2026-12-26T00:54:18Z
approvedAt: 2026-12-26T00:55:14Z
---

# Requirements: Create and edit experts in Settings, with an AI prompt box

**Spec ID:** 2026-12-26-expert-settings

## Introduction

Item it_ca183094ec. Experts exist in CLI and engine only. This spec adds Settings group, New/Edit form, prompt box, missing CLI parts. Base: approved [experts design](../2026-12-24-experts/design.md) Screens 1, 2, Appendix B texts, D7a, D13. Not designed again.

## Facts

- **F1.** `add-expert`, `edit-expert`, `rm-expert` and `experts` in `GET /api/project` merged. Human or foreman only. (`crates/pernix-rules/src/project.rs:336-342`)
- **F2.** `edit-expert` accepts new `name`. CLI `expert edit` always sends `name: None`: no rename. (`crates/pernix-cli/src/expert.rs`, `edit`)
- **F3.** `expert list` text marks agent not installed only. `list --json` and `show` carry no availability. (`crates/pernix-cli/src/expert.rs`, `list`, `show`)
- **F4.** Sign-in checked only at `ask`, by CLI: `claude auth status --json`. (`crates/pernix-cli/src/expert_ask.rs:1206-1213`)
- **F5.** `ExpertView.by`, `at`, `reason` belong to last add or edit, not to creation. Approved row text says "Added by". `expert-added` event in project history holds creator and reason. (`web/src/api/ExpertView.ts`, `crates/pernix-engine/src/project.rs:930-948`)
- **F6.** Expert agents: `claude` only. (`crates/pernix-model/src/expert.rs`, `EXPERT_AGENTS`)
- **F7.** No `expert draft` command or draft route exists. Service PATH captures `orca`, `git`, `gh`, not `claude`. (`crates/pernix-svc/src/capture.rs:10`)
- **F8.** Headless `claude -p` with tools off, in empty folder, returned schema-shaped data by hand. (experts design A.1)

## Goals

- **G1.** Person sees, creates, edits, removes project experts in Settings, desktop and phone.
- **G2.** Prompt box fills form. Only person's save stores anything.
- **G3.** Expert that can't run shows why.
- **G4.** CLI does all of it.

## Non-goals

- **NG1.** Experts for all projects, "All projects on this computer" option: it_987ccdc321.
- **NG2.** Assigning: it_6ecb454421. Other expert agents: it_4dffe2cdb3.
- **NG3.** Setting for prompt box agent: it_0554371ed7.

## Requirements

### Requirement 1: Experts group in Settings

1. WHEN person opens Settings THEN UI SHALL show Experts group for a chosen project, on desktop and phone.
2. WHEN project has experts THEN each row SHALL show name, agent, model, creator as "Added by", and creator's reason if any (Q3).
3. WHEN project has none THEN UI SHALL show approved empty text.
4. WHEN experts change elsewhere THEN open group SHALL update without reload.
5. IF experts can't load THEN UI SHALL say so and offer Retry.
6. IF person can't write (read-only or offline) THEN New expert, Edit, Remove SHALL be disabled with reason.
7. WHEN expert is edited THEN row SHALL keep creator and creation reason. Edit shows in project History as today. System SHALL store nothing new for this if existing `expert-added` event suffices (F5).

### Requirement 2: Create, edit, remove by hand

1. WHEN person saves New expert THEN system SHALL store name, "Ask it about", instructions, agent, model, effort.
2. WHEN person opens Edit THEN form SHALL hold current values of every field, name included.
3. IF a field is refused THEN UI SHALL show reason at that field and keep all input.
4. WHEN person clicks Remove THEN UI SHALL ask with approved text first. Past chats stay.
5. IF person closes a form with unsaved input THEN UI SHALL ask before dropping it.
6. Form SHALL offer only agents an expert can run on (F6). Agent logo shows in field and list.
7. Form SHALL work in full without prompt box, whatever state its agent is in.

### Requirement 3: Prompt box

1. WHEN person opens New expert THEN UI SHALL show prompt box above fields. Edit expert SHALL NOT have it (Q2).
2. WHEN person clicks Fill in THEN pernixd on the computer serving the page SHALL run `claude` in background: no terminal, no Orca tab.
3. Run SHALL read only the typed prompt and Pernix's fixed instructions. No tools, repo, item or project data. Working folder is empty and deleted after.
4. WHILE run is open UI SHALL show "Filling in…", keep fields usable, and offer a way to stop.
5. WHEN run succeeds THEN UI SHALL write each of name, "Ask it about", instructions, agent, model, effort that is empty or still holds, unchanged, what last Fill in wrote (Q1). Every field stays editable.
6. System SHALL NOT store expert or prompt from a run. Only Create expert saves.
7. WHEN person stops run, or closes form THEN system SHALL end agent process and everything it started, and drop its result.
8. IF browser disappears (tab closed, connection lost) THEN system SHALL end run too.
9. IF pernixd stops THEN no run SHALL stay behind.
10. IF run fails THEN UI SHALL show approved text for its cause (claude missing, signed out, bad reply, other run open), keep prompt, leave fields as they were, allow retry.
11. System SHALL allow one run at a time per computer.
12. Only human's web session, human's CLI and foreman SHALL start a run.
13. System SHALL NOT end a run by clock.
14. Field that person typed in or changed SHALL stay as is, also when changed while run is open.
15. IF no field may change THEN UI SHALL write nothing and say so in one short line.

### Requirement 4: Can't run

1. IF expert's agent is not installed THEN row SHALL say "Can't run" and name agent.
2. IF expert's agent is signed out THEN row SHALL say "Can't run" and that it is signed out.
3. IF state can't be read THEN UI SHALL NOT claim expert can't run.
4. Expert that can't run SHALL stay editable and removable.
5. WHEN agent is back THEN row SHALL lose the mark without a pernixd restart.

### Requirement 5: What CLI still misses

1. `pernix expert edit` SHALL rename an expert (F2).
2. `pernix expert draft "<prompt>"` SHALL return name, "Ask it about", instructions, agent, model, effort as text or `--json`, and save nothing. Ctrl-C ends run.
3. `expert list` and `show`, text and `--json`, SHALL give availability and reason of R4 (F3).
4. `add`, `rm` and other flags stay as merged.

### Requirement 6: Leftovers of #270

1. Doc comment of `Consults::closed` SHALL stand above `closed`, not `seal` (R3-1).
2. Shared `Dialog` and `BottomSheet` SHALL offer content height and initial focus options. Expert chat dialog SHALL use them, with no `:has(.px-xc__talk)` and no document-wide Close query (ABS-4).
3. Expert chat dialog SHALL look and focus as before.

## Constraints

- Instructions visible to human and foreman only (D7a).
- Texts: Appendix B, plain words for an 18-year-old. New text only where a requirement needs one.
- Changed screen: new pictures go to human (light, dark, phone).
- Existing accessibility checks cover new screens.
- Tests use fakes and scratch dirs, never real `claude`. No wall-clock tests.
- Stay out of `FlagChip`, `Card`, `Notice`, `Header`, `text/flags.ts` (it_f17ac7dd39).

## Rulings

Foreman, msg_69450d8a32d9.

1. **Q1.** Fill in writes only empty fields and fields unchanged since last Fill in. Nobody loses text, retry works, no question needed.
2. **Q2.** Prompt box in New expert only: experts R13.1 and approved screen 2.
3. **Q3.** Row keeps creator, "Added by": approved text of screen 1.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: foreman answers folded: Q1 (R3.5, R3.14, R3.15), Q2 (R3.1), Q3 (R1.2, R1.7).
