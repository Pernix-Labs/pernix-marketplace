Record of shipped amendments to [design.md](./design.md) (approved, frozen); where they differ, this file describes the shipped state.

# Closeout: 2026-11-23-threads-docs-ui

Requirement to test: [traceability.md](./traceability.md).

## Bundle caps (PR notice)

Every cap in `web/scripts/check-size.mjs` this spec touched or added. Delegation: human (th_9956dddbbe) "Do not sacrifice functionality for a lower bundle. Aim for the smallest bundle that meets my functional and non-functional requirements. Don't bother me with such small decisions. Make them yourself." Rulings are the foreman's under that delegation, or C's under the foreman's standing rule msg_204f1dad75b2 (lazy group or route miss < 512 B from chunk overhead or approved feature code -> measured + 128). Final = `pnpm run build` in the final local CI build at 5ac9cdb. Supersedes the cap numbers in requirements R16.2 and design.md Budgets.

| Cap | Start | End | Final measured | Ruling | Reason |
|---|---|---|---|---|---|
| Entry | 40 960 | 40 960 | 40 892 | msg_3a0cf208a2a7 | unchanged; only the `threads` route stub entered the entry chunk |
| Item group `ItemPage.tsx` | 9 630 | 10 240 | 10 063 | msg_3a0cf208a2a7 (O1) | tab loaders, `Panel`, Threads tab link and prefetch must live in the item group |
| Form group `FormPage.tsx` | 16 384 | 17 920 | | msg_3a0cf208a2a7 (O1) | shared `editor/` split out of the form chunk, image hooks |
| | 17 920 | 18 048 | | msg_adbf63b2989a | description images: Vite preload list, `text`/`display` became shared chunks |
| | 18 048 | 18 318 | 18 269 | msg_204f1dad75b2 | `ui/guard.tsx` shared chunk overhead |
| Routes `/items/new`, `/items/:id/edit` | 57 344 | 58 880 | | msg_3a0cf208a2a7 (O1) | entry + form group raise above |
| | 58 880 | 59 210 | 59 161 | msg_204f1dad75b2 | guard shared chunk |
| Move to `MoveTo.tsx` | 5 073 | 5 073 | 4 840 | none | unchanged |
| Dialogs `dialogs.tsx` | 2 668 | 2 668 | 2 328 | none | unchanged |
| Route `/board` | 53 248 | 53 248 | 40 892 | msg_3a0cf208a2a7 | unchanged |
| Route `/items/:id` | 53 248 | 53 607 | 53 336 | msg_4e69f715eba4 | Attachments card now on this route plus shared `threads/title.ts`; measured 53 479 + 128 |
| Threads group `ThreadsTab.tsx` (new) | 7 803 | 8 113 | | task 1 (C1); msg_4e69f715eba4 | task 1 set measured + margin under the 8 192 proposal; shared title chunk, measured + 128 |
| | 8 113 | 8 881 | 8 767 | msg_ffa621cbf57b (1a0fa54) | review round 1 bug fixes and R6.4 thumb captions (`bytes()` and `OPEN_FAILED` join the threads group); measured 8 753 + 128 |
| Compose group `Composer.tsx` (new) | 6 144 | 6 576 | 6 515 | task 1 (C1); C under msg_204f1dad75b2 | `MarkdownHtml` (1 069 B) in the compose group was not in the design estimate; shared title chunk, 6 448 + 128 |
| Attachments group `AttachmentsCard.tsx` (new) | 2 048 | 2 621 | 2 381 | task 1 (C1); msg_4e69f715eba4 | card + Add file trigger; shared title module replaced a `titleOf` copy; measured + 128 |
| Upload group `upload.tsx` (new) | 2 048 | 2 350 | | task 1 (C1); msg_4e69f715eba4, C under msg_204f1dad75b2 | card and form row rendering and add flows moved into the upload group (O4) |
| | 2 350 | 2 745 | 2 588 | C under msg_204f1dad75b2 (f965d71) | `RECONNECT` single source and composer row offline rule; measured 2 617 + 128 |
| Route `/items/:id/threads` read path (new) | 59 018 | 59 018 | 58 654 | task 1 (C1), msg_3a0cf208a2a7 | entry + item + threads; measured + margin under the 59 392 proposal |
| Route `/items/:id/threads+compose` (new) | 63 444 | 63 444 | 63 333 | task 1 (C1), msg_3a0cf208a2a7 | read path + compose group; under the 64 512 proposal |

Foreman standing rule msg_ffa621cbf57b: review-fix bytes that keep every route under its cap are set at measured + 128 by the coordinator.

Total (no cap): 84 477.

## Amendments

The two `check-size.mjs` group-rule amendments (msg_663362afa283, msg_e01fca2417da) are already in design.md Amendments.

- **Editor contract (task 7 rework, C, journal 18:46:12).** Replaces DS10's `onFiles?: (f: File[]) => void` and "selection saved when the gesture began". `editor/MarkdownEditor.tsx` takes `onFiles?: (files: File[], spot: Spot) => void` and `onReady?: (api: EditorApi) => void` with `EditorApi = { insertAt(text: string, spot: Spot): void }`. `Spot = { at: number }` comes from the `spots()` tracker, one per file gesture, shifted by every later text change, so each upload inserts at its own gesture point and a selection ending there never grows. Composer and form pass the `spot` through to `insertAt`.
- **Shared title module (foreman msg_4e69f715eba4).** `web/src/threads/title.ts` holds `titleOf`, `domText`, `firstLine`, `threadFallback`, `READ_ONLY`, `RECONNECT`. Threads, Attachments card and upload group import it, with no copies. `threads/model.ts` re-exports `titleOf`. The DS3 api-gaps title seam is `title.ts` `titleOf`.
- **board-ui B9 narrowed (C ruling on msg_8651dc4b6f0c).** B9 = no ItemPage chunk between click and paint, item paints while the AttachmentsCard chunk is held (`perf.spec.ts` B9). The card chunk may be requested after the click because Overview now holds the card.
- **B12/B13 measured.** Medians 31.7 ms and 15.3 ms (local budgets 100 ms and 50 ms hold).
- **Upload rows in the upload group (tasks 10 and 11; C O4 and msg_6aa1fa78cd3c).** Card and form upload rows and add flows live in the upload group, not in the card or form groups: `addFiles`/`FileRows` (card, DS9), `addImages`/`ImageRows` and the "Images are added to the item when they upload." helper (form edit, DS10), with rows in a module store per item. Card and form hold only the trigger and `import()`.
- **Leave guard `stay` (task 9, C L1).** `ui/guard.tsx` `useLeaveGuard` gains `stay(to)`: thread switches inside the Threads tab pass without the Discard dialog (drafts survive, R3.8). Other targets still open it.
- **`turnOf` (task 2).** Returns `null` for a resolved thread.
- **Attachments card mark (final review, accepted).** Non-image files are marked with text, not a media icon (DS9 said icon).
- **Review-fix contract (round 1 be64115..b6da542, round 2 8011564).**
  - (a) A pending post whose real post has arrived is removed from the queue, for every thread of the item, so dirty clears (be64115, 8011564).
  - (b) An in-flight description image upload disables Save with a hint and makes the form dirty (13aac42).
  - (c) While a failed new-thread post is pending, the card content (text, needs-reply, images) is locked, and Retry resends exactly that post with the same key (R4.3) (8011564, replaces e21074a's resend of edited card text).
  - (d) A thread-resolved refusal restores the reply text, merged with text typed since, into an editable field, with Reply disabled until Reopen (R3.6) (8011564, replaces e21074a's dropped draft).
  - (e) Files pasted or dropped on the reply stub load the compose chunk and are uploaded. File `dragover` and `dragenter` are cancelled on the stub and the editor (11711fb, 8011564).
  - (f) Sending, Failed and the new-thread failure use one persistent polite live region, and your own posts are not announced as new (R15.2) (24ee10d, 8011564).
