# pernix-coordinator: closeout

Read in full at `## Closeout` step 7 on a `fail:case` run, a `ReviewNotOnHead` refusal, or a reviewer or QA runner gone before its record or move.

## Step 7, rarer cases

- Item still in QA after a `fail:case` run (the `test-cases` doc is back to `changes-requested`) -> a new version via a new case author (findings verbatim), `pernix doc upload <id> test-cases <path>`, `pernix doc submit <id> test-cases`; once approved, a new QA runner as in step 6.
- Exit 10 `ReviewNotOnHead`: a push came after that round, start a reviewer for the open round (step 5). A reviewer gone without recording -> a new reviewer. Out of Code Review you run only that move, and out of QA only this one: the QA runner gone before its move, every case passed or waived -> `pernix item move <id> --to pr --pr <n>` yourself; refused -> ask the foreman, naming the PR number `<n>`, who moves it to PR.
