---
status: approved
createdAt: 2026-12-20T12:32:57Z
updatedAt: 2026-12-20T20:11:27Z
approvedAt: 2026-12-20T20:13:10Z
---

# Requirements: Settings page, one column with headings at the left

**Spec ID:** 2026-12-20-settings-layout
**Item:** it_16051212eb

## Introduction

Settings page gets layout B of Spike it_9dccbb884b: one column, group heading at the left, rows at the right, thin lines between groups, no panels. Switches save at once. Numbers save with Enter or Save, without a confirmation question.

Item description is binding. Picture = `direction-B.png`, report = `report.md`, both attached to the item. Where report and item differ, item wins. "(decided here)" marks behaviour neither fixes.

Terms: **group** = heading, help text and rows. **Row** = one setting, role or address. **Own value** = agent set at the level chosen in "Applies to". **Desk** = session that may change network access (`ListenView.desk`). **Phone** = below 640 px.

## Facts

State after merge of it_41b769506c (merged as 9e6fafde):

- **F1.** Title row gets an icon button "Ask the foreman to change settings", icon `send`, disabled while not connected (`web/src/system/SettingsPage.tsx:67-76`). Report's bubble icon and name "Message the foreman" are not what is built.
- **F2.** Foreman may change cards per column on the human's word, with `pernix settings cards-per-column <n> --quote "<verbatim>"` (its R7.4, R7.5, R7.8, `crates/pernix-engine/src/core.rs:4007-4047`). Auto Merge and Auto Approve default stay with the human only (`crates/pernix-api/src/routes.rs:1684`, `:1847`). Values can change while the page is open, the two defaults by the human in another window, on the phone or by command. Human's own calls stay as they are.

What the page shows and does today. Files in `web/src/system/` unless named:

| # | Today | After |
| --- | --- | --- |
| F3 | Title "Settings" takes focus after navigation (`SettingsPage.tsx:51-53`) | Stays |
| F4 | Banner "Can't load the settings" / "Can't refresh the settings. Showing the check from …" with Retry (`SettingsPage.tsx:66-80`). It is about the limit only: other cards read for themselves | Moves to limit row (R4.5, R4.6) |
| F5 | Limit: number 1 to 99, "3 of 5 items" (`Limit.tsx:14-40`) | Stays, count moves to help text |
| F6 | Cards per column: number 1 to 99, follows the board, 7 from an older pernixd (`CardsPerColumn.tsx:8-15`) | Stays |
| F7 | Both numbers: error "Enter a whole number from 1 to 99.", also on `bad-request`. `07` counts as 7 (`model.ts:28`, `:353`, `NumberSetting.tsx:87-91`) | Stays |
| F8 | Both numbers: "Set" button, "Change the value to save", confirmation, message "… set to n." (`NumberSetting.tsx:117-147`) | Goes, replaced by R3 |
| F9 | Value changed elsewhere replaces typed text (`NumberSetting.tsx:47-52`) | Stays |
| F10 | Auto Merge, Auto Approve: On and Off radios, save at once, no question (`AutoMergeDefault.tsx:69-107`) | Stays, as switch |
| F11 | Text that changes with On and Off, "Changed … in the web app", message "… default set to On." (`AutoMergeDefault.tsx:28-42`, `:78`) | Goes, replaced by help text and "Saved" |
| F12 | Older pernixd: "Update pernixd to set the Auto Merge default" / "… Auto Approve default", no control (`AutoMergeDefault.tsx:20-22`, `:65`, `:82`). Limit missing: no limit card (`SettingsPage.tsx:84-98`) | Stays |
| F13 | Refusal shows pernixd's rule, for example "Only you may change Auto Merge." (`AutoMergeDefault.tsx:83`, `NumberSetting.tsx:92`) | Stays, in the row |
| F14 | Lost reply: one retry with the same key (`model.ts:22-25`) | Stays |
| F15 | Default agents: "Applies to" with "All of Pernix" and each project, five roles, source of each value (`RoleDefaults.tsx:91-133`) | Stays, "Applies to" moves under the heading |
| F16 | Role shows agent, exact model id, effort as text (`web/src/assign/model.ts:80-83`) | Short model name, rest stays reachable (R5.2) |
| F17 | "Change" opens dialog with Agent, Model, Effort, agent list notices and Retry (`web/src/assign/RoleRows.tsx:132-160`, `Pickers.tsx:87-117`) | Stays |
| F18 | "Clear" button in the row, no question (`RoleRows.tsx:113-125`) | Moves into dialog as "Use default" |
| F19 | Saving an unchanged agent sends nothing. After a failed save, going back to an inherited value sends a clear (`RoleRows.tsx:77-87`) | Stays |
| F20 | Messages "Agent saved." and "Agent cleared.", pernixd's summary for a project, notice when only some repos hold it (`RoleDefaults.tsx:82-88`, `:122-124`) | Stays |
| F21 | Project without an open repo: "No repo of this project is open on this machine.", buttons off (`RoleDefaults.tsx:23`, `:125-131`) | Stays |
| F22 | Network access: this computer's address, added addresses with network name, reason when one does not work, "Unencrypted connections allowed" (`Network.tsx:125-136`, `net.ts:7-15`) | Stays, wording T13, T14 |
| F23 | Desk: "Pair a device" only on an address that works, link, QR code, Copy link, New link, Close, "Link expired" (`Network.tsx:137-199`) | Stays |
| F24 | Desk: "Remove", no question (`Network.tsx:144-151`) | Stays, asks once |
| F25 | Desk: add form always open: list, "Custom address", warning, box to tick, reason why Add is off (`Network.tsx:203-252`) | Stays, opens with "Add an address" |
| F26 | Network refusals show pernixd's text (`Network.tsx:27`, `:154-158`, `:241-245`). Older pernixd: "Update pernixd to change network access" (`:57-61`) | Stays |
| F27 | Other device: list, no buttons, one sentence (`Network.tsx:253-255`). pernixd refuses changes there too (`crates/pernix-api/src/routes.rs:489-509`) | Stays |
| F28 | Not connected: controls off, "Reconnect to send." once (`SettingsPage.tsx:82`, `NumberSetting.tsx:125`) | Stays, wording T18 |

More:

- **F29.** Limit counts items in Specifying or In Progress with an open agent assignment, plus starts under way (`crates/pernix-engine/src/core.rs:3753-3782`). Foreman may go over it for an urgent request or on the human's word (`src/pernix/agents/pernix-foreman.src.md:179`).
- **F30.** Auto Approve On covers requirements, design, test cases and tasks of a Spec, test cases of a Task, nothing of a Spike (`crates/pernix-model/src/item.rs:112-122`, `src/pernix/agents/pernix-foreman.src.md:189`).
- **F31.** Auto Merge On replaces only the human's merge permission. Foreman's approval, green checks and no conflict are still needed (`crates/pernix-rules/src/deps.rs:244-296`).
- **F32.** Role counts as set when an entry exists, also one equal to the default (`RoleDefaults.tsx:28-38`).
- **F33.** Limit, cards per column and agents follow changes made elsewhere while the page is open (`poll.ts:8`, `CardsPerColumn.tsx:6`, `RoleDefaults.tsx:63-64`). The two switches are read once, when the page opens (`AutoMergeDefault.tsx:62-67`). Changes with R3.11.
- **F34.** `RoleRows` also serves the item page (`web/src/item/RoleAgents.tsx:45`). `system.css` also serves the System page.
- **F35.** `--control` reaches contrast 1.4 to 1.8, `--ink-3` at least 3.6, on page background and field background, light and dark (calculated from `web/src/ui/tokens.css`).
- **F36.** Phone size of the switch is 44 x 24 px (`web/src/ui/toggle.css:37-41`).

Report's table "Every text" checked. Corrected texts in **bold** replace the report's:

| # | Place | Result |
| --- | --- | --- |
| T1 | Items | True (`item.rs:101`, `:112`). Auto Approve and Auto Merge are defaults: an item can have its own. |
| T2 | In-progress limit | "only" is false, Specifying counts too (F29). **The foreman starts new items while agents specify or build fewer than this. Now: 0.** |
| T3 | Auto Approve | Test cases missing, Tasks covered too (F30). **The foreman approves requirements, design, test cases and tasks for you.** |
| T4 | Auto Merge | An item is finished only after its merge (F31). **Pull requests the foreman approved merge without waiting for you.** |
| T5 | Cards per column | Button says "Show 23 more" (`web/src/board/Column.tsx:64`). **A column shows this many cards, then "Show n more".** |
| T6 | Default agents, all of Pernix | A set role need not differ (F32). **What each role starts with. 2 of 5 are set for all of Pernix.** |
| T7 | Default agents, project | True. What each role starts with. 1 of 5 is set for this project. |
| T8 | Role rows | True: Set for all of Pernix / Set for this project / From all of Pernix / Built-in default / Default: Opus, medium. "Default" is the value that applies after "Use default" |
| T9 | Agent dialog | True. Title "QA agent for all of Pernix" or with the project's name. Used from the next start. A running agent does not change. Use default: Opus, medium / Cancel / Save |
| T10 | Network access | List also holds this computer's address. **The addresses where you can open Pernix, on this computer and on other devices.** Other device: **The addresses where you can open Pernix.** |
| T11 | First address, desk | True. This computer / Always on |
| T12 | First address, other device | "This computer" is false there. **Computer running Pernix** / Always on |
| T13 | Not encrypted | True: pernixd stores the permission only for a non-Tailscale address (`crates/pernix-engine/src/listen.rs:74`) |
| T14 | Other device | True. Change this on the computer running Pernix. |
| T15 | Pairing | True, 60 s (`crates/pernix-api/src/auth.rs:17`). Works once, for 60 seconds. / Link expired |
| T16 | Adding | True. Today's "Custom address", "Pick or type an address" and "Tick the box to allow unencrypted connections" are missing in the report and stay |
| T17 | Not saved, wrong number | True. Not saved. Press Enter or Save. 1 to 99. / Enter a whole number from 1 to 99. |
| T18 | Not connected, no banner | Nothing is sent here. **Reconnect to save.** |
| T19 | Error on saving | "still 3" is true only when pernixd answered: R3.8, R3.9 |
| T20 | Error on loading | True. Can't load network access. Same form for the others: Can't load the in-progress limit. / Auto Approve. / Auto Merge. / cards per column. / the default agents. |

## Goals

- **G1.** Page looks like the picture at 2560, 1440 and 390 px, light and dark.
- **G2.** Each setting is changed and its result read in its own row.
- **G3.** Every text on the page is true.
- **G4.** Nothing a person can do today is lost.

## Non-goals

- **NG1.** pernixd, CLI, stored data, new settings.
- **NG2.** Dialog of the foreman button, its icon and name (it_41b769506c).
- **NG3.** Field edges in the rest of the app (it_873baf3032).
- **NG4.** Navigation inside the page.
- **NG5.** Look of the System page and of agents on the item page, "Clear" there included.

## Requirements

### Requirement 1: page and groups

1. THE page SHALL show four groups in this order: Items (In-progress limit, Auto Approve, Auto Merge), Board (Cards per column), Default agents (Coordinator, Product, Architect, Team lead, QA), Network access.
2. WHILE the window is 1440 or 2560 px wide THE page SHALL show one column: heading, help text and "Applies to" at the left, rows at the right, thin line between groups and between rows, no panels. Column keeps a maximum width and stays at the left edge.
3. WHILE the page is shown on a phone THE heading, help text and "Applies to" SHALL stand above the rows of their group.
4. THE foreman button SHALL stand beside the title, on a phone at the right edge of the title row. Icon, name and behaviour as in F1.
5. THE page SHALL use the texts of the table above, corrected ones included. Count in T6 and T7: "1 of 5 is", else "n of 5 are". No role set: count sentence left out (decided here).

### Requirement 2: row

1. THE row of a number or switch SHALL show name and one help sentence at the left, control at the right.
2. THE switch SHALL show the word On or Off beside it.
3. WHILE a row is saving THE row SHALL show "Saving…" beside its name. WHEN pernixd confirms THE row SHALL show "✓ Saved" there, which goes away by itself or with the next change of that row. No other part of the page moves.
4. "Not saved" and errors SHALL stand under their own row only. Other rows stay usable.
5. These two kinds of row show no message at the screen edge any more.

### Requirement 3: saving

1. WHEN a switch is pressed THE app SHALL save at once, without a question.
2. WHEN the typed number differs from the saved one THE row SHALL show the field with coloured edge, the text T17, Cancel and Save. Typing alone saves nothing.
3. WHEN Enter or Save is pressed with a valid changed number THE app SHALL save it once, without a question.
4. IF the typed text is no whole number from 1 to 99 THEN THE row SHALL show the error of T17, Save is off, Enter sends nothing, Cancel works.
5. WHEN Cancel or Escape is pressed THE field SHALL show the saved value again and the line under the row goes.
6. WHILE a row is saving THE row SHALL accept no second change.
7. WHEN the limit is saved THE board and other open pages SHALL follow as today.
8. IF pernixd answers with a refusal or an error THEN THE row SHALL show today's reason (F7, F13) or "Couldn't save.", then which value holds: "The limit is still 3.", "Cards per column is still 7.", "Auto Merge is still on.", and "Try again". Switch shows the saved value, number field keeps what was typed and has Cancel. Range error and older pernixd (F12) show their text alone.
9. IF no answer comes after the retry of F14 THEN THE app SHALL read the value again. New value is stored: row shows "Saved". Old value is stored: as R3.8. Read fails too: "Can't reach pernixd. The change may have been saved." with "Try again" (decided here).
10. WHEN "Try again" is pressed THE app SHALL send the same value again.
11. WHEN Auto Merge or Auto Approve is changed elsewhere while the page is open THE switch SHALL show the new value after the page's next refresh, without reload. Refresh = same occasions as for the limit (F33), with today's read of each switch.
12. IF a read of a switch began before its save ended (answer, or none after the retry of F14) THEN that read's answer SHALL not change the switch, also when it arrives after "Saved".
13. A value taken over by R3.11 SHALL show no "Saved" and move no focus. IF such a read fails THEN the switch SHALL keep its value.

### Requirement 4: loading, errors, offline

1. WHILE values load THE page SHALL show all names and help texts, without counts, grey bars for values, and controls off.
2. IF one read fails THEN only the rows of that read SHALL show T20 with "Retry". Other rows work. Cards per column has no Retry of its own, because its value comes with the board (decided here).
3. IF the code of the agents group cannot be loaded THEN THE group SHALL show the same error with "Retry".
4. Older pernixd: F6, F12 and F26 SHALL hold. A limit that pernixd does not send has no row.
5. IF the limit was read before and a refresh fails while connected THEN THE row SHALL keep the value and show "Can't refresh the limit." with today's age of the check and "Retry".
6. Today's banner about settings (F4) SHALL not be shown.
7. WHILE pernixd is offline THE page SHALL show the app's banner, readable last values, and every control off, "Applies to" and the foreman button included. No row adds an error of its own.
8. WHILE not connected and no banner is shown THE page SHALL show "Reconnect to save." once.
9. WHILE not connected THE typed number SHALL stay, and can be saved after reconnecting.

### Requirement 5: default agents

1. Own value SHALL be marked by a coloured bar, "Set for all of Pernix" or "Set for this project", and "Default: …" below it. Other rows say "From all of Pernix" or "Built-in default" in grey.
2. THE row SHALL show agent logo, short model name and effort as bars and word, as board cards do (`modelLabel`). Agent name and exact model id SHALL be in the tooltip and in what a screen reader hears. No model set: agent's name. No effort set: no bars, no word.
3. WHEN "Change" is pressed THE dialog SHALL open with the role's agent, model and effort, on a phone as bottom sheet. Nothing is saved before Save or "Use default".
4. WHILE the role has an own value THE dialog SHALL offer "Use default: …", naming the value that then applies: for a project the one of all of Pernix if set, else the built-in one.
5. WHEN "Use default" is pressed THE app SHALL remove the own value with the command that "Clear" sends today, without a further question.
6. IF saving or "Use default" fails THEN THE dialog SHALL stay open with the choice kept, and the reason is shown.
7. WHEN a project is chosen THE group SHALL show that project's values. F19, F20 and F21 SHALL hold.
8. "Clear" SHALL not be in the rows of this page.

### Requirement 6: network access

1. THE group SHALL show one row per address: network name if known, address with port, "Not encrypted" where allowed (T13), and today's reason if it does not work. First row is T11 or T12.
2. WHILE desk THE rows SHALL have "Remove", and "Pair a device" if the address works. Last row is "Add an address".
3. WHEN "Pair a device" is pressed THE link, QR code, Copy link, New link, Close and T15 SHALL show under that address. One address at a time, as today.
4. WHEN "Add an address" is pressed THE form SHALL open in its place with Add and Cancel. Choices, warning, box to tick and reasons as today (T16). Cancel and Escape discard the entry. After a successful Add the form closes.
5. WHEN "Remove" is pressed THE app's usual confirmation SHALL ask "Remove 192.0.2.10?" with "Devices that use this address lose the connection." Only its "Remove" removes. Cancel, Escape and close change nothing.
6. IF pernixd refuses an add, pairing or removal THEN its text SHALL show where the person acted: in the form, under the address, in the confirmation. Entries stay.
7. WHILE not desk THE group SHALL show the same addresses without any button, form or pairing link, and a last row with a lock and T14.

### Requirement 7: keyboard, focus, screen reader

1. Every action of this page SHALL work by keyboard alone, in reading order, with a visible focus mark.
2. Focus SHALL go to: the number field after Save, Enter, Cancel, Escape and "Try again" of a number; the switch after "Try again" of a switch; the row's "Change" after the agent dialog closes for any reason; the Address field when the add form opens; "Add an address" after Add, Cancel or Escape of the form, and after an address is removed; that address's "Remove" after a cancelled removal; "Pair a device" after Close.
3. IF a focused control disappears in another way THEN focus SHALL move to a control or heading of the same group.
4. WHEN Escape closes a menu THE form or dialog behind it SHALL stay open.
5. A screen reader SHALL hear: each group as a named region with heading; switch as switch with name, help text and on or off once; number field with name, help text and error; role with name, agent, exact model, effort and source; each button with its target, for example "Change QA agent", "Remove 192.0.2.10", "Save in-progress limit".
6. "Saving…", "Saved" and "Not saved" SHALL be announced politely, errors at once, each once and with the setting's name.
7. No state SHALL be shown by colour alone.

### Requirement 8: look and size

1. At 390 px THE page SHALL not scroll sideways in any state, with an IPv6 address, a long project name, a long model id, and the add form and pairing link open.
2. On a phone every control SHALL have a touch area of at least 44 x 44 px, switch and checkbox included. Switch keeps its drawn size (F36).
3. On this page, its agent dialog included, edge of fields and selects, switched-off switch and edge of an unticked checkbox SHALL reach contrast 3:1 against their background. So do switch on, its knob in both positions, and effort bars. Controls that are off are exempt.
4. Text SHALL reach 4.5:1 in light and dark, on the page background too.
5. The rest of the app SHALL look as before (NG3, NG5).
6. The PR SHALL report the web build's size numbers: entry and each changed part, before and after, against `main` with it_41b769506c.

## Constraints

- Build starts after it_41b769506c is merged. Facts from its branch are checked again then.
- Same commands, limits and checks as today. No route, type or stored value changes.
- `web/scripts/size-limits.mjs` and the entry's static imports follow the repo's rules. No functionality is cut for size.
- Only needed tests, none that depend on time. How long "Saved" stays is a design value and has no test. For R3.11 to R3.13 one existing test may be extended.
- Tests that check removed behaviour (F8, F11, F18, F24) change with it. All others stay green.
- `docs/architecture/assignee-ui.md` describes the new page and holds the report's rules for adding a setting, without rule 7.
- No UI text that exposes internal switch state. No new dependency. Item's "Rules for this repo" apply.

## Changelog

- 2026-12-20: first version.
- 2026-12-20: Q1 ruled by the foreman: switches follow changes made elsewhere. R3.11 to R3.13 added, F33 adjusted.
- 2026-12-20: it_41b769506c merged as 9e6fafde, human's ruling: foreman may change cards per column with `--quote`, not Auto Merge or Auto Approve default. Facts intro, F1 and F2 adjusted.
