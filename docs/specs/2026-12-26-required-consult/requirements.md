---
status: approved
createdAt: 2026-12-26T20:34:04Z
updatedAt: 2026-12-26T20:35:47Z
approvedAt: 2026-12-26T20:35:47Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Requirements: Required consultation of an expert

**Spec ID:** 2026-12-26-required-consult

## Introduction

Item it_1398ec9ec3. An expert can be assigned to an item, but nothing says that it must be asked. This spec adds a Required mark on an assignment, and a note on the item when a doc of that part is submitted without an answer from that expert. The note never blocks approval. Base: approved [experts design](../2026-12-24-experts/design.md) HQ2 (O2), Screens 3 and 4, Appendix B texts, and [expert-assign](../2026-12-26-expert-assign/requirements.md). Not designed again.

## Facts

- **F1.** An assignment line holds expert and part, no required mark. (`crates/pernix-model/src/expert_assign.rs:32-81`)
- **F2.** One expert has at most one assignment per item, for the whole item or one doc part. (`crates/pernix-rules/src/expert_assign.rs`, `fold`, `parts_of`)
- **F3.** Start line for every assigned expert says "Ask it when it can help." (`crates/pernix-engine/src/prompt.rs:10-33`)
- **F4.** A chat record holds expert, asker, question and outcome (answered or failed), not the item part. (`crates/pernix-model/src/consult.rs`, `ConsultLine`)
- **F5.** Panel's asked count counts every question sent, also one without an answer. (`crates/pernix-engine/src/item_experts.rs:165`, `asked`)
- **F6.** A submitted doc raises a flag for its approver: foreman if the doc is in Auto Approve, else human. (`crates/pernix-rules/src/flags.rs`, "Doc approvals")
- **F7.** An item shows one flag per kind. Between equals the older wins, a tie keeps the first. (`crates/pernix-model/src/flag.rs`, `FlagSet::insert`) So the HQ2 idea, a second `WaitingForeman` flag raised at submit, can be hidden by the doc's own approval flag.
- **F8.** An approval records who, how, quote, time and doc version. (`crates/pernix-model/src/docs.rs:105`)
- **F9.** Foreman learns of a submitted doc from a watch line `<doc> submitted`, then approves by CLI. (`crates/pernix-engine/src/kind.rs:108`)

## Goals

- **G1.** Person or foreman marks an assignment as required: desktop, phone, CLI.
- **G2.** Nobody approves a doc without being able to see that a required expert gave no answer.
- **G3.** Item's History tells later that a doc was approved that way.

## Non-goals

- **NG1.** Blocking submit or approval (HQ2, O3 rejected).
- **NG2.** Judging whether the question or answer was good, or whether the doc quotes it.
- **NG3.** Required for suggestions or by default. Only a person or foreman sets it.
- **NG4.** New page.
- **NG5.** Expert form, how an expert starts or is asked: it_4dffe2cdb3. How agents, handles and agent pickers look: it_e72ec900de.

## Terms

- **Required expert of a doc:** expert whose assignment is marked required and whose part is that doc or the whole item (Q2).
- **Missing:** a required expert with no answered question on this item (Q1).

## Requirements

### Requirement 1: Mark as required

1. WHEN person or foreman assigns an expert THEN they SHALL be able to mark it required. Default SHALL be not required.
2. WHEN person or foreman changes an assignment THEN they SHALL be able to set or clear the mark. A change of only expert or part SHALL keep the mark.
3. IF any other agent tries to set or clear the mark THEN system SHALL refuse, as for assigning.
4. Assign and Change dialog SHALL show the approved Required switch with a help text that fits the chosen part.
5. WHEN an assignment is required THEN its row in the Experts panel SHALL show the approved tag "Required".
6. CLI SHALL set and clear the mark on assign and change. `pernix expert list --item` SHALL show it, in text and `--json`.
7. WHEN the mark is set or cleared THEN item History SHALL show it with who and when.
8. Assignments made before this version SHALL count as not required.

### Requirement 2: Tell the agent

1. WHEN an agent starts on a part with a required expert THEN its start line SHALL be the approved text "You must ask it at least once." in place of "Ask it when it can help."
2. This SHALL hold for every start that carries expert lines today. IF the expert is assigned to the whole item THEN the line SHALL say so.
3. Start lines of experts that are not required SHALL stay as today.

### Requirement 3: Show what is missing before approval

1. WHILE a doc waits for approval and a required expert of it is missing THEN item SHALL show a note that names the doc and each missing expert.
2. The note SHALL be visible on the item page, on desktop and phone, without opening History or the Experts panel.
3. The note SHALL also be visible where the person approves the doc, before the approval is sent.
4. The doc's own approval flag SHALL stay visible beside the note. Neither SHALL hide the other (F7).
5. WHEN coordinator submits a doc and an expert is missing THEN submit SHALL succeed, and its output SHALL name each missing expert and the command to ask it.
6. WHEN such a doc is submitted THEN the foreman's watch line for it SHALL say that a required expert was not asked.
7. `pernix item show --json` SHALL give doc and missing experts, so foreman and coordinator read the same as the person sees.
8. WHEN the missing expert answers, is unassigned or is no longer required THEN the note SHALL go away without reload. WHEN a mark is set while the doc waits THEN the note SHALL appear the same way.
9. IF a question was sent but has no answer THEN the note SHALL stay, and its text SHALL be true in that case too.
10. IF the missing expert can't be asked here (removed, only on another computer, can't run) THEN the note SHALL stay. Its panel row already says why.

### Requirement 4: Approval stays possible and is recorded

1. IF an expert is missing THEN submit, approval and request for changes SHALL work as today, for human, foreman and Auto Approve, with no extra step.
2. WHEN a doc is approved while an expert is missing THEN system SHALL record on the item that it was approved without that expert's answer, with expert name, who approved and when.
3. Item History SHALL show that record. It SHALL stay true when the expert answers, is renamed or is unassigned later.
4. WHEN a doc is approved THEN its note SHALL go away.
5. WHEN a new version of that doc is submitted later THEN R3 SHALL apply again.

## Constraints

- Texts: experts design Appendix B. New text only where a requirement needs one, plain words for an 18-year-old, as few as do the job.
- Changed screens: new pictures go to human (light, dark, phone).
- Existing accessibility checks cover switch, tag and note.
- UI and CLI parity (ruling pe_968f6dbfa7).
- Records written by this version SHALL NOT break an older pernixd on a synced computer. It may ignore the mark.
- Do not touch the code it_4dffe2cdb3 changes (`expert_ask.rs`, `role.rs`, expert form). `docs/architecture/experts.md`: only own lines, at closeout.
- No more tests than necessary (ruling pe_1ddfadf6eb). Fakes and scratch dirs, no wall-clock tests.

## Rulings

Coordinator, 2026-12-26.

1. **Q1.** Any answered question to that expert on this item counts: chat record holds no part (F4), expert has one part per item (F2), so HQ2's intent holds without touching code it_4dffe2cdb3 changes.
2. **Q2.** Required on Whole item applies to every doc submitted until the expert answers: one answer settles all.
3. **Q3.** Required stays possible on items without docs, acts through the start line only, and the switch help text says that: no doc is ever submitted there.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: coordinator rulings Q1-Q3 folded, all O1.
