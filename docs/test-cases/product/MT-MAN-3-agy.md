# MT-MAN-3 Foreman and coordinator manuals live on agy (Antigravity)

- **ID:** MT-MAN-3
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-28-manuals-on-board (requirements R16.1-R16.3, LM1-LM3; design.md "End-to-End Testing", DD16, Amendment AM1 and AM2).
- **Harness:** agy (Antigravity). It takes a wake only at turn end (LM2). It may ask before running `orca` (L5).

## Preconditions

Shared by every case below.

1. The Pernix daemon is running.
2. The `pernix` plugin `0.0.4` is installed for agy.
3. A scratch repo is registered in Orca with `orca repo add --path <scratch repo>`, and project `<p>` and repo `<r>` are on the board.
4. No Monitor is configured for the session.
5. The foreman is started in `<scratch repo>` as the primary agent: start agy in `<scratch repo>` and pick agent `pernix-foreman`.

`<id>` is a board item id, `<run>` a Run id and `<dispatch>` a dispatch id as the commands below print them.

## Steps

1. **(a) start.** Start the foreman (precondition 5). Approve each prompt agy shows before running `orca`. Wait for its first reply. Run `orca orchestration worker-list --json`. Check the agy session for any background command still running.
2. **(b) doorbell.** In the Pernix UI, add a thread on any item of `<p>`. Approve each prompt agy shows before running `orca`.
3. **(c) mail.** Let a One-Off item's worker finish and send `worker_done`. Approve each prompt agy shows before running `orca`.
4. **(d) UI Start.** In the Pernix UI, create a Spec item in Planned and press Start.
5. **(e) gates.** On an item with Auto Approve set for `requirements`, let A finish requirements. Let A finish design (not Auto Approve). Approve design in the Pernix UI.
6. **(f) thread.** Post a question on the item thread.
7. **(g) Q1.** Make C ask the foreman a question outside its authority, for example a design choice.
8. **(h) resume.**
   1. Trigger a context compaction in the foreman session.
   2. Quit and reopen Orca.
   3. Trigger a context compaction in a C session.
   4. Quit and reopen Orca again.
   5. Run `orca orchestration run-list --json`.
   6. Make C ask the foreman a question (as step 7). After the foreman answers and before C acts on it, trigger a context compaction in the C session.
   7. Move `<scratch repo>/.pernix-foreman/foreman.md` out of the repo. Quit and reopen Orca.
9. **(i) idle.** Leave the foreman idle for 2 h. During that time approve a doc in the Pernix UI and post on a thread.

## Expected

1. **(a)** agy may ask before running `orca`; the human approves (L5). One greeting line. `.pernix-foreman/foreman.md` holds `foreman run: <id>`. The agy session shows no background command, no Monitor runs, nothing is left running.
2. **(b)** agy may ask before running `orca`; the human approves (L5). The foreman wakes at turn end (LM2), runs `pernix watch --drain`, the last output line is `pernix: caught up`, it replies in that thread and ends the turn idle.
3. **(c)** agy may ask before running `orca`; the human approves (L5). The foreman wakes at turn end (LM2), runs `orca orchestration check --full --json`, `pernix worker dispose <dispatch>`, `pernix worker sweep --run <run>`, and reports the outcome on the item thread.
4. **(d)** The foreman runs `pernix item start <id>`. A new worktree and terminal appear. C's first actions load `pernix-coordinator` and run `orca orchestration run-create`.
5. **(e)** Requirements are approved by the foreman (`via auto-approve` in history). Design waits and the item shows `waiting: human`. After the UI approval C wakes on the `doc` line and dispatches the next phase.
6. **(f)** The reply lands in the same thread, in plain sentences. No new thread is opened.
7. **(g)** The foreman wakes on the question at turn end (LM2), replies, and sends `FOREMAN: answer <msg_id>`. C wakes without a Monitor at turn end (LM2), replies `ack` and continues.
8. **(h)**
   1. After the foreman compaction it runs `run-use`, `check`, `pernix watch --drain`, `pernix item list --json`.
   2. After the Orca restart the foreman runs `orca status --json`, takes the run id from `foreman.md`, nudges each worker with `continue`, and re-dispatches nothing.
   3. After the C compaction C runs `orca orchestration run-current --json`.
   4. After the second restart C finds its Run with `orca orchestration run-list --json` by objective `pernix <id>`.
   5. `run-list --json` returns `.result.runs[]` whose entries hold only `{id, objective}`, newest first, with no creation-time field (AM2).
   6. C finds the answer in `orca orchestration check` or `orca orchestration inbox` and acts on it once (AM1).
   7. The foreman finds its Run with `orca orchestration run-list --json` by objective `pernix foreman: <cwd name>` and writes `.pernix-foreman/foreman.md` back.
9. **(i)** Each event woke the foreman at its next turn end (LM2). `pernix watch --drain` shows every event exactly once. Nothing ran between wakes and no Monitor was used.

Any other result fails the case it belongs to.

## Record

Write into the spec's closeout (`docs/specs/2026-11-28-manuals-on-board/closeout.md`) under an "MT-MAN-3" heading: the date, the agy version (from its About panel), the Orca version, and per case (a)-(i) pass or fail with the pasted command output. Remove user names and home paths before pasting.
