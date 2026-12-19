---
status: approved
createdAt: 2026-12-19T18:05:00Z
updatedAt: 2026-12-19T18:11:53Z
approvedAt: 2026-12-19T18:11:53Z
---

# Test cases: New board cards (direction A, icon row)

**Spec ID:** 2026-12-19-board-cards

By hand, headless, on branch head after code review. Not here, automated tests settle it: R3.4 and other history variants of effort (UT2), R3.9 (UT1), R6.7 (UT4), full model name table (UT3).

## Preconditions

Checkout at branch head, clean. `bash`, `node` 22. Hard timeout on every command. No fixed waits: wait on page state or CLI output.

Two stages. Each case names its stage.

- **Real**: built `pernixd`, `pernix`, embedded web, fake Orca, scratch repo. Kit of `docs/specs/2026-12-18-priority-size/test-cases.md` plus `kit/more` below.
- **Fake**: same built web on `web/e2e/fake`, for states that need a broken agent or file. Uncommitted `web/e2e/qa-*.spec.ts` with `test` from `./test`: `fake.setBoard({ entries, at: T0 })`, one `BoardEntry` per card incl. `startAgent`. Delete spec after the run.

Never: real `orca`, `claude`, `agy`, `opencode`; installed `pernixd`, its data dir, its service. **`pernix` falls back to the installed Orca app when no `orca` is on `PATH`**: use `w1` of `kit/more`, which puts the fake first and stops if it is not found. Never plain `world` + `fm item start`.

1. `mktemp -d /tmp/bcq.XXXXXX`, note printed path.
2. In checkout, one `bash` for all cases:

   ```bash
   export X=<printed path> W=$PWD PATH="$HOME/.cargo/bin:$PATH"
   unset CLAUDE_CONFIG_DIR ORCA_TERMINAL_HANDLE ORCA_PANE_KEY ORCA_WORKTREE_ID ORCA_USER_DATA_PATH
   unset ORCA_AGENT_LAUNCH ORCA_AGENT_LAUNCH_TOKEN
   export K=$X/kit NEW=$X/t-new OLD=$X/t-old BASE=$(git merge-base HEAD origin/main)
   export pnpm_config_store_dir=$X/ps pnpm_config_cache_dir=$X/pc pnpm_config_verify_deps_before_run=false
   export PLAYWRIGHT_BROWSERS_PATH=$W/web/.cache/ms-playwright
   mkdir -p $K/rig/src/bin $X/att
   for d in 2026-12-18-priority-size 2026-12-19-board-cards; do
     awk -v x="$X/" '/^```[a-z]+ kit\//{f=x $2; printf "" > f; next} /^```$/{f=""} f{print > f}' docs/specs/$d/test-cases.md
   done
   echo '. $K/more' >> $K/lib   # sh() of kit/ui.mjs loads only kit/lib
   sed "s|@W@|$W|" $K/rig/Cargo.toml > $K/rig/c && mv $K/rig/c $K/rig/Cargo.toml; cp Cargo.lock $K/rig/
   CARGO_TARGET_DIR=$K/rig-t cargo build --manifest-path $K/rig/Cargo.toml
   ```

3. Web first, then binaries of head (`$NEW`) and of base (`$OLD`). `pnpm store path` must print a path under `$X`, else stop.

   ```bash
   (cd web && pnpm store path && pnpm install --frozen-lockfile && pnpm run build && node scripts/e2e.mjs install)
   mkdir $X/old-src && git archive $BASE | tar -x -C $X/old-src
   (cd $X/old-src/web && pnpm install --frozen-lockfile && pnpm run build && node scripts/e2e.mjs install)
   b() { (cd $1 && PERNIX_WEB=require CARGO_TARGET_DIR=$2 cargo build --locked -p pernix-cli --bin pernix \
     -p pernix-daemon --bin pernixd -p pernix-orca --features pernix-orca/fake --bin fake-orca); }
   b $W $NEW; b $X/old-src $OLD
   ```

4. Pictures: `pernix item download it_3e282aae61 <name> -o $X/att/<name>` for `02-*`, `03-*`, `04-*`, `05-*`, `07-*`, `08-*`, `09-*`. Only use of the installed `pernix`.
5. Each Real case: new subshell, `export Q=$(mktemp -d $X/c.XXXX); . $K/lib; w1 $NEW`. End: `stop_all`, `exit`.
6. Browser on Real: `node $K/ui.mjs <steps file>`, runs at 1440 and 390 px (`WIDTHS=1440` for one). `sh("<kit command>")` runs CLI, also `kit/more`, while page stays open. It is a new shell each time: `export` ids made before `node`, keep ids made by `sh` in JS. `STOP` or `PAGE ERROR` line fails the case. Case that changes data and runs at both widths: one run per width, each in a new subshell of step 5. Dark: `page.emulateMedia({ colorScheme: "dark" })`.

"Four views" = 1440 and 390 px, each light and dark. Look at every screenshot, do not only compare numbers. Compare with a picture = same places, order, shapes, words, colour role, edge. Allowed differences: effort bars (28 x 16 px, R3.13), ages, ids, font rendering.

Keep screenshots until verdict. Cleanup: `rm -rf <printed path>`, literal path.

## Cases

### TC1 Every type and status

Covers: R1.1-R1.6, R1.8, R2.3, R2.4, R3.6, R3.7, R3.10, R4.1-R4.5

Stage: Fake.

1. Board with the 20 cards of `02-all-statuses-light.png`: same title, type, status, priority, size, category, flag, agent, model, effort, dot, marks. Hidden values set on purpose: priority `medium` on every card that shows no priority icon, size `tiny` on every Task.
2. Add: Spike Draft size `tiny`; Task Planned without size and category; Spec Planned with no doc; Spec In Progress `skips: ["qa"]`, gates R, D approved, T draft; Spec Specifying with R waiting for approval; Task Code Review `skips: ["qa"]`; Spec In Progress with human as assignee; Done Task without assignee; one unreadable item (`error` set). Also the ten agent and model rows of `05-agent-and-docs-light.png`, planned and started, Orca's name `agy` for Antigravity.
3. Four views. On phone visit all nine statuses.

Expected:

- The 20 cards match `02-all-statuses-light.png` and `-dark.png`. Phone matches `09-phone-390-draft-dark.png` in padding, title size and card edges.
- No Medium icon, no Tiny on a Task. Tiny is on the Spike.
- Marks of step 2, in order of cards: none, none, none, `R D T`, `R D C T` with yellow R and corner dot, none, as its gates, none.
- Agent rows: logo and name as in `05-*`, `agy` with Antigravity logo and name.
- Human card: avatar, "You", no effort. Done Task without assignee: no bottom row, no gap at its place.
- "Replaced" whole. No shield on Done and Abandoned.
- Unreadable card: same as base build (`$X/old-src`) with same board.

### TC2 Flags, edges and card states

Covers: R2.1, R2.2, R2.4-R2.6, R3.5

Stage: Fake.

1. Board with base card of `03-all-states-light.png` in every state of that picture except "Selected". Plus: all six flags on one card; Waiting on you + Needs attention; Blocked + Paused; agent `blocked`; agent `gone`; agent `unknown`; `writable: false`.
2. 1440 px, light and dark: screenshot rest. Then real input: hover a card, Tab to a card, Tab to the Waiting on you card, hold a drag.
3. 390 px, light and dark: rest only.

Expected:

- Each state matches its place in `03-all-states-light.png` / `-dark.png`.
- Six flags: order Tampered, Needs attention, Waiting on you, Waiting on foreman, Blocked, Paused, each with age. Edge dashed red.
- Waiting on you + Needs attention: red solid edge. Blocked + Paused: normal edge, both outlines.
- Focus ring whole on all four sides, also on first card and at column edges.
- Dot: red for `blocked` and `gone`, none for `unknown`.
- `writable: false`: flat background of "Read-only", drag does not start.

### TC3 Planned agent equals next start, on an open board

Covers: R3.1, R3.8, R3.11, R5.1-R5.3, R9.1

Stage: Real.

1. `i=$(raw spike lv small)`. Open board, Planned, both widths. Set `window.__qa = 1`. Never reload.
2. After each row: wait for card, read card and tooltip (tooltip 1440 only), then `entry $i` and `try $i`. `try` runs a real `item start` against fake Orca, which refuses it, and prints the launch arguments. Item stays Planned.

   | Level | Command | Card |
   | --- | --- | --- |
   | built-in | none | `Opus`, 2 bars, planned |
   | global | `fm settings role-agent coordinator --agent codex --model gpt-6-luna --effort high --quote go` | `GPT-6 Luna`, 3 bars, planned |
   | project | `fm project role-agent coordinator --project p1 --agent claude --model claude-opus-5-5 --effort low --quote go` | `Opus 5.5`, 1 bar, planned |
   | item | `fm item edit $i --agent claude --model claude-opus-5-5 --effort max` | `Opus 5.5`, 5 bars, planned |

3. One by one, each with card, `entry`, `try`: `fm item edit $i --agent none --model none`; `fm item edit $i --effort none`; `fm project role-agent coordinator --project p1 --unset --quote go`.
4. `fm item list --json`, then `ag item list --json`: `startAgent` of `$i`. Item page, 1440 px.
5. Read `window.__qa`.

Expected:

- Each row: card, `startAgent`, `entry` and `--agent --model --effort` of `try` name the same agent, model, effort. Tooltip "<Agent>, <full model>, planned".
- Step 3: first "No agent" and `try` prints `AgentMissing` (own effort is left, `entry` alone does not show that). Then project row, then global row.
- Step 4: foreman and other agent get the same `startAgent`. Item page shows same agent, as it does today.
- Step 5: `1`.

### TC4 Running agent keeps its agent, model and effort

Covers: R3.2, R3.3, R3.6, R5.1

Stage: Real, but start with `w1 $OLD` (item started before this change).

1. Global entry `codex`, `gpt-6-luna`, `high` (command of TC3). `j=$(raw spike run small); rec $j 0a codex gpt-6-luna`.
2. `o=$(raw spike once small); rec $o 0b claude claude-opus-5-5 --use-agent claude --use-model claude-opus-5-5 --use-effort xhigh --quote go`
3. `h=$(raw spike mine small); cmd $h '{"kind":"start","capacityOverride":null,"assignee":"human"}'`
4. `down; up $NEW`. Open board, In Progress, both widths.
5. Page open: change global to `claude`, `claude-opus-5-5`, `low`; then set project entry `claude`, `opus`, `max`. A new `raw spike next small` must show `Opus`, 5 bars, planned before cards are read again.

Expected, in steps 4 and 5 alike:

- `run`: Codex logo, `GPT-6 Luna`, 3 bars, dark text, no "planned".
- `once`: `Opus 5.5`, 4 bars.
- `mine`: avatar, "You", no effort, no "planned".

### TC5 No agent

Covers: R3.8, R5.1, R5.3

Stage: Real, 1440 px, board open and never reloaded.

1. `n=$(raw spike noagent small); cmd $n '{"kind":"edit-agent-model","agent":null,"model":"claude-opus-5-5"}'`
2. Global entry `codex`, `gpt-6-luna`, `high`. `u=$(raw spike unlisted small)`. Card shows `GPT-6 Luna` planned.
3. `agents_only claude`. Wait until `fm agents` has no `codex`.
4. Tooltip by mouse and by arrow keys on both cards, light and dark screenshot. `try $n`, `try $u`.
5. `agents_all`.

Expected:

- `noagent` from step 1, `unlisted` from step 3 without reload: empty dashed frame, "No agent", no model, effort, "planned" or dot.
- Tooltips: "No agent chosen for the next start. Choose one on the item page." and "Orca does not list codex. Choose another agent on the item page."
- Both starts refused: `AgentMissing`.
- Step 5: `unlisted` shows `GPT-6 Luna` planned again without reload.

### TC6 Doc marks follow a running Spec

Covers: R4.1, R4.2, R4.5, R6.1

Stage: Real, 1440 px, board open and never reloaded.

1. `s=$(fnew spec planned life --size medium --category feature --priority high); rec $s 0a claude opus-5.5`
2. `printf -- '---\nstatus: pending-review\n---\n# r\n' > $Q/requirements.md`
3. One by one, read marks and tooltip of R after each: `ag doc upload $s requirements $Q/requirements.md`; `ag doc submit $s requirements`; `fm doc approve $s requirements --via verbal --quote ok`.

Expected:

- Before upload: no marks. Then `R D C T`, D C T dashed.
- R: grey "Requirements: Draft", yellow with corner dot "Requirements: Waiting for approval", green "Requirements: Approved".

### TC7 Tooltips, keys, click, drag and copy

Covers: R6.1-R6.6, R6.8

Stage: Real, `WIDTHS=1440`.

1. `s=$(fnew spec planned full --size large --category bug --priority urgent)`, `d=$(fnew spec draft dragme --size small --category nfr --priority low)`, an Abandoned Task (`abandon`).
2. Mouse on each icon of `full`, then onto the tooltip itself. Repeat on first card of left-most visible column and, after scrolling the board fully right, on right-edge icons of last visible column. Window 1440 x 400: icon at top edge.
3. Keyboard: Tab to `full`, Right through all icons and once more, Left back, Escape, Right, Tab. Read live region after each arrow.
4. Right, then Enter. Back. Right, then `m`, Escape.
5. On priority icon: click; back; Ctrl/Cmd click; middle click; right-click.
6. Tooltip open, then: scroll column by wheel; press mouse.
7. Drag `dragme` by its type icon to Planned, confirm if asked.
8. Copy button of `full`: hover, click, read clipboard.
9. Read `aria-describedby` text of `full` and of the Abandoned card.

Expected:

- Step 2: "Spec", "Priority Urgent", "Size Large", "Category Bug", agent tooltip of `full` with full model name. Tooltip whole inside the window, never over its own icon, stays open while pointer is on it. No browser-native second tooltip.
- Step 3: one icon per press, same texts, last press stays on last icon, live region says each text. Board does not scroll sideways. Escape closes, focus stays on card. Tab goes to next control, tooltip closed.
- Step 4: Enter opens item page, `m` opens Move to.
- Step 5: click opens item here, next two open new tab with item URL, right-click stays native (no page handler prevents it).
- Step 6: closes both times.
- Step 7: card is lifted, no tooltip during drag, `dragme` is Planned in `fm item list`. No item page opened.
- Step 8: clipboard = id, "Copied" shown, item not opened.
- Step 9: `full` names M and arrow keys, Abandoned only arrow keys.

### TC8 Phone touch

Covers: R6.9, R9.2

Stage: Real, `WIDTHS=390`, items of TC7 step 1.

1. Tap type icon of `full`. Back.
2. Long press on priority icon of `full`. Close.
3. Swipe to next status, then pick a status in the switcher.

Expected: tap opens item, long press opens "Move to…", no tooltip at any time. Swipe and switcher change status as in base build.

### TC9 Icon sheet

Covers: R7.1-R7.4

Stage: Real, both widths, light and dark.

1. At least 12 Planned items (`raw` in a loop). Set search text and one filter that keep most of them, scroll board and column, phone: choose Planned. Note URL, filter, scroll positions, status.
2. Find button next to filters, read spoken name, phone: measure it. Open it by Enter, then by click or tap.
3. Read sheet top to bottom. Phone: scroll to end.
4. Close by Escape, open again, close by close button. Compare with step 1 each time.

Expected:

- "What the icons mean": words at 1440 px, icon only at 390 px, at least 44 x 44 px.
- All icons of `04-icon-sheet-light.png` / `-dark.png` at card size with name and meaning. Also planned frame and dots for working, idle, blocked or gone. Notes on Medium and on Tiny for Tasks.
- Same shapes as cards. No cut text, no sideways scroll at 390 px.
- Both closes return focus to button. URL, filter, scroll and status same.

### TC10 Effort levels at real size

Covers: R3.12, R3.13

Stage: Fake, device scale 1 and 2, light and dark.

1. Ten cards, title `A`..`J`, same agent and model, each of five levels twice in shuffled order. Keep order in a file, not in the title. Two more: effort `ultra`, effort not set.
2. Screenshot of each card at 1440 px, not enlarged. Write down level per card from the picture only, then compare with the file.
3. Measure icon box.

Expected:

- 10 of 10 right, in all four pictures. Every neighbouring pair told apart at first look. One miss fails the case.
- Box 28 x 16 px, same left edge on all ten cards. Bars sharp at scale 1.
- `ultra` is the word, unset shows nothing and leaves no gap.
- PR has a picture of all five levels at real size in both modes, and it agrees with step 2.

### TC11 Long content

Covers: R1.7

Stage: Fake, light.

1. Two cards of `07-limits-light.png`: 119-character title with five flags; `crates/pernix-orca/src/bin/record-orca-fixtures/sanitizer_hash_leaks.rs` with model `a-very-long-model-name-v12-preview`. Third: Abandoned with "Replaced" and Tampered.
2. Card width 200, 256, 358 px, and 358 px with text at 200 %, set as IT4 does. Screenshot each.

Expected: as `07-limits-light.png`. Every word readable to its last letter, nothing overlaps or leaves the card, rows wrap. Hover each icon at 200 px: right tooltip.

### TC12 Offline and measured contrast

Covers: R2.5, R8.2-R8.4

Stage: Fake, four views. Report values come from mockups, so measure here.

1. Boards of TC1 and TC2 together. Measure online, then `fake.down(true)` until the page says it can't reach pernixd, measure again. Then focus and hover states online. Open icon sheet online, measure it too.
2. Measure from computed styles: text colour against the composed background below it, every `opacity` up to the root included. Icons: `currentColor` against background. Marks and flags: letter against fill, edge against card. Card edge of the three loud flags against column background. Formula: WCAG 2.1 contrast ratio. Cross-check three values per mode from pixels of a 2x screenshot.
3. Offline: try to drag a card and press `m`. Then `fake.down(false)`.

Expected:

- Text at least 4.5, icons, dots, mark edges, loud card edges at least 3, in every state and mode. Record lowest value per row of the report's two contrast tables. Letters on approved marks and the offline id are named in the result.
- Offline cards: as "Offline" in `03-all-states-*`: dashed edge, flat background, grey logo, full text strength. Unreadable card too.
- No move starts. After reconnect cards look normal and can be dragged without reload.

### TC13 Loading card

Covers: R8.1

Stage: Fake, four views.

1. `fake.hold("/api/board")`, open board, screenshot. Release, screenshot. Board has a card with one-line title, agent and marks, no flag.
2. Measure both cards: height, padding, edge, radius, top of each row.

Expected: same numbers, each within 1 px. Cards do not jump when data arrives.

### TC14 Rest of the app as before

Covers: R9.1, R9.2

1. Fake, head and base (`$X/old-src/web`), same fixtures, page clock fixed at same instant, four views: item page with Docs (one doc approved), Threads, History, Assignments tabs; Needs you; new-item and edit form; Move to dialog; Projects, project page, System, Settings. Compare each pair of PNGs pixel by pixel.
2. Same, board: type a search, set each filter, "Mine", press `Show <n> more`. Write down ids per column, top to bottom.
3. Real: `w1 $OLD`, `raw spec a small`, `raw task b tiny`, `raw spike c small`, `rec` the Spike, `fm item list > $Q/a`. `down; up $NEW; fm item list | diff $Q/a -`.

Expected:

- Step 1: no pixel differs. Any difference: look at it, name page and cause, fail unless it is there in two runs of base too. Approved mark in Docs tab keeps white letters.
- Step 2: same ids in same order.
- Step 3: no difference except running time, if shown.

## Kit

```bash kit/more
# Sourced by the last line of kit/lib. Fake Orca first on PATH, so pernix never finds the installed Orca app.
# clean: pernix does not run unless the fake is the orca found
clean() { case "$*" in *"/debug/pernix --data-dir"*)
    [ "$(bg PATH=$M/bin:/usr/bin:/bin /usr/bin/which orca)" = "$M/bin/orca" ] || { echo "STOP: not the fake orca" >&2; return 1; };; esac
  (bg PATH=$M/bin:/usr/bin:/bin "$@"); }
# w1 <target dir>: machine m1, project p1 holds repo r1
w1() { world m1
  [ "$(clean /usr/bin/which orca)" = "$M/bin/orca" ] || { echo "STOP: not the fake orca"; return 1; }
  python3 -c 'import json,sys; p=sys.argv[1]; v=json.load(open(p)); v["projects"][0].update(displayName="p1", sourceRepoIds=["r1"]); json.dump(v, open(p, "w"))' $M/fx/project.list.json
  up $1; until fm agents | grep -q codex; do :; done; }
# raw <type> <title> <size>: Planned item without own agent, model and effort, prints its id
raw() { human /api/items "{\"type\":\"$1\",\"status\":\"planned\",\"title\":\"$2\",\"description\":\"d\",\"project\":\"p1\",\"repo\":\"r1\",\"agent\":null,\"model\":null,\"effort\":null,\"size\":\"$3\",\"category\":\"bug\",\"relatesTo\":[],\"quote\":null}" | field item; }
# entry <id>: Coordinator entry on the item page
entry() { fm item show $1 --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["roleAgents"][0])'; }
# try <id>: a start that fake Orca refuses; prints refusal or launch arguments
try() { fm item start $1 2>&1 | grep -oE 'AgentMissing|--agent .* --worktree' | head -1; }
# rec <id> <two hex> <agent> <model> [flags]: records a start without a launch
rec() { local i=$1 n=$2 a=$3 m=$4; shift 4
  fm item start $i --dispatch ctx_0000000000$n --task task_0000000000$n --worktree /wt/$n --handle ${H}c3 --agent $a --model $m "$@"; }
# agents_only <name>: Orca lists only this agent. agents_all: back to the default list
agents_only() { echo "{\"agents\":[\"$1\"],\"settings\":{\"disabledTuiAgents\":[],\"defaultTuiAgent\":\"$1\"},\"hostVersion\":\"x\"}" > $M/fx/preflight.installedAgents.json; fm orca read-now; }
agents_all() { rm $M/fx/preflight.installedAgents.json; fm orca read-now; }
```

## Changelog

- 2026-12-19: first version. Kit and CLI steps of TC3-TC6 dry-run on code before this change. Browser steps and `startAgent` not run yet: they need the built change.
- 2026-12-19: `sh()` of `kit/ui.mjs` now loads `kit/more` (last line of `kit/lib`), `clean` refuses `pernix` without the fake Orca. Run through `sh()` on code before this change.
