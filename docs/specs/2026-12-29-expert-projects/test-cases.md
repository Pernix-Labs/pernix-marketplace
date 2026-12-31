---
status: approved
createdAt: 2026-12-29T16:20:00Z
updatedAt: 2026-12-30T13:12:24Z
approvedAt: 2026-12-30T13:23:52Z
---

<!--
Fold history: a ruled open question collapses to one line (ruling + short reason).
A revision is applied in place with a one-line Changelog entry. Superseded text is deleted.

Rules: one case per user-visible flow. Each case is `### TC<n> <title>` with a `Covers:` line
of acceptance-criteria ids (`Covers: R1.1-R1.3`). Shared preconditions once per file.
Never restate acceptance-criteria text: cite the ids.
-->

# Test cases: One expert in several projects

**Spec ID:** 2026-12-29-expert-projects

## Preconditions

**Safety.** Fakes and scratch only. Never the installed pernixd, never the real orca, claude, codex, agy or opencode, never a push to GitHub. All listeners are on loopback with a port the system picks. No sleeps: a step waits on something visible. Web is headless only.

**Rig.** One process holds three computers. Each has its own data dir, clones, fake Orca and clock. They share bare remotes in scratch.

| Computer | alpha | beta | gamma |
| --- | --- | --- | --- |
| `a` (`mac-a`) | repo `ra` | repo `rb` | repos `rg1`, `rg2` |
| `b` (`mac-b`) | `ra` | `rb` | - |
| `c` (`mac-c`) | `ra` | - | - |

**Build, once.** In `bash`. `$S` is a new scratch folder without spaces, `$W` the worktree under test.

1. `mkdir -p $S/src $S/home; git -C $W archive HEAD | tar -x -C $S/src`
2. Save "Rig file 1" (end of this file) as `$S/src/crates/pernix-daemon/examples/qa_host.rs` and "Rig file 2" as `$S/rig.sh`. Never commit them.
3. Web, only TC12 looks at it, but the build embeds it: `export pnpm_config_store_dir=$S/pnpm pnpm_config_cache_dir=$S/pnpm-cache pnpm_config_verify_deps_before_run=false; cd $S/src; pnpm store path` prints a path in `$S`, else stop. Then `pnpm --dir web install --frozen-lockfile; pnpm --dir web run build`.
4. `export CARGO_TARGET_DIR=$S/target`, then each with `nice -n 15 cargo build --locked -j4` in `$S/src`, the first with `PERNIX_WEB=require` in front:
   - `-p pernix-daemon --example qa_host`
   - `-p pernix-cli --bin pernix`
   - `-p pernix-orca --features fake --bin fake-orca`
   - `-p pernix-store --features fake --bin fake-gh`

**Each case** starts fresh in a new `bash`: set `S`, `. $S/rig.sh`, `up 1 $NEW`. It ends with `down 1`, which deletes the scratch computers. TC11 starts differently.

| Helper | Does |
| --- | --- |
| `px <a..f> <args>` | built `pernix` on that computer, as the human |
| `agent <a..f> <args>` | the same from a fake Orca terminal, as an agent that is not the foreman |
| `sync <repo> <computers>` | commits, pushes and fetches until all these computers and the remote have the same `pernix` branch |
| `rig ahead mac-b 1000` | sets that computer's clock 1 s ahead of the others |
| `rig stop mac-a`, `rig start mac-a` | stops and starts its pernixd, data stays |
| `root a` | scratch folder of the computer. Clones and, on `a`, the remotes `<repo>.git` are in it |
| `lines <repo>` | expert lines on the remote's Pernix branch |
| `item a "<title>"` | creates an item in alpha, prints its id |
| `deny a rg2`, `allow a rg2` | locks and unlocks the folder of that clone: Pernix still has the repo open, but a write to it fails |
| `close_repo a rb` | stops `mac-a`, takes the login from `rb`, starts it: beta can't be written. Undo: `px a repo login rb --login alice --machine mac-a` |

`X="$(px …)"; echo $?` shows an exit code. "Text R3.3" means the exact text of that criterion with the project filled in. **Off text** is the text of R3.6. For alpha on `mac-a`:

> New changes stay on this computer. The repo of alpha now names it: mac-a. The text saved so far stays in the repo, and everyone who can read the repo can still read it. Your other computers can no longer use this expert in alpha.

followed by the second sentence of R2.9.

**Refused with `--json`:** when pernixd refuses, stdout is its error body in one line, stderr the plain text, the exit is the same. For a save: `{"kind":"expert-save","detail":{"expert-save":{"code":"…","projects":[{"project":"…","reason":{"code":"…"}}]}},"message":"…"}`. A refusal by the CLI itself, such as a usage error, leaves stdout empty.

**In every case:** no output says or suggests that saved text is deleted, erased or gone (R3.8). No output shows a hostname (R9.9).

## Cases

### TC1 One expert in two projects, one edit

Covers: R1.1-R1.3, R1.5-R1.8, R2.1, R2.2, R2.4, R2.9, R3.3, R12.1, R12.2, R12.11, R13.1-R13.5, R13.7, R14.1, R14.2, R14.5, R14.6

1. `px a expert add DBA --about "Indexes." --persona "PERSONA-1" --add-project alpha --git alpha=on --add-project beta`
2. `px a expert list --all`, `px a expert show DBA --project beta`, `px a --json expert list --all`.
3. `px a expert edit DBA --project alpha --about "Indexes and plans."`, then step 2 again.
4. `sync ra a b`, `px b expert show DBA --project alpha`.
5. `px a expert edit DBA --project alpha --rm-project beta`, then `px a expert add DBA --project beta --about "Beta only." --persona "PERSONA-B"`. `px a expert list --all`.
6. `px a project history --project alpha`, the same for beta. `px b project history --project beta`.
7. `agent a expert edit DBA --project alpha --about "no"`, and with `--git off` instead of `--about`.
8. `px a expert add --help`, `edit --help`, `rm --help`.

Expected:

- 1: exit 0, one line per project. Text R3.3 for alpha, text R2.9 for beta.
- 2: DBA once, one id. `alpha: in git`, `beta: only on this computer`. JSON: two copies with `git` true and false, `state` `in-step`, `by`, `at`. Projects alpha, beta, gamma are offered without a reason. `defaultGit` false. `facts` has `computer` `mac-a` and the five item records name, agent, computer, questions, answers.
- 3: output names alpha and beta, both saved. Both read "Indexes and plans.", instructions still `PERSONA-1`.
- 4: new text and `PERSONA-1`. No beta.
- 5: two experts named DBA with two ids. gamma has none.
- 6: on `a` each change with who and when, the local ones too. On `b` nothing about DBA in beta.
- 7: both exit 10, nothing changed.
- 8: texts R2.9, R3.3, the off text, R3.7 and the text for whole removal stand at the flag that causes them.

### TC2 A local expert leaves nothing in the repo

Covers: R1.7, R2.5, R2.6, R2.8, R2.9, R4.2, R7.3

1. `px a expert add Loc --project alpha --about "ABOUT-LOC" --persona "PERSONA-LOC"`. Note its id. Edit it: `--about "ABOUT-TWO" --reason "REASON-LOC"`, then `--about "ABOUT-THREE"` without a reason. `px a --json project history --project alpha`.
2. `I=$(item a Plan)`, `px a expert assign Loc --item $I`, `sync ra a b`.
3. Look in files, in all branches of the clone and in the remote:
   - `grep -rnE 'ABOUT-|PERSONA-|REASON-LOC' $(root a)/ra --exclude-dir=.git`
   - `git -C $(root a)/ra log -p --all | grep -E 'ABOUT-|PERSONA-|REASON-LOC'`, the same in `$(root a)/ra.git`
   - `git -C $(root a)/ra.git grep -n Loc pernix`
4. `px a expert rm Loc --project alpha`, `sync ra a b`, step 3 again.
5. A real ask with a scripted answer: add "Rig file 3" to the end of `$S/src/crates/pernix-cli/tests/expert_ask.rs`. Run, in `$S/src`: `HOME=$S/home CARGO_HOME=<real cargo home> RUSTUP_HOME=<real rustup home> PATH=<cargo dir>:/usr/bin:/bin:/usr/sbin:/sbin nice -n 15 cargo test --locked -j4 -p pernix-cli --test expert_ask qa_records -- --nocapture`

Expected:

- 1: text R2.9 after the first command. In the history only the edit to "ABOUT-TWO" has a reason.
- 2: text R2.9 again after the assignment.
- 3: the first three searches find nothing. The last finds only `items/<I>/experts.jsonl`: name, agent unit, `computer` `mac-a`. No `project/experts.jsonl` line with this id.
- 4: still nothing. The assignment stays, `px a expert list --item $I` reads "removed from the project".
- 5: test passes. The expert there is local, because git is off by default. Printed lines are only in `consultations.jsonl`, with `QUESTION-1` and `ANSWER-1`. No line has "You are a DBA" or "Schema design".

### TC3 Git on, off and on again

Covers: R3.1-R3.8, R3.10, R3.11, R4.6, R9.7, R12.3

1. `px a expert add Sw --project alpha --about "V1-TEXT" --persona "P1-TEXT"`, edit to `--about "V2-TEXT"`. Assign it to a new item `$I`.
2. `px a expert edit Sw --project alpha --git on`, `sync ra a b`, `lines ra`, `px b expert show Sw --project alpha`.
3. `px a expert edit Sw --project alpha --git off`, then `--about "V3-TEXT"`. `sync ra a b`, `lines ra`.
4. `px a expert show Sw --project alpha`, `px a --json expert list --all`. On `b`: `px b expert list --project alpha`, `px b expert list --item $I`.
5. `px a expert edit Sw --project alpha --git on`, `sync ra a b`, `px b expert show Sw --project alpha`.
6. `px a expert rm Sw --project alpha`. `px a expert list --all`, also `--json`, `px a expert list --item $I`.
7. No valid Pernix name: `px a expert add Nam --project alpha --git on --about "N1" --persona "P"`. `rig stop mac-a; git -C $(root a)/ra config --local pernix.machine "not valid"; rig start mac-a`. Save `lines ra` and `$(root a)/data/settings.json`. `px a expert edit Nam --project alpha --git off`, `px a expert show Nam --project alpha`. The git off again as `px a --json …`. Compare both.
8. `px a repo login ra --login alice --machine mac-a`, the git off of step 7 again.

Expected:

- 2: text R3.3. The repo has `V2-TEXT`, never `V1-TEXT`. `b` shows the expert, same id.
- 3: off text. The newest line of this expert has no text, only an `origin` with `"place":"off"` and `"machine":"mac-a"`. `V3-TEXT` is nowhere in `git -C $(root a)/ra.git log -p --all`.
- 4: `a` has `V3-TEXT`, git off, and says that text is still in the repo of alpha, JSON `textInRepo` true. `b` lists the expert for alpha only as "only on mac-a", without its text. The item row on `b` says the same.
- 5: `b` has `V3-TEXT` and the same id. The item row works again without a new assignment.
- 6: text R3.7, only in this output. No list names the expert or says that its text is in the repo, `--json` neither. The item row reads "removed from the project".
- 7: exit 18. The text names alpha, the git setting `pernix.machine` and the command that sets it, and ends with "Nothing was saved." JSON: code `not-writable`, reason code `computer-name-missing`. Still in git, no expert line added in either place.
- 8: off text with `mac-a`.

### TC4 Add and remove projects

Covers: R4.1-R4.7, R12.3, R12.4, R13.4, R13.6

1. `px a expert add Ops --about "O1-TEXT" --persona "P" --add-project alpha --git alpha=on --add-project beta`. Note id `<X>`. Edit to `--about "O2-TEXT"`.
2. `px a expert edit <X> --add-project gamma --git gamma=on`. `sync rg1 a`, `lines rg1`.
3. `cd $(root a)/ra; px a expert rm Ops; cd $S`.
4. `px a expert edit <X> --git alpha=on`, the same as `px a --json …`.
5. Count `px a project history --project beta` lines. `px a expert edit <X> --add-project beta --rm-project alpha`. Count again.
6. `px a expert edit <X> --rm-project beta --rm-project gamma`.
7. `px a expert edit <X> --add-project alpha --git alpha=on`, then `px a expert show <X> --project alpha`. `cd $S/home`, a folder of no project: `px a expert show <X>`, `px a expert show pe_0000000000`. `cd $S`.
8. `px a expert rm <X> --all-projects`, `px a expert list --all`.
9. `px a expert add None --about x --persona y` in `$S/home`, a folder of no project.

Expected:

- 2: gamma's repo has `O2-TEXT`, never `O1-TEXT`.
- 3: output says alpha only, text R3.7. beta and gamma still have it.
- 4: both exit 10. JSON: code `not-in-project`. The text points to `--add-project alpha`. Still not in alpha.
- 5: exit 0, both count as done, no new line.
- 6: exit 10, points to `pernix expert rm <X> --all-projects`. Nothing changed.
- 7: live in alpha again with `O2-TEXT`, same id. Without a project `show` works too: "For: its projects" and all three projects. The unknown id: exit 16.
- 8: each project named, text of design D10 for whole removal, no unknown project named. Gone from the list.
- 9: exit 2, nothing saved. The text asks for `--project`.

### TC5 A project that can't be written

Covers: R1.4, R2.5, R4.5, R5.1-R5.8, R12.3, R12.5, R12.6, R12.10-R12.13, R14.1, R14.2, R14.4

1. `px a expert add Files --about "F1" --persona "P" --add-project alpha --git alpha=on --add-project beta --git beta=on --add-project gamma`. `px a expert add Note --project beta --about "N1" --persona "P"`.
   The same for Wipe and Known: each in git in alpha and beta, local in gamma, about "W1".
   beta known, but not writable: `deny a rb`, `px a expert edit Known --project alpha --about "K2"`, the same as `px a --json …` with "K3", `px a expert show Known --project alpha`, `px a expert rm <id of Known> --all-projects`, `allow a rb`.
2. `close_repo a rb`: pernixd starts again and can't read beta. `px a expert list --all`, also `--json`.
3. Each alone, the first also as `px a --json …`: `px a expert add New --about x --persona y --add-project alpha --add-project beta`, `px a expert edit Files --project alpha --git beta=off`, the same with `--rm-project beta`. Then `px a expert rm <id of Wipe> --all-projects`.
4. `px a expert edit Files --project alpha --about "F2"`. `px a expert show Files --project alpha`.
5. With the id of Note: `px a expert edit <id> --about "N2"`, then `px a expert edit <id> --name Notes`, the same as `px a --json …`.
6. `px a repo login rb --login alice --machine mac-a`. Repeat `px a expert show Files --project beta` until it shows F2. No other command. `px a expert show <id of Wipe>`.
7. `rig stop mac-a`. In `$(root a)/orca-fixtures/project.list.json` delete the project beta, in `repo.list.json` the repo `rb`. `rig start mac-a`. `px a expert list --all`, edit Note to `--about "N3"`.
8. `rig stop mac-a`, put both files back, `rig start mac-a`. `px a expert show Note --project beta`.
9. Two repos, one without the git off and the removal. For Hold and Gone: `px a expert add <name> --about "<name>-1" --persona "P" --add-project beta --add-project gamma --git gamma=on`. `deny a rg2`, `px a expert edit Hold --project gamma --git off`, `px a expert rm Gone --project gamma`.
10. `rig stop mac-a; allow a rg2; git -C $(root a)/rg1 config --local --unset pernix.user; rig start mac-a`: now `rg1` is the closed one. `px a expert edit Hold --project beta --about "Hold-2"`, the same for Gone with "Gone-2". `px a expert list --all`. `grep -rlE --exclude-dir=.git 'Hold-2|Gone-2' $(root a)/rg2`.
11. `px a repo login rg1 --login alice --machine mac-a`, `sync rg1 a`, `sync rg2 a`. `px a expert list --all`. `git -C $(root a)/rg1.git log -p --all | grep -cE 'Hold-2|Gone-2'`, the same in `rg2.git`.

Expected:

- 1: Known: the edit exits 54, first line `Saved only in some projects.` alpha and gamma saved, beta later with the reason and "Pernix finishes this by itself." With `--json` stdout has only the answer, and the key is on stderr. `show` gives K3 and names beta as behind. The removal exits 54: alpha and gamma removed, beta not removed, with the reason and the key. No sentence that beta can't be read.
- 2: the list ends with `Can't read the experts of:` and beta with its reason. Files is not shown for beta. JSON: `projects` gives beta with reason code `repo-closed`, `unreadable` too.
- 3: the first three exit 18, name beta and that the repo needs a login. JSON: code `not-writable`, reason code `repo-closed`. Nothing saved, alpha has no New. The removal exits 0: alpha and gamma removed, and "Can't read the experts of beta now. If the expert is there, it stays there."
- 4: exit 0, alpha and gamma saved. `show` gives F2. pernixd does not know that beta has Files, so it does not name beta.
- 5: first exit 0, saved. Second and third exit 18, `Nothing was saved.`, the other names can't be read. JSON: code `nothing-saved`, reason code `names-unreadable`. Still "Note".
- 6: beta has F2 with the author and time of the edit in step 4. Wipe is still in beta, in git, and only there.
- 7: Note is listed, beta marked as not here now. The edit is saved. Nothing about other unknown projects.
- 8: Note works in beta, with N3.
- 9: both done, exit 0, 1 of 2 repos.
- 10: both exit 54: beta saved, gamma later, names `rg1`. The list shows gamma as in git, gets the last change later, with the same reason. `grep` finds nothing.
- 11: Hold is only on this computer in gamma, with "Hold-2". Gone is not in gamma, and has "Gone-2" in beta. Both counts 0.

### TC6 A name that is taken

Covers: R8.1-R8.6, R12.3, R12.12, R13.4

1. `px a expert add Cache --project beta --about "C" --persona "P"`. `px a expert add Mongo --about "M" --persona "P" --add-project alpha --git alpha=on --add-project beta`.
2. `px a expert add cache --about x --persona y --add-project alpha --add-project beta`. `px a expert edit Mongo --project alpha --name CACHE`. The first again as `px a --json …`.
3. `sync ra a c`. `px c expert edit Mongo --project alpha --name Cache --about "M2"`. `sync ra a c`. With Mongo's id: `px a expert show <id>`, also `--json`.
4. `px a expert edit <id of the first Cache> --name "Old cache"`. `px a expert show <id of Mongo>`.
5. `px a expert add Twin --project alpha --git on --about "A" --persona "P"`, on `b` the same with `--about "B"`. `sync ra a b`. `px a expert list --project alpha`, `px a expert show Twin --project alpha`, `px a expert edit Twin --project alpha --about "Q"`.
6. While both have the name: `px a expert assign <one id> --item $(item a Plan)`. Then `px a expert edit <one id> --name "Twin two"`, `px a expert show Twin --project alpha`.

Expected:

- 2: all exit 10 and name beta only. JSON: code `name-taken`. Nothing saved, also not in alpha.
- 3: alpha has the name Cache and M2. beta keeps the whole old copy, Mongo and M, with state `name-taken` and the reason.
- 4: beta now has Cache and M2. No other command was needed.
- 5: both listed. `show` by name shows neither, only that there are two, with both ids. The edit by name exits 10 and says to use one of the two ids.
- 6: all exit 0. The expert with this id is assigned. Both experts are there.

### TC7 An edit that did not know of a removal or of git off

Covers: R6.1, R6.2, R6.5-R6.11, R3.10, R4.4

1. On `a` add Rem and Off to alpha with `--git on`, about "old". `sync ra a b c`.
2. `rig ahead mac-b 3600000`: from now on `a` is one hour behind `b`.
3. `px b expert edit Off --project alpha --about "from b"`, `sync ra a b c`, `px a expert edit Off --project alpha --about "from a, later"`, `sync ra a b c`. Show Off on all three.
4. Without a sync in between: `px a expert rm Rem --project alpha`, `px a expert edit Off --project alpha --git off`. Then on `b`: edit Rem to about "REM-UNAWARE", Off to about "OFF-UNAWARE".
5. `sync ra a b c`. On each: `expert list --project alpha`. On `a`: `expert show Off --project alpha`, `project history --project alpha`.
6. `px a expert edit <id of Rem> --add-project alpha --git alpha=on`, `sync ra a b c`, show Rem on `c`.

Expected:

- 3: "from a, later" on all three, although `a`'s clock is behind.
- 5: Rem on none. Off lives only on `a`, git off, with "OFF-UNAWARE". `b` and `c` list it only as "only on mac-a". `a` says that text is in the repo of alpha, and `lines ra` has "OFF-UNAWARE". History shows both edits by `b`.
- 6: Rem lives on `c` with "REM-UNAWARE", the newest text.

### TC8 Two computers switch git off without knowing of each other

Covers: R3.4, R6.8, R9.7, R9.9

1. `px a expert add Both --project alpha --git on --about "T1" --persona "P"`. `I=$(item a Plan)`, assign Both to it. `sync ra a b c`.
2. `px a expert edit Both --project alpha --git off`. `rig ahead mac-b 1000`. `px b expert edit Both --project alpha --git off`. `sync ra a b c`.
3. Show Both on `a` and `b`. On `c`: `expert list --project alpha`, `expert list --item $I`.
4. `px a expert edit Both --project alpha --about "ONLY-A"`. `sync ra a b c`. Show it on `b`.

Expected:

- 2: off text on `a` with `mac-a`, on `b` with `mac-b`.
- 3: a local copy with T1 on both. `c` lists it only as "only on" one of the two computers, its item row names the same one (known limit L5).
- 4: `b` still has T1. `lines ra` has no "ONLY-A".

### TC9 In git for one project, local for another

Covers: R7.1-R7.5, R7.7, R5.5, R5.6

1. `px a expert add Mix --about "M1" --persona "P" --add-project alpha --git alpha=on --add-project beta`. `sync ra a b`.
2. `px b expert edit Mix --project alpha --about "M2 from b"`, `sync ra a b`, `sync rb a b`. `px a expert show Mix --project beta`.
3. `git -C $(root a)/rb.git log -p --all | grep -c Mix`, the same in `$(root a)/rb`.
4. `px a expert edit Mix --project beta --about "M3 from a"`, `sync ra a b`, `px b expert show Mix --project alpha`.
5. With its id: `px b expert edit <id> --add-project beta --git beta=on`, `sync rb a b`. `px a expert list --all`.

Expected:

- 2: beta on `a` has "M2 from b", with `b`'s edit time, in step.
- 3: both 0.
- 4: "M3 from a".
- 5: Mix once, beta in git on `a` too, "M3 from a".

### TC10 A save that reaches only some projects, a stop, the same key again

Covers: R2.5, R2.7, R3.4, R3.9, R5.1, R5.4, R12.3, R12.5-R12.11, R12.13

1. `chmod 500 $(root a)/data`. Now local copies can't be saved.
2. `px a expert add Part --about "PART-1" --persona "P" --add-project alpha --git alpha=on --add-project beta`. Note the printed key.
3. `rig stop mac-a`, `chmod 700 $(root a)/data`, `rig start mac-a`. `px a expert list --all`.
4. The command of step 2 with `px a --key <key> …`, twice. `sync ra a`, `lines ra | grep -c PART-1`, `px a expert list --all`.
5. `chmod 500 $(root a)/data`, `px a expert edit Part --project alpha --git off`, `chmod 700 $(root a)/data`. `px a expert show Part --project alpha`. Then the same command with the printed key.
6. Text in only one of two repos, then git off: `close_repo a rg2`. `px a expert add Two --project gamma --git on --about "TWO-1" --persona "P"`. `px a expert edit Two --project gamma --git off --about "TWO-2"`, then the same without `--about`. `px a repo login rg2 --login alice --machine mac-a`, `sync rg1 a`, `sync rg2 a`. `git -C $(root a)/rg2.git log -p --all | grep -c TWO-`.
7. An edit with a git off that fails: `px a expert add Edi --about "EDI-1" --persona "P" --add-project alpha --git alpha=on --add-project beta --add-project gamma --git gamma=on`. `deny a ra`, `px a expert edit Edi --project alpha --git alpha=off --about "EDI-2"`, the same with `px a --json --key <key> …`, `allow a ra`. Search: `grep -rl --exclude-dir=.git EDI-2 $(root a)/{ra,rg1,rg2} $(root a)/data/settings.json`. The command with the key again, search again, `px a expert show Edi --project alpha`.
8. An edit with a removal that reaches one of two repos: `deny a rg2`, `px a expert edit Edi --project alpha --rm-project gamma --about "EDI-3"`, `allow a rg2`. Search for EDI-3. The command with the printed key, search again, `px a expert show Edi --project alpha`.
9. The person decides otherwise: `px a expert edit Edi --project alpha --add-project gamma --git gamma=on`. `deny a rg2`, `px a expert edit Edi --project alpha --git gamma=off --about "EDI-4"`, `allow a rg2`. `px a expert edit Edi --project alpha --git gamma=on`. Now the `EDI-4` command with its printed key and `--json`. Search for EDI-4, `px a expert show Edi --project alpha`.
10. `rig stop mac-a`, `rig start mac-a`, `px a expert list --all`.

Expected:

- 2: exit 54, first line `Saved only in some projects.` alpha saved, beta failed with the reason about `settings.json`, the key, and to run the command again with it. In every step the key is on stderr.
- 3: Part in alpha only.
- 4: both exit 0, beta has it. One expert, one line in the repo.
- 5: exit 18, `Nothing was saved.`, alpha with the reason about `settings.json`, and the key. Still in git. After the retry it is local.
- 6: with the edit: exit 18, `not-writable`, names gamma and that `rg2` needs a login, nothing saved. Without it: exit 0. Count is 0, no text followed into the second repo.
- 7: exit 18, `Nothing was saved.` alpha has its own reason, beta and gamma wait until git is off in alpha. JSON: code `nothing-saved`, reason codes `write-failed` and twice `place-first`. The first search finds nothing. After the retry: exit 0, alpha is local, all three have EDI-2. The search finds `rg1`, `rg2` and `settings.json`, never `ra`.
- 8: exit 54, first line `Saved only in part. The edit was not saved.` gamma: removed in 1 of 2 repos, with the reason. alpha and beta wait until the expert is removed from gamma. The first search finds nothing. After the retry: exit 0, not in gamma, alpha and beta have EDI-3. The search finds only `settings.json`.
- 9: the edit exits 54 as in 8. The old command exits 10, the text says that the key was already used. The JSON error body names `idempotency-conflict`. EDI-4 is nowhere, all projects have EDI-3, gamma is in git.
- 10: all local copies are there, with their text.

### TC11 Experts of today after the update, beside a computer on v0.0.31

Covers: R10.1-R10.9, R11.1-R11.6, R3.7

Setup:

- `mkdir -p $S/old; git -C $W archive v0.0.31 | tar -x -C $S/old`. Copy `qa_host.rs` in. Build the four parts of "Build" step 4 in `$S/old` with `CARGO_TARGET_DIR=$S/old-target`, without `PERNIX_WEB`.
- New `bash`: set `S`, `. $S/rig.sh`, `OLD=$S/old-target/debug`, `up 1 $OLD`. `a`, `b`, `c` are now v0.0.31.

1. On old `a`:
   - `project ruling add --project alpha --quote "Keep it small."`
   - `expert add DBA --project alpha …` with about "Alpha", the same name with `--project beta` and about "Beta". `expert add Zed --project alpha …`.
   - `expert add Glo --global …` with about "G1", `expert add Glo2 --global …`.
   - `I=$(item a Plan)`, assign DBA and Glo to it. `sync ra a b`, `sync rb a b`.
2. `rig ahead mac-b 1000`. `px a expert rm Zed --project alpha`, `px b expert edit Zed --project alpha --about "Z2"`. `sync ra a b`. `px a expert list --project alpha`.
3. The update: `up 2 $NEW $(root a)`: `d`, `e`, `f` are new builds on the same remotes. `rig stop mac-d; cp $(root a)/data/settings.json $(root d)/data/; rig start mac-d`. `sync ra a b d e`, `sync rb a b d e`.
4. `px d expert list --all`, `px d expert list --item $I`.
5. `px d expert add New --global --about x --persona y`, also as `px d --json …`. `px d expert edit Glo2 --global --about "G2b"`, `px d expert show Glo2 --global`.
6. `chmod 500 $(root d)/data`, `px d expert edit Glo --global --about "G1b" --add-project alpha --git alpha=on --add-project beta`, `chmod 700 $(root d)/data`. `px d expert list --all`. The same edit with the printed key. `px d expert list --all`, `px d expert list --item $I`.
7. `px d expert copy Glo2 --project beta`, `px d expert list --all`.
8. `px d expert add Ops --about "O1" --persona "P" --add-project alpha --git alpha=on --add-project beta`. `sync ra a b d e`. On old `a`: `expert list --project alpha`, `expert list --project beta`, then `expert edit Ops --project alpha --about "O2 old"`. `sync ra a b d e`. `px d expert show Ops --project beta`.
9. `px a expert rm Ops --project alpha`, `px d expert edit DBA --project alpha --git off`. `sync ra a b d e`. `px d expert list --all`, `px a expert list --project alpha`.
10. `px a project rulings --project alpha`, `px a system`, the same on `d`.
11. Back to the old version: `rig stop mac-d; rig stop mac-a; cp $(root d)/data/settings.json $(root a)/data/; rig start mac-a`. `px a expert add Later --global --about x --persona y`. `rig stop mac-a; cp $(root a)/data/settings.json $(root d)/data/; rig start mac-d`. `px d expert list --all`.
12. In `$S/src`: `nice -n 15 cargo test --locked -j4 -p pernix-store --test project` with the env of TC2 step 5 and `CARGO_TARGET_DIR=$S/target`. End with `down 2; down 1`.

Expected:

- 2: old `a` shows Zed with Z2. That is today's behaviour.
- 4: no step was needed. Two experts DBA with two ids, both in git. Glo and Glo2 still global. Zed is not in alpha. Both item rows work.
- 5: both exit 10, point to `--add-project`. JSON: code `no-new-global`. Edit and show work as before.
- 6: first exit 54: alpha added but "Not finished", beta not saved, both with the reason about `settings.json`. Glo is still global, and in alpha. After the retry exit 0: Glo in alpha in git and beta local, same id, "G1b", no longer global, the D10 text about projects not chosen. The item row still works.
- 7: a second expert Glo2 with its own id, in git in beta, text R3.3. The global one stays.
- 8: old `a` shows Ops as a normal expert of alpha and does not show it for beta. The local copy on `d` gets "O2 old".
- 9: Ops is gone from alpha and still local in beta on `d`. DBA is local on `d` and gone on old `a`.
- 10: the ruling is there on both, nothing is unreadable.
- 11: all local copies of `d` are there again, unchanged.
- 12: passes. It reads the stored lines of `fixtures/expert-places.jsonl` with the fixed key list of v0.0.31. Check that the output of `lines ra` in this case has no key that list lacks.

### TC12 Today's web screens keep working

Covers: R2.3, R3.8, R9.1, R10.8, R13.5, R14.7

Playwright script in `$S`, headless Chromium of the repo, 1440 px. Sign in with the URL that `px a open --no-browser` prints, as `web/e2e-daemon/test.ts` does. Look at each capture.

1. Settings, Experts, project alpha: New expert "Web", all fields by hand, Create. `px a expert show Web --project alpha`.
2. Page open, no reload: `px a expert add Cli --about "C" --persona "P" --add-project alpha --add-project beta`, then `px a expert edit Cli --project beta --about "C2"`.
3. `close_repo a rb`, reload, edit "Cli" for alpha to the name "Cli two". `px a expert show Cli --project beta`.
4. `px a expert edit Web --project alpha --git off`, then `--git on`. Open the project page of alpha, History.
5. Choose "All projects on this computer", create "Glob".
6. `px a expert assign "Cli two" --item $(item a Plan)`, `sync ra a b`. Open this item on `b`.

Expected:

- 1: in git.
- 2: "Cli" appears in alpha, then its text changes, without a reload.
- 3: the message names beta as not done. beta still has the old name.
- 4: "Stopped saving expert Web in git", then "Added expert Web to git". No line says that something was deleted.
- 5: accepted.
- 6: row "Only on mac-a".

Layout is as before in every capture. New screens belong to it_56b7d99f8d.

### TC13 An assigned expert on another computer

Covers: R9.1-R9.3, R9.6-R9.9, R3.2, R4.3

1. `px a expert add Far --project alpha --about "F" --persona "P"`. `I=$(item a Plan)`, assign Far to it. `sync ra a b`.
2. `px b expert list --item $I`, also `--json`. `(cd $(root b)/ra; agent b expert ask Far --item $I "Which index?")`. `ls $(root b)/bin/`.
3. `px a expert edit Far --project alpha --add-project beta --git beta=on`, `sync rb a b`. `px b expert list --project beta`, `px b expert list --item $I`.
4. `px a expert edit Far --project alpha --git on`, `sync ra a b`, `px b expert list --item $I`.
5. `px a expert edit Far --project alpha --git off`, `sync ra a b`, `px b expert list --item $I`.
6. `px a expert edit Far --project alpha --git on`, `px a expert rm Far --project alpha`, `sync ra a b`, `px b expert list --item $I`.

Expected:

- 2: "only on mac-a". The ask exits 10. It names mac-a and the command that switches git on for alpha there (design D8). No `fake-orca.log` in the folder: nothing was started.
- 3: `b` has Far in beta. The item row is still "only on mac-a".
- 4: the row works on `b`, no new assignment.
- 5: "only on mac-a".
- 6: "removed from the project".

## Left to automated tests

| Criteria | Why no case | Test (design, "Tests") |
| --- | --- | --- |
| R6.3, R6.4, every order and equal times of R6 and R7.7 | needs many orders of the same lines | `crates/pernix-rules/tests/project.rs` |
| R2.7 damaged entry | needs a broken `settings.json` entry and the log | `crates/pernix-engine/tests/settings.rs` |
| R12.9 a stop between the local save and the repo line of a git off | can't be hit by hand without timing. TC10 stops after a half-done save. The same for a stop between a git off and the edit of one save | `crates/pernix-engine/tests/project.rs`, write denied at each step, reopen |
| R7.6 an arriving edit that can't be saved locally | needs a denied write during a fetch | `crates/pernix-engine/tests/project.rs` |
| R2.5 text held back while a repo's data is damaged. TC5 has the closed repo | needs a broken line and hand-made lines | `crates/pernix-engine/tests/project.rs`, `text_stays_out_of_git_while_a_repo_cannot_be_read` |
| R12.4 a place choice while text is held back | many orders of closing and adding again | same file, `removal_in_one_repo_keeps_text_out_of_the_other` |
| R9.4 start prompts, R9.5 old chats from another computer | needs scripted starts and chats on two computers | `crates/pernix-daemon/tests/item_experts.rs` |
| R10.5 going on with a chat after the move | needs a scripted chat | `crates/pernix-daemon/tests/project.rs` |
| R2.8, R14 instructions hidden from other agents in every answer | one read as human and as agent | `crates/pernix-daemon/tests/project.rs` |
| R14.3 every combination of codes | one table of saves | `crates/pernix-daemon/tests/project.rs` |
| R11.7 | known limit, nothing to check | - |

## Rig files

Tried on the branch at 52faedd28 with these files: the commands of TC1 to TC11 and TC13. TC12 only over CLI and HTTP, without a browser. Not tried, because the code follows after 52faedd28: the `--json` body of a refused save, `assign` by id in TC6 step 6, TC7 step 6, and in TC5 step 3 the sentence about beta. They use `crates/pernix-daemon/tests/support/mod.rs` and `world.rs`, as `crates/pernix-daemon/examples/web_host.rs` does.

### Rig file 1: `qa_host.rs`

```rust
//! QA rig: three computers in one process over shared scratch remotes. Never committed.
#[path = "../tests/support/mod.rs"]
mod support;

use std::io::BufRead;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;
use support::world::{RepoRow, fixture, orca_world};
use support::{Daemon, SeqEntropy, outside_peer};

fn main() {
    // Optional argument: the scratch root of another rig's first computer; its remotes are shared.
    let shared = std::env::args().nth(1).map(PathBuf::from);
    let names = if shared.is_some() { ["mac-d", "mac-e", "mac-f"] } else { ["mac-a", "mac-b", "mac-c"] };
    let plan: [(&str, &[(&str, &[&str])]); 3] = [
        (names[0], &[("alpha", &["ra"]), ("beta", &["rb"]), ("gamma", &["rg1", "rg2"])]),
        (names[1], &[("alpha", &["ra"]), ("beta", &["rb"])]),
        (names[2], &[("alpha", &["ra"])]),
    ];
    let mut all: Vec<(&str, Daemon)> = Vec::new();
    let mut bares: Vec<(&str, PathBuf)> = Vec::new();
    for r in ["ra", "rb", "rg1", "rg2"] {
        bares.extend(shared.iter().map(|s| (r, s.join(format!("{r}.git")))));
    }
    let first = if shared.is_some() { 101 } else { 1 };
    for (seed, (name, projects)) in (first..).zip(plan) {
        let mut d = Daemon::new(name);
        d.web = &pernix_api::web::EMBEDDED;
        d.procs = Some(outside_peer());
        d.entropy = Arc::new(SeqEntropy::new(seed * 1_000_003u64));
        let mut clones: Vec<(&str, PathBuf)> = Vec::new();
        for r in projects.iter().flat_map(|(_, rs)| rs.iter()) {
            let known = bares.iter().find(|(n, _)| n == r).map(|(_, p)| p.clone());
            let dir = match known {
                None => {
                    let bare = d.scratch.bare(&format!("{r}.git"));
                    bares.push((r, bare.clone()));
                    d.scratch.clone(&bare, r)
                }
                Some(bare) => {
                    let dir = d.scratch.root.join(r);
                    let (from, to) = (bare.to_str().unwrap(), dir.to_str().unwrap());
                    d.scratch.ok(&d.scratch.root, &["clone", "-q", from, to]);
                    dir
                }
            };
            for (k, v) in [
                ("user.name", "alice"),
                ("user.email", "alice@example.invalid"),
                ("pernix.user", "alice"),
                ("pernix.machine", name),
                ("pernix.push", "true"),
            ] {
                d.scratch.ok(&dir, &["config", "--local", k, v]);
            }
            clones.push((r, dir));
        }
        let rows: Vec<RepoRow<'_>> = clones
            .iter()
            .map(|(id, path)| RepoRow { id, path, kind: "git" })
            .collect();
        orca_world(&d, &["a1"], &rows);
        let mut p = fixture("project.list.json");
        let template = p["projects"][0].clone();
        let list: Vec<_> = projects
            .iter()
            .map(|(key, repos)| {
                let mut x = template.clone();
                x["id"] = json!(format!("id-{key}"));
                x["displayName"] = json!(key);
                x["sourceRepoIds"] = json!(repos);
                x
            })
            .collect();
        p["projects"] = json!(list);
        std::fs::write(d.fixtures.join("project.list.json"), p.to_string()).unwrap();
        let ui = d.start().ui_addr;
        println!("{}", json!({"computer": name, "ui": format!("http://{ui}"), "root": d.scratch.root}));
        all.push((name, d));
    }
    // `stop <computer>`, `start <computer>`, `ahead <computer> <ms>`, `tick` (all clocks +1 min), `quit`.
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let w: Vec<&str> = line.split_whitespace().collect();
        if line == "quit" {
            break;
        }
        if line == "tick" {
            all.iter().for_each(|(_, d)| d.clock.advance(60_000));
            println!("ok tick");
            continue;
        }
        let Some((name, d)) = all.iter_mut().find(|(n, _)| Some(n) == w.get(1)) else {
            println!("unknown: {line}");
            continue;
        };
        match w[0] {
            "stop" => d.stop(),
            "start" => {
                let ui = format!("http://{}", d.start().ui_addr);
                println!("{}", json!({"computer": name, "ui": ui, "root": d.scratch.root}));
            }
            "ahead" => d.clock.advance(w[2].parse().unwrap()),
            _ => println!("unknown: {line}"),
        }
        println!("ok {line}");
    }
}
```

### Rig file 2: `rig.sh`

```bash
# bash. S = scratch dir. OLD = target/debug of the v0.0.31 build, TC11 only.
NEW=$S/target/debug
CLEAN="env -i HOME=$S/home PATH=/usr/bin:/bin:/usr/sbin:/sbin"
up() { local n=$1 bin=$2; shift 2; rm -f $S/in$n; mkfifo $S/in$n; : > $S/host$n.log
  $CLEAN $bin/examples/qa_host "$@" <> $S/in$n > $S/host$n.log 2> $S/host$n.err &
  until [ $(grep -c '"root"' $S/host$n.log) -ge 3 ]; do :; done; }
down() { echo quit > $S/in$1; rm -f $S/in$1; }
send() { local n=$1 k; shift; k=$(grep -c "^ok $*$" $S/host$n.log); echo "$*" > $S/in$n
  until [ $(grep -c "^ok $*$" $S/host$n.log) -gt $k ]; do :; done; }
rig() { case "$*" in tick) send 1 tick; if [ -p $S/in2 ]; then send 2 tick; fi;; *mac-[abc]*) send 1 "$@";; *) send 2 "$@";; esac; }
root() { cat $S/host*.log | grep "\"mac-$1\"" | tail -1 | sed 's/.*"root":"\([^"]*\)".*/\1/'; }
bin() { case $1 in a|b|c) echo ${OLD:-$NEW};; *) echo $NEW;; esac; }
px() { local c=$1; shift; $CLEAN $(bin $c)/pernix --data-dir "$(root $c)/data" "$@"; }
agent() { local c=$1; shift; $CLEAN ORCA_TERMINAL_HANDLE=term_00000000-0000-4000-8000-0000000000a1 ORCA_PANE_KEY=tab-a1:leaf-a1 \
  ORCA_WORKTREE_ID=wt-a1 PERNIX_AGENT=claude PERNIX_MODEL=opus $(bin $c)/pernix --data-dir "$(root $c)/data" "$@"; }
tip() { git -C "$1" rev-parse -q --verify refs/heads/pernix; }
sync() { local r=$1 same=0 i c t ok; shift; for i in $(seq 200); do rig tick
    for c in "$@"; do px $c repo sync $r > /dev/null; done
    ok=1; t=$(tip $(root a)/$r.git); for c in "$@"; do [ -n "$t" ] && [ "$(tip $(root $c)/$r)" = "$t" ] || ok=0; done
    if [ $ok = 1 ]; then same=$((same+1)); else same=0; fi; [ $same = 5 ] && return 0
  done; echo "NOT synced: $r"; return 1; }
item() { px $1 item create --type spike --title "$2" --project alpha --repo ra | head -1; }
lines() { git -C $(root a)/$1.git show pernix:alice/project/experts.jsonl; }
deny() { chmod 000 "$(root $1)/$2"; }
allow() { chmod 700 "$(root $1)/$2"; }
close_repo() { rig stop mac-$1; git -C $(root $1)/$2 config --local --unset pernix.user; rig start mac-$1; }
```

### Rig file 3: end of `expert_ask.rs`

```rust
/// QA: what one answered ask leaves in the item's repo. Prints it.
#[test]
fn qa_records_of_an_ask() {
    let mut w = world("qa-records");
    w.script(&turn(
        &w,
        &[ps("working", SENT + 5, ""), ps("done", SENT + 900, "ANSWER-1")],
        &[list(true)],
    ));
    let o = w.ask(&[], "QUESTION-1");
    assert_eq!(code(&o), Some(0), "{}", dump(&o));
    w.d.stop();
    let found = Command::new("/usr/bin/grep")
        .args(["-rnE", "--exclude-dir=.git", "You are a DBA|Schema design|QUESTION-1|ANSWER-1"])
        .arg(&w.main)
        .output()
        .expect("grep");
    println!("{}", text(&found.stdout));
}
```

## Changelog

- 2026-12-29: first draft.
- 2026-12-29: fits the revised requirements and design: "yes to both" of th_938354be7d, exact git off text, no valid Pernix name (TC3), text held back while a repo is closed (TC5), `nothing-saved` and an edit that waits for a git off or a removal (TC10), rig helpers `deny` and `allow`.
- 2026-12-30: fitted to the build after a run on the rig: JSON body of refusals, `computer-name-missing` (TC3), experts of other computers listed as "only on" (TC3, TC7, TC8), `show` by id without a project and unknown id (TC4), projects that are known but not writable or never read (TC5), two experts of one name and `assign` by id (TC6), name in TC12.
