---
status: approved
createdAt: 2026-12-26T15:40:00Z
updatedAt: 2026-12-26T21:00:00Z
approvedAt: 2026-12-26T19:23:56Z
---

# Requirements: Agents look the same everywhere in Pernix

**Spec ID:** 2026-12-26-agent-display

## Introduction

Item it_e72ec900de. Human:

> Standardise the display of agents in all of pernix UI. Currently some elements show logos, others not, and not the same UI elements are reused for displaying active agent and agent selector.
>
> Design the elements first, I approve before implementation. All occurrences are identified during spec.

Web app shows agents in 40+ places through `Avatar`, `Assignee`, `MatrixPickers`, a plain `Select`, and hand-built text (`claude · opus · handle`). Codex has no logo. Names differ (`claude`, `Claude`, `codex · gpt-5`, `claude-opus-5-5`, `Opus 5.5`). This Spec: one inventory, three shared elements, Codex logo, one naming. Display only.

### Rulings on the design draft (thread th_7be6771deb)

Human, verbatim:

> The "low/medium/high/xhigh" hints aren't needed because the effort icons relay the intent. The icons (if reused from the item cards) also have a tooltip with the text value.

> Make the `term_...` also a reusable element for "handles" throughout the app. While the `term_...` should remain clickable, we don't need the entire handle displayed. Shorten it with ellipsis so that it fits in 1 line and suffix it with the copy icon.

Human question: "I understand why opencode fields might be locked, but why are they stacked?" Foreman answer in the thread: stacked only because "Agent only, no model/effort choice" did not fit side by side.

Foreman changes (binding), applied here: E2 side by side for every agent with a short locked text and one helper line (R3.5); effort bars only, word only outside `LEVELS` (R2.6, replaces design D6); new element E3 for terminal handles (Requirement 10, H1-H33); "No agent" and loading tile in tile shape, effort bars aligned to the text (R2.11, R2.12).

## Facts

Read state: `main` at `5da35cf6` (it_6ecb454421, it_0554371ed7 merged). it_4dffe2cdb3: branch `avataraps/it_4dffe2cdb3-1` at `d8d70baf6`, approved design `docs/specs/2026-12-26-expert-agents/design.md` (D10, D11, D11a) and pictures. Its web code is written on the branch (task 7, `61087e60d`; task 5 fixes up to `d8d70baf6`): `ExpertChats.tsx` uses `s.expertAgent` for logo and `modelLabel`, adds "`<Agent>` ended without an answer. Look at its terminal." (`agentLabel`); `ExpertForm.tsx` drops `EXPERT_AGENTS`, offers `only={m?.agents.filter((a) => a.expert)…}`; `Pickers.tsx` marks locked fields `data-locked`; `experts.css` stacks them.

- **F1.** `Avatar` has logos for `claude`, `opencode`, `antigravity` only. `codex` = green tile, letter "C". Others = grey letter tile. `opencode` = SVG masked in CSS on `--surface` with 1 px border (`web/src/ui/Avatar.tsx:2`, `:22-35`, `web/src/ui/atoms.css:121-151`, `web/src/ui/tokens.css:62-65`).
- **F2.** Logo files: `web/public/agents/antigravity.png` 400×400 RGB no alpha, dark tile, mark ≈60 % of width. `claude.png` 555×552 no alpha, rounded orange tile, mark ≈70 %. `opencode.svg` 24×24 mark, drawn at 72 % (`atoms.css:147`).
- **F3.** Attachment `at_1906db2449` `openai.png`: 512×512 RGBA, black mark on transparent, mark ≈92 % of width, sha256 `59b73281…` (matches the item). `at_58b9c8f763` `openai-light.png`: white mark, for completeness only.
- **F4.** `assigneeName` drops the agent name when a logo exists, shows `agent · model` otherwise, raw model id (`web/src/ui/Assignee.tsx:6-12`). K26 in code.
- **F5.** `agentLabel` gives Claude, Codex, OpenCode, Antigravity (`agy` too), else the id. `modelLabel` gives short model names ("Opus 5.5", "GPT-5") (`web/src/text/labels.ts:176-208`). Picker options use Orca's own `label` for agents and models (`web/src/assign/matrix.ts:98`, `:101-109`; `web/src/system/foreman.ts:34` for Codex), not `agentLabel`. Many places call neither (inventory, column "Today").
- **F6.** Choosing: `MatrixPickers` (Agent, Model, Effort) in 4 forms (`web/src/assign/Pickers.tsx:30`). Its Agent field and `ui/Select.tsx:67-69` and `ui/Menu.tsx:111-113` draw `Avatar` beside the value and in each option. Foreman card uses a plain `Select` of its own options, Codex shown disabled (`web/src/system/ForemanCard.tsx:107-113`, `web/src/system/foreman.ts:28-34`).
- **F7.** Role agent rows exist twice: `assign/RoleRows.tsx:171-187` (item Agents panel) and `system/RoleDefaults.tsx:177-204` (Settings Default agents). AI help row a third copy (`system/AiHelp.tsx:88-139`).
- **F8.** Effort shown 3 ways: bars glyph (`board/Card.tsx:346-358`, `RoleRows.tsx:187`), bars + word (`RoleDefaults.tsx:197`, `AiHelp.tsx:129`), text "effort medium" (`assign/model.ts:82-85`).
- **F9.** Actor text everywhere outside `Assignee`: `actorText` = `agent · model · handle`, foreman = `foreman · handle` (`web/src/text/history.ts:33-36`), used by `ui/Who.tsx`. Thread author `authorText` = `agent · model` (`web/src/threads/text.ts:17-18`). `refText` without handle (`history.ts:78-84`).
- **F10.** `MatrixPickers` shows held values read-only until Orca's list is read (`Pickers.tsx:69-70`). Fields keep their place. A saved model Orca does not list shows as its raw id (`matrix.ts:58-65`).
- **F11.** it_4dffe2cdb3 (approved design, branch head `d8d70baf6`): experts on Codex, OpenCode, Antigravity; Expert form offers them via `MatrixPickers only`; locked Model and Effort stacked full width (D11a); chats show the expert's own agent (D10); "no new part in the web app". Pictures 19-P1…P4.
- **F12.** Not an agent, out of the inventory:
  - `shell/AvatarMenu.tsx:29` (human login letter), `item/Header.tsx:485-493` ("Choose agent" link, no agent shown), board `IconSheet` (effort, priority, size icons; priority and size changed by it_1fecbd6608).
  - Pause texts (`text/pause.ts:8`, `:16-19`, `:54-69`, `board/PausedBanner.tsx:50`, `item/Notice.tsx:135`): data holds a role only (`PauseView.by: "human" | "foreman"`, `AgentSeen.who: "agent" | "worker" | "foreman" | "other"`), no agent id. Showing an agent there needs new data (NG1).
  - Terminal handles: no agent. In the handle inventory (H1-H33) instead.
  - Fixed role words in UI strings ("the foreman", "the assignee", "the reviewer", "Waiting on foreman"): `text/rules.ts:268-280`, `text/flags.ts`, `form/text.ts:92-115`, `needs/*`, `message/text.ts`, `item/confirm.tsx:124`, `:137`, `move/dialogs.tsx:155`, `text/labels.ts:58-59`, `system/foreman.ts:9`. They name a role, never one agent.

- **F13.** Handles today: `TermLink` = `Copyable` around a mono `px-link` button with the full handle; click focuses the terminal, falls back to copy; accessible name "Focus terminal `<handle>`" (`web/src/ui/TermLink.tsx:17-30`). `Copyable` = children + copy button, label "Copy `<text>`" (`web/src/ui/Copyable.tsx:4-19`). `Who` = actor text + `TermLink` (`web/src/ui/Who.tsx:5-15`). `Segs` renders a `term_` seg as `TermLink` (`TermLink.tsx:45-58`). `upgradeHandles` turns inline `code` holding a whole handle in markdown into the same link + copy, full text (`web/src/ui/MarkdownHtml.tsx:22-41`).
- **F14.** Copy icon: `.px-copyable` is `inline-flex`, so the icon never wraps away from its text. The icon keeps its 20 px space always, shows on hover or focus on desktop, always on touch (24 px) (`web/src/ui/link.css:53-73`, `:111-116`, `:128-134`).
- **F15.** Orca handles are `term_` + uuid, 41 chars (`TERM_RE`, `TermLink.tsx:8`), about 312 px in `--type-mono-13` (7.6 px a char, measured on picture 07). Fake server handles are short (`claude-1`, `codex-1`, `fm-1`), so today's pictures P-series show handles shorter than real ones; [d8](images/d8-thread-before-after.png) and [d1](images/d1-e1-states.png) show real length.
- **F16.** Stacking (it_4dffe2cdb3 D11a, branch `avataraps/it_4dffe2cdb3-1`): `web/src/system/experts.css:101-104` stacks Agent, Model, Effort when a field is `data-locked` (`web/src/assign/Pickers.tsx:72`, locked text `AGENT_ONLY` = "Agent only, no model/effort choice", `web/src/assign/matrix.ts:10`, helper `noModels`, `:11`). Phone (`experts.css:105-111`): Agent full row, Model and Effort two columns. Role agent dialog stacks all fields for every agent (`.px-roles__pickers` column, `web/src/assign/roles.css:53-57`). Item edit and new item forms (P21, P22) stack all fields in the side panel for every agent ([edit](images/10-item-edit-form.png)).
- **F17.** Effort on cards: `EffortIcon` bars with `data-tip` = value, word for a value outside `LEVELS` (`web/src/board/Card.tsx:346-358`, `web/src/board/glyphs.tsx:69-80`).

### Inventory

Pictures: headless Chromium, 1440×900, light, fake server (`web/e2e/fake`), scratch HOME, `main` build. "Show" = displays an agent, "Choose" = picks one, "Text" = agent inside a sentence or line.

| # | Page / screen | Component (file:line) | Kind | Today | Picture |
|---|---|---|---|---|---|
| P1 | Board, card foot | `board/Card.tsx:113-140`, `:335-358` | Show | Logo + short model ("Opus 5.5", "GPT-5"), Codex letter tile, OpenCode SVG, unknown agent letter + raw model, planned = dashed, effort bars, liveness dot. Tip "Codex, not started yet". Missing state: empty dashed tile + "No agent", tip "Orca does not list codex. Choose another agent on the item page." (raw id) or "No agent chosen for the next start…" | [cards](images/01-board-cards.png), [tip](images/01b-board-card-tip.png), [missing tip](images/30-board-card-missing-tip.png) |
| P2 | Item, Details, Assignee | `item/Details.tsx:606-613` → `ui/Assignee.tsx:14-52` (full) | Show | Logo + raw model "claude-opus-5-5" + handle + liveness | [overview](images/02-item-overview.png) |
| P3 | Item, Details, "Agent and model" | `item/Details.tsx:52-58`, `:615`; `assign/model.ts:82-85` | Text | "claude · claude-opus-5-5 · effort medium", "(built-in default)". No logo, raw ids | [overview](images/02-item-overview.png), [spec](images/09-item-spec-overview.png) |
| P4 | Item, Details "Agent and model" inline editor | `item/edit.tsx:163-170` (`MatrixPickers`) | Choose | Same fields as P21 inside Details | no picture: opens from P3's chevron, same parts as [P21](images/10-item-edit-form.png) |
| P5 | Item, Agents panel | `item/RoleAgents.tsx:44-50` → `assign/RoleRows.tsx:171-187` | Show | Per role: logo + short model + effort bars + level line; agent without model = name | [overview](images/02-item-overview.png), [panel](images/03-item-role-agents.png) |
| P6 | Role agent dialog (item and Settings) | `assign/RoleRows.tsx:118-130` (`MatrixPickers`, `AgentDialog`) | Choose | Agent select with logo and Orca's label; Model Orca's label, raw id for a saved model Orca does not list (picture: `claude-opus-5-5`); Effort word | [dialog](images/03b-item-role-agent-dialog.png) |
| P7 | Settings, Default agents | `system/RoleDefaults.tsx:177-204` | Show | Own row copy: logo + short model, bars + word, level; own entry adds "Default: Opus, medium" (`shortOf`, `:204`) | [settings](images/12-settings-page.png) |
| P8 | Settings, AI help row (it_0554371ed7) | `system/AiHelp.tsx:21`, `:88-139` | Show | Third row copy: logo + short model, bars + word, "Default: Haiku, low" (`:139`) | [settings](images/12-settings-page.png) |
| P9 | Settings, Experts list | `system/Experts.tsx:38-47`, `:66-79` | Show + Text | Logo + short model beside expert name; marks "Can't run: Claude is signed out"; "Added by you" / "Added by the foreman" (`:44-47`) | [settings](images/12-settings-page.png) |
| P10 | Settings, New/Edit expert dialog | `system/ExpertForm.tsx:54`, `:63`, `:264`, `:344-350` (`MatrixPickers`) | Choose + Text | Agent/Model/Effort side by side; "Claude fills in the form" and fill-in error texts with `agentLabel` of the AI help agent (`:54`, `:63`). Branch `d8d70baf6`: agents with `expert` from Orca's matrix, locked fields stacked | [today](images/17-settings-new-expert-dialog.png), [it_4dffe2cdb3 list](images/19-it4dffe2cdb3-P1-agents-light.png), [it_4dffe2cdb3 Codex](images/19-it4dffe2cdb3-P2-codex-light.png); error texts: no picture, need a failed fill-in |
| P11 | Settings, Start a foreman | `system/ForemanCard.tsx:107-113`, `system/foreman.ts:28-34` | Choose | Plain `Select`, logo, Codex disabled with helper | [settings](images/12-settings-page.png) |
| P12 | Item, Experts panel (it_6ecb454421) | `item/Experts.tsx:50-52`, `:76`, `:196-204`, `:219-243` | Show | Assigned: logo + short model per expert; "last by Foreman". Suggested rows carry `agent` but show no logo or model | [panel](images/13-item-experts-panel.png) |
| P13 | Item, Assign an expert dialog (it_6ecb454421) | `item/ExpertAssign.tsx:105-110` | Choose | Expert select: logo + expert name, model as helper | [dialog](images/13b-item-assign-expert-dialog.png) |
| P14 | Item, Expert chats list and chat dialog | `item/ExpertChats.tsx:40`, `:195-236` | Show + Text | Asker: logo + role + short model. Expert: main fixes Claude logo (`:221`); branch `d8d70baf6` uses `s.expertAgent` (passed to `Avatar` without `logoFor`: an `agy` value would get a letter tile) and adds "`<Agent>` ended without an answer". "No answer: stopped by Foreman at 14:10" (`nameOf`, `:233-236`) | [list](images/14-item-expert-chats.png), [chat](images/14b-expert-chat-dialog.png), [stopped](images/29-expert-chat-stopped-by.png), [it_4dffe2cdb3 chat](images/19-it4dffe2cdb3-P3-chat-light.png), [it_4dffe2cdb3 no answer](images/19-it4dffe2cdb3-P4-failed-light.png) |
| P15 | Item, Threads, post head | `threads/Post.tsx:72-98`, `threads/text.ts:17-18` | Show | Logo + raw model only (K26); unknown: letter + "aider · deepseek-r1"; Codex: "codex · gpt-5"; foreman looks like Claude | [thread](images/06-item-thread-posts.png) |
| P16 | Item, Threads, list and turn | `threads/ThreadList.tsx:48` (`Who`), `threads/text.ts:30-32`, `threads/Thread.tsx:124` | Text | "opened by" actor line; "claude's turn", "New post from codex · gpt-5" | [thread](images/06-item-thread-posts.png) (list); turn text: no picture, needs a thread waiting on an agent |
| P17 | Item, History and Recent history | `item/HistoryList.tsx:55`, `text/history.ts:33-36`, `:78-89`, `:185-191`, `:211-214`, `:229-234`, `text/roles.ts:12-14` | Text | Actor "codex · gpt-5 · codex-1", "foreman · fm-1"; ops "Assigned claude · opus", "Item Product agent: codex · gpt-5 · high", "Agent and model: codex · gpt-5", "Effort: high", "Design approved by the foreman", "Assignment of codex finished" (agent id only) | [history](images/07-item-history.png), [ops](images/26-item-history-ops.png), [overview](images/02-item-overview.png); "Assignment of" line: no picture, text from code |
| P18 | Item, Attachments card | `attach/AttachmentsCard.tsx:98`, `:161` (`Who`) | Text | "claude · opus · claude-1 · 38d" per file | [spec](images/09-item-spec-overview.png) |
| P19 | Item, Reports tab | `reports/ReportsTab.tsx:37-38` (`Actor` → `Assignee` compact), `:131`, `:153-156`, `:232-235`, `:245-248` | Show + Text | Round reviewer: Claude logo + model only (K26), Codex letter + "codex · gpt-5"; "Reviewed by codex · gpt-5 · codex-1", "Case review by …", reviewer after a case note | [reports](images/08-item-reports-tab.png) |
| P20 | Item, Assignments tab | `assign/AssignTab.tsx:53`, `:106`, `:121-132`, `:175` | Show | Current: `Assignee` full (logo + model + handle); table: `Assignee` compact | [assignments](images/05-item-assignments-tab.png) |
| P21 | Item edit form, Who works on it | `form/SidePanels.tsx:205-230` (`MatrixPickers` + locked `Assignee`) | Choose + Show | Agent select logo + Orca's label; Model Orca's label, raw id for an unlisted saved model (picture); "Models of claude." helper; Assignee locked: logo + raw model | [edit](images/10-item-edit-form.png), [agent list](images/10b-agent-select-open.png) |
| P22 | New item form | `form/SidePanels.tsx:205-230`, `form/FormPage.tsx:151-152` | Choose | As P21, no assignee | [new](images/11-new-item-form.png) |
| P23 | Item edit form banner | `form/FormPage.tsx:381-384`, `form/text.ts:152` | Text | "Assigned to claude" | no picture: shows only on a locked running item; text from code |
| P24 | Item notices, running items | `item/Notice.tsx:72-76`, `:165` | Text | "claude's terminal is gone", "Waiting for the foreman to start claude · opus." | [gone](images/04-item-notice-terminal-gone.png), [requested](images/04b-item-notice-start-requested.png) |
| P25 | Item, Implementation, Next stage | `item/StageCard.tsx:20` | Text | "Code Review by an agent other than claude." | [overview](images/02-item-overview.png) |
| P26 | Move dialog, drop assignment | `move/dialogs.tsx:178-181` | Show + Text | `Assignee` full + "claude's assignment ends with reason dropped" | [dialog](images/18-item-drop-assignment-dialog.png) |
| P27 | Item, Docs tab | `docs/DocsTab.tsx:97`, `docs/model.ts:60-61`, `:90`, `text/review.ts:51-56`, `docs/DocHead.tsx:100` | Text | Empty doc text names `view.agent` raw; record line "Approved by foreman" (no article), "by codex" | [approved by](images/27-item-docs-approved-by.png); empty doc text: no picture, needs a doc mid-write |
| P28 | Annotate view, notes panel | `annotate/AnnotateView.tsx:314`, `annotate/NotesPanel.tsx:116` (`Who`) | Text | "Added by claude · opus · claude-1" | no picture: agent-authored notes not in fakes; same `Who` as P18 |
| P29 | Needs you, Assignee column | `needs/NeedsPage.tsx:213` (`Assignee` compact) | Show | Logo + "opus"; Codex letter + "codex · gpt-5" | [needs](images/15-needs-you.png) |
| P30 | Project page, rulings and history | `project/Rulings.tsx:29`, `project/ProjectPage.tsx:41-53` (`whoText`), `project/text.ts:59-60`, `:88-91` | Text | "codex · gpt-5 · codex-1", "foreman · fm-1", "QA agent: codex · gpt-5 · high" | [page](images/16-project-page.png), [history](images/16b-project-history.png) |
| P31 | Refusal text, assignee precondition | `text/pre.ts:84-88` | Text | "An assignee: codex · gpt-5" | no picture: shows in a refused-move message; text from code |
| P32 | Shared pickers used by P6, P10, P11, P13, P21, P22 | `ui/Select.tsx:14-28`, `:59`, `:67-69`; `ui/Menu.tsx:10`, `:111-113`; `assign/matrix.ts:98` | Choose | Option list with logo per agent; unknown agent letter | [agent list](images/10b-agent-select-open.png) |
| P33 | Item, Details, "Created" row (desktop) | `item/Details.tsx:60-67`, `:647` (`Who` + `actorText`) | Text | "by codex · gpt-5 · codex-1 · 23 Dec 05:27" | [details](images/20-item-details-created-accepted.png) |
| P34 | Item, Details, Spike "Accepted" row | `item/Details.tsx:640-644`, `text/history.ts:78-84` (`refText`) | Text | "by codex · gpt-5 · 23 Dec 05:26", no handle | [details](images/20-item-details-created-accepted.png) |
| P35 | Item overview, Code Review panel, row per round | `item/stages.tsx:27`, `:50-71` | Text | Reviewer "codex · gpt-5 · codex-1" or "None" | [panel](images/21-item-code-review-panel.png) |
| P36 | Item overview, QA panel, legacy items | `item/stages.tsx:82-92` | Text | "Case author", "Case reviewer" as `actorText` | [panel](images/22-item-qa-panel-legacy.png) |
| P37 | Item overview, Merge panel | `item/stages.tsx:117-127` | Text | "Merge requested by foreman · fm-1" or "claude · opus · claude-1" | [panel](images/23-item-merge-panel.png) |
| P38 | Item, Threads, thread head | `threads/Thread.tsx:126-130` | Text | "Resolved by codex · gpt-5 · codex-1 · 3d" | [thread](images/24-item-thread-resolved-by.png) |
| P39 | Item notices, closed or abandoned items | `item/Notice.tsx:205-215`, `:239-245`, `:250-255` | Text | "Closed by the foreman." for any non-human actor, a plain Codex agent too (picture); "Closed by `<Who>`" (replaced); "Abandoned by codex · gpt-5 · codex-1" | [abandoned](images/25-item-notice-abandoned-by.png), [closed](images/25b-item-notice-closed-by.png) |
| P40 | Project page, Charter version line | `project/Charter.tsx:8-11`, `project/text.ts:69-70` (`whoText`) | Text | "Version 3 · saved by codex · gpt-5 · codex-1" | [charter](images/28-project-charter-saved-by.png) |
| P41 | Item edit and new item form, note under a field changed remotely | `form/note.ts:13-22`, `form/text.ts` (`changedTo`) | Text | Under Agent, Model: "Changed to claude-opus-5-5" (raw id); Effort via `effortLabel` | no picture: needs a remote change while the form is open; text from code |

Count: 41 places (P1-P41).

### Handle inventory

Every place in `web/src` that shows a terminal handle, plus the other Orca ids and paths shown the same way (H28-H30: dispatch and task ids; H33: worktree path). Checked by a second agent (3 missing, 2 wrong reported; result in Changelog). Search: `TermLink`, `Copyable`, `Who`, `Segs`, `MarkdownHtml`, `actorText`, `whoText`, `refText`, `handle` and `terminal` fields in `web/src/api` (`ActorView`, `AgentActor`, `AssigneeView`, `AssignmentView`, `ConsultSessionView`, `VerifyReason`).

Fit check: E3 = `term_` + 8 chars + "…" (14 mono chars, ≈106 px) + 4 px gap + 20 px icon ≈ 130 px (touch 134 px). Sans text ≈ 5.5 px a char (picture 07). Widths at 1440 px desktop and 390 px phone, real handles (F15), names after R4 ("Codex · GPT-5"). "Fits" = the whole line with E3 and icon stays one line. Pictures show fake short handles (F15).

| # | Page / place | File:line | Today | Picture | Line fits with E3 and icon? Proposal |
|---|---|---|---|---|---|
| H1 | Item, Details, Assignee (E1 md line 3, design D4) | `item/Details.tsx:606-613` → `ui/Assignee.tsx:46` | full handle under the model, wraps in the 186 px value column | [overview](images/02-item-overview.png) | Yes: own line, 130 of 186 px |
| H2 | Item, Details, Created row | `item/Details.tsx:60-67` (`Who`) | "by codex · gpt-5 · `<handle>` · 23 Dec 05:27", 2-3 lines | [details](images/20-item-details-created-accepted.png) | No: ≈340 px in 186 px. Proposal: line 1 "by Codex · GPT-5 · 23 Dec 05:27", E3 alone on line 2 |
| H3 | Item, Assignments tab, current assignment (E1 md) | `assign/AssignTab.tsx:121-126` | full handle under the model | [assignments](images/05-item-assignments-tab.png) | Design D4 already drops it here (Handle row H4). If kept: yes |
| H4 | Item, Assignments tab, Handle row | `assign/AssignTab.tsx:130-136` | full handle, mono | [assignments](images/05-item-assignments-tab.png) | Yes |
| H5 | Move dialog, drop assignment (E1 md) | `move/dialogs.tsx:178` | full handle under the model | [dialog](images/18-item-drop-assignment-dialog.png) | Yes |
| H6 | Item, Threads, post head (desktop) | `threads/Post.tsx:76-82` | logo, model, full handle, time, reply badge; phone shows no handle (`!mobile`) | [thread](images/06-item-thread-posts.png), real length [d8](images/d8-thread-before-after.png) | Yes for logo, name, E3, time (≈330-400 px in ≈494 px). The reply badge wraps for long names, as today. Phone: stays without handle |
| H7 | Item, Threads, list excerpt author | `threads/ThreadList.tsx:46-49` (`Who`) | "codex · gpt-5 · `<handle>`" above the excerpt | [thread](images/06-item-thread-posts.png) (human author in picture) | Yes: ≈225 px in ≈370 px, phone too |
| H8 | Item, Threads, thread head "Resolved by" | `threads/Thread.tsx:126-130` (`Who`) | "Resolved by codex · gpt-5 · `<handle>` · 3d" | [resolved](images/24-item-thread-resolved-by.png) | Desktop yes. Phone: yes for short names; long model names ("OpenCode · claude-sonnet-4") wrap before E3 |
| H9 | Item, History tab and Overview Recent history, actor line | `item/HistoryList.tsx:55` (`Who`), rendered at `item/ItemPage.tsx:208`, `:218`, `:227`, `item/Overview.tsx:88` | "codex · gpt-5 · `<handle>` · in the CLI" | [history](images/07-item-history.png), [ops](images/26-item-history-ops.png), [overview](images/02-item-overview.png) | Desktop yes. Phone: as H8 |
| H10 | Item, Attachments card, file line | `attach/AttachmentsCard.tsx:160-162` (`Who`) | "claude · opus · `<handle>` · 38d `<origin>`" | [spec](images/09-item-spec-overview.png) | Desktop yes (≈300 of ≈750 px). Phone: wraps before E3 with origin text |
| H11 | Item, Attachments card, older version line | `attach/AttachmentsCard.tsx:97-99` (`Who`) | "Version 2 claude · opus · `<handle>` · 38d · 2 notes" | no picture: fakes hold no second version; same `Who` as H10 | Desktop yes. Phone: as H10 |
| H12 | Item, Reports tab, "Reviewed by" in a run | `reports/ReportsTab.tsx:153-156` (`Who`) | "Reviewed by codex · gpt-5 · `<handle>`" | [reports](images/08-item-reports-tab.png) | Yes |
| H13 | Item, Reports tab, "Case review by" | `reports/ReportsTab.tsx:232-235` (`Who`) | "Case review by …" | [reports](images/08-item-reports-tab.png) | Yes |
| H14 | Item, Reports tab, reviewer after a case note | `reports/ReportsTab.tsx:245-248` (`Who`) | note line ends with the reviewer | [reports](images/08-item-reports-tab.png) | Desktop yes. Long notes wrap before E3 |
| H15 | Item overview, Code Review panel, reviewer per round | `item/stages.tsx:27`, `:71` (`Who`) | "codex · gpt-5 · `<handle>`" or "None" | [panel](images/21-item-code-review-panel.png) | Yes; phone meta wraps by `item/stages.css:58` as today |
| H16 | Item overview, QA panel (legacy), Case author, Case reviewer | `item/stages.tsx:91-92` (`Who`) | `actorText` with handle | [panel](images/22-item-qa-panel-legacy.png) | Yes |
| H17 | Item overview, Merge panel | `item/stages.tsx:126` (`Who`) | "Merge requested by foreman · `<handle>`" | [panel](images/23-item-merge-panel.png) | Yes |
| H18 | Item notice, replaced item "Closed by" | `item/Notice.tsx:241-245` (`Who`) | "Closed by codex · gpt-5 · `<handle>`. …read-only." | no picture of this branch; [closed](images/25b-item-notice-closed-by.png) shows the same notice's other text | Desktop yes. Phone: wraps before E3 |
| H19 | Item notice, "Abandoned by" | `item/Notice.tsx:250-255` (`Who`) | "Abandoned by codex · gpt-5 · `<handle>` · 3d" | [abandoned](images/25-item-notice-abandoned-by.png) | Desktop yes. Phone: wraps before E3 |
| H20 | Annotate view, "Added by" | `annotate/AnnotateView.tsx:314` (`Who`) | "Added by claude · opus · `<handle>`" | no picture: agent-authored notes not in fakes | Yes (≈280 px in the notes column) |
| H21 | Annotate, notes panel, note author | `annotate/NotesPanel.tsx:116` (`Who`) | `actorText` with handle | no picture: as H20 | Yes |
| H22 | Project page, Rulings, "by" | `project/Rulings.tsx:29` (`Who` + `whoText`) | "codex · gpt-5 · `<handle>`" | [page](images/16-project-page.png) | Desktop yes. Phone: wraps before E3 with the source text |
| H23 | Project page, History | `project/ProjectPage.tsx:53` → `project/History.tsx:62` (`Who` + `whoText`) | actor line with handle | [history](images/16b-project-history.png) | Desktop yes. Phone: as H9 |
| H24 | Project page, Charter version line | `project/Charter.tsx:8-11` (`Who` + `savedText`) | "Version 3 · saved by codex · gpt-5 · `<handle>`" | [charter](images/28-project-charter-saved-by.png) | Desktop yes. Phone: wraps before E3 |
| H25 | Text built from `Segs` (dialogs, refusals, notices, form errors) | `ui/TermLink.tsx:45-58` | a `term_` seg renders as `TermLink`; no producer inserts a handle today (every `idSeg` holds an item id, sha, hash or dispatch id) | no picture: no place shows one | E3 for any future handle seg, no change for others |
| H26 | Markdown a person or agent typed: posts, description, docs, notes, charter, messages, reports, editor preview | `ui/MarkdownHtml.tsx:22-41` (`upgradeHandles`), used by `threads/Post.tsx:105`, `item/Overview.tsx:60`, `docs/DocsTab.tsx:105`, `annotate/NotesPanel.tsx:114`, `annotate/DescriptionNotes.tsx:349`, `project/Charter.tsx:45`, `:53`, `project/CharterEditor.tsx:159`, `:171`, `needs/Messages.tsx:189`, `:202`, `reports/ReportsTab.tsx:195`, `editor/MarkdownEditor.tsx:389` | inline `code` handle becomes link + copy, full text | no picture: fakes hold no typed handle | Stays as typed (foreman change 3): full text, link and copy as today. No E3 |
| H27 | Item, Expert chat dialog footer | `item/ExpertChats.tsx:159-166`; branch `avataraps/it_4dffe2cdb3-1` `:159-168`, also shown after a turn ends with no answer while the terminal is open (`ConsultSessionView.terminal`) | "Open terminal" button, no handle shown | [chat](images/14b-expert-chat-dialog.png) | Not E3: shows no handle. Stays a button |
| H28 | Item, Assignments tab, Dispatch row (Orca dispatch id `ctx_` + 12 hex) | `assign/AssignTab.tsx:140-142` (`Copyable`) | full id, mono, copy, not clickable | [assignments](images/05-item-assignments-tab.png) | Yes (16 chars). Not E3, stays as today (R10.12) |
| H29 | Item, Assignments tab, Task row (Orca task id `task_` + 12 hex) | `assign/AssignTab.tsx:143-145` (`Copyable`) | as H28 | [assignments](images/05-item-assignments-tab.png) | Yes (17 chars). Not E3, stays as today (R10.12) |
| H30 | Refusal "Dispatch `<id>` is already recorded." | `text/rules.ts:336` (`idSeg` → `Segs` → `Copyable`) | full id + copy | no picture: needs a duplicate dispatch refusal | Yes. Not E3, stays as today (R10.12) |
| H31 | Annotate view, document body | `annotate/AnnotateView.tsx:352` (`MarkdownHtml`) | blocks of the annotated attachment; a typed handle becomes link + copy, full text | no picture: fakes hold no typed handle | Stays as typed, as H26 (R10.8) |
| H32 | Project page, History, charter events (saved text, previous version) | `project/History.tsx:44`, `:48` (`text.Html` = `MarkdownHtml`, `project/ProjectPage.tsx:55`) | as H31 | no picture: fakes hold no typed handle | Stays as typed, as H26 (R10.8) |
| H33 | Item, Assignments tab, Worktree row (Orca worktree path) | `assign/AssignTab.tsx:137-139` (`PathLink`, `ui/PathLink.tsx:5-15`) | full path, mono, click copies ("Copy path …") | [assignments](images/05-item-assignments-tab.png) | A path, not a handle: not E3, stays as today (R10.12) |

Carry a handle but show none, out of the list: compact `Assignee` (`reports/ReportsTab.tsx:37-38`, `assign/AssignTab.tsx:175`, `form/SidePanels.tsx:226`, `needs/NeedsPage.tsx:213`) shows no `detail` (`ui/Assignee.tsx:43-50`); the card foot is its own code (`board/Card.tsx:100`, `:113-140`) and shows no handle; `VerifyReason` `in-orca-terminal-without-claim.handle` is not rendered; `refText` drops the handle (P34, `text/history.ts:78-84`); notice "`<agent>`'s terminal is gone" names the agent only (`item/Notice.tsx:76`).

Count: 33 handle places (H1-H33): 25 get E3 (H1-H25), H26, H31, H32 stay as typed, H27 shows no handle, H28-H30 Orca ids and H33 a path stay as today. Lines that do not fit on one line: H2 on desktop (proposal above); on the phone H8-H11, H14, H18, H19, H22-H24 wrap before E3, E3 itself stays whole (R10.6).

## Goals

- **G1.** Inventory P1-P41 complete. Checked by a second agent (11 missing, 9 wrong reported; result in Changelog). Handle inventory H1-H33 complete, checked by a second agent before submit.
- **G2.** Three shared elements: E1 shows an agent, E2 chooses agent, model and effort, E3 shows a terminal handle. Every place P1-P41 uses E1 or E2, every place H1-H25 uses E3, or the design says why not.
- **G3.** Codex has a logo from `openai.png`, same size and padding as the others, on a white tile.
- **G4.** One name per agent everywhere: Claude, Codex, OpenCode, Antigravity.
- **G5.** Human approves the design himself before implementation.

## Non-goals

- **NG1.** No new functions, no new data. Human, Not wanted.
- **NG2.** No change of what can be chosen: same agents, models, efforts, same Codex refusal in the foreman card (P11). Human, Not wanted.
- **NG3.** No change of the command line (`pernix` output, `pernix agents`, `expert log`). Human, Not wanted.
- **NG4.** No design for it_55cd94a589 (own model names) or it_3288ccb3b7 (agent waits for permission). Foreman rule. Only R7 keeps room for them.
- **NG5.** Places in F12: not an agent.

## Requirements

### Requirement 1: Inventory

1. The requirements SHALL list every place in `web/src` that shows an agent or lets a person choose one, with page, file:line, today's display and a picture, or the reason a picture is missing.
2. WHEN a design, task or review finds a place not in P1-P41 THEN the author SHALL add it to this list and the design before implementation goes on.
3. The design SHALL show each place P1-P41 before and after, desktop light and dark, and phone, as real rendered pictures.
4. The requirements SHALL list every place in `web/src` that shows a terminal handle or another Orca id the same way (H1-H33), with page, file:line, today's display, a picture or the reason one is missing, and whether the line fits on one line with E3 and its copy icon.
5. WHEN a design, task or review finds a handle place not in H1-H33 THEN the author SHALL add it to this list and the design before implementation goes on.

### Requirement 2: Shared element to show an agent (E1)

1. The web app SHALL have one element E1 that shows an agent: logo tile, visible text and optional effort and liveness.
2. Every Show place (P1, P2, P5, P7-P9, P12, P14, P15, P19-P21, P26, P29) SHALL use E1.
3. WHERE an actor line names an agent (P16-P19, P28, P30, P33-P40) the line SHALL use E1 or the E1 text rule (R4), as the design decides per place with its reason. The foreman's lean: text only with R4 names in long lines (history, attachments, rulings, notes), E1 with logo where one agent is the subject of the row.
4. E1 SHALL have at most 2 sizes (today `sm`, `md`) and the variants the design proves needed. WHEN a place wants a new variant THEN the design SHALL first say why that place cannot change instead.
5. WHEN E1 shows a logo THEN the agent name SHALL be in the element's tooltip and accessible name.
6. E1 SHALL show effort as the bars only (`EffortIcon`), with no word, in every place that shows an agent, Settings rows (P7, P8) included (today 3 ways, F8). The bars SHALL carry a tooltip with the value, as on item cards (F17), and the accessible name SHALL keep the value. IF the effort is outside `LEVELS` THEN E1 SHALL show its word in place of the bars. The E2 effort picker keeps its words. Replaces design D6 (human ruling, foreman change 2).
7. E1 SHALL show the same model text for the same model in every place (today `claude-opus-5-5` in P2, P15, P21 and `Opus 5.5` in P1, P5).
8. IF the agent is the foreman THEN E1 SHALL show it as foreman in every place (today only P17, P30, P37 do; P15 shows a plain Claude post).
9. E1 SHALL keep its width and height while its data loads, so the page does not move (it_a0c0e91014).
10. WHERE a row holds an agent id but shows none (P12 suggested rows) the design SHALL say whether E1 shows it there.
11. The "No agent" tile and the loading tile SHALL have the tile shape of a logo tile (rounded square, same size and radius), in every place and picture (foreman correction; round and square mixed in the round 1 pictures).
12. The effort bars SHALL sit aligned to the visible text beside them, not lower (foreman correction).
13. WHERE E1 md shows a handle (design D4 line 3) it SHALL use E3.

### Requirement 3: Shared element to choose an agent (E2)

1. The web app SHALL have one element E2 to choose agent, model and effort, built on `MatrixPickers`.
2. Every Choose place (P4, P6, P10, P21, P22) SHALL use E2.
3. WHERE a place chooses only an agent (P11) or a thing run by an agent (P13) THEN its option rows SHALL use E1 for the agent part.
4. E2's Agent field and its option list (P32) SHALL show each agent with E1.
5. E2 SHALL keep today's choices, defaults, refusals, notices and locked fields (NG2). Its layout SHALL NOT change with the chosen agent (foreman change 1):
   - WHERE Agent, Model and Effort stand side by side (Expert form P10, role agent dialog P6) they SHALL stay side by side for every agent, locked or not. The role agent dialog stacks today for every agent (F16); it changes to side by side.
   - WHILE a field is locked for an agent without models THE field SHALL show a short locked text that fits in the narrowest field, and the reason SHALL show in one helper line below the fields ("Orca lists no models for OpenCode.", R4 name).
   - The stacking rule for locked fields (`web/src/system/experts.css:101-104`, F16) SHALL be removed in this item. it_4dffe2cdb3 ships as it is.
   - On the phone E2 SHALL have the same layout for every agent.
   - Places that stack all fields for every agent in a narrow side panel (P4, P21, P22) keep that layout.
6. E2 SHALL keep its height while Orca's list loads (F10, it_a0c0e91014).

### Requirement 4: Names

1. Every place SHALL name the agents Claude, Codex, OpenCode, Antigravity, `agy` included, in visible text, tooltips, accessible names and sentences. Places that show `claude`, `codex` today: P1 (missing tip), P3, P10, P16, P17, P23-P27, P31, P33-P41.
2. IF an agent has no display name THEN the web app SHALL show its id as Orca gives it.
3. Model names SHALL use one label function in every place (`modelLabel` or its successor), also in sentences and field notes (P17, P41).
4. A sentence that names who did something ("by codex", "Closed by …", "Approved by foreman") SHALL name the real actor with R4.1 names, and the foreman as "the foreman" (P27 today "foreman", P39 today calls any agent "the foreman").

### Requirement 5: Codex logo

1. The web app SHALL ship `web/public/agents/codex.png` made from attachment `at_1906db2449` (`openai.png`), the black mark on an opaque white square tile.
2. The Codex file SHALL match the other files in `web/public/agents/` in pixel size class (400-560 px square, no alpha) and in mark share (60-72 % of the tile width).
3. Codex SHALL show this logo in every place E1 is used; the green "C" tile (`px-avatar--codex`, `--agent-codex`) SHALL go.
4. WHILE the light theme is active THE white tile edge SHALL stay visible against white and light grey surfaces (card, panel, select, dialog), as `opencode` has a 1 px border today.
5. WHILE the dark theme is active THE Codex logo SHALL be readable.
6. `openai-light.png` SHALL NOT ship.

### Requirement 6: Agent without a logo

1. IF an agent has no logo file THEN E1 SHALL show a tile of the same size, shape and border as a logo tile, with its first letter, in light and dark.
2. IF no agent is chosen THEN E1 SHALL show one empty state, the same in every place (today dashed tile in P1, P21; "None" text in P3, P35).
3. E1 SHALL map Orca's id `agy` to the Antigravity logo in every place (P14 on the branch passes the raw value).

### Requirement 7: Later uses

1. E2's Model field SHALL show a model id that Orca does not list, as given (today: a saved unlisted model, F10). Typing such a model comes with it_55cd94a589, not here (NG2).
2. E1 SHALL take its state (liveness today) from one input, so a later state such as "waits for permission" (it_3288ccb3b7) adds a value and not an element.

### Requirement 8: Charter K26

Foreman answer to Q1: O1, K26 is the human's own words.

1. K26 SHALL hold for E1: Assignee shows the agent's logo, letter as fallback; when the logo shows, the visible text drops the agent name ("Opus 5.5", not "Claude · Opus 5.5").
2. WHEN K26 drops the visible name THEN R2.5 SHALL give the name through tooltip and accessible name (foreman rule: nobody must know a logo by heart).
3. Where an agent has no model, E1 SHALL show the agent name beside the logo.
4. The design SHALL NOT offer "name and model everywhere" as a full alternative.
5. WHERE a place shows E1 on a phone (no hover) the design SHALL say for that place where the agent name can be read (for example the item page or the opened row).
6. The design SHALL include one picture that shows K26 on a board card and on the item page, so the human sees what he approves.

### Requirement 9: Approval before implementation

1. The design SHALL show E1, E2 and E3 in all states and sizes: each agent, unknown agent, no agent, loading, locked, liveness states, foreman, light and dark, desktop and phone; for E3 short and full-length handles, hover, focus, copied, touch, and each line of H1-H25 that wraps (H2, phone lines).
2. The human SHALL approve the design himself. Auto Approve SHALL NOT count for the design doc.
3. The foreman SHALL show the human the pictures in a thread and record the approval only on his words.
4. No implementation SHALL start before that approval and before it_4dffe2cdb3 is merged.

### Requirement 10: Shared element to show a terminal handle (E3)

Human ruling and foreman change 3. Props are the design's.

1. The web app SHALL have one element E3 that shows a terminal handle, built from `TermLink` and `Copyable`. No third handle element.
2. E3 SHALL show the handle on one line, cut at a fixed length with an ellipsis: `term_` + the next 8 chars + "…" ("term_3f1c9a2e…"). IF the handle is not longer than that THEN E3 SHALL show it whole, without ellipsis.
3. WHEN a person clicks the handle THEN E3 SHALL open the terminal as today (`focusOrCopy`, F13).
4. E3 SHALL end with the copy icon. WHEN a person clicks it THEN it SHALL copy the full handle.
   - Foreman answer to Q2: "always visible, for E3 only: \"suffix it with the copy icon\" is his word, and a phone has no hover. All other Copyable uses keep their hover behaviour. The icon stays quiet (secondary colour), its touch target on the phone follows the existing size rule, and it has its own spoken name (\"Copy handle\"). In dense lists (history, assignment table) show in a picture that a visible icon per line does not make the list noisy."
   - E3's copy icon SHALL be visible at all times, desktop and phone, without hover or focus.
   - Every other `Copyable` use SHALL keep showing its icon on hover or focus only (F14).
   - E3's copy icon SHALL use the secondary colour (`--ink-2`, as `.px-copy` today).
   - WHILE the device has no hover or a coarse pointer THE icon's touch target SHALL follow the existing size rule (24 px, `web/src/ui/link.css:128-134`).
   - E3's copy icon SHALL have the accessible name "Copy handle".
5. E3's tooltip and accessible name SHALL give the full handle.
6. E3 SHALL never break inside itself; its icon SHALL never wrap away from it (F14). A line MAY break before E3.
7. Every place H1-H25 SHALL use E3, through `Who`, `Segs` and E1 md included. H2 SHALL follow the proposal in the handle inventory or a design choice that keeps E3 on one line.
8. Handles inside markdown a person or agent typed (H26) SHALL stay as typed: full text, link and copy as today.
9. H27 shows no handle and SHALL stay a button.
10. Command line output SHALL NOT change (NG3).
11. E3 SHALL keep its width whether or not the copy icon shows (F14).
12. Dispatch and task ids (H28-H30) and the worktree path (H33) SHALL stay whole with `Copyable` or `PathLink` as today. Foreman answer to Q1: "no. The ruling names terminal handles. ctx_ and task_ ids are short, stay whole with Copyable as today."
13. The design SHALL include a picture of a dense list with E3 on every line (item History, Assignments table or project History) showing that a visible icon per line does not make the list noisy.

## Constraints

- Display only: no API, CLI, store or protocol change (NG1, NG3).
- Size: no new entry import or preload path without asking (web size rule); `codex.png` loads like the other logos, only where shown.
- Pictures for the design: headless Playwright, pnpm with scratch store and cache, scratch data dir, repo fakes only. Never the real pernixd, `~/.pernix`, orca, claude, agy or opencode. At most 1600 px wide.
- axe checks stay green on every changed page.
- it_1fecbd6608 owns card priority and size icons: E1 does not change them.

## Changelog

- 2026-12-26: first draft.
- 2026-12-26: Q1 closed as O1 (foreman: K26 stays; R8.4-R8.6 phone and K26 picture for the design). Q2 closed: design decides, foreman's lean in R2.3. R7.1 rewritten: field shows an unlisted model, typing one is it_55cd94a589. R4.4 added for "by …" sentences.
- 2026-12-26: second-agent inventory check applied, it_4dffe2cdb3 re-read at `d8d70baf6`. Added M1-M7, M9, M10 as P33-P41 with pictures (P41 text only). Fixed W1-W9 (branch state, P19 lines, P17, P27, P9, P10, P7/P8, P1, P14). Notes taken: picker labels from Orca (F5, P6, P21), P12 suggested rows (R2.10), role words (F12), `agy` without `logoFor` (R6.3). Rejected M8: pause data holds a role, no agent id (`PauseView.by`, `AgentSeen.who`), showing one needs new data (NG1); moved to F12. Rejected M11: a terminal handle names no agent; moved to F12. Inventory now 41.
- 2026-12-26: amended after the human's answer on the design (th_7be6771deb, not an approval). Rulings quoted (effort hints, handles) and foreman changes 1-4 applied: R2.6 bars only with tooltip and spoken value, word only outside `LEVELS` (replaces D6); R3.5 side by side for every agent with short locked text and one helper line, stacking rule removed; R2.11, R2.12 tile shape and bar alignment; R2.13, Requirement 10 E3; handle inventory H1-H30 (R1.4, R1.5); G1, G2, R9.1 updated; F13-F17 added; Q1, Q2 open.
- 2026-12-26: Q1, Q2 closed by the foreman's answer (R10.4 always-visible quiet icon "Copy handle" for E3 only, R10.12 ids stay whole, R10.13 dense-list picture). Second-agent handle check applied: added M1 as H31, M2 as H32, M3 as H33 (path, not E3); fixed W1 (H9 render lines) and W2 (card foot is not `Assignee`); H27 branch lines and no-answer footer noted. Rejected: none. Inventory now 33 (H1-H33).
