---
status: approved
createdAt: 2026-12-29T15:56:26Z
updatedAt: 2026-12-30T20:23:38Z
approvedAt: 2026-12-30T20:23:38Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: One expert in several projects

**Spec ID:** 2026-12-29-expert-projects

## Introduction

Item it_4d170cf0e7. One expert can belong to several projects. Each project has its own copy, and Pernix keeps the copies the same. For each project the person decides whether its copy is committed to git. This spec covers storage, sync, API and CLI. The form and the list are it_56b7d99f8d and are built on it.

Words used here:

- **Copy**: the expert as one project has it.
- **In git**: the copy is stored in the project's repo, on its Pernix branch. A project with several repos has it in each of them, as today (F2).
- **Local**: the copy is stored only on this computer, for that project.
- **Definition**: name, "Ask it about", instructions, agent, model and effort.
- **Person**: the human, or the foreman. Both have the same rights on experts today (F10).
- **Content**: the definition. An **edit** changes content only.
- **Place choice**: adding or removing a project, or switching its git choice. Only a person makes one.
- **Can be written**: this computer knows the project, and at least one of its repos is open, not read-only, and has readable project data (F6).

## Facts

Checked on this branch at aef9a6a56. The model check was made on another commit. Its point 8 ("All projects") is dropped.

- **F1.** An expert's id is the id of its add event. A project's state is built only from events that name that project. (`crates/pernix-rules/src/project.rs:36-59,160-166`)
- **F2.** Pernix writes a project event to every open repo of the project, and later adds what a repo lacks. It never crosses projects. (`crates/pernix-engine/src/project.rs:488-498,554-569,629-642`)
- **F3.** Events are ordered by time, then id. The time is this computer's clock, so an edit from a computer whose clock is behind can be saved and have no effect. (`crates/pernix-rules/src/project.rs:166`, `crates/pernix-engine/src/project.rs:690,732`)
- **F4.** An edit stores the whole definition. An edit that is later than a removal makes the expert live again. The edit command itself refuses a removed expert. (`crates/pernix-rules/src/project.rs:219-229,551-565,582-588`)
- **F5.** A name is unique per project, upper and lower case the same. Two computers can still add one name each. Then asking by that name is refused as ambiguous. (`crates/pernix-rules/src/project.rs:114-123,670-685`)
- **F6.** A write to an unknown project is refused. So is one to a project whose repos are closed, read-only or unreadable, with the reason. (`crates/pernix-engine/src/project.rs:512-552`)
- **F7.** Experts in a repo are lines in an append-only file. Two versions of the file merge by keeping every line of both. Old text therefore stays in the current file, not only in git history. (`crates/pernix-store/src/repo.rs:1285`, `crates/pernix-store/src/merge.rs:103-120`)
- **F8.** An unknown key in one line makes all project data of that repo unreadable, rulings included. (`crates/pernix-store/src/project.rs:27-30`, `crates/pernix-store/src/repo.rs:1262-1275`)
- **F9.** When push is on, Pernix pushes its whole branch to `origin`. (`crates/pernix-store/src/remote.rs:60-78`)
- **F10.** Only the human and the foreman add, edit or remove experts. The foreman needs no quote. (`crates/pernix-rules/src/project.rs:337-347`)
- **F11.** Global experts live in `settings.json` of one computer. (`crates/pernix-engine/src/settings.rs:264-290,424-441`)
- **F12.** An assigned expert is found by id: in the project, then among global experts here, else it shows "Only on <computer>". That computer is stored for global experts only. (`crates/pernix-engine/src/item_experts.rs:27-44`, `crates/pernix-model/src/expert_assign.rs:47-49`)
- **F13.** An item's assignment and chat records store the expert's name and agent unit. Chats also store questions and answers. These records are in the item's repo. (`docs/architecture/experts.md`, "Assigned experts" and "Components")

## Goals

- **G1.** One expert has one identity in every chosen project, and one edit changes all copies this computer can reach.
- **G2.** The person decides about git for each project, and is told truthfully what turning it off can not undo.
- **G3.** Two computers end with the same definition once they have the same data, whatever their clocks say.
- **G4.** Experts of today, and computers with an older pernixd, keep working without loss.

## Non-goals

- **NG1.** Form, list and their pictures: it_56b7d99f8d.
- **NG2.** Experts from other sources.
- **NG3.** Adding an expert by itself to a project that is added later. "Select all" belongs to the form.
- **NG4.** Joining two separate experts that have the same name.
- **NG5.** Deleting expert text from git history, from a repo's Pernix data or from other clones.
- **NG6.** Syncing local copies between computers by any way other than a project that is in git.

## Requirements

### Requirement 1: One expert, several projects

1. WHEN a person creates an expert THEN system SHALL take one or more projects, and give the expert the same id in each.
2. WHEN a person edits an expert THEN system SHALL apply the whole new definition to its copy in every project here that has it, in git or local.
3. WHEN an expert is read THEN system SHALL give it once, with all projects this computer knows it in.
4. IF content of its copies here differs THEN R1.3 SHALL give the newest definition, and name each project whose copy is behind.
5. WHEN one project needs a different version THEN the person SHALL be able to remove the expert there and create a separate one with the same name.
6. WHEN a project is added to Pernix later THEN system SHALL NOT add any expert to it.
7. WHEN any of this happens THEN the project history of each changed project SHALL show who did it and when. History of a local copy SHALL be shown on this computer only.
8. IF anyone but the human or the foreman tries to change an expert, its projects or its git choice THEN system SHALL refuse, as today (F10).

### Requirement 2: Commit to git, per project

1. System SHALL keep one git choice, on or off, for each project of an expert.
2. WHEN an expert is added to a project and no git choice is given THEN the choice SHALL be **off**. *(Foreman's proposal. The pictures of it_56b7d99f8d ask the human. This is the only criterion that sets the default.)*
3. The web form of today SHALL ask for git on explicitly, so that it saves as it does now until it_56b7d99f8d replaces it.
4. WHERE git is on, the copy SHALL be in the project's repo and reach other computers with it, as project experts do today.
5. WHERE a computer knows that git is off, it SHALL NOT write the definition, the git choice or any change of the copy to the project's repo, its Pernix branch or a push. It also SHALL NOT carry expert text that is already in one repo of the project into another repo of it. Only R2.6 and R3.5 are exceptions. IF this computer switched git off for the project, removed the expert from it or added it there with git off, and not all repos of the project can be read, THEN it SHALL write no text of the expert to the other repos until all can be read, or until a newer place choice puts the expert in git there. Limit: design L7.
6. WHEN a local expert is assigned to an item or asked about one THEN the item's records, which are in the repo, SHALL store what they store for a global expert today: name, agent unit, computer, questions and answers (F13). Pernix SHALL never store its instructions or "Ask it about" line there.
7. Local copies SHALL survive a restart of pernixd. IF one stored local copy can't be read THEN system SHALL keep it, serve all others and log the fault without its text.
8. Instructions of a local copy SHALL be visible to the human and the foreman only, as today.
9. WHEN an expert is added to a project with git off, git is switched off, or a local expert is assigned THEN CLI SHALL print this text: "The expert itself is stored only on this computer. When it is used on an item, its name, its agent, this computer's name, the questions and the answers are saved with the item in the repo of <project>." After git off, only the second sentence SHALL be printed, because older text is still in the repo (R3.6).

### Requirement 3: Switch git on and off later

1. WHEN git is switched on THEN system SHALL write the current definition to the project's repo. Earlier versions that were only local SHALL NOT be written.
2. WHEN git is switched on or off THEN id, chats and assignments SHALL stay. For other computers R9.7 and R9.8 hold.
3. WHEN git is switched on THEN CLI SHALL print this text: "Everyone who can read the repo of <project> can read this expert. You can turn this off later, but text that was committed can't be fully taken back."
4. WHEN git is switched off THEN the copy SHALL become local on this computer, with the current definition, and later edits SHALL NOT reach the repo. IF a save switches git off or removes a project, and also has an edit, THEN the edit SHALL be written only after that is done in every repo of these projects, and on this computer for a local copy that is removed. Else the edit SHALL be written nowhere.
5. WHEN git is switched off THEN system SHALL write to the repo only what other computers need to stop using the copy, and the name of this computer (R9.9), so that they can show where the expert is. That record SHALL NOT repeat the instructions or the "Ask it about" line.
6. WHEN git is switched off THEN CLI SHALL print this text: "New changes stay on this computer. The repo of <project> now names it: <computer>. The text saved so far stays in the repo, and everyone who can read the repo can still read it. Your other computers can no longer use this expert in <project>." The second sentence of R2.9 SHALL follow it. <computer> is Pernix's own name of this computer (R9.9).
7. WHEN an expert is removed from a project where git is on, or was on as far as this computer knows, THEN CLI SHALL print this text: "The expert is removed from <project>. Its saved text stays in the repo and in its git history."
8. No text of the product, in CLI, API or web, SHALL say or suggest that committed text is deleted, erased or gone. it_56b7d99f8d owns the screen texts for R3.3, R3.6 and R3.7.
9. IF the local copy can't be stored THEN switching off SHALL change nothing. The copy SHALL stay in git and the project SHALL be reported as `failed`, or the whole save refused as in R5.4.
10. The shown git choice SHALL follow the newest place choice for that project (R6.7), not an edit. IF git shows off, or the expert is removed, while its text is in the repo THEN API and CLI SHALL say that the text is there (R14.1). Exception: after the expert's last project here is removed (R4.6), only the output of the remove command SHALL say it (R3.7), and no list SHALL name the expert.
11. IF this computer has no valid Pernix name THEN switching git off SHALL be refused before anything is written, as `not-writable` (R12.3). The text SHALL name the setting to fix.

### Requirement 4: Add and remove a project

1. WHEN a person adds a project THEN the expert SHALL be live there with its current definition, also when it was removed there before. Earlier versions from other projects SHALL NOT be written to the new project's repo.
2. WHEN a person removes a project THEN the expert SHALL leave that project only. Copies in other projects SHALL stay. Removing a project where git is off SHALL write nothing to its repo.
3. WHEN an expert is removed from a project THEN its chats and assignments there SHALL stay readable, and assigned rows SHALL show "Removed from the project", as today.
4. System SHALL NOT carry a removal from one project to another, and SHALL NOT add an expert to a project while bringing copies up to date.
5. WHEN a person removes the whole expert THEN system SHALL remove it from every project this computer knows it in, kept copies of R5.8 included. CLI SHALL say that a project which is not on this computer keeps its copy, without naming one. IF a project that this computer does list can't be read, and the result does not already name it, THEN CLI SHALL also say, in one sentence that names all such projects, that their experts can't be read now and that the expert stays there if it is there (not with `--json`: design L13).
6. WHEN a remove command takes away an expert's last project here THEN it SHALL be gone from lists on this computer. Its chats and assignments SHALL stay readable.
7. IF a save (R12.1) would take away the expert's last project here THEN system SHALL refuse it before writing, and point to removing the expert.

### Requirement 5: A project that can't be written

1. IF a person adds or removes a project, or switches its git choice, and the project can't be written THEN system SHALL refuse the whole request before writing, and name the project and the reason (F6). This SHALL hold for local copies too. In a save with an edit, a git off or a removal in git needs every git repo of the project to be writable. IF this computer does not see an existing expert in git in a project it knows, THEN removing that project, switching git off or adding it with git off needs all its repos to be readable, with or without an edit. Else the save SHALL be refused in the same way, because a repo that can't be read may still have the expert in git. Whole removal follows R5.2 instead.
2. IF whole removal (R4.5) meets a project this computer knows that has the expert and can't be written THEN R5.1 SHALL apply. The person can remove the other projects one by one.
3. WHEN an expert is edited THEN each copy SHALL be handled by where it is stored:
   - in git, and the project can't be written: the copy gets the edit later, reported as `later` with the known reason.
   - local: the edit SHALL be saved on this computer and reported as `done`, also when the project's repo is read-only, closed or unreadable.
   - local, the edit changes the name, and the project's other names can't be read: the copy gets the edit later, as a whole, reported as `later` with that reason.
   - Exceptions: an edit that waits for a git off or a removal of the same save (R3.4), an edit of a copy held back by R2.5, which is `later`, and an edit whose text was saved nowhere, which is `failed` (R12.5).
4. IF no project of a save is `done`, and its edit, if it has one, was saved nowhere, THEN the save SHALL be refused as `nothing-saved`, with the reason for each project. It SHALL NOT be reported as saved. This SHALL hold for every kind of save: edit, adding, removing, git choice, whole removal.
5. WHEN a computer has a newer definition of an expert than one of its live copies, and can save it there, THEN system SHALL bring that copy up to date without a person's action. R2.5 holds.
6. R5.5 SHALL run after pernixd starts, after a repo opens, after data arrives by git and after the projects known to Orca change.
7. System SHALL NOT claim that all copies everywhere are up to date. It SHALL show only what is in this computer's own repos and its own local store. It SHALL NOT show a row or a guess for a project it does not know.
8. IF a project with a local copy is no longer known to this computer THEN system SHALL keep that copy, and show it with the project's name and that the project is not here. R5.3 holds for its edits. It SHALL work again when the project is back.

### Requirement 6: Two computers changed the same expert

1. WHEN two definitions of one expert meet THEN the newer one SHALL win as a whole, also when its project meanwhile removed the expert. Fields SHALL NOT be mixed.
2. An edit SHALL always count as newer than every definition of that expert this computer had when the edit was made. A place choice SHALL count as newer than every place choice this computer had for that project. Both SHALL hold also when its clock is behind.
3. The clock SHALL decide only between two edits, or between two place choices for one project, that did not know of each other. On equal times every computer SHALL choose the same one.
4. WHEN all copies have met THEN the result SHALL be the same whatever the order in which they arrived.
5. The definition that lost SHALL stay in the data of the project where it was saved, and that project's history SHALL still show the change.
6. Edits SHALL decide content, across all projects. Place choices for a project SHALL alone decide whether the expert is live there and whether it is in git. Neither SHALL decide the other.
7. WHEN a removal or git off in a project meets an edit that did not know of it THEN the place choice SHALL hold, whichever is newer. The edit SHALL NOT bring the expert back into the project, and SHALL NOT put it back in git. After git off, the local copy SHALL take the edit's content if it is newer.
8. IF two place choices for one project did not know of each other THEN the newer SHALL win. An expert that was removed SHALL be live again only through a person who adds the project again.
9. WHEN a computer that does not yet know of a removal or git off carries an edit into that project's repo THEN R6.7 SHALL hold as if the edit had been made there.
10. An edit of R6.7 or R6.9 may already have written the new text to the project's repo. System SHALL NOT claim otherwise: the history SHALL show the edit, and R3.10 SHALL hold for the text in the repo.
11. Bringing copies up to date SHALL NOT itself count as a newer change, nor as a place choice. It keeps author and time of the change it carries.

### Requirement 7: In git for one project, local for another

1. No copy SHALL be the fixed source. The newest content SHALL win, whether it was saved in a repo or locally.
2. WHEN an edit arrives by git for project A THEN system SHALL bring the local copy of project B on this computer up to date.
3. WHEN R7.2 updates a local copy THEN nothing about project B SHALL be written to any repo.
4. WHEN a local copy is edited here THEN the edit SHALL also reach the copies in git (R1.2), and through them other computers. R2.5 holds.
5. IF this computer has no project in git for this expert THEN edits from other computers can't reach its local copies. API and CLI SHALL show when and by whom each copy was last changed, so the person can see its age.
6. IF an arriving edit can't be saved in a local copy THEN the old copy SHALL stay usable, and system SHALL report the project as `later` with the reason, and try again as in R5.6.
7. IF a project has a local copy here, and another computer's place choice puts the same expert in git there, THEN the project SHALL show one expert, with git on and the newest content. R2.5 holds for writing it. An edit that arrives SHALL NOT do this (R6.7). A git off that is newer than the other computer's choice SHALL hold (R6.8). Adding the expert here with git off, without knowing that it is in git, SHALL NOT count as git off for the other computers: git shows on.

### Requirement 8: A name that is taken

1. IF a new name, a project being added, or the expert's newest name where git is switched on, meets another live expert of that name in one of the projects THEN system SHALL refuse the whole request before writing, and name every such project and the other expert with its id.
2. The check SHALL cover copies in git and local ones, upper and lower case the same. A global expert's name SHALL NOT count as taken, as today.
3. IF a definition arrives for a project where its name is taken THEN system SHALL keep that project's old copy as a whole, and report the project as `name-taken`.
4. WHEN the name is free again THEN R5.5 SHALL bring that copy up to date.
5. IF two live experts of one name meet in a project by sync THEN both SHALL be kept and shown, and asking by that name SHALL be refused as today (F5).
6. WHEN R8.5 happens THEN a person SHALL be able to choose either expert by its id, and rename it or remove it from that project.

### Requirement 9: What an item on another computer shows

1. IF an item's assigned expert is only local for that project on another computer THEN its row SHALL show "Only on <computer>", in API, CLI and web, as for global experts.
2. WHEN an expert is assigned THEN R9.1 SHALL work from the item's record alone, without a copy of the definition.
3. IF such an expert is asked on this computer THEN system SHALL refuse, name the computer that has it, and start nothing. The text SHALL say that git can be switched on for this project on that computer.
4. Start prompts on this computer SHALL NOT name such an expert.
5. Its past chats SHALL be readable in full and say from which computer they are.
6. IF the same expert is known here through another project THEN it SHALL still not be usable for this item's project until a person adds that project here. Its row SHALL follow R9.1.
7. WHEN git was switched off after an assignment THEN other computers SHALL show "Only on <computer>" where the computer is known from the records, else "Removed from the project". IF several computers switched it off without knowing of each other THEN one of them SHALL be named, here and in R9.3.
8. WHEN git is switched on and the copy arrives THEN the row SHALL work on this computer without a new assignment.
9. Computer names SHALL be Pernix's own machine names, never the hostname.

### Requirement 10: Experts of today

1. Project experts of today SHALL stay in git, with id, chats and assignments. No step by the person SHALL be needed. One exception: an expert that somebody removed, and that lives today only because of a later edit, SHALL count as removed (R6.7). A person can add it again.
2. Two experts of today with one name in two projects SHALL stay two experts.
3. Global experts of today SHALL keep working: ask, assign, list, show, edit and remove. A project expert of the same name still goes first.
4. System SHALL NOT move, copy or change a global expert by itself.
5. WHEN a person saves a global expert with one or more projects THEN one save SHALL make it an expert of those projects, each with its own git choice, together with any edit in that save. Id, chats and assignments SHALL stay, and the global expert SHALL end. It can't be turned back into a global one.
6. IF that save fails in one project THEN the global expert SHALL stay until every chosen project has its copy. Names SHALL be checked first (R8.1).
7. WHEN R10.5 happens THEN CLI SHALL say that projects which were not chosen can no longer use it.
8. IF a request asks for a new global expert THEN system SHALL refuse and point to choosing projects. The present web form SHALL be exempt until it_56b7d99f8d replaces it.
9. `pernix expert copy` SHALL keep making a separate expert in one project with git **on**, as today, until it_56b7d99f8d decides about it. It SHALL ask for git on explicitly, as R2.3 does, and print the text of R3.3.

### Requirement 11: An older pernixd

1. System SHALL NOT write anything to a repo that makes project data unreadable for an older pernixd that can read it now (F8).
2. An older pernixd SHALL see a copy in git as a normal expert of that project, and SHALL NOT see local copies. IF two computers added the expert to one project without knowing of each other THEN it may show an older text, or the expert as removed.
3. WHEN an older pernixd edits a copy THEN a newer one that gets the edit SHALL bring the other live copies up to date. R6.7 SHALL hold for that edit too.
4. WHEN an older pernixd removes a copy THEN it SHALL count as a place choice for that project only.
5. WHEN git is switched off for a project, or the expert is removed there, THEN an older pernixd SHALL show it as removed there. IF an edit that did not know of it is newer THEN an older pernixd may still show the expert there. Newer ones SHALL NOT.
6. IF this computer goes back to an older pernixd THEN local copies SHALL stay stored, and be there again after the next upgrade.
7. R6.2 can't be promised for an edit or removal made with an older pernixd: with a clock that is behind, it can still lose, as today (F3).

### Requirement 12: Requests, failures and results

1. One save SHALL be able to edit an expert, add projects, remove projects and set git choices together.
2. A save SHALL carry only what the person changed. Projects and git choices it does not name SHALL stay as they are at that moment, so a change made elsewhere meanwhile is not undone. A field it does not name SHALL keep its newest text.
3. System SHALL check rights, fields, names and whether projects can be written, for the whole save before the first write. A refusal SHALL carry a stable code, every project concerned and the reason:
   - `name-taken`: the name is taken in a project (R8.1).
   - `not-writable`: a project that is added, removed or gets another git choice can't be written, or not all its repos can be read where R5.1 needs it, or git is switched off and this computer has no valid Pernix name (R3.11).
   - `no-project`: a new expert names no project, or a save would take away the last one (R4.7).
   - `nothing-saved`: no project is done and no edit was saved, whatever the save changes (R5.4). This one can also come after the first try to write.
   - `no-new-global`: a new global expert was asked for (R10.8).
   - `not-in-project`: a git choice was sent for a project the expert is no longer in. The save SHALL NOT add it there again. For git off, the check of R5.1 goes first.
4. Adding a project that already has the expert, or removing one that no longer has it, SHALL count as done and change nothing, but only after the check of R5.1. Exception: while R2.5 holds text back, a place choice SHALL be written even if it seems to change nothing.
5. WHEN a save was started and is not refused by R5.4 THEN the answer SHALL give one result for each project, with a stable code, the project and, unless done, the reason:
   - `done`. A git off or a removal that is done also carries a reason when the edit waits for it. So does a whole removal that is done but saw only a local copy, while a repo of the project could not be read: the expert may still be in git there.
   - `later`: an edit that Pernix will finish by itself (R5.5).
   - `failed`: adding, removing or a git choice that was not done, or an edit whose text was saved nowhere, for example because a git off or a removal of the same save failed. It says what the person can do. Pernix does not finish it by itself.
6. IF any project in the answer of R12.5 is `later` or `failed`, or the edit was not saved, THEN the answer SHALL say as a whole that the save reached only some projects or was saved only in part. It SHALL NOT look like a plain success. IF the edit was not saved THEN the answer SHALL say so in one plain sentence.
7. IF a write fails part way THEN projects that are done SHALL stay done. System SHALL still try the remaining projects, except changes that carry the edit while a git off or a removal of the same save is not done (R3.4).
8. WHEN the same request is sent again with the same key THEN system SHALL finish only what is missing, and create no second expert or second change. Exception: IF its edit is still missing, and a newer place choice has put a project that this save switched off or removed in git again, THEN system SHALL refuse with `idempotency-conflict` and write nothing. A project where nothing had to change keeps no trace of the save: a repeat checks it again, and can be refused until its repo can be read (design L14). A save that changed nothing at all counts as new when it is sent again (design L11). IF the expert was named by its name THEN the repeat of a save of R12.6 needs its id instead, and CLI SHALL print that id.
9. IF pernixd stops part way THEN after its restart every project SHALL hold its old state, its new state, or, when the save also had an edit, git off with the old text, and R12.8 SHALL work. A copy SHALL NOT be lost while its git choice changes.
10. WHEN a project has several repos and not all got the change THEN its result SHALL say how many did, as today.
11. The CLI SHALL print each project's result. It SHALL exit 0 only when all are done and the edit, if there is one, was saved. It SHALL use an own exit code for an answer of R12.6. `nothing-saved` SHALL exit 18.
12. WHEN an expert is read THEN each of its projects SHALL carry a stable state code, the project and, unless in step, the reason:
   - `in-step`: the copy has the newest definition this computer knows.
   - `later`: the copy is behind and gets the change later.
   - `name-taken`: the copy is behind because its name is taken there (R8.3).
13. Each reason given with `not-writable`, `nothing-saved`, `done`, `later`, `failed` or `name-taken`, or for a project that can't be written (R14.2), SHALL have a stable code beside its text. The codes are in design D6.

### Requirement 13: CLI

1. `pernix expert` SHALL be able to do everything in R1 to R12 that a person can do: create in several projects, edit, add and remove projects, set git for each project, remove the whole expert, turn a global expert into one of chosen projects.
2. `list` and `show` SHALL give each expert once with its id, its projects, the git choice of each, and its state with the reason (R12.12), in plain words.
3. `--json` SHALL give the same data and the codes and results of R12.
4. WHEN a name is given with a project THEN it SHALL mean the expert of that name in that project. An id SHALL be accepted wherever a name is.
5. WHEN `edit` is run for one project THEN it SHALL still change all copies, and the output SHALL name every project.
6. WHEN `rm` is run with a project THEN it SHALL remove that project only. Removing the whole expert SHALL need its own explicit choice.
7. Texts of R2.9, R3 and R4.5 SHALL be printed with the result, and stand in the help of the command that causes them.

### Requirement 14: What it_56b7d99f8d gets from the API

The form and the list can be built without another storage change when the API gives these:

1. All experts in one read: id, definition, "Added by", projects, git choice and state of each project (R12.12), whether its text is in the repo as far as this computer knows, also after git off or removal, last change of each copy, and global experts marked as such. The same read lists the projects whose experts can't be read, each with its reason code (R12.13).
2. All projects the form can offer. A project that can't be written carries its reason with its code (R12.13), so the form can disable it.
3. One save as in R12.1, also for a global expert (R10.5).
4. Results, refusals, states and reasons with the codes of R12. This item owns the codes and the CLI texts, it_56b7d99f8d owns the screen texts.
5. The default git choice (R2.2), so that the form does not hold its own.
6. For each project with git off, a stable fact that item records still go to its repo, and which data they hold (R2.6), so the form can say it next to the choice.
7. An event when experts, copies or git choices change, so that an open list updates without reload.

Instructions SHALL be in these answers for the human and the foreman only.

## Constraints

- Everything a person can do SHALL work through both CLI and API (ruling pe_968f6dbfa7).
- No UI text that exposes internal switch state (ruling pe_8457194c34).
- No more tests than necessary (ruling pe_1ddfadf6eb).
- Any screen text that has to change with this item stays inside today's layout. New pictures belong to it_56b7d99f8d.
- A project is known by its Orca name, as today. Renaming a project in Orca leaves its experts under the old name, local ones too.

### Rules for this repo

- Use the real `pernix` CLI only for this item's own board commands. Build, reproduce and test with a scratch data dir, a scratch repo and the repo's fakes only: never the real orca, claude, agy or opencode from code under test.
- Never stop, restart or reconfigure the installed pernixd or its login service, and never write to its data dir, `~/.local/bin` or `~/Library/LaunchAgents`. Never run `gh auth`. Never bind a non-loopback address.
- Cargo: `CARGO_TARGET_DIR` in scratch. pnpm only: export `pnpm_config_store_dir` and `pnpm_config_cache_dir` into scratch and `pnpm_config_verify_deps_before_run=false`; check that `pnpm store path` prints scratch.
- Headless checks only: no browser-extension, desktop or computer-use tools. No command that raises an OS permission dialog.
- Quoted heredocs only (`<<'EOF'`). Delete scratch by literal absolute path, no globs.
- No co-author lines. No force push, rebase, tag or release change. Do not rerun CI: tell the foreman which job needs it.
- No test that depends on wall-clock time, sleeps or fixed timeouts.
- Verify: `cargo test --workspace --all-features --no-fail-fast`, `cargo fmt --check`, all CI clippy lines; web tests and typecheck when web files change.
- The PR body shows: the defect reproduced on unfixed code by hand with its output, the cause (file:line), the fix, the same steps passing after it, the test that was red before, and what is unverified.
- Before the final report: delete your scratch, target and temp dirs and any extra worktree or branch you made.

### Load

This Mac is shared: heavy commands under `nice -n 15`, at most 4 jobs, one at a time, vitest and Playwright with 2 workers. The full workspace suite runs in CI. At most 2 live workers. Never end a turn on a background run alone, and never with own work open and nothing to wake you.

## Rulings

Foreman, msg_85f60a203222 (1-5) and msg_a7ee05191600 (6-8). Human: 9. Foreman again: 10. In 1-4 the codes in brackets are the questions of it_56b7d99f8d.

1. **States and refusals (Q2).** Per project a stable code, the project and a reason. A save that reached only some projects is no plain success (R12). The architect may add a state and tells the coordinator.
2. **What a computer knows (Q3).** Only its own repos and its own local store. No claim to be complete, no row for an unknown project (R5.7).
3. **Global experts (Q4).** One save on a person's click, with id, assignments and chats kept (R10.5). If the architect finds this unsafe, he asks before dropping it.
4. **Removing an expert (Q5).** Refused while one of its projects can't be written, with its name. Single projects can be removed instead (R5.2).
5. **A save carries only changes** (R3.6 of it_56b7d99f8d): R12.2.
6. **A place choice wins over an edit that did not know of it.** An edit never brings an expert back into a project and never puts it back in git. Ticking the project again does. "The newer change wins" holds for content, and between two choices about one project (R6.6-R6.8).
7. **The same for an edit that a third computer carries** into the project (R6.9).
8. **Architect's duty for 6 and 7.** Find a way inside the line format an older pernixd can read (R11.1). IF there is no safe way, report to the foreman before falling back to "the newer change wins" for places too.
9. **The human decided two points**, th_938354be7d (po_2d63b9e204): "yes to both". The chats stay in the item, with a clear note next to the checkbox (R2.6, R2.9, R14.6; the note is the form's, it_56b7d99f8d). The command line stops creating experts for "all projects on this computer" (R10.8).
10. **When a text may go into a repo** (msg_e96f3878bd54, msg_730cec8dd991, msg_b9fc9d9a7b4f): a repo of a project gets a text only when nothing this computer knows says that it does not belong there (R2.5, R3.4). Rare cases found later become known limits in the design.

## Changelog

- 2026-12-29: first draft, with the foreman's decisions of msg_85f60a203222.
- 2026-12-29: foreman's answers msg_a7ee05191600 folded (place choices win over unaware edits, two points wait for the human), local copies when a repo can't be written (R5.3), refusal codes, git choice of `copy`, Open questions removed.
- 2026-12-29: human's "yes to both" (ruling 9), and foreman's answers msg_f3b4d1223b9c, msg_49573eacb3da, msg_9633cf25b17c, msg_598788b6a80d: git off text and computer name (R3.5, R3.6, R3.11), `nothing-saved` for every kind of change (R3.9, R5.4, R12.3, R12.5, R12.6, R12.11), last project removed (R3.10, R6.10), reason codes (R12.13, R14.1, R14.2, R14.4), limits L2 and L5 (R9.7, R11.2).
- 2026-12-29: ruling 10: text held back while a repo can't be read (R2.5, R5.5, R7.4, R7.7, R12.4), git off and removal go before an edit of the same save (R3.4, R5.1, R5.3, R12.5-R12.9), R3.9, R5.4, R12.3, R12.11 and R12.13 fitted to it.
- 2026-12-30: R4.5: a whole removal names the listed projects that can't be read (foreman, msg_fbdab0b53ca0).
- 2026-12-30: code review round 1, F1 and F2: no `done` for a project whose repo can't be read and may still have the expert in git (R5.1, R12.3, R12.4).
- 2026-12-30: code review round 2: git on refused for a taken name, with the other expert's id (R8.1), reason on a done whole removal (R12.5), limits of a repeat and the id it needs (R12.8).
