---
status: approved
createdAt: 2026-12-20T11:20:00Z
updatedAt: 2026-12-20T19:04:22Z
approvedAt: 2026-12-20T19:04:53Z
---

# Test cases: Message the foreman from the web app

**Spec ID:** 2026-12-20-foreman-messages

By hand, headless, on finished branch after code review. Parts left to automated tests: [Coverage](#coverage).

## Preconditions

macOS or Linux, `bash`, `node` 22, checkout at branch head, clean. Hard timeout of runner's own tool on every command, at least 3 min: doorbell keeps 60 s between two sends. No step waits a fixed time: loops and `expect` end on a state. Loop that never ends = case fails.

Never: real `orca`, `claude`, `agy`, `opencode`; installed `pernixd`, its data dir, its service; a non-loopback address. **`pernix` and `pernixd` fall back to the installed Orca app when they find no `orca`.** Kit passes `--orca-cli` and `--orca-user-data` of the fake, puts the fake first on `PATH`, and `guard` checks both before every start of `pernixd`. Any `STOP` line: end the run, report it.

1. `mktemp -d /tmp/fmq.XXXXXX`, note printed path.
2. In checkout, one `bash` for all cases:

   ```bash
   export X=<printed path> W=$PWD PATH="$HOME/.cargo/bin:$PATH"
   unset CLAUDE_CONFIG_DIR ORCA_TERMINAL_HANDLE ORCA_PANE_KEY ORCA_WORKTREE_ID ORCA_USER_DATA_PATH
   unset ORCA_AGENT_LAUNCH ORCA_AGENT_LAUNCH_TOKEN
   export K=$X/kit NEW=$X/t-new OLD=$X/t-old BASE=$(git merge-base HEAD origin/main)
   export pnpm_config_store_dir=$X/ps pnpm_config_cache_dir=$X/pc pnpm_config_verify_deps_before_run=false
   export PLAYWRIGHT_BROWSERS_PATH=$W/web/.cache/ms-playwright
   mkdir -p $K/rig/src/bin
   for d in 2026-12-18-priority-size 2026-12-19-board-cards 2026-12-20-foreman-messages; do
     awk -v x="$X/" '/^```[a-z]+ kit\//{f=x $2; printf "" > f; next} /^```$/{f=""} f{print > f}' docs/specs/$d/test-cases.md
   done
   printf '. $K/more\n. $K/msg\n' >> $K/lib   # sh() of kit/ui.mjs loads only kit/lib
   sed "s|@W@|$W|" $K/rig/Cargo.toml > $K/rig/c && mv $K/rig/c $K/rig/Cargo.toml; cp Cargo.lock $K/rig/
   CARGO_TARGET_DIR=$K/rig-t cargo build --manifest-path $K/rig/Cargo.toml
   ```

3. Web, then binaries of head (`$NEW`) and of base (`$OLD`, only TC15 and TC16). `pnpm store path` must print a path under `$X`, else stop.

   ```bash
   (cd web && pnpm store path && pnpm install --frozen-lockfile && pnpm run build && node scripts/e2e.mjs install)
   b() { (cd $1 && CARGO_TARGET_DIR=$2 cargo build --locked -p pernix-cli --bin pernix \
     -p pernix-daemon --bin pernixd -p pernix-orca --features pernix-orca/fake --bin fake-orca); }
   export PERNIX_WEB=require; b $W $NEW; unset PERNIX_WEB
   mkdir $X/old-src && git archive $BASE | tar -x -C $X/old-src; b $X/old-src $OLD
   ```

4. Each case: `bash`, then `export Q=$(mktemp -d $X/c.XXXX); . $K/lib; w1 $NEW; pics`. End: `stop_all`, `exit`. Case that names another start uses that instead of `w1 $NEW`.
5. Browser: `node $K/ui.mjs <steps file>`, one width per run: `WIDTHS=1440` or `WIDTHS=390`. "Both widths" = case once per width, each from step 4. Steps file: `export default async ({ page, shot, sh, expect }) => {...}`, helpers from `kit/msg.mjs`. `sh("<kit command>")` runs CLI while page stays open. It is a new shell: keep ids it prints in JS. `PAGE ERROR` line fails the case. Look at every screenshot.
6. "No reload": set `window.__qa = 1` at start, read it at end: `1`.

Agents: `fm` = foreman's `pernix`, `ag` = another agent's. `fm watch --board --drain` is foreman's first drain: before it pernixd sees no Pernix foreman. `say <label> <command>` prints exit code and output.

Cleanup after last case: `rm -rf <printed path>`, literal path, own command. Process of a broken case: stop only pids in `$Q/*/pid` and `$Q/*/rt.pid`.

## Cases

### TC1 New item with a screenshot, from dialog to created item

Covers: R1.1, R2.1, R2.2, R2.6, R3.1, R4.1, R4.2, R5.2, R5.3, R5.6, R6.1, R6.2, R6.4, R6.7, R8.1

Both widths.

1. Browser: open `/board` (no items yet). Press "New item" of empty board, close. Press "New item" of top bar (phone: header). Note address.
2. Close. `sh("raw task seed tiny; fm watch --board --drain")`: seed first, it is an event too. Pick only project `p1` in board filter, open dialog again.
3. Press Bold, type in it, look at Preview, back to Write. Set text to these lines, with last newline: `Board "jumps" when I drag, 5 € & <b>`, empty line, `second line 🙂`. Paste `$Q/a.png` (`paste`), pick `$Q/b.png` (`attach`), drop `$Q/a.png` (event `drop` with same `DataTransfer` as `paste`). Remove the dropped one, its inserted text too. Screenshot. Submit.
4. Follow link in the toast. Leave page open, no reload from here.
5. `until [ $(rings) = 1 ]; do :; done; tail -1 $M/bin/fake-orca.log`, then `fm watch --drain | tee $Q/lines`, then `fm watch --drain`.
6. `fm message list`; `m=<id>`; `fm message show $m`; `fm message show $m --json > $Q/m.json`. `shasum` of both `path` files and of `$Q/a.png`, `$Q/b.png`.
7. As foreman, text word for word as quote:

   ```bash
   python3 -c 'import json,os; q=os.environ["Q"]; open(q+"/quote","w").write(json.load(open(q+"/m.json"))["text"])'
   q=$(cat $Q/quote; printf x); q=${q%x}   # keeps the last newline
   mk() { fm item create --key $m --type spec --status planned --title jumps --quote "$q" --project p1 --repo r1 \
     --description-file $Q/d.md --agent claude --model opus-5.5 --size small --category bug --json; }
   i=$(mk | field item); mk | field item
   fm item attach $i <path 1>; fm item attach $i <path 2>
   fm item show $i --json | python3 -c 'import json,os,sys; v=json.load(sys.stdin); print(v["history"][0]["op"]["created"]["quote"] == open(os.environ["Q"]+"/quote").read(), [a["name"] for a in v["attachments"]])'
   say unknown fm message finish $m --body x --item it_0000000001
   say finish fm message finish $m --body "Created one item." --item $i
   ```

   Then `sizes; i2=$(raw task r tiny)`, `say long fm item ruling $i2 --quote "$(cat $Q/t8193)"`, `say part fm item ruling $i2 --quote "$(cat $Q/t8192)"`.
8. Page of step 4: open the message, click item link.

Expected:

- Step 1: dialog opens over the page each time, address unchanged.
- Step 2: dialog shows `p1`. In step 1 it showed no project.
- Step 3: toolbar, preview and all three ways for an image work. After Submit dialog closes, toast "Sent to the foreman." with link. Reopened dialog is empty.
- Step 4: "Messages to the foreman" shows text start, time, "Waiting for the foreman".
- Step 5: log line is today's doorbell, `1 new watch events`. First drain: exactly one line starting `ms_`, kind `message`, `by=human`, `new-item`, text start, ` | read: pernix message show <id>`. Second drain: only `pernix: caught up`.
- Step 6: one message listed. `show` has time, kind, project `p1`, two absolute image paths. Hashes equal.
- Step 7: `mk` prints same id twice. Then `True` and two attachments. `long` refused, `part` exit 0. `unknown`: exit 16, message still listed as unfinished. `finish`: exit 0.
- Step 8: without reload state became "Done". Full text, both images, "Created one item.", link opens that item.

### TC2 Question and answer on a message

Covers: R4.1, R4.2, R5.1, R5.2, R5.4-R5.6, R6.1, R6.3-R6.5, R6.7

Both widths.

1. `fm watch --board --drain; export m=$(msg new-item "Fix the header"); fm watch --drain`. Browser: `/needs-you`, stays open. Note number at "Needs you" in navigation.
2. `sizes`, then:

   ```bash
   for f in t0 t8193; do say $f fm message ask $m --body-file $Q/$f; done
   say ask fm message ask $m --body "Which page?" --key q1; say again fm message ask $m --body "Which page?" --key q1
   say second fm message ask $m --body "And which browser?"
   ```

3. Page: read row and number. Press "Answer" with empty field and with 8193 bytes (`$Q/t8193`). Then type `Only on the phone.`
4. Hold `GET /api/messages` with `page.route`, else the live event shows the stored answer first. `lose(page, /\/answer$/)`, "Answer". Read the field. "Retry", then release.
5. `fm watch --drain`, `fm message show $m --json`, `fm item ruling $(raw task r tiny) --quote "$(fm message show $m --json | answer)"`.
6. `say ask2 fm message ask $m --body "Which colour?"`. Do not answer. Then:

   ```bash
   for f in t0 t8193; do say $f fm message finish $m --body-file $Q/$f; done
   say finish fm message finish $m --body-file $Q/t8192 --key f1; say again fm message finish $m --body-file $Q/t8192 --key f1
   say other fm message finish $m --body "other"; say late fm message ask $m --body "more?"
   web cookie /api/messages/$m/answer '{"ask":2,"text":"too late"}'
   ```

Expected:

- `t0`, `t8193`: refused, state unchanged. `ask`, both `again`, `ask2`, `finish`: exit 0. `second`, `other`, `late`: exit 10. Last line: refusal, not HTTP 200.
- Step 3: without reload row reads "The foreman asks you", question is shown once, number is one higher. Empty and too long answer send no request, page says so for too long.
- Step 4: page says it could not send, text stays, read-only, "Retry". After it: "Waiting for the foreman", question and answer in history, number as in step 1.
- Step 5: one line, kind `message-answer`, same message id, key ends `/1`. One answer stored. Ruling accepted.
- Step 6: done although second question was open. Result unchanged by `again`, `other`, `late` and the answer. Page shows "Done" and lowers the number without reload.

### TC3 No foreman, late foreman, Orca does not answer

Covers: R4.3-R4.8, R5.1

Start: `OFF=1 w1 $NEW; pics`. Both widths.

1. Browser: open dialog, type `early one`, read notice, Submit. Open Settings message (title row button), type `limit please`, Submit. Go to Needs you by toast link.
2. Open "New item", type `half done`, press "Start a foreman" in the dialog. Open "New item" again.
3. `ag watch --board --drain`.
4. Dialog of step 2 stays open, no reload: `sh("crew on; fm watch --board --drain")`, then `sh("fm watch --drain")`.
5. `sh("kill $(cat $M/rt.pid)")`. Read dialog until its notice changes. Submit.

Expected:

- Step 1: notice "No foreman is running. Your message waits until you start one." before Submit, Submit works. Needs you: both "Waiting for the foreman", same notice.
- Step 2: address `/system#start-a-foreman`, card open, text still there.
- Step 3: no line starting `ms_`.
- Step 4: first drain of the new foreman prints both messages, oldest first, then `pernix: caught up`. Next drain only `caught up`. Notice goes away without reload.
- Step 5: "Can't tell if a foreman is running. Your message waits until one reads it.", same link. Message is sent and shown as waiting.

### TC4 Restart of pernixd

Covers: R3.2, R4.1, R4.2, R5.6

`WIDTHS=1440`.

1. `fm watch --board --drain`. Browser: send `waits` with `$Q/a.png` and project `p1` filtered. Then `sh`: `msg settings asked`, `msg new-item finished`, `fm watch --drain`, ask on second, finish third. Go to Needs you, open all three, leave page open.
2. Not drained: `n=$(msg new-item undrained)`. Right after it `crash`.
3. `up $NEW`. Same page: wait until connected.

Write `fm message show <id> --json` of first three before step 2 and after step 3, `diff` them. Then `fm watch --drain`, twice.

Expected:

- `diff` empty: text, images, time, kind, project, state, question, result. Image file has same `shasum`.
- First drain: exactly one `ms_` line, of `undrained`. Second: only `caught up`.
- Page shows all four without reload, images load, number still counts the question.

An extra doorbell after a restart is known and allowed. A repeated `ms_` line is not.

### TC5 Lost answer, closed dialog, restart, Retry: one message

Covers: R2.5, R3.3, R3.4

Both widths.

1. `fm watch --board --drain`. Browser: open dialog, text `only once`, paste `$Q/a.png`, `lose(page, /^\/api\/messages$/)`, Submit.
2. Read dialog. Try to type. `sh("fm message list")`.
3. Escape. Go to Projects by navigation. Open "New item".
4. `sh("fm watch --drain")`, `sh("down; up $NEW")`, wait until "Retry" is enabled. `sh("bells")`.
5. "Retry". Then `sh("bells; fm watch --drain; fm message list")`, `sh("ls $M/data/messages")`.
6. New text `never stored`: `page.route` on `/api/messages` that holds the request, Submit, Escape, then `abort` it without `fetch`. Read toast, press its button, "Retry".
7. CLI, same key at pernixd itself:

   ```bash
   one='{"kind":"new-item","text":"k","images":[]}'; two='{"kind":"new-item","text":"changed","images":[]}'
   for t in "$one" "$one" "$two"; do KEY=samekey1 web cookie /api/messages "$t"; done; fm message list
   ```

Expected:

- Step 2: dialog open, says it could not send, text and image there, text read-only, "Retry". pernixd already has the message.
- Step 3: same text and image, still read-only, "Retry". No way to send it as a new message.
- Step 4: one `ms_` line.
- Step 5: dialog closes, "Sent to the foreman.". `bells` same number before and after Retry. Drain: only `caught up`. One message, one `ms_` folder, no `tmp-` folder.
- Step 6: toast "Couldn't send your message to the foreman.", button opens dialog with text. After Retry stored once.
- Step 7: same id twice, third is refused, not HTTP 200. One message `k`.

### TC6 Nothing to send, too large, refused by pernixd

Covers: R2.3, R2.4, R3.5

Both widths. Count `POST /api/messages` requests with `page.on("request")`.

1. Submit with empty text, with spaces and newlines only, and with only an image.
2. Text `é` x 32769 (65538 bytes): Submit. Remove one `é` (65536 bytes): Submit.
3. New text. Hold `/api/messages/uploads` with `page.route`, `attach` `$Q/a.png`, Submit. Release, wait until image is done.
4. `attach` `$Q/bad.png`, then `$Q/big.png`. Submit. "Retry" on `bad.png`, then "Remove" on both.
5. pernixd refuses: `sh("mv $M/data/messages/staged $Q/gone; mkdir $M/data/messages/staged")`, Submit. Type one more word. "Retry" on image, wait until done, Submit.

Expected:

- Request count: 0 after step 1, 1 after step 2 (only second Submit), still 1 after steps 3 and 4.
- Step 2: first Submit says text is too long, text kept.
- Step 4: each row names its reason, for `big.png` the 10 MB limit. `bad.png` fails again on Retry.
- Step 5: dialog shows a reason, text is editable at once, image is marked failed. Last Submit stores one message with one image.

### TC7 Who may send, answer, ask and finish

Covers: R3.6, R6.6

No browser.

1. Run:

   ```bash
   fm watch --board --drain; export m=$(msg new-item "mine"); fm message ask $m --body "Which?"; fm message show $m --json > $Q/before
   new='{"kind":"new-item","text":"forged","images":[]}'; ans='{"ask":1,"text":"forged"}'
   for p in b2 c3; do echo "== $p"; cli $p GET /api/messages; cli $p POST /api/messages "$new"
     cli $p POST /api/messages/$m/answer "$ans"; cli $p POST /api/messages/uploads x; done
   web none /api/messages "$new"; ORIGIN=http://evil.example web cookie /api/messages "$new"
   web cookie /api/messages/$m/ask '{"text":"x"}'; web cookie /api/messages/$m/finish '{"text":"x","items":[]}'
   say ask ag message ask $m --body x; say finish ag message finish $m --body x
   fm message --help; fm message show $m --json | diff $Q/before - && echo unchanged; fm message list
   web phone /api/messages '{"kind":"new-item","text":"from phone","images":[]}'; web phone /api/messages/$m/answer '{"ask":1,"text":"phone answer"}'
   ```

Expected:

- `b2` (foreman) and `c3`: `GET` HTTP 200, so caller is known. Every `POST`: HTTP 404.
- Web without session: HTTP 401. Wrong origin, and ask or finish from web: 4xx.
- `ask`, `finish`: exit 10.
- `--help` lists `list`, `show`, `ask`, `finish`, no command that sends or answers.
- `unchanged`, one message.
- Paired device (`phone`): HTTP 200 twice.

Human at a terminal cannot be played by an agent runner: IT1.

### TC8 Unsent text

Covers: R2.5-R2.7

`WIDTHS=1440`.

1. Open "New item", type `item text`, paste `$Q/a.png`. Close by Escape. Open Settings dialog: type `settings text`. Close by close button.
2. Go Projects, System, Board by navigation. Open each dialog again.
3. Record dialogs: `const types = []; page.on("dialog", (d) => { types.push(d.type()); void d.dismiss(); })`. With dialog closed: `const w = page.waitForEvent("dialog"); await page.close({ runBeforeUnload: true }); await w`.
4. Submit "New item". Open both dialogs again.
5. Clear settings text, close, `page.reload()`.

Expected:

- Step 2: each dialog has its own text, image only in "New item".
- Step 3: `["beforeunload"]`, page still open, texts still there.
- Step 4: "New item" empty, `settings text` still there.
- Step 5: page reloads, no second entry in `types`.

### TC9 Offline

Covers: R1.5, R2.8, R5.5

Both widths.

1. `fm watch --board --drain; export m=$(msg new-item ask); fm message ask $m --body "Which?"`. Browser: `/board`, then Settings, then Needs you by navigation, each until loaded: pernixd serves their code. Type `my answer`. Open "New item" dialog, type `before`, no items on board.
2. `sh("down")`. Wait until Submit is disabled. Type ` after`. Escape. Read "New item" in top bar or phone header, answer button on Needs you. Go to Board and Settings by navigation, read "New item" of empty board and Settings button.
3. Second run, start again at step 1: Submit with `page.route` that aborts, so "Retry" shows, then `sh("down")`.
4. Each run: `sh("up $NEW")`, wait until enabled. Submit or Retry. Send answer.

Expected:

- Offline: dialog stays open and editable, Submit or Retry disabled, "Reconnect to send.". Same for answer.
- All three "New item" entries and Settings button disabled.
- After `up`: enabled without reload, text `before after`, one message per Submit, one answer.

### TC10 Phone: 390 px, rotation, open keyboard

Covers: R2.5, R2.10, R5.8

`WIDTHS=390`, light and dark screenshot of each state.

1. Send one message, ask on it. Open dialog: 200 lines of text, one line of 300 letters without space, two images. Hold upload of the second.
2. Measure: `document.documentElement.scrollWidth`, and box of every button, link and field in the dialog.
3. `page.setViewportSize({ width: 844, height: 390 })`, read text, images, focus. Release upload. Back to 390 x 844.
4. Open keyboard, played: `keyboard(page, 420)`. Scroll text to its end. Read box of Submit.
5. Submit. Same measures on section "Messages to the foreman", message opened, answer field open, 300-letter text in it. Then `page.setViewportSize({ width: 390, height: 420 })`, scroll page to "Answer", read its box, press it. `keyboard` does not move a normal page.

Expected:

- `scrollWidth` at most 390. Each box at least 44 x 44 px.
- Step 3: same text, both images, second one becomes done, dialog still open both ways.
- Step 4: Submit whole within top 420 px and can be pressed, text scrolls under it.
- Step 5: "Answer", page scrolled, whole within the 420 px and can be pressed.

### TC11 Keyboard only, screen reader text, contrast

Covers: R2.9, R2.11, R5.8

`WIDTHS=1440`, light and dark (`page.emulateMedia({ colorScheme: "dark" })`). Start: `OFF=1 w1 $NEW; pics`. No mouse in steps 1 to 4.

1. Tab to "New item", Enter. Read `document.activeElement`. Tab 30 times, then Shift+Tab 30 times: note each focused element.
2. Type, Escape. Read focus. Enter again, Tab to Submit, Enter with a held request, then abort it. "Retry" by key.
3. Same with Settings button.
4. Needs you: `crew on`, foreman drains, asks. Reach row, open and close it, answer, all by key.
5. Read role and text of: foreman notice, sending, failed send, refused text (65537 bytes), sent toast, new question state. They must sit in an element with `role="status"`, `role="alert"` or `aria-live` that was there or was added at that moment.
6. `AxeBuilder` from `$W/web/node_modules/@axe-core/playwright` on dialog (rest, failed, offline) and on section (waiting, question, done).
7. Contrast from computed styles: text to composed background, icons to background. Cross-check two values per mode from pixels of a screenshot.

Expected:

- Step 1: focus starts in the text field, never leaves the dialog.
- Escape closes, focus is on the opener again. Every step possible by key, focus ring visible. Row says whether it is open (`aria-expanded`).
- Step 5: each state has its text in such an element.
- Step 6: no violation.
- Step 7: text at least 4.5, icons at least 3. Record lowest of each.

### TC12 Create page as before

Covers: R1.2, R1.4

Both widths.

1. `i=$(raw spike base small)`. Open dialog, type `keep`, press "Create manually". Create a Task there.
2. Open dialog again.
3. New tab (`page.context().newPage()`): `/items/new`, then `/items/new?from=$i`. Ctrl or Cmd click on "Create manually" in the dialog.
4. Edit form of `$i`: change title, save.
5. `cd web && pnpm exec playwright test form-create form-edit form-guard form-images form-lazy routes`.

Expected:

- Link goes to `/items/new`, form works, item is on the board. `keep` is still in the dialog and is not copied into the form.
- Step 3: create page each time, with `?from=` the follow-up of `$i`. Click with key opens a new tab.
- Step 4: new title saved. Step 5: exit 0.

### TC13 Settings through a message

Covers: R1.3, R2.2, R6.7, R7.1-R7.5

Both widths. Board filtered to `p1` first, `fm watch --board --drain` done. Start values: 7 cards per column, Auto Merge off, Auto Approve on.

1. Settings page: read spoken name and tooltip of icon button in title row. Open dialog, screenshot. Send `At most 4 items in progress. QA agent on high effort. 9 cards per column. Auto Merge default on, Auto Approve default off. And let my phone open Pernix.`
2. As foreman, from text of manual section Messages alone: read message, do it, finish. Expected changes, `<text>` = text of message: `fm limit set 4`, `fm settings role-agent qa --agent claude --model opus --effort high --quote "<text>"`, `fm settings cards-per-column 9 --quote "<text>"`. No other change. Finish last.
3. Browser: Needs you, then Settings. `sh("fm settings cards-per-column")`, `sh("down; up $NEW")`, wait until connected, same command again. On Settings set cards per column to 7, same command again.
4. Outside a message: `fm message list`, then the human tells the foreman in his terminal `6 cards per column, 5 items in progress, QA back to medium effort.` Follow manual again, these words as quote.
5. `fm limit; fm settings role-agents; fm settings cards-per-column; fm settings auto-merge; fm settings auto-approve` to a file. Send settings message `Switch the app to the dark theme.` (kept per browser, no command changes it). Follow manual again. Run the line again, `diff`.

Expected:

- Name and tooltip "Ask the foreman to change settings". Dialog has no "Create manually" and no project. `fm message show --json`: kind `settings`, no `project`.
- Step 2: all three commands exit 0.
- Step 3: one result names limit, QA agent and cards per column with old and new value, and for Auto Merge default, Auto Approve default and network access the Settings page or the command. Settings shows 4, QA on high, 9, Auto Merge Off, Auto Approve On, no added address. Command prints 9 and one line with 9, time, foreman's handle and the whole message text, same after restart. After the change by hand: 7, same single line.
- Step 4: no unfinished message, all three commands exit 0. `fm settings cards-per-column` prints 6 and two lines, oldest first.
- Step 5: `diff` empty. Result names the place where the human changes it (account menu, Theme).

### TC14 List in Needs you

Covers: R5.1, R5.7, R6.1

Both widths.

1. Browser: `/needs-you`, no message yet.
2. Foreman drains. `for n in $(seq 1 23); do d=$(msg new-item "done $n"); fm message finish $d --body "r $n"; done`, keep id of `done 1`. Then `msg new-item "wait $n"` for 1 to 25, `msg new-item ask1`, `msg new-item ask2`, ask on both, `ask1` first.
3. Read section top to bottom, and number at "Needs you".
4. `fm message list`, `fm message show <id of done 1>`.

Expected:

- Step 1: no section. Step 3: `ask2`, `ask1`, then `wait 25` to `wait 1`, then at least `done 23` to `done 4`. Number counts 2.
- Step 4: 27 lines, no done one. `done 1` can still be read with its result.

### TC15 Manual, skill, help and versions

Covers: R7.2-R7.4, R8.1-R8.5

1. `node scripts/build.mjs --check; node --test tests/unit/pernix-manuals.test.mjs tests/unit/pernix-skill.test.mjs`. `git diff --stat $BASE HEAD -- src/pernix crates web`.
2. Read `pernix/agents/pernix-foreman.md`: First action, Watch lines, Messages, Reaching the human, Resume. Read Doorbell and Messages in `pernix/skills/pernix/SKILL.md`. `fm watch --help`, `fm message --help`, `fm settings <form> --help` for `cards-per-column`, `auto-merge`, `auto-approve`. `grep -rn -e '--message' src/pernix pernix`.
3. Play a lost context from manual text alone: `fm watch --board --drain; m=$(msg new-item lost); fm watch --drain`, create item as the manual says, do not finish. Now follow Resume as a foreman that knows nothing.
4. Versions, each in its own start:

   ```bash
   CLI=$OLD say old-cli fm item list; CLI=$OLD say old-watch fm watch --drain     # after: w1 $NEW
   CLI=$NEW say new-cli fm message list; CLI=$NEW say new-watch fm watch --drain  # after: w1 $OLD
   ```

Expected:

- Step 1: exit 0 twice. Plugin source and binary both changed in this branch.
- Step 2 finds: read from watch line; vehicle by "Routing a request"; message as quote, over 8192 bytes a part word for word; images attached; ask on message only while no item exists, then on item thread; finish with result and ids; unfinished messages listed at start and at every resume; question on a message as the only exception to "item thread"; in-progress limit by command, agent per role and cards per column with the human's words as quote, all three also outside a message; both Auto defaults and network access by the human only; old and new value in result, any other setting unchanged and page or command named, one result for both. Skill and `watch --help` have both line kinds, skill has four commands, and cards per column by the human or by the foreman with `--quote`. Help of `cards-per-column` has `--quote`, help of both Auto forms has neither `--quote` nor `--message`. `grep` finds nothing.
- Step 3: Resume leads to `message list`, create with same `--key` returns the item already made, message gets finished. One item.
- Step 4: four times exit 4 with today's version text.

### TC16 Who may set cards per column, and what stays with the human

Covers: R7.4, R7.5, R7.8

No browser. The human is the web app's own request with his session.

1. Run:

   ```bash
   fm watch --board --drain; s=$(msg settings open); sizes
   vals4() { local k; for k in cards-per-column auto-merge auto-approve listen; do fm settings $k; done; }
   step() { say "$@"; fm settings cards-per-column; }   # value after each step
   c="settings cards-per-column"; api=/api/settings/cards-per-column
   vals4 | tee $Q/before
   step no-quote fm $c 9
   step blank fm $c 9 --quote " "; step long fm $c 9 --quote "$(cat $Q/t8193)"
   cli b2 PUT $api '{"cardsPerColumn":9,"quote":" "}'; cli b2 PUT $api "{\"cardsPerColumn\":9,\"quote\":\"$(cat $Q/t8193)\"}"
   step range-0 fm $c 0 --quote "No cards."; step range-100 fm $c 100 --quote "Hundred cards."
   step other ag $c 9; step other-quote ag $c 9 --quote "Nine cards."
   for who in fm ag; do for k in "auto-merge on" "auto-approve off" "listen add 127.0.0.1"; do
     say "$who $k" $who settings $k
     say "$who $k quote" $who settings $k --quote "Do it."; say "$who $k message" $who settings $k --message $s
   done; done
   vals4 | diff $Q/before - && echo unchanged
   step good fm $c 9 --quote "Nine cards."
   METHOD=PUT web cookie $api '{"cardsPerColumn":8}'; fm $c
   ```

2. File from before the change, start of its own with `w1 $OLD`:

   ```bash
   fm limit set 4; METHOD=PUT web cookie /api/settings/cards-per-column '{"cardsPerColumn":8}'; cat $M/data/settings.json
   down; up $NEW; fm limit; fm settings cards-per-column
   fm settings cards-per-column 9 --quote "Nine cards."; fm limit
   ```

Expected:

- `before`: 7, off, on, no added address. So each command would change its value.
- `no-quote`, `other`, `other-quote`: exit 10. `blank`, `long`: exit 2. Both `cli` lines: HTTP 422. `range-0`, `range-100`: exit 15. 7 and no words after each step.
- Auto Merge, Auto Approve, `listen`, for `fm` and `ag`: exit 10 without a flag, text says only the human may do it. Exit 2 with `--quote` or `--message`, no such flag.
- `unchanged`.
- `good`: exit 0, then 9 and one line with "Nine cards.". Human: HTTP 200, then 8 and the same single line.
- Step 2: file has 4 and 8, no `cardsPerColumnChanges`. New version prints 4, then 8 without a line of words. Last command: 9 with one line, limit still 4.

## Check for the human

- **HC1 (R2.10).** On a real iPhone or Android phone: open dialog, type ten lines with the keyboard open, Submit is visible above it, rotate, press it. Same once for "Answer" on Needs you: page may be scrolled to it, then it must be whole above the keyboard and can be pressed. No code keeps it there. Headless browser has no keyboard, TC10 only plays its size. Not needed for a pass of this run. Result names it as open.

## Coverage

| Criterion | Where |
| --- | --- |
| R1.1-R1.5 | TC1, TC12, TC13, TC12, TC9 |
| R2.1-R2.11 | TC1, TC1 + TC13, TC6, TC6, TC5 + TC8 + TC10, TC1 + TC8, TC8, TC9, TC11, TC10 + HC1, TC11 |
| R3.1-R3.6 | TC1, TC4, TC5, TC5, TC6, TC7 |
| R4.1-R4.8 | R4.1 and R4.2: TC1 + TC2 + TC4. R4.3 to R4.8: TC3 |
| R5.1-R5.8 | TC14, TC1 + TC2, TC1, TC2, TC2 + TC9, TC1 + TC2 + TC4, TC14, TC10 + TC11 |
| R6.1-R6.7 | TC1, TC1, TC2, TC1 + TC2, TC2, TC7, TC1 + TC2 + TC13 |
| R7.1-R7.5, R7.8 | TC13, TC13 + TC15, TC13 + TC15, TC13 + TC15 + TC16, TC13 + TC16, TC16. R7.6 and R7.7 are dropped |
| R8.1-R8.5 | TC15 |

Parts of a covered criterion that no case can show:

- R3.6, R6.6 human at a terminal: IT1.
- Human's own settings commands without a quote (requirements, Constraints): an agent runner cannot play him. Existing tests that stay: design C10, Tests.
- R4.4 coordinator with a dispatch, Run coordinator without board subscription: UT1.
- R3.3 no answer for 30 s: no test, needs wall-clock time. Same path as the aborted request of TC5 (design, Integration tests).
- R2.11, R5.8 real speech of a screen reader: not headless. TC11 checks roles, names and live text.

## Kit

Files of both earlier kits, plus these two.

```bash kit/msg
# Sourced by the last line of kit/lib, after kit/more. Doorbell receipts, a Run that can be switched off, web and CLI listener calls.
# guard: the orca that pernixd and pernix find is the fake, and its runtime dir is in this case dir
guard() { local o; o=$(bg PATH=$M/bin:/usr/bin:/bin /usr/bin/which orca)
  [ "$o" = "$M/bin/orca" ] && cmp -s $M/bin/orca $NEW/debug/fake-orca || { echo "STOP: not the fake orca" >&2; return 1; }
  case "$(cat $M/udp)" in $Q/pernix-fake-*) ;; *) echo "STOP: not the fake runtime" >&2; return 1;; esac; }
# world: as in kit/lib, plus accepted doorbells and a paired-device session. OFF=1: no foreman Run
eval "$(declare -f world | sed '1s/world/world0/')"
world() { local n; world0 "$@" || return 1
  echo '{"ok":true,"result":{"messageId":"msg_000000000001"}}' > $M/bin/ok.json
  for n in $(seq 1 64); do printf 'orchestration send --from pernix --to run:run_ef4146b6df13 --type status --subject pernix: %s new watch events; run pernix watch --drain --body Pernix has %s new watch events for you. Run: pernix watch --drain --json\tok.json\t0\n' $n $n; done > $M/bin/fake-orca.cfg
  python3 -c 'import hashlib,os,sys,time; m=sys.argv[1]; s=os.urandom(32); k=bytes.fromhex(open(m+"/data/session.key").read()); open(m+"/data/sessions","a").write("%s %d r\n" % (hashlib.sha256(k+s).hexdigest(), time.time()//86400)); open(m+"/phone","w").write(s.hex())' $M
  [ -z "$OFF" ] || crew off; }
# crew <on|off>: Orca lists terminal b2 as coordinator of a Run, or not. pernixd learns it at its next read
crew() { python3 -c 'import json,sys; p,h=sys.argv[1:]; v=json.load(open(p)); v["runs"][0]["coordinator_handle"]=h; json.dump(v, open(p,"w"))' \
  $M/fx/orchestration.runList.json $H$([ $1 = on ] && echo b2 || echo ee); }
# up <target dir>: as in kit/lib, with guard, same port after a restart, and no output into the caller's pipe
up() { export T=$1; local a=127.0.0.1:0; [ ! -s $M/ui ] || a=$(sed 's|http://||' $M/ui); guard || return 1
  (bg PATH=$M/bin:/usr/bin:/bin $T/debug/pernixd run --data-dir $M/data --ui-addr $a --orca-cli $M/bin/orca \
    --orca-user-data "$(cat $M/udp)" --gh /usr/bin/false >> $M/log 2>&1 < /dev/null) &
  echo $! > $M/pid
  until fm system 2>/dev/null | grep -q '^repo r1'; do kill -0 $(cat $M/pid) || return 1; done
  fm system | sed -n 's|.*  ui \([0-9.:]*\) .*|http://\1|p' > $M/ui; }
# crash: pernixd ends without a goodbye
crash() { local p=$(cat $M/pid); kill -9 $p; while kill -0 $p 2>/dev/null; do :; done; }
# rings: doorbells sent. bells: doorbell cycles opened (written before pernixd answers)
rings() { grep -c '^orchestration send --from pernix ' $M/bin/fake-orca.log || :; }
bells() { grep -c '"op":"bell"' $M/data/watch.jsonl || :; }
# msg <new-item|settings> <text>: the human sends a message without the dialog, prints its id
msg() { human /api/messages "{\"kind\":\"$1\",\"text\":\"$2\",\"images\":[]}" | field id; }
# answer: last answer in a message read from stdin
answer() { python3 -c 'import json,sys; print(json.load(sys.stdin)["asks"][-1]["answer"]["text"], end="")'; }
# web <cookie|phone|none> <path> <json>: UI listener as this computer, a paired device or nobody. KEY, ORIGIN, METHOD optional
web() { local u=$(cat $M/ui) c=x=y; [ $1 = none ] || c="pernix_session_${u##*:}=$(cat $M/$1)"
  curl -sS --max-time 20 -w '\nHTTP %{http_code}\n' "$u$2" -H "Cookie: $c" -H "Origin: ${ORIGIN:-$u}" -H 'Content-Type: application/json' \
    -H "Idempotency-Key: ${KEY:-$(uuidgen)}" ${METHOD:+-X $METHOD} -d "$3"; }
# cli <b2|c3> <GET|POST> <path> [body]: raw request of that agent on the CLI listener
cli() { local p=$1 v=$2 u=$3; shift 3
  clean ORCA_TERMINAL_HANDLE=$H$p ORCA_PANE_KEY=tab-$p:leaf-$p ORCA_WORKTREE_ID=wt-$p $K/rig-t/debug/claude /usr/bin/curl -sS --max-time 20 \
    -w '\nHTTP %{http_code}\n' --unix-socket $M/data/run/pernixd.sock -X $v http://pernixd$u -H "X-Pernix-Token: $(cat $M/data/cli.token)" \
    -H "X-Pernix-Terminal: $H$p tab-$p:leaf-$p wt-$p" -H 'X-Pernix-Agent: claude opus-5.5' -H 'Content-Type: application/json' \
    -H "Idempotency-Key: $(uuidgen)" ${1:+-d "$1"}; }
# pics: a.png and b.png real, bad.png no image, big.png over 10 MiB. sizes: texts of 0, 8192 and 8193 bytes
pics() { cp $W/web/public/agents/claude.png $Q/a.png; cp $W/web/public/agents/antigravity.png $Q/b.png; echo text > $Q/bad.png
  { head -c 8 $Q/a.png; head -c 10485761 /dev/zero; } > $Q/big.png; }
sizes() { local n; for n in 0 8192 8193; do python3 -c 'import sys; print("a"*int(sys.argv[1]), end="")' $n > $Q/t$n; done; }
```

```js kit/msg.mjs
// Helpers for steps files: import { open, text, submit, paste, attach, lose, keyboard } from process.env.K + "/msg.mjs"
import { readFileSync } from "node:fs";
export const dialog = (page) => page.getByRole("dialog");
export const text = (page) => dialog(page).locator("textarea");
export const submit = (page) => dialog(page).getByRole("button", { name: "Submit", exact: true });
// open: presses the first button of that name on the current page
export const open = async (page, name = "New item") => {
  await page.getByRole("button", { name, exact: true }).first().click();
  await text(page).waitFor();
};
export const paste = (page, file) =>
  text(page).evaluate((el, b64) => {
    const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const dt = new DataTransfer();
    dt.items.add(new File([bytes], "shot.png", { type: "image/png" }));
    el.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
  }, readFileSync(file).toString("base64"));
// attach: the editor takes files only after a press of its own button
export const attach = async (page, file) => {
  const [chooser] = await Promise.all([
    page.waitForEvent("filechooser"),
    dialog(page).getByRole("button", { name: "Attach image" }).click(),
  ]);
  await chooser.setFiles(file);
};
// lose: pernixd gets the next matching request and answers, the page never sees the answer
export const lose = (page, path) =>
  page.route((u) => path.test(u.pathname), async (r) => {
    await r.fetch();
    await r.abort();
  }, { times: 1 });
// keyboard: the part of the screen a phone keyboard leaves free
export const keyboard = (page, height) =>
  page.evaluate((h) => {
    Object.defineProperty(window.visualViewport, "height", { value: h, configurable: true });
    window.visualViewport.dispatchEvent(new Event("resize"));
  }, height);
```

## Changelog

- 2026-12-20: first version. Run so far: kit extraction, `world`, `crew`, `guard` (also refusing a wrong `orca`), doorbell receipt. Not run: every case, `up`, `cli`, `web`, `kit/msg.mjs`. They need `pernixd` with this change.
- 2026-12-20: Q1 ruled. TC13, TC15 and Coverage follow, TC16 added for refusals.
- 2026-12-20: Q1 ruled again (th_058124f203). TC13, TC15, TC16 and Coverage follow: cards per column with quote, both Auto defaults human only, no message id. `web` of Kit takes METHOD.
- 2026-12-20: early QA run on 3d885629. Steps corrected in TC1 (seed before first drain), TC2 (list held), TC9 (Board and Settings opened before `down`), TC10 (real 420 px window for "Answer"). HC1: page may be scrolled.
