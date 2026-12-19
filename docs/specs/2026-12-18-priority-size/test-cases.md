---
status: approved
createdAt: 2026-12-18T20:12:16Z
updatedAt: 2026-12-18T20:12:16Z
approvedAt: 2026-12-18T20:14:37Z
---

# Test cases: Priority, size and category on items

**Spec ID:** 2026-12-18-priority-size

All cases by hand, headless, on finished branch. Not here, unit tests settle it: full type x size table, statuses past In Progress, merged history whose last line lost, `item.md` literal, fingerprints.

## Preconditions

macOS or Linux, `bash`, `node` 22, checkout at PR head, clean. Every command under a hard timeout of QA agent's own tool. No step waits a fixed time: loops end on a state. A loop that never ends = case fails.

Never: real `orca`, `claude`, `agy`, `opencode`; installed `pernixd`, its data dir, its service. Kit's `claude` is a stub that only starts its arguments, run by full path.

Item files are read with `cat` only (kit `md`, `sum`): repo's hook refuses other shell commands that name their folder.

1. Scratch, short path under `/tmp` (socket path limit). Note printed path.

   ```bash
   mktemp -d /tmp/pxs.XXXXXX
   ```

2. In checkout, in `bash`. Keep this shell for all cases:

   ```bash
   export X=<printed path> W=$PWD PATH="$HOME/.cargo/bin:$PATH"
   unset CLAUDE_CONFIG_DIR ORCA_TERMINAL_HANDLE ORCA_PANE_KEY ORCA_WORKTREE_ID ORCA_USER_DATA_PATH
   unset ORCA_AGENT_LAUNCH ORCA_AGENT_LAUNCH_TOKEN
   export K=$X/kit NEW=$X/t-new OLD=$X/t-old BASE=$(git merge-base HEAD origin/main)
   export pnpm_config_store_dir=$X/ps pnpm_config_cache_dir=$X/pc pnpm_config_verify_deps_before_run=false
   export PLAYWRIGHT_BROWSERS_PATH=$W/web/.cache/ms-playwright
   ```

3. Kit: writes every `kit/` block of [Kit](#kit) to `$K`.

   ```bash
   mkdir -p $K/rig/src/bin
   awk -v x="$X/" '/^```[a-z]+ kit\//{f=x $2; printf "" > f; next} /^```$/{f=""} f{print > f}' \
     docs/specs/2026-12-18-priority-size/test-cases.md
   sed "s|@W@|$W|" $K/rig/Cargo.toml > $K/rig/c && mv $K/rig/c $K/rig/Cargo.toml
   cp Cargo.lock $K/rig/
   CARGO_TARGET_DIR=$K/rig-t cargo build --manifest-path $K/rig/Cargo.toml
   ```

4. Web app, then binaries of PR head (`$NEW`) and of commit before this change (`$OLD`). `pnpm store path` must print a path under `$X`, else stop.

   ```bash
   (cd web && pnpm store path && pnpm install --frozen-lockfile && pnpm run build && node scripts/e2e.mjs install)
   mkdir $X/old-src && git archive $BASE | tar -x -C $X/old-src
   b() { (cd $1 && CARGO_TARGET_DIR=$2 cargo build --locked -p pernix-cli --bin pernix -p pernix-daemon --bin pernixd \
     -p pernix-orca --features pernix-orca/fake --bin fake-orca); }
   b $W $NEW; b $X/old-src $OLD
   ```

5. Each case with a daemon starts in a new subshell with an empty case dir, ends with `stop_all`, then `exit`:

   ```bash
   bash
   export Q=$(mktemp -d $X/c.XXXX); . $K/lib
   ```

Kit commands: `fm` = foreman's `pernix`, `ag` = another agent's, `new`, `cmd` = human through web app's API, `vals <id>` = type, priority, size, category, number of history lines. `say <label>` prints `[<label>] exit <n>: <output>`.

Browser steps: write a steps file, `export default async ({ page, phone, width, order, shot, sh, expect }) => {...}`, run `node $K/ui.mjs <file>`. It signs in as human and runs file at 1440 px and 390 px (`WIDTHS=1440` for one). `order("planned")` = card titles top to bottom, `sh("<kit command>")` runs CLI while page stays open, `shot("<name>")` saves a screenshot in `$Q`. A column hides cards past its limit: press `Show <n> more` before reading its order. Wait with `expect` on page state. Look at screenshots. Any `PAGE ERROR` line fails the case.

Cleanup after last case: `rm -rf <printed path>`, literal path. Process of a broken case: stop only pids in `$Q/*/pid` and `$Q/*/rt.pid`. Bash's own `Terminated` lines after `stop_all` are free.

## Cases

### TC1 Items from before the change

Covers: R3.5, R5.1-R5.3, R8.8

1. Make items with old version, then run new one on same data:

   ```bash
   world m1; up $OLD
   s=$(new spec draft old-spec); t=$(new task draft old-task); a=$(new spec draft old-sealed); abandon $a
   down; for i in $s $t $a; do sum $i; done > $Q/before
   up $NEW
   for i in $s $t $a; do vals $i; done; fm item list; fm item show $s
   ```

2. Browser, both widths: board, then item pages of all three.
3. `for i in $s $t $a; do sum $i; done | diff $Q/before - && echo unchanged`
4. `say sealed fm item edit $a --priority high`, then `sum $a`.
5. Browser, 1440 px: edit form of `old-spec`. Change title only, save. Then `md $s`.
6. `say plan cmd $t '{"kind":"move","to":"planned","reason":null,"quote":null,"supersededBy":null,"pr":null}'`, then `say start start $t 0a`, `vals $t`.

Expected:

- Step 1: `old-spec` has `None None None`, `old-task` `None tiny None`. Text output: `-/-/-` and `-/tiny/-`, show has `-` for each missing value.
- Step 2: item page shows `Not set` for each missing value, Tiny for Task. Card has no chip for a missing value.
- Step 3: `unchanged`, also after reading all pages.
- Step 4: exit 10, hash of sealed item same as in `$Q/before`.
- Step 5: form shows `Not set` three times. After save `md` has new title and no `priority`, `size`, `category` line.
- Step 6: both succeed, `old-task` is In Progress, priority and category still `None`.

### TC2 Order of Draft and Planned, live re-sort

Covers: R5.2, R5.4, R6.1-R6.6

1. `order_world`. It sets `$os`, `$ot`, `$lt`, `$ul`, `$h2` = Planned items `old-spec`, `old-task`, `low-tiny`, `urgent-large`, `high-small-2`.
2. Browser, both widths: `order("draft")`, `order("planned")`. On phone pick status in switcher first.
3. Browser, both widths: search `old`, read both columns again.
4. Browser, `WIDTHS=1440`, one board page, never reloaded. After each `sh` wait for its visible effect, then read `order("planned")`:
   1. `fm item edit $lt --priority urgent`
   2. `fm item edit $os --category bug`, wait for chip `Bug` on its card
   3. `fm item edit $os --size small`
   4. `fm item edit $ot --type spec --size large`
   5. `fm item edit $h2 --title renamed`
5. Browser, `WIDTHS=390`, Planned open, not reloaded: `fm item edit $lt --priority low`.
6. Other columns:

   ```bash
   l=$(fnew task planned ip-low --priority low --category chore); u=$(fnew task planned ip-urgent --priority urgent --category bug)
   start $l 0a; start $u 0b
   ```

   Browser, 1440 px: `order("in-progress")`.

Expected:

- Step 2, both columns, both widths: `urgent-small, urgent-large, high-small-1, high-small-2, old-task, med-large, old-spec, low-tiny`.
- Step 3: `old-task, old-spec`, though `old-spec` is older.
- Step 4:
  1. `low-tiny` goes to top, rest as before.
  2. No card moves.
  3. `old-spec` goes between `old-task` and `med-large`.
  4. `old-task` goes between `old-spec` and `med-large`.
  5. No card moves, title changes in place.
- Step 5: `low-tiny` goes back to bottom without reload.
- Step 6: `ip-low, ip-urgent`: oldest `statusSince` first, as today.

### TC3 Priority the human set

Covers: R1.5, R2.3-R2.6, R3.1

1. Run. Read `vals` before and after each `say`:

   ```bash
   world m1; up $NEW
   a=$(new spec draft untouched); vals $a
   say default fm item edit $a --priority high; vals $a
   cmd $a '{"kind":"edit-priority","priority":"low","quote":null}' >/dev/null; vals $a
   say no-quote fm item edit $a --priority urgent; vals $a
   say same-no-quote fm item edit $a --priority low; vals $a
   say quote fm item edit $a --priority urgent --quote "make it urgent"; vals $a
   say after-quote fm item edit $a --priority low; vals $a
   say same-quote fm item edit $a --priority urgent --quote "yes, urgent"; vals $a
   b=$(fnew spec draft create-quote --priority urgent --size small --category bug)
   say create-quote fm item edit $b --priority low
   cmd $b '{"kind":"edit-size","size":"large"}' >/dev/null; cmd $b '{"kind":"edit-category","category":"nfr"}' >/dev/null
   say size-category fm item edit $b --size medium --category chore; vals $b
   say clear fm item edit $b --priority none
   ```

2. Browser, 1440 px: History of `untouched` and of `create-quote`.

Expected:

- `untouched` starts `medium None None`.
- Exit 0: `default`, `quote`, `same-quote`, `create-quote`, `size-category`.
- Exit 10, a word of the human is asked for, `vals` line unchanged, event count too: `no-quote`, `same-no-quote`, `after-quote`.
- `same-quote` adds one event though value stays.
- `clear`: exit 2.
- History: each change has old value, new value, who did it, and quote where given, for example `Priority: Low → Urgent: “make it urgent”`. Size and Category changes of human and of foreman are told apart.

### TC4 Refusals change nothing

Covers: R1.3, R1.4, R2.1, R2.2, R3.3, R3.6

1. Run:

   ```bash
   world m1; up $NEW
   s=$(fnew spec draft s --size small --category bug); t=$(fnew task draft t --category bug); x=$(fnew spec draft x --size small --category bug); abandon $x
   state() { for i in $s $t $x; do vals $i; done; fm item list | wc -l; }
   state > $Q/before
   mk="--title no --project p1 --repo r1"
   say spec-no-size fm item create --type spec --category bug $mk
   say spike-no-size fm item create --type spike --category bug $mk
   say spec-tiny fm item create --type spec --size tiny --category bug $mk
   say task-small fm item create --type task --size small --category bug $mk
   for y in "spec --size small" "task" "spike --size tiny"; do say no-category fm item create --type $y $mk; done
   say edit-spec-tiny fm item edit $s --size tiny
   say edit-task-large fm item edit $t --size large
   for f in "--priority low" "--size small" "--category bug"; do
     say other-create ag item create --type spike $f $mk; say other-edit ag item edit $s $f; say abandoned fm item edit $x $f; done
   say bad-value fm item edit $s --priority highest
   say lone-quote fm item edit $s --size large --quote x
   state | diff $Q/before - && echo unchanged
   ```

Expected:

- `unchanged`: no item created, no value and no history line changed.
- `bad-value`, `lone-quote`: exit 2. All others: exit 10.
- Size refusals name allowed sizes of that type. `*-no-size` name `--size`. `no-category`, three times, names `--category`.
- `other-*`: role may not do it. `abandoned`: item cannot change.

### TC5 Type change with size

Covers: R4.1-R4.6

1. CLI:

   ```bash
   world m1; up $NEW
   a=$(fnew spike draft a --size tiny --category nfr --priority high)
   for e in "spec" "spec --size tiny" "spec --size small" "task" "spec" "spike" "spike --size large" "spec"; do
     say "$e" fm item edit $a --type $e; vals $a; done
   b=$(new spike draft b); say unset fm item edit $b --type spec; vals $b
   c=$(new task draft c); d=$(fnew spec draft d --size large --category feature)
   ```

2. Last two history lines after `spec --size small`: `fm item show $a --json`, compare `id.key` of its `type` and `size` line.
3. Browser, both widths, edit form of Task `c` (a new Task for second width):
   1. Pick Spec. Save without a size. Then `vals $c`.
   2. Pick size Small, save. Then `vals $c`.
4. Browser, 1440 px, edit form of `d`: pick Task, look at Size, save. Then `vals $d`.

Expected:

- Step 1, in order, priority `high` and category `nfr` in every line:

  | Edit | Result |
  | --- | --- |
  | `spec` | exit 10, names small, medium, large; `spike`, `tiny`, no new event |
  | `spec --size tiny` | exit 10, same |
  | `spec --size small` | `spec`, `small` |
  | `task` | `task`, `tiny` |
  | `spec` | exit 10, stays `task`, `tiny` |
  | `spike` | `spike`, `tiny` |
  | `spike --size large` | `spike`, `large` |
  | `spec` | `spec`, `large` |

- `unset`: exit 0, `spec`, size and category still `None`.
- Step 2: same key: one change.
- Step 3: without size nothing is saved, not type either, and message is at Size. With Small both are saved.
- Step 4: Size shows Tiny, read only. Result `task`, `tiny`, category still `feature`.

### TC6 Create and edit form

Covers: R1.1, R1.2, R1.6, R1.7, R2.1, R3.1, R3.2, R3.4, R3.7, R8.5-R8.7

1. `world m1; up $NEW`
2. Browser, both widths, new-item form, other required fields filled:
   1. Read Priority, Size, Category and their options for Task, Spec, Spike. Screenshot.
   2. Create a Task and a Spec with all three untouched.
   3. Create a Spec with Medium picked by hand, Large, NFR.
   4. Open edit form of that Spec: set Urgent, Small, Chore, save.
3. `vals` of each. `say touched fm item edit <id of 2.3> --priority low` before 2.4 (through `sh`), and same on untouched Spec.

Expected:

- Labels are Priority, Size, Category. Effort is still there as agent's effort, its own field.
- Start: Priority Medium, Category `Not set` for every type, Size `Not set` for Spec and Spike. Options: Low, Medium, High, Urgent; Feature, Bug, NFR, Chore for every type; Task only Tiny, not editable; Spec Small, Medium, Large; Spike all four. No option clears a set value.
- All creates succeed. Untouched Task: `medium tiny None`. Untouched Spec: `medium None None`.
- `touched` on picked Medium: exit 10. On untouched Spec: exit 0.
- 2.4 gives `urgent small chore`.
- At 390 px no field is cut and page does not scroll sideways.

### TC7 Card and item page

Covers: R5.3, R8.1-R8.5

1. Run:

   ```bash
   world m1; up $NEW
   t="A long title that needs more than one line on a narrow card in every column"
   a=$(fnew spec planned "$t" --priority medium --size medium --category nfr); b=$(new spec draft bare)
   fm item dep add $a $b; fm thread open $a --title q --body x --needs-reply
   c=$(fnew task planned running --priority urgent --category bug); start $c 0a
   d=$(fnew task draft gone --priority low --category chore); abandon $d
   ```

2. Browser, both widths: board with each column that has a card, then page of `$a` and of `$b`. Read `aria-label` of each card's link. Screenshots.

Expected, both widths:

- Cards in Planned, In Progress, Draft, Abandoned show category, priority and size as words. Priority and size carry their field name, so both Mediums are told apart.
- Id, type, flags and chips of `$a` are all whole: nothing cut, overlapped or outside the card, no sideways scroll.
- `aria-label` has `Category NFR`, `Priority Medium`, `Size Medium`. `bare` names only `Priority Medium`.
- Meaning stays in a screenshot without colour.
- Item page shows Category, Priority, Size. `bare` shows `Not set` for Category and Size. No control there edits them.

### TC8 Everything by CLI

Covers: R1.1, R1.2, R1.6, R1.7, R2.1, R2.2, R3.2, R3.4, R3.7, R7.1-R7.3

1. Run:

   ```bash
   world m1; up $NEW
   for c in feature bug nfr chore; do for y in "task" "spec --size small" "spike --size large"; do fnew ${y%% *} draft $c-${y%% *} ${y#${y%% *}} --category $c; done; done
   say agent-spec ag item create --type spec --title agent-spec --project p1 --repo r1
   say agent-task ag item create --type task --title agent-task --project p1 --repo r1
   i=$(fnew task planned run --priority high --category bug); start $i 0a
   say running fm item edit $i --priority urgent --category chore; vals $i
   p=$(fnew spec planned plan --size small --category bug); say planned fm item edit $p --priority low --size large --category nfr; vals $p
   fm item list; fm item show $p; fm item list --json | python3 -m json.tool | grep -E '"(title|priority|size|category)"'
   ```

Expected:

- 12 ids printed: any type takes any category. All `say` lines exit 0.
- `agent-spec`: `medium/-/-`. `agent-task` and every Task of foreman, no size given: `tiny`.
- `run` is In Progress and is `urgent`, `tiny`, `chore`. `plan` is `low`, `large`, `nfr`.
- List text has `<priority>/<size>/<category>` per item, show text names all three, JSON has same values in lower case. Field name is `size`, never `effort`.
- So every change of TC6 is possible here: set on create, change later, in Draft, Planned and In Progress.

### TC9 Foreman manual, skill and start sweep

Covers: R6.6, R9.1-R9.7

1. `node scripts/build.mjs --check` and `node --test tests/unit/pernix-manuals.test.mjs tests/unit/pernix-skill.test.mjs`.
2. `git diff $BASE HEAD -- tests/unit/pernix-manuals.test.mjs`: look for a raised size cap.
3. Read in `pernix/agents/pernix-foreman.md` only: Board state and Starting items. Read Items in `pernix/skills/pernix/SKILL.md`.
4. `order_world; fm item dep add $ul $os` (`urgent-large` waits for `old-spec`). Run manual's start sweep on `fm item list --json` by its text alone, start nothing. Write down order of Planned items.
5. From manual text alone, write commands for: human says "fix the login crash first, it is urgent"; a Draft Spec another agent created without size and category. Run both with `fm`.

Expected:

- Step 1: exit 0 twice. Step 2: no raised cap without a foreman ruling named beside it.
- Step 3: manual says size = own estimate, priority = human's words or Medium, human-set priority changes only with `--quote`, how to choose a category, order the human named wins. Skill has three flags, sizes per type, four categories, and refusals for size, quote and category. Nothing still says oldest `createdAt`.
- Step 4: `urgent-small, high-small-1, high-small-2, old-task, med-large, old-spec, low-tiny`: board order of TC2 without blocked item.
- Step 5: all commands exit 0. First item is a Task or Spec with category `bug`, priority `urgent`, and then refuses `fm item edit <id> --priority low`.

### TC10 Older pernixd on a second clone

Covers: R10.1, R10.2, R10.5

`m2` = teammate not yet upgraded, same remote. A push can take about a minute (pernixd's own push delay), loops wait for it.

1. Both old, two items on both machines. Then `m1` is upgraded. Both edit `one`, `m1` last:

   ```bash
   world m1; up $OLD; pushes true; a=$(new spec draft one); b=$(new task draft two); pushed
   world m2; up $OLD; until_m m2 has $a one
   say older-edit fm item edit $a --title older
   on m1; down; up $NEW
   say newer-edit fm item edit $a --priority high --size small --category bug; md $a > $Q/want
   c=$(fnew spec draft three --size large --category feature); until_m m2 bad $c; until_m m2 bad $a
   ```

2. On `m2`, still old:

   ```bash
   fm item list; md $a | diff $Q/want - && echo same; say touch fm item edit $a --title no
   pushes true; say other fm item edit $b --title two-from-m2
   until_m m1 has $b two-from-m2; vals $a; vals $c; md $a | diff $Q/want - && echo same
   ```

3. Upgrade `m2`: `on m2; down; up $NEW; vals $a; vals $c; vals $b`

Expected:

- Step 2: list on `m2` shows `one` and `three` as unreadable, `two` normal. `same` twice. `touch` is refused. `two` is edited there and reaches `m1`. `m1` keeps `high small bug` and `medium large feature`.
- Step 3: same values on `m2`, no repair step.

Known limit of R10.1 (older edit is last) is accepted: not a failure, not run.

### TC11 CLI and daemon of different versions

Covers: R10.3

1. Run:

   ```bash
   world m1; up $OLD; a=$(new spec draft a)
   CLI=$NEW say new-cli fm item edit $a --priority high
   CLI=$NEW say new-create fm item create --type spec --title no --project p1 --repo r1 --size small --category bug
   fm item list; down; up $NEW
   CLI=$OLD say old-cli fm item edit $a --title no; vals $a
   ```

Expected: three `say` lines exit 4 and tell of different versions. Only item `a`, title and values unchanged.

### TC12 Upgrade texts

Covers: R10.1, R10.4-R10.6

1. Read section Upgrade in `docs/architecture/store.md` and PR body (`gh pr view <n> --json body --jq .body`).
2. Compare known limit in both with quote in requirements.md R10.1, word for word.

Expected:

- `store.md`: older `pernixd` shows item as unreadable and does not change it, values are back after upgrade, different versions refuse each other, known limit.
- PR release notes: upgrade `pernix` and `pernixd` together on every clone that shares `pernix` branch, what an older one shows until then, known limit. No read-only release is announced.
- Known limit: same words in both.

## Kit

Fake runtime = `pernix_orca::fake::FakeRuntime`. Human = a session file written before first start, so nothing opens a browser.

```toml kit/rig/Cargo.toml
[package]
name = "rig"
version = "0.0.0"
edition = "2024"
[workspace]
[dependencies]
pernix-orca = { path = "@W@/crates/pernix-orca", features = ["fake"] }
```

```rust kit/rig/src/bin/rt.rs
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = pernix_orca::fake::FakeRuntime::start(a[1].as_ref());
    std::fs::write(&a[2], f.user_data_dir().to_str().unwrap()).unwrap();
    loop { std::thread::park() }
}
```

```rust kit/rig/src/bin/claude.rs
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let s = std::process::Command::new(&a[0]).args(&a[1..]).status().unwrap();
    std::process::exit(s.code().unwrap_or(99))
}
```

```python kit/world.py
# world.py <checkout> <machine dir>: Orca fixtures (terminals b2 foreman, c3 other agent, repo r1) and one human UI session
import hashlib, json, os, shutil, sys, time
w, m = sys.argv[1:3]
src, fx, data = w + "/tests/fixtures/orca/1.4.259", m + "/fx", m + "/data"
for n in os.listdir(src):
    if n.endswith(".json"): shutil.copy(src + "/" + n, fx)
def load(n):
    with open(src + "/" + n) as f: return json.load(f)
def put(p, v, mode=0o644):
    with open(os.open(p, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, mode), "w") as f: f.write(v)
H = "term_00000000-0000-4000-8000-0000000000"
t = load("terminal.list.json")
t.pop("totalCount")
t["terminals"] = [dict(t["terminals"][0], handle=H + n, tabId="tab-" + n, leafId="leaf-" + n, worktreeId="wt-" + n,
                       ptyId="wt-" + n + "@@0", incarnationId="inc-" + n) for n in ("b2", "c3")]
put(fx + "/terminal.list.json", json.dumps(t))
r = load("repo.list.json")
r["repos"] = [dict(r["repos"][0], id="r1", path=m + "/clone", kind="git")]
put(fx + "/repo.list.json", json.dumps(r))
r = load("orchestration.runList.json")
r["runs"][0]["coordinator_handle"] = H + "b2"
put(fx + "/orchestration.runList.json", json.dumps(r))
key, sid = os.urandom(32), os.urandom(32)
put(data + "/session.key", key.hex(), 0o600)
put(data + "/sessions", "%s %d\n" % (hashlib.sha256(key + sid).hexdigest(), time.time() // 86400), 0o600)
put(m + "/cookie", sid.hex(), 0o600)
```

```bash kit/lib
# bash. Exported by the caller: K kit dir, W checkout, NEW and OLD cargo target dirs, Q case dir
H=term_00000000-0000-4000-8000-0000000000
bg() { exec env -i HOME=$M/home PATH=/usr/bin:/bin TMPDIR=$Q GIT_CONFIG_GLOBAL=$Q/gitconfig GIT_CONFIG_SYSTEM=/dev/null GIT_CONFIG_NOSYSTEM=1 "$@"; }
clean() { (bg "$@"); }
# agent <b2|c3> <pernix args>: b2 is the foreman, c3 another agent. CLI=<target dir> runs another version's CLI
agent() { local p=$1; shift
  clean ORCA_TERMINAL_HANDLE=$H$p ORCA_PANE_KEY=tab-$p:leaf-$p ORCA_WORKTREE_ID=wt-$p PERNIX_AGENT=claude PERNIX_MODEL=opus-5.5 \
    $K/rig-t/debug/claude ${CLI:-$T}/debug/pernix --data-dir $M/data "$@"; }
fm() { agent b2 "$@"; }
ag() { agent c3 "$@"; }
say() { local l=$1 o c; shift; o=$("$@" 2>&1); c=$?; echo "[$l] exit $c: $o"; }
# human <path> <json>: the web app's API with the human's session
human() { curl -sS --max-time 20 "$(cat $M/ui)$1" -H "Cookie: pernix_session_$(sed 's/.*://' $M/ui)=$(cat $M/cookie)" -H "Origin: $(cat $M/ui)" \
  -H 'Content-Type: application/json' -H "Idempotency-Key: $(uuidgen)" -d "$2"; }
field() { python3 -c 'import json,sys; print(json.load(sys.stdin)[sys.argv[1]])' $1; }
# new <type> <status> <title>: the human creates an item without priority, size and category; prints its id
new() { human /api/items "{\"type\":\"$1\",\"status\":\"$2\",\"title\":\"$3\",\"description\":\"d\",\"project\":\"p1\",\"repo\":\"r1\",\"agent\":\"claude\",\"model\":\"opus-5.5\",\"effort\":null,\"relatesTo\":[],\"quote\":null}" | field item; }
# fnew <type> <status> <title> <flags>: the foreman creates an item, prints its id
fnew() { local t=$1 s=$2 n=$3; shift 3
  fm item create --type $t --status $s --title "$n" --quote go --project p1 --repo r1 --description-file $Q/d.md --agent claude --model opus-5.5 "$@" --json | field item; }
cmd() { human /api/items/$1/commands "$2"; }
# vals <id>: type, the three values, number of history lines
vals() { fm item show $1 --json | python3 -c 'import json,sys; v=json.load(sys.stdin); print(v["type"], *(v.get(k) for k in ("priority","size","category")), "events", len(v["history"]))'; }
start() { fm item qa $1 no >/dev/null; fm item start $1 --dispatch ctx_0000000000$2 --task task_0000000000$2 --worktree /wt/$2 --handle ${H}c3 --agent claude --model opus-5.5; }
abandon() { cmd $1 '{"kind":"move","to":"abandoned","reason":"x","quote":null,"supersededBy":null,"pr":null}' >/dev/null; }
# md <id>: item.md as stored. sum <id>: hash over all files of the item
md() { cat $M/clone/.pernix/alice/items/$1/item.md; }
sum() { cat $M/clone/.pernix/alice/items/$1/* | shasum; }
# world <name>: a machine with its own clone of the shared remote, its own fake Orca and data dir
world() { export M=$Q/$1; local first=; mkdir -p $M/home $M/fx $M/data $M/bin; echo d > $Q/d.md; printf '[maintenance]\n\tauto = false\n' > $Q/gitconfig
  [ -d $Q/remote.git ] || { clean git init -q --bare -b main $Q/remote.git; first=1; }
  clean git clone -q $Q/remote.git $M/clone 2>/dev/null
  ( cd $M/clone; clean git config user.name Scratch; clean git config user.email scratch@example.invalid; clean git config pernix.user alice
    [ -z "$first" ] || { clean git commit -q --allow-empty -m init; clean git push -q origin main; } )
  python3 $K/world.py $W $M; cp $NEW/debug/fake-orca $M/bin/orca; : > $M/bin/fake-orca.cfg
  (bg $K/rig-t/debug/rt $M/fx $M/udp) & echo $! > $M/rt.pid
  until [ -s $M/udp ]; do kill -0 $(cat $M/rt.pid) || return 1; done; }
# up <target dir>: runs that version's pernixd on machine M
up() { export T=$1
  (bg $T/debug/pernixd run --data-dir $M/data --ui-addr 127.0.0.1:0 --orca-cli $M/bin/orca --orca-user-data "$(cat $M/udp)" --gh /usr/bin/false 2>> $M/log) &
  echo $! > $M/pid
  until fm system 2>/dev/null | grep -q '^repo r1'; do kill -0 $(cat $M/pid) || return 1; done
  fm system | sed -n 's|.*  ui \([0-9.:]*\) .*|http://\1|p' > $M/ui; }
down() { local p=$(cat $M/pid); kill $p; while kill -0 $p 2>/dev/null; do :; done; }
# pushes <true|false>: the human switches pushes of repo r1 on this machine
pushes() { human /api/repos/push-policy "{\"repo\":\"r1\",\"on\":$1}" >/dev/null; }
# until_m <name> <command>: syncs machine <name> until the command succeeds there
until_m() { export M=$Q/$1; shift; until "$@" >/dev/null 2>&1; do fm repo sync r1 >/dev/null; done; }
pushed() { until clean git -C $Q/remote.git rev-parse -q --verify pernix >/dev/null; do fm repo sync r1 >/dev/null; done; }
on() { export M=$Q/$1; }
# has <id> <text>: the item can be read here and holds the text. bad <id>: the board lists it as unreadable
has() { fm item show $1 --json | grep -qF "$2"; }
bad() { fm item list --json | python3 -c 'import json,sys; sys.exit(not any(e["id"] == sys.argv[1] and e["error"] for e in json.load(sys.stdin)["entries"]))' $1; }
stop_all() { local d; for d in $Q/*/; do export M=${d%/}; down; kill $(cat $M/rt.pid); done 2>/dev/null; }
# order_world: the same eight items in Draft and in Planned, two of each made by the old version, none in board order
order_world() { local s; world m1; up $OLD
  for s in draft planned; do os=$(new spec $s old-spec); ot=$(new task $s old-task); done
  down; up $NEW
  for s in draft planned; do
    fnew spec $s med-large --priority medium --size large --category feature >/dev/null
    lt=$(fnew task $s low-tiny --priority low --category chore)
    ul=$(fnew spec $s urgent-large --priority urgent --size large --category nfr)
    fnew spec $s high-small-1 --priority high --size small --category bug >/dev/null
    h2=$(fnew spec $s high-small-2 --priority high --size small --category chore)
    fnew spec $s urgent-small --priority urgent --size small --category feature >/dev/null
  done; export os ot lt ul h2; }
```

```js kit/ui.mjs
// node ui.mjs <steps.mjs>: signs in as the human on machine $M, runs the steps file at 1440 px and at 390 px
import { readFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";
const { chromium, expect } = createRequire(process.env.W + "/web/package.json")("@playwright/test");
const ui = readFileSync(process.env.M + "/ui", "utf8").trim();
const value = readFileSync(process.env.M + "/cookie", "utf8");
// sh: a kit command line, run while the page stays open
const sh = (line) => execFileSync("bash", ["-c", `. $K/lib; ${line}`], { encoding: "utf8" });
const steps = (await import(pathToFileURL(process.argv[2]))).default;
const browser = await chromium.launch();
for (const width of (process.env.WIDTHS ?? "1440,390").split(",").map(Number)) {
  const phone = width < 800;
  const ctx = await browser.newContext({ baseURL: ui, viewport: { width, height: 860 }, isMobile: phone, hasTouch: phone });
  await ctx.addCookies([{ name: "pernix_session_" + new URL(ui).port, value, url: ui }]);
  const page = await ctx.newPage();
  page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
  const order = (status) => page.locator(`.px-card[data-status="${status}"] .px-card__title`).allTextContents();
  const shot = (name) => page.screenshot({ path: `${process.env.Q}/${name}-${width}.png`, fullPage: true });
  console.log(`--- ${width} px`);
  await steps({ page, phone, width, order, shot, sh, expect });
  await ctx.close();
}
await browser.close();
```

## Changelog

- 2026-12-18: first draft. Kit dry-run on code before this change: both agents, human session, browser at both widths, type changes, starts, two clones that sync. New flags and fields could not be run yet.
