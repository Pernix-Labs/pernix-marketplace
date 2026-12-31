# Closeout

## Later: git on, removal and the newest text (L3, L15)

Not in this spec. For the next item. Both limits are in the limits table of docs/architecture/experts.md (L3, L15).

### L15: git on writes an older text

Steps, found by a random probe (seeds 20020 and 20162 of one-computer runs) and a traced test (`v_c_unknown_newest`):

```text
1. This computer has expert X in gamma as a local copy with the text "private".
2. The repo of gamma is closed.
3. One save renames X to "Auditor", replaces the text with "clean" and adds alpha with git on.
   gamma waits: `later`, names unreadable.
4. The repo of alpha closes. The repo of gamma opens.
5. Git on for gamma answers complete, 2 of 2 repos done.
   Both repos of gamma have only "private".
```

The third way of L15 was run in review round 3 (test `r3_l15_partial_edit`, not in the repo). X has an old text in alpha (git) and gamma. In the first column both repos of gamma are closed, in the second one of them. The first edit replaces name and instructions, and only alpha gets it. Then alpha closes and gamma opens. An edit that names only the description runs next. The first edit answered `complete: true` and did not name gamma, because no line of gamma could be seen.

| | gamma in git | gamma local |
| --- | --- | --- |
| Second edit, description only | The new description with the OLD name and instructions, to both repos of gamma. `complete: true`, gamma `edited`, 2 of 2 | The same, to this computer's store only. `complete: true`, gamma `edited`, 0 of 0 |
| When alpha opens | alpha gets the old name and instructions too | The same: the old text goes from the local copy into the repo of alpha |

Nothing warns at any point. The newer text stays only in the line and the history of alpha, and no copy uses it. pernixd fills the fields the edit does not name from the newest text it can see, which here is the older copy of gamma. Sending only the changed fields (R12.2) does not change this case.

Idea for the fix, all three ways: keep a local note of the newest version when a copy stays behind. Refuse git on, an add with git on and such an edit while that text cannot be seen.

### L3: a removal or git off with an edit, then a second computer

Steps: one save removes X from beta, or switches git off there, and edits it, while alpha is in git. If the person's other computer gets alpha before beta, it writes the new text into the repo of beta. The next sync of beta puts the removal in place, but the text stays.

Evidence: 7 of 35 two-computer runs (seeds 1 to 35) were flagged this way. R6.9 and R6.10 allow it. The row of L3 in the table of docs/architecture/experts.md says what happens.

### P2: a text that only a git-on line carries shows the wrong author and time

Test `r3_author_of_a_text_a_place_line_carries` (review round 3, not in the repo). A human writes a text while the copy is local, and the foreman switches git on. This computer shows "human" and the time of the edit. Another computer shows "foreman" and the time of git on, although the mark of the line names the real author and time. R7.5 asks when and by whom the copy was last changed. The text and the choice of the newest one are not touched.

Proposed fix, for the later item: when the edit's own line is not here, take `by` and `at` from the mark. In `LineIndex::text` and `expert_text_view` in `crates/pernix-engine/src/expert_all.rs`. It can wait.

## For it_56b7d99f8d: the web form

Two things stay as they are. Change no code for them.

1. Only the effort is changed in the web form of a copy that is behind. Agent, model and effort go as one unit, so the old model that the form showed goes to every project.
2. "Copy to project" in the web app makes a new expert from the row that is shown, with git on. When that copy is behind, its old text goes into the repo of the target project.
