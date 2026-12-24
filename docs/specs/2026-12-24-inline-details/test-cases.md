---
status: approved
createdAt: 2026-12-24T16:37:07Z
updatedAt: 2026-12-24T20:09:34Z
approvedAt: 2026-12-24T20:10:25Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.
-->

# Test cases: Edit an item's details in place, by clicking a value

**Spec ID:** 2026-12-24-inline-details

By hand, headless, on branch head after code review. Independent QA agent. Not checkable here, name it in report:

- Voice of real screen reader. TC5 reads names, states, live regions from page.
- Real phone. TC11 is Chromium with touch at 390 px.
- Size numbers (`web/scripts/size-limits.mjs`): build and PR review.

## Preconditions

Two stages. Each case names its stage.

- **Real**: built `pernixd`, `pernix`, embedded web, fake Orca, scratch repo and data dir.
- **Fake**: same built web on `web/e2e/fake`, for states hard to reach on Real.

Never: real `orca`, `claude`, `agy`, `opencode`; installed `pernix`, `pernixd`, its data dir, its service; non-loopback listener; desktop or browser extension. Any `STOP` line: end run, report it. Hard timeout on every command. No fixed waits: wait on page state or CLI output. Heavy commands under `nice -n 15`, at most 4 jobs, one at a time.

1. Setup: steps 1-3 of `docs/specs/2026-12-20-board-columns/test-cases.md`, unchanged.
2. Each Real case: new subshell, `export Q=$(mktemp -d $X/c.XXXX); . $K/lib; w1 $NEW`. `export` item ids before `node`. End: `stop_all`, `exit`.
3. Real browser: `WIDTHS=1280 node $K/ui.mjs <steps file>`. Human is signed in. `sh("<kit command>")` runs CLI while page stays open. `PAGE ERROR` line fails case. Other width: `page.setViewportSize`. Dark: `page.emulateMedia({ colorScheme: "dark" })`.
4. Fake case: uncommitted `web/e2e/qa-<n>.spec.ts`, `test` from `./test`, items from `itemFor` (`web/e2e/fake/fixtures.ts`), sign-in as `ready` in `web/e2e/form-edit.spec.ts`. Run `(cd web && node scripts/e2e.mjs e2e/qa-<n>.spec.ts --project=desktop --workers=2)`. Delete spec after run.

Words and helpers:

| Word | Meaning |
| --- | --- |
| item page, dialog | `/items/<id>`, `/board?item=<id>` |
| human change | `sh("cmd <id> '<json>'")`, e.g. `{"kind":"edit-priority","priority":"low","quote":null}` |
| POST, GET | `POST /api/items/<id>/commands`, `GET /api/items/<id>` |
| sent | POSTs seen by `page.on("request")`, body and `idempotency-key` header |
| hold, drop, refuse | `page.route` on POST: wait for own gate, `abort()`, or `fulfill` status 409 with `{"kind":"rule","detail":{"rule":"human-word-required"},"message":"rule"}` |
| Edit page's text | open `/items/<id>/edit`, make same input or same `refuse`, read text there. Never judge from memory |

Items: `new <type> planned <title>` = Priority Medium, Size and Category not set, Agent `claude`, Model `opus-5.5`. `raw <type> <title> <size>` = no own agent, Category Bug. Look at every screenshot, do not only compare values.

Cleanup: `git status` shows no QA file, then `rm -rf <printed path>`, literal path, own command. Keep pictures of TC10 and TC11 until coordinator attached them to item.

## Cases

### TC1 Pick a value with the mouse

Covers: R1.1-R1.3, R1.6-R1.9, R2.2, R3.1, R3.6, R6.1

Stage: Real. Item `new spec planned a`. Run once on item page, once in dialog with new item.

1. Read options of Priority, Size, Category on Edit page. Back to card. Hover Priority, then Project, Repo, Created.
2. Click Priority ("Medium"), read options and focus, pick High. Same for Category ("Not set") Bug, Size ("Not set") Large. Never reload.
3. Open Priority, pick High again.
4. Open Priority, press Escape. Open again, click empty page area outside.
5. Open Priority, then click Type value once (Priority menu covers rows below it, not Type).
6. Click Project link.

Expected:

- Step 1: only Priority looks clickable.
- Step 2: options, order, labels as on Edit page, current value marked, focus in editor. One POST per pick. Row shows new value, `fm item show` agrees, history on page too.
- Steps 3, 4: value stays, nothing sent, no question. In dialog: dialog stays open.
- Step 5: only Type editor open, after that one click. Nothing sent.
- Step 6: project page opens.

### TC2 Change type

Covers: R1.4, R2.3, R3.3

Stage: Real, item page. Item `new task planned t`.

1. Read Size, Skips, QA rows. Try to click Size.
2. Type: pick Spec. Read editor. Press Escape.
3. Type: pick Spec, then Medium.
4. Type: pick Spike. Read rows.
5. Type: pick Task.

Expected:

- Step 1: Size "Tiny", plain, no reason.
- Step 2: "Choose a size." with sizes of Spec. After Escape still Task, nothing sent.
- Step 3: one POST with type and size. Size Medium editable, QA row gone.
- Step 4: Report and Accepted rows there, Skips plain without reason.
- Step 5: Size plain "Tiny", QA row back.

### TC3 Change skips

Covers: R1.2, R1.5-R1.7, R5.1, R5.8

Stage: Real, item page. Items `new spec planned s`, `new task planned t`.

1. On `s` open Skips. Compare with Edit page. Save without change.
2. Open, tick one skip, then untick it. Tick it again, Cancel.
3. Open, tick it, leave Reason empty, Save.
4. Type a reason, Save. Open Skips again.
5. On `t` open Skips.

Expected:

- Step 1: same options and helper as Edit page. No Reason yet. Save closes, nothing sent.
- Step 2: Reason shows only while set differs. Cancel sends nothing, old value stays.
- Step 3: Edit page's text for empty reason, editor open, pick kept, row value old.
- Step 4: saved, `fm item show --json` history holds reason. Reopened: new set, no error, no Reason.
- Step 5: no QA skip offered.

### TC4 Change agent, model and effort

Covers: R1.2, R1.5, R1.7, R5.2, R5.3

Stage: Real, item page. Items `new spec planned a`, `raw spec b small`.

1. On `a` open Agent and model. Compare lists and helpers with Edit page.
2. Pick Codex. Read Model and Effort. Cancel.
3. Pick Codex, `gpt-6-luna`, High. `drop` only POSTs with kind `edit-effort`. Save.
4. End `drop`, Save again.
5. `sh("agents_only claude")`, wait until `fm agents` has no codex. Reload, open Agent and model on item page and on Edit page. Then `agents_all`.
6. On `b` read row, open editor.

Expected:

- Step 1: same as Edit page.
- Step 2: Model and Effort empty after agent change. Cancel sends nothing.
- Step 3: row shows Codex, `gpt-6-luna`, no effort. Text says Agent and model saved, Effort not saved, as Edit page does. Editor open, High kept.
- Step 4: only `edit-effort` sent, same key as before. Row complete, text gone.
- Step 5: same lists, notices and helper on saved, now unlisted Codex and `gpt-6-luna`.
- Step 6: row shows inherited agent with its level, editor starts empty.

### TC5 Keyboard, focus and names, in dialog

Covers: R4.1-R4.6

Stage: Real, dialog, no mouse except step 5. Item `new spec planned k`.

1. Tab through Details card. At each stop read accessible name, role, `aria-haspopup`, `aria-expanded`. Screenshot one stop.
2. Priority: Enter, arrow keys, Enter on High. Category: Space, pick by keys. After each read `document.activeElement`.
3. Priority: open, Escape. Read focus and dialog.
4. Skips and Agent and model: open, change, reach Cancel, then again to Save, keys only.
5. Open Priority, click with mouse into another focusable control outside card.
6. `refuse`, pick a Priority by keys. End it. Then remote change as TC7 step 1.

Expected:

- Step 1: Type, Category, Priority, Size, Agent and model, Skips in row order. Name = field and value, e.g. "Priority: Medium". Focus mark visible. Plain values are no stops.
- Steps 2-4: focus back on same row's value each time, with new name. Escape closes editor only, dialog stays.
- Step 5: focus on clicked control.
- Step 6: error in `role="alert"`, note in `role="status"`, both tied to value by `aria-describedby`.

### TC6 Slow, refused and failed save

Covers: R2.1, R5.1, R5.2, R5.8

Stage: Real, dialog at 1280 px and at 700 px. Items `new spec planned r`, `new task planned q`.

1. `hold`, pick Priority High. Screenshot. Click Priority again, press Enter on it. Release.
2. `hold`, Skips with reason, Save twice. Screenshot. Release.
3. `refuse`, pick Priority Low. Screenshot. Note positions of rows before and after. End `refuse`, open Priority.
4. `drop`, pick Priority Low. End `drop`, pick Low again.
5. `route.fetch()` then `abort()`, so save lands but answer is lost: pick Priority Urgent. End it, pick Urgent again. Run `vals r` before and after.
6. On `q`: `refuse`, choose "Needs QA". End it, choose again.

Expected:

- Steps 1, 2: busy visible in row as long as held, focus not lost, exactly one POST each.
- Step 3: Edit page's text at Priority, value High, no toast. Rows above and value itself do not move. Text gone once saved, or on reopen.
- Step 4: "Couldn't save.", old value. Second pick saves, same key.
- Step 5: at most "Couldn't save." once. History grows by one line, not two. Row ends at Urgent.
- Step 6: text at QA row, old choice shown, no toast. Second choice saves, text gone.

### TC7 Changed elsewhere

Covers: R5.4, R5.5, R5.7, R5.8

Stage: Real, item page. Item `new spec planned m`, Priority High.

1. Open Priority. Human change to Low. Read editor. Pick Urgent.
2. Open Priority. `page.route` on next GET: human change to Medium inside handler, then `continue()`. Pick High. Read `fm item show`. Pick High again.
3. Open Skips, tick Skip QA, type reason. Human change `{"kind":"set-skips","skips":["code-review"],"reason":"x"}`. Save.
4. Open Skips, tick one more, type reason. Human change Category to Chore. Save.
5. Open Agent and model, pick Codex. Human change `{"kind":"edit-effort","effort":"high"}`. Cancel, open again.

Expected:

- Step 1: editor stays open, "Changed to Low since you opened it.", open menu does not move under pointer. Urgent is saved.
- Step 2: first pick sends nothing, note names Medium, stored value Medium. Second pick saves High, note gone.
- Step 3: picks and reason kept, Edit page's note shown. Save after note sends user's set.
- Step 4: editor untouched, no note. Both changes stored.
- Step 5: note while open, Codex kept. Reopened: stored values, no note.

### TC8 Locked fields

Covers: R3.2, R5.6

Stage: Real, item page, then dialog at 700 px. Items `new task planned l1`, `new task planned l2`, `new task planned l3`.

1. `start $l1 0a`. Open `l1`. Read card, Tab through it, read text of Type and of Agent and model with `px-sr-only` parts. Compare reason with Edit page.
2. Pick Priority on `l1`.
3. Open `l2`, open its Type editor. `start $l2 0b`.
4. Open `l3`, open its Type editor. `page.route` on next GET: `start $l3 0c` inside handler, then `continue()`. Pick Spike.

Expected:

- Step 1: "Type, Agent and model: Locked in In Progress." once in card, visible. Those rows plain, no Tab stop, each holds reason for screen reader.
- Step 2: saves, still editable.
- Steps 3, 4: no POST, editor gone, Type in lock line, focus not lost to page body. `l3` still Task.

### TC9 Read-only and offline

Covers: R3.1-R3.5

Stage: Fake, item page.

1. Items: `done`, `abandoned`, `planned` with `writable: false`, `in-progress` Spike with `locks` `type`, `agent`, `model`, `effort` and all three `{skip: …}`, `qa` Task with `needsQa: true` and `locks` `needs-qa`, `{skip: "code-review"}`. Read each card.
2. `planned` Spec: `fake.down(true)` until page says it can't reach pernixd. Click Priority, Type, Skips. Read `title`.
3. `fake.down(false)`, wait for connection, open Agent and model, change agent. `fake.down(true)` again, wait, press Save. Read `fake.mutations()`.

Expected:

- Step 1: first three all plain, no lock line. Spike: Skips plain, not in lock line. QA Task: QA and Skips in lock line with "Locked in QA.", QA as text, no radio.
- Step 2: nothing opens, "Reconnect to save." as on Approvals card.
- Step 3: after reconnect editor opens without reload. Offline: editor stays with its pick, "Reconnect to save." shown, nothing sent.

### TC10 Pictures, widths and axe

Covers: R3.6, R6.1, R6.3, R6.4

Stage: Real. Item `new spec planned p`. Long model for view pictures and 700 px: `page.route` on GET, `route.fetch()`, answer with `model` = `claude-opus-5-5-long-preview-name-20261224` (daemon refuses unlisted model). Started Task `start $t 0a` for lock line.

1. Take pictures, light and dark, name `<place>-<state>-<scheme>`:

   | Place | Width | States |
   | --- | --- | --- |
   | dialog | 1280 | view, Priority open, Skips open with Reason, Agent and model open |
   | dialog, 200 px column | 700 | same, plus lock line, Priority error (`refuse`), Priority note (TC7 step 1) |
   | item page | 1280 | same as dialog 1280 |

2. Dialog at 640 and 899 px: open each of six editors, and Model list inside Agent and model. Read box of editor, buttons, texts against window, and `scrollWidth` against `clientWidth` of `html`, dialog and card.
3. In every open state of step 1 run axe as `scan` in `web/e2e/axe.spec.ts` (`@axe-core/playwright` from `web/package.json`), light and dark.
4. Dialog at 700 px: scroll dialog body or lower window height until Priority sits low and its menu opens above it. Read box of every option. Human change to another Priority, wait for note, read boxes of options, note, menu and value. Picture.

Expected:

- Step 1: card at rest reads as list of values, not as form (foreman design note 2: report it early if not). Clickable and plain values tell apart without hover. Nothing cut, long model wraps.
- Step 2: column 200 px. Every editor, list, button, error, note, reason inside window and usable, no sideways scroll.
- Step 3: no violations.
- Step 4: menu still above value. Note on menu side away from value, fully visible. Every option box same as before.

### TC11 Phone

Covers: R3.6, R6.1-R6.4

Stage: Real, `WIDTHS=390`, tap only. Item page and dialog. Items as TC10.

1. Read rows. Pictures of view, lock line, Priority, Skips with Reason, Agent and model, light and dark.
2. Tap Priority, pick. Tap Type, close sheet by tap outside.
3. Tap Skips, tick, reason, Save. Tap Agent and model, change all three, Save.
4. `refuse`, pick Priority. Picture. Human change while Priority is open. Picture.
5. Measure height of every value button, menu option, Save, Cancel, Close, Skip checkbox, and Agent, Model, Effort field. Measure Skip checkboxes and those three fields on Edit page at 390 px too. Run axe in each open state, light and dark.

Expected:

- Step 1: Agent and model row there; Repo, Branch, Created not. Values recognisable as clickable. Editors are bottom sheets like Edit page's.
- Steps 2, 3: saved values shown, outside tap sends nothing.
- Step 4: error and note fully readable.
- Step 5: Skip checkboxes and Agent, Model, Effort fields as high as on Edit page, all others at least 44 px. No sideways scroll, no violations.

## Changelog

- 2026-12-24: first draft.
- 2026-12-24: QA run 1, foreman ruling on F2, F3: TC1 step 5 clicks Type, new items have Priority Medium (also TC5 name), TC11 compares shared Skip checkboxes and Agent, Model, Effort fields with Edit page. TC10 step 4 added: note in menu that opens upward (foreman ruling on note place).
