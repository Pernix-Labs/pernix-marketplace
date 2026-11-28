# Registry (synthetic fixture)

foreman run: 2026-01-20 fixture-run

<!-- rows are synthetic;
     one comment spans two lines -->

| repo | worktree | task | plan | status |
|---|---|---|---|---|
| alpha | spec-done-spec | task_1001 | P1 | done #11 |
| alpha | spec-active | task_1002 | P3 | dispatched |
| alpha | fix-a | task_1003 | — | done |
| alpha | fix-b | task_1004 | P7 | done #12 |
| alpha | fix-b-2 | task_1005 | P7 | superseded by fix-c |
| alpha | fix-c | task_1006 | one-off | superseded by nowhere |
| alpha | fix-d | task_1007 | — | lost in restart |
| alpha | fix-e | task_1008 | — | paused |
| alpha | fix-f | task_1009 | — | dispatched |
| beta | spec-beta-spec | task_1010 | P4 | done #13 |
| alpha | spec-dup | task_1011 | — | done #14 |
| alpha | broken | row |
| alpha | draft-only | task_1012 | — | lost in restart |
| alpha | spec-live | task_1013 | P8 | dispatched |
