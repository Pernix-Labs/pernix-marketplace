---
status: approved
createdAt: 2026-12-20T11:02:00Z
updatedAt: 2026-12-20T18:50:53Z
approvedAt: 2026-12-20T18:51:34Z
---

# Design: Message the foreman from the web app

**Spec ID:** 2026-12-20-foreman-messages
**Requirements:** [requirements.md](./requirements.md)

## Overview

- One record per message: folder `<data>/messages/<id>/` with `message.json` and its images. pernixd is the only writer.
- A message event (the message, or an answer) travels through today's watch as an `EventIdent` with the never-issued item id `it_0000000000`. Owing, ringing, acknowledging, restart and the journal format stay as they are. On the wire it is a frame and line type of its own, so no line shows that item id.
- What a foreman still has to get is worked out, not stored: events of unfinished messages minus what his watcher key acknowledged. This one rule covers a late foreman, a restart and a crash between store and ring.
- Web: the dialog lives in the `FormPage` chunk, which "New item" already prefetches. No new module in the entry, no new preload name.

```mermaid
sequenceDiagram
  participant W as web app
  participant D as pernixd
  participant O as Orca mailbox
  participant F as foreman
  W->>D: POST /api/messages/uploads (per image)
  D-->>W: Staged
  W->>D: POST /api/messages, Idempotency-Key K
  D->>D: images + message.json, fsync, rename
  D->>D: Watch::message -> owe -> bell op
  D-->>W: 200 MessageView, dialog closes
  D->>O: doorbell (today's subject and body)
  F->>D: pernix watch --drain
  D-->>F: message line, caught-up
  F->>D: ack (journal op ack)
  F->>D: pernix message show
  F->>D: pernix item create --key <message id>
  F->>D: pernix message finish --item <id>
  D-->>W: event: message -> section and count reread
```

```mermaid
stateDiagram-v2
  [*] --> waiting: submit (UI)
  waiting --> question: ask (foreman)
  question --> waiting: answer (UI)
  waiting --> done: finish (foreman)
  question --> done: finish (foreman)
  done --> [*]
```

## Code reuse

Engine and API:

- **Event identity, delivered set, acks** `EventIdent` (`crates/pernix-model/src/wire.rs:1773`), `Key::is_delivered`, `Op::Ack` (`crates/pernix-engine/src/journal.rs`): unchanged. Never-issued id: precedent in `render` (`crates/pernix-api/src/routes.rs`, `ItemId::from_raw([0; 5])`).
- **Doorbell** `owe`, `due`, `bell_job`, `fold_bell`, `ack` (`crates/pernix-engine/src/watch.rs`): unchanged.
- **Durable non-history lines** `notice` and the `notes` chain in `arm_finish` (`watch.rs`): pattern for C3. Live-send half of `notice` is split out and shared.
- **Foreman test** `TermIndex::is_foreman` (`crates/pernix-engine/src/verify.rs:152`), `late_foreman` (`crates/pernix-api/src/routes.rs:739`), stored `Key.board`.
- **Staged uploads** `attach::{stage, staged, staged_path, sweep}` (`crates/pernix-store/src/attach.rs:39-130`): take any dir. Re-exported from `pernix-store`.
- **Upload checks** `upload::{media, read_capped, check_magic}` (`crates/pernix-api/src/upload.rs`).
- **Atomic file write** `write_atomic` (`crates/pernix-engine/src/roots.rs:71`): works with a nested name.
- **Key replay** pattern `Core.creates` (`crates/pernix-engine/src/core.rs:391`, `:1616`).
- **Sender check** `only(&c, Listener::Ui)` as in `focus_terminal`, actor from `Who` (`routes.rs:431-443`).
- **UI push** `EventLog::project` (`crates/pernix-engine/src/events.rs`): same shape for the new event.

CLI: `PostArgs` body flags (`crates/pernix-cli/src/cli.rs:1232`), `Plan`, `FORMS`, `Shape`, exit codes (`crates/pernix-cli/src/exit.rs`).

Web:

- `MarkdownEditor` (`web/src/editor/MarkdownEditor.tsx`), `start`, `toNew`, `UploadRow` (`web/src/attach/upload.tsx`; `start` and `client/attachments.ts` `upload` take `null` instead of an item for the route without one), `Overlay` (`web/src/ui/Overlay.tsx`), page-memory drafts as in `web/src/threads/ComposerStub.tsx:33`, frozen retry as in `web/src/threads/send.ts:76`.
- `boardFilters` (`web/src/form/FormPage.tsx:116`): one selected project, also on pages without the filter in the address.
- `toast`, `Toast.action`, `RECONNECT` (`web/src/threads/title.ts`), `FOREMAN_HASH` target `/system#start-a-foreman`.

## Components and interfaces

### C1. Record types (`crates/pernix-model/src/message.rs`, new)

- `MessageId` = `Id<MessageK>`, prefix `ms` (`crates/pernix-model/src/id.rs`, `kinds!`).
- `Message { id, key, kind, at, project, text, images, asks, result }`, see [Stored record](#stored-record). `MessageKind { NewItem, Settings }`.
- `Message::state() -> MessageState`: `Done` with a result, `Question` when the last ask has no answer, else `Waiting`. Derived, never stored.
- `check_message_text`: `check_body` (65536 B) plus not blank. `check_message_note`: 1 to 8192 B, not blank, for question, answer, result.

### C2. Store (`crates/pernix-engine/src/messages.rs`, new)

Why a module: no existing file holds records outside items.

`Messages { list: Vec<Message>, keys: HashMap<IdemKey, MessageId> }`, loaded in `Core::new`, held by `Core`.

- `load(data)`: reads each `messages/ms_*/message.json`, builds `keys`, removes leftover `messages/tmp-*` folders, sweeps staged files older than 24 h. An unreadable record: one daemon log line, folder stays, record skipped.
- `stage(bytes, media)`: `attach::stage` into `messages/staged/`, images only.
- `submit`, `ask`, `answer`, `finish`: check, write to disk, then change memory. A failed write changes nothing.

`Core` methods of the same names add actor and channel checks, call `Watch::message` (submit and answer only) and `EventLog::message`.

Checks run in this order, so a retry always finds its first try:

1. Caller allowed.
2. Key already in this message's record (or in `keys` for submit): same content returns the stored view with no change, other content is `IdempotencyConflict`.
3. Text, items, images.
4. State: `Message { code }` refusal, see [Error handling](#error-handling).

`shortcut:` comment in code: messages are never deleted and their text stays in memory. Add pruning when the folder size matters.

### C3. Delivery (`crates/pernix-engine/src/watch.rs`)

- `pub const NO_ITEM: ItemId = ItemId::from_raw([0; 5])`. Identity of a message event: `item: NO_ITEM`, `key`: the message id as text, `group`: `0` for the message, `n` for its n-th answer.
- `Watch.messages: Vec<Got3>` = `(at, identity, frame)` of every event of every unfinished message. Filled after `Watch::load` in `Core::open_roots`, extended by submit and answer, cut by finish.
- `foreman(k, terms)` = key not human, `k.board` set, and a handle `h` of `k` with `terms.at(h)` present and `terms.is_foreman(h)`. Used for who gets lines (R4.4) and for presence (C4).

| Step | Change |
| --- | --- |
| `message(event)` | Push to `messages`. A foreman key with a live stream gets the frame, one still replaying gets it from `arm_finish`. One without a stream owes it: `owe` opens the cycle and wakes the lane |
| `orca()` | Every Orca change: each foreman key with no live stream and no `blind` cycle owes every event in `messages` that is neither delivered nor already owed |
| `arm_begin` | `Live.foreman` = `foreman()` with the request's own terms, after the arm's board argument applied |
| `arm_finish` | `Live.foreman` or `foreman()` now: `messages` join the frames like `notes`, filtered by `is_delivered`, in `at` order. Then owed `NO_ITEM` identities that were not sent leave `owed` |
| `State::compact` | Keeps `NO_ITEM` records whatever `keep` says |

- The last `arm_finish` step is needed: a message finished before its drain, or a key that is no longer foreman, would leave an owed identity that no drain can deliver. `ack` would open a new cycle each time and ring forever. Same treatment as `lost` items there.
- `arm` in `crates/pernix-api/src/watch.rs`: an agent that arms with `board=set` and is not foreman yet goes through `late_foreman` first. So a foreman who just created his Run gets the messages with his first drain, not with a later ring. Cost: at most 2.5 s, only on such an arm.

How the cases work out:

| Case | Why it holds |
| --- | --- |
| Late foreman (R4.3) | New key, nothing delivered: first board drain prints all events in `messages` |
| Exactly once | Identity acknowledged after printing. Drain killed before the ack: printed again with the same identity, as today |
| Restart | Record on disk, acks and open cycle in the journal, `messages` rebuilt from records |
| Crash after store, before the `bell` op | First Orca change after start finds the event not delivered and owes it |
| No foreman, or Orca down | Nothing owed. The Orca change that shows a foreman key owes it |
| Second foreman later | Own key: gets every unfinished message again. Manual covers double work (C9) |

### C4. Is a foreman running

`Watch::foreman_state() -> ForemanState`:

- `unknown`: no Orca snapshot yet, Orca not up, or no match while the terminal list is cut (`verify::cut`).
- `running`: at least one key passes `foreman()`.
- `none`: otherwise.

Sent with `GET /api/messages`. `Core::watch_orca` and `watch_arm_begin` compare it with the last value and emit the `message` UI event on a change, so an open dialog and section reread it without polling.

Limit: a terminal that stays open after its agent quit counts as running until Orca drops the Run or the terminal.

### C5. HTTP routes (`crates/pernix-api/src/messages.rs`, new; rows in `ROUTES`)

| Route | Listener | Caller | Body -> answer |
| --- | --- | --- | --- |
| `GET /api/messages[?open=1]` | both | any authenticated | -> `Messages`. Default: unfinished plus 20 newest done. `open=1`: unfinished only |
| `GET /api/messages/{id}` | both | any authenticated | -> `MessageView`, also for older done ones |
| `GET /api/messages/{id}/images/{n}` | UI | session | image bytes, headers as `attachment`. CLI has the file path |
| `POST /api/messages/uploads` | UI | session | image bytes -> `Staged` |
| `POST /api/messages` | UI | session | `SubmitMessage` -> `MessageView` |
| `POST /api/messages/{id}/answer` | UI | session | `AnswerMessage` -> `MessageView` |
| `POST /api/messages/{id}/ask` | CLI | foreman | `AskMessage` -> `MessageView` |
| `POST /api/messages/{id}/finish` | CLI | foreman | `FinishMessage` -> `MessageView` |

- Sender check (R3.6), two layers. Route: `only(&c, Listener::Ui)`, so the CLI listener answers 404 `route` to everyone, as for `terminal/focus`. Engine: refuses any caller but `Actor::Human` with `Channel::Ui`.
- UI listener: session cookie, `Host` and `Origin` checks of `Gate` and `Who`. `Who`, not `Desk`: paired devices may send.
- Foreman check (R6.6): `Actor::Agent` with `foreman`, else `ActorNotAllowed`. This also refuses the human at a terminal. One `late_foreman` retry, as `command` does.
- All `POST`s but the upload need `Idempotency-Key` (`Idem`).
- `crates/pernix-cli/tests/parity.rs`: four UI-only exemptions with reason, route count 54 -> 62.
- `PUT /api/settings/cards-per-column` takes an optional quote: C10. No new route. No settings route takes a message id.

### C6. Commands (`pernix message`)

| Command | Route | Human output |
| --- | --- | --- |
| `pernix message list` | `GET /api/messages?open=1` | One line each: `<id> <state> <kind> <time> [<project>] <text start>`. None: `no unfinished messages` |
| `pernix message show <id>` | `GET /api/messages/{id}` | Head lines (kind, state, time, project), text unchanged, one `image: <path>` line each, questions and answers, result |
| `pernix message ask <id> --body <t>\|--body-file <f>` | `.../ask` | `<id> question sent` |
| `pernix message finish <id> --body <t>\|--body-file <f> [--item <it>]...` | `.../finish` | `<id> done` |

- `--quote` on `pernix settings cards-per-column <n>`: C10. No settings command takes a message id.
- `--json`: daemon body unchanged, as everywhere. `--key`: existing global flag.
- `show` without `--json` is for reading. For `--quote` the manual uses the `text` field of `--json`, which is byte-exact.
- Exit codes: no new ones. 0 done or replayed, 2 usage, 3 unreachable, 4 protocol, 10 refused by a rule, 13 not verified, 15 bad request, 16 unknown message or item, 18 unavailable.
- Image path: `<data>/messages/<id>/image-<n>.<ext>`, absolute. Extension from the media type, so `pernix item attach` takes it.

### C7. Watch line (`crates/pernix-cli/src/{watch,line}.rs`)

```text
ms_3f9a01c2d4 message ms_3f9a01c2d4/0 by=human new-item: The board jumps when I | read: pernix message show ms_3f9a01c2d4
ms_3f9a01c2d4 message-answer ms_3f9a01c2d4/1 by=human new-item: Only on the phone. | read: pernix message show ms_3f9a01c2d4
```

- Same columns as item lines: `<id> <kind> <key>/<group> by=<actor> <summary>`. The foreman's rule for repeated lines holds without change. Text start: existing `clean`, 200 chars.
- `--json`: new `WatchLine::Message { message }`.
- Frame: `event: msg`, data `MessageEvent`. CLI maps it to the identity of C3 for its ring of seen lines and for the ack. `WatchAck` unchanged.

### C8. Web

**Opening.** `web/src/form/lazy.tsx` (already in the entry) gains `openMessage(kind)` and a store `messageDialog` that holds the dialog component or `null`. `openMessage` loads the `FormPage` chunk and calls its `openMessage`. `Shell` renders the store's component next to `Toasts`, so a page change does not unmount it. Failed load: toast "Can't open the dialog. Try again."

Callers: `TopBar.tsx:63`, `MobileHeader.tsx:42`, `BoardPage.tsx:414` (link becomes `Button`, disabled while not connected), Settings title row (`SettingsPage.tsx`, `IconButton` with label and title "Ask the foreman to change settings"). Address unchanged. `/items/new`, `?from=` and edit routes are not touched.

**Dialog** (`web/src/message/MessageDialog.tsx`, new, re-exported by `FormPage.tsx`).

- `Overlay size="lg"`: dialog, or full sheet below 640 px. `MarkdownEditor` with `onFiles`, `UploadRow` per image, as in `Composer.tsx`.
- Parts: project name (new item, exactly one filtered), foreman notice, editor, images, error, foot with "Submit" or "Retry". "Create manually" link closes the dialog and goes to `/items/new`.
- Focus goes to the text after mount, overriding `useModal`'s choice, the way `Discard` does. Tab, Escape and focus return come from `useModal`.
- Phone keyboard: while open, the dialog writes `visualViewport` height and offset into two CSS variables that size the sheet. Foot stays visible above the keyboard, body scrolls.
- Foreman notice: read on open and on each `message` event. Texts of R4.6 and R4.7, `role="status"`. The link closes the dialog and keeps the draft.
- Checks before sending: not blank, at most 65536 bytes (`TextEncoder`), every image `done`.

**Unsent text** (`web/src/message/draft.ts`, new). Module store, one entry per kind, page memory only:

```ts
type Draft = { body: string; uploads: Upload[]; error?: Seg[]; sent?: { key: string; json: SubmitMessage }; state: "edit" | "sending" | "failed" };
```

It outlives closing, rotation (which swaps `Dialog` and `BottomSheet`) and page changes. While any entry is not empty, a `beforeunload` listener is on. `useLeaveGuard` is not used: leaving a page loses nothing.

**Send and retry** (R3.3 to R3.5).

1. "Submit" freezes `sent`: new key, text, kind, project, images. Text turns read-only. State `sending`.
2. The request belongs to the module, not to the dialog. Closing the dialog does not stop it. It ends after 30 s without an answer (`AbortSignal.timeout`, new optional `signal` in `CallOpts`).
3. 200: draft cleared, dialog closes if open, toast "Sent to the foreman." with link "Messages" to `/needs-you#messages`.
4. Refused by pernixd (an API error below 500 that is not kind `auth`): `sent` dropped, reason shown, text editable. `upload-expired` also marks the images failed, so their Retry uploads the kept `File` again.
5. Anything else (network, abort, 5xx, 401, 421): state `failed`, text still read-only, "Retry" sends the same `sent` object.
6. Dialog closed when 4 or 5 happens: error toast "Couldn't send your message to the foreman." with a button that opens the dialog.

**Double-message guard, exact.**

| | App | pernixd |
| --- | --- | --- |
| Key | Random `Idempotency-Key`, made once per "Submit" | Same key, in `message.json` |
| Kept in | `Draft.sent`, page memory | Record on disk, map rebuilt at start |
| Kept until | 200 or a refusal by pernixd | For good, also after the message is done |
| Closed dialog, other page, rotated phone | `sent` stays. Reopening shows the read-only text with "Sending…" or "Retry". No path makes a new key while `sent` exists | |
| Answer lost, pernixd restarted | Retry with same key and content | Key found before any other check: stored view, no second record, no second ring |

A reload of the page drops `sent`. The browser asks first (R2.7, NG3), and the section shows whether the message arrived.

**Needs you** (`web/src/needs/Messages.tsx`, new, static import of `NeedsPage`).

- Reads `GET /api/messages` on mount, on the `px-message` window event and on resync. Section id `messages`, last on the page, absent without messages. Order comes from pernixd.
- Row: text start, time, state text of R5.1. Button with `aria-expanded` opens it. An open question starts expanded. Content: `textHtml`, images, history, result, item links.
- Answer: `Textarea`, at most 8192 bytes checked before sending. Same freeze and retry rules, own store keyed `<message>/<question number>`, so leaving the page keeps an unconfirmed answer.
- Waiting messages with no foreman: same notice as the dialog.
- Count: `Board` gains `messageQuestions`. `live.ts:206` adds it to `needsYou`, and the page badge adds it too.
- Push: `stream.ts` turns `event: message` into window event `px-message`, like `px-project`. `live.ts` rereads the board on it.

**Bundle.** Unmeasured, the build decides.

| Part | Effect |
| --- | --- |
| Entry | No new module, no new preload name. Few lines in `lazy.tsx`, `Shell`, `Toasts`, `live.ts`, `stream.ts`, `http.ts`. Expected inside `SLACK`. Over it: ask the foreman with numbers |
| `FormPage.tsx` | Grows by dialog and draft store |
| `NeedsPage.tsx`, `SystemPage.tsx` | Grow by section and button |
| `LAZY_IMPORTS` | One pair: `src/message/MessageDialog.tsx > src/attach/upload.tsx` |

- Needs section and dialog share only entry modules. A shared lazy module would become a new chunk and a new preload name on the entry. The refusal test of step 4 therefore goes to `client/http.ts`.
- Rejected: dialog as a chunk of its own. Adds two preload names to the entry. Price of this choice: opening the dialog loads the form code, which hover already prefetches today.

### C9. Manual (`src/pernix`)

| File, section | Says |
| --- | --- |
| `agents/pernix-foreman.src.md`, First action | After the first drain: `pernix message list --json`, handle each as in Messages |
| Watch lines | `message` -> section Messages. `message-answer` -> read the message again, go on with it |
| New section Messages | Read with `pernix message show <id> --json`. Vehicle by "Routing a request". `pernix item create --key <message id>` with the text as `--quote`, over 8192 bytes a part word for word. `pernix item attach` each image path. Unclear and no item: `pernix message ask`. Item exists: ask on its thread. Last step `pernix message finish` with result and `--item` |
| Messages, acting once | Create always with the message id as `--key`, a second item with `<message id>-2`. Repeating it returns the first item, with other fields exit 10: the item exists, find it and finish the message |
| Messages, settings | Split of R7.4. In-progress limit: `pernix limit set`. Agent per role and cards per column: the human's words as `--quote`. Read the old value first. Same three outside a message, with his words from the thread or terminal as quote. Auto Merge, Auto Approve, network access and any other setting: leave it, result names page or command for the human. Both in one message: change the allowed ones, one result for all. Result names setting, old and new value |
| Reaching the human | One exception to "only an item thread": the question on a message |
| Resume | Both lists: `pernix message list --json` after the drain. Restart step 5: drain with `--board` and the same `--project` or `--repo` as before |
| `skills/pernix/SKILL.src.md`, Doorbell, new section Messages | The two line kinds, the four commands, foreman only for ask and finish. Cards per column: human, or foreman with `--quote`. The command without a number prints value and kept words. Nothing about `--message` on a settings form |
| `pernix watch --help` (`crates/pernix-cli/src/watch.rs`, `HELP`) | The line of C7 |

Wording limit: test "no default words" (`tests/unit/pernix-manuals.test.mjs:188`) bans `pernix settings` and the word "default" in manuals and skill. Name the command as the skill names `settings role-agent` today: "the `settings cards-per-column <n> --quote "<verbatim>"` form of `pernix`". Test stays. Byte limits stay, the text gets shorter.

Restart step 5 matters: First action step 2 sends a restarted foreman to Resume, which drains without `--board` today. In a new terminal he has a new watcher key without a board subscription, so he would get no message lines and count as "no foreman".

`docs/architecture/watch-doorbell.md`: message events, `NO_ITEM`, protocol 10.

### C10. Settings the foreman may change (R7)

| Setting | Who | State |
| --- | --- | --- |
| In-progress limit | Human, foreman | As on `main` (`Core::set_limit`) |
| Agent per role | Human, foreman with quote | As on `main` (`Core::set_role_agent_global`, `crates/pernix-engine/src/core.rs`). Pattern for the next row |
| Cards per column | Human, foreman with quote | New, below |
| Auto Merge default, Auto Approve default | Human | As on `main`, byte for byte |
| Network access | Human at this computer | As on `main`: `Desk` and `human_only` |

pernixd knows no link between a setting and a message. The foreman quotes the message (R6.7), the result names the change (R7.2).

**Command.** `pernix settings cards-per-column [<n>] [--quote "<verbatim>"]`. `--quote` `requires = "n"`. Help: "human, or foreman with --quote". Same `PUT /api/settings/cards-per-column`, body `SetCardsPerColumn { cardsPerColumn, quote? }`.

**Setter.** `Core::set_cards_per_column(n, actor, quote: Option<Box<str>>) -> Result<u16, CoreError>`. Checks in the order of `set_role_agent_global`, all before `save_settings`, check and write in one `with_core` call:

| # | Case | Result | HTTP | Exit |
| --- | --- | --- | --- | --- |
| 1 | Neither `Actor::Human` nor agent with `foreman`, quote or not | `HumanOnly { SetCardsPerColumn }` | 403 | 10 |
| 2 | Foreman, no quote | `HumanWordRequired` | 409 | 10 |
| 3 | Quote blank or over 8192 bytes (`check_quote`) | `Text` | 422 | 10 |
| 4 | `n` outside 1 to 99 | `BadRequest("cardsPerColumn")` | 400 | 15 |
| 5 | Else | stored, one `resync` | 200 | 0 |

- Unreadable body: 400 before case 1, as for role agents.
- `pernix` checks the quote itself before sending, with `opt("--quote", check_quote, ..)` as `role-agent` does: case 3 is exit 2 there and nothing is sent. Exit 10 is for another client of the route. `--quote` without `<n>`: exit 2.
- The human needs no quote. One he gives is accepted, checked by case 3 and stored, as for role agents.
- No `late_foreman` retry, as for limit and role agents.
- No new refusal code, so no new text in `web/src/text/rules.ts`.

**Where the words are kept** (R7.5). `<data>/settings.json`, new key next to `cardsPerColumn`, oldest first, pattern of `roleAgents`:

```json
{"cardsPerColumn":9,"cardsPerColumnChanges":[{"cardsPerColumn":9,"at":1797791000000,"by":{"agent":{"handle":"term_…","agent":"claude","model":null,"foreman":true}},"quote":"Show nine cards per column."}]}
```

- Rule: every change that comes with a quote is added, also with the same value again. So each change by the foreman is there. A change by the human without a quote writes `cardsPerColumn` only, as on `main`.
- The human's plain change is left out because R7.5 needs the words, and he gave none. Recording it would change file and answers of his path.
- `cardsPerColumn` stays the only value that counts. The list is never read for it.
- Value and list go to disk in one `save_settings`. A failed write changes neither.
- Old file without the key: empty list. Unreadable entry: dropped with a log line. Unreadable list: empty, log line. Both as `roleAgents`: the parse block there becomes one private helper for both keys in `crates/pernix-engine/src/settings.rs`.
- Older daemon: keeps the key, `save` writes back keys it does not know.
- No cap, with the `shortcut:` comment of `role_agents`.

**Read.** Existing `GET /api/settings/cards-per-column` and `pernix settings cards-per-column`, no new command. `Core::cards_per_column_view() -> wire::CardsPerColumn` serves `GET` and `PUT`: `{ cardsPerColumn, history? }`, `history` absent when empty. `--json` prints the body unchanged. Text:

```text
Cards per column: 9
changed on the human's word:
9  set 2026-12-20T18:23:20Z by term_…  quote "Show nine cards per column."
```

Without history only the first line, as today. Time, actor and quote are printed as in `Shape::RoleAgents`. The old value for the result: same command before the change.

**Log line.** `pernixd: settings cards-per-column 7 -> 9 by term_…`, `by human` for the human. Expression of `set_limit`. The quote is not logged.

**Web app unchanged.** It sends `{"cardsPerColumn":n}` and reads only `cardsPerColumn` of the answer. `history` is optional in the type, so `satisfies CardsPerColumn` in `web/src/client/settings.ts` still compiles. Only generated types change, so no size limit moves.

**Security.**

- pernixd checks that a quote is there, not that the human said it (F12, NG5). Words, time and handle are kept, so he can check.
- pernixd trusts the terminal handle a caller names. Another agent on the same computer that names the foreman's handle can set cards per column with an invented quote. Same limit as today for in-progress limit and agent per role.
- That limit no longer reaches Auto Merge and Auto Approve: every agent is refused. Network access stays with the human, because it opens Pernix to other devices.

**Rework of the branch.** Head `3d885629` still has the old form of C10: `Core::may_set`, `--message` and the `message` field for three settings, built by `40bf775e` (task 8), with manual text from `41993f27` and docs from `313d70d4`. One rework task brings it to this design. "Main" here is the merge base, `git diff origin/main...HEAD`. Do not revert the commits: `40bf775e` touches files with other later work.

| File | Change |
| --- | --- |
| `crates/pernix-engine/src/core.rs` | Delete `may_set` and imports only it uses. `set_auto_merge_default`, `set_auto_approve_default` with doc comments back to main: no `message`, `HumanOnly` test, log line. `set_cards_per_column` as above, new `cards_per_column_view` |
| `crates/pernix-engine/src/settings.rs` | `Settings.cards_changes`, load and save, shared helper |
| `crates/pernix-api/src/routes.rs` | Both Auto handlers back to main, with `who.human_only(..)` before the body. Cards: `req.quote` to the setter, both handlers answer the view |
| `crates/pernix-model/src/wire.rs` | `SetAutoMergeDefault`, `SetAutoApproveDefault` back to main. `SetCardsPerColumn`: `quote` for `message`, no `Copy`. `CardsPerColumn`: `history`, no `Copy`. New `CardsPerColumnSet` |
| `crates/pernix-cli/src/cli.rs`, `build.rs`, `out.rs` | Both Auto commands back to main. Cards: `--quote`, body, history lines |
| `web/src/api` | `SetAutoMergeDefault.ts`, `SetAutoApproveDefault.ts` back to main. See "Generated types" |
| `crates/pernix-engine/tests/ci.rs`, `crates/pernix-model/tests/wire_roundtrip.rs` | Setter call and two literals of the Auto settings back to main. `CardsPerColumn` literal gets `history` with one entry. `messageQuestions` lines stay |
| `crates/pernix-model/tests/ts.rs` | `CardsPerColumnSet.ts` joins the list of expected files |
| `crates/pernix-engine/tests/settings.rs`, `crates/pernix-daemon/tests/settings.rs`, `crates/pernix-cli/tests/settings.rs` | See "Tests" |
| `src/pernix/agents/pernix-foreman.src.md`, `src/pernix/skills/pernix/SKILL.src.md` | C9, then `node scripts/build.mjs` for the six built files under `pernix/` |
| `docs/architecture/store.md` | Two "Routes" lines: Auto Merge and Auto Approve default by the human only. Cards per column by the human, or by the foreman with the human's words, kept in `cardsPerColumnChanges` |

Not touched: `ROUTES`, `FORMS`, `UI_ONLY`, route count 62, `Core::messages`, `MessageRefusal` (still used by C2), network access.

**Tests.**

- Go: `settings_message_reaches_the_body` (`crates/pernix-cli/src/build.rs`). `settings_by_foreman_message_checks_the_id` with `foreman_world`, `submit` and `FM` (`crates/pernix-daemon/tests/settings.rs`).
- Back to main: every Auto Merge and Auto Approve test and comment in the three `settings.rs` test files. `crates/pernix-daemon/tests/settings.rs` then differs from main in one comment: the foreman is refused without a quote.
- Change: UT6 and IT4.
- Stay, expectations unchanged, and pin the human's path: `cards_per_column_default_set_and_restart`, `cards_per_column_damaged_reads_seven_file_kept` (engine), `cards_per_column_route_actors_and_body`, `cards_per_column_change_resyncs_every_ui_stream` (daemon), `cards_per_column_forms` (`crates/pernix-cli/tests/parity.rs`, exact body without a quote), web tests. Engine calls keep `None` as last argument.

## Data and wire changes

### Stored record

```text
<data>/messages/staged/<sha256>, <sha256>.media   uploads before Submit
<data>/messages/tmp-<id>/                         a submit being written
<data>/messages/ms_3f9a01c2d4/message.json
<data>/messages/ms_3f9a01c2d4/image-1.png
```

```json
{"id":"ms_3f9a01c2d4","key":"…","kind":"new-item","at":1797764000000,"project":"pernix-marketplace","text":"…",
 "images":[{"name":"login.png","media":"png","size":48211,"hash":"sha256:…"}],
 "asks":[{"key":"…","at":0,"text":"…","answer":{"key":"…","at":0,"text":"…"}}],
 "result":{"key":"…","at":0,"text":"…","items":["it_0123456789"]}}
```

`project` and `result` absent when there is none. Id: 5 random bytes, drawn again when taken.

**Submit write.** Create `tmp-<id>`. Copy images from `staged` (copy, not move: a crash leaves the staged bytes for the retry). Fsync each file. Write and fsync `message.json`. Rename the folder to `<id>`. Fsync `messages/` (unix). Only then memory, watch and answer.

**Later writes** (ask, answer, finish): `write_atomic` on `message.json`, then fsync of its folder (unix).

**Never-submitted images.** Removed 24 h after the last upload of the same bytes: at start, and in `Core::sweep`, which the scheduler runs hourly per open repo. With no repo open, at the next start.

**Purge.** `pernix daemon uninstall --purge` removes `messages/` too: one `rm_any` in the purge branch (`crates/pernix-svc/src/purge.rs:322`). An entry in `KNOWN` is not enough, purge keeps directories listed there.

**Watch journal.** No new op. Message acks are `ack` lines with `"item":"it_0000000000"` and the message id as `k`. Old journals read as before. An older daemon reads such lines and drops them at its next rewrite. After an upgrade again, unfinished messages are printed once more.

### Wire (`crates/pernix-model/src/wire.rs`, ts-rs exported)

- `Messages { foreman: ForemanState, messages: Vec<MessageView> }`. `ForemanState`: `running | none | unknown`. Order: question, waiting, done, each newest first.
- `MessageView { id, kind, state, at, project?, text, textHtml, images: [{ n, name, media, size, path? }], asks: [{ at, text, html, answer?: { at, text } }], result?: { at, text, html, items } }`. `path` only on the CLI listener.
- `SubmitMessage { kind, text, project?, images: NewAttachment[] }`. pernixd checks each image against its staged record, as for posts.
- `AnswerMessage { ask: number, text }`: the question it answers, 1-based. `AskMessage { text }`. `FinishMessage { text, items }`.
- `MessageEvent { id, n, at, kind, summary }`. New variant `WatchLine::Message`.
- Settings (C10): `SetCardsPerColumn { cardsPerColumn, quote? }`, new, is the `PUT` body. `CardsPerColumnSet { cardsPerColumn, at, by: Actor, quote }`, new. `CardsPerColumn { cardsPerColumn, history?: CardsPerColumnSet[] }` is the answer of `GET` and `PUT`, `history` oldest first, absent when empty (`Vec` with `skip_serializing_if` and `ts(as = "Option<..>", optional)`, as `DaemonInfo.listen`). `SetAutoMergeDefault` and `SetAutoApproveDefault` as on `main`.
- `Board.messageQuestions?: number`, human viewers only, absent when 0.
- `RuleError::Message { code: MessageRefusal }`: `done | question-open | no-question`. `Action::HandleMessage`. Both need text in `web/src/text/rules.ts`.
- UI stream: `event: message`, data `{}`, a ring position like `project`, so a reconnect replays it.

**Versions.** `PROTOCOL` 9 -> 10 in `crates/pernix-api/src/lib.rs:54` and `crates/pernix-cli/src/conn.rs:12`: a new watch line is a protocol change. Either side older: existing mismatch message, exit 4, nothing sent. An open page of the older web app ignores the new event and field until it is reloaded.

C10 fields belong to protocol 10 too: it is not released (`main` has 9), so it stays 10, also after `message` is gone.

**Generated types.** The rework runs `cargo xtask gen-ts` once more. Files in `web/src/api` against head: `SetAutoMergeDefault.ts` and `SetAutoApproveDefault.ts` as on `main`, `SetCardsPerColumn.ts` and `CardsPerColumn.ts` changed, `CardsPerColumnSet.ts` new, `index.ts`. `CardsPerColumnSet` needs no line in the export list, it follows from `CardsPerColumn`.

## Error handling

| Case | Result |
| --- | --- |
| Blank text, or over the limit | App sends nothing. pernixd: 422 `text` |
| Image over 10 MiB or no supported image | Upload refused, reason on its row, Submit blocked |
| Staged image swept before Submit | 400 `upload-expired`, images marked failed, upload again |
| Disk full or write error | 503 `messages`, nothing changed. App: "Retry" |
| Same key, other content | `IdempotencyConflict` |
| Ask while a question is open | `question-open`, exit 10 |
| Answer with no open question, or to another one | `no-question`, reason shown |
| Ask, answer or finish when done | `done` |
| Finish names an unknown item | `UnknownItem`: 404, exit 16. Message stays unfinished |
| Ask or finish by anyone but the foreman | `ActorNotAllowed`, exit 10 |
| Submit or answer on the CLI listener | 404 `route` |
| Cards per column by an agent who is not the foreman, quote or not | `HumanOnly`: 403, exit 10. Setting unchanged |
| Same by the foreman without a quote | `HumanWordRequired`: 409, exit 10. Setting unchanged |
| Same with a blank quote or one over 8192 bytes | `pernix`: exit 2, nothing sent. Route: `Text`, 422. Setting unchanged |
| Auto Merge default, Auto Approve default or network access by any agent | `HumanOnly`: 403, exit 10, as on `main` |
| Foreman finishes while the human answers | Second one loses: answer gets `done` |
| Foreman acknowledged the line, then lost his context | `pernix message list` at resume (R8.2) |
| Foreman ignores two rings | No third ring in that cycle, as today. Message stays "Waiting for the foreman" |

## Criteria map

| Criteria | Where |
| --- | --- |
| R1.1 to R1.5 | C8 Opening, Dialog |
| R2.1, R2.2, R2.9 to R2.11 | C8 Dialog |
| R2.3, R2.4 | C8 Dialog checks, C2 checks |
| R2.5 to R2.7 | C8 Unsent text |
| R2.8 | C8 Dialog: "Submit" and "Retry" disabled, `RECONNECT` |
| R3.1, R3.2 | C2, Submit write, C8 step 3 |
| R3.3 to R3.5 | C8 Send and retry, guard table, C2 check order |
| R3.6 | C5 sender check |
| R4.1 to R4.5 | C3, C7 |
| R4.6 to R4.8 | C4, C8 Dialog |
| R5.1 to R5.8 | C8 Needs you, C5 list route |
| R6.1 to R6.6 | C6, C2, C5 |
| R6.7 | Answer limit 8192 B, `text` unchanged in `--json` |
| R7.1 to R7.3 | C9 Messages, settings, C10 |
| R7.4 | C10 first table |
| R7.5 | C10 setter, where the words are kept, read |
| R7.6, R7.7 | Dropped |
| R7.8 | C10 setter, cases 1 to 3 |
| R8.1 to R8.4 | C9 |
| R8.5 | C7, C9, Versions |

R4.6 "before and after Submit": the notice shows as long as the dialog is open, also while sending and after a failure. After a successful send the dialog is closed (R3.1), so the same notice stands in the Needs you section that the toast links to.

## Unit tests

- **UT1** `crates/pernix-engine/tests/bell.rs`, fake clock and fake Orca rows:
  - Foreman key owes a stored message. Coordinator with a dispatch, and Run coordinator without a board subscription, do not (R4.4).
  - Late foreman: message first, then Run and board drain: printed. After the ack the next drain is empty (R4.3).
  - Message finished before its drain: drain catches up, cycle ends, nothing due (loop named in C3).
- **UT2** `crates/pernix-engine/tests/messages.rs`, new: submit, drop `Core`, load again: same record, same key returns it, `messages` has one event, an acknowledged one is not printed again (R3.2, R3.4). Leftover `tmp-*` folder: gone after load, retry stores one message.
- **UT3** same file: state table of ask, answer, finish with refusals and key replay (R6.3 to R6.5).
- **UT4** `crates/pernix-cli/src/line.rs`: both lines of C7. Existing line tests stay unchanged.
- **UT5** `web/src/message/draft.test.ts`: lost answer, dialog closed, opened again, Retry: same key and body. Refusal makes the text editable and the next Submit has a new key. 401 keeps the key.
- **UT6** `crates/pernix-engine/tests/settings.rs`, `cards_per_column_human_only` changed and renamed `cards_per_column_who_may_set` (R7.5, R7.8). Table of actor, quote and error: worker without and with quote, `Actor::System`, foreman without quote, blank, 8193 bytes. No file written, value 7. Then foreman with quote: value and one entry with value, handle and words, same after a new `Core`.

## Integration tests

- **IT1** `crates/pernix-daemon/tests/messages.rs`, new: submit and answer pass with a session, and are refused on the CLI listener for human, agent and foreman (R3.6). Ask and finish refused for agent and human, pass for the foreman (R6.6). Upload, submit, `show`: file at `path` has the uploaded bytes.
- **IT2** `crates/pernix-cli/tests/parity.rs`: new rows, no new test.
- **IT3** `web/e2e/messages.spec.ts`, Playwright against `web/e2e/fake`, desktop and phone: "New item" opens the dialog with address unchanged and focus in the text. Text survives closing and a change of width. Question raises the count without reload, answer lowers it.
- **IT4** `crates/pernix-cli/tests/settings.rs`, end of `settings_cards_per_column_read_and_set`, no new test and no new daemon (R7.5). Foreman (`fm_env`) without quote: exit 10, value as before. With `--quote`: exit 0. `pernix settings cards-per-column` then prints the new value and the words.
- Must change: tests that press "New item" and expect `/items/new`. Candidates by search: `board`, `connection`, `form-lazy`, `form-create`, `routes`, `popup-focus` specs, `shell.test.tsx`, `board.test.tsx`. Dialog joins the list of `axe.spec.ts`, light and dark.

No test sleeps or reads the wall clock. The 30 s abort has no test: UT5 uses a rejected request, which takes the same path.

## Open questions

1. **Q1.** Ruled by the human 2026-12-20 (th_058124f203, replaces th_ec9ab576f9): Auto Merge default and Auto Approve default by him only, the rest also by the foreman on his instruction. Network access stays with him. Built as C10.

## Changelog

- 2026-12-20: first version.
- 2026-12-20: Q1 ruled. C10 designed for three settings with message id. C5, C6, C9, Wire, Error handling, Criteria map follow. UT6 and IT4 added.
- 2026-12-20: Q1 ruled again (th_058124f203). C10 rewritten: cards per column with quote, `may_set` and message ids gone, rework of the branch listed. C5, C6, C9, Wire, Error handling, Criteria map, UT6 and IT4 follow.
