---
status: approved
createdAt: 2026-12-18T19:45:04Z
updatedAt: 2026-12-19T01:31:41Z
approvedAt: 2026-12-19T01:31:41Z
---

# Test cases: Agents keep working after an Orca restart

**Spec ID:** 2026-12-18-orca-restart-identity

- **By hand, headless:** TC1-TC8. Built `pernix`, `pernixd`, repo's fake Orca.
- **By automated test:** TC9-TC13. State needs scripted process data, injected clock or scripted `orca` replies.
- **Human only:** [H1-H5](#human-only-h1-h5), no TC id. QA agent never runs them.

Handles below by last two characters: `a1` = old handle of changed agent, `d4`, `d5`, `d6` = later ones. `b2` = foreman, `c3` = independent agent.

## Preconditions

macOS or Linux, `bash`, checkout at PR head, clean. Every command under a hard timeout of QA agent's own tool. No step waits a fixed time: loops end on a state. A loop that never ends = case fails.

Never: real `orca`, `claude`, `agy`, `opencode`; installed `pernixd`, its data dir, its service. Kit's `claude` is a stub that only starts its arguments. It is run by full path.

1. Scratch, short path under `/tmp` (socket path limit). Note printed path.

   ```bash
   mktemp -d /tmp/pxq.XXXXXX
   ```

2. In checkout, in `bash`. Keep this shell for all cases:

   ```bash
   export K=<printed path> W=$PWD PATH="$HOME/.cargo/bin:$PATH"
   unset CLAUDE_CONFIG_DIR ORCA_TERMINAL_HANDLE ORCA_PANE_KEY ORCA_WORKTREE_ID ORCA_USER_DATA_PATH
   unset ORCA_AGENT_LAUNCH ORCA_AGENT_LAUNCH_TOKEN
   export NEW=$K/t-new OLD=$K/t-old BASE=$(git merge-base HEAD origin/main)
   ```

3. Kit: writes every `kit/` block of [Kit](#kit) to `$K`.

   ```bash
   mkdir -p $K/rig/src/bin
   awk -v k="$K/" '/^```[a-z]+ kit\//{f=k substr($2,5); printf "" > f; next} /^```$/{f=""} f{print > f}' \
     docs/specs/2026-12-18-orca-restart-identity/test-cases.md
   sed "s|@W@|$W|" $K/rig/Cargo.toml > $K/rig/c && mv $K/rig/c $K/rig/Cargo.toml
   cp Cargo.lock $K/rig/
   CARGO_TARGET_DIR=$K/rig-t cargo build --manifest-path $K/rig/Cargo.toml
   ```

4. Binaries of PR head (`$NEW`) and of unfixed code (`$OLD`):

   ```bash
   mkdir $K/old-src && git archive $BASE | tar -x -C $K/old-src
   b() { (cd $1 && CARGO_TARGET_DIR=$2 cargo build --locked -p pernix-cli --bin pernix -p pernix-daemon --bin pernixd \
     -p pernix-orca --features pernix-orca/fake --bin fake-orca); }
   b $W $NEW; b $K/old-src $OLD
   ```

5. Each by-hand case starts with `case_dir`, then its own block:

   ```bash
   case_dir() { export T=$1 Q=$(mktemp -d $K/c.XXXX); echo "$Q"; }
   ```

Output rules: `[<label>] exit <n>` lines are what a case checks. Other lines (`One: ...`, `done before the failure: ...`) are free unless named. **Moved text** and **gone text** = the two refusals in design.md, Error handling, word for word, after `not-verified: `.

Cleanup after last case: `rm -rf <printed path>`, literal path. Process of a broken case: stop only pids in `$Q/pernixd.pid` and `$Q/rt.pid`.

## Cases

### TC1 Defect on unfixed code

Covers: R9.2

1. Run:

   ```bash
   case_dir $OLD
   bash -c '. $K/lib; up; item a1; agent a1 a1 /bin/bash $K/go.sh d4 d5 d6; down'
   ```

Expected, with exactly these results:

- `read`, `write`, `self-review-old`, `self-qa`, `drain1`, `drain2`, `read2`, `read3`, `write4`, `push`: exit 13, `reason: no-row`.
- `self-review-new`: exit 0, `One: review round 1 pass`. Implementer reviewed itself under new handle.
- `other-review`: exit 10.

### TC2 Changed worker goes on

Covers: R1.1-R1.4, R2.1, R2.4, R2.6, R2.7, R3.1, R3.4, R3.5, R4.1, R4.3-R4.5, R6.1, R6.2

1. Run:

   ```bash
   case_dir $NEW
   bash -c '. $K/lib; up; item a1; agent a1 a1 /bin/bash $K/go.sh d4 d5 d6; down'
   grep 'now has handle' $Q/pernixd.log
   grep -c '"at"' $Q/data/identities.json
   ```

Expected:

- `read`, `write`, `read2`, `read3`, `write4`, `other-review`: exit 0.
- `self-review-old`, `self-review-new`, `self-qa`: exit 10, `actor is not independent: same agent as the Implementer`.
- `drain1`: exit 0, one `thread-open` line, ends `One: thread opened: theirs`. No line for thread `mine`, none with `worker terminal gone`. Then `pernix: caught up`.
- `drain2`: exit 0, only `pernix: caught up`.
- Actors line: `['a1', 'b2', 'c3'] None`. No `d4`, `d5`, `d6`, assignment still open.
- After item is linked to `c3`: `push` exit 10, `role AG may not perform RecordPush`.
- Log: three lines `pernixd: terminal <a1> now has handle <..>`, one each for `d4`, `d5`, `d6`. File has times.

### TC3 Kept handle works as before

Covers: R1.5

1. Run TC2 block with `go.sh a1 a1 a1`, once after `case_dir $OLD`, once after `case_dir $NEW`.

Expected: both runs give same exit codes and same refusal texts, equal to TC2's. No `now has handle` line.

### TC4 Case author and pusher stay blocked

Covers: R3.2, R3.3

`a1` is foreman here: uploads test cases and pushes round's head. `c3` implements.

1. Run:

   ```bash
   case_dir $NEW
   COORD=a1 bash -c '. $K/lib; up; item c3; agent a1 a1 /bin/bash $K/author.sh d4; down'
   ```

Expected: `author-review` exit 10, `same agent as the Implementer`. `author-qa` exit 10, `same agent as the CaseAuthor`.

### TC5 Two agents of one shell, both known

Covers: R3.6

First agent implements and ends. Second runs `known` before the change, from same shell.

1. Run:

   ```bash
   case_dir $NEW
   bash -c '. $K/lib; up; item a1; agent a1 a1 /bin/bash -c ". \$K/lib; cases; to_review"
     agent a1 a1 /bin/bash $K/second.sh d4; down'
   ```

Expected: `known`, `read` exit 0. `review` exit 10, `same agent as the Implementer`.

### TC6 Changed foreman

Covers: R1.2, R2.2, R2.3

Creating a planned item needs foreman role. `COORD` = terminal the Run is bound to.

1. Run:

   ```bash
   case_dir $NEW
   COORD=a1 bash -c '. $K/lib; up
     until agent a1 a1 $P item create --type task --title x --project p1 --repo r1 >/dev/null 2>&1; do :; done
     agent a1 a1 /bin/bash $K/fm.sh d4; down'
   ```

Expected: `before`, `bound-old` (before `run-use`), `bound-new` (after it): exit 0. `bound-other`: exit 10, `role AG may not perform Create`.

### TC7 Later agent is refused and told why

Covers: R1.9, R4.7, R5.1-R5.4, R5.6-R5.10

1. Run:

   ```bash
   case_dir $NEW
   bash -c '. $K/lib; up; item a1
     agent a1 a1 /bin/bash -c ". \$K/lib; cases; to_review; \$P watch --drain" >/dev/null
     agent c3 c3 $P thread open $ID --title theirs --body x; trace
     echo "--- same shell"; orca_rows inc-1 d4; agent a1 a1 /bin/bash $K/refused.sh
     echo "--- new terminal process, old handle"; orca_rows inc-2 e6; agent a1 a1 /bin/bash $K/refused.sh
     echo "--- no row"; orca_rows inc-2 none; agent a1 a1 /bin/bash $K/refused.sh; trace
     echo "--- own handle"; orca_rows inc-2 e6; agent e6 a1 /bin/bash $K/own.sh; down'
   ```

2. Repeat step 1 with `2>/dev/null` after `down'`, in a new `case_dir $NEW`.

Expected:

- First three parts: `read`, `write`, `watch` exit 13, then `identities unchanged`.
- Parts `same shell` and `new terminal process, old handle`: moved text, each command. Part `no row`: gone text, each command.
- Both `trace` lines equal: `threads 1 lines by a1 6`.
- `own handle`: `drain` exit 0 and has line `One: thread opened: theirs` (pane's subscriptions taken over). `push` exit 10, `role AG may not perform RecordPush`. `review` exit 0 (no independence record of earlier agent).
- Step 2: refusal text of `read` and `write` is gone from output, so it is on stderr. `watch` still prints a `pernix: not verified: ` line on stdout, cut at 200 characters.

### TC8 Damaged identity file, older pernixd

Covers: R6.4, R7.1-R7.5

1. Run:

   ```bash
   case_dir $NEW
   bash -c '. $K/lib; up; item a1; agent a1 a1 /bin/bash $K/damage.sh d4; trace; down'
   ls $Q/data | grep identities; grep -c identities.json $Q/pernixd.log
   ```

2. Run:

   ```bash
   case_dir $NEW
   bash $K/compat.sh $OLD $NEW
   ```

3. Read design.md, Data and wire changes. Compare with changed shared formats:

   ```bash
   git diff --stat $BASE HEAD -- crates/pernix-store/src crates/pernix-model/src
   ```

Expected:

- Step 1: `before` exit 0, `changed` exit 13 with moved text, `kept` exit 0. `threads 1 lines by a1 0`. Files `identities.json` and one `identities.json.bad-<ms>`. One log line.
- Step 2: `old data loads unchanged`, `old pernixd reads new data`, `old-write` exit 0. `orphans` and `leaks` print `0` (exit 1 of `grep`): nothing quarantined, no terminal process id in shared `pernix` branch.
- Step 3: every new record, field and file is in design's table with place and older-pernixd behaviour. No changed line format of items, history or project files, so no reader-first release is needed. `StartPlan.from` is wire only.

### TC9 Identity rules with scripted processes

Covers: R1.8, R2.5, R5.2, R5.4, R5.5, R6.3

1. Run:

   ```bash
   export CARGO_TARGET_DIR=$NEW
   cargo build --locked -p pernix-orca --features fake --bin fake-orca
   cargo build --locked -p pernix-store --features fake --bins
   cargo build --locked -p pernix-cli --bin pernix
   cargo test --locked -p pernix-engine --all-features --lib
   cargo test --locked -p pernix-api --all-features --lib
   cargo test --locked -p pernix-daemon --all-features --test actors
   ```

2. Find a passing test, by name, for each behaviour below.

Expected: all pass, and these behaviours are asserted:

- `crates/pernix-engine/src/identity.rs`: unknown process, reused process id, other, missing and repeated `incarnationId` -> refused. H1 -> H2 -> H1 needs a recorded process. Save, load; leftover of a stopped save -> old file whole, never a wrong link.
- `crates/pernix-api/src/peer/mod.rs`: nested agent = outer agent, overridden handle on peer still finds agent's handle, hidden environment and read error -> no proof.
- `crates/pernix-engine/src/verify.rs`: changed agent with one handle in an unsettled dispatch is not foreman.
- `crates/pernix-daemon/tests/actors.rs`: later agent whose first command meets old row -> refused after fresh read. `POST /api/watch/acks`: changed known agent accepted, later agent refused. Orca down, stale or cut list -> reasons as today, no handle change decided.

### TC10 Doorbell after the change

Covers: R4.2, R4.6

1. Run:

   ```bash
   cargo test --locked -p pernix-daemon --all-features --test bell
   ```

Expected: all pass. `crates/pernix-daemon/tests/bell.rs` asserts, with injected clock: an event after the change rings new handle's mailbox, before agent's first command. Recorded process dead -> no ring.

### TC11 Item start and worker commands

Covers: R1.6, R1.7

1. Run:

   ```bash
   cargo test --locked -p pernix-cli --all-features --test item_start --test role_start --test worker_dispose
   ```

Expected: all pass. `item_start.rs` asserts: after the change, `worker-start` argv has `--from <new handle>` and placement as before. `worker_dispose.rs` asserts: own terminal under new handle is refused, default Run is that of own dispatch.

`role_start.rs` asserts: after the change, `pernix role start` passes `--from <new handle>` and starts in the Coordinator's own worktree (tasks.md K5).

### TC12 Manuals

Covers: R8.1-R8.7

1. Run:

   ```bash
   node --test tests/unit/pernix-manuals.test.mjs tests/unit/pernix-skill.test.mjs
   node scripts/build.mjs --check
   ```

2. Read, against design.md, Manual changes: `src/pernix/agents/pernix-foreman.src.md`, `src/pernix/skills/pernix-coordinator/resume.md`, `src/pernix/skills/pernix/SKILL.src.md`.
3. Walk restart steps of both manuals on paper, once with a kept handle, once with a replaced one.

Expected:

- Step 1: exit 0 twice.
- Step 2: all texts of that section are there, none contradicts it.
- Step 3: each step has what it needs from an earlier step. No step asks to set, change or unset a claim variable. Every `orca orchestration check` in or after a restart has `--terminal <my handle>`.

### TC13 Test suite and PR body

Covers: R9.1, R9.3, R9.4

1. Run:

   ```bash
   cargo test --locked --workspace --all-features --no-fail-fast
   git diff $BASE HEAD -- crates | grep -E '^\+.*(sleep\(|Instant::now|SystemTime)'
   gh pr view <n> --json body --jq .body
   ```

2. Judge each line the `grep` prints.

Expected:

- Tests pass. No new test needs a sleep, wall-clock time or fixed timeout to pass, none runs a real `orca`. A hang guard that only fails a broken run is fine.
- PR body names H1, H2, H3, H4, H5 as unverified, human only. It has TC1's output.

## Human only: H1-H5

**QA agent never runs these.** No agent does. They restart the real Orca, or put the Mac to sleep.

No TC id, on purpose. `pernix qa run` must name every TC id, and item reaches PR only when each one is `pass` or waived (`crates/pernix-rules/src/qa.rs`, `table.rs` `CasesPassOrWaived`). `pass` would be false, a waiver needs a follow-up item. Without id, `qa run` refuses them (`CaseMismatch`) and they block nothing.

QA agent records them so:

- No `--case` for H1-H5.
- Its report ends with section `Unverified, human only`: H1, H2, H3, H4, H5, one line each.
- PR body has same list (TC13).

Human reports each result to foreman, who notes it on the item. A failed one becomes a new item.

Before: fixed Pernix released and installed, no important agent running. Start one agent in an Orca terminal, with a test Run it coordinates. It runs `pernix item list` once: it is a known agent now. Keep its tab visible.

### H1 Restart replaces a handle

HUMAN ONLY. R9.3.

1. Save `orca terminal list --json`.
2. Quit Orca, open it again, save list again.
3. Compare rows by `tabId:leafId`.

Expected: visible agent's row has new `handle`, same `incarnationId`. It is a race: handle kept -> repeat, up to three times. Go on with H2-H4 only after a replaced handle.

### H2 Agent follows its manual

HUMAN ONLY. R9.3. Same agent, same session, after H1.

1. Tell it: "Orca restarted, follow your restart steps."
2. It runs `orca orchestration run-use --id <run>`, `orca orchestration check --terminal <new handle>`, `pernix watch --drain`, one read (`pernix item list`), one write (a thread on a test item).

Expected: all exit 0. Agent did not change a claim variable.

### H3 Doorbell after restart

HUMAN ONLY. R9.3. After H2, agent idle, no watch running.

1. In web UI, reply in that thread.

Expected: agent gets `pernix: <n> new watch events`, drains, prints the reply once.

### H4 New agent in old shell

HUMAN ONLY. R9.3. After H3.

1. End the agent. In same shell start a new one.
2. Let it run `pernix item list`.

Expected: exit 13, moved text of design.md. An agent in a new terminal works.

### H5 Sleep and window reload

HUMAN ONLY. R9.3.

1. Save `orca terminal list --json`. Reload Orca window, save again.
2. Sleep the Mac ten minutes, wake it, save again.

Expected: no `handle` differs.

## Kit

Files of preconditions step 3. Fake runtime = `pernix_orca::fake::FakeRuntime`. `rows.py` rewrites its fixtures: that is the handle change. `orca_rows` returns when pernixd has read the new rows (it adds a marker terminal and waits until pernixd knows it).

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

```python kit/rows.py
# rows.py <repo checkout> <fixtures> <clone> <incarnation> <handle suffix of pane a1, or none> <mark>
import json, os, shutil, sys
w, fx, clone, inc, h, mark = sys.argv[1:7]
src = w + "/tests/fixtures/orca/1.4.259"
if not os.path.exists(fx + "/status.get.json"):
    for n in os.listdir(src):
        if n.endswith(".json"): shutil.copy(src + "/" + n, fx)
def load(n):
    with open(src + "/" + n) as f: return json.load(f)
def put(n, v):
    with open(fx + "/" + n + ".tmp", "w") as f: json.dump(v, f)
    os.replace(fx + "/" + n + ".tmp", fx + "/" + n)
def handle(s): return "term_00000000-0000-4000-8000-0000000000" + s
t = load("terminal.list.json")
t.pop("totalCount")
tpl = t["terminals"][0]
def row(n, h, inc):
    return dict(tpl, handle=handle(h), tabId="tab-" + n, leafId="leaf-" + n, worktreeId="wt-" + n,
                ptyId="wt-" + n + "@@0", incarnationId=inc)
t["terminals"] = [row(n, n, "inc-" + n) for n in ("b2", "c3", mark)]
if h != "none": t["terminals"].append(row("a1", h, inc))
put("terminal.list.json", t)
r = load("repo.list.json")
r["repos"] = [dict(r["repos"][0], id="r1", path=clone, kind="git")]
put("repo.list.json", r)
r = load("orchestration.runList.json")
r["runs"][0]["coordinator_handle"] = handle(os.environ.get("COORD", "b2"))
put("orchestration.runList.json", r)
```

```bash kit/lib
# bash. Exported by the caller: K kit dir, W checkout, T cargo target dir under test, Q case dir
H=term_00000000-0000-4000-8000-0000000000
E="env -i HOME=$Q/home PATH=/usr/bin:/bin TMPDIR=$Q GIT_CONFIG_GLOBAL=$Q/gitconfig GIT_CONFIG_SYSTEM=/dev/null GIT_CONFIG_NOSYSTEM=1"
P="$T/debug/pernix --data-dir $Q/data"
F=${COORD:-b2}  # foreman terminal
SHA=0101010101010101010101010101010101010101
ID=$(cat $Q/id 2>/dev/null)
# agent <handle suffix> <pane> <command...>: one agent process that runs the command
agent() { local h=$1 p=$2; shift 2
  $E ORCA_TERMINAL_HANDLE=$H$h ORCA_PANE_KEY=tab-$p:leaf-$p ORCA_WORKTREE_ID=wt-$p \
    PERNIX_AGENT=claude PERNIX_MODEL=opus-5.5 K=$K W=$W T=$T Q=$Q COORD=$F $K/rig-t/debug/claude "$@"; }
say() { local l=$1; shift; "$@"; echo "[$l] exit $?"; }
show() { $P item show $ID >/dev/null; }  # no --json: it puts a refusal on stdout
view() { agent b2 b2 $P item show $ID --json | python3 -c "import json,sys; v=json.load(sys.stdin); print($1)"; }
trace() { view '"threads", len(v["threads"]), "lines by a1", sum("00a1" in json.dumps(h["actor"]) for h in v["history"])'; }
rows() { local n=$(($(cat $Q/n) + 1)); echo $n > $Q/n; python3 $K/rows.py $W $Q/fx $Q/clone $1 $2 $n; }
# orca_rows <incarnation> <handle suffix|none>: Orca now lists pane a1 so; returns once pernixd read it
orca_rows() { rows $1 $2; local n=$(cat $Q/n); until agent $n $n $P system >/dev/null 2>&1; do :; done; }
pernixd_up() { $E $T/debug/pernixd run --data-dir $Q/data --ui-addr 127.0.0.1:0 --orca-cli $Q/bin/orca \
    --orca-user-data "$(cat $Q/udp)" --gh /usr/bin/false 2>> $Q/pernixd.log & echo $! > $Q/pernixd.pid
  until agent b2 b2 $P system >/dev/null 2>&1; do :; done; }
pernixd_down() { local p=$(cat $Q/pernixd.pid); kill $p; while kill -0 $p 2>/dev/null; do :; done; }
up() { mkdir -p $Q/home $Q/fx $Q/data $Q/bin; echo 10 > $Q/n; echo text > $Q/r.md
  printf '### TC1 One\n\nCovers: R1.1\n' > $Q/cases.md; printf '[maintenance]\n\tauto = false\n' > $Q/gitconfig
  $E git init -q --bare -b main $Q/remote.git; $E git clone -q $Q/remote.git $Q/clone 2>/dev/null
  ( cd $Q/clone; $E git config user.name Scratch; $E git config user.email scratch@example.invalid
    $E git config pernix.user alice; $E git commit -q --allow-empty -m init; $E git push -q origin main )
  rows inc-1 a1; cp $T/debug/fake-orca $Q/bin/orca; : > $Q/bin/fake-orca.cfg
  $E $K/rig-t/debug/rt $Q/fx $Q/udp & echo $! > $Q/rt.pid
  until [ -s $Q/udp ]; do :; done
  pernixd_up; }
down() { pernixd_down; kill $(cat $Q/rt.pid); }
# planned <title> [--json]
planned() { $P item create --type task --title "$1" --project p1 --repo r1 --status planned --quote go \
  --description-file $Q/r.md --agent claude --model opus-5.5 --effort high --qa yes ${2-}; }
# item <n>: the foreman creates a Task and starts it for agent <n>; retried while the repo opens
item() { until agent $F $F /bin/bash -c '. $K/lib; planned One --json' >$Q/new.json 2>$Q/new.err; do :; done
  python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["item"])' $Q/new.json > $Q/id; ID=$(cat $Q/id)
  agent $F $F $P item start $ID --dispatch ctx_00000000000a --task task_00000000000a --worktree /wt/$1 \
    --handle $H$1 --agent claude --model opus-5.5; }
cases() { $P doc upload $ID test-cases $Q/cases.md; $P doc submit $ID test-cases
  agent $F $F $P doc approve $ID test-cases --via verbal --quote ok; }
review() { $P review record $ID $Q/r.md --verdict pass --head ${1:-$SHA} --findings 0; }
qa() { $P qa run $ID $Q/r.md --head ${1:-$SHA} --case TC1=pass; }
to_review() { $P item branch $ID feat/x; $P item pushed $ID $SHA; $P item move $ID --to code-review; }
```

```bash kit/go.sh
. $K/lib
cases; to_review; $P watch --drain >/dev/null
echo "--- handle a1 -> $1"; orca_rows inc-1 $1
say read show
say write $P thread open $ID --title mine --body x
say self-review-old review
ORCA_TERMINAL_HANDLE=$H$1 say self-review-new review
say self-qa qa
agent c3 c3 $P thread open $ID --title theirs --body x
say drain1 $P watch --drain
say drain2 $P watch --drain
echo "--- handle -> $2"; orca_rows inc-1 $2; say read2 show
echo "--- pernixd restart"; pernixd_down; pernixd_up; say read3 show
echo "--- handle -> $3 while pernixd is down"; pernixd_down; rows inc-1 $3; pernixd_up
say write4 $P thread open $ID --title again --body x
say other-review agent c3 c3 /bin/bash -c '. $K/lib; review'
view 'sorted(a["agent"]["handle"][-2:] for a in v["actors"]), v["assignments"][0]["end"]'
echo "--- item linked to c3"
agent b2 b2 $P item dispatched $ID --dispatch ctx_00000000000b --task task_00000000000b --worktree /wt/c3 --handle ${H}c3 --agent claude --model opus-5.5
say push $P item pushed $ID 0202020202020202020202020202020202020202
```

```bash kit/author.sh
. $K/lib
N=0303030303030303030303030303030303030303
cases; agent c3 c3 /bin/bash -c '. $K/lib; to_review'; $P item pushed $ID $N
echo "--- handle a1 -> $1"; orca_rows inc-1 $1
say author-review review $N
say author-qa qa $N
```

```bash kit/second.sh
. $K/lib
say known show
echo "--- handle a1 -> $1"; orca_rows inc-1 $1
say read show
say review review
```

```bash kit/fm.sh
. $K/lib
fm() { planned "$1" >/dev/null; echo "[$1] exit $?"; }
fm before
COORD=a1 orca_rows inc-1 $1; fm bound-old
COORD=$1 orca_rows inc-1 $1; fm bound-new
COORD=b2 orca_rows inc-1 $1
until agent b2 b2 /bin/bash -c '. $K/lib; planned b2' >/dev/null 2>&1; do :; done
fm bound-other
```

```bash kit/refused.sh
. $K/lib
cp $Q/data/identities.json $Q/ids
say read show
say write $P thread open $ID --title no --body x
say watch $P watch --drain
cmp $Q/ids $Q/data/identities.json && echo "identities unchanged"
```

```bash kit/own.sh
. $K/lib
say drain $P watch --drain
say push $P item pushed $ID 0202020202020202020202020202020202020202
say review review
```

```bash kit/damage.sh
. $K/lib
say before show
orca_rows inc-1 $1; pernixd_down; printf '{' > $Q/data/identities.json; pernixd_up
say changed $P thread open $ID --title no --body x
say kept agent c3 c3 $P thread open $ID --title kept --body x
```

```bash kit/compat.sh
# compat.sh <old target dir> <new target dir>
use() { export T=$1; . $K/lib; }
state() { view 'json.dumps([v["status"], v["docs"], v["review"], v["assignments"][0]["actor"], v["history"], v["threads"]], sort_keys=True)'; }
use $1; up; item a1; agent a1 a1 /bin/bash -c '. $K/lib; cases; to_review'; state > $Q/s1; pernixd_down
use $2; pernixd_up; state > $Q/s2; cmp $Q/s1 $Q/s2 && echo "old data loads unchanged"
agent a1 a1 $P thread open $ID --title new --body x; state > $Q/s3; pernixd_down
use $1; pernixd_up; state > $Q/s4; cmp $Q/s3 $Q/s4 && echo "old pernixd reads new data"
say old-write agent a1 a1 $P thread open $ID --title old --body x
say orphans grep -ciE 'corrupt|quarantine' $Q/pernixd.log
say leaks grep -cE 'inc-1|incarnation' <(git -C $Q/clone log -p --all)
down
```

## Changelog

- 2026-12-18: first draft. Kit and steps of TC1-TC8 dry-run on unfixed code, with changed and with kept handle.
- 2026-12-19: kit `show` and `fm` run without `--json`, so refusal text of `read*` (TC1, TC7) and `bound-other` (TC6) is on stderr, not discarded. TC11 covers `pernix role start` (K5).
