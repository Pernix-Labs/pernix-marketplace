# Journal: 2026-11-23-item-form
run: run_429403ace442

- 2026-11-23T07:24:58Z run-created — run_429403ace442
- 2026-11-23T07:24:58Z supervised — task task_c5f43977035b dispatch ctx_7dae7e0f5215
- 2026-11-23T07:31:49Z gate — ask gate_0116436cd1c3 on task_91049f961d39 (status completed): approve requirements.md?
- 2026-11-23T07:32:22Z gate — requirements.md approve (foreman, ask msg_bd57253f9db4): Q1-Q6 all O1; Q2 locks and Q3 deps/skips on CreateItem go to api-gaps; Q4 reason field is a deviation; NG1, D4 deviations deferred to W3/W4 listed in verdict ask; R6 partial save names saved and unsaved fields, retry sends only unsaved; budget per-chunk numbers before design gate, overflow -> ask with numbers and options
- 2026-11-23T07:38:08Z note — budget: A measured total cannot hold (est 63800-64600 B vs 57344); asked foreman O1-O4 (no gate: design worker live), worker question msg_c739df4b28c6 waits
- 2026-11-23T07:38:37Z decision — budget (foreman, ask msg_5b5e08f4316a): O3 with conditions: entry <=40960 hard cap; per-lazy-chunk caps enforced (form <=12288 incl CSS, item page measured+1024, move-to/dialogs measured+512, uncapped new lazy chunk fails); per-route entry+chunks <=53248; total printed not capped; no trimming; budget amendment first in verdict ask
- 2026-11-23T07:40:52Z note — design review: 1 objection (DS9 title text inferred from client value) sent to A as task_7b7d2bbaa4c9
- 2026-11-23T07:41:33Z gate — ask gate_ddd397498ea9 on task_a9a736fc181b (status completed): approve design.md?
- 2026-11-23T07:42:08Z gate — design.md approve (foreman, ask msg_1caa5f097236) with 3 record-only conditions: DV11 null-project repos never block create (No project group if API accepts, else disabled + daemon reason + link, waiting on API; test all-null system); preview HTML only via item page's sanitised path + inert script/handler test; network-failure-mid-sequence + Retry tests for two-step create and save (no command twice, banner names exactly unsaved). Tasks small and disjoint, size-check change first
- 2026-11-23T07:43:47Z note — design conditions C1-C3 folded (task_0cd8193257f5); C1: null-project repos offered under 'No project', create sends repo id as project (CreateItem.project is non-null string); flagged to foreman with tasks gate; design flipped approved
- 2026-11-23T07:48:10Z gate — ask on task_f5f12a131605 (status completed): approve tasks.md? (also flags C1 repo-id-as-project choice)
- 2026-11-23T07:48:44Z gate — tasks.md approve (foreman, ask msg_051ad0a3117c). C1 ruling: never send repo id as project; null-project repos listed under 'No project' disabled, helper 'This repo has no project yet. Items need a project.' from a text table, only client read RepoRow.project === null; all-null -> create page shows that state with same text instead of empty select; deviation waiting on API (foreman adds to api-gaps); all-null test asserts disabled state
- 2026-11-23T07:50:00Z note — C1 ruling recorded (task_74f300d680ca) in design.md + tasks.md; both flipped approved on foreman ruling msg_051ad0a3117c
