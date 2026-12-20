---
status: approved
createdAt: 2026-12-20T10:54:03Z
updatedAt: 2026-12-20T18:46:31Z
approvedAt: 2026-12-20T18:46:59Z
---

# Requirements: Message the foreman from the web app

**Spec ID:** 2026-12-20-foreman-messages
**Item:** it_41b769506c

## Introduction

Human writes to foreman from the web app, with text and screenshots. "New item" opens a dialog for it. Settings page gets a button for the same dialog. Pernix stores the message, wakes the foreman, and shows what became of it.

Item description is binding. "(decided here)" marks behaviour the item does not fix.

Terms: **message** = one submitted text with images, kind `new item` or `settings`. **Question** = foreman asks about a message. **Result** = foreman's closing text.

## Facts

Foreman and doorbell:

- **F1.** pernixd can nearly know that a foreman runs. It treats a terminal as foreman when its agent coordinates an Orca Run and has no unsettled worker dispatch (`crates/pernix-engine/src/verify.rs:152-185`). Limits: coordinators of non-Pernix Runs also match. A foreman counts only once it has its Run (`src/pernix/agents/pernix-foreman.src.md`, First action 2-4). Nothing is known while Orca is down.
- **F2.** A Pernix foreman sets a stored board subscription at start: `pernix watch --board --drain` (same file, First action 5). Other Run coordinators have no reason to. F1 plus this subscription identifies a Pernix foreman.
- **F3.** Events reach an agent only if its subscription started before the event (`crates/pernix-engine/src/watch.rs:269-284`). A foreman started later does not get earlier events.
- **F4.** Watch events belong to an item: identity is item, key, group (`crates/pernix-model/src/wire.rs:1773-1777`). Project changes ring no doorbell for that reason (`src/pernix/skills/pernix/SKILL.src.md:74`).
- **F5.** Doorbell: owed events are journaled, survive a restart, and ring the agent's Orca mailbox, with one reminder after 30 min. Agent runs `pernix watch --drain` (`docs/architecture/watch-doorbell.md`, Flow). An unreachable foreman shows only in the daemon log (same file, Limits).
- **F6.** `--drain` acknowledges what it printed. A foreman that loses its context after that does not see the line again.

Human or agent:

- **F7.** UI listener: every request needs a session cookie, actor is always the human (`crates/pernix-api/src/routes.rs:431-443`). CLI listener: the human or a verified agent (`routes.rs:444-450`, `:780-851`). Only the human can mint a session link (`routes.rs:1001-1007`).

Images and text:

- **F8.** Uploads are per item: bytes are staged in that item's repo (`crates/pernix-engine/src/core.rs:2902-2917`). Saving a post moves them into the item's folder as attachments (`crates/pernix-rules/src/threads.rs:1`, `crates/pernix-store/src/item_io.rs:925`). Staged bytes are deleted after 24 h (`crates/pernix-engine/src/sched.rs:22`). No place exists for an image without an item. The create page cannot take images before the item exists (`web/src/form/MainPanel.tsx:149`).
- **F9.** Image limit 10 MiB, PNG, JPEG, GIF, WebP (`crates/pernix-model/src/attachment.rs:12`, `crates/pernix-api/src/upload.rs:13-34`). Post text limit 65536 bytes, quote limit 8192 bytes (`crates/pernix-model/src/text.rs:227-234`).
- **F10.** Unsent thread text lives in page memory, not in browser storage (`web/src/threads/ComposerStub.tsx:33-34`). A retry reuses key and text, so no second post (`web/src/threads/send.ts:76`).
- **F11.** Below 640 px a dialog becomes a bottom sheet (`web/src/ui/Overlay.tsx`, `web/src/ui/media.ts:3`). Rotating a phone can swap the two and rebuild the content.

Quotes and settings:

- **F12.** The foreman needs a human quote to: create an item in Planned (`crates/pernix-rules/src/transition.rs:149`), record a verbal doc approval (`crates/pernix-rules/src/docs.rs:299`), abandon an item a human approved (`crates/pernix-rules/src/table.rs:376-386`), change a priority the human set (`crates/pernix-rules/src/fields.rs:108-109`), replace an agent the human set on an item (`crates/pernix-rules/src/role_agent.rs:89`), set a project or global role agent (`crates/pernix-rules/src/project.rs:246-248`, `core.rs:2800-2801`). Item and project rulings are quotes themselves. Pernix checks a quote's size, not its origin (`text.rs:214-223`).
- **F13.** In-progress limit: human or foreman, no quote (`core.rs:3800-3813`). Human only: Auto Merge default, cards per column, network access, Auto Approve default (`routes.rs:1655`, `:1690`, `:1740`, `:1825`). Network access also refuses sessions from other devices (`routes.rs:490-509`).

Web app:

- **F14.** "New item" is in three places: top bar (`web/src/shell/TopBar.tsx:63-70`), phone header (`web/src/shell/MobileHeader.tsx:42-50`), empty board (`web/src/board/BoardPage.tsx:414-421`). The first two are disabled while not connected. No keyboard shortcut opens the create page.
- **F15.** Create page preselects a project when the board is filtered to exactly one (`web/src/form/state.ts:124`).
- **F16.** "Needs you" and its count read only items with a `waiting-human` flag (`web/src/needs/model.ts:21-39`, `web/src/live.ts:206-208`).
- **F17.** Address `/system#start-a-foreman` opens the card that shows how to start a foreman (`web/src/system/foreman.ts:3`, `web/src/system/SystemPage.tsx:92`).

## Delivery: options compared

| | O1: thread without item | O2: Draft item at once | O3: small record of its own |
| --- | --- | --- | --- |
| New | Home for threads outside items, upload without item, watch identity without item, place to answer | Title, project and repo made up by Pernix | Record store in the data dir, upload without item, watch identity without item, place to answer |
| Breaks | Threads, read marks, flags, links and commands all expect an item and its repo | Settings message has no project or repo. Junk items on the board. Message and screenshots go into the repo's git history. One message for two items leaves one to abandon. Human asked that the foreman creates the item | Nothing existing. Watch lines gain one that names no item |
| Question | Thread reply, once a page for it exists | Item thread, works today | One question and answer on the message |

**Recommended: O3.** O2 is the least code for "New item" but cannot carry a settings message. O1 needs all that O3 needs, plus changes to every thread feature, for a chat that is out of scope.

## Goals

- **G1.** Human reaches the foreman from the web app, also from a phone, without a terminal.
- **G2.** No submitted message is lost or doubled.
- **G3.** Human sees the outcome of each message and can answer a question about it.
- **G4.** Foreman does his whole part with `pernix` commands.

## Non-goals

- **NG1.** Chat, message edit or withdrawal, read receipts, images in an answer.
- **NG2.** New Settings page layout. Separate item.
- **NG3.** Unsent text after a page reload or closed tab. Browser asks first (R2.7).
- **NG4.** A command that sends a message. The human at a terminal talks to the foreman there. An agent must not send one.
- **NG5.** Checking quotes against messages. Quotes work as today (F12).
- **NG6.** Messages in git or on another computer. They stay on the computer that runs Pernix, like settings.
- **NG7.** Several foremen. The rule "one foreman only" stays.
- **NG8.** Copying dialog text into the create page.

## Requirements

### Requirement 1: ways into the dialog

1. WHEN the human presses "New item" in the top bar, phone header or empty board THE app SHALL open the message dialog over the current page, address unchanged.
2. THE "New item" dialog SHALL have a small link "Create manually" to `/items/new`.
3. THE Settings page SHALL have an icon button in its title row that opens the same dialog for settings, without "Create manually". Spoken name and tooltip: "Ask the foreman to change settings".
4. `/items/new` with and without `?from=`, links to it opened in a new tab, and the edit form SHALL work as before.
5. WHILE not connected THE three "New item" entries and the Settings button SHALL be disabled. The empty-board entry is new in this (decided here).

### Requirement 2: dialog

1. THE dialog SHALL use the app's Markdown editor with toolbar, preview, and images by paste, drop and file picker, as in threads.
2. IF the board is filtered to exactly one project THEN THE "New item" dialog SHALL show that project's name and send it with the message. Otherwise, and for settings, it sends none (decided here).
3. WHILE text is empty or only spaces, or an image is uploading or failed, "Submit" SHALL send nothing. A failed image has Retry and Remove.
4. IF text or image is over the limit (F9) THEN THE dialog SHALL say so, send nothing, and keep the text.
5. WHEN the dialog closes unsent, the screen rotates, or the human moves to another page in the app THE app SHALL keep text and images. Reopening shows them. "New item" and settings keep separate texts.
6. WHEN the message is stored THE app SHALL clear that text.
7. WHILE unsent text or images exist, reloading or closing the tab SHALL bring the browser's own warning.
8. WHILE offline THE dialog SHALL stay open and editable, with "Submit" disabled and the app's usual reconnect text.
9. THE dialog SHALL work by keyboard alone: focus starts in the text, Tab stays inside, Escape closes, focus returns to the opener.
10. THE dialog SHALL fit 390 px: no sideways scroll, touch areas at least 44 by 44 px, "Submit" reachable with the keyboard open and with long text.
11. Errors, sending, sent and "no foreman" SHALL be announced to screen readers. Text contrast at least 4.5:1, icons 3:1, light and dark.

### Requirement 3: send and store

1. WHEN "Submit" is pressed THE dialog SHALL stay open until pernixd confirms that text and images are stored on disk. Then it closes and the app says "Sent to the foreman." with a link to the messages (R5).
2. A stored message SHALL survive a pernixd restart with text, images, time, kind, project and state.
3. IF the send fails or no answer comes THEN THE dialog SHALL say it could not send, keep text and images, and offer "Retry". Until pernixd answers, text is read-only, so a retry is the same message (decided here).
4. Repeated sends of the same message SHALL store one message and wake the foreman once, also when pernixd stored the first but its answer was lost, and after a pernixd restart.
5. IF pernixd refuses the message THEN THE dialog SHALL show the reason and make text editable again.
6. pernixd SHALL accept a message, and an answer to a question, only from a signed-in web app session, on this computer or a paired device. From the CLI listener it refuses everyone, agents and foreman included.

### Requirement 4: delivery to the foreman

1. WHEN a message is stored, or the human answers a question, pernixd SHALL wake the running foreman with the existing doorbell, same subject and body. The count includes it.
2. `pernix watch --drain` SHALL print one line per message and per answer, with message id, kind, `by=human`, the start of the text and the command that reads it. Delivered once by the existing acknowledge rules.
3. A foreman started after the message was stored SHALL get every unfinished message with its first board drain (F3).
4. Only a foreman SHALL get these lines. Coordinators and workers do not.
5. WHILE no foreman runs THE message SHALL wait without time limit.
6. WHILE pernixd sees no running foreman (F1, F2) THE dialog SHALL show, before and after Submit: "No foreman is running. Your message waits until you start one." with a link "Start a foreman" to `/system#start-a-foreman`. Submit still works.
7. IF Orca is not answering THEN THE dialog SHALL say "Can't tell if a foreman is running. Your message waits until one reads it." with the same link.
8. The link SHALL keep unsent text (R2.5).

### Requirement 5: what the human sees later

1. "Needs you" SHALL have a section "Messages to the foreman" with each message's text start, time and state: "Waiting for the foreman", "The foreman asks you" or "Done". Questions first, then waiting, then done, newest first. No messages: no section (decided here).
2. WHEN a message is opened THE section SHALL show full text, images, question and answer history, and result.
3. A result SHALL show the foreman's text and a link to each item he named.
4. WHILE a question is open THE section SHALL offer a text field and "Answer". The message counts in the "Needs you" number until answered.
5. R2.3, R2.4, R2.8, R3.3 and R3.4 SHALL hold for an answer. Answer is text only, at most 8192 bytes, so it fits a quote.
6. WHEN the foreman asks or finishes THE open app SHALL show it without reload, number included.
7. THE section SHALL keep every unfinished message and at least the 20 newest done ones (decided here).
8. THE section SHALL meet R2.9 to R2.11 where they apply.

### Requirement 6: what the foreman can do

1. `pernix` commands SHALL let the foreman list unfinished messages, read one, ask a question and finish it with a result. Each has `--json`. Names: design.
2. Reading one SHALL give full text unchanged, time, kind, project, history, and for each image a local file path that `pernix item attach` accepts.
3. Asking SHALL take a text of 1 to 8192 bytes. One question is open at a time. A second is refused until the first is answered.
4. Finishing SHALL need a result text of 1 to 8192 bytes and take zero or more item ids, each of which must exist. It also works while a question is open, and for a message he declines, with the reason as result (decided here).
5. A finished message SHALL accept no question, answer or second result. Repeating the same command with the same `--key` changes nothing.
6. Asking and finishing SHALL be refused to every caller that is not the foreman.
7. Message or answer text SHALL be usable word for word as `--quote` wherever F12 or R7.5 needs one. Over 8192 bytes, the foreman quotes a part word for word.

### Requirement 7: settings through a message

1. The foreman SHALL carry out a settings message for the in-progress limit and, with the message as quote, for the agent per role and cards per column. No settings command takes a message id.
2. WHEN he changed a setting, THE result SHALL name the setting, old and new value.
3. IF a message asks for the Auto Merge default, the Auto Approve default, network access or another setting the foreman may not change THEN he SHALL leave that setting unchanged and finish with a result that names the page or command with which the human changes it. IF the same message also asks for allowed settings THEN he SHALL change those, and the one result names both: what he changed (R7.2) and where the human changes the rest.
4. Split (Q1): the foreman SHALL be able to change in-progress limit, agent per role and cards per column on the human's instruction, also outside a message. Auto Merge default, Auto Approve default and network access stay with the human only: pernixd refuses every agent, foreman included, as today (F13).
5. pernixd SHALL accept the foreman's change of cards per column only with the human's words: `pernix settings cards-per-column <n> --quote "<verbatim>"`, with the quote rules of the global agent per role (F12). It SHALL keep the words with the change, with new value, time and who made it, readable later by command. The human sets it as today, without a quote.
6. Dropped 2026-12-20 (th_058124f203).
7. Dropped 2026-12-20 (th_058124f203).
8. IF a change of cards per column comes from the foreman without a quote, with a blank one or one over 8192 bytes, or from another agent, with or without a quote, THEN pernixd SHALL refuse it and leave the setting unchanged.

### Requirement 8: manual

1. THE foreman's manual SHALL say: read the message on its watch line. Decide the vehicle by "Routing a request". Create the item with the message as quote and attach its images. Ask on the message when something is unclear and no item exists. Once an item exists, ask on its thread. Finish with result and item ids.
2. THE manual SHALL tell the foreman to list unfinished messages at start and at every resume (F6), and not to act twice on one that already led to an item.
3. THE manual's "only way to reach the human is an item thread" SHALL name the question on a message as the one exception.
4. THE manual SHALL state the split of R7.4: in-progress limit by command, agent per role and cards per column with the human's words as quote, all three also when he asks outside a message. Auto Merge default, Auto Approve default and network access by the human only: the foreman names the page or command.
5. THE `pernix` skill and `pernix watch --help` SHALL describe the new commands and line. Plugin and binary change in the same PR. An older CLI or daemon refuses the other with the existing version message.

## Constraints

- No UI text that exposes internal switch state.
- Existing watch lines, doorbell text, threads and items behave as before. Settings too, except R7.5 for the foreman. The human changes every setting in the web app and with his own command as before, without a quote.
- Only needed tests, none that depend on time. Must be covered: no double message (R3.4), restart (R3.2), sender check (R3.6), late foreman (R4.3), cards per column check (R7.5, R7.8).
- Bundle: dialog and editor load on demand. Nothing new in the entry's static imports. Limits exceeded: ask the foreman with numbers.
- No new dependency. Item's "Rules for this repo" apply.

## Open questions

1. **Q1.** Ruled by the human 2026-12-20 (th_058124f203, replaces th_ec9ab576f9): "Let's make things simpler. Auto Merge default and the Auto Approve default stay as actions only I can make. The rest the foreman can also make on my instruction." Network access stays with the human, because it opens Pernix to other devices.

## Changelog

- 2026-12-20: first version.
- 2026-12-20: Q1 ruled. R7.1 to R7.4, R8.4 and Constraints changed, R7.5 to R7.8 added.
- 2026-12-20: R7.3 covers a message that asks for allowed and not allowed settings together.
- 2026-12-20: Q1 ruled again (th_058124f203). R6.7, R7.1 to R7.5, R7.8, R8.4, NG5 and Constraints changed, R7.6 and R7.7 dropped.
