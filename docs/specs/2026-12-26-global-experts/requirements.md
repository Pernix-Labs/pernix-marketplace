---
status: approved
createdAt: 2026-12-26T05:41:14Z
updatedAt: 2026-12-26T05:42:59Z
approvedAt: 2026-12-26T05:42:59Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Experts for all projects on this computer

**Spec ID:** 2026-12-26-global-experts

## Introduction

Item it_987ccdc321. Experts belong to one project today. This spec adds **global experts**: made once, usable in every project on this computer, never synced. Base: approved [experts design](../2026-12-24-experts/design.md) D4, D7a, Appendix B, and [expert-settings design](../2026-12-26-expert-settings/design.md). Not designed again.

## Facts

- **F1.** Settings live in `<data>/settings.json`, machine-local, never committed. `roleAgents` there keeps every change with author, time, quote. No `experts` key. (`crates/pernix-engine/src/settings.rs:1-4`)
- **F2.** Consultation lines already know `ExpertRef::Global`, with no id. Every `started` line stores name, agent unit and machine. (`crates/pernix-model/src/consult.rs:21-26,87-101`)
- **F3.** `consult::check` refuses every `started` of a global expert. (`crates/pernix-rules/src/consult.rs:48-56`)
- **F4.** Lookup by name reads one project's experts only, in CLI and pernixd. (`crates/pernix-cli/src/expert.rs:94-124`, `crates/pernix-engine/src/project.rs:1018-1029`)
- **F5.** `ConsultSessionView` carries `expertName` and `machine`, not whether expert is global. Chat dialog shows no computer. (`web/src/api/ConsultSessionView.ts`, `web/src/item/ExpertChats.tsx:208-214`)
- **F6.** "Applies to" in Settings > Experts lists projects only, first one chosen. Without a project the group has no New expert button. (`web/src/system/Experts.tsx`)
- **F7.** Machine name is git config `pernix.machine`, one per data clone, default `mac-7f3a` style, never the hostname. A rename leaves old records unchanged. (`docs/architecture/store.md`, "Machine name")
- **F8.** Global role agent set by foreman needs human's quote. Project expert added by foreman needs none. (`crates/pernix-engine/src/core.rs:3030-3032`, `crates/pernix-rules/src/project.rs:336-342`)
- **F9.** Approved texts exist for scope option, "Only on mac-7f3a", "Expert from mac-7f3a", refused ask, `--global`. No approved text for copying in the UI. (experts design, Appendix B)

## Goals

- **G1.** Human or foreman makes one expert, agents of every project on this computer can ask it.
- **G2.** Project expert wins on a name clash, everywhere the same way.
- **G3.** Other computers read its past chats in full and see where it exists.
- **G4.** Global expert becomes a project expert by copy, in UI and CLI.

## Non-goals

- **NG1.** Syncing global experts between computers. Copy into a project is the way.
- **NG2.** Copying a project expert to global, or keeping copy and original in step.
- **NG3.** Assignment, assignment record, Experts panel, start prompt, assigning a global expert, "Only on <computer>" mark on an assigned row: it_6ecb454421.
- **NG4.** Prompt box changes: it_0554371ed7. Other expert agents: it_4dffe2cdb3.

## Requirements

### Requirement 1: Make and change a global expert

1. WHEN human or foreman saves an expert for all projects on this computer THEN system SHALL store it in this computer's global settings, with same fields and field rules as a project expert.
2. System SHALL NOT write a global expert's definition into any project or repo, except by copy (R5).
3. WHEN a global expert is added, edited or removed THEN system SHALL keep who, when and reason if given. Foreman needs no quote (Q1).
4. IF another global expert has the name, case-insensitive THEN system SHALL refuse and name the reason. Same name in a project SHALL NOT block.
5. IF anyone but human or foreman tries to write THEN system SHALL refuse with approved text.
6. WHEN pernixd restarts THEN global experts SHALL remain.
7. IF one stored entry can't be read THEN system SHALL keep serving other experts and settings, and SHALL NOT delete that entry on a later save.
8. WHEN a global expert is edited THEN change SHALL apply to later chats only. WHEN removed THEN new asks stop and past chats stay.

### Requirement 2: Settings

1. "Applies to" SHALL offer "All projects on this computer" beside the projects, on desktop and phone.
2. WHEN it is chosen THEN group SHALL show global experts with same rows, empty text, "Can't run" mark, load error, Edit and Remove as for a project.
3. WHEN New expert is saved THEN expert SHALL belong to what "Applies to" shows. Form SHALL tell which that is.
4. IF there is no project THEN global experts SHALL still be usable in Settings (F6).
5. WHEN global experts change elsewhere THEN open group SHALL update without reload.
6. Prompt box SHALL look and work as today.

### Requirement 3: Who wins

1. WHEN an agent asks by name THEN system SHALL take the live project expert of the item's project, else the global expert on this computer.
2. WHEN project expert is removed or renamed THEN global expert with that name SHALL be found again.
3. IF two project experts share the name THEN system SHALL refuse as today, never fall back to global.
4. `ask`, `list`, `show`, chat record and every other lookup SHALL use this one shared lookup: project first, then global. Its result SHALL tell project, global here, or only on another computer (which one), so it_6ecb454421 builds on it (Q2).
5. WHEN `expert list` runs for a project THEN it SHALL list project and global experts, each name once, the winner only.
6. WHEN `expert show` finds both THEN it SHALL show the project's one and say "Two experts are named <name>. This project's one is used."
7. WHEN a chat goes on THEN same expert as before SHALL answer. IF its name now means another expert THEN system SHALL refuse and tell the agent to start a new chat.

### Requirement 4: On another computer

1. WHEN a global expert is asked THEN record SHALL say that it is global and on which computer it exists.
2. WHEN item is opened on another computer THEN its chats SHALL be readable in full, in UI and `expert log`, without the expert's definition.
3. WHERE chat's expert is global and from another computer, chat dialog SHALL say "Expert from <computer>". `expert log` SHALL name it too.
4. IF an agent asks, or continues a chat with, a global expert that this item's record shows only on another computer THEN system SHALL refuse with approved text naming that computer and copy command, and start nothing.
5. IF a project or global expert here has that name THEN a new ask SHALL use it (R3.1).
6. WHEN `expert list --item` runs THEN global experts known from the item's record but not here SHALL show as "(only on <computer>)", unless R3.1 finds that name here. `expert show` SHALL say the same for such an expert and give what the record holds, never instructions. `--json` of both SHALL carry the computer.
7. Computer name SHALL be Pernix's own machine name (F7), never the hostname.
8. Chats of project experts SHALL look as today.

### Requirement 5: Copy into a project

1. WHEN human or foreman copies a global expert into a project THEN system SHALL add a project expert with same name, "Ask it about", instructions, agent, model, effort.
2. UI SHALL offer copy on a global expert's row, on desktop and phone, and let person choose the project.
3. CLI SHALL offer `pernix expert copy <name> --project [<key>]`. Without key it takes the project of current directory.
4. WHEN copied THEN original SHALL stay, and copy SHALL be independent: later changes to one don't touch the other.
5. IF project already has an expert with that name THEN system SHALL refuse, name the reason, change nothing.
6. IF expert is not on this computer THEN copy SHALL be refused. Text names the computer when known.
7. WHEN copied THEN project history SHALL show who added it and when, as for any project expert.
8. Before UI copies, it SHALL say in one short line that the copy syncs with the project.

### Requirement 6: Rights and CLI

1. Instructions of a global expert SHALL be visible to human and foreman only, in every answer and stream (D7a). Expert start gets them as today.
2. `expert add`, `edit`, `rm`, `list`, `show` SHALL take `--global`, for global experts only. `--global` with `--project` SHALL be refused.
3. Without `--global`, `add`, `edit`, `rm` SHALL change project experts only, as today. IF name exists only as global THEN refusal SHALL name `--global`.
4. `list` and `show`, text and `--json`, SHALL tell whether an expert is global.

## Constraints

- Texts: Appendix B where it has one. New text only where needed (copy, form scope, chat refusal), plain words for an 18-year-old.
- Changed screens: new pictures with design submit (desktop light, dark, phone).
- Existing accessibility checks cover changed screens.
- Tests use fakes and scratch dirs. No wall-clock tests. One test per defect.
- This item merges before it_6ecb454421, board holds that one back (Q2). On the item page this item changes chat dialog label only (R4.3).
- Design SHALL give shape of lookup result (R3.4), for it_6ecb454421 to use once approved.

## Rulings

Foreman, msg_f76148586500.

1. **Q1.** No quote for foreman's global experts, author and optional reason as for project experts: human ruled they can be used at once. D4 "author and quote" becomes "author and reason".
2. **Q2.** This item merges first: shared lookup, chat dialog label, `list` and `show` of an expert only on another computer. it_6ecb454421 builds assigned-row mark and assigning on top.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: foreman answers folded: Q1 (R1.3), Q2 (R3.4, R4.6, NG3, Constraints).
