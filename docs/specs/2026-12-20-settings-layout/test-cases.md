---
status: approved
createdAt: 2026-12-20T12:55:26Z
updatedAt: 2026-12-20T23:13:38Z
approvedAt: 2026-12-20T23:14:27Z
---

# Test cases: Settings page, one column with headings at the left

**Spec ID:** 2026-12-20-settings-layout

By hand, headless, on branch head after code review. Independent QA agent: no desktop, no browser extension, no phone.

Not checkable here, name it in the report:

- Voice of a real screen reader. TC12 reads names, descriptions and live regions from the page.
- Real phone: Safari, soft keyboard, finger. TC13 uses Chromium with touch at 390 px.
- Real second device, real network address, camera on QR code. No listener on a non-loopback address is allowed. TC10 uses a paired session through the fake.
- Cards per column while loading (part of R4.1) and "Can't load cards per column." (T20, part of R4.2): until the board was read once, shell shows an empty page or its own "no data" page instead of Settings (`web/src/shell/Shell.tsx`, `body`). Unit test `CardsPerColumn.test.tsx` settles both.
- How long "Saved" stays: looked at once in TC2, never pass or fail on seconds.

## Preconditions

macOS or Linux, `bash`, `node` 22, checkout at branch head, clean. Hard timeout of runner's own tool on every command. No fixed waits: wait on page state or CLI output.

Two stages. Each case names its stage.

- **Fake**: built web on `web/e2e/fake`, with `kit/qa.ts` below. For look, errors, offline, network.
- **Real**: built `pernixd`, `pernix`, embedded web, fake Orca, scratch repo. Kits of `docs/specs/2026-12-18-priority-size/test-cases.md`, `docs/specs/2026-12-19-board-cards/test-cases.md`, plus `kit/set` below.

Never: real `orca`, `claude`, `agy`, `opencode`; installed `pernixd`, its data dir, its service; a non-loopback listener. **`pernix` and `pernixd` fall back to the installed Orca app when no `orca` is on `PATH`.** Real stage starts only with `w1`, which puts the fake first and checks it. Any `STOP` line: end the run, report it.

1. `mktemp -d /tmp/stq.XXXXXX`, note printed path.
2. In checkout, one `bash` for all cases:

   ```bash
   export X=<printed path> W=$PWD PATH="$HOME/.cargo/bin:$PATH"
   unset CLAUDE_CONFIG_DIR ORCA_TERMINAL_HANDLE ORCA_PANE_KEY ORCA_WORKTREE_ID ORCA_USER_DATA_PATH
   unset ORCA_AGENT_LAUNCH ORCA_AGENT_LAUNCH_TOKEN
   export K=$X/kit NEW=$X/t-new BASE=$(git merge-base HEAD origin/main)
   export pnpm_config_store_dir=$X/ps pnpm_config_cache_dir=$X/pc pnpm_config_verify_deps_before_run=false
   export PLAYWRIGHT_BROWSERS_PATH=$W/web/.cache/ms-playwright
   mkdir -p $K/rig/src/bin $X/att $X/shots
   for d in 2026-12-18-priority-size 2026-12-19-board-cards 2026-12-20-settings-layout; do
     awk -v x="$X/" '/^```[a-z]+ kit\//{f=x $2; printf "" > f; next} /^```$/{f=""} f{print > f}' docs/specs/$d/test-cases.md
   done
   printf '. $K/more\n. $K/set\n' >> $K/lib   # sh() of kit/ui.mjs loads only kit/lib
   sed "s|@W@|$W|" $K/rig/Cargo.toml > $K/rig/c && mv $K/rig/c $K/rig/Cargo.toml; cp Cargo.lock $K/rig/
   CARGO_TARGET_DIR=$K/rig-t cargo build --manifest-path $K/rig/Cargo.toml
   ```

3. Web of head and of base, then binaries of head. `pnpm store path` must print a path under `$X`, else stop. If `pnpm` fails with `Cannot find module …/pnpm.cjs`: put a two-line wrapper `pnpm` in `$X/bin`, first on `PATH`, that runs `bin/pnpm.mjs` of the same Corepack folder with `node`. Do not repair the Corepack folder.

   ```bash
   (cd web && pnpm store path && pnpm install --frozen-lockfile && pnpm run build > $X/size-new && node scripts/e2e.mjs install)
   mkdir $X/old-src && git archive $BASE | tar -x -C $X/old-src
   (cd $X/old-src/web && pnpm install --frozen-lockfile && pnpm run build > $X/size-old)
   PERNIX_WEB=require CARGO_TARGET_DIR=$NEW cargo build --locked -p pernix-cli --bin pernix \
     -p pernix-daemon --bin pernixd -p pernix-orca --features pernix-orca/fake --bin fake-orca
   cp $K/qa.ts web/e2e/qa-kit.ts
   ```

4. Pictures: `pernix item download it_16051212eb direction-B.png -o $X/att/direction-B.png`, and `A2-dirty.png`, `A3-saving.png`, `A4-saved.png`, `A5-error.png`, `A6-loading.png`, `A7-offline.png`, `A8-project.png`, `A9-details.png` the same way from `it_9dccbb884b`. Only use of the installed `pernix`.

**Fake case:** uncommitted `web/e2e/qa-<n>.spec.ts`:

```ts
import * as k from "./qa-kit";
k.test("TC<n>", async ({ fake, page, isMobile }) => {
  await k.open(page, fake, { width: isMobile ? 390 : 1440, scheme: "light" });
});
```

Run: `(cd web && node scripts/e2e.mjs e2e/qa-<n>.spec.ts --project=desktop)`, for 390 px `--project=mobile`. `k.open` shows the state of `direction-B.png`: limit 3, 0 in progress, both switches on, Coordinator and QA set, 192.0.2.10 and 192.0.2.24. Page errors, CSP violations and nested controls fail the case by themselves.

| State | How |
| --- | --- |
| Saving stays | `const go = fake.hold("<path>")`, end: `go()` |
| "Saved" and messages stay | `k.freeze(page)` before the press: page's clock stands still |
| Changed elsewhere | `k.put("<path>", body)`, then `k.refresh(page)`: page's own refresh, now |
| Refused or failed | `k.answer(page, "<path>", { status, body })`, returned function ends it |
| Lost answer | `k.lose(page, "<path>", { stored, read })`, `.keys` = keys sent, `.end()` ends it |
| Old answer arrives late | `k.late(page, "<path>")`: `.began()`, `.release()`, `.ended()` |
| Read fails | `k.broken(page, "<path>")`, returned function ends it. Empty body, `k.broken(page, "<path>", k.ERR)` for pernixd's JSON 500 |
| Loading | `k.open(…, { path: "/board" })`, then `fake.hold`, then press "Settings" in the navigation |
| Reconnecting, no banner | `k.drop(page, fake)` |
| Offline banner, then back | `k.offline(page)` after `k.drop`, then `k.back(page, fake)` |
| Older pernixd | board: `k.oldBoard(page)` before `k.open`. Others: `fake.setSystem({ ...systemSample, inProgress: undefined })`, `fake.onAutoMergeDefault(() => ({ status: 404 }))`, `fake.onAutoApproveDefault(…)`, `fake.onListen(…)` same |
| Other device | `k.other` instead of `k.test`, `{ desk: false }` |
| Network refusal | `const refuse = await k.open(…)`, `refuse.next = "too-many"`, `null` ends it |
| What was sent | `k.writes(fake)` |

Paths: limit `/api/limit`, cards `/api/settings/cards-per-column`, switches `/api/settings/auto-approve`, `/api/settings/auto-merge`, agents `/api/settings/role-agents`, network `/api/settings/listen`. Bodies: `{ inProgressLimit: 8 }`, `{ cardsPerColumn: 9 }`, `{ on: false }`, `{ role: "qa", entry: { agent, model, effort } }`. Fixtures come from `./fake/fixtures`.

**Real case:** new subshell, `export Q=$(mktemp -d $X/c.XXXX); . $K/lib; w1 $NEW`. Browser: `node $K/ui.mjs <steps file>`, `sh("<kit command>")` runs CLI while page stays open. End: `stop_all`, `exit`.

"Six views" = 2560, 1440, 390 px, each light and dark. Full-page picture: set window height to page height first, else phone's tab bar covers rows. Look at every screenshot. Compare with a picture = same places, order, shapes, words, colour role. Where picture and texts T1 to T20 of requirements.md differ, the texts win. Where picture and design.md [Layout](./design.md#layout) differ, the design wins.

Cleanup: delete `web/e2e/qa-*`, `git status` clean, then `rm -rf <printed path>`, literal path, own command.

## Cases

### TC1 Page against the picture

Covers: R1.1-R1.4, R2.1, R2.2, R5.1, R5.2, R5.8

Stage: Fake, six views. 390 px with `k.other` and `desk: false`, as drawn.

1. Screenshot each view, put it next to `direction-B.png` and `A4-saved.png` (colours of light mode at 2560 and 390 px).
2. Measure at 1440 and 390 px every row of design table Layout that has a number. 2560 px: left and right edge of column, heads and rows.
3. 1440 px: hover model of Coordinator and of QA.
4. `k.put` Product to `{ agent: "codex", model: null, effort: null }`.
5. Look at 1223, 960, 959, 640 and 639 px.

Expected:

- Same as picture. Allowed: texts of T1 to T20, icon `send` in foreman button, names of networks on 390 px, number at "Needs you", font rendering.
- Measures within 1 px. 2560 px = 1440 px with more empty space at the right.
- Foreman button beside title, at 390 px at right edge of title row.
- Step 3: tooltip has agent's name and exact id, `claude-opus-5-5`, `gpt-5.2`.
- Step 4: logo, "Codex", no bars, no effort word, no gap that looks broken.
- Step 5: no overlap, no cut word. Heads stand above rows from 959 px down.
- No "Clear" anywhere on the page.

### TC2 Switch

Covers: R2.3, R2.5, R3.1, R3.6, R3.11-R3.13

Stage: Fake, 1440 px. Steps 1 to 4 for Auto Approve and Auto Merge each.

1. `k.freeze`, `fake.hold`, press switch. Screenshot, compare with `A3-saving.png`. Press again. Release. Compare with `A4-saved.png`. Note place and size of every row before, while saving and after.
2. Put focus and text `5` into limit field. `k.put` the other value, `k.refresh`.
3. `k.freeze`, `k.late`, `k.refresh`. When `began()` is 1: `fake.hold`, press switch, `release()` old answer, wait until `ended()` is 1, then release hold. Again with release only after "Saved" shows. After each: end `k.late`, `k.refresh(page, "<path>")`.
4. `k.broken`, `k.refresh(page, "<path>")`.

`k.refresh` on a frozen clock moves it by frames until the read came, then 100 ms more: effects of the answer run, "Saved" stays.
5. Once, clock running: press a switch, look until "Saved" is gone.

Expected:

- Step 1: no question, one request, also after second press. "Saving…", then "✓ Saved" beside the name, On or Off is the pressed value all the time. No row moves or changes size. No message at screen edge.
- Step 2: switch shows new value without reload, no "Saved". Focus and `5` still in limit field.
- Step 3: switch keeps the pressed value every time, also after the last refresh.
- Step 4: value stays, no error.
- Step 5: goes away by itself.

### TC3 Number

Covers: R2.3, R2.5, R3.2-R3.6, R4.9

Stage: Fake, 1440 px and 390 px. Each step for In-progress limit and Cards per column.

1. Type `8`. Compare with `A2-dirty.png`. Read `k.writes`.
2. `k.freeze`, `fake.hold`, Enter, Enter again, type `9`, Escape. Release. Type `6`, press Save.
3. Type `0`, `100`, `1.5`, `-3`, `a`, empty, one by one, Enter after each. Then Cancel.
4. Type `07`, read row, Escape. Type saved number itself, read row.
5. Type `5`, then `k.put` value `4`. Limit: `k.refresh`.
6. Type `12`. `k.drop`. `k.back`. Enter.

Expected:

- Step 1: coloured edge, T17, Cancel, Save. Nothing sent.
- Step 2: no question. One request for `8`, one for `6`. While saving, field keeps `8`. "Saving…", "✓ Saved", line under row gone. No message at screen edge, no other row moves.
- Step 3: error of T17 each time, Save off, nothing sent. Cancel: saved number, line gone.
- Step 4: `07` counts as 7. Saved number: no line.
- Step 5: field shows `4`, no "Saved", line gone.
- Step 6: `12` stays through the lost connection and is saved after it.

### TC4 Real pernixd: page, board and CLI agree

Covers: R3.7, R3.11

Stage: Real, `WIDTHS=1440`. No reload after step 1: set `window.__qa = 1` on both pages, read it at end.

1. `for n in 1 2 3 4 5; do raw spike s$n small; done`. Open `/settings`, and `/board` in a second page of same context.
2. In Settings: both switches to the other value, limit `4`, cards per column `3`. `sh("stored")` after each. Look at board column Planned.
3. `sh("fm limit set 6")`, `hput /api/settings/auto-merge '{"on":false}'`, `hput /api/settings/auto-approve '{"on":true}'`, `hput /api/settings/cards-per-column '{"cardsPerColumn":4}'`.
4. Foreman, with the human's words: `sh('fm settings cards-per-column 2 --quote "2 cards per column please." && stored')`.
5. QA to another effort in Settings, `sh("stored")`. "Use default", `sh("stored")`.

Expected:

- Step 2: `stored` has each value at once. Planned shows 3 cards and "Show 2 more" without reload.
- Steps 3 and 4: Settings shows every new value, no "Saved", board follows too. Commands exit 0.
- Step 5: `stored` lists QA, then no longer.
- `window.__qa` is `1` on both pages.

### TC5 Saving fails

Covers: R2.4, R3.8-R3.10, R4.4, R7.7

Stage: Fake, 1440 px. Step 1 also at 390 px.

1. `k.answer` per row of the table, then press switch, or type `8` and Enter. Screenshot, compare with `A5-error.png`. Use another row meanwhile.

   | Setting | Answer | Text |
   | --- | --- | --- |
   | Limit | 403 `ruleError({ "actor-not-allowed": { role: "AG", action: "override" } })` | Only you or the foreman can change the limit. The limit is still 3. |
   | Limit | 500 | Couldn't save. The limit is still 3. |
   | Cards | 500 | Couldn't save. Cards per column is still 7. |
   | Auto Merge | `autoMergeHumanOnly` | Only you may change Auto Merge. Auto Merge is still on. |
   | Auto Approve | `autoApproveHumanOnly` | Only you may change Auto Approve. Auto Approve is still on. |
   | Auto Merge | 500 | Couldn't save. Auto Merge is still on. |
   | Limit, cards | 400 `{ kind: "bad-request", detail: { "bad-request": { field: "x" } }, message: "bad request" }` | Enter a whole number from 1 to 99. |
   | Auto Merge, Auto Approve | 404 | Update pernixd to set the Auto Merge default / … Auto Approve default |

2. After a 500: `k.put` value `4` for limit and cards, `k.refresh`.
3. After a 500, with a new page each: end the failure, "Try again". Then Cancel after another 500 of a number.
4. `k.lose` for limit, cards, Auto Merge, Auto Approve, each with: `stored: true, read: true`; `stored: false, read: true`; `stored: false, read: false`. Third: `.end()`, "Try again".

Expected:

- Text under its own row only, whole sentence, red. Other rows work, no message at screen edge.
- Switch shows saved value and has "Try again". Number keeps `8`, has Cancel and "Try again". 400: range error alone, Save off. 404: that text alone, no switch, no "Try again".
- Step 2: field shows `4`, error gone.
- Step 3: "Try again" sends same value once, "Saved". Cancel: saved number, error gone.
- Step 4: `.keys` has two equal keys per press. First: "Saved", new value. Second: "Couldn't save." and value that holds. Third: "Can't reach pernixd. The change may have been saved.", after "Try again" "Saved".

### TC6 Loading, read errors, older pernixd

Covers: R1.5, R4.1-R4.6

Stage: Fake, 1440 px. Steps 1 and 2 also 390 px.

1. Loading: hold `/api/system`, `/api/settings`, `/api/agents`, and code of agents (`page.route(/assets\/RoleDefaults-.*js/, …)` with `k.gate()`), press "Settings". Compare with `A6-loading.png`. Release all.
2. Each alone with `k.broken`, then press "Settings": `/api/system`, `/api/settings/auto-approve`, `/api/settings/auto-merge`, `/api/settings/role-agents`, `/api/settings/listen` with `k.ERR`. Use one other row. End failure, "Retry".
3. Code of agents: `page.route(/assets\/RoleDefaults-.*js/, (r) => r.abort())`, press "Settings". `page.unroute`, "Retry".
4. `k.open`, `k.broken(page, "/api/system")`, `k.refresh`. End failure, "Retry".
5. Older pernixd, each state of the table.

Expected:

- Step 1: title has focus. All names and help texts, no count, grey bars, controls off. Cards per column already has its value. Address rows have bars only, no name.
- Steps 2 and 3: T20 under rows of that read only, with "Retry". After it: values. No banner about settings.
- Step 4: 3 stays, "Can't refresh the limit." with age and "Retry", only there. After it: gone.
- Step 5: cards per column 7 and usable. No limit row, no gap or double line. Both switch texts of TC5 without switch. "Update pernixd to change network access", no "Retry".

### TC7 Offline and back

Covers: R4.7-R4.9

Stage: Fake, 1440 px light, 390 px dark.

1. Type `8` in limit. `k.drop`. Screenshot.
2. `k.offline`. Compare with `A7-offline.png`. List every control in `main` with its off state. Press switch by mouse, Enter in limit field.
3. `k.back`. Save `8`.

Expected:

- Step 1: "Reconnect to save." once on the page, no banner. Nothing moves.
- Step 2: app's banner, no "Reconnect to save.". Values readable, `8` too. Every control off: both numbers, both switches, "Applies to", "Change", "Pair a device", "Remove", "Add an address", foreman button. No row has an error. Nothing sent.
- Step 3: without reload all controls on, `8` is saved.

### TC8 Agents for all of Pernix and for a project

Covers: R1.5, R5.1-R5.7, R7.4

Stage: Fake, 1440 px and 390 px. Message at screen edge = toast.

1. "Change" of QA. Compare with `A9-details.png`. Open Effort, Escape. Pick `medium`, Cancel. Read `k.writes`.
2. "Change", Save without a change. "Change", `low`, Save. Read row and count.
3. `k.answer(page, "/api/settings/role-agents", { status: 500 })`. "Change", `medium`, Save. Then "Use default". End failure, "Use default".
4. "Change" of Product: read footer. Cancel.
5. "Applies to": `sample-web`. Compare with `A8-project.png`. "Change" of Coordinator: effort `low`, Save. "Change" again: read footer, "Use default".
6. Product of project: `medium` to `high`, Save, "Change", read footer, Cancel. Back to "All of Pernix".
7. `fake.onProjectCommand(() => ({ status: 200, body: { id: "x", held: 1, repos: 2, summary: "Saved in 1 of 2 repos; the rest get it at the next sync." } }))`, save a role of the project. Then `fake.setProject("sample-web", projectView({ repos: 0 }))`, reload, choose project.
8. `fake.onAgents(() => ({ status: 500 }))`, "Change". Put it back, Retry in dialog. Then `agentMatrix("stale")` as answer.
9. Coordinator and QA to "Use default", all of Pernix.

Expected:

- Step 1: title "QA agent for all of Pernix", T9, values of the row. Phone: bottom sheet. Escape closes only the menu. Nothing sent.
- Step 2: first Save sends nothing. Then "low", toast "Agent saved.", still "2 of 5 are set for all of Pernix."
- Step 3: dialog stays with `medium`, reason inside the dialog, twice. Then body has `entry: null`, no question, toast "Agent cleared.", row "Built-in default", "1 of 5 is set for all of Pernix."
- Step 4: no "Use default".
- Step 5: project's values. "From all of Pernix" for Coordinator, "Built-in default" for others, no count. After Save: bar, "Set for this project", "Default: Opus 5.5, high", "1 of 5 is set for this project.". Footer "Use default: Opus 5.5, high". After it: "From all of Pernix".
- Step 6: footer "Use default: Opus, medium". All of Pernix is unchanged.
- Step 7: summary above rows. Then "No repo of this project is open on this machine.", every "Change" off.
- Step 8: notices and Retry of the agent list as in base build.
- Step 9: "What each role starts with." without a count. No bar, no "Default: …".

### TC9 Network access on this computer

Covers: R1.5, R6.1-R6.6

Stage: Fake, 1440 px and 390 px.

1. Read rows. Then new page with `addrs`: one `k.address` per state `absent`, `addr-in-use`, `permission-denied`, `bind-failed`, `not-tailscale`.
2. "Pair a device" on 192.0.2.10. Compare with `A9-details.png`. "Copy link", read clipboard. "New link". "Pair a device" on 192.0.2.24. Close.
3. `k.expired(true)`, "Pair a device". `k.expired(false)`, "New link".
4. "Add an address". Compare with `A9-details.png`. Add without a choice. Choose `utun9 Tailscale — 192.0.2.11`, then `en1 — 192.0.2.30`, look at Add. Tick, Cancel. Open again. Custom address `192.0.2.40`, Escape. Open again, Address menu open, Escape.
5. Add 192.0.2.30 with tick. Add custom `192.0.2.40` with tick.
6. "Remove" of 192.0.2.10: Cancel. Again: Escape. Again: close button. Again: "Remove".
7. `refuse.next`: `"too-many"` for Add, `"not-serving"` for "Pair a device", `"not-configured"` for "Remove".

Expected:

- Step 1: "This computer", "Always on". Network name, address with port below it, "Not encrypted" only on 192.0.2.24. Broken addresses: reason as in `web/src/system/net.ts`, "Remove", no "Pair a device".
- Step 2: link, "Copy link", "New link", Close, "Works once, for 60 seconds.", QR code under that address. New link differs. One address at a time.
- Step 3: "Link expired", no link, no QR code. "New link": link and QR code again.
- Step 4: form in place of the button. "Pick or type an address", no warning for Tailscale, warning, box and "Tick the box to allow unencrypted connections" for the other. Every reopened form is empty. Escape with open menu closes only the menu.
- Step 5: form closes, new row each time. Second one has no network name and its reason.
- Step 6: question of R6.5 with that address. First three send nothing. Then row is gone.
- Step 7: pernixd's text in form, under address, in question. Entries stay, question stays open.

### TC10 Network access on another device

Covers: R1.5, R6.1, R6.7

Stage: Fake, `k.other`, `desk: false`, 1440 px and 390 px.

1. Compare with `A9-details.png`. List buttons of the group.
2. In the page: `fetch("/api/settings/listen", { method: "POST", headers: { "Content-Type": "application/json" }, body: '{"addr":"192.0.2.30","allowUnencrypted":true}' })`.
3. Press a switch, save a number.

Expected:

- Same addresses and "Not encrypted" as on this computer. First row "Computer running Pernix", not "This computer". Help text of T10 for another device. No button, form or link. Last row: lock and T14.
- Step 2: 403. Step 3: works as on this computer.

### TC11 Keyboard alone

Covers: R7.1-R7.4

Stage: Fake, 1440 px, light and dark. No mouse. After each step read focused element and look at its mark.

1. Tab from title to end of page, Shift+Tab back.
2. Number: type, Enter; type, Escape; type, Tab to Cancel, Enter; type, Tab to Save, Enter; after a 500 "Try again". Switch: Space, Enter; after a 500 "Try again".
3. Agent: "Change", close by Cancel, Escape, close button, Save, "Use default".
4. Add: open; Address menu, arrows, Enter; Escape in menu; Escape in form; open, Cancel; open, choose, tick by Space, Add.
5. "Remove": Cancel; Escape; "Remove". "Pair a device": Close.
6. Control goes away: focus on "Retry" of limit, press it. Focus in limit field, `fake.setSystem({ ...systemSample, inProgress: undefined })`, `k.refresh`. Focus on "Remove" of 192.0.2.24, `page.evaluate(() => fetch("/api/settings/listen?addr=192.0.2.24", { method: "DELETE" }))`, `k.refresh`.

Expected:

- Step 1: order = reading order, every control once, none skipped. Mark visible on each, also on switch, box and select.
- Focus after each action as R7.2 says, never on the page's `body`.
- Step 6: a control or heading of the same group, page does not jump.

### TC12 Names, announcements, texts

Covers: R1.5, R7.5-R7.7

Stage: Fake, 1440 px. Texts also with `k.other` and for a project.

1. `page.locator("main").ariaSnapshot()` in states: normal, number changed, range error, failed save, pairing open, add form open. Name and description of every switch, field and button, by `toHaveAccessibleName` and `toHaveAccessibleDescription`.
2. `const heard = await k.hear(page)` before `k.open`. Then `await heard()` after each: type `8`, type `81`, Enter, saved; type `0`; switch pressed, saved; 500 on a number; `k.broken` with `k.ERR` first read of network access.
3. Compare `innerText` of page, agent dialog, pairing, add form, question of "Remove" with T1 to T20, word for word. Count: 0 of 5, 1 of 5, 2 of 5.
4. Screenshot normal, changed, error, own value, both switch positions with `filter: grayscale(1)` on `html`.

Expected:

- Four regions with their headings. Switch: name, help text, state once. Field: name, help text, its line or error. Role: name, agent, exact id, effort, source, default. Buttons name their target, as in design.md [Markup and names](./design.md#markup-and-names).
- Step 2: `polite` for "Saving…", "Saved", "Not saved…", `now` for errors. Each once, with setting's name. Nothing more while typing on. No age in an announcement.
- Step 3: no other words, none missing. Nothing of today's "Set", "Change the value to save", "Changed … in the web app", "Items set to Use default …".
- Step 4: each state still readable.

### TC13 Phone: fits and can be touched

Covers: R1.3, R8.1, R8.2

Stage: Fake, 390 px, `--project=mobile`, light and dark.

1. `k.open` with `long: true`, `addrs: [k.address("2001:db8:1234:5678:9abc:def0:1234:5678", { iface: "en0" }), k.address("2001:db8::40", { state: "not-tailscale" })]`. QA to `{ agent: "opencode", model: "some-provider/a-very-long-model-name-without-any-space-v12-preview-2026", effort: "high" }` with `k.put`. "Applies to": `k.LONG`.
2. `k.wide(page)` and `k.small(page.locator("main"))` in states: normal; both numbers changed; all rows of TC5 failed; pairing open; add form with `2001:db8:1234:5678:9abc:def0:1234:5679` typed and box shown; offline. Agent dialog and "Remove" question: same with `page.getByRole("dialog")`.
3. Tap 20 px above and below centre of a switch. Tap label of the box.
4. `k.wide` at 2560, 1440, 800 and 360 px.

Expected:

- Both lists empty in every state. Nothing cut that a person needs: address, id, reason and link wrap, only "Applies to" may end with "…".
- Step 3: switch changes each time, drawn size stays 44 x 24 px. Box changes.

### TC14 Contrast, measured

Covers: R8.3, R8.4

Stage: Fake, 1440 px, light and dark. Values in design.md are calculated, measure here.

1. `k.ratio(locator, "edge")`: both fields, both selects kinds ("Applies to", Address), custom address, unticked box, three selects in agent dialog. Changed, failed.
2. `"fill"` and `"knob"`: switch on, off, while saving. `"text"` on effort bars' `svg`.
3. `"text"`: title, headings, names, help, On and Off, values, source, "Set for …", "Default: …", "Saved", "Saving…", "Not saved…", errors on page and in dialog, "Not encrypted", warning, placeholder, menu's second line, address, T14, "Reconnect to save.", every button incl. "Use default" and "Remove" in the question.
4. Offline: names, help and values.
5. Check three values per mode from pixels of a screenshot at `deviceScaleFactor: 2`, placeholder of custom address too (`k.ratio` does not see it).

Expected:

- Steps 1 and 2 at least 3. Step 3 at least 4.5. Controls that are off are exempt, their values stay readable.
- Pixel and style values agree within 0.2. Lowest value of each step in the report.
- Holds whichever way the edge gets its colour: own rules of this page, or shared token after it_873baf3032.

### TC15 Rest of the app as before, size numbers

Covers: R8.5, R8.6

Stage: Fake, head and base.

1. Pictures of System page, item page and its agent dialog from both builds:

   ```bash
   cp $K/same.ts web/e2e/qa-same.spec.ts; cp $K/same.ts $X/old-src/web/e2e/qa-same.spec.ts; mkdir $X/new $X/old
   (cd web && SHOTS=$X/new node scripts/e2e.mjs e2e/qa-same.spec.ts)
   (cd $X/old-src/web && mkdir -p .cache && ln -s $W/web/.cache/ms-playwright .cache/ms-playwright && SHOTS=$X/old node scripts/e2e.mjs e2e/qa-same.spec.ts)
   node $K/diff.mjs $X/old $X/new
   ```

2. Item page on head: set, change and "Clear" a role.
3. Look once at board, Needs you, a project page, new-item form, 1440 and 390 px, both builds.
4. Compare sizes of `$X/size-old` and `$X/size-new` with PR text (`gh pr view <n> --json body --jq .body`): entry, `system/SystemPage.tsx`, `system/RoleDefaults.tsx`, `item/RoleAgents.tsx`, `item/ConfirmDialog.tsx`.

Expected:

- Step 1: `0` for all 12 pictures. Else look at it, name place and cause, fail unless two runs of base show it too.
- Step 2: "Clear" is in the row, works without a question, no "Use default" in dialog.
- Step 3: no difference in look.
- Step 4: PR has old and new number of each, equal to own build. `SystemPage` at most 21000 B, `RoleDefaults` at most 16500 B, entry within its limit. Above that: PR names the foreman's word.

## Kit

```ts kit/qa.ts
// Copied to web/e2e/qa-kit.ts. Fake pernixd in the state of direction-B.png, and the states a person rarely meets
import { fileURLToPath } from "node:url";
import type { Locator, Page } from "@playwright/test";
import type { ListenEntry } from "../src/api";
import { agentMatrix, listenRefusal, projectRow, projectView, qrRows, systemSample } from "./fake/fixtures";
import { type Fake, startFake } from "./fake/server";
import { expect, test as shared } from "./test";

// Refused and failed requests log a console error on purpose. Page errors and CSP violations still fail.
export const test = shared.extend({ noise: /^Failed to load resource/ });
export { expect };

const TAIL = "192.0.2.10";
const dist = fileURLToPath(new URL("../dist", import.meta.url));
/** A session paired over an added address: pernixd says desk false and refuses its network changes. */
export const other = test.extend({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright requires a destructured first argument.
  fake: async ({}, use) => {
    const fake = await startFake({ dist, added: [TAIL] });
    await use(fake);
    await fake.close();
  },
  baseURL: async ({ fake }, use) => use(fake.addedUrl(TAIL)),
  proxy: async ({ fake }, use) => use({ server: fake.proxy }),
});

const at = (addr: string) => `http://${addr.includes(":") ? `[${addr}]` : addr}:4417`;
export const address = (addr: string, o: Partial<ListenEntry> = {}): ListenEntry => ({
  addr, url: at(addr), iface: null, tailscale: false, allowUnencrypted: true, state: "serving", ...o,
});
/** Candidates of the add form. Tailscale needs no tick, the others do. */
export const FREE = [
  { addr: "192.0.2.11", iface: "utun9 Tailscale", tailscale: true },
  { addr: "192.0.2.30", iface: "en1", tailscale: false },
];

export type Opts = { width?: number; scheme?: "light" | "dark"; desk?: boolean; addrs?: ListenEntry[]; path?: string; roles?: boolean; long?: boolean };
/** Project with a long name, in "Applies to" with `long`. */
export const LONG = "customer-portal-and-partner-integration-service-2026";

/** Signs in and opens Settings as drawn in direction-B.png. Returns the listen refusal switch. */
export async function open(page: Page, fake: Fake, o: Opts = {}) {
  const { width = 1440, scheme = "light", desk = true, path = "/settings", roles = true } = o;
  let addrs = o.addrs ?? [
    address(TAIL, { iface: "utun9 Tailscale", tailscale: true, allowUnencrypted: false }),
    address("192.0.2.24", { iface: "en0" }),
  ];
  const refuse: { next: Parameters<typeof listenRefusal>[0] | null } = { next: null };
  const view = () => ({ port: 4417, loopback: "127.0.0.1:4417", addrs, desk,
    candidates: FREE.filter((c) => !addrs.some((a) => a.addr === c.addr)) });
  fake.onListen((m, p, b) => {
    if (m === "GET") return { status: 200, body: view() };
    if (!desk) return undefined;
    if (refuse.next) return listenRefusal(refuse.next);
    const { addr, allowUnencrypted } = b as { addr: string; allowUnencrypted?: boolean };
    if (p.endsWith("/pair"))
      return { status: 200, body: { url: `${at(addr)}/open#t=${"0".repeat(31)}${n++ % 10}`, expiresAt: expires(), qr: qrRows } };
    const c = FREE.find((x) => x.addr === addr);
    addrs = m === "DELETE" ? addrs.filter((a) => a.addr !== addr)
      : [...addrs, address(addr, { iface: c?.iface ?? null, tailscale: !!c?.tailscale, allowUnencrypted: !!allowUnencrypted, state: c ? "serving" : "absent" })];
    return { status: 200, body: view() };
  });
  const m = agentMatrix();
  fake.onAgents(() => ({ status: 200, body: { ...m, agents: m.agents.map((a) =>
    a.name === "claude" ? { ...a, models: [...a.models, { ...a.models[0], id: "claude-opus-5-5", label: "Opus 5.5", isDefault: false }] }
    : a.name === "opencode" ? { ...a, models: [{ ...m.agents[0].models[0], id: "gpt-5.2", label: "GPT-5.2" }] } : a) } }));
  fake.setSystem({ ...systemSample, inProgress: { count: 0, limit: 3 }, projects: o.long ? [projectRow, { key: "long", name: LONG }] : [projectRow] });
  if (o.long) fake.setProject(LONG, projectView({ project: LONG }));
  await page.setViewportSize({ width, height: width < 640 ? 844 : 1000 });
  await page.emulateMedia({ colorScheme: scheme });
  await page.clock.install();
  frozen = false;
  const s = await fetch(`${fake.url}/api/session`, { method: "POST", body: JSON.stringify({ token: fake.issueToken() }) });
  elsewhere = { url: fake.url, cookie: (s.headers.get("set-cookie") ?? "").split(";")[0] };
  await put("/api/settings/auto-merge", { on: true });
  if (roles) {
    await put("/api/settings/role-agents", { role: "coordinator", entry: { agent: "claude", model: "claude-opus-5-5", effort: "high" } });
    await put("/api/settings/role-agents", { role: "qa", entry: { agent: "opencode", model: "gpt-5.2", effort: "high" } });
  }
  // As a person does: a one-time link, then the page.
  await page.goto(`/open#t=${fake.issueToken()}`);
  await expect(page.locator(".px-conn--connected").first()).toBeAttached();
  sent = fake.mutations().length;
  await page.goto(path);
  return refuse;
}
let n = 1;
let elsewhere = { url: "", cookie: "" };
let expires = () => Date.now() + 60_000;
/** The next pairing links are already expired, or not any more. The clock must run. */
export const expired = (on: boolean) => { expires = () => Date.now() + (on ? -1 : 60_000); };

let sent = 0;
/** Requests that changed something since open(), without the ones of put(). */
export const writes = (fake: Fake) => fake.mutations().slice(sent).filter((m) => !m.key?.startsWith("elsewhere"));
/** A change made elsewhere: another session on this computer. */
export async function put(path: string, data: unknown) {
  const headers = { Cookie: elsewhere.cookie, "Content-Type": "application/json", "Idempotency-Key": `elsewhere-${n++}` };
  const r = await fetch(elsewhere.url + path, { method: "PUT", headers, body: JSON.stringify(data) });
  expect(r.status, `PUT ${path}`).toBe(200);
}
/** The page's own refresh, now instead of at its next 5 s. Ends when `path` was read again. */
export async function refresh(page: Page, path = "/api/system") {
  let came = false;
  const read = page.waitForResponse((r) => new URL(r.url()).pathname === path && r.request().method() === "GET").then(() => { came = true; });
  await page.evaluate(() => { dispatchEvent(new Event("blur")); dispatchEvent(new Event("focus")); });
  // A frozen clock also stops effects (rAF, setTimeout): move it by frames until the read came, then 100 ms more.
  if (frozen) await expect(async () => { await page.clock.runFor(20); expect(came).toBe(true); }).toPass({ intervals: [10] });
  await read;
  if (frozen) for (let i = 0; i < 5; i++) await page.clock.runFor(20);
}
let frozen = false;
/** Stops the page's clock: "Saved" and messages stay, nothing is refreshed by itself. */
export const freeze = async (page: Page) => { frozen = true; await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1_000); };

/** A gate for page.route: `await g.open` in the handler, release() lets it pass. */
export function gate() {
  let release = () => {};
  const open = new Promise<void>((ok) => (release = ok));
  return { open, release: () => release() };
}
/** No answer reaches the page for a PUT or POST to `path`. stored: pernixd did it. read: the page's own GET after it works. */
export async function lose(page: Page, path: string, o: { stored: boolean; read: boolean }) {
  const keys: (string | undefined)[] = [];
  const url = `**${path}`;
  await page.route(url, async (r) => {
    if (r.request().method() === "GET") return o.read || !keys.length ? r.fallback() : r.abort();
    keys.push(r.request().headers()["idempotency-key"]);
    if (o.stored) await r.fetch();
    await r.abort();
  });
  return { keys, end: () => page.unroute(url) };
}
/** A GET of `path` takes its value now and reaches the page only after release(). */
export async function late(page: Page, path: string) {
  const g = gate();
  let began = 0;
  let ended = 0;
  const url = `**${path}`;
  await page.route(url, async (r) => {
    if (r.request().method() !== "GET") return r.fallback();
    const response = await r.fetch();
    began++;
    await g.open;
    await r.fulfill({ response });
    ended++;
  });
  return { began: () => began, ended: () => ended, release: g.release, end: () => page.unroute(url) };
}
/** Every change at `path` gets this answer and is not done, until the returned function runs. */
export async function answer(page: Page, path: string, r: { status: number; body?: unknown }) {
  const url = `**${path}`;
  const { status, body = ERR } = r;
  await page.route(url, (q) => (q.request().method() === "GET" ? q.fallback() : q.fulfill({ status, json: body })));
  return () => page.unroute(url);
}
/** pernixd's own answer to a failed request. */
export const ERR = { kind: "internal", detail: {}, message: "x" };
/** Every GET of `path` fails with 500 until the returned function runs. Empty body, or `json`. */
export async function broken(page: Page, path: string, json?: unknown) {
  const url = `**${path}`;
  await page.route(url, (r) => (r.request().method() === "GET" ? r.fulfill(json === undefined ? { status: 500 } : { status: 500, json }) : r.fallback()));
  return () => page.unroute(url);
}
/** pernixd before cards per column. */
export const oldBoard = (page: Page) =>
  page.route("**/api/board", async (r) => {
    const response = await r.fetch();
    const { cardsPerColumn, ...json } = await response.json();
    await r.fulfill({ response, json });
  });

/** Connection lost, page still tries: no banner yet, and it stays so. */
export async function drop(page: Page, fake: Fake) {
  await freeze(page);
  fake.down(true);
  await expect(page.locator(".px-conn--reconnecting")).toBeAttached();
}
/** After drop(): the page gives up, banner. */
export async function offline(page: Page) {
  const gone = page.locator(".px-conn--offline");
  await expect(async () => {
    await page.clock.runFor(1_000);
    expect(await gone.count()).toBeGreaterThan(0);
  }).toPass({ intervals: [10] });
}
/** pernixd is back. No reload. */
export async function back(page: Page, fake: Fake) {
  fake.down(false);
  await expect(async () => {
    await page.clock.runFor(1_000);
    expect(await page.locator(".px-conn--connected").count()).toBeGreaterThan(0);
  }).toPass({ intervals: [10] });
}

/** What a screen reader is told without moving to it, in order. Call before open(). */
export async function hear(page: Page) {
  await page.addInitScript(() => {
    const w = window as unknown as { heard: string[] };
    w.heard = [];
    const last = new WeakMap<Element, string>();
    new MutationObserver(() => {
      for (const el of document.querySelectorAll("[role=status],[role=alert],[aria-live]")) {
        const t = (el.textContent ?? "").trim();
        if (t !== (last.get(el) ?? "")) {
          last.set(el, t);
          if (t) w.heard.push(`${el.getAttribute("role") === "alert" ? "now" : "polite"}: ${t}`);
        }
      }
    }).observe(document, { childList: true, subtree: true, characterData: true });
  });
  return () => page.evaluate(() => (window as unknown as { heard: string[] }).heard.splice(0));
}

/** WCAG 2.1 ratio from computed styles. text: own colour on what lies below. edge: border on both sides, the lower one. fill: own background on the parent's. knob: ::after on own background. */
export const ratio = (l: Locator, what: "text" | "edge" | "fill" | "knob") =>
  l.first().evaluate((el, what) => {
    const ctx = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
    if (!ctx) throw new Error("no canvas");
    const paint = (colors: string[]) => {
      for (const c of ["#fff", ...colors]) { ctx.fillStyle = c; ctx.fillRect(0, 0, 1, 1); }
      return [...ctx.getImageData(0, 0, 1, 1).data].slice(0, 3);
    };
    const lum = (c: number[]) => c.map((v) => v / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
      .reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0);
    const contrast = (a: string[], b: string[]) => {
      const [x, y] = [lum(paint(a)), lum(paint(b))].sort((p, q) => q - p);
      return (x + 0.05) / (y + 0.05);
    };
    const under = (e: Element | null): string[] => {
      const out: string[] = [];
      for (let x = e; x; x = x.parentElement) {
        if (getComputedStyle(x).opacity !== "1") throw new Error(`opacity on ${x.className}: measure from pixels`);
        out.unshift(getComputedStyle(x).backgroundColor);
      }
      return out;
    };
    const s = getComputedStyle(el);
    const own = under(el);
    const par = under(el.parentElement);
    const v = what === "text" ? contrast([...own, s.color], own)
      : what === "fill" ? contrast(own, par)
      : what === "knob" ? contrast([...own, getComputedStyle(el, "::after").backgroundColor], own)
      : Math.min(contrast([...own, s.borderTopColor], own), contrast([...own, s.borderTopColor], par));
    return Math.round(v * 100) / 100;
  }, what);

/** Controls in `root` that a finger misses somewhere in the 44 x 44 px around their centre. A box of at least 44 x 44 px is not probed at its corners: Chrome hit-tests rounded corners. */
export const small = (root: Locator) =>
  root.evaluate((box) => {
    const out: string[] = [];
    for (const el of box.querySelectorAll<HTMLElement>("button, a[href], input, select, textarea, [tabindex='0']")) {
      const area = (el.closest("label, .px-field__box") ?? el) as HTMLElement;
      if (!area.getClientRects().length) continue;
      area.scrollIntoView({ block: "center" });
      const r = area.getBoundingClientRect();
      const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
      const big = r.width >= 44 && r.height >= 44;
      const hit = [-21.5, 0, 21.5].every((dx) => [-21.5, 0, 21.5].every((dy) => (big && dx && dy) || area.contains(document.elementFromPoint(x + dx, y + dy))));
      if (!hit) out.push(`${el.getAttribute("aria-label") ?? el.textContent ?? ""} <${el.className}> ${r.width} x ${r.height}`);
    }
    return out;
  });
/** Anything that reaches past the right edge of the window. */
export const wide = (page: Page) =>
  page.evaluate(() => [
    ...(document.documentElement.scrollWidth > innerWidth ? [`page ${document.documentElement.scrollWidth}`] : []),
    ...[...document.querySelectorAll("main *, [role=dialog] *")].filter((e) => e.getBoundingClientRect().right > innerWidth + 0.5 && !e.closest(".px-sr-only"))
      .map((e) => `${e.tagName} ${e.className}`),
  ]);
```

```ts kit/same.ts
// Copied to web/e2e/qa-same.spec.ts of head and of base: the same pictures from both, for cmp
import { itemFor, projectView, SYS_NOW, systemAll } from "./fake/fixtures";
import { expect, test } from "./test";

const ID = "it_0000000001";
const entry = { agent: "codex", model: "gpt-5", effort: null };
for (const colorScheme of ["light", "dark"] as const)
  test(colorScheme, async ({ fake, page, isMobile }) => {
    const shot = async (name: string) => {
      await page.evaluate(() => document.fonts.ready);
      await page.screenshot({ path: `${process.env.SHOTS}/${name}-${colorScheme}-${isMobile ? 390 : 1440}.png`, animations: "disabled", caret: "hide" });
    };
    await page.emulateMedia({ colorScheme });
    await page.setViewportSize({ width: isMobile ? 390 : 1440, height: 3000 });
    await page.clock.setFixedTime(SYS_NOW);
    fake.setSystem(systemAll);
    fake.setItem(itemFor("planned", { id: ID, agent: "claude", model: "sonnet", effort: "high" }));
    fake.setProject("pernix", projectView({ project: "pernix", roleAgents: [{ role: "qa", entry, at: 1, by: "human", quote: null }] }));
    await page.request.post("/api/session", { data: { token: fake.issueToken() } });
    await page.goto("/system");
    await expect(page.getByRole("region", { name: "Daemon", exact: true })).toBeVisible();
    await shot("system");
    await page.goto(`/items/${ID}`);
    await expect(page.locator(".px-roles__row")).toHaveCount(5);
    await expect(page.getByRole("button", { name: "Clear Coordinator agent" })).toBeVisible();
    await shot("item");
    await page.getByRole("button", { name: "Change QA agent" }).click();
    await expect(page.getByRole("dialog").locator('[data-field="effort"]')).toBeVisible();
    await shot("item-dialog");
  });
```

```js kit/diff.mjs
// node diff.mjs <dir a> <dir b>: pixels that differ by more than 24 of 255, per picture. Less is edge smoothing, also between two runs of one build
import { readdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(process.env.W + "/web/package.json")("@playwright/test");
const [a, b] = process.argv.slice(2);
const browser = await chromium.launch();
const page = await browser.newPage();
for (const f of new Set([...readdirSync(a), ...readdirSync(b)]))
  console.log(f, await page.evaluate(async (files) => {
    const [x, y] = await Promise.all(files.map(async (d) => {
      const i = await createImageBitmap(await (await fetch("data:image/png;base64," + d)).blob());
      const c = new OffscreenCanvas(i.width, i.height).getContext("2d");
      c.drawImage(i, 0, 0);
      return c.getImageData(0, 0, i.width, i.height);
    }));
    if (x.width !== y.width || x.height !== y.height) return "other size";
    let n = 0, first = "";
    for (let i = 0; i < x.data.length; i += 4)
      if ([0, 1, 2].some((k) => Math.abs(x.data[i + k] - y.data[i + k]) > 24) && !n++) first = ` from ${(i / 4) % x.width},${Math.floor(i / 4 / x.width)}`;
    return n + first;
  }, [a, b].map((d) => readFileSync(`${d}/${f}`, "base64"))));
await browser.close();
```

```bash kit/set
# Sourced by the last line of kit/lib, after kit/more
# hput <path> <json>: the human changes a setting in another web app session
hput() { curl -sS --max-time 20 -X PUT "$(cat $M/ui)$1" -H "Cookie: pernix_session_$(sed 's/.*://' $M/ui)=$(cat $M/cookie)" -H "Origin: $(cat $M/ui)" \
  -H 'Content-Type: application/json' -H "Idempotency-Key: $(uuidgen)" -d "$2"; }
# stored: all settings as pernixd holds them
stored() { fm limit; fm settings auto-approve; fm settings auto-merge; fm settings cards-per-column; fm settings role-agents; }
```

## Changelog

- 2026-12-20: first version. Setup, both kits and the Real start run on code before this change, with the parts of `kit/msg` from the branch of it_41b769506c. Steps that need the new page, `--message` and `GET /api/settings/cards-per-column` in the fake are not run yet. Second build from base with its browser link, and picture download, not run either.
- 2026-12-20: it_41b769506c merged as 9e6fafde, human's ruling: no `--message`, both Auto defaults human only. TC4 step 4 sets cards per column with `--quote`, marks (M) and `kit/msg` gone. Real setup and CLI part of TC4 steps 1 to 4 run on the merged code.
- 2026-12-20: QA run 1. `k.refresh` moves a frozen clock (TC2 steps 2 to 4 hung). `k.ERR` for a JSON 500 in `k.broken`: TC6 step 2 and TC12 step 2 for network access, an empty 500 there means older pernixd. `k.small` skips corner probes of boxes of 44 x 44 px or more. Kit parts run on the fake at b446020a: TC2 steps 2 to 4 with both step 3 variants, TC6 step 2 network access with both bodies, `k.small` of `main` and agent dialog at 390 px empty.
