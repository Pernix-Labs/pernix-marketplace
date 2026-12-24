# Amendments: board-item-dialog

**Spec ID:** 2026-12-22-board-item-dialog
**Requirements:** [requirements.md](./requirements.md)

Record-only. The spec docs are approved and frozen, so changes after approval are listed here. Where this file and a frozen doc disagree, this file wins.

## AM1 Wider dialog, Details on the right, open and close animation (item it_12c8ad0693, 2026-12-24)

Request, quoted (human, message ms_c7d62295db):

> Make dialog open/close with fast fade+scale animation.
> Make dialog width wider (max 1440p or 90%).

Ruling, quoted (human):

> Fix it so the right col is always positioned correctly on the right

Superseded text:

- **Width (design.md:62, test-cases.md:171).** The desktop dialog is `size="xl"`: `min(1440px, 90vw)` wide and `min(100%, 90vh)` high, not `min(960px, 100%)`. The phone keeps the full-height bottom sheet.
- **Details layout.** Details is always to the right of the tab content, in every tab, with content and when empty. Below a 900 px window Details narrows to 200 px with a tighter gap and padding. When the main column is too narrow for the list and an open thread or report of at least 400 px side by side, the tab's list stacks above the open content.
- **Animation.** The dialog fades and scales in (150 ms) and out (120 ms). With reduced motion there is none. A close with unsaved changes asks "Discard changes?" first and closes without the out animation, so Keep editing leaves the dialog as it was (R5.4).

Unchanged: focus return, board scroll and filters on close, and the phone layout.

Implementation: PR 246, item it_12c8ad0693, branch `avataraps/it_12c8ad0693-dialog`.
