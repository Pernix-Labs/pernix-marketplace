# Journal: 2026-11-28-manuals-on-board
run: run_99f78e343847

- 2026-11-28T10:43:15Z run-created — run_99f78e343847
- 2026-11-28T10:43:15Z supervised — task task_340e202815a8 dispatch ctx_9bbb41fe1dc5
- 2026-11-28T10:53:55Z gate — ask gate_9b836c4234bd on task_5dc58b68e14f (status completed): requirements R1-R18, duty map D1-D19, open Q1-Q7
- 2026-11-28T10:54:56Z gate — requirements approve (foreman msg_164db3759472: Q1 O2, Q2 foreman one-off Rust prompt fix and M2 merges after it, Q3 O1 interim foreman.md, Q4 drop, Q5 C starts CR/QA, Q6 deps then oldest createdAt; Q7 to human thread)
- 2026-11-28T10:55:15Z thread-open — th_eca0a652d6 blocks phase:closeout gates gate_3aaec07ea5c4 "2026-11-28-manuals-on-board: when may the foreman merge a PR?"
- 2026-11-28T11:07:49Z note — requirements.md amendment by A (Q1-Q6 rulings recorded, no requirement changed) checked and kept; design revision 1 requested (QD1 -> run-current/run-list)
- 2026-11-28T11:09:17Z gate — ask gate_0dd7e9b7b94e on task_4e9eff2f0524 (status completed): design DD1-DD16, duty placement table, test table, MT-MAN outline; revision 1 done
- 2026-11-28T11:10:03Z gate — design approve (foreman msg_392885754384) with conditions: FOREMAN answer mail carries msg_id and question subject, C resume reads check and inbox history, test row; run lookup with two matches takes first in list order and sends foreman one status line, in duty table; Q7 ships O2 until human answers; start-prompt one-off merges first, skill name must match
- 2026-11-28T11:16:49Z gate — ask gate_f30e06ed1e1f on task_80bb3f2478d3 (status completed): tasks 1-6, validate-dag OK, design AM1/AM2 amendment
- 2026-11-28T11:17:12Z gate — tasks approve (foreman msg_e1a03d888297): foreman two-match takes first, writes foreman.md, says so in its greeting (passed to task 1 at dispatch); task 6 has no skip note: one-off and main merged before its gate, else ask foreman; assisted review (max 2 rounds) before evidence, ask 'evidence slot?' first
- 2026-11-28T11:17:14Z dag-materialized — 6 created, 0 replaced, 0 orphaned, 0 unchanged (map: .claude/orca-spec/runs/run_99f78e343847/dag-map.json)
