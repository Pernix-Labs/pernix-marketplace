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

The third way of L15 was only read in the code (`new_def` and `shape` in `crates/pernix-engine/src/expert_save.rs`), not run. An edit that does not name every field fills those fields from the older text, wins as a whole, and sends these fields to every copy, in git too. The newer ones stay only in the history. The next reviewer should run it.

Idea for the fix, all three ways: keep a local note of the newest version when a copy stays behind. Refuse git on, an add with git on and such an edit while that text cannot be seen.

### L3: a removal or git off with an edit, then a second computer

Steps: one save removes X from beta, or switches git off there, and edits it, while alpha is in git. If the person's other computer gets alpha before beta, it writes the new text into the repo of beta. The next sync of beta puts the removal in place, but the text stays.

Evidence: 7 of 35 two-computer runs (seeds 1 to 35) were flagged this way. R6.9 and R6.10 allow it. The row describes what v0.0.31 shows.
